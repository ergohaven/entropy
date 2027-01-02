use super::*;

fn combo_picker_allows_native_actions(
    field: ComboPickField, rynk: bool, native_keys: bool, native_output: bool,
) -> bool {
    match field {
        ComboPickField::Trigger(_) => rynk && native_keys,
        ComboPickField::Output => native_output,
    }
}

fn combo_layer_labels(
    lang: crate::i18n::Language,
    layer_names: &[String],
    layer_count: usize,
) -> Vec<String> {
    let mut labels = Vec::with_capacity(layer_count + 1);
    labels.push(crate::i18n::tr_catalog(lang, "combo_editor.all_layers").to_owned());
    labels.extend((0..layer_count).map(|layer| {
        let fallback = crate::i18n::tr_catalog_format(
            lang,
            "combo_editor.layer_number",
            &[("number", &layer.to_string())],
        );
        match layer_names.get(layer).map(|name| name.trim()) {
            Some(name) if !name.is_empty() && name != layer.to_string() => {
                format!("{layer}: {name}")
            }
            _ => fallback,
        }
    }));
    labels
}

// Single-control guide stages and full-list rows share the same control closure.
// This adapter only selects the shared layout; neither view owns field edits.
#[derive(Clone, Copy)]
pub(super) struct GuidedEditorControlRow {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) focused: bool,
}

impl GuidedEditorControlRow {
    pub(super) fn show(
        self,
        ui: &mut egui::Ui,
        label: &str,
        tooltip: Option<&str>,
        size: egui::Vec2,
        add_control: impl FnOnce(&mut egui::Ui),
    ) {
        if self.focused {
            settings_guided_value_row(ui, self.width, self.height, size, add_control);
        } else {
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                self.width,
                self.height,
                label,
                true,
                tooltip,
                size.x,
                add_control,
            );
        }
    }
}

/// Draw a shared local metadata field. Return a changed value only; focus,
/// navigation and automatic layout never update storage or editor history.
pub(super) fn rule_metadata_field(
    ui: &mut egui::Ui,
    row: GuidedEditorControlRow,
    language: crate::i18n::Language,
    feature: RuleMetadataFeature,
    slot: usize,
    description: bool,
    size: Vec2,
    current: &str,
) -> Option<String> {
    let tr = |key| crate::i18n::tr_catalog(language, key);
    let mut value = current.to_owned();
    if description {
        let slot = feature.action_slot(slot);
        row.show(ui, slot.description_label(language), Some(slot.description_help(language)), size, |ui| {
            slot.description_field(ui, language, size, &mut value);
        });
    } else {
        let label = tr(match feature {
            RuleMetadataFeature::KeyOverride => "key_override_editor.name",
            _ => "alt_repeat_editor.name",
        });
        let tooltip = tr(match feature {
            RuleMetadataFeature::Combo => "combo_editor.local_name_for_this_combo_slot",
            RuleMetadataFeature::KeyOverride => "key_override_editor.local_name_for_this_key_override_slot",
            RuleMetadataFeature::AltRepeat => "alt_repeat_editor.local_name_for_this_slot",
        });
        row.show(ui, label, Some(tooltip), size, |ui| {
            crate::ui_style::modern_text_field_sized(
                ui,
                egui::Id::unique(("rule_editor_metadata", feature, slot, description)),
                &mut value,
                size.x,
                size.y,
                label,
                12,
                egui::Align::Center,
            )
            .on_hover_text(tr("alt_repeat_editor.stored_locally_in_entropy"));
        });
    }
    (value != current).then_some(value)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ComboRow {
    Heading(&'static str),
    Slot,
    Triggers,
    Output,
    Layer,
    Timeout,
    Color,
    Name,
    Description,
}

fn combo_conditions(has_layer: bool, has_timeout: bool) -> Vec<ComboRow> {
    [
        has_layer.then_some(ComboRow::Layer),
        has_timeout.then_some(ComboRow::Timeout),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn combo_full_rows(conditions: &[ComboRow]) -> Vec<ComboRow> {
    use ComboRow::*;
    let mut rows = vec![
        Heading("rule_editor_metadata.group"),
        Slot,
        Name,
        Description,
        Heading("combo_editor.chord_group"),
        Triggers,
        Output,
    ];
    if !conditions.is_empty() {
        rows.push(Heading("combo_editor.conditions_group"));
        rows.extend_from_slice(conditions);
    }
    rows.extend([
        Heading("combo_editor.appearance_group"),
        Color,
    ]);
    rows
}

#[cfg(test)]
#[test]
fn combo_full_editor_has_local_metadata_before_chord_and_conditions() {
    use ComboRow::*;
    let rows = combo_full_rows(&combo_conditions(true, true));
    assert_eq!(&rows[..6], &[
        Heading("rule_editor_metadata.group"), Slot, Name, Description,
        Heading("combo_editor.chord_group"), Triggers,
    ]);
}

impl EntropyApp {
    pub(super) fn draw_combo_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        _ctx: &egui::Context,
        content_rect: egui::Rect,
    ) -> bool {
        use ComboRow::*;
        let lang = self.app_settings.language;
        let title = crate::i18n::tr(lang, crate::i18n::Key::ComboTitle);
        let description = crate::i18n::tr(lang, crate::i18n::Key::ComboDescription);
        let unavailable = if !matches!(
            self.firmware,
            FirmwareProtocol::Vial | FirmwareProtocol::Rynk
        ) {
            Some("Dynamic combos are not supported for this firmware")
        } else if self.combo_entries.is_empty() {
            Some("This device does not report any dynamic combo slots")
        } else {
            None
        };
        if let Some(message) = unavailable {
            settings_page(ui, content_rect, title, description, |ui| {
                crate::ui_style::modal_empty_state(ui, message, None);
            });
            return false;
        }

        let conditions =
            combo_conditions(self.supports_rmk_combo_layers, self.combo_term.is_some());
        let layout: [(_, _, &[ComboRow]); 6] = [
            (
                "combo_editor.guide_slot_title",
                "combo_editor.guide_slot_description",
                &[Slot],
            ),
            (
                "combo_editor.guide_triggers_title",
                "combo_editor.guide_triggers_description",
                &[Triggers],
            ),
            (
                "combo_editor.guide_output_title",
                "combo_editor.guide_output_description",
                &[Output],
            ),
            (
                "combo_editor.guide_conditions_title",
                "combo_editor.guide_conditions_description",
                &conditions,
            ),
            (
                "combo_editor.guide_color_title",
                "combo_editor.guide_color_description",
                &[Color],
            ),
            (
                "rule_editor_metadata.guide_title",
                "rule_editor_metadata.guide_description",
                &[Name, Description],
            ),
        ];
        let (steps, step_rows): (Vec<_>, Vec<_>) = layout
            .into_iter()
            .filter(|(_, _, rows)| !rows.is_empty())
            .map(|(title, description, rows)| {
                (
                    FeatureEditorGuideStep {
                        title,
                        description,
                        layout: GuidedStepLayout::Rows(rows.len()),
                    },
                    rows,
                )
            })
            .unzip();
        self.draw_guided_feature_editor(
            ui,
            content_rect,
            title,
            description,
            &steps,
            |app, ui, step| {
                app.draw_combo_editor_content(ui, &conditions, step.map(|idx| step_rows[idx]))
            },
        )
    }

    pub(super) fn push_combo_undo(&mut self) {
        self.push_combo_undo_with_metadata(None);
    }

    fn push_combo_undo_with_metadata(&mut self, metadata: Option<RuleMetadataUndo>) {
        self.combo_undo_stack.push(ComboUndoSnapshot {
            entries: self.combo_entries.clone(),
            metadata,
            colors: self.combo_colors.clone(),
            term: self.combo_term,
            selected: self.selected_combo,
            visible_count: self.combo_visible_count,
        });
        if self.combo_undo_stack.len() > 64 {
            self.combo_undo_stack.remove(0);
        }
    }

    fn open_combo_key_picker(&mut self, combo_idx: usize, field: ComboPickField) {
        let current_output = matches!(field, ComboPickField::Output)
            .then(|| self.combo_entries.get(combo_idx).map(|entry| entry.output))
            .flatten();
        self.combo_pick_target = Some((combo_idx, field));
        self.keycode_picker.layer_names = self.layer_names.clone();
        self.keycode_picker
            .open_full_key_picker(crate::keycode_picker::KeycodeTab::Basic);
        self.keycode_picker.set_assignment_target(match field {
            ComboPickField::Trigger(_) => crate::keycode_picker::BindingTarget::ComboTrigger,
            ComboPickField::Output => crate::keycode_picker::BindingTarget::ComboOutput,
        });
        let native_permission = combo_picker_allows_native_actions(
            field,
            self.keycode_picker.rynk_board && self.rynk_board_connected(),
            self.keycode_picker.supports_rmk_native_key_actions,
            self.keycode_picker.supports_rmk_native_combo_output,
        );
        self.keycode_picker.set_native_endpoint_permission(native_permission);
        if let Some(binding) = current_output {
            self.keycode_picker.select_tab_for_binding(binding);
        }
    }

    fn draw_combo_editor_content(
        &mut self,
        ui: &mut egui::Ui,
        conditions: &[ComboRow],
        guide_rows: Option<&[ComboRow]>,
    ) -> bool {
        let dark = ui.visuals().dark_mode;
        self.selected_combo = self
            .selected_combo
            .min(self.combo_entries.len().saturating_sub(1));
        normalize_combo_colors(&mut self.combo_colors, self.combo_entries.len());
        self.combo_visible_count = self.combo_entries.len().max(1);

        let combo_idx = self.selected_combo;
        let combo_undo_snapshot = ComboUndoSnapshot {
            entries: self.combo_entries.clone(),
            metadata: None,
            colors: self.combo_colors.clone(),
            term: self.combo_term,
            selected: self.selected_combo,
            visible_count: self.combo_visible_count,
        };
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let scale = metrics.scale;
        let content_width = crate::ui_style::settings_page_list_width(ui);
        let control_width = metrics.settings_control_width();
        let control_height = metrics.settings_control_height();
        let control_font_size = metrics.settings_control_font_size();
        let input_key_size = metrics.settings_keycap_size();
        let input_key_gap = metrics.value(4.0);
        let input_keys_control_width = 4.0 * input_key_size.x + 3.0 * input_key_gap;
        let timeout_control_width = metrics.value(118.0);
        let custom_pairs = self
            .layout
            .as_ref()
            .map(|l| l.custom_keycodes.clone())
            .unwrap_or_default();
        let custom = custom_pairs.as_slice();
        let mut combo_keycap_hovered = false;
        let selected_combo_empty = self
            .combo_entries
            .get(combo_idx)
            .map(|entry| {
                *entry == ComboEntry::default()
            })
            .unwrap_or(true)
            && self
                .combo_names
                .get(combo_idx)
                .map(|name| name.trim().is_empty())
                .unwrap_or(true);
        let selected_text = match self.combo_names.get(combo_idx) {
            Some(name) if !name.trim().is_empty() => format!("C{}: {}", combo_idx, name.trim()),
            _ => format!("C{}", combo_idx),
        };
        let selected_text_color = if selected_combo_empty {
            app_inactive_entry_text(dark)
        } else {
            ui.visuals().text_color()
        };
        let row_height = metrics.settings_keycap_row_height();
        let actions = FeatureEditorActionBar::new(ui, metrics);
        let action_size = actions.size(crate::ui_style::modal_action_button_size() * scale);
        let mut draw_rows = |app: &mut Self,
                             ui: &mut egui::Ui,
                             rows: &[ComboRow],
                             row_layout: GuidedEditorControlRow| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &row in rows {
                match row {
                    ComboRow::Heading(key) => {
                        crate::ui_style::settings_list_group_heading(
                            ui,
                            row_layout.width,
                            row_layout.height,
                            crate::i18n::tr_catalog(app.app_settings.language, key),
                        );
                    }
                    ComboRow::Slot => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "alt_repeat_editor.entry",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.select_combo_slot",
                            )),
                            egui::vec2(control_width, control_height),
                            |ui| {
                                let dropdown_id = ui.make_persistent_id("combo_entry_dropdown");
                                let dropdown_resp = crate::ui_style::modern_dropdown_button_sized(
                                    ui,
                                    dropdown_id,
                                    selected_text.as_str(),
                                    selected_text_color,
                                    control_width,
                                    control_height,
                                    control_font_size,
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
                                            .id_salt("combo_entry_dropdown_scroll")
                                            .max_height(142.0 * scale)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                for entry_idx in 0..app.combo_entries.len() {
                                                    let empty = app
                                                        .combo_entries
                                                        .get(entry_idx)
                                                        .map(|entry| {
                                                            *entry == ComboEntry::default()
                                                        })
                                                        .unwrap_or(true)
                                                        && app
                                                            .combo_names
                                                            .get(entry_idx)
                                                            .map(|name| name.trim().is_empty())
                                                            .unwrap_or(true);
                                                    let option_text = match app
                                                        .combo_names
                                                        .get(entry_idx)
                                                    {
                                                        Some(name) if !name.trim().is_empty() => {
                                                            format!(
                                                                "C{}: {}",
                                                                entry_idx,
                                                                name.trim()
                                                            )
                                                        }
                                                        _ => format!("C{}", entry_idx),
                                                    };
                                                    let selected = entry_idx == app.selected_combo;
                                                    let (option_rect, option_resp) = ui
                                                        .allocate_exact_size(
                                                            Vec2::new(control_width, 28.0 * scale),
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
                                                            option_rect.left() + 10.0,
                                                            option_rect.center().y,
                                                        ),
                                                        egui::Align2::LEFT_CENTER,
                                                        option_text,
                                                        FontId::proportional(12.0 * scale),
                                                        if selected {
                                                            ui.visuals().text_color()
                                                        } else if empty {
                                                            app_inactive_entry_text(dark)
                                                        } else {
                                                            app_muted_text(dark)
                                                        },
                                                    );
                                                    if option_resp.clicked() {
                                                        app.selected_combo = entry_idx;
                                                        egui::Popup::close_all(ui.ctx());
                                                    }
                                                }
                                            });
                                    },
                                );
                            },
                        );
                    }
                    ComboRow::Triggers => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.input_keys",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.keys_that_must_be_pressed_together",
                            )),
                            egui::vec2(input_keys_control_width, input_key_size.y),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = input_key_gap;
                                for key_idx in 0..4 {
                                    let value = app.combo_entries[combo_idx].keys[key_idx];
                                    let button_label = if value.is_no() {
                                        String::new()
                                    } else {
                                        key_binding_label_with_macro_names(
                                            value,
                                            custom,
                                            &app.layer_names,
                                            &app.keycode_picker.macro_names,
                                            &app.keycode_picker.tap_dance_names,
                                            app.app_settings.key_legend_layout,
                                        )
                                    };
                                    let hover_label = button_label.replace('\n', " ");
                                    let resp = crate::ui_style::modern_keycap_button(
                                        ui,
                                        &button_label,
                                        true,
                                    );
                                    if !hover_label.is_empty() {
                                        resp.clone().on_hover_text(hover_label.as_str());
                                    }
                                    combo_keycap_hovered |= resp.hovered();
                                    if resp.clicked_by(egui::PointerButton::Primary) {
                                        app.open_combo_key_picker(
                                            combo_idx,
                                            ComboPickField::Trigger(key_idx),
                                        );
                                    }
                                    if resp.clicked_by(egui::PointerButton::Secondary) {
                                        app.secondary_click_handled = true;
                                        if value != 0u16.into() {
                                            app.push_combo_undo();
                                            app.combo_entries[combo_idx].keys[key_idx] = 0u16.into();
                                            app.mark_combo_dirty();
                                        }
                                    }
                                }
                            },
                        );
                    }
                    ComboRow::Output => {
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.output_key",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.keycode_sent_when_the_combo_activates",
                            )),
                            input_key_size,
                            |ui| {
                                let value = app.combo_entries[combo_idx].output;
                                let button_label = if value.is_no() {
                                    String::new()
                                } else {
                                    key_binding_label_with_macro_names(
                                        value,
                                        custom,
                                        &app.layer_names,
                                        &app.keycode_picker.macro_names,
                                        &app.keycode_picker.tap_dance_names,
                                        app.app_settings.key_legend_layout,
                                    )
                                };
                                let hover_label = button_label.replace('\n', " ");
                                let resp =
                                    crate::ui_style::modern_keycap_button(ui, &button_label, true);
                                if !hover_label.is_empty() {
                                    let tooltip = key_binding_tooltip_with_macro_names(
                                        value,
                                        custom,
                                        &app.layer_names,
                                        &app.keycode_picker.macro_names,
                                        &app.keycode_picker.macro_descriptions,
                                        &app.keycode_picker.tap_dance_names,
                                    );
                                    resp.clone().on_hover_text(crate::i18n::tr_text(
                                        app.app_settings.language,
                                        &tooltip,
                                    ));
                                }
                                combo_keycap_hovered |= resp.hovered();
                                if resp.clicked_by(egui::PointerButton::Primary) {
                                    app.open_combo_key_picker(combo_idx, ComboPickField::Output);
                                }
                                if resp.clicked_by(egui::PointerButton::Secondary) {
                                    app.secondary_click_handled = true;
                                    if !value.is_no() {
                                        app.push_combo_undo();
                                        app.combo_entries[combo_idx].output = Default::default();
                                        app.mark_combo_dirty();
                                    }
                                }
                            },
                        );
                    }
                    ComboRow::Layer => {
                        let layer_labels = combo_layer_labels(
                            app.app_settings.language,
                            &app.layer_names,
                            app.layer_count,
                        );
                        let selected_layer = app.combo_entries[combo_idx]
                            .layer
                            .filter(|layer| (*layer as usize) < app.layer_count)
                            .map(|layer| layer as usize + 1)
                            .unwrap_or(0);
                        let mut picked_layer = None;
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.layer",
                            ),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.layer_where_this_combo_can_activate",
                            )),
                            egui::vec2(control_width, control_height),
                            |ui| {
                                let dropdown_id =
                                    ui.make_persistent_id(("combo_layer_dropdown", combo_idx));
                                let (_, picked) = crate::ui_style::modern_dropdown_select_sized(
                                    ui,
                                    dropdown_id,
                                    &layer_labels,
                                    selected_layer,
                                    control_width,
                                    control_height,
                                    control_font_size,
                                );
                                picked_layer = picked;
                            },
                        );
                        if let Some(picked) = picked_layer {
                            let next_layer = if picked == 0 {
                                None
                            } else {
                                u8::try_from(picked - 1).ok()
                            };
                            if app.combo_entries[combo_idx].layer != next_layer {
                                app.combo_undo_stack.push(combo_undo_snapshot.clone());
                                if app.combo_undo_stack.len() > 64 {
                                    app.combo_undo_stack.remove(0);
                                }
                                app.combo_entries[combo_idx].layer = next_layer;
                                app.mark_combo_dirty();
                            }
                        }
                    }
                    ComboRow::Timeout => {
                        if let Some(current_combo_term) = app.combo_term {
                            row_layout.show(
                                ui,
                                crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "common.timeout",
                                ),
                                Some(crate::i18n::tr_catalog(
                                    app.app_settings.language,
                                    "combo_editor.maximum_time_between_combo_key_presses",
                                )),
                                egui::vec2(
                                    if row_layout.focused {
                                        70.0 * scale
                                    } else {
                                        timeout_control_width
                                    },
                                    control_height,
                                ),
                                |ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let edit_id = egui::Id::unique("combo_term");
                                            let mut combo_term_text = ui.ctx().data_mut(|d| {
                                                d.get_temp::<String>(edit_id).unwrap_or_else(|| {
                                                    current_combo_term.to_string()
                                                })
                                            });
                                            if combo_term_text.parse::<u16>().ok()
                                                != Some(current_combo_term)
                                                && !ui.memory(|m| m.has_focus(edit_id))
                                            {
                                                combo_term_text = current_combo_term.to_string();
                                            }
                                            let resp = crate::ui_style::modern_text_field_sized(
                                                ui,
                                                edit_id,
                                                &mut combo_term_text,
                                                70.0 * scale,
                                                control_height,
                                                "",
                                                4,
                                                egui::Align::RIGHT,
                                            );
                                            let resp = settings_field_unit_tooltip(
                                                resp,
                                                app.app_settings.language,
                                                false,
                                                SettingsFieldUnit::Milliseconds,
                                            );
                                            if resp.changed() {
                                                let filtered: String = combo_term_text
                                                    .chars()
                                                    .filter(|c| c.is_ascii_digit())
                                                    .take(4)
                                                    .collect();
                                                if filtered != combo_term_text {
                                                    combo_term_text = filtered;
                                                }
                                            }
                                            let commit = resp.lost_focus()
                                                || (resp.has_focus()
                                                    && ui.input(|i| {
                                                        i.key_pressed(egui::Key::Enter)
                                                    }));
                                            if commit {
                                                match combo_term_text.trim().parse::<u16>() {
                                                    Ok(parsed) => {
                                                        let next_combo_term = parsed.max(1);
                                                        if next_combo_term != current_combo_term {
                                                            app.combo_undo_stack
                                                                .push(combo_undo_snapshot.clone());
                                                            app.combo_term = Some(next_combo_term);
                                                            app.combo_term_dirty = true;
                                                        }
                                                        combo_term_text =
                                                            next_combo_term.to_string();
                                                    }
                                                    Err(_) => {
                                                        combo_term_text =
                                                            current_combo_term.to_string();
                                                    }
                                                }
                                            }
                                            ui.ctx().data_mut(|d| {
                                                d.insert_temp(edit_id, combo_term_text);
                                            });
                                            if app.combo_undo_stack.len() > 64 {
                                                app.combo_undo_stack.remove(0);
                                            }
                                        },
                                    );
                                },
                            );
                        }
                    }
                    ComboRow::Color => {
                        let selected_color = app
                            .combo_colors
                            .get(combo_idx)
                            .copied()
                            .unwrap_or(COMBO_NO_COLOR);
                        let color_palette = combo_color_palette(app.combo_entries.len());
                        let color_swatch_size = metrics.size(64.0, 34.0);
                        row_layout.show(
                            ui,
                            crate::i18n::tr_catalog(app.app_settings.language, "common.color"),
                            Some(crate::i18n::tr_catalog(
                                app.app_settings.language,
                                "combo_editor.local_color_for_combo_slot",
                            )),
                            color_swatch_size,
                            |ui| {
                                let popup_id =
                                    ui.make_persistent_id(("combo_color_picker", combo_idx));
                                let popup_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                                let swatch_border = if popup_open {
                                    app_accent()
                                } else if dark {
                                    Color32::from_gray(95)
                                } else {
                                    Color32::from_gray(185)
                                };
                                let (swatch_rect, swatch_resp) =
                                    ui.allocate_exact_size(color_swatch_size, Sense::click());
                                if swatch_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if swatch_resp.clicked() {
                                    egui::Popup::toggle_id(ui.ctx(), popup_id);
                                }
                                paint_combo_color_picker_button(
                                    ui,
                                    swatch_rect,
                                    selected_color,
                                    swatch_border,
                                    dark,
                                    scale,
                                );
                                swatch_resp
                                    .clone()
                                    .on_hover_text(combo_color_dropdown_label(
                                        app.app_settings.language,
                                        selected_color,
                                        &color_palette,
                                    ));
                                ui.style_mut().visuals.window_stroke =
                                    crate::ui_style::modal_outline_stroke(dark);
                                ui.style_mut().visuals.window_fill = app_surface_fill(dark);
                                crate::ui_style::popup_below_widget(
                                    ui,
                                    popup_id,
                                    &swatch_resp,
                                    egui::PopupCloseBehavior::CloseOnClickOutside,
                                    |ui| {
                                        let cell = metrics.value(28.0);
                                        let gap = metrics.value(6.0);
                                        const COLS: usize = 5;
                                        const VISIBLE_ROWS: usize = 5;
                                        let picker_width =
                                            cell * COLS as f32 + gap * (COLS - 1) as f32;
                                        let picker_height = cell * VISIBLE_ROWS as f32
                                            + gap * (VISIBLE_ROWS - 1) as f32;
                                        ui.set_min_width(picker_width);
                                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                        egui::ScrollArea::vertical()
                                            .id_salt(("combo_color_picker_scroll", combo_idx))
                                            .max_height(picker_height)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                let mut options =
                                                    Vec::with_capacity(color_palette.len() + 1);
                                                options.push(COMBO_NO_COLOR);
                                                options.extend(color_palette.iter().copied());
                                                for row in options.chunks(COLS) {
                                                    ui.horizontal(|ui| {
                                                        for color_value in row.iter().copied() {
                                                            let selected =
                                                                color_value == selected_color;
                                                            let used_by_other = color_value
                                                                != COMBO_NO_COLOR
                                                                && app
                                                                    .combo_colors
                                                                    .iter()
                                                                    .enumerate()
                                                                    .any(|(idx, value)| {
                                                                        idx != combo_idx
                                                                            && *value == color_value
                                                                    });
                                                            let enabled =
                                                                selected || !used_by_other;
                                                            let (cell_rect, cell_resp) = ui
                                                                .allocate_exact_size(
                                                                    Vec2::splat(cell),
                                                                    Sense::click(),
                                                                );
                                                            if enabled && cell_resp.hovered() {
                                                                ui.ctx().set_cursor_icon(
                                                                    egui::CursorIcon::PointingHand,
                                                                );
                                                            }
                                                            paint_combo_color_picker_cell(
                                                                ui,
                                                                cell_rect,
                                                                color_value,
                                                                selected,
                                                                enabled,
                                                                dark,
                                                                scale,
                                                            );
                                                            let option_label =
                                                                combo_color_dropdown_label(
                                                                    app.app_settings.language,
                                                                    color_value,
                                                                    &color_palette,
                                                                );
                                                            if enabled {
                                                                cell_resp
                                                                    .clone()
                                                                    .on_hover_text(option_label);
                                                            } else {
                                                                cell_resp.clone().on_hover_text(
                                                                    crate::i18n::tr_catalog(
                                                                        app.app_settings.language,
                                                                        "combo_editor.color_used",
                                                                    ),
                                                                );
                                                            }
                                                            if enabled
                                                                && cell_resp.clicked()
                                                                && app
                                                                    .combo_colors
                                                                    .get(combo_idx)
                                                                    .copied()
                                                                    != Some(color_value)
                                                            {
                                                                app.combo_undo_stack.push(
                                                                    combo_undo_snapshot.clone(),
                                                                );
                                                                if let Some(slot_color) = app
                                                                    .combo_colors
                                                                    .get_mut(combo_idx)
                                                                {
                                                                    *slot_color = color_value;
                                                                }
                                                                app.combo_colors_dirty = true;
                                                                egui::Popup::close_all(ui.ctx());
                                                            }
                                                        }
                                                    });
                                                }
                                            });
                                    },
                                );
                            },
                        );
                    }
                    ComboRow::Name | ComboRow::Description => {
                        let feature = RuleMetadataFeature::Combo;
                        let description = row == ComboRow::Description;
                        if let Some(value) = rule_metadata_field(
                            ui, row_layout, app.app_settings.language, feature, combo_idx, description,
                            Vec2::new(control_width, control_height),
                            app.rule_metadata_value(feature, combo_idx, description),
                        ) {
                            if !description {
                                let undo = app.rule_metadata_undo(feature, combo_idx, false);
                                app.push_combo_undo_with_metadata(Some(undo));
                            }
                            app.set_rule_metadata(feature, combo_idx, description, value);
                        }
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
                rows,
                GuidedEditorControlRow {
                    width,
                    height: row_height,
                    focused,
                },
            );
            return combo_keycap_hovered;
        }

        let rows = combo_full_rows(conditions);
        crate::ui_style::modal_content(
            ui,
            crate::ui_style::ModalLayout::new(content_width).with_top_padding(4.0 * scale),
            |ui| {
                let list = allocate_adaptive_settings_list_viewport_with_row_height(
                    ui,
                    "combo_settings",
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
                self.draw_combo_editor_actions(ui, list.viewport, combo_idx, metrics, action_size);
            },
        );
        combo_keycap_hovered
    }

    fn combo_clear_enabled(&self, slot: usize) -> bool {
        self.combo_entries.get(slot).is_some_and(|entry| {
            *entry != ComboEntry::default()
                || self.rule_metadata_present(RuleMetadataFeature::Combo, slot)
                || self.combo_colors.get(slot).is_some_and(|&color| color != COMBO_NO_COLOR)
        })
    }

    fn clear_combo_slot(&mut self, slot: usize) {
        if !self.combo_clear_enabled(slot) {
            return;
        }
        let feature = RuleMetadataFeature::Combo;
        let undo = self.rule_metadata_undo(feature, slot, true);
        self.push_combo_undo_with_metadata(Some(undo));
        if self.combo_entries[slot] != ComboEntry::default() {
            self.combo_entries[slot] = ComboEntry::default();
            self.mark_combo_dirty();
        }
        if let Some(color) = self.combo_colors.get_mut(slot).filter(|color| **color != COMBO_NO_COLOR) {
            *color = COMBO_NO_COLOR;
            self.combo_colors_dirty = true;
        }
        self.clear_rule_metadata(feature, slot);
    }

    fn undo_combo_edit(&mut self) {
        let Some(snapshot) = self.combo_undo_stack.pop() else {
            return;
        };
        if self.combo_entries != snapshot.entries {
            let mut recovery = Vec::new();
            for (index, (current, restored)) in self.combo_entries.iter().zip(&snapshot.entries).enumerate() {
                for (field, binding) in restored.trigger_bindings().enumerate() {
                    if current.trigger_bindings().nth(field) != Some(binding) {
                        recovery.push((index, ComboPickField::Trigger(field), binding));
                    }
                }
                if current.output != restored.output {
                    recovery.push((index, ComboPickField::Output, restored.output));
                }
            }
            self.combo_entries = snapshot.entries;
            self.mark_combo_dirty();
            self.combo_undo_recovery = Some((self.combo_edit_revision, recovery));
        }
        self.restore_rule_metadata(RuleMetadataFeature::Combo, snapshot.metadata);
        if self.combo_colors != snapshot.colors {
            self.combo_colors = snapshot.colors;
            self.combo_colors_dirty = true;
        }
        if self.combo_term != snapshot.term {
            self.combo_term = snapshot.term;
            self.combo_term_dirty = true;
        }
        self.combo_visible_count = snapshot.visible_count.clamp(1, self.combo_entries.len().max(1));
        self.selected_combo = snapshot.selected.min(self.combo_visible_count.saturating_sub(1));
    }

    fn draw_combo_editor_actions(
        &mut self,
        ui: &mut egui::Ui,
        viewport: egui::Rect,
        combo_idx: usize,
        metrics: crate::ui_style::ResponsiveMetrics,
        action_size: Vec2,
    ) {
        let action_gap = metrics.value(8.0);
        let actions = FeatureEditorActionBar::new(ui, metrics);
        let actions_rect = actions.rect(viewport, action_size, 2, action_gap, 0.0);
        crate::ui_style::allocate_ui_at_rect(ui, actions_rect, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = action_gap;
                let clear_enabled = self.combo_clear_enabled(combo_idx);
                let clear_resp = crate::ui_style::modern_button_with_font(
                    ui,
                    crate::i18n::tr_catalog(self.app_settings.language, "alt_repeat_editor.clear"),
                    action_size,
                    actions.font_size(),
                    clear_enabled,
                );
                if clear_resp.clicked() && clear_enabled {
                    self.clear_combo_slot(combo_idx);
                }
                let undo_enabled = !self.combo_undo_stack.is_empty();
                let undo_resp = crate::ui_style::modern_button_with_font(
                    ui,
                    crate::i18n::tr_catalog(self.app_settings.language, "alt_repeat_editor.undo"),
                    action_size,
                    actions.font_size(),
                    undo_enabled,
                );
                if undo_resp.clicked() && undo_enabled {
                    self.undo_combo_edit();
                }
            });
        });
    }
}

#[cfg(test)]
#[test]
fn combo_metadata_only_clear_and_undo_persist_without_dirtying_firmware() {
    let _storage = ScopedTempConfig::new();
    let ctx = egui::Context::default();
    let mut app = EntropyApp::new(&eframe::CreationContext::_new_kittest(ctx));
    let feature = RuleMetadataFeature::Combo;
    app.current_device_name = "Combo metadata".into();
    app.combo_entries = vec![ComboEntry::default(); 2];
    app.combo_colors = vec![COMBO_NO_COLOR; 2];
    app.set_rule_metadata(feature, 0, true, "Заметка".into());
    app.clear_combo_slot(0);
    assert_eq!(load_rule_descriptions(feature, &app.current_device_name)[0], "");
    assert!(!app.combo_clear_enabled(0));
    app.set_rule_metadata(feature, 1, true, "Unrelated note".into());
    app.undo_combo_edit();
    assert_eq!(load_rule_descriptions(feature, &app.current_device_name), ["Заметка", "Unrelated note"]);
    assert!(!app.combo_dirty && !app.combo_term_dirty && !app.combo_colors_dirty);
}

fn combo_color_dropdown_label(
    lang: crate::i18n::Language,
    color_value: u32,
    palette: &[u32],
) -> String {
    if color_value == COMBO_NO_COLOR {
        crate::i18n::tr_catalog(lang, "combo_editor.no_color").to_owned()
    } else if let Some(idx) = palette.iter().position(|color| *color == color_value) {
        crate::i18n::tr_catalog_format(
            lang,
            "combo_editor.color_number",
            &[("number", &(idx + 1).to_string())],
        )
    } else {
        format!("#{color_value:06X}")
    }
}

fn paint_combo_color_picker_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    color_value: u32,
    border: Color32,
    dark: bool,
    scale: f32,
) {
    ui.painter().rect(
        rect,
        9.0,
        app_surface_fill(dark),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    paint_combo_color_chip(
        ui,
        rect.shrink(5.0 * scale),
        color_value,
        false,
        Some(border.gamma_multiply(0.85)),
        dark,
        scale,
    );
}

fn paint_combo_color_picker_cell(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    color_value: u32,
    selected: bool,
    enabled: bool,
    dark: bool,
    scale: f32,
) {
    let outline = if selected {
        app_accent()
    } else if dark {
        Color32::from_rgb(72, 72, 76)
    } else {
        Color32::from_rgb(210, 210, 214)
    };
    ui.painter().rect(
        rect,
        7.0,
        app_surface_fill(dark),
        Stroke::new(if selected { 1.6_f32 } else { 1.0_f32 }, outline),
        egui::StrokeKind::Inside,
    );
    paint_combo_color_chip(
        ui,
        rect.shrink(4.5 * scale),
        color_value,
        !enabled,
        None,
        dark,
        scale,
    );
}

fn paint_combo_color_chip(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    color_value: u32,
    disabled: bool,
    stroke_color: Option<Color32>,
    dark: bool,
    scale: f32,
) {
    let stroke = stroke_color
        .map(|color| Stroke::new(1.0 * scale, color))
        .unwrap_or(Stroke::NONE);
    if color_value == COMBO_NO_COLOR {
        ui.painter().rect(
            rect,
            5.0,
            Color32::TRANSPARENT,
            stroke,
            egui::StrokeKind::Inside,
        );
        let slash = Stroke::new(1.2 * scale, app_muted_text(dark));
        ui.painter().line_segment(
            [
                rect.left_top() + egui::vec2(4.0 * scale, 4.0 * scale),
                rect.right_bottom() - egui::vec2(4.0 * scale, 4.0 * scale),
            ],
            slash,
        );
        return;
    }

    let mut color = combo_color32(color_value).gamma_multiply(0.92);
    if disabled {
        color = color.gamma_multiply(0.42);
    }
    ui.painter()
        .rect(rect, 5.0, color, stroke, egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_picker_reopens_full_context_with_field_specific_native_gate() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        for capability in [false, true] {
            for field in [ComboPickField::Trigger(0), ComboPickField::Output] {
                let mut app = EntropyApp::new_inert_for_test();
                let output = crate::keyboard::KeyBinding::Vial(0x0204);
                app.combo_entries = vec![ComboEntry {
                    output,
                    ..Default::default()
                }];
                app.layer_names = vec!["Base".into(), "Nav".into()];
                app.keycode_picker.supports_rmk_native_combo_output = capability;
                app.keycode_picker.open_key_override_trigger_picker(0x0004);
                app.keycode_picker
                    .open_regular_key_picker_with_mod_key(true);
                app.keycode_picker.result = Some(0x0006.into());
                app.keycode_picker
                    .begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey {
                        base: 0x2100,
                        original: Some(0x2104.into()),
                    });

                app.open_combo_key_picker(0, field);

                assert!(app.keycode_picker.is_open());
                assert!(app.keycode_picker.result.is_none());
                assert!(matches!(app.combo_pick_target, Some((0, target)) if target == field));
                assert_eq!(app.keycode_picker.layer_names, app.layer_names);
                assert_eq!(
                    app.keycode_picker.native_endpoint_permission(),
                    combo_picker_allows_native_actions(field, false, false, capability),
                );
                let expected_tab = match field {
                    ComboPickField::Trigger(_) => crate::keycode_picker::KeycodeTab::Basic,
                    ComboPickField::Output => crate::keycode_picker::KeycodeTab::Modifiers,
                };
                assert_eq!(app.keycode_picker.selected_tab, expected_tab);
                assert!(app.keycode_picker.regular_grammar().is_none());
                assert_eq!(
                    app.keycode_picker.picker_phase(),
                    Some(crate::keycode_picker::PickerPhase::Action)
                );
                assert!(app.keycode_picker.picker_value_supported(0));
                assert!(app.keycode_picker.modifier_key_base().is_none());
                assert!(app.keycode_picker.tap_key_base().is_none());
                assert!(app.keycode_picker.original_tap_hold().is_none());
                assert!(app.keycode_picker.layer_picker_base().is_none());
                assert_eq!(app.combo_entries[0].output, output);
                assert_eq!(app.combo_entries[0].keys, ComboEntry::default().keys);
                assert!(!app.combo_dirty);
                assert!(app.combo_undo_stack.is_empty());
            }
        }
    }

    #[test]
    fn combo_output_picker_preserves_alt_side_for_chords_and_mod_taps() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        for (button, expected, caption) in [
            (egui::PointerButton::Primary, 0x042D, "Alt/key"),
            (egui::PointerButton::Secondary, 0x142D, "Alt/key"),
            (egui::PointerButton::Primary, 0x242D, "Hold Alt/key"),
            (egui::PointerButton::Secondary, 0x342D, "Hold Alt/key"),
        ] {
            let mut app = EntropyApp::new_inert_for_test();
            app.combo_entries = vec![ComboEntry::default()];
            app.keycode_picker.language = crate::i18n::Language::English;
            app.open_combo_key_picker(0, ComboPickField::Output);
            app.keycode_picker.selected_tab = crate::keycode_picker::KeycodeTab::Modifiers;

            let mut harness = egui_kittest::Harness::builder()
                .with_context_setup(crate::keycode_picker::setup_picker_test_fonts)
                .with_size(egui::vec2(1_400.0, 1_000.0))
                .build_ui_state(
                    |ui, app: &mut EntropyApp| {
                        app.keycode_picker.show(
                            ui.ctx(),
                            crate::app::DeferredPickerDataState::Ready,
                            crate::app::DeferredPickerDataState::Ready,
                        );
                    },
                    app,
                );
            harness.run();
            harness
                .get_by_role_and_label(Role::Button, caption)
                .click_button(button);
            harness.run();
            let is_mod_tap = expected & 0x2000 != 0;
            let pending = if is_mod_tap {
                harness.state().keycode_picker.tap_key_base()
            } else {
                harness.state().keycode_picker.modifier_key_base()
            };
            assert_eq!(pending, Some(expected & 0xFF00));

            // Both phases stay in the shared picker. Select the key from the
            // normal Symbols tab, not a phase-specific dialog.
            harness.get_by_label("Key Picker");
            harness.get_by_role_and_label(Role::Tab, "Symbols").click();
            harness.run();
            harness.get_by_role_and_label(Role::Button, "_ -").click();
            harness.run();
            assert_eq!(
                harness.state().keycode_picker.result,
                Some(crate::keyboard::KeyBinding::Vial(expected)),
            );

            let ctx = harness.ctx.clone();
            harness.state_mut().apply_picker_results(&ctx);
            assert_eq!(
                harness.state().combo_entries[0].output,
                crate::keyboard::KeyBinding::Vial(expected),
            );
            assert!(harness.state().combo_dirty);
        }
    }

    #[test]
    fn rynk_combo_picker_commits_and_undoes_exact_native_trigger() {
        use crate::keyboard::KeyBinding;
        use rmk_types_rynk::action::{Action, KeyAction};
        use rmk_types_rynk::keycode::{HidKeyCode, KeyCode};
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let mut app = EntropyApp::new_inert_for_test();
        let json = serde_json::json!({"matrix":{"rows":1,"cols":1}, "layouts":{"keymap":[["0,0"]]}});
        let mut layout = KeyboardLayout::from_vial_json(&json).unwrap();
        layout.firmware = FirmwareProtocol::Rynk;
        app.layout = Some(layout);
        app.keycode_picker.rynk_board = true;
        app.keycode_picker.supports_rmk_native_key_actions = true;
        app.keycode_picker.layer_count = 1;
        let trigger = |profile| KeyBinding::Rynk(KeyAction::TapHold(
            Action::Key(KeyCode::Hid(HidKeyCode::A)), Action::LayerOn(0), profile));
        app.combo_entries = vec![ComboEntry::from_vial([4, 5, 0, 0], 6, None)];
        app.combo_entries[0].keys[0] = trigger(7);
        app.open_combo_key_picker(0, ComboPickField::Trigger(0));
        assert!(app.keycode_picker.native_endpoint_permission());
        app.keycode_picker.result = Some(trigger(9));
        app.apply_picker_results(&egui::Context::default());
        assert_eq!(app.combo_entries[0].keys[0], trigger(9));
        assert_eq!(app.combo_entries[0].keys[1], KeyBinding::Vial(5));
        app.combo_synced_entries = app.combo_entries.clone();
        app.keycode_picker.supports_rmk_native_key_actions = false;
        app.undo_combo_edit();
        assert_eq!(app.combo_entries[0].keys[0], trigger(7));
        assert!(app.check_combo_action_assignments().is_ok());
        app.mark_combo_dirty();
        assert!(app.check_combo_action_assignments().is_err());
    }

    #[test]
    fn combo_trigger_permission_requires_both_rynk_and_native_key_capability() {
        assert!(combo_picker_allows_native_actions(ComboPickField::Output, false, false, true));
        assert!(!combo_picker_allows_native_actions(ComboPickField::Output, true, true, false));
        assert!(!combo_picker_allows_native_actions(ComboPickField::Trigger(0), false, true, true));
        assert!(!combo_picker_allows_native_actions(ComboPickField::Trigger(0), true, false, true));
        assert!(combo_picker_allows_native_actions(ComboPickField::Trigger(0), true, true, false));
    }

    #[test]
    fn combo_layer_labels_include_all_layers_and_local_names() {
        assert_eq!(
            combo_layer_labels(
                crate::i18n::Language::English,
                &["Base".to_owned(), "1".to_owned(), "Nav".to_owned()],
                3,
            ),
            vec!["All layers", "0: Base", "Layer 1", "2: Nav"]
        );
    }
}
