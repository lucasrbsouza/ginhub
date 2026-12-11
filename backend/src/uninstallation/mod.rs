//! Removal of installations: preview → confirmation → backup → removal.
//!
//! Only the folder (or file) identified as the installation and the
//! configuration entries the adapter lists are touched. When several tools
//! load the same folder, the plan says so: removing it affects all of them.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::{Value, json};

use crate::adapters::Resolution;
use crate::core::{Mechanism, OperationKind, OperationStatus, Scope, ToolId};
use crate::error::{AppError, AppResult};
use crate::filesystem::{self, config_edit};
use crate::inventory::{self, stored};
use crate::operations::{self, NewOperation, backups};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct AffectedInstallation {
    pub id: String,
    pub tool: ToolId,
    pub name: String,
    pub scope: Scope,
    pub project_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemovalUnit {
    pub key: String,
    pub installation_ids: Vec<String>,
    pub name: String,
    pub tool: ToolId,
    pub scope: Scope,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub path: PathBuf,
    pub mechanism: Mechanism,
    pub paths: Vec<PathBuf>,
    pub file_count: usize,
    pub total_bytes: u64,
    pub config_changes: Vec<config_edit::EditPreview>,
    pub commands: Vec<String>,
    pub reason: Option<String>,
    pub blocked: Option<String>,
    /// Installations of other tools that use the same folder and will lose it too.
    pub also_affected: Vec<AffectedInstallation>,
    pub managed_by_hub: bool,
    pub locally_modified: Option<bool>,
    #[serde(skip)]
    edits: Vec<config_edit::ConfigEdit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemovalPlan {
    pub plan_id: String,
    pub units: Vec<RemovalUnit>,
    pub executable: usize,
    pub commands_only: usize,
    pub blocked: usize,
}

pub async fn plan(state: &AppState, installation_ids: &[String]) -> AppResult<RemovalPlan> {
    if installation_ids.is_empty() {
        return Err(AppError::bad_request("nothing_selected", "Select at least one installation."));
    }
    let ctx = state.adapter_context();
    let selected = stored::load_many(&state.db, installation_ids).await?;
    if selected.is_empty() {
        return Err(AppError::not_found("installation"));
    }
    let mut units: Vec<RemovalUnit> = Vec::new();
    for inst in &selected {
        let adapter = state.adapter(inst.tool).ok_or_else(|| AppError::bad_request("unknown_tool", "Unknown tool."))?;
        let resolution = if inst.missing {
            Resolution::Unsupported { reason: "This installation no longer exists on disk.".into() }
        } else if inst.read_only {
            Resolution::Unsupported { reason: "Read-only installation (bundled with or synchronized by the tool).".into() }
        } else {
            adapter.removal(&ctx, &inst.view())
        };
        let mut unit = RemovalUnit {
            key: String::new(),
            installation_ids: vec![inst.id.clone()],
            name: inst.name.clone(),
            tool: inst.tool,
            scope: inst.scope,
            project_id: inst.project_id.clone(),
            project_name: inst.project_name.clone(),
            path: inst.path.clone(),
            mechanism: resolution.mechanism(),
            paths: vec![],
            file_count: 0,
            total_bytes: 0,
            config_changes: vec![],
            commands: vec![],
            reason: None,
            blocked: None,
            also_affected: vec![],
            managed_by_hub: inst.managed_by_hub,
            locally_modified: inst.locally_modified,
            edits: vec![],
        };
        match resolution {
            Resolution::Hub(spec) => {
                unit.key = format!("hub:{}", inst.path.display());
                for p in &spec.paths {
                    // Never remove anything outside the identified installation.
                    if !(p == &inst.path || p.starts_with(&inst.path)) {
                        unit.blocked = Some(format!("{} is outside the installation folder", p.display()));
                        continue;
                    }
                    if let Err(e) = state.safe.check_writable(p, false) {
                        unit.blocked = Some(format!("{e}. Check the Docker volume mounts."));
                        continue;
                    }
                    if p.is_dir() {
                        if let Ok(m) = filesystem::manifest(p) {
                            unit.file_count += m.files.len();
                            unit.total_bytes += m.total_bytes;
                        }
                    } else if let Ok(meta) = std::fs::metadata(p) {
                        unit.file_count += 1;
                        unit.total_bytes += meta.len();
                    }
                }
                unit.paths = spec.paths.clone();
                for edit in spec.config_edits {
                    if let Err(e) = state.safe.check_writable(&edit.file, false) {
                        unit.blocked = Some(format!("cannot modify {}: {e}", edit.file.display()));
                        continue;
                    }
                    match config_edit::preview(&edit) {
                        Ok(p) if p.changed => {
                            unit.config_changes.push(p);
                            unit.edits.push(edit);
                        }
                        Ok(_) => {}
                        Err(e) => unit.blocked = Some(format!("cannot update {}: {e}", edit.file.display())),
                    }
                }
                let others = stored::by_path(&state.db, &inst.path.display().to_string()).await?;
                unit.also_affected = others
                    .iter()
                    .filter(|o| o.id != inst.id)
                    .map(|o| AffectedInstallation {
                        id: o.id.clone(),
                        tool: o.tool,
                        name: o.name.clone(),
                        scope: o.scope,
                        project_name: o.project_name.clone(),
                    })
                    .collect();
            }
            Resolution::Command { commands, reason } => {
                unit.key = format!("cmd:{}", inst.id);
                unit.commands = commands;
                unit.reason = Some(reason);
            }
            Resolution::Unsupported { reason } => {
                unit.key = format!("none:{}", inst.id);
                unit.reason = Some(reason);
            }
        }
        if let Some(existing) = units.iter_mut().find(|u| u.key == unit.key) {
            existing.installation_ids.push(inst.id.clone());
            existing.also_affected.retain(|a| a.id != inst.id);
            for e in unit.edits {
                if !existing.edits.iter().any(|x| x.file == e.file && x.description == e.description) {
                    if let Ok(p) = config_edit::preview(&e) {
                        existing.config_changes.push(p);
                    }
                    existing.edits.push(e);
                }
            }
        } else {
            units.push(unit);
        }
    }
    let executable = units.iter().filter(|u| u.mechanism == Mechanism::Hub && u.blocked.is_none()).count();
    let commands_only = units.iter().filter(|u| u.mechanism == Mechanism::Command).count();
    let plan = RemovalPlan {
        plan_id: uuid::Uuid::now_v7().to_string(),
        blocked: units.len() - executable - commands_only,
        units,
        executable,
        commands_only,
    };
    state.plans.put_with_id(format!("remove:{}", plan.plan_id), plan.clone());
    Ok(plan)
}

pub async fn execute(state: &AppState, plan_id: &str) -> AppResult<String> {
    let plan: RemovalPlan = state
        .plans
        .take(&format!("remove:{plan_id}"))
        .ok_or_else(|| AppError::bad_request("plan_expired", "The plan expired or was already executed."))?;
    let batch_id = uuid::Uuid::now_v7().to_string();
    let mut ops = Vec::new();
    for unit in &plan.units {
        let op = operations::create(
            state,
            NewOperation {
                batch_id: Some(batch_id.clone()),
                kind: Some(OperationKind::Remove),
                tool: Some(unit.tool),
                scope: Some(unit.scope),
                project_id: unit.project_id.clone(),
                installation_id: unit.installation_ids.first().cloned(),
                integration_name: Some(unit.name.clone()),
                details: json!({
                    "path": unit.path, "paths": unit.paths, "config_changes": unit.config_changes, "commands": unit.commands,
                    "mechanism": unit.mechanism, "also_affected": unit.also_affected,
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
        let guard = st.op_lock.lock().await;
        for (op, unit) in ops {
            match (unit.mechanism, &unit.blocked) {
                (_, Some(reason)) => operations::finish(&st, &op, OperationStatus::Skipped, Some(reason), None).await,
                (Mechanism::Command, _) => {
                    operations::finish(
                        &st,
                        &op,
                        OperationStatus::Skipped,
                        Some("Run the listed commands in a terminal; GinHub does not run them."),
                        None,
                    )
                    .await
                }
                (Mechanism::Unsupported, _) => operations::finish(&st, &op, OperationStatus::Skipped, unit.reason.as_deref(), None).await,
                (Mechanism::Hub, None) => match remove_unit(&st, &op, &unit).await {
                    Ok(()) => operations::finish(&st, &op, OperationStatus::Succeeded, Some("Removed. A backup was kept."), None).await,
                    Err((e, restored)) => operations::fail(&st, &op, &format!("{e:#}"), restored).await,
                },
            }
        }
        drop(guard);
        if let Err(e) = inventory::scan(&st, "operation").await {
            tracing::error!(error = %e, "post-removal scan failed");
        }
        operations::publish_batch_finished(&st, &bid).await;
    });
    Ok(batch_id)
}

async fn remove_unit(state: &AppState, op: &str, unit: &RemovalUnit) -> Result<(), (anyhow::Error, Option<bool>)> {
    operations::progress(state, op, 15, "Creating backup").await;
    let previous = inventory::managed_for(&state.db, &unit.path.display().to_string()).await.map_err(|e| (e.into(), None))?;
    let backup = backups::create(
        state,
        backups::BackupInput {
            installation_id: unit.installation_ids.first().map(String::as_str),
            operation_id: Some(op),
            tool: Some(unit.tool),
            path: &unit.path,
            include_content: true,
            config_files: unit.edits.iter().map(|e| e.file.clone()).collect(),
            metadata: json!({ "previous_managed": previous }),
        },
    )
    .await
    .map_err(|e| (e, None))?;
    operations::set_backup(state, op, &backup.id).await;

    operations::progress(state, op, 50, "Removing files").await;
    let paths = unit.paths.clone();
    let edits = unit.edits.clone();
    let safe = state.safe.clone();
    let result = {
        let _scan = state.scan_lock.lock().await;
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            for p in &paths {
                safe.check_writable(p, false)?;
                if std::fs::symlink_metadata(p).is_ok() {
                    filesystem::remove_path(p)?;
                }
            }
            for edit in &edits {
                let current = config_edit::read_optional(&edit.file)?;
                let rendered = config_edit::render(edit, current.as_deref())?;
                if current.as_deref() != Some(rendered.as_str()) {
                    filesystem::atomic_write(&edit.file, rendered.as_bytes())?;
                }
            }
            Ok(())
        })
        .await
    };
    let failure = match result {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e),
        Err(e) => Some(e.into()),
    };
    if let Some(e) = failure {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((e, Some(restored)));
    }
    let path = unit.path.display().to_string();
    let _ = sqlx::query("DELETE FROM managed_packages WHERE path = ?").bind(&path).execute(&state.db).await;
    let _ = sqlx::query("DELETE FROM installations WHERE path = ?").bind(&path).execute(&state.db).await;
    operations::merge_details(state, op, json!({ "backup_files": backup.file_count, "removed": unit.paths })).await;
    Ok(())
}

/// Rollback of one operation: restores its backup, touching only that
/// installation, and re-establishes GinHub's ownership record.
#[derive(Debug, Clone, Serialize)]
pub struct RollbackPlan {
    pub operation: Value,
    pub backup_id: String,
    pub original_path: PathBuf,
    pub restores_content: bool,
    pub removes_path: bool,
    pub config_files: Vec<PathBuf>,
    pub backup_created_at: String,
    pub file_count: i64,
}

pub async fn rollback_plan(state: &AppState, operation_id: &str) -> AppResult<RollbackPlan> {
    let op = operations::get(&state.db, operation_id).await?.ok_or_else(|| AppError::not_found("operation"))?;
    let backup_id = op["backup_id"]
        .as_str()
        .ok_or_else(|| AppError::bad_request("no_backup", "This operation has no backup, so it cannot be rolled back automatically."))?
        .to_string();
    let backup =
        backups::get(state, &backup_id).await?.ok_or_else(|| AppError::bad_request("no_backup", "The backup no longer exists."))?;
    if !backup.restorable {
        return Err(AppError::bad_request("backup_expired", "The backup files were removed by the retention policy."));
    }
    if backup.restored_at.is_some() {
        return Err(AppError::bad_request("already_restored", "This backup was already restored."));
    }
    if !matches!(op["status"].as_str(), Some("succeeded" | "failed" | "interrupted")) {
        return Err(AppError::bad_request("not_finished", "The operation has not finished."));
    }
    state.safe.check_writable(&backup.original_path, false).map_err(|e| AppError::bad_request("not_writable", format!("{e}")))?;
    Ok(RollbackPlan {
        operation: op,
        backup_id,
        original_path: backup.original_path.clone(),
        restores_content: backup.content_path.is_some(),
        removes_path: backup.metadata.get("original_absent").and_then(Value::as_bool).unwrap_or(false),
        config_files: backup.config_files.iter().map(|c| c.original.clone()).collect(),
        backup_created_at: backup.created_at,
        file_count: backup.file_count,
    })
}

pub async fn rollback_execute(state: &AppState, operation_id: &str) -> AppResult<String> {
    let plan = rollback_plan(state, operation_id).await?;
    let op = operations::create(
        state,
        NewOperation {
            kind: Some(OperationKind::Rollback),
            tool: plan.operation["tool"].as_str().and_then(ToolId::parse),
            scope: plan.operation["scope"].as_str().and_then(Scope::parse),
            project_id: plan.operation["project_id"].as_str().map(String::from),
            installation_id: plan.operation["installation_id"].as_str().map(String::from),
            integration_name: plan.operation["integration_name"].as_str().map(String::from),
            from_version: plan.operation["to_version"].as_str().map(String::from),
            to_version: plan.operation["from_version"].as_str().map(String::from),
            details: json!({ "rolled_back_operation": operation_id, "backup_id": plan.backup_id, "path": plan.original_path }),
            ..Default::default()
        },
    )
    .await?;
    let st = state.clone();
    let op2 = op.clone();
    tokio::spawn(async move {
        let guard = st.op_lock.lock().await;
        operations::progress(&st, &op2, 30, "Restoring backup").await;
        let result = {
            let _scan = st.scan_lock.lock().await;
            backups::restore(&st, &plan.backup_id).await
        };
        match result {
            Ok(backup) => {
                let path = backup.original_path.display().to_string();
                let previous = backup.metadata.get("previous_managed").cloned().unwrap_or(Value::Null);
                restore_managed(&st, &path, &previous).await;
                operations::set_backup(&st, &op2, &plan.backup_id).await;
                operations::finish(&st, &op2, OperationStatus::Succeeded, Some("Previous state restored."), None).await;
            }
            Err(e) => operations::fail(&st, &op2, &format!("{e:#}"), None).await,
        }
        drop(guard);
        if let Err(e) = inventory::scan(&st, "operation").await {
            tracing::error!(error = %e, "post-rollback scan failed");
        }
    });
    Ok(op)
}

/// Writes back (or deletes) the ownership record saved in a backup.
pub async fn restore_managed(state: &AppState, path: &str, previous: &Value) {
    let _ = sqlx::query("DELETE FROM managed_packages WHERE path = ?").bind(path).execute(&state.db).await;
    if previous.is_null() {
        return;
    }
    let s = |k: &str| previous.get(k).and_then(Value::as_str).map(String::from);
    let files = previous.get("files").cloned().unwrap_or(json!({}));
    let r = sqlx::query(
        "INSERT INTO managed_packages (path, kind, format, name, source_url, source_ref, source_ref_kind, source_commit, source_subpath,
            pinned, installed_at, updated_at, baseline_hash, files, operation_id, adopted) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?)",
    )
    .bind(path)
    .bind(s("kind"))
    .bind(s("format"))
    .bind(s("name"))
    .bind(s("source_url"))
    .bind(s("source_ref"))
    .bind(s("source_ref_kind"))
    .bind(s("source_commit"))
    .bind(s("source_subpath"))
    .bind(previous.get("pinned").and_then(Value::as_bool).unwrap_or(false) as i64)
    .bind(s("installed_at"))
    .bind(s("updated_at"))
    .bind(s("baseline_hash"))
    .bind(files.to_string())
    .bind(previous.get("adopted").and_then(Value::as_bool).unwrap_or(false) as i64)
    .execute(&state.db)
    .await;
    if let Err(e) = r {
        tracing::error!(error = %e, path, "cannot restore ownership record");
    }
}
