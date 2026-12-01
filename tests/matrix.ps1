param(
    [string]$Output = "target/matrix",
    [switch]$ReuseBinary
)
$ErrorActionPreference = "Stop"
$project = Split-Path -Parent $PSScriptRoot
$outputPath = Join-Path $project $Output
$binary = Join-Path $outputPath "systemcare"
if (-not $ReuseBinary) {
    docker build --target binary --output "type=local,dest=$outputPath" $project
    if ($LASTEXITCODE -ne 0) { throw "SystemCare build failed." }
}
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw "SystemCare binary is missing at $binary."
}
$images = @(
    "debian:bookworm-slim", "ubuntu:24.04", "fedora:43",
    "opensuse/leap:15.6", "archlinux:base", "alpine:3.23"
)
$fixture = Join-Path $PSScriptRoot "matrix-smoke.sh"
$failures = @()
foreach ($image in $images) {
    Write-Host "Testing $image"
    $arguments = @(
        "run", "--rm", "--network", "none", "--user", "65534:65534",
        "--mount", "type=bind,source=$binary,target=/systemcare,readonly",
        "--mount", "type=bind,source=$fixture,target=/matrix-smoke.sh,readonly",
        "--entrypoint", "/bin/sh", $image, "/matrix-smoke.sh"
    )
    docker @arguments
    if ($LASTEXITCODE -ne 0) { $failures += $image }
}
if ($failures.Count -gt 0) {
    throw "Smoke checks failed on $($failures -join ', ')."
}
