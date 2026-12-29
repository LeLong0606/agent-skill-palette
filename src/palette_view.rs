//! Raycast/Zed-style Command Palette view built with gpui-kit.
//! Supports all 105+ skills, dynamic category tabs, Back navigation, VI/EN toggle,
//! and bounded mouse-wheel + keyboard scrolling.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n_vi::ViLocaleMap;
use crate::skill_index::{FlagOption, SkillEntry, SkillIndex};
use crate::theme::{FluentPalette, UI_FONT_FAMILY};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaletteMode {
    Flags,
    Skills,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CategoryFilter {
    All,
    WithFlags,
    Named(String),
}

pub struct PaletteView {
    input_state: Entity<InputState>,
    scroll_handle: ScrollHandle,
    skills_scroll_handle: UniformListScrollHandle,
    skills: Vec<SkillEntry>,
    detected_agents: Vec<String>,
    scanned_paths: Vec<PathBuf>,
    config_path: PathBuf,
    vi_map: ViLocaleMap,
    use_vi: bool,
    is_light: bool,
    invoke_prefix: char,
    category_filter: CategoryFilter,
    current_skill: Option<SkillEntry>,
    include_skill_prefix: bool,
    mode: PaletteMode,
    selected_flags: HashSet<String>,
    cursor_idx: usize,
    on_done: Rc<dyn Fn(Option<String>, &mut Window, &mut App)>,
    on_reload: Rc<dyn Fn() -> (Vec<SkillEntry>, Vec<String>, Vec<PathBuf>)>,
    on_open_config: Rc<dyn Fn(&PathBuf)>,
    #[allow(dead_code)]
    on_quit_app: Rc<dyn Fn(&mut Window, &mut App)>,
    _subscriptions: Vec<Subscription>,
}

const MAX_CATEGORY_TABS: usize = 6;

/// Map a skill category to a distinct semantic Lucide icon and soft Fluent accent tint.
pub fn category_visual(category: &str) -> (IconName, u32) {
    match category.trim().to_ascii_lowercase().as_str() {
        "workflow" => (IconName::LayoutDashboard, 0x60a5faff),
        "engineering" => (IconName::SquareTerminal, 0x34d399ff),
        "design" => (IconName::Palette, 0xf472b6ff),
        "reasoning" => (IconName::BookOpen, 0xfbbf24ff),
        "media" => (IconName::GalleryVerticalEnd, 0xa78bfaff),
        "meta" => (IconName::Settings2, 0x38bdf8ff),
        "marketing" => (IconName::Globe, 0xfb923cff),
        "runtime" => (IconName::Cpu, 0x2dd4bfff),
        _ => (IconName::Star, 0x94a3b8ff),
    }
}

/// Build a single-row category tab list capped at `max_tabs` so it never wraps at 780px width.
fn compact_category_tabs(
    skills: &[SkillEntry],
    vi_map: &ViLocaleMap,
    use_vi: bool,
    max_tabs: usize,
) -> Vec<(CategoryFilter, String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut with_flags_count = 0usize;
    for s in skills {
        if !s.flags.is_empty() {
            with_flags_count += 1;
        }
        *counts.entry(s.category.clone()).or_insert(0) += 1;
    }

    let mut tabs = vec![
        (CategoryFilter::All, "Tất cả".to_string(), skills.len()),
        (
            CategoryFilter::WithFlags,
            "Có --mode".to_string(),
            with_flags_count,
        ),
    ];

    let remaining = max_tabs.saturating_sub(tabs.len());
    let mut cat_vec: Vec<(String, usize)> = counts.into_iter().collect();
    cat_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for (cat, count) in cat_vec.into_iter().take(remaining) {
        let label = if use_vi {
            vi_map.translate_category(&cat)
        } else {
            cat.clone()
        };
        tabs.push((CategoryFilter::Named(cat), label, count));
    }
    tabs
}

fn toggle_flag_in_set(
    selected_flags: &mut HashSet<String>,
    all_flags: &[FlagOption],
    opt: &FlagOption,
) {
    if selected_flags.contains(&opt.flag) {
        selected_flags.remove(&opt.flag);
        return;
    }
    if let Some(gid) = &opt.group_id {
        for other in all_flags {
            if other.group_id.as_ref() == Some(gid) {
                selected_flags.remove(&other.flag);
            }
        }
    }
    selected_flags.insert(opt.flag.clone());
}

fn format_flag_insert_string(
    prefix: char,
    skill_name: &str,
    all_flags: &[FlagOption],
    filtered_flags: &[FlagOption],
    selected_flags: &HashSet<String>,
    cursor_idx: usize,
    include_skill_prefix: bool,
) -> String {
    let chosen: Vec<&FlagOption> = all_flags
        .iter()
        .filter(|f| selected_flags.contains(&f.flag))
        .collect();

    if chosen.is_empty() {
        if let Some(item) = filtered_flags.get(cursor_idx) {
            let mut out = item.insert_text.clone();
            if !out.ends_with(' ') {
                out.push(' ');
            }
            return if include_skill_prefix {
                format!("{prefix}{skill_name} {out}")
            } else {
                out
            };
        }
        return if include_skill_prefix {
            format!("{prefix}{skill_name} ")
        } else {
            String::new()
        };
    }

    let mut flags_str = chosen
        .iter()
        .map(|c| c.insert_text.trim_end())
        .collect::<Vec<_>>()
        .join(" ");
    if !flags_str.is_empty() {
        flags_str.push(' ');
    }

    if include_skill_prefix {
        format!("{prefix}{skill_name} {flags_str}")
    } else {
        flags_str
    }
}

impl PaletteView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        initial_skill: Option<String>,
        invoke_prefix: char,
        index: &mut SkillIndex,
        config_path: PathBuf,
        vi_map: ViLocaleMap,
        use_vi: bool,
        is_light: bool,
        on_done: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
        on_reload: impl Fn() -> (Vec<SkillEntry>, Vec<String>, Vec<PathBuf>) + 'static,
        on_open_config: impl Fn(&PathBuf) + 'static,
        on_quit_app: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let skills = index.list_skills();
        let detected_agents = index.detected_agents().to_vec();
        let scanned_paths = index.scanned_paths().to_vec();

        let current_skill = initial_skill
            .as_deref()
            .and_then(|name| skills.iter().find(|s| s.name == name).cloned());

        let include_skill_prefix = current_skill.is_none();
        let mode = if current_skill.is_some() {
            PaletteMode::Flags
        } else {
            PaletteMode::Skills
        };

        let input_state = cx.new(|cx| {
            let st =
                InputState::new(window, cx).placeholder("Gõ để tìm skill, mô tả hoặc --flag...");
            st.focus(window, cx);
            st
        });

        let _subscriptions = vec![cx.subscribe_in(&input_state, window, {
            move |this, _, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.cursor_idx = 0;
                    this.reset_active_scroll();
                    cx.notify();
                }
            }
        })];

        Self {
            input_state,
            scroll_handle: ScrollHandle::new(),
            skills_scroll_handle: UniformListScrollHandle::new(),
            skills,
            detected_agents,
            scanned_paths,
            config_path,
            vi_map,
            use_vi,
            is_light,
            invoke_prefix: if invoke_prefix == '$' { '$' } else { '/' },
            category_filter: CategoryFilter::All,
            current_skill,
            include_skill_prefix,
            mode,
            selected_flags: HashSet::new(),
            cursor_idx: 0,
            on_done: Rc::new(on_done),
            on_reload: Rc::new(on_reload),
            on_open_config: Rc::new(on_open_config),
            on_quit_app: Rc::new(on_quit_app),
            _subscriptions,
        }
    }

    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input_state.update(cx, |st, cx| st.focus(window, cx));
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.is_light = !self.is_light;
        Theme::change(
            if self.is_light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            None,
            cx,
        );
        crate::config::save_theme(&self.config_path, self.is_light);
        cx.notify();
    }

    fn query(&self, cx: &App) -> String {
        self.input_state.read(cx).value().trim().to_ascii_lowercase()
    }

    fn category_tabs(&self) -> Vec<(CategoryFilter, String, usize)> {
        compact_category_tabs(&self.skills, &self.vi_map, self.use_vi, MAX_CATEGORY_TABS)
    }

    fn filtered_flags(&self, cx: &App) -> Vec<FlagOption> {
        let Some(skill) = &self.current_skill else {
            return Vec::new();
        };
        let q = self.query(cx);
        let skill_name = skill.name.as_str();
        skill
            .flags
            .iter()
            .filter(|f| {
                if q.is_empty() {
                    return true;
                }
                let vi_desc = self
                    .vi_map
                    .flag_description(skill_name, &f.flag, &f.description, self.use_vi)
                    .to_ascii_lowercase();
                f.flag.to_ascii_lowercase().contains(&q)
                    || f.description.to_ascii_lowercase().contains(&q)
                    || vi_desc.contains(&q)
            })
            .cloned()
            .collect()
    }

    fn filtered_skill_indices(&self, cx: &App) -> Vec<usize> {
        let q = self.query(cx);
        self.skills
            .iter()
            .enumerate()
            .filter(|(_, s)| match &self.category_filter {
                CategoryFilter::All => true,
                CategoryFilter::WithFlags => !s.flags.is_empty(),
                CategoryFilter::Named(cat) => s.category == *cat,
            })
            .filter(|(_, s)| {
                if q.is_empty() {
                    return true;
                }
                let vi_desc = self
                    .vi_map
                    .skill_description(&s.name, &s.description, self.use_vi)
                    .to_ascii_lowercase();
                s.name.to_ascii_lowercase().contains(&q)
                    || s.category.to_ascii_lowercase().contains(&q)
                    || s.description.to_ascii_lowercase().contains(&q)
                    || vi_desc.contains(&q)
                    || s.flags
                        .iter()
                        .any(|f| f.flag.to_ascii_lowercase().contains(&q))
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    fn reset_active_scroll(&self) {
        if self.mode == PaletteMode::Skills {
            self.skills_scroll_handle
                .scroll_to_item(0, ScrollStrategy::Top);
        } else {
            self.scroll_handle.scroll_to_item(0);
        }
    }

    fn scroll_cursor_into_view(&self, cx: &App) {
        if self.mode == PaletteMode::Skills {
            self.skills_scroll_handle
                .scroll_to_item(self.cursor_idx, ScrollStrategy::Nearest);
            return;
        }
        let flags = self.filtered_flags(cx);
        let mut child_idx = 0usize;
        let mut last_was_group: Option<bool> = None;
        for (idx, opt) in flags.iter().enumerate() {
            let is_group = opt.group_id.is_some();
            if last_was_group != Some(is_group) {
                last_was_group = Some(is_group);
                child_idx += 1;
            }
            if idx == self.cursor_idx {
                self.scroll_handle.scroll_to_item(child_idx);
                return;
            }
            child_idx += 1;
        }
    }

    fn go_back_to_skills(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = PaletteMode::Skills;
        self.current_skill = None;
        self.include_skill_prefix = true;
        self.selected_flags.clear();
        self.cursor_idx = 0;
        self.reset_active_scroll();
        self.input_state
            .update(cx, |st, cx| st.set_value("", window, cx));
        cx.notify();
    }

    fn enter_skill(&mut self, sk: SkillEntry, window: &mut Window, cx: &mut Context<Self>) {
        if sk.flags.is_empty() {
            let cb = self.on_done.clone();
            cb(Some(format!("{}{} ", self.invoke_prefix, sk.name)), window, cx);
            return;
        }
        self.current_skill = Some(sk);
        self.include_skill_prefix = true;
        self.selected_flags.clear();
        self.mode = PaletteMode::Flags;
        self.cursor_idx = 0;
        self.scroll_handle.scroll_to_item(0);
        self.input_state
            .update(cx, |st, cx| st.set_value("", window, cx));
        cx.notify();
    }

    fn toggle_flag(&mut self, opt: &FlagOption) {
        let all_flags = self
            .current_skill
            .as_ref()
            .map(|s| s.flags.as_slice())
            .unwrap_or(&[]);
        toggle_flag_in_set(&mut self.selected_flags, all_flags, opt);
    }

    fn build_insert_string(&self, cx: &App) -> String {
        if self.mode == PaletteMode::Skills {
            let list = self.filtered_skill_indices(cx);
            if let Some(&skill_idx) = list.get(self.cursor_idx) {
                return format!("{}{} ", self.invoke_prefix, self.skills[skill_idx].name);
            }
            return String::new();
        }

        let Some(skill) = &self.current_skill else {
            return String::new();
        };

        let filtered = self.filtered_flags(cx);
        format_flag_insert_string(
            self.invoke_prefix,
            &skill.name,
            &skill.flags,
            &filtered,
            &self.selected_flags,
            self.cursor_idx,
            self.include_skill_prefix,
        )
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == PaletteMode::Skills {
            let list = self.filtered_skill_indices(cx);
            if let Some(&skill_idx) = list.get(self.cursor_idx) {
                let sk = self.skills[skill_idx].clone();
                self.enter_skill(sk, window, cx);
            }
            return;
        }

        let result = self.build_insert_string(cx);
        let cb = self.on_done.clone();
        cb(
            if result.is_empty() {
                None
            } else {
                Some(result)
            },
            window,
            cx,
        );
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = match self.mode {
            PaletteMode::Flags => self.filtered_flags(cx).len(),
            PaletteMode::Skills => self.filtered_skill_indices(cx).len(),
        };
        if total == 0 {
            return;
        }
        let next = (self.cursor_idx as isize + delta).rem_euclid(total as isize) as usize;
        self.cursor_idx = next;
        self.scroll_cursor_into_view(cx);
        cx.notify();
    }

    fn jump_cursor(&mut self, to_end: bool, cx: &mut Context<Self>) {
        let total = match self.mode {
            PaletteMode::Flags => self.filtered_flags(cx).len(),
            PaletteMode::Skills => self.filtered_skill_indices(cx).len(),
        };
        if total == 0 {
            return;
        }
        self.cursor_idx = if to_end { total - 1 } else { 0 };
        self.scroll_cursor_into_view(cx);
        cx.notify();
    }

    fn cycle_category(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.mode != PaletteMode::Skills {
            return;
        }
        let tabs = self.category_tabs();
        if tabs.is_empty() {
            return;
        }
        let cur = tabs
            .iter()
            .position(|(f, _, _)| *f == self.category_filter)
            .unwrap_or(0);
        let next = (cur as isize + delta).rem_euclid(tabs.len() as isize) as usize;
        self.category_filter = tabs[next].0.clone();
        self.cursor_idx = 0;
        self.reset_active_scroll();
        cx.notify();
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        match key {
            "escape" => {
                cx.stop_propagation();
                if !self.query(cx).is_empty() {
                    self.cursor_idx = 0;
                    self.reset_active_scroll();
                    self.input_state
                        .update(cx, |st, cx| st.set_value("", window, cx));
                    cx.notify();
                } else {
                    let cb = self.on_done.clone();
                    cb(None, window, cx);
                }
            }
            "enter" if mods.control && self.mode == PaletteMode::Skills => {
                cx.stop_propagation();
                let list = self.filtered_skill_indices(cx);
                if let Some(&skill_idx) = list.get(self.cursor_idx) {
                    let cmd = format!("{}{} ", self.invoke_prefix, self.skills[skill_idx].name);
                    let cb = self.on_done.clone();
                    cb(Some(cmd), window, cx);
                }
            }
            "enter" => {
                cx.stop_propagation();
                self.confirm(window, cx);
            }
            "up" => {
                cx.stop_propagation();
                self.move_cursor(-1, cx);
            }
            "down" => {
                cx.stop_propagation();
                self.move_cursor(1, cx);
            }
            "pageup" => {
                cx.stop_propagation();
                self.move_cursor(-6, cx);
            }
            "pagedown" => {
                cx.stop_propagation();
                self.move_cursor(6, cx);
            }
            "home" if mods.control => {
                cx.stop_propagation();
                self.jump_cursor(false, cx);
            }
            "end" if mods.control => {
                cx.stop_propagation();
                self.jump_cursor(true, cx);
            }
            "tab" if self.mode == PaletteMode::Skills => {
                cx.stop_propagation();
                self.cycle_category(if mods.shift { -1 } else { 1 }, cx);
            }
            "left" if self.mode == PaletteMode::Flags && mods.alt => {
                cx.stop_propagation();
                self.go_back_to_skills(window, cx);
            }
            "space" if self.mode == PaletteMode::Flags => {
                cx.stop_propagation();
                let flags = self.filtered_flags(cx);
                if let Some(opt) = flags.get(self.cursor_idx) {
                    self.toggle_flag(opt);
                    cx.notify();
                }
            }
            "backspace" if self.mode == PaletteMode::Flags => {
                if self.query(cx).is_empty() {
                    cx.stop_propagation();
                    self.go_back_to_skills(window, cx);
                }
            }
            "/" if mods.control => {
                cx.stop_propagation();
                self.invoke_prefix = if self.invoke_prefix == '/' { '$' } else { '/' };
                crate::config::save_invoke_prefix(&self.config_path, self.invoke_prefix);
                cx.notify();
            }
            "l" if mods.control => {
                cx.stop_propagation();
                self.use_vi = !self.use_vi;
                crate::config::save_language(&self.config_path, self.use_vi);
                cx.notify();
            }
            "t" if mods.control => {
                cx.stop_propagation();
                self.toggle_theme(cx);
            }
            "," if mods.control => {
                cx.stop_propagation();
                (self.on_open_config)(&self.config_path);
            }
            "f5" => {
                cx.stop_propagation();
                let (skills, agents, paths) = (self.on_reload)();
                self.skills = skills;
                self.detected_agents = agents;
                self.scanned_paths = paths;
                if let Some(cur) = &self.current_skill {
                    self.current_skill = self.skills.iter().find(|s| s.name == cur.name).cloned();
                }
                self.cursor_idx = 0;
                self.reset_active_scroll();
                cx.notify();
            }
            _ => {}
        }
    }
}

impl Render for PaletteView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = FluentPalette::for_mode(self.is_light);
        let status_text = if self.detected_agents.is_empty() {
            format!("{} skills", self.skills.len())
        } else {
            format!(
                "{} skills · {}",
                self.skills.len(),
                self.detected_agents.join(" + ")
            )
        };

        let preview = self.build_insert_string(cx);

        let category_bar: Option<AnyElement> =
            if self.mode == PaletteMode::Skills && !self.skills.is_empty() {
                let tabs = self.category_tabs();
                let mut bar = h_flex()
                    .flex_shrink_0()
                    .bg(palette.header_surface())
                    .px_3()
                    .py_1p5()
                    .border_b_1()
                    .border_color(palette.border_hairline())
                    .gap_1()
                    .overflow_hidden()
                    .items_center();

                for (idx, (filter, label, count)) in tabs.into_iter().enumerate() {
                    let active = self.category_filter == filter;
                    bar = bar.child(
                        div()
                            .id(("cat-tab", idx))
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1()
                            .rounded_md()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .bg(if active {
                                palette.accent_muted()
                            } else {
                                rgba(0)
                            })
                            .border_b_2()
                            .border_color(if active {
                                palette.accent()
                            } else {
                                rgba(0)
                            })
                            .text_color(if active {
                                palette.accent()
                            } else {
                                palette.text_muted()
                            })
                            .hover(|s| {
                                s.bg(palette.row_hover())
                                    .text_color(palette.text_primary())
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.category_filter = filter.clone();
                                this.cursor_idx = 0;
                                this.reset_active_scroll();
                                cx.notify();
                            }))
                            .child(format!("{label} ({count})")),
                    );
                }
                Some(bar.into_any_element())
            } else {
                None
            };

        let body_content: AnyElement = if self.skills.is_empty() {
            let paths_txt = if self.scanned_paths.is_empty() {
                "Chưa tìm thấy thư mục skill nào trong %USERPROFILE%.".to_string()
            } else {
                format!(
                    "Đã quét: {}",
                    self.scanned_paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" | ")
                )
            };
            let cfg_path = self.config_path.clone();
            let on_open_cfg = self.on_open_config.clone();

            v_flex()
                .flex_1()
                .bg(palette.card_surface())
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary())
                        .child("Chưa tìm thấy skill (SKILL.md) nào trên máy"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_muted())
                        .child(paths_txt),
                )
                .child(
                    div()
                        .id("open-cfg-btn")
                        .px_3()
                        .py_1p5()
                        .rounded_md()
                        .bg(palette.accent_solid())
                        .text_color(palette.on_accent())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .on_click(move |_, _, _| {
                            on_open_cfg(&cfg_path);
                        })
                        .child("Mở config.json để thêm thư mục"),
                )
                .into_any_element()
        } else if self.mode == PaletteMode::Flags {
            let skill_name = self
                .current_skill
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_default();
            let flags = self.filtered_flags(cx);
            let total = flags.len();
            let active_idx = if total > 0 {
                self.cursor_idx.min(total - 1)
            } else {
                0
            };

            let mut list_col = v_flex()
                .id("palette-flags-list")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll_handle)
                .p_2()
                .pr_4()
                .gap_1();

            let mut last_was_group: Option<bool> = None;

            for (idx, opt) in flags.iter().enumerate() {
                let is_group = opt.group_id.is_some();
                if last_was_group != Some(is_group) {
                    last_was_group = Some(is_group);
                    let section_lbl = if is_group {
                        "MODE CHÍNH · Chọn 1"
                    } else {
                        "TÙY CHỌN BỔ TRỢ · Space chọn nhiều"
                    };
                    list_col = list_col.child(
                        div()
                            .px_2()
                            .pt_2()
                            .pb_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_muted())
                            .child(section_lbl),
                    );
                }

                let checked = self.selected_flags.contains(&opt.flag);
                let is_cursor = idx == active_idx;
                let row_bg = if is_cursor {
                    palette.row_active_bg()
                } else {
                    rgba(0)
                };

                let indicator: AnyElement = if is_group {
                    div()
                        .w(px(16.))
                        .h(px(16.))
                        .rounded_full()
                        .border_1()
                        .border_color(if checked {
                            palette.accent()
                        } else {
                            palette.border_hairline()
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |this| {
                            this.child(
                                div()
                                    .w(px(8.))
                                    .h(px(8.))
                                    .rounded_full()
                                    .bg(palette.accent()),
                            )
                        })
                        .into_any_element()
                } else {
                    div()
                        .w(px(16.))
                        .h(px(16.))
                        .rounded_sm()
                        .border_1()
                        .border_color(if checked {
                            palette.accent()
                        } else {
                            palette.border_hairline()
                        })
                        .bg(if checked {
                            palette.accent_solid()
                        } else {
                            rgba(0)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |this| {
                            this.child(
                                Icon::new(IconName::Check)
                                    .xsmall()
                                    .text_color(palette.on_accent()),
                            )
                        })
                        .into_any_element()
                };

                let tag_el = if is_group {
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(palette.accent_muted())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.accent())
                        .child("mode")
                } else {
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(palette.pill_bg())
                        .text_xs()
                        .text_color(palette.text_secondary())
                        .child("flag")
                };

                let desc = self.vi_map.flag_description(
                    &skill_name,
                    &opt.flag,
                    &opt.description,
                    self.use_vi,
                );

                let opt_clone = opt.clone();
                list_col = list_col.child(
                    h_flex()
                        .id(("flag-row", idx))
                        .px_2()
                        .py_2()
                        .rounded_lg()
                        .bg(row_bg)
                        .hover(|s| s.bg(palette.row_hover()))
                        .gap_3()
                        .items_center()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cursor_idx = idx;
                            this.toggle_flag(&opt_clone);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(18.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(if is_cursor {
                                    palette.accent()
                                } else {
                                    rgba(0)
                                }),
                        )
                        .child(indicator)
                        .child(
                            div()
                                .w(px(165.))
                                .flex_shrink_0()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary())
                                .child(opt.flag.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(palette.text_muted())
                                .truncate()
                                .child(desc),
                        )
                        .child(tag_el),
                );
            }

            if flags.is_empty() {
                list_col = list_col.child(
                    div()
                        .p_6()
                        .text_xs()
                        .text_color(palette.text_muted())
                        .child("Không có cờ nào khớp từ khóa tìm kiếm."),
                );
            }

            let active_flag = flags.get(active_idx).cloned();
            let flag_preview_panel: AnyElement = if let Some(opt) = active_flag {
                let is_group = opt.group_id.is_some();
                let desc = self.vi_map.flag_description(
                    &skill_name,
                    &opt.flag,
                    &opt.description,
                    self.use_vi,
                );
                let kind_label = if is_group {
                    "Mode chính · Chọn 1"
                } else {
                    "Tùy chọn bổ trợ · Space chọn nhiều"
                };
                let cmd_preview = format_flag_insert_string(
                    self.invoke_prefix,
                    &skill_name,
                    self.current_skill
                        .as_ref()
                        .map(|s| s.flags.as_slice())
                        .unwrap_or(&[]),
                    &flags,
                    &self.selected_flags,
                    active_idx,
                    self.include_skill_prefix,
                );

                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_hidden()
                    .bg(palette.preview_surface())
                    .p_4()
                    .gap_3()
                    .justify_between()
                    .child(
                        v_flex()
                            .min_w(px(0.))
                            .w_full()
                            .gap_3()
                            .child(
                                h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_primary())
                                            .truncate()
                                            .child(opt.flag.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(if is_group {
                                                palette.accent_muted()
                                            } else {
                                                palette.pill_bg()
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if is_group {
                                                palette.accent()
                                            } else {
                                                palette.text_secondary()
                                            })
                                            .child(if is_group { "mode" } else { "flag" }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_muted())
                                    .child(kind_label),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .w_full()
                                    .text_xs()
                                    .text_color(palette.text_secondary())
                                    .child(if desc.is_empty() {
                                        "Không có mô tả chi tiết cho cờ này.".to_string()
                                    } else {
                                        desc
                                    }),
                            )
                            .child(
                                v_flex()
                                    .p_2p5()
                                    .rounded_lg()
                                    .bg(palette.card_surface())
                                    .border_1()
                                    .border_color(palette.border_hairline())
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.text_muted())
                                            .child("Lệnh đầy đủ sẽ chèn"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.accent())
                                            .child(if cmd_preview.is_empty() {
                                                "(trống)".to_string()
                                            } else {
                                                cmd_preview
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child("Space chọn/bỏ · Enter xác nhận chèn · Esc quay lại"),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .flex_1()
                    .h_full()
                    .bg(palette.preview_surface())
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child("Chọn một cờ để xem chi tiết."),
                    )
                    .into_any_element()
            };

            h_flex()
                .flex_1()
                .min_h(px(320.))
                .w_full()
                .child(
                    div()
                        .relative()
                        .w(px(400.))
                        .flex_shrink_0()
                        .h_full()
                        .bg(palette.card_surface())
                        .border_r_1()
                        .border_color(palette.border_hairline())
                        .child(list_col)
                        .child(Scrollbar::vertical(&self.scroll_handle)),
                )
                .child(flag_preview_panel)
                .into_any_element()
        } else {
            let indices = Rc::new(self.filtered_skill_indices(cx));
            let total = indices.len();
            let active_idx = if total > 0 {
                self.cursor_idx.min(total - 1)
            } else {
                0
            };

            let main_list: AnyElement = if total == 0 {
                div()
                    .p_6()
                    .text_xs()
                    .text_color(palette.text_muted())
                    .child("Không có skill nào khớp từ khóa tìm kiếm.")
                    .into_any_element()
            } else {
                let indices_for_list = indices.clone();
                uniform_list(
                    "palette-skills-list",
                    total,
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        let palette = FluentPalette::for_mode(this.is_light);
                        range
                            .map(|idx| {
                                let sk = &this.skills[indices_for_list[idx]];
                                let is_cursor = idx == active_idx;
                                let row_bg = if is_cursor {
                                    palette.row_active_bg()
                                } else {
                                    rgba(0)
                                };
                                let cat_label = if this.use_vi {
                                    this.vi_map.translate_category(&sk.category)
                                } else {
                                    sk.category.clone()
                                };
                                let (cat_icon, cat_tint) = category_visual(&sk.category);
                                let has_flags = !sk.flags.is_empty();
                                let right_pill = if has_flags {
                                    format!("{} modes", sk.flags.len())
                                } else {
                                    cat_label
                                };
                                let sk_clone = sk.clone();

                                div()
                                    .pb_0p5()
                                    .child(
                                        h_flex()
                                            .id(("skill-row", idx))
                                            .h(px(38.))
                                            .px_2()
                                            .rounded_lg()
                                            .bg(row_bg)
                                            .hover(|s| s.bg(palette.row_hover()))
                                            .gap_2p5()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.cursor_idx = idx;
                                                this.enter_skill(sk_clone.clone(), window, cx);
                                            }))
                                            .child(
                                                div()
                                                    .w(px(3.))
                                                    .h(px(18.))
                                                    .rounded_full()
                                                    .flex_shrink_0()
                                                    .bg(if is_cursor {
                                                        palette.accent()
                                                    } else {
                                                        rgba(0)
                                                    }),
                                            )
                                            .child(
                                                Icon::new(cat_icon)
                                                    .small()
                                                    .text_color(if is_cursor {
                                                        palette.accent()
                                                    } else {
                                                        rgba(cat_tint)
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.))
                                                    .truncate()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.text_primary())
                                                    .child(format!("{}{}", this.invoke_prefix, sk.name)),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded_sm()
                                                    .bg(if has_flags {
                                                        palette.accent_muted()
                                                    } else {
                                                        palette.pill_bg()
                                                    })
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(if has_flags {
                                                        palette.accent()
                                                    } else {
                                                        palette.text_secondary()
                                                    })
                                                    .child(right_pill),
                                            )
                                            .child(
                                                div()
                                                    .w(px(14.))
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .when(has_flags, |this| {
                                                        this.child(
                                                            Icon::new(IconName::ChevronRight)
                                                                .xsmall()
                                                                .text_color(palette.text_muted()),
                                                        )
                                                    }),
                                            ),
                                    )
                            })
                            .collect()
                    }),
                )
                .size_full()
                .track_scroll(&self.skills_scroll_handle)
                .p_2()
                .pr_4()
                .into_any_element()
            };

            let active_skill = indices.get(active_idx).and_then(|&i| self.skills.get(i));
            let preview_pane: AnyElement = if let Some(sk) = active_skill {
                let (cat_icon, cat_tint) = category_visual(&sk.category);
                let cat_label = if self.use_vi {
                    self.vi_map.translate_category(&sk.category)
                } else {
                    sk.category.clone()
                };
                let full_desc =
                    self.vi_map
                        .skill_description(&sk.name, &sk.description, self.use_vi);
                let cmd_text = format!("{}{}", self.invoke_prefix, sk.name);

                let mut top_section = v_flex()
                    .min_w(px(0.))
                    .w_full()
                    .gap_3()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2p5()
                                    .min_w(px(0.))
                                    .flex_1()
                                    .child(
                                        div()
                                            .w(px(28.))
                                            .h(px(28.))
                                            .rounded_lg()
                                            .bg(palette.accent_muted())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .child(
                                                Icon::new(cat_icon)
                                                    .small()
                                                    .text_color(rgba(cat_tint)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.text_primary())
                                            .truncate()
                                            .child(cmd_text.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(palette.pill_bg())
                                    .text_xs()
                                    .text_color(palette.text_secondary())
                                    .child(cat_label),
                            ),
                    )
                    .child(
                        div()
                            .min_w(px(0.))
                            .w_full()
                            .text_xs()
                            .text_color(palette.text_secondary())
                            .child(if full_desc.is_empty() {
                                "Không có mô tả chi tiết cho skill này.".to_string()
                            } else {
                                full_desc
                            }),
                    )
                    .child(
                        v_flex()
                            .min_w(px(0.))
                            .w_full()
                            .p_2p5()
                            .rounded_lg()
                            .bg(palette.card_surface())
                            .border_1()
                            .border_color(palette.border_hairline())
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_muted())
                                    .child("Lệnh sẽ chèn"),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .w_full()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.accent())
                                    .child(cmd_text),
                            ),
                    );

                if !sk.flags.is_empty() {
                    let mut chips = h_flex().flex_wrap().gap_1p5();
                    for flag in sk.flags.iter().take(10) {
                        chips = chips.child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(palette.pill_bg())
                                .border_1()
                                .border_color(palette.border_hairline())
                                .text_xs()
                                .text_color(palette.text_secondary())
                                .child(flag.flag.clone()),
                        );
                    }
                    if sk.flags.len() > 10 {
                        chips = chips.child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(palette.accent_muted())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.accent())
                                .child(format!("+{}", sk.flags.len() - 10)),
                        );
                    }
                    top_section = top_section.child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_muted())
                                    .child(format!("Tùy chọn hỗ trợ ({})", sk.flags.len())),
                            )
                            .child(chips),
                    );
                }

                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_hidden()
                    .bg(palette.preview_surface())
                    .p_4()
                    .gap_3()
                    .justify_between()
                    .child(top_section)
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child(if sk.flags.is_empty() {
                                "Enter hoặc Ctrl+Enter để chèn ngay"
                            } else {
                                "Enter để chọn mode · Ctrl+Enter chèn nhanh"
                            }),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .flex_1()
                    .h_full()
                    .bg(palette.preview_surface())
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child("Chọn một skill để xem chi tiết."),
                    )
                    .into_any_element()
            };

            h_flex()
                .flex_1()
                .min_h(px(320.))
                .w_full()
                .child(
                    div()
                        .relative()
                        .w(px(400.))
                        .flex_shrink_0()
                        .h_full()
                        .bg(palette.card_surface())
                        .border_r_1()
                        .border_color(palette.border_hairline())
                        .child(main_list)
                        .child(Scrollbar::vertical(&self.skills_scroll_handle)),
                )
                .child(preview_pane)
                .into_any_element()
        };

        v_flex()
            .id("palette-root")
            .size_full()
            .font_family(UI_FONT_FAMILY)
            .bg(palette.backdrop_surface())
            .border_1()
            .border_color(palette.outer_border())
            .rounded_lg()
            .overflow_hidden()
            .capture_key_down(cx.listener(Self::on_key_down))
            // Top 1px glass specular rim
            .child(div().h(px(1.)).w_full().bg(palette.top_specular()))
            // Unified Spotlight/Raycast Search Header
            .child(
                h_flex()
                    .bg(palette.header_surface())
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(palette.border_hairline())
                    .gap_2()
                    .items_center()
                    .when(self.mode == PaletteMode::Flags, |this| {
                        this.child(
                            h_flex()
                                .id("back-btn")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(palette.pill_bg())
                                .hover(|s| s.bg(palette.row_hover()))
                                .gap_1()
                                .items_center()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.go_back_to_skills(window, cx);
                                }))
                                .child(
                                    Icon::new(IconName::ChevronLeft)
                                        .xsmall()
                                        .text_color(palette.text_primary()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_primary())
                                        .child("Quay lại"),
                                ),
                        )
                    })
                    .child(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(palette.text_muted()),
                    )
                    .when(
                        self.mode == PaletteMode::Flags && self.current_skill.is_some(),
                        |this| {
                            let name = self
                                .current_skill
                                .as_ref()
                                .map(|s| format!("{}{}", self.invoke_prefix, s.name))
                                .unwrap_or_default();
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(palette.accent_muted())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.accent())
                                    .child(name),
                            )
                        },
                    )
                    .child(
                        div().flex_1().child(
                            Input::new(&self.input_state)
                                .appearance(false)
                                .cleanable(true),
                        ),
                    )
                    .child(
                        div()
                            .id("prefix-toggle-btn")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(palette.pill_bg())
                            .hover(|s| s.bg(palette.row_hover()))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if self.invoke_prefix == '$' {
                                palette.accent()
                            } else {
                                palette.text_secondary()
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.invoke_prefix =
                                    if this.invoke_prefix == '/' { '$' } else { '/' };
                                crate::config::save_invoke_prefix(
                                    &this.config_path,
                                    this.invoke_prefix,
                                );
                                cx.notify();
                            }))
                            .child(if self.invoke_prefix == '$' {
                                "$ Codex"
                            } else {
                                "/ Slash"
                            }),
                    )
                    .child(
                        div()
                            .id("lang-toggle-btn")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(palette.pill_bg())
                            .hover(|s| s.bg(palette.row_hover()))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.accent())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.use_vi = !this.use_vi;
                                crate::config::save_language(&this.config_path, this.use_vi);
                                cx.notify();
                            }))
                            .child(if self.use_vi { "VI" } else { "EN" }),
                    )
                    .child(
                        div()
                            .id("theme-toggle-btn")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(palette.pill_bg())
                            .hover(|s| s.bg(palette.row_hover()))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_secondary())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_theme(cx);
                            }))
                            .child(if self.is_light { "Light" } else { "Dark" }),
                    ),
            )
            // Category filter tabs (in Skill Picker mode)
            .when_some(category_bar, |this, bar| this.child(bar))
            // Bounded scrollable main list
            .child(body_content)
            // Argus-style status bar Footer
            .child(
                h_flex()
                    .px_4()
                    .py_2()
                    .bg(palette.footer_surface())
                    .border_t_1()
                    .border_color(palette.border_hairline())
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_primary())
                                    .truncate()
                                    .child(format!(
                                        "Sẽ chèn: {}",
                                        if preview.is_empty() {
                                            "(trống)"
                                        } else {
                                            preview.as_str()
                                        }
                                    )),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(palette.text_muted())
                                    .child(format!("· {status_text} · by Lê Long")),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1p5()
                            .items_center()
                            .child(Kbd::label("↑↓"))
                            .child(Kbd::label("Tab"))
                            .child(Kbd::label("Ctrl+T"))
                            .child(Kbd::label("Ctrl+/"))
                            .child(Kbd::label("Ctrl+L"))
                            .child(Kbd::label("↵"))
                            .child(Kbd::label("Esc")),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_skill(name: &str, category: &str, with_flag: bool) -> SkillEntry {
        SkillEntry {
            name: name.to_string(),
            category: category.to_string(),
            description: format!("Desc for {name}"),
            argument_hint: String::new(),
            flags: if with_flag {
                vec![FlagOption {
                    flag: "--fast".to_string(),
                    insert_text: "--fast".to_string(),
                    description: "Fast mode".to_string(),
                    group_id: Some("mode".to_string()),
                }]
            } else {
                Vec::new()
            },
            source_path: PathBuf::from(format!("{name}/SKILL.md")),
            agent_label: "Antigravity".to_string(),
        }
    }

    #[::core::prelude::v1::test]
    fn category_visual_maps_distinct_icons() {
        let categories = [
            "workflow",
            "engineering",
            "design",
            "reasoning",
            "media",
            "meta",
        ];
        let mut icon_paths = HashSet::new();
        let mut tints = HashSet::new();
        let folder_path = IconName::Folder.path();
        for cat in categories {
            let (icon, tint) = category_visual(cat);
            let path = icon.path();
            assert_ne!(path, folder_path, "{cat} must not use generic Folder icon");
            icon_paths.insert(path.to_string());
            tints.insert(tint);
        }
        assert_eq!(icon_paths.len(), categories.len());
        assert_eq!(tints.len(), categories.len());
    }

    #[::core::prelude::v1::test]
    fn compact_category_tabs_never_exceeds_single_row_budget() {
        let categories = [
            "workflow",
            "engineering",
            "design",
            "reasoning",
            "media",
            "meta",
            "marketing",
            "runtime",
            "custom",
        ];
        let skills: Vec<SkillEntry> = categories
            .iter()
            .enumerate()
            .map(|(i, c)| make_skill(&format!("ak-skill-{i}"), c, i % 2 == 0))
            .collect();
        let vi_map = ViLocaleMap::default();
        let tabs = compact_category_tabs(&skills, &vi_map, true, MAX_CATEGORY_TABS);
        assert!(
            tabs.len() <= MAX_CATEGORY_TABS,
            "expected <= {MAX_CATEGORY_TABS} tabs, got {}",
            tabs.len()
        );
        assert_eq!(tabs[0].0, CategoryFilter::All);
        assert_eq!(tabs[1].0, CategoryFilter::WithFlags);
    }

    #[::core::prelude::v1::test]
    fn flag_selection_and_insert_string_regression() {
        let flags = vec![
            FlagOption {
                flag: "--fast".to_string(),
                insert_text: "--fast".to_string(),
                description: "Fast".to_string(),
                group_id: Some("mode".to_string()),
            },
            FlagOption {
                flag: "--hard".to_string(),
                insert_text: "--hard".to_string(),
                description: "Hard".to_string(),
                group_id: Some("mode".to_string()),
            },
            FlagOption {
                flag: "--tdd".to_string(),
                insert_text: "--tdd".to_string(),
                description: "TDD".to_string(),
                group_id: None,
            },
        ];
        let mut selected = HashSet::new();
        toggle_flag_in_set(&mut selected, &flags, &flags[0]);
        toggle_flag_in_set(&mut selected, &flags, &flags[1]);
        toggle_flag_in_set(&mut selected, &flags, &flags[2]);

        // Radio group replaces --fast with --hard, while keeping multi-select --tdd.
        assert!(!selected.contains("--fast"));
        assert!(selected.contains("--hard"));
        assert!(selected.contains("--tdd"));

        let out = format_flag_insert_string('/', "ak-plan", &flags, &flags, &selected, 0, true);
        assert_eq!(out, "/ak-plan --hard --tdd ");

        let out_codex =
            format_flag_insert_string('$', "ak-plan", &flags, &flags, &selected, 0, true);
        assert_eq!(out_codex, "$ak-plan --hard --tdd ");
    }
}
