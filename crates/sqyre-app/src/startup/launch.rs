//! Native window options and the eframe launch: saved geometry, renderer
//! choice, single-instance lock, X11 hooks, and the Windows GL fallback.

use crate::app::SqyreApp;
use crate::{services, startup};
use eframe::egui;
use sqyre_persist::UserSettings;
use sqyre_ui::settings::SettingsUi;

pub(crate) fn native_options() -> eframe::NativeOptions {
    // Saved geometry needs the settings file before eframe owns the viewport.
    let saved_window = UserSettings::load_default().unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: {
            let mut builder = egui::ViewportBuilder::default()
                .with_min_inner_size([100.0, 100.0])
                .with_title(sqyre_ports::APP_NAME)
                .with_app_id(startup::assets::APP_ID)
                .with_icon(startup::assets::app_icon())
                .with_decorations(saved_window.ui.window_decorations)
                .with_resizable(true);
            builder = if saved_window.ui.window_width > 0.0 && saved_window.ui.window_height > 0.0 {
                builder
                    .with_inner_size([saved_window.ui.window_width, saved_window.ui.window_height])
            } else {
                builder.with_inner_size([960.0, 640.0])
            };
            if let (Some(x), Some(y)) = (saved_window.ui.window_pos_x, saved_window.ui.window_pos_y)
            {
                builder = builder.with_position([x, y]);
            }
            if saved_window.ui.window_maximized {
                builder = builder.with_maximized(true);
            }
            let builder = builder;
            // wgpu deferred overlay viewports inherit transparency from the root GL/VK config.
            #[cfg(target_os = "linux")]
            let builder = builder.with_transparent(true);
            builder
        },
        // wgpu's DX12 HWND swapchain has no per-pixel alpha; glow + DWM blur-behind
        // is required for deferred overlay button transparency (egui#3632).
        // Linux Wayland: glow cannot create transparent deferred viewports; wgpu does.
        #[cfg(target_os = "windows")]
        renderer: eframe::Renderer::Glow,
        #[cfg(target_os = "linux")]
        renderer: eframe::Renderer::Wgpu,
        // GLES works on every device; wgpu picks Vulkan, which crashes the emulator's
        // SwiftShader host renderer and is unreliable on older phone drivers.
        #[cfg(target_os = "android")]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // Native Wayland: winit's set_visible / set_outer_position are no-ops, so tray-hide
    // cannot unmap the root window (the old 1×1 off-screen hack left an Alt-Tab skeleton)
    // and X11 window-type / SKIP_TASKBAR hints never apply to overlay viewports.
    // Prefer XWayland whenever DISPLAY is available (normal GNOME/Plasma/Cosmic sessions).
    #[cfg(target_os = "linux")]
    let mut options = options;
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            builder.with_x11();
        }));
        #[cfg(feature = "native-runtime")]
        sqyre_ports::note("ui: X11/XWayland event loop (tray hide + overlay Alt-Tab)");
    }
    options
}

/// egui leaves the X11 WM_CLASS instance empty. Set both strings to the desktop id
/// so XWayland's toplevel app id matches `com.sqyre.app.desktop`.
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
fn publish_x11_wm_class(window: Option<&std::sync::Arc<winit::window::Window>>) {
    let Some(window) = window else {
        return;
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let xid = match handle.as_raw() {
        RawWindowHandle::Xlib(h) => h.window,
        RawWindowHandle::Xcb(h) => u64::from(h.window.get()),
        _ => return,
    };
    sqyre_capture::set_wm_class(xid, startup::assets::APP_ID);
}

pub(crate) fn run_with(options: eframe::NativeOptions) -> eframe::Result<()> {
    let _ = sqyre_persist::initialize_directories();
    #[cfg(feature = "native-runtime")]
    {
        crate::app::run::backends::tune_process_heap();
        startup::diag::install(sqyre_persist::sqyre_dir());
    }
    sqyre_update::cleanup_stale_update();
    #[cfg(target_os = "linux")]
    startup::desktop_entry::install();
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    sqyre_capture::linux::app_scope::enter_app_scope(startup::assets::APP_ID);
    // Before eframe starts GlobalShortcuts. The first portal method on the
    // shared connection freezes the app id the COSMIC permission dialog shows.
    #[cfg(all(
        feature = "native-runtime",
        feature = "portal-capture",
        target_os = "linux"
    ))]
    sqyre_capture::linux::wayland::register_portal_app_now();
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    install_x11_secondary_error_hook();

    let instance_lock = match startup::single_instance::try_acquire() {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            sqyre_ui::host::log::warn("Sqyre is already running");
            std::process::exit(0);
        }
        Err(e) => {
            sqyre_ui::host::log::warn(format!("failed to acquire instance lock: {e}"));
            std::process::exit(1);
        }
    };

    let instance_lock = std::rc::Rc::new(std::cell::Cell::new(instance_lock));
    let launch = |options: eframe::NativeOptions| {
        let instance_lock = instance_lock.clone();
        eframe::run_native(
            startup::assets::APP_ID,
            options,
            Box::new(move |cc| {
                let mut app = SqyreApp::load();
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                publish_x11_wm_class(cc.winit_window());
                app.lifecycle.instance_lock = instance_lock.take();
                SettingsUi::apply_appearance(&cc.egui_ctx, app.settings_ui.settings());
                app.bind_hotkey_repaint(cc.egui_ctx.clone());
                app.tray = services::tray::SystemTray::install(
                    cc.egui_ctx.clone(),
                    cc.winit_window().cloned(),
                );
                #[cfg(not(target_os = "android"))]
                if app.settings_ui.settings().data.start_minimized {
                    app.tray.hide_at_start(&cc.egui_ctx);
                }
                Ok(Box::new(app))
            }),
        )
    };
    #[cfg(target_os = "windows")]
    let result = match launch(options) {
        Err(e) if is_gl_startup_error(&e) => {
            // VMs / RDP / basic display drivers often expose only GDI's GL 1.1;
            // wgpu (DX12, WARP fallback) still runs, with opaque overlay buttons.
            sqyre_ui::host::log::warn(format!("OpenGL unavailable ({e}); falling back to wgpu"));
            let mut options = native_options();
            options.renderer = eframe::Renderer::Wgpu;
            launch(options)
        }
        other => other,
    };
    #[cfg(not(target_os = "windows"))]
    let result = launch(options);
    #[cfg(feature = "native-runtime")]
    sqyre_ports::mark_site("app:run_native:returned");
    result
}

/// Glow failed before the app was created (no usable OpenGL 2.0+ context).
#[cfg(target_os = "windows")]
fn is_gl_startup_error(e: &eframe::Error) -> bool {
    matches!(
        e,
        eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..)
    )
}

/// Keep winit from storing X errors that originate on Sqyre's secondary Displays.
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
fn install_x11_secondary_error_hook() {
    winit::platform::x11::register_xlib_error_hook(Box::new(|display, _event| {
        sqyre_capture::owns_secondary_x_display(display)
    }));
}
