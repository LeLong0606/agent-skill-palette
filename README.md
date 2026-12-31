<div align="center">
  <img src="assets/app-icon.svg" width="88" height="88" alt="Agent Skill Palette icon" />
  <h1>Agent Skill Palette</h1>
  <p><strong>Instant, portable Windows command palette to browse, configure, and launch installed AI agent skills (<code>SKILL.md</code>) &amp; <code>--mode</code> flags</strong></p>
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

## Live Walkthrough & Demo Video

<div align="center">
  <img src="assets/demo-walkthrough.gif" width="800" alt="Agent Skill Palette interactive walkthrough: Alt+M fuzzy search, flags & enum cycling, smart cursor paste, Light theme, Codex $ mode, and Quick Action Panel" />
  <p><em>End-to-end flow: press <code>Alt+M</code> → fuzzy search → pick radio modes, checkboxes &amp; <code>←/→</code> enums → auto-paste with smart cursor placement · <a href="https://github.com/LeLong0606/agent-skill-palette/releases/tag/v0.3.1">Watch full 1280×760 WebM video in Releases</a></em></p>
</div>

---

## Why Agent Skill Palette?

If you work with AI coding agents (**Claude Code**, **OpenAI Codex CLI**, **Antigravity**, **Cursor**, **VS Code**), your skill library quickly grows to dozens or hundreds of `SKILL.md` commands—each with its own `--mode`, `--flag`, enum choices, or prefix (`/` vs `$`).

| Without Agent Skill Palette | With Agent Skill Palette (`Alt+M`) |
|---|---|
| Memorize exact `/skill-name`, `$skill-name`, and obscure `--flags` across multiple tools | Press **`Alt+M`** in any target window — browse, search, and inspect everything in **&lt; 16–30 ms** |
| Manually open `SKILL.md` files just to check which options exist or conflict | **Dual-Pane Live Preview** renders descriptions, `argument-hint` flags, radio guardrails, and enum values |
| Type the full command, then arrow-back carefully to put your prompt before trailing flags | **Smart Cursor** automatically pastes `/skill  --mode` and places your caret right between them |
| Worry about tools altering your skill folders or corrupting rich clipboards | **100% Read-Only** skill discovery + **RAII Clipboard Guard** preserves non-text/locked clipboards |

---

## Feature Showcase Gallery

> *Screenshots below illustrate sample public skills (`/code-review`, `/deploy-service`, `$sql-optimize`) in a clean demo environment.*

<table>
  <tr>
    <td align="center" width="50%">
      <strong>1. Dual-Pane Obsidian Dark (Fuzzy + Pin + Live Preview)</strong><br/>
      <img src="assets/screenshot-dark-dual-pane.png" alt="Dual-Pane Obsidian Dark screenshot" width="440" />
    </td>
    <td align="center" width="50%">
      <strong>2. Argus Porcelain Light (<code>Ctrl+T</code>) + <code>VI</code> Overlay (<code>Ctrl+L</code>)</strong><br/>
      <img src="assets/screenshot-light-theme.png" alt="Argus Porcelain Light screenshot" width="440" />
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <strong>3. Flags Mode: Radio + Checkboxes + <code>←/→</code> Enum + Smart Cursor</strong><br/>
      <img src="assets/screenshot-flags-enum.png" alt="Flags and inline enum picker screenshot" width="440" />
    </td>
    <td align="center" width="50%">
      <strong>4. Codex <code>$</code> Mode (<code>Ctrl+/</code>) + Quick Action Panel (<code>Ctrl+K</code>)</strong><br/>
      <img src="assets/screenshot-action-panel-codex.png" alt="Quick Action Panel and Codex prefix screenshot" width="440" />
    </td>
  </tr>
</table>

---

## Quick Start (30 Seconds)

1. Download **`agent-skill-palette.exe`** from the **[Latest Release](https://github.com/LeLong0606/agent-skill-palette/releases/latest)** and place it in a folder such as `D:\Tools\agent-skill-palette\`.
2. Double-click `agent-skill-palette.exe` to start it in the background. *(If Windows SmartScreen warns about an unsigned binary, click **More info → Run anyway**.)*
3. Right-click the **System Tray** icon to toggle **Start with Windows** (`HKCU\...\Run`, no Admin required), reload skills, or open `config.json`.
4. Focus **Orca**, **Windows Terminal**, **VS Code**, or **Cursor**, press **`Alt+M`**, pick a skill/flags, and hit **`Enter`** to insert cleanly into your active prompt.

---

## Key Features & Architecture

- **Instant Pre-Warmed GPU Window (`< 16–30 ms`):** Keeps a single hidden `gpui-kit` popup window ready (`SW_HIDE` + `DWMWA_TRANSITIONS_FORCEDISABLED`) with mixed-DPI 2-step centering (`AdjustWindowRectExForDpi`) and automatic blur (`WA_INACTIVE`) dismissal—no per-launch window recreation stutter.
- **Zero-I/O Hot Path & Live `ReadDirectoryChangesW` Watcher:** Caches skill snapshots, `config.json`, `state.json`, and `vi-map.json` by `(mtime, len)` in RAM while a native Win32 background watcher (0% idle CPU) updates changes in real time.
- **165Hz+ Render Cache & Word-Boundary Fuzzy Search:** Pure-Rust ASCII fast-path / Unicode `fuzzy_score`, local `state.json` frecency ranking, `Ctrl+P` pinned favorites, `@agent` filter (`@claude`, `@codex`, `@project`), and custom `aliases`.
- **Open Agent Skills 2026 & Project Discovery:** Parses multiline YAML (`>` / `|`), `user-invocable`, `allowed-tools`, and `argument-hint`; attributes sources (`Project`, `Claude`, `Codex`, `Antigravity`); and safely scans repo-local skills matched from window titles or `workspace_roots`.
- **Smart Flag Guardrails & Smart Cursor Placement:**
  - **Radio Modes** (`[--strict|--quick]`): choosing one replaces conflicting options.
  - **Auxiliary Checkboxes** (`[--security]`): multi-select with `Space`.
  - **Inline Enum Cycling** (`[--format json|yaml|md]`): cycle choices right inside the row with `←` / `→` (or `Ctrl+←/→`).
  - **Smart Cursor:** inserts `/code-review  --strict --security` and automatically sends `VK_LEFT` steps so your cursor sits right after `/code-review ` ready for your prompt.
- **Safety & Clipboard Hygiene:**
  - **100% Read-Only:** Never touches a single byte inside your skill folders; rejects symlinks, UNC paths (`\\...` / `//...`), and oversized files (`> 512 KB`).
  - **RAII Clipboard Protection:** Preserves images, file drops (`CF_HDROP`), rich text, and busy/locked clipboards by falling back cleanly to `SendInput` Unicode typing—never wiping user clipboard contents on contention.
  - **Foreground Verification:** Confirms `IsWindow` + `GetForegroundWindow() == target_hwnd` right before pasting; safely falls back to clipboard copy on UIPI-elevated (Administrator) windows.

---

## How `SKILL.md` & `--mode` Flags Work

Agent Skill Palette reads any valid `SKILL.md` frontmatter automatically—even with zero custom configuration:

```markdown
---
name: code-review
description: Review staged diffs for correctness, races, and security issues.
category: workflow
argument-hint: "[--strict|--quick] [--security] [--format json|yaml|md]"
allowed-tools: [Read, Grep, Git]
---
```

- `[--strict|--quick]` → rendered as mutually exclusive **Radio** modes (`PRIMARY MODE · Pick 1`).
- `[--security]` → rendered as a toggleable **Checkbox** (`EXTRA OPTIONS · Space multi-select`).
- `[--format json|yaml|md]` → rendered with inline `◀ json ▶` **Enum** cycling via `←` / `→`.
- Any flags also accept markdown description tables/bullets in the `SKILL.md` body.

---

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `Alt+M` | Reveal Skill Palette when a target process is focused |
| Type text | Fuzzy-search skills, `@agent` (`@claude`, `@codex`, `@project`), aliases, descriptions, or `--flags` |
| `Ctrl+K` | Open Quick Action Panel (Insert, Quick Insert, Copy, Open `SKILL.md`, Explorer, Pin) |
| `Ctrl+P` | Pin / Unpin highlighted skill to top of list |
| `Ctrl+Shift+C` | Copy command to clipboard without pasting |
| `Ctrl+O` | Open `SKILL.md` in default editor |
| `←` / `→` | Cycle enum values (`--format json\|yaml\|md`) or use `Ctrl+←/→` while filtering |
| `↑` / `↓` / `PgUp` / `PgDn` / `Ctrl+Home` / `Ctrl+End` | Navigate list cursor |
| `Tab` / `Shift+Tab` | Cycle category tabs forward / backward |
| `Space` | Toggle checkbox / radio flag (in Flags view) |
| `Enter` / `Ctrl+Enter` | Open skill flags / Quick-insert immediately skipping flags |
| `Backspace` / `Alt+←` | Return to Skill Picker (from Flags view) |
| `Ctrl+T` | Toggle & save theme (`Linear Obsidian Dark` ↔ `Argus Porcelain Light`) |
| `Ctrl+/` | Toggle & save invocation prefix (`/` Slash ↔ `$` Codex) |
| `Ctrl+L` | Toggle & save UI language (`VI` ↔ `EN`) |
| `Ctrl+,` | Open `config.json` and dismiss palette |
| `F5` | Force-reload `config.json`, `vi-map.json`, and skill directories |
| `Esc` | Clear search query (1st press) or hide palette (2nd press / empty) |

---

## Skill Discovery Order & Configuration

On first launch, `config.json` is created beside `agent-skill-palette.exe` (or in `%APPDATA%\agent-skill-palette\config.json` if the app directory is read-only). Pin/frecency state is stored separately in `state.json`.

1. **Active Project Root** (resolved from focused window title or `workspace_roots`, skipping `%USERPROFILE%`):
   - `<project>\.claude\skills`, `<project>\.agents\skills`, `<project>\.codex\skills`
2. `extra_skill_dirs` in `config.json`
3. `%USERPROFILE%\.gemini\antigravity-cli\skills` and `%USERPROFILE%\.gemini\config\skills`
4. `%USERPROFILE%\.claude\skills`
5. `%USERPROFILE%\.codex\skills` and `%USERPROFILE%\.agents\skills`

### Complete Annotated `config.json` Defaults

```json
{
  "config_version": 2,
  "hotkey": "Alt+M",
  "invoke_prefix": "/",
  "target_processes": [
    "Orca.exe",
    "WindowsTerminal.exe",
    "Code.exe",
    "Cursor.exe"
  ],
  "extra_skill_dirs": [],
  "workspace_roots": [],
  "peek_exclude_processes": [
    "WindowsTerminal.exe",
    "Orca.exe",
    "Code.exe",
    "Cursor.exe",
    "conhost.exe",
    "pwsh.exe",
    "powershell.exe",
    "cmd.exe",
    "alacritty.exe",
    "wezterm-gui.exe"
  ],
  "filter_mode": "all",
  "skill_prefixes": [],
  "language": "vi",
  "theme": "dark",
  "show_non_invocable": false,
  "track_frecency": true,
  "include": [],
  "exclude": [],
  "aliases": {},
  "auto_peek_line": false,
  "cursor_between_skill_and_flags": true,
  "paste_delay_ms": 40,
  "codex_auto_tab": false,
  "codex_char_delay_ms": 18,
  "codex_tab_delay_ms": 120
}
```

- **Custom `aliases`:** e.g. `{"ship": "/git-release --dry-run"}` lets you type `ship` to launch snippets immediately.
- **Line-Peek (`auto_peek_line`):** `false` by default for fastest open and zero terminal `Ctrl+C` (`SIGINT`) risk (legacy `v0.1`/`v0.2` configs with `"auto_peek_line": true` and empty `peek_exclude_processes` are migrated safely to `config_version: 2`); built-in terminal hosts (`WindowsTerminal.exe`, `conhost.exe`, `pwsh.exe`, `cmd.exe`, etc.) and `peek_exclude_processes` are always skipped to prevent ConPTY TUI session exits (e.g., Codex CLI).
- **Optional `vi-map.json`:** Place a JSON file beside `config.json` (`{"skills": {...}, "flags": {...}, "skill_flags": {...}, "categories": {...}}`) to customize Vietnamese or domain-specific descriptions without touching `SKILL.md`.
- **Latency Diagnostics:** Launch with `--perf-log` or `PALETTE_PERF_LOG=1` to write numeric `t0..t6` microsecond launch traces under `%LOCALAPPDATA%\agent-skill-palette\perf\` on clean exit.

---

## FAQ & Troubleshooting

- **Windows SmartScreen says "Windows protected your PC"?** The portable `.exe` is unsigned. Click **More info → Run anyway**, or build directly from source with Cargo.
- **`Alt+M` does nothing in my editor?** Check that the target app's executable filename is listed in `"target_processes"` inside `config.json`, or hover the System Tray icon to see if another app claimed `Alt+M` (change `"hotkey"` to `"Alt+Shift+M"` or `"Ctrl+Alt+M"` and reload).
- **Selected command copied instead of pasted into an Admin terminal?** Windows UIPI prevents non-elevated processes from injecting `SendInput` into elevated Administrator windows. The palette detects this safely and copies the command to your clipboard—just press `Ctrl+V`.

---

## Building from Source

- Windows 10 or Windows 11 (`x86_64`)
- **Rust `>= 1.101.0`** (`x86_64-pc-windows-msvc`) + Visual Studio C++ Build Tools

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Useful standalone CLI flags:

```powershell
.\target\release\agent-skill-palette.exe --check       # Print config paths, detected agents & indexed skill count
.\target\release\agent-skill-palette.exe --test-popup  # Open a standalone preview popup without starting tray daemon
.\target\release\agent-skill-palette.exe --perf-log    # Record numeric t0..t6 launch latency CSV on exit
```

---

## License (Noncommercial Only)

Licensed under the **[PolyForm Noncommercial License 1.0.0](LICENSE)** (`PolyForm-Noncommercial-1.0.0`).

| Activity | Permitted? | Notes |
|---|---|---|
| Download, run, and use for personal, study, or hobby workflows | Yes | Free of charge |
| Read, fork, and modify the source code for noncommercial purposes | Yes | Must keep `LICENSE` and `Required Notice:` intact |
| Sell, resell, bundle into a paid product, or rebrand/rewrite to sell commercially | **No** | Strictly prohibited without a separate written commercial license from the author |

Created and maintained by **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)).
