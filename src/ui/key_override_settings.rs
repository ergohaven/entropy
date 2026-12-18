use super::combo_settings_ui::{GuidedEditorControlRow, rule_metadata_field};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyOverrideRow {
    MetadataHeading,
    RuleHeading,
    Slot,
    Name,
    Description,
    KeyPair,
    OriginalKey,
    ReplacementKey,
    ConditionsHeading,
    Layers,
    RequiredMods,
    MatchAnyMod,
    BlockedMods,
    BehaviorHeading,
    SuppressedMods,
    Advanced,
    TriggerPress,
    RequiredModPress,
    BlockedModRelease,
    StayActive,
    NoResend,
}

const KEY_OVERRIDE_LIST: &str = "key_override_settings";
const KEY_OVERRIDE_PRIMARY_ROWS: &[KeyOverrideRow] = &[
    KeyOverrideRow::MetadataHeading,
    KeyOverrideRow::Slot,
    KeyOverrideRow::Name,
    KeyOverrideRow::Description,
    KeyOverrideRow::RuleHeading,
    KeyOverrideRow::KeyPair,
    KeyOverrideRow::ConditionsHeading,
    KeyOverrideRow::Layers,
    KeyOverrideRow::RequiredMods,
    KeyOverrideRow::MatchAnyMod,
    KeyOverrideRow::BlockedMods,
    KeyOverrideRow::BehaviorHeading,
    KeyOverrideRow::SuppressedMods,
    KeyOverrideRow::Advanced,
];
const KEY_OVERRIDE_ADVANCED_ROWS: &[KeyOverrideRow] = &[
    KeyOverrideRow::TriggerPress,
    KeyOverrideRow::RequiredModPress,
    KeyOverrideRow::BlockedModRelease,
    KeyOverrideRow::StayActive,
    KeyOverrideRow::NoResend,
];

fn key_override_rows(advanced_open: bool) -> Vec<KeyOverrideRow> {
    let mut rows = KEY_OVERRIDE_PRIMARY_ROWS.to_vec();
    if advanced_open {
        rows.extend_from_slice(KEY_OVERRIDE_ADVANCED_ROWS);
    }
    rows
}

struct KeyOverrideGuideStep {
    title: &'static str,
    description: &'static str,
    rows: &'static [KeyOverrideRow],
}

const KEY_OVERRIDE_GUIDE_STEPS: &[KeyOverrideGuideStep] = &[
    KeyOverrideGuideStep {
        title: "guided_settings.slot_title",
        description: "guided_settings.slot_description",
        rows: &[KeyOverrideRow::Slot],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.original_title",
        description: "guided_settings.original_description",
        rows: &[KeyOverrideRow::OriginalKey],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.replacement_title",
        description: "guided_settings.replacement_description",
        rows: &[KeyOverrideRow::ReplacementKey],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.layers_title",
        description: "guided_settings.layers_description",
        rows: &[KeyOverrideRow::Layers],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.required_title",
        description: "guided_settings.required_description",
        rows: &[KeyOverrideRow::RequiredMods],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.match_title",
        description: "guided_settings.match_description",
        rows: &[KeyOverrideRow::MatchAnyMod],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.blocked_title",
        description: "guided_settings.blocked_description",
        rows: &[KeyOverrideRow::BlockedMods],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.behavior_title",
        description: "guided_settings.behavior_description",
        rows: &[KeyOverrideRow::SuppressedMods],
    },
    KeyOverrideGuideStep {
        title: "guided_settings.advanced_title",
        description: "guided_settings.advanced_description",
        rows: KEY_OVERRIDE_ADVANCED_ROWS,
    },
    KeyOverrideGuideStep {
        title: "rule_editor_metadata.guide_title",
        description: "rule_editor_metadata.guide_description",
        rows: &[KeyOverrideRow::Name, KeyOverrideRow::Description],
    },
];

fn key_override_guide_id() -> egui::Id {
    super::feature_editor_guide::feature_editor_guide_id(TutorialFeature::KeyOverride)
}

fn draw_key_override_rule_preview(
    ui: &mut egui::Ui,
    language: crate::i18n::Language,
    rows: &[KeyOverrideRow],
    trigger: &str,
    replacement: &str,
) {
    if rows != [KeyOverrideRow::ReplacementKey]
        || trigger.trim().is_empty()
        || replacement.trim().is_empty()
    {
        return;
    }
    let m = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let font = egui::FontId::proportional(m.value(13.0));
    let line_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    let gap = m.value(8.0);
    if ui.available_height() < gap + line_height {
        return;
    }
    let single_line = |label: &str| label.split_whitespace().collect::<Vec<_>>().join(" ");
    let preview = crate::i18n::tr_catalog_format(
        language,
        "guided_settings.rule_preview",
        &[("trigger", &single_line(trigger)), ("replacement", &single_line(replacement))],
    );
    ui.add_space(gap);
    ui.vertical_centered(|ui| {
        let text = egui::RichText::new(&preview)
            .font(font)
            .color(crate::ui_style::muted_text(ui.visuals().dark_mode));
        ui.add(egui::Label::new(text).truncate()).on_hover_text(preview);
    });
}

const KEY_OVERRIDE_PAIR_GAP: f32 = 6.0;
const KEY_OVERRIDE_PAIR_ARROW_WIDTH: f32 = 20.0;

fn key_override_key_pair(
    ui: &mut egui::Ui,
    legends: [&str; 2],
    field_names: [&str; 2],
) -> [egui::Response; 2] {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    ui.spacing_mut().item_spacing.x = metrics.value(KEY_OVERRIDE_PAIR_GAP);
    let trigger = key_override_keycap(ui, legends[0], field_names[0]);
    ui.add_sized(
        egui::vec2(
            metrics.value(KEY_OVERRIDE_PAIR_ARROW_WIDTH),
            metrics.settings_keycap_size().y,
        ),
        egui::Label::new(
            egui::RichText::new("→")
                .size(metrics.value(16.0))
                .color(crate::ui_style::muted_text(ui.visuals().dark_mode)),
        )
        .halign(egui::Align::Center),
    );
    [trigger, key_override_keycap(ui, legends[1], field_names[1])]
}

fn key_override_keycap(ui: &mut egui::Ui, legend: &str, field_name: &str) -> egui::Response {
    let response = crate::ui_style::modern_keycap_button(ui, legend, true);
    response.widget_info(|| {
        let caption = if legend.is_empty() {
            field_name.to_owned()
        } else {
            format!("{}: {}", field_name, legend.replace('\n', " "))
        };
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), caption)
    });
    response
}

fn key_override_editor_value_row(
    focus_width: Option<f32>,
    ui: &mut egui::Ui,
    list_width: f32,
    row_height: f32,
    label: &str,
    label_enabled: bool,
    tooltip: Option<&str>,
    control_width: f32,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    if let Some(width) = focus_width {
        let height =
            crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx()).settings_control_height();
        settings_guided_value_row(
            ui,
            width,
            row_height,
            egui::vec2(control_width, height),
            add_control,
        );
    } else {
        crate::ui_style::settings_list_row_with_tooltip(
            ui,
            list_width,
            row_height,
            label,
            label_enabled,
            tooltip,
            control_width,
            add_control,
        );
    }
}

impl EntropyApp {
    pub(super) fn reset_key_override_guide(ctx: &egui::Context) {
        ctx.data_mut(|data| {
            data.remove_temp::<GuidedSettingsView>(key_override_guide_id());
            data.remove::<GuidedSelection<usize>>(
                key_override_guide_id().with("selection"),
            );
        });
    }

    pub(super) fn draw_key_override_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
    ) {
        let lang = self.app_settings.language;
        let title = crate::i18n::tr(lang, crate::i18n::Key::KeyOverridesTitle);
        let mut guide = ui.ctx().data_mut(|data| {
            data.get_temp::<GuidedSettingsView>(key_override_guide_id())
                .unwrap_or_default()
        });
        let guide_available = self.app_settings.guided_settings_enabled
            && matches!(
                self.firmware,
                FirmwareProtocol::Vial | FirmwareProtocol::Rynk
            )
            && !self.key_override_entries.is_empty();
        if guide_available && !guide.show_all {
            let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
            let step = &KEY_OVERRIDE_GUIDE_STEPS[guide.step];
            let (body, footer) = GuidedStepLayout::Rows(step.rows.len()).page_rects(content_rect, metrics);
            let stage = step_page_stage(body, metrics);
            let reduced = self.app_settings.reduce_guided_motion || ui.style().animation_time <= 0.0;
            let motion = guide.motion(ui.ctx(), reduced);
            let tr = |key| crate::i18n::tr_catalog(lang, key);
            let outgoing = motion
                .outgoing_step()
                .and_then(|index| KEY_OVERRIDE_GUIDE_STEPS.get(index))
                .map(|step| (tr(step.title), tr(step.description)));
            settings_guided_header(
                ui,
                stage.intro,
                lang,
                title,
                guide.step,
                KEY_OVERRIDE_GUIDE_STEPS.len(),
                tr(step.title),
                tr(step.description),
                motion,
                outgoing,
            );
            settings_guided_page(ui, body, stage, |ui| {
                self.draw_key_override_editor_content(ui, &guide, Some(stage.control_center_y))
            });
            let current = &self.key_override_entries[self.selected_key_override];
            let rows = KEY_OVERRIDE_GUIDE_STEPS[guide.step].rows;
            let can_advance = rows != [KeyOverrideRow::OriginalKey]
                || Self::key_override_entry_exists(current);
            let caption = if guide.step + 1 == KEY_OVERRIDE_GUIDE_STEPS.len() {
                "guided_settings.done"
            } else {
                "guided_settings.next"
            };
            let navigation_enabled = !self.keycode_picker.is_open()
                && !egui::Popup::is_any_open(ui.ctx());
            if let Some(action) = settings_guided_actions(
                ui,
                lang,
                crate::i18n::tr_catalog(lang, caption),
                guide.step > 0,
                can_advance,
                navigation_enabled,
                footer,
            ) {
                if matches!(action, GuidedSettingsAction::ShowTutorial) {
                    self.replay_feature_tutorial(ui.ctx());
                } else {
                    guide.apply(action, KEY_OVERRIDE_GUIDE_STEPS.len(), can_advance, ui.input(|i| i.time));
                    ui.ctx().request_repaint();
                }
            }
        } else {
            let description = crate::i18n::tr(lang, crate::i18n::Key::KeyOverridesDescription);
            if guide_available {
                let (_, links) = full_feature_editor_page(ui, content_rect, title, description, |ui| {
                    self.draw_key_override_editor_content(ui, &guide, None)
                });
                self.draw_full_feature_editor_links(ui, links, &mut guide);
            } else {
                settings_page(ui, content_rect, title, description, |ui| {
                    self.draw_key_override_editor_content(ui, &guide, None)
                });
            }
        }
        if self.app_settings.guided_settings_enabled {
            ui.ctx().data_mut(|data| data.insert_temp(key_override_guide_id(), guide));
        }
    }

    pub(super) fn push_key_override_undo(&mut self) {
        self.push_key_override_undo_with_metadata(None);
    }

    fn push_key_override_undo_with_metadata(&mut self, metadata: Option<RuleMetadataUndo>) {
        self.key_override_undo_stack.push((
            self.key_override_entries.clone(),
            metadata,
            self.selected_key_override,
            self.key_override_visible_count,
        ));
        if self.key_override_undo_stack.len() > 64 {
            self.key_override_undo_stack.remove(0);
        }
    }

    #[cfg(test)]
    fn write_all_key_overrides_with_recovery(&mut self, recovery: bool) -> bool {
        self.write_changed_key_overrides(0..self.key_override_entries.len(), recovery)
    }

    fn write_changed_key_overrides(
        &mut self,
        changed: impl IntoIterator<Item = usize>,
        recovery: bool,
    ) -> bool {
        // A later authored edit revokes recovery intent. Conversely an Undo
        // only grants recovery to the slots it actually restored.
        if !recovery {
            self.key_override_pending_slots.values_mut().for_each(|recovery| *recovery = false);
        }
        self.key_override_pending_slots.extend(changed.into_iter().map(|slot| (slot, recovery)));
        self.flush_key_override_batch()
    }

    fn flush_key_override_batch(&mut self) -> bool {
        if self.hid_write_task_active() {
            self.key_override_dirty = !self.key_override_pending_slots.is_empty();
            return !self.key_override_dirty;
        }
        // Preflight the complete pending batch before the first SET. Only
        // exact Undo payloads skip authorship admission, not codec admission.
        let slots = std::mem::take(&mut self.key_override_pending_slots);
        let preflight = slots.iter().try_for_each(|(&slot, &recovery)| {
            if recovery {
                if let (Some(device), Some(entry)) = (&self.hid_device, self.key_override_entries.get(slot)) {
                    device.preflight_key_override(slot as u8, entry).map_err(|error| error.to_string())?;
                }
                Ok(())
            } else {
                self.check_key_override_assignments(std::iter::once(slot))
            }
        });
        if let Err(reason) = preflight {
            self.status_msg = reason;
            self.key_override_dirty = false;
            return true; // consumed refusal, draft remains intact
        }
        for (slot, recovery) in slots {
            if !self.write_key_override_admitted(slot, recovery) {
                self.key_override_pending_slots.insert(slot, recovery);
            }
        }
        self.key_override_dirty = !self.key_override_pending_slots.is_empty();
        !self.key_override_dirty
    }

    fn key_override_clear_enabled(&self, slot: usize) -> bool {
        self.key_override_entries.get(slot).is_some_and(|entry| {
            *entry != KeyOverrideEntry::default()
                || self.rule_metadata_present(RuleMetadataFeature::KeyOverride, slot)
        })
    }

    fn clear_key_override_slot(&mut self, slot: usize) {
        if !self.key_override_clear_enabled(slot) {
            return;
        }
        let feature = RuleMetadataFeature::KeyOverride;
        let undo = self.rule_metadata_undo(feature, slot, true);
        self.push_key_override_undo_with_metadata(Some(undo));
        if self.key_override_entries[slot] != KeyOverrideEntry::default() {
            self.key_override_entries[slot] = KeyOverrideEntry::default();
            self.write_key_override(slot);
        }
        self.clear_rule_metadata(feature, slot);
    }

    fn undo_key_override_edit(&mut self) {
        let Some((entries, metadata, selected, visible_count)) = self.key_override_undo_stack.pop() else {
            return;
        };
        let changed: Vec<_> = entries.iter().enumerate()
            .filter_map(|(slot, entry)| (self.key_override_entries.get(slot) != Some(entry)).then_some(slot))
            .collect();
        self.key_override_entries = entries;
        self.key_override_visible_count = visible_count.clamp(1, self.key_override_entries.len().max(1));
        self.selected_key_override = selected.min(self.key_override_visible_count.saturating_sub(1));
        self.restore_rule_metadata(RuleMetadataFeature::KeyOverride, metadata);
        if !changed.is_empty() {
            self.write_changed_key_overrides(changed, true);
        }
    }

    fn check_key_override_assignments(&self, indices: impl IntoIterator<Item = usize>) -> Result<(), String> {
        use crate::keycode_picker::BindingTarget;
        for index in indices {
            let Some(entry) = self.key_override_entries.get(index) else { continue; };
            if let Some(device) = self.hid_device.as_ref() {
                device.preflight_key_override(index as u8, entry).map_err(|error| error.to_string())?;
            }
            // Zero is the editor's deletion sentinel, not a new trigger.
            let trigger_target = if entry.trigger.is_no() { BindingTarget::Key } else { BindingTarget::OverrideTrigger };
            if self.check_action_assignment(entry.trigger.into(), None, trigger_target).is_ok()
                && self.check_action_assignment(entry.replacement.into(), None, BindingTarget::OverrideReplacement).is_ok() { continue; }
            // This editor has no synced snapshot. Read the exact destination
            // instead of treating its already-mutated draft as approval.
            let previous = match self.hid_device.as_ref() {
                Some(device) => {
                    let read_error = |error| format!("Action assignment refused: cannot confirm Key Override {}: {error}", index + 1);
                    let entry = device.get_key_override_entry(index as u8).map_err(read_error)?;
                    Some((entry.trigger, entry.replacement))
                }
                None => None,
            };
            self.check_action_assignment(entry.trigger.into(), previous.map(|e| e.0.into()), trigger_target)?;
            self.check_action_assignment(entry.replacement.into(), previous.map(|e| e.1.into()), BindingTarget::OverrideReplacement)?;
        }
        Ok(())
    }

    fn key_override_entry_exists(entry: &KeyOverrideEntry) -> bool {
        // Vial and RMK Fork both require a trigger. Keeping editor defaults or
        // modifier masks without one must not turn an empty slot into an
        // enabled rule. QMK/Vial also require the trigger itself to be a
        // non-modifier key; modifiers belong in `trigger_mods`.
        !entry.trigger.is_no() && (entry.native.is_some()
            || !matches!(entry.trigger, crate::keyboard::KeyBinding::Vial(0x00E0..=0x00E7)))
    }

    pub(super) fn initialize_key_override_entry(entry: &mut KeyOverrideEntry) {
        if !entry.trigger.is_no() || entry.native.is_some() {
            return;
        }

        // Match QMK/Vial's usable defaults. RMK's Fork wire adapter preserves
        // the same bits, so a newly picked trigger works immediately on both
        // firmware families without requiring six extra manual toggles.
        if entry.layers == 0 {
            entry.layers = u16::MAX;
        }
        if !entry.options.activation_trigger_down
            && !entry.options.activation_required_mod_down
            && !entry.options.activation_negative_mod_up
        {
            entry.options.activation_trigger_down = true;
            entry.options.activation_required_mod_down = true;
            entry.options.activation_negative_mod_up = true;
        }
    }

    pub(super) fn normalize_key_override_entry(entry: &mut KeyOverrideEntry) {
        // Native reads must remain read-only, including intentionally disabled
        // rules and modifier/compound triggers. Only an explicit trigger edit
        // changes activation; all other edits retain the stored option bit.
        if entry.native.as_ref().is_some_and(|source| {
            crate::rynk::keycode::key_binding(source.trigger) == entry.trigger
        }) { return; }
        entry.options.enabled = Self::key_override_entry_exists(entry);
    }

    pub(super) fn write_key_override(&mut self, idx: usize) -> bool {
        self.write_changed_key_overrides(std::iter::once(idx), false)
    }

    fn write_key_override_admitted(&mut self, idx: usize, recovery: bool) -> bool {
        let Some(entry) = self.key_override_entries.get_mut(idx) else {
            return true;
        };
        if !recovery {
            Self::normalize_key_override_entry(entry);
        }
        let entry = entry.clone();
        if self.hid_write_task_active() {
            self.key_override_dirty = true;
            return false;
        }
        let Some(hid) = &self.hid_device else {
            self.key_override_dirty = true;
            return false;
        };
        if let Err(e) = hid.set_key_override(idx as u8, &entry) {
            self.status_msg = format!("Failed to save Key Override {}: {}", idx + 1, e);
            log::warn!("set_key_override({idx}) failed: {e}");
            self.key_override_dirty = true;
            false
        } else {
            if hid.is_rynk() {
                // Advance the merge source after a successful whole-Fork SET.
                // Otherwise a later low-layer edit could resurrect old high
                // bits after the user explicitly selected All layers.
                if let Ok(config) = crate::rynk::dynamic::fork(&entry) {
                    self.key_override_entries[idx] = crate::rynk::dynamic::key_override_entry(&config).0;
                }
            }
            true
        }
    }

    pub(super) fn flush_pending_key_override_writes(&mut self) {
        if self.key_override_dirty && !self.hid_write_task_active() {
            self.flush_key_override_batch();
        }
    }

    fn open_key_override_picker(&mut self, target: KeyOverridePickField) {
        let current_value = self
            .key_override_entries
            .get(self.selected_key_override)
            .map(|entry| match target {
                KeyOverridePickField::Trigger => entry.trigger,
                KeyOverridePickField::Replacement => entry.replacement,
            })
            .unwrap_or_default();
        self.key_override_pick_target = Some(target);
        self.keycode_picker.layer_names = self.layer_names.clone();
        if self.hid_device.as_ref().is_some_and(|device| device.is_rynk()) {
            match target {
                KeyOverridePickField::Trigger => self.keycode_picker.open_native_key_override_trigger_picker(current_value),
                KeyOverridePickField::Replacement => self.keycode_picker.open_native_key_override_replacement_picker(current_value),
            }
            return;
        }
        match target {
            KeyOverridePickField::Trigger => self
                .keycode_picker
                .open_key_override_trigger_picker(current_value.vial_keycode()),
            KeyOverridePickField::Replacement => {
                self.keycode_picker.open_key_override_replacement_picker(
                    self.hid_device.as_ref().is_some_and(|device| {
                        device.is_rynk()
                            || self.device_about_info.as_ref().is_some_and(|info| {
                                info.firmware_update_target.as_ref().is_some_and(|target| {
                                    target.family == FirmwareReleaseFamily::Rmk
                                })
                            })
                    }),
                )
            }
        }
    }

    fn key_override_mod_mask_summary(language: crate::i18n::Language, mask: u8) -> String {
        match mask {
            0 => crate::i18n::tr_catalog(language, "key_override_editor.none").to_owned(),
            u8::MAX => crate::i18n::tr_catalog(language, "key_override_editor.all_mods").to_owned(),
            _ => (0..8)
                .filter(|&bit| mask & (1 << bit) != 0)
                .map(|bit| {
                    let side = if bit < 4 { 'L' } else { 'R' };
                    let name = crate::keycode::modifier_label_from_bits(1 << (bit % 4));
                    format!("{side}{name}")
                })
                .collect::<Vec<_>>()
                .join(" + "),
        }
    }

    fn draw_key_override_mod_control(
        ui: &mut egui::Ui,
        popup_id: egui::Id,
        mask: &mut u8,
        language: crate::i18n::Language,
    ) {
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let dark = ui.visuals().dark_mode;
        let summary = Self::key_override_mod_mask_summary(language, *mask);
        let font = FontId::proportional(metrics.settings_control_font_size());
        // Leave the shared dropdown's text insets and chevron unobstructed.
        let budget = metrics.settings_control_width() - metrics.value(38.0);
        let mut prefix = summary.as_str();
        let mut caption = summary.clone();
        while ui
            .painter()
            .layout_no_wrap(caption.clone(), font.clone(), ui.visuals().text_color())
            .size()
            .x
            > budget
        {
            let Some((head, _)) = prefix.rsplit_once(" + ") else {
                break;
            };
            prefix = head;
            caption = format!("{head} + …");
        }
        let resp = crate::ui_style::modern_dropdown_button_sized(
            ui,
            popup_id,
            &caption,
            ui.visuals().text_color(),
            metrics.settings_control_width(),
            metrics.settings_control_height(),
            metrics.settings_control_font_size(),
        );
        let resp = resp.on_hover_text(summary);
        ui.style_mut().visuals.window_stroke = crate::ui_style::modal_outline_stroke(dark);
        ui.style_mut().visuals.window_fill = app_surface_fill(dark);
        crate::ui_style::popup_below_widget(
            ui,
            popup_id,
            &resp,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                Self::draw_key_override_mod_mask_modern(ui, mask, language);
            },
        );
    }

    fn key_override_layers_summary(language: crate::i18n::Language, layers: u16) -> String {
        match layers.count_ones() {
            0 => crate::i18n::tr_catalog(language, "key_override_editor.no_layers").to_string(),
            16 => crate::i18n::tr_catalog(language, "key_override_editor.all_layers").to_string(),
            count if matches!(language, crate::i18n::Language::Russian) => {
                format!("{} слоёв", count)
            }
            count => format!("{} layers", count),
        }
    }

    fn draw_key_override_layers_modern(
        ui: &mut egui::Ui,
        layers: &mut u16,
        language: crate::i18n::Language,
    ) -> bool {
        let mut changed = false;
        let dark = ui.visuals().dark_mode;

        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let popup_width = metrics.value(244.0);
        let layer_button_size = metrics.size(52.0, 30.0);
        let button_gap = metrics.value(6.0);
        let layer_row_width = layer_button_size.x * 4.0 + button_gap * 3.0;
        let layer_row_inset = ((popup_width - layer_row_width) * 0.5).max(0.0);

        ui.set_min_width(popup_width);
        ui.spacing_mut().item_spacing = Vec2::new(button_gap, button_gap);
        for row in 0..4 {
            ui.horizontal(|ui| {
                ui.add_space(layer_row_inset);
                for col in 0..4 {
                    let idx = row * 4 + col;
                    let bit = 1u16 << idx;
                    let selected = (*layers & bit) != 0;
                    let label = idx.to_string();
                    let (rect, resp) = ui.allocate_exact_size(layer_button_size, Sense::click());
                    let active = resp.is_pointer_button_down_on();
                    let hovered = resp.hovered();
                    let fill = if selected {
                        if hovered || active {
                            if dark {
                                Color32::from_rgb(72, 64, 68)
                            } else {
                                Color32::from_rgb(242, 226, 230)
                            }
                        } else if dark {
                            Color32::from_rgb(62, 56, 59)
                        } else {
                            Color32::from_rgb(248, 236, 239)
                        }
                    } else if active {
                        if dark {
                            Color32::from_rgb(56, 56, 59)
                        } else {
                            Color32::from_rgb(232, 232, 235)
                        }
                    } else if hovered {
                        crate::ui_style::hover_fill(dark)
                    } else {
                        crate::ui_style::surface_fill(dark)
                    };
                    let stroke = if selected {
                        Stroke::new(metrics.value(1.35), app_accent())
                    } else {
                        crate::ui_style::modal_outline_stroke(dark)
                    };
                    ui.painter().rect(
                        rect,
                        metrics.value(9.0),
                        fill,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(metrics.value(12.5)),
                        if selected {
                            ui.visuals().text_color()
                        } else {
                            app_muted_text(dark).gamma_multiply(if dark { 0.62 } else { 1.10 })
                        },
                    );
                    if selected {
                        ui.painter().circle_filled(
                            egui::pos2(
                                rect.right() - metrics.value(8.0),
                                rect.top() + metrics.value(8.0),
                            ),
                            metrics.value(2.4),
                            app_accent(),
                        );
                    }
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        if selected {
                            *layers &= !bit;
                        } else {
                            *layers |= bit;
                        }
                        changed = true;
                    }
                }
            });
        }

        ui.add_space(metrics.value(4.0));
        let action_width = metrics.value(112.0) * 2.0 + button_gap;
        let action_inset = ((popup_width - action_width) * 0.5).max(0.0);
        ui.horizontal(|ui| {
            ui.add_space(action_inset);
            let all_resp = crate::ui_style::modern_button(
                ui,
                crate::i18n::tr_catalog(language, "key_override_editor.enable_all"),
                metrics.size(112.0, 30.0),
                true,
            );
            if all_resp.clicked() && *layers != u16::MAX {
                *layers = u16::MAX;
                changed = true;
            }
            let none_resp = crate::ui_style::modern_button(
                ui,
                crate::i18n::tr_catalog(language, "key_override_editor.disable_all"),
                metrics.size(112.0, 30.0),
                true,
            );
            if none_resp.clicked() && *layers != 0 {
                *layers = 0;
                changed = true;
            }
        });
        changed
    }

    fn draw_key_override_mod_mask_modern(
        ui: &mut egui::Ui,
        mask: &mut u8,
        language: crate::i18n::Language,
    ) -> bool {
        let mut changed = false;
        let sides = match language {
            crate::i18n::Language::Russian => ["Левый", "Правый"],
            _ => ["Left", "Right"],
        };

        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let popup_width = metrics.value(244.0);
        let row_height = metrics.value(34.0);
        let switch_width = metrics.value(46.0);
        let switch_size = metrics.size(46.0, 24.0);
        ui.set_min_width(popup_width);
        ui.spacing_mut().item_spacing.y = 0.0;
        for idx in 0..8 {
            let side = sides[idx / 4];
            let name = crate::keycode::modifier_label_from_bits(1 << (idx % 4));
            let label = format!("{side} {name}");
            let bit = 1u8 << idx;
            let mut checked = (*mask & bit) != 0;
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                popup_width,
                row_height,
                label.as_str(),
                true,
                None,
                switch_width,
                |ui| {
                    let resp =
                        crate::ui_style::settings_switch_sized(ui, &mut checked, switch_size);
                    if resp.changed() {
                        if checked {
                            *mask |= bit;
                        } else {
                            *mask &= !bit;
                        }
                        changed = true;
                    }
                },
            );
        }
        changed
    }

    fn draw_key_override_editor_content(
        &mut self, ui: &mut egui::Ui, guide: &GuidedSettingsView, guide_center_y: Option<f32>,
    ) {
        let dark = ui.visuals().dark_mode;
        if !matches!(
            self.firmware,
            FirmwareProtocol::Vial | FirmwareProtocol::Rynk
        ) {
            crate::ui_style::modal_empty_state(
                ui,
                "Key Overrides are not supported for this firmware",
                None,
            );
            return;
        }

        if self.key_override_entries.is_empty() {
            crate::ui_style::modal_empty_state(
                ui,
                "This device does not report any Key Override slots",
                None,
            );
            return;
        }

        self.selected_key_override = self
            .selected_key_override
            .min(self.key_override_entries.len().saturating_sub(1));
        self.key_override_visible_count = self.key_override_entries.len().max(1);

        let idx = self.selected_key_override;
        let current = self.key_override_entries[idx].clone();
        let mut edited = current.clone();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let scale = metrics.scale;
        let content_width = crate::ui_style::settings_page_list_width(ui);
        let row_height = metrics.settings_keycap_row_height();
        let pair_width = metrics.settings_keycap_size().x * 2.0
            + metrics.value(KEY_OVERRIDE_PAIR_ARROW_WIDTH + 2.0 * KEY_OVERRIDE_PAIR_GAP);
        let control_width = metrics.settings_control_width();
        let control_height = metrics.settings_control_height();
        let control_font_size = metrics.settings_control_font_size();
        let switch_width = metrics.value(46.0);
        let switch_size = metrics.size(46.0, 24.0);
        let language = self.app_settings.language;
        let tr = |key| crate::i18n::tr_catalog(language, key);
        let advanced_id = ui.scope_id().with((KEY_OVERRIDE_LIST, "advanced_open"));
        let advanced_open = ui
            .ctx()
            .data_mut(|data| data.get_temp::<bool>(advanced_id))
            .unwrap_or(false);
        let guided_step = guide_center_y.map(|_| &KEY_OVERRIDE_GUIDE_STEPS[guide.step]);
        let focused_control = guided_step.is_some_and(|step| step.rows.len() == 1);
        let reduced = self.app_settings.reduce_guided_motion || ui.style().animation_time <= 0.0;
        let selection_id = key_override_guide_id().with("selection");
        let slot_feedback = if guided_step.is_some_and(|step| step.rows == [KeyOverrideRow::Slot]) {
            settings_guided_selection_feedback(
                ui.ctx(),
                selection_id,
                (guide.step, 0),
                idx,
                reduced,
            )
        } else {
            ui.ctx().data_mut(|data| data.remove::<GuidedSelection<usize>>(selection_id));
            GuidedControlFeedback::default()
        };
        let clear_label = tr("key_override_editor.clear_rule");
        let undo_label = tr("key_override_editor.undo_rule_edit");
        let actions = FeatureEditorActionBar::new(ui, metrics);
        let action_font_size = actions.font_size();
        let base_action_size = actions.size(crate::ui_style::modal_action_button_size() * scale);
        let footer_labels = [clear_label, undo_label];
        let action_width = footer_labels.into_iter()
            .map(|label| {
                crate::ui_style::modern_content_button_size(
                    ui, label, base_action_size.y, action_font_size, base_action_size.x, f32::INFINITY,
                ).x
            })
            .fold(base_action_size.x, f32::max);
        let action_size = Vec2::new(action_width, base_action_size.y);

        let custom = self
            .layout
            .as_ref()
            .map(|l| l.custom_keycodes.as_slice())
            .unwrap_or(&[]);
        let selected_override_empty = self
            .key_override_entries
            .get(idx)
            .map(|entry| !Self::key_override_entry_exists(entry))
            .unwrap_or(true)
            && self
                .key_override_names
                .get(idx)
                .map(|name| name.trim().is_empty())
                .unwrap_or(true);
        let mut selected_override_text = match self.key_override_names.get(idx) {
            Some(name) if !name.trim().is_empty() => format!("KO{}: {}", idx, name.trim()),
            _ => format!("KO{}", idx),
        };
        if focused_control && selected_override_empty {
            selected_override_text.push_str(" · ");
            selected_override_text.push_str(tr("guided_settings.empty_slot"));
        }
        let selected_override_text_color = if selected_override_empty && !focused_control {
            app_inactive_entry_text(dark)
        } else {
            ui.visuals().text_color()
        };
        let trigger_label = if edited.trigger.is_no() {
            String::new()
        } else {
            key_binding_label_with_macro_names(
                edited.trigger,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.tap_dance_names,
                self.app_settings.key_legend_layout,
            )
        };
        let replacement_label = if edited.replacement.is_no() {
            String::new()
        } else {
            key_binding_label_with_macro_names(
                edited.replacement,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.tap_dance_names,
                self.app_settings.key_legend_layout,
            )
        };
        let trigger_tip = if edited.trigger.is_no() {
            crate::i18n::tr_catalog(
                self.app_settings.language,
                "key_override_editor.pick_trigger",
            )
            .to_owned()
        } else {
            let tip = key_binding_tooltip_with_macro_names(
                edited.trigger,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.macro_descriptions,
                &self.keycode_picker.tap_dance_names,
            );
            crate::i18n::tr_text(self.app_settings.language, &tip)
        };
        let replacement_tip = if edited.replacement.is_no() {
            crate::i18n::tr_catalog(
                self.app_settings.language,
                "key_override_editor.pick_replacement",
            )
            .to_owned()
        } else {
            let tip = key_binding_tooltip_with_macro_names(
                edited.replacement,
                custom,
                &self.layer_names,
                &self.keycode_picker.macro_names,
                &self.keycode_picker.macro_descriptions,
                &self.keycode_picker.tap_dance_names,
            );
            crate::i18n::tr_text(self.app_settings.language, &tip)
        };

        crate::ui_style::modal_content(
            ui,
            crate::ui_style::ModalLayout::new(content_width).with_top_padding(4.0 * scale),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(center_y) = guide_center_y.filter(|_| focused_control) {
                    align_guided_control_row(ui, center_y, row_height);
                }
                let full_rows;
                let (rows, list_id) = if let Some(step) = guided_step {
                    (step.rows, Some((KEY_OVERRIDE_LIST, guide.step)))
                } else {
                    full_rows = key_override_rows(advanced_open);
                    (full_rows.as_slice(), None)
                };
                let footer_reserve = if guided_step.is_some() {
                    0.0
                } else {
                    actions.reserve(action_size)
                };
                // The old salt preserves the full list's own scroll position.
                let list = if let Some(id) = list_id {
                    allocate_adaptive_settings_list_viewport_with_row_height(
                        ui, id, metrics, rows.len(), footer_reserve, row_height,
                    )
                } else {
                    allocate_adaptive_settings_list_viewport_with_row_height(
                        ui, KEY_OVERRIDE_LIST, metrics, rows.len(), footer_reserve, row_height,
                    )
                };
                let row_content_width = list.row_content_width;
                let mut toggle_advanced = false;
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(list.viewport);
                    ui.set_min_size(list.content_rect.size());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for &row in &rows[list.first_visible_row..list.last_visible_row] {
                        match row {
                            KeyOverrideRow::MetadataHeading | KeyOverrideRow::RuleHeading | KeyOverrideRow::ConditionsHeading | KeyOverrideRow::BehaviorHeading => {
                                let heading = match row {
                                    KeyOverrideRow::MetadataHeading => "rule_editor_metadata.group",
                                    KeyOverrideRow::RuleHeading => "key_override_editor.rule_group",
                                    KeyOverrideRow::ConditionsHeading => "key_override_editor.conditions_group",
                                    _ => "key_override_editor.behavior_group",
                                };
                                crate::ui_style::settings_list_group_heading(ui, row_content_width, row_height, tr(heading));
                            }
                            KeyOverrideRow::OriginalKey | KeyOverrideRow::ReplacementKey => {
                                let (field, legend, label, tip) = if row == KeyOverrideRow::OriginalKey {
                                    (KeyOverridePickField::Trigger, &trigger_label, tr("key_override_editor.trigger"), &trigger_tip)
                                } else {
                                    (KeyOverridePickField::Replacement, &replacement_label, tr("key_override_editor.replacement"), &replacement_tip)
                                };
                                settings_guided_value_row(
                                    ui, list.viewport.width(), row_height, metrics.settings_keycap_size(),
                                    |ui| {
                                        let response = key_override_keycap(ui, legend, label)
                                            .on_hover_text(tip);
                                        if response.clicked() {
                                            self.open_key_override_picker(field);
                                        }
                                    },
                                );
                            }
                            KeyOverrideRow::KeyPair => {
                                crate::ui_style::settings_list_row_with_tooltip(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    tr("key_override_editor.key_pair"),
                                    true,
                                    Some(tr("key_override_editor.key_pair_tip")),
                                    pair_width,
                                    |ui| {
                                        let [trigger, replacement] = key_override_key_pair(
                                            ui,
                                            [&trigger_label, &replacement_label],
                                            [tr("key_override_editor.trigger"), tr("key_override_editor.replacement")],
                                        );
                                        if trigger.on_hover_text(&trigger_tip).clicked() {
                                            self.open_key_override_picker(KeyOverridePickField::Trigger);
                                        } else if replacement.on_hover_text(&replacement_tip).clicked() {
                                            self.open_key_override_picker(KeyOverridePickField::Replacement);
                                        }
                                    },
                                );
                            }
                            KeyOverrideRow::Advanced => {
                                crate::ui_style::settings_list_row_with_tooltip(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    tr("key_override_editor.advanced_group"),
                                    true,
                                    Some(tr("key_override_editor.advanced_tip")),
                                    control_width,
                                    |ui| {
                                        let caption = if advanced_open {
                                            tr("key_override_editor.hide_advanced")
                                        } else {
                                            tr("key_override_editor.show_advanced")
                                        };
                                        let size = crate::ui_style::modern_content_button_size(
                                            ui, caption, control_height, control_font_size, metrics.value(64.0), control_width,
                                        );
                                        toggle_advanced = crate::ui_style::settings_value_control(ui, size.x, |ui| {
                                            let response = crate::ui_style::modern_quiet_button_with_font(ui, caption, size, control_font_size, true);
                                            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), caption));
                                            response.clicked()
                                        });
                                    },
                                );
                            }
                            KeyOverrideRow::Slot => {
                                let (control_width, control_font_size) = if focused_control {
                                    (
                                        metrics.value(216.0).min(row_content_width),
                                        metrics.value(14.0),
                                    )
                                } else {
                                    (control_width, control_font_size)
                                };
                                key_override_editor_value_row(
                                    focused_control.then_some(list.viewport.width()),
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.slot",
                                    ),
                                    true,
                                    Some(crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.select_key_override_slot",
                                    )),
                                    control_width,
                                    |ui| {
                                        let dropdown_id =
                                            ui.make_persistent_id("key_override_entry_dropdown");
                                        let dropdown_resp =
                                            crate::ui_style::modern_dropdown_button_sized(
                                                ui,
                                                dropdown_id,
                                                selected_override_text.as_str(),
                                                selected_override_text_color,
                                                control_width,
                                                control_height,
                                                control_font_size,
                                            );

                                        if focused_control {
                                            settings_guided_feedback_outline(
                                                ui,
                                                dropdown_resp.rect,
                                                slot_feedback,
                                            );
                                            dropdown_resp.widget_info(|| {
                                                egui::WidgetInfo::labeled(
                                                    egui::Role::Button,
                                                    ui.is_enabled(),
                                                    &selected_override_text,
                                                )
                                            });
                                        }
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
                                                                .id_salt("key_override_entry_dropdown_scroll")
                                                                 .max_height(142.0 * scale)
                                                                .auto_shrink([false, true])
                                                                .show(ui, |ui| {
                                                                    for entry_idx in 0..self.key_override_entries.len() {
                                                                        let empty = self.key_override_entries.get(entry_idx)
                                                                            .map(|entry| !Self::key_override_entry_exists(entry))
                                                                            .unwrap_or(true)
                                                                            && self.key_override_names.get(entry_idx)
                                                                                .map(|name| name.trim().is_empty())
                                                                                .unwrap_or(true);
                                                                        let option_text = match self.key_override_names.get(entry_idx) {
                                                                            Some(name) if !name.trim().is_empty() => format!("KO{}: {}", entry_idx, name.trim()),
                                                                            _ => format!("KO{}", entry_idx),
                                                                        };
                                                                        let selected = entry_idx == self.selected_key_override;
                                                                        let (option_rect, option_resp) = ui.allocate_exact_size(
                                                                            Vec2::new(control_width, 28.0 * scale),
                                                                            Sense::click(),
                                                                        );
                                                                        if option_resp.hovered() {
                                                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                                        }
                                                                        let option_fill = if selected {
                                                                            if dark { Color32::from_rgb(58, 58, 61) } else { Color32::from_rgb(236, 236, 238) }
                                                                        } else if option_resp.hovered() {
                                                                            crate::ui_style::hover_fill(dark)
                                                                        } else {
                                                                            Color32::TRANSPARENT
                                                                        };
                                                                        ui.painter().rect_filled(option_rect, 7.0, option_fill);
                                                                        ui.painter().text(
                                                                            egui::pos2(option_rect.left() + 10.0, option_rect.center().y),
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
                                                                            self.selected_key_override = entry_idx;
                                                                            egui::Popup::close_all(ui.ctx());
                                                                        }
                                                                    }
                                                                });
                                            },
                                        );
                                    },
                                );
                            }
                            KeyOverrideRow::Name | KeyOverrideRow::Description => {
                                let feature = RuleMetadataFeature::KeyOverride;
                                let description = row == KeyOverrideRow::Description;
                                let row_layout = GuidedEditorControlRow {
                                    focused: focused_control,
                                    width: if focused_control { list.viewport.width() } else { row_content_width },
                                    height: row_height,
                                };
                                if let Some(value) = rule_metadata_field(
                                    ui, row_layout, language, feature, idx, description,
                                    Vec2::new(control_width, control_height),
                                    self.rule_metadata_value(feature, idx, description),
                                ) {
                                    self.set_rule_metadata(feature, idx, description, value);
                                }
                            }
                            KeyOverrideRow::SuppressedMods => {
                                key_override_editor_value_row(
                                    focused_control.then_some(list.viewport.width()),
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.suppressed_mods",
                                    ),
                                    true,
                                    Some(crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.modifiers_hidden_while_the_replacement_is_active",
                                    )),
                                    control_width,
                                    |ui| {
                                        let popup_id = ui.make_persistent_id(("ko_suppressed_mods_popup", idx));
                                        Self::draw_key_override_mod_control(ui, popup_id, &mut edited.suppressed_mods, language);
                                    },
                                );
                            }
                            KeyOverrideRow::RequiredMods => {
                                key_override_editor_value_row(
                                    focused_control.then_some(list.viewport.width()),
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.trigger_mods",
                                    ),
                                    true,
                                    Some(crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.modifiers_required_for_this_override",
                                    )),
                                    control_width,
                                    |ui| {
                                        let popup_id = ui.make_persistent_id(("ko_trigger_mods_popup", idx));
                                        Self::draw_key_override_mod_control(ui, popup_id, &mut edited.trigger_mods, language);
                                    },
                                );
                            }
                            KeyOverrideRow::BlockedMods => {
                                key_override_editor_value_row(
                                    focused_control.then_some(list.viewport.width()),
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.negative_mods",
                                    ),
                                    true,
                                    Some(crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.modifiers_that_block_this_override",
                                    )),
                                    control_width,
                                    |ui| {
                                        let popup_id = ui.make_persistent_id(("ko_negative_mods_popup", idx));
                                        Self::draw_key_override_mod_control(ui, popup_id, &mut edited.negative_mod_mask, language);
                                    },
                                );
                            }
                            KeyOverrideRow::Layers => {
                                key_override_editor_value_row(
                                    focused_control.then_some(list.viewport.width()),
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.enable_on_layers",
                                    ),
                                    true,
                                    Some(crate::i18n::tr_catalog(
                                        self.app_settings.language,
                                        "key_override_editor.layers_where_this_override_can_activate",
                                    )),
                                    control_width,
                                    |ui| {
                                        let popup_id =
                                            ui.make_persistent_id(("ko_layers_popup", idx));
                                        let summary = Self::key_override_layers_summary(
                                            self.app_settings.language,
                                            edited.layers,
                                        );
                                        let resp = crate::ui_style::modern_button_with_font(
                                            ui,
                                            summary.as_str(),
                                            Vec2::new(control_width, control_height),
                                            control_font_size,
                                            true,
                                        );
                                        if resp.clicked() {
                                            egui::Popup::toggle_id(ui.ctx(), popup_id);
                                        }
                                        ui.style_mut().visuals.window_stroke =
                                            crate::ui_style::modal_outline_stroke(dark);
                                        ui.style_mut().visuals.window_fill = app_surface_fill(dark);
                                        crate::ui_style::popup_below_widget(
                                            ui,
                                            popup_id,
                                            &resp,
                                            egui::PopupCloseBehavior::CloseOnClickOutside,
                                            |ui| {
                                                Self::draw_key_override_layers_modern(
                                                    ui,
                                                    &mut edited.layers,
                                                    self.app_settings.language,
                                                );
                                            },
                                        );
                                    },
                                );
                            }
                            KeyOverrideRow::TriggerPress => crate::ui_style::settings_list_row_with_tooltip(
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.trigger_press",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.activate_when_the_trigger_key_is_pressed",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "trigger_press"),
                                        &mut edited.options.activation_trigger_down,
                                        switch_size,
                                    );
                                },
                            ),
                            KeyOverrideRow::RequiredModPress => crate::ui_style::settings_list_row_with_tooltip(
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.required_mod_press",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.activate_when_a_required_modifier_is_pressed",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "required_mod_press"),
                                        &mut edited.options.activation_required_mod_down,
                                        switch_size,
                                    );
                                },
                            ),
                            KeyOverrideRow::BlockedModRelease => crate::ui_style::settings_list_row_with_tooltip(
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.blocked_mod_release",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.activate_when_a_blocking_modifier_is_released",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "blocked_mod_release"),
                                        &mut edited.options.activation_negative_mod_up,
                                        switch_size,
                                    );
                                },
                            ),
                            KeyOverrideRow::MatchAnyMod => key_override_editor_value_row(
                                focused_control.then_some(list.viewport.width()),
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.any_one_mod",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.any_one_trigger_modifier_is_enough",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "any_one_mod"),
                                        &mut edited.options.one_mod,
                                        switch_size,
                                    );
                                },
                            ),
                            KeyOverrideRow::NoResend => crate::ui_style::settings_list_row_with_tooltip(
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.no_re_send",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.do_not_resend_the_trigger_after_override_ends",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "no_re_send"),
                                        &mut edited.options.no_reregister_trigger,
                                        switch_size,
                                    );
                                },
                            ),
                            KeyOverrideRow::StayActive => crate::ui_style::settings_list_row_with_tooltip(
                                ui,
                                row_content_width,
                                row_height,
                                crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.stay_active",
                                ),
                                true,
                                Some(crate::i18n::tr_catalog(
                                    self.app_settings.language,
                                    "key_override_editor.stay_active_when_another_key_is_pressed",
                                )),
                                switch_width,
                                |ui| {
                                    crate::ui_style::settings_switch_sized_stable(
                                        ui,
                                        ("key_override_settings", "stay_active"),
                                        &mut edited.options.no_unregister_on_other_key_down,
                                        switch_size,
                                    );
                                },
                            ),
                        }
                    }
                });
                if toggle_advanced {
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(advanced_id, !advanced_open));
                    if !advanced_open {
                        request_settings_list_row_visible(
                            ui, KEY_OVERRIDE_LIST, KEY_OVERRIDE_PRIMARY_ROWS.len(),
                        );
                    }
                    ui.ctx().request_repaint();
                }

                draw_key_override_rule_preview(ui, language, rows, &trigger_label, &replacement_label);

                if list.has_scrollbar {
                    crate::ui_style::paint_floating_scrollbar_handle(
                        ui,
                        list.track_rect,
                        list.handle_height,
                        list.scroll_ratio,
                        list.track_hovered,
                    );
                }

                if guided_step.is_none() {
                    let action_rect = actions.rect(list.viewport, action_size, 2, metrics.value(8.0), 0.0);
                    crate::ui_style::allocate_ui_at_rect(ui, action_rect, |ui| {
                        ui.set_min_size(action_rect.size());
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0 * scale;
                            let clear_enabled = self.key_override_clear_enabled(idx);
                            let clear_resp = crate::ui_style::modern_button_with_font(
                                ui,
                                clear_label,
                                action_size,
                                action_font_size,
                                clear_enabled,
                            ).on_hover_text(tr("key_override_editor.clear_rule_tip"));
                            if clear_resp.clicked() && clear_enabled {
                                self.clear_key_override_slot(idx);
                            }

                            let undo_enabled = !self.key_override_undo_stack.is_empty();
                            let undo_resp = crate::ui_style::modern_button_with_font(
                                ui,
                                undo_label,
                                action_size,
                                action_font_size,
                                undo_enabled,
                            ).on_hover_text(tr("key_override_editor.undo_rule_tip"));
                            if undo_resp.clicked() && undo_enabled {
                                self.undo_key_override_edit();
                            }
                        });
                    });
                    let reserve_bottom = (action_rect.bottom() - list.viewport.bottom()).max(action_size.y);
                    ui.allocate_space(Vec2::new(1.0, reserve_bottom));
                }
            },
        );

        // Disclosure, step navigation and opening a picker are read-only.
        if edited != current {
            Self::normalize_key_override_entry(&mut edited);
            self.push_key_override_undo();
            self.key_override_entries[idx] = edited;
            self.write_key_override(idx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn override_metadata_clear_and_undo_do_not_write_hid() {
        let _storage = ScopedTempConfig::new();
        let mut app = EntropyApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.current_device_name = "Override metadata".into();
        app.key_override_entries = vec![KeyOverrideEntry::default(); 2];
        let feature = RuleMetadataFeature::KeyOverride;
        app.set_rule_metadata(feature, 0, false, "A rule".into());
        app.set_rule_metadata(feature, 0, true, "Override note".into());
        app.clear_key_override_slot(0);
        assert_eq!(load_key_override_names(&app.current_device_name), [""]);
        assert_eq!(load_rule_descriptions(feature, &app.current_device_name), [""]);
        app.set_rule_metadata(feature, 1, true, "Other rule".into());
        app.undo_key_override_edit();
        assert_eq!(load_key_override_names(&app.current_device_name), ["A rule"]);
        assert_eq!(load_rule_descriptions(feature, &app.current_device_name), ["Override note", "Other rule"]);
        assert!(recorder.requests().is_empty());
        assert!(app.key_override_pending_slots.is_empty());
    }

    #[test]
    fn override_guide_covers_the_same_controls_in_beginner_order() {
        use KeyOverrideRow::*;
        let sequence: Vec<_> = KEY_OVERRIDE_GUIDE_STEPS
            .iter()
            .flat_map(|step| step.rows)
            .copied()
            .collect();
        assert_eq!(
            &sequence[..8],
            [
                Slot,
                OriginalKey,
                ReplacementKey,
                Layers,
                RequiredMods,
                MatchAnyMod,
                BlockedMods,
                SuppressedMods
            ]
        );
        assert_eq!(&sequence[8..sequence.len() - 2], KEY_OVERRIDE_ADVANCED_ROWS);
        assert_eq!(&sequence[sequence.len() - 2..], &[Name, Description]);
        assert_eq!(KEY_OVERRIDE_GUIDE_STEPS[2].description, "guided_settings.replacement_description");
        assert_eq!(KEY_OVERRIDE_GUIDE_STEPS.last().unwrap().description, "rule_editor_metadata.guide_description");
    }

    #[test]
    fn override_guide_navigation_preserves_step_on_view_change() {
        use GuidedSettingsAction::*;
        let count = KEY_OVERRIDE_GUIDE_STEPS.len();
        let mut view = GuidedSettingsView::default();
        view.apply(Back, count, true, 0.0);
        assert_eq!(view.step, 0);
        view.apply(Next, count, true, 0.0);
        view.apply(Next, count, false, 0.0);
        assert_eq!(view.step, 1);
        view.apply(ShowAll, count, false, 0.0);
        assert!(view.show_all);
        assert_eq!(view.step, 1);
        view.show_all = false;
        for _ in 1..count {
            view.apply(Next, count, true, 0.0);
        }
        assert!(view.show_all);
        assert_eq!(view.step, count - 1);
    }

    #[test]
    fn override_editor_keeps_conditions_visible_when_advanced_is_collapsed() {
        use KeyOverrideRow::*;
        let main = key_override_rows(false);
        assert_eq!(
            main,
            [
                MetadataHeading,
                Slot,
                Name,
                Description,
                RuleHeading,
                KeyPair,
                ConditionsHeading,
                Layers,
                RequiredMods,
                MatchAnyMod,
                BlockedMods,
                BehaviorHeading,
                SuppressedMods,
                Advanced
            ]
        );
        let expanded = key_override_rows(true);
        assert_eq!(&expanded[..main.len()], main.as_slice());
        assert_eq!(
            &expanded[main.len()..],
            [
                TriggerPress,
                RequiredModPress,
                BlockedModRelease,
                StayActive,
                NoResend
            ]
        );
    }

    #[test]
    fn override_pair_uses_two_independent_standard_keycaps() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "Roboto".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/Roboto-Regular.ttf"
            ))),
        );
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "Roboto".into());
        ctx.set_fonts(fonts);
        let frame = |events| {
            let mut observed = None;
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(460.0, 360.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        let [trigger, replacement] =
                            key_override_key_pair(ui, ["Hold\nA", ""], ["Original", "Replacement"]);
                        observed = Some((
                            [trigger.rect, replacement.rect],
                            [trigger.clicked(), replacement.clicked()],
                        ));
                    });
                },
            );
            output.drop_without_applying_deltas();
            observed.unwrap()
        };
        let (rects, clicks) = frame(vec![]);
        assert_eq!(clicks, [false, false]);
        assert_eq!(rects[0].size(), egui::vec2(54.0, 54.0));
        assert_eq!(rects[0].size(), rects[1].size());
        assert_eq!(rects[0].center().y, rects[1].center().y);
        assert!((rects[1].left() - rects[0].right() - 32.0).abs() < 0.1);
        for (i, rect) in rects.into_iter().enumerate() {
            let pos = rect.center();
            let mouse = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), mouse(true)]);
            let (_, clicks) = frame(vec![mouse(false)]);
            assert_eq!(clicks, [i == 0, i == 1]);
        }
    }

    #[test]
    fn rynk_fork_replacement_picker_saves_a_momentary_layer() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        use crate::rynk::session::testing::{board, link, Stored};
        use crate::rynk::session::RynkSession;
        use rmk_types_rynk::action::{Action, KeyAction};

        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation_context);
        let mut stored = Stored::new(1, 3, 3);
        stored.capabilities.max_forks = 1;
        stored.forks = vec![rmk_types_rynk::fork::Fork::default()];
        let (board, stored) = board(stored);
        let original_fork = stored.lock().unwrap().forks[0].clone();
        let session = RynkSession::new(link("fork-layer-shared-picker", &board));
        app.hid_device = Some(session.into());
        app.key_override_entries = vec![KeyOverrideEntry {
            trigger: 0x5221.into(),
            layers: u16::MAX,
            trigger_mods: 0x11,
            suppressed_mods: 0x11,
            options: KeyOverrideOptionsState::from_bits(0xAF),
            ..Default::default()
        }];
        app.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Rynk;
        app.keycode_picker.rynk_board = true;
        app.keycode_picker.supports_rmk_native_key_actions = true;
        app.keycode_picker.language = crate::i18n::Language::English;
        app.keycode_picker.layer_count = 3;
        app.layer_names = vec!["Base".into(), "Function".into(), "Navigation".into()];
        app.open_key_override_picker(KeyOverridePickField::Replacement);
        app.keycode_picker.selected_tab = crate::keycode_picker::KeycodeTab::Modifiers;
        assert!(app.keycode_picker.regular_grammar().is_none());

        let mut harness = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(1400.0, 1000.0))
            .with_context_setup(crate::keycode_picker::setup_picker_test_fonts)
            .build_ui_state(
                |ui, app: &mut EntropyApp| {
                    let ctx = ui.ctx();
                    app.keycode_picker.show(
                        ctx,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                    );
                    app.apply_picker_results(ctx);
                },
                app,
            );
        harness.run();
        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0));
        assert!(harness.state().key_override_undo_stack.is_empty());
        assert_eq!(stored.lock().unwrap().forks[0], original_fork);
        harness.get_by_label("Layer MO").click();
        harness.run();
        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0));
        assert!(harness.state().key_override_undo_stack.is_empty());
        assert_eq!(stored.lock().unwrap().forks[0], original_fork);
        harness.get_by_label("2: Navigation").click();
        harness.run();

        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0x5222));
        assert_eq!(harness.state().key_override_undo_stack.len(), 1);
        assert!(!harness.state().keycode_picker.is_open());
        let forks = harness
            .state()
            .hid_device
            .as_ref()
            .unwrap()
            .as_rynk()
            .unwrap()
            .read_forks()
            .unwrap();
        assert_eq!(forks[0].trigger, KeyAction::Single(Action::LayerOn(1)));
        assert_eq!(
            forks[0].positive_output,
            KeyAction::Single(Action::LayerOn(2))
        );
        assert!(forks[0].options.no_unregister_on_other_key_down());
        assert_eq!(forks[0].suppressed_modifiers.into_bits(), 0x11);
        assert_eq!(stored.lock().unwrap().forks[0], forks[0]);
    }

    #[test]
    fn k04_vial_020_replacement_picker_writes_a_momentary_layer() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation_context);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        let target = crate::app::firmware_release_target(
            0xE126,
            0x0074,
            Some("0.2.0"),
            &serde_json::json!({}),
            false,
            false,
        )
        .expect("K04 0.2.0 must be identified as RMK");
        assert_eq!(target.family, FirmwareReleaseFamily::Rmk);
        app.device_about_info = Some(DeviceAboutInfo {
            firmware_update_target: Some(target),
            ..Default::default()
        });
        app.key_override_entries = vec![KeyOverrideEntry {
            trigger: 0x5221.into(),
            layers: u16::MAX,
            trigger_mods: 0x11,
            suppressed_mods: 0x11,
            options: KeyOverrideOptionsState::from_bits(0xAF),
            ..Default::default()
        }];
        app.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
        app.keycode_picker.language = crate::i18n::Language::English;
        app.keycode_picker.layer_count = 3;
        app.layer_names = vec!["Base".into(), "Function".into(), "Navigation".into()];
        app.open_key_override_picker(KeyOverridePickField::Replacement);
        app.keycode_picker.selected_tab = crate::keycode_picker::KeycodeTab::Modifiers;
        assert_eq!(app.keycode_picker.regular_grammar(), Some((true, true)));
        let mut harness = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(1400.0, 1000.0))
            .with_context_setup(crate::keycode_picker::setup_picker_test_fonts)
            .build_ui_state(
                |ui, app: &mut EntropyApp| {
                    let ctx = ui.ctx();
                    app.keycode_picker.show(
                        ctx,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                    );
                    app.apply_picker_results(ctx);
                },
                app,
            );
        harness.run();
        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0));
        assert!(harness.state().key_override_undo_stack.is_empty());
        assert!(recorder.requests().is_empty());
        harness.get_by_label("Layer MO").click();
        harness.run();
        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0));
        assert!(harness.state().key_override_undo_stack.is_empty());
        assert!(recorder.requests().is_empty());
        harness.get_by_label("2: Navigation").click();
        harness.run();
        assert_eq!(harness.state().key_override_entries[0].replacement, crate::keyboard::KeyBinding::Vial(0x5222));
        assert_eq!(harness.state().key_override_undo_stack.len(), 1);
        assert!(!harness.state().keycode_picker.is_open());
        let request = recorder
            .requests()
            .into_iter()
            .find(|request| request[..4] == [0xFE, 0x0D, 0x06, 0])
            .expect("layer override must reach the Vial transport");
        assert_eq!(
            &request[4..14],
            &[0x21, 0x52, 0x22, 0x52, 0xFF, 0xFF, 0x11, 0, 0x11, 0xAF]
        );
    }

    #[test]
    fn vial_replacement_picker_does_not_offer_momentary_layers() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation_context);
        let (hid, _) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.keycode_picker.layer_count = 3;
        app.open_key_override_picker(KeyOverridePickField::Replacement);
        let mut harness = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .with_context_setup(crate::keycode_picker::setup_picker_test_fonts)
            .build_ui_state(
                |ui, app: &mut EntropyApp| {
                    let ctx = ui.ctx();
                    app.keycode_picker.show(
                        ctx,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                        crate::keycode_picker::DeferredPickerDataState::Ready,
                    );
                },
                app,
            );
        harness.run();
        assert!(harness.query_by_label("MO(2)").is_none());
        assert!(harness.state().keycode_picker.regular_grammar().is_some());
    }

    #[test]
    fn override_batch_rejects_late_native_payload_before_first_vial_set() {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.key_override_entries = vec![KeyOverrideEntry {
            trigger: 4.into(), replacement: 5.into(), layers: u16::MAX,
            options: KeyOverrideOptionsState::from_bits(0x87), ..Default::default()
        }; 2];
        app.key_override_entries[1].replacement = crate::keyboard::KeyBinding::Rynk(
            rmk_types_rynk::action::KeyAction::Single(rmk_types_rynk::action::Action::User(180)));
        let before = app.key_override_entries.clone();
        assert!(app.write_all_key_overrides_with_recovery(false)); // consumed refusal, not busy/retry
        assert!(recorder.requests().is_empty());
        assert_eq!(app.key_override_entries, before);
        // Explicit recovery bypasses authorship, never the lossless codec.
        assert!(app.write_all_key_overrides_with_recovery(true));
        assert!(recorder.requests().is_empty());
    }

    #[test]
    fn native_override_batch_preflights_late_codec_error_before_set() {
        use crate::rynk::session::{RynkSession, testing::{board, link, Stored}};
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation);
        let mut state = Stored::new(1, 1, 1);
        state.capabilities.max_forks = 2;
        state.forks = vec![rmk_types_rynk::fork::Fork::empty(); 2];
        let (board, state) = board(state);
        app.hid_device = Some(RynkSession::new(link("override-late-codec-preflight", &board)).into());
        app.key_override_entries = vec![KeyOverrideEntry {
            trigger: 4.into(), replacement: 5.into(), layers: u16::MAX,
            options: KeyOverrideOptionsState::from_bits(0x87), ..Default::default()
        }; 2];
        app.key_override_entries[1].replacement = 0xffff.into();
        assert!(app.write_all_key_overrides_with_recovery(false));
        assert!(state.lock().unwrap().writes().is_empty());
        assert!(app.write_all_key_overrides_with_recovery(true));
        assert!(state.lock().unwrap().writes().is_empty());
    }

    #[test]
    fn native_override_picker_result_and_undo_keep_both_compound_fields() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        use crate::rynk::session::{RynkSession, testing::{board, link, Stored}};
        use rmk_types_rynk::action::{Action, KeyAction};
        use rmk_types_rynk::fork::Fork;
        use rmk_types_rynk::keycode::{HidKeyCode, KeyCode};
        let a = Action::Key(KeyCode::Hid(HidKeyCode::A));
        let b = Action::Key(KeyCode::Hid(HidKeyCode::B));
        let mut source = Fork::new(KeyAction::TapHold(a, b, 7), KeyAction::TapHold(b, a, 9),
            KeyAction::TapHold(b, a, 11), Default::default(), Default::default(), Default::default(), true);
        source.match_any.leds = source.match_any.leds.with_caps_lock(true);
        source.layers = 0x10001;
        let mut state = Stored::new(1, 2, 2);
        state.capabilities.max_forks = 1;
        state.forks = vec![source];
        let (board, state) = board(state);
        let device = RynkSession::new(link("override-compound-picker-and-undo", &board));
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation);
        app.hid_device = Some(device.into());
        app.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&source).0];
        // Match a real accepted connection: result conversion qualifies the
        // board through its loaded layout, not merely a manually set picker bit.
        let mut layout = KeyboardLayout::from_vial_json(&serde_json::json!({
            "name": "Native Override", "matrix": {"rows": 1, "cols": 2},
            "layouts": {"keymap": [["0,0", "0,1"]]}
        })).unwrap();
        layout.firmware = FirmwareProtocol::Rynk;
        app.layout = Some(layout);
        app.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Rynk;
        app.keycode_picker.rynk_board = true;
        app.keycode_picker.supports_rmk_native_key_actions = true;
        app.keycode_picker.layer_count = 2;
        app.open_key_override_picker(KeyOverridePickField::Replacement);
        let chosen = crate::keyboard::KeyBinding::Rynk(KeyAction::TapHold(a, b, 13));
        app.keycode_picker.result = Some(chosen);
        app.apply_picker_results(&ctx);
        assert_eq!(app.key_override_entries[0].replacement, chosen, "{0}", app.status_msg);
        assert_eq!(app.key_override_entries[0].trigger, crate::keyboard::KeyBinding::Rynk(source.trigger));
        assert_eq!(app.key_override_undo_stack.len(), 1);
        let expected = Fork { positive_output: KeyAction::TapHold(a, b, 13), ..source };
        assert!(crate::rynk::dynamic::identical_fork(&state.lock().unwrap().forks[0], &expected));
        let (entries, _, _, _) = app.key_override_undo_stack.pop().unwrap();
        app.key_override_entries = entries;
        assert!(app.write_all_key_overrides_with_recovery(true));
        assert!(crate::rynk::dynamic::identical_fork(&state.lock().unwrap().forks[0], &source));
    }

    #[test]
    fn native_override_queued_undo_retains_recovery_intent_until_retry() {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation);
        use crate::rynk::session::{RynkSession, testing::{board, link, Stored}};
        use rmk_types_rynk::action::{Action, KeyAction};
        use rmk_types_rynk::fork::Fork;
        let source = Fork::new(KeyAction::Single(Action::User(180)), KeyAction::Single(Action::User(180)),
            KeyAction::Single(Action::User(181)), Default::default(), Default::default(), Default::default(), false);
        app.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&source).0];
        // Missing transport queues the exact recovery draft. Its actions need
        // not be newly authorable under the current common capability view.
        assert!(!app.write_all_key_overrides_with_recovery(true));
        assert_eq!(app.key_override_pending_slots.get(&0), Some(&true));
        assert!(app.key_override_dirty);
        let mut state = Stored::new(1, 1, 1);
        state.capabilities.max_forks = 1;
        state.forks = vec![Fork::empty()];
        let (board, state) = board(state);
        app.hid_device = Some(RynkSession::new(link("override-queued-recovery", &board)).into());
        app.flush_pending_key_override_writes();
        assert!(!app.key_override_dirty);
        assert!(app.key_override_pending_slots.is_empty());
        assert!(crate::rynk::dynamic::identical_fork(&state.lock().unwrap().forks[0], &source));
    }

    #[test]
    fn new_key_override_uses_vial_and_rmk_fork_defaults() {
        let mut entry = KeyOverrideEntry::default();

        EntropyApp::initialize_key_override_entry(&mut entry);
        entry.trigger = 0x002a.into();
        EntropyApp::normalize_key_override_entry(&mut entry);

        assert_eq!(entry.layers, u16::MAX);
        assert!(entry.options.activation_trigger_down);
        assert!(entry.options.activation_required_mod_down);
        assert!(entry.options.activation_negative_mod_up);
        assert!(!entry.options.one_mod);
        assert!(entry.options.enabled);
        assert_eq!(entry.options.bits(), 0x87);
    }

    #[test]
    fn editor_defaults_do_not_enable_a_slot_without_a_trigger() {
        let mut entry = KeyOverrideEntry::default();

        EntropyApp::initialize_key_override_entry(&mut entry);
        EntropyApp::normalize_key_override_entry(&mut entry);

        assert!(!entry.options.enabled);
    }

    #[test]
    fn modifier_trigger_is_disabled_instead_of_poisoning_key_input() {
        let mut entry = KeyOverrideEntry {
            trigger: 0x00E3.into(),
            replacement: 0x000A.into(),
            ..Default::default()
        };

        EntropyApp::initialize_key_override_entry(&mut entry);
        EntropyApp::normalize_key_override_entry(&mut entry);

        assert!(!entry.options.enabled);
    }

    #[test]
    fn composite_trigger_reopens_in_the_full_modifiers_picker() {
        use crate::keycode_picker::KeycodeTab;

        // LT(1, A) can select its preferred tab only when layer 1 is reported.
        for (layer_count, expected_tab) in [(1, KeycodeTab::Basic), (2, KeycodeTab::Modifiers)] {
            let mut app = EntropyApp::new_inert_for_test();
            app.keycode_picker.layer_count = layer_count;
            let trigger = crate::keyboard::KeyBinding::Vial(0x4104);
            app.key_override_entries = vec![KeyOverrideEntry {
                trigger,
                ..Default::default()
            }];

            app.open_key_override_picker(KeyOverridePickField::Trigger);

            assert!(matches!(
                app.key_override_pick_target,
                Some(KeyOverridePickField::Trigger)
            ));
            assert!(app.keycode_picker.is_open());
            assert!(app.keycode_picker.regular_grammar().is_none());
            assert_eq!(app.keycode_picker.selected_tab, expected_tab);
            assert_eq!(app.key_override_entries[0].trigger, trigger);
            assert!(!app.key_override_dirty);
        }
    }
}
