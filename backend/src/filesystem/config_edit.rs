//! Structured, previewable edits to the tools' configuration files.
//!
//! Every edit is computed in memory first (so it can be shown to the user as
//! a diff), then applied atomically with a backup of the original file.
//! Files that do not parse are never modified.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditKind {
    /// Sets (`Some`) or removes (`None`) a value at an object path in a JSON file.
    /// Empty parent objects left behind by a removal are pruned.
    JsonSet { path: Vec<String>, value: Option<Value> },
    /// Codex: `[plugins."<key>"] enabled = <bool>`.
    TomlPluginEnabled { key: String, enabled: bool },
    /// Codex: make a skill enabled/disabled through `[[skills.config]]`.
    TomlSkillEnabled { skill_md: String, name: String, enabled: bool },
    /// Codex: drop `[[skills.config]]` entries that point at `skill_md`.
    TomlRemoveSkillEntries { skill_md: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfigEdit {
    pub file: PathBuf,
    pub description: String,
    pub kind: EditKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct EditPreview {
    pub file: PathBuf,
    pub description: String,
    pub creates_file: bool,
    pub changed: bool,
    pub removed_lines: Vec<String>,
    pub added_lines: Vec<String>,
}

/// Computes the new file content for `edit` given the current content.
pub fn render(edit: &ConfigEdit, current: Option<&str>) -> anyhow::Result<String> {
    match &edit.kind {
        EditKind::JsonSet { path, value } => render_json(current, path, value.as_ref()),
        EditKind::TomlPluginEnabled { key, enabled } => {
            let mut doc = parse_toml(current)?;
            let plugins = ensure_table(doc.as_table_mut(), "plugins")?;
            plugins.set_implicit(true);
            let entry = ensure_table(plugins, key)?;
            entry["enabled"] = value(*enabled);
            Ok(doc.to_string())
        }
        EditKind::TomlSkillEnabled { skill_md, name, enabled } => {
            let mut doc = parse_toml(current)?;
            let skills = ensure_table(doc.as_table_mut(), "skills")?;
            skills.set_implicit(true);
            let has_config = skills.contains_key("config");
            if !has_config {
                skills.insert("config", Item::ArrayOfTables(ArrayOfTables::new()));
            }
            let arr = skills
                .get_mut("config")
                .and_then(Item::as_array_of_tables_mut)
                .ok_or_else(|| anyhow::anyhow!("`skills.config` exists but is not an array of tables"))?;
            let mut matched_by_path = false;
            let mut disabled_by_name = false;
            for table in arr.iter_mut() {
                let path_match = table.get("path").and_then(Item::as_str) == Some(skill_md.as_str());
                let name_match = table.get("name").and_then(Item::as_str) == Some(name.as_str());
                if path_match {
                    table["enabled"] = value(*enabled);
                    matched_by_path = true;
                } else if name_match && table.get("enabled").and_then(Item::as_bool) == Some(false) {
                    disabled_by_name = true;
                }
            }
            // A new entry is needed when disabling without an existing path entry,
            // or when enabling but a name-based entry still disables the skill.
            if !matched_by_path && (!*enabled || disabled_by_name) {
                let mut t = Table::new();
                t["path"] = value(skill_md.as_str());
                t["enabled"] = value(*enabled);
                arr.push(t);
            }
            if arr.is_empty() {
                skills.remove("config");
            }
            Ok(doc.to_string())
        }
        EditKind::TomlRemoveSkillEntries { skill_md } => {
            let mut doc = parse_toml(current)?;
            if let Some(arr) =
                doc.get_mut("skills").and_then(Item::as_table_mut).and_then(|s| s.get_mut("config")).and_then(Item::as_array_of_tables_mut)
            {
                arr.retain(|t| t.get("path").and_then(Item::as_str) != Some(skill_md.as_str()));
                if arr.is_empty()
                    && let Some(skills) = doc.get_mut("skills").and_then(Item::as_table_mut)
                {
                    skills.remove("config");
                }
            }
            Ok(doc.to_string())
        }
    }
}

fn parse_toml(current: Option<&str>) -> anyhow::Result<DocumentMut> {
    current.unwrap_or("").parse::<DocumentMut>().context("the TOML file does not parse; refusing to modify it")
}

fn ensure_table<'a>(parent: &'a mut Table, key: &str) -> anyhow::Result<&'a mut Table> {
    if !parent.contains_key(key) {
        parent.insert(key, Item::Table(Table::new()));
    }
    parent.get_mut(key).and_then(Item::as_table_mut).ok_or_else(|| anyhow::anyhow!("`{key}` exists but is not a table"))
}

fn render_json(current: Option<&str>, path: &[String], new_value: Option<&Value>) -> anyhow::Result<String> {
    if path.is_empty() {
        bail!("empty JSON path");
    }
    let mut root: Value = match current {
        Some(text) if !text.trim().is_empty() => {
            serde_json::from_str(text).context("the JSON file does not parse; refusing to modify it")?
        }
        _ => Value::Object(Map::new()),
    };
    if !root.is_object() {
        bail!("the JSON file's top level is not an object");
    }
    match new_value {
        Some(v) => {
            let mut node = &mut root;
            for key in &path[..path.len() - 1] {
                let obj = node.as_object_mut().ok_or_else(|| anyhow::anyhow!("`{key}` parent is not an object"))?;
                node = obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                if !node.is_object() {
                    bail!("`{key}` exists but is not an object");
                }
            }
            node.as_object_mut().expect("checked").insert(path[path.len() - 1].clone(), v.clone());
        }
        None => remove_json_path(&mut root, path),
    }
    let mut out = serde_json::to_string_pretty(&root)?;
    out.push('\n');
    Ok(out)
}

fn remove_json_path(node: &mut Value, path: &[String]) {
    let Some(obj) = node.as_object_mut() else { return };
    if path.len() == 1 {
        obj.shift_remove(&path[0]);
        return;
    }
    if let Some(child) = obj.get_mut(&path[0]) {
        remove_json_path(child, &path[1..]);
        if child.as_object().is_some_and(Map::is_empty) {
            obj.shift_remove(&path[0]);
        }
    }
}

/// Produces a minimal line diff: common prefix/suffix trimmed.
pub fn diff_lines(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let mut start = 0;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let mut end_a = a.len();
    let mut end_b = b.len();
    while end_a > start && end_b > start && a[end_a - 1] == b[end_b - 1] {
        end_a -= 1;
        end_b -= 1;
    }
    (a[start..end_a].iter().map(|s| s.to_string()).collect(), b[start..end_b].iter().map(|s| s.to_string()).collect())
}

pub fn preview(edit: &ConfigEdit) -> anyhow::Result<EditPreview> {
    let current = read_optional(&edit.file)?;
    let next = render(edit, current.as_deref())?;
    let before = current.clone().unwrap_or_default();
    let (removed, added) = diff_lines(&before, &next);
    Ok(EditPreview {
        file: edit.file.clone(),
        description: edit.description.clone(),
        creates_file: current.is_none(),
        changed: before != next,
        removed_lines: removed,
        added_lines: added,
    })
}

pub fn read_optional(path: &Path) -> anyhow::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Strips `//` and `/* */` comments and trailing commas so JSONC parses as JSON.
/// Used for reading only; JSONC files with comments are never rewritten.
pub fn strip_jsonc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    // Remove trailing commas before } or ].
    let re = regex::Regex::new(r",(\s*[}\]])").expect("static regex");
    re.replace_all(&out, "$1").into_owned()
}

pub fn parse_jsonc(input: &str) -> anyhow::Result<Value> {
    serde_json::from_str(&strip_jsonc(input)).context("invalid JSON/JSONC")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(kind: EditKind) -> ConfigEdit {
        ConfigEdit { file: PathBuf::from("/tmp/x"), description: "test".into(), kind }
    }

    #[test]
    fn json_set_and_remove_preserves_other_keys() {
        let original = r#"{"model": "opus", "enabledPlugins": {"a@m": true}}"#;
        let e = edit(EditKind::JsonSet { path: vec!["enabledPlugins".into(), "b@m".into()], value: Some(Value::Bool(false)) });
        let out = render(&e, Some(original)).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["enabledPlugins"]["a@m"], true);
        assert_eq!(v["enabledPlugins"]["b@m"], false);
        // Key order is preserved: "model" stays first.
        assert!(out.find("model").unwrap() < out.find("enabledPlugins").unwrap());

        let rm = edit(EditKind::JsonSet { path: vec!["skillOverrides".into(), "x".into()], value: None });
        let with_override = r#"{"skillOverrides": {"x": "off"}, "keep": 1}"#;
        let out = render(&rm, Some(with_override)).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert!(v.get("skillOverrides").is_none(), "empty parent pruned");
        assert_eq!(v["keep"], 1);
    }

    #[test]
    fn json_refuses_invalid_files() {
        let e = edit(EditKind::JsonSet { path: vec!["a".into()], value: Some(Value::Bool(true)) });
        assert!(render(&e, Some("{ not json")).is_err());
        assert!(render(&e, Some("[1,2]")).is_err());
        assert!(render(&e, None).is_ok(), "missing file starts empty");
    }

    #[test]
    fn toml_plugin_enabled_preserves_comments() {
        let original = "# my config\nmodel = \"gpt\"\n\n[plugins.\"x@m\"]\nenabled = true # keep\n";
        let e = edit(EditKind::TomlPluginEnabled { key: "x@m".into(), enabled: false });
        let out = render(&e, Some(original)).unwrap();
        assert!(out.contains("# my config"));
        assert!(out.contains("enabled = false"));
        let e2 = edit(EditKind::TomlPluginEnabled { key: "new@mkt".into(), enabled: true });
        let out2 = render(&e2, Some(&out)).unwrap();
        assert!(out2.contains("[plugins.\"new@mkt\"]"));
        let doc: DocumentMut = out2.parse().unwrap();
        assert_eq!(doc["plugins"]["x@m"]["enabled"].as_bool(), Some(false));
        assert_eq!(doc["plugins"]["new@mkt"]["enabled"].as_bool(), Some(true));
    }

    #[test]
    fn toml_skill_toggle_round_trip() {
        let disable =
            edit(EditKind::TomlSkillEnabled { skill_md: "/h/.agents/skills/a/SKILL.md".into(), name: "a".into(), enabled: false });
        let out = render(&disable, Some("model = \"x\"\n")).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        let arr = doc["skills"]["config"].as_array_of_tables().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr.get(0).unwrap()["enabled"].as_bool(), Some(false));

        let enable = edit(EditKind::TomlSkillEnabled { skill_md: "/h/.agents/skills/a/SKILL.md".into(), name: "a".into(), enabled: true });
        let out2 = render(&enable, Some(&out)).unwrap();
        let doc2: DocumentMut = out2.parse().unwrap();
        assert_eq!(doc2["skills"]["config"].as_array_of_tables().unwrap().get(0).unwrap()["enabled"].as_bool(), Some(true));

        let remove = edit(EditKind::TomlRemoveSkillEntries { skill_md: "/h/.agents/skills/a/SKILL.md".into() });
        let out3 = render(&remove, Some(&out2)).unwrap();
        let doc3: DocumentMut = out3.parse().unwrap();
        let remaining = doc3.get("skills").and_then(|s| s.get("config")).and_then(Item::as_array_of_tables);
        assert!(remaining.is_none_or(|a| a.is_empty()));
    }

    #[test]
    fn enabling_overrides_name_based_disable() {
        let original = "[[skills.config]]\nname = \"a\"\nenabled = false\n";
        let enable = edit(EditKind::TomlSkillEnabled { skill_md: "/s/a/SKILL.md".into(), name: "a".into(), enabled: true });
        let out = render(&enable, Some(original)).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        let arr = doc["skills"]["config"].as_array_of_tables().unwrap();
        assert_eq!(arr.len(), 2, "a later path entry wins over the name entry");
        assert_eq!(arr.get(1).unwrap()["enabled"].as_bool(), Some(true));
    }

    #[test]
    fn jsonc_is_parsed() {
        let text = "{\n // comment\n \"a\": \"http://x\", /* block */ \"b\": [1,2,],\n}";
        let v = parse_jsonc(text).unwrap();
        assert_eq!(v["a"], "http://x");
        assert_eq!(v["b"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn diff_shows_changed_region() {
        let (rm, add) = diff_lines("a\nb\nc\n", "a\nB\nc\n");
        assert_eq!(rm, vec!["b"]);
        assert_eq!(add, vec!["B"]);
    }
}
