//! Installation from a Git repository URL.
//!
//! 1. `analyze`: resolve the ref, shallow-clone into staging (symlinks are
//!    never materialized), analyze the packages and their compatibility.
//! 2. `plan`: map the user's selection (package × tool × scope × project) to
//!    concrete destinations, detecting conflicts and listing commands that
//!    the user must run themselves.
//! 3. `execute`: after explicit confirmation, copy files with controlled
//!    operations (no script is ever run), record ownership and verify.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::adapters::{self, FormatLevel, Resolution};
use crate::analysis::{self, PackageCandidate, RepoAnalysis};
use crate::compatibility::{self, CompatResult, ExtraEvidence};
use crate::core::time::now_str;
use crate::core::{Format, Kind, OperationKind, OperationStatus, RefKind, Scope, ToolId, normalize_name};
use crate::error::{AppError, AppResult};
use crate::filesystem;
use crate::inventory;
use crate::operations::{self, NewOperation, backups};
use crate::sources::git;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedRef {
    pub requested: Option<String>,
    pub name: Option<String>,
    pub kind: RefKind,
    pub commit: String,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub url: String,
    pub reference: ResolvedRef,
    pub checkout: PathBuf,
    pub analysis: RepoAnalysis,
    pub compat: BTreeMap<String, Vec<CompatResult>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetOption {
    pub tool: ToolId,
    pub tool_detected: bool,
    /// package | bundled_skills | none
    pub strategy: &'static str,
    pub format: Option<Format>,
    pub global: TargetMechanism,
    pub local: TargetMechanism,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetMechanism {
    pub mechanism: crate::core::Mechanism,
    pub destination: Option<PathBuf>,
    pub commands: Vec<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefChoice {
    pub name: String,
    pub kind: RefKind,
    pub commit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalysisDto {
    pub analysis_id: String,
    pub url: String,
    pub reference: ResolvedRef,
    pub branches: Vec<RefChoice>,
    pub tags: Vec<RefChoice>,
    pub packages: Vec<PackageDto>,
    pub readme: Option<analysis::DocFile>,
    pub license: Option<String>,
    pub symlinks_excluded: Vec<String>,
    pub documented_commands: Vec<analysis::DocumentedCommand>,
    pub declared_tools: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackageDto {
    #[serde(flatten)]
    pub package: PackageCandidate,
    pub compatibility: Vec<CompatResult>,
    pub targets: Vec<TargetOption>,
}

fn mech<T>(r: &Resolution<T>, dest: Option<PathBuf>) -> TargetMechanism {
    match r {
        Resolution::Hub(_) => TargetMechanism { mechanism: r.mechanism(), destination: dest, commands: vec![], reason: None },
        Resolution::Command { commands, reason } => {
            TargetMechanism { mechanism: r.mechanism(), destination: None, commands: commands.clone(), reason: Some(reason.clone()) }
        }
        Resolution::Unsupported { reason } => {
            TargetMechanism { mechanism: r.mechanism(), destination: None, commands: vec![], reason: Some(reason.clone()) }
        }
    }
}

/// Folder name used for a package: its declared name when it is a safe
/// single path component, otherwise a normalized form.
pub fn dir_name(name: &str) -> String {
    if filesystem::validate_entry_name(name).is_ok() && !name.starts_with('.') && name.len() <= 100 {
        name.to_string()
    } else {
        let n = normalize_name(name);
        if n.is_empty() { "package".into() } else { n }
    }
}

/// Picks the best format of `pkg` for `tool`, and the strategy to use.
fn strategy_for(pkg: &PackageCandidate, adapter: &adapters::AdapterRef) -> (&'static str, Option<Format>) {
    let mut fallback = None;
    for f in &pkg.formats {
        match adapter.supports_format(*f).level {
            FormatLevel::Native => return ("package", Some(*f)),
            FormatLevel::ViaConversion => fallback = fallback.or(Some(*f)),
            FormatLevel::None => {}
        }
    }
    if pkg.kind == Kind::Plugin
        && !pkg.bundled_skills.is_empty()
        && adapter.supports_format(Format::AgentSkill).level == FormatLevel::Native
    {
        return ("bundled_skills", Some(Format::AgentSkill));
    }
    match fallback {
        // A conversion the tool performs itself (e.g. `agy plugin import claude`).
        Some(f) => ("package", Some(f)),
        None => ("none", None),
    }
}

pub async fn analyze(state: &AppState, raw_url: &str, requested_ref: Option<&str>) -> AppResult<AnalysisDto> {
    let url = git::normalize_repo_url(raw_url, state.git.allow_local()).map_err(|e| AppError::bad_request("invalid_url", e.to_string()))?;
    let refs = state
        .git
        .ls_remote(&url)
        .await
        .map_err(|e| AppError::bad_request("repository_unreachable", format!("Cannot read the repository: {e}")))?;
    let requested = requested_ref.map(str::trim).filter(|r| !r.is_empty()).map(String::from);
    let reference = match &requested {
        None => ResolvedRef {
            requested: None,
            name: refs.head_branch.clone(),
            kind: RefKind::Default,
            commit: refs.head_commit.clone().unwrap_or_default(),
        },
        Some(r) => {
            if let Some(b) = refs.branch(r) {
                ResolvedRef { requested: requested.clone(), name: Some(b.name.clone()), kind: RefKind::Branch, commit: b.commit.clone() }
            } else if let Some(t) = refs.tag(r) {
                ResolvedRef { requested: requested.clone(), name: Some(t.name.clone()), kind: RefKind::Tag, commit: t.commit.clone() }
            } else if r.len() >= 7 && r.len() <= 40 && r.chars().all(|c| c.is_ascii_hexdigit()) {
                let full = refs.branches.iter().chain(refs.tags.iter()).find(|e| e.commit.starts_with(r)).map(|e| e.commit.clone());
                match full {
                    Some(c) => ResolvedRef { requested: requested.clone(), name: None, kind: RefKind::Commit, commit: c },
                    None if r.len() == 40 => {
                        ResolvedRef { requested: requested.clone(), name: None, kind: RefKind::Commit, commit: r.to_lowercase() }
                    }
                    None => return Err(AppError::bad_request("ref_not_found", "Use the full 40-character commit hash.")),
                }
            } else {
                return Err(AppError::bad_request("ref_not_found", format!("Branch or tag \"{r}\" not found in the repository.")));
            }
        }
    };

    let id = uuid::Uuid::now_v7().to_string();
    let checkout = state.config.staging_dir().join(format!("analysis-{id}"));
    let clone_ref = match reference.kind {
        RefKind::Default => None,
        RefKind::Commit => Some(reference.commit.clone()),
        _ => reference.name.clone(),
    };
    let commit = state
        .git
        .clone_at(&url, clone_ref.as_deref(), &checkout)
        .await
        .map_err(|e| AppError::bad_request("clone_failed", format!("Cannot download the repository: {e}")))?;
    let reference = ResolvedRef { commit, ..reference };

    // Symbolic links are checked out as plain files (core.symlinks=false);
    // remove them so they never reach a destination.
    let symlinks = state.git.tracked_symlinks(&checkout).await.unwrap_or_default();
    for link in &symlinks {
        if let Ok(p) = filesystem::safe_join(&checkout, link) {
            let _ = std::fs::remove_file(p);
        }
    }
    let co = checkout.clone();
    let links = symlinks.clone();
    let analysis = tokio::task::spawn_blocking(move || analysis::analyze(&co, links)).await.map_err(anyhow::Error::from)?;

    let ctx = state.adapter_context();
    let extra = ExtraEvidence { declared_tools: analysis.declared_tools.clone(), ..Default::default() };
    let mut compat = BTreeMap::new();
    let mut packages = Vec::new();
    let detections: Vec<(ToolId, bool)> = state.adapters.iter().map(|a| (a.id(), a.detect(&ctx).detected)).collect();
    for pkg in &analysis.packages {
        let results = compatibility::evaluate_all(pkg, &state.adapters, &extra);
        let mut targets = Vec::new();
        for adapter in &state.adapters {
            let (strategy, format) = strategy_for(pkg, adapter);
            let name = dir_name(&pkg.name);
            let (global, local) = match format {
                Some(f) => {
                    let g = adapter.install_target(&ctx, f, Scope::Global, None, &name, &url);
                    let placeholder = PathBuf::from("/project");
                    let l = adapter.install_target(&ctx, f, Scope::Local, Some(&placeholder), &name, &url);
                    let gd = if let Resolution::Hub(p) = &g { Some(p.clone()) } else { None };
                    (mech(&g, gd), mech(&l, None))
                }
                None => {
                    let reason = Some(format!("{} cannot load this package.", adapter.id().display_name()));
                    let m = TargetMechanism { mechanism: crate::core::Mechanism::Unsupported, destination: None, commands: vec![], reason };
                    (m.clone(), m)
                }
            };
            targets.push(TargetOption {
                tool: adapter.id(),
                tool_detected: detections.iter().any(|(t, d)| *t == adapter.id() && *d),
                strategy,
                format,
                global,
                local,
            });
        }
        compat.insert(pkg.id.clone(), results.clone());
        packages.push(PackageDto { package: pkg.clone(), compatibility: results, targets });
    }

    let mut branches: Vec<RefChoice> = refs
        .branches
        .iter()
        .take(100)
        .map(|b| RefChoice { name: b.name.clone(), kind: RefKind::Branch, commit: b.commit.clone() })
        .collect();
    branches.sort_by(|a, b| {
        (Some(&a.name) != refs.head_branch.as_ref()).cmp(&(Some(&b.name) != refs.head_branch.as_ref())).then(a.name.cmp(&b.name))
    });
    let mut tags: Vec<RefChoice> = refs
        .semver_tags() // newest first
        .into_iter()
        .take(100)
        .map(|(_, t)| RefChoice { name: t.name.clone(), kind: RefKind::Tag, commit: t.commit.clone() })
        .collect();
    if tags.is_empty() {
        tags =
            refs.tags.iter().take(100).map(|t| RefChoice { name: t.name.clone(), kind: RefKind::Tag, commit: t.commit.clone() }).collect();
    }

    let session = Session { id: id.clone(), url: url.clone(), reference: reference.clone(), checkout, analysis: analysis.clone(), compat };
    state.plans.put_with_id(format!("analysis:{id}"), session);
    tracing::info!(%url, commit = %reference.commit, packages = analysis.packages.len(), "repository analyzed");
    Ok(AnalysisDto {
        analysis_id: id,
        url,
        reference,
        branches,
        tags,
        packages,
        readme: analysis.readme,
        license: analysis.license,
        symlinks_excluded: analysis.symlinks_excluded,
        documented_commands: analysis.documented_commands,
        declared_tools: analysis.declared_tools,
        warnings: analysis.warnings,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct Selection {
    pub package_id: String,
    pub tool: ToolId,
    pub scope: Scope,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanUnit {
    pub key: String,
    pub package_id: String,
    pub name: String,
    pub kind: Kind,
    pub format: Option<Format>,
    pub subpath: String,
    pub tools: Vec<ToolId>,
    pub scope: Scope,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub project_path: Option<PathBuf>,
    pub mechanism: crate::core::Mechanism,
    pub destination: Option<PathBuf>,
    pub commands: Vec<String>,
    pub reason: Option<String>,
    pub blocked: Option<Blocked>,
    /// Other tools that will also load a package placed at `destination`.
    pub also_loaded_by: Vec<ToolId>,
    pub file_count: usize,
    pub total_bytes: u64,
    pub version: Option<String>,
    pub risks: Vec<analysis::Risk>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Blocked {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallPlan {
    pub plan_id: String,
    pub analysis_id: String,
    pub url: String,
    pub reference: ResolvedRef,
    pub pinned: bool,
    pub units: Vec<PlanUnit>,
    pub executable: usize,
    pub commands_only: usize,
    pub blocked: usize,
    pub documented_commands: Vec<analysis::DocumentedCommand>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
struct StoredPlan {
    plan: InstallPlan,
    session: Session,
}

pub async fn plan(state: &AppState, analysis_id: &str, selections: &[Selection]) -> AppResult<InstallPlan> {
    let session: Session = state
        .plans
        .get(&format!("analysis:{analysis_id}"))
        .ok_or_else(|| AppError::bad_request("analysis_expired", "The analysis expired. Analyze the repository again."))?;
    if selections.is_empty() {
        return Err(AppError::bad_request("nothing_selected", "Select at least one tool."));
    }
    let ctx = state.adapter_context();
    let managed = inventory::load_managed(&state.db).await?;
    let mut units: Vec<PlanUnit> = Vec::new();
    for sel in selections {
        let pkg = session
            .analysis
            .packages
            .iter()
            .find(|p| p.id == sel.package_id)
            .ok_or_else(|| AppError::bad_request("unknown_package", "Unknown package."))?;
        let adapter = state.adapter(sel.tool).ok_or_else(|| AppError::bad_request("unknown_tool", "Unknown tool."))?;
        let (project_path, project_name) = match (sel.scope, &sel.project_id) {
            (Scope::Local, Some(pid)) => {
                let p = crate::projects::get(&state.db, pid)
                    .await?
                    .ok_or_else(|| AppError::bad_request("unknown_project", "Unknown project."))?;
                if p.status != "ok" {
                    return Err(AppError::bad_request("project_unavailable", "The project folder is not accessible."));
                }
                (Some(PathBuf::from(&p.path)), Some(p.name))
            }
            (Scope::Local, None) => return Err(AppError::bad_request("project_required", "Choose a project for a local installation.")),
            (Scope::Global, _) => (None, None),
        };
        let (strategy, format) = strategy_for(pkg, &adapter);
        // Units: the package itself, or each bundled skill.
        let parts: Vec<(String, String, Kind, Option<Format>, Option<String>)> = match strategy {
            "bundled_skills" => pkg
                .bundled_skills
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        s.subpath.clone(),
                        Kind::Skill,
                        Some(Format::AgentSkill),
                        Some(format!("{} cannot load the plugin itself; its bundled skill is installed instead.", sel.tool.display_name())),
                    )
                })
                .collect(),
            _ => vec![(pkg.name.clone(), pkg.subpath.clone(), pkg.kind, format, None)],
        };
        for (name, subpath, kind, fmt, note) in parts {
            let folder = dir_name(&name);
            let resolution = match fmt {
                Some(f) => adapter.install_target(&ctx, f, sel.scope, project_path.as_deref(), &folder, &session.url),
                None => Resolution::Unsupported { reason: format!("{} cannot load this package.", sel.tool.display_name()) },
            };
            let mut unit = PlanUnit {
                key: String::new(),
                package_id: pkg.id.clone(),
                name: name.clone(),
                kind,
                format: fmt,
                subpath: subpath.clone(),
                tools: vec![sel.tool],
                scope: sel.scope,
                project_id: sel.project_id.clone().filter(|_| sel.scope == Scope::Local),
                project_name: project_name.clone(),
                project_path: project_path.clone(),
                mechanism: resolution.mechanism(),
                destination: None,
                commands: vec![],
                reason: None,
                blocked: None,
                also_loaded_by: vec![],
                file_count: 0,
                total_bytes: 0,
                version: pkg.version.clone(),
                risks: pkg.risks.clone(),
                note,
            };
            let src = filesystem::safe_join(&session.checkout, &subpath).unwrap_or_else(|_| session.checkout.clone());
            if let Ok(m) = filesystem::manifest(&src) {
                unit.file_count = m.files.len();
                unit.total_bytes = m.total_bytes;
            }
            match resolution {
                Resolution::Hub(dest) => {
                    unit.key = format!("hub:{}", dest.display());
                    unit.also_loaded_by = adapters::loaders_of(&ctx.home, &dest).into_iter().filter(|t| *t != sel.tool).collect();
                    let dest_str = dest.display().to_string();
                    if let Err(e) = state.safe.check_writable(&dest, false) {
                        unit.blocked =
                            Some(Blocked { code: "destination_not_writable", message: format!("{e}. Check the Docker volume mounts.") });
                    } else if let Some(m) = managed.get(&dest_str) {
                        let same = m.source_url == session.url;
                        unit.blocked = Some(Blocked {
                            code: if same { "already_installed" } else { "destination_managed" },
                            message: if same {
                                "Already installed by GinHub at this location; use Updates to change its version.".into()
                            } else {
                                format!("GinHub already manages a different package here (from {}).", m.source_url)
                            },
                        });
                    } else if std::fs::symlink_metadata(&dest).is_ok() {
                        unit.blocked = Some(Blocked {
                            code: "destination_exists",
                            message: "A folder with this name already exists and was not installed by GinHub; it will not be overwritten."
                                .into(),
                        });
                    }
                    unit.destination = Some(dest);
                }
                Resolution::Command { commands, reason } => {
                    unit.key = format!("cmd:{}:{}:{}", sel.tool, pkg.id, commands.join(";"));
                    unit.commands = commands;
                    unit.reason = Some(reason);
                }
                Resolution::Unsupported { reason } => {
                    unit.key = format!("none:{}:{}:{}", sel.tool, pkg.id, subpath);
                    unit.reason = Some(reason);
                }
            }
            if let Some(existing) = units.iter_mut().find(|u| u.key == unit.key) {
                if !existing.tools.contains(&sel.tool) {
                    existing.tools.push(sel.tool);
                    existing.also_loaded_by.retain(|t| *t != sel.tool);
                }
            } else {
                units.push(unit);
            }
        }
    }
    let executable = units.iter().filter(|u| u.mechanism == crate::core::Mechanism::Hub && u.blocked.is_none()).count();
    let commands_only = units.iter().filter(|u| u.mechanism == crate::core::Mechanism::Command).count();
    let blocked = units.len() - executable - commands_only;
    let plan = InstallPlan {
        plan_id: uuid::Uuid::now_v7().to_string(),
        analysis_id: analysis_id.to_string(),
        url: session.url.clone(),
        pinned: matches!(session.reference.kind, RefKind::Tag | RefKind::Commit),
        reference: session.reference.clone(),
        units,
        executable,
        commands_only,
        blocked,
        documented_commands: session.analysis.documented_commands.clone(),
        created_at: now_str(),
    };
    state.plans.put_with_id(format!("install:{}", plan.plan_id), StoredPlan { plan: plan.clone(), session });
    Ok(plan)
}

/// Starts the confirmed plan in the background. Returns the batch id.
pub async fn execute(state: &AppState, plan_id: &str) -> AppResult<String> {
    let stored: StoredPlan = state
        .plans
        .take(&format!("install:{plan_id}"))
        .ok_or_else(|| AppError::bad_request("plan_expired", "The plan expired or was already executed."))?;
    let batch_id = uuid::Uuid::now_v7().to_string();
    let mut ops = Vec::new();
    for unit in &stored.plan.units {
        let op = operations::create(
            state,
            NewOperation {
                batch_id: Some(batch_id.clone()),
                kind: Some(OperationKind::Install),
                tool: unit.tools.first().copied(),
                scope: Some(unit.scope),
                project_id: unit.project_id.clone(),
                integration_name: Some(unit.name.clone()),
                to_version: unit.version.clone().or_else(|| Some(stored.plan.reference.commit.chars().take(12).collect())),
                details: json!({
                    "source_url": stored.plan.url, "ref": stored.plan.reference.name, "ref_kind": stored.plan.reference.kind,
                    "commit": stored.plan.reference.commit, "subpath": unit.subpath, "destination": unit.destination,
                    "tools": unit.tools, "mechanism": unit.mechanism, "commands": unit.commands, "also_loaded_by": unit.also_loaded_by,
                }),
                ..Default::default()
            },
        )
        .await?;
        ops.push((op, unit.clone()));
    }
    let st = state.clone();
    let bid = batch_id.clone();
    crate::operations::begin_batch(state, &batch_id);
    tokio::spawn(async move {
        run_batch(&st, &bid, stored, ops).await;
    });
    Ok(batch_id)
}

async fn run_batch(state: &AppState, batch_id: &str, stored: StoredPlan, ops: Vec<(String, PlanUnit)>) {
    let _op_guard = state.op_lock.lock().await;
    for (op, unit) in ops {
        if unit.mechanism == crate::core::Mechanism::Command {
            operations::finish(
                state,
                &op,
                OperationStatus::Skipped,
                Some("Run the listed commands in a terminal; GinHub does not run them."),
                None,
            )
            .await;
            continue;
        }
        if let Some(b) = &unit.blocked {
            operations::finish(state, &op, OperationStatus::Skipped, Some(&b.message), None).await;
            continue;
        }
        if unit.mechanism != crate::core::Mechanism::Hub {
            operations::finish(state, &op, OperationStatus::Skipped, unit.reason.as_deref(), None).await;
            continue;
        }
        match install_unit(state, &op, &stored, &unit).await {
            Ok(()) => operations::finish(state, &op, OperationStatus::Succeeded, Some("Installed and verified."), None).await,
            Err((e, restored)) => operations::fail(state, &op, &format!("{e:#}"), restored).await,
        }
    }
    drop(_op_guard);
    if let Err(e) = inventory::scan(state, "operation").await {
        tracing::error!(error = %e, "post-install scan failed");
    }
    link_operations(state, batch_id).await;
    operations::publish_batch_finished(state, batch_id).await;
}

/// After a scan, attach each operation to the installation it produced.
pub async fn link_operations(state: &AppState, batch_id: &str) {
    let Ok(batch) = operations::batch(&state.db, batch_id).await else { return };
    for op in batch["operations"].as_array().cloned().unwrap_or_default() {
        if op["installation_id"].is_string() {
            continue;
        }
        let Some(dest) = op["details"]["destination"].as_str() else { continue };
        let tool = op["tool"].as_str().unwrap_or_default();
        let id: Option<String> = sqlx::query_scalar("SELECT id FROM installations WHERE path = ? ORDER BY tool = ? DESC LIMIT 1")
            .bind(dest)
            .bind(tool)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
        if let (Some(id), Some(op_id)) = (id, op["id"].as_str()) {
            operations::set_installation(state, op_id, &id).await;
        }
    }
}

type UnitError = (anyhow::Error, Option<bool>);

async fn install_unit(state: &AppState, op: &str, stored: &StoredPlan, unit: &PlanUnit) -> Result<(), UnitError> {
    let dest = unit.destination.clone().ok_or_else(|| (anyhow::anyhow!("no destination"), None))?;
    let src = filesystem::safe_join(&stored.session.checkout, &unit.subpath).map_err(|e| (e, None))?;
    if !src.exists() {
        return Err((anyhow::anyhow!("the analyzed files are no longer available; analyze the repository again"), None));
    }
    if std::fs::symlink_metadata(&dest).is_ok() {
        return Err((anyhow::anyhow!("{} appeared since the plan was made; nothing was changed", dest.display()), None));
    }
    operations::progress(state, op, 20, "Recording a restore point").await;
    let backup = backups::create(
        state,
        backups::BackupInput {
            installation_id: None,
            operation_id: Some(op),
            tool: unit.tools.first().copied(),
            path: &dest,
            include_content: false,
            config_files: vec![],
            metadata: json!({ "original_absent": true, "previous_managed": Value::Null }),
        },
    )
    .await
    .map_err(|e| (e, None))?;
    operations::set_backup(state, op, &backup.id).await;

    operations::progress(state, op, 40, "Copying files").await;
    let safe = state.safe.clone();
    let (s, d) = (src.clone(), dest.clone());
    let copy = {
        let _scan = state.scan_lock.lock().await;
        tokio::task::spawn_blocking(move || backups::swap_in(&safe, &s, false, &d)).await
    };
    match copy {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err((e, Some(true))),
        Err(e) => return Err((e.into(), Some(true))),
    }

    operations::progress(state, op, 75, "Verifying").await;
    let verify = verify_package(&dest, unit.kind, unit.format);
    let fp = inventory::fingerprint(&dest);
    let (Some((hash, files)), Ok(())) = (fp, verify) else {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((anyhow::anyhow!("verification failed: the installed files are incomplete"), Some(restored)));
    };
    let ts = now_str();
    let record = sqlx::query(
        "INSERT INTO managed_packages (path, kind, format, name, source_url, source_ref, source_ref_kind, source_commit, source_subpath,
            pinned, installed_at, updated_at, baseline_hash, files, operation_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(dest.display().to_string())
    .bind(unit.kind.as_str())
    .bind(unit.format.map(|f| f.as_str()).unwrap_or("agent_skill"))
    .bind(&unit.name)
    .bind(&stored.plan.url)
    .bind(&stored.plan.reference.name)
    .bind(stored.plan.reference.kind.as_str())
    .bind(&stored.plan.reference.commit)
    .bind(Some(unit.subpath.clone()).filter(|s| !s.is_empty()))
    .bind(stored.plan.pinned as i64)
    .bind(&ts)
    .bind(&ts)
    .bind(&hash)
    .bind(serde_json::to_string(&files).unwrap_or_default())
    .bind(op)
    .execute(&state.db)
    .await;
    if let Err(e) = record {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((anyhow::anyhow!("cannot record the installation: {e}"), Some(restored)));
    }
    operations::merge_details(state, op, json!({ "files": files.len(), "content_hash": hash })).await;
    Ok(())
}

/// Checks that the copied folder holds what its format requires.
pub fn verify_package(dest: &Path, kind: Kind, format: Option<Format>) -> anyhow::Result<()> {
    let ok = match (kind, format) {
        (Kind::Skill, _) => dest.join("SKILL.md").is_file(),
        (_, Some(Format::ClaudePlugin)) => dest.join(".claude-plugin/plugin.json").is_file(),
        (_, Some(Format::CodexPlugin)) => dest.join(".codex-plugin/plugin.json").is_file() || dest.join("plugin.json").is_file(),
        (_, Some(Format::AntigravityPlugin)) => {
            dest.join("plugin.json").is_file()
                || dest.join(".antigravity-plugin/plugin.json").is_file()
                || dest.join(".gemini-plugin/plugin.json").is_file()
        }
        (_, Some(Format::OpenCodePlugin)) => dest.is_file() || dest.join("package.json").is_file(),
        _ => dest.exists(),
    };
    if ok { Ok(()) } else { anyhow::bail!("{} does not contain the expected manifest", dest.display()) }
}

/// Removes staging folders older than `max_age` (abandoned analyses).
pub fn cleanup_staging(staging: &Path, max_age: std::time::Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(staging) else { return 0 };
    let mut n = 0;
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > max_age);
        if old && filesystem::remove_path(&e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_names_are_safe() {
        assert_eq!(dir_name("caveman"), "caveman");
        assert_eq!(dir_name("../evil"), "evil");
        assert_eq!(dir_name(".hidden"), "hidden");
        assert_eq!(dir_name("My Skill"), "My Skill");
        assert_eq!(dir_name("a/b"), "a-b");
    }
}
