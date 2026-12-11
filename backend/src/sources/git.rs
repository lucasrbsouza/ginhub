//! Git access through the `git` CLI with a hardened environment.
//!
//! * Only `https://` remotes are accepted (local paths only in test/dev mode).
//! * Credentials in URLs are refused; no interactive prompts.
//! * Symlinks are checked out as plain files (`core.symlinks=false`) so that
//!   nothing GinHub reads from a repository can point outside of it.
//! * Hooks are disabled and every command has a timeout.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone)]
pub struct GitClient {
    cache_dir: PathBuf,
    allow_local: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RemoteRefs {
    pub head_branch: Option<String>,
    pub head_commit: Option<String>,
    pub branches: Vec<RefEntry>,
    pub tags: Vec<RefEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefEntry {
    pub name: String,
    pub commit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommitInfo {
    pub sha: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangedFile {
    pub status: String,
    pub path: String,
}

impl RemoteRefs {
    pub fn branch(&self, name: &str) -> Option<&RefEntry> {
        self.branches.iter().find(|b| b.name == name)
    }

    pub fn tag(&self, name: &str) -> Option<&RefEntry> {
        self.tags.iter().find(|t| t.name == name)
    }

    /// Tags parsed as semver (leading `v` allowed), newest first.
    pub fn semver_tags(&self) -> Vec<(semver::Version, &RefEntry)> {
        let mut out: Vec<_> = self.tags.iter().filter_map(|t| parse_version_tag(&t.name).map(|v| (v, t))).collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    }
}

/// Parses `v1.2.3`, `1.2.3`, `name--v1.2.3` or `rust-v1.2.3` into a version.
pub fn parse_version_tag(tag: &str) -> Option<semver::Version> {
    let candidate = tag.rsplit(['-', '/']).next().unwrap_or(tag);
    let candidate = candidate.strip_prefix('v').unwrap_or(candidate);
    semver::Version::parse(candidate).ok().or_else(|| semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok())
}

/// Normalizes and validates a repository URL.
///
/// Accepts `https://host/owner/repo(.git)` and the GitHub shorthand
/// `owner/repo`. Rejects other schemes, credentials and odd characters.
pub fn normalize_repo_url(raw: &str, allow_local: bool) -> anyhow::Result<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 500 {
        bail!("invalid repository URL");
    }
    if allow_local && (raw.starts_with('/') || raw.starts_with("file://")) {
        return Ok(raw.to_string());
    }
    let shorthand = regex::Regex::new(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$").expect("static regex");
    if shorthand.is_match(raw) {
        return Ok(format!("https://github.com/{}", raw.trim_end_matches(".git")));
    }
    let url = url::Url::parse(raw).context("invalid repository URL")?;
    if url.scheme() != "https" {
        bail!("only https:// repository URLs are accepted");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("repository URLs must not contain credentials");
    }
    let host = url.host_str().ok_or_else(|| anyhow::anyhow!("repository URL has no host"))?;
    if url.query().is_some() || url.fragment().is_some() {
        bail!("repository URLs must not contain a query or fragment");
    }
    let path = url.path().trim_end_matches('/');
    if path.split('/').filter(|s| !s.is_empty()).count() < 2 {
        bail!("repository URL must include owner and repository");
    }
    // GitHub "tree" URLs (…/tree/<ref>/<path>) are not clone URLs.
    if host == "github.com" && path.contains("/tree/") {
        bail!("use the repository URL (not a /tree/ link) and choose the branch or tag separately");
    }
    Ok(format!("https://{host}{path}"))
}

/// `owner/repo` for GitHub URLs.
pub fn github_slug(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut parts = rest.trim_end_matches('/').split('/');
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.trim_end_matches(".git").to_string();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner, repo))
}

fn is_sha(s: &str) -> bool {
    (7..=40).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn safe_ref(r: &str) -> anyhow::Result<()> {
    if r.is_empty() || r.len() > 200 || r.starts_with('-') || r.contains("..") || r.contains(char::is_whitespace) {
        bail!("invalid git ref: {r}");
    }
    Ok(())
}

impl GitClient {
    pub fn new(cache_dir: PathBuf, allow_local: bool) -> Self {
        GitClient { cache_dir, allow_local }
    }

    pub fn allow_local(&self) -> bool {
        self.allow_local
    }

    fn command(&self, cwd: Option<&Path>) -> Command {
        let mut cmd = Command::new("git");
        cmd.env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", "true")
            .env("SSH_ASKPASS", "true")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .arg("-c")
            .arg("core.symlinks=false")
            .arg("-c")
            .arg("core.hooksPath=/dev/null")
            .arg("-c")
            .arg("advice.detachedHead=false")
            .arg("-c")
            .arg(format!("protocol.file.allow={}", if self.allow_local { "always" } else { "never" }))
            .arg("-c")
            .arg("protocol.ext.allow=never")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        cmd
    }

    async fn run(&self, cwd: Option<&Path>, args: &[&str]) -> anyhow::Result<String> {
        let mut cmd = self.command(cwd);
        cmd.args(args);
        let output = tokio::time::timeout(TIMEOUT, cmd.output())
            .await
            .map_err(|_| anyhow::anyhow!("git {} timed out", args.first().unwrap_or(&"")))?
            .context("cannot run git (is it installed?)")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("unknown error").to_string();
            bail!("git {} failed: {}", args.first().unwrap_or(&""), msg);
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Lists branches and tags of a remote without cloning (no API limits).
    pub async fn ls_remote(&self, url: &str) -> anyhow::Result<RemoteRefs> {
        // All refs (HEAD, branches, tags); other namespaces are ignored by the parser.
        let out = self.run(None, &["ls-remote", "--symref", "--", url]).await?;
        Ok(parse_ls_remote(&out))
    }

    /// Clones `url` at `reference` (branch, tag or commit) into `dest`.
    /// Returns the checked-out commit.
    pub async fn clone_at(&self, url: &str, reference: Option<&str>, dest: &Path) -> anyhow::Result<String> {
        let dest_str = dest.to_str().ok_or_else(|| anyhow::anyhow!("non UTF-8 path"))?;
        match reference {
            Some(r) if is_sha(r) => {
                safe_ref(r)?;
                std::fs::create_dir_all(dest)?;
                self.run(Some(dest), &["init", "-q"]).await?;
                self.run(Some(dest), &["remote", "add", "origin", url]).await?;
                self.run(Some(dest), &["fetch", "-q", "--depth", "1", "--no-tags", "origin", r]).await?;
                self.run(Some(dest), &["checkout", "-q", "--detach", "FETCH_HEAD"]).await?;
            }
            Some(r) => {
                safe_ref(r)?;
                self.run(None, &["clone", "-q", "--depth", "1", "--no-tags", "--single-branch", "--branch", r, "--", url, dest_str])
                    .await?;
            }
            None => {
                self.run(None, &["clone", "-q", "--depth", "1", "--no-tags", "--single-branch", "--", url, dest_str]).await?;
            }
        }
        let head = self.run(Some(dest), &["rev-parse", "HEAD"]).await?;
        Ok(head.trim().to_string())
    }

    /// Paths of symbolic links tracked in a checkout (mode 120000).
    pub async fn tracked_symlinks(&self, repo: &Path) -> anyhow::Result<Vec<String>> {
        let out = self.run(Some(repo), &["ls-files", "-s"]).await?;
        Ok(out.lines().filter(|l| l.starts_with("120000")).filter_map(|l| l.split('\t').nth(1).map(String::from)).collect())
    }

    /// A per-URL bare repository used for blobless history queries.
    async fn cache_repo(&self, url: &str) -> anyhow::Result<PathBuf> {
        let hash = hex::encode(Sha256::digest(url.as_bytes()));
        let dir = self.cache_dir.join(format!("{}.git", &hash[..20]));
        if !dir.join("HEAD").is_file() {
            std::fs::create_dir_all(&dir)?;
            self.run(Some(&dir), &["init", "-q", "--bare"]).await?;
            self.run(Some(&dir), &["remote", "add", "origin", url]).await?;
        }
        Ok(dir)
    }

    /// Fetches commit/tree history (no file contents) of `branch` or `tag`.
    /// Returns the cache repository path and the fetched tip commit.
    pub async fn fetch_history(&self, url: &str, reference: &str, is_tag: bool) -> anyhow::Result<(PathBuf, String)> {
        safe_ref(reference)?;
        let repo = self.cache_repo(url).await?;
        let refspec = if is_tag {
            format!("+refs/tags/{reference}:refs/tags/{reference}")
        } else {
            format!("+refs/heads/{reference}:refs/remotes/origin/{reference}")
        };
        self.run(Some(&repo), &["fetch", "-q", "--filter=blob:none", "--no-tags", "origin", &refspec]).await?;
        let local_ref = if is_tag { format!("refs/tags/{reference}") } else { format!("refs/remotes/origin/{reference}") };
        let tip = self.run(Some(&repo), &["rev-parse", &format!("{local_ref}^{{commit}}")]).await?;
        Ok((repo, tip.trim().to_string()))
    }

    /// Makes sure a specific commit is available in the cache repository.
    pub async fn ensure_commit(&self, repo: &Path, sha: &str) -> bool {
        if !is_sha(sha) {
            return false;
        }
        if self.run(Some(repo), &["cat-file", "-e", &format!("{sha}^{{commit}}")]).await.is_ok() {
            return true;
        }
        self.run(Some(repo), &["fetch", "-q", "--filter=blob:none", "--depth", "1", "origin", sha]).await.is_ok()
    }

    /// Tree hash of `subpath` at `commit` (whole tree when `subpath` is empty).
    pub async fn tree_hash(&self, repo: &Path, commit: &str, subpath: Option<&str>) -> Option<String> {
        let spec = match subpath.filter(|s| !s.is_empty()) {
            Some(p) => format!("{commit}:{}", p.trim_matches('/')),
            None => format!("{commit}^{{tree}}"),
        };
        self.run(Some(repo), &["rev-parse", &spec]).await.ok().map(|s| s.trim().to_string())
    }

    /// Content of a file at a commit (blobs are fetched on demand in the
    /// partial cache repository). Limited to small text files.
    pub async fn show_file(&self, repo: &Path, commit: &str, path: &str) -> Option<String> {
        if !is_sha(commit) || path.contains("..") {
            return None;
        }
        let spec = format!("{commit}:{}", path.trim_matches('/'));
        let size = self.run(Some(repo), &["cat-file", "-s", &spec]).await.ok()?;
        if size.trim().parse::<u64>().ok()? > 512 * 1024 {
            return None;
        }
        self.run(Some(repo), &["show", &spec]).await.ok()
    }

    /// Commits between `from` and `to` touching `subpath` (newest first, max 50).
    pub async fn log_between(&self, repo: &Path, from: &str, to: &str, subpath: Option<&str>) -> anyhow::Result<Vec<CommitInfo>> {
        let range = format!("{from}..{to}");
        let mut args = vec!["log", "--max-count=50", "--format=%H%x1f%an%x1f%aI%x1f%s", range.as_str()];
        let sp;
        if let Some(p) = subpath.filter(|s| !s.is_empty()) {
            sp = p.trim_matches('/').to_string();
            args.push("--");
            args.push(sp.as_str());
        }
        let out = self.run(Some(repo), &args).await?;
        Ok(out
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\u{1f}');
                Some(CommitInfo {
                    sha: f.next()?.to_string(),
                    author: f.next()?.to_string(),
                    date: f.next()?.to_string(),
                    subject: f.next()?.to_string(),
                })
            })
            .collect())
    }

    /// Files changed between two commits under `subpath` (paths relative to it).
    pub async fn changed_files(&self, repo: &Path, from: &str, to: &str, subpath: Option<&str>) -> anyhow::Result<Vec<ChangedFile>> {
        let mut args = vec!["diff", "--name-status", "--no-renames", from, to];
        let sp;
        if let Some(p) = subpath.filter(|s| !s.is_empty()) {
            sp = p.trim_matches('/').to_string();
            args.push("--");
            args.push(sp.as_str());
        }
        let out = self.run(Some(repo), &args).await?;
        let prefix = subpath.map(|p| format!("{}/", p.trim_matches('/'))).unwrap_or_default();
        Ok(out
            .lines()
            .filter_map(|l| {
                let (status, path) = l.split_once('\t')?;
                Some(ChangedFile { status: status.to_string(), path: path.strip_prefix(&prefix).unwrap_or(path).to_string() })
            })
            .collect())
    }
}

pub fn parse_ls_remote(out: &str) -> RemoteRefs {
    let mut refs = RemoteRefs::default();
    let mut tags: std::collections::BTreeMap<String, String> = Default::default();
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("ref: ") {
            if let Some((target, name)) = rest.split_once('\t')
                && name == "HEAD"
            {
                refs.head_branch = target.strip_prefix("refs/heads/").map(String::from);
            }
            continue;
        }
        let Some((sha, name)) = line.split_once('\t') else { continue };
        if name == "HEAD" {
            refs.head_commit = Some(sha.to_string());
        } else if let Some(b) = name.strip_prefix("refs/heads/") {
            refs.branches.push(RefEntry { name: b.to_string(), commit: sha.to_string() });
        } else if let Some(t) = name.strip_prefix("refs/tags/") {
            // Peeled entries (^{}) point at the commit of annotated tags.
            match t.strip_suffix("^{}") {
                Some(base) => {
                    tags.insert(base.to_string(), sha.to_string());
                }
                None => {
                    tags.entry(t.to_string()).or_insert_with(|| sha.to_string());
                }
            }
        }
    }
    refs.tags = tags.into_iter().map(|(name, commit)| RefEntry { name, commit }).collect();
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_urls() {
        assert_eq!(normalize_repo_url("owner/repo", false).unwrap(), "https://github.com/owner/repo");
        assert_eq!(normalize_repo_url("https://github.com/o/r.git/", false).unwrap(), "https://github.com/o/r.git");
        assert!(normalize_repo_url("http://github.com/o/r", false).is_err());
        assert!(normalize_repo_url("git@github.com:o/r.git", false).is_err());
        assert!(normalize_repo_url("https://u:p@github.com/o/r", false).is_err());
        assert!(normalize_repo_url("https://github.com/o", false).is_err());
        assert!(normalize_repo_url("file:///tmp/x", false).is_err());
        assert!(normalize_repo_url("/tmp/x", true).is_ok());
        assert!(normalize_repo_url("https://github.com/o/r/tree/main/skills", false).is_err());
    }

    #[test]
    fn parses_ls_remote_output() {
        let out = "ref: refs/heads/main\tHEAD\naaa\tHEAD\naaa\trefs/heads/main\nbbb\trefs/heads/dev\nccc\trefs/tags/v1.0.0\nddd\trefs/tags/v1.0.0^{}\neee\trefs/tags/v2.0.0\n";
        let r = parse_ls_remote(out);
        assert_eq!(r.head_branch.as_deref(), Some("main"));
        assert_eq!(r.head_commit.as_deref(), Some("aaa"));
        assert_eq!(r.branches.len(), 2);
        assert_eq!(r.tag("v1.0.0").unwrap().commit, "ddd", "peeled commit wins");
        assert_eq!(r.semver_tags()[0].0, semver::Version::new(2, 0, 0));
    }

    #[test]
    fn parses_version_tags() {
        assert_eq!(parse_version_tag("v1.2.3"), Some(semver::Version::new(1, 2, 3)));
        assert_eq!(parse_version_tag("rust-v0.175.0"), Some(semver::Version::new(0, 175, 0)));
        assert_eq!(parse_version_tag("plugin--v2.0.0"), Some(semver::Version::new(2, 0, 0)));
        assert_eq!(parse_version_tag("latest"), None);
    }

    #[test]
    fn github_slugs() {
        assert_eq!(github_slug("https://github.com/o/r.git"), Some(("o".into(), "r".into())));
        assert_eq!(github_slug("https://gitlab.com/o/r"), None);
    }

    /// Exercises the real git binary against a local repository.
    #[tokio::test]
    async fn clone_and_history_against_local_repo() {
        if std::process::Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let origin = tmp.path().join("origin");
        let sh = |args: &[&str]| {
            let st = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"])
                .args(args)
                .current_dir(&origin)
                .output()
                .unwrap();
            assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
            String::from_utf8_lossy(&st.stdout).trim().to_string()
        };
        std::fs::create_dir_all(origin.join("skills/a")).unwrap();
        sh(&["init", "-q"]);
        std::fs::write(origin.join("skills/a/SKILL.md"), "v1").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-q", "-m", "first"]);
        sh(&["tag", "v1.0.0"]);
        let first = sh(&["rev-parse", "HEAD"]);
        std::fs::write(origin.join("skills/a/SKILL.md"), "v2").unwrap();
        std::fs::write(origin.join("README.md"), "readme").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-q", "-m", "second"]);
        let second = sh(&["rev-parse", "HEAD"]);

        let git = GitClient::new(tmp.path().join("cache"), true);
        let url = format!("file://{}", origin.display());
        let refs = git.ls_remote(&url).await.unwrap();
        assert_eq!(refs.head_commit.as_deref(), Some(second.as_str()));
        assert!(refs.tag("v1.0.0").is_some());

        let dest = tmp.path().join("clone");
        let head = git.clone_at(&url, Some("v1.0.0"), &dest).await.unwrap();
        assert_eq!(head, first);
        assert_eq!(std::fs::read_to_string(dest.join("skills/a/SKILL.md")).unwrap(), "v1");

        let dest2 = tmp.path().join("clone2");
        assert_eq!(git.clone_at(&url, Some(&first), &dest2).await.unwrap(), first);

        let (repo, tip) = git.fetch_history(&url, "main", false).await.unwrap();
        assert_eq!(tip, second);
        assert!(git.ensure_commit(&repo, &first).await);
        let t1 = git.tree_hash(&repo, &first, Some("skills/a")).await.unwrap();
        let t2 = git.tree_hash(&repo, &second, Some("skills/a")).await.unwrap();
        assert_ne!(t1, t2);
        let log = git.log_between(&repo, &first, &second, Some("skills/a")).await.unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].subject, "second");
        let files = git.changed_files(&repo, &first, &second, Some("skills/a")).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "SKILL.md");
    }
}
