use super::*;

const AUTO_SHIFT_TIMEOUT_MIN_MS: u16 = 1;
const AUTO_SHIFT_TIMEOUT_MAX_MS: u16 = 1000;

#[derive(Clone, Copy, Debug, Hash)]
enum AutoShiftSetting {
    Enabled,
    Timeout,
    NoAlpha,
    NoNumeric,
    NoSpecial,
    WithModifiers,
    Repeat,
    NoAutoRepeat,
}

impl AutoShiftSetting {
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Enabled => ("common.enable", "auto_shift.enable_tooltip"),
            Self::Timeout => ("common.timeout", "auto_shift.timeout_tooltip"),
            Self::NoAlpha => (
                "auto_shift.no_alpha_keys",
                "auto_shift.no_alpha_keys_tooltip",
            ),
            Self::NoNumeric => (
                "auto_shift.no_numeric_keys",
                "auto_shift.no_numeric_keys_tooltip",
            ),
            Self::NoSpecial => (
                "auto_shift.no_special_keys",
                "auto_shift.no_special_keys_tooltip",
            ),
            Self::WithModifiers => (
                "auto_shift.enable_for_modifiers",
                "auto_shift.enable_for_modifiers_tooltip",
            ),
            Self::Repeat => (
                "auto_shift.enable_keyrepeat",
                "auto_shift.enable_keyrepeat_tooltip",
            ),
            Self::NoAutoRepeat => (
                "auto_shift.stop_repeat_after_timeout",
                "auto_shift.stop_repeat_after_timeout_tooltip",
            ),
        }
    }

    fn flag(self, flags: &mut AutoShiftOptionsState) -> Option<&mut bool> {
        Some(match self {
            Self::Enabled => &mut flags.enabled,
            Self::Timeout => return None,
            Self::NoAlpha => &mut flags.no_alpha,
            Self::NoNumeric => &mut flags.no_numeric,
            Self::NoSpecial => &mut flags.no_special,
            Self::WithModifiers => &mut flags.enable_for_modifiers,
            Self::Repeat => &mut flags.enable_keyrepeat,
            Self::NoAutoRepeat => &mut flags.disable_keyrepeat_timeout,
        })
    }
}

struct AutoShiftSection {
    heading: &'static str,
    guide_title: &'static str,
    guide_description: &'static str,
    settings: &'static [AutoShiftSetting],
}

const AUTO_SHIFT_SECTIONS: [AutoShiftSection; 3] = [
    AutoShiftSection {
        heading: "device_sections.activation",
        guide_title: "auto_shift.guide_activation_title",
        guide_description: "auto_shift.guide_activation_body",
        settings: &[AutoShiftSetting::Enabled, AutoShiftSetting::Timeout],
    },
    AutoShiftSection {
        heading: "device_sections.key_scope",
        guide_title: "auto_shift.guide_scope_title",
        guide_description: "auto_shift.guide_scope_body",
        settings: &[
            AutoShiftSetting::NoAlpha,
            AutoShiftSetting::NoNumeric,
            AutoShiftSetting::NoSpecial,
            AutoShiftSetting::WithModifiers,
        ],
    },
    AutoShiftSection {
        heading: "device_sections.key_repeat",
        guide_title: "auto_shift.guide_repeat_title",
        guide_description: "auto_shift.guide_repeat_body",
        settings: &[AutoShiftSetting::Repeat, AutoShiftSetting::NoAutoRepeat],
    },
];

#[derive(Clone, Copy)]
enum AutoShiftRow {
    Group(&'static str),
    Setting(AutoShiftSetting),
}

impl EntropyApp {
    pub(super) fn auto_shift_editor_available(&self) -> bool {
        self.auto_shift_timeout.is_some()
            && self.qmk_setting_transport_available()
            && !self.is_vial_locked()
    }

    pub(super) fn draw_auto_shift_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
        _dark: bool,
    ) {
        use crate::i18n::{tr, tr_catalog, Key};
        let lang = self.app_settings.language;
        let title = tr(lang, Key::AutoShiftTitle);
        let description = tr(lang, Key::AutoShiftDescription);
        if !self.auto_shift_editor_available() {
            settings_page(ui, content_rect, title, description, |ui| {
                let (message, hint) = if self.auto_shift_timeout.is_none() {
                    (
                        tr(lang, Key::AutoShiftUnavailable),
                        Some(tr(lang, Key::AutoShiftEnableHint)),
                    )
                } else if !self.qmk_setting_transport_available() {
                    (
                        tr_catalog(
                            lang,
                            "auto_shift_settings.connect_device_to_edit_auto_shift_settings",
                        ),
                        None,
                    )
                } else {
                    (
                        tr(lang, Key::KeyboardLocked),
                        Some(tr(lang, Key::AutoShiftUnlockHint)),
                    )
                };
                crate::ui_style::modal_empty_state(ui, message, hint);
            });
            return;
        }

        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let row_height = metrics.settings_row_height();
        let steps = AUTO_SHIFT_SECTIONS.each_ref().map(|section| {
            super::feature_editor_guide::FeatureEditorGuideStep {
                title: section.guide_title,
                description: section.guide_description,
                layout: GuidedStepLayout::MeasuredRows {
                    count: section.settings.len(),
                    row_height,
                },
            }
        });
        self.draw_guided_feature_editor(
            ui,
            content_rect,
            title,
            description,
            &steps,
            |app, ui, step| {
                if let Some(step) = step {
                    let width = ui.available_width();
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for &setting in AUTO_SHIFT_SECTIONS[step].settings {
                        app.draw_auto_shift_row(ui, setting, width, row_height, false);
                    }
                } else {
                    app.draw_auto_shift_editor_content(ui, metrics);
                }
                false
            },
        );
    }

    fn draw_auto_shift_editor_content(
        &mut self,
        ui: &mut egui::Ui,
        metrics: crate::ui_style::ResponsiveMetrics,
    ) {
        let rows = AUTO_SHIFT_SECTIONS.iter().flat_map(|section| {
            std::iter::once(AutoShiftRow::Group(section.heading))
                .chain(section.settings.iter().copied().map(AutoShiftRow::Setting))
        });
        let list = allocate_adaptive_settings_list_viewport(
            ui,
            "auto_shift_settings",
            metrics,
            rows.clone().count(),
            0.0,
        );

        crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
            ui.set_clip_rect(list.viewport);
            ui.set_min_size(list.content_rect.size());
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in rows
                .skip(list.first_visible_row)
                .take(list.last_visible_row - list.first_visible_row)
            {
                match row {
                    AutoShiftRow::Group(key) => {
                        crate::ui_style::settings_list_group_heading(
                            ui,
                            list.row_content_width,
                            list.row_height,
                            crate::i18n::tr_catalog(self.app_settings.language, key),
                        );
                    }
                    AutoShiftRow::Setting(setting) => self.draw_auto_shift_row(
                        ui,
                        setting,
                        list.row_content_width,
                        list.row_height,
                        list.suppress_tooltips,
                    ),
                }
            }
        });

        if list.has_scrollbar {
            crate::ui_style::paint_floating_scrollbar_handle(
                ui,
                list.track_rect,
                list.handle_height,
                list.scroll_ratio,
                list.track_hovered,
            );
        }
    }

    fn draw_auto_shift_row(
        &mut self,
        ui: &mut egui::Ui,
        setting: AutoShiftSetting,
        content_width: f32,
        row_height: f32,
        suppress_tooltips: bool,
    ) {
        let (label, tooltip) = setting.labels();
        let lang = self.app_settings.language;
        let label = crate::i18n::tr_catalog(lang, label);
        let tooltip = (!suppress_tooltips).then(|| crate::i18n::tr_catalog(lang, tooltip));
        let mut flags = self
            .pending_settings_write_value(3)
            .map(|bits| AutoShiftOptionsState::from_bits(bits as u8))
            .unwrap_or(self.auto_shift_options);
        let flags_enabled =
            flags.loaded && (matches!(setting, AutoShiftSetting::Enabled) || flags.enabled);
        if !matches!(setting, AutoShiftSetting::Timeout) {
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                content_width,
                row_height,
                label,
                flags_enabled,
                tooltip,
                46.0,
                |ui| {
                    let Some(flag) = setting.flag(&mut flags) else {
                        return;
                    };
                    let resp = crate::ui_style::settings_switch_sized_stable_interactive(
                        ui,
                        ("auto_shift_settings", setting),
                        flag,
                        egui::vec2(46.0, 24.0),
                        flags_enabled,
                    );
                    if resp.changed() {
                        self.queue_auto_shift_setting_write(
                            label,
                            3,
                            self.auto_shift_options.bits().into(),
                            flags.bits().into(),
                        );
                    }
                },
            );
        } else {
            let enabled = flags.enabled;
            let field_width = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx()).value(86.0);
            let timeout_value = self.auto_shift_timeout.unwrap_or(175);
            let effective_timeout = self
                .pending_settings_write_value(4)
                .unwrap_or(timeout_value);
            if self.auto_shift_timeout_text.is_empty() {
                self.auto_shift_timeout_text = effective_timeout.to_string();
            }
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                content_width,
                row_height,
                label,
                enabled,
                tooltip,
                field_width,
                |ui| {
                    let edit_id = egui::Id::unique("auto_shift_timeout");
                    let resp = crate::ui_style::modern_text_field_interactive(
                        ui,
                        edit_id,
                        &mut self.auto_shift_timeout_text,
                        field_width,
                        "",
                        5,
                        egui::Align::RIGHT,
                        enabled,
                    );
                    let resp = settings_field_unit_tooltip(
                        resp,
                        lang,
                        suppress_tooltips,
                        SettingsFieldUnit::Milliseconds,
                    );
                    if resp.changed() {
                        let filtered: String = self
                            .auto_shift_timeout_text
                            .chars()
                            .filter(|c: &char| c.is_ascii_digit())
                            .collect();
                        if filtered != self.auto_shift_timeout_text {
                            self.auto_shift_timeout_text = filtered.clone();
                        }
                        if let Ok(parsed) = filtered.parse::<u32>() {
                            let requested = parsed.clamp(
                                AUTO_SHIFT_TIMEOUT_MIN_MS as u32,
                                AUTO_SHIFT_TIMEOUT_MAX_MS as u32,
                            ) as u16;
                            self.auto_shift_timeout_text = requested.to_string();
                            if requested != effective_timeout {
                                self.queue_auto_shift_setting_write(
                                    label,
                                    4,
                                    timeout_value,
                                    requested,
                                );
                            }
                        }
                    }
                },
            );
        }
    }
}
