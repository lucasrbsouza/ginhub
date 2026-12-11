//! Compatibility matrix.
//!
//! Classification rules (documented in docs/COMPATIBILITY.md):
//!
//! * **incompatible** — the tool cannot load the package format, or a
//!   required field is missing for that tool.
//! * **partial** — it loads, but documented features are ignored or need an
//!   adaptation (e.g. Claude-only frontmatter, `!`cmd`` injection, plugin
//!   components the tool does not have, only bundled skills usable).
//! * **compatible** — the format is natively supported *and* there is
//!   positive evidence beyond the file format: the maintainer targets the
//!   tool, it is installed and active there, or the user confirmed it works.
//! * **unverified** — the format is supported but no such evidence exists.
//!
//! Every result carries the evidence used, with its source.

use serde::{Deserialize, Serialize};

use crate::adapters::{AdapterRef, FormatLevel};
use crate::analysis::PackageCandidate;
use crate::core::{CompatStatus, Format, Kind, ToolId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Evidence {
    /// official_docs | package_structure | maintainer | installed | user_test
    pub kind: String,
    pub detail: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompatDetails {
    pub summary: String,
    pub works: Vec<String>,
    pub not_working: Vec<String>,
    pub adaptations: Vec<String>,
    pub unavailable: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatResult {
    pub tool: ToolId,
    pub status: CompatStatus,
    pub details: CompatDetails,
    pub evidence: Vec<Evidence>,
}

/// Extra, non-structural evidence available for a package.
#[derive(Debug, Clone, Default)]
pub struct ExtraEvidence {
    /// Tools mentioned by the maintainer (README / manifests).
    pub declared_tools: Vec<String>,
    /// Tools where the package is installed and active.
    pub installed_active: Vec<ToolId>,
    /// User test results: (tool, works?, note).
    pub user_tests: Vec<(ToolId, bool, String)>,
}

fn ev(kind: &str, detail: impl Into<String>, source: Option<&str>) -> Evidence {
    Evidence { kind: kind.into(), detail: detail.into(), source: source.map(String::from) }
}

pub fn evaluate(pkg: &PackageCandidate, adapter: &AdapterRef, extra: &ExtraEvidence) -> CompatResult {
    let tool = adapter.id();
    let mut d = CompatDetails::default();
    let mut evidence = Vec::new();

    // User tests override everything else.
    if let Some((_, works, note)) = extra.user_tests.iter().rev().find(|(t, _, _)| *t == tool) {
        evidence.push(ev("user_test", format!("Confirmed by the user: {}", if *works { "works" } else { "does not work" }), None));
        if !note.is_empty() {
            d.summary = note.clone();
        } else {
            d.summary = if *works { "Confirmed working by the user." } else { "Reported not working by the user." }.into();
        }
        return CompatResult {
            tool,
            status: if *works { CompatStatus::Compatible } else { CompatStatus::Incompatible },
            details: d,
            evidence,
        };
    }

    // Best native support among the package's formats.
    let mut best: Option<(Format, crate::adapters::FormatSupport)> = None;
    for f in &pkg.formats {
        let s = adapter.supports_format(*f);
        let better = match (&best, s.level) {
            (None, _) => true,
            (Some((_, b)), FormatLevel::Native) => b.level != FormatLevel::Native,
            (Some((_, b)), FormatLevel::ViaConversion) => b.level == FormatLevel::None,
            _ => false,
        };
        if better {
            best = Some((*f, s));
        }
    }
    let Some((format, support)) = best else {
        d.summary = "No recognizable package format.".into();
        return CompatResult { tool, status: CompatStatus::Unverified, details: d, evidence };
    };
    evidence.push(ev("official_docs", format!("{}: {}", format, support.note), Some(support.source)));

    match support.level {
        FormatLevel::None => {
            d.summary = format!("{} cannot load this package format ({format}).", tool.display_name());
            d.not_working.push(support.note.to_string());
            if !pkg.bundled_skills.is_empty() {
                d.adaptations.push(format!("Install the {} bundled skill(s) individually.", pkg.bundled_skills.len()));
            }
            return CompatResult { tool, status: CompatStatus::Incompatible, details: d, evidence };
        }
        FormatLevel::ViaConversion => {
            if pkg.bundled_skills.is_empty()
                && !(tool == ToolId::Antigravity && format == Format::ClaudePlugin)
                && !(tool == ToolId::Codex && format == Format::ClaudePlugin)
            {
                d.summary = format!("{} cannot use this package directly and it bundles no skills.", tool.display_name());
                d.not_working.push(support.note.to_string());
                return CompatResult { tool, status: CompatStatus::Incompatible, details: d, evidence };
            }
            d.summary = format!("Usable in {} with adaptations.", tool.display_name());
            d.works.push(support.note.to_string());
            if !pkg.bundled_skills.is_empty() {
                d.works.push(format!(
                    "{} bundled skill(s): {}",
                    pkg.bundled_skills.len(),
                    pkg.bundled_skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
                ));
                d.adaptations.push("Install the bundled skills individually for this tool.".into());
            }
            if pkg.features.has_hooks {
                d.unavailable.push("hooks".into());
            }
            if pkg.features.has_mcp {
                d.unavailable.push("bundled MCP server configuration".into());
            }
            if pkg.features.has_agents {
                d.unavailable.push("subagents".into());
            }
            if pkg.features.has_commands {
                d.unavailable.push("slash commands".into());
            }
            return CompatResult { tool, status: CompatStatus::Partial, details: d, evidence };
        }
        FormatLevel::Native => {}
    }

    evidence.push(ev(
        "package_structure",
        format!("Package is a {} ({})", format, if pkg.kind == Kind::Skill { "SKILL.md" } else { "plugin manifest" }),
        None,
    ));

    // Native: look for features this tool ignores or requires.
    let f = &pkg.features;
    let mut partial = false;
    let mut incompatible = false;
    if pkg.kind == Kind::Skill {
        let has_desc = pkg.description.is_some();
        if !has_desc {
            match tool {
                ToolId::Codex | ToolId::Antigravity => {
                    incompatible = true;
                    d.not_working.push("SKILL.md has no `description`, which this tool requires.".into());
                }
                _ => {
                    partial = true;
                    d.not_working.push("Without a `description` the skill is not advertised to the model.".into());
                }
            }
        }
        if tool != ToolId::ClaudeCode {
            if !f.claude_only_frontmatter.is_empty() {
                partial = true;
                d.unavailable.push(format!("Claude Code-only frontmatter is ignored: {}", f.claude_only_frontmatter.join(", ")));
            }
            if f.uses_shell_injection {
                partial = true;
                d.not_working.push("!`command` injection is a Claude Code feature; the command text is passed literally.".into());
            }
            if f.uses_arguments_placeholder {
                partial = true;
                d.not_working.push("$ARGUMENTS is substituted only by Claude Code.".into());
            }
            if f.uses_claude_plugin_root {
                partial = true;
                d.not_working.push("${CLAUDE_PLUGIN_ROOT} / CLAUDE_SKILL_DIR variables are Claude Code-specific.".into());
            }
        }
        if tool == ToolId::Codex && f.has_openai_yaml {
            d.works.push("agents/openai.yaml metadata (Codex-specific) is used.".into());
        }
        if tool != ToolId::Codex && f.has_openai_yaml {
            d.unavailable.push("agents/openai.yaml (Codex-only metadata) is ignored.".into());
        }
        if !f.name_is_portable {
            d.adaptations.push("The name is not lowercase kebab-case; some tools recommend it.".into());
        }
        d.works.push("Instructions in SKILL.md are loaded on demand.".into());
    } else if format == Format::OpenCodePlugin {
        let extra_deps: Vec<_> = f.npm_dependencies.iter().filter(|d| d.as_str() != "@opencode-ai/plugin").cloned().collect();
        if !extra_deps.is_empty() {
            partial = true;
            d.adaptations.push(format!("Install its npm dependencies ({}) in the plugin folder.", extra_deps.join(", ")));
        }
        d.works.push("Loaded at startup from the plugins folder.".into());
    } else {
        d.works.push("Plugin components load while the plugin is enabled.".into());
    }

    // Positive evidence beyond the format.
    let tool_key = tool.as_str();
    let declared = extra.declared_tools.iter().any(|t| t == tool_key);
    let installed = extra.installed_active.contains(&tool);
    if declared {
        evidence.push(ev("maintainer", format!("The repository documentation mentions {}", tool.display_name()), None));
    }
    if installed {
        evidence.push(ev("installed", format!("Installed and active in {}", tool.display_name()), None));
    }

    let status = if incompatible {
        d.summary = format!("Missing data required by {}.", tool.display_name());
        CompatStatus::Incompatible
    } else if partial {
        d.summary = format!("Works in {} with limitations.", tool.display_name());
        CompatStatus::Partial
    } else if declared || installed {
        d.summary = format!("Supported format with positive evidence for {}.", tool.display_name());
        CompatStatus::Compatible
    } else {
        d.summary =
            format!("The format is supported by {}, but nothing confirms this package was made or tested for it.", tool.display_name());
        CompatStatus::Unverified
    };
    CompatResult { tool, status, details: d, evidence }
}

pub fn evaluate_all(pkg: &PackageCandidate, adapters: &[AdapterRef], extra: &ExtraEvidence) -> Vec<CompatResult> {
    adapters.iter().map(|a| evaluate(pkg, a, extra)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{PackageFeatures, Risk};

    fn skill(features: PackageFeatures, description: Option<&str>) -> PackageCandidate {
        PackageCandidate {
            id: "s".into(),
            kind: Kind::Skill,
            formats: vec![Format::AgentSkill],
            name: "s".into(),
            display_name: None,
            description: description.map(String::from),
            version: None,
            license: None,
            subpath: "s".into(),
            single_file: false,
            file_count: 1,
            total_bytes: 1,
            bundled_skills: vec![],
            features,
            risks: Vec::<Risk>::new(),
            frontmatter: None,
        }
    }

    fn adapter(tool: ToolId) -> AdapterRef {
        crate::adapters::adapter_for(&crate::adapters::registry(), tool).unwrap()
    }

    #[test]
    fn plain_skill_without_evidence_is_unverified() {
        let pkg = skill(PackageFeatures { name_is_portable: true, ..Default::default() }, Some("d"));
        let r = evaluate(&pkg, &adapter(ToolId::Codex), &ExtraEvidence::default());
        assert_eq!(r.status, CompatStatus::Unverified);
    }

    #[test]
    fn evidence_makes_it_compatible() {
        let pkg = skill(PackageFeatures { name_is_portable: true, ..Default::default() }, Some("d"));
        let extra = ExtraEvidence { declared_tools: vec!["codex".into()], ..Default::default() };
        assert_eq!(evaluate(&pkg, &adapter(ToolId::Codex), &extra).status, CompatStatus::Compatible);
    }

    #[test]
    fn claude_features_make_other_tools_partial() {
        let pkg = skill(PackageFeatures { uses_shell_injection: true, name_is_portable: true, ..Default::default() }, Some("d"));
        let extra = ExtraEvidence { declared_tools: vec!["claude_code".into(), "opencode".into()], ..Default::default() };
        assert_eq!(evaluate(&pkg, &adapter(ToolId::ClaudeCode), &extra).status, CompatStatus::Compatible);
        let oc = evaluate(&pkg, &adapter(ToolId::OpenCode), &extra);
        assert_eq!(oc.status, CompatStatus::Partial);
        assert!(!oc.details.not_working.is_empty());
    }

    #[test]
    fn missing_description_is_incompatible_for_codex() {
        let pkg = skill(PackageFeatures { name_is_portable: true, ..Default::default() }, None);
        assert_eq!(evaluate(&pkg, &adapter(ToolId::Codex), &ExtraEvidence::default()).status, CompatStatus::Incompatible);
    }

    #[test]
    fn opencode_plugin_is_incompatible_with_claude() {
        let mut pkg = skill(PackageFeatures::default(), Some("d"));
        pkg.kind = Kind::Plugin;
        pkg.formats = vec![Format::OpenCodePlugin];
        assert_eq!(evaluate(&pkg, &adapter(ToolId::ClaudeCode), &ExtraEvidence::default()).status, CompatStatus::Incompatible);
    }

    #[test]
    fn user_tests_win() {
        let pkg = skill(PackageFeatures::default(), Some("d"));
        let extra = ExtraEvidence { user_tests: vec![(ToolId::OpenCode, false, String::new())], ..Default::default() };
        assert_eq!(evaluate(&pkg, &adapter(ToolId::OpenCode), &extra).status, CompatStatus::Incompatible);
    }
}
