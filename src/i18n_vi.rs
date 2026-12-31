//! Non-invasive Vietnamese localization overlay map for categories, skills, and --flags.
//! Never modifies installed agent skills; falls back cleanly to each skill's own SKILL.md text.

/// Complete static UI chrome localization bundle (`VI` and `EN`).
#[derive(Debug, Clone, Copy)]
pub struct UiStrings {
    pub search_placeholder: &'static str,
    pub tab_all: &'static str,
    pub tab_with_flags: &'static str,
    pub back_btn: &'static str,
    pub section_primary_mode: &'static str,
    pub section_extra_flags: &'static str,
    pub preview_empty_desc_flag: &'static str,
    pub preview_empty_desc_skill: &'static str,
    pub preview_full_cmd: &'static str,
    pub preview_cmd_to_insert: &'static str,
    pub preview_supported_opts: &'static str,
    pub preview_arg_hint: &'static str,
    pub preview_tools: &'static str,
    pub preview_also_in: &'static str,
    pub preview_manual_only: &'static str,
    pub preview_hint_flags: &'static str,
    pub preview_hint_skill_flags: &'static str,
    pub preview_hint_skill_direct: &'static str,
    pub footer_will_insert: &'static str,
    pub empty_preview_value: &'static str,
    pub empty_flag_selection: &'static str,
    pub empty_skill_selection: &'static str,
    pub empty_skills_title: &'static str,
    pub no_dirs_found: &'static str,
    pub scanned_prefix: &'static str,
    pub empty_skills_btn: &'static str,
    pub empty_search_skills: &'static str,
    pub empty_search_flags: &'static str,
    pub flag_tag_mode: &'static str,
    pub flag_tag_opt: &'static str,
    pub modes_suffix: &'static str,
    pub action_panel_title: &'static str,
    pub action_insert: &'static str,
    pub action_quick_insert: &'static str,
    pub action_copy_only: &'static str,
    pub action_open_skill_md: &'static str,
    pub action_reveal_explorer: &'static str,
    pub action_pin_toggle: &'static str,
    pub alias_badge: &'static str,
}

impl UiStrings {
    pub const fn for_lang(use_vi: bool) -> &'static Self {
        if use_vi { &Self::VI } else { &Self::EN }
    }

    const VI: Self = Self {
        search_placeholder: "Gõ để tìm skill, @agent, mô tả hoặc --flag...",
        tab_all: "Tất cả",
        tab_with_flags: "Có --mode",
        back_btn: "Quay lại",
        section_primary_mode: "MODE CHÍNH · Chọn 1",
        section_extra_flags: "TÙY CHỌN BỔ TRỢ · Space chọn nhiều",
        preview_empty_desc_flag: "Không có mô tả chi tiết cho cờ này.",
        preview_empty_desc_skill: "Không có mô tả chi tiết cho skill này.",
        preview_full_cmd: "Lệnh đầy đủ sẽ chèn",
        preview_cmd_to_insert: "Lệnh sẽ chèn",
        preview_supported_opts: "Tùy chọn hỗ trợ",
        preview_arg_hint: "Tham số gợi ý",
        preview_tools: "Công cụ cấp phép",
        preview_also_in: "Cũng có ở",
        preview_manual_only: "Chỉ gọi thủ công",
        preview_hint_flags: "Space chọn/bỏ · ←/→ đổi giá trị · Enter xác nhận · Ctrl+K mở rộng",
        preview_hint_skill_flags: "Enter chọn mode · Ctrl+Enter chèn nhanh · Ctrl+K hành động",
        preview_hint_skill_direct: "Enter / Ctrl+Enter chèn ngay · Ctrl+P ghim · Ctrl+K hành động",
        footer_will_insert: "Sẽ chèn",
        empty_preview_value: "(trống)",
        empty_flag_selection: "Chọn một cờ để xem chi tiết.",
        empty_skill_selection: "Chọn một skill để xem chi tiết.",
        empty_skills_title: "Chưa tìm thấy skill (SKILL.md) nào trên máy",
        no_dirs_found: "Chưa tìm thấy thư mục skill nào trong %USERPROFILE%.",
        scanned_prefix: "Đã quét",
        empty_skills_btn: "Mở config.json để thêm thư mục",
        empty_search_skills: "Không có skill nào khớp từ khóa tìm kiếm.",
        empty_search_flags: "Không có cờ nào khớp từ khóa tìm kiếm.",
        flag_tag_mode: "mode",
        flag_tag_opt: "flag",
        modes_suffix: "modes",
        action_panel_title: "Hành động nhanh (Esc để đóng)",
        action_insert: "Chèn / Mở mode",
        action_quick_insert: "Chèn nhanh (bỏ qua mode)",
        action_copy_only: "Chỉ copy vào Clipboard",
        action_open_skill_md: "Mở đọc SKILL.md",
        action_reveal_explorer: "Mở thư mục trong Explorer",
        action_pin_toggle: "Ghim / Bỏ ghim skill",
        alias_badge: "Alias",
    };

    const EN: Self = Self {
        search_placeholder: "Search skills, @agent, description, or --flag...",
        tab_all: "All",
        tab_with_flags: "With --mode",
        back_btn: "Back",
        section_primary_mode: "PRIMARY MODE · Pick 1",
        section_extra_flags: "EXTRA OPTIONS · Space multi-select",
        preview_empty_desc_flag: "No detailed description for this flag.",
        preview_empty_desc_skill: "No detailed description for this skill.",
        preview_full_cmd: "Full command to insert",
        preview_cmd_to_insert: "Command to insert",
        preview_supported_opts: "Supported options",
        preview_arg_hint: "Argument hint",
        preview_tools: "Allowed tools",
        preview_also_in: "Also in",
        preview_manual_only: "Manual only",
        preview_hint_flags: "Space toggle · Left/Right value · Enter insert · Ctrl+K actions",
        preview_hint_skill_flags: "Enter pick modes · Ctrl+Enter quick insert · Ctrl+K actions",
        preview_hint_skill_direct: "Enter / Ctrl+Enter insert · Ctrl+P pin · Ctrl+K actions",
        footer_will_insert: "Insert",
        empty_preview_value: "(empty)",
        empty_flag_selection: "Select a flag to inspect details.",
        empty_skill_selection: "Select a skill to inspect details.",
        empty_skills_title: "No skills (SKILL.md) found on this machine",
        no_dirs_found: "No skill directories found in %USERPROFILE%.",
        scanned_prefix: "Scanned",
        empty_skills_btn: "Open config.json to add directories",
        empty_search_skills: "No matching skills found.",
        empty_search_flags: "No matching flags found.",
        flag_tag_mode: "mode",
        flag_tag_opt: "flag",
        modes_suffix: "modes",
        action_panel_title: "Quick Actions (Esc to close)",
        action_insert: "Insert / Open modes",
        action_quick_insert: "Quick insert (skip modes)",
        action_copy_only: "Copy command only",
        action_open_skill_md: "Open SKILL.md",
        action_reveal_explorer: "Reveal in Explorer",
        action_pin_toggle: "Pin / Unpin skill",
        alias_badge: "Alias",
    };
}

use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ExternalViMap {
    categories: HashMap<String, String>,
    skills: HashMap<String, String>,
    flags: HashMap<String, String>,
    skill_flags: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ViLocaleMap {
    categories: HashMap<String, String>,
    skills: HashMap<String, String>,
    flags: HashMap<String, String>,
    skill_flags: HashMap<String, String>,
}

impl Default for ViLocaleMap {
    fn default() -> Self {
        let categories = HashMap::from([
            ("workflow".into(), "Quy trình".into()),
            ("engineering".into(), "Kỹ thuật".into()),
            ("design".into(), "Thiết kế UI".into()),
            ("reasoning".into(), "Tư duy & Nghiên cứu".into()),
            ("media".into(), "Đa phương tiện".into()),
            ("meta".into(), "Hệ thống".into()),
            ("marketing".into(), "Marketing".into()),
            ("runtime".into(), "Runtime".into()),
            ("custom".into(), "Cá nhân".into()),
        ]);

        let skills = HashMap::new();

        // Generic CLI flag translations only; agent-specific overlays live in optional `<config_dir>/vi-map.json`.
        let flags = HashMap::from([
            ("--agent".into(), "Chỉ định coding agent/runtime thực thi".into()),
            ("--all".into(), "Quét hoặc kiểm tra toàn bộ phạm vi".into()),
            ("--apply".into(), "Áp dụng thay đổi trực tiếp vào file".into()),
            ("--ask".into(), "Hỏi làm rõ từng bước trước khi quyết định".into()),
            ("--auto".into(), "Tự động chọn chế độ phù hợp".into()),
            ("--compare".into(), "So sánh đối chiếu giữa hai phiên bản hoặc repo".into()),
            ("--deep".into(), "Khảo sát đa pha cho thay đổi lớn".into()),
            ("--diff".into(), "Hiển thị hoặc tóm tắt phần thay đổi (git diff)".into()),
            ("--dry-run".into(), "Chạy thử xem trước kết quả, chưa ghi hay đẩy thật".into()),
            ("--fast".into(), "Bỏ bước phụ, xử lý nhanh gọn".into()),
            ("--files".into(), "Giới hạn phạm vi file theo mẫu glob".into()),
            ("--fix".into(), "Tự động sửa lỗi hoặc áp dụng bản vá đã kiểm chứng".into()),
            ("--focus".into(), "Tập trung phân tích vào một phần/kịch bản cụ thể".into()),
            ("--force".into(), "Cho phép ghi đè nếu file đích đã tồn tại".into()),
            ("--format".into(), "Chọn định dạng tệp xuất ra (svg, html, md...)".into()),
            ("--full".into(), "Quét hoặc sinh đầu ra đầy đủ toàn bộ phạm vi".into()),
            ("--hard".into(), "Phân tích sâu và kiểm chứng kỹ lưỡng".into()),
            ("--json".into(), "Xuất kết quả dưới dạng JSON có cấu trúc".into()),
            ("--merge".into(), "Tự động merge sau khi hoàn tất kiểm tra".into()),
            ("--mode".into(), "Chọn chế độ thực thi cụ thể".into()),
            ("--model".into(), "Ghi đè model AI dùng cho phiên thực thi".into()),
            ("--out".into(), "Đường dẫn file xuất kết quả đầu ra".into()),
            ("--output".into(), "Đường dẫn file đích để lưu kết quả xuất ra".into()),
            ("--parallel".into(), "Chia việc chạy song song nhiều tác vụ".into()),
            ("--pending".into(), "Review các thay đổi đang chờ (staged/unstaged)".into()),
            ("--quick".into(), "Sửa nhanh đúng nguyên nhân cục bộ".into()),
            ("--report".into(), "Lưu kết quả ra file báo cáo".into()),
            ("--review".into(), "Yêu cầu duyệt thủ công ở từng bước lớn".into()),
            ("--strict".into(), "Bật chế độ kiểm tra nghiêm ngặt mọi ràng buộc".into()),
            ("--theme".into(), "Chọn giao diện sáng hoặc tối (light/dark)".into()),
            ("--verbose".into(), "Hiển thị chi tiết đầy đủ".into()),
            ("--watch".into(), "Theo dõi thay đổi file liên tục và tự cập nhật".into()),
        ]);

        let skill_flags = HashMap::new();
        Self {
            categories,
            skills,
            flags,
            skill_flags,
        }
    }
}

/// Cached wrapper over `ViLocaleMap` avoiding repeated allocations across `Alt+M` opens
/// unless `<config_dir>/vi-map.json` changes or reload is forced.
pub struct CachedViLocaleMap {
    override_path: PathBuf,
    config_path: PathBuf,
    last_stamp: Option<(u128, u64)>,
    cached: Arc<ViLocaleMap>,
    generation: u64,
}

impl CachedViLocaleMap {
    pub fn load_initial(config_path: &Path) -> Self {
        let override_path = config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("vi-map.json");
        let last_stamp = crate::config::file_stamp(&override_path);
        let cached = Arc::new(ViLocaleMap::load(config_path));
        Self {
            override_path,
            config_path: config_path.to_path_buf(),
            last_stamp,
            cached,
            generation: 1,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn snapshot(&self) -> Arc<ViLocaleMap> {
        self.cached.clone()
    }

    pub fn load_if_changed(&mut self, force: bool) -> (Arc<ViLocaleMap>, u64, bool) {
        let stamp = crate::config::file_stamp(&self.override_path);
        if !force && stamp == self.last_stamp {
            return (self.cached.clone(), self.generation, false);
        }
        self.last_stamp = stamp;
        self.cached = Arc::new(ViLocaleMap::load(&self.config_path));
        self.generation += 1;
        (self.cached.clone(), self.generation, true)
    }
}

impl ViLocaleMap {
    /// Load built-in map and optionally merge `<config_dir>/vi-map.json` overrides.
    pub fn load(config_path: &Path) -> Self {
        let mut map = Self::default();
        if let Some(dir) = config_path.parent() {
            let override_path = dir.join("vi-map.json");
            if override_path.is_file()
                && let Ok(raw) = fs::read_to_string(&override_path)
            {
                let cleaned = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                if let Ok(ext) = serde_json::from_str::<ExternalViMap>(cleaned) {
                    map.categories.extend(ext.categories);
                    map.skills.extend(ext.skills);
                    map.flags.extend(ext.flags);
                    map.skill_flags.extend(ext.skill_flags);
                }
            }
        }
        map
    }

    pub fn translate_category<'a>(&'a self, cat: &'a str) -> Cow<'a, str> {
        let trimmed = cat.trim();
        if trimmed.is_empty() {
            return Cow::Borrowed("Khác");
        }
        let hit = if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
            let key = trimmed.to_ascii_lowercase();
            self.categories.get(&key)
        } else {
            self.categories.get(trimmed)
        };
        if let Some(vi) = hit {
            return Cow::Borrowed(vi.as_str());
        }
        Cow::Borrowed(cat)
    }

    /// Translate skill description; falls back cleanly to original SKILL.md English text.
    pub fn skill_description<'a>(
        &'a self,
        skill_name: &str,
        fallback_en: &'a str,
        use_vi: bool,
    ) -> Cow<'a, str> {
        if !use_vi {
            return Cow::Borrowed(fallback_en);
        }
        self.skills
            .get(skill_name)
            .map(|vi| Cow::Borrowed(vi.as_str()))
            .unwrap_or(Cow::Borrowed(fallback_en))
    }

    /// Translate flag description; falls back cleanly to original SKILL.md English text.
    pub fn flag_description<'a>(
        &'a self,
        skill_name: &str,
        flag: &str,
        fallback_en: &'a str,
        use_vi: bool,
    ) -> Cow<'a, str> {
        if !use_vi {
            return Cow::Borrowed(fallback_en);
        }
        if !self.skill_flags.is_empty() {
            let mut composite = String::with_capacity(skill_name.len() + 1 + flag.len());
            composite.push_str(skill_name);
            composite.push(':');
            composite.push_str(flag);
            if let Some(vi) = self.skill_flags.get(&composite) {
                return Cow::Borrowed(vi.as_str());
            }
        }
        if let Some(vi) = self.flags.get(flag) {
            return Cow::Borrowed(vi.as_str());
        }
        Cow::Borrowed(fallback_en)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_vi_locale_map_reuses_arc_until_modified() {
        let stamp = crate::config::now_unix_secs();
        let dir = std::env::temp_dir().join(format!("vi-cache-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        let vi_path = dir.join("vi-map.json");

        let mut cached = CachedViLocaleMap::load_initial(&cfg_path);
        let (a1, g1, ch1) = cached.load_if_changed(false);
        assert!(!ch1);
        let (a2, g2, ch2) = cached.load_if_changed(false);
        assert!(!ch2);
        assert_eq!(g1, g2);
        assert!(Arc::ptr_eq(&a1, &a2));

        fs::write(&vi_path, "{\"skills\":{\"demo\":\"Mo ta moi\"}}").unwrap();
        let (a3, g3, ch3) = cached.load_if_changed(false);
        assert!(ch3);
        assert!(g3 > g2);
        assert!(!Arc::ptr_eq(&a2, &a3));
        assert_eq!(a3.skill_description("demo", "fallback", true), "Mo ta moi");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn precedence_and_future_flag_fallback() {
        let stamp = crate::config::now_unix_secs();
        let dir = std::env::temp_dir().join(format!("vi-prec-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        let vi_path = dir.join("vi-map.json");
        fs::write(
            &vi_path,
            r#"{"skill_flags":{"demo-plan:--auto":"Chế độ riêng cho demo-plan"}}"#,
        )
        .unwrap();

        let map = ViLocaleMap::load(&cfg_path);
        assert_eq!(
            map.flag_description("demo-plan", "--auto", "Auto-detect", true),
            "Chế độ riêng cho demo-plan"
        );
        assert_eq!(
            map.flag_description("demo-research", "--auto", "Auto-detect", true),
            "Tự động chọn chế độ phù hợp"
        );
        assert_eq!(
            map.flag_description("demo-plan", "--future-mode", "New upstream mode", true),
            "New upstream mode"
        );
        assert_eq!(
            map.flag_description("demo-plan", "--auto", "Auto-detect", false),
            "Auto-detect"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skill_description_translation_and_fallback() {
        let stamp = crate::config::now_unix_secs();
        let dir = std::env::temp_dir().join(format!("vi-skill-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        let vi_path = dir.join("vi-map.json");
        fs::write(
            &vi_path,
            r#"{"skills":{"sql-optimize":"Tối ưu truy vấn SQL và index"}}"#,
        )
        .unwrap();

        let map = ViLocaleMap::load(&cfg_path);
        assert_eq!(
            map.skill_description("sql-optimize", "Optimize SQL", true),
            "Tối ưu truy vấn SQL và index"
        );
        assert_eq!(
            map.skill_description("sql-optimize", "Optimize SQL", false),
            "Optimize SQL"
        );
        assert_eq!(
            map.skill_description("brand-new-skill", "Brand new skill", true),
            "Brand new skill"
        );
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn overlay_skills_have_full_flag_vi_translations() {
        let map = ViLocaleMap::default();
        let mut idx = crate::skill_index::SkillIndex::new(crate::config::AppConfig::default());
        let skills = idx.list_skills();
        if skills.is_empty() {
            return;
        }

        let mut missing_flags = Vec::new();
        for sk in &skills {
            if !map.skills.contains_key(&sk.name) {
                continue;
            }
            for f in &sk.flags {
                let composite = format!("{}:{}", sk.name, f.flag);
                if !map.skill_flags.contains_key(&composite) && !map.flags.contains_key(&f.flag) {
                    missing_flags.push(composite);
                }
            }
        }

        assert!(
            missing_flags.is_empty(),
            "Missing VI flag translations for localized skills: {missing_flags:?}"
        );
    }

    #[test]
    fn ui_strings_en_has_no_vietnamese_diacritics() {
        let en = UiStrings::for_lang(false);
        let fields = [
            en.search_placeholder,
            en.tab_all,
            en.tab_with_flags,
            en.back_btn,
            en.section_primary_mode,
            en.section_extra_flags,
            en.preview_empty_desc_flag,
            en.preview_empty_desc_skill,
            en.preview_full_cmd,
            en.preview_cmd_to_insert,
            en.preview_supported_opts,
            en.preview_arg_hint,
            en.preview_tools,
            en.preview_also_in,
            en.preview_manual_only,
            en.preview_hint_flags,
            en.preview_hint_skill_flags,
            en.preview_hint_skill_direct,
            en.footer_will_insert,
            en.empty_preview_value,
            en.empty_flag_selection,
            en.empty_skill_selection,
            en.empty_skills_title,
            en.no_dirs_found,
            en.scanned_prefix,
            en.empty_skills_btn,
            en.empty_search_skills,
            en.empty_search_flags,
            en.flag_tag_mode,
            en.flag_tag_opt,
            en.modes_suffix,
            en.action_panel_title,
            en.action_insert,
            en.action_quick_insert,
            en.action_copy_only,
            en.action_open_skill_md,
            en.action_reveal_explorer,
            en.action_pin_toggle,
            en.alias_badge,
        ];
        for text in fields {
            assert!(
                text.chars().all(|c| c.is_ascii() || matches!(c, '·' | '←' | '→')),
                "Unexpected non-English text in EN UiStrings: {text}"
            );
        }
    }

    #[test]
    fn load_strips_utf8_bom() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("vimap-bom-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        let map_path = dir.join("vi-map.json");
        fs::write(&cfg_path, "{}").unwrap();
        fs::write(
            &map_path,
            "\u{feff}{\"skills\":{\"bom-skill\":\"Mô tả có BOM\"}}",
        )
        .unwrap();

        let map = ViLocaleMap::load(&cfg_path);
        assert_eq!(
            map.skill_description("bom-skill", "fallback", true),
            "Mô tả có BOM"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
