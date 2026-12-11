//! Update Manager: detects new versions of installed skills and plugins
//! from their recorded origin, and monitors those origins (archived or
//! removed repositories, license changes, security advisories).
//!
//! Detection uses `git ls-remote` and blobless history fetches, so it does
//! not depend on any hosting API. The installed revision is compared with
//! the tip of the tracked branch *for the package folder only*: commits that
//! do not touch the package are not reported as updates. Installations
//! pinned to a tag or commit are never moved: a newer version is reported
//! as `pinned_newer`.

use std::collections::{BTreeMap, HashMap};

use futures::StreamExt;
use serde::Serialize;
use serde_json::{Value, json};

use crate::core::time::now_str;
use crate::core::{NotificationCategory, Priority, ToolId, UpdateStatus};
use crate::inventory::stored::{self, StoredInstallation};
use crate::notifications::{self, NewNotification};
use crate::sources::git::{self, RemoteRefs};
use crate::sources::registry::{self, RepoState};
use crate::state::AppState;

pub mod apply;

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckSummary {
    pub checked: usize,
    pub available: usize,
    pub pinned_newer: usize,
    pub up_to_date: usize,
    pub not_checkable: usize,
    pub errors: usize,
    pub repositories: usize,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UpdateInfo {
    pub status: Option<UpdateStatus>,
    pub available_version: Option<String>,
    pub available_commit: Option<String>,
    pub error: Option<String>,
    pub summary: Value,
}

fn short(c: &str) -> String {
    c.chars().take(12).collect()
}

/// Subjects that suggest breaking changes.
pub fn breaking_hints(subjects: &[String], from: Option<&semver::Version>, to: Option<&semver::Version>) -> Vec<String> {
    let re = regex::Regex::new(r"^[a-z]+(\([^)]*\))?!:").expect("static regex");
    let mut hints: Vec<String> = subjects
        .iter()
        .filter(|s| s.contains("BREAKING") || re.is_match(s) || s.to_lowercase().contains("breaking change"))
        .take(10)
        .cloned()
        .collect();
    if let (Some(f), Some(t)) = (from, to)
        && t.major > f.major
    {
        hints.insert(0, format!("Major version change {f} → {t}"));
    }
    hints
}

fn version_of(text: &str, is_json: bool) -> Option<String> {
    if is_json {
        serde_json::from_str::<Value>(text).ok()?.get("version").and_then(crate::adapters::common::value_to_string)
    } else {
        crate::adapters::common::parse_skill_md(text).version()
    }
}

/// Reads the package version at a commit from SKILL.md / plugin manifests.
async fn version_at(state: &AppState, repo: &std::path::Path, commit: &str, subpath: Option<&str>) -> Option<String> {
    let base = subpath.filter(|s| !s.is_empty()).map(|s| format!("{}/", s.trim_matches('/'))).unwrap_or_default();
    for (file, json) in [
        (".claude-plugin/plugin.json", true),
        (".codex-plugin/plugin.json", true),
        ("plugin.json", true),
        ("package.json", true),
        ("SKILL.md", false),
    ] {
        if let Some(text) = state.git.show_file(repo, commit, &format!("{base}{file}")).await
            && let Some(v) = version_of(&text, json)
        {
            return Some(v);
        }
    }
    None
}

/// Compares one installation with its origin.
async fn check_one(state: &AppState, inst: &StoredInstallation, refs: &RemoteRefs) -> UpdateInfo {
    let url = inst.source_url.clone().unwrap_or_default();
    let subpath = inst.source_subpath.clone();
    let ref_kind = inst.source_ref_kind.as_deref().unwrap_or("default");
    let current_commit = inst.source_commit.clone().filter(|c| c.len() == 40);
    let current_tree = inst.source_tree_hash();
    let mut info = UpdateInfo::default();
    // Installed from a marketplace that pins a commit: the update is the
    // commit the marketplace offers now, whatever the repository's newest is.
    let marketplace_pin = inst.source_ref.clone().filter(|p| ref_kind == "marketplace" && p.len() == 40);
    if ref_kind == "marketplace" && marketplace_pin.is_none() {
        info.status = Some(UpdateStatus::NotCheckable);
        info.error = Some("The marketplace does not name the commit it offers.".into());
        return info;
    }

    // Tag-pinned: report newer semver tags, never move.
    if ref_kind == "tag" {
        let current = inst.source_ref.as_deref().and_then(git::parse_version_tag);
        // semver_tags() is sorted newest first.
        let newest = refs.semver_tags().into_iter().next();
        match (current, newest) {
            (Some(cur), Some((ver, entry))) if ver > cur => {
                info.status = Some(UpdateStatus::PinnedNewer);
                info.available_version = Some(entry.name.clone());
                info.available_commit = Some(entry.commit.clone());
                info.summary = json!({
                    "pinned": true, "pinned_ref": inst.source_ref, "newest_ref": entry.name,
                    "breaking_hints": breaking_hints(&[], Some(&cur), Some(&ver)),
                });
                if let Some((owner, repo)) = git::github_slug(&url)
                    && let Ok(Some(rel)) = registry::github_release_by_tag(&state.http, &owner, &repo, &entry.name).await
                {
                    info.summary["release"] = json!({ "tag": rel.tag, "name": rel.name, "url": rel.url,
                            "notes": rel.body.map(|b| registry::truncate(&b, 4000)), "published_at": rel.published_at });
                }
            }
            (Some(_), _) => info.status = Some(UpdateStatus::UpToDate),
            (None, _) => {
                info.status = Some(UpdateStatus::NotCheckable);
                info.error = Some("The pinned tag is not a version number; newer versions cannot be ordered.".into());
            }
        }
        return info;
    }

    let (branch, head) = match ref_kind {
        "branch" => match inst.source_ref.as_deref().and_then(|b| refs.branch(b)) {
            Some(b) => (b.name.clone(), b.commit.clone()),
            None => {
                info.status = Some(UpdateStatus::Error);
                info.error =
                    Some(format!("Branch \"{}\" no longer exists in the repository.", inst.source_ref.clone().unwrap_or_default()));
                return info;
            }
        },
        _ => match (&refs.head_branch, &refs.head_commit) {
            (Some(b), Some(c)) => (b.clone(), c.clone()),
            _ => {
                info.status = Some(UpdateStatus::Error);
                info.error = Some("The repository has no default branch.".into());
                return info;
            }
        },
    };
    if current_commit.as_deref() == Some(marketplace_pin.as_deref().unwrap_or(&head)) {
        info.status = Some(UpdateStatus::UpToDate);
        return info;
    }
    if current_commit.is_none() && current_tree.is_none() {
        info.status = Some(UpdateStatus::NotCheckable);
        info.error = Some("The installed revision is unknown, so it cannot be compared with the origin.".into());
        return info;
    }
    let (repo, tip) = match state.git.fetch_history(&url, &branch, false).await {
        Ok(r) => r,
        Err(e) => {
            info.status = Some(UpdateStatus::Error);
            info.error = Some(format!("{e:#}"));
            return info;
        }
    };
    let tip = match marketplace_pin.clone() {
        None => tip,
        Some(pin) if state.git.ensure_commit(&repo, &pin).await => pin,
        Some(pin) => {
            info.status = Some(UpdateStatus::Error);
            info.error = Some(format!("The commit the marketplace offers ({}) is not in the repository.", short(&pin)));
            return info;
        }
    };
    let head_tree = state.git.tree_hash(&repo, &tip, subpath.as_deref()).await;
    let Some(head_tree) = head_tree else {
        info.status = Some(UpdateStatus::Error);
        info.error = Some(format!("The package folder \"{}\" no longer exists on {branch}.", subpath.clone().unwrap_or_default()));
        return info;
    };
    let installed_tree = match &current_commit {
        Some(c) if state.git.ensure_commit(&repo, c).await => state.git.tree_hash(&repo, c, subpath.as_deref()).await,
        Some(_) => None,
        None => current_tree.clone(),
    };
    if installed_tree.as_deref() == Some(head_tree.as_str()) {
        info.status = Some(UpdateStatus::UpToDate);
        return info;
    }
    let pinned_commit = ref_kind == "commit";
    info.status = Some(if pinned_commit { UpdateStatus::PinnedNewer } else { UpdateStatus::Available });
    info.available_commit = Some(tip.clone());
    let to_version = version_at(state, &repo, &tip, subpath.as_deref()).await;
    info.available_version = to_version.clone().or_else(|| Some(short(&tip)));
    let mut summary = json!({ "branch": branch, "to_commit": tip, "to_version": to_version, "pinned": pinned_commit,
                              "marketplace_pin": marketplace_pin.is_some() });
    if let Some(cur) = current_commit.as_deref().filter(|_| installed_tree.is_some()) {
        let commits = state.git.log_between(&repo, cur, &tip, subpath.as_deref()).await.unwrap_or_default();
        let files = state.git.changed_files(&repo, cur, &tip, subpath.as_deref()).await.unwrap_or_default();
        let subjects: Vec<String> = commits.iter().map(|c| c.subject.clone()).collect();
        let from_v = inst.version.as_deref().and_then(|v| semver::Version::parse(v.trim_start_matches('v')).ok());
        let to_v = to_version.as_deref().and_then(|v| semver::Version::parse(v.trim_start_matches('v')).ok());
        summary["from_commit"] = json!(cur);
        summary["commits"] = json!(commits);
        summary["commit_count"] = json!(commits.len());
        summary["changed_files"] = json!(files);
        summary["breaking_hints"] = json!(breaking_hints(&subjects, from_v.as_ref(), to_v.as_ref()));
        if let Some((owner, name)) = git::github_slug(&url) {
            summary["compare_url"] = json!(format!("https://github.com/{owner}/{name}/compare/{}...{}", short(cur), short(&tip)));
        }
        // Changelog excerpt from the package or repository.
        for file in ["CHANGELOG.md", "CHANGES.md"] {
            let base = subpath.as_deref().filter(|s| !s.is_empty()).map(|s| format!("{}/", s.trim_matches('/'))).unwrap_or_default();
            if let Some(text) = state.git.show_file(&repo, &tip, &format!("{base}{file}")).await {
                summary["changelog"] = json!({ "file": format!("{base}{file}"), "excerpt": registry::truncate(&text, 4000) });
                break;
            }
        }
    } else {
        summary["note"] = json!("The installed commit is not available from the origin; the comparison used folder hashes only.");
    }
    // The repository's latest release says nothing about the commit a
    // marketplace pins.
    if marketplace_pin.is_none()
        && let Some((owner, name)) = git::github_slug(&url)
        && let Ok(Some(rel)) = registry::github_latest_release(&state.http, &owner, &name).await
    {
        summary["release"] = json!({ "tag": rel.tag, "name": rel.name, "url": rel.url,
                "notes": rel.body.map(|b| registry::truncate(&b, 4000)), "published_at": rel.published_at });
    }
    info.summary = summary;
    info
}

async fn store(state: &AppState, inst: &StoredInstallation, info: &UpdateInfo) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE installations SET update_status = ?, available_version = ?, available_commit = ?, update_summary = ?,
            update_checked_at = ?, update_error = ? WHERE id = ?",
    )
    .bind(info.status.unwrap_or(UpdateStatus::Unknown).as_str())
    .bind(&info.available_version)
    .bind(&info.available_commit)
    .bind(if info.summary.is_null() { None } else { Some(info.summary.to_string()) })
    .bind(now_str())
    .bind(&info.error)
    .bind(&inst.id)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn notify_update(state: &AppState, inst: &StoredInstallation, info: &UpdateInfo) {
    let route = Some(format!("/updates?installation={}", inst.id));
    // Keyed by folder, not by installation: when several tools load the same
    // folder (OpenCode also reads ~/.claude/skills), one notification covers them.
    let path = inst.path.display();
    let (event, priority, key) = match info.status {
        Some(UpdateStatus::Available) => (
            "integration_update_available",
            Priority::Medium,
            format!("update:{path}:{}", info.available_commit.clone().unwrap_or_default()),
        ),
        Some(UpdateStatus::PinnedNewer) => {
            ("integration_update_pinned", Priority::Low, format!("pinned:{path}:{}", info.available_commit.clone().unwrap_or_default()))
        }
        _ => return,
    };
    let params = json!({
        "name": inst.name, "tool": inst.tool.as_str(), "scope": inst.scope.as_str(), "project": inst.project_name,
        "installed": inst.version.clone().or_else(|| inst.source_commit.as_deref().map(short)),
        "available": info.available_version, "pinned": inst.source_ref, "newest": info.available_version,
        "commits": info.summary.get("commit_count"),
    });
    notifications::emit_logged(
        state,
        NewNotification::new(event, NotificationCategory::Updates, priority, key)
            .persistent()
            .params(params)
            .tool(inst.tool)
            .integration(Some(inst.integration_id.clone()))
            .installation(Some(inst.id.clone()))
            .project(inst.project_id.clone())
            .source(inst.source_url.clone().unwrap_or_default(), inst.source_url.clone())
            .action("view_update", route, None),
    )
    .await;
}

fn classify_remote_error(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("not found") || m.contains("repository") && m.contains("does not exist") || m.contains("authentication failed")
}

/// Checks installations for updates. `ids` limits the check; `None` checks all.
pub async fn check(state: &AppState, ids: Option<&[String]>) -> anyhow::Result<CheckSummary> {
    let started = std::time::Instant::now();
    let mut summary = CheckSummary::default();
    let all = match ids {
        Some(ids) => stored::load_many(&state.db, ids).await?,
        None => stored::query(&state.db, "i.missing_since IS NULL", &[]).await?,
    };
    let mut by_url: BTreeMap<String, Vec<StoredInstallation>> = BTreeMap::new();
    for inst in all {
        if inst.missing {
            continue;
        }
        let checkable_url = inst.source_url.as_deref().filter(|u| git::normalize_repo_url(u, state.git.allow_local()).is_ok());
        match checkable_url {
            Some(u) if !inst.read_only => by_url.entry(u.to_string()).or_default().push(inst),
            _ => {
                let info = UpdateInfo {
                    status: Some(UpdateStatus::NotCheckable),
                    error: Some(if inst.read_only {
                        "Bundled with or synchronized by the tool, which updates it itself.".into()
                    } else {
                        "No known origin repository.".into()
                    }),
                    ..Default::default()
                };
                store(state, &inst, &info).await?;
                summary.not_checkable += 1;
            }
        }
    }
    summary.repositories = by_url.len();
    let results: Vec<(String, Vec<StoredInstallation>, anyhow::Result<RemoteRefs>)> = futures::stream::iter(by_url)
        .map(|(url, insts)| async move {
            let refs = state.git.ls_remote(&url).await;
            (url, insts, refs)
        })
        .buffer_unordered(4)
        .collect()
        .await;
    for (url, insts, refs) in results {
        match refs {
            Err(e) => {
                let msg = format!("{e:#}");
                let gone = classify_remote_error(&msg);
                for inst in &insts {
                    let info = UpdateInfo { status: Some(UpdateStatus::Error), error: Some(msg.clone()), ..Default::default() };
                    store(state, inst, &info).await?;
                    summary.errors += 1;
                }
                if gone {
                    notify_repo(state, &insts, "repo_unavailable", Priority::High, &url, json!({})).await;
                }
            }
            Ok(refs) => {
                for inst in &insts {
                    let info = check_one(state, inst, &refs).await;
                    match info.status {
                        Some(UpdateStatus::Available) => summary.available += 1,
                        Some(UpdateStatus::PinnedNewer) => summary.pinned_newer += 1,
                        Some(UpdateStatus::UpToDate) => summary.up_to_date += 1,
                        Some(UpdateStatus::NotCheckable) => summary.not_checkable += 1,
                        _ => summary.errors += 1,
                    }
                    store(state, inst, &info).await?;
                    notify_update(state, inst, &info).await;
                }
                summary.checked += insts.len();
                monitor_repository(state, &url, &insts).await;
            }
        }
    }
    summary.duration_ms = started.elapsed().as_millis();
    tracing::info!(?summary, "integration update check finished");
    state.events.publish(crate::events::HubEvent::InventoryChanged { summary: json!({ "updates": summary }) });
    Ok(summary)
}

async fn notify_repo(state: &AppState, insts: &[StoredInstallation], event: &str, priority: Priority, url: &str, extra: Value) {
    // One notification per integration (not per installation).
    let mut seen: HashMap<String, ()> = HashMap::new();
    for inst in insts {
        if seen.insert(inst.integration_id.clone(), ()).is_some() {
            continue;
        }
        let mut params = json!({ "name": inst.name, "repo": url, "tool": inst.tool.as_str() });
        if let (Some(p), Some(e)) = (params.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                p.insert(k.clone(), v.clone());
            }
        }
        let key_extra = extra.get("key").and_then(Value::as_str).unwrap_or_default();
        let category = if event == "vulnerability_found" { NotificationCategory::Security } else { NotificationCategory::Integrations };
        notifications::emit_logged(
            state,
            NewNotification::new(event, category, priority, format!("{event}:{}:{url}:{key_extra}", inst.integration_id))
                .persistent()
                .params(params)
                .tool(inst.tool)
                .integration(Some(inst.integration_id.clone()))
                .installation(Some(inst.id.clone()))
                .source(url.to_string(), extra.get("url").and_then(Value::as_str).map(String::from).or(Some(url.to_string())))
                .action(
                    "view_integration",
                    Some(format!("/integrations/{}", inst.integration_id)),
                    extra.get("url").and_then(Value::as_str).map(String::from),
                ),
        )
        .await;
    }
}

/// GitHub-specific monitoring: archived/removed repositories, license
/// changes and published security advisories.
async fn monitor_repository(state: &AppState, url: &str, insts: &[StoredInstallation]) {
    let Some((owner, repo)) = git::github_slug(url) else { return };
    match registry::github_repo(&state.http, &owner, &repo).await {
        Ok(RepoState::Missing) => notify_repo(state, insts, "repo_unavailable", Priority::High, url, json!({})).await,
        Ok(RepoState::Found(info)) => {
            if info.archived {
                notify_repo(state, insts, "repo_archived", Priority::Medium, url, json!({ "url": info.html_url })).await;
            }
            // Compare the license GitHub reports with what it reported at the
            // previous check of the same repository (never with free-text
            // manifest fields, which describe something else).
            if let Some(new) = info.license_spdx.filter(|l| l != "NOASSERTION") {
                let key = format!("repo_license:{url}");
                let old: Option<String> = crate::database::get_setting(&state.db, &key).await.ok().flatten();
                if let Some(o) = old.filter(|o| !o.eq_ignore_ascii_case(&new)) {
                    notify_repo(
                        state,
                        insts,
                        "license_changed",
                        Priority::Medium,
                        url,
                        json!({ "old": o, "new": new, "key": new, "url": info.html_url }),
                    )
                    .await;
                }
                let _ = crate::database::set_setting(&state.db, &key, &new).await;
            }
        }
        Err(e) => tracing::debug!(%url, error = %e, "repository metadata unavailable"),
    }
    match registry::github_advisories(&state.http, &owner, &repo).await {
        Ok(advisories) => {
            for a in advisories {
                let sev = a.severity.clone().unwrap_or_else(|| "unknown".into()).to_lowercase();
                let priority = if matches!(sev.as_str(), "critical" | "high") { Priority::Critical } else { Priority::High };
                notify_repo(
                    state,
                    insts,
                    "vulnerability_found",
                    priority,
                    url,
                    json!({ "advisory": a.id, "severity": sev, "summary": a.summary, "url": a.url, "key": a.id }),
                )
                .await;
            }
        }
        Err(e) => tracing::debug!(%url, error = %e, "advisories unavailable"),
    }
}

/// Npm-distributed OpenCode plugins: version pins and OSV advisories.
pub async fn check_npm_plugins(state: &AppState) -> anyhow::Result<usize> {
    let insts =
        stored::query(&state.db, "i.missing_since IS NULL AND i.format = 'opencode_plugin' AND i.tool_key IS NOT NULL", &[]).await?;
    let mut n = 0;
    for inst in insts {
        let Some(spec) = inst.tool_key.clone() else { continue };
        let (name, version) = crate::adapters::opencode::split_npm_spec(spec.trim_start_matches('-'));
        let Ok(Some(latest)) = registry::npm_latest(&state.http, &name).await else { continue };
        n += 1;
        let info = match &version {
            Some(v) if semver::Version::parse(v).ok().zip(semver::Version::parse(&latest).ok()).is_some_and(|(a, b)| b > a) => UpdateInfo {
                status: Some(UpdateStatus::PinnedNewer),
                available_version: Some(latest.clone()),
                summary: json!({ "pinned": true, "npm_package": name, "newest_ref": latest }),
                ..Default::default()
            },
            Some(_) => UpdateInfo { status: Some(UpdateStatus::UpToDate), ..Default::default() },
            None => UpdateInfo {
                status: Some(UpdateStatus::NotCheckable),
                error: Some(format!("Unpinned npm plugin; OpenCode resolves the version itself (latest is {latest}).")),
                ..Default::default()
            },
        };
        store(state, &inst, &info).await?;
        notify_update(state, &inst, &info).await;
        if let Some(v) = version
            && let Ok(advisories) = registry::osv_npm(&state.http, &name, &v).await
        {
            for a in advisories {
                let sev = a.severity.clone().unwrap_or_else(|| "unknown".into()).to_lowercase();
                let priority = if matches!(sev.as_str(), "critical" | "high") { Priority::Critical } else { Priority::High };
                notify_repo(
                    state,
                    std::slice::from_ref(&inst),
                    "vulnerability_found",
                    priority,
                    &format!("npm:{name}@{v}"),
                    json!({ "advisory": a.id, "severity": sev, "summary": a.summary, "url": a.url, "key": a.id }),
                )
                .await;
            }
        }
    }
    Ok(n)
}

/// List for the Updates dashboard.
pub async fn list(state: &AppState, filter: &crate::inventory::query::Filter) -> sqlx::Result<(Vec<Value>, i64)> {
    let mut f = filter.clone();
    if f.update.is_none() {
        f.update = Some("any".into());
    }
    crate::inventory::query::list_installations(&state.db, &f).await
}

pub fn tool_of(inst: &StoredInstallation) -> ToolId {
    inst.tool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_breaking_hints() {
        let subjects = vec!["feat!: drop old format".to_string(), "fix: typo".to_string(), "BREAKING: rename".to_string()];
        let from = semver::Version::new(1, 2, 0);
        let to = semver::Version::new(2, 0, 0);
        let hints = breaking_hints(&subjects, Some(&from), Some(&to));
        assert_eq!(hints.len(), 3);
        assert!(hints[0].contains("Major"));
    }
}
