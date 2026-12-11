# GinHub host probe (Windows / PowerShell).
#
# The GinHub container cannot execute programs installed on the host. This
# script runs the AI tools' `--version` commands on the host and writes
# data\host-probe.json, which the container reads. Only the first line of
# each `--version` output and the binary path are recorded.
#
# Usage: powershell -ExecutionPolicy Bypass -File scripts\host-probe.ps1 [output-file]
param([string]$Out = (Join-Path $PSScriptRoot "..\data\host-probe.json"))

$ErrorActionPreference = "Stop"
$tools = [ordered]@{ claude = "claude"; codex = "codex"; opencode = "opencode"; agy = "agy" }
$result = [ordered]@{ generated_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ"); tools = [ordered]@{} }

foreach ($key in $tools.Keys) {
    $cmd = Get-Command $tools[$key] -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $cmd) { continue }
    try {
        $raw = & $cmd.Source --version 2>$null | Select-Object -First 1
    } catch { continue }
    if (-not $raw) { continue }
    $result.tools[$key] = [ordered]@{ raw = "$raw".Trim(); path = $cmd.Source }
    Write-Host ("{0,-12} {1}" -f $key, $raw)
}

# Antigravity IDE: read ideVersion from product.json (its --version prints the VS Code base version).
$products = @(
    (Join-Path $env:LOCALAPPDATA "Programs\Antigravity\resources\app\product.json"),
    (Join-Path $env:ProgramFiles "Antigravity\resources\app\product.json")
)
foreach ($p in $products) {
    if (Test-Path $p) {
        $ide = (Get-Content -Raw $p | ConvertFrom-Json).ideVersion
        if ($ide) {
            $result.tools["antigravity"] = [ordered]@{ raw = "ideVersion $ide"; path = $p }
            Write-Host ("{0,-12} ideVersion {1}" -f "antigravity", $ide)
            break
        }
    }
}

New-Item -ItemType Directory -Force -Path (Split-Path $Out) | Out-Null
$result | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 -Path $Out
Write-Host "Wrote $Out"
