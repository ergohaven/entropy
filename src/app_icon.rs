use std::sync::OnceLock;

use image::{imageops::FilterType, RgbaImage};

static APP_ICON: OnceLock<RgbaImage> = OnceLock::new();

pub(crate) fn rgba_icon(size: u32) -> Vec<u8> {
    let icon = APP_ICON.get_or_init(|| {
        image::load_from_memory_with_format(
            include_bytes!("../assets/entropy.png"),
            image::ImageFormat::Png,
        )
        .expect("the bundled Entropy app icon must be a valid PNG")
        .into_rgba8()
    });
    let size = size.max(1);
    image::imageops::resize(icon, size, size, FilterType::Lanczos3).into_raw()
}

pub(crate) fn egui_icon(size: u32) -> egui::IconData {
    egui::IconData {
        rgba: rgba_icon(size),
        width: size,
        height: size,
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn tray_icon(size: u32) -> Option<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(rgba_icon(size), size, size).ok()
}
