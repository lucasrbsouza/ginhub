//! Persistent job scheduler.
//!
//! Jobs live in the `jobs` table with their interval and next run time, so
//! schedules survive restarts. A single worker instance holds the
//! `worker_lease` (renewed every tick) and each run claims its job with a
//! lease, so the same job never runs twice concurrently even if two
//! containers share the database. Failures are retried with exponential
//! backoff; every run is journaled in `job_runs`.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::time::{self, now, now_str};
use crate::database::Db;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum JobId {
    InventoryScan,
    CheckIntegrationUpdates,
    CheckToolUpdates,
    Cleanup,
}

impl JobId {
    pub const ALL: [JobId; 4] = [JobId::InventoryScan, JobId::CheckToolUpdates, JobId::CheckIntegrationUpdates, JobId::Cleanup];

    pub fn as_str(self) -> &'static str {
        match self {
            JobId::InventoryScan => "inventory_scan",
            JobId::CheckIntegrationUpdates => "check_integration_updates",
            JobId::CheckToolUpdates => "check_tool_updates",
            JobId::Cleanup => "cleanup",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|j| j.as_str() == s)
    }

    pub fn default_interval(self) -> i64 {
        match self {
            JobId::InventoryScan => 15 * 60,
            JobId::CheckIntegrationUpdates => 6 * 3600,
            JobId::CheckToolUpdates => 12 * 3600,
            JobId::Cleanup => 24 * 3600,
        }
    }

    /// Smallest interval accepted (respects remote rate limits).
    pub fn min_interval(self) -> i64 {
        match self {
            JobId::InventoryScan => 60,
            JobId::CheckIntegrationUpdates | JobId::CheckToolUpdates => 30 * 60,
            JobId::Cleanup => 3600,
        }
    }

    pub fn timeout(self) -> Duration {
        match self {
            JobId::InventoryScan => Duration::from_secs(10 * 60),
            JobId::CheckIntegrationUpdates => Duration::from_secs(60 * 60),
            JobId::CheckToolUpdates | JobId::Cleanup => Duration::from_secs(10 * 60),
        }
    }
}

pub const LEASE_SECS: i64 = 90;

/// Creates missing job rows. Existing schedules are kept (restart recovery).
pub async fn seed(db: &Db) -> sqlx::Result<()> {
    for job in JobId::ALL {
        let first_run = match job {
            // Let the first scan finish before the first update check.
            JobId::CheckIntegrationUpdates => time::to_str(now() + chrono::Duration::seconds(60)),
            JobId::Cleanup => time::to_str(now() + chrono::Duration::seconds(300)),
            _ => now_str(),
        };
        sqlx::query("INSERT OR IGNORE INTO jobs (id, interval_secs, enabled, next_run_at) VALUES (?, ?, 1, ?)")
            .bind(job.as_str())
            .bind(job.default_interval())
            .bind(first_run)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Startup recovery: runs and leases left behind by a crash or restart.
pub async fn recover(db: &Db) -> sqlx::Result<u64> {
    let ts = now_str();
    let runs = sqlx::query(
        "UPDATE job_runs SET status = 'interrupted', finished_at = ?, error = 'Interrupted by a restart' WHERE status = 'running'",
    )
    .bind(&ts)
    .execute(db)
    .await?
    .rows_affected();
    sqlx::query(
        "UPDATE jobs SET last_status = 'interrupted', last_error = 'Interrupted by a restart', lease_owner = NULL, lease_expires_at = NULL
         WHERE lease_owner IS NOT NULL",
    )
    .execute(db)
    .await?;
    Ok(runs)
}

/// Acquires or renews the single-worker lease.
pub async fn acquire_worker_lease(db: &Db, owner: &str) -> sqlx::Result<bool> {
    let ts = now_str();
    let expires = time::to_str(now() + chrono::Duration::seconds(LEASE_SECS));
    sqlx::query("INSERT OR IGNORE INTO worker_lease (id, owner, expires_at) VALUES (1, ?, ?)")
        .bind(owner)
        .bind(&expires)
        .execute(db)
        .await?;
    let r = sqlx::query("UPDATE worker_lease SET owner = ?, expires_at = ? WHERE id = 1 AND (owner = ? OR expires_at < ?)")
        .bind(owner)
        .bind(&expires)
        .bind(owner)
        .bind(&ts)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn release_worker_lease(db: &Db, owner: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE worker_lease SET expires_at = ? WHERE id = 1 AND owner = ?").bind(now_str()).bind(owner).execute(db).await?;
    Ok(())
}

/// Jobs due now, in priority order.
pub async fn due_jobs(db: &Db) -> sqlx::Result<Vec<JobId>> {
    let rows = sqlx::query("SELECT id FROM jobs WHERE enabled = 1 AND next_run_at <= ? AND (lease_owner IS NULL OR lease_expires_at < ?)")
        .bind(now_str())
        .bind(now_str())
        .fetch_all(db)
        .await?;
    let ids: Vec<String> = rows.iter().map(|r| r.get(0)).collect();
    Ok(JobId::ALL.into_iter().filter(|j| ids.iter().any(|i| i == j.as_str())).collect())
}

/// Claims a job for one run. Returns the run id when claimed.
pub async fn claim(db: &Db, job: JobId, owner: &str, trigger: &str) -> sqlx::Result<Option<String>> {
    let ts = now_str();
    let expires = time::to_str(now() + chrono::Duration::from_std(job.timeout()).unwrap_or_default() + chrono::Duration::seconds(60));
    let r = sqlx::query(
        "UPDATE jobs SET lease_owner = ?, lease_expires_at = ?, last_started_at = ? WHERE id = ? AND (lease_owner IS NULL OR lease_expires_at < ?)",
    )
    .bind(owner)
    .bind(&expires)
    .bind(&ts)
    .bind(job.as_str())
    .bind(&ts)
    .execute(db)
    .await?;
    if r.rows_affected() != 1 {
        return Ok(None);
    }
    let run_id = uuid::Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO job_runs (id, job_id, trigger, started_at, status) VALUES (?, ?, ?, ?, 'running')")
        .bind(&run_id)
        .bind(job.as_str())
        .bind(trigger)
        .bind(&ts)
        .execute(db)
        .await?;
    Ok(Some(run_id))
}

/// Backoff after `failures` consecutive failures, capped by the interval.
pub fn retry_delay(failures: i64, interval: i64) -> i64 {
    let exp = 60i64.saturating_mul(1i64 << (failures - 1).clamp(0, 12));
    exp.min(interval).max(30)
}

/// Records the end of a run and schedules the next one. Returns the number
/// of consecutive failures.
pub async fn complete(db: &Db, job: JobId, run_id: &str, result: &Result<Value, String>) -> sqlx::Result<i64> {
    let ts = now_str();
    let row = sqlx::query("SELECT interval_secs, consecutive_failures FROM jobs WHERE id = ?").bind(job.as_str()).fetch_one(db).await?;
    let interval: i64 = row.get(0);
    let failures: i64 = row.get(1);
    let (status, error, failures, next) = match result {
        Ok(_) => ("succeeded", None, 0, time::to_str(now() + chrono::Duration::seconds(interval))),
        Err(e) => {
            let f = failures + 1;
            ("failed", Some(e.clone()), f, time::to_str(now() + chrono::Duration::seconds(retry_delay(f, interval))))
        }
    };
    sqlx::query(
        "UPDATE jobs SET last_finished_at = ?, last_status = ?, last_error = ?, consecutive_failures = ?, next_run_at = ?,
            lease_owner = NULL, lease_expires_at = NULL WHERE id = ?",
    )
    .bind(&ts)
    .bind(status)
    .bind(&error)
    .bind(failures)
    .bind(&next)
    .bind(job.as_str())
    .execute(db)
    .await?;
    sqlx::query("UPDATE job_runs SET finished_at = ?, status = ?, summary = ?, error = ? WHERE id = ?")
        .bind(&ts)
        .bind(status)
        .bind(result.as_ref().ok().map(|v| v.to_string()))
        .bind(&error)
        .bind(run_id)
        .execute(db)
        .await?;
    Ok(failures)
}

/// Makes a job due now (manual "run now" or watcher trigger).
pub async fn run_soon(db: &Db, job: JobId) -> sqlx::Result<()> {
    sqlx::query("UPDATE jobs SET next_run_at = ? WHERE id = ?").bind(now_str()).bind(job.as_str()).execute(db).await?;
    Ok(())
}

pub async fn configure(db: &Db, job: JobId, interval_secs: Option<i64>, enabled: Option<bool>) -> anyhow::Result<()> {
    if let Some(i) = interval_secs {
        if i < job.min_interval() || i > 30 * 24 * 3600 {
            anyhow::bail!("interval must be between {} seconds and 30 days", job.min_interval());
        }
        sqlx::query(
            "UPDATE jobs SET interval_secs = ?, next_run_at = MIN(next_run_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+' || ? || ' seconds')) WHERE id = ?",
        )
        .bind(i)
        .bind(i)
        .bind(job.as_str())
        .execute(db)
        .await?;
    }
    if let Some(e) = enabled {
        sqlx::query("UPDATE jobs SET enabled = ? WHERE id = ?").bind(e as i64).bind(job.as_str()).execute(db).await?;
    }
    Ok(())
}

pub async fn list(db: &Db) -> sqlx::Result<Vec<Value>> {
    let rows = sqlx::query("SELECT * FROM jobs").fetch_all(db).await?;
    let mut out = Vec::new();
    for job in JobId::ALL {
        let Some(r) = rows.iter().find(|r| r.get::<String, _>("id") == job.as_str()) else { continue };
        let last_run = sqlx::query("SELECT trigger, started_at, finished_at, status, summary, error FROM job_runs WHERE job_id = ? ORDER BY started_at DESC LIMIT 1")
            .bind(job.as_str())
            .fetch_optional(db)
            .await?;
        out.push(json!({
            "id": job.as_str(),
            "interval_secs": r.get::<i64, _>("interval_secs"),
            "min_interval_secs": job.min_interval(),
            "enabled": r.get::<i64, _>("enabled") == 1,
            "next_run_at": r.get::<String, _>("next_run_at"),
            "last_started_at": r.get::<Option<String>, _>("last_started_at"),
            "last_finished_at": r.get::<Option<String>, _>("last_finished_at"),
            "last_status": r.get::<Option<String>, _>("last_status"),
            "last_error": r.get::<Option<String>, _>("last_error"),
            "consecutive_failures": r.get::<i64, _>("consecutive_failures"),
            "running": r.get::<Option<String>, _>("lease_owner").is_some(),
            "last_run": last_run.map(|l| json!({
                "trigger": l.get::<String, _>(0), "started_at": l.get::<String, _>(1), "finished_at": l.get::<Option<String>, _>(2),
                "status": l.get::<String, _>(3),
                "summary": l.get::<Option<String>, _>(4).and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                "error": l.get::<Option<String>, _>(5),
            })),
        }));
    }
    Ok(out)
}

pub async fn worker_status(db: &Db) -> sqlx::Result<Value> {
    let lease = sqlx::query("SELECT owner, expires_at FROM worker_lease WHERE id = 1").fetch_optional(db).await?;
    let active = lease.as_ref().and_then(|l| time::parse(&l.get::<String, _>(1))).is_some_and(|e| e > now());
    Ok(json!({
        "active": active,
        "owner": lease.as_ref().map(|l| l.get::<String, _>(0)),
        "lease_expires_at": lease.as_ref().map(|l| l.get::<String, _>(1)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn seed_claim_complete_and_recover() {
        let db = crate::database::connect_memory().await.unwrap();
        seed(&db).await.unwrap();
        seed(&db).await.unwrap(); // idempotent
        let due = due_jobs(&db).await.unwrap();
        assert!(due.contains(&JobId::InventoryScan));
        assert!(!due.contains(&JobId::CheckIntegrationUpdates), "delayed after first scan");

        assert!(acquire_worker_lease(&db, "a").await.unwrap());
        assert!(!acquire_worker_lease(&db, "b").await.unwrap(), "lease is exclusive");
        assert!(acquire_worker_lease(&db, "a").await.unwrap(), "renewal works");

        let run = claim(&db, JobId::InventoryScan, "a", "schedule").await.unwrap().unwrap();
        assert!(claim(&db, JobId::InventoryScan, "a", "schedule").await.unwrap().is_none(), "no double run");
        assert!(!due_jobs(&db).await.unwrap().contains(&JobId::InventoryScan));

        // Simulated crash mid-run.
        let recovered = recover(&db).await.unwrap();
        assert_eq!(recovered, 1);
        let status: String = sqlx::query_scalar("SELECT status FROM job_runs WHERE id = ?").bind(&run).fetch_one(&db).await.unwrap();
        assert_eq!(status, "interrupted");
        assert!(due_jobs(&db).await.unwrap().contains(&JobId::InventoryScan), "overdue job runs after restart");

        let run = claim(&db, JobId::InventoryScan, "a", "startup").await.unwrap().unwrap();
        let failures = complete(&db, JobId::InventoryScan, &run, &Err("boom".into())).await.unwrap();
        assert_eq!(failures, 1);
        let run = claim(&db, JobId::InventoryScan, "a", "manual").await.unwrap().unwrap();
        assert_eq!(complete(&db, JobId::InventoryScan, &run, &Ok(json!({}))).await.unwrap(), 0);
        assert!(!due_jobs(&db).await.unwrap().contains(&JobId::InventoryScan));
        run_soon(&db, JobId::InventoryScan).await.unwrap();
        assert!(due_jobs(&db).await.unwrap().contains(&JobId::InventoryScan));
    }

    #[test]
    fn retry_delay_backs_off() {
        assert_eq!(retry_delay(1, 3600), 60);
        assert_eq!(retry_delay(2, 3600), 120);
        assert_eq!(retry_delay(10, 3600), 3600);
        assert_eq!(retry_delay(3, 900), 240);
    }
}
