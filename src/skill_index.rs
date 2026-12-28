//! Read-only multi-agent skill indexer (Antigravity, Claude Code, Codex).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::config::AppConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagOption {
    pub flag: String,
    pub insert_text: String,
    pub description: String,
    pub group_id: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SkillEntry {
    pub name: String,
    pub category: String,
    pub description: String,
    pub argument_hint: String,
    pub flags: Vec<FlagOption>,
    pub source_path: PathBuf,
    pub agent_label: String,
}

#[derive(Debug, Clone)]
pub struct DiscoverySource {
    pub path: PathBuf,
    pub agent_label: String,
}

/// Discover skill directories from config + %USERPROFILE% across Antigravity, Claude Code, and Codex.
pub fn discover_skill_sources(config: &AppConfig) -> Vec<DiscoverySource> {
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

    let mut fields = HashMap::new();
    for line in fm_lines {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || line.starts_with(char::is_whitespace) {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim();
            if matches!(val, ">" | ">-" | "|" | "|-") {
                continue;
            }
            fields.insert(key, unquote_scalar(val));
        }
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

    let mut add_flag = |flag_name: String, insert_text: String, group_id: Option<String>| {
        if seen.insert(flag_name.clone()) {
            options.push(FlagOption {
                description: descriptions.get(&flag_name).cloned().unwrap_or_default(),
                flag: flag_name,
                insert_text,
                group_id,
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
                    add_flag(tok.clone(), tok, Some(gid.clone()));
                }
            } else if let Some(first) = toks.into_iter().next() {
                let after = segment
                    .find(&first)
                    .map(|idx| segment[idx + first.len()..].trim())
                    .unwrap_or("");
                let insert = if after.is_empty() {
                    first.clone()
                } else {
                    format!("{first} ")
                };
                add_flag(first, insert, None);
            }
        } else {
            break;
        }
    }

    // Catch any standalone --flags outside brackets
    for tok in find_flag_tokens(hint) {
        add_flag(tok.clone(), tok, None);
    }

    options
}

pub fn parse_skill_file(skill_md: &Path, agent_label: &str) -> Option<SkillEntry> {
    let raw = fs::read_to_string(skill_md).ok()?;
    let (fields, body) = parse_frontmatter(&raw);
    let name = fields
        .get("name")
        .cloned()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            skill_md
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
        })?;
    let description = fields.get("description").cloned().unwrap_or_default();
    let category = fields
        .get("category")
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "custom".to_string());
    let argument_hint = fields.get("argument-hint").cloned().unwrap_or_default();
    let flag_descs = extract_flag_descriptions(&body);
    let flags = parse_argument_hint(&argument_hint, &flag_descs);

    Some(SkillEntry {
        name,
        category,
        description,
        argument_hint,
        flags,
        source_path: skill_md.to_path_buf(),
        agent_label: agent_label.to_string(),
    })
}

pub struct SkillIndex {
    config: AppConfig,
    entries: HashMap<String, SkillEntry>,
    detected_agents: Vec<String>,
    scanned_paths: Vec<PathBuf>,
    last_mtime_secs: u64,
}

impl SkillIndex {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            entries: HashMap::new(),
            detected_agents: Vec::new(),
            scanned_paths: Vec::new(),
            last_mtime_secs: 0,
        }
    }

    pub fn update_config(&mut self, config: AppConfig) {
        self.config = config;
        self.last_mtime_secs = 0;
    }

    fn compute_max_mtime(&self, sources: &[DiscoverySource]) -> u64 {
        let mut max_mt = 0u64;
        for src in sources {
            if !src.path.is_dir() {
                continue;
            }
            if let Ok(meta) = fs::metadata(&src.path)
                && let Ok(mod_t) = meta.modified()
                && let Ok(dur) = mod_t.duration_since(UNIX_EPOCH)
            {
                max_mt = max_mt.max(dur.as_secs());
            }
            if let Ok(rd) = fs::read_dir(&src.path) {
                for child in rd.flatten() {
                    let skill_md = child.path().join("SKILL.md");
                    if let Ok(meta) = fs::metadata(&skill_md)
                        && let Ok(mod_t) = meta.modified()
                        && let Ok(dur) = mod_t.duration_since(UNIX_EPOCH)
                    {
                        max_mt = max_mt.max(dur.as_secs());
                    }
                }
            }
        }
        max_mt
    }

    pub fn refresh(&mut self, force: bool) {
        let sources = discover_skill_sources(&self.config);
        let max_mt = self.compute_max_mtime(&sources);
        if !force && !self.entries.is_empty() && max_mt <= self.last_mtime_secs {
            return;
        }

        let filter_mode = self.config.filter_mode.to_lowercase();
        let include_set: HashSet<&str> = self.config.include.iter().map(String::as_str).collect();
        let exclude_set: HashSet<&str> = self.config.exclude.iter().map(String::as_str).collect();

        let mut entries: HashMap<String, SkillEntry> = HashMap::new();
        let mut agents_seen: Vec<String> = Vec::new();
        let mut scanned = Vec::new();

        for src in &sources {
            if !src.path.is_dir() {
                continue;
            }
            scanned.push(src.path.clone());

            let Ok(rd) = fs::read_dir(&src.path) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();

            let mut any_from_src = false;
            for dir in dirs {
                let dir_name = dir
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                let skill_md = dir.join("SKILL.md");
                if !skill_md.is_file() {
                    continue;
                }
                let Some(entry) = parse_skill_file(&skill_md, &src.agent_label) else {
                    continue;
                };
                if exclude_set.contains(entry.name.as_str()) || exclude_set.contains(dir_name.as_str()) {
                    continue;
                }

                // Deduplicate: first discovered source wins
                if entries.contains_key(&entry.name) {
                    continue;
                }

                let is_included = include_set.contains(entry.name.as_str())
                    || include_set.contains(dir_name.as_str());
                let prefix_ok = self.config.skill_prefixes.is_empty()
                    || self
                        .config
                        .skill_prefixes
                        .iter()
                        .any(|pfx| entry.name.starts_with(pfx.as_str()));

                let should_keep = is_included
                    || (prefix_ok
                        && match filter_mode.as_str() {
                            "all" => true,
                            "whitelist" => false,
                            _ => !entry.flags.is_empty(),
                        });

                if should_keep {
                    entries.insert(entry.name.clone(), entry);
                    any_from_src = true;
                }
            }

            if any_from_src && !agents_seen.contains(&src.agent_label) {
                agents_seen.push(src.agent_label.clone());
            }
        }

        self.entries = entries;
        self.detected_agents = agents_seen;
        self.scanned_paths = scanned;
        self.last_mtime_secs = max_mt;
    }

    #[allow(dead_code)]
    pub fn get_skill(&mut self, name: &str) -> Option<SkillEntry> {
        self.refresh(false);
        self.entries.get(name).cloned()
    }

    pub fn list_skills(&mut self) -> Vec<SkillEntry> {
        self.refresh(false);
        let mut list: Vec<SkillEntry> = self.entries.values().cloned().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    pub fn detected_agents(&self) -> &[String] {
        &self.detected_agents
    }

    pub fn scanned_paths(&self) -> &[PathBuf] {
        &self.scanned_paths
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
        assert_eq!(by_name["--fast"].description, "Skip research");
        assert_eq!(by_name["--yagni"].insert_text, "--yagni");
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
        let tmp = std::env::temp_dir().join(format!("orca-picker-test-{stamp}"));
        let agy_skill = tmp.join(".gemini\\antigravity-cli\\skills\\ak-plan");
        let claude_skill = tmp.join(".claude\\skills\\ak-plan");
        let codex_skill = tmp.join(".codex\\skills\\ak-codex-only");

        fs::create_dir_all(&agy_skill).unwrap();
        fs::create_dir_all(&claude_skill).unwrap();
        fs::create_dir_all(&codex_skill).unwrap();

        fs::write(
            agy_skill.join("SKILL.md"),
            "---\nname: ak-plan\ndescription: Agy\nargument-hint: \"[--fast|--hard]\"\n---\n",
        )
        .unwrap();
        fs::write(
            claude_skill.join("SKILL.md"),
            "---\nname: ak-plan\ndescription: Claude\nargument-hint: \"[--fast]\"\n---\n",
        )
        .unwrap();
        fs::write(
            codex_skill.join("SKILL.md"),
            "---\nname: ak-codex-only\ndescription: Codex\nargument-hint: \"[--yagni]\"\n---\n",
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
        assert!(names.contains(&"ak-plan"));
        assert!(names.contains(&"ak-codex-only"));
        // Deduplicated: ak-plan appears once and keeps first priority (2 flags from Agy, not 1 from Claude)
        let plan = idx.get_skill("ak-plan").unwrap();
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
}
