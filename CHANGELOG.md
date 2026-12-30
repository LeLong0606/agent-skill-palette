# Changelog

All notable changes to **Agent Skill Palette** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1] - 2026-12-30

> **Note:** `v0.3.1` is the first public release tag since `v0.2.0` and rolls up all `0.3.0` + `0.3.1` improvements below.

### Changed & Improved
- **Instant Pre-Warmed `Alt+M` Launch (`< 16–30 ms` target @ 165Hz):** Reuses a single persistent pre-warmed hidden popup window (`SW_HIDE` + `DWMWA_TRANSITIONS_FORCEDISABLED` + mixed-DPI 2-step `AdjustWindowRectExForDpi` positioning), eliminating per-launch `HWND`/D3D11 recreation and `EmptySentinel`.
- **Zero-I/O Hot Path & Live Win32 Watcher:** Fixed unconditional `SkillIndex::update_config` dirtying, split `GlobalIndex` from async `ProjectOverlay`, cached `config.json`/`vi-map.json`/`state.json` by `(mtime, len)` using `MoveFileExW` atomic writes, and added a zero-dep `ReadDirectoryChangesW` background watcher.
- **165Hz Render Cache & Telemetry:** Memoized filtered skill lists and category tabs per frame, added zero-alloc ASCII `fuzzy_score`, fixed sync `SetForegroundWindow` + DWM corner attribution, changed `auto_peek_line` default to `false` (eliminating terminal `SIGINT` risk), and added opt-in `PALETTE_PERF_LOG=1` / `--perf-log` telemetry (`t1_win32_send_us` + `t2_ui_recv_us`).

### Fixed & Hardened
- **Entity Lifecycle & Focus Dismissal:** Fixed re-entrant `Entity<PaletteView>` double-lease panic on `Esc` and skill/flag confirmation by deferring Win32 hide/restore/paste onto the foreground executor; added automatic focus-loss (`WA_INACTIVE`) dismissal (`Ctrl+,` & empty-state button also close cleanly) and safe `show: false` startup pre-warming.
- **Clipboard & Target Foreground Safety:** Hardened Win32 clipboard handling with an RAII guard, `GlobalSize`-bounded UTF-16 reads, rich-format preservation (`EnumClipboardFormats`), and `IsWindow` + `GetForegroundWindow` verification before `SendInput` paste.
- **Watcher, Config & Shell Hardening:** Hardened `ReadDirectoryChangesW` watcher (`align(4)` buffer, safe overflow re-arming, `global_gen` stale-scan guard, `F5` watcher reconciliation), `CachedConfig` corrupt-JSON resilience, drive-relative path guards, and `%SystemRoot%\explorer.exe` reveal path.
- **Agent-Agnostic Defaults:** Moved optional skill-specific localization examples out of core source into external `<config_dir>/vi-map.json` overrides.

## [0.3.0] - 2026-12-30

### Added
- **Open Agent Skills 2026 Parser & Project Discovery:** Supports multiline YAML scalars (`>`/`|`), `allowed-tools` lists, `user-invocable` filtering (`show_non_invocable`), source attribution badges (`agent_label`, `also_in`, shortened `source_path`), and safe window-title + `workspace_roots` project-local discovery.
- **Fuzzy Subsequence Search, Frecency & Pin (`Ctrl+P`):** Pure-Rust word-boundary fuzzy scorer, local `state.json` frecency tracking (non-blocking), `Ctrl+P` favorites, `@agent` filtering, and `aliases` in `config.json`.
- **Inline Enum Picker & Action Panel (`Ctrl+K`):** Cycle `--mode a|b` values inline (`Left`/`Right` or `Ctrl+Left/Right`), progressive-disclosure Action Panel (`Ctrl+K`), `Ctrl+Shift+C` (copy without paste), and `Ctrl+O` (open `SKILL.md`).
- **Multi-Monitor, Hot-Reload & Full VI/EN UI:** DPI-aware monitor centering for the target window, `RegisterHotKey` conflict warning on System Tray, `peek_exclude_processes`, unified `F5`/Tray hot-reload (`WM_APP + 2`), second-instance wakeup (`WM_APP + 3`), Tray `OpenManualPicker` clipboard fallback, and 100% `VI`/`EN` UI chrome strings.

## [0.2.0] - 2026-12-29

### Added
- **Dual-Pane Raycast Pro Layout (920×580):** 400px left skill/flag list paired with a 520px Live Preview pane showing full unwrapped descriptions, command preview, and supported `--mode` / `--flag` chips.
- **Dual Themes (`Ctrl+T`):** Instant toggle between **Linear Obsidian Dark** and **Argus Porcelain Light**, persisted to `config.json`.
- **Native Windows 11 DWM Rounded Corners:** Applied `DWMWA_WINDOW_CORNER_PREFERENCE` (`DWMWCP_ROUND`) with matching 8px root radius to eliminate dark swapchain corner artifacts.
- **Codex (`$`) & Slash (`/`) Prefix Support (`Ctrl+/`):** Switch and persist invocation prefix across sessions, with safe Enter key-up absorption before paste.
- **Instant Auto-Focus & 100% Keyboard-First Navigation:** `AttachThreadInput` + deferred window activation ensures immediate typing on `Alt+M`, plus `Tab`/`Shift+Tab`, `Ctrl+Enter`, `Ctrl+L`, `Ctrl+,`, `Ctrl+Home/End`, and 2-step `Esc`.

## [0.1.0] - 2026-12-28

### Added
- Initial release of **Agent Skill Palette** (`agent-skill-palette.exe`) — portable single-file Windows command palette built with Rust and `gpui-kit`.
- Universal read-only `SKILL.md` discovery across installed AI coding agent directories (`%USERPROFILE%` + `extra_skill_dirs`), supporting any skill naming scheme (`skill_prefixes: []`) and supporting `Orca.exe`, `WindowsTerminal.exe`, `Code.exe`, and `Cursor.exe` out of the box.
- Fluent Design 2 dark-slate UI with transparent borderless popup window, independent 3px active pill, aligned columns, single-row category bar, Argus-style footer status bar, distinct Lucide category icons, and virtualized `uniform_list` unlocked for 165Hz+ displays.
- Custom vector/ICO brand icon (`assets/app-icon.svg`, multi-size `assets/app-icon.ico`) embedded into the Windows `.exe` and System Tray (`HKCU\...\Run` autostart toggle).
- Global hotkey (`Alt+M`), context-aware line peek (`/skill` or `$skill`), mutually exclusive Radio vs multi-select flag guardrails, and bilingual `VI` / `EN` toggle with automatic `SKILL.md` fallback.
- Adopted the **PolyForm Noncommercial License 1.0.0** (`LICENSE`).
