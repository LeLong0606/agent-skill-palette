# Contributing to Agent Skill Palette

Thank you for your interest in improving **Agent Skill Palette**!

## License Acknowledgment

This project is licensed under the **[PolyForm Noncommercial License 1.0.0](LICENSE)**. All contributions must be compatible with this license and remain free for noncommercial use.

## Development Setup (Windows)

1. Install **Rust `>= 1.101.0`** (`x86_64-pc-windows-msvc`) via [rustup](https://rustup.rs/).
2. Install Visual Studio C++ Build Tools (required for Windows SDK / `rc.exe` used by `winresource`).
3. Clone and verify the baseline:

```powershell
git clone https://github.com/LeLong0606/agent-skill-palette.git
cd agent-skill-palette
cargo test
```

## Coding & Verification Standards

- Follow a **test-first (TDD)** workflow for bug fixes and new behavior in `skill_index.rs`, `i18n_vi.rs`, `theme.rs`, `win32.rs`, and `palette_view.rs`.
- Keep skill discovery strictly **read-only**—never modify files inside user agent skill directories.
- Before opening a Pull Request, ensure all checks pass cleanly:

```powershell
cargo test
cargo clippy --all-targets
cargo build --release
.\target\release\agent-skill-palette.exe --check
```

## Pull Request Guidelines

- Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`).
- Keep changes focused and minimal (avoid bundling unrelated edits).
- Attach screenshots or `--test-popup` captures for UI changes.
