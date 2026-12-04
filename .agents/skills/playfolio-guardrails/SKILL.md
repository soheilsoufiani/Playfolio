---
name: playfolio-guardrails
description: Mandatory architectural, security, Win32, and Slint constraints from the Playfolio v1.0 SRS. Load before writing or reviewing any Playfolio code.
---
# Playfolio v1.0 Hard Guardrails

## 1. Banned Win32 APIs (Fail Build if Present)
Never import, reference, or call any of these APIs anywhere in the workspace:
- `SetWindowsHookEx` (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`, or any `WH_*`)
- `GetAsyncKeyState`, `GetKeyboardState`, `GetKeyState`
- `RegisterRawInputDevices` (keyboard), `XInputGetKeystroke`, `GetLastInputInfo`, `XInputGetState`
- `ReadProcessMemory`, `WriteProcessMemory`, `CreateRemoteThread`
- `PROCESS_ALL_ACCESS`, `PROCESS_VM_READ`

## 2. Allowed Win32 APIs Only
- Process polling (1s cadence): `CreateToolhelp32Snapshot`, `EnumProcesses`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`, `QueryFullProcessImageNameW`, `GetProcessTimes`, `GetTickCount64`.
- Auto-tray foreground hook only: `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`, `GetForegroundWindow`, `GetAncestor(hwnd, GA_ROOT)`, `IsIconic`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `WTSRegisterSessionNotification`.

## 3. Slint UI & Tray Lifecycle
- Use Slint (`>= 1.17`) with FemtoVG renderer by default and software renderer fallback. Never use Tauri, WebView2, Dioxus, or Electron.
- **Destroy on close-to-tray:** Closing the window MUST drop/destroy the Slint window instance to free GPU/GL memory (< 15 MB RAM in tray). Never merely hide it.
- **Never steal focus:** Create windows hidden (`SWP_NOACTIVATE`) and never call `set_focus()` on automatic show.
- **No infinite animations:** Repaint on state change only; stop all `animate` blocks when idle.

## 4. Frozen Product Scope
- Display **one** playtime metric only: "Steam-like Time" (process tree runtime in seconds, AFK counts).
- Settings page has **exactly 6 coarse toggles** plus Dark/Light theme selector and Create/Restore Backup buttons.
- Static site export must be deterministic pure HTML + single `style.css` (zero JS frameworks, zero backend, plain `https://t.me<username>` link).
- Backups use standard `age` passphrase encryption (`scrypt` KDF).
