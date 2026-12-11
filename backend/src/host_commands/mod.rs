//! Official tool commands that GinHub may run for the user.
//!
//! Some operations belong to the tools themselves: Claude Code updates its
//! marketplace plugins with `claude plugin update`, and every tool updates
//! itself with its own command. GinHub can run these commands, but only:
//!
//! * from a closed list ([`HostCommand`]), built from structured data GinHub
//!   recorded, never from repository content or free text;
//! * after the user reviewed the exact command and confirmed it;
//! * without a shell, with a timeout, stdin closed and GinHub's own
//!   environment variables removed.
//!
//! When GinHub runs on the host, commands run directly. In a container the
//! host programs are out of reach, so they go through the optional host
//! agent ([`agent`]), which runs the same validation before executing.

pub mod agent;

use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::Config;
use crate::core::ToolId;

/// Output kept from each stream (the end is kept: errors come last).
const MAX_OUTPUT: usize = 64 * 1024;

/// A command GinHub knows how to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostCommand {
    /// `claude plugin update <plugin>@<marketplace> --scope <scope> --json`
    ClaudePluginUpdate {
        /// `plugin@marketplace`
        plugin: String,
        /// `user`, `project` or `local`
        scope: String,
        /// Project folder for the `project` and `local` scopes.
        #[serde(default)]
        project_dir: Option<PathBuf>,
        /// SHA-256 of a marketplace-declared command the user approved
        /// (`--accept-command`). Never `-y`.
        #[serde(default)]
        accept_command: Option<String>,
    },
    /// The tool's own update command (`claude update`, `codex update`,
    /// `opencode upgrade`).
    ToolUpdate { tool: ToolId },
}

fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && s.len() <= 128
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl HostCommand {
    /// The update command of `tool`, when it has one GinHub can run.
    pub fn tool_update(tool: ToolId) -> Option<HostCommand> {
        match tool {
            ToolId::ClaudeCode | ToolId::Codex | ToolId::OpenCode => Some(HostCommand::ToolUpdate { tool }),
            // The Antigravity IDE is a system package (RPM/DEB/app bundle):
            // updating it needs administrator rights.
            ToolId::Antigravity => None,
        }
    }

    /// Rejects anything outside the documented forms.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            HostCommand::ClaudePluginUpdate { plugin, scope, project_dir, accept_command } => {
                let (name, marketplace) = plugin.split_once('@').ok_or("plugin must be <plugin>@<marketplace>")?;
                if !valid_name(name) || !valid_name(marketplace) {
                    return Err(format!("invalid plugin id {plugin:?}"));
                }
                match (scope.as_str(), project_dir) {
                    ("user", None) => {}
                    ("project" | "local", Some(dir)) => {
                        if !dir.is_absolute() || dir.components().any(|c| matches!(c, Component::ParentDir)) {
                            return Err("project folder must be an absolute path".into());
                        }
                    }
                    ("project" | "local", None) => return Err("project folder required for this scope".into()),
                    ("user", Some(_)) => return Err("the user scope takes no project folder".into()),
                    _ => return Err(format!("invalid scope {scope:?}")),
                }
                if let Some(sha) = accept_command
                    && (sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()))
                {
                    return Err("accepted command must be a SHA-256 hex digest".into());
                }
                Ok(())
            }
            HostCommand::ToolUpdate { tool } => match HostCommand::tool_update(*tool) {
                Some(_) => Ok(()),
                None => Err(format!("{} cannot be updated by GinHub", tool.display_name())),
            },
        }
    }

    pub fn program(&self) -> &'static str {
        match self {
            HostCommand::ClaudePluginUpdate { .. } | HostCommand::ToolUpdate { tool: ToolId::ClaudeCode } => "claude",
            HostCommand::ToolUpdate { tool: ToolId::Codex } => "codex",
            HostCommand::ToolUpdate { tool: ToolId::OpenCode } => "opencode",
            HostCommand::ToolUpdate { tool: ToolId::Antigravity } => "agy",
        }
    }

    pub fn args(&self) -> Vec<String> {
        match self {
            HostCommand::ClaudePluginUpdate { plugin, scope, accept_command, .. } => {
                let mut a: Vec<String> = ["plugin", "update", plugin, "--scope", scope, "--json"].iter().map(|s| s.to_string()).collect();
                if let Some(sha) = accept_command {
                    a.push("--accept-command".into());
                    a.push(sha.to_lowercase());
                }
                a
            }
            HostCommand::ToolUpdate { tool: ToolId::OpenCode } => vec!["upgrade".into()],
            HostCommand::ToolUpdate { .. } => vec!["update".into()],
        }
    }

    pub fn cwd(&self) -> Option<&Path> {
        match self {
            HostCommand::ClaudePluginUpdate { project_dir, .. } => project_dir.as_deref(),
            HostCommand::ToolUpdate { .. } => None,
        }
    }

    /// The command as a user would type it in a terminal.
    pub fn display(&self) -> String {
        let mut words = vec![self.program().to_string()];
        words.extend(self.args().iter().map(|a| shell_word(a)));
        let line = words.join(" ");
        match self.cwd() {
            Some(dir) => format!("cd {} && {line}", shell_word(&dir.display().to_string())),
            None => line,
        }
    }

    pub fn timeout(&self) -> Duration {
        match self {
            HostCommand::ClaudePluginUpdate { .. } => Duration::from_secs(5 * 60),
            HostCommand::ToolUpdate { .. } => Duration::from_secs(15 * 60),
        }
    }
}

fn shell_word(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "@%+=:,./_-".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r#"'\''"#))
    }
}

/// What a command printed and how it ended.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub duration_ms: u64,
    /// `direct` or `host_agent`.
    pub via: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }

    /// stdout and stderr together, for the operation record.
    pub fn combined(&self) -> String {
        let mut s = self.stdout.trim_end().to_string();
        if !self.stderr.trim().is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(self.stderr.trim_end());
        }
        s
    }

    /// Last non-empty line of stderr (or stdout), for short error messages.
    pub fn last_line(&self) -> Option<String> {
        let last = |text: &str| text.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(String::from);
        last(&self.stderr).or_else(|| last(&self.stdout))
    }
}

fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    if text.len() <= MAX_OUTPUT {
        return text.into_owned();
    }
    let mut start = text.len() - MAX_OUTPUT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("[… output truncated …]\n{}", &text[start..])
}

/// Folders searched for tool programs: `override_path`, or `PATH` plus the
/// folders the official installers use.
pub fn search_path(home: &Path, override_path: Option<&[PathBuf]>) -> Vec<PathBuf> {
    if let Some(p) = override_path {
        return p.to_vec();
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for extra in [".local/bin", ".opencode/bin", ".npm-global/bin", ".bun/bin", ".cargo/bin"] {
        dirs.push(home.join(extra));
    }
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    dirs
}

/// Finds an executable named `program` in `dirs`.
pub fn find_program(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(program)).find(|p| is_executable(p))
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Runs a validated command on this machine. Used directly when GinHub
/// runs on the host, and by the host agent.
pub async fn run_local(cmd: &HostCommand, home: &Path, dirs: &[PathBuf], via: &str) -> anyhow::Result<CommandOutput> {
    cmd.validate().map_err(|e| anyhow::anyhow!(e))?;
    let program = find_program(cmd.program(), dirs).ok_or_else(|| anyhow::anyhow!("`{}` was not found on this computer", cmd.program()))?;
    let cwd = cmd.cwd().unwrap_or(home);
    if !cwd.is_dir() {
        anyhow::bail!("folder {} does not exist", cwd.display());
    }
    let mut command = tokio::process::Command::new(&program);
    command
        .args(cmd.args())
        .current_dir(cwd)
        .env("PATH", std::env::join_paths(dirs)?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // GinHub's own settings (access token, GitHub token…) are not the tool's business.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GINHUB_") {
            command.env_remove(key);
        }
    }
    let started = Instant::now();
    let child = command.spawn().map_err(|e| anyhow::anyhow!("cannot start {}: {e}", program.display()))?;
    let result = tokio::time::timeout(cmd.timeout(), child.wait_with_output()).await;
    let duration_ms = started.elapsed().as_millis() as u64;
    Ok(match result {
        Ok(out) => {
            let out = out?;
            CommandOutput {
                exit_code: out.status.code(),
                stdout: tail(&out.stdout),
                stderr: tail(&out.stderr),
                timed_out: false,
                duration_ms,
                via: via.into(),
            }
        }
        Err(_) => CommandOutput {
            exit_code: None,
            stderr: format!("stopped after {} seconds", cmd.timeout().as_secs()),
            timed_out: true,
            duration_ms,
            via: via.into(),
            ..Default::default()
        },
    })
}

/// How GinHub can run commands right now.
#[derive(Debug, Clone, Serialize)]
pub struct RunnerStatus {
    /// `direct`, `host_agent` or `none`.
    pub mode: &'static str,
    pub available: bool,
    /// Why commands cannot run: `disabled`, `agent_not_installed`,
    /// `agent_not_running`.
    pub reason: Option<&'static str>,
    pub in_container: bool,
    pub agent: Option<agent::Heartbeat>,
}

pub fn status(config: &Config) -> RunnerStatus {
    let heartbeat = agent::read_heartbeat(&config.host_agent_dir());
    let fresh = heartbeat.as_ref().filter(|h| h.is_fresh());
    let (mode, reason) = if !config.host_commands {
        ("none", Some("disabled"))
    } else if !config.in_container {
        ("direct", None)
    } else if fresh.is_some() {
        ("host_agent", None)
    } else if heartbeat.is_some() {
        ("none", Some("agent_not_running"))
    } else {
        ("none", Some("agent_not_installed"))
    };
    RunnerStatus { mode, available: reason.is_none(), reason, in_container: config.in_container, agent: heartbeat }
}

/// Runs `cmd` the way [`status`] says is possible.
pub async fn run(config: &Config, cmd: &HostCommand) -> anyhow::Result<CommandOutput> {
    cmd.validate().map_err(|e| anyhow::anyhow!(e))?;
    let st = status(config);
    match st.mode {
        "direct" => {
            let dirs = search_path(&config.home, config.host_path.as_deref());
            run_local(cmd, &config.home, &dirs, "direct").await
        }
        "host_agent" => agent::submit(&config.host_agent_dir(), cmd).await,
        _ => anyhow::bail!("GinHub cannot run tool commands here ({})", st.reason.unwrap_or("unavailable")),
    }
}

/// Result line printed by `claude plugin update --json`.
#[derive(Debug, Clone, PartialEq)]
pub enum ClaudePluginResult {
    Updated(Value),
    /// The marketplace declares a command that a person must approve.
    NeedsApproval {
        command: String,
        sha256: String,
        raw: Value,
    },
    Failed {
        message: String,
        raw: Value,
    },
}

/// Interprets `claude plugin update --json` output.
pub fn claude_plugin_result(out: &CommandOutput) -> ClaudePluginResult {
    let json = out
        .stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(|v| v.is_object() && (v.get("outcome").is_some() || v.get("shownCommand").is_some()));
    let Some(raw) = json else {
        return if out.success() {
            ClaudePluginResult::Updated(Value::Null)
        } else {
            ClaudePluginResult::Failed {
                message: out.last_line().unwrap_or_else(|| "the command failed without output".into()),
                raw: Value::Null,
            }
        };
    };
    let outcome = raw.get("outcome").and_then(Value::as_str).unwrap_or("");
    let failed = !out.success() || matches!(outcome, "failed" | "error" | "refused" | "cancelled");
    if failed
        && let Some(shown) = raw.get("shownCommand")
        && let Some(sha) = shown.get("sha256").and_then(Value::as_str)
    {
        let command = ["command", "text", "display", "commandLine", "line"]
            .iter()
            .find_map(|k| shown.get(*k).and_then(Value::as_str))
            .map(String::from)
            .unwrap_or_else(|| serde_json::to_string_pretty(shown).unwrap_or_default());
        return ClaudePluginResult::NeedsApproval { command, sha256: sha.to_lowercase(), raw };
    }
    if failed {
        let message = raw
            .get("message")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| out.last_line())
            .unwrap_or_else(|| "the update failed".into());
        return ClaudePluginResult::Failed { message, raw };
    }
    ClaudePluginResult::Updated(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: &str, scope: &str, dir: Option<&str>) -> HostCommand {
        HostCommand::ClaudePluginUpdate {
            plugin: id.into(),
            scope: scope.into(),
            project_dir: dir.map(PathBuf::from),
            accept_command: None,
        }
    }

    #[test]
    fn builds_documented_commands() {
        let c = plugin("caveman@caveman", "user", None);
        assert!(c.validate().is_ok());
        assert_eq!(c.program(), "claude");
        assert_eq!(c.args(), ["plugin", "update", "caveman@caveman", "--scope", "user", "--json"]);
        assert_eq!(c.display(), "claude plugin update caveman@caveman --scope user --json");

        let c = HostCommand::ClaudePluginUpdate {
            plugin: "a@b".into(),
            scope: "project".into(),
            project_dir: Some("/home/u/my app".into()),
            accept_command: Some("AB".repeat(32)),
        };
        assert!(c.validate().is_ok());
        assert_eq!(c.args().last().unwrap(), &"ab".repeat(32));
        assert!(c.display().starts_with("cd '/home/u/my app' && claude plugin update a@b --scope project --json --accept-command"));
        assert!(!c.args().iter().any(|a| a == "-y" || a == "--yes"));

        assert_eq!(HostCommand::tool_update(ToolId::ClaudeCode).unwrap().display(), "claude update");
        assert_eq!(HostCommand::tool_update(ToolId::Codex).unwrap().display(), "codex update");
        assert_eq!(HostCommand::tool_update(ToolId::OpenCode).unwrap().display(), "opencode upgrade");
        assert!(HostCommand::tool_update(ToolId::Antigravity).is_none());
        assert!(HostCommand::ToolUpdate { tool: ToolId::Antigravity }.validate().is_err());
    }

    #[test]
    fn rejects_anything_else() {
        for id in ["caveman", "-y@x", "a b@c", "a@b;rm -rf ~", "a@$(id)", "@b", "a@", "a@b@c", "../x@y"] {
            assert!(plugin(id, "user", None).validate().is_err(), "{id}");
        }
        assert!(plugin("a@b", "managed", None).validate().is_err());
        assert!(plugin("a@b", "user", Some("/tmp")).validate().is_err());
        assert!(plugin("a@b", "project", None).validate().is_err());
        assert!(plugin("a@b", "local", Some("relative/dir")).validate().is_err());
        assert!(plugin("a@b", "local", Some("/home/u/../etc")).validate().is_err());
        let bad_sha = HostCommand::ClaudePluginUpdate {
            plugin: "a@b".into(),
            scope: "user".into(),
            project_dir: None,
            accept_command: Some("not-a-hash".into()),
        };
        assert!(bad_sha.validate().is_err());
    }

    #[test]
    fn reads_claude_plugin_results() {
        let out = |code: i32, stdout: &str| CommandOutput { exit_code: Some(code), stdout: stdout.into(), ..Default::default() };
        let ok = out(0, r#"{"command":"update","outcome":"updated","plugin":"a@b"}"#);
        assert!(matches!(claude_plugin_result(&ok), ClaudePluginResult::Updated(_)));
        let failed = out(
            1,
            r#"{"command":"update","outcome":"failed","plugin":"x@y","message":"Plugin \"x\" not found","failureCode":"not_found"}"#,
        );
        assert_eq!(
            claude_plugin_result(&failed),
            ClaudePluginResult::Failed {
                message: "Plugin \"x\" not found".into(),
                raw: serde_json::from_str(failed.stdout.as_str()).unwrap()
            }
        );
        let sha = "c".repeat(64);
        let approval = out(1, &format!(r#"{{"outcome":"failed","shownCommand":{{"command":"npx x","sha256":"{sha}"}}}}"#));
        match claude_plugin_result(&approval) {
            ClaudePluginResult::NeedsApproval { command, sha256, .. } => {
                assert_eq!(command, "npx x");
                assert_eq!(sha256, sha);
            }
            other => panic!("{other:?}"),
        }
        let silent_failure = CommandOutput { exit_code: Some(2), stderr: "boom\n".into(), ..Default::default() };
        assert!(matches!(claude_plugin_result(&silent_failure), ClaudePluginResult::Failed { message, .. } if message == "boom"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn runs_without_a_shell_and_without_ginhub_settings() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("opencode");
        std::fs::write(&script, "#!/bin/sh\necho \"args:$*\"\necho \"token:${GINHUB_ACCESS_TOKEN:-none}\"\necho warn >&2\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: test-only environment change before the child is spawned.
        unsafe { std::env::set_var("GINHUB_ACCESS_TOKEN", "secret") };
        let cmd = HostCommand::tool_update(ToolId::OpenCode).unwrap();
        let out = run_local(&cmd, dir.path(), std::slice::from_ref(&bin), "direct").await.unwrap();
        unsafe { std::env::remove_var("GINHUB_ACCESS_TOKEN") };
        assert!(out.success());
        assert!(out.stdout.contains("args:upgrade"));
        assert!(out.stdout.contains("token:none"));
        assert_eq!(out.stderr.trim(), "warn");
        let missing = HostCommand::tool_update(ToolId::Codex).unwrap();
        assert!(run_local(&missing, dir.path(), &[bin], "direct").await.unwrap_err().to_string().contains("not found"));
    }
}
