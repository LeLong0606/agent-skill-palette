# Security Policy

## Supported Versions

| Version | Supported |
|---|---|
| `0.1.x` | Yes |

## Privacy & Runtime Guarantees

- **100% Local & Offline:** `agent-skill-palette.exe` makes zero network connections and collects zero telemetry.
- **Read-Only Skill Discovery:** Installed `SKILL.md` files under `%USERPROFILE%` are only read, never modified.
- **Clipboard Hygiene:** Line peeking and command insertion save and restore plain-text clipboard contents and skip peeking when non-text formats (files/images) are on the clipboard.

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities (such as privilege escalation, registry persistence issues, or clipboard leaks).

Instead, report privately via [GitHub Security Advisories](https://github.com/LeLong0606/agent-skill-palette/security/advisories/new) or contact the maintainer **Lê Long** ([@LeLong0606](https://github.com/LeLong0606)) directly with:

1. Affected version and Windows build (e.g., Windows 11 24H2).
2. Clear reproduction steps or proof-of-concept.
3. Potential impact and suggested mitigation, if any.
