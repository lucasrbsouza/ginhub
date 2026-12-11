//! Projects explicitly authorized by the user for local-scope management.
//!
//! GinHub never scans the disk on its own: a project must be registered,
//! and it must live under one of the roots mounted into the container
//! (`GINHUB_PROJECT_ROOTS`).

use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::Row;

use crate::adapters::ProjectRef;
use crate::core::time::now_str;
use crate::database::Db;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_at: String,
    pub last_scanned_at: Option<String>,
    pub status: String,
    pub installations: i64,
    pub skills: i64,
    pub plugins: i64,
    pub updates_available: i64,
}

/// Folders that indicate a project uses one of the supported tools.
pub const MARKERS: &[&str] = &[".claude", ".agents", ".agent", "_agents", "_agent", ".opencode", ".codex"];

pub async fn list(db: &Db) -> sqlx::Result<Vec<Project>> {
    let rows = sqlx::query(
        "SELECT p.id, p.name, p.path, p.created_at, p.last_scanned_at, p.status,
            (SELECT COUNT(*) FROM installations i WHERE i.project_id = p.id AND i.missing_since IS NULL) AS n,
            (SELECT COUNT(*) FROM installations i WHERE i.project_id = p.id AND i.missing_since IS NULL AND i.kind = 'skill') AS s,
            (SELECT COUNT(*) FROM installations i WHERE i.project_id = p.id AND i.missing_since IS NULL AND i.kind = 'plugin') AS pl,
            (SELECT COUNT(*) FROM installations i WHERE i.project_id = p.id AND i.missing_since IS NULL AND i.update_status = 'available') AS u
         FROM projects p ORDER BY lower(p.name)",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| Project {
            id: r.get("id"),
            name: r.get("name"),
            path: r.get("path"),
            created_at: r.get("created_at"),
            last_scanned_at: r.get("last_scanned_at"),
            status: r.get("status"),
            installations: r.get("n"),
            skills: r.get("s"),
            plugins: r.get("pl"),
            updates_available: r.get("u"),
        })
        .collect())
}

pub async fn get(db: &Db, id: &str) -> sqlx::Result<Option<Project>> {
    Ok(list(db).await?.into_iter().find(|p| p.id == id))
}

/// Projects that currently exist on disk, for adapters.
pub async fn refs(db: &Db) -> sqlx::Result<Vec<ProjectRef>> {
    let rows = sqlx::query("SELECT id, path FROM projects WHERE status = 'ok'").fetch_all(db).await?;
    Ok(rows.iter().map(|r| ProjectRef { id: r.get("id"), path: PathBuf::from(r.get::<String, _>("path")) }).collect())
}

/// Validates a candidate project directory against the authorized roots.
pub fn validate_path(roots: &[PathBuf], raw: &str) -> AppResult<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::bad_request("path_required", "A project path is required."));
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(AppError::bad_request("path_not_absolute", "Use an absolute path."));
    }
    if roots.is_empty() {
        return Err(AppError::bad_request(
            "no_project_roots",
            "No project roots are configured. Set GINHUB_PROJECT_ROOTS and mount those folders into the container.",
        ));
    }
    let canonical = path.canonicalize().map_err(|_| {
        AppError::bad_request(
            "path_not_found",
            "The folder does not exist inside the container. Check that its parent root is listed in GINHUB_PROJECT_ROOTS and mounted.",
        )
    })?;
    if !canonical.is_dir() {
        return Err(AppError::bad_request("not_a_directory", "The path is not a folder."));
    }
    let inside = roots.iter().any(|root| root.canonicalize().map(|r| canonical.starts_with(&r)).unwrap_or(false));
    if !inside {
        return Err(AppError::bad_request_with(
            "outside_project_roots",
            "The folder is outside the authorized project roots.",
            serde_json::json!({ "roots": roots }),
        ));
    }
    Ok(canonical)
}

pub async fn add(state: &AppState, raw_path: &str, name: Option<&str>) -> AppResult<Project> {
    let path = validate_path(&state.config.project_roots, raw_path)?;
    let path_str = path.display().to_string();
    let name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| crate::sources::registry::truncate(n, 120))
        .unwrap_or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path_str.clone()));
    let id = uuid::Uuid::now_v7().to_string();
    let result = sqlx::query("INSERT INTO projects (id, name, path, created_at, status) VALUES (?, ?, ?, ?, 'ok')")
        .bind(&id)
        .bind(&name)
        .bind(&path_str)
        .bind(now_str())
        .execute(&state.db)
        .await;
    match result {
        Ok(_) => {}
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(AppError::conflict("project_exists", "This project is already registered."));
        }
        Err(e) => return Err(e.into()),
    }
    tracing::info!(project = %path_str, "project registered");
    get(&state.db, &id).await?.ok_or_else(|| AppError::Internal(anyhow::anyhow!("project vanished")))
}

pub async fn rename(state: &AppState, id: &str, name: &str) -> AppResult<Project> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::bad_request("name_required", "A name is required."));
    }
    let r = sqlx::query("UPDATE projects SET name = ? WHERE id = ?")
        .bind(crate::sources::registry::truncate(name, 120))
        .bind(id)
        .execute(&state.db)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("project".into()));
    }
    get(&state.db, id).await?.ok_or_else(|| AppError::NotFound("project".into()))
}

/// Stops monitoring a project. Files are not touched; its local
/// installations simply leave the inventory.
pub async fn remove(state: &AppState, id: &str) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM installations WHERE project_id = ?").bind(id).execute(&mut *tx).await?;
    let r = sqlx::query("DELETE FROM projects WHERE id = ?").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("project".into()));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub path: String,
    pub name: String,
    pub markers: Vec<String>,
}

/// Folders under the authorized roots (max depth 3) that contain a tool
/// marker folder and are not registered yet. Only the mounted roots are
/// inspected, and nothing is registered without the user's action.
pub fn suggestions(roots: &[PathBuf], registered: &[String]) -> Vec<Suggestion> {
    let mut out = Vec::new();
    for root in roots {
        let walker = walkdir::WalkDir::new(root).follow_links(false).max_depth(3).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            e.depth() == 0 || (!n.starts_with('.') && n != "node_modules" && n != "target" && n != "vendor")
        });
        for entry in walker.flatten() {
            if !entry.file_type().is_dir() {
                continue;
            }
            let dir = entry.path();
            let markers: Vec<String> = MARKERS.iter().filter(|m| dir.join(m).is_dir()).map(|m| m.to_string()).collect();
            if markers.is_empty() || (markers == [".claude"] && dir.join(".claude").join("projects").is_dir()) {
                continue; // skip the home folder itself
            }
            let path = dir.display().to_string();
            if registered.contains(&path) {
                continue;
            }
            out.push(Suggestion { name: dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path, markers });
            if out.len() >= 100 {
                return out;
            }
        }
    }
    out
}

/// Marks projects whose folder disappeared (or came back). Returns the
/// projects that just went missing.
pub async fn refresh_status(db: &Db) -> sqlx::Result<Vec<(String, String, String)>> {
    let rows = sqlx::query("SELECT id, name, path, status FROM projects").fetch_all(db).await?;
    let mut newly_missing = Vec::new();
    for r in rows {
        let id: String = r.get("id");
        let path: String = r.get("path");
        let status: String = r.get("status");
        let exists = Path::new(&path).is_dir();
        let new_status = if exists { "ok" } else { "missing" };
        if new_status != status {
            sqlx::query("UPDATE projects SET status = ? WHERE id = ?").bind(new_status).bind(&id).execute(db).await?;
            if new_status == "missing" {
                newly_missing.push((id, r.get("name"), path));
            }
        }
    }
    Ok(newly_missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_against_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("projects");
        std::fs::create_dir_all(root.join("app/.claude")).unwrap();
        std::fs::create_dir_all(tmp.path().join("elsewhere")).unwrap();
        let roots = vec![root.clone()];
        assert!(validate_path(&roots, root.join("app").to_str().unwrap()).is_ok());
        assert!(validate_path(&roots, tmp.path().join("elsewhere").to_str().unwrap()).is_err());
        assert!(validate_path(&roots, "relative/path").is_err());
        assert!(validate_path(&roots, root.join("app/../../elsewhere").to_str().unwrap()).is_err());
        assert!(validate_path(&roots, root.join("missing").to_str().unwrap()).is_err());
        let s = suggestions(&roots, &[]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].markers, vec![".claude".to_string()]);
        let s = suggestions(&roots, &[root.join("app").display().to_string()]);
        assert!(s.is_empty());
    }
}
