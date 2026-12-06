#!/usr/bin/env bash
# CI / local guardrail check: fail if any banned Win32 API (SRS §7.3 NF-S01 / NF-S02)
# appears anywhere in source, UI, or build manifests.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BANNED_SYMBOLS=(
  "SetWindowsHookEx"
  "WH_KEYBOARD_LL"
  "WH_MOUSE_LL"
  "GetAsyncKeyState"
  "GetKeyboardState"
  "GetKeyState"
  "RegisterRawInputDevices"
  "XInputGetKeystroke"
  "GetLastInputInfo"
  "XInputGetState"
  "ReadProcessMemory"
  "WriteProcessMemory"
  "CreateRemoteThread"
  "PROCESS_ALL_ACCESS"
  "PROCESS_VM_READ"
)

TARGETS=()
for dir in crates ui migrations Cargo.toml; do
  if [[ -e "$dir" ]]; then
    TARGETS+=("$dir")
  fi
done

if [[ ${#TARGETS[@]} -eq 0 ]]; then
  echo "No workspace targets to scan."
  exit 0
fi

PATTERN="$(IFS='|'; echo "${BANNED_SYMBOLS[*]}")"

if grep -rnE "\b(${PATTERN})\b" "${TARGETS[@]}"; then
  echo "ERROR: Banned Win32 API symbol detected (SRS §7.3 NF-S01 / NF-S02)." >&2
  exit 1
fi

echo "OK: Zero banned Win32 API symbols found."
