//! Safe filesystem primitives.
//!
//! Everything that writes or deletes goes through [`SafePaths`], which
//! refuses paths outside the authorized roots, paths with `..` components and
//! paths that traverse symbolic links. Copies never follow symlinks.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail};
use sha2::{Digest, Sha256};

pub mod config_edit;

/// Hard limits for anything GinHub copies from an external source.
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_TREE_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_TREE_FILES: usize = 20_000;

/// Directory names never copied or hashed as part of a package.
pub const IGNORED_DIRS: &[&str] = &[".git", "node_modules", ".DS_Store"];

#[derive(Debug, Clone)]
pub struct SafePaths {
    roots: Vec<PathBuf>,
}

impl SafePaths {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        SafePaths { roots: roots.into_iter().map(|r| lexical_normalize(&r)).collect() }
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Returns the root that contains `path`, if any (lexical check only).
    pub fn root_of(&self, path: &Path) -> Option<&Path> {
        let normalized = lexical_normalize(path);
        self.roots.iter().filter(|r| normalized.starts_with(r)).max_by_key(|r| r.components().count()).map(PathBuf::as_path)
    }

    /// Validates that `path` may be created, modified or deleted.
    ///
    /// Rules: absolute, no `..`, strictly inside an authorized root (never the
    /// root itself), and no existing component between the root and the
    /// target is a symbolic link (the target itself may be a symlink only when
    /// `allow_final_symlink` is set, e.g. to delete a link without touching
    /// what it points to).
    pub fn check_writable(&self, path: &Path, allow_final_symlink: bool) -> anyhow::Result<PathBuf> {
        if !path.is_absolute() {
            bail!("path must be absolute: {}", path.display());
        }
        if path.components().any(|c| matches!(c, Component::ParentDir)) {
            bail!("path must not contain '..': {}", path.display());
        }
        let normalized = lexical_normalize(path);
        let root = self
            .root_of(&normalized)
            .ok_or_else(|| anyhow::anyhow!("path is outside the authorized directories: {}", normalized.display()))?
            .to_path_buf();
        if normalized == root {
            bail!("refusing to operate on an authorized root itself: {}", root.display());
        }
        // Walk every component below the root and reject symlinks.
        let rel = normalized.strip_prefix(&root).expect("root_of guarantees prefix");
        let mut current = root.clone();
        let total = rel.components().count();
        for (i, comp) in rel.components().enumerate() {
            current.push(comp);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    let is_last = i + 1 == total;
                    if !(is_last && allow_final_symlink) {
                        bail!("path traverses a symbolic link: {}", current.display());
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e).with_context(|| format!("cannot inspect {}", current.display())),
            }
        }
        Ok(normalized)
    }

    pub fn is_inside(&self, path: &Path) -> bool {
        self.root_of(path).is_some()
    }
}

/// Removes `.` and resolves `..` lexically (without touching the disk).
pub fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Joins `rel` onto `base`, refusing absolute paths and `..` escapes.
pub fn safe_join(base: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        bail!("expected a relative path, got {rel}");
    }
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => bail!("invalid path component in {rel}"),
        }
    }
    Ok(base.join(rel_path))
}

/// Validates a single directory/file name chosen by a package (no separators).
pub fn validate_entry_name(name: &str) -> anyhow::Result<()> {
    if name.is_empty() || name.len() > 128 {
        bail!("invalid name length");
    }
    if name == "." || name == ".." || name.contains(['/', '\\', '\0']) || name.starts_with('.') {
        bail!("invalid name: {name}");
    }
    Ok(())
}

/// Writes `bytes` to `path` atomically (temp file + fsync + rename), keeping
/// the original file's permissions when it exists.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let dir = path.parent().ok_or_else(|| anyhow::anyhow!("path has no parent: {}", path.display()))?;
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let existing_perms = fs::metadata(path).ok().map(|m| m.permissions());
    let mut tmp = tempfile::Builder::new()
        .prefix(".ginhub-tmp-")
        .tempfile_in(dir)
        .with_context(|| format!("cannot create temp file in {}", dir.display()))?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if let Some(perms) = existing_perms {
        fs::set_permissions(tmp.path(), perms)?;
    }
    tmp.persist(path).map_err(|e| anyhow::anyhow!("cannot replace {}: {}", path.display(), e.error))?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub rel_path: String,
    pub sha256: String,
    pub size: u64,
}

/// Summary of a directory tree: per-file hashes plus a combined hash.
#[derive(Debug, Clone, Default)]
pub struct TreeManifest {
    pub files: BTreeMap<String, FileEntry>,
    pub symlinks: Vec<String>,
    pub total_bytes: u64,
}

impl TreeManifest {
    /// Order-independent combined hash of all file paths and contents.
    pub fn combined_hash(&self) -> String {
        let mut hasher = Sha256::new();
        for (path, entry) in &self.files {
            hasher.update(path.as_bytes());
            hasher.update([0]);
            hasher.update(entry.sha256.as_bytes());
            hasher.update([0]);
        }
        hex::encode(hasher.finalize())
    }
}

pub fn sha256_file(path: &Path) -> anyhow::Result<(String, u64)> {
    let mut file = fs::File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((hex::encode(hasher.finalize()), size))
}

fn rel_string(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// Hashes every regular file below `root` (or `root` itself when it is a
/// file). Symlinks are recorded but never followed.
pub fn manifest(root: &Path) -> anyhow::Result<TreeManifest> {
    let mut out = TreeManifest::default();
    let meta = fs::symlink_metadata(root).with_context(|| format!("cannot read {}", root.display()))?;
    if meta.is_file() {
        let (sha, size) = sha256_file(root)?;
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.total_bytes = size;
        out.files.insert(name.clone(), FileEntry { rel_path: name, sha256: sha, size });
        return Ok(out);
    }
    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !IGNORED_DIRS.contains(&e.file_name().to_string_lossy().as_ref()));
    for entry in walker {
        let entry = entry?;
        if entry.depth() == 0 {
            continue;
        }
        let rel = rel_string(entry.path().strip_prefix(root)?);
        let ft = entry.file_type();
        if ft.is_symlink() {
            out.symlinks.push(rel);
        } else if ft.is_file() {
            if out.files.len() >= MAX_TREE_FILES {
                bail!("too many files (limit {MAX_TREE_FILES})");
            }
            let (sha, size) = sha256_file(entry.path())?;
            out.total_bytes += size;
            out.files.insert(rel.clone(), FileEntry { rel_path: rel, sha256: sha, size });
        }
    }
    Ok(out)
}

/// Most recent modification time below `root` (bounded walk).
pub fn latest_mtime(root: &Path, max_entries: usize) -> Option<std::time::SystemTime> {
    let mut latest = fs::symlink_metadata(root).ok()?.modified().ok();
    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .max_depth(6)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !IGNORED_DIRS.contains(&e.file_name().to_string_lossy().as_ref()));
    for entry in walker.take(max_entries).flatten() {
        if let Some(m) = entry.metadata().ok().and_then(|m| m.modified().ok())
            && latest.is_none_or(|l| m > l)
        {
            latest = Some(m);
        }
    }
    latest
}

/// Earliest creation (birth) time if the filesystem exposes it, otherwise the
/// earliest modification time of the top-level entry. Callers must label the
/// result as an *estimate*.
pub fn estimated_creation(root: &Path) -> Option<std::time::SystemTime> {
    let meta = fs::symlink_metadata(root).ok()?;
    meta.created().ok().or_else(|| meta.modified().ok())
}

/// Copy statistics returned by [`copy_tree`].
#[derive(Debug, Default, Clone)]
pub struct CopyReport {
    pub files: usize,
    pub bytes: u64,
    pub skipped_symlinks: Vec<String>,
}

/// Copies `src` (file or directory) to `dst`, which must not exist.
/// Symbolic links are skipped and reported; ignored dirs are not copied.
pub fn copy_tree(src: &Path, dst: &Path) -> anyhow::Result<CopyReport> {
    if dst.exists() {
        bail!("destination already exists: {}", dst.display());
    }
    let mut report = CopyReport::default();
    let meta = fs::symlink_metadata(src)?;
    if meta.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        report.files = 1;
        report.bytes = meta.len();
        return Ok(report);
    }
    fs::create_dir_all(dst)?;
    let walker = walkdir::WalkDir::new(src)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !IGNORED_DIRS.contains(&e.file_name().to_string_lossy().as_ref()));
    for entry in walker {
        let entry = entry?;
        if entry.depth() == 0 {
            continue;
        }
        let rel = entry.path().strip_prefix(src)?;
        let target = dst.join(rel);
        let ft = entry.file_type();
        if ft.is_symlink() {
            report.skipped_symlinks.push(rel_string(rel));
        } else if ft.is_dir() {
            fs::create_dir_all(&target)?;
        } else if ft.is_file() {
            let size = entry.metadata()?.len();
            if size > MAX_FILE_BYTES {
                bail!("file too large ({} bytes): {}", size, rel.display());
            }
            report.files += 1;
            report.bytes += size;
            if report.files > MAX_TREE_FILES || report.bytes > MAX_TREE_BYTES {
                bail!("package exceeds size limits");
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(report)
}

/// Removes a file, directory tree or symlink (the link itself, never its
/// target). The caller must have validated the path with [`SafePaths`].
pub fn remove_path(path: &Path) -> anyhow::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if meta.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("cannot remove {}", path.display()))
    } else {
        fs::remove_file(path).with_context(|| format!("cannot remove {}", path.display()))
    }
}

/// Removes empty directories from `dir` up to (not including) `stop`.
pub fn prune_empty_dirs(dir: &Path, stop: &Path) {
    let mut current = dir.to_path_buf();
    while current.starts_with(stop) && current != stop {
        if fs::remove_dir(&current).is_err() {
            break;
        }
        if !current.pop() {
            break;
        }
    }
}

/// Checks whether the current process can create files in `dir`.
pub fn is_writable_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    tempfile::Builder::new().prefix(".ginhub-probe-").tempfile_in(dir).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_paths_outside_roots_and_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(root.join("skills")).unwrap();
        let safe = SafePaths::new(vec![root.clone()]);

        assert!(safe.check_writable(&root.join("skills/x"), false).is_ok());
        assert!(safe.check_writable(&root, false).is_err(), "root itself is refused");
        assert!(safe.check_writable(&tmp.path().join("elsewhere"), false).is_err());
        assert!(safe.check_writable(&root.join("skills/../../escape"), false).is_err());
        assert!(safe.check_writable(Path::new("relative/path"), false).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let safe = SafePaths::new(vec![root.clone()]);
        assert!(safe.check_writable(&root.join("link/file"), false).is_err());
        assert!(safe.check_writable(&root.join("link"), false).is_err());
        // Deleting the link itself is allowed when explicitly requested.
        assert!(safe.check_writable(&root.join("link"), true).is_ok());
    }

    #[test]
    fn safe_join_blocks_escapes() {
        let base = Path::new("/base");
        assert!(safe_join(base, "a/b").is_ok());
        assert!(safe_join(base, "../x").is_err());
        assert!(safe_join(base, "/etc/passwd").is_err());
    }

    #[test]
    fn validates_entry_names() {
        assert!(validate_entry_name("my-skill").is_ok());
        assert!(validate_entry_name("../x").is_err());
        assert!(validate_entry_name(".hidden").is_err());
        assert!(validate_entry_name("a/b").is_err());
    }

    #[test]
    fn atomic_write_replaces_content() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("cfg/settings.json");
        atomic_write(&file, b"one").unwrap();
        atomic_write(&file, b"two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        let leftovers: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(".ginhub-tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn copy_skips_symlinks_and_git() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(src.join(".git")).unwrap();
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(src.join("SKILL.md"), "x").unwrap();
        fs::write(src.join(".git/config"), "secret").unwrap();
        fs::write(src.join("scripts/run.sh"), "echo").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", src.join("evil")).unwrap();
        let dst = tmp.path().join("dst");
        let report = copy_tree(&src, &dst).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(report.skipped_symlinks, vec!["evil".to_string()]);
        assert!(!dst.join(".git").exists());
        assert!(!dst.join("evil").exists());

        let m = manifest(&dst).unwrap();
        assert_eq!(m.files.len(), 2);
        let m2 = manifest(&dst).unwrap();
        assert_eq!(m.combined_hash(), m2.combined_hash());
        fs::write(dst.join("SKILL.md"), "changed").unwrap();
        assert_ne!(manifest(&dst).unwrap().combined_hash(), m.combined_hash());
    }
}
