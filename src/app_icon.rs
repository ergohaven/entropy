// Only embed the sizes used by the window and tray. Keep the full PNG out of
// the running app and avoid resampling it on every Linux tray request.
#[derive(Clone, Copy)]
pub(crate) enum IconSize {
    #[cfg(any(target_os = "linux", test))]
    Small = 22,
    Tray = 32,
    #[cfg(any(target_os = "linux", test))]
    Large = 48,
    Window = 64,
}

impl IconSize {
    pub(crate) fn rgba(self) -> &'static [u8] {
        match self {
            #[cfg(any(target_os = "linux", test))]
            Self::Small => include_bytes!(concat!(env!("OUT_DIR"), "/icon-22.rgba")),
            Self::Tray => include_bytes!(concat!(env!("OUT_DIR"), "/icon-32.rgba")),
            #[cfg(any(target_os = "linux", test))]
            Self::Large => include_bytes!(concat!(env!("OUT_DIR"), "/icon-48.rgba")),
            Self::Window => include_bytes!(concat!(env!("OUT_DIR"), "/icon-64.rgba")),
        }
    }
}

pub(crate) fn egui_icon() -> egui::IconData {
    egui::IconData {
        rgba: IconSize::Window.rgba().to_vec(),
        width: IconSize::Window as u32,
        height: IconSize::Window as u32,
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn tray_icon() -> Option<tray_icon::Icon> {
    let size = IconSize::Tray as u32;
    tray_icon::Icon::from_rgba(IconSize::Tray.rgba().to_vec(), size, size).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_icons_match_lanczos_resampling() {
        let source = image::load_from_memory_with_format(
            include_bytes!("../assets/entropy.png"),
            image::ImageFormat::Png,
        )
        .unwrap()
        .into_rgba8();
        for icon in [
            IconSize::Small,
            IconSize::Tray,
            IconSize::Large,
            IconSize::Window,
        ] {
            let rgba = icon.rgba();
            let size = icon as u32;
            let expected =
                image::imageops::resize(&source, size, size, image::imageops::FilterType::Lanczos3);
            assert!(rgba == expected.as_raw().as_slice(), "size {size}");
        }
    }
}
