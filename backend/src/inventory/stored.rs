//! Typed access to stored installation rows (used by the operation services).

// Dynamic SQL in this module joins only constant fragments and `?` placeholders; values are always bound.
use sqlx::AssertSqlSafe;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;
use sqlx::Row;

use crate::adapters::InstallationView;
use crate::core::{Format, InstallStatus, Kind, Origin, Scope, ToolId};
use crate::database::Db;

#[derive(Debug, Clone, Serialize)]
pub struct StoredInstallation {
    pub id: String,
    pub integration_id: String,
    pub tool: ToolId,
    pub kind: Kind,
    pub scope: Scope,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub project_path: Option<PathBuf>,
    pub path: PathBuf,
    pub tool_key: Option<String>,
    pub origin: Origin,
    pub format: Format,
    pub name: String,
    pub version: Option<String>,
    pub status: InstallStatus,
    pub read_only: bool,
    pub managed_by_hub: bool,
    pub source_url: Option<String>,
    pub source_ref: Option<String>,
    pub source_ref_kind: Option<String>,
    pub source_commit: Option<String>,
    pub source_subpath: Option<String>,
    pub pinned: bool,
    pub content_hash: Option<String>,
    pub locally_modified: Option<bool>,
    pub update_status: String,
    pub available_version: Option<String>,
    pub available_commit: Option<String>,
    pub update_summary: Value,
    pub missing: bool,
    pub metadata: Value,
}

impl StoredInstallation {
    pub fn view(&self) -> InstallationView {
        InstallationView {
            tool: self.tool,
            kind: self.kind,
            scope: self.scope,
            project_path: self.project_path.clone(),
            path: self.path.clone(),
            tool_key: self.tool_key.clone(),
            origin: self.origin,
            format: self.format,
            name: self.name.clone(),
            read_only: self.read_only,
            metadata: self.metadata.clone(),
        }
    }

    /// Recorded git tree hash of the package folder (skills CLI lock file).
    pub fn source_tree_hash(&self) -> Option<String> {
        self.metadata.get("source_tree_hash").and_then(Value::as_str).map(String::from)
    }

    pub fn label(&self) -> String {
        match (&self.scope, &self.project_name) {
            (Scope::Local, Some(p)) => format!("{} — {} ({})", self.name, self.tool.display_name(), p),
            _ => format!("{} — {} (global)", self.name, self.tool.display_name()),
        }
    }
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Option<StoredInstallation> {
    let json = |c: &str| r.get::<Option<String>, _>(c).and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    Some(StoredInstallation {
        id: r.get("id"),
        integration_id: r.get("integration_id"),
        tool: ToolId::parse(&r.get::<String, _>("tool"))?,
        kind: Kind::parse(&r.get::<String, _>("kind"))?,
        scope: Scope::parse(&r.get::<String, _>("scope"))?,
        project_id: r.get("project_id"),
        project_name: r.try_get("project_name").unwrap_or(None),
        project_path: r.get::<Option<String>, _>("project_path").map(PathBuf::from),
        path: PathBuf::from(r.get::<String, _>("path")),
        tool_key: r.get("tool_key"),
        origin: Origin::parse(&r.get::<String, _>("origin")).unwrap_or(Origin::User),
        format: Format::parse(&r.get::<String, _>("format"))?,
        name: r.get("name"),
        version: r.get("version"),
        status: InstallStatus::parse(&r.get::<String, _>("status")).unwrap_or(InstallStatus::Unknown),
        read_only: r.get::<i64, _>("read_only") == 1,
        managed_by_hub: r.get::<i64, _>("managed_by_hub") == 1,
        source_url: r.get("source_url"),
        source_ref: r.get("source_ref"),
        source_ref_kind: r.get("source_ref_kind"),
        source_commit: r.get("source_commit"),
        source_subpath: r.get("source_subpath"),
        pinned: r.get::<i64, _>("pinned") == 1,
        content_hash: r.get("content_hash"),
        locally_modified: r.get::<Option<i64>, _>("locally_modified").map(|v| v == 1),
        update_status: r.get("update_status"),
        available_version: r.get("available_version"),
        available_commit: r.get("available_commit"),
        update_summary: json("update_summary"),
        missing: r.get::<Option<String>, _>("missing_since").is_some(),
        metadata: json("metadata"),
    })
}

const SELECT: &str = "SELECT i.*, (SELECT name FROM projects p WHERE p.id = i.project_id) AS project_name FROM installations i";

pub async fn load(db: &Db, id: &str) -> sqlx::Result<Option<StoredInstallation>> {
    let row = sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE i.id = ?"))).bind(id).fetch_optional(db).await?;
    Ok(row.as_ref().and_then(from_row))
}

pub async fn load_many(db: &Db, ids: &[String]) -> sqlx::Result<Vec<StoredInstallation>> {
    let mut out = Vec::new();
    for id in ids {
        if let Some(i) = load(db, id).await? {
            out.push(i);
        }
    }
    Ok(out)
}

/// Installations (of any tool) that point at `path`.
pub async fn by_path(db: &Db, path: &str) -> sqlx::Result<Vec<StoredInstallation>> {
    let rows =
        sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE i.path = ? AND i.missing_since IS NULL"))).bind(path).fetch_all(db).await?;
    Ok(rows.iter().filter_map(from_row).collect())
}

/// `where_sql` must be a literal; values go in `binds`.
pub async fn query(db: &Db, where_sql: &'static str, binds: &[String]) -> sqlx::Result<Vec<StoredInstallation>> {
    let sql = format!("{SELECT} WHERE {where_sql}");
    let mut q = sqlx::query(AssertSqlSafe(sql));
    for b in binds {
        q = q.bind(b);
    }
    Ok(q.fetch_all(db).await?.iter().filter_map(from_row).collect())
}
