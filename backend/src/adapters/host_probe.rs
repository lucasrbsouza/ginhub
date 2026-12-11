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

/// Runs `--version` of each tool found in `dirs` and reads Antigravity's
/// `product.json`, like `scripts/host-probe.sh`. Used on the host only (by
/// GinHub running outside a container, or by the host agent).
pub async fn collect(home: &Path, dirs: &[std::path::PathBuf]) -> HostProbe {
    let mut tools = BTreeMap::new();
    let path_env = std::env::join_paths(dirs).ok();
    for key in ["claude", "codex", "opencode", "agy"] {
        let Some(bin) = crate::host_commands::find_program(key, dirs) else { continue };
        let mut cmd = tokio::process::Command::new(&bin);
        cmd.arg("--version").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
        if let Some(p) = &path_env {
            cmd.env("PATH", p);
        }
        let Ok(Ok(out)) = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await else { continue };
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            tools.insert(key.to_string(), ProbeEntry { raw: Some(first.to_string()), path: Some(bin.display().to_string()) });
        }
    }
    // `antigravity --version` prints its VS Code base version; the IDE
    // version is `ideVersion` in product.json.
    let products = [
        std::path::PathBuf::from("/usr/share/antigravity/resources/app/product.json"),
        std::path::PathBuf::from("/opt/antigravity/resources/app/product.json"),
        std::path::PathBuf::from("/Applications/Antigravity.app/Contents/Resources/app/product.json"),
        home.join("Applications/Antigravity.app/Contents/Resources/app/product.json"),
    ];
    for product in products {
        let Ok(text) = std::fs::read_to_string(&product) else { continue };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if let Some(v) = json.get("ideVersion").and_then(|v| v.as_str()) {
            tools.insert(
                "antigravity".into(),
                ProbeEntry { raw: Some(format!("ideVersion {v}")), path: Some(product.display().to_string()) },
            );
            break;
        }
    }
    HostProbe { generated_at: Some(Utc::now()), tools }
}

/// Writes the probe atomically.
pub fn write(path: &Path, probe: &HostProbe) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(probe)?)?;
    std::fs::rename(tmp, path)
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
