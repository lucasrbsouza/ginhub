//! Reads `host-probe.json`, written on the host by `scripts/host-probe.sh`.
//!
//! The container cannot run host binaries, so tool versions that are not
//! recorded in a readable file come from this optional, read-only probe.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HostProbe {
    pub generated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tools: BTreeMap<String, ProbeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProbeEntry {
    /// Raw `--version` output (first line).
    pub raw: Option<String>,
    pub path: Option<String>,
}

impl HostProbe {
    pub fn load(path: &Path) -> Option<HostProbe> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Version for `key` extracted from the raw output, with a source label.
    pub fn version(&self, key: &str) -> Option<(String, String)> {
        let entry = self.tools.get(key)?;
        let raw = entry.raw.as_deref()?;
        let version = extract_version(raw)?;
        let when = self.generated_at.map(|t| t.to_rfc3339()).unwrap_or_else(|| "unknown time".into());
        Some((version, format!("host probe (`{key} --version`, {when})")))
    }
}

/// Extracts the first `x.y.z[-pre]` token from a version string.
pub fn extract_version(raw: &str) -> Option<String> {
    let re = regex::Regex::new(r"\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.\-]+)?").expect("static regex");
    re.find(raw).map(|m| m.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_versions() {
        assert_eq!(extract_version("2.1.341 (Claude Code)").as_deref(), Some("2.1.341"));
        assert_eq!(extract_version("codex-cli 0.163.0").as_deref(), Some("0.163.0"));
        assert_eq!(extract_version("v1.2.3-beta.1 build").as_deref(), Some("1.2.3-beta.1"));
        assert_eq!(extract_version("no version"), None);
    }
}
