use super::*;
use crate::keyboard::{KeyBinding, KeyboardLayout};
use egui::Sense;
use std::borrow::Cow;

/// Ephemeral projection of the same layout/layer shown by the app. It has no
/// selection, persistence or device-write authority of its own.
pub(crate) struct PickerKeyboard<'a> {
    pub(crate) layout: Cow<'a, KeyboardLayout>,
    pub(crate) layer_names: Cow<'a, [String]>,
    pub(crate) layer: usize,
    pub(crate) visible: Vec<bool>,
}

fn current_keyboard_binding(layout: &KeyboardLayout, layer: usize, index: usize) -> KeyBinding {
    (0..=layer)
        .rev()
        .map(|layer| layout.get_key_binding(layer, index))
        .find(|binding| !binding.is_transparent())
        .unwrap_or_default()
}

impl KeycodePicker {
    pub(super) fn show_current_keyboard(
        &mut self,
        ui: &mut egui::Ui,
        keyboard: &PickerKeyboard<'_>,
        height: f32,
    ) {
        use crate::app::layout_shared::{
            draw_key_label, layout_geometry_with_reserved_and_filter, layout_physical_key_rect,
            number_row_shifted_label, paint_layout_keycap,
        };

        let PickerKeyboard {
            layout,
            layer_names,
            layer,
            visible,
        } = keyboard;
        let number = layer.to_string();
        let name = layer_names
            .get(*layer)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty() && *name != number);
        let caption = name.map_or(number.clone(), |name| format!("{number} — {name}"));
        let help = crate::i18n::tr_catalog_format(
            self.language,
            "key_picker.current_keyboard_hint",
            &[("layer", &caption)],
        );
        ui.vertical_centered(|ui| ui.label(egui::RichText::new(help).size(12.5).weak()));
        ui.add_space(8.0);
        // Fit to both the picker panel and the actual available screen size.
        let screen = ui.ctx().content_rect().size();
        let size = egui::vec2(
            ui.available_width().min((screen.x - 40.0).max(64.0)),
            (height - 44.0).min((screen.y - 190.0).max(96.0)),
        );
        let viewport = ui
            .vertical_centered(|ui| ui.allocate_exact_size(size, Sense::hover()).0)
            .inner;
        // Keep exact descriptor identity: alternate keys can share a matrix address.
        let visible_keys: std::collections::HashSet<_> = layout
            .keys
            .iter()
            .zip(visible)
            .filter_map(|(key, shown)| shown.then_some(std::ptr::from_ref(key)))
            .collect();
        let geometry = layout_geometry_with_reserved_and_filter(
            ui.ctx(),
            layout,
            viewport,
            1.0,
            0.0,
            0.0,
            20.0,
            Some(1.0),
            |key| visible_keys.contains(&std::ptr::from_ref(key)),
            |_| false,
        );
        if geometry.unit <= 0.0 {
            return;
        }
        let dark = ui.visuals().dark_mode;
        let painter = ui
            .painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect()));
        let mut picked = None;
        for (index, key) in layout.keys.iter().enumerate() {
            if !visible[index] {
                continue;
            }
            let rect = layout_physical_key_rect(key, geometry);
            if !rect.is_positive() || !rect.intersects(painter.clip_rect()) {
                continue;
            }
            let binding = current_keyboard_binding(layout, *layer, index);
            let empty = binding.is_no();
            let enabled = !empty && self.picker_binding_in_context(binding).is_some();
            let label = if empty {
                String::new()
            } else {
                number_row_shifted_label(
                    crate::app::key_binding_label_with_macro_names(
                        binding,
                        &layout.custom_keycodes,
                        layer_names,
                        &self.macro_names,
                        &self.tap_dance_names,
                        self.key_legend_layout,
                    ),
                    self.show_shifted_number_symbols,
                    self.key_legend_layout,
                    binding,
                )
            };
            let empty_label = tr_picker(self.language, "key_picker.current_keyboard_empty");
            let response = ui.interact(
                rect,
                ui.scope_id().with(("current_keyboard", index)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let accessible = if empty {
                empty_label.to_owned()
            } else {
                label.replace('\n', " ")
            };
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, enabled, accessible.as_str())
            });
            let mut key_painter = painter.clone();
            if !enabled {
                key_painter.set_opacity(ui.opacity() * if empty { 0.34 } else { 0.62 });
            }
            let emphasized = enabled && (response.hovered() || response.has_focus());
            let fill = if emphasized {
                crate::ui_style::hover_fill(dark)
            } else {
                picker_keycap_fill(dark)
            };
            let border = if emphasized {
                egui::Stroke::new(1.5, crate::ui_style::accent())
            } else {
                crate::ui_style::modal_outline_stroke(dark)
            };
            paint_layout_keycap(&key_painter, rect, key.rotation, fill, border);
            if !empty {
                draw_key_label(&key_painter, rect, &label, dark, key.rotation.to_radians());
            }
            let tooltip = if empty {
                empty_label.to_owned()
            } else if enabled {
                label
            } else {
                format!(
                    "{}\n{}",
                    label,
                    tr_picker(self.language, "key_picker.current_keyboard_unavailable")
                )
            };
            let response = response.on_hover_text(tooltip);
            if enabled && response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if enabled && response.clicked() {
                picked = Some(binding);
            }
        }
        if let Some(binding) = picked {
            self.assign_picker_binding(binding);
        }
    }
}

fn inactive_picker_entry_text(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_gray(55)
    } else {
        egui::Color32::from_gray(175)
    }
}

fn picker_keycap_fill(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(48, 48, 52)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

fn picker_keycap_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(239, 233, 232)
    } else {
        Color32::from_rgb(26, 26, 30)
    }
}

fn picker_keycap_secondary_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(130, 130, 145)
    } else {
        Color32::from_rgb(130, 130, 150)
    }
}

pub(super) fn apply_picker_button_visuals(ui: &mut egui::Ui) {
    let dark_mode = ui.visuals().dark_mode;
    let visuals = ui.visuals_mut();
    let key_fill = picker_keycap_fill(dark_mode);
    visuals.widgets.inactive.bg_fill = key_fill;
    visuals.widgets.inactive.weak_bg_fill = key_fill;
    let picker_hover_fill = crate::ui_style::hover_fill(dark_mode);
    visuals.widgets.hovered.bg_fill = picker_hover_fill;
    visuals.widgets.hovered.weak_bg_fill = picker_hover_fill;
    visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.active.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.open.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.open.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(6);
    if dark_mode {
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(54, 54, 58));
        visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(54, 54, 58));
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, crate::ui_style::accent());
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, crate::ui_style::accent());
    } else {
        visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(230, 230, 233));
        visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(230, 230, 233));
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, crate::ui_style::accent());
        visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, crate::ui_style::accent());
    }
}



/// Fit only overflowing legends to the keycap's inner width. Measure with the
/// actual font instead of estimating from character counts; short labels keep
/// their normal typography and no caption content is elided.
pub(super) fn picker_keycap_line_galley(
    ui: &egui::Ui,
    text: &str,
    font_size: f32,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let width = width.max(1.0);
    let mut font_size = font_size;
    let mut galley = ui.painter().layout_no_wrap(
        text.to_owned(), egui::FontId::proportional(font_size), color,
    );
    while galley.size().x > width {
        font_size *= (width / galley.size().x).min(0.98);
        galley = ui.painter().layout_no_wrap(
            text.to_owned(), egui::FontId::proportional(font_size), color,
        );
    }
    galley
}

pub(super) fn picker_keycap_button_in_rect(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let resp = ui.allocate_rect(rect, sense);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.replace('\n', " "))
    });
    let dark = ui.visuals().dark_mode;
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let stroke = crate::ui_style::modal_outline_stroke(dark);
    let fill = if active {
        crate::ui_style::accent()
    } else if pressed {
        if dark {
            Color32::from_rgb(56, 56, 59)
        } else {
            Color32::from_rgb(232, 232, 235)
        }
    } else if hovered {
        crate::ui_style::hover_fill(dark)
    } else {
        picker_keycap_fill(dark)
    };
    ui.painter()
        .rect(rect, 9.0, fill, stroke, egui::StrokeKind::Inside);

    let text_color = if active {
        Color32::WHITE
    } else if enabled {
        picker_keycap_text(dark)
    } else {
        crate::ui_style::muted_text(dark)
    };
    let label_scale = (rect.height() / 54.0).clamp(1.0, 1.22);
    let (top_size, bottom_size) = key_label_font_sizes(label);
    let top_size = top_size.map(|size| size * label_scale);
    let bottom_size = bottom_size * label_scale;
    let text_width = (rect.width() - 8.0 * label_scale).max(1.0);
    if let Some((top, bottom)) = label.split_once('\n') {
        let top_color = if active {
            text_color.gamma_multiply(0.75)
        } else if enabled {
            picker_keycap_secondary_text(dark)
        } else {
            crate::ui_style::muted_text(dark).gamma_multiply(0.75)
        };
        let top_galley = picker_keycap_line_galley(
            ui, top, top_size.unwrap_or(9.0), top_color, text_width,
        );
        let bottom_galley = picker_keycap_line_galley(
            ui, bottom, bottom_size, text_color, text_width,
        );
        ui.painter().galley(
            egui::pos2(
                rect.center().x - top_galley.size().x / 2.0,
                rect.center().y - 7.0 * label_scale - top_galley.size().y / 2.0,
            ),
            top_galley,
            top_color,
        );
        ui.painter().galley(
            egui::pos2(
                rect.center().x - bottom_galley.size().x / 2.0,
                rect.center().y + 6.0 * label_scale - bottom_galley.size().y / 2.0,
            ),
            bottom_galley,
            text_color,
        );
    } else {
        let galley = picker_keycap_line_galley(ui, label, bottom_size, text_color, text_width);
        ui.painter().galley(
            egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
    }
    paint_focus_ring(ui, &resp, 9.0);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(super) fn picker_keycap_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    active: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    picker_keycap_button_in_rect(ui, rect, label, enabled, active)
}

const KEY_PICKER_POPUP_WIDTH: f32 = 760.0;
const KEY_PICKER_POPUP_HEIGHT: f32 = 560.0;
const KEY_PICKER_SCROLL_HEIGHT: f32 = 430.0;
const KEY_PICKER_MAIN_WIDTH: f32 = 920.0;
const KEY_PICKER_MAIN_HEIGHT: f32 = 560.0;
const KEY_PICKER_MAIN_CONTENT_HEIGHT: f32 = 455.0;

pub(super) fn responsive_window_size(ctx: &egui::Context, base: Vec2, max: Vec2) -> Vec2 {
    let screen = ctx.content_rect().size();
    Vec2::new(
        base.x.max((screen.x * 0.82).min(max.x)),
        base.y.max((screen.y * 0.78).min(max.y)),
    )
}

pub(super) fn key_picker_main_size(ctx: &egui::Context) -> Vec2 {
    responsive_window_size(
        ctx,
        Vec2::new(KEY_PICKER_MAIN_WIDTH, KEY_PICKER_MAIN_HEIGHT),
        Vec2::new(1_260.0, 820.0),
    )
}

pub(super) fn key_picker_main_content_height(picker_size: Vec2) -> f32 {
    (picker_size.y - 105.0).clamp(KEY_PICKER_MAIN_CONTENT_HEIGHT, 700.0)
}

pub(super) fn responsive_picker_element_scale(ctx: &egui::Context) -> f32 {
    crate::ui_style::ResponsiveMetrics::from_ctx(ctx).scale
}

pub(super) fn responsive_picker_key_size(ctx: &egui::Context) -> Vec2 {
    Vec2::splat(54.0 * responsive_picker_element_scale(ctx))
}

pub(super) fn picker_scaled_size(ctx: &egui::Context, width: f32, height: f32) -> Vec2 {
    crate::ui_style::ResponsiveMetrics::from_ctx(ctx).size(width, height)
}

pub(super) fn picker_paint_centered_label(
    ui: &egui::Ui,
    rect: egui::Rect,
    label: &str,
    font_size: f32,
    color: Color32,
) {
    let lines: Vec<&str> = label.split('\n').collect();
    if lines.len() <= 1 {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(font_size),
            color,
        );
        return;
    }

    let line_h = font_size + 2.0;
    let total_h = line_h * lines.len() as f32;
    let start_y = rect.center().y - total_h * 0.5 + line_h * 0.5;
    for (idx, line) in lines.iter().enumerate() {
        ui.painter().text(
            egui::pos2(rect.center().x, start_y + idx as f32 * line_h),
            egui::Align2::CENTER_CENTER,
            *line,
            egui::FontId::proportional(font_size),
            color,
        );
    }
}

pub(super) fn picker_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    active: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if !label.is_empty() {
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.replace('\n', " "))
        });
    }
    let dark = ui.visuals().dark_mode;
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let fill = if active {
        crate::ui_style::accent()
    } else if pressed {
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
    ui.painter().rect(
        rect,
        9.0,
        fill,
        crate::ui_style::modal_outline_stroke(dark),
        egui::StrokeKind::Inside,
    );
    let color = if active {
        Color32::WHITE
    } else if enabled {
        ui.visuals().text_color()
    } else {
        crate::ui_style::muted_text(dark)
    };
    let label_scale = (size.y / 54.0).clamp(1.0, 1.22);
    picker_paint_centered_label(ui, rect, label, 12.0 * label_scale, color);
    paint_focus_ring(ui, &resp, 9.0);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(super) fn picker_choice_button(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: &str,
    active: bool,
) -> egui::Response {
    picker_button(
        ui,
        label,
        crate::ui_style::modal_small_button_size(84.0),
        true,
        active,
    )
    .on_hover_text(tooltip)
}

pub(super) fn picker_tab_width(label: &str) -> f32 {
    // Label estimate plus chip padding and the category glyph in front.
    (label.chars().count() as f32 * 7.0 + 24.0 + 20.0).clamp(64.0, 152.0)
}

pub(super) fn picker_tab_button(
    ui: &mut egui::Ui,
    style: TabStyle,
    label: &str,
    active: bool,
    panel_id: egui::Id,
) -> egui::Response {
    let size = Vec2::new(picker_tab_width(label), 30.0);
    let resp = picker_button(ui, "", size, true, active);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
    // Announced as a tab with a selected state, not as a toggle button.
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_role(egui::accesskit::Role::Tab);
        node.set_selected(active);
        node.set_controls(vec![panel_id.accesskit_id()]);
    });
    let rect = resp.rect;
    let (glyph_color, label_color) = if active {
        (Color32::WHITE, Color32::WHITE)
    } else {
        (
            style.tint(ui.visuals().dark_mode),
            ui.visuals().text_color(),
        )
    };
    let painter = ui.painter();
    let glyph_galley = painter.layout_no_wrap(
        style.glyph.to_owned(),
        egui::FontId::proportional(13.0),
        glyph_color,
    );
    let label_galley = painter.layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(12.0),
        label_color,
    );
    let gap = 6.0;
    let glyph_size = glyph_galley.size();
    let label_size = label_galley.size();
    let left = rect.center().x - (glyph_size.x + gap + label_size.x) * 0.5;
    painter.galley(
        egui::pos2(left, rect.center().y - glyph_size.y * 0.5),
        glyph_galley,
        glyph_color,
    );
    painter.galley(
        egui::pos2(
            left + glyph_size.x + gap,
            rect.center().y - label_size.y * 0.5,
        ),
        label_galley,
        label_color,
    );
    resp
}

/// Focus ring for keyboard navigation, drawn just outside the widget.
pub(super) fn paint_focus_ring(ui: &egui::Ui, resp: &egui::Response, corner_radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(2.0),
            corner_radius + 2.0,
            egui::Stroke::new(1.5_f32, crate::ui_style::accent()),
            egui::StrokeKind::Outside,
        );
    }
}

/// Screen-reader description of a widget, e.g. its tooltip text.
pub(super) fn set_accessible_description(ui: &egui::Ui, resp: &egui::Response, description: &str) {
    if description.is_empty() {
        return;
    }
    ui.ctx()
        .accesskit_node_builder(resp.id, |node| node.set_description(description));
}

/// Keycap of a picker row: the frame egui buttons get under
/// `apply_picker_button_visuals`, with the two-line caption painted on top.
pub(super) fn picker_keycap_row_button(
    ui: &mut egui::Ui,
    size: Vec2,
    row: &PickerRow,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row.accessible_name()));
    set_accessible_description(ui, &resp, &row.tooltip);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        ui.painter().rect(
            rect.expand(visuals.expansion),
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        KeycodePicker::paint_compact_picker_label(ui, &resp, &row.label);
        paint_focus_ring(ui, &resp, f32::from(visuals.corner_radius.nw));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(super) fn picker_slot_button(
    ui: &mut egui::Ui,
    id_text: &str,
    display_name: &str,
    active: bool,
    has_content: bool,
) -> egui::Response {
    let scale = responsive_picker_element_scale(ui.ctx());
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(48.0 * scale, 30.0 * scale), egui::Sense::click());
    resp.widget_info(|| {
        let name = if display_name != id_text {
            format!("{id_text} {display_name}")
        } else {
            id_text.to_owned()
        };
        egui::WidgetInfo::selected(egui::Role::Button, true, active, name)
    });
    let dark = ui.visuals().dark_mode;
    let hovered = resp.hovered();
    let fill = if active {
        crate::ui_style::accent()
    } else if hovered {
        crate::ui_style::hover_fill(dark)
    } else {
        crate::ui_style::surface_fill(dark)
    };
    ui.painter().rect(
        rect,
        8.0,
        fill,
        crate::ui_style::modal_outline_stroke(dark),
        egui::StrokeKind::Inside,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let text_color = if active {
        Color32::WHITE
    } else if has_content {
        ui.visuals().text_color()
    } else {
        inactive_picker_entry_text(dark)
    };
    if display_name != id_text {
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 9.0 * scale),
            egui::Align2::CENTER_CENTER,
            id_text,
            egui::FontId::proportional(10.5 * scale),
            text_color,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.bottom() - 8.5 * scale),
            egui::Align2::CENTER_CENTER,
            display_name,
            egui::FontId::proportional(10.5 * scale),
            text_color,
        );
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            id_text,
            egui::FontId::proportional(12.0 * scale),
            text_color,
        );
    }
    paint_focus_ring(ui, &resp, 8.0);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_width_fits_the_longest_catalog_labels() {
        // Longest current labels: "Универсальные" (ru), "Universal" (en).
        assert!(picker_tab_width("Универсальные") <= 152.0);
        assert!(picker_tab_width("RGB") >= 64.0);
    }
}
