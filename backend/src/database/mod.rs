//! SQLite persistence: connection pool, versioned migrations and settings.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};

use crate::core::time;

pub type Db = SqlitePool;

/// Versioned migrations embedded in the binary (backend/migrations/).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn connect(path: &Path) -> anyhow::Result<Db> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let url = format!("sqlite://{}", path.display());
    let options = SqliteConnectOptions::from_str(&url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));
    let pool = SqlitePoolOptions::new().max_connections(8).connect_with(options).await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// In-memory database for tests (single connection so state is shared).
pub async fn connect_memory() -> anyhow::Result<Db> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Typed key/value settings stored as JSON.
pub async fn get_setting<T: DeserializeOwned>(db: &Db, key: &str) -> sqlx::Result<Option<T>> {
    let row = sqlx::query("SELECT value FROM settings WHERE key = ?").bind(key).fetch_optional(db).await?;
    Ok(row.and_then(|r| serde_json::from_str(&r.get::<String, _>(0)).ok()))
}

pub async fn set_setting<T: Serialize>(db: &Db, key: &str, value: &T) -> sqlx::Result<()> {
    let json = serde_json::to_string(value).expect("serializable setting");
    sqlx::query(
        "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(key)
    .bind(json)
    .bind(time::now_str())
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_apply_and_settings_round_trip() {
        let db = connect_memory().await.unwrap();
        set_setting(&db, "x", &serde_json::json!({"a": 1})).await.unwrap();
        let v: Option<serde_json::Value> = get_setting(&db, "x").await.unwrap();
        assert_eq!(v.unwrap()["a"], 1);
        set_setting(&db, "x", &2).await.unwrap();
        assert_eq!(get_setting::<i64>(&db, "x").await.unwrap(), Some(2));
        let tables: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type='table'").fetch_all(&db).await.unwrap();
        for t in ["installations", "notifications", "jobs", "push_subscriptions", "operations", "backups"] {
            assert!(tables.iter().any(|n| n == t), "missing table {t}");
        }
    }

    #[tokio::test]
    async fn migrations_are_idempotent_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("db/ginhub.db");
        let db = connect(&path).await.unwrap();
        set_setting(&db, "keep", &"me").await.unwrap();
        db.close().await;
        // Reopening runs the migrator again without losing data.
        let db = connect(&path).await.unwrap();
        assert_eq!(get_setting::<String>(&db, "keep").await.unwrap().as_deref(), Some("me"));
    }
}
