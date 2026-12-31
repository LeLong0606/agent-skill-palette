//! Raycast/Zed-style Command Palette view built with gpui-kit.
//! Supports all 105+ skills, dynamic category tabs, Back navigation, VI/EN toggle,
//! and bounded mouse-wheel + keyboard scrolling.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::config::{SharedStateStore, StateStore, now_unix_secs};
use crate::fuzzy::fuzzy_score;
use crate::i18n_vi::{UiStrings, ViLocaleMap};
use crate::skill_index::{FlagOption, IndexedSnapshot, SearchMeta, SkillEntry, SkillIndex};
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum DisplayEntry {
    Alias { name: String, command: String },
    Skill(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertPayload {
    pub text: String,
    pub cursor_left_steps: usize,
    pub skill_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UiSyncConfig {
    pub vi_map: Arc<ViLocaleMap>,
    pub vi_map_gen: u64,
    pub aliases: Arc<HashMap<String, String>>,
    pub aliases_gen: u64,
    pub track_frecency: bool,
    pub invoke_prefix: char,
    pub use_vi: bool,
    pub is_light: bool,
    pub cursor_between_skill_and_flags: bool,
}

pub type ReloadSnapshot = (Arc<IndexedSnapshot>, UiSyncConfig, Arc<StateStore>, u64);

#[derive(Debug, Clone, PartialEq, Eq)]
struct EntriesCacheKey {
    snapshot_gen: u64,
    state_gen: u64,
    aliases_gen: u64,
    vi_map_gen: u64,
    category_filter: CategoryFilter,
    query: String,
    use_vi: bool,
    track_frecency: bool,
    time_bucket_60s: u64,
}

#[derive(Default)]
struct RenderFilterCache {
    vi_desc_key: (u64, u64),
    vi_desc_lc: Vec<String>,
    entries_key: Option<EntriesCacheKey>,
    entries: Rc<Vec<DisplayEntry>>,
    tabs_key: Option<(u64, u64, bool)>,
    tabs: Rc<Vec<(CategoryFilter, String, usize)>>,
    flags_key: Option<(String, String, u64, u64, bool)>,
    flags: Rc<Vec<FlagOption>>,
}

type DoneCallback = Rc<dyn Fn(Option<InsertPayload>, &mut Window, &mut App)>;
type QuitCallback = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct PaletteView {
    input_state: Entity<InputState>,
    scroll_handle: ScrollHandle,
    skills_scroll_handle: UniformListScrollHandle,
    snapshot: Arc<IndexedSnapshot>,
    config_path: PathBuf,
    shared_state: SharedStateStore,
    state_snapshot: Arc<StateStore>,
    state_gen: u64,
    track_frecency: bool,
    aliases: Arc<HashMap<String, String>>,
    aliases_gen: u64,
    vi_map: Arc<ViLocaleMap>,
    vi_map_gen: u64,
    use_vi: bool,
    is_light: bool,
    cursor_between_skill_and_flags: bool,
    invoke_prefix: char,
    category_filter: CategoryFilter,
    current_skill: Option<SkillEntry>,
    include_skill_prefix: bool,
    mode: PaletteMode,
    selected_flags: HashSet<String>,
    flag_choices: HashMap<String, String>,
    cursor_idx: usize,
    show_actions: bool,
    action_cursor: usize,
    active_flag: Option<Rc<Cell<bool>>>,
    was_active_since_open: bool,
    filter_cache: RefCell<RenderFilterCache>,
    on_done: DoneCallback,
    on_reload: Rc<dyn Fn() -> ReloadSnapshot>,
    on_open_config: Rc<dyn Fn(&PathBuf)>,
    #[allow(dead_code)]
    on_quit_app: QuitCallback,
    _subscriptions: Vec<Subscription>,
}

impl Drop for PaletteView {
    fn drop(&mut self) {
        if let Some(flag) = &self.active_flag {
            flag.set(false);
        }
    }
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

    let ui = UiStrings::for_lang(use_vi);
    let mut tabs = vec![
        (CategoryFilter::All, ui.tab_all.to_string(), skills.len()),
        (
            CategoryFilter::WithFlags,
            ui.tab_with_flags.to_string(),
            with_flags_count,
        ),
    ];

    let remaining = max_tabs.saturating_sub(tabs.len());
    let mut cat_vec: Vec<(String, usize)> = counts.into_iter().collect();
    cat_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    for (cat, count) in cat_vec.into_iter().take(remaining) {
        let label = if use_vi {
            vi_map.translate_category(&cat).into_owned()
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

fn resolve_flag_text(opt: &FlagOption, flag_choices: &HashMap<String, String>) -> String {
    if opt.choices.is_empty() {
        return opt.insert_text.trim().to_string();
    }
    let val = flag_choices
        .get(&opt.flag)
        .filter(|v| opt.choices.iter().any(|c| c == *v))
        .unwrap_or(&opt.choices[0]);
    format!("{} {}", opt.flag.trim(), val)
}

#[allow(clippy::too_many_arguments)]
fn format_flag_insert_string(
    prefix: char,
    skill_name: &str,
    all_flags: &[FlagOption],
    filtered_flags: &[FlagOption],
    selected_flags: &HashSet<String>,
    flag_choices: &HashMap<String, String>,
    cursor_idx: usize,
    include_skill_prefix: bool,
    cursor_between: bool,
) -> InsertPayload {
    let chosen: Vec<&FlagOption> = all_flags
        .iter()
        .filter(|f| selected_flags.contains(&f.flag))
        .collect();

    let raw_flags = if chosen.is_empty() {
        filtered_flags
            .get(cursor_idx)
            .map(|item| resolve_flag_text(item, flag_choices))
            .unwrap_or_default()
    } else {
        chosen
            .iter()
            .map(|c| resolve_flag_text(c, flag_choices))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };

    let skill_name_opt = if include_skill_prefix {
        Some(skill_name.to_string())
    } else {
        None
    };

    if raw_flags.is_empty() {
        return InsertPayload {
            text: if include_skill_prefix {
                format!("{prefix}{skill_name} ")
            } else {
                String::new()
            },
            cursor_left_steps: 0,
            skill_name: skill_name_opt,
        };
    }

    if cursor_between {
        let text = if include_skill_prefix {
            format!("{prefix}{skill_name}  {raw_flags}")
        } else {
            format!(" {raw_flags}")
        };
        let cursor_left_steps = raw_flags.chars().count() + 1;
        InsertPayload {
            text,
            cursor_left_steps,
            skill_name: skill_name_opt,
        }
    } else {
        let text = if include_skill_prefix {
            format!("{prefix}{skill_name} {raw_flags} ")
        } else {
            format!("{raw_flags} ")
        };
        InsertPayload {
            text,
            cursor_left_steps: 0,
            skill_name: skill_name_opt,
        }
    }
}

fn split_agent_filter(q: &str) -> (Option<&str>, &str) {
    let trimmed = q.trim();
    if let Some(rest) = trimmed.strip_prefix('@') {
        if let Some((agent_tok, rem)) = rest.split_once(char::is_whitespace) {
            let af = agent_tok.trim();
            if !af.is_empty() {
                return (Some(af), rem.trim());
            }
        } else if !rest.is_empty() {
            return (Some(rest), "");
        }
    }
    (None, trimmed)
}

fn shorten_home_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    if let Ok(home) = std::env::var("USERPROFILE")
        && let Some(stripped) = s.strip_prefix(&home)
    {
        return format!("~{stripped}");
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn rank_display_entries(
    skills: &[SkillEntry],
    search_meta: Option<&[SearchMeta]>,
    vi_desc_lc: Option<&[String]>,
    aliases: &HashMap<String, String>,
    vi_map: &ViLocaleMap,
    state_snapshot: &StateStore,
    category_filter: &CategoryFilter,
    q_raw: &str,
    use_vi: bool,
    track_frecency: bool,
    now_secs: u64,
) -> Vec<DisplayEntry> {
    let (agent_filter, text_query) = split_agent_filter(q_raw);

    let mut alias_entries: Vec<(i64, String, String)> = Vec::new();
    if agent_filter.is_none() && *category_filter == CategoryFilter::All {
        for (k, cmd) in aliases {
            if text_query.is_empty() {
                alias_entries.push((0, k.clone(), cmd.clone()));
            } else if let Some(sc) = fuzzy_score(text_query, k) {
                alias_entries.push((sc * 4 + 120, k.clone(), cmd.clone()));
            } else if cmd.to_lowercase().contains(text_query) {
                alias_entries.push((10, k.clone(), cmd.clone()));
            }
        }
    }

    let mut skill_scored: Vec<(bool, i64, usize)> = Vec::with_capacity(skills.len());
    for (idx, s) in skills.iter().enumerate() {
        let cat_ok = match category_filter {
            CategoryFilter::All => true,
            CategoryFilter::WithFlags => !s.flags.is_empty(),
            CategoryFilter::Named(cat) => s.category == *cat,
        };
        if !cat_ok {
            continue;
        }
        let pre = search_meta.and_then(|m| m.get(idx));
        if let Some(af) = agent_filter {
            let matches_primary = pre
                .map(|m| m.agent_lc.contains(af))
                .unwrap_or_else(|| s.agent_label.to_lowercase().contains(af));
            let matches_also = pre
                .map(|m| m.also_in_lc.iter().any(|a| a.contains(af)))
                .unwrap_or_else(|| s.also_in.iter().any(|a| a.to_lowercase().contains(af)));
            if !matches_primary && !matches_also {
                continue;
            }
        }

        let (pinned, frec) = if track_frecency {
            state_snapshot.usage_summary(&s.name, now_secs)
        } else {
            (state_snapshot.is_pinned(&s.name), 0)
        };

        if text_query.is_empty() {
            skill_scored.push((pinned, frec, idx));
            continue;
        }

        let name_score = fuzzy_score(text_query, &s.name);
        let meta_hit = if let Some(m) = pre {
            let vi_hit = vi_desc_lc
                .and_then(|v| v.get(idx))
                .map(|vd| vd.contains(text_query))
                .unwrap_or_else(|| {
                    vi_map
                        .skill_description(&s.name, &s.description, use_vi)
                        .to_lowercase()
                        .contains(text_query)
                });
            m.cat_lc.contains(text_query)
                || m.desc_lc.contains(text_query)
                || vi_hit
                || m.flags_lc.iter().any(|f| f.contains(text_query))
        } else {
            let vi_desc = vi_map
                .skill_description(&s.name, &s.description, use_vi)
                .to_lowercase();
            s.category.to_lowercase().contains(text_query)
                || s.description.to_lowercase().contains(text_query)
                || vi_desc.contains(text_query)
                || s.flags
                    .iter()
                    .any(|f| f.flag.to_lowercase().contains(text_query))
        };

        if name_score.is_none() && !meta_hit {
            continue;
        }
        let total_score = name_score.map(|sc| sc * 4 + 100).unwrap_or(15) + frec.min(40);
        skill_scored.push((pinned, total_score, idx));
    }

    if text_query.is_empty() {
        skill_scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| skills[a.2].name.cmp(&skills[b.2].name))
        });
        alias_entries.sort_by(|a, b| a.1.cmp(&b.1));
        let mut out = Vec::with_capacity(skill_scored.len() + alias_entries.len());
        for (_, _, idx) in skill_scored {
            out.push(DisplayEntry::Skill(idx));
        }
        for (_, name, command) in alias_entries {
            out.push(DisplayEntry::Alias { name, command });
        }
        return out;
    }

    // Unified ranking when filtering: exact skills cleanly outrank loose alias command matches.
    enum ScoredItem {
        Alias(i64, String, String),
        Skill(bool, i64, usize),
    }
    impl ScoredItem {
        fn score(&self) -> i64 {
            match self {
                Self::Alias(s, _, _) | Self::Skill(_, s, _) => *s,
            }
        }
        fn pinned(&self) -> bool {
            match self {
                Self::Alias(_, _, _) => false,
                Self::Skill(p, _, _) => *p,
            }
        }
        fn label<'a>(&'a self, skills: &'a [SkillEntry]) -> &'a str {
            match self {
                Self::Alias(_, name, _) => name.as_str(),
                Self::Skill(_, _, idx) => skills[*idx].name.as_str(),
            }
        }
    }

    let mut combined = Vec::with_capacity(alias_entries.len() + skill_scored.len());
    for (sc, name, command) in alias_entries {
        combined.push(ScoredItem::Alias(sc, name, command));
    }
    for (pinned, sc, idx) in skill_scored {
        combined.push(ScoredItem::Skill(pinned, sc, idx));
    }
    combined.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then_with(|| b.pinned().cmp(&a.pinned()))
            .then_with(|| a.label(skills).cmp(b.label(skills)))
    });

    combined
        .into_iter()
        .map(|it| match it {
            ScoredItem::Alias(_, name, command) => DisplayEntry::Alias { name, command },
            ScoredItem::Skill(_, _, idx) => DisplayEntry::Skill(idx),
        })
        .collect()
}

impl PaletteView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        initial_skill: Option<String>,
        invoke_prefix: char,
        index: &mut SkillIndex,
        config_path: PathBuf,
        shared_state: SharedStateStore,
        track_frecency: bool,
        aliases: Arc<HashMap<String, String>>,
        aliases_gen: u64,
        vi_map: Arc<ViLocaleMap>,
        vi_map_gen: u64,
        use_vi: bool,
        is_light: bool,
        cursor_between_skill_and_flags: bool,
        active_flag: Option<Rc<Cell<bool>>>,
        on_done: impl Fn(Option<InsertPayload>, &mut Window, &mut App) + 'static,
        on_reload: impl Fn() -> ReloadSnapshot + 'static,
        on_open_config: impl Fn(&PathBuf) + 'static,
        on_quit_app: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let snapshot = index.refresh_snapshot_if_needed(false);
        let state_snapshot = shared_state.snapshot();
        let state_gen = shared_state.generation();

        let current_skill = initial_skill
            .as_deref()
            .and_then(|name| snapshot.skills.iter().find(|s| s.name == name))
            .filter(|s| !s.flags.is_empty())
            .cloned();

        let include_skill_prefix = current_skill.is_none();
        let mode = if current_skill.is_some() {
            PaletteMode::Flags
        } else {
            PaletteMode::Skills
        };

        let placeholder = UiStrings::for_lang(use_vi).search_placeholder;
        let input_state = cx.new(|cx| {
            let st = InputState::new(window, cx).placeholder(placeholder);
            st.focus(window, cx);
            st
        });

        let _subscriptions = vec![
            cx.subscribe_in(&input_state, window, {
                move |this, _, ev: &InputEvent, _window, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.cursor_idx = 0;
                        this.reset_active_scroll();
                        cx.notify();
                    }
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.was_active_since_open = true;
                } else if this.was_active_since_open
                    && this.active_flag.as_ref().is_some_and(|f| f.get())
                {
                    this.was_active_since_open = false;
                    this.finish(None, window, cx);
                }
            }),
        ];

        Self {
            input_state,
            scroll_handle: ScrollHandle::new(),
            skills_scroll_handle: UniformListScrollHandle::new(),
            snapshot,
            config_path,
            shared_state,
            state_snapshot,
            state_gen,
            track_frecency,
            aliases,
            aliases_gen,
            vi_map,
            vi_map_gen,
            use_vi,
            is_light,
            cursor_between_skill_and_flags,
            invoke_prefix: if invoke_prefix == '$' { '$' } else { '/' },
            category_filter: CategoryFilter::All,
            current_skill,
            include_skill_prefix,
            mode,
            selected_flags: HashSet::new(),
            flag_choices: HashMap::new(),
            cursor_idx: 0,
            show_actions: false,
            action_cursor: 0,
            active_flag,
            was_active_since_open: false,
            filter_cache: RefCell::new(RenderFilterCache::default()),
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

    fn invalidate_render_cache(&self) {
        let mut cache = self.filter_cache.borrow_mut();
        cache.entries_key = None;
        cache.tabs_key = None;
        cache.flags_key = None;
    }

    /// Reset entire view cleanly before `ShowWindow(SW_SHOW)` so `WM_SHOWWINDOW` never flashes stale state.
    #[allow(clippy::too_many_arguments)]
    pub fn reset_for_open(
        &mut self,
        initial_skill: Option<String>,
        invoke_prefix: char,
        snapshot: Arc<IndexedSnapshot>,
        state_snapshot: Arc<StateStore>,
        state_gen: u64,
        ui_cfg: UiSyncConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.snapshot = snapshot;
        self.state_snapshot = state_snapshot;
        self.state_gen = state_gen;
        self.vi_map = ui_cfg.vi_map;
        self.vi_map_gen = ui_cfg.vi_map_gen;
        self.aliases = ui_cfg.aliases;
        self.aliases_gen = ui_cfg.aliases_gen;
        self.track_frecency = ui_cfg.track_frecency;
        self.invoke_prefix = if invoke_prefix == '$' { '$' } else { '/' };
        self.cursor_between_skill_and_flags = ui_cfg.cursor_between_skill_and_flags;

        if self.is_light != ui_cfg.is_light {
            self.is_light = ui_cfg.is_light;
            Theme::change(
                if self.is_light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                },
                None,
                cx,
            );
        }
        if self.use_vi != ui_cfg.use_vi {
            self.use_vi = ui_cfg.use_vi;
            let placeholder = UiStrings::for_lang(self.use_vi).search_placeholder;
            self.input_state
                .update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
        }

        self.current_skill = initial_skill
            .as_deref()
            .and_then(|name| self.snapshot.skills.iter().find(|s| s.name == name))
            .filter(|s| !s.flags.is_empty())
            .cloned();
        self.include_skill_prefix = self.current_skill.is_none();
        self.mode = if self.current_skill.is_some() {
            PaletteMode::Flags
        } else {
            PaletteMode::Skills
        };
        self.category_filter = CategoryFilter::All;
        self.selected_flags.clear();
        self.flag_choices.clear();
        self.cursor_idx = 0;
        self.show_actions = false;
        self.action_cursor = 0;
        self.was_active_since_open = false;
        self.invalidate_render_cache();

        self.skills_scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        self.scroll_handle.scroll_to_item(0);
        self.input_state.update(cx, |st, cx| {
            st.set_value("", window, cx);
            st.focus(window, cx);
        });
        cx.notify();
    }

    /// Update snapshot asynchronously (watcher or background project scan) while preserving highlighted skill by name.
    pub fn apply_async_snapshot(&mut self, snapshot: Arc<IndexedSnapshot>, cx: &mut Context<Self>) {
        let prev_selected_name = self.active_skill_name(cx);
        self.snapshot = snapshot;
        self.invalidate_render_cache();

        if let Some(cur) = &self.current_skill {
            self.current_skill = self
                .snapshot
                .skills
                .iter()
                .find(|s| s.name == cur.name)
                .cloned();
            if self.mode == PaletteMode::Flags
                && self.current_skill.as_ref().is_none_or(|s| s.flags.is_empty())
            {
                self.mode = PaletteMode::Skills;
                self.include_skill_prefix = true;
                self.selected_flags.clear();
                self.cursor_idx = 0;
            }
        } else if self.mode == PaletteMode::Skills
            && let Some(name) = prev_selected_name
        {
            let entries = self.filtered_display_entries_rc(cx);
            if let Some(new_idx) = entries.iter().position(|e| {
                matches!(e, DisplayEntry::Skill(i) if self.snapshot.skills[*i].name == name)
            }) {
                self.cursor_idx = new_idx;
                self.scroll_cursor_into_view(cx);
            } else {
                self.cursor_idx = 0;
            }
        }
        cx.notify();
    }

    pub fn apply_runtime_sync(
        &mut self,
        ui_cfg: UiSyncConfig,
        state_snap: Option<(Arc<StateStore>, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vi_map = ui_cfg.vi_map;
        self.vi_map_gen = ui_cfg.vi_map_gen;
        self.aliases = ui_cfg.aliases;
        self.aliases_gen = ui_cfg.aliases_gen;
        self.track_frecency = ui_cfg.track_frecency;
        self.invoke_prefix = ui_cfg.invoke_prefix;
        self.cursor_between_skill_and_flags = ui_cfg.cursor_between_skill_and_flags;
        if let Some((st, st_gen)) = state_snap {
            self.state_snapshot = st;
            self.state_gen = st_gen;
        }
        if self.is_light != ui_cfg.is_light {
            self.is_light = ui_cfg.is_light;
            Theme::change(
                if self.is_light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                },
                None,
                cx,
            );
        }
        if self.use_vi != ui_cfg.use_vi {
            self.use_vi = ui_cfg.use_vi;
            let placeholder = UiStrings::for_lang(self.use_vi).search_placeholder;
            self.input_state
                .update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
        }
        self.invalidate_render_cache();
        cx.notify();
    }

    pub fn reset_visual_for_hide(&mut self) {
        self.show_actions = false;
        self.action_cursor = 0;
    }

    fn finish(&mut self, res: Option<InsertPayload>, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_visual_for_hide();
        let cb = self.on_done.clone();
        cb(res, window, cx);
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
        crate::config::save_theme_async(self.config_path.clone(), self.is_light);
        cx.notify();
    }

    fn toggle_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.use_vi = !self.use_vi;
        crate::config::save_language_async(self.config_path.clone(), self.use_vi);
        let placeholder = UiStrings::for_lang(self.use_vi).search_placeholder;
        self.input_state
            .update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));
        cx.notify();
    }

    fn query(&self, cx: &App) -> String {
        self.input_state.read(cx).value().trim().to_lowercase()
    }

    fn category_tabs_rc(&self) -> Rc<Vec<(CategoryFilter, String, usize)>> {
        let key = (self.snapshot.generation, self.vi_map_gen, self.use_vi);
        let mut cache = self.filter_cache.borrow_mut();
        if cache.tabs_key == Some(key) {
            return cache.tabs.clone();
        }
        let tabs = Rc::new(compact_category_tabs(
            &self.snapshot.skills,
            &self.vi_map,
            self.use_vi,
            MAX_CATEGORY_TABS,
        ));
        cache.tabs_key = Some(key);
        cache.tabs = tabs.clone();
        tabs
    }

    fn filtered_flags_rc(&self, cx: &App) -> Rc<Vec<FlagOption>> {
        let Some(skill) = &self.current_skill else {
            return Rc::new(Vec::new());
        };
        let q = self.query(cx);
        let skill_name = skill.name.as_str();
        let snap_gen = self.snapshot.generation;
        let vi_gen = self.vi_map_gen;
        let use_vi = self.use_vi;

        let mut cache = self.filter_cache.borrow_mut();
        if let Some(ref k) = cache.flags_key
            && k.0 == skill_name
            && k.1 == q
            && k.2 == snap_gen
            && k.3 == vi_gen
            && k.4 == use_vi
        {
            return Rc::clone(&cache.flags);
        }

        let filtered: Vec<FlagOption> = skill
            .flags
            .iter()
            .filter(|f| {
                if q.is_empty() {
                    return true;
                }
                let vi_desc = self
                    .vi_map
                    .flag_description(skill_name, &f.flag, &f.description, use_vi)
                    .to_lowercase();
                f.flag.to_lowercase().contains(&q)
                    || f.description.to_lowercase().contains(&q)
                    || vi_desc.contains(&q)
                    || f.choices.iter().any(|c| c.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        let rc = Rc::new(filtered);
        cache.flags_key = Some((skill.name.clone(), q, snap_gen, vi_gen, use_vi));
        cache.flags = Rc::clone(&rc);
        rc
    }

    fn filtered_display_entries_rc(&self, cx: &App) -> Rc<Vec<DisplayEntry>> {
        let q_raw = self.query(cx);
        let now_secs = now_unix_secs();
        let key = EntriesCacheKey {
            snapshot_gen: self.snapshot.generation,
            state_gen: self.state_gen,
            aliases_gen: self.aliases_gen,
            vi_map_gen: self.vi_map_gen,
            category_filter: self.category_filter.clone(),
            query: q_raw,
            use_vi: self.use_vi,
            track_frecency: self.track_frecency,
            time_bucket_60s: now_secs / 60,
        };
        let mut cache = self.filter_cache.borrow_mut();
        if cache.entries_key.as_ref() == Some(&key) {
            return cache.entries.clone();
        }
        let vi_key = (self.snapshot.generation, self.vi_map_gen);
        if cache.vi_desc_key != vi_key {
            cache.vi_desc_lc = self
                .snapshot
                .skills
                .iter()
                .map(|s| {
                    self.vi_map
                        .skill_description(&s.name, &s.description, true)
                        .to_lowercase()
                })
                .collect();
            cache.vi_desc_key = vi_key;
        }
        let vi_slice = if self.use_vi {
            Some(cache.vi_desc_lc.as_slice())
        } else {
            None
        };
        let entries = Rc::new(rank_display_entries(
            &self.snapshot.skills,
            Some(&self.snapshot.search_meta),
            vi_slice,
            &self.aliases,
            &self.vi_map,
            &self.state_snapshot,
            &self.category_filter,
            &key.query,
            self.use_vi,
            self.track_frecency,
            now_secs,
        ));
        cache.entries_key = Some(key);
        cache.entries = entries.clone();
        entries
    }

    fn clamped_cursor(&self, total: usize) -> usize {
        if total == 0 {
            0
        } else {
            self.cursor_idx.min(total - 1)
        }
    }

    fn active_skill_name(&self, cx: &App) -> Option<String> {
        if self.mode == PaletteMode::Flags {
            return self.current_skill.as_ref().map(|s| s.name.clone());
        }
        let list = self.filtered_display_entries_rc(cx);
        let idx = self.clamped_cursor(list.len());
        match list.get(idx) {
            Some(DisplayEntry::Skill(skill_idx)) => {
                self.snapshot.skills.get(*skill_idx).map(|s| s.name.clone())
            }
            _ => None,
        }
    }

    fn active_skill_entry(&self, cx: &App) -> Option<SkillEntry> {
        if self.mode == PaletteMode::Flags {
            return self.current_skill.clone();
        }
        let list = self.filtered_display_entries_rc(cx);
        let idx = self.clamped_cursor(list.len());
        match list.get(idx) {
            Some(DisplayEntry::Skill(skill_idx)) => self.snapshot.skills.get(*skill_idx).cloned(),
            _ => None,
        }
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
        let flags = self.filtered_flags_rc(cx);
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
            self.finish(
                Some(InsertPayload {
                    text: format!("{}{} ", self.invoke_prefix, sk.name),
                    cursor_left_steps: 0,
                    skill_name: Some(sk.name),
                }),
                window,
                cx,
            );
            return;
        }
        self.current_skill = Some(sk);
        self.include_skill_prefix = true;
        self.selected_flags.clear();
        self.flag_choices.clear();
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
        if self.selected_flags.contains(&opt.flag)
            && !opt.choices.is_empty()
            && !self.flag_choices.contains_key(&opt.flag)
        {
            self.flag_choices
                .insert(opt.flag.clone(), opt.choices[0].clone());
        }
    }

    fn cycle_flag_choice(&mut self, opt: &FlagOption, delta: isize) -> bool {
        if opt.choices.is_empty() {
            return false;
        }
        if !self.selected_flags.contains(&opt.flag) {
            self.toggle_flag(opt);
        }
        let len = opt.choices.len() as isize;
        let cur = self
            .flag_choices
            .get(&opt.flag)
            .and_then(|v| opt.choices.iter().position(|c| c == v))
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(len) as usize;
        self.flag_choices
            .insert(opt.flag.clone(), opt.choices[next].clone());
        true
    }

    fn build_insert_payload(&self, cx: &App) -> InsertPayload {
        if self.mode == PaletteMode::Skills {
            let list = self.filtered_display_entries_rc(cx);
            let idx = self.clamped_cursor(list.len());
            return match list.get(idx) {
                Some(DisplayEntry::Alias { command, .. }) => {
                    let mut out = command.clone();
                    if !out.ends_with(' ') {
                        out.push(' ');
                    }
                    InsertPayload {
                        text: out,
                        cursor_left_steps: 0,
                        skill_name: None,
                    }
                }
                Some(DisplayEntry::Skill(skill_idx)) => {
                    let name = &self.snapshot.skills[*skill_idx].name;
                    InsertPayload {
                        text: format!("{}{} ", self.invoke_prefix, name),
                        cursor_left_steps: 0,
                        skill_name: Some(name.clone()),
                    }
                }
                None => InsertPayload {
                    text: String::new(),
                    cursor_left_steps: 0,
                    skill_name: None,
                },
            };
        }

        let Some(skill) = &self.current_skill else {
            return InsertPayload {
                text: String::new(),
                cursor_left_steps: 0,
                skill_name: None,
            };
        };

        let filtered = self.filtered_flags_rc(cx);
        let idx = self.clamped_cursor(filtered.len());
        format_flag_insert_string(
            self.invoke_prefix,
            &skill.name,
            &skill.flags,
            &filtered,
            &self.selected_flags,
            &self.flag_choices,
            idx,
            self.include_skill_prefix,
            self.cursor_between_skill_and_flags,
        )
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == PaletteMode::Skills {
            let list = self.filtered_display_entries_rc(cx);
            let idx = self.clamped_cursor(list.len());
            match list.get(idx).cloned() {
                Some(DisplayEntry::Alias { command, .. }) => {
                    let mut text = command;
                    if !text.ends_with(' ') {
                        text.push(' ');
                    }
                    self.finish(
                        Some(InsertPayload {
                            text,
                            cursor_left_steps: 0,
                            skill_name: None,
                        }),
                        window,
                        cx,
                    );
                }
                Some(DisplayEntry::Skill(skill_idx)) => {
                    self.cursor_idx = idx;
                    let sk = self.snapshot.skills[skill_idx].clone();
                    self.enter_skill(sk, window, cx);
                }
                None => {}
            }
            return;
        }

        let payload = self.build_insert_payload(cx);
        self.finish(
            if payload.text.is_empty() {
                None
            } else {
                Some(payload)
            },
            window,
            cx,
        );
    }

    fn quick_insert_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == PaletteMode::Flags {
            self.confirm(window, cx);
            return;
        }
        let list = self.filtered_display_entries_rc(cx);
        let idx = self.clamped_cursor(list.len());
        let payload = match list.get(idx).cloned() {
            Some(DisplayEntry::Alias { command, .. }) => {
                let mut text = command;
                if !text.ends_with(' ') {
                    text.push(' ');
                }
                Some(InsertPayload {
                    text,
                    cursor_left_steps: 0,
                    skill_name: None,
                })
            }
            Some(DisplayEntry::Skill(skill_idx)) => {
                let name = &self.snapshot.skills[skill_idx].name;
                Some(InsertPayload {
                    text: format!("{}{} ", self.invoke_prefix, name),
                    cursor_left_steps: 0,
                    skill_name: Some(name.clone()),
                })
            }
            None => None,
        };
        if payload.is_some() {
            self.finish(payload, window, cx);
        }
    }

    fn copy_only_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let payload = self.build_insert_payload(cx);
        if !payload.text.is_empty() {
            crate::win32::copy_to_clipboard(&payload.text);
        }
        self.finish(None, window, cx);
    }

    fn toggle_pin_current(&mut self, cx: &mut Context<Self>) {
        if let Some(sk) = self.active_skill_entry(cx) {
            let pinned_name = sk.name.clone();
            let (snap, next_gen) = self.shared_state.toggle_pin(&pinned_name);
            self.state_snapshot = snap;
            self.state_gen = next_gen;
            self.invalidate_render_cache();
            if self.mode == PaletteMode::Skills {
                let updated = self.filtered_display_entries_rc(cx);
                if let Some(new_pos) = updated.iter().position(|e| {
                    matches!(e, DisplayEntry::Skill(i) if self.snapshot.skills[*i].name == pinned_name)
                }) {
                    self.cursor_idx = new_pos;
                    self.scroll_cursor_into_view(cx);
                }
            }
            cx.notify();
        }
    }

    fn execute_action(&mut self, action_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.show_actions = false;
        let has_skill = self.active_skill_entry(cx).is_some();
        match action_idx {
            0 => self.confirm(window, cx),
            1 => self.quick_insert_current(window, cx),
            2 => self.copy_only_current(window, cx),
            3 if has_skill => {
                if let Some(sk) = self.active_skill_entry(cx) {
                    (self.on_open_config)(&sk.source_path);
                    self.finish(None, window, cx);
                }
            }
            4 if has_skill => {
                if let Some(sk) = self.active_skill_entry(cx) {
                    crate::win32::reveal_in_explorer(&sk.source_path);
                    self.finish(None, window, cx);
                }
            }
            5 if has_skill => self.toggle_pin_current(cx),
            _ => cx.notify(),
        }
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let total = match self.mode {
            PaletteMode::Flags => self.filtered_flags_rc(cx).len(),
            PaletteMode::Skills => self.filtered_display_entries_rc(cx).len(),
        };
        if total == 0 {
            return;
        }
        let cur = self.clamped_cursor(total);
        let next = (cur as isize + delta).rem_euclid(total as isize) as usize;
        self.cursor_idx = next;
        self.scroll_cursor_into_view(cx);
        cx.notify();
    }

    fn jump_cursor(&mut self, to_end: bool, cx: &mut Context<Self>) {
        let total = match self.mode {
            PaletteMode::Flags => self.filtered_flags_rc(cx).len(),
            PaletteMode::Skills => self.filtered_display_entries_rc(cx).len(),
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
        let tabs = self.category_tabs_rc();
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

        if self.show_actions {
            cx.stop_propagation();
            match key {
                "escape" => {
                    self.show_actions = false;
                    cx.notify();
                }
                "k" if mods.control && !mods.alt => {
                    self.show_actions = false;
                    cx.notify();
                }
                "up" => {
                    self.action_cursor = (self.action_cursor + 5) % 6;
                    cx.notify();
                }
                "down" => {
                    self.action_cursor = (self.action_cursor + 1) % 6;
                    cx.notify();
                }
                "enter" => {
                    self.execute_action(self.action_cursor, window, cx);
                }
                _ => {}
            }
            return;
        }

        match key {
            "f4" if mods.alt => {
                cx.stop_propagation();
                self.finish(None, window, cx);
            }
            "k" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.show_actions = true;
                self.action_cursor = 0;
                cx.notify();
            }
            "c" if mods.control && mods.shift && !mods.alt => {
                cx.stop_propagation();
                self.copy_only_current(window, cx);
            }
            "o" if mods.control && !mods.alt => {
                cx.stop_propagation();
                if let Some(sk) = self.active_skill_entry(cx) {
                    (self.on_open_config)(&sk.source_path);
                    self.finish(None, window, cx);
                }
            }
            "p" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.toggle_pin_current(cx);
            }
            "escape" => {
                cx.stop_propagation();
                if !self.query(cx).is_empty() {
                    self.cursor_idx = 0;
                    self.reset_active_scroll();
                    self.input_state
                        .update(cx, |st, cx| st.set_value("", window, cx));
                    cx.notify();
                } else {
                    self.finish(None, window, cx);
                }
            }
            "enter" if mods.control && self.mode == PaletteMode::Skills => {
                cx.stop_propagation();
                self.quick_insert_current(window, cx);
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
            "home" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.jump_cursor(false, cx);
            }
            "end" if mods.control && !mods.alt => {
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
            "left"
                if self.mode == PaletteMode::Flags
                    && !mods.alt
                    && (mods.control || self.query(cx).is_empty()) =>
            {
                let flags = self.filtered_flags_rc(cx);
                let idx = self.clamped_cursor(flags.len());
                if let Some(opt) = flags.get(idx)
                    && self.cycle_flag_choice(opt, -1)
                {
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            "right"
                if self.mode == PaletteMode::Flags
                    && !mods.alt
                    && (mods.control || self.query(cx).is_empty()) =>
            {
                let flags = self.filtered_flags_rc(cx);
                let idx = self.clamped_cursor(flags.len());
                if let Some(opt) = flags.get(idx)
                    && self.cycle_flag_choice(opt, 1)
                {
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            "space" if self.mode == PaletteMode::Flags => {
                cx.stop_propagation();
                let flags = self.filtered_flags_rc(cx);
                let idx = self.clamped_cursor(flags.len());
                if let Some(opt) = flags.get(idx) {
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
            "/" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.invoke_prefix = if self.invoke_prefix == '/' { '$' } else { '/' };
                crate::config::save_invoke_prefix_async(
                    self.config_path.clone(),
                    self.invoke_prefix,
                );
                cx.notify();
            }
            "l" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.toggle_language(window, cx);
            }
            "t" if mods.control && !mods.alt => {
                cx.stop_propagation();
                self.toggle_theme(cx);
            }
            "," if mods.control && !mods.alt => {
                cx.stop_propagation();
                (self.on_open_config)(&self.config_path);
                self.finish(None, window, cx);
            }
            "f5" => {
                cx.stop_propagation();
                let (snapshot, ui_cfg, st_snap, st_gen) = (self.on_reload)();
                self.snapshot = snapshot;
                self.state_snapshot = st_snap;
                self.state_gen = st_gen;
                self.vi_map = ui_cfg.vi_map;
                self.vi_map_gen = ui_cfg.vi_map_gen;
                self.aliases = ui_cfg.aliases;
                self.aliases_gen = ui_cfg.aliases_gen;
                self.track_frecency = ui_cfg.track_frecency;
                self.invoke_prefix = ui_cfg.invoke_prefix;
                self.use_vi = ui_cfg.use_vi;
                self.cursor_between_skill_and_flags = ui_cfg.cursor_between_skill_and_flags;
                if self.is_light != ui_cfg.is_light {
                    self.is_light = ui_cfg.is_light;
                    Theme::change(
                        if self.is_light {
                            ThemeMode::Light
                        } else {
                            ThemeMode::Dark
                        },
                        None,
                        cx,
                    );
                }
                let placeholder = UiStrings::for_lang(self.use_vi).search_placeholder;
                self.input_state
                    .update(cx, |st, cx| st.set_placeholder(placeholder, window, cx));

                if let Some(cur) = &self.current_skill {
                    self.current_skill = self
                        .snapshot
                        .skills
                        .iter()
                        .find(|s| s.name == cur.name)
                        .cloned();
                }
                self.invalidate_render_cache();
                if self.mode == PaletteMode::Flags
                    && self.current_skill.as_ref().is_none_or(|s| s.flags.is_empty())
                {
                    self.go_back_to_skills(window, cx);
                    return;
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
        let ui = UiStrings::for_lang(self.use_vi);
        let status_text = if self.snapshot.detected_agents.is_empty() {
            format!("{} skills", self.snapshot.skills.len())
        } else {
            format!(
                "{} skills · {}",
                self.snapshot.skills.len(),
                self.snapshot.detected_agents.join(" + ")
            )
        };

        let preview = self.build_insert_payload(cx).text;

        let category_bar: Option<AnyElement> =
            if self.mode == PaletteMode::Skills && !self.snapshot.skills.is_empty() {
                let tabs = self.category_tabs_rc();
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

                for (idx, (filter, label, count)) in tabs.iter().enumerate() {
                    let active = self.category_filter == *filter;
                    let filter_owned = filter.clone();
                    let label_owned = label.clone();
                    let count_val = *count;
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
                                this.category_filter = filter_owned.clone();
                                this.cursor_idx = 0;
                                this.reset_active_scroll();
                                cx.notify();
                            }))
                            .child(format!("{label_owned} ({count_val})")),
                    );
                }
                Some(bar.into_any_element())
            } else {
                None
            };

        let body_content: AnyElement = if self.snapshot.skills.is_empty() && self.aliases.is_empty() {
            let paths_txt = if self.snapshot.scanned_paths.is_empty() {
                ui.no_dirs_found.to_string()
            } else {
                format!(
                    "{}: {}",
                    ui.scanned_prefix,
                    self.snapshot
                        .scanned_paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" | ")
                )
            };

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
                        .child(ui.empty_skills_title),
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
                        .on_click(cx.listener(|this, _, window, cx| {
                            (this.on_open_config)(&this.config_path);
                            this.finish(None, window, cx);
                        }))
                        .child(ui.empty_skills_btn),
                )
                .into_any_element()
        } else if self.mode == PaletteMode::Flags {
            let skill_name = self
                .current_skill
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_default();
            let flags = self.filtered_flags_rc(cx);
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
                        ui.section_primary_mode
                    } else {
                        ui.section_extra_flags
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

                let selected_choice = if opt.choices.is_empty() {
                    None
                } else {
                    Some(
                        self.flag_choices
                            .get(&opt.flag)
                            .cloned()
                            .unwrap_or_else(|| opt.choices[0].clone()),
                    )
                };

                let tag_label = if let Some(val) = selected_choice {
                    val
                } else if is_group {
                    ui.flag_tag_mode.to_string()
                } else {
                    ui.flag_tag_opt.to_string()
                };

                let tag_el = div()
                    .flex_shrink_0()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .bg(if is_group || !opt.choices.is_empty() {
                        palette.accent_muted()
                    } else {
                        palette.pill_bg()
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_group || !opt.choices.is_empty() {
                        palette.accent()
                    } else {
                        palette.text_secondary()
                    })
                    .child(tag_label);

                let desc = self
                    .vi_map
                    .flag_description(&skill_name, &opt.flag, &opt.description, self.use_vi)
                    .into_owned();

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
                                .w(px(145.))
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
                        .child(ui.empty_search_flags),
                );
            }

            let active_flag = flags.get(active_idx).cloned();
            let flag_preview_panel: AnyElement = if let Some(opt) = active_flag {
                let is_group = opt.group_id.is_some();
                let desc = self
                    .vi_map
                    .flag_description(&skill_name, &opt.flag, &opt.description, self.use_vi)
                    .into_owned();
                let kind_label = if is_group {
                    ui.section_primary_mode
                } else {
                    ui.section_extra_flags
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
                    &self.flag_choices,
                    active_idx,
                    self.include_skill_prefix,
                    self.cursor_between_skill_and_flags,
                )
                .text;

                let mut flag_top = v_flex()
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
                                    .child(if is_group {
                                        ui.flag_tag_mode
                                    } else {
                                        ui.flag_tag_opt
                                    }),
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
                                ui.preview_empty_desc_flag.to_string()
                            } else {
                                desc
                            }),
                    );

                if !opt.choices.is_empty() {
                    let active_val = self
                        .flag_choices
                        .get(&opt.flag)
                        .cloned()
                        .unwrap_or_else(|| opt.choices[0].clone());
                    let mut choice_row = h_flex().flex_wrap().gap_1p5();
                    for (ch_idx, ch) in opt.choices.iter().enumerate() {
                        let is_val_active = *ch == active_val;
                        let flag_key = opt.flag.clone();
                        let ch_val = ch.clone();
                        choice_row = choice_row.child(
                            div()
                                .id(("enum-choice", ch_idx))
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(if is_val_active {
                                    palette.accent_solid()
                                } else {
                                    palette.pill_bg()
                                })
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_val_active {
                                    palette.on_accent()
                                } else {
                                    palette.text_secondary()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let all_flags = this
                                        .current_skill
                                        .as_ref()
                                        .map(|s| s.flags.as_slice())
                                        .unwrap_or(&[]);
                                    if !this.selected_flags.contains(&flag_key)
                                        && let Some(opt) =
                                            all_flags.iter().find(|f| f.flag == flag_key)
                                    {
                                        toggle_flag_in_set(&mut this.selected_flags, all_flags, opt);
                                    }
                                    this.flag_choices.insert(flag_key.clone(), ch_val.clone());
                                    cx.notify();
                                }))
                                .child(ch.clone()),
                        );
                    }
                    flag_top = flag_top.child(choice_row);
                }

                flag_top = flag_top.child(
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
                                .child(ui.preview_full_cmd),
                        )
                        .child(
                            div()
                                .min_w(px(0.))
                                .w_full()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.accent())
                                .child(if cmd_preview.is_empty() {
                                    ui.empty_preview_value.to_string()
                                } else {
                                    cmd_preview
                                }),
                        ),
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
                    .child(flag_top)
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child(ui.preview_hint_flags),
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
                            .child(ui.empty_flag_selection),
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
            let entries = self.filtered_display_entries_rc(cx);
            let total = entries.len();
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
                    .child(ui.empty_search_skills)
                    .into_any_element()
            } else {
                let entries_for_list = entries.clone();
                uniform_list(
                    "palette-skills-list",
                    total,
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        let palette = FluentPalette::for_mode(this.is_light);
                        let ui = UiStrings::for_lang(this.use_vi);
                        range
                            .map(|idx| match &entries_for_list[idx] {
                                DisplayEntry::Alias { name, command } => {
                                    let is_cursor = idx == active_idx;
                                    let cmd_clone = command.clone();
                                    div()
                                        .pb_0p5()
                                        .child(
                                            h_flex()
                                                .id(("alias-row", idx))
                                                .h(px(38.))
                                                .px_2()
                                                .rounded_lg()
                                                .bg(if is_cursor {
                                                    palette.row_active_bg()
                                                } else {
                                                    rgba(0)
                                                })
                                                .hover(|s| s.bg(palette.row_hover()))
                                                .gap_2p5()
                                                .items_center()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.cursor_idx = idx;
                                                    let mut text = cmd_clone.clone();
                                                    if !text.ends_with(' ') {
                                                        text.push(' ');
                                                    }
                                                    this.finish(
                                                        Some(InsertPayload {
                                                            text,
                                                            cursor_left_steps: 0,
                                                            skill_name: None,
                                                        }),
                                                        window,
                                                        cx,
                                                    );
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
                                                    Icon::new(IconName::Star)
                                                        .small()
                                                        .text_color(palette.accent()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(0.))
                                                        .truncate()
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(palette.text_primary())
                                                        .child(name.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(palette.accent_muted())
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(palette.accent())
                                                        .child(ui.alias_badge),
                                                ),
                                        )
                                }
                                DisplayEntry::Skill(skill_idx) => {
                                    let sk = &this.snapshot.skills[*skill_idx];
                                    let is_cursor = idx == active_idx;
                                    let row_bg = if is_cursor {
                                        palette.row_active_bg()
                                    } else {
                                        rgba(0)
                                    };
                                    let (cat_icon, cat_tint) = category_visual(&sk.category);
                                    let has_flags = !sk.flags.is_empty();
                                    let is_pinned = this.state_snapshot.is_pinned(&sk.name);
                                    let right_pill = if has_flags {
                                        format!("{} {}", sk.flags.len(), ui.modes_suffix)
                                    } else if this.use_vi {
                                        this.vi_map.translate_category(&sk.category).into_owned()
                                    } else {
                                        sk.category.clone()
                                    };
                                    let clicked_skill_idx = *skill_idx;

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
                                                    if let Some(sk) =
                                                        this.snapshot.skills.get(clicked_skill_idx).cloned()
                                                    {
                                                        this.enter_skill(sk, window, cx);
                                                    }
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
                                                        .child(format!(
                                                            "{}{}",
                                                            this.invoke_prefix, sk.name
                                                        )),
                                                )
                                                .when(is_pinned, |this| {
                                                    this.child(
                                                        Icon::new(IconName::Star)
                                                            .xsmall()
                                                            .text_color(palette.accent()),
                                                    )
                                                })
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
                                                                    .text_color(
                                                                        palette.text_muted(),
                                                                    ),
                                                            )
                                                        }),
                                                ),
                                        )
                                }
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

            let preview_pane: AnyElement = match entries.get(active_idx) {
                Some(DisplayEntry::Alias { name, command }) => v_flex()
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
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(palette.accent_muted())
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.accent())
                                            .child(ui.alias_badge),
                                    ),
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
                                            .child(ui.preview_cmd_to_insert),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .w_full()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.accent())
                                            .child(command.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted())
                            .child(ui.preview_hint_skill_direct),
                    )
                    .into_any_element(),
                Some(DisplayEntry::Skill(skill_idx)) => {
                    let sk = &self.snapshot.skills[*skill_idx];
                    let (cat_icon, cat_tint) = category_visual(&sk.category);
                    let cat_label = if self.use_vi {
                        this_cat_label(&self.vi_map, &sk.category)
                    } else {
                        sk.category.clone()
                    };
                    let full_desc = self
                        .vi_map
                        .skill_description(&sk.name, &sk.description, self.use_vi)
                        .into_owned();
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
                                    h_flex()
                                        .flex_shrink_0()
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(palette.accent_muted())
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.accent())
                                                .child(sk.agent_label.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(palette.pill_bg())
                                                .text_xs()
                                                .text_color(palette.text_secondary())
                                                .child(cat_label),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .min_w(px(0.))
                                .w_full()
                                .text_xs()
                                .text_color(palette.text_secondary())
                                .child(if full_desc.is_empty() {
                                    ui.preview_empty_desc_skill.to_string()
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
                                        .child(ui.preview_cmd_to_insert),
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

                    if sk.flags.is_empty() && !sk.argument_hint.is_empty() {
                        top_section = top_section.child(
                            div()
                                .min_w(px(0.))
                                .w_full()
                                .text_xs()
                                .text_color(palette.text_muted())
                                .child(format!("{}: {}", ui.preview_arg_hint, sk.argument_hint)),
                        );
                    }

                    if !sk.allowed_tools.is_empty() {
                        top_section = top_section.child(
                            div()
                                .min_w(px(0.))
                                .w_full()
                                .text_xs()
                                .text_color(palette.text_muted())
                                .child(format!(
                                    "{}: {}",
                                    ui.preview_tools,
                                    sk.allowed_tools.join(", ")
                                )),
                        );
                    }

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
                                        .child(format!(
                                            "{} ({})",
                                            ui.preview_supported_opts,
                                            sk.flags.len()
                                        )),
                                )
                                .child(chips),
                        );
                    }

                    let mut bottom_meta = v_flex().min_w(px(0.)).w_full().gap_1();
                    let short_path = shorten_home_path(&sk.source_path);
                    let mut source_line = short_path;
                    if !sk.also_in.is_empty() {
                        source_line.push_str(&format!(
                            " · {}: {}",
                            ui.preview_also_in,
                            sk.also_in.join(", ")
                        ));
                    }
                    if sk.disable_model_invocation {
                        source_line.push_str(&format!(" · {}", ui.preview_manual_only));
                    }
                    bottom_meta = bottom_meta
                        .child(
                            div()
                                .min_w(px(0.))
                                .w_full()
                                .truncate()
                                .text_xs()
                                .text_color(palette.text_muted())
                                .child(source_line),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_muted())
                                .child(if sk.flags.is_empty() {
                                    ui.preview_hint_skill_direct
                                } else {
                                    ui.preview_hint_skill_flags
                                }),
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
                        .child(top_section)
                        .child(bottom_meta)
                        .into_any_element()
                }
                None => v_flex()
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
                            .child(ui.empty_skill_selection),
                    )
                    .into_any_element(),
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

        let action_overlay: Option<AnyElement> = if self.show_actions {
            let has_skill = self.active_skill_entry(cx).is_some();
            let items = [
                (ui.action_insert, "Enter", true),
                (ui.action_quick_insert, "Ctrl+Enter", true),
                (ui.action_copy_only, "Ctrl+Shift+C", true),
                (ui.action_open_skill_md, "Ctrl+O", has_skill),
                (ui.action_reveal_explorer, "Explorer", has_skill),
                (ui.action_pin_toggle, "Ctrl+P", has_skill),
            ];
            let mut panel = v_flex()
                .id("action-panel-overlay")
                .w(px(300.))
                .rounded_lg()
                .bg(palette.card_surface())
                .border_1()
                .border_color(palette.outer_border())
                .p_2()
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_muted())
                        .child(ui.action_panel_title),
                );
            for (idx, (label, shortcut, enabled)) in items.into_iter().enumerate() {
                let selected = idx == self.action_cursor;
                panel = panel.child(
                    h_flex()
                        .id(("action-item", idx))
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(if selected {
                            palette.row_active_bg()
                        } else {
                            rgba(0)
                        })
                        .when(enabled, |this| {
                            this.hover(|s| s.bg(palette.row_hover())).cursor_pointer()
                        })
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.execute_action(idx, window, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if enabled {
                                    palette.text_primary()
                                } else {
                                    palette.text_muted()
                                })
                                .child(label),
                        )
                        .child(Kbd::label(shortcut)),
                );
            }
            Some(
                div()
                    .absolute()
                    .bottom(px(44.))
                    .right(px(14.))
                    .child(panel)
                    .into_any_element(),
            )
        } else {
            None
        };

        let root = v_flex()
            .id("palette-root")
            .relative()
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
                                        .child(ui.back_btn),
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
                                crate::config::save_invoke_prefix_async(
                                    this.config_path.clone(),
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
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_language(window, cx);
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
            // Progressive Disclosure Action Panel (Ctrl+K)
            .when_some(action_overlay, |this, panel| this.child(panel))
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
                                        "{}: {}",
                                        ui.footer_will_insert,
                                        if preview.is_empty() {
                                            ui.empty_preview_value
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
                            .child(Kbd::label("Ctrl+K"))
                            .child(Kbd::label("Ctrl+P"))
                            .child(Kbd::label("Ctrl+T"))
                            .child(Kbd::label("↵"))
                            .child(Kbd::label("Esc")),
                    ),
            )
            .into_any_element();
        crate::perf::mark_first_render_done();
        root
    }
}

fn this_cat_label(vi_map: &ViLocaleMap, cat: &str) -> String {
    vi_map.translate_category(cat).into_owned()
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
                    choices: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            source_path: PathBuf::from(format!("{name}/SKILL.md")),
            agent_label: "Antigravity".to_string(),
            user_invocable: true,
            disable_model_invocation: false,
            allowed_tools: Vec::new(),
            also_in: Vec::new(),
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
            .map(|(i, c)| make_skill(&format!("demo-skill-{i}"), c, i % 2 == 0))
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
                choices: Vec::new(),
            },
            FlagOption {
                flag: "--hard".to_string(),
                insert_text: "--hard".to_string(),
                description: "Hard".to_string(),
                group_id: Some("mode".to_string()),
                choices: Vec::new(),
            },
            FlagOption {
                flag: "--tdd".to_string(),
                insert_text: "--tdd".to_string(),
                description: "TDD".to_string(),
                group_id: None,
                choices: Vec::new(),
            },
            FlagOption {
                flag: "--mode".to_string(),
                insert_text: "--mode ".to_string(),
                description: "Mode".to_string(),
                group_id: None,
                choices: vec!["search".to_string(), "creative".to_string()],
            },
        ];
        let mut selected = HashSet::new();
        toggle_flag_in_set(&mut selected, &flags, &flags[0]);
        toggle_flag_in_set(&mut selected, &flags, &flags[1]);
        toggle_flag_in_set(&mut selected, &flags, &flags[2]);

        let mut choices = HashMap::new();
        assert!(!selected.contains("--fast"));
        assert!(selected.contains("--hard"));
        assert!(selected.contains("--tdd"));

        let out = format_flag_insert_string(
            '/',
            "plan",
            &flags,
            &flags,
            &selected,
            &choices,
            0,
            true,
            true,
        );
        assert_eq!(out.text, "/plan  --hard --tdd");
        assert_eq!(out.cursor_left_steps, "--hard --tdd".chars().count() + 1);
        assert_eq!(out.skill_name.as_deref(), Some("plan"));

        let out_codex = format_flag_insert_string(
            '$',
            "plan",
            &flags,
            &flags,
            &selected,
            &choices,
            0,
            true,
            true,
        );
        assert_eq!(out_codex.text, "$plan  --hard --tdd");
        assert_eq!(out_codex.cursor_left_steps, 13);

        let out_peek = format_flag_insert_string(
            '/',
            "plan",
            &flags,
            &flags,
            &selected,
            &choices,
            0,
            false,
            true,
        );
        assert_eq!(out_peek.text, " --hard --tdd");
        assert_eq!(out_peek.cursor_left_steps, 13);
        assert_eq!(out_peek.skill_name, None);

        let out_end = format_flag_insert_string(
            '/',
            "plan",
            &flags,
            &flags,
            &selected,
            &choices,
            0,
            true,
            false,
        );
        assert_eq!(out_end.text, "/plan --hard --tdd ");
        assert_eq!(out_end.cursor_left_steps, 0);

        toggle_flag_in_set(&mut selected, &flags, &flags[3]);
        choices.insert("--mode".to_string(), "creative".to_string());
        let out_enum = format_flag_insert_string(
            '/',
            "plan",
            &flags,
            &flags,
            &selected,
            &choices,
            0,
            true,
            true,
        );
        assert_eq!(out_enum.text, "/plan  --hard --tdd --mode creative");
    }

    #[::core::prelude::v1::test]
    fn unicode_vietnamese_search_and_alias_ranking_regression() {
        let mut s_review = make_skill("code-review", "workflow", false);
        s_review.description = "Review code".to_string();
        let mut s_route = make_skill("flow-route", "workflow", false);
        s_route.description = "Điều phối quy trình".to_string();

        let skills = vec![s_route, s_review];
        let mut aliases = HashMap::new();
        aliases.insert("x".to_string(), "/code-review --strict".to_string());

        let vi_map = ViLocaleMap::default();
        let state = StateStore::default();

        // Unicode Vietnamese lowercase match: "điều" matches "Điều phối..."
        let vi_hits = rank_display_entries(
            &skills,
            None,
            None,
            &aliases,
            &vi_map,
            &state,
            &CategoryFilter::All,
            "điều",
            true,
            true,
            1_700_000_000,
        );
        assert!(matches!(vi_hits.first(), Some(DisplayEntry::Skill(0))));

        // Typing exact skill name "code-review" must outrank loose alias "x" whose command mentions it
        let alias_hits = rank_display_entries(
            &skills,
            None,
            None,
            &aliases,
            &vi_map,
            &state,
            &CategoryFilter::All,
            "code-review",
            true,
            true,
            1_700_000_000,
        );
        assert!(matches!(alias_hits.first(), Some(DisplayEntry::Skill(1))));
    }

    #[::core::prelude::v1::test]
    fn render_cache_key_invalidates_on_aliases_and_vi_map_gen() {
        let base = EntriesCacheKey {
            snapshot_gen: 1,
            state_gen: 1,
            aliases_gen: 1,
            vi_map_gen: 1,
            category_filter: CategoryFilter::All,
            query: String::new(),
            use_vi: true,
            track_frecency: true,
            time_bucket_60s: 100,
        };
        let mut with_new_alias = base.clone();
        with_new_alias.aliases_gen = 2;
        assert_ne!(base, with_new_alias);

        let mut with_new_vi = base.clone();
        with_new_vi.vi_map_gen = 2;
        assert_ne!(base, with_new_vi);
    }
}
