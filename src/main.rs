#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod action_description;
mod action_icons;
mod action_support;
mod app;
#[cfg(not(target_arch = "wasm32"))]
mod app_discovery;
pub(crate) mod app_icon;
mod application_layouts;
mod device;
mod qube_profile;
#[cfg(not(target_arch = "wasm32"))]
mod device_session;
mod diagnostics;
mod firmware;
mod firmware_action_evidence;
#[cfg(not(target_arch = "wasm32"))]
mod firmware_flash;
mod firmware_builtin_icons;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod golden_frames;
#[cfg(not(target_arch = "wasm32"))]
mod hid;
mod i18n;
mod integration_icons;
mod keyboard;
mod keycode;
mod key_legends;
mod keycode_picker;
#[cfg(test)]
mod layouts;
#[cfg(target_os = "linux")]
mod linux_ble;
#[cfg(target_os = "linux")]
mod linux_setup;
#[cfg(target_os = "linux")]
mod linux_text_expander;
#[cfg(target_os = "linux")]
mod linux_tray;
#[cfg(not(target_arch = "wasm32"))]
mod pdf;
mod popup_state;
#[cfg(not(target_arch = "wasm32"))]
mod qmk_hid_host;
mod rmk_native;
mod rynk;
mod smart_input;
mod text_expander;
mod ui_style;
mod ui_textures;
mod universal_symbols;
mod vial_native;

use app::EntropyApp;

const APP_TITLE: &str = "Entropy";
// The Linux launcher and window share an ID; the on-disk namespace is stable.
const APP_CONFIG_DIR: &str = "entropy";
#[cfg(target_os = "linux")]
const APP_ID: &str = "entropy-eh";
#[cfg(not(target_os = "linux"))]
const APP_ID: &str = APP_CONFIG_DIR;
fn desktop_app_id() -> &'static str {
    #[cfg(target_os = "linux")]
    if let Some(id) = linux_setup::flatpak_app_id() {
        return id;
    }
    APP_ID
}

const SINGLE_INSTANCE_ENV: &str = "ENTROPY_SINGLE_INSTANCE";
const LAUNCH_MINIMIZED_ARG: &str = "--minimized";

#[cfg(target_os = "windows")]
struct SingleInstanceGuard(*mut core::ffi::c_void);

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct SingleInstanceGuard(i32);

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = flock(self.0, LOCK_UN);
            let _ = <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(self.0);
        }
    }
}

#[cfg(target_os = "windows")]
fn try_acquire_single_instance() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = OsStr::new("Global\\EntropySingleInstance")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let handle = CreateMutexW(null_mut(), 1, name.as_ptr());
        if handle.is_null() {
            return true;
        }
        let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
        if already_exists {
            CloseHandle(handle);
            false
        } else {
            let _guard = Box::leak(Box::new(SingleInstanceGuard(handle)));
            true
        }
    }
}

fn notify_existing_instance() {
    let dir = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("entropy");
    let _ = std::fs::create_dir_all(&dir);
    let signal_path = dir.join("single_instance_signal");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string());
    let _ = std::fs::write(signal_path, now_ms);
}

fn single_instance_enabled_from_env(value: Option<&str>) -> bool {
    !matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

fn single_instance_enabled() -> bool {
    let value = std::env::var(SINGLE_INSTANCE_ENV).ok();
    single_instance_enabled_from_env(value.as_deref())
}

fn launch_minimized_from_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    args.into_iter()
        .any(|arg| arg.as_ref() == std::ffi::OsStr::new(LAUNCH_MINIMIZED_ARG))
}

#[cfg(target_os = "windows")]
fn restore_existing_instance_window() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetWindowTextLengthW, GetWindowTextW, SetForegroundWindow,
        ShowWindow, SW_RESTORE, SW_SHOW,
    };

    unsafe extern "system" fn find_entropy_window(hwnd: HWND, lparam: LPARAM) -> i32 {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return 1;
        }

        let mut title = vec![0u16; len as usize + 1];
        let copied = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if copied <= 0 {
            return 1;
        }

        let title = String::from_utf16_lossy(&title[..copied as usize]);
        if title == APP_TITLE || title.starts_with("Entropy (v") {
            let out = lparam as *mut HWND;
            if !out.is_null() {
                unsafe {
                    *out = hwnd;
                }
            }
            return 0;
        }

        1
    }

    let exact_title: Vec<u16> = OsStr::new(APP_TITLE)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut hwnd = FindWindowW(std::ptr::null(), exact_title.as_ptr());
        if hwnd.is_null() {
            let mut found: HWND = std::ptr::null_mut();
            EnumWindows(Some(find_entropy_window), &mut found as *mut HWND as LPARAM);
            hwnd = found;
        }

        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn try_acquire_single_instance() -> bool {
    use std::fs::OpenOptions;
    use std::os::fd::IntoRawFd;

    let dir = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("entropy");
    if std::fs::create_dir_all(&dir).is_err() {
        return true;
    }

    let Ok(file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("single_instance.lock"))
    else {
        return true;
    };
    let fd = file.into_raw_fd();
    let locked = unsafe { flock(fd, LOCK_EX | LOCK_NB) == 0 };
    if locked {
        let _guard = Box::leak(Box::new(SingleInstanceGuard(fd)));
        true
    } else {
        unsafe {
            let _ = <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd);
        }
        false
    }
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lpMutexAttributes: *mut core::ffi::c_void,
        bInitialOwner: i32,
        lpName: *const u16,
    ) -> *mut core::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(hObject: *mut core::ffi::c_void) -> i32;
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const LOCK_EX: i32 = 2;
#[cfg(any(target_os = "linux", target_os = "macos"))]
const LOCK_NB: i32 = 4;
#[cfg(any(target_os = "linux", target_os = "macos"))]
const LOCK_UN: i32 = 8;

#[cfg(any(target_os = "linux", target_os = "macos"))]
extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn try_acquire_single_instance() -> bool {
    true
}

fn eframe_persistence_path() -> std::path::PathBuf {
    let dir = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join(APP_CONFIG_DIR);
    let _ = std::fs::create_dir_all(&dir);
    dir.join("eframe_state.ron")
}

fn initial_window_size() -> [f32; 2] {
    #[derive(serde::Deserialize)]
    struct StartupSettings {
        #[serde(default)]
        window_size: Option<[f32; 2]>,
    }

    let path = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join(APP_CONFIG_DIR)
        .join("app_settings.json");
    let Some(size) = std::fs::read_to_string(path)
        .ok()
        .and_then(|data| serde_json::from_str::<StartupSettings>(&data).ok())
        .and_then(|settings| settings.window_size)
    else {
        return [1200.0, 700.0];
    };

    if size[0].is_finite() && size[1].is_finite() {
        [size[0].clamp(800.0, 10000.0), size[1].clamp(500.0, 10000.0)]
    } else {
        [1200.0, 700.0]
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    if hid::run_hid_proxy_if_requested() {
        return Ok(());
    }

    // Freeze missing storage ancestry before any startup helper can create it.
    #[cfg(not(target_arch = "wasm32"))]
    app::EntropyApp::initialize_import_backup_namespace();

    #[cfg(not(target_arch = "wasm32"))]
    let launch_request = match app::LaunchRequest::from_args(std::env::args_os()) {
        Ok(request) => request,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(app::EXIT_USAGE);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    let headless_export = launch_request.export;
    #[cfg(not(target_arch = "wasm32"))]
    let launch_device = launch_request.gui_device;
    #[cfg(target_arch = "wasm32")]
    let launch_device: Option<String> = None;

    diagnostics::init(diagnostics::settings_file_enabled());
    let launch_minimized = launch_minimized_from_args(std::env::args_os());

    // A headless export shares the single-instance lock with the GUI: two
    // processes speaking Vial to one keyboard would interleave requests.
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(request) = headless_export {
            if single_instance_enabled() && !try_acquire_single_instance() {
                // The running instance owns the keyboards; it exports for us.
                #[cfg(unix)]
                if let Some(code) = app::export_via_running_instance(&request) {
                    std::process::exit(code);
                }
                log::error!(
                    "Another Entropy instance is running; close it or export from its Layout menu"
                );
                std::process::exit(app::EXIT_INSTANCE_RUNNING);
            }
            std::process::exit(app::run_headless_export(request));
        }
    }

    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        if single_instance_enabled() {
            if !try_acquire_single_instance() {
                if launch_device.is_some() {
                    let message =
                        "Entropy is already running; close it before launching with --device";
                    log::error!("{message}");
                    eprintln!("{message}");
                    std::process::exit(app::EXIT_INSTANCE_RUNNING);
                }
                if !launch_minimized {
                    notify_existing_instance();
                    #[cfg(target_os = "windows")]
                    restore_existing_instance_window();
                }
                return Ok(());
            }
        } else {
            log::info!("Single-instance guard disabled by {SINGLE_INSTANCE_ENV}");
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let _single_instance_available = try_acquire_single_instance();

    #[cfg(target_os = "macos")]
    hid::initialize_macos_hid_on_main_thread();
    #[cfg(target_os = "macos")]
    app::prepare_macos_update_notifications();

    #[cfg(target_os = "windows")]
    let (background_app, launch_minimized) = if launch_minimized {
        let ctx = egui::Context::default();
        let mut app =
            app::EntropyApp::new_with_context(&ctx).with_startup_device(launch_device.clone());
        // The layout indicator is itself a graphics window. Keep its existing
        // startup behavior, including the hidden main window.
        if app.app_settings.sticky_layout_window {
            (Some(app), true)
        } else {
            if app.run_windowless_until_restore(&ctx) {
                return Ok(());
            }
            (Some(app), false)
        }
    } else {
        (None, false)
    };

    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_app_id(desktop_app_id())
        .with_icon(app_icon::egui_icon(64))
        .with_inner_size(initial_window_size())
        .with_min_inner_size([800.0, 500.0]);
    #[cfg(target_os = "windows")]
    let viewport = viewport.with_visible(!launch_minimized);

    let options = eframe::NativeOptions {
        viewport,
        persistence_path: Some(eframe_persistence_path()),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(move |cc| {
            // Roboto as primary UI font, with Unicode/symbol fallbacks.
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "roboto".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/Roboto-Regular.ttf")).into(),
            );
            fonts.font_data.insert(
                "montserrat_medium".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/Montserrat-Medium.ttf"))
                    .into(),
            );
            fonts.font_data.insert(
                "dejavu".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf")).into(),
            );
            fonts.font_data.insert(
                "noto_symbols".to_owned(),
                egui::FontData::from_static(include_bytes!(
                    "../assets/NotoSansSymbols2-Regular.ttf"
                ))
                .into(),
            );
            fonts.font_data.insert(
                "noto_emoji".to_owned(),
                egui::FontData::from_static(include_bytes!("../assets/NotoEmoji-Regular.ttf"))
                    .into(),
            );
            for (name, data) in [
                (
                    "clock_ubuntu_sans",
                    include_bytes!("../assets/Clock-UbuntuSans.ttf").as_slice(),
                ),
                (
                    "clock_ubuntu_mono",
                    include_bytes!("../assets/Clock-UbuntuMono.ttf").as_slice(),
                ),
                (
                    "clock_liberation_mono",
                    include_bytes!("../assets/Clock-LiberationMono.ttf").as_slice(),
                ),
                (
                    "clock_dejavu_sans",
                    include_bytes!("../assets/Clock-DejaVuSans.ttf").as_slice(),
                ),
                (
                    "clock_dejavu_serif",
                    include_bytes!("../assets/Clock-DejaVuSerif.ttf").as_slice(),
                ),
                (
                    "clock_dejavu_mono",
                    include_bytes!("../assets/Clock-DejaVuMono.ttf").as_slice(),
                ),
                (
                    "clock_liberation_sans",
                    include_bytes!("../assets/Clock-LiberationSans.ttf").as_slice(),
                ),
                (
                    "clock_liberation_serif",
                    include_bytes!("../assets/Clock-LiberationSerif.ttf").as_slice(),
                ),
                (
                    "clock_liberation_narrow",
                    include_bytes!("../assets/EntropyDisplay-Narrow.ttf").as_slice(),
                ),
            ] {
                fonts
                    .font_data
                    .insert(name.to_owned(), egui::FontData::from_static(data).into());
            }
            let prop = fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default();
            prop.insert(0, "roboto".to_owned());
            prop.push("dejavu".to_owned());
            prop.push("noto_symbols".to_owned());
            prop.push("noto_emoji".to_owned());
            let mono = fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default();
            mono.push("dejavu".to_owned());
            mono.push("noto_symbols".to_owned());
            mono.push("noto_emoji".to_owned());
            fonts.families.insert(
                egui::FontFamily::Name("emoji_preview".into()),
                vec![
                    "noto_emoji".to_owned(),
                    "noto_symbols".to_owned(),
                    "dejavu".to_owned(),
                ],
            );
            fonts.families.insert(
                egui::FontFamily::Name("display_preview".into()),
                vec![
                    "montserrat_medium".to_owned(),
                    "dejavu".to_owned(),
                    "noto_symbols".to_owned(),
                ],
            );
            for (family, font) in [
                ("clock_montserrat", "montserrat_medium"),
                ("clock_ubuntu_sans", "clock_ubuntu_sans"),
                ("clock_ubuntu_mono", "clock_ubuntu_mono"),
                ("clock_liberation_mono", "clock_liberation_mono"),
                ("clock_dejavu_sans", "clock_dejavu_sans"),
                ("clock_dejavu_serif", "clock_dejavu_serif"),
                ("clock_dejavu_mono", "clock_dejavu_mono"),
                ("clock_liberation_sans", "clock_liberation_sans"),
                ("clock_liberation_serif", "clock_liberation_serif"),
                ("clock_liberation_narrow", "clock_liberation_narrow"),
            ] {
                fonts
                    .families
                    .insert(egui::FontFamily::Name(family.into()), vec![font.to_owned()]);
            }
            cc.egui_ctx.set_fonts(fonts);
            #[cfg(target_os = "windows")]
            let app = background_app
                .unwrap_or_else(|| EntropyApp::new(cc).with_startup_device(launch_device.clone()));
            #[cfg(not(target_os = "windows"))]
            let app = EntropyApp::new(cc).with_startup_device(launch_device.clone());
            cc.egui_ctx.set_zoom_factor(app.app_settings.ui_scale);
            #[cfg(target_os = "windows")]
            let app = if launch_minimized {
                app.with_start_hidden_to_tray()
            } else {
                app
            };
            // Linux decides on the first pass: to the tray, or minimized.
            #[cfg(not(any(target_os = "windows", target_os = "linux")))]
            if launch_minimized {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            #[cfg(target_os = "linux")]
            let app = if launch_minimized {
                app.with_start_in_background()
            } else {
                app
            };
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_is_enabled_by_default() {
        assert!(single_instance_enabled_from_env(None));
    }

    #[test]
    fn single_instance_can_be_disabled_for_debugging() {
        for value in ["0", "false", "off", "no", " FALSE "] {
            assert!(!single_instance_enabled_from_env(Some(value)));
        }
    }

    #[test]
    fn single_instance_stays_enabled_for_other_values() {
        for value in ["1", "true", "yes", "anything"] {
            assert!(single_instance_enabled_from_env(Some(value)));
        }
    }

    #[test]
    fn minimized_launch_argument_is_explicit() {
        assert!(launch_minimized_from_args(["entropy", "--minimized"]));
        assert!(!launch_minimized_from_args(["entropy"]));
        assert!(!launch_minimized_from_args(["entropy", "--minimize"]));
    }
}
