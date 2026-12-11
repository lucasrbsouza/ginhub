//! Documentation per integration and per tool.
//!
//! Only two kinds of content are shown, always with their source:
//! * the package's own files (SKILL.md, README, docs/, manifests);
//! * documented facts about how each tool loads and invokes skills/plugins
//!   (from the adapters, which cite the official documentation).
//!
//! Nothing is generated: when a package says nothing about a tool, the
//! tool tab says so.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::time::now_str;
use crate::core::{Kind, ToolId};
use crate::inventory::query;
use crate::sources::registry::truncate;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct DocSource {
    pub file: String,
    pub path: String,
    pub kind: &'static str,
    pub content: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub heading: String,
    pub level: usize,
    pub content: String,
    pub file: String,
}

const MAX_FILE: usize = 80_000;
const MAX_TOTAL: usize = 400_000;

fn keywords(tool: ToolId) -> &'static [&'static str] {
    match tool {
        ToolId::ClaudeCode => &["claude code", "claude-code", "claude"],
        ToolId::Codex => &["codex"],
        ToolId::OpenCode => &["opencode"],
        ToolId::Antigravity => &["antigravity", "agy", "gemini"],
    }
}

/// Splits Markdown into heading sections (fenced code blocks respected).
pub fn sections(markdown: &str, file: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut in_code = false;
    let mut current = Section { heading: String::new(), level: 0, content: String::new(), file: file.into() };
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        let t = line.trim_start();
        if !in_code && t.starts_with('#') {
            let level = t.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&level) && t.chars().nth(level) == Some(' ') {
                if !current.heading.is_empty() || !current.content.trim().is_empty() {
                    out.push(current);
                }
                current = Section { heading: t[level..].trim().to_string(), level, content: String::new(), file: file.into() };
                continue;
            }
        }
        current.content.push_str(line);
        current.content.push('\n');
    }
    if !current.heading.is_empty() || !current.content.trim().is_empty() {
        out.push(current);
    }
    out
}

/// Sections whose heading names the tool (plus their sub-sections).
pub fn sections_for_tool(all: &[Section], tool: ToolId) -> Vec<Section> {
    let kw = keywords(tool);
    let mut out = Vec::new();
    let mut take_until: Option<usize> = None;
    for s in all {
        if let Some(level) = take_until {
            if s.level > level {
                out.push(s.clone());
                continue;
            }
            take_until = None;
        }
        let h = s.heading.to_lowercase();
        let matches = kw.iter().any(|k| {
            // Avoid "claude" matching inside other words.
            h.split(|c: char| !c.is_alphanumeric() && c != '-').any(|w| w == *k) || (k.contains(' ') && h.contains(k))
        });
        if matches {
            out.push(s.clone());
            take_until = Some(s.level);
        }
    }
    out
}

fn collect_sources(root: &Path) -> Vec<DocSource> {
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut push = |p: PathBuf, kind: &'static str, out: &mut Vec<DocSource>| {
        if total >= MAX_TOTAL || !p.is_file() {
            return;
        }
        if let Ok(text) = std::fs::read_to_string(&p) {
            let truncated = text.len() > MAX_FILE;
            let content = truncate(&text, MAX_FILE);
            total += content.len();
            let file = p.strip_prefix(root).map(|r| r.display().to_string()).unwrap_or_else(|_| p.display().to_string());
            out.push(DocSource { file, path: p.display().to_string(), kind, content, truncated });
        }
    };
    if root.is_file() {
        push(root.to_path_buf(), "package_file", &mut out);
        return out;
    }
    push(root.join("SKILL.md"), "skill_md", &mut out);
    for name in ["README.md", "readme.md", "Readme.md", "README"] {
        let p = root.join(name);
        if p.is_file() {
            push(p, "readme", &mut out);
            break;
        }
    }
    for manifest in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json", "plugin.json", "package.json"] {
        push(root.join(manifest), "manifest", &mut out);
    }
    let docs = root.join("docs");
    if docs.is_dir() {
        let mut files: Vec<PathBuf> = walkdir::WalkDir::new(&docs)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md"))
            .map(|e| e.into_path())
            .collect();
        files.sort();
        for f in files.into_iter().take(20) {
            push(f, "docs", &mut out);
        }
    }
    for sub in ["commands", "skills", "agents"] {
        let dir = root.join(sub);
        if dir.is_dir() {
            let mut files: Vec<PathBuf> = walkdir::WalkDir::new(&dir)
                .max_depth(2)
                .follow_links(false)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md"))
                .map(|e| e.into_path())
                .collect();
            files.sort();
            for f in files.into_iter().take(30) {
                push(f, "component", &mut out);
            }
        }
    }
    out
}

/// Names of components a plugin provides (commands, skills, agents).
fn components(root: &Path) -> Value {
    let list = |sub: &str| -> Vec<String> {
        let Ok(rd) = std::fs::read_dir(root.join(sub)) else { return vec![] };
        let mut v: Vec<String> = rd
            .flatten()
            .map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.strip_suffix(".md").map(String::from).unwrap_or(n)
            })
            .filter(|n| !n.starts_with('.'))
            .collect();
        v.sort();
        v
    };
    json!({ "commands": list("commands"), "skills": list("skills"), "agents": list("agents"),
            "hooks": root.join("hooks/hooks.json").is_file(), "mcp": root.join(".mcp.json").is_file() })
}

pub async fn for_integration(state: &AppState, integration_id: &str) -> anyhow::Result<Option<Value>> {
    let Some(integration) = query::integration(&state.db, integration_id).await? else { return Ok(None) };
    let installations = integration["installations"].as_array().cloned().unwrap_or_default();
    let rep = installations
        .iter()
        .filter(|i| i["missing_since"].is_null())
        .max_by_key(|i| (i["managed_by_hub"].as_bool().unwrap_or(false), !i["read_only"].as_bool().unwrap_or(false)))
        .cloned();
    let Some(rep) = rep else { return Ok(Some(json!({ "integration_id": integration_id, "sources": [], "tools": [] }))) };
    let path = PathBuf::from(rep["path"].as_str().unwrap_or_default());
    let basis = format!("{}|{}", path.display(), rep["content_hash"].as_str().or(rep["last_modified_at"].as_str()).unwrap_or(""));

    if let Some(row) =
        sqlx::query("SELECT basis, content FROM docs_cache WHERE integration_id = ?").bind(integration_id).fetch_optional(&state.db).await?
        && row.get::<String, _>(0) == basis
        && let Ok(v) = serde_json::from_str::<Value>(&row.get::<String, _>(1))
    {
        return Ok(Some(with_live_parts(state, v, &integration)));
    }

    let p2 = path.clone();
    let (sources, comps) = tokio::task::spawn_blocking(move || (collect_sources(&p2), components(&p2))).await?;
    let all_sections: Vec<Section> =
        sources.iter().filter(|s| matches!(s.kind, "readme" | "docs" | "skill_md")).flat_map(|s| sections(&s.content, &s.file)).collect();
    let mut tools = Vec::new();
    for adapter in &state.adapters {
        let tool = adapter.id();
        let specific = sections_for_tool(&all_sections, tool);
        tools.push(json!({ "tool": tool.as_str(), "sections": specific }));
    }
    let doc = json!({
        "integration_id": integration_id,
        "representative_path": path,
        "sources": sources,
        "components": comps,
        "tool_sections": tools,
        "generated_at": now_str(),
    });
    sqlx::query(
        "INSERT INTO docs_cache (integration_id, basis, content, generated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT(integration_id) DO UPDATE SET basis = excluded.basis, content = excluded.content, generated_at = excluded.generated_at",
    )
    .bind(integration_id)
    .bind(&basis)
    .bind(doc.to_string())
    .bind(now_str())
    .execute(&state.db)
    .await?;
    Ok(Some(with_live_parts(state, doc, &integration)))
}

/// Adds the parts that depend on the current state (installations,
/// compatibility, official usage facts), which are never cached.
fn with_live_parts(state: &AppState, mut doc: Value, integration: &Value) -> Value {
    let kind = Kind::parse(integration["kind"].as_str().unwrap_or("skill")).unwrap_or(Kind::Skill);
    let name = integration["name"].as_str().unwrap_or_default().to_string();
    let installations = integration["installations"].as_array().cloned().unwrap_or_default();
    let compat = integration["compatibility"].as_array().cloned().unwrap_or_default();
    let frontmatter = installations.iter().find_map(|i| i["metadata"].get("frontmatter").cloned()).unwrap_or(Value::Null);
    let tool_sections = doc["tool_sections"].as_array().cloned().unwrap_or_default();
    let mut tools = Vec::new();
    for adapter in &state.adapters {
        let tool = adapter.id();
        let here: Vec<Value> =
            installations.iter().filter(|i| i["tool"] == tool.as_str() && i["missing_since"].is_null()).cloned().collect();
        let c = compat.iter().find(|c| c["tool"] == tool.as_str()).cloned().unwrap_or(Value::Null);
        let usage = adapter.usage(kind);
        let sections = tool_sections.iter().find(|t| t["tool"] == tool.as_str()).map(|t| t["sections"].clone()).unwrap_or(json!([]));
        // How to invoke, derived only from documented behavior + frontmatter.
        let mut invocation: Vec<String> = Vec::new();
        if kind == Kind::Skill {
            let user_invocable = frontmatter.get("user-invocable").and_then(Value::as_bool).unwrap_or(true);
            let model_disabled = frontmatter.get("disable-model-invocation").and_then(Value::as_bool).unwrap_or(false);
            if tool == ToolId::ClaudeCode && user_invocable {
                invocation.push(format!("/{name}"));
            }
            if model_disabled && tool == ToolId::ClaudeCode {
                invocation.push("disable-model-invocation: true — only runs when invoked explicitly".into());
            }
        }
        tools.push(json!({
            "tool": tool.as_str(),
            "installed": !here.is_empty(),
            "installations": here,
            "compatibility": c,
            "usage": usage,
            "invocation": invocation,
            "package_sections": sections,
            "capabilities": adapter.capabilities().into_iter().filter(|cap| cap.kind == kind).collect::<Vec<_>>(),
        }));
    }
    doc["tools"] = Value::Array(tools);
    doc["frontmatter"] = frontmatter;
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_filters_sections() {
        let md = "# Tool\nintro\n## Install\n### Claude Code\nuse /plugin\n#### Notes\nmore\n### Codex\nuse codex\n```\n# not a heading\n```\n## Usage\nx";
        let s = sections(md, "README.md");
        assert_eq!(
            s.iter().map(|s| s.heading.as_str()).collect::<Vec<_>>(),
            vec!["Tool", "Install", "Claude Code", "Notes", "Codex", "Usage"]
        );
        let claude = sections_for_tool(&s, ToolId::ClaudeCode);
        assert_eq!(claude.iter().map(|s| s.heading.as_str()).collect::<Vec<_>>(), vec!["Claude Code", "Notes"]);
        let codex = sections_for_tool(&s, ToolId::Codex);
        assert_eq!(codex.len(), 1);
        assert!(codex[0].content.contains("# not a heading"));
        assert!(sections_for_tool(&s, ToolId::OpenCode).is_empty());
    }
}
