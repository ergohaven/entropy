use super::*;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum AppAccentColor {
    Rose,
    Violet,
    Blue,
    Amber,
    Copper,
    Slate,
}

impl AppAccentColor {
    pub(crate) const ALL: [Self; 6] = [
        Self::Rose,
        Self::Violet,
        Self::Blue,
        Self::Amber,
        Self::Copper,
        Self::Slate,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Rose => "Rose",
            Self::Violet => "Violet",
            Self::Blue => "Blue",
            Self::Amber => "Amber",
            Self::Copper => "Copper",
            Self::Slate => "Teal",
        }
    }

    pub(crate) fn color(self) -> Color32 {
        match self {
            Self::Rose => Color32::from_rgb(196, 132, 144),
            Self::Violet => Color32::from_rgb(146, 128, 184),
            Self::Blue => Color32::from_rgb(116, 154, 212),
            Self::Amber => Color32::from_rgb(210, 156, 92),
            Self::Copper => Color32::from_rgb(192, 116, 88),
            Self::Slate => Color32::from_rgb(88, 158, 148),
        }
    }
}

pub(crate) fn app_accent() -> Color32 {
    crate::ui_style::accent()
}
pub(crate) fn app_panel_fill(dark: bool) -> Color32 {
    crate::ui_style::panel_fill(dark)
}
pub(crate) fn app_window_fill(dark: bool) -> Color32 {
    crate::ui_style::window_fill(dark)
}
pub(crate) fn app_surface_fill(dark: bool) -> Color32 {
    crate::ui_style::surface_fill(dark)
}
pub(crate) fn app_hover_fill(dark: bool) -> Color32 {
    crate::ui_style::hover_fill(dark)
}
pub(crate) fn app_border_color(dark: bool) -> Color32 {
    crate::ui_style::border_color(dark)
}
pub(crate) fn app_muted_text(dark: bool) -> Color32 {
    crate::ui_style::muted_text(dark)
}

pub(crate) fn app_top_bar_quiet_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(58)
    } else {
        Color32::from_gray(178)
    }
}

pub(crate) fn app_inactive_entry_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(105)
    } else {
        Color32::from_gray(165)
    }
}

pub(super) fn deserialize_theme_preference<'de, D>(
    deserializer: D,
) -> Result<egui::ThemePreference, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum StoredTheme {
        Preference(egui::ThemePreference),
        LegacyDarkMode(bool),
    }
    use serde::Deserialize as _;
    Ok(match StoredTheme::deserialize(deserializer)? {
        StoredTheme::Preference(preference) => preference,
        StoredTheme::LegacyDarkMode(true) => egui::ThemePreference::Dark,
        StoredTheme::LegacyDarkMode(false) => egui::ThemePreference::Light,
    })
}

pub(crate) fn draw_theme_selector_labels(
    ui: &mut egui::Ui,
    lang: crate::i18n::Language,
    selected: egui::ThemePreference,
    dark_mode: bool,
    options: &[egui::ThemePreference],
) -> Option<egui::ThemePreference> {
    ui.horizontal(|ui| {
        let active = app_accent();
        let inactive = app_muted_text(dark_mode);
        let mut clicked = None;
        for (index, &choice) in options.iter().enumerate() {
            if index != 0 {
                ui.add(
                    egui::Label::new(RichText::new("|").size(12.0).color(inactive))
                        .selectable(false),
                );
            }
            let key = match choice {
                egui::ThemePreference::System => "app_chrome.auto_theme",
                egui::ThemePreference::Light => "app_chrome.light_light",
                egui::ThemePreference::Dark => "app_chrome.dark_dark",
            };
            let resp = ui.add(
                egui::Label::new(
                    RichText::new(crate::i18n::tr_catalog(lang, key))
                        .size(12.0)
                        .color(if selected == choice { active } else { inactive }),
                )
                .selectable(false)
                .sense(egui::Sense::click()),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && selected != choice {
                clicked = Some(choice);
            }
        }
        clicked
    })
    .inner
}

/// winit reports no system theme on Linux. Feed the desktop portal's
/// preference into the same egui input as native platform theme events.
#[cfg(target_os = "linux")]
pub(super) mod portal_theme {
    use dbus::arg::{RefArg, Variant};
    use dbus::{blocking::Connection, message::MatchRule};
    use egui::{Context, Id, Theme, ViewportId};
    use std::time::Duration;

    const DESTINATION: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.Settings";
    const APPEARANCE: &str = "org.freedesktop.appearance";
    const COLOR_SCHEME: &str = "color-scheme";

    fn id() -> Id {
        Id::unique("entropy.portal_color_scheme")
    }

    pub(crate) fn preference(ctx: &Context) -> Option<Theme> {
        ctx.data(|data| data.get_temp::<Option<Theme>>(id()).flatten())
    }

    fn publish(ctx: &Context, value: &dyn RefArg) {
        // RefArg unwraps the additional variant returned by legacy Read.
        let theme = match value.as_u64() {
            Some(1) => Some(Theme::Dark),
            Some(2) => Some(Theme::Light),
            _ => None,
        };
        if theme != preference(ctx) {
            ctx.data_mut(|data| data.insert_temp(id(), theme));
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }

    pub(crate) fn watch(ctx: Context) {
        let result = std::thread::Builder::new()
            .name("desktop-theme".into())
            .spawn(move || {
                if let Err(error) = watch_portal(&ctx) {
                    log::debug!("System theme portal unavailable: {error}");
                }
            });
        if let Err(error) = result {
            log::debug!("Could not start system theme watcher: {error}");
        }
    }

    fn watch_portal(ctx: &Context) -> Result<(), dbus::Error> {
        let connection = Connection::new_session()?;
        let signal_ctx = ctx.clone();
        connection.add_match(
            MatchRule::new_signal(INTERFACE, "SettingChanged")
                .with_sender(DESTINATION)
                .with_path(PATH),
            move |(namespace, key, value): (String, String, Variant<Box<dyn RefArg>>), _, _| {
                if namespace == APPEARANCE && key == COLOR_SCHEME {
                    publish(&signal_ctx, &*value.0);
                }
                true
            },
        )?;
        let proxy = connection.with_proxy(DESTINATION, PATH, Duration::from_secs(2));
        let read: Result<(Variant<Box<dyn RefArg>>,), _> =
            proxy.method_call(INTERFACE, "Read", (APPEARANCE, COLOR_SCHEME));
        if let Ok((value,)) = read {
            publish(ctx, &*value.0);
        }
        loop {
            connection.process(Duration::from_secs(60))?;
        }
    }
}
