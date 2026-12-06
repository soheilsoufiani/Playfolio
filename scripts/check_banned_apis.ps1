# CI / local guardrail check (PowerShell): fail if any banned Win32 API (SRS §7.3 NF-S01 / NF-S02)
# appears anywhere in source, UI, or build manifests.
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $RootDir

$BannedSymbols = @(
    "SetWindowsHookEx",
    "WH_KEYBOARD_LL",
    "WH_MOUSE_LL",
    "GetAsyncKeyState",
    "GetKeyboardState",
    "GetKeyState",
    "RegisterRawInputDevices",
    "XInputGetKeystroke",
    "GetLastInputInfo",
    "XInputGetState",
    "ReadProcessMemory",
    "WriteProcessMemory",
    "CreateRemoteThread",
    "PROCESS_ALL_ACCESS",
    "PROCESS_VM_READ"
)

$Pattern = "\b(" + ($BannedSymbols -join "|") + ")\b"
$Targets = @("crates", "ui", "migrations", "Cargo.toml") | Where-Object { Test-Path $_ }

$Matches = Get-ChildItem -Path $Targets -Recurse -File | Select-String -Pattern $Pattern
if ($Matches) {
    $Matches | ForEach-Object { Write-Error "$($_.Path):$($_.LineNumber): $($_.Line.Trim())" }
    Write-Error "ERROR: Banned Win32 API symbol detected (SRS §7.3 NF-S01 / NF-S02)."
    exit 1
}

Write-Output "OK: Zero banned Win32 API symbols found."
