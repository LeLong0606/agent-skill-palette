#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

use agent_skill_palette::{config, fuzzy, i18n_vi, perf, skill_index};
mod palette_view;
mod theme;
mod watcher;
mod win32;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::config::{
    AppConfig, CachedConfig, SharedStateStore, load_or_create_config, now_unix_secs,
    resolve_config_path, resolve_state_path,
};
use crate::i18n_vi::CachedViLocaleMap;
use crate::palette_view::{InsertPayload, PaletteView, ReloadSnapshot, UiSyncConfig};
use crate::perf::PendingTrace;
use crate::skill_index::{
    ScannedSource, SkillIndex, discover_global_sources, scan_global_sources_only,
    scan_project_sources_only,
};
use crate::watcher::{DirWatcher, WatcherEvent};
use crate::win32::{SingleInstanceMutex, Win32Event, paste_text_to_window, start_win32_thread};

struct RuntimeState {
    config_cache: CachedConfig,
    vi_cache: CachedViLocaleMap,
    aliases: Arc<HashMap<String, String>>,
    aliases_gen: u64,
    paste_delay_ms: u64,
    codex_auto_tab: bool,
    codex_char_delay_ms: u64,
    codex_tab_delay_ms: u64,
    track_frecency: bool,
    invoke_prefix: char,
    use_vi: bool,
    is_light: bool,
    cursor_between_skill_and_flags: bool,
}

impl RuntimeState {
    fn from_initial(cfg: AppConfig, config_path: &Path) -> Self {
        let vi_cache = CachedViLocaleMap::load_initial(config_path);
        let aliases = Arc::new(cfg.aliases.clone());
        let paste_delay_ms = cfg.paste_delay_ms;
        let codex_auto_tab = cfg.codex_auto_tab;
        let codex_char_delay_ms = cfg.codex_char_delay_ms;
        let codex_tab_delay_ms = cfg.codex_tab_delay_ms;
        let track_frecency = cfg.track_frecency;
        let invoke_prefix = cfg.normalized_prefix();
        let use_vi = !cfg.language.eq_ignore_ascii_case("en");
        let is_light = cfg.is_light_theme();
        let cursor_between_skill_and_flags = cfg.cursor_between_skill_and_flags;
        let config_cache = CachedConfig::new(config_path.to_path_buf(), cfg);
        Self {
            config_cache,
            vi_cache,
            aliases,
            aliases_gen: 1,
            paste_delay_ms,
            codex_auto_tab,
            codex_char_delay_ms,
            codex_tab_delay_ms,
            track_frecency,
            invoke_prefix,
            use_vi,
            is_light,
            cursor_between_skill_and_flags,
        }
    }

    /// Sync config and vi-map using lightweight `(mtime, len)` file stamps (0 JSON/alloc when unchanged).
    fn sync_from_disk(&mut self, force: bool) -> (Arc<AppConfig>, bool, bool) {
        let (cfg, cfg_changed) = self.config_cache.load_if_changed(force);
        if cfg_changed {
            if self.aliases.as_ref() != &cfg.aliases {
                self.aliases = Arc::new(cfg.aliases.clone());
                self.aliases_gen += 1;
            }
            self.paste_delay_ms = cfg.paste_delay_ms;
            self.codex_auto_tab = cfg.codex_auto_tab;
            self.codex_char_delay_ms = cfg.codex_char_delay_ms;
            self.codex_tab_delay_ms = cfg.codex_tab_delay_ms;
            self.track_frecency = cfg.track_frecency;
            self.invoke_prefix = cfg.normalized_prefix();
            self.use_vi = !cfg.language.eq_ignore_ascii_case("en");
            self.is_light = cfg.is_light_theme();
            self.cursor_between_skill_and_flags = cfg.cursor_between_skill_and_flags;
        }
        let (_, _, vi_changed) = self.vi_cache.load_if_changed(force);
        (cfg, cfg_changed || vi_changed, cfg_changed)
    }

    fn current_cfg(&self) -> Arc<AppConfig> {
        Arc::clone(self.config_cache.current())
    }

    fn to_ui_sync(&self) -> UiSyncConfig {
        UiSyncConfig {
            vi_map: self.vi_cache.snapshot(),
            vi_map_gen: self.vi_cache.generation(),
            aliases: Arc::clone(&self.aliases),
            aliases_gen: self.aliases_gen,
            track_frecency: self.track_frecency,
            invoke_prefix: self.invoke_prefix,
            use_vi: self.use_vi,
            is_light: self.is_light,
            cursor_between_skill_and_flags: self.cursor_between_skill_and_flags,
        }
    }
}

#[derive(Clone)]
struct ActiveSession {
    target_hwnd: isize,
    is_manual: bool,
    session_id: u64,
    copy_only_fallback: bool,
}

fn should_paste_session(has_payload: bool, session: &ActiveSession) -> bool {
    has_payload && !session.is_manual && !session.copy_only_fallback
}

fn should_abort_paste(cancelled: bool) -> bool {
    cancelled
}

fn set_popup_active(active: &Cell<bool>, atomic: &AtomicBool, value: bool) {
    active.set(value);
    atomic.store(value, Ordering::Release);
}

#[derive(Clone)]
struct PrewarmedPalette {
    window_handle: AnyWindowHandle,
    view: Entity<PaletteView>,
    hwnd: isize,
}

struct CachedTitleProject {
    hwnd: isize,
    title: String,
    project_dir: Option<PathBuf>,
}

type DoneCallback = Rc<dyn Fn(Option<InsertPayload>, &mut Window, &mut App)>;

struct PasteFlightGuard(Arc<AtomicBool>);
impl Drop for PasteFlightGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn raw_hwnd_from_window(window: &Window) -> isize {
    if let Ok(wh) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(h) = wh.as_raw()
    {
        return h.hwnd.get();
    }
    0
}

fn reload_all_state(
    idx: &Rc<RefCell<SkillIndex>>,
    rt: &Rc<RefCell<RuntimeState>>,
    shared_state: &SharedStateStore,
    force: bool,
) -> ReloadSnapshot {
    let (new_cfg, _, _) = rt.borrow_mut().sync_from_disk(force);
    let ui_sync = rt.borrow().to_ui_sync();
    let (st_snap, st_gen, _) = shared_state.reload_if_changed(force);

    let mut idx_borrow = idx.borrow_mut();
    idx_borrow.update_config((*new_cfg).clone());
    let snap = idx_borrow.refresh_snapshot_if_needed(force);
    drop(idx_borrow);
    win32::notify_win32_reload();
    (snap, ui_sync, st_snap, st_gen)
}

fn record_frecency_async(shared_state: SharedStateStore, skill_name: Option<String>, enabled: bool) {
    if !enabled {
        return;
    }
    let Some(name) = skill_name else {
        return;
    };
    std::thread::spawn(move || {
        shared_state.record_use(&name, now_unix_secs());
    });
}

fn collect_watched_skill_dirs(cfg: &AppConfig) -> Vec<PathBuf> {
    discover_global_sources(cfg)
        .into_iter()
        .map(|s| s.path)
        .filter(|p| p.is_dir())
        .collect()
}

fn reconcile_watcher(
    watcher_handle: &Rc<RefCell<Option<DirWatcher>>>,
    cfg: &AppConfig,
    config_path: &Path,
) {
    if let Some(w) = watcher_handle.borrow().as_ref() {
        let cfg_dir = config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        w.reconcile(collect_watched_skill_dirs(cfg), cfg_dir);
    }
}

fn global_skills_channel_send(
    gen_id: u64,
    cfg: Arc<AppConfig>,
    tx: std::sync::mpsc::Sender<(u64, Vec<ScannedSource>)>,
) {
    std::thread::spawn(move || {
        let scanned = scan_global_sources_only(&cfg);
        let _ = tx.send((gen_id, scanned));
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_palette_window(
    initial_skill: Option<String>,
    invoke_prefix: char,
    index: Rc<RefCell<SkillIndex>>,
    runtime: Rc<RefCell<RuntimeState>>,
    config_path: PathBuf,
    shared_state: SharedStateStore,
    use_vi: bool,
    is_light_theme: bool,
    cursor_between_skill_and_flags: bool,
    cloak_during_init: bool,
    focus_on_create: bool,
    target_monitor_id: Option<u64>,
    active_popup: Option<Rc<Cell<bool>>>,
    watcher_handle: Option<Rc<RefCell<Option<DirWatcher>>>>,
    global_gen: Option<Rc<Cell<u64>>>,
    on_done: impl Fn(Option<InsertPayload>, &mut Window, &mut App) + 'static,
    on_hide_only: impl Fn(&mut Window, &mut App) -> bool + 'static,
    on_quit_app: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) -> gpui::Task<gpui::Result<(AnyWindowHandle, Entity<PaletteView>, isize)>> {
    Theme::change(
        if is_light_theme {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );

    let target_display = target_monitor_id.and_then(|raw_id| {
        cx.displays()
            .into_iter()
            .find(|d| u64::from(d.id()) == raw_id)
            .map(|d| d.id())
    });

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            target_display,
            size(px(920.), px(580.)),
            cx,
        )),
        display_id: target_display,
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: true,
        focus: focus_on_create,
        show: !cloak_during_init,
        window_background: WindowBackgroundAppearance::Transparent,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        thermal_frame_interval: None,
        ..Default::default()
    };

    let idx_for_reload = index.clone();
    let rt_for_reload = runtime.clone();
    let shared_for_reload = shared_state.clone();
    let cfg_path_for_reload = config_path.clone();
    let rt_borrow = runtime.borrow();
    let vi_map = rt_borrow.vi_cache.snapshot();
    let vi_map_gen = rt_borrow.vi_cache.generation();
    let aliases = Arc::clone(&rt_borrow.aliases);
    let aliases_gen = rt_borrow.aliases_gen;
    let track_frecency = rt_borrow.track_frecency;
    drop(rt_borrow);

    let hwnd_slot = Rc::new(Cell::new(0isize));
    let hwnd_out = hwnd_slot.clone();

    let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
        let hwnd = raw_hwnd_from_window(window);
        hwnd_slot.set(hwnd);
        if hwnd != 0 {
            win32::configure_popup_dwm(hwnd);
        }
        window.on_window_should_close(cx, move |window, cx| on_hide_only(window, cx));

        let mut idx_borrow = index.borrow_mut();
        let view = cx.new(|cx| {
            PaletteView::new(
                initial_skill,
                invoke_prefix,
                &mut idx_borrow,
                config_path.clone(),
                shared_state,
                track_frecency,
                aliases,
                aliases_gen,
                vi_map,
                vi_map_gen,
                use_vi,
                is_light_theme,
                cursor_between_skill_and_flags,
                active_popup,
                on_done,
                move || {
                    if let Some(gg) = &global_gen {
                        gg.set(gg.get().wrapping_add(1));
                    }
                    let snap =
                        reload_all_state(&idx_for_reload, &rt_for_reload, &shared_for_reload, true);
                    if let Some(wh) = &watcher_handle {
                        let cfg_snap = rt_for_reload.borrow().current_cfg();
                        reconcile_watcher(wh, &cfg_snap, &cfg_path_for_reload);
                    }
                    snap
                },
                |p| {
                    win32::open_file_in_shell(p);
                },
                on_quit_app,
                window,
                cx,
            )
        });

        if focus_on_create {
            let view_for_focus = view.clone();
            window.defer(cx, move |window, cx| {
                win32::with_foreground_thread_attached(|| {
                    window.activate_window();
                });
                view_for_focus.update(cx, |v, cx| v.focus_input(window, cx));
            });
        }

        view
    });

    cx.spawn(async move |_| {
        let (handle, view) = open_task.await?;
        Ok((handle, view, hwnd_out.get()))
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let perf_flag = args.iter().any(|a| a == "--perf-log");
    perf::init(perf_flag);

    let config_path = resolve_config_path();
    let cfg = load_or_create_config(&config_path);

    if args.iter().any(|a| a == "--check") {
        let mut idx = SkillIndex::new(cfg.clone());
        let skills = idx.list_skills();
        let sources = discover_global_sources(&cfg);
        println!("Config: {}", config_path.display());
        println!(
            "Hotkey: {} | Targets: {:?}",
            cfg.hotkey, cfg.target_processes
        );
        println!("Detected agents: {:?}", idx.detected_agents());
        println!(
            "Scanned existing dirs: {}",
            sources.iter().filter(|s| s.path.is_dir()).count()
        );
        println!("Indexed skills: {}", skills.len());
        println!(
            "Auto peek line: {} | Peek exclude: {:?}",
            cfg.auto_peek_line, cfg.peek_exclude_processes
        );
        return;
    }

    let test_idx = args.iter().position(|a| a == "--test-popup");
    if let Some(pos) = test_idx {
        let initial_skill = args.get(pos + 1).cloned().filter(|s| !s.is_empty());
        let use_vi = !cfg.language.eq_ignore_ascii_case("en");
        let is_light_theme = cfg.is_light_theme();
        let cursor_between = cfg.cursor_between_skill_and_flags;
        let default_prefix = cfg.normalized_prefix();
        let state_path = resolve_state_path(&config_path);
        let shared_state = SharedStateStore::load_shared(&state_path);
        let rt = Rc::new(RefCell::new(RuntimeState::from_initial(
            cfg.clone(),
            &config_path,
        )));
        let idx = Rc::new(RefCell::new(SkillIndex::new(cfg)));
        gpui_kit::application()
            .with_assets(gpui_kit::assets::Assets)
            .run(move |cx| {
                gpui_kit::init(cx);
                let _task = spawn_palette_window(
                    initial_skill,
                    default_prefix,
                    idx,
                    rt,
                    config_path,
                    shared_state,
                    use_vi,
                    is_light_theme,
                    cursor_between,
                    false,
                    true,
                    None,
                    None,
                    None,
                    None,
                    |res, _win, cx| {
                        if let Some(payload) = res {
                            print!("{}", payload.text);
                        }
                        let _ = perf::flush_to_disk();
                        cx.quit();
                    },
                    |_, _| true,
                    |_, cx| {
                        let _ = perf::flush_to_disk();
                        cx.quit();
                    },
                    cx,
                );
                _task.detach();
            });
        return;
    }

    let _mutex = SingleInstanceMutex::acquire("Local\\AgentSkillPaletteRsMutex");
    if _mutex.already_running {
        win32::wakeup_existing_instance();
        return;
    }

    let popup_open_atomic: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let paste_in_flight: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));

    let (tx, rx) = smol::channel::unbounded::<Win32Event>();
    start_win32_thread(
        cfg.hotkey.clone(),
        cfg.target_processes.clone(),
        cfg.peek_exclude_processes.clone(),
        cfg.auto_peek_line,
        popup_open_atomic.clone(),
        paste_in_flight.clone(),
        config_path.clone(),
        tx,
    );

    let (watcher_tx, watcher_rx) = smol::channel::unbounded::<WatcherEvent>();
    let watcher_dirs = collect_watched_skill_dirs(&cfg);
    let watcher_handle = Rc::new(RefCell::new(DirWatcher::start(
        watcher_dirs,
        config_path.clone(),
        watcher_tx,
    )));

    let initial_light = cfg.is_light_theme();
    let initial_prefix = cfg.normalized_prefix();
    let initial_use_vi = !cfg.language.eq_ignore_ascii_case("en");
    let initial_between = cfg.cursor_between_skill_and_flags;
    let state_path = resolve_state_path(&config_path);
    let shared_state = SharedStateStore::load_shared(&state_path);
    let rt = Rc::new(RefCell::new(RuntimeState::from_initial(
        cfg.clone(),
        &config_path,
    )));
    let idx = Rc::new(RefCell::new(SkillIndex::new(cfg)));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_quit_mode(QuitMode::Explicit);
            Theme::change(
                if initial_light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                },
                None,
                cx,
            );

            let active_popup: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            let project_gen: Rc<Cell<u64>> = Rc::new(Cell::new(0));
            let global_gen: Rc<Cell<u64>> = Rc::new(Cell::new(0));
            let session_counter: Rc<Cell<u64>> = Rc::new(Cell::new(0));
            let pending_session: Rc<RefCell<Option<ActiveSession>>> = Rc::new(RefCell::new(None));
            let pending_confirm_cancel: Rc<RefCell<Option<Rc<Cell<bool>>>>> =
                Rc::new(RefCell::new(None));
            let prewarmed: Rc<RefCell<Option<PrewarmedPalette>>> = Rc::new(RefCell::new(None));
            let cached_project_title: Rc<RefCell<Option<CachedTitleProject>>> =
                Rc::new(RefCell::new(None));

            let shutdown_app = {
                let watcher_c = watcher_handle.clone();
                Rc::new(move |cx: &mut App| {
                    let _ = perf::flush_to_disk();
                    if let Some(mut w) = watcher_c.borrow_mut().take() {
                        w.shutdown();
                    }
                    win32::shutdown_tray();
                    cx.quit();
                })
            };

            let prewarmed_for_done = prewarmed.clone();
            let pending_for_done = pending_session.clone();
            let cancel_for_done = pending_confirm_cancel.clone();
            let active_for_done = active_popup.clone();
            let popup_atomic_for_done = popup_open_atomic.clone();
            let paste_for_done = paste_in_flight.clone();
            let proj_gen_for_done = project_gen.clone();
            let rt_for_done = rt.clone();
            let shared_for_done = shared_state.clone();

            let hide_and_complete: DoneCallback =
                Rc::new(move |res, _win, cx| {
                    let popup_hwnd = prewarmed_for_done
                        .borrow()
                        .as_ref()
                        .map(|p| p.hwnd)
                        .unwrap_or(0);
                    let Some(session) = pending_for_done.borrow_mut().take() else {
                        // Even if no active session remains, `Esc` / `WM_CLOSE` must still hide a visible popup
                        // and cancel any in-flight confirm-key wait before paste starts.
                        if res.is_none() {
                            if let Some(flag) = cancel_for_done.borrow_mut().take() {
                                flag.set(true);
                            }
                            let active_async = active_for_done.clone();
                            let popup_atomic_async = popup_atomic_for_done.clone();
                            cx.spawn(async move |_| {
                                win32::hide_popup_and_restore_target(popup_hwnd, 0, false);
                                set_popup_active(&active_async, &popup_atomic_async, false);
                            })
                            .detach();
                        }
                        return;
                    };
                    let should_paste = should_paste_session(res.is_some(), &session);
                    proj_gen_for_done.set(proj_gen_for_done.get().wrapping_add(1));

                    let track_frec = rt_for_done.borrow().track_frecency;
                    let paste_cfg = if should_paste {
                        let rt_snap = rt_for_done.borrow();
                        Some((
                            rt_snap.paste_delay_ms,
                            rt_snap.codex_auto_tab,
                            rt_snap.codex_char_delay_ms,
                            rt_snap.codex_tab_delay_ms,
                        ))
                    } else {
                        None
                    };

                    let confirm_cancel = if should_paste {
                        paste_for_done.store(true, Ordering::Release);
                        let tok = Rc::new(Cell::new(false));
                        *cancel_for_done.borrow_mut() = Some(tok.clone());
                        Some(tok)
                    } else {
                        None
                    };

                    // Run Win32 hide/restore and paste dispatch on a subsequent foreground turn so
                    // PaletteView's entity lease, AppCell borrow, and gpui-fast's `callbacks.input`
                    // are completely released first (never call `pw.view.update` synchronously inside `on_done`).
                    let active_async = active_for_done.clone();
                    let popup_atomic_async = popup_atomic_for_done.clone();
                    let paste_async = paste_for_done.clone();
                    let shared_async = shared_for_done.clone();
                    let cancel_slot_async = cancel_for_done.clone();
                    cx.spawn(async move |_| {
                        if let Some(cancel_tok) = &confirm_cancel {
                            if win32::are_confirm_keys_down() {
                                let deadline =
                                    std::time::Instant::now() + Duration::from_millis(400);
                                while std::time::Instant::now() < deadline
                                    && !cancel_tok.get()
                                    && win32::are_confirm_keys_down()
                                {
                                    smol::Timer::after(Duration::from_millis(10)).await;
                                }
                                if !cancel_tok.get() {
                                    smol::Timer::after(Duration::from_millis(25)).await;
                                }
                            }
                            if cancel_slot_async
                                .borrow()
                                .as_ref()
                                .is_some_and(|c| Rc::ptr_eq(c, cancel_tok))
                            {
                                *cancel_slot_async.borrow_mut() = None;
                            }
                            if should_abort_paste(cancel_tok.get()) {
                                paste_async.store(false, Ordering::Release);
                                win32::hide_popup_and_restore_target(popup_hwnd, 0, false);
                                set_popup_active(&active_async, &popup_atomic_async, false);
                                return;
                            }
                        }

                        win32::hide_popup_and_restore_target(
                            popup_hwnd,
                            session.target_hwnd,
                            should_paste,
                        );
                        if let Some(payload) = res {
                            if let Some((
                                paste_delay,
                                codex_auto_tab,
                                codex_char_delay,
                                codex_tab_delay,
                            )) = paste_cfg
                            {
                                set_popup_active(&active_async, &popup_atomic_async, false);
                                let skill_name = payload.skill_name.clone();
                                let target_hwnd = session.target_hwnd;
                                std::thread::spawn(move || {
                                    let _guard = PasteFlightGuard(paste_async);
                                    paste_text_to_window(
                                        target_hwnd,
                                        &payload.text,
                                        payload.cursor_left_steps,
                                        paste_delay,
                                        codex_auto_tab,
                                        codex_char_delay,
                                        codex_tab_delay,
                                    );
                                    record_frecency_async(shared_async, skill_name, track_frec);
                                });
                            } else {
                                set_popup_active(&active_async, &popup_atomic_async, false);
                                let skill_name = payload.skill_name.clone();
                                std::thread::spawn(move || {
                                    let _ = win32::copy_to_clipboard(&payload.text);
                                    if track_frec && let Some(name) = skill_name {
                                        shared_async.record_use(&name, now_unix_secs());
                                    }
                                });
                            }
                        } else {
                            set_popup_active(&active_async, &popup_atomic_async, false);
                        }
                    })
                    .detach();
                });

            let hide_on_close_cb = hide_and_complete.clone();
            let shutdown_for_quit = shutdown_app.clone();
            let open_task = spawn_palette_window(
                None,
                initial_prefix,
                idx.clone(),
                rt.clone(),
                config_path.clone(),
                shared_state.clone(),
                initial_use_vi,
                initial_light,
                initial_between,
                true,
                false,
                None,
                Some(active_popup.clone()),
                Some(watcher_handle.clone()),
                Some(global_gen.clone()),
                {
                    let cb = hide_and_complete.clone();
                    move |res, win, cx| cb(res, win, cx)
                },
                move |win, cx| {
                    hide_on_close_cb(None, win, cx);
                    false
                },
                move |_, cx| shutdown_for_quit(cx),
                cx,
            );

            // Store pre-warmed handle without calling `ShowWindow` (`show: false` keeps frame 0 hidden).
            let prewarmed_init = prewarmed.clone();
            let idx_init = idx.clone();
            let shutdown_for_init = shutdown_app.clone();
            cx.spawn(async move |cx| {
                match open_task.await {
                    Ok((handle, view, hwnd)) => {
                        *prewarmed_init.borrow_mut() = Some(PrewarmedPalette {
                            window_handle: handle,
                            view: view.clone(),
                            hwnd,
                        });
                        if idx_init.borrow().has_scanned_global() {
                            let snap = idx_init.borrow().cached_snapshot();
                            cx.update(move |cx| {
                                view.update(cx, |v, cx| v.apply_async_snapshot(snap, cx));
                            });
                        }
                    }
                    Err(err) => {
                        eprintln!("Failed to initialize pre-warmed palette window: {err}");
                        cx.update(move |cx| shutdown_for_init(cx));
                    }
                }
            })
            .detach();

            // Project overlay async channel
            type ProjReadyMsg = (u64, isize, String, Option<PathBuf>, Vec<ScannedSource>);
            let (proj_tx, proj_rx) = smol::channel::unbounded::<ProjReadyMsg>();
            {
                let idx_p = idx.clone();
                let proj_gen_p = project_gen.clone();
                let prewarmed_p = prewarmed.clone();
                let cache_title_p = cached_project_title.clone();
                cx.spawn(async move |cx| {
                    while let Ok((gen_id, target_hwnd, title, dir_opt, scanned)) =
                        proj_rx.recv().await
                    {
                        if gen_id != proj_gen_p.get() {
                            continue;
                        }
                        *cache_title_p.borrow_mut() = Some(CachedTitleProject {
                            hwnd: target_hwnd,
                            title,
                            project_dir: dir_opt.clone(),
                        });
                        if let Some(proj_dir) = dir_opt {
                            let snap = idx_p.borrow_mut().apply_project_overlay(proj_dir, scanned);
                            if let Some(pw) = prewarmed_p.borrow().as_ref() {
                                let view = pw.view.clone();
                                cx.update(move |cx| {
                                    view.update(cx, |v, cx| v.apply_async_snapshot(snap, cx));
                                });
                            }
                        }
                    }
                })
                .detach();
            }

            // Global background rescan channel triggered by DirWatcher
            let (global_scan_tx, global_scan_rx) =
                std::sync::mpsc::channel::<(u64, Vec<ScannedSource>)>();
            {
                let (async_g_tx, async_g_rx) =
                    smol::channel::unbounded::<(u64, Vec<ScannedSource>)>();
                std::thread::spawn(move || {
                    while let Ok(msg) = global_scan_rx.recv() {
                        if async_g_tx.send_blocking(msg).is_err() {
                            break;
                        }
                    }
                });
                let idx_g = idx.clone();
                let prewarmed_g = prewarmed.clone();
                let global_gen_g = global_gen.clone();
                cx.spawn(async move |cx| {
                    while let Ok((gen_id, scanned)) = async_g_rx.recv().await {
                        if gen_id != global_gen_g.get() {
                            continue;
                        }
                        let snap = idx_g.borrow_mut().apply_global_scanned(scanned);
                        if let Some(pw) = prewarmed_g.borrow().as_ref() {
                            let view = pw.view.clone();
                            cx.update(move |cx| {
                                view.update(cx, |v, cx| v.apply_async_snapshot(snap, cx));
                            });
                        }
                    }
                })
                .detach();
            }

            let init_gen = global_gen.get().wrapping_add(1);
            global_gen.set(init_gen);
            global_skills_channel_send(init_gen, rt.borrow().current_cfg(), global_scan_tx.clone());

            // Watcher event listener
            {
                let rt_w = rt.clone();
                let idx_w = idx.clone();
                let shared_w = shared_state.clone();
                let prewarmed_w = prewarmed.clone();
                let watcher_w = watcher_handle.clone();
                let cfg_path_w = config_path.clone();
                let gtx = global_scan_tx.clone();
                let global_gen_w = global_gen.clone();
                let cache_title_w = cached_project_title.clone();
                cx.spawn(async move |cx| {
                    while let Ok(ev) = watcher_rx.recv().await {
                        match ev {
                            WatcherEvent::SkillsChanged => {
                                let ggen = global_gen_w.get().wrapping_add(1);
                                global_gen_w.set(ggen);
                                let cfg_snap = rt_w.borrow().current_cfg();
                                global_skills_channel_send(ggen, cfg_snap, gtx.clone());
                            }
                            WatcherEvent::ConfigOrLocaleChanged => {
                                let (new_cfg, any_ui_changed, cfg_changed) =
                                    rt_w.borrow_mut().sync_from_disk(false);
                                if !any_ui_changed {
                                    continue;
                                }
                                let ui_sync = rt_w.borrow().to_ui_sync();
                                let index_changed = if cfg_changed {
                                    *cache_title_w.borrow_mut() = None;
                                    win32::notify_win32_reload();
                                    let changed = idx_w.borrow_mut().update_config((*new_cfg).clone());
                                    if changed {
                                        reconcile_watcher(&watcher_w, &new_cfg, &cfg_path_w);
                                    }
                                    changed
                                } else {
                                    false
                                };
                                if index_changed {
                                    let ggen = global_gen_w.get().wrapping_add(1);
                                    global_gen_w.set(ggen);
                                    global_skills_channel_send(ggen, new_cfg, gtx.clone());
                                }
                                if let Some(pw) = prewarmed_w.borrow().as_ref() {
                                    let handle = pw.window_handle;
                                    let view = pw.view.clone();
                                    cx.update(move |cx| {
                                        let _ = cx.update_window(handle, |_, win, cx| {
                                            view.update(cx, |v, cx| {
                                                v.apply_runtime_sync(ui_sync, None, win, cx)
                                            });
                                        });
                                    });
                                }
                            }
                            WatcherEvent::ExternalStateChanged => {
                                let (st_snap, st_gen, changed) =
                                    shared_w.reload_if_changed(false);
                                if !changed {
                                    continue;
                                }
                                let ui_sync = rt_w.borrow().to_ui_sync();
                                if let Some(pw) = prewarmed_w.borrow().as_ref() {
                                    let handle = pw.window_handle;
                                    let view = pw.view.clone();
                                    cx.update(move |cx| {
                                        let _ = cx.update_window(handle, |_, win, cx| {
                                            view.update(cx, |v, cx| {
                                                v.apply_runtime_sync(
                                                    ui_sync,
                                                    Some((st_snap, st_gen)),
                                                    win,
                                                    cx,
                                                )
                                            });
                                        });
                                    });
                                }
                            }
                        }
                    }
                })
                .detach();
            }

            // Primary Win32 Hotkey / Tray event loop
            cx.spawn(async move |cx| {
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        Win32Event::Quit => {
                            let shutdown_c = shutdown_app.clone();
                            cx.update(move |cx| shutdown_c(cx));
                            break;
                        }
                        Win32Event::ReloadIndex => {
                            *cached_project_title.borrow_mut() = None;
                            global_gen.set(global_gen.get().wrapping_add(1));
                            let (snap, ui_sync, st_snap, st_gen) =
                                reload_all_state(&idx, &rt, &shared_state, true);
                            let cfg_snap = rt.borrow().current_cfg();
                            reconcile_watcher(&watcher_handle, &cfg_snap, &config_path);
                            if let Some(pw) = prewarmed.borrow().as_ref() {
                                let handle = pw.window_handle;
                                let view = pw.view.clone();
                                cx.update(move |cx| {
                                    let _ = cx.update_window(handle, |_, win, cx| {
                                        view.update(cx, |v, cx| {
                                            v.apply_async_snapshot(snap, cx);
                                            v.apply_runtime_sync(
                                                ui_sync,
                                                Some((st_snap, st_gen)),
                                                win,
                                                cx,
                                            );
                                        });
                                    });
                                });
                            }
                        }
                        Win32Event::OpenManualPicker { t0, t1_send_us } => {
                            if active_popup.get() {
                                if !paste_in_flight.load(Ordering::Acquire)
                                    && let Some(pw) = prewarmed.borrow().as_ref()
                                {
                                    let _ = win32::show_and_focus_sync(pw.hwnd);
                                }
                                continue;
                            }
                            if paste_in_flight.load(Ordering::Acquire) {
                                continue;
                            }
                            let t2_ui = perf::elapsed_us(t0);
                            let prep = cx.update(|cx| {
                                let pw = prewarmed.borrow().clone()?;
                                set_popup_active(&active_popup, &popup_open_atomic, true);
                                let sid = session_counter.get().wrapping_add(1);
                                session_counter.set(sid);
                                let pgen = project_gen.get().wrapping_add(1);
                                project_gen.set(pgen);

                                let (saved_cfg, _, cfg_changed) =
                                    rt.borrow_mut().sync_from_disk(false);
                                if cfg_changed {
                                    win32::notify_win32_reload();
                                    idx.borrow_mut().update_config((*saved_cfg).clone());
                                    reconcile_watcher(&watcher_handle, &saved_cfg, &config_path);
                                    *cached_project_title.borrow_mut() = None;
                                }
                                idx.borrow_mut().set_active_project_dir(None);
                                let snap = if idx.borrow().has_scanned_global() {
                                    idx.borrow_mut().refresh_snapshot_if_needed(false)
                                } else {
                                    idx.borrow().cached_snapshot()
                                };
                                let (st_snap, st_gen, _) = shared_state.reload_if_changed(false);
                                let ui_sync = rt.borrow().to_ui_sync();
                                let saved_prefix = ui_sync.invoke_prefix;
                                let skill_count = snap.skills.len();

                                *pending_session.borrow_mut() = Some(ActiveSession {
                                    target_hwnd: 0,
                                    is_manual: true,
                                    session_id: sid,
                                    copy_only_fallback: false,
                                });

                                let res = cx.update_window(pw.window_handle, |_, win, cx| {
                                    pw.view.update(cx, |v, cx| {
                                        v.reset_for_open(
                                            None,
                                            saved_prefix,
                                            snap,
                                            st_snap,
                                            st_gen,
                                            ui_sync,
                                            win,
                                            cx,
                                        );
                                    })
                                });
                                if res.is_err() {
                                    set_popup_active(&active_popup, &popup_open_atomic, false);
                                    *pending_session.borrow_mut() = None;
                                    return None;
                                }
                                let t3_reset = perf::elapsed_us(t0);
                                Some((pw.hwnd, sid, t3_reset, skill_count))
                            });

                            // AppCell borrow is now FREE so `ShowWindow` triggers synchronous `WM_SHOWWINDOW` draw!
                            if let Some((hwnd, sid, t3_reset, skill_count)) = prep {
                                let (dpi, same_dpi) =
                                    win32::position_centered_hidden(hwnd, 0, 920.0, 580.0);
                                let t4_pos = perf::elapsed_us(t0);
                                perf::begin_render_trace(PendingTrace {
                                    session_id: sid,
                                    t0,
                                    t1_win32_send_us: t1_send_us,
                                    t2_ui_recv_us: t2_ui,
                                    t3_reset_us: t3_reset,
                                    t4_pos_us: t4_pos,
                                    t5_show_focus_us: 0,
                                    target_dpi: dpi,
                                    same_dpi: u8::from(same_dpi),
                                    skill_count,
                                });
                                let _ = win32::show_and_focus_sync(hwnd);
                                perf::record_show_focus_done(sid, perf::elapsed_us(t0));
                            }
                        }
                        Win32Event::OpenPicker {
                            target_hwnd,
                            detected_prefix,
                            detected_skill,
                            window_title,
                            t0,
                            t1_send_us,
                        } => {
                            if active_popup.get() {
                                if !paste_in_flight.load(Ordering::Acquire) {
                                    if target_hwnd != 0
                                        && let Some(sess) = pending_session.borrow_mut().as_mut()
                                    {
                                        sess.target_hwnd = target_hwnd;
                                    }
                                    if let Some(pw) = prewarmed.borrow().as_ref() {
                                        let _ = win32::show_and_focus_sync(pw.hwnd);
                                    }
                                }
                                continue;
                            }
                            if paste_in_flight.load(Ordering::Acquire) {
                                continue;
                            }
                            let t2_ui = perf::elapsed_us(t0);
                            let prep = cx.update(|cx| {
                                let pw = prewarmed.borrow().clone()?;
                                set_popup_active(&active_popup, &popup_open_atomic, true);
                                let sid = session_counter.get().wrapping_add(1);
                                session_counter.set(sid);
                                let pgen = project_gen.get().wrapping_add(1);
                                project_gen.set(pgen);

                                let (saved_cfg, _, cfg_changed) =
                                    rt.borrow_mut().sync_from_disk(false);
                                if cfg_changed {
                                    win32::notify_win32_reload();
                                    idx.borrow_mut().update_config((*saved_cfg).clone());
                                    reconcile_watcher(&watcher_handle, &saved_cfg, &config_path);
                                    *cached_project_title.borrow_mut() = None;
                                }

                                let cached_proj = cached_project_title
                                    .borrow()
                                    .as_ref()
                                    .filter(|c| c.hwnd == target_hwnd && c.title == window_title)
                                    .map(|c| c.project_dir.clone());

                                let need_bg_proj = match cached_proj {
                                    Some(dir_opt) => {
                                        idx.borrow_mut().set_active_project_dir(dir_opt.clone());
                                        dir_opt.as_deref().is_some_and(|dir| {
                                            !idx.borrow().has_matching_project_overlay(dir)
                                        })
                                    }
                                    None => {
                                        idx.borrow_mut().set_active_project_dir(None);
                                        true
                                    }
                                };

                                if need_bg_proj && !window_title.trim().is_empty() {
                                    let ws_roots = saved_cfg.workspace_roots.clone();
                                    let title_bg = window_title.clone();
                                    let ptx = proj_tx.clone();
                                    std::thread::spawn(move || {
                                        let dir_opt = win32::resolve_project_dir_from_title(
                                            &title_bg, &ws_roots,
                                        );
                                        let scanned = dir_opt
                                            .as_deref()
                                            .map(scan_project_sources_only)
                                            .unwrap_or_default();
                                        let _ = ptx.send_blocking((
                                            pgen,
                                            target_hwnd,
                                            title_bg,
                                            dir_opt,
                                            scanned,
                                        ));
                                    });
                                }

                                let snap = if idx.borrow().has_scanned_global() {
                                    idx.borrow_mut().refresh_snapshot_if_needed(false)
                                } else {
                                    idx.borrow().cached_snapshot()
                                };
                                let (st_snap, st_gen, _) = shared_state.reload_if_changed(false);
                                let ui_sync = rt.borrow().to_ui_sync();
                                let prefix = detected_prefix.unwrap_or(ui_sync.invoke_prefix);
                                let skill_count = snap.skills.len();

                                *pending_session.borrow_mut() = Some(ActiveSession {
                                    target_hwnd,
                                    is_manual: false,
                                    session_id: sid,
                                    copy_only_fallback: false,
                                });

                                let res = cx.update_window(pw.window_handle, |_, win, cx| {
                                    pw.view.update(cx, |v, cx| {
                                        v.reset_for_open(
                                            detected_skill,
                                            prefix,
                                            snap,
                                            st_snap,
                                            st_gen,
                                            ui_sync,
                                            win,
                                            cx,
                                        );
                                    })
                                });
                                if res.is_err() {
                                    set_popup_active(&active_popup, &popup_open_atomic, false);
                                    *pending_session.borrow_mut() = None;
                                    return None;
                                }
                                let t3_reset = perf::elapsed_us(t0);
                                Some((pw.hwnd, sid, t3_reset, skill_count))
                            });

                            if let Some((hwnd, sid, t3_reset, skill_count)) = prep {
                                let (dpi, same_dpi) = win32::position_centered_hidden(
                                    hwnd,
                                    target_hwnd,
                                    920.0,
                                    580.0,
                                );
                                let t4_pos = perf::elapsed_us(t0);
                                perf::begin_render_trace(PendingTrace {
                                    session_id: sid,
                                    t0,
                                    t1_win32_send_us: t1_send_us,
                                    t2_ui_recv_us: t2_ui,
                                    t3_reset_us: t3_reset,
                                    t4_pos_us: t4_pos,
                                    t5_show_focus_us: 0,
                                    target_dpi: dpi,
                                    same_dpi: u8::from(same_dpi),
                                    skill_count,
                                });
                                let focused = win32::show_and_focus_sync(hwnd);
                                perf::record_show_focus_done(sid, perf::elapsed_us(t0));
                                if !focused
                                    && let Some(sess) = pending_session.borrow_mut().as_mut()
                                    && sess.session_id == sid
                                {
                                    // UIPI (elevated Admin target) blocked focus -> safe copy-only fallback.
                                    sess.copy_only_fallback = true;
                                }
                            }
                        }
                    }
                }
            })
            .detach();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn should_paste_session_respects_payload_manual_and_uipi_fallback() {
        let normal = ActiveSession {
            target_hwnd: 1234,
            is_manual: false,
            session_id: 1,
            copy_only_fallback: false,
        };
        assert!(should_paste_session(true, &normal));
        assert!(!should_paste_session(false, &normal));

        let manual = ActiveSession {
            is_manual: true,
            ..normal.clone()
        };
        assert!(!should_paste_session(true, &manual));

        let fallback = ActiveSession {
            copy_only_fallback: true,
            ..normal
        };
        assert!(!should_paste_session(true, &fallback));
    }

    #[::core::prelude::v1::test]
    fn pending_session_take_is_idempotent_for_duplicate_completion() {
        let pending: Rc<RefCell<Option<ActiveSession>>> = Rc::new(RefCell::new(Some(
            ActiveSession {
                target_hwnd: 42,
                is_manual: false,
                session_id: 7,
                copy_only_fallback: false,
            },
        )));

        let first = pending.borrow_mut().take();
        let second = pending.borrow_mut().take();
        assert!(first.is_some());
        assert!(second.is_none());
    }

    #[::core::prelude::v1::test]
    fn paste_flight_guard_clears_flag_on_drop() {
        let flag = Arc::new(AtomicBool::new(true));
        {
            let _guard = PasteFlightGuard(flag.clone());
            assert!(flag.load(Ordering::Acquire));
        }
        assert!(!flag.load(Ordering::Acquire));
    }

    #[::core::prelude::v1::test]
    fn confirm_wait_cancellation_aborts_pending_paste() {
        let pending_confirm_cancel: Rc<RefCell<Option<Rc<Cell<bool>>>>> =
            Rc::new(RefCell::new(None));
        let token = Rc::new(Cell::new(false));
        *pending_confirm_cancel.borrow_mut() = Some(token.clone());

        assert!(!should_abort_paste(token.get()));

        if let Some(flag) = pending_confirm_cancel.borrow_mut().take() {
            flag.set(true);
        }
        assert!(should_abort_paste(token.get()));
    }
}
