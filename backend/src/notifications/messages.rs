//! Localized texts for system (Web Push) notifications.
//!
//! The in-app center renders notifications in the browser from the same
//! `event_type` + `params` using the frontend translation files; these
//! server-side templates exist only because push messages must be rendered
//! before the browser receives them.

use serde_json::Value;

fn tool_name(id: &str) -> &str {
    match id {
        "claude_code" => "Claude Code",
        "codex" => "OpenAI Codex",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        other => other,
    }
}

fn param(params: &Value, key: &str) -> String {
    match params.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn fill(template: &str, params: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => {
                let key = &rest[start + 1..start + end];
                let value = if key == "tool" { tool_name(&param(params, "tool")).to_string() } else { param(params, key) };
                out.push_str(&value);
                rest = &rest[start + end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Returns (title, body) for a push notification.
pub fn render(event_type: &str, params: &Value, lang: &str) -> (String, String) {
    let pt = !lang.starts_with("en");
    let installed_known = params.get("installed").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    let (title, body) = match (event_type, pt) {
        ("integration_update_available", true) if !installed_known => {
            ("{name} — Nova versão encontrada", "{tool}: versão {available} disponível")
        }
        ("integration_update_available", false) if !installed_known => {
            ("{name} — New version found", "{tool}: version {available} is available")
        }
        ("tool_update_available", true) => ("{tool} — Nova atualização disponível", "Versão {latest} disponível (instalada: {installed})."),
        ("tool_update_available", false) => ("{tool} — New update available", "Version {latest} is available (installed: {installed})."),
        ("integration_update_available", true) => ("{name} — Nova versão encontrada", "{tool}: {installed} → {available}"),
        ("integration_update_available", false) => ("{name} — New version found", "{tool}: {installed} → {available}"),
        ("integration_update_pinned", true) => ("{name} — Versão mais nova existe", "Fixado em {pinned}; {newest} está disponível."),
        ("integration_update_pinned", false) => ("{name} — Newer version exists", "Pinned to {pinned}; {newest} is available."),
        ("operation_failed", true) => ("Operação — Falha que precisa de atenção", "{operation} de {name} ({tool}) falhou: {error}"),
        ("operation_failed", false) => ("Operation — A failure needs attention", "{operation} of {name} ({tool}) failed: {error}"),
        ("update_failed", true) => ("Atualização — Uma operação falhou e precisa de atenção", "{name} ({tool}): {error}"),
        ("update_failed", false) => ("Update — An operation failed and needs attention", "{name} ({tool}): {error}"),
        ("operation_interrupted", true) => ("Operação interrompida", "{operation} de {name} foi interrompida por reinicialização."),
        ("operation_interrupted", false) => ("Operation interrupted", "{operation} of {name} was interrupted by a restart."),
        ("incompatibility_detected", true) => ("{tool} — Incompatibilidade identificada", "{name}: {reason}"),
        ("incompatibility_detected", false) => ("{tool} — Incompatibility found", "{name}: {reason}"),
        ("vulnerability_found", true) => ("Segurança — Alerta para {name}", "{advisory} ({severity}): {summary}"),
        ("vulnerability_found", false) => ("Security — Advisory for {name}", "{advisory} ({severity}): {summary}"),
        ("file_conflict", true) => ("{name} — Conflito de arquivos", "{count} arquivo(s) modificados localmente e na origem."),
        ("file_conflict", false) => ("{name} — File conflict", "{count} file(s) changed locally and upstream."),
        ("local_modification", true) => {
            ("{name} — Arquivos modificados localmente", "{tool}: a instalação difere da versão instalada pelo GinHub.")
        }
        ("local_modification", false) => {
            ("{name} — Files modified locally", "{tool}: the installation differs from what GinHub installed.")
        }
        ("installation_problem", true) => ("{name} — Instalação com problema", "{tool}: {detail}"),
        ("installation_problem", false) => ("{name} — Installation problem", "{tool}: {detail}"),
        ("installation_found", true) => ("{name} — Nova instalação encontrada", "{tool} ({scope})"),
        ("installation_found", false) => ("{name} — New installation found", "{tool} ({scope})"),
        ("installation_disappeared", true) => ("{name} — Instalação removida fora do GinHub", "{tool}: {path}"),
        ("installation_disappeared", false) => ("{name} — Installation removed outside GinHub", "{tool}: {path}"),
        ("installations_disappeared", true) => ("Inventário — Instalações removidas", "{count} instalações deixaram de existir no disco."),
        ("installations_disappeared", false) => ("Inventory — Installations removed", "{count} installations no longer exist on disk."),
        ("installation_problems", true) => ("Inventário — Instalações com problemas", "{count} instalações apresentam problemas."),
        ("installation_problems", false) => ("Inventory — Installation problems", "{count} installations have problems."),
        ("installations_found", true) => ("Inventário — Novas instalações", "{count} novas instalações encontradas."),
        ("installations_found", false) => ("Inventory — New installations", "{count} new installations found."),
        ("repo_archived", true) => ("{name} — Repositório arquivado", "{repo} foi arquivado pelo mantenedor."),
        ("repo_archived", false) => ("{name} — Repository archived", "{repo} was archived by its maintainer."),
        ("repo_unavailable", true) => ("{name} — Repositório indisponível", "{repo} foi removido ou ficou privado."),
        ("repo_unavailable", false) => ("{name} — Repository unavailable", "{repo} was removed or made private."),
        ("license_changed", true) => ("{name} — Licença alterada", "{old} → {new}"),
        ("license_changed", false) => ("{name} — License changed", "{old} → {new}"),
        ("monitored_dir_missing", true) => ("Projeto — Diretório monitorado ausente", "{path}"),
        ("monitored_dir_missing", false) => ("Project — Monitored directory missing", "{path}"),
        ("config_invalid", true) => ("{tool} — Configuração inválida", "{file}: {error}"),
        ("config_invalid", false) => ("{tool} — Invalid configuration", "{file}: {error}"),
        ("check_failed", true) => ("Verificação falhou", "{check}: {error}"),
        ("check_failed", false) => ("Check failed", "{check}: {error}"),
        ("global_local_conflict", true) => ("{name} — Versões global e local diferentes", "{tool} · {project}"),
        ("global_local_conflict", false) => ("{name} — Global and local versions differ", "{tool} · {project}"),
        ("test", true) => ("GinHub — Notificação de teste", "Se você está lendo isto, o Web Push funciona neste navegador."),
        ("test", false) => ("GinHub — Test notification", "If you can read this, Web Push works in this browser."),
        (_, true) => ("GinHub", "Novo evento: {event}"),
        (_, false) => ("GinHub", "New event: {event}"),
    };
    let mut p = params.clone();
    if let Some(obj) = p.as_object_mut() {
        obj.entry("event").or_insert_with(|| Value::String(event_type.to_string()));
    }
    (fill(title, &p), crate::sources::registry::truncate(&fill(body, &p), 300))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_in_both_languages() {
        let p = json!({"tool": "claude_code", "installed": "1.0.0", "latest": "1.2.0"});
        let (t, b) = render("tool_update_available", &p, "pt-BR");
        assert_eq!(t, "Claude Code — Nova atualização disponível");
        assert!(b.contains("1.2.0"));
        let (t, _) = render("tool_update_available", &p, "en-US");
        assert_eq!(t, "Claude Code — New update available");
        let (_, b) = render(
            "integration_update_available",
            &json!({"tool": "codex", "name": "x", "installed": null, "available": "abc1234"}),
            "pt-BR",
        );
        assert_eq!(b, "OpenAI Codex: versão abc1234 disponível");
        let (t, b) = render("unknown_kind", &json!({}), "en-US");
        assert_eq!(t, "GinHub");
        assert!(b.contains("unknown_kind"));
    }
}
