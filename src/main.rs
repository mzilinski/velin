//! Velin - a block-based Markdown editor built with GPUI.
//!
//! Reads file paths from command-line arguments and opens them as tabs of one
//! GPUI window. With no arguments, startup preferences select a recent file or
//! an empty document; macOS open-file events can replace that startup choice.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::borrow::Cow;
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "macos")]
use futures::{StreamExt, channel::mpsc};
use gpui::*;

mod app_identity;
mod app_menu;
mod atomic_write;
mod clipboard;
mod components;
mod config;
mod editor;
mod export;
mod file_associations;
#[cfg(any(target_os = "macos", test))]
mod file_url;
mod fonts;
mod help;
mod i18n;
mod ime;
mod net;
mod perf_log;
mod spellcheck;
mod text_file;
mod text_offsets;
mod theme;
mod updater;
mod window_chrome;
mod window_pin;

use app_menu::{init as init_app_menu, open_editor_window};
use components::init_with_keybindings as init_editor;
#[cfg(target_os = "macos")]
use file_url::parse_file_url;
use i18n::I18nManager;
use theme::ThemeManager;

/// Serves the workspace and titlebar SVGs embedded in the executable.
struct VelinAssets;

/// Opens the preferred recent Markdown file, falling back to an empty document.
fn open_startup_window(cx: &mut App, startup_open: config::StartupOpenPreference) {
    open_startup_document(cx, startup_open);
    app_menu::restore_session_drafts(cx);
}

fn open_startup_document(cx: &mut App, startup_open: config::StartupOpenPreference) {
    if startup_open == config::StartupOpenPreference::LastOpenedFile
        && let Some(path) = config::first_existing_recent_markdown_file()
    {
        match text_file::read_text_file(&path) {
            Ok(markdown) => {
                open_editor_window(cx, markdown, Some(path));
                return;
            }
            Err(err) => {
                eprintln!(
                    "failed to read last opened file '{}': {err}",
                    path.display()
                );
            }
        }
    }

    open_editor_window(cx, String::new(), None);
}

impl AssetSource for VelinAssets {
    /// Returns embedded bytes for known icon paths, or `None` for other assets.
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        match path {
            "icon/workspace/folder.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/workspace/folder.svg"
            )))),
            "icon/workspace/markdown.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/workspace/markdown.svg"
            )))),
            "icon/titlebar/chrome-close.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/titlebar/chrome-close.svg"
            )))),
            "icon/titlebar/chrome-minimize.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/titlebar/chrome-minimize.svg"
            )))),
            "icon/titlebar/chrome-maximize.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/titlebar/chrome-maximize.svg"
            )))),
            "icon/titlebar/chrome-restore.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icon/titlebar/chrome-restore.svg"
            )))),
            _ => Ok(None),
        }
    }

    /// Returns no directory entries; embedded assets are loaded by exact path.
    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Parses CLI options, initializes app services, and opens startup documents.
fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    if args
        .get(1)
        .is_some_and(|arg| arg == updater::install::HELPER_FLAG)
    {
        let result = if args.len() == 4 {
            updater::install::run_helper(std::path::Path::new(&args[2]), &args[3])
        } else {
            Err(anyhow::anyhow!("invalid updater arguments"))
        };
        if let Err(error) = result {
            println!("ERROR {error:#}");
            std::process::exit(1);
        }
        return;
    }
    let startup_update_error = if args
        .get(1)
        .is_some_and(|arg| arg == updater::install::FINISH_FLAG)
    {
        if args.len() < 4 {
            return;
        }
        let result = updater::install::finish(std::path::Path::new(&args[2]), &args[3]);
        args.drain(1..4);
        match result {
            Ok(error) => error,
            Err(error) => Some(error.to_string()),
        }
    } else {
        None
    };

    // Parse command-line arguments
    let mut detach = false;
    let mut input_paths = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                input_paths.extend(args[i + 1..].iter().map(PathBuf::from));
                break;
            }
            "--version" | "-v" => {
                println!("velin {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!(
                    "velin {} - A block-based Markdown editor",
                    env!("CARGO_PKG_VERSION")
                );
                println!();
                println!("USAGE:");
                println!("    velin [OPTIONS] [FILES...]");
                println!();
                println!("OPTIONS:");
                println!("    -v, --version    Print version information");
                println!("    -h, --help       Print this help message");
                println!("    -d, --detach     Launch in background (non-blocking)");
                println!();
                println!("FILES:");
                println!("    One or more markdown files to open. If no files are specified,");
                println!(
                    "    opens an empty document. A folder is opened as the workspace folder."
                );
                return;
            }
            "--detach" | "-d" => {
                detach = true;
            }
            option if option.starts_with('-') => {
                eprintln!("Unknown option: {}", option);
                std::process::exit(1);
            }
            path => {
                input_paths.push(PathBuf::from(path));
            }
        }
        i += 1;
    }

    #[cfg(not(target_os = "macos"))]
    let _ = detach;

    // On macOS, detach from terminal if requested
    // TODO: Other platforms may also need to be adapted
    #[cfg(target_os = "macos")]
    if detach {
        use std::process::Command;

        // Re-launch the application in the background without the --detach flag
        let exe_path = std::env::current_exe().expect("Failed to get executable path");
        let non_detach_args: Vec<String> = args
            .iter()
            .filter(|arg| *arg != "--detach" && *arg != "-d")
            .cloned()
            .collect();

        // Never waited for on purpose: this process exits right away and
        // the detached one is adopted by launchd.
        #[allow(clippy::zombie_processes)]
        Command::new(exe_path)
            .args(&non_detach_args[1..])
            .spawn()
            .expect("Failed to detach process");

        return;
    }

    #[cfg(target_os = "macos")]
    let (open_file_tx, mut open_file_rx) = mpsc::unbounded::<PathBuf>();
    #[cfg(target_os = "macos")]
    let open_file_requested = Arc::new(AtomicBool::new(false));

    let app = gpui_platform::application().with_assets(VelinAssets);

    #[cfg(target_os = "macos")]
    {
        let open_file_requested_for_callback = open_file_requested.clone();
        app.on_open_urls(move |urls| {
            for url in urls {
                let Some(path) = parse_file_url(&url) else {
                    continue;
                };
                open_file_requested_for_callback.store(true, Ordering::SeqCst);
                let _ = open_file_tx.unbounded_send(path);
            }
        });
    }

    app.run(move |cx: &mut App| {
        perf_log::start(cx);
        let startup = perf_log::Span::new("Start: Einstellungen, Themes, Wörterbuch, Menüs");
        let preferences = config::load_or_create_app_preferences().unwrap_or_else(|err| {
            eprintln!("failed to initialize app preferences: {err}");
            Default::default()
        });
        I18nManager::init_with_language_id(cx, &preferences.default_language_id);
        ThemeManager::init_with_theme_id(cx, &preferences.default_theme_id);
        config::init_appearance_themes(cx, preferences.appearance_themes.clone());
        components::svg_cache::spawn_svg_cache_cleanup();
        fonts::FontSettings::init(cx, preferences.fonts.clone());
        config::EditorSettings::init(cx, preferences.show_table_headers);
        cx.global_mut::<ThemeManager>()
            .set_zoom(f32::from(preferences.writing.zoom_percent) / 100.0);
        spellcheck::SpellChecker::init(cx, &preferences.writing.spellcheck_language);
        config::SessionDrafts::init(cx);
        net::install_http_client(cx);
        init_editor(cx, &preferences.keybindings);
        init_app_menu(cx);
        drop(startup);
        updater::init(cx, preferences.auto_download_updates, startup_update_error);

        #[cfg(target_os = "macos")]
        cx.spawn(async move |cx| {
            while let Some(path) = open_file_rx.next().await {
                cx.update(move |cx| {
                    if let Err(err) = app_menu::open_file_in_tab(cx, &path) {
                        eprintln!("failed to open '{}': {err}", path.display());
                    }
                });
            }
        })
        .detach();

        if input_paths.is_empty() {
            #[cfg(target_os = "macos")]
            {
                let startup_open = preferences.startup_open;
                let open_file_requested = open_file_requested.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(150))
                        .await;
                    if !open_file_requested.load(Ordering::SeqCst) {
                        cx.update(move |cx| open_startup_window(cx, startup_open));
                    }
                })
                .detach();
            }

            #[cfg(not(target_os = "macos"))]
            open_startup_window(cx, preferences.startup_open);

            return;
        }

        let mut startup_window: Option<WindowHandle<editor::EditorWindow>> = None;
        let mut imports = Vec::new();
        let mut folder = None;
        for path in &input_paths {
            let absolute_path = if path.is_absolute() {
                path.clone()
            } else {
                match std::env::current_dir() {
                    Ok(cwd) => cwd.join(path),
                    Err(_) => path.clone(),
                }
            };

            // A folder becomes the workspace folder of the window, the last
            // one wins.
            if absolute_path.is_dir() {
                folder = Some(absolute_path);
                continue;
            }
            if text_file::is_import_document(&absolute_path) {
                imports.push(absolute_path);
                continue;
            }
            let markdown = match text_file::read_text_file(&absolute_path) {
                Ok(content) => {
                    if let Err(err) = config::record_recent_file(&absolute_path) {
                        eprintln!("failed to update recent file history: {err}");
                    }
                    content
                }
                // A file that does not exist yet opens empty and is created
                // on save.
                Err(err) if !absolute_path.exists() => {
                    eprintln!(
                        "failed to read '{}': {err:#}. opened as empty document.",
                        absolute_path.display()
                    );
                    String::new()
                }
                // Never bind an existing file that could not be read to an
                // empty document: saving it would overwrite the file.
                Err(err) => {
                    eprintln!("failed to read '{}': {err:#}", absolute_path.display());
                    perf_log::note(format!("Start: {err:#}"));
                    continue;
                }
            };
            match startup_window {
                Some(handle) => {
                    let _ = handle.update(cx, |host, window, cx| {
                        host.open_document(markdown, Some(absolute_path), window, cx);
                    });
                }
                None => {
                    startup_window = Some(open_editor_window(cx, markdown, Some(absolute_path)))
                }
            }
        }
        if startup_window.is_none() {
            open_editor_window(cx, String::new(), None);
        }
        if let Some(folder) = folder {
            app_menu::open_folder_in_current_window(cx, folder);
        }
        for path in imports {
            app_menu::import_document_in_tab(cx, path);
        }
        app_menu::restore_session_drafts(cx);
        app_menu::install_menus(cx);
        cx.refresh_windows();
    });
}
