//! Inventory: reconciles what the adapters find on disk with the database,
//! detects changes (new, disappeared, broken, locally modified, global/local
//! conflicts) and keeps the compatibility matrix current.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;

use crate::adapters::{AdapterContext, AdapterRef, DiscoveredInstallation, DiscoveryProblem, ProjectRef, ToolDetection};
use crate::analysis::{self, PackageCandidate, PackageFeatures};
use crate::compatibility::{self, ExtraEvidence};
use crate::core::time::{self, now_str};
use crate::core::{CompatStatus, Format, InstallStatus, Kind, NotificationCategory, Priority, RefKind, Scope, ToolId, normalize_name};
use crate::database::{Db, get_setting, set_setting};
use crate::events::HubEvent;
use crate::filesystem;
use crate::notifications::{self, NewNotification};
use crate::projects;
use crate::state::AppState;

pub mod query;
pub mod stored;

/// A package GinHub installed (proof of ownership + baseline).
#[derive(Debug, Clone, Serialize)]
pub struct ManagedPackage {
    pub path: String,
    pub kind: String,
    pub format: String,
    pub name: String,
    pub source_url: String,
    pub source_ref: Option<String>,
    pub source_ref_kind: String,
    pub source_commit: String,
    pub source_subpath: Option<String>,
    pub pinned: bool,
    pub installed_at: String,
    pub updated_at: String,
    pub baseline_hash: String,
    pub files: BTreeMap<String, String>,
    pub adopted: bool,
}

pub async fn load_managed(db: &Db) -> sqlx::Result<HashMap<String, ManagedPackage>> {
    let rows = sqlx::query("SELECT * FROM managed_packages").fetch_all(db).await?;
    Ok(rows
        .iter()
        .map(|r| {
            let m = managed_from_row(r);
            (m.path.clone(), m)
        })
        .collect())
}

pub async fn managed_for(db: &Db, path: &str) -> sqlx::Result<Option<ManagedPackage>> {
    let row = sqlx::query("SELECT * FROM managed_packages WHERE path = ?").bind(path).fetch_optional(db).await?;
    Ok(row.as_ref().map(managed_from_row))
}

fn managed_from_row(r: &sqlx::sqlite::SqliteRow) -> ManagedPackage {
    ManagedPackage {
        path: r.get("path"),
        kind: r.get("kind"),
        format: r.get("format"),
        name: r.get("name"),
        source_url: r.get("source_url"),
        source_ref: r.get("source_ref"),
        source_ref_kind: r.get("source_ref_kind"),
        source_commit: r.get("source_commit"),
        source_subpath: r.get("source_subpath"),
        pinned: r.get::<i64, _>("pinned") == 1,
        installed_at: r.get("installed_at"),
        updated_at: r.get("updated_at"),
        baseline_hash: r.get("baseline_hash"),
        files: serde_json::from_str(&r.get::<String, _>("files")).unwrap_or_default(),
        adopted: r.get::<i64, _>("adopted") == 1,
    }
}

/// Content fingerprint of an installation folder or file.
pub fn fingerprint(path: &Path) -> Option<(String, BTreeMap<String, String>)> {
    if path.is_dir() {
        let m = filesystem::manifest(path).ok()?;
        let files = m.files.iter().map(|(k, v)| (k.clone(), v.sha256.clone())).collect();
        Some((m.combined_hash(), files))
    } else if path.is_file() {
        let (hash, _) = filesystem::sha256_file(path).ok()?;
        let name = path.file_name()?.to_string_lossy().into_owned();
        let mut files = BTreeMap::new();
        files.insert(name, hash.clone());
        Some((hash, files))
    } else {
        None
    }
}

/// Differences between a baseline and the current files.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct FileDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
}

impl FileDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.modified.is_empty()
    }

    pub fn between(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Self {
        let mut d = FileDiff::default();
        for (k, v) in new {
            match old.get(k) {
                None => d.added.push(k.clone()),
                Some(o) if o != v => d.modified.push(k.clone()),
                _ => {}
            }
        }
        for k in old.keys() {
            if !new.contains_key(k) {
                d.removed.push(k.clone());
            }
        }
        d
    }

    pub fn all(&self) -> Vec<String> {
        let mut v: Vec<String> = self.added.iter().chain(&self.removed).chain(&self.modified).cloned().collect();
        v.sort();
        v
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ScanSummary {
    pub trigger: String,
    pub first_scan: bool,
    pub tools_detected: usize,
    pub installations: usize,
    pub new: usize,
    pub disappeared: usize,
    pub problems: usize,
    pub config_problems: usize,
    pub compatibility_evaluated: usize,
    pub duration_ms: u128,
}

struct Found {
    d: DiscoveredInstallation,
    content_hash: Option<String>,
    local_changes: Option<FileDiff>,
}

struct BlockingOut {
    detections: Vec<ToolDetection>,
    found: Vec<Found>,
    problems: Vec<DiscoveryProblem>,
}

fn discover_blocking(
    adapters: Vec<AdapterRef>,
    ctx: AdapterContext,
    projects: Vec<ProjectRef>,
    managed: HashMap<String, BTreeMap<String, String>>,
    cached: HashMap<String, (Option<String>, String)>,
) -> BlockingOut {
    let mut detections = Vec::new();
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut hashes: HashMap<PathBuf, Option<(String, BTreeMap<String, String>)>> = HashMap::new();
    for adapter in &adapters {
        detections.push(adapter.detect(&ctx));
        let result = adapter.discover(&ctx, &projects);
        problems.extend(result.problems);
        for d in result.installations {
            let key = d.path.display().to_string();
            let is_managed = managed.contains_key(&key);
            // Hash skills (small) and every GinHub-managed package.
            let want_hash = is_managed || (d.kind == Kind::Skill && d.path.is_dir());
            let mut content_hash = None;
            let mut local_changes = None;
            if want_hash {
                let mtime = d.last_modified_at.map(time::to_str);
                let reuse = cached.get(&key).filter(|(m, _)| *m == mtime && !is_managed).map(|(_, h)| h.clone());
                if let Some(h) = reuse {
                    content_hash = Some(h);
                } else {
                    let fp = hashes.entry(d.path.clone()).or_insert_with(|| fingerprint(&d.path)).clone();
                    if let Some((hash, files)) = fp {
                        if let Some(baseline) = managed.get(&key) {
                            local_changes = Some(FileDiff::between(baseline, &files));
                        }
                        content_hash = Some(hash);
                    }
                }
            }
            found.push(Found { d, content_hash, local_changes });
        }
    }
    BlockingOut { detections, found, problems }
}

fn short_hash(s: &str) -> String {
    use sha2::Digest;
    hex::encode(&sha2::Sha256::digest(s.as_bytes())[..6])
}

/// Emits notifications, collapsing them into one aggregate when there are
/// more than `cap` (e.g. a mount disappeared and everything vanished).
async fn emit_capped(state: &AppState, items: Vec<NewNotification>, cap: usize, aggregate: impl FnOnce(usize) -> NewNotification) {
    if items.len() > cap {
        notifications::emit_logged(state, aggregate(items.len())).await;
    } else {
        for n in items {
            notifications::emit_logged(state, n).await;
        }
    }
}

const FIRST_SCAN_KEY: &str = "inventory_initialized";

/// Full inventory scan. Serialized by `scan_lock`.
pub async fn scan(state: &AppState, trigger: &str) -> anyhow::Result<ScanSummary> {
    let _guard = state.scan_lock.lock().await;
    let started = std::time::Instant::now();
    let db = &state.db;
    let first_scan = !get_setting::<bool>(db, FIRST_SCAN_KEY).await?.unwrap_or(false);
    let mut summary = ScanSummary { trigger: trigger.into(), first_scan, ..Default::default() };

    // Projects that vanished.
    for (id, name, path) in projects::refresh_status(db).await? {
        notifications::emit_logged(
            state,
            NewNotification::new(
                "monitored_dir_missing",
                NotificationCategory::Projects,
                Priority::High,
                format!("project_missing:{id}:{}", now_str()),
            )
            .params(json!({ "path": path, "project": name }))
            .project(Some(id.clone()))
            .source("Filesystem", None)
            .action("view_project", Some(format!("/projects?id={id}")), None),
        )
        .await;
    }
    let project_refs = projects::refs(db).await?;
    let project_ids: HashMap<PathBuf, String> = project_refs.iter().map(|p| (p.path.clone(), p.id.clone())).collect();
    let missing_projects: HashSet<String> =
        sqlx::query_scalar::<_, String>("SELECT id FROM projects WHERE status != 'ok'").fetch_all(db).await?.into_iter().collect();

    let managed = load_managed(db).await?;
    let managed_files: HashMap<String, BTreeMap<String, String>> = managed.iter().map(|(k, v)| (k.clone(), v.files.clone())).collect();

    let existing_rows = sqlx::query(
        "SELECT id, natural_key, name, tool, path, project_id, missing_since, status, status_detail, locally_modified, content_hash, last_modified_at
         FROM installations",
    )
    .fetch_all(db)
    .await?;
    struct Existing {
        id: String,
        name: String,
        tool: String,
        path: String,
        project_id: Option<String>,
        missing_since: Option<String>,
        status: String,
        locally_modified: Option<i64>,
    }
    let mut existing: HashMap<String, Existing> = HashMap::new();
    let mut cached: HashMap<String, (Option<String>, String)> = HashMap::new();
    for r in &existing_rows {
        let path: String = r.get("path");
        if let Some(h) = r.get::<Option<String>, _>("content_hash") {
            cached.insert(path.clone(), (r.get("last_modified_at"), h));
        }
        existing.insert(
            r.get("natural_key"),
            Existing {
                id: r.get("id"),
                name: r.get("name"),
                tool: r.get("tool"),
                path,
                project_id: r.get("project_id"),
                missing_since: r.get("missing_since"),
                status: r.get("status"),
                locally_modified: r.get("locally_modified"),
            },
        );
    }
    let previous_tools: HashMap<String, Value> = sqlx::query("SELECT id, config_dirs FROM tools")
        .fetch_all(db)
        .await?
        .iter()
        .map(|r| (r.get::<String, _>(0), serde_json::from_str(&r.get::<String, _>(1)).unwrap_or(Value::Null)))
        .collect();

    let ctx = state.adapter_context();
    let adapters = state.adapters.clone();
    let refs = project_refs.clone();
    let out = tokio::task::spawn_blocking(move || discover_blocking(adapters, ctx, refs, managed_files, cached)).await?;

    let ts = now_str();
    let mut pending: Vec<NewNotification> = Vec::new();
    let mut found_notes = Vec::new();
    let mut gone_notes = Vec::new();
    let mut problem_notes = Vec::new();

    // Tools.
    for det in &out.detections {
        if det.detected {
            summary.tools_detected += 1;
        }
        let dirs = serde_json::to_value(&det.config_dirs)?;
        if let Some(prev) = previous_tools.get(det.tool.as_str()).and_then(Value::as_array) {
            for p in prev {
                let existed = p.get("exists").and_then(Value::as_bool).unwrap_or(false);
                let path = p.get("path").and_then(Value::as_str).unwrap_or_default();
                let now_exists = det.config_dirs.iter().any(|d| d.path.display().to_string() == path && d.exists);
                if existed && !now_exists {
                    pending.push(
                        NewNotification::new(
                            "monitored_dir_missing",
                            NotificationCategory::Tools,
                            Priority::High,
                            format!("tooldir_missing:{path}:{ts}"),
                        )
                        .params(json!({ "path": path, "tool": det.tool.as_str() }))
                        .tool(det.tool)
                        .source("Filesystem", None)
                        .action("view_tool", Some(format!("/tools/{}", det.tool)), None),
                    );
                }
            }
        }
        sqlx::query(
            "INSERT INTO tools (id, detected, installed_version, version_source, version_detected_at, config_dirs, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET detected = excluded.detected, installed_version = excluded.installed_version,
                version_source = excluded.version_source,
                version_detected_at = CASE WHEN tools.installed_version IS excluded.installed_version THEN tools.version_detected_at ELSE excluded.version_detected_at END,
                config_dirs = excluded.config_dirs, updated_at = excluded.updated_at",
        )
        .bind(det.tool.as_str())
        .bind(det.detected as i64)
        .bind(&det.version)
        .bind(&det.version_source)
        .bind(&ts)
        .bind(dirs.to_string())
        .bind(&ts)
        .execute(db)
        .await?;
    }

    // Configuration problems.
    summary.config_problems = out.problems.len();
    for p in &out.problems {
        pending.push(
            NewNotification::new(
                "config_invalid",
                NotificationCategory::Tools,
                Priority::High,
                format!("config_invalid:{}:{}:{}", p.tool, p.file.display(), short_hash(&p.message)),
            )
            .persistent()
            .params(json!({ "tool": p.tool.as_str(), "file": p.file.display().to_string(), "error": p.message }))
            .tool(p.tool)
            .source(p.file.display().to_string(), None)
            .action("view_tool", Some(format!("/tools/{}", p.tool)), None),
        );
    }

    // Installations.
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut tx = db.begin().await?;
    for f in &out.found {
        let d = &f.d;
        let key = d.natural_key();
        if !seen_keys.insert(key.clone()) {
            continue;
        }
        let path_str = d.path.display().to_string();
        let identity = format!("{}:{}", d.kind, normalize_name(&d.name));
        let managed_pkg = managed.get(&path_str);
        let source_url = managed_pkg.map(|m| m.source_url.clone()).or_else(|| d.source.as_ref().map(|s| s.url.clone()));
        let integration_id: String = sqlx::query_scalar(
            "INSERT INTO integrations (id, identity, kind, name, display_name, description, homepage, license, source_url, first_seen_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(identity) DO UPDATE SET
                display_name = COALESCE(excluded.display_name, integrations.display_name),
                description = COALESCE(excluded.description, integrations.description),
                homepage = COALESCE(excluded.homepage, integrations.homepage),
                license = COALESCE(excluded.license, integrations.license),
                source_url = COALESCE(integrations.source_url, excluded.source_url),
                updated_at = excluded.updated_at
             RETURNING id",
        )
        .bind(uuid::Uuid::now_v7().to_string())
        .bind(&identity)
        .bind(d.kind.as_str())
        .bind(&d.name)
        .bind(&d.display_name)
        .bind(&d.description)
        .bind(&d.homepage)
        .bind(&d.license)
        .bind(&source_url)
        .bind(&ts)
        .bind(&ts)
        .fetch_one(&mut *tx)
        .await?;

        let project_id = d.project_path.as_ref().and_then(|p| project_ids.get(p).cloned());
        let (src_ref, src_ref_kind, src_commit, src_subpath, src_evidence, pinned) = match managed_pkg {
            Some(m) => (
                m.source_ref.clone(),
                Some(m.source_ref_kind.clone()),
                Some(m.source_commit.clone()),
                m.source_subpath.clone(),
                Some("Recorded by GinHub when it installed this package".to_string()),
                m.pinned,
            ),
            None => match &d.source {
                Some(s) => (
                    s.ref_name.clone(),
                    s.ref_kind.map(|k| k.as_str().to_string()),
                    s.commit.clone(),
                    s.subpath.clone(),
                    Some(s.evidence.clone()),
                    matches!(s.ref_kind, Some(RefKind::Tag | RefKind::Commit)),
                ),
                None => (None, None, None, None, None, false),
            },
        };
        let (installed_at, confidence, installed_src) = match managed_pkg {
            Some(m) if !m.adopted => (Some(m.installed_at.clone()), "proven", Some("Recorded by GinHub at installation".to_string())),
            _ => (d.installed_at.map(time::to_str), d.installed_at_confidence.as_str(), d.installed_at_source.clone()),
        };
        let locally_modified: Option<i64> = f.local_changes.as_ref().map(|c| (!c.is_empty()) as i64);
        let baseline = managed_pkg.map(|m| m.baseline_hash.clone());
        let mut metadata = d.metadata.clone();
        if let (Some(obj), Some(changes)) = (metadata.as_object_mut(), &f.local_changes) {
            obj.insert("local_changes".into(), serde_json::to_value(changes)?);
        }
        if let (Some(obj), Some(tree)) = (metadata.as_object_mut(), d.source.as_ref().and_then(|s| s.tree_hash.clone())) {
            obj.insert("source_tree_hash".into(), Value::String(tree));
        }
        let origin = if managed_pkg.is_some_and(|m| !m.adopted) { "hub" } else { d.origin.as_str() };
        let new_id = uuid::Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO installations (id, natural_key, integration_id, tool, kind, scope, project_id, project_path, path, tool_key, origin,
                format, name, description, version, version_source, status, status_detail, read_only, managed_by_hub, source_url, source_ref,
                source_ref_kind, source_commit, source_subpath, source_evidence, pinned, installed_at, installed_at_confidence,
                installed_at_source, first_seen_at, last_seen_at, last_modified_at, content_hash, baseline_hash, locally_modified, metadata)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(natural_key) DO UPDATE SET
                integration_id = excluded.integration_id, project_id = excluded.project_id, origin = excluded.origin,
                format = excluded.format, name = excluded.name, description = excluded.description,
                update_status = CASE WHEN installations.version IS NOT excluded.version
                                       OR installations.source_commit IS NOT excluded.source_commit
                                     THEN 'unknown' ELSE installations.update_status END,
                version = excluded.version, version_source = excluded.version_source, status = excluded.status,
                status_detail = excluded.status_detail, read_only = excluded.read_only, managed_by_hub = excluded.managed_by_hub,
                source_url = excluded.source_url, source_ref = excluded.source_ref, source_ref_kind = excluded.source_ref_kind,
                source_commit = excluded.source_commit, source_subpath = excluded.source_subpath,
                source_evidence = excluded.source_evidence, pinned = excluded.pinned,
                installed_at = COALESCE(excluded.installed_at, installations.installed_at),
                installed_at_confidence = CASE WHEN excluded.installed_at IS NULL THEN installations.installed_at_confidence ELSE excluded.installed_at_confidence END,
                installed_at_source = CASE WHEN excluded.installed_at IS NULL THEN installations.installed_at_source ELSE excluded.installed_at_source END,
                last_seen_at = excluded.last_seen_at, last_modified_at = excluded.last_modified_at,
                content_hash = excluded.content_hash, baseline_hash = excluded.baseline_hash,
                locally_modified = excluded.locally_modified, metadata = excluded.metadata, missing_since = NULL",
        )
        .bind(&new_id)
        .bind(&key)
        .bind(&integration_id)
        .bind(d.tool.as_str())
        .bind(d.kind.as_str())
        .bind(d.scope.as_str())
        .bind(&project_id)
        .bind(d.project_path.as_ref().map(|p| p.display().to_string()))
        .bind(&path_str)
        .bind(&d.tool_key)
        .bind(origin)
        .bind(d.format.as_str())
        .bind(&d.name)
        .bind(&d.description)
        .bind(&d.version)
        .bind(&d.version_source)
        .bind(d.status.as_str())
        .bind(&d.status_detail)
        .bind(d.read_only as i64)
        .bind(managed_pkg.is_some() as i64)
        .bind(&source_url)
        .bind(&src_ref)
        .bind(&src_ref_kind)
        .bind(&src_commit)
        .bind(&src_subpath)
        .bind(&src_evidence)
        .bind(pinned as i64)
        .bind(&installed_at)
        .bind(confidence)
        .bind(&installed_src)
        .bind(&ts)
        .bind(&ts)
        .bind(d.last_modified_at.map(time::to_str))
        .bind(&f.content_hash)
        .bind(&baseline)
        .bind(locally_modified)
        .bind(metadata.to_string())
        .execute(&mut *tx)
        .await?;

        let prev = existing.get(&key);
        let inst_id = prev.map(|p| p.id.clone()).unwrap_or(new_id);
        let route = Some(format!("/integrations/{integration_id}?installation={inst_id}"));
        let base_params = json!({
            "name": d.name, "tool": d.tool.as_str(), "scope": d.scope.as_str(), "path": path_str,
            "project": d.project_path.as_ref().map(|p| p.display().to_string()),
        });
        if prev.is_none() {
            summary.new += 1;
            if !first_scan {
                found_notes.push(
                    NewNotification::new("installation_found", NotificationCategory::Installations, Priority::Low, format!("found:{key}"))
                        .persistent()
                        .params(base_params.clone())
                        .tool(d.tool)
                        .integration(Some(integration_id.clone()))
                        .installation(Some(inst_id.clone()))
                        .project(project_id.clone())
                        .source("Filesystem", None)
                        .action("view_integration", route.clone(), None),
                );
            }
        }
        if d.status == InstallStatus::Problem {
            summary.problems += 1;
            if prev.is_none_or(|p| p.status != "problem") {
                let detail = d.status_detail.clone().unwrap_or_default();
                let mut params = base_params.clone();
                params["detail"] = Value::String(detail.clone());
                problem_notes.push(
                    NewNotification::new(
                        "installation_problem",
                        NotificationCategory::Installations,
                        Priority::High,
                        format!("problem:{key}:{}", short_hash(&detail)),
                    )
                    .persistent()
                    .params(params)
                    .tool(d.tool)
                    .integration(Some(integration_id.clone()))
                    .installation(Some(inst_id.clone()))
                    .project(project_id.clone())
                    .source(path_str.clone(), None)
                    .action("view_integration", route.clone(), None),
                );
            }
        }
        if locally_modified == Some(1) && prev.is_some_and(|p| p.locally_modified != Some(1)) {
            let changes = f.local_changes.clone().unwrap_or_default();
            let mut params = base_params.clone();
            params["count"] = json!(changes.all().len());
            pending.push(
                NewNotification::new(
                    "local_modification",
                    NotificationCategory::Installations,
                    Priority::Medium,
                    format!("localmod:{inst_id}:{}", f.content_hash.clone().unwrap_or_default()),
                )
                .persistent()
                .params(params)
                .tool(d.tool)
                .integration(Some(integration_id.clone()))
                .installation(Some(inst_id.clone()))
                .project(project_id.clone())
                .source(path_str.clone(), None)
                .action("review_conflicts", route.clone(), None),
            );
        }
    }

    // Disappeared installations.
    for (key, e) in &existing {
        if seen_keys.contains(key) || e.missing_since.is_some() {
            continue;
        }
        sqlx::query("UPDATE installations SET missing_since = ? WHERE id = ?").bind(&ts).bind(&e.id).execute(&mut *tx).await?;
        summary.disappeared += 1;
        if e.project_id.as_ref().is_some_and(|p| missing_projects.contains(p)) {
            continue; // reported once as a missing project
        }
        let tool = ToolId::parse(&e.tool);
        let mut n = NewNotification::new(
            "installation_disappeared",
            NotificationCategory::Installations,
            Priority::Low,
            format!("gone:{key}:{ts}"),
        )
        .persistent()
        .params(json!({ "name": e.name, "tool": e.tool, "path": e.path }))
        .installation(Some(e.id.clone()))
        .project(e.project_id.clone())
        .source("Filesystem", None)
        .action("view_integration", Some(format!("/inventory?q={}", urlencode(&e.name))), None);
        if let Some(t) = tool {
            n = n.tool(t);
        }
        gone_notes.push(n);
    }
    tx.commit().await?;
    if !project_refs.is_empty() {
        sqlx::query("UPDATE projects SET last_scanned_at = ? WHERE status = 'ok'").bind(&ts).execute(db).await?;
    }
    summary.installations = seen_keys.len();

    for n in pending {
        notifications::emit_logged(state, n).await;
    }
    let now_label = ts.clone();
    emit_capped(state, found_notes, 10, |count| {
        NewNotification::new("installations_found", NotificationCategory::Installations, Priority::Low, format!("found_many:{now_label}"))
            .params(json!({ "count": count }))
            .action("view_integration", Some("/inventory?sort=first_seen".into()), None)
    })
    .await;
    let now_label = ts.clone();
    emit_capped(state, gone_notes, 10, |count| {
        NewNotification::new(
            "installations_disappeared",
            NotificationCategory::Installations,
            Priority::Medium,
            format!("gone_many:{now_label}"),
        )
        .params(json!({ "count": count }))
        .action("view_integration", Some("/inventory?include_missing=1".into()), None)
    })
    .await;
    let now_label = ts.clone();
    emit_capped(state, problem_notes, 5, |count| {
        NewNotification::new(
            "installation_problems",
            NotificationCategory::Installations,
            Priority::High,
            format!("problems_many:{now_label}:{count}"),
        )
        .params(json!({ "count": count }))
        .action("view_integration", Some("/inventory?status=problem".into()), None)
    })
    .await;

    detect_global_local_conflicts(state).await?;
    summary.compatibility_evaluated = refresh_compatibility(state, !first_scan).await?;

    if first_scan {
        set_setting(db, FIRST_SCAN_KEY, &true).await?;
    }
    summary.duration_ms = started.elapsed().as_millis();
    tracing::info!(?summary, "inventory scan finished");
    state.events.publish(HubEvent::InventoryChanged { summary: serde_json::to_value(&summary)? });
    Ok(summary)
}

fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Same tool, same integration, installed globally and in a project with a
/// different version or content.
async fn detect_global_local_conflicts(state: &AppState) -> anyhow::Result<()> {
    let rows = sqlx::query(
        "SELECT g.tool, g.integration_id, l.id AS local_id, l.project_id, g.version AS gv, l.version AS lv,
                g.content_hash AS gh, l.content_hash AS lh, i.name, p.name AS project_name
         FROM installations g
         JOIN installations l ON l.tool = g.tool AND l.integration_id = g.integration_id AND l.scope = 'local'
         JOIN integrations i ON i.id = g.integration_id
         LEFT JOIN projects p ON p.id = l.project_id
         WHERE g.scope = 'global' AND g.missing_since IS NULL AND l.missing_since IS NULL AND g.path != l.path
           AND ((g.version IS NOT NULL AND l.version IS NOT NULL AND g.version != l.version)
             OR (g.content_hash IS NOT NULL AND l.content_hash IS NOT NULL AND g.content_hash != l.content_hash))",
    )
    .fetch_all(&state.db)
    .await?;
    for r in rows {
        let tool: String = r.get("tool");
        let integration: String = r.get("integration_id");
        let project: Option<String> = r.get("project_id");
        let basis = format!(
            "{:?}{:?}{:?}{:?}",
            r.get::<Option<String>, _>("gv"),
            r.get::<Option<String>, _>("lv"),
            r.get::<Option<String>, _>("gh"),
            r.get::<Option<String>, _>("lh")
        );
        let Some(tool_id) = ToolId::parse(&tool) else { continue };
        notifications::emit_logged(
            state,
            NewNotification::new(
                "global_local_conflict",
                NotificationCategory::Installations,
                Priority::Medium,
                format!("glc:{tool}:{integration}:{}:{}", project.clone().unwrap_or_default(), short_hash(&basis)),
            )
            .persistent()
            .params(json!({
                "name": r.get::<String, _>("name"), "tool": tool, "project": r.get::<Option<String>, _>("project_name"),
                "global_version": r.get::<Option<String>, _>("gv"), "local_version": r.get::<Option<String>, _>("lv"),
            }))
            .tool(tool_id)
            .integration(Some(integration.clone()))
            .installation(Some(r.get("local_id")))
            .project(project)
            .source("Inventory comparison", None)
            .action("view_integration", Some(format!("/integrations/{integration}")), None),
        )
        .await;
    }
    Ok(())
}

/// Builds a package candidate from an installed folder or file.
pub fn candidate_for_path(
    path: &Path,
    format: Format,
    kind: Kind,
    name: &str,
    description: Option<String>,
) -> (PackageCandidate, Vec<String>) {
    if path.is_dir() {
        let a = analysis::analyze(path, vec![]);
        let declared = a.declared_tools.clone();
        let pick = a
            .packages
            .iter()
            .find(|p| p.subpath.is_empty() && p.kind == kind)
            .or_else(|| a.packages.iter().find(|p| p.subpath.is_empty()))
            .or_else(|| a.packages.iter().find(|p| p.kind == kind))
            .cloned();
        if let Some(mut p) = pick {
            if !p.formats.contains(&format) {
                p.formats.insert(0, format);
            }
            return (p, declared);
        }
    }
    let candidate = PackageCandidate {
        id: ".".into(),
        kind,
        formats: vec![format],
        name: name.to_string(),
        display_name: None,
        description,
        version: None,
        license: None,
        subpath: String::new(),
        single_file: path.is_file(),
        file_count: 1,
        total_bytes: 0,
        bundled_skills: vec![],
        features: PackageFeatures { name_is_portable: true, ..Default::default() },
        risks: vec![],
        frontmatter: None,
    };
    (candidate, vec![])
}

/// Re-evaluates the compatibility matrix of integrations whose basis
/// (representative content + where it is active) changed.
pub async fn refresh_compatibility(state: &AppState, notify: bool) -> anyhow::Result<usize> {
    let rows = sqlx::query(
        "SELECT g.id, g.name, g.compat_basis, g.description,
            (SELECT path FROM installations i WHERE i.integration_id = g.id AND i.missing_since IS NULL
               ORDER BY i.managed_by_hub DESC, i.read_only ASC, i.last_modified_at DESC LIMIT 1) AS rep_path,
            (SELECT format || '|' || kind || '|' || COALESCE(content_hash, last_modified_at, '') FROM installations i
               WHERE i.integration_id = g.id AND i.missing_since IS NULL
               ORDER BY i.managed_by_hub DESC, i.read_only ASC, i.last_modified_at DESC LIMIT 1) AS rep_info,
            (SELECT group_concat(DISTINCT tool) FROM (SELECT tool FROM installations i WHERE i.integration_id = g.id
               AND i.missing_since IS NULL AND i.status = 'active' ORDER BY tool)) AS active_tools,
            (SELECT group_concat(DISTINCT tool) FROM (SELECT tool FROM installations i WHERE i.integration_id = g.id
               AND i.missing_since IS NULL ORDER BY tool)) AS installed_tools
         FROM integrations g
         WHERE EXISTS (SELECT 1 FROM installations i WHERE i.integration_id = g.id AND i.missing_since IS NULL)",
    )
    .fetch_all(&state.db)
    .await?;
    let mut evaluated = 0;
    for r in rows {
        let id: String = r.get("id");
        let Some(rep_path) = r.get::<Option<String>, _>("rep_path") else { continue };
        let rep_info: String = r.get::<Option<String>, _>("rep_info").unwrap_or_default();
        let active: String = r.get::<Option<String>, _>("active_tools").unwrap_or_default();
        let installed: String = r.get::<Option<String>, _>("installed_tools").unwrap_or_default();
        let basis = format!("v1|{rep_path}|{rep_info}|{active}");
        if r.get::<Option<String>, _>("compat_basis").as_deref() == Some(basis.as_str()) {
            continue;
        }
        let mut parts = rep_info.splitn(3, '|');
        let format = parts.next().and_then(Format::parse).unwrap_or(Format::AgentSkill);
        let kind = parts.next().and_then(Kind::parse).unwrap_or(format.kind());
        let name: String = r.get("name");
        let description: Option<String> = r.get("description");
        let path = PathBuf::from(&rep_path);
        let name2 = name.clone();
        let (candidate, declared) =
            tokio::task::spawn_blocking(move || candidate_for_path(&path, format, kind, &name2, description)).await?;
        let extra = ExtraEvidence {
            declared_tools: declared,
            installed_active: active.split(',').filter_map(ToolId::parse).collect(),
            user_tests: vec![],
        };
        let results = compatibility::evaluate_all(&candidate, &state.adapters, &extra);
        let previous: HashMap<String, (String, String)> =
            sqlx::query("SELECT tool, status, origin FROM compatibility WHERE integration_id = ?")
                .bind(&id)
                .fetch_all(&state.db)
                .await?
                .iter()
                .map(|row| (row.get::<String, _>(0), (row.get::<String, _>(1), row.get::<String, _>(2))))
                .collect();
        let ts = now_str();
        for res in &results {
            let tool = res.tool.as_str();
            if previous.get(tool).is_some_and(|(_, origin)| origin == "user") {
                continue;
            }
            sqlx::query(
                "INSERT INTO compatibility (integration_id, tool, status, details, evidence, evaluated_at, origin) VALUES (?, ?, ?, ?, ?, ?, 'auto')
                 ON CONFLICT(integration_id, tool) DO UPDATE SET status = excluded.status, details = excluded.details,
                    evidence = excluded.evidence, evaluated_at = excluded.evaluated_at",
            )
            .bind(&id)
            .bind(tool)
            .bind(res.status.as_str())
            .bind(serde_json::to_string(&res.details)?)
            .bind(serde_json::to_string(&res.evidence)?)
            .bind(&ts)
            .execute(&state.db)
            .await?;
            let was = previous.get(tool).map(|(s, _)| s.as_str());
            let installed_here = installed.split(',').any(|t| t == tool);
            if notify
                && installed_here
                && matches!(res.status, CompatStatus::Incompatible | CompatStatus::Partial)
                && was.is_some()
                && was != Some(res.status.as_str())
            {
                let reason = res.details.not_working.first().cloned().unwrap_or_else(|| res.details.summary.clone());
                notifications::emit_logged(
                    state,
                    NewNotification::new(
                        "incompatibility_detected",
                        NotificationCategory::Compatibility,
                        if res.status == CompatStatus::Incompatible { Priority::Medium } else { Priority::Low },
                        format!("incompat:{id}:{tool}:{}:{}", res.status, short_hash(&basis)),
                    )
                    .persistent()
                    .params(json!({ "name": name, "tool": tool, "status": res.status.as_str(), "reason": reason }))
                    .tool(res.tool)
                    .integration(Some(id.clone()))
                    .source("Compatibility analysis", None)
                    .action("view_integration", Some(format!("/integrations/{id}?tab=compatibility")), None),
                )
                .await;
            }
        }
        sqlx::query("UPDATE integrations SET compat_basis = ? WHERE id = ?").bind(&basis).bind(&id).execute(&state.db).await?;
        evaluated += 1;
    }
    Ok(evaluated)
}

/// Records a user's own test result for one tool (overrides the automatic
/// classification until cleared).
pub async fn set_user_compatibility(
    state: &AppState,
    integration_id: &str,
    tool: ToolId,
    works: Option<bool>,
    note: &str,
) -> anyhow::Result<()> {
    match works {
        None => {
            sqlx::query("DELETE FROM compatibility WHERE integration_id = ? AND tool = ? AND origin = 'user'")
                .bind(integration_id)
                .bind(tool.as_str())
                .execute(&state.db)
                .await?;
            sqlx::query("UPDATE integrations SET compat_basis = NULL WHERE id = ?").bind(integration_id).execute(&state.db).await?;
            refresh_compatibility(state, false).await?;
        }
        Some(w) => {
            let details = compatibility::CompatDetails {
                summary: if note.trim().is_empty() {
                    if w { "Confirmed working by the user." } else { "Reported not working by the user." }.to_string()
                } else {
                    crate::sources::registry::truncate(note.trim(), 1000)
                },
                ..Default::default()
            };
            let evidence = vec![compatibility::Evidence {
                kind: "user_test".into(),
                detail: format!("User test: {}", if w { "works" } else { "does not work" }),
                source: None,
            }];
            sqlx::query(
                "INSERT INTO compatibility (integration_id, tool, status, details, evidence, evaluated_at, origin) VALUES (?, ?, ?, ?, ?, ?, 'user')
                 ON CONFLICT(integration_id, tool) DO UPDATE SET status = excluded.status, details = excluded.details,
                    evidence = excluded.evidence, evaluated_at = excluded.evaluated_at, origin = 'user'",
            )
            .bind(integration_id)
            .bind(tool.as_str())
            .bind(if w { "compatible" } else { "incompatible" })
            .bind(serde_json::to_string(&details)?)
            .bind(serde_json::to_string(&evidence)?)
            .bind(now_str())
            .execute(&state.db)
            .await?;
        }
    }
    Ok(())
}

/// Removes installation rows that have been missing for `days`.
pub async fn purge_missing(db: &Db, days: i64) -> sqlx::Result<u64> {
    let cutoff = time::to_str(time::now() - chrono::Duration::days(days));
    let r = sqlx::query("DELETE FROM installations WHERE missing_since IS NOT NULL AND missing_since < ?").bind(cutoff).execute(db).await?;
    Ok(r.rows_affected())
}

/// Scope helper used by other services.
pub fn scope_label(scope: Scope, project: Option<&str>) -> String {
    match (scope, project) {
        (Scope::Local, Some(p)) => format!("local ({p})"),
        (s, _) => s.as_str().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_diff() {
        let mut a = BTreeMap::new();
        a.insert("a".to_string(), "1".to_string());
        a.insert("b".to_string(), "2".to_string());
        let mut b = a.clone();
        b.insert("c".into(), "3".into());
        b.insert("a".into(), "9".into());
        b.remove("b");
        let d = FileDiff::between(&a, &b);
        assert_eq!(d.added, vec!["c"]);
        assert_eq!(d.removed, vec!["b"]);
        assert_eq!(d.modified, vec!["a"]);
        assert!(FileDiff::between(&a, &a).is_empty());
    }
}
