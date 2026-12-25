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

impl AppSettings {
    pub(crate) fn theme_preference(&self) -> egui::ThemePreference {
        if self.follow_system_theme {
            egui::ThemePreference::System
        } else if self.dark_mode {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        }
    }

    pub(crate) fn set_theme_preference(&mut self, preference: egui::ThemePreference) {
        self.follow_system_theme = preference == egui::ThemePreference::System;
        if !self.follow_system_theme {
            self.dark_mode = preference == egui::ThemePreference::Dark;
        }
    }
}

pub(crate) fn draw_theme_selector_labels(
    ui: &mut egui::Ui,
    lang: crate::i18n::Language,
    selected: egui::ThemePreference,
    dark: bool,
    choices: &[egui::ThemePreference],
) -> Option<egui::ThemePreference> {
    use egui::ThemePreference::{Dark, Light, System};
    ui.horizontal(|ui| {
        let inactive = app_muted_text(dark);
        let mut clicked = None;
        for (index, &choice) in choices.iter().enumerate() {
            if index > 0 {
                ui.add(
                    egui::Label::new(RichText::new("|").size(12.0).color(inactive))
                        .selectable(false),
                );
            }
            let key = match choice {
                Light => "app_chrome.light_light",
                Dark => "app_chrome.dark_dark",
                System => "app_chrome.system_theme",
            };
            let color = if choice == selected {
                app_accent()
            } else {
                inactive
            };
            let resp = ui.add(
                egui::Label::new(
                    RichText::new(crate::i18n::tr_catalog(lang, key))
                        .size(12.0)
                        .color(color),
                )
                .selectable(false)
                .sense(egui::Sense::click()),
            );
            if choice != selected
                && resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                clicked = Some(choice);
            }
        }
        clicked
    })
    .inner
}
