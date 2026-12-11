//! Enabling and disabling installations through each tool's own mechanism
//! (configuration entries). Tools without a documented mechanism are
//! reported as such; nothing is simulated.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::json;

use crate::adapters::Resolution;
use crate::core::{InstallStatus, Mechanism, OperationKind, OperationStatus, Scope, ToolId};
use crate::error::{AppError, AppResult};
use crate::filesystem::{self, config_edit};
use crate::inventory::{self, stored};
use crate::operations::{self, NewOperation, backups};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct ToggleUnit {
    pub installation_id: String,
    pub name: String,
    pub tool: ToolId,
    pub scope: Scope,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub path: PathBuf,
    pub current_status: InstallStatus,
    pub mechanism: Mechanism,
    pub config_changes: Vec<config_edit::EditPreview>,
    pub commands: Vec<String>,
    pub reason: Option<String>,
    pub blocked: Option<String>,
    pub restart_note: &'static str,
    #[serde(skip)]
    edits: Vec<config_edit::ConfigEdit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TogglePlan {
    pub plan_id: String,
    pub enable: bool,
    pub units: Vec<ToggleUnit>,
    pub executable: usize,
}

pub async fn plan(state: &AppState, installation_ids: &[String], enable: bool) -> AppResult<TogglePlan> {
    if installation_ids.is_empty() {
        return Err(AppError::bad_request("nothing_selected", "Select at least one installation."));
    }
    let ctx = state.adapter_context();
    let mut units = Vec::new();
    for inst in stored::load_many(&state.db, installation_ids).await? {
        let adapter = state.adapter(inst.tool).ok_or_else(|| AppError::bad_request("unknown_tool", "Unknown tool."))?;
        let mut unit = ToggleUnit {
            installation_id: inst.id.clone(),
            name: inst.name.clone(),
            tool: inst.tool,
            scope: inst.scope,
            project_id: inst.project_id.clone(),
            project_name: inst.project_name.clone(),
            path: inst.path.clone(),
            current_status: inst.status,
            mechanism: Mechanism::Unsupported,
            config_changes: vec![],
            commands: vec![],
            reason: None,
            blocked: None,
            restart_note: adapter.usage(inst.kind).restart,
            edits: vec![],
        };
        let already = (enable && inst.status == InstallStatus::Active) || (!enable && inst.status == InstallStatus::Disabled);
        let resolution = adapter.toggle(&ctx, &inst.view(), enable);
        unit.mechanism = resolution.mechanism();
        match resolution {
            Resolution::Hub(edits) => {
                for edit in edits {
                    if let Err(e) = state.safe.check_writable(&edit.file, false) {
                        unit.blocked = Some(format!("cannot modify {}: {e}", edit.file.display()));
                        continue;
                    }
                    match config_edit::preview(&edit) {
                        Ok(p) => {
                            if p.changed {
                                unit.config_changes.push(p);
                            }
                            unit.edits.push(edit);
                        }
                        Err(e) => unit.blocked = Some(format!("cannot update {}: {e}", edit.file.display())),
                    }
                }
                if unit.blocked.is_none() && unit.config_changes.is_empty() {
                    unit.blocked =
                        Some(if already { "Already in the requested state.".into() } else { "No configuration change is needed.".into() });
                }
            }
            Resolution::Command { commands, reason } => {
                unit.commands = commands;
                unit.reason = Some(reason);
            }
            Resolution::Unsupported { reason } => unit.reason = Some(reason),
        }
        if inst.missing {
            unit.blocked = Some("This installation no longer exists on disk.".into());
        }
        units.push(unit);
    }
    let executable = units.iter().filter(|u| u.mechanism == Mechanism::Hub && u.blocked.is_none()).count();
    let plan = TogglePlan { plan_id: uuid::Uuid::now_v7().to_string(), enable, units, executable };
    state.plans.put_with_id(format!("toggle:{}", plan.plan_id), plan.clone());
    Ok(plan)
}

pub async fn execute(state: &AppState, plan_id: &str) -> AppResult<String> {
    let plan: TogglePlan = state
        .plans
        .take(&format!("toggle:{plan_id}"))
        .ok_or_else(|| AppError::bad_request("plan_expired", "The plan expired or was already executed."))?;
    let batch_id = uuid::Uuid::now_v7().to_string();
    let kind = if plan.enable { OperationKind::Enable } else { OperationKind::Disable };
    let mut ops = Vec::new();
    for unit in &plan.units {
        let op = operations::create(
            state,
            NewOperation {
                batch_id: Some(batch_id.clone()),
                kind: Some(kind),
                tool: Some(unit.tool),
                scope: Some(unit.scope),
                project_id: unit.project_id.clone(),
                installation_id: Some(unit.installation_id.clone()),
                integration_name: Some(unit.name.clone()),
                details: json!({ "path": unit.path, "config_changes": unit.config_changes, "commands": unit.commands, "mechanism": unit.mechanism }),
                ..Default::default()
            },
        )
        .await?;
        ops.push((op, unit.clone()));
    }
    let st = state.clone();
    let bid = batch_id.clone();
    let enable = plan.enable;
    crate::operations::begin_batch(state, &batch_id);
    tokio::spawn(async move {
        let guard = st.op_lock.lock().await;
        let mut applied = Vec::new();
        for (op, unit) in ops {
            if let Some(reason) = &unit.blocked {
                operations::finish(&st, &op, OperationStatus::Skipped, Some(reason), None).await;
                continue;
            }
            match unit.mechanism {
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
                Mechanism::Hub => match apply(&st, &op, &unit).await {
                    Ok(()) => applied.push((op, unit)),
                    Err((e, restored)) => operations::fail(&st, &op, &format!("{e:#}"), restored).await,
                },
            }
        }
        drop(guard);
        if let Err(e) = inventory::scan(&st, "operation").await {
            tracing::error!(error = %e, "post-toggle scan failed");
        }
        // Verify the tool configuration now reads the requested state.
        for (op, unit) in applied {
            let status = stored::load(&st.db, &unit.installation_id).await.ok().flatten().map(|i| i.status);
            let wanted = if enable { InstallStatus::Active } else { InstallStatus::Disabled };
            if status == Some(wanted) {
                operations::finish(&st, &op, OperationStatus::Succeeded, Some(unit.restart_note), None).await;
            } else {
                operations::finish(
                    &st,
                    &op,
                    OperationStatus::Succeeded,
                    Some("Configuration updated, but the tool's settings still report another state (another settings file may take precedence)."),
                    None,
                )
                .await;
            }
        }
        operations::publish_batch_finished(&st, &bid).await;
    });
    Ok(batch_id)
}

async fn apply(state: &AppState, op: &str, unit: &ToggleUnit) -> Result<(), (anyhow::Error, Option<bool>)> {
    operations::progress(state, op, 20, "Backing up configuration").await;
    let backup = backups::create(
        state,
        backups::BackupInput {
            installation_id: Some(&unit.installation_id),
            operation_id: Some(op),
            tool: Some(unit.tool),
            path: &unit.path,
            include_content: false,
            config_files: unit.edits.iter().map(|e| e.file.clone()).collect(),
            metadata: json!({ "config_only": true }),
        },
    )
    .await
    .map_err(|e| (e, None))?;
    operations::set_backup(state, op, &backup.id).await;
    operations::progress(state, op, 60, "Updating configuration").await;
    let edits = unit.edits.clone();
    let safe = state.safe.clone();
    let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        for edit in &edits {
            safe.check_writable(&edit.file, false)?;
            let current = config_edit::read_optional(&edit.file)?;
            let rendered = config_edit::render(edit, current.as_deref())?;
            if current.as_deref() != Some(rendered.as_str()) {
                filesystem::atomic_write(&edit.file, rendered.as_bytes())?;
            }
        }
        Ok(())
    })
    .await;
    let failure = match result {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e),
        Err(e) => Some(e.into()),
    };
    if let Some(e) = failure {
        let restored = backups::restore(state, &backup.id).await.is_ok();
        return Err((e, Some(restored)));
    }
    Ok(())
}
