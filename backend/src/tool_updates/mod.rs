//! Version monitoring of the AI tools themselves (notify only: GinHub never
//! updates a tool). Sources are the official distribution channels listed
//! in each adapter's `update_source()`.

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::time::now_str;
use crate::core::{NotificationCategory, Priority, ToolId};
use crate::notifications::{self, NewNotification};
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
            "config_dirs": get("config_dirs").and_then(|s| serde_json::from_str::<Value>(&s).ok()),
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
