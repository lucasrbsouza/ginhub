#!/usr/bin/env bash
# Installs the GinHub host agent as a user service (Linux: systemd --user,
# macOS: launchd).
#
# GinHub runs in Docker and cannot start programs on your computer. The host
# agent is the small piece that does: it runs the official update commands
# of your AI tools (claude update, codex update, opencode upgrade,
# claude plugin update ...) when you confirm an update in GinHub, and keeps
# the tool versions GinHub shows up to date. It runs as your user (never as
# root), accepts only that fixed list of commands, and talks to GinHub
# through files in GinHub's data folder; it opens no network port.
#
# Usage:
#   scripts/install-host-agent.sh [--binary FILE] [--data-dir DIR]
#   scripts/install-host-agent.sh --uninstall
#
#   --binary FILE   GinHub binary to use. Default: backend/target/release/ginhub
#                   if you built it, otherwise (Linux) the one inside the
#                   ginhub:local Docker image.
#   --data-dir DIR  GinHub data folder. Default: GINHUB_DATA_PATH from .env,
#                   or ./data.
#   --uninstall     Stop the agent and remove the service and its binary.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
install_dir="$HOME/.local/share/ginhub"
target="$install_dir/ginhub"
unit_name="ginhub-host-agent"
unit_file="$HOME/.config/systemd/user/$unit_name.service"
plist_label="ginhub.host-agent"
plist_file="$HOME/Library/LaunchAgents/$plist_label.plist"

binary=""
data_dir=""
uninstall=0

die() {
  printf 'install-host-agent: %s\n' "$*" >&2
  exit 1
}
say() { printf '%s\n' "$*"; }

while [ $# -gt 0 ]; do
  case "$1" in
    --binary) binary="${2:?--binary needs a file}"; shift 2 ;;
    --data-dir) data_dir="${2:?--data-dir needs a folder}"; shift 2 ;;
    --uninstall) uninstall=1; shift ;;
    -h | --help) sed -n '2,23p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "unknown option $1 (see --help)" ;;
  esac
done

[ "$(id -u)" -ne 0 ] || die "run this as your own user, not as root: the agent must run as the user who owns the AI tools"

os="$(uname -s)"

if [ "$uninstall" -eq 1 ]; then
  case "$os" in
    Linux)
      if command -v systemctl >/dev/null 2>&1; then
        systemctl --user disable --now "$unit_name" 2>/dev/null || true
        rm -f "$unit_file"
        systemctl --user daemon-reload 2>/dev/null || true
      fi
      ;;
    Darwin)
      launchctl bootout "gui/$(id -u)/$plist_label" 2>/dev/null || true
      rm -f "$plist_file"
      ;;
  esac
  rm -f "$target"
  say "The host agent was removed. GinHub shows official commands for you to run again."
  exit 0
fi

# ---------- Data folder ----------
if [ -z "$data_dir" ]; then
  if [ -f "$root/.env" ]; then
    data_dir="$(sed -n 's/^GINHUB_DATA_PATH=//p' "$root/.env" | tail -n 1)"
  fi
  data_dir="${data_dir:-./data}"
fi
case "$data_dir" in
  /*) ;;
  *) data_dir="$root/${data_dir#./}" ;;
esac
[ -d "$data_dir" ] || die "$data_dir does not exist. Start GinHub once (docker compose up -d), then run this again."
data_dir="$(cd "$data_dir" && pwd)"
[ -f "$data_dir/ginhub.db" ] || die "$data_dir has no ginhub.db. Start GinHub once (docker compose up -d), then run this again."

# ---------- Binary ----------
mkdir -p "$install_dir"
tmp="$install_dir/.ginhub.new"
if [ -n "$binary" ]; then
  [ -x "$binary" ] || die "$binary is not an executable file"
  cp "$binary" "$tmp"
elif [ -x "$root/backend/target/release/ginhub" ]; then
  cp "$root/backend/target/release/ginhub" "$tmp"
elif [ "$os" = Linux ] && command -v docker >/dev/null 2>&1 && docker image inspect ginhub:local >/dev/null 2>&1; then
  cid="$(docker create ginhub:local)"
  trap 'docker rm -f "$cid" >/dev/null 2>&1 || true' EXIT
  docker cp "$cid:/usr/local/bin/ginhub" "$tmp" >/dev/null
  docker rm -f "$cid" >/dev/null
  trap - EXIT
else
  die "no GinHub binary found. Build one with: (cd backend && cargo build --release), or pass --binary FILE"
fi
chmod 755 "$tmp"
"$tmp" host-agent --help >/dev/null 2>&1 || {
  rm -f "$tmp"
  die "the GinHub binary cannot run on this computer (on macOS build it with cargo; the Docker image has a Linux binary)"
}
mv -f "$tmp" "$target"

# The agent looks for the tools in this PATH, plus the usual install folders.
agent_path="$PATH"
# systemd expands % specifiers; launchd plists are XML.
sd() { printf '%s' "${1//%/%%}"; }
xml() {
  local v="${1//&/&amp;}"
  v="${v//</&lt;}"
  printf '%s' "${v//>/&gt;}"
}

case "$os" in
  Linux)
    if ! command -v systemctl >/dev/null 2>&1 || ! systemctl --user show-environment >/dev/null 2>&1; then
      say "systemd user services are not available here (for example WSL without systemd)."
      say "Start the agent yourself and keep it running while you use GinHub:"
      say ""
      say "  \"$target\" host-agent --data-dir \"$data_dir\""
      exit 0
    fi
    mkdir -p "$(dirname "$unit_file")"
    cat >"$unit_file" <<EOF
[Unit]
Description=GinHub host agent (runs official AI tool commands confirmed in GinHub)

[Service]
ExecStart="$(sd "$target")" host-agent --data-dir "$(sd "$data_dir")"
Environment="PATH=$(sd "$agent_path")"
Environment=GINHUB_LOG=info
Restart=on-failure
RestartSec=5
NoNewPrivileges=true

[Install]
WantedBy=default.target
EOF
    systemctl --user daemon-reload
    systemctl --user enable "$unit_name" >/dev/null 2>&1
    systemctl --user restart "$unit_name"
    sleep 2
    if systemctl --user is-active --quiet "$unit_name"; then
      say "The host agent is running (systemd user service $unit_name)."
      say "Logs: journalctl --user -u $unit_name"
    else
      die "the service did not start; see: journalctl --user -u $unit_name"
    fi
    ;;
  Darwin)
    mkdir -p "$(dirname "$plist_file")" "$HOME/Library/Logs"
    cat >"$plist_file" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$plist_label</string>
  <key>ProgramArguments</key>
  <array>
    <string>$(xml "$target")</string>
    <string>host-agent</string>
    <string>--data-dir</string>
    <string>$(xml "$data_dir")</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key><string>$(xml "$agent_path")</string>
    <key>GINHUB_LOG</key><string>info</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>$(xml "$HOME")/Library/Logs/ginhub-host-agent.log</string>
</dict>
</plist>
EOF
    launchctl bootout "gui/$(id -u)/$plist_label" 2>/dev/null || true
    launchctl bootstrap "gui/$(id -u)" "$plist_file"
    say "The host agent is running (launchd agent $plist_label)."
    say "Logs: ~/Library/Logs/ginhub-host-agent.log"
    ;;
  *)
    say "Start the agent yourself and keep it running while you use GinHub:"
    say ""
    say "  \"$target\" host-agent --data-dir \"$data_dir\""
    ;;
esac
say "Open GinHub → Settings → Official commands to check the connection."
