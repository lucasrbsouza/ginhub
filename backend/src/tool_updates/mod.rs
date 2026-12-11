//! Version monitoring of the AI tools themselves, from the official
//! distribution channels listed in each adapter's `update_source()`.
//!
//! GinHub never updates a tool on its own. When the user asks for it and
//! confirms the exact command, it runs the tool's official update command
//! (see `host_commands`), then checks the installed version again.

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::time::now_str;
use crate::core::{NotificationCategory, OperationKind, OperationStatus, Priority, ToolId};
use crate::error::{AppError, AppResult};
use crate::host_commands::{self, HostCommand};
use crate::notifications::{self, NewNotification};
use crate::operations::{self, NewOperation};
use crate::sources::http::Fetched;
use crate::sources::registry;
use crate::state::AppState;

/// Official RPM repository of Antigravity for Linux (see docs/ADAPTERS.md).
pub const ANTIGRAVITY_RPM_REPO: &str = "https://us-central1-yum.pkg.dev/projects/antigravity-auto-updater-dev/antigravity-rpm";

#[derive(Debug, Clone, Serialize, Default)]
pub struct ToolCheck {
    pub tool: String,
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub source: Option<String>,
    pub update_available: Option<bool>,
    pub error: Option<String>,
}

fn parse_semver(v: &str) -> Option<semver::Version> {
    let v = v.trim().trim_start_matches('v');
    semver::Version::parse(v).ok().or_else(|| {
        let parts: Vec<&str> = v.split('.').collect();
        if parts.len() == 2 { semver::Version::parse(&format!("{v}.0")).ok() } else { None }
    })
}

/// Checks every detected tool. Failures of one source do not stop others.
pub async fn check(state: &AppState) -> anyhow::Result<Vec<ToolCheck>> {
    refresh_local_probe(state).await;
    let ctx = state.adapter_context();
    let mut results = Vec::new();
    for adapter in &state.adapters {
        let tool = adapter.id();
        // Detect now (not from the last scan) so a fresh start compares correctly.
        let det = adapter.detect(&ctx);
        let detected = det.detected;
        let installed: Option<String> = det.version.clone();
        sqlx::query(
            "INSERT INTO tools (id, detected, installed_version, version_source, version_detected_at, config_dirs, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET detected = excluded.detected, installed_version = excluded.installed_version,
                version_source = excluded.version_source,
                version_detected_at = CASE WHEN tools.installed_version IS excluded.installed_version THEN tools.version_detected_at ELSE excluded.version_detected_at END,
                updated_at = excluded.updated_at",
        )
        .bind(tool.as_str())
        .bind(detected as i64)
        .bind(&det.version)
        .bind(&det.version_source)
        .bind(now_str())
        .bind(serde_json::to_string(&det.config_dirs)?)
        .bind(now_str())
        .execute(&state.db)
        .await?;
        let src = adapter.update_source();
        let mut check = ToolCheck { tool: tool.as_str().into(), installed: installed.clone(), ..Default::default() };
        let mut extra = serde_json::Map::new();
        let mut notes_url: Option<String> = None;
        let mut changelog: Option<String> = None;
        let mut errors = Vec::new();

        if let Some(pkg) = src.npm_package {
            match registry::npm_latest(&state.http, pkg).await {
                Ok(Some(v)) => {
                    check.latest = Some(v);
                    check.source = Some(format!("npm registry ({pkg})"));
                }
                Ok(None) => errors.push(format!("npm package {pkg} not found")),
                Err(e) => errors.push(format!("npm: {e:#}")),
            }
        }
        if tool == ToolId::Antigravity {
            match registry::rpm_latest(&state.http, ANTIGRAVITY_RPM_REPO, "antigravity").await {
                Ok(Some(v)) => {
                    check.latest = Some(v);
                    check.source = Some("Antigravity official RPM repository".into());
                }
                Ok(None) => errors.push("antigravity package not found in the RPM repository".into()),
                Err(e) => errors.push(format!("rpm: {e:#}")),
            }
        }
        if let Some(repo) = src.github_repo {
            let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
            match registry::github_latest_release(&state.http, owner, name).await {
                Ok(Some(rel)) => {
                    let version = rel.tag.trim_start_matches(src.github_tag_prefix).to_string();
                    notes_url = Some(rel.url.clone());
                    extra.insert(
                        "github_release".into(),
                        json!({ "repo": repo, "tag": rel.tag, "version": version, "url": rel.url, "published_at": rel.published_at,
                                "notes": rel.body.map(|b| registry::truncate(&b, 6000)) }),
                    );
                    if check.latest.is_none() {
                        check.latest = Some(version);
                        check.source = Some(format!("GitHub releases ({repo})"));
                    }
                }
                Ok(None) => {}
                Err(e) => errors.push(format!("github: {e:#}")),
            }
        }
        if let (Some(url), Some(latest)) = (src.changelog_raw_url, check.latest.as_deref().and_then(parse_semver))
            && let Ok(Fetched::Ok { body, .. }) = state.http.get_text(url).await
        {
            let installed_v = installed.as_deref().and_then(parse_semver);
            changelog = registry::changelog_between(&body, installed_v.as_ref(), &latest);
            notes_url = notes_url.or_else(|| Some(url.replace("raw.githubusercontent.com", "github.com").replace("/main/", "/blob/main/")));
        }
        check.update_available = match (installed.as_deref().and_then(parse_semver), check.latest.as_deref().and_then(parse_semver)) {
            (Some(i), Some(l)) => Some(l > i),
            _ => None,
        };
        if !errors.is_empty() && check.latest.is_none() {
            check.error = Some(errors.join("; "));
        }
        extra.insert("update_command".into(), json!(src.update_command));
        extra.insert("docs_url".into(), json!(src.docs_url));
        if !errors.is_empty() {
            extra.insert("partial_errors".into(), json!(errors));
        }
        sqlx::query(
            "UPDATE tools SET latest_version = COALESCE(?, latest_version), latest_version_source = COALESCE(?, latest_version_source),
                latest_checked_at = ?, latest_check_error = ?, update_available = ?, release_notes_url = COALESCE(?, release_notes_url),
                changelog_excerpt = ?, extra_versions = ? WHERE id = ?",
        )
        .bind(&check.latest)
        .bind(&check.source)
        .bind(now_str())
        .bind(&check.error)
        .bind(check.update_available.map(|b| b as i64))
        .bind(&notes_url)
        .bind(&changelog)
        .bind(Value::Object(extra.clone()).to_string())
        .bind(tool.as_str())
        .execute(&state.db)
        .await?;

        if detected && check.update_available == Some(true) {
            let latest = check.latest.clone().unwrap_or_default();
            notifications::emit_logged(
                state,
                NewNotification::new(
                    "tool_update_available",
                    NotificationCategory::Tools,
                    Priority::Medium,
                    format!("tool_update:{tool}:{latest}"),
                )
                .persistent()
                .params(json!({
                    "tool": tool.as_str(), "installed": installed, "latest": latest, "source": check.source,
                    "command": src.update_command, "changelog": changelog.as_deref().map(|c| registry::truncate(c, 1500)),
                }))
                .tool(tool)
                .source(check.source.clone().unwrap_or_default(), notes_url.clone())
                .action("view_tool", Some(format!("/tools/{tool}")), Some(src.docs_url.to_string())),
            )
            .await;
        }
        // Known vulnerabilities in the installed npm version.
        if let (true, Some(pkg), Some(v)) = (detected, src.npm_package, installed.as_deref())
            && let Ok(advisories) = registry::osv_npm(&state.http, pkg, v).await
        {
            for a in advisories {
                let sev = a.severity.clone().unwrap_or_else(|| "unknown".into()).to_lowercase();
                let priority = if matches!(sev.as_str(), "critical" | "high") { Priority::Critical } else { Priority::High };
                notifications::emit_logged(
                        state,
                        NewNotification::new("vulnerability_found", NotificationCategory::Security, priority, format!("vuln:{tool}:{v}:{}", a.id))
                            .persistent()
                            .params(json!({ "name": tool.display_name(), "tool": tool.as_str(), "advisory": a.id, "severity": sev, "summary": a.summary }))
                            .tool(tool)
                            .source(a.source, Some(a.url.clone()))
                            .action("open_url", Some(format!("/tools/{tool}")), Some(a.url)),
                    )
                    .await;
            }
        }
        results.push(check);
    }
    state.events.publish(crate::events::HubEvent::ToolsChanged);
    tracing::info!(?results, "tool update check finished");
    Ok(results)
}

/// Tools page data.
pub async fn list(state: &AppState) -> anyhow::Result<Vec<Value>> {
    let rows = sqlx::query("SELECT * FROM tools").fetch_all(&state.db).await?;
    let ctx = state.adapter_context();
    let mut out = Vec::new();
    for adapter in &state.adapters {
        let tool = adapter.id();
        let row = rows.iter().find(|r| r.get::<String, _>("id") == tool.as_str());
        let get = |c: &str| row.and_then(|r| r.try_get::<Option<String>, _>(c).ok().flatten());
        let counts = sqlx::query(
            "SELECT SUM(kind = 'skill'), SUM(kind = 'plugin'), SUM(scope = 'global'), SUM(scope = 'local'), SUM(status = 'problem'), SUM(update_status = 'available')
             FROM installations WHERE tool = ? AND missing_since IS NULL",
        )
        .bind(tool.as_str())
        .fetch_one(&state.db)
        .await?;
        let n = |i: usize| counts.try_get::<Option<i64>, _>(i).ok().flatten().unwrap_or(0);
        let src = adapter.update_source();
        out.push(json!({
            "id": tool.as_str(),
            "name": tool.display_name(),
            "detected": row.is_some_and(|r| r.get::<i64, _>("detected") == 1),
            "installed_version": get("installed_version"),
            "version_source": get("version_source"),
            "version_detected_at": get("version_detected_at"),
            "latest_version": get("latest_version"),
            "latest_version_source": get("latest_version_source"),
            "latest_checked_at": get("latest_checked_at"),
            "latest_check_error": get("latest_check_error"),
            "update_available": row.and_then(|r| r.try_get::<Option<i64>, _>("update_available").ok().flatten()).map(|v| v == 1),
            "release_notes_url": get("release_notes_url"),
            "changelog_excerpt": get("changelog_excerpt"),
            "extra": get("extra_versions").and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            // Empty until the first scan records the tool.
            "config_dirs": get("config_dirs").and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or_else(|| json!([])),
            "update_command": src.update_command,
            "docs_url": src.docs_url,
            "capabilities": adapter.capabilities(),
            "usage": { "skill": adapter.usage(crate::core::Kind::Skill), "plugin": adapter.usage(crate::core::Kind::Plugin) },
            "watch_paths": adapter.watch_paths(&ctx, &[]),
            "counts": { "skills": n(0), "plugins": n(1), "global": n(2), "local": n(3), "problems": n(4), "updates": n(5) },
        }));
    }
    Ok(out)
}

/// On the host, GinHub reads tool versions itself (in a container the host
/// agent does it).
async fn refresh_local_probe(state: &AppState) {
    if host_commands::status(&state.config).mode != "direct" {
        return;
    }
    let dirs = host_commands::search_path(&state.config.home, state.config.host_path.as_deref());
    let probe = crate::adapters::host_probe::collect(&state.config.home, &dirs).await;
    if let Err(e) = crate::adapters::host_probe::write(&state.config.host_probe_path(), &probe) {
        tracing::warn!(error = %e, "cannot write host-probe.json");
    }
}

/// Reads the installed version of `tool` again (no network) and compares it
/// with the latest version already known.
async fn refresh_installed(state: &AppState, tool: ToolId) -> anyhow::Result<Option<String>> {
    refresh_local_probe(state).await;
    let ctx = state.adapter_context();
    let Some(adapter) = state.adapters.iter().find(|a| a.id() == tool) else { return Ok(None) };
    let det = adapter.detect(&ctx);
    let latest: Option<String> =
        sqlx::query_scalar("SELECT latest_version FROM tools WHERE id = ?").bind(tool.as_str()).fetch_optional(&state.db).await?.flatten();
    let available = match (det.version.as_deref().and_then(parse_semver), latest.as_deref().and_then(parse_semver)) {
        (Some(i), Some(l)) => Some((l > i) as i64),
        _ => None,
    };
    sqlx::query(
        "UPDATE tools SET installed_version = ?, version_source = ?, update_available = ?,
            version_detected_at = CASE WHEN installed_version IS ? THEN version_detected_at ELSE ? END, updated_at = ? WHERE id = ?",
    )
    .bind(&det.version)
    .bind(&det.version_source)
    .bind(available)
    .bind(&det.version)
    .bind(now_str())
    .bind(now_str())
    .bind(tool.as_str())
    .execute(&state.db)
    .await?;
    Ok(det.version)
}

/// Preview of a tool update: the exact command and how it would run.
#[derive(Debug, Clone, Serialize)]
pub struct ToolUpdatePlan {
    pub plan_id: String,
    pub tool: ToolId,
    pub name: &'static str,
    pub detected: bool,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: Option<bool>,
    /// The command GinHub would run.
    pub command: Option<String>,
    /// Official instructions when GinHub cannot run the update.
    pub manual_command: Option<&'static str>,
    pub runnable: bool,
    pub run_via: Option<&'static str>,
    pub runner_reason: Option<&'static str>,
    /// Why this tool cannot be updated by GinHub at all.
    pub reason: Option<String>,
    pub docs_url: &'static str,
    pub release_notes_url: Option<String>,
    pub executable: usize,
    #[serde(skip)]
    run: Option<HostCommand>,
}

pub async fn plan_update(state: &AppState, tool: ToolId) -> AppResult<ToolUpdatePlan> {
    let adapter = state.adapters.iter().find(|a| a.id() == tool).ok_or_else(|| AppError::not_found("tool"))?;
    let src = adapter.update_source();
    let row =
        sqlx::query("SELECT detected, installed_version, latest_version, update_available, release_notes_url FROM tools WHERE id = ?")
            .bind(tool.as_str())
            .fetch_optional(&state.db)
            .await?;
    let get = |c: &str| row.as_ref().and_then(|r| r.try_get::<Option<String>, _>(c).ok().flatten());
    let latest_version = get("latest_version");
    let run = HostCommand::tool_update(tool, latest_version.as_deref());
    let runner = host_commands::status(&state.config);
    let reason = match tool {
        ToolId::Antigravity => Some(
            "The Antigravity IDE is installed as a system package or app; it is updated by the system package manager or by its own updater, which need administrator rights.".to_string(),
        ),
        _ => None,
    };
    let runnable = run.is_some() && runner.available;
    let plan = ToolUpdatePlan {
        plan_id: uuid::Uuid::now_v7().to_string(),
        tool,
        name: tool.display_name(),
        detected: row.as_ref().is_some_and(|r| r.get::<i64, _>("detected") == 1),
        installed_version: get("installed_version"),
        latest_version,
        update_available: row.as_ref().and_then(|r| r.try_get::<Option<i64>, _>("update_available").ok().flatten()).map(|v| v == 1),
        command: run.as_ref().map(HostCommand::display),
        manual_command: src.update_command,
        runnable,
        run_via: runnable.then_some(runner.mode),
        runner_reason: if run.is_some() { runner.reason } else { None },
        reason,
        docs_url: src.docs_url,
        release_notes_url: get("release_notes_url"),
        executable: usize::from(runnable),
        run,
    };
    state.plans.put_with_id(format!("tool-update:{}", plan.plan_id), plan.clone());
    Ok(plan)
}

pub async fn execute_update(state: &AppState, plan_id: &str) -> AppResult<String> {
    let plan: ToolUpdatePlan = state
        .plans
        .take(&format!("tool-update:{plan_id}"))
        .ok_or_else(|| AppError::bad_request("plan_expired", "The plan expired or was already executed."))?;
    let Some(cmd) = plan.run.clone().filter(|_| plan.runnable) else {
        return Err(AppError::bad_request("unsupported", "GinHub cannot run this update here."));
    };
    let batch_id = uuid::Uuid::now_v7().to_string();
    let op = operations::create(
        state,
        NewOperation {
            batch_id: Some(batch_id.clone()),
            kind: Some(OperationKind::ToolUpdate),
            tool: Some(plan.tool),
            integration_name: Some(plan.name.to_string()),
            from_version: plan.installed_version.clone(),
            to_version: plan.latest_version.clone(),
            details: json!({ "command": cmd.display(), "mechanism": "command" }),
            ..Default::default()
        },
    )
    .await?;
    let st = state.clone();
    let bid = batch_id.clone();
    operations::begin_batch(state, &batch_id);
    tokio::spawn(async move {
        let guard = st.op_lock.lock().await;
        operations::progress(&st, &op, 20, "Running the tool's update command").await;
        match host_commands::run(&st.config, &cmd).await {
            Err(e) => operations::fail(&st, &op, &format!("{e:#}"), None).await,
            Ok(out) => {
                operations::merge_details(
                    &st,
                    &op,
                    json!({ "exit_code": out.exit_code, "output": out.combined(), "duration_ms": out.duration_ms, "via": out.via,
                            "timed_out": out.timed_out }),
                )
                .await;
                if !out.success() {
                    let msg = out.last_line().unwrap_or_else(|| format!("the command exited with code {:?}", out.exit_code));
                    operations::fail(&st, &op, &msg, None).await;
                } else {
                    operations::progress(&st, &op, 80, "Checking the installed version").await;
                    let now = match refresh_installed(&st, plan.tool).await {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::warn!(error = %e, "cannot read the version after the update");
                            None
                        }
                    };
                    operations::merge_details(&st, &op, json!({ "installed_after": now })).await;
                    // Some CLIs exit with 0 when the update fails (`opencode
                    // upgrade` does): the installed version is what counts.
                    match (&now, &plan.installed_version) {
                        (Some(n), Some(before)) if n != before => {
                            operations::finish(&st, &op, OperationStatus::Succeeded, Some(&format!("Updated to {n}.")), None).await
                        }
                        (Some(n), Some(_)) if plan.update_available == Some(true) => {
                            let msg = format!(
                                "The command reported no error, but the installed version is still {n}. Its output says what happened."
                            );
                            operations::fail(&st, &op, &msg, None).await
                        }
                        (Some(n), _) => {
                            let msg = format!("The command finished; the installed version is {n}.");
                            operations::finish(&st, &op, OperationStatus::Succeeded, Some(&msg), None).await
                        }
                        (None, _) => {
                            let msg = "The command finished; the installed version could not be read.";
                            operations::finish(&st, &op, OperationStatus::Succeeded, Some(msg), None).await
                        }
                    }
                }
            }
        }
        drop(guard);
        st.events.publish(crate::events::HubEvent::ToolsChanged);
        operations::publish_batch_finished(&st, &bid).await;
    });
    Ok(batch_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_loose_versions() {
        assert_eq!(parse_semver("v1.2.3").unwrap(), semver::Version::new(1, 2, 3));
        assert_eq!(parse_semver("1.23").unwrap(), semver::Version::new(1, 23, 0));
        assert!(parse_semver("abc").is_none());
    }
}
