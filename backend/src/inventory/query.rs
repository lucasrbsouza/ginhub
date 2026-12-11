//! Read-side queries for the inventory (filters, pagination, summaries).

// Dynamic SQL in this module joins only constant fragments and `?` placeholders; values are always bound.
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::Row;

use crate::database::Db;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    pub q: Option<String>,
    pub tool: Option<String>,
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub project_id: Option<String>,
    pub status: Option<String>,
    /// available | pinned_newer | error | not_checkable | unknown | up_to_date | any
    pub update: Option<String>,
    pub origin: Option<String>,
    /// hub | external
    pub managed: Option<String>,
    /// duplicates | conflicts | modified | problems | unknown_source
    pub flag: Option<String>,
    pub integration_id: Option<String>,
    pub include_missing: Option<String>,
    /// name | updated | installed | first_seen | tools | updates
    pub sort: Option<String>,
    /// asc | desc
    pub order: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

impl Filter {
    fn include_missing(&self) -> bool {
        matches!(self.include_missing.as_deref(), Some("1" | "true" | "yes"))
    }

    fn page(&self) -> (i64, i64) {
        let size = self.page_size.unwrap_or(50).clamp(1, 500) as i64;
        let page = self.page.unwrap_or(1).max(1) as i64;
        (size, (page - 1) * size)
    }
}

fn csv(v: &Option<String>) -> Vec<String> {
    v.as_deref().map(|s| s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()).unwrap_or_default()
}

/// WHERE clause over `installations i` (+ binds).
fn installation_where(f: &Filter) -> (String, Vec<String>) {
    let mut w: Vec<String> = Vec::new();
    let mut b: Vec<String> = Vec::new();
    if !f.include_missing() {
        w.push("i.missing_since IS NULL".into());
    }
    let multi = |col: &str, values: Vec<String>, w: &mut Vec<String>, b: &mut Vec<String>| {
        if !values.is_empty() {
            w.push(format!("{col} IN ({})", vec!["?"; values.len()].join(",")));
            b.extend(values);
        }
    };
    multi("i.tool", csv(&f.tool), &mut w, &mut b);
    multi("i.kind", csv(&f.kind), &mut w, &mut b);
    multi("i.scope", csv(&f.scope), &mut w, &mut b);
    multi("i.project_id", csv(&f.project_id), &mut w, &mut b);
    multi("i.status", csv(&f.status), &mut w, &mut b);
    multi("i.origin", csv(&f.origin), &mut w, &mut b);
    multi("i.integration_id", csv(&f.integration_id), &mut w, &mut b);
    match f.update.as_deref() {
        Some("any") => w.push("i.update_status IN ('available','pinned_newer')".into()),
        Some(u) if !u.is_empty() => multi("i.update_status", csv(&f.update), &mut w, &mut b),
        _ => {}
    }
    match f.managed.as_deref() {
        Some("hub") => w.push("i.managed_by_hub = 1".into()),
        Some("external") => w.push("i.managed_by_hub = 0".into()),
        _ => {}
    }
    if let Some(q) = f.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        w.push(
            "(i.name LIKE ? OR i.description LIKE ? OR i.path LIKE ? OR i.tool_key LIKE ? OR i.source_url LIKE ?
              OR EXISTS (SELECT 1 FROM integrations gg WHERE gg.id = i.integration_id AND (gg.display_name LIKE ? OR gg.description LIKE ?)))"
                .into(),
        );
        let like = format!("%{}%", q.replace('%', "\\%"));
        for _ in 0..7 {
            b.push(like.clone());
        }
    }
    if w.is_empty() {
        w.push("1 = 1".into());
    }
    (w.join(" AND "), b)
}

const STATS_CTE: &str = "WITH stats AS (
    SELECT integration_id,
        COUNT(*) AS n,
        COUNT(DISTINCT tool) AS tools,
        COUNT(DISTINCT path) AS paths,
        COUNT(DISTINCT version) AS versions,
        COUNT(DISTINCT content_hash) AS contents,
        SUM(scope = 'global') AS globals,
        SUM(scope = 'local') AS locals,
        SUM(update_status = 'available') AS updates,
        SUM(update_status = 'pinned_newer') AS pinned_newer,
        SUM(status = 'problem') AS problems,
        SUM(status = 'active') AS active,
        SUM(status = 'disabled') AS disabled,
        SUM(locally_modified = 1) AS modified,
        SUM(source_url IS NULL) AS unknown_source,
        SUM(managed_by_hub) AS managed,
        MAX(last_modified_at) AS last_modified_at,
        MIN(installed_at) AS installed_at,
        group_concat(DISTINCT tool) AS tool_list
    FROM installations WHERE missing_since IS NULL GROUP BY integration_id)";

fn flag_where(flag: Option<&str>) -> &'static str {
    match flag {
        Some("duplicates") => "s.paths > 1 OR s.tools > 1",
        Some("conflicts") => "s.versions > 1 OR (s.globals > 0 AND s.locals > 0 AND s.contents > 1)",
        Some("modified") => "s.modified > 0",
        Some("problems") => "s.problems > 0",
        Some("unknown_source") => "s.unknown_source > 0",
        Some("updates") => "s.updates > 0",
        _ => "1 = 1",
    }
}

fn integration_order(f: &Filter) -> String {
    let dir = if f.order.as_deref() == Some("desc") { "DESC" } else { "ASC" };
    let flip = if dir == "ASC" { "DESC" } else { "ASC" };
    match f.sort.as_deref() {
        Some("updated") => format!("s.last_modified_at {flip}, lower(g.name)"),
        Some("installed") => format!("s.installed_at {dir} NULLS LAST, lower(g.name)"),
        Some("first_seen") => format!("g.first_seen_at {flip}, lower(g.name)"),
        Some("tools") => format!("s.tools {flip}, lower(g.name)"),
        Some("updates") => format!("s.updates {flip}, lower(g.name)"),
        _ => format!("lower(COALESCE(g.display_name, g.name)) {dir}"),
    }
}

fn integration_row(r: &sqlx::sqlite::SqliteRow) -> Value {
    let tools: Vec<String> = r.get::<Option<String>, _>("tool_list").map(|s| s.split(',').map(String::from).collect()).unwrap_or_default();
    let n = |c: &str| r.try_get::<i64, _>(c).unwrap_or(0);
    json!({
        "id": r.get::<String, _>("id"),
        "kind": r.get::<String, _>("kind"),
        "name": r.get::<String, _>("name"),
        "display_name": r.get::<Option<String>, _>("display_name"),
        "description": r.get::<Option<String>, _>("description"),
        "homepage": r.get::<Option<String>, _>("homepage"),
        "license": r.get::<Option<String>, _>("license"),
        "source_url": r.get::<Option<String>, _>("source_url"),
        "first_seen_at": r.get::<String, _>("first_seen_at"),
        "tools": tools,
        "stats": {
            "installations": n("n"), "tools": n("tools"), "paths": n("paths"), "versions": n("versions"),
            "globals": n("globals"), "locals": n("locals"), "updates": n("updates"), "pinned_newer": n("pinned_newer"),
            "problems": n("problems"), "active": n("active"), "disabled": n("disabled"), "modified": n("modified"),
            "unknown_source": n("unknown_source"), "managed": n("managed"),
        },
        "flags": {
            "duplicate": n("paths") > 1 || n("tools") > 1,
            "version_conflict": n("versions") > 1 || (n("globals") > 0 && n("locals") > 0 && n("contents") > 1),
            "modified": n("modified") > 0,
            "problem": n("problems") > 0,
            "unknown_source": n("unknown_source") > 0,
            "update_available": n("updates") > 0,
        },
        "last_modified_at": r.get::<Option<String>, _>("last_modified_at"),
        "installed_at": r.get::<Option<String>, _>("installed_at"),
    })
}

pub fn installation_row(r: &sqlx::sqlite::SqliteRow) -> Value {
    let parse = |c: &str| r.get::<Option<String>, _>(c).and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    json!({
        "id": r.get::<String, _>("id"),
        "integration_id": r.get::<String, _>("integration_id"),
        "tool": r.get::<String, _>("tool"),
        "kind": r.get::<String, _>("kind"),
        "scope": r.get::<String, _>("scope"),
        "project_id": r.get::<Option<String>, _>("project_id"),
        "project_name": r.try_get::<Option<String>, _>("project_name").unwrap_or(None),
        "project_path": r.get::<Option<String>, _>("project_path"),
        "path": r.get::<String, _>("path"),
        "tool_key": r.get::<Option<String>, _>("tool_key"),
        "origin": r.get::<String, _>("origin"),
        "format": r.get::<String, _>("format"),
        "name": r.get::<String, _>("name"),
        "description": r.get::<Option<String>, _>("description"),
        "version": r.get::<Option<String>, _>("version"),
        "version_source": r.get::<Option<String>, _>("version_source"),
        "status": r.get::<String, _>("status"),
        "status_detail": r.get::<Option<String>, _>("status_detail"),
        "read_only": r.get::<i64, _>("read_only") == 1,
        "managed_by_hub": r.get::<i64, _>("managed_by_hub") == 1,
        "source": {
            "url": r.get::<Option<String>, _>("source_url"),
            "ref": r.get::<Option<String>, _>("source_ref"),
            "ref_kind": r.get::<Option<String>, _>("source_ref_kind"),
            "commit": r.get::<Option<String>, _>("source_commit"),
            "subpath": r.get::<Option<String>, _>("source_subpath"),
            "evidence": r.get::<Option<String>, _>("source_evidence"),
        },
        "pinned": r.get::<i64, _>("pinned") == 1,
        "installed_at": r.get::<Option<String>, _>("installed_at"),
        "installed_at_confidence": r.get::<String, _>("installed_at_confidence"),
        "installed_at_source": r.get::<Option<String>, _>("installed_at_source"),
        "first_seen_at": r.get::<String, _>("first_seen_at"),
        "last_seen_at": r.get::<String, _>("last_seen_at"),
        "last_modified_at": r.get::<Option<String>, _>("last_modified_at"),
        "content_hash": r.get::<Option<String>, _>("content_hash"),
        "locally_modified": r.get::<Option<i64>, _>("locally_modified").map(|v| v == 1),
        "update": {
            "status": r.get::<String, _>("update_status"),
            "available_version": r.get::<Option<String>, _>("available_version"),
            "available_commit": r.get::<Option<String>, _>("available_commit"),
            "summary": parse("update_summary"),
            "checked_at": r.get::<Option<String>, _>("update_checked_at"),
            "error": r.get::<Option<String>, _>("update_error"),
        },
        "missing_since": r.get::<Option<String>, _>("missing_since"),
        "metadata": parse("metadata"),
    })
}

const INSTALLATION_SELECT: &str =
    "SELECT i.*, (SELECT name FROM projects p WHERE p.id = i.project_id) AS project_name FROM installations i";

pub async fn list_integrations(db: &Db, f: &Filter) -> sqlx::Result<(Vec<Value>, i64)> {
    let (iw, ib) = installation_where(f);
    let flag = flag_where(f.flag.as_deref());
    let base = format!(
        "{STATS_CTE} SELECT g.*, s.* FROM integrations g JOIN stats s ON s.integration_id = g.id
         WHERE g.id IN (SELECT i.integration_id FROM installations i WHERE {iw}) AND ({flag})"
    );
    let count_sql = format!("SELECT COUNT(*) FROM ({base})");
    let mut cq = sqlx::query_scalar::<_, i64>(AssertSqlSafe(count_sql));
    for b in &ib {
        cq = cq.bind(b);
    }
    let total = cq.fetch_one(db).await?;
    let (limit, offset) = f.page();
    let sql = format!("{base} ORDER BY {} LIMIT ? OFFSET ?", integration_order(f));
    let mut q = sqlx::query(AssertSqlSafe(sql));
    for b in &ib {
        q = q.bind(b);
    }
    let rows = q.bind(limit).bind(offset).fetch_all(db).await?;
    let mut items: Vec<Value> = rows.iter().map(integration_row).collect();

    // Nest the installations of this page.
    let ids: Vec<String> = items.iter().filter_map(|v| v["id"].as_str().map(String::from)).collect();
    if !ids.is_empty() {
        let sql = format!(
            "{INSTALLATION_SELECT} WHERE i.integration_id IN ({}) AND i.missing_since IS NULL ORDER BY i.tool, i.scope, i.path",
            vec!["?"; ids.len()].join(",")
        );
        let mut q = sqlx::query(AssertSqlSafe(sql));
        for id in &ids {
            q = q.bind(id);
        }
        let inst = q.fetch_all(db).await?;
        for item in items.iter_mut() {
            let id = item["id"].as_str().unwrap_or_default().to_string();
            let nested: Vec<Value> = inst.iter().filter(|r| r.get::<String, _>("integration_id") == id).map(installation_row).collect();
            item["installations"] = Value::Array(nested);
        }
    }
    Ok((items, total))
}

pub async fn list_installations(db: &Db, f: &Filter) -> sqlx::Result<(Vec<Value>, i64)> {
    let (iw, ib) = installation_where(f);
    let count_sql = format!("SELECT COUNT(*) FROM installations i WHERE {iw}");
    let mut cq = sqlx::query_scalar::<_, i64>(AssertSqlSafe(count_sql));
    for b in &ib {
        cq = cq.bind(b);
    }
    let total = cq.fetch_one(db).await?;
    let dir = if f.order.as_deref() == Some("desc") { "DESC" } else { "ASC" };
    let order = match f.sort.as_deref() {
        Some("updated") => "i.last_modified_at DESC".to_string(),
        Some("installed") => format!("i.installed_at {dir} NULLS LAST"),
        Some("first_seen") => "i.first_seen_at DESC".to_string(),
        Some("tool") => format!("i.tool {dir}, lower(i.name)"),
        _ => format!("lower(i.name) {dir}, i.tool"),
    };
    let (limit, offset) = f.page();
    let sql = format!("{INSTALLATION_SELECT} WHERE {iw} ORDER BY {order} LIMIT ? OFFSET ?");
    let mut q = sqlx::query(AssertSqlSafe(sql));
    for b in &ib {
        q = q.bind(b);
    }
    let rows = q.bind(limit).bind(offset).fetch_all(db).await?;
    Ok((rows.iter().map(installation_row).collect(), total))
}

pub async fn installation(db: &Db, id: &str) -> sqlx::Result<Option<Value>> {
    let row = sqlx::query(AssertSqlSafe(format!("{INSTALLATION_SELECT} WHERE i.id = ?"))).bind(id).fetch_optional(db).await?;
    Ok(row.as_ref().map(installation_row))
}

pub async fn installations_of(db: &Db, integration_id: &str) -> sqlx::Result<Vec<Value>> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "{INSTALLATION_SELECT} WHERE i.integration_id = ? ORDER BY i.missing_since IS NOT NULL, i.tool, i.scope, i.path"
    )))
    .bind(integration_id)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(installation_row).collect())
}

pub async fn integration(db: &Db, id: &str) -> sqlx::Result<Option<Value>> {
    let sql = format!("{} SELECT g.*, s.* FROM integrations g LEFT JOIN stats s ON s.integration_id = g.id WHERE g.id = ?", STATS_CTE);
    let Some(row) = sqlx::query(AssertSqlSafe(sql)).bind(id).fetch_optional(db).await? else { return Ok(None) };
    let mut v = integration_row(&row);
    v["installations"] = Value::Array(installations_of(db, id).await?);
    v["compatibility"] = Value::Array(compatibility(db, id).await?);
    Ok(Some(v))
}

pub async fn compatibility(db: &Db, integration_id: &str) -> sqlx::Result<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT tool, status, details, evidence, evaluated_at, origin FROM compatibility WHERE integration_id = ? ORDER BY tool",
    )
    .bind(integration_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            json!({
                "tool": r.get::<String, _>("tool"),
                "status": r.get::<String, _>("status"),
                "details": serde_json::from_str::<Value>(&r.get::<String, _>("details")).unwrap_or(Value::Null),
                "evidence": serde_json::from_str::<Value>(&r.get::<String, _>("evidence")).unwrap_or(Value::Null),
                "evaluated_at": r.get::<String, _>("evaluated_at"),
                "origin": r.get::<String, _>("origin"),
            })
        })
        .collect())
}

/// Compatibility matrix for many integrations at once (Inventory "matrix" view).
pub async fn matrix(db: &Db, f: &Filter) -> sqlx::Result<(Vec<Value>, i64)> {
    let (mut items, total) = list_integrations(db, f).await?;
    let ids: Vec<String> = items.iter().filter_map(|v| v["id"].as_str().map(String::from)).collect();
    if ids.is_empty() {
        return Ok((items, total));
    }
    let sql = format!(
        "SELECT integration_id, tool, status, origin FROM compatibility WHERE integration_id IN ({})",
        vec!["?"; ids.len()].join(",")
    );
    let mut q = sqlx::query(AssertSqlSafe(sql));
    for id in &ids {
        q = q.bind(id);
    }
    let rows = q.fetch_all(db).await?;
    for item in items.iter_mut() {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        let mut m = serde_json::Map::new();
        for r in rows.iter().filter(|r| r.get::<String, _>(0) == id) {
            m.insert(r.get::<String, _>(1), json!({ "status": r.get::<String, _>(2), "origin": r.get::<String, _>(3) }));
        }
        item["compatibility"] = Value::Object(m);
        item.as_object_mut().map(|o| o.remove("installations"));
    }
    Ok((items, total))
}

/// Dashboard numbers.
pub async fn summary(db: &Db) -> sqlx::Result<Value> {
    let one = |sql: &'static str| async move { sqlx::query_scalar::<_, i64>(sql).fetch_one(db).await };
    let integrations = one("SELECT COUNT(DISTINCT integration_id) FROM installations WHERE missing_since IS NULL").await?;
    let skills = one("SELECT COUNT(DISTINCT integration_id) FROM installations WHERE missing_since IS NULL AND kind = 'skill'").await?;
    let plugins = one("SELECT COUNT(DISTINCT integration_id) FROM installations WHERE missing_since IS NULL AND kind = 'plugin'").await?;
    let installations = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL").await?;
    let global = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND scope = 'global'").await?;
    let local = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND scope = 'local'").await?;
    let updates = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND update_status = 'available'").await?;
    let pinned_newer = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND update_status = 'pinned_newer'").await?;
    let update_errors = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND update_status = 'error'").await?;
    let problems = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND status = 'problem'").await?;
    let modified = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND locally_modified = 1").await?;
    let unknown_source = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND source_url IS NULL").await?;
    let missing = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NOT NULL").await?;
    let managed = one("SELECT COUNT(*) FROM installations WHERE missing_since IS NULL AND managed_by_hub = 1").await?;
    let duplicates =
        one("SELECT COUNT(*) FROM (SELECT integration_id FROM installations WHERE missing_since IS NULL GROUP BY integration_id
         HAVING COUNT(DISTINCT path) > 1 OR COUNT(DISTINCT tool) > 1)")
        .await?;
    let version_conflicts =
        one("SELECT COUNT(*) FROM (SELECT integration_id FROM installations WHERE missing_since IS NULL GROUP BY integration_id
         HAVING COUNT(DISTINCT version) > 1)")
        .await?;
    let projects = one("SELECT COUNT(*) FROM projects").await?;
    let projects_missing = one("SELECT COUNT(*) FROM projects WHERE status != 'ok'").await?;
    let tool_updates = one("SELECT COUNT(*) FROM tools WHERE detected = 1 AND update_available = 1").await?;
    let by_tool_rows = sqlx::query(
        "SELECT tool, SUM(kind = 'skill'), SUM(kind = 'plugin'), SUM(scope = 'global'), SUM(scope = 'local'), SUM(update_status = 'available'),
                SUM(status = 'problem'), SUM(status = 'disabled')
         FROM installations WHERE missing_since IS NULL GROUP BY tool",
    )
    .fetch_all(db)
    .await?;
    let by_tool: Vec<Value> = by_tool_rows
        .iter()
        .map(|r| {
            json!({
                "tool": r.get::<String, _>(0), "skills": r.get::<i64, _>(1), "plugins": r.get::<i64, _>(2),
                "global": r.get::<i64, _>(3), "local": r.get::<i64, _>(4), "updates": r.get::<i64, _>(5),
                "problems": r.get::<i64, _>(6), "disabled": r.get::<i64, _>(7),
            })
        })
        .collect();
    Ok(json!({
        "integrations": integrations, "skills": skills, "plugins": plugins,
        "installations": installations, "global": global, "local": local,
        "updates_available": updates, "pinned_newer": pinned_newer, "update_errors": update_errors,
        "problems": problems, "locally_modified": modified, "unknown_source": unknown_source, "missing": missing,
        "managed_by_hub": managed, "duplicates": duplicates, "version_conflicts": version_conflicts,
        "projects": projects, "projects_missing": projects_missing, "tool_updates": tool_updates,
        "by_tool": by_tool,
    }))
}

/// Facet counts for filter menus.
pub async fn facets(db: &Db) -> sqlx::Result<Value> {
    let mut out = serde_json::Map::new();
    for col in ["tool", "kind", "scope", "status", "origin", "update_status"] {
        let rows =
            sqlx::query(AssertSqlSafe(format!("SELECT {col}, COUNT(*) FROM installations WHERE missing_since IS NULL GROUP BY {col}")))
                .fetch_all(db)
                .await?;
        let mut m = serde_json::Map::new();
        for r in rows {
            m.insert(r.get::<String, _>(0), json!(r.get::<i64, _>(1)));
        }
        out.insert(col.to_string(), Value::Object(m));
    }
    Ok(Value::Object(out))
}
