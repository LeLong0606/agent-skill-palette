# Changelog

All notable changes to **Agent Skill Palette** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-28

### Added
- Initial release of **Agent Skill Palette** (`agent-skill-palette.exe`) — portable single-file Windows command palette built with Rust and `gpui-kit`.
- Universal read-only `SKILL.md` discovery across installed AI coding agent directories (`%USERPROFILE%` + `extra_skill_dirs`), supporting any skill naming scheme (`skill_prefixes: []`) and supporting `Orca.exe`, `WindowsTerminal.exe`, `Code.exe`, and `Cursor.exe` out of the box.
- Fluent Design 2 dark-slate UI with transparent borderless popup window, independent 3px active pill, aligned columns, single-row category bar, Argus-style footer status bar, distinct Lucide category icons, and virtualized `uniform_list` unlocked for 165Hz+ displays.
- Custom vector/ICO brand icon (`assets/app-icon.svg`, multi-size `assets/app-icon.ico`) embedded into the Windows `.exe` and System Tray (`HKCU\...\Run` autostart toggle).
- Global hotkey (`Alt+M`), context-aware line peek (`/skill` or `$skill`), mutually exclusive Radio vs multi-select flag guardrails, and bilingual `VI` / `EN` toggle with automatic `SKILL.md` fallback.
- Adopted the **PolyForm Noncommercial License 1.0.0** (`LICENSE`).
