//! Background worker: runs scheduled jobs, the push delivery loop and the
//! filesystem watcher. It starts with the backend and does not depend on
//! any browser being connected.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use crate::core::{NotificationCategory, Priority};
use crate::events::HubEvent;
use crate::notifications::{self, NewNotification};
use crate::scheduler::{self, JobId};
use crate::state::AppState;

/// Runs one job body.
pub async fn run_job(state: &AppState, job: JobId) -> anyhow::Result<Value> {
    match job {
        JobId::InventoryScan => Ok(serde_json::to_value(crate::inventory::scan(state, "schedule").await?)?),
        JobId::CheckIntegrationUpdates => {
            let summary = crate::update_manager::check(state, None).await?;
            let npm = crate::update_manager::check_npm_plugins(state).await.unwrap_or(0);
            Ok(json!({ "integrations": summary, "npm_plugins": npm }))
        }
        JobId::CheckToolUpdates => {
            let results = crate::tool_updates::check(state).await?;
            let failed: Vec<&str> = results.iter().filter(|r| r.error.is_some()).map(|r| r.tool.as_str()).collect();
            if !failed.is_empty() && failed.len() == results.len() {
                anyhow::bail!(
                    "no tool source could be reached: {}",
                    results.iter().filter_map(|r| r.error.clone()).collect::<Vec<_>>().join("; ")
                );
            }
            Ok(serde_json::to_value(results)?)
        }
        JobId::Cleanup => cleanup(state).await,
    }
}

async fn cleanup(state: &AppState) -> anyhow::Result<Value> {
    let settings = crate::settings::load(&state.db).await;
    let notifications = notifications::purge_expired(&state.db).await?;
    let missing = crate::inventory::purge_missing(&state.db, settings.missing_retention_days as i64).await?;
    let backups = crate::operations::backups::purge_older_than(state, settings.backup_retention_days as i64).await?;
    let staging = state.config.staging_dir();
    let staged = tokio::task::spawn_blocking(move || crate::installation::cleanup_staging(&staging, Duration::from_secs(2 * 3600))).await?;
    let runs = sqlx::query("DELETE FROM job_runs WHERE id NOT IN (SELECT id FROM job_runs ORDER BY started_at DESC LIMIT 2000)")
        .execute(&state.db)
        .await?
        .rows_affected();
    let cutoff = crate::core::time::to_str(crate::core::time::now() - chrono::Duration::days(30));
    let cache = sqlx::query("DELETE FROM http_cache WHERE fetched_at < ?").bind(&cutoff).execute(&state.db).await?.rows_affected();
    sqlx::query("PRAGMA optimize").execute(&state.db).await.ok();
    Ok(json!({
        "notifications_purged": notifications, "missing_installations_purged": missing, "backups_purged": backups,
        "staging_removed": staged, "job_runs_purged": runs, "http_cache_purged": cache,
    }))
}

async fn execute_claimed(state: AppState, job: JobId, run_id: String) {
    state.events.publish(HubEvent::Job { job_id: job.as_str().into(), status: "running".into() });
    tracing::info!(job = job.as_str(), run = %run_id, "job started");
    let started = std::time::Instant::now();
    let result = match tokio::time::timeout(job.timeout(), run_job(&state, job)).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(format!("{e:#}")),
        Err(_) => Err(format!("timed out after {} s", job.timeout().as_secs())),
    };
    let failures = match scheduler::complete(&state.db, job, &run_id, &result).await {
        Ok(f) => f,
        Err(e) => {
            tracing::error!(job = job.as_str(), error = %e, "cannot record job completion");
            0
        }
    };
    match &result {
        Ok(_) => tracing::info!(job = job.as_str(), ms = started.elapsed().as_millis() as u64, "job succeeded"),
        Err(e) => {
            tracing::warn!(job = job.as_str(), failures, error = %e, "job failed");
            let priority = if failures >= 3 { Priority::Medium } else { Priority::Low };
            notifications::emit_logged(
                &state,
                NewNotification::new("check_failed", NotificationCategory::System, priority, format!("check_failed:{}", job.as_str()))
                    .params(json!({ "check": job.as_str(), "error": crate::sources::registry::truncate(e, 300), "failures": failures }))
                    .source("GinHub background worker", None)
                    .action("view_settings", Some("/settings#monitoring".into()), None),
            )
            .await;
        }
    }
    state
        .events
        .publish(HubEvent::Job { job_id: job.as_str().into(), status: if result.is_ok() { "succeeded".into() } else { "failed".into() } });
}

/// Starts a job immediately (manual trigger). Returns false if it is running.
pub async fn trigger(state: &AppState, job: JobId, trigger: &str) -> anyhow::Result<bool> {
    let Some(run_id) = scheduler::claim(&state.db, job, &state.instance_id, trigger).await? else { return Ok(false) };
    let st = state.clone();
    tokio::spawn(execute_claimed(st, job, run_id));
    Ok(true)
}

/// Main scheduler loop.
pub async fn run(state: AppState, mut shutdown: watch::Receiver<bool>) {
    tracing::info!(instance = %state.instance_id, "background worker started");
    let permits = Arc::new(Semaphore::new(2));
    let mut was_leader = false;
    loop {
        match scheduler::acquire_worker_lease(&state.db, &state.instance_id).await {
            Ok(true) => {
                if !was_leader {
                    tracing::info!("worker lease acquired");
                    was_leader = true;
                }
                state.heartbeats.lock().await.insert("scheduler".into(), chrono::Utc::now());
                if let Ok(due) = scheduler::due_jobs(&state.db).await {
                    for job in due {
                        // Update checks wait for a first successful scan.
                        if job == JobId::CheckIntegrationUpdates && !has_succeeded(&state, JobId::InventoryScan).await {
                            continue;
                        }
                        let Ok(permit) = permits.clone().try_acquire_owned() else { break };
                        match scheduler::claim(&state.db, job, &state.instance_id, "schedule").await {
                            Ok(Some(run_id)) => {
                                let st = state.clone();
                                tokio::spawn(async move {
                                    execute_claimed(st, job, run_id).await;
                                    drop(permit);
                                });
                            }
                            Ok(None) => drop(permit),
                            Err(e) => {
                                drop(permit);
                                tracing::error!(error = %e, "cannot claim job");
                            }
                        }
                    }
                }
            }
            Ok(false) => {
                if was_leader {
                    tracing::warn!("worker lease lost to another instance");
                    was_leader = false;
                }
            }
            Err(e) => tracing::error!(error = %e, "worker lease error"),
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(state.config.tick_secs)) => {}
            _ = state.scheduler_wake.notified() => {}
            _ = shutdown.changed() => {
                let _ = scheduler::release_worker_lease(&state.db, &state.instance_id).await;
                tracing::info!("background worker stopped");
                return;
            }
        }
    }
}

async fn has_succeeded(state: &AppState, job: JobId) -> bool {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM job_runs WHERE job_id = ? AND status = 'succeeded'")
        .bind(job.as_str())
        .fetch_one(&state.db)
        .await
        .map(|n| n > 0)
        .unwrap_or(false)
}

/// Filesystem watcher: debounced rescans when watched tool/project folders
/// change. Docker Desktop on macOS/Windows may not forward these events;
/// the periodic scan covers that case.
pub async fn watch_loop(state: AppState, mut shutdown: watch::Receiver<bool>) {
    use notify::{RecursiveMode, Watcher};
    let last_event = Arc::new(AtomicI64::new(0));
    let mut watcher: Option<notify::RecommendedWatcher> = None;
    let mut watched: HashSet<PathBuf> = HashSet::new();
    let mut interests: Arc<std::sync::RwLock<Vec<PathBuf>>> = Arc::new(std::sync::RwLock::new(Vec::new()));
    let mut last_refresh = std::time::Instant::now() - Duration::from_secs(3600);
    let mut last_scan_trigger = std::time::Instant::now();
    loop {
        if last_refresh.elapsed() > Duration::from_secs(300) {
            last_refresh = std::time::Instant::now();
            let projects = crate::projects::refs(&state.db).await.unwrap_or_default();
            let ctx = state.adapter_context();
            let mut wanted: Vec<PathBuf> = state.adapters.iter().flat_map(|a| a.watch_paths(&ctx, &projects)).collect();
            wanted.sort();
            wanted.dedup();
            // Watch directories non-recursively; for files, watch their parent.
            let dirs: HashSet<PathBuf> = wanted
                .iter()
                .filter_map(|p| if p.is_dir() { Some(p.clone()) } else { p.parent().filter(|d| d.is_dir()).map(|d| d.to_path_buf()) })
                .collect();
            if dirs != watched || watcher.is_none() {
                let flag = last_event.clone();
                let filter = Arc::new(std::sync::RwLock::new(wanted.clone()));
                let f2 = filter.clone();
                let created = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                    let Ok(event) = res else { return };
                    if matches!(event.kind, notify::EventKind::Access(_)) {
                        return;
                    }
                    let interesting = event.paths.iter().any(|p| {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if name.starts_with(".ginhub-") || name.ends_with(".tmp") {
                            return false;
                        }
                        f2.read().map(|w| w.iter().any(|i| p == i || p.parent() == Some(i.as_path()))).unwrap_or(false)
                    });
                    if interesting {
                        flag.store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
                    }
                });
                match created {
                    Ok(mut w) => {
                        let mut ok = 0;
                        for d in &dirs {
                            if w.watch(d, RecursiveMode::NonRecursive).is_ok() {
                                ok += 1;
                            }
                        }
                        tracing::info!(directories = ok, "filesystem watcher active");
                        watcher = Some(w);
                        watched = dirs;
                        interests = filter;
                    }
                    Err(e) => tracing::warn!(error = %e, "filesystem watcher unavailable; relying on periodic scans"),
                }
            } else if let Ok(mut w) = interests.write() {
                *w = wanted;
            }
        }
        // Debounce: 5 s of quiet, at most one scan per 30 s.
        let last = last_event.load(Ordering::Relaxed);
        if last > 0 && chrono::Utc::now().timestamp_millis() - last > 5_000 && last_scan_trigger.elapsed() > Duration::from_secs(30) {
            last_event.store(0, Ordering::Relaxed);
            last_scan_trigger = std::time::Instant::now();
            if state.op_lock.try_lock().is_ok() {
                tracing::info!("filesystem change detected; scheduling inventory scan");
                let _ = trigger(&state, JobId::InventoryScan, "watcher").await;
            } else {
                // An operation is running and will rescan when it finishes.
                last_event.store(0, Ordering::Relaxed);
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            _ = shutdown.changed() => return,
        }
    }
}

/// Startup recovery and task spawning.
pub async fn start(state: AppState, shutdown: watch::Receiver<bool>) -> anyhow::Result<Vec<tokio::task::JoinHandle<()>>> {
    scheduler::seed(&state.db).await?;
    let runs = scheduler::recover(&state.db).await?;
    let ops = crate::operations::recover_interrupted(&state).await?;
    let staging = state.config.staging_dir();
    let _ = tokio::task::spawn_blocking(move || crate::installation::cleanup_staging(&staging, Duration::ZERO)).await;
    if runs > 0 || ops > 0 {
        tracing::warn!(job_runs = runs, operations = ops, "recovered interrupted work after restart");
    }
    let mut handles = vec![tokio::spawn(crate::notification_delivery::run(state.clone(), shutdown.clone()))];
    if state.config.worker_enabled {
        handles.push(tokio::spawn(run(state.clone(), shutdown.clone())));
        if state.config.watch_enabled {
            handles.push(tokio::spawn(watch_loop(state.clone(), shutdown.clone())));
        }
    } else {
        tracing::warn!("background worker disabled by configuration (GINHUB_WORKER=0)");
    }
    Ok(handles)
}
