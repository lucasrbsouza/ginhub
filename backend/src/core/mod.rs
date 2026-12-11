//! Core domain vocabulary shared by every module.
//!
//! The enums here are persisted as lowercase snake_case strings in SQLite and
//! serialized the same way over the API, so the two never drift apart.

use serde::{Deserialize, Serialize};

pub mod time;

/// Declares a string-backed enum with `as_str`, `parse` and serde support.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name {
            $(
                #[serde(rename = $text)]
                $variant,
            )+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn parse(value: &str) -> Option<Self> {
                match value {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

string_enum!(
    /// The AI tools GinHub knows how to manage.
    ToolId {
        ClaudeCode => "claude_code",
        Codex => "codex",
        OpenCode => "opencode",
        Antigravity => "antigravity",
    }
);

impl ToolId {
    pub fn display_name(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Claude Code",
            ToolId::Codex => "OpenAI Codex",
            ToolId::OpenCode => "OpenCode",
            ToolId::Antigravity => "Antigravity",
        }
    }
}

string_enum!(
    /// Skill or plugin.
    Kind {
        Skill => "skill",
        Plugin => "plugin",
    }
);

string_enum!(
    /// Global (user-wide) or local (inside a project).
    Scope {
        Global => "global",
        Local => "local",
    }
);

string_enum!(
    InstallStatus {
        Active => "active",
        Disabled => "disabled",
        Problem => "problem",
        Unknown => "unknown",
    }
);

string_enum!(
    /// How trustworthy a date is. Never present an estimate as a fact.
    DateConfidence {
        Proven => "proven",
        Estimated => "estimated",
        Unknown => "unknown",
    }
);

string_enum!(
    /// Who performs an operation.
    Mechanism {
        Hub => "hub",
        Command => "command",
        Unsupported => "unsupported",
    }
);

string_enum!(
    CompatStatus {
        Compatible => "compatible",
        Partial => "partial",
        Incompatible => "incompatible",
        Unverified => "unverified",
    }
);

string_enum!(
    UpdateStatus {
        Unknown => "unknown",
        UpToDate => "up_to_date",
        Available => "available",
        PinnedNewer => "pinned_newer",
        Error => "error",
        NotCheckable => "not_checkable",
    }
);

string_enum!(
    /// Where an installation came from.
    Origin {
        User => "user",
        Marketplace => "marketplace",
        Bundled => "bundled",
        Synced => "synced",
        SkillsDir => "skills_dir",
        Hub => "hub",
        ToolCli => "tool_cli",
    }
);

string_enum!(
    /// On-disk package format.
    Format {
        AgentSkill => "agent_skill",
        ClaudePlugin => "claude_plugin",
        CodexPlugin => "codex_plugin",
        OpenCodePlugin => "opencode_plugin",
        AntigravityPlugin => "antigravity_plugin",
    }
);

impl Format {
    pub fn kind(self) -> Kind {
        match self {
            Format::AgentSkill => Kind::Skill,
            _ => Kind::Plugin,
        }
    }
}

// `Marketplace`: pinned to one commit by the marketplace it was installed
// from; `source_ref` holds the commit the marketplace currently offers.
string_enum!(
    RefKind {
        Branch => "branch",
        Tag => "tag",
        Commit => "commit",
        Default => "default",
        Marketplace => "marketplace",
    }
);

string_enum!(
    OperationKind {
        Install => "install",
        Update => "update",
        Remove => "remove",
        Enable => "enable",
        Disable => "disable",
        Rollback => "rollback",
        ToolUpdate => "tool_update",
    }
);

string_enum!(
    OperationStatus {
        Pending => "pending",
        Running => "running",
        Succeeded => "succeeded",
        Failed => "failed",
        Skipped => "skipped",
        Interrupted => "interrupted",
    }
);

string_enum!(
    NotificationCategory {
        Updates => "updates",
        Security => "security",
        Compatibility => "compatibility",
        Tools => "tools",
        Integrations => "integrations",
        Projects => "projects",
        Installations => "installations",
        System => "system",
        General => "general",
    }
);

string_enum!(
    Priority {
        Low => "low",
        Medium => "medium",
        High => "high",
        Critical => "critical",
    }
);

impl Priority {
    pub fn rank(self) -> u8 {
        match self {
            Priority::Low => 0,
            Priority::Medium => 1,
            Priority::High => 2,
            Priority::Critical => 3,
        }
    }
}

/// Normalizes a name for grouping: lowercase, non-alphanumerics collapsed to `-`.
pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip() {
        for tool in ToolId::ALL {
            assert_eq!(ToolId::parse(tool.as_str()), Some(*tool));
        }
        assert_eq!(UpdateStatus::parse("pinned_newer"), Some(UpdateStatus::PinnedNewer));
        assert_eq!(Kind::parse("nope"), None);
        assert_eq!(serde_json::to_string(&ToolId::ClaudeCode).unwrap(), "\"claude_code\"");
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_name("Frontend Design"), "frontend-design");
        assert_eq!(normalize_name("  caveman_commit!! "), "caveman-commit");
        assert_eq!(normalize_name("--x--"), "x");
    }

    #[test]
    fn priority_ranks_are_ordered() {
        assert!(Priority::Critical.rank() > Priority::High.rank());
        assert!(Priority::High.rank() > Priority::Medium.rank());
        assert!(Priority::Medium.rank() > Priority::Low.rank());
    }
}
