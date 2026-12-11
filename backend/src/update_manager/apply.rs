//! Applying updates: preview (files, local modifications, conflicts) →
//! confirmation → per-installation transaction (backup, staged content,
//! swap, verification, restore on failure). Each installation is updated
//! independently: other tools, scopes and projects keep their versions.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::adapters;
use crate::core::time::now_str;
use crate::core::{Kind, Mechanism, OperationKind, OperationStatus, Origin, Scope, ToolId, UpdateStatus};
use crate::error::{AppError, AppResult};
use crate::filesystem;
use crate::host_commands::{self, ClaudePluginResult, HostCommand};
use crate::installation::verify_package;
use crate::inventory::{self, FileDiff, stored};
use crate::operations::{self, NewOperation, backups};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// Upstream wins for conflicting files (the backup keeps local edits).
    #[default]
    Overwrite,
    /// Locally modified files are kept as they are.
    KeepLocal,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateUnit {
    pub installation_id: String,
    pub name: String,
    pub tool: ToolId,
    pub kind: Kind,
    pub scope: Scope,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub path: PathBuf,
    pub source_url: Option<String>,
    pub from_version: Option<String>,
    pub from_commit: Option<String>,
    pub to_version: Option<String>,
    pub to_commit: Option<String>,
    pub to_ref: Option<String>,
    pub pinned_change: bool,
    pub mechanism: Mechanism,
    pub commands: Vec<String>,
    pub reason: Option<String>,
    /// For command units: GinHub can run the command itself (after confirmation).
    pub runnable: bool,
    /// `direct` or `host_agent` when `runnable`.
    pub run_via: Option<&'static str>,
    /// Why a command unit cannot be run by GinHub (`disabled`,
    /// `agent_not_installed`, `agent_not_running`).
    pub runner_reason: Option<&'static str>,
    pub blocked: Option<String>,
    /// Changes the update brings, relative to the current files.
    pub changes: FileDiff,
    /// Local modifications relative to the originally installed files
    /// (`None` when the original files are unknown).
    pub local_modifications: Option<FileDiff>,
    pub conflicts: Vec<String>,
    /// Files present only locally; they are preserved.
    pub preserved_files: Vec<String>,
    pub baseline_known: bool,
    pub also_affected: Vec<ToolId>,
    pub summary: Value,
    #[serde(skip)]
    staged_package: Option<PathBuf>,
    #[serde(skip)]
    new_files: BTreeMap<String, String>,
    #[serde(skip)]
    adopt: bool,
    #[serde(skip)]
    subpath: Option<String>,
    #[serde(skip)]
    ref_kind: String,
    #[serde(skip)]
    run_command: Option<HostCommand>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdatePlan {
    pub plan_id: String,
    pub policy: ConflictPolicy,
    pub units: Vec<UpdateUnit>,
    pub executable: usize,
    pub commands_only: usize,
    pub blocked: usize,
}

fn short(c: &str) -> String {
    c.chars().take(12).collect()
}

/// Commands for installations owned by a tool's CLI, and the command GinHub
/// can run itself when there is a single documented one.
fn commands_for(inst: &stored::StoredInstallation, accept: Option<&String>) -> Option<(Vec<String>, String, Option<HostCommand>)> {
    match (inst.tool, inst.origin) {
        (ToolId::ClaudeCode, Origin::Marketplace) => {
            let key = inst.tool_key.clone().unwrap_or_else(|| inst.name.clone());
            let scope = inst.metadata.get("install_scope").and_then(Value::as_str).unwrap_or("user");
            let run = HostCommand::ClaudePluginUpdate {
                plugin: key.clone(),
                scope: scope.to_string(),
                project_dir: if scope == "user" { None } else { inst.project_path.clone() },
                accept_command: accept.cloned(),
            };
            let reason = "Claude Code manages marketplace plugins; they are updated with its CLI.".to_string();
            if run.validate().is_ok() {
                return Some((vec![run.display()], reason, Some(run)));
            }
            let mut cmd = format!("claude plugin update {} --scope {scope}", crate::adapters::claude_code::shell_quote(Path::new(&key)));
            if let Some(p) = &inst.project_path {
                cmd = format!("cd {} && {cmd}", crate::adapters::claude_code::shell_quote(p));
            }
            Some((vec![cmd], reason, None))
        }
        (ToolId::Codex, Origin::Marketplace) => {
            let key = inst.tool_key.clone().unwrap_or_else(|| inst.name.clone());
            Some((
                vec![format!("codex plugin remove {key}"), format!("codex plugin add {key}")],
                "Codex has no documented plugin update command; reinstalling fetches the marketplace's current version.".into(),
                None,
            ))
        }
        _ => None,
    }
}

/// Clones each (url, commit) once per plan.
struct Fetcher<'a> {
    state: &'a AppState,
    dir: PathBuf,
    cache: HashMap<(String, String), PathBuf>,
}

impl Fetcher<'_> {
    async fn checkout(&mut self, url: &str, commit: &str) -> anyhow::Result<PathBuf> {
        if let Some(p) = self.cache.get(&(url.to_string(), commit.to_string())) {
            return Ok(p.clone());
        }
        let dest = self.dir.join(format!("c{}", self.cache.len()));
        self.state.git.clone_at(url, Some(commit), &dest).await?;
        for link in self.state.git.tracked_symlinks(&dest).await.unwrap_or_default() {
            if let Ok(p) = filesystem::safe_join(&dest, &link) {
                let _ = std::fs::remove_file(p);
            }
        }
        self.cache.insert((url.to_string(), commit.to_string()), dest.clone());
        Ok(dest)
    }
}

fn package_dir(checkout: &Path, subpath: Option<&str>) -> anyhow::Result<PathBuf> {
    match subpath.filter(|s| !s.is_empty()) {
        Some(s) => filesystem::safe_join(checkout, s),
        None => Ok(checkout.to_path_buf()),
    }
}

fn files_of(path: &Path) -> BTreeMap<String, String> {
    inventory::fingerprint(path).map(|(_, f)| f).unwrap_or_default()
}

pub async fn plan(
    state: &AppState,
    installation_ids: &[String],
    policy: ConflictPolicy,
    include_pinned: bool,
    accept_commands: &HashMap<String, String>,
) -> AppResult<UpdatePlan> {
    if installation_ids.is_empty() {
        return Err(AppError::bad_request("nothing_selected", "Select at least one installation."));
    }
    let plan_id = uuid::Uuid::now_v7().to_string();
    let mut fetcher = Fetcher { state, dir: state.config.staging_dir().join(format!("update-{plan_id}")), cache: HashMap::new() };
    let ctx = state.adapter_context();
    let mut units = Vec::new();
    for inst in stored::load_many(&state.db, installation_ids).await? {
        let status = UpdateStatus::parse(&inst.update_status).unwrap_or(UpdateStatus::Unknown);
        let pinned_change = status == UpdateStatus::PinnedNewer;
        let mut unit = UpdateUnit {
            installation_id: inst.id.clone(),
            name: inst.name.clone(),
            tool: inst.tool,
            kind: inst.kind,
            scope: inst.scope,
            project_id: inst.project_id.clone(),
            project_name: inst.project_name.clone(),
            path: inst.path.clone(),
            source_url: inst.source_url.clone(),
            from_version: inst.version.clone().or_else(|| inst.source_commit.as_deref().map(short)),
            from_commit: inst.source_commit.clone(),
            to_version: inst.available_version.clone(),
            to_commit: inst.available_commit.clone(),
            to_ref: if pinned_change && inst.source_ref_kind.as_deref() == Some("tag") {
                inst.available_version.clone()
            } else {
                inst.source_ref.clone()
            },
            pinned_change,
            mechanism: Mechanism::Unsupported,
            commands: vec![],
            reason: None,
            runnable: false,
            run_via: None,
            runner_reason: None,
            blocked: None,
            changes: FileDiff::default(),
            local_modifications: None,
            conflicts: vec![],
            preserved_files: vec![],
            baseline_known: false,
            also_affected: vec![],
            summary: inst.update_summary.clone(),
            staged_package: None,
            new_files: BTreeMap::new(),
            adopt: false,
            subpath: inst.source_subpath.clone(),
            ref_kind: inst.source_ref_kind.clone().unwrap_or_else(|| "default".into()),
            run_command: None,
        };
        unit.also_affected = stored::by_path(&state.db, &inst.path.display().to_string())
            .await?
            .iter()
            .filter(|o| o.id != inst.id)
            .map(|o| o.tool)
            .chain(adapters::loaders_of(&ctx.home, &inst.path))
            .filter(|t| *t != inst.tool)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();

        if !matches!(status, UpdateStatus::Available | UpdateStatus::PinnedNewer) {
            unit.blocked = Some("No update is available (check for updates first).".into());
            units.push(unit);
            continue;
        }
        if pinned_change && !include_pinned {
            unit.blocked = Some("Pinned to a specific version; turn on \"Include pinned installations\" to move it.".into());
            units.push(unit);
            continue;
        }
        if let Some((commands, reason, run)) = commands_for(&inst, accept_commands.get(&inst.id)) {
            unit.mechanism = Mechanism::Command;
            unit.commands = commands;
            unit.reason = Some(reason);
            if run.is_some() {
                let runner = host_commands::status(&state.config);
                unit.runnable = runner.available;
                unit.run_via = runner.available.then_some(runner.mode);
                unit.runner_reason = runner.reason;
            }
            unit.run_command = run;
            units.push(unit);
            continue;
        }
        if inst.format == crate::core::Format::OpenCodePlugin && inst.tool_key.is_some() {
            unit.mechanism = Mechanism::Command;
            unit.commands = vec![];
            unit.reason = Some(format!(
                "Edit the version in the \"plugin\" list of {} to {}; OpenCode installs npm plugins at startup.",
                inst.path.display(),
                inst.available_version.clone().unwrap_or_default()
            ));
            units.push(unit);
            continue;
        }
        let managed = inventory::managed_for(&state.db, &inst.path.display().to_string()).await?;
        let (Some(url), Some(target)) = (inst.source_url.clone(), inst.available_commit.clone()) else {
            unit.reason = Some("The origin or the target revision is unknown.".into());
            units.push(unit);
            continue;
        };
        if inst.read_only || !inst.path.is_dir() {
            unit.reason = Some("Only package folders that the tool does not manage itself can be updated by GinHub.".into());
            units.push(unit);
            continue;
        }
        if let Err(e) = state.safe.check_writable(&inst.path, false) {
            unit.reason = Some(format!("{e}"));
            units.push(unit);
            continue;
        }
        unit.mechanism = Mechanism::Hub;
        unit.adopt = managed.as_ref().is_none_or(|m| m.adopted);

        // Fetch the target content.
        let new_pkg = match fetcher.checkout(&url, &target).await.and_then(|c| package_dir(&c, inst.source_subpath.as_deref())) {
            Ok(p) if p.exists() => p,
            Ok(_) => {
                unit.blocked = Some("The package folder does not exist at the target revision.".into());
                units.push(unit);
                continue;
            }
            Err(e) => {
                unit.blocked = Some(format!("Cannot download the update: {e:#}"));
                units.push(unit);
                continue;
            }
        };
        let current = files_of(&inst.path);
        let new_files = files_of(&new_pkg);
        // Baseline = files originally installed.
        let baseline: Option<BTreeMap<String, String>> = match (&managed, &inst.source_commit) {
            (Some(m), _) => Some(m.files.clone()),
            (None, Some(c)) if c.len() == 40 => {
                match fetcher.checkout(&url, c).await.and_then(|co| package_dir(&co, inst.source_subpath.as_deref())) {
                    Ok(p) if p.exists() => Some(files_of(&p)),
                    _ => None,
                }
            }
            _ => None,
        };
        unit.baseline_known = baseline.is_some();
        unit.changes = FileDiff::between(&current, &new_files);
        if let Some(base) = &baseline {
            let local = FileDiff::between(base, &current);
            let upstream = FileDiff::between(base, &new_files);
            let upstream_touched: std::collections::BTreeSet<String> = upstream.all().into_iter().collect();
            unit.conflicts = local.added.iter().chain(&local.modified).filter(|f| upstream_touched.contains(*f)).cloned().collect();
            unit.preserved_files = local.added.iter().filter(|f| !new_files.contains_key(*f)).cloned().collect();
            // Files the user deleted locally and upstream changed are conflicts too.
            unit.conflicts.extend(local.removed.iter().filter(|f| upstream.modified.contains(f)).cloned());
            unit.conflicts.sort();
            unit.conflicts.dedup();
            unit.local_modifications = Some(local);
        }
        unit.staged_package = Some(new_pkg);
        unit.new_files = new_files;
        units.push(unit);
    }
    let executable = units
        .iter()
        .filter(|u| (u.mechanism == Mechanism::Hub || (u.mechanism == Mechanism::Command && u.runnable)) && u.blocked.is_none())
        .count();
    let commands_only = units.iter().filter(|u| u.mechanism == Mechanism::Command && !u.runnable && u.blocked.is_none()).count();
    let plan = UpdatePlan {
        plan_id: plan_id.clone(),
        policy,
        blocked: units.len() - executable - commands_only,
        units,
        executable,
        commands_only,
    };
    state.plans.put_with_id(format!("update:{plan_id}"), plan.clone());
    Ok(plan)
}

pub async fn execute(state: &AppState, plan_id: &str) -> AppResult<String> {
    let plan: UpdatePlan = state
        .plans
        .take(&format!("update:{plan_id}"))
        .ok_or_else(|| AppError::bad_request("plan_expired", "The plan expired or was already executed."))?;
    let batch_id = uuid::Uuid::now_v7().to_string();
    let mut ops = Vec::new();
    for unit in &plan.units {
        let op = operations::create(
            state,
            NewOperation {
                batch_id: Some(batch_id.clone()),
                kind: Some(OperationKind::Update),
                tool: Some(unit.tool),
                scope: Some(unit.scope),
                project_id: unit.project_id.clone(),
                installation_id: Some(unit.installation_id.clone()),
                integration_name: Some(unit.name.clone()),
                from_version: unit.from_version.clone(),
                to_version: unit.to_version.clone(),
                details: json!({
                    "path": unit.path, "source_url": unit.source_url, "from_commit": unit.from_commit, "to_commit": unit.to_commit,
                    "to_ref": unit.to_ref, "changes": unit.changes, "conflicts": unit.conflicts, "policy": plan.policy,
                    "preserved_files": unit.preserved_files, "mechanism": unit.mechanism, "commands": unit.commands,
                    "also_affected": unit.also_affected, "runnable": unit.runnable,
                }),
            },
        )
        .await?;
        ops.push((op, unit.clone()));
    }
    let st = state.clone();
    let bid = batch_id.clone();
    let policy = plan.policy;
    let staging = state.config.staging_dir().join(format!("update-{plan_id}"));
    crate::operations::begin_batch(state, &batch_id);
    tokio::spawn(async move {
        let guard = st.op_lock.lock().await;
        let mut recheck: Vec<(ToolId, String)> = Vec::new();
        for (op, unit) in ops {
            if let Some(reason) = &unit.blocked {
                operations::finish(&st, &op, OperationStatus::Skipped, Some(reason), None).await;
                continue;
            }
            match unit.mechanism {
                Mechanism::Command if unit.runnable && unit.run_command.is_some() => {
                    if run_command_unit(&st, &op, &unit).await
                        && let Some(HostCommand::ClaudePluginUpdate { plugin, .. }) = &unit.run_command
                    {
                        recheck.push((unit.tool, plugin.clone()));
                    }
                }
                Mechanism::Command => {
                    operations::finish(
                        &st,
                        &op,
                        OperationStatus::Skipped,
                        Some("Run the listed commands in a terminal; GinHub does not run them."),
                        None,
                    )
                    .await
                }
                Mechanism::Unsupported => operations::finish(&st, &op, OperationStatus::Skipped, unit.reason.as_deref(), None).await,
                Mechanism::Hub => match apply_unit(&st, &op, &unit, policy).await {
                    Ok(()) => {
                        operations::finish(&st, &op, OperationStatus::Succeeded, Some("Updated and verified. A backup was kept."), None)
                            .await
                    }
                    Err((e, restored)) => operations::fail(&st, &op, &format!("{e:#}"), restored).await,
                },
            }
        }
        drop(guard);
        let _ = filesystem::remove_path(&staging);
        if let Err(e) = inventory::scan(&st, "operation").await {
            tracing::error!(error = %e, "post-update scan failed");
        }
        // Updated by the tool's CLI: the plugin usually moved to a new cache
        // folder, so refresh the update state of what the scan found.
        for (tool, key) in recheck {
            let ids: Vec<String> =
                sqlx::query_scalar("SELECT id FROM installations WHERE tool = ? AND tool_key = ? AND missing_since IS NULL")
                    .bind(tool.as_str())
                    .bind(&key)
                    .fetch_all(&st.db)
                    .await
                    .unwrap_or_default();
            if !ids.is_empty()
                && let Err(e) = crate::update_manager::check(&st, Some(&ids)).await
            {
                tracing::warn!(error = %e, "update check after a CLI update failed");
            }
        }
        operations::publish_batch_finished(&st, &bid).await;
    });
    Ok(batch_id)
}

/// Runs the tool's own update command for one unit. Returns true when the
/// installation should be checked for updates again.
async fn run_command_unit(state: &AppState, op: &str, unit: &UpdateUnit) -> bool {
    let Some(cmd) = &unit.run_command else { return false };
    operations::progress(state, op, 20, "Running the tool's update command").await;
    let out = match host_commands::run(&state.config, cmd).await {
        Ok(out) => out,
        Err(e) => {
            operations::fail(state, op, &format!("{e:#}"), None).await;
            return false;
        }
    };
    operations::merge_details(
        state,
        op,
        json!({ "command": cmd.display(), "exit_code": out.exit_code, "output": out.combined(), "duration_ms": out.duration_ms,
                "via": out.via, "timed_out": out.timed_out }),
    )
    .await;
    match host_commands::claude_plugin_result(&out) {
        ClaudePluginResult::Updated(_) => {
            operations::finish(
                state,
                op,
                OperationStatus::Succeeded,
                Some("Updated by the tool's CLI. Restart the tool to load the new version."),
                None,
            )
            .await;
            true
        }
        ClaudePluginResult::UpToDate { version, .. } => {
            let message = match version {
                Some(v) => format!(
                    "Nothing changed: Claude Code says {v} is the newest version its marketplace offers. The marketplace decides which version Claude Code installs."
                ),
                None => "Nothing changed: Claude Code says this is the newest version its marketplace offers. The marketplace decides which version Claude Code installs.".to_string(),
            };
            operations::finish(state, op, OperationStatus::Skipped, Some(&message), None).await;
            true
        }
        ClaudePluginResult::NeedsApproval { command, sha256, .. } => {
            operations::merge_details(state, op, json!({ "approval": { "command": command, "sha256": sha256 } })).await;
            operations::finish(
                state,
                op,
                OperationStatus::Failed,
                None,
                Some("The marketplace declares a command that must be approved before this update runs."),
            )
            .await;
            false
        }
        ClaudePluginResult::Failed { message, .. } => {
            operations::fail(state, op, &message, None).await;
            false
        }
    }
}

async fn apply_unit(state: &AppState, op: &str, unit: &UpdateUnit, policy: ConflictPolicy) -> Result<(), (anyhow::Error, Option<bool>)> {
    let pkg = unit.staged_package.clone().ok_or_else(|| (anyhow::anyhow!("the update was not prepared"), None))?;
    if !pkg.exists() {
        return Err((anyhow::anyhow!("the downloaded update is no longer available; plan the update again"), None));
    }
    let path_str = unit.path.display().to_string();
    let previous = inventory::managed_for(&state.db, &path_str).await.map_err(|e| (e.into(), None))?;

    operations::progress(state, op, 15, "Creating backup").await;
    let backup = backups::create(
        state,
        backups::BackupInput {
            installation_id: Some(&unit.installation_id),
            operation_id: Some(op),
            tool: Some(unit.tool),
            path: &unit.path,
            include_content: true,
            config_files: vec![],
            metadata: json!({ "previous_managed": previous }),
        },
    )
    .await
    .map_err(|e| (e, None))?;
    operations::set_backup(state, op, &backup.id).await;

    operations::progress(state, op, 40, "Preparing new files").await;
    // Final content = upstream package + preserved local files (+ kept local
    // versions of conflicting files under the keep_local policy).
    let keep: Vec<String> = match policy {
        ConflictPolicy::KeepLocal => {
            let mut k = unit.preserved_files.clone();
            if let Some(local) = &unit.local_modifications {
                k.extend(local.modified.iter().cloned());
                k.extend(local.added.iter().cloned());
            }
            k
        }
        ConflictPolicy::Overwrite => unit.preserved_files.clone(),
    };
    let final_dir = state.config.staging_dir().join(format!("final-{op}"));
    let (src, cur, fin, keep2) = (pkg.clone(), unit.path.clone(), final_dir.clone(), keep.clone());
    let prepared = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        filesystem::copy_tree(&src, &fin)?;
        for rel in &keep2 {
            let from = filesystem::safe_join(&cur, rel)?;
            let to = filesystem::safe_join(&fin, rel)?;
            if from.is_file() {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&from, &to)?;
            }
        }
        Ok(())
    })
    .await;
    match prepared {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let _ = filesystem::remove_path(&final_dir);
            return Err((e, None));
        }
        Err(e) => return Err((e.into(), None)),
    }

    operations::progress(state, op, 65, "Replacing files").await;
    let safe = state.safe.clone();
    let (fin, target) = (final_dir.clone(), unit.path.clone());
    let swapped = {
        let _scan = state.scan_lock.lock().await;
        tokio::task::spawn_blocking(move || backups::swap_in(&safe, &fin, false, &target)).await
    };
    let _ = filesystem::remove_path(&final_dir);
    let swap_err = match swapped {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e),
        Err(e) => Some(e.into()),
    };
    if let Some(e) = swap_err {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((e, Some(restored)));
    }

    operations::progress(state, op, 85, "Verifying").await;
    if let Err(e) = verify_package(&unit.path, unit.kind, None) {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((e, Some(restored)));
    }
    let ts = now_str();
    let baseline_hash = inventory::fingerprint(&pkg).map(|(h, _)| h).unwrap_or_default();
    let ref_kind = if unit.pinned_change && unit.ref_kind == "commit" { "commit".to_string() } else { unit.ref_kind.clone() };
    let pinned = matches!(ref_kind.as_str(), "tag" | "commit");
    let installed_at = previous.as_ref().map(|p| p.installed_at.clone()).unwrap_or_else(|| ts.clone());
    let record = sqlx::query(
        "INSERT INTO managed_packages (path, kind, format, name, source_url, source_ref, source_ref_kind, source_commit, source_subpath,
            pinned, installed_at, updated_at, baseline_hash, files, operation_id, adopted)
         VALUES (?, ?, (SELECT format FROM installations WHERE id = ?), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(path) DO UPDATE SET source_ref = excluded.source_ref, source_ref_kind = excluded.source_ref_kind,
            source_commit = excluded.source_commit, pinned = excluded.pinned, updated_at = excluded.updated_at,
            baseline_hash = excluded.baseline_hash, files = excluded.files, operation_id = excluded.operation_id",
    )
    .bind(&path_str)
    .bind(unit.kind.as_str())
    .bind(&unit.installation_id)
    .bind(&unit.name)
    .bind(&unit.source_url)
    .bind(&unit.to_ref)
    .bind(&ref_kind)
    .bind(&unit.to_commit)
    .bind(&unit.subpath)
    .bind(pinned as i64)
    .bind(&installed_at)
    .bind(&ts)
    .bind(&baseline_hash)
    .bind(serde_json::to_string(&unit.new_files).unwrap_or_default())
    .bind(op)
    .bind((unit.adopt && previous.is_none()) as i64)
    .execute(&state.db)
    .await;
    if let Err(e) = record {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((anyhow::anyhow!("cannot record the new version: {e}"), Some(restored)));
    }
    let _ = sqlx::query(
        "UPDATE installations SET update_status = 'up_to_date', available_version = NULL, available_commit = NULL, update_summary = NULL,
            update_error = NULL, update_checked_at = ? WHERE path = ?",
    )
    .bind(&ts)
    .bind(&path_str)
    .execute(&state.db)
    .await;
    // Compatibility is re-evaluated by the next scan (its basis changed).
    operations::merge_details(state, op, json!({ "kept_local_files": keep, "backup_files": backup.file_count })).await;
    Ok(())
}
