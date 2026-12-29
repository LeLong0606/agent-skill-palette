<div align="center">
  <img src="assets/app-icon.svg" width="88" height="88" alt="Agent Skill Palette icon" />
  <h1>Agent Skill Palette</h1>
  <p><strong>Portable Windows command palette to browse, filter, and launch installed AI agent skills &amp; <code>--mode</code> flags</strong></p>
  <p>
    <strong>English</strong> · <a href="README.vi.md">Tiếng Việt</a>
  </p>
  <p>
    <a href="https://github.com/LeLong0606/agent-skill-palette/releases/latest"><img src="https://img.shields.io/github/v/release/LeLong0606/agent-skill-palette?style=flat-square&color=3B82F6" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0EA5E9?style=flat-square" alt="Platform Windows 10/11" />
    <img src="https://img.shields.io/badge/rust-2024%20%2B%20gpui--kit-F97316?style=flat-square" alt="Rust 2024 + gpui-kit" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-10B981?style=flat-square" alt="License PolyForm Noncommercial 1.0.0" /></a>
  </p>
</div>

---

## Overview

**Agent Skill Palette** is a lightweight, single-file portable Windows launcher built in Rust with `gpui-kit`. It reads the `SKILL.md` skills already installed on your machine for AI coding agents, lets you search and inspect any skill's `--mode` / `--flag` options (if defined), and pastes the exact command straight into your editor or terminal—without modifying a single file inside your skill folders.

### UI Showcase

<table>
  <tr>
    <td align="center">
      <strong>Linear Obsidian Dark</strong><br/>
      <img src="assets/ui-preview-dark.svg" alt="Agent Skill Palette Dark UI" width="440" />
    </td>
    <td align="center">
      <strong>Argus Porcelain Light (<code>Ctrl+T</code>)</strong><br/>
      <img src="assets/ui-preview-light.svg" alt="Agent Skill Palette Light UI" width="440" />
    </td>
  </tr>
</table>

### Highlights

- **Dual-Pane Live Preview:** Left pane for fast keyboard-driven scanning; right pane for full unwrapped descriptions, command preview, and supported `--mode` / `--flag` chips.
- **Dual Themes (`Ctrl+T`):** Instant toggle between **Linear Obsidian Dark** and **Argus Porcelain Light** (persisted in `config.json`) with native Windows 11 DWM rounded corners.
- **Universal Read-Only Skill Discovery:** Automatically scans standard skill folders under `%USERPROFILE%` (Antigravity, Claude Code, Codex, shared `.agents/skills`, plus any custom folders in `config.json`) and deduplicates by skill name.
- **Single Portable `.exe`:** Zero runtime dependencies (no Python, Node.js, or Rust needed to run). Automatically creates `config.json` on first launch.
- **GPU-Accelerated 165Hz+ Fluent 2 UI:** Built on `gpui-kit` (Direct3D 11 / DirectWrite) with virtualized `uniform_list`, dark-slate translucent surfaces, distinct category icons, aligned columns, and unthrottled display-refresh pacing.
- **Smart Flag Guardrails:**
  - **Mutually Exclusive Modes:** Radio selection automatically replaces conflicting modes (e.g. `--fast` vs `--hard`).
  - **Auxiliary Flags:** Multi-select checkboxes (`Space`) combine extra flags cleanly.
  - **Zero-Flag Skills:** Pressing `Enter` inserts `/skill-name` directly.
- **Context-Aware Line Peek:** If your prompt line already starts with `/plan ` or `$code-review `, pressing `Alt+M` opens that skill's flags directly.
- **Bilingual Toggle (`VI` / `EN`):** Instant switching between Vietnamese and English, falling back seamlessly to each skill's own `SKILL.md` description.
- **System Tray & Autostart:** Right-click the tray icon to toggle **Start with Windows** (`HKCU\...\Run`, no Admin required), reload skills, edit `config.json`, or exit.

---

## Quick Start

1. Download **`agent-skill-palette.exe`** from [GitHub Releases](https://github.com/LeLong0606/agent-skill-palette/releases/latest) and place it in a folder such as `D:\Tools\agent-skill-palette\`.
2. Double-click `agent-skill-palette.exe` to run in the background. *(If Windows SmartScreen warns about an unsigned binary, click **More info → Run anyway**.)*
3. Right-click the **System Tray** icon to optionally enable **Start with Windows**.
4. Focus **Orca**, **Windows Terminal**, **VS Code**, or **Cursor**, press **`Alt+M`**, pick your skill or flags, and press `Enter` to insert.

---

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `Alt+M` | Open Skill Palette when a target process is focused |
| Type text | Filter skills, descriptions, or `--flags` in real time |
| `↑` / `↓` / `PgUp` / `PgDn` / `Ctrl+Home` / `Ctrl+End` | Navigate list cursor |
| `Tab` / `Shift+Tab` | Cycle category tabs forward / backward (in Skill Picker view) |
| `Space` | Toggle checkbox / radio flag (in Flags view) |
| `Enter` / `Ctrl+Enter` | Open skill flags / Quick-insert skill immediately skipping flags |
| `Backspace` / `Alt+←` | Return to Skill Picker (from Flags view) |
| `Ctrl+T` | Toggle & save theme (`Dark` ↔ `Light`) |
| `Ctrl+/` | Toggle & save invocation prefix (`/` Slash ↔ `$` Codex) |
| `Ctrl+L` | Toggle & save language (`VI` ↔ `EN`) |
| `Ctrl+,` | Open `config.json` in default editor |
| `F5` | Reload `config.json` and re-scan skill directories |
| `Esc` | Clear search query (1st press) or dismiss palette (2nd press / empty) |

---

## Configuration

On first launch, `config.json` is created beside the executable (or in `%APPDATA%\agent-skill-palette\config.json` if the app folder is read-only).

### Skill Discovery Order

1. `extra_skill_dirs` in `config.json`
2. `%USERPROFILE%\.gemini\antigravity-cli\skills` and `%USERPROFILE%\.gemini\config\skills`
3. `%USERPROFILE%\.claude\skills`
4. `%USERPROFILE%\.codex\skills` and `%USERPROFILE%\.agents\skills`

### Useful Options

- **Change Global Hotkey:** Set `"hotkey": "Alt+Shift+M"` or `"Ctrl+Alt+M"` in `config.json` and restart.
- **Target Apps:** Defaults to `["Orca.exe", "WindowsTerminal.exe", "Code.exe", "Cursor.exe"]`—add or remove any `.exe` name as needed.
- **Prefix Filter:** Leave `"skill_prefixes": []` (default) to show every installed `SKILL.md`, or restrict to specific prefixes (e.g. `["my-"]`).
- **Custom Translations:** Place an optional `vi-map.json` beside `config.json` to add or override Vietnamese descriptions.

---

## Building from Source

### Prerequisites

- Windows 10 or Windows 11 (x86_64)
- **Rust `>= 1.101.0`** (MSVC toolchain) + Visual Studio C++ Build Tools (required by `gpui-kit` and `winresource`)

```powershell
# Run automated unit tests
cargo test

# Run linter
cargo clippy --all-targets

# Build portable release binary
cargo build --release
```

The compiled executable is written to `target\release\agent-skill-palette.exe`. To preview the UI standalone without starting the tray daemon:

```powershell
.\target\release\agent-skill-palette.exe --test-popup
```

---

## License (Noncommercial Only)

This repository is licensed under the **[PolyForm Noncommercial License 1.0.0](LICENSE)** (`PolyForm-Noncommercial-1.0.0`).

| Activity | Permitted? | Notes |
|---|---|---|
| Download, run, and use for personal, study, or hobby workflows | Yes | Free of charge |
| Read, fork, and modify the source code for noncommercial purposes | Yes | Must keep `LICENSE` and `Required Notice:` intact |
| Sell, resell, bundle into a paid product, or rebrand/rewrite to sell commercially | **No** | Strictly prohibited without a separate written commercial license from the author |

See the full legal text in [LICENSE](LICENSE). For commercial licensing inquiries, contact **Lê Long** via GitHub ([@LeLong0606](https://github.com/LeLong0606)).

---

## Author

Created and maintained by **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)).
