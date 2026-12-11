#!/usr/bin/env bash
# GinHub setup for Docker Compose (Linux and macOS).
#
# Writes two git-ignored files next to docker-compose.yml:
#   .env                         your UID/GID, home folder and authorized roots
#   docker-compose.override.yml  bind mounts for the folders that exist here
#
# Only the folders listed below (and the project roots you pass) are mounted.
# Each one is mounted at the same absolute path it has on the host, so paths
# recorded by the AI tools stay valid inside the container.
#
# Usage:
#   scripts/setup.sh [--project-root DIR]... [--extra-root DIR]... [--port N] [--lan]
#
#   --project-root DIR  Folder that contains your projects. GinHub can only
#                       register projects inside these roots. Repeatable.
#   --extra-root DIR    Another folder GinHub may write to. Repeatable.
#   --port N            Host port (default 8484).
#   --lan               Publish on every interface instead of 127.0.0.1 only.
#                       Also generates an access token. Read "Access from other
#                       devices" in README.md first.
#
# Re-run it whenever you add a tool or a project root. Roots and the publish
# address already in .env are kept unless you pass new ones; every other value
# in .env is left untouched.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
env_file="$root/.env"
override="$root/docker-compose.override.yml"

project_roots=()
extra_roots=()
port=8484
port_given=0
lan=0

die() {
  printf 'setup: %s\n' "$*" >&2
  exit 1
}

abs_dir() {
  local d="${1/#\~/$HOME}"
  [ -d "$d" ] || die "not a directory: $1"
  (cd "$d" && pwd)
}

while [ $# -gt 0 ]; do
  case "$1" in
    --project-root) [ $# -ge 2 ] || die "--project-root needs a folder"; project_roots+=("$(abs_dir "$2")"); shift 2 ;;
    --extra-root) [ $# -ge 2 ] || die "--extra-root needs a folder"; extra_roots+=("$(abs_dir "$2")"); shift 2 ;;
    --port) [ $# -ge 2 ] || die "--port needs a number"; port="$2"; port_given=1; shift 2 ;;
    --lan) lan=1; shift ;;
    -h | --help) sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "unknown option: $1 (see --help)" ;;
  esac
done

case "$port" in '' | *[!0-9]*) die "invalid port: $port" ;; esac

# Values already in .env are kept when no option replaces them.
env_value() {
  [ -f "$env_file" ] || return 0
  grep -E "^$1=" "$env_file" | tail -n 1 | cut -d= -f2-
}
split_existing() {
  local value="$1" item
  local IFS=":"
  for item in $value; do
    if [ -d "$item" ]; then
      printf '%s\n' "$item"
    else
      printf 'setup: warning: dropping %s (folder no longer exists)\n' "$item" >&2
    fi
  done
}
if [ ${#project_roots[@]} -eq 0 ]; then
  while IFS= read -r r; do [ -n "$r" ] && project_roots+=("$r"); done < <(split_existing "$(env_value GINHUB_PROJECT_ROOTS)")
fi
if [ ${#extra_roots[@]} -eq 0 ]; then
  while IFS= read -r r; do [ -n "$r" ] && extra_roots+=("$r"); done < <(split_existing "$(env_value GINHUB_EXTRA_ROOTS)")
fi
previous_publish="$(env_value GINHUB_PUBLISH)"

# Logical path (not symlink-resolved): it is the path the tools record.
home="$(cd "$HOME" && pwd)"
for r in ${project_roots[@]+"${project_roots[@]}"} ${extra_roots[@]+"${extra_roots[@]}"}; do
  [ "$r" = "/" ] && die "refusing to authorize the whole filesystem"
  [ "$r" = "$home" ] && die "refusing to authorize your whole home folder; pass the folder that holds your projects"
done

# Tool folders GinHub reads and may change (through its own safety checks).
rw_dirs=(.claude .codex .agents .config/opencode .gemini)
# Folders read only to detect tools and their versions.
ro_dirs=(.local/share/claude/versions .antigravity .opencode)
ro_files=(/usr/share/antigravity/resources/app/product.json)

mounts=()
found=()
for d in "${rw_dirs[@]}"; do
  if [ -d "$home/$d" ]; then
    mounts+=("$home/$d:$home/$d")
    found+=("~/$d")
  fi
done
for d in "${ro_dirs[@]}"; do
  [ -d "$home/$d" ] && mounts+=("$home/$d:$home/$d:ro")
done
for f in "${ro_files[@]}"; do
  [ -f "$f" ] && mounts+=("$f:$f:ro")
done
for r in ${project_roots[@]+"${project_roots[@]}"} ${extra_roots[@]+"${extra_roots[@]}"}; do
  mounts+=("$r:$r")
done

[ ${#found[@]} -gt 0 ] || printf 'setup: warning: no AI tool folder found under %s\n' "$home" >&2

# Container user: your own UID/GID, so files keep your ownership. Rootless
# Docker maps container root to your user, so root is the right choice there.
uid="$(id -u)"
gid="$(id -g)"
security_opts=()
if command -v docker >/dev/null 2>&1; then
  sec="$(docker info --format '{{.SecurityOptions}}' 2>/dev/null || true)"
  case "$sec" in *rootless*) uid=0; gid=0 ;; esac
  # With SELinux labeling on, bind mounts of home folders are denied unless
  # relabeled. Disabling labeling for this one container avoids relabeling
  # your files.
  case "$sec" in *selinux*) security_opts+=("label=disable") ;; esac
fi

publish="127.0.0.1:$port"
[ "$lan" = 1 ] && publish="0.0.0.0:$port"
# Keep a previous publish address unless --port or --lan asked for a new one.
[ -n "$previous_publish" ] && [ "$port_given" = 0 ] && [ "$lan" = 0 ] && publish="$previous_publish"

join() {
  local IFS=":"
  printf '%s' "$*"
}

# --- .env: replace the managed keys, keep everything else.
managed=(GINHUB_UID GINHUB_GID GINHUB_HOST_HOME GINHUB_PROJECT_ROOTS GINHUB_EXTRA_ROOTS GINHUB_PUBLISH)
tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
if [ -f "$env_file" ]; then
  pattern="^($(
    IFS="|"
    printf '%s' "${managed[*]}"
  ))="
  grep -Ev "$pattern" "$env_file" >"$tmp" || true
elif [ -f "$root/.env.example" ]; then
  grep -Ev "^(GINHUB_UID|GINHUB_GID|GINHUB_HOST_HOME|GINHUB_PROJECT_ROOTS|GINHUB_EXTRA_ROOTS|GINHUB_PUBLISH)=" "$root/.env.example" >"$tmp" || true
fi
{
  printf 'GINHUB_UID=%s\n' "$uid"
  printf 'GINHUB_GID=%s\n' "$gid"
  printf 'GINHUB_HOST_HOME=%s\n' "$home"
  printf 'GINHUB_PROJECT_ROOTS=%s\n' "$(join ${project_roots[@]+"${project_roots[@]}"})"
  printf 'GINHUB_EXTRA_ROOTS=%s\n' "$(join ${extra_roots[@]+"${extra_roots[@]}"})"
  printf 'GINHUB_PUBLISH=%s\n' "$publish"
} >>"$tmp"
if [ "$lan" = 1 ] && ! grep -Eq '^GINHUB_ACCESS_TOKEN=.+' "$tmp"; then
  grep -Ev '^GINHUB_ACCESS_TOKEN=' "$tmp" >"$tmp.2" || true
  mv "$tmp.2" "$tmp"
  printf 'GINHUB_ACCESS_TOKEN=%s\n' "$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')" >>"$tmp"
  printf 'setup: generated GINHUB_ACCESS_TOKEN in .env (you will be asked for it in the browser)\n'
fi
mv "$tmp" "$env_file"
chmod 600 "$env_file"
trap - EXIT

# --- docker-compose.override.yml
{
  printf '# Generated by scripts/setup.sh on %s. Re-run the script instead of\n' "$(date -u +%Y-%m-%dT%H:%MZ)"
  printf '# editing by hand, or edit and keep your changes (the script overwrites it).\n'
  printf 'services:\n  ginhub:\n'
  if [ ${#security_opts[@]} -gt 0 ]; then
    printf '    security_opt:\n'
    for s in "${security_opts[@]}"; do printf '      - %s\n' "$s"; done
  fi
  if [ ${#mounts[@]} -gt 0 ]; then printf '    volumes:\n'; fi
  for m in ${mounts[@]+"${mounts[@]}"}; do printf '      - "%s"\n' "$m"; done
} >"$override"

mkdir -p "$root/data"

printf 'setup: wrote %s and %s\n' "${env_file#"$root"/}" "${override#"$root"/}"
printf 'setup: tool folders: %s\n' "${found[*]+${found[*]}}"
printf 'setup: project roots: %s\n' "${project_roots[*]:-none (add with --project-root)}"
printf 'setup: next: docker compose up -d --build, then open http://localhost:%s\n' "${publish##*:}"
