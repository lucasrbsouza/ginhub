//! Package registries and public metadata services used by update and
//! security checks: npm, GitHub, OSV.dev and RPM repository metadata.

use std::io::Read;

use anyhow::Context;
use serde::Serialize;
use serde_json::{Value, json};

use super::http::HttpClient;

#[derive(Debug, Clone, Serialize)]
pub struct RepoInfo {
    pub archived: bool,
    pub disabled: bool,
    pub license_spdx: Option<String>,
    pub html_url: String,
    pub default_branch: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub enum RepoState {
    Found(RepoInfo),
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: Option<String>,
    pub url: String,
    pub body: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Advisory {
    pub id: String,
    pub severity: Option<String>,
    pub summary: String,
    pub url: String,
    pub source: &'static str,
}

pub async fn npm_latest(http: &HttpClient, package: &str) -> anyhow::Result<Option<String>> {
    let valid = regex::Regex::new(r"^(@[a-z0-9][a-z0-9._~-]*/)?[a-z0-9][a-z0-9._~-]*$").expect("static regex");
    if !valid.is_match(package) {
        anyhow::bail!("invalid npm package name: {package}");
    }
    let url = format!("https://registry.npmjs.org/{package}/latest");
    Ok(http.get_json(&url).await?.and_then(|v| v.get("version").and_then(Value::as_str).map(String::from)))
}

pub async fn github_repo(http: &HttpClient, owner: &str, repo: &str) -> anyhow::Result<RepoState> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}");
    Ok(match http.get_json(&url).await? {
        None => RepoState::Missing,
        Some(v) => RepoState::Found(RepoInfo {
            archived: v.get("archived").and_then(Value::as_bool).unwrap_or(false),
            disabled: v.get("disabled").and_then(Value::as_bool).unwrap_or(false),
            license_spdx: v.pointer("/license/spdx_id").and_then(Value::as_str).filter(|s| *s != "NOASSERTION").map(String::from),
            html_url: v.get("html_url").and_then(Value::as_str).unwrap_or_default().to_string(),
            default_branch: v.get("default_branch").and_then(Value::as_str).map(String::from),
            description: v.get("description").and_then(Value::as_str).map(String::from),
        }),
    })
}

fn release_from(v: &Value) -> Option<ReleaseInfo> {
    Some(ReleaseInfo {
        tag: v.get("tag_name")?.as_str()?.to_string(),
        name: v.get("name").and_then(Value::as_str).map(String::from),
        url: v.get("html_url").and_then(Value::as_str).unwrap_or_default().to_string(),
        body: v.get("body").and_then(Value::as_str).map(|b| truncate(b, 6000)),
        published_at: v.get("published_at").and_then(Value::as_str).map(String::from),
    })
}

pub async fn github_latest_release(http: &HttpClient, owner: &str, repo: &str) -> anyhow::Result<Option<ReleaseInfo>> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    Ok(http.get_json(&url).await?.as_ref().and_then(release_from))
}

pub async fn github_release_by_tag(http: &HttpClient, owner: &str, repo: &str, tag: &str) -> anyhow::Result<Option<ReleaseInfo>> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}");
    Ok(http.get_json(&url).await?.as_ref().and_then(release_from))
}

/// Published repository security advisories (GitHub GHSA).
pub async fn github_advisories(http: &HttpClient, owner: &str, repo: &str) -> anyhow::Result<Vec<Advisory>> {
    let url = format!("https://api.github.com/repos/{owner}/{repo}/security-advisories?state=published&per_page=20");
    let Some(v) = http.get_json(&url).await? else { return Ok(vec![]) };
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Advisory {
                id: a.get("ghsa_id")?.as_str()?.to_string(),
                severity: a.get("severity").and_then(Value::as_str).map(String::from),
                summary: a.get("summary").and_then(Value::as_str).unwrap_or_default().to_string(),
                url: a.get("html_url").and_then(Value::as_str).unwrap_or_default().to_string(),
                source: "GitHub Security Advisories",
            })
        })
        .collect())
}

/// Known vulnerabilities for an npm package version (OSV.dev).
pub async fn osv_npm(http: &HttpClient, package: &str, version: &str) -> anyhow::Result<Vec<Advisory>> {
    let resp = http
        .raw()
        .post("https://api.osv.dev/v1/query")
        .json(&json!({ "package": { "name": package, "ecosystem": "npm" }, "version": version }))
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("OSV returned HTTP {}", resp.status().as_u16());
    }
    let v: Value = resp.json().await?;
    Ok(v.get("vulns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let id = a.get("id")?.as_str()?.to_string();
            Some(Advisory {
                url: format!("https://osv.dev/vulnerability/{id}"),
                id,
                severity: a.pointer("/database_specific/severity").and_then(Value::as_str).map(|s| s.to_lowercase()),
                summary: a.get("summary").and_then(Value::as_str).unwrap_or_default().to_string(),
                source: "OSV.dev",
            })
        })
        .collect())
}

/// Highest version of `package` in an RPM repository (repodata/primary.xml.gz).
pub async fn rpm_latest(http: &HttpClient, base_url: &str, package: &str) -> anyhow::Result<Option<String>> {
    let base = base_url.trim_end_matches('/');
    let repomd = match http.get_text(&format!("{base}/repodata/repomd.xml")).await? {
        super::http::Fetched::Ok { body, .. } => body,
        super::http::Fetched::NotFound => return Ok(None),
    };
    let re = regex::Regex::new(r#"<data type="primary">[\s\S]*?<location href="([^"]+)""#).expect("static regex");
    let href = re.captures(&repomd).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()).context("primary metadata not found")?;
    let bytes = http.get_bytes(&format!("{base}/{href}")).await?;
    let mut xml = String::new();
    flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut xml).context("cannot decompress primary.xml.gz")?;
    Ok(highest_rpm_version(&xml, package))
}

pub fn highest_rpm_version(xml: &str, package: &str) -> Option<String> {
    let re = regex::Regex::new(r#"<name>([^<]+)</name>[\s\S]*?<version [^>]*ver="([^"]+)""#).expect("static regex");
    re.captures_iter(xml).filter(|c| &c[1] == package).filter_map(|c| semver::Version::parse(&c[2]).ok()).max().map(|v| v.to_string())
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// Extracts the sections of a Keep-a-Changelog style file for versions in
/// `(installed, latest]`.
pub fn changelog_between(changelog: &str, installed: Option<&semver::Version>, latest: &semver::Version) -> Option<String> {
    let mut out = String::new();
    let mut include = false;
    for line in changelog.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let ver = h.split_whitespace().next().map(|t| t.trim_matches(['[', ']', 'v']));
            include = match ver.and_then(|v| semver::Version::parse(v).ok()) {
                Some(v) => &v <= latest && installed.is_none_or(|i| &v > i),
                None => false,
            };
        }
        if include {
            out.push_str(line);
            out.push('\n');
        }
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then(|| truncate(&out, 8000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_highest_rpm_version() {
        let xml = r#"<package><name>antigravity</name><arch>x86_64</arch><version epoch="0" ver="1.22.2" rel="1"/></package>
<package><name>other</name><version epoch="0" ver="9.9.9" rel="1"/></package>
<package><name>antigravity</name><version epoch="0" ver="1.23.2" rel="1"/></package>"#;
        assert_eq!(highest_rpm_version(xml, "antigravity").as_deref(), Some("1.23.2"));
    }

    #[test]
    fn extracts_changelog_range() {
        let log = "# Changelog\n\n## 2.0.2\n- c\n\n## 2.0.1\n- b\n\n## 2.0.0\n- a\n";
        let installed = semver::Version::new(2, 0, 0);
        let latest = semver::Version::new(2, 0, 2);
        let out = changelog_between(log, Some(&installed), &latest).unwrap();
        assert!(out.contains("2.0.2") && out.contains("2.0.1"));
        assert!(!out.contains("- a"));
    }

    #[test]
    fn truncates_on_char_boundary() {
        assert_eq!(truncate("ação", 2), "a…");
    }
}
