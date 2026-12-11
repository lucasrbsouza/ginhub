#!/usr/bin/env bash
# GinHub host probe.
#
# The GinHub container cannot execute programs installed on the host, so it
# cannot run `claude --version` & co. This script runs those version commands
# on the host and writes the output to data/host-probe.json, which the
# container reads (read-only). It only records the first line printed by
# `--version` and the binary path; nothing else is collected.
#
# Usage: scripts/host-probe.sh [output-file]
# Re-run it after updating a tool (or schedule it, e.g. with cron/systemd).
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="${1:-$script_dir/../data/host-probe.json}"
mkdir -p "$(dirname "$out")"

# Tools to probe: <key> <command>
tools=(
  "claude claude"
  "codex codex"
  "opencode opencode"
  "agy agy"
)

json_escape() {
  local s="$1"
  s="${s//\\/\\\\}"
  s="${s//\"/\\\"}"
  s="${s//$'\t'/ }"
  s="${s//$'\r'/}"
  s="${s//$'\n'/ }"
  printf '%s' "$s"
}

run_with_timeout() {
  if command -v timeout >/dev/null 2>&1; then
    timeout 15 "$@"
  else
    "$@"
  fi
}

# Extra locations that are often missing from PATH in non-login shells.
export PATH="$PATH:$HOME/.local/bin:$HOME/.opencode/bin:$HOME/.npm-global/bin:/usr/local/bin:/opt/homebrew/bin"

entries=()
for pair in "${tools[@]}"; do
  key="${pair%% *}"
  cmd="${pair#* }"
  bin="$(command -v "$cmd" 2>/dev/null || true)"
  [ -n "$bin" ] || continue
  raw="$(run_with_timeout "$bin" --version </dev/null 2>/dev/null | head -n 1 || true)"
  [ -n "$raw" ] || continue
  entries+=("    \"$(json_escape "$key")\": {\"raw\": \"$(json_escape "$raw")\", \"path\": \"$(json_escape "$bin")\"}")
  printf '%-12s %s\n' "$key" "$raw"
done

# Antigravity IDE: `antigravity --version` prints the version of its VS Code
# base, not of Antigravity itself; read `ideVersion` from product.json.
for product in \
  /usr/share/antigravity/resources/app/product.json \
  /opt/antigravity/resources/app/product.json \
  "/Applications/Antigravity.app/Contents/Resources/app/product.json" \
  "$HOME/Applications/Antigravity.app/Contents/Resources/app/product.json"; do
  [ -f "$product" ] || continue
  ide="$(grep -o '"ideVersion"[[:space:]]*:[[:space:]]*"[^"]*"' "$product" | head -n 1 | sed 's/.*"\([^"]*\)"$/\1/' || true)"
  if [ -n "$ide" ]; then
    entries+=("    \"antigravity\": {\"raw\": \"ideVersion $(json_escape "$ide")\", \"path\": \"$(json_escape "$product")\"}")
    printf '%-12s %s\n' "antigravity" "ideVersion $ide"
    break
  fi
done

tmp="$(mktemp "${out}.XXXXXX")"
{
  printf '{\n  "generated_at": "%s",\n  "tools": {\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  for i in "${!entries[@]}"; do
    if [ "$i" -gt 0 ]; then printf ',\n'; fi
    printf '%s' "${entries[$i]}"
  done
  printf '\n  }\n}\n'
} >"$tmp"
mv "$tmp" "$out"
echo "Wrote $out"
