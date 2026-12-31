//! Read-only multi-agent skill indexer (Antigravity, Claude Code, Codex).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::config::{AppConfig, IndexConfigKey};

const MAX_SKILL_MD_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagOption {
    pub flag: String,
    pub insert_text: String,
    pub description: String,
    pub group_id: Option<String>,
    pub choices: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SkillEntry {
    pub name: String,
    pub category: String,
    pub description: String,
    pub argument_hint: String,
    pub flags: Vec<FlagOption>,
    pub source_path: PathBuf,
    pub agent_label: String,
    pub user_invocable: bool,
    pub disable_model_invocation: bool,
    pub allowed_tools: Vec<String>,
    pub also_in: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoverySource {
    pub path: PathBuf,
    pub agent_label: String,
}

#[derive(Debug, Clone)]
pub struct SearchMeta {
    pub cat_lc: String,
    pub desc_lc: String,
    pub flags_lc: Vec<String>,
    pub agent_lc: String,
    pub also_in_lc: Vec<String>,
}

impl SearchMeta {
    pub fn from_entry(sk: &SkillEntry) -> Self {
        Self {
            cat_lc: sk.category.to_lowercase(),
            desc_lc: sk.description.to_lowercase(),
            flags_lc: sk.flags.iter().map(|f| f.flag.to_lowercase()).collect(),
            agent_lc: sk.agent_label.to_lowercase(),
            also_in_lc: sk.also_in.iter().map(|a| a.to_lowercase()).collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct IndexedSnapshot {
    pub skills: Arc<[SkillEntry]>,
    pub search_meta: Arc<[SearchMeta]>,
    pub detected_agents: Arc<[String]>,
    pub scanned_paths: Arc<[PathBuf]>,
    pub generation: u64,
}

/// Discover project-level skill directories (read-only).
pub fn discover_project_sources(project_dir: &Path) -> Vec<DiscoverySource> {
    [".claude\\skills", ".agents\\skills", ".codex\\skills"]
        .into_iter()
        .map(|rel| DiscoverySource {
            path: project_dir.join(rel),
            agent_label: "Project".to_string(),
        })
        .collect()
}

pub fn discover_global_sources(config: &AppConfig) -> Vec<DiscoverySource> {
    let mut sources = Vec::new();
    for extra in &config.extra_skill_dirs {
        let trimmed = extra.trim();
        if !trimmed.is_empty() {
            sources.push(DiscoverySource {
                path: PathBuf::from(trimmed),
                agent_label: "Custom".to_string(),
            });
        }
    }

    if let Ok(home) = std::env::var("USERPROFILE") {
        let home_path = PathBuf::from(home);
        let standard = [
            (".gemini\\antigravity-cli\\skills", "Antigravity"),
            (".gemini\\config\\skills", "Antigravity"),
            (".claude\\skills", "Claude"),
            (".codex\\skills", "Codex"),
            (".agents\\skills", "Agents"),
        ];
        for (rel, label) in standard {
            sources.push(DiscoverySource {
                path: home_path.join(rel),
                agent_label: label.to_string(),
            });
        }
    }

    sources
}

pub fn parse_frontmatter(text: &str) -> (HashMap<String, String>, String) {
    let cleaned = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = cleaned.strip_prefix("---") else {
        return (HashMap::new(), cleaned.to_string());
    };
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
        .unwrap_or(rest);

    let mut fm_lines = Vec::new();
    let mut body = String::new();
    let mut found_end = false;
    let mut offset = 0usize;

    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.trim() == "---" {
            found_end = true;
            body = rest[offset + line.len()..].to_string();
            break;
        }
        fm_lines.push(trimmed);
        offset += line.len();
    }

    if !found_end {
        return (HashMap::new(), cleaned.to_string());
    }

    let mut fields: HashMap<String, String> = HashMap::new();
    let mut idx = 0usize;
    while idx < fm_lines.len() {
        let line = fm_lines[idx];
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || line.starts_with(char::is_whitespace) {
            idx += 1;
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim();
            if matches!(val, ">" | ">-" | "|" | "|-") {
                let preserve_newlines = val.starts_with('|');
                idx += 1;
                let mut block_lines = Vec::new();
                while idx < fm_lines.len() {
                    let next = fm_lines[idx];
                    if next.trim().is_empty() {
                        block_lines.push(String::new());
                        idx += 1;
                    } else if next.starts_with(char::is_whitespace) {
                        block_lines.push(next.trim().to_string());
                        idx += 1;
                    } else {
                        break;
                    }
                }
                while block_lines.last().is_some_and(String::is_empty) {
                    block_lines.pop();
                }
                let joined = if preserve_newlines {
                    block_lines.join("\n")
                } else {
                    block_lines
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                fields.insert(key, joined);
                continue;
            } else if val.is_empty() {
                idx += 1;
                let mut items = Vec::new();
                while idx < fm_lines.len() {
                    let next = fm_lines[idx];
                    let nt = next.trim();
                    if nt.is_empty() {
                        idx += 1;
                    } else if next.starts_with(char::is_whitespace) || nt.starts_with("- ") {
                        if let Some(rest_item) = nt.strip_prefix("- ") {
                            items.push(unquote_scalar(rest_item));
                        }
                        idx += 1;
                    } else {
                        break;
                    }
                }
                if !items.is_empty() {
                    fields.insert(key, items.join(", "));
                }
                continue;
            } else {
                fields.insert(key, unquote_scalar(val));
            }
        }
        idx += 1;
    }

    (fields, body)
}

fn unquote_scalar(raw: &str) -> String {
    let v = raw.trim();
    if v.len() >= 2 {
        if v.starts_with('"') && v.ends_with('"') {
            return v[1..v.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
                .trim()
                .to_string();
        }
        if v.starts_with('\'') && v.ends_with('\'') {
            return v[1..v.len() - 1].replace("''", "'").trim().to_string();
        }
    }
    v.to_string()
}

fn truncate_desc(text: &str, limit: usize) -> String {
    let stripped = text.replace('`', "").replace("**", "");
    let clean: String = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= limit {
        return clean;
    }
    let mut out: String = clean.chars().take(limit.saturating_sub(1)).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

fn find_flag_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'-' && bytes[i + 1] == b'-' {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            if prev_ok && bytes[i + 2].is_ascii_alphanumeric() {
                let start = i;
                let mut end = i + 2;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || bytes[end] == b'-'
                        || bytes[end] == b'_')
                {
                    end += 1;
                }
                out.push(text[start..end].to_string());
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn extract_flag_descriptions(body: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();

    for line in body.lines() {
        let trimmed = line.trim();
        // Bullet line: - `--flag`: description
        if (trimmed.starts_with("- ") || trimmed.starts_with("* ")) && trimmed.contains("`--") {
            let flags = find_flag_tokens(trimmed);
            if let Some(first_flag) = flags.first()
                && let Some(sep_pos) = trimmed.find(':').or_else(|| trimmed.find(" - "))
            {
                let desc = trimmed[sep_pos + 1..].trim_start_matches(['-', ' ', ':']);
                if !desc.is_empty() && !map.contains_key(first_flag) {
                    map.insert(first_flag.clone(), truncate_desc(desc, 80));
                }
            }
            continue;
        }

        // Markdown table row: | ... | `--flag` | description |
        if trimmed.len() >= 2 && trimmed.starts_with('|') && trimmed.ends_with('|') {
            let inner = &trimmed[1..trimmed.len() - 1];
            let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
            if cells.len() < 2
                || cells
                    .iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| "-: ".contains(ch)))
            {
                continue;
            }

            let mut flag_cell_idx: Option<usize> = None;
            let mut found_flags = Vec::new();
            for (idx, cell) in cells.iter().enumerate() {
                if cell.contains("`--") || cell.starts_with("--") {
                    let toks = find_flag_tokens(cell);
                    if !toks.is_empty() {
                        flag_cell_idx = Some(idx);
                        found_flags = toks;
                        break;
                    }
                }
            }

            if let Some(f_idx) = flag_cell_idx {
                let best_desc = cells
                    .iter()
                    .enumerate()
                    .filter(|(i, c)| {
                        *i != f_idx
                            && !c.is_empty()
                            && !c.chars().all(|ch| "-: ".contains(ch))
                    })
                    .map(|(_, c)| *c)
                    .max_by_key(|c| c.len());

                if let Some(desc) = best_desc {
                    for fl in found_flags {
                        map.entry(fl).or_insert_with(|| truncate_desc(desc, 80));
                    }
                }
            }
        }
    }

    map
}

pub fn parse_argument_hint(
    hint: &str,
    descriptions: &HashMap<String, String>,
) -> Vec<FlagOption> {
    if hint.is_empty() || !hint.contains("--") {
        return Vec::new();
    }

    let mut options = Vec::new();
    let mut seen = HashSet::new();
    let mut group_counter = 0usize;

    let mut add_flag = |flag_name: String,
                        insert_text: String,
                        group_id: Option<String>,
                        choices: Vec<String>| {
        if seen.insert(flag_name.clone()) {
            options.push(FlagOption {
                description: descriptions.get(&flag_name).cloned().unwrap_or_default(),
                flag: flag_name,
                insert_text,
                group_id,
                choices,
            });
        }
    };

    // Scan [...] segments
    let mut pos = 0;
    while let Some(open_rel) = hint[pos..].find('[') {
        let open = pos + open_rel;
        if let Some(close_rel) = hint[open + 1..].find(']') {
            let close = open + 1 + close_rel;
            let segment = hint[open + 1..close].trim();
            pos = close + 1;

            if !segment.contains("--") {
                continue;
            }

            let toks = find_flag_tokens(segment);
            if segment.contains('|') && toks.len() >= 2 {
                group_counter += 1;
                let gid = format!("g{group_counter}");
                for tok in toks {
                    add_flag(tok.clone(), tok, Some(gid.clone()), Vec::new());
                }
            } else if let Some(first) = toks.into_iter().next() {
                let after = segment
                    .find(&first)
                    .map(|idx| segment[idx + first.len()..].trim())
                    .unwrap_or("");
                let choices = extract_enum_choices(after);
                let insert = if after.is_empty() {
                    first.clone()
                } else {
                    format!("{first} ")
                };
                add_flag(first, insert, None, choices);
            }
        } else {
            break;
        }
    }

    // Catch any standalone --flags outside brackets
    for tok in find_flag_tokens(hint) {
        add_flag(tok.clone(), tok, None, Vec::new());
    }

    options
}

fn extract_enum_choices(after: &str) -> Vec<String> {
    if after.is_empty() || !after.contains('|') || after.contains("--") {
        return Vec::new();
    }
    let cleaned = after.trim().trim_start_matches('<').trim_end_matches('>');
    let raw_parts: Vec<&str> = cleaned.split('|').collect();
    if !(2..=6).contains(&raw_parts.len()) {
        return Vec::new();
    }
    let mut parts = Vec::with_capacity(raw_parts.len());
    for raw in raw_parts {
        let p = raw.trim();
        if p.is_empty()
            || !p
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Vec::new();
        }
        parts.push(p.to_string());
    }
    parts
}

fn is_unc_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("\\\\") || s.starts_with("//")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrontmatterScan {
    NeedMore,
    NoFrontmatter,
    Found {
        fm_start: usize,
        fm_end: usize,
        body_start: usize,
    },
}

#[inline]
fn trim_ascii_whitespace_bytes(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if b.is_ascii_whitespace() {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&b) = s.last() {
        if b.is_ascii_whitespace() {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn find_frontmatter_bounds(bytes: &[u8], eof: bool) -> FrontmatterScan {
    let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else if !eof && bytes.len() < 3 && (bytes.is_empty() || [0xEF, 0xBB, 0xBF].starts_with(bytes))
    {
        return FrontmatterScan::NeedMore;
    } else {
        0
    };

    let after_bom = &bytes[start..];
    if after_bom.len() < 3 {
        return if eof {
            FrontmatterScan::NoFrontmatter
        } else {
            FrontmatterScan::NeedMore
        };
    }
    if !after_bom.starts_with(b"---") {
        return FrontmatterScan::NoFrontmatter;
    }

    let mut fm_start = start + 3;
    if bytes.len() <= fm_start {
        return if eof {
            FrontmatterScan::NoFrontmatter
        } else {
            FrontmatterScan::NeedMore
        };
    }
    if bytes[fm_start..].starts_with(b"\r\n") {
        fm_start += 2;
    } else if bytes[fm_start] == b'\r' {
        if !eof {
            return FrontmatterScan::NeedMore;
        }
    } else if bytes[fm_start] == b'\n' {
        fm_start += 1;
    }

    let mut offset = fm_start;
    while offset < bytes.len() {
        if let Some(rel_nl) = bytes[offset..].iter().position(|&b| b == b'\n') {
            let line_end = offset + rel_nl;
            if trim_ascii_whitespace_bytes(&bytes[offset..line_end]) == b"---" {
                return FrontmatterScan::Found {
                    fm_start,
                    fm_end: offset,
                    body_start: line_end + 1,
                };
            }
            offset = line_end + 1;
        } else if eof {
            if trim_ascii_whitespace_bytes(&bytes[offset..]) == b"---" {
                return FrontmatterScan::Found {
                    fm_start,
                    fm_end: offset,
                    body_start: bytes.len(),
                };
            }
            break;
        } else {
            return FrontmatterScan::NeedMore;
        }
    }

    if eof {
        FrontmatterScan::NoFrontmatter
    } else {
        FrontmatterScan::NeedMore
    }
}

struct FrontmatterMeta {
    name: Option<String>,
    description: String,
    category: String,
    argument_hint: String,
    user_invocable: bool,
    disable_model_invocation: bool,
    allowed_tools: Vec<String>,
}

fn parse_bool_str(val: &str, default: bool) -> bool {
    let trimmed = val.trim();
    if trimmed.eq_ignore_ascii_case("false")
        || trimmed.eq_ignore_ascii_case("no")
        || trimmed == "0"
    {
        false
    } else if trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("yes")
        || trimmed == "1"
    {
        true
    } else {
        default
    }
}

fn parse_allowed_tools_raw(raw: &str) -> Vec<String> {
    let stripped = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut in_quote: Option<char> = None;
    let has_top_comma = stripped.contains(',');

    for ch in stripped.chars() {
        match in_quote {
            Some(q) if ch == q => {
                in_quote = None;
                cur.push(ch);
            }
            Some(_) => cur.push(ch),
            None => match ch {
                '"' | '\'' => {
                    in_quote = Some(ch);
                    cur.push(ch);
                }
                '(' => {
                    depth += 1;
                    cur.push(ch);
                }
                ')' => {
                    depth = depth.saturating_sub(1);
                    cur.push(ch);
                }
                ',' if depth == 0 => {
                    let s = unquote_scalar(cur.trim());
                    if !s.is_empty() {
                        items.push(s);
                    }
                    cur.clear();
                }
                c if c.is_whitespace() && depth == 0 && !has_top_comma => {
                    let s = unquote_scalar(cur.trim());
                    if !s.is_empty() {
                        items.push(s);
                    }
                    cur.clear();
                }
                _ => cur.push(ch),
            },
        }
    }
    let tail = unquote_scalar(cur.trim());
    if !tail.is_empty() {
        items.push(tail);
    }
    items
}

fn parse_frontmatter_meta(fm_str: &str) -> FrontmatterMeta {
    let mut meta = FrontmatterMeta {
        name: None,
        description: String::new(),
        category: "custom".to_string(),
        argument_hint: String::new(),
        user_invocable: true,
        disable_model_invocation: false,
        allowed_tools: Vec::new(),
    };

    let fm_lines: Vec<&str> = fm_str
        .lines()
        .collect();
    let mut idx = 0usize;
    while idx < fm_lines.len() {
        let line = fm_lines[idx];
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || line.starts_with(char::is_whitespace) {
            idx += 1;
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            let needed = matches!(
                key,
                "name"
                    | "description"
                    | "category"
                    | "argument-hint"
                    | "user-invocable"
                    | "disable-model-invocation"
                    | "allowed-tools"
            );

            let parsed_val: Option<String> = if matches!(val, ">" | ">-" | "|" | "|-") {
                let preserve_newlines = val.starts_with('|');
                idx += 1;
                let mut block_lines: Vec<&str> = Vec::new();
                while idx < fm_lines.len() {
                    let next = fm_lines[idx];
                    if next.trim().is_empty() {
                        block_lines.push("");
                        idx += 1;
                    } else if next.starts_with(char::is_whitespace) {
                        block_lines.push(next.trim());
                        idx += 1;
                    } else {
                        break;
                    }
                }
                while block_lines.last().is_some_and(|s| s.is_empty()) {
                    block_lines.pop();
                }
                if needed {
                    if preserve_newlines {
                        Some(block_lines.join("\n"))
                    } else {
                        let mut joined = String::new();
                        for part in block_lines.into_iter().filter(|s| !s.is_empty()) {
                            if !joined.is_empty() {
                                joined.push(' ');
                            }
                            joined.push_str(part);
                        }
                        Some(joined)
                    }
                } else {
                    None
                }
            } else if val.is_empty() {
                idx += 1;
                let mut items = Vec::new();
                while idx < fm_lines.len() {
                    let next = fm_lines[idx];
                    let nt = next.trim();
                    if nt.is_empty() {
                        idx += 1;
                    } else if next.starts_with(char::is_whitespace) || nt.starts_with("- ") {
                        if needed && let Some(rest_item) = nt.strip_prefix("- ") {
                            items.push(unquote_scalar(rest_item));
                        }
                        idx += 1;
                    } else {
                        break;
                    }
                }
                if needed && !items.is_empty() {
                    Some(items.join(", "))
                } else {
                    None
                }
            } else {
                idx += 1;
                if needed {
                    Some(unquote_scalar(val))
                } else {
                    None
                }
            };

            if let Some(pv) = parsed_val {
                match key {
                    "name" if !pv.is_empty() => meta.name = Some(pv),
                    "description" => meta.description = pv,
                    "category" => {
                        let trimmed = pv.trim();
                        if !trimmed.is_empty() {
                            meta.category = trimmed.to_ascii_lowercase();
                        }
                    }
                    "argument-hint" => meta.argument_hint = pv,
                    "user-invocable" => meta.user_invocable = parse_bool_str(&pv, true),
                    "disable-model-invocation" => {
                        meta.disable_model_invocation = parse_bool_str(&pv, false);
                    }
                    "allowed-tools" => meta.allowed_tools = parse_allowed_tools_raw(&pv),
                    _ => {}
                }
            }
            continue;
        }
        idx += 1;
    }

    meta
}

pub fn parse_skill_file_with_buf(
    skill_md: &Path,
    agent_label: &str,
    scratch: &mut Vec<u8>,
) -> Option<SkillEntry> {
    if is_unc_path(skill_md) {
        return None;
    }
    let meta_fs = fs::symlink_metadata(skill_md).ok()?;
    if meta_fs.file_type().is_symlink()
        || !meta_fs.is_file()
        || meta_fs.len() > MAX_SKILL_MD_BYTES
    {
        return None;
    }

    scratch.clear();
    if scratch.capacity() > 32 * 1024 {
        scratch.shrink_to(16 * 1024);
    }

    let file = fs::File::open(skill_md).ok()?;
    let mut limited = file.take(MAX_SKILL_MD_BYTES + 1);
    let mut eof = false;
    let scan_result = loop {
        let old_len = scratch.len();
        if old_len > MAX_SKILL_MD_BYTES as usize {
            return None;
        }
        let chunk_target = 8192usize.min((MAX_SKILL_MD_BYTES as usize + 1) - old_len);
        if chunk_target == 0 {
            return None;
        }
        scratch.resize(old_len + chunk_target, 0);
        let read_n = limited.read(&mut scratch[old_len..]).ok()?;
        scratch.truncate(old_len + read_n);
        if scratch.len() > MAX_SKILL_MD_BYTES as usize {
            return None;
        }
        if read_n == 0 {
            eof = true;
        }
        let scan = find_frontmatter_bounds(scratch, eof);
        if !matches!(scan, FrontmatterScan::NeedMore) {
            break scan;
        }
        if eof {
            break FrontmatterScan::NoFrontmatter;
        }
    };

    let (fm_meta, body_start) = match scan_result {
        FrontmatterScan::Found {
            fm_start,
            fm_end,
            body_start,
        } => {
            let fm_str = std::str::from_utf8(&scratch[fm_start..fm_end]).ok()?;
            (parse_frontmatter_meta(fm_str), body_start)
        }
        FrontmatterScan::NoFrontmatter => (
            FrontmatterMeta {
                name: None,
                description: String::new(),
                category: "custom".to_string(),
                argument_hint: String::new(),
                user_invocable: true,
                disable_model_invocation: false,
                allowed_tools: Vec::new(),
            },
            scratch.len(),
        ),
        FrontmatterScan::NeedMore => return None,
    };

    let flags = if fm_meta.argument_hint.contains("--") {
        if !eof {
            loop {
                let old_len = scratch.len();
                if old_len > MAX_SKILL_MD_BYTES as usize {
                    return None;
                }
                scratch.resize(old_len + 8192, 0);
                let read_n = limited.read(&mut scratch[old_len..]).ok()?;
                scratch.truncate(old_len + read_n);
                if scratch.len() > MAX_SKILL_MD_BYTES as usize {
                    return None;
                }
                if read_n == 0 {
                    break;
                }
            }
        }
        let body = std::str::from_utf8(&scratch[body_start..]).ok()?;
        let flag_descs = extract_flag_descriptions(body);
        parse_argument_hint(&fm_meta.argument_hint, &flag_descs)
    } else {
        Vec::new()
    };

    let name = fm_meta.name.or_else(|| {
        skill_md
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
    })?;

    Some(SkillEntry {
        name,
        category: fm_meta.category,
        description: fm_meta.description,
        argument_hint: fm_meta.argument_hint,
        flags,
        source_path: skill_md.to_path_buf(),
        agent_label: agent_label.to_string(),
        user_invocable: fm_meta.user_invocable,
        disable_model_invocation: fm_meta.disable_model_invocation,
        allowed_tools: fm_meta.allowed_tools,
        also_in: Vec::new(),
    })
}

pub fn parse_skill_file(skill_md: &Path, agent_label: &str) -> Option<SkillEntry> {
    let mut scratch = Vec::with_capacity(8192);
    parse_skill_file_with_buf(skill_md, agent_label, &mut scratch)
}

#[derive(Debug, Clone)]
pub struct ScannedSource {
    pub agent_label: String,
    pub path: PathBuf,
    pub entries: Vec<(String, SkillEntry)>,
}

fn scan_dir_slice(
    dirs: &[(String, PathBuf)],
    agent_label: &str,
) -> Vec<(String, SkillEntry)> {
    let mut scratch = Vec::with_capacity(8192);
    let mut entries = Vec::new();
    for (dir_name, dir) in dirs {
        let skill_md = dir.join("SKILL.md");
        if let Some(entry) = parse_skill_file_with_buf(&skill_md, agent_label, &mut scratch) {
            entries.push((dir_name.clone(), entry));
        }
    }
    entries
}

fn scan_single_source_with_workers(
    src: &DiscoverySource,
    max_workers: usize,
) -> Option<ScannedSource> {
    if is_unc_path(&src.path) || !src.path.is_dir() {
        return None;
    }
    let Ok(rd) = fs::read_dir(&src.path) else {
        return None;
    };
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry_res in rd {
        let Ok(entry) = entry_res else {
            continue;
        };
        let cpath = entry.path();
        let is_dir = match entry.file_type() {
            Ok(ft) if ft.is_dir() => true,
            Ok(ft) if ft.is_symlink() => cpath.is_dir(),
            _ => false,
        };
        if !is_dir {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().to_string();
        dirs.push((dir_name, cpath));
    }
    dirs.sort_by(|a, b| a.1.cmp(&b.1));

    let workers = max_workers.clamp(1, 6);
    let entries = if workers <= 1 || dirs.len() < 16 {
        scan_dir_slice(&dirs, &src.agent_label)
    } else {
        let chunk_size = dirs.len().div_ceil(workers);
        let chunks: Vec<&[(String, PathBuf)]> = dirs.chunks(chunk_size).collect();
        let mut results: Vec<Vec<(String, SkillEntry)>> = Vec::with_capacity(chunks.len());
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(chunks.len());
            for chunk in chunks {
                let label = src.agent_label.as_str();
                handles.push(scope.spawn(move || scan_dir_slice(chunk, label)));
            }
            for h in handles {
                results.push(h.join().unwrap_or_default());
            }
        });
        let total: usize = results.iter().map(Vec::len).sum();
        let mut merged = Vec::with_capacity(total);
        for part in results {
            merged.extend(part);
        }
        merged
    };

    Some(ScannedSource {
        agent_label: src.agent_label.clone(),
        path: src.path.clone(),
        entries,
    })
}

fn scan_single_source(src: &DiscoverySource) -> Option<ScannedSource> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 6);
    scan_single_source_with_workers(src, workers)
}

pub fn scan_project_sources_only(project_dir: &Path) -> Vec<ScannedSource> {
    discover_project_sources(project_dir)
        .iter()
        .filter_map(scan_single_source)
        .collect()
}

pub fn scan_global_sources_only(config: &AppConfig) -> Vec<ScannedSource> {
    discover_global_sources(config)
        .iter()
        .filter_map(scan_single_source)
        .collect()
}

pub struct SkillIndex {
    config: AppConfig,
    last_index_key: IndexConfigKey,
    active_project_dir: Option<PathBuf>,
    global_dirty: bool,
    snapshot_dirty: bool,
    has_scanned_global: bool,
    global_raw: Vec<ScannedSource>,
    project_overlay: Option<(PathBuf, Vec<ScannedSource>)>,
    cached_snapshot: Arc<IndexedSnapshot>,
    next_gen: u64,
}

impl SkillIndex {
    pub fn new(config: AppConfig) -> Self {
        let last_index_key = config.index_key();
        let empty_snap = Arc::new(IndexedSnapshot {
            skills: Arc::from(Vec::new()),
            search_meta: Arc::from(Vec::new()),
            detected_agents: Arc::from(Vec::new()),
            scanned_paths: Arc::from(Vec::new()),
            generation: 0,
        });
        Self {
            config,
            last_index_key,
            active_project_dir: None,
            global_dirty: true,
            snapshot_dirty: true,
            has_scanned_global: false,
            global_raw: Vec::new(),
            project_overlay: None,
            cached_snapshot: empty_snap,
            next_gen: 0,
        }
    }

    pub fn has_scanned_global(&self) -> bool {
        self.has_scanned_global
    }

    pub fn cached_snapshot(&self) -> Arc<IndexedSnapshot> {
        self.cached_snapshot.clone()
    }

    /// Update config without unnecessarily dirtying global skill index when only UI options changed.
    pub fn update_config(&mut self, config: AppConfig) -> bool {
        let new_key = config.index_key();
        let index_changed = new_key != self.last_index_key;
        if index_changed {
            self.last_index_key = new_key;
            self.global_dirty = true;
            self.snapshot_dirty = true;
        }
        self.config = config;
        index_changed
    }

    /// Update active project directory without dirtying global skill sources.
    /// Clears any cached overlay from a different repository to prevent cross-repo skill leaks.
    pub fn set_active_project_dir(&mut self, dir: Option<PathBuf>) {
        if self.active_project_dir != dir {
            self.active_project_dir = dir;
            if let Some(ref active) = self.active_project_dir
                && self.project_overlay.as_ref().map(|(p, _)| p) != Some(active)
            {
                self.project_overlay = None;
            }
            self.snapshot_dirty = true;
        }
    }

    pub fn has_matching_project_overlay(&self, dir: &Path) -> bool {
        self.project_overlay.as_ref().is_some_and(|(p, _)| p == dir)
    }

    pub fn apply_project_overlay(
        &mut self,
        dir: PathBuf,
        scanned: Vec<ScannedSource>,
    ) -> Arc<IndexedSnapshot> {
        self.project_overlay = Some((dir.clone(), scanned));
        if self.active_project_dir.as_ref() == Some(&dir) {
            return self.rebuild_snapshot_from_raw();
        }
        self.cached_snapshot.clone()
    }

    pub fn apply_global_scanned(&mut self, scanned: Vec<ScannedSource>) -> Arc<IndexedSnapshot> {
        self.global_raw = scanned;
        self.global_dirty = false;
        self.has_scanned_global = true;
        self.rebuild_snapshot_from_raw()
    }

    pub fn refresh_snapshot_if_needed(&mut self, force: bool) -> Arc<IndexedSnapshot> {
        self.refresh(force);
        self.cached_snapshot.clone()
    }

    fn rebuild_snapshot_from_raw(&mut self) -> Arc<IndexedSnapshot> {
        let filter_mode = self.config.filter_mode.to_lowercase();
        let include_set: HashSet<&str> = self.config.include.iter().map(String::as_str).collect();
        let exclude_set: HashSet<&str> = self.config.exclude.iter().map(String::as_str).collect();

        let proj_sources: &[ScannedSource] = match (&self.active_project_dir, &self.project_overlay) {
            (Some(active), Some((cached_dir, srcs))) if active == cached_dir => srcs.as_slice(),
            _ => &[],
        };

        let estimated_cap: usize = proj_sources
            .iter()
            .chain(self.global_raw.iter())
            .map(|s| s.entries.len())
            .sum();
        let mut entries: HashMap<String, SkillEntry> = HashMap::with_capacity(estimated_cap);
        let mut hidden_names: HashSet<String> = HashSet::new();
        let mut agents_seen: Vec<String> = Vec::new();
        let mut scanned = Vec::with_capacity(proj_sources.len() + self.global_raw.len());

        for src in proj_sources.iter().chain(self.global_raw.iter()) {
            scanned.push(src.path.clone());
            let mut any_from_src = false;
            for (dir_name, entry_ref) in &src.entries {
                if exclude_set.contains(entry_ref.name.as_str())
                    || exclude_set.contains(dir_name.as_str())
                {
                    continue;
                }
                if hidden_names.contains(&entry_ref.name) {
                    continue;
                }
                if !self.config.show_non_invocable && !entry_ref.user_invocable {
                    if !entries.contains_key(&entry_ref.name) {
                        hidden_names.insert(entry_ref.name.clone());
                    }
                    continue;
                }

                if let Some(existing) = entries.get_mut(&entry_ref.name) {
                    if src.agent_label != existing.agent_label
                        && !existing.also_in.contains(&src.agent_label)
                    {
                        existing.also_in.push(src.agent_label.clone());
                    }
                    continue;
                }

                let is_included = include_set.contains(entry_ref.name.as_str())
                    || include_set.contains(dir_name.as_str());
                let prefix_ok = self.config.skill_prefixes.is_empty()
                    || self
                        .config
                        .skill_prefixes
                        .iter()
                        .any(|pfx| entry_ref.name.starts_with(pfx.as_str()));

                let should_keep = is_included
                    || (prefix_ok
                        && match filter_mode.as_str() {
                            "all" => true,
                            "whitelist" => false,
                            _ => !entry_ref.flags.is_empty(),
                        });

                if should_keep {
                    entries.insert(entry_ref.name.clone(), entry_ref.clone());
                    any_from_src = true;
                }
            }

            if any_from_src && !agents_seen.contains(&src.agent_label) {
                agents_seen.push(src.agent_label.clone());
            }
        }

        let mut list: Vec<SkillEntry> = entries.into_values().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        let meta: Vec<SearchMeta> = list.iter().map(SearchMeta::from_entry).collect();

        self.next_gen += 1;
        let snap = Arc::new(IndexedSnapshot {
            skills: Arc::from(list),
            search_meta: Arc::from(meta),
            detected_agents: Arc::from(agents_seen),
            scanned_paths: Arc::from(scanned),
            generation: self.next_gen,
        });

        self.cached_snapshot = snap.clone();
        self.snapshot_dirty = false;
        snap
    }

    pub fn refresh(&mut self, force: bool) {
        if !force && !self.global_dirty && !self.snapshot_dirty && self.has_scanned_global {
            return;
        }
        if force || self.global_dirty || !self.has_scanned_global {
            self.global_raw = scan_global_sources_only(&self.config);
            self.global_dirty = false;
            self.has_scanned_global = true;
            self.snapshot_dirty = true;
        }
        if let Some(proj) = &self.active_project_dir
            && (force || !self.has_matching_project_overlay(proj))
        {
            self.project_overlay = Some((proj.clone(), scan_project_sources_only(proj)));
            self.snapshot_dirty = true;
        }
        if self.snapshot_dirty {
            let _ = self.rebuild_snapshot_from_raw();
        }
    }

    #[allow(dead_code)]
    pub fn get_skill(&mut self, name: &str) -> Option<SkillEntry> {
        self.refresh(false);
        self.cached_snapshot
            .skills
            .binary_search_by(|s| s.name.as_str().cmp(name))
            .ok()
            .map(|idx| self.cached_snapshot.skills[idx].clone())
    }

    pub fn list_skills(&mut self) -> Vec<SkillEntry> {
        self.refresh(false);
        self.cached_snapshot.skills.to_vec()
    }

    pub fn detected_agents(&self) -> &[String] {
        &self.cached_snapshot.detected_agents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_argument_hint_handles_groups_and_values() {
        let hint = "[task] [--auto|--fast|--hard] [--mode search|creative] [--yagni]";
        let mut descs = HashMap::new();
        descs.insert("--fast".to_string(), "Skip research".to_string());
        descs.insert("--yagni".to_string(), "Cut scope".to_string());

        let flags = parse_argument_hint(hint, &descs);
        let by_name: HashMap<String, FlagOption> =
            flags.into_iter().map(|f| (f.flag.clone(), f)).collect();

        assert_eq!(by_name["--auto"].group_id, by_name["--fast"].group_id);
        assert_eq!(by_name["--fast"].group_id, by_name["--hard"].group_id);
        assert!(by_name["--auto"].group_id.is_some());
        assert_eq!(by_name["--mode"].insert_text, "--mode ");
        assert_eq!(
            by_name["--mode"].choices,
            vec!["search".to_string(), "creative".to_string()]
        );
        assert_eq!(by_name["--fast"].description, "Skip research");
        assert_eq!(by_name["--yagni"].insert_text, "--yagni");
    }

    #[test]
    fn multiline_yaml_2026_fields_and_project_override() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("skill-idx-2026-{stamp}"));
        let proj_dir = tmp.join("repo");
        let proj_skill = proj_dir.join(".claude\\skills\\deploy");
        let global_dir = tmp.join("global-codex");
        let global_deploy = global_dir.join("deploy");
        let hidden_skill = global_dir.join("internal-helper");

        fs::create_dir_all(&proj_skill).unwrap();
        fs::create_dir_all(&global_deploy).unwrap();
        fs::create_dir_all(&hidden_skill).unwrap();

        fs::write(
            proj_skill.join("SKILL.md"),
            "---\nname: deploy\ndescription: >\n  Line one folded\n  line two\nallowed-tools:\n  - Read\n  - Grep\n---\n",
        )
        .unwrap();
        fs::write(
            global_deploy.join("SKILL.md"),
            "---\nname: deploy\ndescription: Global version\n---\n",
        )
        .unwrap();
        fs::write(
            hidden_skill.join("SKILL.md"),
            "---\nname: internal-helper\ndescription: Hidden\nuser-invocable: false\n---\n",
        )
        .unwrap();

        let cfg = AppConfig {
            extra_skill_dirs: vec![global_dir.to_string_lossy().to_string()],
            ..AppConfig::default()
        };
        let mut idx = SkillIndex::new(cfg);
        idx.set_active_project_dir(Some(proj_dir));
        let list = idx.list_skills();

        assert!(!list.iter().any(|s| s.name == "internal-helper"));
        let deploy = idx.get_skill("deploy").expect("deploy present");
        assert_eq!(deploy.agent_label, "Project");
        assert_eq!(deploy.description, "Line one folded line two");
        assert_eq!(deploy.allowed_tools, vec!["Read", "Grep"]);
        assert_eq!(deploy.also_in, vec!["Custom".to_string()]);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parser_edge_cases_and_cache_invalidation_regression() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("skill-edge-{stamp}"));
        let dir_a = tmp.join("skills");
        let sk_dir = dir_a.join("demo");
        fs::create_dir_all(&sk_dir).unwrap();
        fs::write(
            sk_dir.join("SKILL.md"),
            "---\nname: demo\ndescription: D\nallowed-tools:\n- Read\n- Bash(git status:*)\nargument-hint: \"[--mode a|b (default)] [--fmt <svg|html>]\"\n---\n",
        )
        .unwrap();

        let cfg = AppConfig {
            extra_skill_dirs: vec![dir_a.to_string_lossy().to_string()],
            ..AppConfig::default()
        };
        let mut idx = SkillIndex::new(cfg);
        let demo = idx.get_skill("demo").expect("demo loaded");
        assert_eq!(demo.allowed_tools, vec!["Read", "Bash(git status:*)"]);
        let by_name: HashMap<String, FlagOption> =
            demo.flags.into_iter().map(|f| (f.flag.clone(), f)).collect();
        assert!(by_name["--mode"].choices.is_empty());
        assert_eq!(by_name["--fmt"].choices, vec!["svg", "html"]);

        // Explicit force refresh (F5 / watcher trigger) clears deleted SKILL.md cleanly.
        fs::remove_file(sk_dir.join("SKILL.md")).unwrap();
        idx.refresh(true);
        assert!(idx.get_skill("demo").is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn update_config_ui_change_does_not_dirty_global() {
        let mut cfg = AppConfig::default();
        let mut idx = SkillIndex::new(cfg.clone());
        let snap1 = idx.apply_global_scanned(vec![]);
        assert!(!idx.global_dirty);

        cfg.theme = "light".to_string();
        cfg.language = "en".to_string();
        cfg.invoke_prefix = "$".to_string();
        cfg.aliases.insert("x".into(), "/ship".into());
        assert!(!idx.update_config(cfg.clone()));
        assert!(!idx.global_dirty);

        let snap2 = idx.refresh_snapshot_if_needed(false);
        assert_eq!(snap1.generation, snap2.generation);

        cfg.extra_skill_dirs.push("C:\\custom-skills".to_string());
        assert!(idx.update_config(cfg));
        assert!(idx.global_dirty);
    }

    #[test]
    fn project_overlay_shadows_and_hides_without_cross_repo_leak() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("proj-leak-{stamp}"));
        let repo_a = tmp.join("repo-a");
        let repo_b = tmp.join("repo-b");
        let a_skill = repo_a.join(".claude\\skills\\repo-a-only");
        fs::create_dir_all(&a_skill).unwrap();
        fs::create_dir_all(&repo_b).unwrap();
        fs::write(
            a_skill.join("SKILL.md"),
            "---\nname: repo-a-only\ndescription: From A\n---\n",
        )
        .unwrap();

        let mut idx = SkillIndex::new(AppConfig::default());
        let _ = idx.apply_global_scanned(vec![]);
        idx.set_active_project_dir(Some(repo_a.clone()));
        let scanned_a = scan_project_sources_only(&repo_a);
        let snap_a = idx.apply_project_overlay(repo_a, scanned_a);
        assert!(snap_a.skills.iter().any(|s| s.name == "repo-a-only"));

        // Switching to Repo B immediately clears Repo A overlay before B's async scan completes.
        idx.set_active_project_dir(Some(repo_b));
        let snap_b = idx.refresh_snapshot_if_needed(false);
        assert!(!snap_b.skills.iter().any(|s| s.name == "repo-a-only"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_skill_file_rejects_oversized_and_unc() {
        assert!(parse_skill_file(Path::new("\\\\server\\share\\SKILL.md"), "Custom").is_none());

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("skill-cap-{stamp}"));
        fs::create_dir_all(&tmp).unwrap();
        let big = tmp.join("SKILL.md");
        let payload = "x".repeat((MAX_SKILL_MD_BYTES as usize) + 64);
        fs::write(&big, payload).unwrap();
        assert!(parse_skill_file(&big, "Custom").is_none());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_descriptions_from_table_and_bullets() {
        let body = "| Mode | Flag | Purpose |\n|---|---|---|\n| **Fast** | `--fast` | Rapid mode |\n\n- `--yagni`: Cut unneeded scope\n";
        let descs = extract_flag_descriptions(body);
        assert_eq!(descs.get("--fast").map(String::as_str), Some("Rapid mode"));
        assert_eq!(
            descs.get("--yagni").map(String::as_str),
            Some("Cut unneeded scope")
        );
    }

    #[test]
    fn multi_agent_discovery_deduplicates_by_name() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("skill-palette-test-{stamp}"));
        let agy_skill = tmp.join(".gemini\\antigravity-cli\\skills\\demo-plan");
        let claude_skill = tmp.join(".claude\\skills\\demo-plan");
        let codex_skill = tmp.join(".codex\\skills\\codex-lint");

        fs::create_dir_all(&agy_skill).unwrap();
        fs::create_dir_all(&claude_skill).unwrap();
        fs::create_dir_all(&codex_skill).unwrap();

        fs::write(
            agy_skill.join("SKILL.md"),
            "---\nname: demo-plan\ndescription: Agy\nargument-hint: \"[--fast|--hard]\"\n---\n",
        )
        .unwrap();
        fs::write(
            claude_skill.join("SKILL.md"),
            "---\nname: demo-plan\ndescription: Claude\nargument-hint: \"[--fast]\"\n---\n",
        )
        .unwrap();
        fs::write(
            codex_skill.join("SKILL.md"),
            "---\nname: codex-lint\ndescription: Codex\nargument-hint: \"[--strict]\"\n---\n",
        )
        .unwrap();

        let cfg = AppConfig {
            extra_skill_dirs: vec![
                tmp.join(".gemini\\antigravity-cli\\skills")
                    .to_string_lossy()
                    .to_string(),
                tmp.join(".claude\\skills").to_string_lossy().to_string(),
                tmp.join(".codex\\skills").to_string_lossy().to_string(),
            ],
            ..AppConfig::default()
        };

        let mut idx = SkillIndex::new(cfg);
        let list = idx.list_skills();
        let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"demo-plan"));
        assert!(names.contains(&"codex-lint"));
        // Deduplicated: demo-plan appears once and keeps first priority (2 flags from Agy, not 1 from Claude)
        let plan = idx.get_skill("demo-plan").unwrap();
        assert_eq!(plan.flags.len(), 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn real_installed_skills_read_only_smoke() {
        let mut idx = SkillIndex::new(AppConfig::default());
        let skills = idx.list_skills();
        if !skills.is_empty() {
            assert!(skills.iter().all(|s| !s.name.is_empty()));
        }
    }

    #[test]
    fn is_unc_path_rejects_forward_slash_unc_and_none_project_preserves_overlay() {
        assert!(is_unc_path(Path::new("//server/share/SKILL.md")));
        assert!(parse_skill_file(Path::new("//server/share/SKILL.md"), "Custom").is_none());

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("proj-none-cache-{stamp}-{}", std::process::id()));
        let repo_a = tmp.join("repo-a");
        let a_skill = repo_a.join(".claude\\skills\\repo-a-cached");
        fs::create_dir_all(&a_skill).unwrap();
        fs::write(
            a_skill.join("SKILL.md"),
            "---\nname: repo-a-cached\ndescription: Cached A\n---\n",
        )
        .unwrap();

        let mut idx = SkillIndex::new(AppConfig::default());
        let _ = idx.apply_global_scanned(vec![]);
        idx.set_active_project_dir(Some(repo_a.clone()));
        let scanned_a = scan_project_sources_only(&repo_a);
        let snap_a = idx.apply_project_overlay(repo_a.clone(), scanned_a);
        assert!(snap_a.skills.iter().any(|s| s.name == "repo-a-cached"));

        idx.set_active_project_dir(None);
        let snap_none = idx.refresh_snapshot_if_needed(false);
        assert!(!snap_none.skills.iter().any(|s| s.name == "repo-a-cached"));
        assert!(idx.has_matching_project_overlay(&repo_a));

        idx.set_active_project_dir(Some(repo_a.clone()));
        assert!(idx.has_matching_project_overlay(&repo_a));
        let snap_back = idx.refresh_snapshot_if_needed(false);
        assert!(snap_back.skills.iter().any(|s| s.name == "repo-a-cached"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn streaming_frontmatter_handles_over_8kb_and_resets_scratch_buffer() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("stream-fm-{stamp}-{}", std::process::id()));
        let long_skill = dir.join("long-fm");
        let bad_skill = dir.join("no-fm");
        fs::create_dir_all(&long_skill).unwrap();
        fs::create_dir_all(&bad_skill).unwrap();

        let long_desc = "word ".repeat(2200); // > 10 KB inside frontmatter
        let long_path = long_skill.join("SKILL.md");
        fs::write(
            &long_path,
            format!(
                "---\nname: long-fm\ncategory: engineering\ndescription: |\n  {long_desc}\n---\nBody ignored\n"
            ),
        )
        .unwrap();

        let bad_path = bad_skill.join("SKILL.md");
        fs::write(&bad_path, "Plain markdown with no frontmatter at all\n").unwrap();

        let mut scratch = Vec::with_capacity(8192);
        let parsed_long = parse_skill_file_with_buf(&long_path, "Custom", &mut scratch).unwrap();
        assert_eq!(parsed_long.name, "long-fm");
        assert!(parsed_long.description.len() > 9000);

        // Next parse with the same buffer must cleanly clear prior data and shrink oversized capacity.
        let parsed_bad = parse_skill_file_with_buf(&bad_path, "Custom", &mut scratch).unwrap();
        assert_eq!(parsed_bad.name, "no-fm");
        assert!(parsed_bad.description.is_empty());
        assert!(scratch.capacity() <= 32 * 1024);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_scan_matches_deterministic_ordering() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("par-scan-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..40usize {
            let sub = dir.join(format!("sk-{i:02}"));
            fs::create_dir_all(&sub).unwrap();
            fs::write(
                sub.join("SKILL.md"),
                format!("---\nname: sk-{i:02}\ndescription: Desc {i}\n---\nBody {i}\n"),
            )
            .unwrap();
        }
        let src = DiscoverySource {
            path: dir.clone(),
            agent_label: "Custom".to_string(),
        };
        let seq = scan_single_source_with_workers(&src, 1).unwrap();
        let par = scan_single_source_with_workers(&src, 4).unwrap();
        let seq_names: Vec<&str> = seq.entries.iter().map(|(d, _)| d.as_str()).collect();
        let par_names: Vec<&str> = par.entries.iter().map(|(d, _)| d.as_str()).collect();
        assert_eq!(seq_names.len(), 40);
        assert_eq!(seq_names, par_names);

        let _ = fs::remove_dir_all(&dir);
    }
}
