//! Backups taken before every modifying operation, and their restoration.
//!
//! A backup holds a copy of the installation folder (or file) and of every
//! configuration file the operation edits. Restoring swaps the content back
//! in place through sibling temporary paths, so the target is never left
//! half-written.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::ToolId;
use crate::core::time::now_str;
use crate::filesystem::{self, SafePaths};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigBackup {
    pub original: PathBuf,
    /// `None` when the file did not exist (restoring deletes it).
    pub backup: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupRecord {
    pub id: String,
    pub installation_id: Option<String>,
    pub operation_id: Option<String>,
    pub tool: Option<String>,
    pub original_path: PathBuf,
    /// Copy of the content; `None` for configuration-only backups or when
    /// the original did not exist.
    pub content_path: Option<PathBuf>,
    pub content_is_file: bool,
    pub config_files: Vec<ConfigBackup>,
    pub file_count: i64,
    pub size_bytes: i64,
    pub created_at: String,
    pub restored_at: Option<String>,
    pub restorable: bool,
    pub metadata: Value,
}

pub struct BackupInput<'a> {
    pub installation_id: Option<&'a str>,
    pub operation_id: Option<&'a str>,
    pub tool: Option<ToolId>,
    pub path: &'a Path,
    pub include_content: bool,
    pub config_files: Vec<PathBuf>,
    pub metadata: Value,
}

pub async fn create(state: &AppState, input: BackupInput<'_>) -> anyhow::Result<BackupRecord> {
    let id = uuid::Uuid::now_v7().to_string();
    let dir = state.config.backups_dir().join(&id);
    let path = input.path.to_path_buf();
    let include = input.include_content;
    let configs = input.config_files.clone();
    let dir2 = dir.clone();
    let (content_path, is_file, files, bytes, skipped, config_backups) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        fs::create_dir_all(&dir2)?;
        let mut content_path = None;
        let mut is_file = false;
        let (mut files, mut bytes, mut skipped) = (0usize, 0u64, Vec::new());
        if include && fs::symlink_metadata(&path).is_ok() {
            let meta = fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                bail!("refusing to back up a symbolic link: {}", path.display());
            }
            let dest = dir2.join("content");
            if meta.is_dir() {
                let report = filesystem::copy_tree(&path, &dest)?;
                files = report.files;
                bytes = report.bytes;
                skipped = report.skipped_symlinks;
            } else {
                fs::copy(&path, &dest)?;
                files = 1;
                bytes = meta.len();
                is_file = true;
            }
            content_path = Some(dest);
        }
        let mut config_backups = Vec::new();
        for (i, cfg) in configs.iter().enumerate() {
            if cfg.is_file() {
                let name = cfg.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "config".into());
                let dest = dir2.join("config").join(format!("{i}-{name}"));
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::copy(cfg, &dest)?;
                config_backups.push(ConfigBackup { original: cfg.clone(), backup: Some(dest) });
            } else {
                config_backups.push(ConfigBackup { original: cfg.clone(), backup: None });
            }
        }
        Ok((content_path, is_file, files, bytes, skipped, config_backups))
    })
    .await??;
    let mut metadata = input.metadata;
    if let Some(obj) = metadata.as_object_mut() {
        obj.insert("content_is_file".into(), json!(is_file));
        obj.insert("content_path".into(), json!(content_path));
        if !skipped.is_empty() {
            obj.insert("skipped_symlinks".into(), json!(skipped));
        }
    }
    let ts = now_str();
    sqlx::query(
        "INSERT INTO backups (id, installation_id, operation_id, tool, original_path, backup_path, config_files, file_count, size_bytes,
            created_at, restorable, metadata)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?)",
    )
    .bind(&id)
    .bind(input.installation_id)
    .bind(input.operation_id)
    .bind(input.tool.map(|t| t.as_str()))
    .bind(input.path.display().to_string())
    .bind(dir.display().to_string())
    .bind(serde_json::to_string(&config_backups)?)
    .bind(files as i64)
    .bind(bytes as i64)
    .bind(&ts)
    .bind(metadata.to_string())
    .execute(&state.db)
    .await?;
    tracing::info!(backup = %id, path = %input.path.display(), files, "backup created");
    Ok(BackupRecord {
        id,
        installation_id: input.installation_id.map(String::from),
        operation_id: input.operation_id.map(String::from),
        tool: input.tool.map(|t| t.as_str().to_string()),
        original_path: input.path.to_path_buf(),
        content_path,
        content_is_file: is_file,
        config_files: config_backups,
        file_count: files as i64,
        size_bytes: bytes as i64,
        created_at: ts,
        restored_at: None,
        restorable: true,
        metadata,
    })
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> BackupRecord {
    let metadata: Value = serde_json::from_str(&r.get::<String, _>("metadata")).unwrap_or(json!({}));
    BackupRecord {
        id: r.get("id"),
        installation_id: r.get("installation_id"),
        operation_id: r.get("operation_id"),
        tool: r.get("tool"),
        original_path: PathBuf::from(r.get::<String, _>("original_path")),
        content_path: metadata.get("content_path").and_then(Value::as_str).map(PathBuf::from),
        content_is_file: metadata.get("content_is_file").and_then(Value::as_bool).unwrap_or(false),
        config_files: serde_json::from_str(&r.get::<String, _>("config_files")).unwrap_or_default(),
        file_count: r.get("file_count"),
        size_bytes: r.get("size_bytes"),
        created_at: r.get("created_at"),
        restored_at: r.get("restored_at"),
        restorable: r.get::<i64, _>("restorable") == 1,
        metadata,
    }
}

pub async fn get(state: &AppState, id: &str) -> sqlx::Result<Option<BackupRecord>> {
    let row = sqlx::query("SELECT * FROM backups WHERE id = ?").bind(id).fetch_optional(&state.db).await?;
    Ok(row.as_ref().map(from_row))
}

pub async fn list(state: &AppState, installation_id: Option<&str>) -> sqlx::Result<Vec<BackupRecord>> {
    let rows = match installation_id {
        Some(i) => {
            sqlx::query("SELECT * FROM backups WHERE installation_id = ? ORDER BY created_at DESC").bind(i).fetch_all(&state.db).await?
        }
        None => sqlx::query("SELECT * FROM backups ORDER BY created_at DESC LIMIT 500").fetch_all(&state.db).await?,
    };
    Ok(rows.iter().map(from_row).collect())
}

fn sibling(path: &Path, tag: &str) -> anyhow::Result<PathBuf> {
    let parent = path.parent().context("path has no parent")?;
    let name = path.file_name().context("path has no name")?.to_string_lossy();
    Ok(parent.join(format!(".ginhub-{tag}-{}-{}", name, &uuid::Uuid::new_v4().simple().to_string()[..8])))
}

/// Replaces `target` with the content at `source` (a directory or file)
/// using sibling temporary paths on the same filesystem.
pub fn swap_in(safe: &SafePaths, source: &Path, source_is_file: bool, target: &Path) -> anyhow::Result<()> {
    safe.check_writable(target, false)?;
    let parent = target.parent().context("target has no parent")?;
    fs::create_dir_all(parent)?;
    let staged = sibling(target, "new")?;
    if source_is_file {
        fs::copy(source, &staged)?;
    } else {
        filesystem::copy_tree(source, &staged)?;
    }
    let old = sibling(target, "old")?;
    let had_old = fs::symlink_metadata(target).is_ok();
    if had_old {
        fs::rename(target, &old).with_context(|| format!("cannot move {} aside", target.display()))?;
    }
    if let Err(e) = fs::rename(&staged, target) {
        if had_old {
            let _ = fs::rename(&old, target);
        }
        let _ = filesystem::remove_path(&staged);
        return Err(e).with_context(|| format!("cannot move new content into {}", target.display()));
    }
    if had_old {
        filesystem::remove_path(&old)?;
    }
    Ok(())
}

/// Restores a backup in place.
pub async fn restore(state: &AppState, id: &str) -> anyhow::Result<BackupRecord> {
    let Some(record) = get(state, id).await? else { bail!("backup not found") };
    if !record.restorable {
        bail!("this backup is no longer available");
    }
    let safe = state.safe.clone();
    let rec = record.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        if let Some(content) = &rec.content_path {
            if !content.exists() {
                bail!("backup files are missing from {}", content.display());
            }
            swap_in(&safe, content, rec.content_is_file, &rec.original_path)?;
        } else if rec.metadata.get("original_absent").and_then(Value::as_bool).unwrap_or(false) {
            // The operation created the path; restoring means removing it.
            if fs::symlink_metadata(&rec.original_path).is_ok() {
                safe.check_writable(&rec.original_path, false)?;
                filesystem::remove_path(&rec.original_path)?;
            }
        }
        for cfg in &rec.config_files {
            safe.check_writable(&cfg.original, false)?;
            match &cfg.backup {
                Some(b) => filesystem::atomic_write(&cfg.original, &fs::read(b)?)?,
                None => {
                    if cfg.original.is_file() {
                        fs::remove_file(&cfg.original)?;
                    }
                }
            }
        }
        Ok(())
    })
    .await??;
    sqlx::query("UPDATE backups SET restored_at = ? WHERE id = ?").bind(now_str()).bind(id).execute(&state.db).await?;
    tracing::info!(backup = id, path = %record.original_path.display(), "backup restored");
    Ok(record)
}

/// Deletes backup files older than `days` (rows stay, marked unrestorable).
pub async fn purge_older_than(state: &AppState, days: i64) -> anyhow::Result<usize> {
    let cutoff = crate::core::time::to_str(crate::core::time::now() - chrono::Duration::days(days));
    let rows = sqlx::query("SELECT id, backup_path FROM backups WHERE restorable = 1 AND created_at < ?")
        .bind(cutoff)
        .fetch_all(&state.db)
        .await?;
    let root = state.config.backups_dir();
    let mut n = 0;
    for r in rows {
        let path = PathBuf::from(r.get::<String, _>("backup_path"));
        if path.starts_with(&root) && path != root {
            let _ = filesystem::remove_path(&path);
        }
        sqlx::query("UPDATE backups SET restorable = 0 WHERE id = ?").bind(r.get::<String, _>("id")).execute(&state.db).await?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_in_replaces_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let target = root.join("skills/x");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("old.md"), "old").unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("SKILL.md"), "new").unwrap();
        let safe = SafePaths::new(vec![root.clone()]);
        swap_in(&safe, &src, false, &target).unwrap();
        assert!(target.join("SKILL.md").is_file());
        assert!(!target.join("old.md").exists());
        let leftovers: Vec<_> = fs::read_dir(root.join("skills")).unwrap().flatten().collect();
        assert_eq!(leftovers.len(), 1, "no temporary siblings left");
        // Outside the roots is refused.
        assert!(swap_in(&safe, &src, false, &tmp.path().join("elsewhere/x")).is_err());
    }
}
