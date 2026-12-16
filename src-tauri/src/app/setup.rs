use crate::app::state::AppState;
use crate::constants::PRODUCT_NAME;
use crate::domain::watch;
use crate::platform::capture;
use tauri::{
    image::Image,
    menu::{AboutMetadata, CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, Manager,
};

/// Embedded so `tauri:dev` always uses our artwork (not a stale default icon).
const APP_ICON_PNG: &[u8] = include_bytes!("../../icons/icon.png");

fn app_icon() -> Image<'static> {
    Image::from_bytes(APP_ICON_PNG).expect("app icon png")
}

/// macOS dock icon for naked `cargo run` / `tauri:dev` binaries.
#[cfg(target_os = "macos")]
fn apply_dock_icon(png_bytes: &[u8]) {
    use cocoa::appkit::NSImage;
    use cocoa::base::{id, nil};
    use cocoa::foundation::NSData;
    use objc::{msg_send, sel, sel_impl};

    unsafe {
        let data = NSData::dataWithBytes_length_(
            nil,
            png_bytes.as_ptr() as *const std::os::raw::c_void,
            png_bytes.len() as u64,
        );
        let image = NSImage::initWithData_(NSImage::alloc(nil), data);
        if image == nil {
            return;
        }
        let app: id = msg_send![objc::class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, setApplicationIconImage: image];
    }
}

/// Minimal menu bar: About shows name, version, and copyright only (no vendor blurb).
#[cfg(target_os = "macos")]
fn install_app_menu(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let version = app.package_info().version.to_string();
    let about = AboutMetadata {
        name: Some(PRODUCT_NAME.to_string()),
        version: Some(version),
        copyright: Some("Copyright © Theo Kwag".to_string()),
        ..Default::default()
    };
    let app_menu = Submenu::with_items(
        app,
        PRODUCT_NAME,
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    // ⌘W closes the front window only; the main one just hides (see `CloseRequested`).
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::close_window(app, None)?],
    )?;
    let menu = Menu::with_items(app, &[&app_menu, &edit_menu, &window_menu])?;
    app.set_menu(menu)?;
    Ok(())
}

pub fn setup_app(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    crate::platform::launch_agent::refresh_if_enabled();
    crate::platform::keyboards::start();
    crate::platform::lifecycle::start_permission_guard();
    app.state::<AppState>().engine.start();

    capture::register_app_handle(app.handle().clone());
    crate::platform::input_monitor::warmup_emit_pipeline();
    let profile = app.state::<AppState>().engine.profile();
    if watch::needs_os_event_watch(&profile) || crate::platform::input_monitor::enabled() {
        capture::ensure_watch_tap();
    }
    // Ball scroll and scroll speed/invert work on OS events from any device.
    crate::platform::suppress::ensure_started();
    #[cfg(target_os = "macos")]
    install_app_menu(app)?;

    let show_i = MenuItem::with_id(
        app,
        "show",
        &format!("Open {PRODUCT_NAME}"),
        true,
        None::<&str>,
    )?;
    // Global pause (was the "Link" switch in Settings): all triggers off, app stays up.
    let paused = !app.state::<AppState>().engine.profile().enabled;
    let pause_i = CheckMenuItem::with_id(app, "pause", "Pause Linkly", true, paused, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &pause_i, &quit_i])?;
    let pause_item = pause_i.clone();

    let icon = app_icon();
    #[cfg(target_os = "macos")]
    apply_dock_icon(APP_ICON_PNG);

    let _tray = TrayIconBuilder::with_id("main")
        .icon(icon.clone())
        .menu(&menu)
        .tooltip(PRODUCT_NAME)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "pause" => toggle_pause(app, &pause_item),
            "quit" => {
                app.exit(0);
            }
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;
    crate::platform::app_bus::sync_tray_visible(!profile.hide_menu_bar_icon);

    // After a permission relaunch the user is looking at the window — keep it visible.
    let relaunched = std::env::args().any(|arg| arg == crate::constants::RELAUNCH_ARG);
    let start_minimized = app.state::<AppState>().engine.profile().start_minimized && !relaunched;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(icon);
        let _ = window.set_title(crate::constants::PRODUCT_NAME);
        if start_minimized {
            let _ = window.hide();
            mark_started_hidden();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }

    Ok(())
}

/// When the app started hidden (login launch), a reopen/second-instance signal in the
/// first moments is the login sequence itself (e.g. a leftover Login Item), not the user.
static STARTED_HIDDEN_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
const STARTUP_QUIET: std::time::Duration = std::time::Duration::from_secs(20);

fn mark_started_hidden() {
    let _ = STARTED_HIDDEN_AT.set(std::time::Instant::now());
}

/// Bring the main window forward for a Dock click / reopen / second launch, except
/// right after a hidden start.
pub fn show_main_window_on_reopen(app: &tauri::AppHandle) {
    if STARTED_HIDDEN_AT
        .get()
        .is_some_and(|at| at.elapsed() < STARTUP_QUIET)
    {
        log::info!("ignoring reopen during hidden startup");
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Tray "Pause Linkly": flip `profile.enabled`, persist, and tell the UI.
fn toggle_pause(app: &tauri::AppHandle, item: &CheckMenuItem<tauri::Wry>) {
    let engine = &app.state::<AppState>().engine;
    let mut profile = engine.profile();
    profile.enabled = !profile.enabled;
    let paused = !profile.enabled;
    match crate::commands::apply_profile(engine, profile.clone()) {
        Ok(()) => {
            let _ = item.set_checked(paused);
            crate::platform::app_bus::emit("profile-updated", profile);
        }
        Err(err) => {
            log::warn!("pause toggle failed: {err}");
            let _ = item.set_checked(!paused);
        }
    }
}
