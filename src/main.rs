#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

mod config;
mod i18n_vi;
mod palette_view;
mod skill_index;
mod theme;
mod win32;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;

use crate::config::{load_or_create_config, resolve_config_path};
use crate::i18n_vi::ViLocaleMap;
use crate::palette_view::PaletteView;
use crate::skill_index::{SkillIndex, discover_skill_sources};
use crate::win32::{SingleInstanceMutex, Win32Event, paste_text_to_window, start_win32_thread};

fn open_palette_window(
    initial_skill: Option<String>,
    index: Rc<RefCell<SkillIndex>>,
    config_path: std::path::PathBuf,
    vi_map: ViLocaleMap,
    use_vi: bool,
    on_done: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(780.), px(540.)), cx)),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: true,
        focus: true,
        show: true,
        window_background: WindowBackgroundAppearance::Transparent,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        thermal_frame_interval: None,
        ..Default::default()
    };

    let idx_for_reload = index.clone();
    let cfg_path_for_reload = config_path.clone();

    gpui_kit::open_window(options, cx, move |window, cx| {
        let mut idx_borrow = index.borrow_mut();
        cx.new(|cx| {
            PaletteView::new(
                initial_skill,
                &mut idx_borrow,
                config_path.clone(),
                vi_map.clone(),
                use_vi,
                on_done,
                move || {
                    let new_cfg = load_or_create_config(&cfg_path_for_reload);
                    let mut idx = idx_for_reload.borrow_mut();
                    idx.update_config(new_cfg);
                    idx.refresh(true);
                    (
                        idx.list_skills(),
                        idx.detected_agents().to_vec(),
                        idx.scanned_paths().to_vec(),
                    )
                },
                |p| {
                    win32::open_file_in_shell(p);
                },
                |_win, cx| {
                    win32::shutdown_tray();
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    cx.quit();
                    std::process::exit(0);
                },
                window,
                cx,
            )
        })
    })
    .detach_and_log_err(cx);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let config_path = resolve_config_path();
    let cfg = load_or_create_config(&config_path);

    if args.iter().any(|a| a == "--check") {
        let mut idx = SkillIndex::new(cfg.clone());
        let skills = idx.list_skills();
        let sources = discover_skill_sources(&cfg);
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
        return;
    }

    let test_idx = args.iter().position(|a| a == "--test-popup");
    if let Some(pos) = test_idx {
        let initial_skill = args.get(pos + 1).cloned().filter(|s| !s.is_empty());
        let use_vi = !cfg.language.eq_ignore_ascii_case("en");
        let vi_map = ViLocaleMap::load(&config_path);
        let idx = Rc::new(RefCell::new(SkillIndex::new(cfg)));
        gpui_kit::application()
            .with_assets(gpui_kit::assets::Assets)
            .run(move |cx| {
                gpui_kit::init(cx);
                Theme::change(ThemeMode::Dark, None, cx);
                open_palette_window(
                    initial_skill,
                    idx,
                    config_path,
                    vi_map,
                    use_vi,
                    |res, _win, cx| {
                        if let Some(txt) = res {
                            print!("{txt}");
                        }
                        cx.quit();
                    },
                    cx,
                );
            });
        return;
    }

    let _mutex = SingleInstanceMutex::acquire("Local\\AgentSkillPaletteRsMutex");
    if _mutex.already_running {
        return;
    }

    let (tx, rx) = smol::channel::unbounded::<Win32Event>();
    start_win32_thread(
        cfg.hotkey.clone(),
        cfg.target_processes.clone(),
        cfg.auto_peek_line,
        config_path.clone(),
        tx,
    );

    let paste_delay = cfg.paste_delay_ms;
    let use_vi = !cfg.language.eq_ignore_ascii_case("en");
    let vi_map = ViLocaleMap::load(&config_path);
    let idx = Rc::new(RefCell::new(SkillIndex::new(cfg)));
    idx.borrow_mut().refresh(false);

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            // Hidden 1x1 sentinel window keeps GPUI alive when the popup closes.
            let sentinel_opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(-32000.), px(-32000.)),
                    size: size(px(1.), px(1.)),
                })),
                titlebar: None,
                show: false,
                focus: false,
                ..Default::default()
            };
            gpui_kit::open_window(sentinel_opts, cx, |_, cx| cx.new(|_| EmptySentinel))
                .detach_and_log_err(cx);

            let active_popup: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));

            cx.spawn(async move |cx| {
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        Win32Event::Quit => {
                            let _ = cx.update(|cx| cx.quit());
                            break;
                        }
                        Win32Event::ReloadIndex => {
                            let new_cfg = load_or_create_config(&config_path);
                            let mut borrow = idx.borrow_mut();
                            borrow.update_config(new_cfg);
                            borrow.refresh(true);
                        }
                        Win32Event::OpenManualPicker => {
                            let active = active_popup.clone();
                            let idx_c = idx.clone();
                            let cfg_p = config_path.clone();
                            let vi_c = vi_map.clone();
                            let _ = cx.update(move |cx| {
                                if *active.borrow() {
                                    return;
                                }
                                *active.borrow_mut() = true;
                                let active_done = active.clone();
                                open_palette_window(
                                    None,
                                    idx_c,
                                    cfg_p,
                                    vi_c,
                                    use_vi,
                                    move |_, win, _| {
                                        *active_done.borrow_mut() = false;
                                        win.remove_window();
                                    },
                                    cx,
                                );
                            });
                        }
                        Win32Event::OpenPicker {
                            target_hwnd,
                            detected_skill,
                            anchor: _,
                        } => {
                            let active = active_popup.clone();
                            let idx_c = idx.clone();
                            let cfg_p = config_path.clone();
                            let vi_c = vi_map.clone();
                            let _ = cx.update(move |cx| {
                                if *active.borrow() {
                                    return;
                                }
                                *active.borrow_mut() = true;
                                let active_done = active.clone();
                                open_palette_window(
                                    detected_skill,
                                    idx_c,
                                    cfg_p,
                                    vi_c,
                                    use_vi,
                                    move |res, win, _| {
                                        *active_done.borrow_mut() = false;
                                        win.remove_window();
                                        if let Some(txt) = res {
                                            std::thread::spawn(move || {
                                                paste_text_to_window(target_hwnd, &txt, paste_delay);
                                            });
                                        }
                                    },
                                    cx,
                                );
                            });
                        }
                    }
                }
            })
            .detach();
        });
}

struct EmptySentinel;

impl Render for EmptySentinel {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
