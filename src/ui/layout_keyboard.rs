use super::*;

type EncoderGroup = (u8, egui::Rect, Option<(usize, u16)>, Option<(usize, u16)>);

fn encoder_section_rects(
    circle_bounds: egui::Rect,
    interactive_radius: f32,
    has_press_button: bool,
) -> (egui::Rect, Option<egui::Rect>, egui::Rect) {
    let center_y = circle_bounds.center().y;
    if has_press_button {
        // Give the press action just over a quarter of the dial. Use the interaction radius so
        // its clickable area and painted dividers agree even on hover enlargement.
        let half_band = interactive_radius * 0.27;
        let top_divider_y = center_y - half_band;
        let bottom_divider_y = center_y + half_band;
        (
            egui::Rect::from_min_max(
                circle_bounds.min,
                egui::pos2(circle_bounds.max.x, top_divider_y),
            ),
            Some(egui::Rect::from_min_max(
                egui::pos2(circle_bounds.min.x, top_divider_y),
                egui::pos2(circle_bounds.max.x, bottom_divider_y),
            )),
            egui::Rect::from_min_max(
                egui::pos2(circle_bounds.min.x, bottom_divider_y),
                circle_bounds.max,
            ),
        )
    } else {
        (
            egui::Rect::from_min_max(circle_bounds.min, egui::pos2(circle_bounds.max.x, center_y)),
            None,
            egui::Rect::from_min_max(egui::pos2(circle_bounds.min.x, center_y), circle_bounds.max),
        )
    }
}

#[cfg(test)]
mod encoder_section_tests {
    use super::*;

    #[test]
    fn press_section_occupies_center_band_without_changing_outer_bounds() {
        for radius in [70.0, 105.0] {
            let bounds = egui::Rect::from_center_size(
                egui::pos2(200.0, 150.0),
                egui::vec2(radius * 2.0, radius * 2.0),
            );
            let (top, middle, bottom) = encoder_section_rects(bounds, radius, true);
            let middle = middle.expect("press section");
            assert_eq!(top.top(), bounds.top());
            assert_eq!(top.bottom(), middle.top());
            assert_eq!(middle.bottom(), bottom.top());
            assert_eq!(bottom.bottom(), bounds.bottom());
            assert!((middle.height() / bounds.height() - 0.27).abs() < 0.001);
            assert_eq!(middle.center(), bounds.center());
            let (top, middle, bottom) = encoder_section_rects(bounds, radius, false);
            assert!(middle.is_none());
            assert_eq!(top.bottom(), bounds.center().y);
            assert_eq!(bottom.top(), bounds.center().y);
        }
    }
}

fn visibility_edit_outline_rect(
    editing: bool,
    keyboard_bounds: Option<egui::Rect>,
    viewport: egui::Rect,
) -> Option<egui::Rect> {
    editing
        .then_some(keyboard_bounds?)
        .map(|bounds| bounds.expand(18.0).intersect(viewport.shrink(8.0)))
}

#[cfg(test)]
mod visibility_outline_tests {
    use super::*;

    #[test]
    fn outline_tracks_keyboard_and_encoder_bounds_only_in_edit_mode() {
        let viewport = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 300.0));
        let keys = egui::Rect::from_min_max(egui::pos2(30.0, 60.0), egui::pos2(110.0, 110.0));
        let encoder = egui::Rect::from_min_max(egui::pos2(220.0, 80.0), egui::pos2(260.0, 120.0));
        let bounds = keys.union(encoder);

        assert_eq!(
            visibility_edit_outline_rect(false, Some(bounds), viewport),
            None
        );
        assert_eq!(visibility_edit_outline_rect(true, None, viewport), None);
        assert_eq!(
            visibility_edit_outline_rect(true, Some(bounds), viewport),
            Some(bounds.expand(18.0))
        );
        let edge = egui::Rect::from_min_max(egui::pos2(4.0, 60.0), egui::pos2(396.0, 120.0));
        assert_eq!(
            visibility_edit_outline_rect(true, Some(edge), viewport),
            Some(edge.expand(18.0).intersect(viewport.shrink(8.0)))
        );
    }
}

fn group_encoder_rects(
    layout: &KeyboardLayout,
    encoder_rects: &[(usize, egui::Rect)],
    layer: usize,
) -> Vec<EncoderGroup> {
    let mut groups: Vec<EncoderGroup> = Vec::new();
    for (ei, rect) in encoder_rects {
        let encoder = &layout.encoders[*ei];
        let kc = layout.get_encoder_keycode(layer, *ei);
        if let Some((_, group_rect, ccw, cw)) = groups
            .iter_mut()
            .find(|(idx, _, _, _)| *idx == encoder.encoder_idx)
        {
            *group_rect = group_rect.union(*rect);
            if encoder.direction == 0 {
                *ccw = Some((*ei, kc));
            } else {
                *cw = Some((*ei, kc));
            }
        } else {
            groups.push((
                encoder.encoder_idx,
                *rect,
                if encoder.direction == 0 {
                    Some((*ei, kc))
                } else {
                    None
                },
                if encoder.direction == 0 {
                    None
                } else {
                    Some((*ei, kc))
                },
            ));
        }
    }
    groups
}

#[cfg(test)]
#[path = "layout_action_description_tests.rs"]
mod layout_action_description_tests;

// A Combo member is a trigger action, not the label of that action or the
// output of the Combo. Empty/transparent bindings never identify a member.
fn layout_combo_trigger_matches(binding: crate::keyboard::KeyBinding, trigger: u16) -> bool {
    use crate::keyboard::KeyBinding;
    if trigger <= 1 {
        return false;
    }
    match binding {
        KeyBinding::Vial(value) => value == trigger,
        KeyBinding::Rynk(action) => crate::rynk::keycode::vial_keycode_action(trigger) == Some(action),
        KeyBinding::Rmk(action) => layout_vial_native_combo_trigger_matches(action, trigger),
        KeyBinding::VialTapHold { tap, hold, .. } => layout_vial_native_combo_trigger_matches(
            rmk_types::action::KeyAction::TapHold(tap, hold, Default::default()), trigger,
        ),
    }
}

fn layout_vial_native_combo_trigger_matches(action: rmk_types::action::KeyAction, trigger: u16) -> bool {
    use rmk_types::action::KeyAction;
    // Both firmware generations match tap/hold actions, independent of timing.
    let action = match action {
        KeyAction::TapHold(tap, hold, _) => KeyAction::TapHold(tap, hold, Default::default()),
        action => action,
    };
    let upgraded = crate::rynk::native_v1::upgrade_native_v1_key_action(action);
    upgraded.losses.is_empty()
        && crate::rynk::keycode::vial_keycode_action(trigger) == Some(upgraded.action)
}

fn layout_override_trigger_matches(
    binding: crate::keyboard::KeyBinding, layer: usize, entry: &KeyOverrideEntry,
) -> bool {
    use crate::keyboard::KeyBinding;
    if !entry.options.enabled || entry.trigger.is_no() {
        return false;
    }
    if entry.native.is_some() {
        let (Ok(fork), Ok(action)) = (crate::rynk::dynamic::fork(entry), crate::rynk::keycode::binding_action(binding)) else {
            return false;
        };
        return !matches!(action, rmk_types_rynk::action::KeyAction::No | rmk_types_rynk::action::KeyAction::Transparent)
            && action == fork.trigger
            && (fork.layers == u32::MAX || layer < 32 && fork.layers & (1u32 << layer) != 0);
    }
    layer < 16 && entry.layers & (1u16 << layer) != 0
        && matches!(binding, KeyBinding::Vial(value) if value > 1 && binding == entry.trigger)
}

impl EntropyApp {
    fn layout_binding_hover_text(
        &self,
        binding: crate::keyboard::KeyBinding,
        custom: &[crate::keyboard::CustomKeycode],
        matrix_key: bool,
        show_binding: bool,
    ) -> String {
        use crate::action_description::{append_note, nonblank, ActionSlot};
        use crate::keyboard::KeyBinding;
        let language = self.app_settings.language;
        let resource = ActionSlot::direct_binding(binding);
        let resource_metadata = resource.map(|slot| {
            let (names, descriptions) = match slot {
                ActionSlot::Macro(_) => (&self.keycode_picker.macro_names, &self.keycode_picker.macro_descriptions),
                _ => (&self.keycode_picker.tap_dance_names, &self.keycode_picker.tap_dance_descriptions),
            };
            (slot, names.get(slot.index()).map_or("", String::as_str), descriptions.get(slot.index()).map_or("", String::as_str))
        });
        // A direct action can use the resource title in place of its generic binding
        // help. For TapHold keep the full binding help and add the note separately.
        let compound = matches!(binding,
            KeyBinding::VialTapHold { .. }
                | KeyBinding::Rmk(rmk_types::action::KeyAction::TapHold(..))
                | KeyBinding::Rynk(rmk_types_rynk::action::KeyAction::TapHold(..))
        );
        let mut tip = if show_binding {
            let text = if let Some((slot, name, _)) = resource_metadata.filter(|_| !compound) {
                slot.resource_title(name)
            } else {
                key_binding_tooltip_with_macro_names(
                    binding, custom, &self.layer_names, &self.keycode_picker.macro_names,
                    &[], &self.keycode_picker.tap_dance_names,
                )
            };
            crate::i18n::tr_text(language, &text)
        } else {
            String::new()
        };
        if let Some((slot, name, description)) = resource_metadata {
            if nonblank(description).is_some() {
                if !show_binding {
                    tip = slot.resource_title(name);
                }
                // The normal TapHold help can already name the macro. Don't repeat its title.
                append_note(&mut tip, None, description);
            }
        }
        let mut rule_note = |kind: RuleMetadataFeature, index: usize| {
            let Some(description) = nonblank(self.rule_metadata_value(kind, index, true)) else { return; };
            let name = self.rule_metadata_value(kind, index, false);
            let title = kind.action_slot(index).rule_title(language, name);
            append_note(&mut tip, Some(&title), description);
        };
        // The displayed layer is a preview, not the board's live layer stack.
        // Don't guess inherited triggers or whether a rotary event follows the
        // same chord/override dispatch as an ordinary switch on this backend.
        if matrix_key {
            for (index, entry) in self.combo_entries.iter().enumerate() {
                if entry.layer.is_none_or(|layer| usize::from(layer) == self.selected_layer)
                    && entry.keys.iter().any(|&trigger| layout_combo_trigger_matches(binding, trigger))
                {
                    rule_note(RuleMetadataFeature::Combo, index);
                }
            }
            for (index, entry) in self.key_override_entries.iter().enumerate() {
                if layout_override_trigger_matches(binding, self.selected_layer, entry) {
                    rule_note(RuleMetadataFeature::KeyOverride, index);
                }
            }
        }
        if binding == KeyBinding::Vial(crate::keycode::QK_ALT_REPEAT_KEY) {
            for (index, entry) in self.alt_repeat_entries.iter().enumerate() {
                let keyed_rule = entry.keycode > 1;
                let fallback_rule = entry.options.default_to_this_alt_key && entry.alt_keycode > 1;
                if entry.options.enabled && (keyed_rule || fallback_rule) {
                    rule_note(RuleMetadataFeature::AltRepeat, index);
                }
            }
        }
        tip
    }

    pub(super) fn draw_layout_keyboard_canvas(
        &mut self,
        ui: &mut egui::Ui,
        layout: &KeyboardLayout,
        ctx: &egui::Context,
        avail: Vec2,
        offset_x: f32,
        offset_y: f32,
        unit: f32,
        padding: f32,
        layout_h: f32,
    ) {
        // Pass 1: allocate
        let mut key_rects: Vec<(usize, egui::Rect)> = layout
            .keys
            .iter()
            .enumerate()
            .filter_map(|(ki, key)| {
                if !Self::layout_key_visible(
                    &self.module_settings,
                    layout,
                    key,
                    self.layout_options_value,
                ) {
                    return None;
                }
                let geometry = LayoutGeometry {
                    offset_x,
                    offset_y,
                    unit,
                    padding,
                    layout_h,
                };
                let rect = layout_physical_key_rect(key, geometry);
                Some((ki, rect))
            })
            .collect();
        let mut encoder_rects: Vec<(usize, egui::Rect)> = layout
            .encoders
            .iter()
            .enumerate()
            .filter_map(|(ei, encoder)| {
                if !Self::encoder_layout_condition_visible(
                    layout,
                    encoder,
                    self.layout_options_value,
                ) || !Self::module_settings_encoder_visible(
                    &self.module_settings,
                    layout,
                    encoder.encoder_idx,
                ) || !Self::encoder_visibility_allows(
                    layout,
                    encoder.encoder_idx,
                    &self.encoder_visibility,
                ) {
                    return None;
                }
                let geometry = LayoutGeometry {
                    offset_x,
                    offset_y,
                    unit,
                    padding,
                    layout_h,
                };
                let rect = layout_physical_encoder_rect(encoder, geometry);
                Some((ei, rect))
            })
            .collect();
        self.register_tour_target(
            TourTarget::BottomHints,
            egui::Rect::from_center_size(
                egui::pos2(ui.max_rect().center().x, ui.max_rect().bottom() - 34.0),
                Vec2::new(ui.max_rect().width().min(560.0), 52.0),
            ),
        );
        // Match encoder press keys before applying local cosmetic hiding. This
        // also covers K:03/Imperial44 geometric press keys with no module option:
        // hiding their encoder must not leave an orphan keycap behind.
        let automatic_groups = group_encoder_rects(layout, &encoder_rects, self.selected_layer);
        let automatic_group_rects: Vec<_> = automatic_groups
            .iter()
            .map(|(idx, rect, _, _)| (*idx, *rect))
            .collect();
        let explicit_press_keys =
            Self::module_settings_encoder_press_keys(&self.module_settings, layout);
        let automatic_press_rects = encoder_press_key_rects(
            layout,
            &key_rects,
            &automatic_group_rects,
            &explicit_press_keys,
        );
        key_rects.retain(|(ki, _)| {
            self.main_layout_key_visible(layout, &layout.keys[*ki])
                && !automatic_press_rects.iter().any(|press| {
                    press.key_idx == *ki
                        && layout
                            .encoders
                            .iter()
                            .find(|encoder| encoder.encoder_idx == press.encoder_idx)
                            .is_some_and(|encoder| {
                                !self.main_layout_encoder_visible(layout, encoder)
                            })
                })
        });
        encoder_rects
            .retain(|(ei, _)| self.main_layout_encoder_visible(layout, &layout.encoders[*ei]));
        let mut encoder_groups = group_encoder_rects(layout, &encoder_rects, self.selected_layer);
        let encoder_group_rects: Vec<(u8, egui::Rect)> = encoder_groups
            .iter()
            .map(|(encoder_idx, rect, _, _)| (*encoder_idx, *rect))
            .collect();
        let encoder_press_rects = encoder_press_key_rects(
            layout,
            &key_rects,
            &encoder_group_rects,
            &explicit_press_keys,
        );
        for (encoder_idx, rect, _, _) in &mut encoder_groups {
            *rect = encoder_group_rect_with_press(*encoder_idx, *rect, &encoder_press_rects);
        }
        let keyboard_target_rect = key_rects
            .iter()
            .map(|(_, rect)| *rect)
            .chain(encoder_groups.iter().map(|(_, rect, _, _)| *rect))
            .reduce(|acc, rect| acc.union(rect));
        if let Some(rect) = keyboard_target_rect {
            self.register_tour_target(TourTarget::KeyboardArea, rect.expand(10.0));
        }
        // The keyboard bounds already include visible keys and complete encoder
        // groups. Paint only a visual mode cue; do not change layout or hitboxes.
        if let Some(rect) = visibility_edit_outline_rect(
            self.editing_layout_visibility,
            keyboard_target_rect,
            ui.max_rect(),
        ) {
            ui.painter().rect_stroke(
                rect,
                egui::CornerRadius::same(10),
                egui::Stroke::new(1.5, crate::ui_style::accent()),
                egui::StrokeKind::Inside,
            );
        }
        let mut rects: Vec<(usize, egui::Rect, egui::Response)> =
            Vec::with_capacity(layout.keys.len());
        for (ki, rect) in &key_rects {
            let response_rect = encoder_press_rects
                .iter()
                .find(|press| press.key_idx == *ki)
                .map(|press| press.press_rect)
                .unwrap_or(*rect);
            let response = ui.allocate_rect(response_rect, Sense::click());
            rects.push((*ki, response_rect, response));
        }

        // Reset hover_layer each frame — will be set again if a layer key is hovered
        let prev_hover = self.hover_layer;
        self.hover_layer = None;

        // Pass 2: hover + clicks + tooltips
        let mut hovered_key: Option<usize> = None;
        for (ki, _, response) in &mut rects {
            if self.editing_layout_visibility {
                if response.hovered() {
                    hovered_key = Some(*ki);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.clicked() {
                    if let Some(press) = encoder_press_rects
                        .iter()
                        .find(|press| press.key_idx == *ki)
                    {
                        self.toggle_layout_encoder_visibility(press.encoder_idx);
                    } else {
                        self.toggle_layout_key_visibility(*ki);
                    }
                }
                continue;
            }
            let binding = layout.get_key_binding(self.selected_layer, *ki);
            if response.hovered() {
                hovered_key = Some(*ki);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.open_picker_for_target(Some(*ki), None);
            }
            if response.middle_clicked() {
                self.request_middle_click_key_assignment(ui.ctx(), *ki);
            }

            // Right-click actions: layer jump/retarget, modifier side swap, editors/settings.
            if response.secondary_clicked() {
                let ctrl_held = ui.input(|i| i.modifiers.ctrl);
                self.handle_secondary_target(ui.ctx(), ctrl_held, binding, Some(*ki), None);
                if self.secondary_click_handled {
                    continue;
                }
            }

            // Tooltip — for layer keys show mini layout preview
            let kc = binding.vial_keycode();
            // MO/TG/TO/OSL/TT/DF range and LT; OSM also lives in 0x52xx
            // but is deliberately excluded by vial_layer_target().
            let preview_layer: Option<usize> = vial_layer_target(kc);

            if let Some(preview_layer_idx) = preview_layer {
                if response.hovered() {
                    hovered_key = Some(*ki); // keep hovered_key for layer keys too
                    if self.app_settings.layer_hover_preview {
                        self.hover_layer = Some(preview_layer_idx);
                    }
                    let tip = self.layout_binding_hover_text(
                        binding, &layout.custom_keycodes, true, !self.app_settings.layer_hover_preview,
                    );
                    if !tip.is_empty() {
                        *response = response.clone().on_hover_text(tip);
                    }
                }
                if response.secondary_clicked() && preview_layer_idx != self.selected_layer {
                    // Right-click: jump to that layer
                    self.jump_back_stack.push(self.selected_layer);
                    self.selected_layer = preview_layer_idx;
                    self.hover_layer = None;
                    self.secondary_click_handled = true;
                }
            } else if response.hovered() {
                let tip = self.layout_binding_hover_text(binding, &layout.custom_keycodes, true, true);
                *response = response
                    .clone()
                    .on_hover_text(tip);
            }
        }

        // Animate hover_layer_progress
        let target_progress = if self.hover_layer.is_some() {
            1.0f32
        } else {
            0.0f32
        };
        let speed = 4.0f32;
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.hover_layer_progress +=
            (target_progress - self.hover_layer_progress) * (speed * dt).min(1.0);
        if (self.hover_layer_progress - target_progress).abs() > 0.01 {
            ctx.request_repaint();
        }

        // Pass 3: paint
        let painter = ui.painter();
        let mut hovered_encoder = false;
        let mut hovered_encoder_keycode = None;
        let hover_target = self
            .hover_layer
            .unwrap_or(prev_hover.unwrap_or(self.selected_layer));
        let hover_alpha = self.hover_layer_progress;
        let dark = self.dark_mode;
        // Use hover layer for logic (TRNS resolution etc) when mostly visible
        let layer = if hover_alpha > 0.5 {
            hover_target
        } else {
            self.selected_layer
        };
        let layer_led_color_idx = if self.layer_led_settings.supported {
            self.layer_led_settings
                .layer_colors
                .get(layer)
                .map(|color| color.value)
                .filter(|color_idx| !matches!(color_idx, 0 | 1))
        } else {
            None
        };
        // Off and White should keep the standard neutral outline/fill so disabled/uncolored
        // layers do not look artificially tinted.
        let layer_led_outline = layer_led_color_idx.map(layer_led_outline_color);
        let layer_led_hover_fill =
            layer_led_color_idx.map(|color_idx| layer_led_hover_fill(color_idx, dark));
        let combo_key_colors = combo_key_colors_for_layer(
            layout,
            layer,
            self.combo_entries.as_slice(),
            self.combo_colors.as_slice(),
        );
        for (ki, rect, _) in &rects {
            let key = &layout.keys[*ki];
            let is_selected = self.selected_key == Some((layer, *ki));
            let is_hovered = hovered_key == Some(*ki);
            // Accent: #5B68DF indigo
            let bg = if is_selected {
                app_accent()
            } else if is_hovered {
                layer_led_hover_fill.unwrap_or_else(|| crate::ui_style::hover_fill(dark))
            } else {
                if dark {
                    Color32::from_rgb(48, 48, 52)
                } else {
                    Color32::from_rgb(255, 255, 255)
                }
            };

            let press_rect_override = encoder_press_rects
                .iter()
                .find(|press| press.key_idx == *ki)
                .map(|press| press.press_rect);
            let draw_rect = press_rect_override.unwrap_or(*rect);

            let is_hovering = hover_alpha > 0.05;

            if press_rect_override.is_some() {
                continue;
            }

            let mut faded_painter = painter.clone();
            faded_painter.set_opacity(0.22);
            let painter = if self.main_layout_key_dimmed(key) {
                &faded_painter
            } else {
                painter
            };

            let binding = layout.get_key_binding(layer, *ki);
            let kc = binding.vial_keycode();
            let combo_colors = combo_key_colors.get(*ki);
            let combo_outline = combo_colors
                .and_then(|colors| combo_key_outline_color(colors))
                .map(|color| combo_outline_color(color, dark));
            let has_combo_outline = combo_outline.is_some();
            let neutral_border = if dark {
                Color32::from_rgb(54, 54, 58)
            } else {
                Color32::from_rgb(230, 230, 233)
            };
            let key_border = combo_outline
                .or(layer_led_outline)
                .unwrap_or(neutral_border);
            let key_border_stroke = Stroke::new(
                if has_combo_outline { 2.0_f32 } else { 1.0_f32 },
                key_border,
            );

            if kc == 0x0001 {
                paint_layout_keycap(painter, draw_rect, key.rotation, bg, key_border_stroke);
                if !is_hovering {
                    let fallback_binding = (0..layer)
                        .rev()
                        .map(|l| layout.get_key_binding(l, *ki))
                        .find(|binding| !binding.is_transparent())
                        .unwrap_or_default();
                    let label = if fallback_binding.is_no() || fallback_binding.is_transparent() {
                        String::new()
                    } else {
                        key_binding_label_with_macro_names(
                            fallback_binding,
                            &layout.custom_keycodes,
                            &self.layer_names,
                            &self.keycode_picker.macro_names,
                            &self.keycode_picker.tap_dance_names,
                            self.app_settings.key_legend_layout,
                        )
                    };
                    let label = inherited_key_label_or_marker(label);
                    let label = number_row_shifted_label(
                        label,
                        self.app_settings.show_shifted_number_symbols,
                        self.app_settings.key_legend_layout,
                        fallback_binding,
                    );
                    draw_key_label_dimmed(
                        painter,
                        draw_rect,
                        &label,
                        dark,
                        key.rotation.to_radians(),
                    );
                }
            } else if binding.is_no() {
                paint_layout_keycap(painter, draw_rect, key.rotation, bg, key_border_stroke);
            } else {
                paint_layout_keycap(painter, draw_rect, key.rotation, bg, key_border_stroke);
                let label = number_row_shifted_label(
                    key_binding_label_with_macro_names(
                        binding,
                        &layout.custom_keycodes,
                        &self.layer_names,
                        &self.keycode_picker.macro_names,
                        &self.keycode_picker.tap_dance_names,
                        self.app_settings.key_legend_layout,
                    ),
                    self.app_settings.show_shifted_number_symbols,
                    self.app_settings.key_legend_layout,
                    binding,
                );
                draw_key_label(painter, draw_rect, &label, dark, key.rotation.to_radians());
            }

            if let Some(colors) = combo_colors {
                if !colors.is_empty() {
                    paint_combo_color_markers(painter, draw_rect, colors, dark);
                }
            }
        }

        let encoder_custom_keycodes = layout.custom_keycodes.clone();
        let encoder_layer_names = self.layer_names.clone();
        let encoder_macro_names = self.keycode_picker.macro_names.clone();
        let encoder_tap_dance_names = self.keycode_picker.tap_dance_names.clone();
        let encoder_key_legend_layout = self.app_settings.key_legend_layout;
        let encoder_value_label = |kc: u16| -> String {
            keycode_label_with_macro_names(
                kc,
                &encoder_custom_keycodes,
                &encoder_layer_names,
                &encoder_macro_names,
                &encoder_tap_dance_names,
                encoder_key_legend_layout,
            )
            .replace('\n', " ")
        };
        let encoder_label = |layer_idx: usize, visual_idx: usize, kc: u16| -> (String, bool) {
            let binding = layout.get_encoder_binding(layer_idx, visual_idx);
            if !matches!(binding, crate::keyboard::KeyBinding::Vial(_)) {
                return (key_binding_label_with_macro_names(binding, &encoder_custom_keycodes,
                    &encoder_layer_names, &encoder_macro_names, &encoder_tap_dance_names,
                    encoder_key_legend_layout).replace('\n', " "), false);
            }
            match kc {
                0x0000 => (String::new(), false),
                0x0001 => {
                    let fallback = (0..layer_idx)
                        .rev()
                        .map(|fallback_layer| {
                            layout.get_encoder_keycode(fallback_layer, visual_idx)
                        })
                        .find(|fallback| !matches!(*fallback, 0x0000 | 0x0001));
                    match fallback {
                        Some(fallback_kc) => (encoder_value_label(fallback_kc), true),
                        None => ("▽".to_string(), false),
                    }
                }
                value => (encoder_value_label(value), false),
            }
        };
        let encoder_dim_text_color = inherited_key_label_color(dark);

        let draw_encoder_arrow = |painter: &egui::Painter,
                                  center: egui::Pos2,
                                  encoder_radius: f32,
                                  top: bool,
                                  color: Color32| {
            let (start_deg, end_deg) = if top {
                (240.0_f32, 300.0_f32)
            } else {
                (120.0_f32, 60.0_f32)
            };
            let r = encoder_radius * 1.22;
            let mut points = Vec::new();
            for step in 0..=12 {
                let t = step as f32 / 12.0;
                let deg = start_deg + (end_deg - start_deg) * t;
                let rad = deg.to_radians();
                points.push(egui::pos2(
                    center.x + rad.cos() * r,
                    center.y + rad.sin() * r,
                ));
            }
            painter.add(egui::Shape::line(
                points.clone(),
                Stroke::new(1.7_f32, color),
            ));
            if points.len() >= 2 {
                let end = points[points.len() - 1];
                let prev = points[points.len() - 2];
                let dir = egui::vec2(end.x - prev.x, end.y - prev.y).normalized();
                let left = egui::vec2(-dir.y, dir.x);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        end,
                        egui::pos2(
                            end.x - dir.x * 3.6 + left.x * 2.4,
                            end.y - dir.y * 3.6 + left.y * 2.4,
                        ),
                        egui::pos2(
                            end.x - dir.x * 3.6 - left.x * 2.4,
                            end.y - dir.y * 3.6 - left.y * 2.4,
                        ),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        };

        const ENCODER_HOVER_SCALE: f32 = 1.5;
        let encoder_hover_enlarge = self.app_settings.encoder_hover_enlarge;
        for (encoder_idx, rect, ccw, cw) in &encoder_groups {
            let center = rect.center();
            let base_radius = rect.width().min(rect.height()) * LAYOUT_ENCODER_RADIUS_FACTOR;
            let hover_radius = base_radius * ENCODER_HOVER_SCALE;
            let interactive_radius = if encoder_hover_enlarge {
                hover_radius
            } else {
                base_radius
            };
            let circle_bounds = egui::Rect::from_center_size(
                center,
                egui::vec2(interactive_radius * 2.0, interactive_radius * 2.0),
            );
            let press_slot = encoder_press_rects
                .iter()
                .find(|press| press.encoder_idx == *encoder_idx)
                .map(|press| press.key_idx);
            let (top_rect, middle_rect, bottom_rect) =
                encoder_section_rects(circle_bounds, interactive_radius, press_slot.is_some());
            let top_resp = ui.allocate_rect(top_rect, Sense::click());
            let middle_resp =
                middle_rect.map(|middle_rect| ui.allocate_rect(middle_rect, Sense::click()));
            let bottom_resp = ui.allocate_rect(bottom_rect, Sense::click());
            let interaction_enabled = !self.editing_layout_visibility;
            if !interaction_enabled
                && (top_resp.clicked()
                    || middle_resp.as_ref().is_some_and(egui::Response::clicked)
                    || bottom_resp.clicked())
            {
                self.toggle_layout_encoder_visibility(*encoder_idx);
            }
            let encoder_hovered = top_resp.hovered()
                || middle_resp.as_ref().map(|r| r.hovered()).unwrap_or(false)
                || bottom_resp.hovered();
            let radius = if encoder_hovered && encoder_hover_enlarge {
                hover_radius
            } else {
                base_radius
            };
            let font_scale = if encoder_hovered && encoder_hover_enlarge {
                ENCODER_HOVER_SCALE
            } else {
                1.0
            };
            if encoder_hovered {
                hovered_encoder = true;
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let ctrl_held = ui.input(|i| i.modifiers.ctrl);
            if top_resp.hovered() {
                if let Some((visual_idx, kc)) = cw {
                    hovered_encoder_keycode = Some(*kc);
                    let tip = self.layout_binding_hover_text(
                        layout.get_encoder_binding(self.selected_layer, *visual_idx),
                        &layout.custom_keycodes,
                        false,
                        true,
                    );
                    let _ = top_resp
                        .clone()
                        .on_hover_text(tip);
                }
            }
            if interaction_enabled && top_resp.secondary_clicked() {
                if let Some((visual_idx, kc)) = cw {
                    self.handle_secondary_target(
                        ui.ctx(),
                        ctrl_held,
                        (*kc).into(),
                        None,
                        Some(*visual_idx),
                    );
                }
            }
            if interaction_enabled && top_resp.clicked() {
                if let Some((visual_idx, _)) = cw {
                    self.open_picker_for_target(None, Some(*visual_idx));
                }
            }
            if interaction_enabled && top_resp.middle_clicked() {
                if let Some((visual_idx, _)) = cw {
                    self.request_middle_click_encoder_assignment(ui.ctx(), *visual_idx);
                }
            }
            if let (Some(press_ki), Some(middle_resp)) = (press_slot, middle_resp.as_ref()) {
                if middle_resp.hovered() {
                    hovered_key = Some(press_ki);
                    let binding = layout.get_key_binding(self.selected_layer, press_ki);
                    hovered_encoder_keycode = Some(binding.vial_keycode());
                    let tip = self.layout_binding_hover_text(binding, &layout.custom_keycodes, true, true);
                    let _ = middle_resp
                        .clone()
                        .on_hover_text(tip);
                }
                if interaction_enabled && middle_resp.secondary_clicked() {
                    let binding = layout.get_key_binding(self.selected_layer, press_ki);
                    self.handle_secondary_target(
                        ui.ctx(),
                        ctrl_held,
                        binding,
                        Some(press_ki),
                        None,
                    );
                }
                if interaction_enabled && middle_resp.clicked() {
                    self.open_picker_for_target(Some(press_ki), None);
                    self.selected_encoder = None;
                }
                if interaction_enabled && middle_resp.middle_clicked() {
                    self.request_middle_click_key_assignment(ui.ctx(), press_ki);
                }
            }
            if bottom_resp.hovered() {
                if let Some((visual_idx, kc)) = ccw {
                    hovered_encoder_keycode = Some(*kc);
                    let tip = self.layout_binding_hover_text(
                        layout.get_encoder_binding(self.selected_layer, *visual_idx),
                        &layout.custom_keycodes,
                        false,
                        true,
                    );
                    let _ = bottom_resp
                        .clone()
                        .on_hover_text(tip);
                }
            }
            if interaction_enabled && bottom_resp.secondary_clicked() {
                if let Some((visual_idx, kc)) = ccw {
                    self.handle_secondary_target(
                        ui.ctx(),
                        ctrl_held,
                        (*kc).into(),
                        None,
                        Some(*visual_idx),
                    );
                }
            }
            if interaction_enabled && bottom_resp.clicked() {
                if let Some((visual_idx, _)) = ccw {
                    self.open_picker_for_target(None, Some(*visual_idx));
                }
            }
            if interaction_enabled && bottom_resp.middle_clicked() {
                if let Some((visual_idx, _)) = ccw {
                    self.request_middle_click_encoder_assignment(ui.ctx(), *visual_idx);
                }
            }

            let top_selected = cw
                .map(|(visual_idx, _)| Some((layer, visual_idx)) == self.selected_encoder)
                .unwrap_or(false);
            let bottom_selected = ccw
                .map(|(visual_idx, _)| Some((layer, visual_idx)) == self.selected_encoder)
                .unwrap_or(false);
            let middle_selected = press_slot
                .map(|press_ki| self.selected_key == Some((layer, press_ki)))
                .unwrap_or(false);
            let middle_hovered = middle_resp.as_ref().map(|r| r.hovered()).unwrap_or(false);
            let visuals = &ui.visuals().widgets;
            let fill_radius = radius + LAYOUT_ENCODER_FILL_EXTRA;
            let top_fill = if top_selected {
                visuals.active.bg_fill
            } else if top_resp.hovered() {
                visuals.hovered.bg_fill
            } else {
                visuals.inactive.bg_fill
            };
            let bottom_fill = if bottom_selected {
                visuals.active.bg_fill
            } else if bottom_resp.hovered() {
                visuals.hovered.bg_fill
            } else {
                visuals.inactive.bg_fill
            };
            let middle_fill = if middle_selected {
                visuals.active.bg_fill
            } else if middle_hovered {
                visuals.hovered.bg_fill
            } else {
                visuals.inactive.bg_fill
            };
            let outline = if top_selected || bottom_selected || middle_selected {
                visuals.active.bg_stroke
            } else if top_resp.hovered() || middle_hovered || bottom_resp.hovered() {
                visuals.hovered.bg_stroke
            } else {
                visuals.inactive.bg_stroke
            };

            let mut faded_painter = ui.painter().clone();
            faded_painter.set_opacity(0.22);
            let painter = if self.main_layout_encoder_dimmed(*encoder_idx) {
                &faded_painter
            } else {
                ui.painter()
            };
            painter.circle_filled(center, fill_radius, visuals.inactive.bg_fill);
            painter
                .with_clip_rect(top_rect)
                .circle_filled(center, fill_radius, top_fill);
            if let Some(middle_rect) = middle_rect {
                painter
                    .with_clip_rect(middle_rect)
                    .circle_filled(center, fill_radius, middle_fill);
            }
            painter
                .with_clip_rect(bottom_rect)
                .circle_filled(center, fill_radius, bottom_fill);
            painter.circle_stroke(center, radius, outline);

            let has_press_button = press_slot.is_some();
            let (top_label, top_dimmed) = cw
                .map(|(visual_idx, kc)| encoder_label(layer, visual_idx, kc))
                .unwrap_or_else(|| (String::new(), false));
            let (bottom_label, bottom_dimmed) = ccw
                .map(|(visual_idx, kc)| encoder_label(layer, visual_idx, kc))
                .unwrap_or_else(|| (String::new(), false));
            let top_font = if has_press_button {
                egui::FontId::proportional(
                    if top_label.chars().count() > 9 {
                        6.6
                    } else {
                        7.4
                    } * font_scale,
                )
            } else {
                egui::FontId::proportional(
                    if top_label.chars().count() > 9 {
                        8.5
                    } else {
                        9.5
                    } * font_scale,
                )
            };
            let bottom_font = if has_press_button {
                egui::FontId::proportional(
                    if bottom_label.chars().count() > 9 {
                        6.6
                    } else {
                        7.4
                    } * font_scale,
                )
            } else {
                egui::FontId::proportional(
                    if bottom_label.chars().count() > 9 {
                        8.5
                    } else {
                        9.5
                    } * font_scale,
                )
            };
            let top_label_y = center.y - radius * if has_press_button { 0.70 } else { 0.30 };
            let bottom_label_y = center.y + radius * if has_press_button { 0.70 } else { 0.30 };
            let top_text_color = if top_dimmed {
                encoder_dim_text_color
            } else if top_selected {
                visuals.active.fg_stroke.color
            } else if top_resp.hovered() {
                visuals.hovered.fg_stroke.color
            } else {
                visuals.inactive.fg_stroke.color
            };
            let bottom_text_color = if bottom_dimmed {
                encoder_dim_text_color
            } else if bottom_selected {
                visuals.active.fg_stroke.color
            } else if bottom_resp.hovered() {
                visuals.hovered.fg_stroke.color
            } else {
                visuals.inactive.fg_stroke.color
            };
            painter.text(
                egui::pos2(center.x, top_label_y),
                egui::Align2::CENTER_CENTER,
                top_label,
                top_font,
                top_text_color,
            );
            painter.text(
                egui::pos2(center.x, bottom_label_y),
                egui::Align2::CENTER_CENTER,
                bottom_label,
                bottom_font,
                bottom_text_color,
            );

            let arrow_color_top = outline.color;
            let arrow_color_bottom = outline.color;
            draw_encoder_arrow(painter, center, radius, true, arrow_color_top);
            draw_encoder_arrow(painter, center, radius, false, arrow_color_bottom);

            if let (Some(press_ki), Some(middle_rect)) = (press_slot, middle_rect) {
                let top_divider_y = middle_rect.top();
                let bottom_divider_y = middle_rect.bottom();
                let divider_radius = (radius - 0.5).max(0.0);
                let top_divider_half_width = (divider_radius * divider_radius
                    - (top_divider_y - center.y) * (top_divider_y - center.y))
                    .max(0.0)
                    .sqrt();
                let bottom_divider_half_width = (divider_radius * divider_radius
                    - (bottom_divider_y - center.y) * (bottom_divider_y - center.y))
                    .max(0.0)
                    .sqrt();
                painter.line_segment(
                    [
                        egui::pos2(center.x - top_divider_half_width, top_divider_y),
                        egui::pos2(center.x + top_divider_half_width, top_divider_y),
                    ],
                    Stroke::new(1.0_f32, outline.color),
                );
                painter.line_segment(
                    [
                        egui::pos2(center.x - bottom_divider_half_width, bottom_divider_y),
                        egui::pos2(center.x + bottom_divider_half_width, bottom_divider_y),
                    ],
                    Stroke::new(1.0_f32, outline.color),
                );
                let press_text_rect = middle_rect.shrink2(egui::vec2(4.0, 2.0));

                let (press_label, press_dimmed) = {
                    let kc = layout.get_keycode(layer, press_ki);
                    if kc == 0x0001 {
                        let fallback_kc = (0..layer)
                            .rev()
                            .map(|l| layout.get_keycode(l, press_ki))
                            .find(|&k| !matches!(k, 0x0000 | 0x0001))
                            .unwrap_or(0x0000);
                        if fallback_kc == 0x0000 {
                            ("▽".to_string(), false)
                        } else {
                            (
                                keycode_label_with_macro_names(
                                    fallback_kc,
                                    &layout.custom_keycodes,
                                    &self.layer_names,
                                    &self.keycode_picker.macro_names,
                                    &self.keycode_picker.tap_dance_names,
                                    self.app_settings.key_legend_layout,
                                ),
                                true,
                            )
                        }
                    } else if kc == 0x0000 {
                        (String::new(), false)
                    } else {
                        (
                            keycode_label_with_macro_names(
                                kc,
                                &layout.custom_keycodes,
                                &self.layer_names,
                                &self.keycode_picker.macro_names,
                                &self.keycode_picker.tap_dance_names,
                                self.app_settings.key_legend_layout,
                            ),
                            false,
                        )
                    }
                };
                let press_label = press_label.replace('\n', " ");
                let text_color = if press_dimmed {
                    encoder_dim_text_color
                } else if middle_selected {
                    visuals.active.fg_stroke.color
                } else if middle_hovered {
                    visuals.hovered.fg_stroke.color
                } else {
                    visuals.inactive.fg_stroke.color
                };
                let press_font = FontId::proportional(
                    if press_label.chars().count() > 8 {
                        7.2
                    } else {
                        8.2
                    } * font_scale,
                );
                painter.with_clip_rect(press_text_rect).text(
                    press_text_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    press_label,
                    press_font,
                    text_color,
                );
            } else {
                let divider_half_width = (radius - 0.5).max(0.0);
                painter.line_segment(
                    [
                        egui::pos2(center.x - divider_half_width, center.y),
                        egui::pos2(center.x + divider_half_width, center.y),
                    ],
                    Stroke::new(1.0_f32, outline.color),
                );
            }
        }

        self.prev_hovered_key = hovered_key;
        self.prev_hovered_encoder = hovered_encoder;
        self.prev_hovered_encoder_keycode = hovered_encoder_keycode;

        if layout_h > avail.y {
            ui.allocate_space(Vec2::new(0.0, (layout_h - avail.y).max(0.0)));
        }
    }
}

fn combo_key_colors_for_layer(
    layout: &KeyboardLayout,
    layer: usize,
    combos: &[ComboEntry],
    colors: &[u32],
) -> Vec<Vec<(usize, Option<Color32>)>> {
    let mut key_colors = vec![Vec::new(); layout.keys.len()];
    for (combo_idx, combo) in combos.iter().enumerate() {
        if combo
            .layer
            .is_some_and(|combo_layer| combo_layer as usize != layer)
        {
            continue;
        }
        let triggers: Vec<u16> = combo.keys.iter().copied().filter(|&key| key != 0).collect();
        if triggers.is_empty() || combo.output.is_no() {
            continue;
        }
        let color_value = colors.get(combo_idx).copied().unwrap_or(COMBO_NO_COLOR);
        let color = (color_value != COMBO_NO_COLOR).then(|| combo_color32(color_value));
        for (key_idx, slot) in key_colors.iter_mut().enumerate() {
            let keycode = layout_combo_match_keycode(layout, layer, key_idx);
            if keycode != 0 && triggers.contains(&keycode) {
                slot.push((combo_idx, color));
            }
        }
    }
    key_colors
}

fn layout_combo_match_keycode(layout: &KeyboardLayout, layer: usize, key_idx: usize) -> u16 {
    let keycode = layout.get_keycode(layer, key_idx);
    if keycode != 0x0001 {
        return keycode;
    }

    (0..layer)
        .rev()
        .map(|fallback_layer| layout.get_keycode(fallback_layer, key_idx))
        .find(|fallback| !matches!(*fallback, 0x0000 | 0x0001))
        .unwrap_or(0x0000)
}

fn combo_key_outline_color(colors: &[(usize, Option<Color32>)]) -> Option<Color32> {
    let mut colored = colors.iter().filter_map(|(_, color)| *color);
    let first = colored.next()?;
    if colored.next().is_none() {
        Some(first)
    } else {
        None
    }
}

fn combo_outline_color(color: Color32, dark: bool) -> Color32 {
    color.gamma_multiply(if dark { 0.72 } else { 0.62 })
}

fn paint_combo_color_markers(
    painter: &egui::Painter,
    rect: egui::Rect,
    colors: &[(usize, Option<Color32>)],
    dark: bool,
) {
    if colors.len() < 2 {
        return;
    }
    let marker_colors = combo_conflict_marker_colors(colors);
    if marker_colors.len() < 2 {
        return;
    }
    let marker_count = marker_colors.len().min(4);

    let radius = (rect.width().min(rect.height()) * 0.06).clamp(2.2, 4.0);
    let gap = radius * 0.85;
    let x = rect.left() + radius + rect.width() * 0.08;
    let mut y = rect.top() + radius + rect.height() * 0.08;
    let outline = if dark {
        Color32::from_rgb(38, 38, 40)
    } else {
        Color32::from_rgb(255, 255, 255)
    };

    for color in marker_colors.iter().take(marker_count) {
        let center = egui::pos2(x, y);
        painter.circle_filled(center, radius + 1.0, outline);
        painter.circle_filled(center, radius, color.gamma_multiply(0.9));
        y += radius * 2.0 + gap;
    }
}

fn combo_conflict_marker_colors(colors: &[(usize, Option<Color32>)]) -> Vec<Color32> {
    let mut marker_colors = Vec::new();
    for color in colors.iter().filter_map(|(_, color)| *color) {
        if !marker_colors.contains(&color) {
            marker_colors.push(color);
        }
    }
    marker_colors
}
