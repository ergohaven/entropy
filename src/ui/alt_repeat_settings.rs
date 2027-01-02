use super::combo_settings_ui::{GuidedEditorControlRow, rule_metadata_field};
use super::*;

impl AltRepeatPickField {
    pub(super) fn binding_target(self) -> crate::keycode_picker::BindingTarget {
        use crate::keycode_picker::BindingTarget;
        match self {
            Self::LastKey => BindingTarget::AltRepeatTrigger,
            Self::AltKey => BindingTarget::AltRepeatOutput,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AltRepeatRow {
    Heading(&'static str),
    Slot,
    LastKey,
    AltKey,
    Modifier(AltRepeatModifier),
    Default,
    Bidirectional,
    IgnoreHandedness,
    Name,
    Description,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AltRepeatModifier {
    Ctrl,
    Shift,
    Alt,
    Gui,
}

use AltRepeatRow::*;
const MODIFIER_ROWS: &[AltRepeatRow] = &[
    Modifier(AltRepeatModifier::Ctrl),
    Modifier(AltRepeatModifier::Shift),
    Modifier(AltRepeatModifier::Alt),
    Modifier(AltRepeatModifier::Gui),
];
const BEHAVIOR_ROWS: &[AltRepeatRow] = &[Default, Bidirectional, IgnoreHandedness];
const ALT_REPEAT_LAYOUT: [(FeatureEditorGuideStep, &[AltRepeatRow]); 6] = [
    (
        FeatureEditorGuideStep {
            title: "alt_repeat_editor.guide_slot_title",
            description: "alt_repeat_editor.guide_slot_description",
            layout: GuidedStepLayout::Rows(1),
        },
        &[Slot],
    ),
    (
        FeatureEditorGuideStep {
            title: "alt_repeat_editor.guide_last_key_title",
            description: "alt_repeat_editor.guide_last_key_description",
            layout: GuidedStepLayout::Rows(1),
        },
        &[LastKey],
    ),
    (
        FeatureEditorGuideStep {
            title: "alt_repeat_editor.guide_alt_key_title",
            description: "alt_repeat_editor.guide_alt_key_description",
            layout: GuidedStepLayout::Rows(1),
        },
        &[AltKey],
    ),
    (
        FeatureEditorGuideStep {
            title: "alt_repeat_editor.guide_conditions_title",
            description: "alt_repeat_editor.guide_conditions_description",
            layout: GuidedStepLayout::Rows(MODIFIER_ROWS.len()),
        },
        MODIFIER_ROWS,
    ),
    (
        FeatureEditorGuideStep {
            title: "alt_repeat_editor.guide_behavior_title",
            description: "alt_repeat_editor.guide_behavior_description",
            layout: GuidedStepLayout::Rows(BEHAVIOR_ROWS.len()),
        },
        BEHAVIOR_ROWS,
    ),
    (
        FeatureEditorGuideStep {
            title: "rule_editor_metadata.guide_title",
            description: "rule_editor_metadata.guide_description",
            layout: GuidedStepLayout::Rows(2),
        },
        &[Name, Description],
    ),
];

fn alt_repeat_full_rows() -> Vec<AltRepeatRow> {
    let mut rows = vec![
        Heading("rule_editor_metadata.group"),
        Slot,
        Name,
        Description,
        Heading("alt_repeat_editor.mapping_group"),
        LastKey,
        AltKey,
        Heading("alt_repeat_editor.conditions_group"),
    ];
    rows.extend_from_slice(MODIFIER_ROWS);
    rows.push(Heading("alt_repeat_editor.behavior_group"));
    rows.extend_from_slice(BEHAVIOR_ROWS);
    rows
}

#[cfg(test)]
#[test]
fn alt_repeat_full_editor_starts_with_metadata_and_guide_ends_with_it() {
    assert_eq!(&alt_repeat_full_rows()[..5], &[
        Heading("rule_editor_metadata.group"), Slot, Name, Description,
        Heading("alt_repeat_editor.mapping_group"),
    ]);
    assert_eq!(ALT_REPEAT_LAYOUT.last().unwrap().1, &[Name, Description]);
}

#[cfg(test)]
#[test]
fn alt_repeat_uses_executable_fields_without_the_regular_key_catalog() {
    let _storage = ScopedTempConfig::new();
    let ctx = egui::Context::default();
    let mut app = EntropyApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    app.hid_device = Some(hid.into());
    app.alt_repeat_entries = vec![AltRepeatKeyEntry::default()];
    app.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Qmk;
    app.keycode_picker.supports_alt_repeat_key = true;
    app.keycode_picker.layer_count = 3;
    for (field, modifier_allowed) in [(AltRepeatPickField::LastKey, false), (AltRepeatPickField::AltKey, true)] {
        app.open_alt_repeat_picker(field);
        assert!(app.keycode_picker.picker_value_supported(0x0090), "KC_LANG1 is a repeatable keyboard usage");
        assert_eq!(app.keycode_picker.picker_value_supported(0x00E1), modifier_allowed);
        assert!(!app.keycode_picker.picker_value_supported(crate::keycode::QK_ALT_REPEAT_KEY));
    }
    assert!(!app.keycode_picker.picker_value_supported(0x5082)); // missing layer
    assert!(!app.keycode_picker.picker_value_supported(0x1104)); // Vial cannot replay the right-hand chord
    assert!(app.keycode_picker.assign_picker_binding(0x5042.into()));
    app.apply_picker_results(&ctx);
    assert_eq!(app.alt_repeat_entries[0].alt_keycode, 0x5042);
    assert_eq!(app.alt_repeat_undo_stack.len(), 1);
    let requests = recorder.requests();
    let set = requests.iter().find(|r| r[..4] == [0xFE, 0x0D, 0x08, 0]).unwrap();
    assert_eq!(&set[4..10], &[0, 0, 0x42, 0x50, 0, 0x08]);
}

#[cfg(test)]
#[test]
fn alt_repeat_metadata_clear_and_undo_do_not_write_hid() {
    let _storage = ScopedTempConfig::new();
    let mut app = EntropyApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    app.hid_device = Some(hid.into());
    app.current_device_name = "Alt Repeat metadata".into();
    app.alt_repeat_entries = vec![AltRepeatKeyEntry::default(); 2];
    let feature = RuleMetadataFeature::AltRepeat;
    app.set_rule_metadata(feature, 0, true, "Repeat note".into());
    assert!(app.alt_repeat_clear_enabled(0));
    app.clear_alt_repeat_slot(0);
    assert_eq!(load_rule_descriptions(feature, &app.current_device_name), [""]);
    app.undo_alt_repeat_edit();
    assert_eq!(load_rule_descriptions(feature, &app.current_device_name), ["Repeat note"]);
    assert!(recorder.requests().is_empty());
}

impl EntropyApp {
    pub(super) fn draw_alt_repeat_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
    ) {
        let lang = self.app_settings.language;
        let title = crate::i18n::tr(lang, crate::i18n::Key::AltRepeatTitle);
        let description = crate::i18n::tr(lang, crate::i18n::Key::AltRepeatDescription);
        if self.alt_repeat_entries.is_empty() {
            settings_page(ui, content_rect, title, description, |ui| {
                crate::ui_style::modal_empty_state(
                    ui,
                    crate::i18n::tr(lang, crate::i18n::Key::AltRepeatUnavailable),
                    None,
                );
            });
            return;
        }
        let steps = ALT_REPEAT_LAYOUT.map(|(step, _)| step);
        self.draw_guided_feature_editor(
            ui,
            content_rect,
            title,
            description,
            &steps,
            |app, ui, step| {
                app.draw_alt_repeat_editor_content(ui, step.map(|idx| ALT_REPEAT_LAYOUT[idx].1));
                false
            },
        );
    }

    pub(super) fn push_alt_repeat_undo(&mut self) {
        self.push_alt_repeat_undo_with_metadata(None);
    }

    fn push_alt_repeat_undo_with_metadata(&mut self, metadata: Option<RuleMetadataUndo>) {
        self.alt_repeat_undo_stack.push((
            self.alt_repeat_entries.clone(),
            metadata,
            self.selected_alt_repeat,
        ));
        if self.alt_repeat_undo_stack.len() > 64 {
            self.alt_repeat_undo_stack.remove(0);
        }
    }

    fn alt_repeat_entry_exists(entry: &AltRepeatKeyEntry) -> bool {
        entry.keycode != 0 || entry.alt_keycode != 0 || entry.allowed_mods != 0
    }

    pub(super) fn normalize_alt_repeat_entry(entry: &mut AltRepeatKeyEntry) {
        entry.options.enabled = Self::alt_repeat_entry_exists(entry);
    }

    pub(super) fn write_alt_repeat_entry(&mut self, idx: usize) {
        let Some(entry) = self.alt_repeat_entries.get_mut(idx) else {
            return;
        };
        Self::normalize_alt_repeat_entry(entry);
        self.write_alt_repeat_entry_exact(idx);
    }

    fn write_alt_repeat_entry_exact(&mut self, idx: usize) {
        let Some(entry) = self.alt_repeat_entries.get(idx) else {
            return;
        };
        let Some(hid) = &self.hid_device else {
            return;
        };
        if let Err(e) = hid.set_alt_repeat_key(
            idx as u8,
            entry.keycode,
            entry.alt_keycode,
            entry.allowed_mods,
            entry.options.bits(),
        ) {
            self.status_msg = format!("Failed to save Alt Repeat {}: {}", idx + 1, e);
            log::warn!("set_alt_repeat_key({idx}) failed: {e}");
        }
    }

    fn open_alt_repeat_picker(&mut self, target: AltRepeatPickField) {
        self.alt_repeat_pick_target = Some(target);
        self.keycode_picker
            .open_full_key_picker(crate::keycode_picker::KeycodeTab::Basic);
        self.keycode_picker.set_assignment_target(target.binding_target());
    }

    pub(super) fn open_alt_repeat_window_compact(&mut self) {
        self.selected_alt_repeat = 0;
        self.alt_repeat_visible_count = 1;
        self.settings_tab = SettingsTab::AltRepeat;
        self.main_menu_tab = MainMenuTab::Settings;
    }

    fn draw_alt_repeat_editor_content(
        &mut self,
        ui: &mut egui::Ui,
        guide_rows: Option<&[AltRepeatRow]>,
    ) {
        let dark = ui.visuals().dark_mode;
        if self.selected_alt_repeat >= self.alt_repeat_entries.len() {
            self.selected_alt_repeat = 0;
        }
        self.selected_alt_repeat = self
            .selected_alt_repeat
            .min(self.alt_repeat_entries.len().saturating_sub(1));

        let idx = self.selected_alt_repeat;
        let current = self.alt_repeat_entries[idx].clone();
        let mut edited = current.clone();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let content_width = crate::ui_style::settings_page_list_width(ui);
        let row_height = metrics.settings_keycap_row_height();
        let keycap_size = metrics.settings_keycap_size();
        let control_width = metrics.settings_control_width();
        let control_height = metrics.settings_control_height();
        let mod_control_width = metrics.value(210.0);
        let switch_size = metrics.size(46.0, 24.0);
        let custom = self
            .layout
            .as_ref()
            .map(|l| l.custom_keycodes.as_slice())
            .unwrap_or(&[]);
        let last_key_label = if edited.keycode == 0 {
            String::new()
        } else {
            keycode_label_with_macro_names(
                edited.keycode,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.tap_dance_names,
                self.app_settings.key_legend_layout,
            )
        };
        let alt_key_label = if edited.alt_keycode == 0 {
            String::new()
        } else {
            keycode_label_with_macro_names(
                edited.alt_keycode,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.tap_dance_names,
                self.app_settings.key_legend_layout,
            )
        };
        let last_key_tip = if edited.keycode == 0 {
            crate::i18n::tr_catalog(self.app_settings.language, "key_picker_text.pick_key")
                .to_owned()
        } else {
            let tip = keycode_tooltip_with_macro_names(
                edited.keycode,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.macro_descriptions,
                &self.keycode_picker.tap_dance_names,
            );
            crate::i18n::tr_text(self.app_settings.language, tip.trim_end_matches('.'))
        };
        let alt_key_tip = if edited.alt_keycode == 0 {
            crate::i18n::tr_catalog(self.app_settings.language, "key_picker_text.pick_key")
                .to_owned()
        } else {
            let tip = keycode_tooltip_with_macro_names(
                edited.alt_keycode,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.macro_descriptions,
                &self.keycode_picker.tap_dance_names,
            );
            crate::i18n::tr_text(self.app_settings.language, tip.trim_end_matches('.'))
        };
        let selected_empty = !Self::alt_repeat_entry_exists(&edited)
            && self
                .alt_repeat_names
                .get(idx)
                .map(|name| name.trim().is_empty())
                .unwrap_or(true);
        let selected_text = match self.alt_repeat_names.get(idx) {
            Some(name) if !name.trim().is_empty() => format!("AR{}: {}", idx, name.trim()),
            _ => format!("AR{}", idx),
        };
        let selected_text_color = if selected_empty {
            app_inactive_entry_text(dark)
        } else {
            ui.visuals().text_color()
        };
        let gui = crate::keycode::gui_mod_name();

        let actions = FeatureEditorActionBar::new(ui, metrics);
        let action_size = actions.size(metrics.size(104.0, 32.0));
        let draw_rows = |app: &mut Self,
                         ui: &mut egui::Ui,
                         edited: &mut AltRepeatKeyEntry,
                         rows: &[AltRepeatRow],
                         row_layout: GuidedEditorControlRow| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &row in rows {
                match row {
                    Heading(key) => {
                        crate::ui_style::settings_list_group_heading(
                            ui,
                            row_layout.width,
                            row_layout.height,
                            crate::i18n::tr_catalog(app.app_settings.language, key),
                        );
                    }
                    Slot => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.entry",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.select_alt_repeat_slot",
                            )),
                            egui::vec2(control_width, control_height),
                            |ui| {
                                let dropdown_id =
                                    ui.make_persistent_id("alt_repeat_entry_dropdown");
                                let dropdown_resp = crate::ui_style::modern_dropdown_button_sized(
                                    ui,
                                    dropdown_id,
                                    selected_text.as_str(),
                                    selected_text_color,
                                    control_width,
                                    metrics.settings_control_height(),
                                    metrics.settings_control_font_size(),
                                );

                                ui.style_mut().visuals.window_stroke =
                                    crate::ui_style::modal_outline_stroke(dark);
                                ui.style_mut().visuals.window_fill = app_surface_fill(dark);
                                crate::ui_style::popup_below_widget(
                                    ui,
                                    dropdown_id,
                                    &dropdown_resp,
                                    egui::PopupCloseBehavior::CloseOnClickOutside,
                                    |ui| {
                                        ui.set_min_width(control_width);
                                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("alt_repeat_entry_dropdown_scroll")
                                            .max_height(metrics.value(142.0))
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                for entry_idx in 0..app.alt_repeat_entries.len() {
                                                    let empty = app
                                                        .alt_repeat_entries
                                                        .get(entry_idx)
                                                        .map(|entry| {
                                                            !Self::alt_repeat_entry_exists(entry)
                                                        })
                                                        .unwrap_or(true)
                                                        && app
                                                            .alt_repeat_names
                                                            .get(entry_idx)
                                                            .map(|name| name.trim().is_empty())
                                                            .unwrap_or(true);
                                                    let option_text = match app
                                                        .alt_repeat_names
                                                        .get(entry_idx)
                                                    {
                                                        Some(name) if !name.trim().is_empty() => {
                                                            format!(
                                                                "AR{}: {}",
                                                                entry_idx,
                                                                name.trim()
                                                            )
                                                        }
                                                        _ => format!("AR{}", entry_idx),
                                                    };
                                                    let selected =
                                                        entry_idx == app.selected_alt_repeat;
                                                    let (option_rect, option_resp) = ui
                                                        .allocate_exact_size(
                                                            metrics.size(168.0, 28.0),
                                                            Sense::click(),
                                                        );
                                                    if option_resp.hovered() {
                                                        ui.ctx().set_cursor_icon(
                                                            egui::CursorIcon::PointingHand,
                                                        );
                                                    }
                                                    let option_fill = if selected {
                                                        if dark {
                                                            Color32::from_rgb(58, 58, 61)
                                                        } else {
                                                            Color32::from_rgb(236, 236, 238)
                                                        }
                                                    } else if option_resp.hovered() {
                                                        crate::ui_style::hover_fill(dark)
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    };
                                                    ui.painter().rect_filled(
                                                        option_rect,
                                                        7.0,
                                                        option_fill,
                                                    );
                                                    ui.painter().text(
                                                        egui::pos2(
                                                            option_rect.left()
                                                                + metrics.value(10.0),
                                                            option_rect.center().y,
                                                        ),
                                                        egui::Align2::LEFT_CENTER,
                                                        option_text,
                                                        FontId::proportional(metrics.value(12.0)),
                                                        if selected {
                                                            ui.visuals().text_color()
                                                        } else if empty {
                                                            app_inactive_entry_text(
                                                                ui.visuals().dark_mode,
                                                            )
                                                        } else {
                                                            app_muted_text(ui.visuals().dark_mode)
                                                        },
                                                    );
                                                    if option_resp.clicked() {
                                                        app.selected_alt_repeat = entry_idx;
                                                        egui::Popup::close_all(ui.ctx());
                                                    }
                                                }
                                            });
                                    },
                                );
                            },
                        );
                    }
                    Name | Description => {
                        let feature = RuleMetadataFeature::AltRepeat;
                        let description = row == Description;
                        if let Some(value) = rule_metadata_field(
                            ui, row_layout, app.app_settings.language, feature, idx, description,
                            Vec2::new(control_width, control_height),
                            app.rule_metadata_value(feature, idx, description),
                        ) {
                            if !description {
                                let undo = app.rule_metadata_undo(feature, idx, false);
                                app.push_alt_repeat_undo_with_metadata(Some(undo));
                            }
                            app.set_rule_metadata(feature, idx, description, value);
                        }
                    }
                    LastKey => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.last_key",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.key_that_triggers_alternate_repeat_behavior",
                            )),
                            keycap_size,
                            |ui| {
                                let resp = crate::ui_style::modern_keycap_button(
                                    ui,
                                    &last_key_label,
                                    true,
                                );
                                if resp.clicked() {
                                    app.open_alt_repeat_picker(AltRepeatPickField::LastKey);
                                }
                                resp.on_hover_text(last_key_tip.as_str());
                            },
                        );
                    }
                    AltKey => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.alt_key",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.key_repeated_when_alternate_repeat_activates",
                            )),
                            keycap_size,
                            |ui| {
                                let resp =
                                    crate::ui_style::modern_keycap_button(ui, &alt_key_label, true);
                                if resp.clicked() {
                                    app.open_alt_repeat_picker(AltRepeatPickField::AltKey);
                                }
                                resp.on_hover_text(alt_key_tip.as_str());
                            },
                        );
                    }
                    Modifier(modifier) => {
                        let (row_label, left_bit, right_bit) = match modifier {
                            AltRepeatModifier::Ctrl => (
                                crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.ctrl_mods",
                                )
                                .to_string(),
                                0,
                                4,
                            ),
                            AltRepeatModifier::Shift => (
                                crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.shift_mods",
                                )
                                .to_string(),
                                1,
                                5,
                            ),
                            AltRepeatModifier::Alt => (
                                crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.alt_mods",
                                )
                                .to_string(),
                                2,
                                6,
                            ),
                            AltRepeatModifier::Gui => (
                                if matches!(
                                    app.app_settings.language,
                                    crate::i18n::Language::Russian
                                ) {
                                    format!("{gui}-моды")
                                } else {
                                    format!("{} mods", gui)
                                },
                                3,
                                7,
                            ),
                        };
                        row_layout.show(
                            ui,
                            row_label.as_str(),
                            Some(match modifier {
                                AltRepeatModifier::Ctrl => crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.allowed_ctrl_modifiers",
                                ),
                                AltRepeatModifier::Shift => crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.allowed_shift_modifiers",
                                ),
                                AltRepeatModifier::Alt => crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.allowed_alt_modifiers",
                                ),
                                AltRepeatModifier::Gui => crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "alt_repeat_editor.allowed_os_modifiers",
                                ),
                            }),
                            egui::vec2(mod_control_width, control_height),
                            |ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mut right_checked =
                                            (edited.allowed_mods & (1 << right_bit)) != 0;
                                        let right_resp = crate::ui_style::settings_switch_sized(
                                            ui,
                                            &mut right_checked,
                                            switch_size,
                                        );
                                        if right_resp.changed() {
                                            if right_checked {
                                                edited.allowed_mods |= 1 << right_bit;
                                            } else {
                                                edited.allowed_mods &= !(1 << right_bit);
                                            }
                                        }
                                        let right_label_resp = ui.label(
                                            RichText::new("R")
                                                .size(metrics.value(12.0))
                                                .color(app_muted_text(ui.visuals().dark_mode)),
                                        );
                                        if right_label_resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
                                        }
                                        right_label_resp.on_hover_text(crate::i18n::tr_catalog(
                                            app.app_settings.language,
                                            "alt_repeat_editor.right_side_modifier",
                                        ));
                                        ui.add_space(metrics.value(10.0));
                                        let mut left_checked =
                                            (edited.allowed_mods & (1 << left_bit)) != 0;
                                        let left_resp = crate::ui_style::settings_switch_sized(
                                            ui,
                                            &mut left_checked,
                                            switch_size,
                                        );
                                        if left_resp.changed() {
                                            if left_checked {
                                                edited.allowed_mods |= 1 << left_bit;
                                            } else {
                                                edited.allowed_mods &= !(1 << left_bit);
                                            }
                                        }
                                        let left_label_resp = ui.label(
                                            RichText::new("L")
                                                .size(metrics.value(12.0))
                                                .color(app_muted_text(ui.visuals().dark_mode)),
                                        );
                                        if left_label_resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
                                        }
                                        left_label_resp.on_hover_text(crate::i18n::tr_catalog(
                                            app.app_settings.language,
                                            "alt_repeat_editor.left_side_modifier",
                                        ));
                                    },
                                );
                            },
                        );
                    }
                    AltRepeatRow::Default => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.default_alt_key",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.use_this_alt_key_by_default",
                            )),
                            switch_size,
                            |ui| {
                                crate::ui_style::settings_switch_sized(
                                    ui,
                                    &mut edited.options.default_to_this_alt_key,
                                    switch_size,
                                );
                            },
                        );
                    }
                    Bidirectional => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.bidirectional",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.allow_both_keys_to_alternate_each_other",
                            )),
                            switch_size,
                            |ui| {
                                crate::ui_style::settings_switch_sized(
                                    ui,
                                    &mut edited.options.bidirectional,
                                    switch_size,
                                );
                            },
                        );
                    }
                    IgnoreHandedness => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.ignore_handedness",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.treat_left_and_right_modifiers_as_equivalent",
                            )),
                            switch_size,
                            |ui| {
                                crate::ui_style::settings_switch_sized(
                                    ui,
                                    &mut edited.options.ignore_mod_handedness,
                                    switch_size,
                                );
                            },
                        );
                    }
                }
            }
        };
        if let Some(rows) = guide_rows {
            let focused = rows.len() == 1;
            let width = if focused {
                ui.available_width()
            } else {
                metrics.settings_row_content_width_for(content_width)
            };
            draw_rows(
                self,
                ui,
                &mut edited,
                rows,
                GuidedEditorControlRow {
                    width,
                    height: row_height,
                    focused,
                },
            );
            self.apply_alt_repeat_controls(idx, current, edited);
            return;
        }

        let rows = alt_repeat_full_rows();
        crate::ui_style::modal_content(
            ui,
            crate::ui_style::ModalLayout::new(content_width).with_top_padding(4.0),
            |ui| {
                let list = allocate_adaptive_settings_list_viewport_with_row_height(
                    ui,
                    "alt_repeat_settings",
                    metrics,
                    rows.len(),
                    actions.reserve(action_size),
                    row_height,
                );
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(list.viewport));
                    ui.set_min_size(list.content_rect.size());
                    draw_rows(
                        self,
                        ui,
                        &mut edited,
                        &rows[list.first_visible_row..list.last_visible_row],
                        GuidedEditorControlRow {
                            width: list.row_content_width,
                            height: row_height,
                            focused: false,
                        },
                    );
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
                self.apply_alt_repeat_controls(idx, current, edited);
                self.draw_alt_repeat_editor_actions(ui, list.viewport, idx, metrics, action_size);
            },
        );
    }

    fn apply_alt_repeat_controls(
        &mut self,
        idx: usize,
        current: AltRepeatKeyEntry,
        edited: AltRepeatKeyEntry,
    ) {
        // Compare before normalization so paint/navigation never rewrites an existing entry.
        if edited != current {
            self.push_alt_repeat_undo();
            self.alt_repeat_entries[idx] = edited;
            self.write_alt_repeat_entry(idx);
        }
    }

    fn alt_repeat_clear_enabled(&self, slot: usize) -> bool {
        self.alt_repeat_entries.get(slot).is_some_and(|entry| {
            *entry != AltRepeatKeyEntry::default()
                || self.rule_metadata_present(RuleMetadataFeature::AltRepeat, slot)
        })
    }

    fn clear_alt_repeat_slot(&mut self, slot: usize) {
        if !self.alt_repeat_clear_enabled(slot) {
            return;
        }
        let feature = RuleMetadataFeature::AltRepeat;
        let undo = self.rule_metadata_undo(feature, slot, true);
        self.push_alt_repeat_undo_with_metadata(Some(undo));
        if self.alt_repeat_entries[slot] != AltRepeatKeyEntry::default() {
            self.alt_repeat_entries[slot] = AltRepeatKeyEntry::default();
            self.write_alt_repeat_entry_exact(slot);
        }
        self.clear_rule_metadata(feature, slot);
    }

    fn undo_alt_repeat_edit(&mut self) {
        let Some((entries, metadata, selected)) = self.alt_repeat_undo_stack.pop() else {
            return;
        };
        let previous = std::mem::replace(&mut self.alt_repeat_entries, entries);
        for (slot, before) in previous.iter().enumerate() {
            if self.alt_repeat_entries.get(slot).is_some_and(|after| before != after) {
                self.write_alt_repeat_entry_exact(slot);
            }
        }
        self.selected_alt_repeat = selected.min(self.alt_repeat_entries.len().saturating_sub(1));
        self.restore_rule_metadata(RuleMetadataFeature::AltRepeat, metadata);
    }

    fn draw_alt_repeat_editor_actions(
        &mut self,
        ui: &mut egui::Ui,
        viewport: egui::Rect,
        idx: usize,
        metrics: crate::ui_style::ResponsiveMetrics,
        action_size: Vec2,
    ) {
        let action_gap = metrics.value(8.0);
        let actions = FeatureEditorActionBar::new(ui, metrics);
        let actions_rect = actions.rect(viewport, action_size, 2, action_gap, 0.0);
        crate::ui_style::allocate_ui_at_rect(ui, actions_rect, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = action_gap;
                let clear_enabled = self.alt_repeat_clear_enabled(idx);
                let clear_resp = crate::ui_style::modern_button_with_font(
                    ui,
                    crate::i18n::tr_catalog(self.app_settings.language, "alt_repeat_editor.clear"),
                    action_size,
                    actions.font_size(),
                    clear_enabled,
                );
                if clear_resp.clicked() && clear_enabled {
                    self.clear_alt_repeat_slot(idx);
                }

                let undo_enabled = !self.alt_repeat_undo_stack.is_empty();
                let undo_resp = crate::ui_style::modern_button_with_font(
                    ui,
                    crate::i18n::tr_catalog(self.app_settings.language, "alt_repeat_editor.undo"),
                    action_size,
                    actions.font_size(),
                    undo_enabled,
                );
                if undo_resp.clicked() {
                    self.undo_alt_repeat_edit();
                }
            });
        });
    }
}
