//! General hub settings stored in SQLite (notification preferences live in
//! `notifications::NotificationPrefs`, job intervals in the `jobs` table).

use serde::{Deserialize, Serialize};

use crate::database::{Db, get_setting, set_setting};

pub const KEY: &str = "hub_settings";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HubSettings {
    /// Check for updates whenever the Hub is opened (in addition to the
    /// periodic background checks).
    pub check_on_open: bool,
    /// Minimum minutes between "on open" checks.
    pub check_on_open_min_minutes: u32,
    /// Days to keep backup files.
    pub backup_retention_days: u32,
    /// Days to keep records of installations that disappeared from disk.
    pub missing_retention_days: u32,
}

impl Default for HubSettings {
    fn default() -> Self {
        HubSettings { check_on_open: false, check_on_open_min_minutes: 60, backup_retention_days: 30, missing_retention_days: 30 }
    }
}

impl HubSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=3650).contains(&self.backup_retention_days) {
            return Err("backup_retention_days must be between 1 and 3650".into());
        }
        if !(1..=3650).contains(&self.missing_retention_days) {
            return Err("missing_retention_days must be between 1 and 3650".into());
        }
        if !(5..=10_080).contains(&self.check_on_open_min_minutes) {
            return Err("check_on_open_min_minutes must be between 5 and 10080".into());
        }
        Ok(())
    }
}

pub async fn load(db: &Db) -> HubSettings {
    get_setting::<HubSettings>(db, KEY).await.ok().flatten().unwrap_or_default()
}

pub async fn save(db: &Db, s: &HubSettings) -> sqlx::Result<()> {
    set_setting(db, KEY, s).await
}
