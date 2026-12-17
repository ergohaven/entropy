use egui::{Color32, FontId, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::sync::atomic::{AtomicU32, Ordering};

const SETTINGS_KEYCAP_EDGE: f32 = 54.0;

const DEFAULT_ACCENT_RGB: u32 = (196 << 16) | (132 << 8) | 144;
static ACCENT_RGB: AtomicU32 = AtomicU32::new(DEFAULT_ACCENT_RGB);

pub fn set_accent(color: Color32) {
    let rgb = ((color.r() as u32) << 16) | ((color.g() as u32) << 8) | color.b() as u32;
    ACCENT_RGB.store(rgb, Ordering::Relaxed);
}

pub fn accent() -> Color32 {
    let rgb = ACCENT_RGB.load(Ordering::Relaxed);
    Color32::from_rgb(
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    )
}

pub fn popup_below_widget<R>(
    parent_ui: &Ui,
    popup_id: egui::Id,
    widget_response: &egui::Response,
    close_behavior: egui::PopupCloseBehavior,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    popup_below_widget_with_width(
        parent_ui,
        popup_id,
        widget_response,
        close_behavior,
        widget_response.rect.width(),
        add_contents,
    )
}

pub fn popup_below_widget_with_width<R>(
    _parent_ui: &Ui,
    popup_id: egui::Id,
    widget_response: &egui::Response,
    close_behavior: egui::PopupCloseBehavior,
    width: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let response = egui::Popup::from_response(widget_response)
        .layout(egui::Layout::top_down_justified(egui::Align::LEFT))
        .open_memory(None)
        .close_behavior(close_behavior)
        .id(popup_id)
        .align(egui::RectAlign::BOTTOM_START)
        .width(width)
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui)
        })?;
    Some(response.inner)
}

pub(crate) struct SettingsPaletteOption {
    pub(crate) label: String,
    pub(crate) color: Color32,
    pub(crate) off: bool,
}

pub(crate) fn settings_palette_swatch_size(scale: f32) -> Vec2 {
    egui::vec2(64.0 * scale, 34.0 * scale)
}

/// A compact swatch and a grid in the caller's option order. The returned
/// index is the position in that list, not a global palette index.
pub(crate) fn settings_palette_picker(
    ui: &mut Ui,
    popup_id: egui::Id,
    scale: f32,
    selected: usize,
    options: &[SettingsPaletteOption],
) -> Option<usize> {
    let current = options.get(selected)?;
    let dark = ui.visuals().dark_mode;
    let popup_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let (rect, response) =
        ui.allocate_exact_size(settings_palette_swatch_size(scale), Sense::click());
    if response.clicked() {
        egui::Popup::toggle_id(ui.ctx(), popup_id);
    }
    let border = if popup_open || response.has_focus() {
        accent()
    } else if dark {
        Color32::from_gray(95)
    } else {
        Color32::from_gray(185)
    };
    ui.painter().rect(
        rect,
        9.0,
        surface_fill(dark),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    paint_settings_palette_color(
        ui,
        rect,
        current,
        5.0 * scale,
        6.0,
        Stroke::new(1.0, border.gamma_multiply(0.85)),
        10.0 * scale,
    );
    settings_palette_accessible_response(&response, current);

    const COLS: usize = 5;
    let cell = 28.0 * scale;
    let gap = 6.0 * scale;
    let cols = COLS.min(options.len());
    let width = cell * cols as f32 + gap * cols.saturating_sub(1) as f32;
    ui.style_mut().visuals.window_stroke = modal_outline_stroke(dark);
    ui.style_mut().visuals.window_fill = surface_fill(dark);
    let picked = popup_below_widget_with_width(
        ui,
        popup_id,
        &response,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        width,
        |ui| {
            let mut picked = None;
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for (row, entries) in options.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    for (col, entry) in entries.iter().enumerate() {
                        let index = row * cols + col;
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                        let outlined = index == selected || response.has_focus();
                        let stroke = if outlined {
                            Stroke::new(1.6, accent())
                        } else {
                            modal_outline_stroke(dark)
                        };
                        ui.painter().rect(
                            rect,
                            7.0,
                            surface_fill(dark),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        paint_settings_palette_color(
                            ui,
                            rect,
                            entry,
                            4.5 * scale,
                            5.0,
                            Stroke::NONE,
                            8.0 * scale,
                        );
                        settings_palette_accessible_response(&response, entry);
                        if response.clicked() {
                            picked = Some(index);
                        }
                    }
                });
            }
            picked
        },
    )
    .flatten();
    if picked.is_some() {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }
    picked
}

fn settings_palette_accessible_response(response: &egui::Response, entry: &SettingsPaletteOption) {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &entry.label));
    response
        .clone()
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&entry.label);
}

fn paint_settings_palette_color(
    ui: &Ui,
    rect: Rect,
    entry: &SettingsPaletteOption,
    inset: f32,
    radius: f32,
    stroke: Stroke,
    mark_inset: f32,
) {
    ui.painter().rect(
        rect.shrink(inset),
        radius,
        entry.color,
        stroke,
        egui::StrokeKind::Inside,
    );
    if entry.off {
        ui.painter().line_segment(
            [
                rect.left_top() + Vec2::splat(mark_inset),
                rect.right_bottom() - Vec2::splat(mark_inset),
            ],
            Stroke::new(1.2, muted_text(ui.visuals().dark_mode)),
        );
    }
}

/// Keep a hover submenu open while the pointer crosses the small gap between menus.
pub fn pointer_over_submenu_bridge(
    pointer: Option<egui::Pos2>,
    row_rect: Option<egui::Rect>,
    submenu_rect: Option<egui::Rect>,
) -> bool {
    let (Some(pointer), Some(row_rect), Some(submenu_rect)) = (pointer, row_rect, submenu_rect)
    else {
        return false;
    };
    let connector = if submenu_rect.left() >= row_rect.right() {
        egui::Rect::from_min_max(
            egui::pos2(row_rect.right() - 1.0, row_rect.top() - 3.0),
            egui::pos2(submenu_rect.left() + 1.0, row_rect.bottom() + 3.0),
        )
    } else {
        egui::Rect::from_min_max(
            egui::pos2(submenu_rect.right() - 1.0, row_rect.top() - 3.0),
            egui::pos2(row_rect.left() + 1.0, row_rect.bottom() + 3.0),
        )
    };
    row_rect.expand(3.0).contains(pointer)
        || submenu_rect.expand(3.0).contains(pointer)
        || connector.contains(pointer)
}

pub fn panel_fill(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(30, 30, 30)
    } else {
        Color32::from_rgb(245, 245, 245)
    }
}

pub fn window_fill(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(37, 37, 38)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

pub fn surface_fill(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(45, 45, 48)
    } else {
        Color32::from_rgb(255, 255, 255)
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix_channel = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(
        mix_channel(a.r(), b.r()),
        mix_channel(a.g(), b.g()),
        mix_channel(a.b(), b.b()),
    )
}

pub fn hover_fill(dark: bool) -> Color32 {
    hover_fill_for_accent(dark, accent())
}

/// Hover fill as it looks with the given accent color. Lets checks cover
/// every accent without touching the global accent.
pub fn hover_fill_for_accent(dark: bool, accent: Color32) -> Color32 {
    if dark {
        mix(Color32::from_rgb(45, 45, 48), accent, 0.22)
    } else {
        mix(Color32::from_rgb(255, 255, 255), accent, 0.16)
    }
}

pub fn border_color(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(54, 54, 58)
    } else {
        Color32::from_rgb(236, 236, 238)
    }
}

pub fn muted_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(150)
    } else {
        Color32::from_gray(120)
    }
}

pub const BATTERY_ICON_WIDTH: f32 = 16.0;

pub fn paint_battery_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    percent: u8,
    usb_powered: bool,
    color: Color32,
) {
    let body = egui::Rect::from_min_size(
        egui::pos2(center.x - BATTERY_ICON_WIDTH * 0.5, center.y - 4.5),
        Vec2::new(14.0, 9.0),
    );
    painter.rect_stroke(
        body,
        2.0,
        Stroke::new(1.0_f32, color),
        egui::StrokeKind::Inside,
    );

    let terminal = egui::Rect::from_min_max(
        egui::pos2(body.right(), center.y - 2.5),
        egui::pos2(body.right() + 2.0, center.y + 2.5),
    );
    painter.rect_filled(terminal, 1.0, color);

    if usb_powered {
        let x = body.center().x;
        let y = center.y;
        painter.add(egui::Shape::line(
            vec![egui::pos2(x + 1.2, y - 2.8), egui::pos2(x - 1.4, y),
                 egui::pos2(x + 1.4, y), egui::pos2(x - 1.2, y + 2.8)],
            Stroke::new(1.0, color),
        ));
        return;
    }

    let fill_bounds = body.shrink(2.0);
    let fill_width = fill_bounds.width() * f32::from(percent.min(100)) / 100.0;
    if fill_width > 0.0 {
        painter.rect_filled(
            egui::Rect::from_min_max(
                fill_bounds.min,
                egui::pos2(fill_bounds.left() + fill_width, fill_bounds.bottom()),
            ),
            0.8,
            color,
        );
    }
}

pub fn modal_outline_stroke(dark: bool) -> Stroke {
    if dark {
        Stroke::new(1.0_f32, Color32::from_rgb(54, 54, 58))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(230, 230, 233))
    }
}

pub fn allocate_ui_at_rect<R>(
    ui: &mut Ui,
    rect: egui::Rect,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add_contents)
}

#[derive(Debug, Clone, Copy)]
pub struct ResponsiveMetrics {
    pub scale: f32,
}

impl ResponsiveMetrics {
    pub fn from_ctx(ctx: &egui::Context) -> Self {
        let native_scale = ctx
            .native_pixels_per_point()
            .unwrap_or_else(|| ctx.pixels_per_point() / ctx.zoom_factor().max(0.1))
            .max(1.0);
        let short_side = ctx.content_rect().width().min(ctx.content_rect().height()) * native_scale;
        let t = ((short_side - 1_500.0) / (2_160.0 - 1_500.0)).clamp(0.0, 1.0);
        Self {
            scale: 1.0 + 0.12 * t,
        }
    }

    pub fn value(self, base: f32) -> f32 {
        base * self.scale
    }

    pub fn size(self, width: f32, height: f32) -> Vec2 {
        Vec2::new(self.value(width), self.value(height))
    }

    pub fn settings_content_width(self) -> f32 {
        self.value(470.0)
    }

    pub fn settings_row_content_width(self) -> f32 {
        self.value(452.0)
    }

    pub fn settings_page_content_width(self, window_width: f32) -> f32 {
        (window_width * 0.64).clamp(self.settings_content_width(), self.value(720.0))
    }

    pub fn settings_row_content_width_for(self, viewport_width: f32) -> f32 {
        (viewport_width - (self.settings_content_width() - self.settings_row_content_width())).max(0.0)
    }

    pub fn settings_row_height(self) -> f32 {
        self.value(54.0)
    }

    pub fn settings_keycap_size(self) -> Vec2 {
        self.size(SETTINGS_KEYCAP_EDGE, SETTINGS_KEYCAP_EDGE)
    }

    pub fn settings_keycap_row_height(self) -> f32 {
        self.settings_row_height()
            .max(self.settings_keycap_size().y + self.value(8.0))
    }

    pub fn settings_control_width(self) -> f32 {
        self.value(168.0)
    }

    pub fn settings_control_height(self) -> f32 {
        self.value(32.0)
    }

    pub fn settings_control_font_size(self) -> f32 {
        self.value(12.5)
    }
}

/// Width of a full settings-page list. Keep the compact metrics available for
/// dialogs/previews; only the gap between the label and fixed-size action grows.
/// Derive the target once from the logical window width so nested page wrappers
/// cannot apply the proportion repeatedly, then clamp to the real parent column.
pub fn settings_page_list_width(ui: &Ui) -> f32 {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    metrics.settings_page_content_width(ui.ctx().content_rect().width())
        .min(ui.available_width())
        .max(0.0)
}

pub fn modern_button(ui: &mut Ui, label: &str, size: Vec2, enabled: bool) -> egui::Response {
    modern_button_with_font(ui, label, size, 12.5, enabled)
}

/// Shared frame for standard keycaps, including paint-only demonstrations.
pub(crate) fn paint_modern_keycap_frame(
    painter: &egui::Painter,
    rect: Rect,
    fill: Color32,
    stroke: Stroke,
) {
    painter.rect(rect, 9.0, fill, stroke, egui::StrokeKind::Inside);
}

/// Standard assignment keycap for settings editors. Layout's physical keys
/// and the picker grids have their own geometry.
pub fn modern_keycap_button(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let size = ResponsiveMetrics::from_ctx(ui.ctx()).settings_keycap_size();
    let enabled = enabled && ui.is_enabled();
    let dark = ui.visuals().dark_mode;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let active = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();
    let fill = if active {
        if dark {
            Color32::from_rgb(56, 56, 59)
        } else {
            Color32::from_rgb(232, 232, 235)
        }
    } else if hovered {
        hover_fill(dark)
    } else {
        surface_fill(dark)
    };
    paint_modern_keycap_frame(ui.painter(), rect, fill, modal_outline_stroke(dark));
    paint_settings_keycap_legend(ui, rect, label, button_text_color(dark, enabled));
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A settings keycap with the same geometry and legend, but no assignment action.
pub(crate) fn settings_keycap_preview(ui: &mut Ui, label: &str, highlighted: bool) {
    let size = ResponsiveMetrics::from_ctx(ui.ctx()).settings_keycap_size();
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    let dark = ui.visuals().dark_mode;
    let (stroke, text) = if highlighted {
        (Stroke::new(1.0, accent()), accent())
    } else {
        (modal_outline_stroke(dark), button_text_color(dark, true))
    };
    paint_modern_keycap_frame(ui.painter(), rect, surface_fill(dark), stroke);
    paint_settings_keycap_legend(ui, rect, label, text);
}

fn paint_settings_keycap_legend(ui: &Ui, rect: Rect, label: &str, text_color: Color32) {
    let label_scale = (rect.height() / SETTINGS_KEYCAP_EDGE).clamp(0.88, 1.22);
    let (top_size, bottom_size) = crate::keycode::key_label_font_sizes(label);
    if let Some((top, bottom)) = label.split_once('\n') {
        let top_color = text_color.gamma_multiply(0.75);
        let top_galley = ui.painter().layout_no_wrap(
            top.to_owned(),
            egui::FontId::proportional(top_size.unwrap_or(9.0) * label_scale),
            top_color,
        );
        let bottom_galley = ui.painter().layout_no_wrap(
            bottom.to_owned(),
            egui::FontId::proportional(bottom_size * label_scale),
            text_color,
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
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(bottom_size * label_scale),
            text_color,
        );
    }
}

#[allow(dead_code)]
pub fn settings_segmented_control(
    ui: &mut Ui,
    id_source: impl egui::AsIdSalt,
    labels: &[String],
    selected: usize,
    size: Vec2,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }

    let dark = ui.visuals().dark_mode;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let segment_width = rect.width() / labels.len() as f32;
    let base_id = ui.scope_id().with(id_source);
    let mut picked = None;

    ui.painter().rect(
        rect,
        10.0,
        if dark {
            Color32::from_rgb(38, 38, 41)
        } else {
            Color32::from_rgb(248, 248, 249)
        },
        modal_outline_stroke(dark),
        egui::StrokeKind::Inside,
    );

    for (idx, label) in labels.iter().enumerate() {
        let left = rect.left() + idx as f32 * segment_width;
        let right = if idx + 1 == labels.len() {
            rect.right()
        } else {
            left + segment_width
        };
        let segment_rect = egui::Rect::from_min_max(
            egui::pos2(left, rect.top()),
            egui::pos2(right, rect.bottom()),
        );
        let resp = ui.interact(segment_rect, base_id.with(idx), Sense::click());
        let is_selected = idx == selected.min(labels.len() - 1);
        let fill = if is_selected {
            if dark {
                Color32::from_rgb(58, 58, 62)
            } else {
                Color32::from_rgb(235, 235, 238)
            }
        } else if resp.hovered() {
            hover_fill(dark)
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            let rounding = if idx == 0 && idx + 1 == labels.len() {
                9.0
            } else if idx == 0 || idx + 1 == labels.len() {
                8.0
            } else {
                4.0
            };
            ui.painter()
                .rect_filled(segment_rect.shrink(2.0), rounding, fill);
        }
        if idx > 0 {
            let x = segment_rect.left();
            ui.painter().line_segment(
                [
                    egui::pos2(x, rect.top() + 7.0),
                    egui::pos2(x, rect.bottom() - 7.0),
                ],
                Stroke::new(1.0_f32, border_color(dark).gamma_multiply(0.75)),
            );
        }
        let text_color = if is_selected {
            ui.visuals().text_color()
        } else {
            muted_text(dark)
        };
        let text_rect = segment_rect.shrink2(Vec2::new(8.0, 0.0));
        let mut font_size = 12.5_f32;
        let mut galley =
            ui.painter()
                .layout_no_wrap(label.clone(), FontId::proportional(font_size), text_color);
        while galley.size().x > text_rect.width() && font_size > 8.5 {
            font_size -= 0.5;
            galley = ui.painter().layout_no_wrap(
                label.clone(),
                FontId::proportional(font_size),
                text_color,
            );
        }
        ui.painter().with_clip_rect(text_rect).galley(
            egui::pos2(
                text_rect.center().x - galley.size().x * 0.5,
                text_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            text_color,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !is_selected {
            picked = Some(idx);
        }
    }

    picked
}

/// Keep disabled controls distinct even when the surrounding text style is muted.
fn button_text_color(dark: bool, enabled: bool) -> Color32 {
    Color32::from_gray(match (dark, enabled) {
        (true, true) => 230,
        (true, false) => 100,
        (false, true) => 45,
        (false, false) => 165,
    })
}

pub fn modern_progress_button(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    progress: Option<f32>,
) -> egui::Response {
    modern_button_impl(
        ui,
        label,
        size,
        12.5,
        enabled,
        progress,
        ModernButtonStyle::Filled,
    )
}

pub fn modern_button_with_font(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    font_size: f32,
    enabled: bool,
) -> egui::Response {
    modern_button_impl(
        ui,
        label,
        size,
        font_size,
        enabled,
        None,
        ModernButtonStyle::Filled,
    )
}

/// Content-sized controls never expand merely because the parent row is wide.
/// Measure the displayed (possibly multiline) caption with the actual font.
pub fn modern_content_button_size(
    ui: &Ui,
    label: &str,
    height: f32,
    font_size: f32,
    min_width: f32,
    max_width: f32,
) -> Vec2 {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let caption = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(font_size),
        ui.visuals().text_color(),
    );
    egui::vec2(
        (caption.size().x + metrics.value(20.0))
            .max(min_width)
            .min(max_width.max(0.0)),
        height,
    )
}

/// Match a left-aligned horizontal_wrapped toolbar without shrinking fonts.
/// Use this height when reserving its fixed footer before rendering the list.
pub fn modern_button_row_height(sizes: &[Vec2], width: f32, gap: Vec2) -> f32 {
    let mut height = 0.0_f32;
    let mut line_width = 0.0_f32;
    let mut line_height = 0.0_f32;
    for size in sizes {
        if line_height > 0.0 && line_width + gap.x + size.x > width {
            height += line_height + gap.y;
            line_width = 0.0;
            line_height = 0.0;
        }
        if line_height > 0.0 {
            line_width += gap.x;
        }
        line_width += size.x;
        line_height = line_height.max(size.y);
    }
    height + line_height
}

/// Quiet secondary action: keep the full hit target and a permanently visible
/// caption; show the surface only on hover, press or keyboard focus.
pub fn modern_quiet_button_with_font(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    font_size: f32,
    enabled: bool,
) -> egui::Response {
    modern_button_impl(
        ui,
        label,
        size,
        font_size,
        enabled,
        None,
        ModernButtonStyle::Quiet,
    )
}

/// Shared reorder/remove action styling for list rows. Keep the existing hit
/// target; only show a surface on interaction, as in the macro sequence.
pub fn modern_row_action_button(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
) -> egui::Response {
    let font_size = ResponsiveMetrics::from_ctx(ui.ctx()).settings_control_font_size();
    modern_quiet_button_with_font(ui, label, size, font_size, enabled)
}

#[derive(Clone, Copy)]
enum ModernButtonStyle {
    Filled,
    Primary { surface_width: f32 },
    Quiet,
}

/// Paint a compact primary surface inside a stable, independently sized hit target.
pub fn modern_primary_button_with_font(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    surface_width: f32,
    font_size: f32,
    enabled: bool,
) -> egui::Response {
    modern_button_impl(
        ui,
        label,
        size,
        font_size,
        enabled,
        None,
        ModernButtonStyle::Primary { surface_width },
    )
}

fn modern_button_impl(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    font_size: f32,
    enabled: bool,
    progress: Option<f32>,
    style: ModernButtonStyle,
) -> egui::Response {
    let enabled = enabled && ui.is_enabled() && progress.is_none();
    let dark = ui.visuals().dark_mode;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let active = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();
    let quiet = matches!(style, ModernButtonStyle::Quiet);
    let focused = enabled && resp.has_focus();
    let (surface, primary) = match style {
        ModernButtonStyle::Primary { surface_width } => (
            Rect::from_center_size(
                rect.center(),
                Vec2::new(surface_width.clamp(0.0, rect.width()), rect.height()),
            ),
            enabled,
        ),
        _ => (rect, false),
    };
    let fill = if primary {
        // Keep normal theme text on a tinted surface, including custom accents.
        let weight = if active {
            0.24
        } else if hovered || focused {
            0.19
        } else {
            0.12
        };
        mix(surface_fill(dark), accent(), weight)
    } else if active {
        if dark {
            Color32::from_rgb(56, 56, 59)
        } else {
            Color32::from_rgb(232, 232, 235)
        }
    } else if hovered || (quiet && focused) {
        hover_fill(dark)
    } else if quiet {
        Color32::TRANSPARENT
    } else {
        surface_fill(dark)
    };
    ui.painter().rect(
        surface,
        9.0,
        fill,
        if primary {
            Stroke::new(
                if focused { 2.0 } else { 1.0 },
                mix(
                    border_color(dark),
                    accent(),
                    if focused || hovered { 0.88 } else { 0.53 },
                ),
            )
        } else if quiet && !focused {
            Stroke::NONE
        } else {
            modal_outline_stroke(dark)
        },
        egui::StrokeKind::Inside,
    );
    if let Some(progress) = progress {
        let fraction = progress.clamp(0.0, 1.0);
        let clip = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.left() + rect.width() * fraction, rect.bottom()),
        );
        ui.painter()
            .with_clip_rect(clip.intersect(ui.clip_rect()))
            .rect_filled(
                rect.shrink(1.0),
                8.0,
                accent().gamma_multiply(if dark { 0.42 } else { 0.25 }),
            );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    let text_color = button_text_color(dark, enabled || progress.is_some());
    let text_rect = surface.shrink2(Vec2::new(6.0, 2.0));
    let mut fitted_font_size = font_size;
    let mut galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(fitted_font_size),
        text_color,
    );
    while galley.size().x > text_rect.width() && fitted_font_size > 8.5 {
        fitted_font_size -= 0.5;
        galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::proportional(fitted_font_size),
            text_color,
        );
    }
    ui.painter().with_clip_rect(text_rect).galley(
        egui::pos2(
            text_rect.center().x - galley.size().x * 0.5,
            text_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn modern_text_field_sized(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    width: f32,
    height: f32,
    hint: &str,
    char_limit: usize,
    horizontal_align: egui::Align,
) -> egui::Response {
    let font_size = 12.5 * (height / 32.0).clamp(1.0, 1.3);
    modern_text_field_impl(
        ui,
        id,
        text,
        width,
        height,
        font_size,
        hint,
        char_limit,
        horizontal_align,
        true,
    )
}

pub fn modern_text_preview_field_sized(
    ui: &mut Ui,
    id: egui::Id,
    text: &str,
    width: f32,
    height: f32,
    hint: &str,
) -> egui::Response {
    let field = paint_modern_text_field_frame(ui, id, width, height, true);
    let inner = field.shrink2(Vec2::new(10.0, 0.0));
    let display = if text.is_empty() { hint } else { text }.replace(['\r', '\n'], " ");
    let font_size = 12.5 * (height / 32.0).clamp(1.0, 1.3);
    let color = if text.is_empty() {
        muted_text(ui.visuals().dark_mode)
    } else {
        ui.visuals().text_color()
    };
    allocate_ui_at_rect(ui, inner, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(inner));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_sized(
                inner.size(),
                egui::Label::new(RichText::new(display).size(font_size).color(color))
                    .truncate()
                    .halign(egui::Align::Min)
                    .selectable(false),
            );
        });
    });
    ui.advance_cursor_after_rect(field);
    let response = ui.interact(field, id.with("preview_click"), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

pub fn modern_multiline_text_field_sized(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    size: Vec2,
    hint: &str,
    char_limit: usize,
) -> egui::Response {
    modern_multiline_text_field_impl(ui, id, text, size, hint, char_limit, None, false)
        .response.response
}

/// Multiline editor with the standard editable text-field surface.
pub fn modern_multiline_text_input_sized(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    size: Vec2,
    hint: &str,
    char_limit: usize,
) -> egui::Response {
    modern_multiline_text_field_impl(ui, id, text, size, hint, char_limit, None, true)
        .response.response
}

pub fn modern_multiline_text_field_sized_with_layouter(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    size: Vec2,
    hint: &str,
    char_limit: usize,
    layouter: &mut dyn FnMut(&Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley>,
) -> egui::widgets::text_edit::TextEditOutput {
    modern_multiline_text_field_impl(ui, id, text, size, hint, char_limit, Some(layouter), false)
}

#[allow(clippy::too_many_arguments)]
fn modern_multiline_text_field_impl(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    size: Vec2,
    hint: &str,
    char_limit: usize,
    layouter: Option<&mut dyn FnMut(&Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley>>,
    editable_surface: bool,
) -> egui::widgets::text_edit::TextEditOutput {
    // One frame, padding and scrolling owner for plain and rich multiline text.
    let rect = paint_modern_text_field_frame_with_fill(
        ui,
        id,
        size.x,
        size.y,
        true,
        Some(if editable_surface {
            surface_fill(ui.visuals().dark_mode)
        } else {
            Color32::TRANSPARENT
        }),
    );
    let inner_size = (size - Vec2::new(20.0, 20.0)).max(Vec2::new(1.0, 1.0));
    let inner_rect = rect.shrink2(Vec2::splat(10.0));
    let output = allocate_ui_at_rect(ui, inner_rect, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(inner_rect));
        egui::ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .max_height(inner_size.y)
            .show(ui, |ui| {
                let mut editor = egui::TextEdit::multiline(text)
                    .id(id)
                    .desired_width(inner_size.x)
                    .min_size(inner_size)
                    .hint_text(hint)
                    .font(FontId::proportional(13.0))
                    .char_limit(char_limit)
                    .frame(egui::Frame::NONE);
                if let Some(layouter) = layouter {
                    editor = editor.layouter(layouter);
                }
                editor.show(ui)
            }).inner
    }).inner;
    if output.response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    output
}

pub fn modern_text_field_interactive(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    width: f32,
    hint: &str,
    char_limit: usize,
    horizontal_align: egui::Align,
    interactive: bool,
) -> egui::Response {
    modern_text_field_impl(
        ui,
        id,
        text,
        width,
        32.0,
        12.5,
        hint,
        char_limit,
        horizontal_align,
        interactive,
    )
}

fn modern_text_field_impl(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    width: f32,
    height: f32,
    font_size: f32,
    hint: &str,
    char_limit: usize,
    horizontal_align: egui::Align,
    interactive: bool,
) -> egui::Response {
    let field_rect = paint_modern_text_field_frame(ui, id, width, height, interactive);

    let resp = allocate_ui_at_rect(ui, field_rect.shrink2(Vec2::new(10.0, 0.0)), |ui| {
        ui.add_sized(
            [width - 20.0, height],
            egui::TextEdit::singleline(text)
                .id(id)
                .desired_width(width - 20.0)
                .hint_text(hint)
                .font(FontId::proportional(font_size))
                .char_limit(char_limit)
                .frame(egui::Frame::NONE)
                .interactive(interactive)
                .align(egui::Align2([horizontal_align, egui::Align::Center])),
        )
    })
    .inner;
    // The inner text UI must not retreat the parent's cursor inside the
    // painted frame: adjacent suffixes/actions start after the outer border.
    ui.advance_cursor_after_rect(field_rect);
    if resp.hovered() && interactive {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    resp
}

#[allow(clippy::too_many_arguments)]
pub fn modern_text_field_sized_with_layouter(
    ui: &mut Ui,
    id: egui::Id,
    text: &mut String,
    width: f32,
    height: f32,
    hint: &str,
    char_limit: usize,
    horizontal_align: egui::Align,
    interactive: bool,
    layouter: &mut dyn FnMut(&Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley>,
) -> egui::widgets::text_edit::TextEditOutput {
    let font_size = 12.5 * (height / 32.0).clamp(1.0, 1.3);
    let field_rect = paint_modern_text_field_frame(ui, id, width, height, true);
    let inner_size = Vec2::new(width - 20.0, height);
    let inner_rect = field_rect.shrink2(Vec2::new(10.0, 0.0));
    let output = allocate_ui_at_rect(ui, inner_rect, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(inner_rect));
        egui::TextEdit::singleline(text)
            .id(id)
            .desired_width(inner_size.x)
            .min_size(inner_size)
            .hint_text(hint)
            .font(FontId::proportional(font_size))
            .char_limit(char_limit)
            .frame(egui::Frame::NONE)
            .interactive(interactive)
            .align(egui::Align2([horizontal_align, egui::Align::Center]))
            .layouter(layouter)
            .show(ui)
    })
    .inner;
    if output.response.hovered() && interactive {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    output
}

fn paint_modern_text_field_frame(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    height: f32,
    interactive: bool,
) -> egui::Rect {
    paint_modern_text_field_frame_with_fill(ui, id, width, height, interactive, None)
}

fn paint_modern_text_field_frame_with_fill(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    height: f32,
    interactive: bool,
    fill_override: Option<Color32>,
) -> egui::Rect {
    let dark = ui.visuals().dark_mode;
    let field_size = Vec2::new(width, height);
    let (field_rect, _) = ui.allocate_exact_size(field_size, Sense::hover());
    let field_hovered = ui.input(|i| {
        i.pointer
            .hover_pos()
            .map(|pos| field_rect.contains(pos))
            .unwrap_or(false)
    });
    let field_focused = ui.memory(|m| m.has_focus(id));
    let field_fill = if interactive && field_focused {
        if dark {
            Color32::from_rgb(52, 52, 55)
        } else {
            Color32::from_rgb(244, 244, 246)
        }
    } else if interactive && field_hovered {
        hover_fill(dark)
    } else {
        surface_fill(dark)
    };
    ui.painter().rect(
        field_rect,
        9.0,
        fill_override.unwrap_or(field_fill),
        modal_outline_stroke(dark),
        egui::StrokeKind::Inside,
    );
    field_rect
}

pub fn modern_dropdown_button(
    ui: &mut Ui,
    id: egui::Id,
    selected_text: &str,
    text_color: Color32,
    width: f32,
) -> egui::Response {
    modern_dropdown_button_sized(ui, id, selected_text, text_color, width, 32.0, 12.5)
}

pub fn modern_dropdown_button_sized(
    ui: &mut Ui,
    id: egui::Id,
    selected_text: &str,
    text_color: Color32,
    width: f32,
    height: f32,
    font_size: f32,
) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let dropdown_open = egui::Popup::is_id_open(ui.ctx(), id);
    let (dropdown_rect, dropdown_resp) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if dropdown_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if dropdown_resp.clicked() {
        egui::Popup::toggle_id(ui.ctx(), id);
    }

    let dropdown_fill = if dropdown_open || dropdown_resp.hovered() {
        hover_fill(dark)
    } else {
        surface_fill(dark)
    };
    ui.painter().rect(
        dropdown_rect,
        9.0,
        dropdown_fill,
        modal_outline_stroke(dark),
        egui::StrokeKind::Inside,
    );
    let chevron_x = dropdown_rect.right() - 15.0;
    let text_clip = egui::Rect::from_min_max(
        egui::pos2(dropdown_rect.left() + 8.0, dropdown_rect.top()),
        egui::pos2(chevron_x - 9.0, dropdown_rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).text(
        egui::pos2(dropdown_rect.left() + 12.0, dropdown_rect.center().y),
        egui::Align2::LEFT_CENTER,
        selected_text,
        FontId::proportional(font_size),
        text_color,
    );
    paint_dropdown_chevron(
        ui.painter(),
        egui::pos2(chevron_x, dropdown_rect.center().y + 1.0),
        muted_text(dark),
    );
    dropdown_resp
}

pub fn paint_dropdown_chevron(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    painter.line_segment(
        [
            egui::pos2(center.x - 4.5, center.y - 2.0),
            egui::pos2(center.x, center.y + 2.5),
        ],
        Stroke::new(1.4_f32, color),
    );
    painter.line_segment(
        [
            egui::pos2(center.x, center.y + 2.5),
            egui::pos2(center.x + 4.5, center.y - 2.0),
        ],
        Stroke::new(1.4_f32, color),
    );
}

pub fn modern_dropdown_select_sized(
    ui: &mut Ui,
    id: egui::Id,
    labels: &[String],
    selected: usize,
    width: f32,
    height: f32,
    font_size: f32,
) -> (egui::Response, Option<usize>) {
    let selected_text = labels.get(selected).map(String::as_str).unwrap_or("");
    let dropdown_resp = modern_dropdown_button_sized(
        ui,
        id,
        selected_text,
        ui.visuals().text_color(),
        width,
        height,
        font_size,
    );
    let picked =
        modern_dropdown_popup_options(ui, id, &dropdown_resp, labels, selected, width, font_size);
    (dropdown_resp, picked)
}

/// Render the standard compact dropdown list under an existing custom trigger.
pub fn modern_dropdown_popup_options(
    ui: &mut Ui,
    id: egui::Id,
    trigger: &egui::Response,
    labels: &[String],
    selected: usize,
    min_width: f32,
    font_size: f32,
) -> Option<usize> {
    modern_dropdown_popup_options_with_max_height(
        ui, id, trigger, labels, selected, min_width, font_size, 142.0,
    )
}

/// Render the compact dropdown list with a caller-specific scroll viewport height.
pub fn modern_dropdown_popup_options_with_max_height(
    ui: &mut Ui,
    id: egui::Id,
    trigger: &egui::Response,
    labels: &[String],
    selected: usize,
    min_width: f32,
    font_size: f32,
    viewport_max_height: f32,
) -> Option<usize> {
    let option_font = FontId::proportional(font_size);
    let longest_label_width = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(
                    label.clone(),
                    option_font.clone(),
                    ui.visuals().text_color(),
                )
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let popup_width = (longest_label_width + 24.0)
        .max(min_width)
        .min((ui.ctx().content_rect().width() - 24.0).max(min_width));
    let mut picked = None;
    popup_below_widget_with_width(
        ui,
        id,
        trigger,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        popup_width,
        |ui| {
            ui.set_min_width(popup_width);
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            let option_height = 28.0;
            let max_height = (labels.len() as f32 * (option_height + 2.0))
                .min(viewport_max_height)
                .max(option_height);
            egui::ScrollArea::vertical()
                .id_salt(("modern_dropdown_select_scroll", id))
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (idx, label) in labels.iter().enumerate() {
                        let option_resp = modern_dropdown_option_row(
                            ui,
                            label,
                            popup_width,
                            &option_font,
                            idx == selected,
                            false,
                        );
                        if option_resp.clicked() {
                            picked = Some(idx);
                            egui::Popup::close_all(ui.ctx());
                        }
                    }
                });
        },
    );
    picked
}

fn modern_dropdown_option_row(
    ui: &mut Ui,
    label: &str,
    width: f32,
    font: &FontId,
    selected: bool,
    submenu: bool,
) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if selected {
        if dark {
            Color32::from_rgb(58, 58, 61)
        } else {
            Color32::from_rgb(236, 236, 238)
        }
    } else if response.hovered() {
        hover_fill(dark)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        if selected {
            ui.visuals().text_color()
        } else {
            muted_text(dark)
        },
    );
    if submenu {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(18.0),
            if selected || response.hovered() {
                accent()
            } else {
                muted_text(dark)
            },
        );
    }
    response
}

/// Compact category menu with hover submenus, using the same rows as flat dropdowns.
pub fn modern_dropdown_grouped_options(
    ui: &mut Ui,
    id: egui::Id,
    trigger: &egui::Response,
    default: &(String, String),
    groups: &[(String, Vec<(String, String)>)],
    selected_id: &str,
    min_width: f32,
    font_size: f32,
) -> Option<String> {
    modern_dropdown_grouped_options_with_action(
        ui,
        id,
        trigger,
        default,
        groups,
        selected_id,
        min_width,
        font_size,
        None,
    )
    .and_then(|choice| match choice {
        GroupedDropdownChoice::Item(id) => Some(id),
        GroupedDropdownChoice::Action => None,
    })
}

pub enum GroupedDropdownChoice {
    Item(String),
    Action,
}

/// Grouped menu with an optional fixed action below the category rows.
pub fn modern_dropdown_grouped_options_with_action(
    ui: &mut Ui,
    id: egui::Id,
    trigger: &egui::Response,
    default: &(String, String),
    groups: &[(String, Vec<(String, String)>)],
    selected_id: &str,
    min_width: f32,
    font_size: f32,
    action_label: Option<&str>,
) -> Option<GroupedDropdownChoice> {
    let font = FontId::proportional(font_size);
    let max_label = std::iter::once(default.1.as_str())
        .chain(groups.iter().map(|group| group.0.as_str()))
        .chain(action_label)
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), ui.visuals().text_color())
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let width = (max_label + 42.0).max(min_width);
    let mut picked = None;
    let active_id = id.with("active_category");
    let row_id = id.with("category_row_rect");
    let child_id = id.with("category_submenu_rect");
    if !egui::Popup::is_id_open(ui.ctx(), id) {
        ui.ctx().data_mut(|d| {
            d.remove::<usize>(active_id);
            d.remove::<egui::Rect>(child_id);
        });
    }
    popup_below_widget_with_width(
        ui,
        id,
        trigger,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        width,
        |ui| {
            ui.set_min_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            let default_response = modern_dropdown_option_row(
                ui,
                &default.1,
                width,
                &font,
                selected_id == default.0,
                false,
            );
            if default_response.clicked() {
                picked = Some(GroupedDropdownChoice::Item(default.0.clone()));
                egui::Popup::close_all(ui.ctx());
            }
            let previous = ui.ctx().data(|d| d.get_temp::<usize>(active_id));
            let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
            let old_row = ui.ctx().data(|d| d.get_temp::<egui::Rect>(row_id));
            let old_child = ui.ctx().data(|d| d.get_temp::<egui::Rect>(child_id));
            let mut hovered = None;
            let mut rows = Vec::with_capacity(groups.len());
            for (index, (label, _)) in groups.iter().enumerate() {
                let response = modern_dropdown_option_row(
                    ui,
                    label,
                    width,
                    &font,
                    previous == Some(index),
                    true,
                );
                if response.hovered() || response.clicked() {
                    hovered = Some(index);
                }
                rows.push(response);
            }
            let active = hovered.or_else(|| {
                previous.filter(|_| pointer_over_submenu_bridge(pointer, old_row, old_child))
            });
            if let Some(index) = active {
                let (label, entries) = &groups[index];
                let row = &rows[index];
                let child_width = entries
                    .iter()
                    .map(|(_, name)| {
                        ui.painter()
                            .layout_no_wrap(name.clone(), font.clone(), ui.visuals().text_color())
                            .size()
                            .x
                    })
                    .fold(0.0_f32, f32::max)
                    .max(min_width - 24.0)
                    .min((ui.ctx().content_rect().width() - 48.0).max(min_width - 24.0))
                    + 24.0;
                let submenu = egui::Popup::from_response(row)
                    .id(id.with(("category_submenu", index)))
                    .open(true)
                    .align(egui::RectAlign::RIGHT_START)
                    // Layer operations offsets its submenu 8px past the parent
                    // frame inset, then leaves a 4px gap from the frame edge.
                    .gap(12.0)
                    .width(child_width)
                    .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
                    .show(|ui| {
                        ui.set_min_width(child_width);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("modern_dropdown_category_scroll", id, label))
                            .max_height((entries.len() as f32 * 30.0).min(300.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (item_id, item_name) in entries {
                                    let response = modern_dropdown_option_row(
                                        ui,
                                        item_name,
                                        child_width,
                                        &font,
                                        selected_id == item_id,
                                        false,
                                    );
                                    if response.clicked() {
                                        picked = Some(GroupedDropdownChoice::Item(item_id.clone()));
                                        egui::Popup::close_all(ui.ctx());
                                    }
                                }
                            });
                    });
                ui.ctx().data_mut(|d| {
                    d.insert_temp(active_id, index);
                    d.insert_temp(row_id, row.rect);
                    if let Some(submenu) = submenu {
                        d.insert_temp(child_id, submenu.response.rect);
                    }
                });
            } else {
                ui.ctx().data_mut(|d| {
                    d.remove::<usize>(active_id);
                    d.remove::<egui::Rect>(child_id);
                });
            }
            if let Some(label) = action_label {
                ui.separator();
                if modern_dropdown_option_row(ui, label, width, &font, false, false).clicked() {
                    picked = Some(GroupedDropdownChoice::Action);
                    egui::Popup::close_all(ui.ctx());
                }
            }
        },
    );
    picked
}

pub fn modern_toggle_pill(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    tooltip: &str,
    size: Vec2,
    selected: bool,
) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let fill = if selected {
        if dark {
            mix(surface_fill(dark), accent(), 0.16)
        } else {
            mix(surface_fill(dark), accent(), 0.10)
        }
    } else if resp.hovered() {
        hover_fill(dark)
    } else {
        surface_fill(dark)
    };
    let stroke = if selected {
        Stroke::new(
            1.1_f32,
            mix(modal_outline_stroke(dark).color, accent(), 0.42),
        )
    } else {
        modal_outline_stroke(dark)
    };
    ui.painter()
        .rect(rect, 9.0, fill, stroke, egui::StrokeKind::Inside);

    let text_color = if selected {
        ui.visuals().text_color()
    } else {
        muted_text(dark)
    };
    let badge_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 26.0, rect.center().y),
        Vec2::new(34.0, 20.0),
    );
    let badge_fill = if selected {
        mix(surface_fill(dark), accent(), if dark { 0.34 } else { 0.20 })
    } else if resp.hovered() {
        if dark {
            Color32::from_rgb(58, 58, 61)
        } else {
            Color32::from_rgb(236, 236, 238)
        }
    } else if dark {
        Color32::from_rgb(52, 52, 55)
    } else {
        Color32::from_rgb(244, 244, 246)
    };
    ui.painter().rect_filled(badge_rect, 6.0, badge_fill);
    ui.painter().text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        FontId::monospace(11.0),
        text_color,
    );

    let text_rect = egui::Rect::from_min_max(
        egui::pos2(badge_rect.right() + 8.0, rect.top()),
        egui::pos2(rect.right() - 13.0, rect.bottom()),
    );
    let mut font_size = 12.0_f32;
    let mut galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(font_size),
        text_color,
    );
    while galley.size().x > text_rect.width() && font_size > 8.5 {
        font_size -= 0.5;
        galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::proportional(font_size),
            text_color,
        );
    }
    ui.painter().with_clip_rect(text_rect).galley(
        egui::pos2(
            text_rect.left(),
            text_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );

    resp.on_hover_text(tooltip)
}

pub fn paint_floating_scrollbar_handle(
    ui: &mut Ui,
    track_rect: egui::Rect,
    handle_height: f32,
    t: f32,
    hovered: bool,
) {
    let dark = ui.visuals().dark_mode;
    let handle_top = egui::lerp(
        track_rect.top()..=(track_rect.bottom() - handle_height),
        t.clamp(0.0, 1.0),
    );
    let handle_rect = egui::Rect::from_min_max(
        egui::pos2(track_rect.left(), handle_top),
        egui::pos2(track_rect.right(), handle_top + handle_height),
    );
    let handle_fill = if dark {
        if hovered {
            Color32::from_rgb(74, 74, 78)
        } else {
            Color32::from_rgb(62, 62, 66)
        }
    } else if hovered {
        Color32::from_rgb(198, 198, 202)
    } else {
        Color32::from_rgb(212, 212, 216)
    };
    ui.painter().rect_filled(handle_rect, 3.0, handle_fill);
}

/// Sentence-case headings without altering the remaining words or any values.
pub fn import_summary_heading(text: &str) -> String {
    if let Some((index, first)) = text.char_indices().find(|(_, ch)| ch.is_alphabetic()) {
        format!("{}{}{}", &text[..index], first.to_uppercase(), &text[index + first.len_utf8()..])
    } else {
        text.to_owned()
    }
}

#[derive(Default)]
struct ImportSummaryLine<'a> {
    text: &'a str,
    details_title: Option<&'a str>,
    details: Vec<&'a str>,
}

/// Shared readable import summary for confirmation and result dialogs.
/// Indented details attach to the preceding line, not to an entire section.
/// Section boundaries are presentation only; compatibility is decided by owners.
pub fn import_summary_text(ui: &mut Ui, body: &str) {
    let dark = ui.visuals().dark_mode;
    let mut intro = Vec::new();
    let mut sections: Vec<(&str, Vec<ImportSummaryLine<'_>>)> = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() { continue; }
        if raw.starts_with('\t') {
            if let Some(item) = sections.last_mut().and_then(|(_, lines)| lines.last_mut()) {
                if item.details_title.is_none() {
                    item.details_title = Some(line.trim_end_matches(':'));
                } else {
                    item.details.push(line);
                }
            }
        } else if let Some(title) = line.strip_suffix(':') {
            sections.push((title, Vec::new()));
        } else if let Some((_, lines)) = sections.last_mut() {
            lines.push(ImportSummaryLine { text: line.strip_prefix("• ").unwrap_or(line), ..Default::default() });
        } else {
            intro.push(line);
        }
    }
    if !intro.is_empty() {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (index, line) in intro.into_iter().enumerate() {
                let rich = if index == 0 {
                    RichText::new(line).size(22.0).line_height(Some(28.0)).strong()
                } else {
                    RichText::new(line).size(13.0).line_height(Some(20.0)).color(muted_text(dark))
                };
                ui.add(egui::Label::new(rich).wrap());
            }
        });
        ui.add_space(28.0);
    }
    for (section_index, (title, lines)) in sections.into_iter()
        .filter(|(_, lines)| !lines.is_empty()).enumerate() {
        let width = ui.available_width();
        // Open editorial sections: hierarchy comes from type and whitespace,
        // never from outlined cards or a separate surface in either theme.
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(16, 0))
            .show(ui, |ui| {
                ui.set_width((width - 32.0).max(1.0));
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add(egui::Label::new(RichText::new(import_summary_heading(title))
                    .size(14.5).line_height(Some(20.0)).strong()
                    .extra_letter_spacing(0.3)).wrap());
                ui.add_space(5.0);
                for (line_index, item) in lines.into_iter().enumerate() {
                    ui.add(egui::Label::new(RichText::new(item.text)
                        .size(13.0).line_height(Some(20.0))).wrap());
                    if let Some(title) = item.details_title.filter(|_| !item.details.is_empty()) {
                        egui::CollapsingHeader::new(RichText::new(import_summary_heading(title))
                            .size(12.0).color(muted_text(dark)))
                            .id_salt(("import_item_details", section_index, line_index))
                            .default_open(false)
                            .show(ui, |ui| {
                                for detail in item.details {
                                    ui.add(egui::Label::new(RichText::new(detail)
                                        .size(12.0).line_height(Some(18.0))
                                        .color(muted_text(dark))).wrap());
                                }
                            });
                    }
                }
            });
        ui.add_space(22.0);
    }
}

/// Scrollable paragraphs with a stable gutter and the shared floating handle.
/// Actions belong outside `rect`, not inside this content.
pub fn import_summary_content(ui: &mut Ui, rect: Rect, body: &str) {
    modal_scroll_content(ui, rect, "import_summary_scroll", |ui| {
        import_summary_text(ui, body);
    });
}

/// Content width used by a natural settings scroller and its pinned neighbors.
pub(crate) fn modal_scroll_content_width(width: f32) -> f32 {
    (width - 18.0).max(0.0)
}

/// Shared bounded modal body for natural paragraphs, instructions and disclosures.
/// The caller owns a stationary footer outside this rectangle.
pub fn modal_scroll_content<R>(
    ui: &mut Ui,
    rect: Rect,
    id_salt: &'static str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    modal_scroll_content_at_offset(ui, rect, id_salt, None, add_contents)
}

/// A read-only playback may temporarily position its list on the current row.
/// When the offset is absent, the scroller returns to its normal controls.
pub(crate) fn modal_scroll_content_at_offset<R>(
    ui: &mut Ui,
    rect: Rect,
    id_salt: &'static str,
    follow_offset: Option<f32>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let pending_id = ui.scope_id().with((id_salt, "pending_offset"));
    let pending = ui.data_mut(|data| data.remove_temp::<f32>(pending_id));
    let viewport = Rect::from_min_size(
        rect.min,
        egui::vec2(modal_scroll_content_width(rect.width()), rect.height()),
    );
    let output = allocate_ui_at_rect(ui, viewport, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(viewport));
        let scroll = egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height(viewport.height())
            .auto_shrink([false, false]);
        let scroll = if follow_offset.is_some() {
            scroll.scroll_source(egui::scroll_area::ScrollSource::NONE)
        } else {
            scroll
        };
        let scroll = if let Some(offset) = follow_offset.or(pending) {
            scroll.vertical_scroll_offset(offset)
        } else {
            scroll
        };
        scroll.show(ui, |ui| {
            ui.set_width(viewport.width());
            add_contents(ui)
        })
    })
    .inner;
    let max_offset = (output.content_size.y - output.inner_rect.height()).max(0.0);
    if max_offset > 0.5 {
        let track = Rect::from_min_max(egui::pos2(rect.right() - 6.0, rect.top()), rect.max);
        let height = (track.height() * output.inner_rect.height() / output.content_size.y)
            .clamp(24.0_f32.min(track.height()), track.height());
        let response = ui.interact(
            track.expand2(Vec2::new(4.0, 0.0)),
            output.id.with("floating_track"),
            if follow_offset.is_some() {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        let mut offset = output.state.clamped_offset().y;
        if response.clicked() || response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                offset = ((pos.y - track.top() - height / 2.0)
                    / (track.height() - height).max(1.0))
                .clamp(0.0, 1.0)
                    * max_offset;
                ui.data_mut(|data| data.insert_temp(pending_id, offset));
                ui.ctx().request_repaint();
            }
        } else if response.hovered() && follow_offset.is_none() {
            let delta = ui.input(|input| input.smooth_scroll_delta.y);
            if delta != 0.0 {
                offset = (offset - delta).clamp(0.0, max_offset);
                ui.data_mut(|data| data.insert_temp(pending_id, offset));
                ui.ctx().request_repaint();
            }
        }
        paint_floating_scrollbar_handle(
            ui,
            track,
            height,
            offset / max_offset,
            response.hovered() || response.dragged(),
        );
    }
    output.inner
}

/// A numbered instruction with a short heading and a naturally wrapped body.
pub fn modal_instruction_step(ui: &mut Ui, number: usize, title: &str, body: &str) {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let muted = muted_text(ui.visuals().dark_mode);
    ui.horizontal_top(|ui| {
        ui.add_sized(
            egui::vec2(metrics.value(24.0), metrics.value(20.0)),
            egui::Label::new(RichText::new(format!("{number}.")).size(metrics.value(12.5)).color(muted)),
        );
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(title)
                .size(metrics.value(14.0)).line_height(Some(metrics.value(20.0))).strong()).wrap());
            ui.add_space(metrics.value(3.0));
            ui.add(egui::Label::new(RichText::new(body)
                .size(metrics.value(12.5)).line_height(Some(metrics.value(19.0)))).wrap());
        });
    });
    ui.add_space(metrics.value(16.0));
}

pub fn modal_action_button_size() -> Vec2 {
    Vec2::new(104.0, 32.0)
}

pub fn modal_small_button_size(width: f32) -> Vec2 {
    Vec2::new(width, 32.0)
}

pub fn modal_space_xs() -> f32 {
    4.0
}

pub fn modal_space_sm() -> f32 {
    8.0
}

pub fn modal_window_frame(style: &egui::Style, dark: bool) -> egui::Frame {
    egui::Frame::window(style)
        .fill(window_fill(dark))
        .stroke(egui::Stroke::NONE)
        .inner_margin(egui::Margin::same(10))
}

pub fn modal_backdrop_alpha(dark: bool) -> u8 {
    if dark { 96 } else { 48 }
}

#[derive(Debug, Clone, Copy)]
pub struct ModalLayout {
    pub content_width: f32,
    pub top_padding: f32,
}

impl ModalLayout {
    pub fn new(content_width: f32) -> Self {
        Self {
            content_width,
            top_padding: 6.0,
        }
    }

    pub fn with_top_padding(mut self, top_padding: f32) -> Self {
        self.top_padding = top_padding;
        self
    }
}

pub fn centered_modal_window<'a>(
    ctx: &egui::Context,
    title: &'a str,
    id: egui::Id,
    open: &'a mut bool,
    size: Vec2,
) -> egui::Window<'a> {
    let style = ctx.global_style();
    let frame = modal_window_frame(style.as_ref(), style.visuals.dark_mode);
    // `size` is the most the content takes, and the window fits what it uses.
    // egui sizes a window by its outer size, so add the frame and a title bar
    // of one heading row inside the frame's margin.
    let title_bar = frame.inner_margin.sum().y
        + ctx.fonts_mut(|fonts| fonts.row_height(&egui::TextStyle::Heading.resolve(&style)));
    egui::Window::new(title)
        .id(id)
        .open(open)
        .collapsible(false)
        .movable(true)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .auto_sized()
        .max_size(size + frame.total_margin().sum() + Vec2::new(0.0, title_bar))
        .frame(frame)
}

pub fn modal_content(ui: &mut Ui, layout: ModalLayout, add_contents: impl FnOnce(&mut Ui)) {
    ui.vertical_centered(|ui| {
        if layout.top_padding > 0.0 {
            ui.add_space(layout.top_padding);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(layout.content_width, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            add_contents,
        );
    });
}

pub fn modal_intro(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .color(Color32::from_gray(140)),
    );
}

pub fn modal_hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .color(muted_text(ui.visuals().dark_mode)),
    );
}

pub fn modal_empty_state(ui: &mut Ui, title: &str, detail: Option<&str>) {
    let dark = ui.visuals().dark_mode;
    ui.vertical_centered(|ui| {
        ui.add_space(72.0);
        ui.label(RichText::new(title).size(13.0).color(muted_text(dark)));
        if let Some(detail) = detail {
            ui.add_space(6.0);
            ui.label(RichText::new(detail).size(11.5).color(muted_text(dark)));
        }
    });
}

#[allow(dead_code)]
pub fn modal_centered_text_block(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.horizontal_centered(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            add_contents,
        );
    });
}

/// All Config/Advanced pages start below the main navigation, not below the
/// Layout tab's layer bar or application-layout selector.
pub fn settings_page_content_top(navigation_top: f32, navigation_height: f32) -> f32 {
    const NAVIGATION_CONTENT_GAP: f32 = 8.0;
    navigation_top + navigation_height + NAVIGATION_CONTENT_GAP
}

/// Standard Settings/Advanced title and muted description. Page-level placement
/// belongs to settings_viewport::settings_page; section callers own alignment.
pub fn settings_section_header(ui: &mut Ui, title: &str, description: &str) -> egui::Response {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let title_response = ui.label(
        RichText::new(title.trim_end_matches('.'))
            .size(metrics.value(18.0))
            .strong(),
    );
    if !description.is_empty() {
        ui.add_space(metrics.value(6.0));
        ui.label(
            RichText::new(description.trim_end_matches('.'))
                .size(metrics.value(13.0))
                .color(muted_text(ui.visuals().dark_mode)),
        );
    }
    title_response
}

/// Quiet, borderless group heading inside a settings list. Allocate the same
/// slot as the list viewport so virtualized groups retain their scroll geometry.
pub fn settings_list_group_heading(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    title: &str,
) -> egui::Response {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(content_width, row_height), egui::Sense::hover());
    let vertical_inset = (row_height - metrics.value(18.0)).clamp(0.0, metrics.value(24.0));
    let text_rect = egui::Rect::from_min_max(
        rect.min + egui::vec2(metrics.value(2.0), vertical_inset * (2.0 / 3.0)),
        rect.max - egui::vec2(0.0, vertical_inset / 3.0),
    );
    allocate_ui_at_rect(ui, text_rect, |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(title.trim_end_matches('.'))
                        .size(metrics.value(12.0))
                        .strong()
                        .color(muted_text(ui.visuals().dark_mode)),
                )
                .truncate(),
            )
        })
        .inner
    })
    .inner
}

pub fn settings_list_row(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    label: &str,
    label_enabled: bool,
    control_width: f32,
    add_control: impl FnOnce(&mut Ui),
) {
    settings_list_row_with_tooltip(
        ui,
        content_width,
        row_height,
        label,
        label_enabled,
        None,
        control_width,
        add_control,
    );
}

pub fn settings_list_row_with_tooltip(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    label: &str,
    label_enabled: bool,
    tooltip: Option<&str>,
    control_width: f32,
    add_control: impl FnOnce(&mut Ui),
) {
    let dark = ui.visuals().dark_mode;
    let (row_rect, _) =
        ui.allocate_exact_size(egui::vec2(content_width, row_height), egui::Sense::hover());
    let separator = border_color(dark).gamma_multiply(if dark { 0.72 } else { 0.9 });
    ui.painter().line_segment(
        [row_rect.left_bottom(), row_rect.right_bottom()],
        Stroke::new(1.0_f32, separator),
    );

    let label_scale = ResponsiveMetrics::from_ctx(ui.ctx()).scale;
    let label_color = if label_enabled {
        ui.visuals().text_color()
    } else {
        muted_text(dark)
    };
    // Keep label ink inside its own column. Long localized labels can wrap
    // over two lines, but must never paint beneath an interactive control.
    let label_width = (content_width - control_width - 20.0).max(0.0);
    let label_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.left() + 2.0, row_rect.top()),
        egui::vec2(label_width, row_height),
    );
    if label_width > 0.0 && row_height > 0.0 {
        let font = egui::FontId::proportional(13.0 * label_scale);
        let mut job = egui::text::LayoutJob::simple(label.to_owned(), font.clone(), label_color, label_width);
        job.wrap.max_rows = if row_height >= font.size * 2.6 { 2 } else { 1 };
        let galley = ui.painter().layout_job(job);
        let position = egui::pos2(label_rect.left(), row_rect.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(ui.clip_rect().intersect(label_rect))
            .galley(position, galley, label_color);
    }

    if let Some(tooltip) = tooltip {
        let text_width = (label.chars().count() as f32 * 7.4 * label_scale + 8.0)
            .min((content_width - control_width - 20.0).max(0.0));
        let label_rect = egui::Rect::from_center_size(
            egui::pos2(
                row_rect.left() + 2.0 + text_width / 2.0,
                row_rect.center().y,
            ),
            egui::vec2(text_width, 22.0 * label_scale),
        );
        let label_resp = ui.interact(
            label_rect,
            ui.scope_id().with(("settings_label", label)),
            egui::Sense::hover(),
        );
        if label_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
        }
        let tooltip = tooltip.trim_end_matches('.');
        label_resp.on_hover_text(tooltip);
    }

    let control_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.right() - control_width, row_rect.top()),
        egui::vec2(control_width, row_height),
    );
    crate::ui_style::allocate_ui_at_rect(ui, control_rect, |ui| {
        ui.set_min_size(egui::vec2(control_width, row_height));
        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::Center),
            add_control,
        );
    });
}

/// Value-column width for an ordered settings sequence. Keep a readable type
/// label while letting text/key values use the rest of the accepted page width.
pub fn settings_sequence_control_width(metrics: ResponsiveMetrics, row_width: f32) -> f32 {
    (row_width - metrics.value(132.0) - metrics.value(20.0)).max(0.0)
}

/// Compose the normal settings row with a numbered type, a flexible value and
/// a fixed right-hand toolbar. A short value (e.g. a duration) cannot move the
/// reorder/delete controls; all controls keep the shared modern styling.
pub fn settings_sequence_row_with_tooltip(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    number: usize,
    label: &str,
    tooltip: Option<&str>,
    add_value: impl FnOnce(&mut Ui, f32),
    add_actions: impl FnOnce(&mut Ui, Vec2),
) {
    settings_sequence_row_impl(
        ui,
        content_width,
        row_height,
        number,
        label,
        tooltip,
        add_value,
        Some(add_actions),
    );
}

pub(crate) fn settings_sequence_preview_row(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    number: usize,
    label: &str,
    tooltip: &str,
    add_value: impl FnOnce(&mut Ui, f32),
) {
    settings_sequence_row_impl(
        ui,
        content_width,
        row_height,
        number,
        label,
        Some(tooltip),
        add_value,
        None::<fn(&mut Ui, Vec2)>,
    );
}

#[allow(clippy::too_many_arguments)]
fn settings_sequence_row_impl(
    ui: &mut Ui,
    content_width: f32,
    row_height: f32,
    number: usize,
    label: &str,
    tooltip: Option<&str>,
    add_value: impl FnOnce(&mut Ui, f32),
    add_actions: Option<impl FnOnce(&mut Ui, Vec2)>,
) {
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let control_width = settings_sequence_control_width(metrics, content_width);
    settings_list_row_with_tooltip(
        ui,
        content_width,
        row_height,
        &format!("{number}. {label}"),
        true,
        tooltip,
        control_width,
        |ui| {
            let small_size = metrics.size(26.0, 32.0);
            let toolbar_width = small_size.x * 3.0 + metrics.value(4.0) * 2.0;
            let available = ui.available_rect_before_wrap();
            let controls = egui::Rect::from_center_size(
                available.center(),
                egui::vec2(
                    control_width,
                    (row_height - metrics.value(8.0)).max(small_size.y),
                ),
            );
            let toolbar = egui::Rect::from_min_max(
                egui::pos2(
                    (controls.right() - toolbar_width).max(controls.left()),
                    controls.center().y - small_size.y / 2.0,
                ),
                egui::pos2(controls.right(), controls.center().y + small_size.y / 2.0),
            );
            let value = if add_actions.is_some() {
                egui::Rect::from_min_max(
                    controls.min,
                    egui::pos2(
                        (toolbar.left() - metrics.value(8.0)).max(controls.left()),
                        controls.bottom(),
                    ),
                )
            } else {
                controls
            };
            allocate_ui_at_rect(ui, value, |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(value));
                ui.spacing_mut().item_spacing.x = metrics.value(8.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    add_value(ui, value.width());
                });
            });
            if let Some(add_actions) = add_actions {
                allocate_ui_at_rect(ui, toolbar, |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(toolbar));
                    ui.spacing_mut().item_spacing.x = metrics.value(4.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        add_actions(ui, small_size);
                    });
                });
            }
        },
    );
}

/// Right-align a compact control or an ordered group inside its existing value
/// slot. Keep left-to-right content order (e.g. number then unit) and never move
/// the slot's neighboring toolbar or change the control's intrinsic size.
pub fn settings_value_control<R>(
    ui: &mut Ui,
    width: f32,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let available = ui.available_rect_before_wrap();
    let rect = egui::Rect::from_min_max(
        egui::pos2(
            (available.right() - width.max(0.0)).max(available.left()),
            available.top(),
        ),
        available.max,
    );
    allocate_ui_at_rect(ui, rect, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::Center),
            add_control,
        )
        .inner
    })
    .inner
}

/// Place a read-only settings value against the right edge of its control slot.
pub fn settings_value_label(ui: &mut Ui, text: egui::RichText) -> egui::Response {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

#[allow(dead_code)]
pub fn settings_switch(ui: &mut Ui, checked: &mut bool) -> egui::Response {
    settings_switch_interactive(ui, checked, true)
}

pub fn settings_switch_sized(
    ui: &mut Ui,
    checked: &mut bool,
    desired_size: Vec2,
) -> egui::Response {
    settings_switch_impl(ui, checked, desired_size, true, None)
}

pub fn settings_switch_sized_stable(
    ui: &mut Ui,
    id_source: impl egui::AsIdSalt,
    checked: &mut bool,
    desired_size: Vec2,
) -> egui::Response {
    settings_switch_sized_stable_interactive(ui, id_source, checked, desired_size, true)
}

pub fn settings_switch_sized_stable_interactive(
    ui: &mut Ui,
    id_source: impl egui::AsIdSalt,
    checked: &mut bool,
    desired_size: Vec2,
    interactive: bool,
) -> egui::Response {
    settings_switch_impl(
        ui,
        checked,
        desired_size,
        interactive,
        Some(ui.scope_id().with(id_source)),
    )
}

pub fn settings_switch_interactive(
    ui: &mut Ui,
    checked: &mut bool,
    interactive: bool,
) -> egui::Response {
    settings_switch_impl(ui, checked, egui::vec2(46.0, 24.0), interactive, None)
}

fn settings_switch_impl(
    ui: &mut Ui,
    checked: &mut bool,
    desired_size: Vec2,
    interactive: bool,
    stable_id: Option<egui::Id>,
) -> egui::Response {
    let sense = if interactive {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, mut response) = if let Some(id) = stable_id {
        let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        (rect, ui.interact(rect, id, sense))
    } else {
        ui.allocate_exact_size(desired_size, sense)
    };
    if interactive && response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    if response.hovered() && interactive {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let dark = ui.visuals().dark_mode;
        let t = ui.ctx().animate_bool_responsive(response.id, *checked);
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(response.id.with("hover"), response.hovered() && interactive);
        let radius = rect.height() / 2.0;
        let blend = |from: Color32, to: Color32, t: f32| -> Color32 {
            let mix = |a: u8, b: u8| egui::lerp((a as f32)..=(b as f32), t).round() as u8;
            Color32::from_rgba_unmultiplied(
                mix(from.r(), to.r()),
                mix(from.g(), to.g()),
                mix(from.b(), to.b()),
                mix(from.a(), to.a()),
            )
        };
        let base_track_fill = if !interactive {
            if dark {
                Color32::from_rgb(43, 43, 46)
            } else {
                Color32::from_rgb(226, 226, 229)
            }
        } else if *checked {
            if dark {
                Color32::from_rgb(66, 66, 70)
            } else {
                Color32::from_rgb(214, 214, 218)
            }
        } else if dark {
            Color32::from_rgb(46, 46, 49)
        } else {
            Color32::from_rgb(232, 232, 235)
        };
        let hover_track_fill = if *checked {
            if dark {
                Color32::from_rgb(78, 78, 84)
            } else {
                Color32::from_rgb(204, 204, 210)
            }
        } else if dark {
            Color32::from_rgb(56, 56, 61)
        } else {
            Color32::from_rgb(222, 222, 228)
        };
        let track_fill = blend(base_track_fill, hover_track_fill, hover_t);
        let stroke_color = blend(
            Color32::TRANSPARENT,
            if dark {
                Color32::from_rgba_unmultiplied(125, 125, 132, 145)
            } else {
                Color32::from_rgba_unmultiplied(128, 128, 138, 130)
            },
            hover_t,
        );
        let stroke = Stroke::new(hover_t, stroke_color);
        ui.painter()
            .rect(rect, radius, track_fill, stroke, egui::StrokeKind::Inside);

        let knob_radius = radius - 4.0 + hover_t;
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let base_knob_fill = if !interactive {
            if dark {
                Color32::from_rgb(102, 102, 106)
            } else {
                Color32::from_rgb(168, 168, 172)
            }
        } else if *checked {
            if dark {
                Color32::from_rgb(220, 220, 224)
            } else {
                Color32::from_rgb(74, 74, 78)
            }
        } else if dark {
            Color32::from_rgb(82, 82, 86)
        } else {
            Color32::from_rgb(188, 188, 192)
        };
        let hover_knob_fill = if *checked {
            if dark {
                Color32::from_rgb(235, 235, 239)
            } else {
                Color32::from_rgb(58, 58, 64)
            }
        } else if dark {
            Color32::from_rgb(104, 104, 110)
        } else {
            Color32::from_rgb(168, 168, 176)
        };
        let knob_fill = blend(base_knob_fill, hover_knob_fill, hover_t);
        ui.painter()
            .circle_filled(egui::pos2(x, rect.center().y), knob_radius, knob_fill);
    }

    response
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_preview_has_a_visible_ellipsis_and_a_full_field_click_target() {
        for (text, width) in [("hello".to_owned(), 168.0), ("long text ".repeat(80), 90.0)] {
            for dark in [false, true] {
                let ctx = egui::Context::default();
                ctx.set_visuals(if dark {
                    egui::Visuals::dark()
                } else {
                    egui::Visuals::light()
                });
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "roboto".into(),
                    egui::FontData::from_static(include_bytes!("../assets/Roboto-Regular.ttf"))
                        .into(),
                );
                fonts
                    .families
                    .get_mut(&egui::FontFamily::Proportional)
                    .unwrap()
                    .insert(0, "roboto".into());
                ctx.set_fonts(fonts);
                let original = text.clone();
                let field = std::cell::Cell::new(egui::Rect::NOTHING);
                let clicked = std::cell::Cell::new(false);
                let frame = |events| {
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(500.0, 150.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let response = modern_text_preview_field_sized(
                                ui,
                                egui::Id::unique("text_preview"),
                                &text,
                                width,
                                32.0,
                                "Type text",
                            );
                            field.set(response.rect);
                            clicked.set(response.clicked());
                        },
                    )
                };
                let output = frame(vec![]);
                let (clip, painted) = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(text) => Some((s.clip_rect, text)),
                        _ => None,
                    })
                    .expect("visible preview");
                assert_eq!(painted.galley.rows.len(), 1);
                assert_eq!(
                    painted.galley.job.text, text,
                    "preview must not append a synthetic suffix"
                );
                let last_glyph = painted.galley.rows[0].glyphs.last().unwrap().chr;
                if text.len() > 100 {
                    assert_eq!(last_glyph, '…');
                } else {
                    assert!(
                        !painted.galley.elided,
                        "short text fits without an ellipsis"
                    );
                    assert_eq!(last_glyph, text.chars().last().unwrap());
                }
                assert!(
                    clip.expand(0.1)
                        .contains_rect(painted.galley.rect.translate(painted.pos.to_vec2()))
                );
                if text.len() > 100 {
                    assert!(
                        painted.galley.elided,
                        "long previews must elide rather than clip the ink"
                    );
                }
                assert_eq!(text, original);
                output.drop_without_applying_deltas();
                let pos = field.get().right_center() - egui::vec2(2.0, 0.0);
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ])
                .drop_without_applying_deltas();
                frame(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }])
                .drop_without_applying_deltas();
                assert!(
                    clicked.get(),
                    "clicking even the padded end opens the full editor"
                );
                assert_eq!(text, original);
            }
        }
    }

    use super::*;

    #[test]
    fn settings_row_long_labels_stay_out_of_controls_in_both_themes() {
        for dark in [false,true] { for width in [386.0,560.0,900.0] {
            for label in ["Показывать раскладку в течение", "Выключать дисплей через", "Long setting label that must not paint behind its control"] {
                let ctx=egui::Context::default();ctx.set_visuals(if dark {egui::Visuals::dark()} else {egui::Visuals::light()});
                let control=std::cell::Cell::new(egui::Rect::NOTHING);
                let output=crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
                    screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width+40.0,160.0))),..Default::default()
                },|ui| {
                    settings_list_row_with_tooltip(ui,width,54.0,label,true,None,222.0,|ui| {control.set(ui.max_rect());ui.label("control");});
                }));
                let painted=output.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text==label => Some(egui::Rect::from_min_size(t.pos,t.galley.size()).intersect(s.clip_rect)),_=>None
                }).expect("production label paint");
                assert!(painted.right()<=control.get().left()-8.0,"label overlaps control: width={width} label={label} paint={painted:?} control={:?}",control.get());
                assert!(painted.top()>=control.get().top() && painted.bottom()<=control.get().bottom(),"label escapes row vertically");
            }
        }}
    }

    #[test]
    fn long_rule_trigger_preview_is_click_only_and_clipped() {
        let ctx = egui::Context::default();
        let text = format!("shortcut\n{}", "suffix".repeat(40));
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let clicked = std::cell::Cell::new(false);
        let frame = |events| {
            crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 120.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = modern_text_preview_field_sized(
                        ui,
                        egui::Id::unique("trigger-preview-test"),
                        &text,
                        82.0,
                        32.0,
                        "",
                    );
                    rect.set(response.rect);
                    clicked.set(response.clicked());
                },
            ))
        };
        let output = frame(Vec::new());
        assert!(
            output
                .shapes
                .iter()
                .filter(|shape| matches!(shape.shape, egui::Shape::Text(_)))
                .all(|shape| shape.clip_rect.right() <= rect.get().right() + 0.1)
        );
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.job.text.contains("shortcut suffix")
                    && text.galley.rows.len() == 1)
        }));
        let pos = rect.get().center();
        let hovered = frame(vec![egui::Event::PointerMoved(pos)]);
        assert_eq!(
            hovered.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
        assert!(hovered.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(frame)
                if frame.rect == rect.get() && frame.fill == hover_fill(true))
        }));
        frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }]);
        frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert!(clicked.get());
        assert!(text.contains('\n'));
    }

    #[test]
    fn expanded_multiline_field_has_no_gray_background() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let ctx = egui::Context::default();
            ctx.set_visuals(visuals);
            let mut text = "Text".to_owned();
            let output = crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 400.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    modern_multiline_text_field_sized(
                        ui,
                        ui.make_persistent_id("expanded_rule_text"),
                        &mut text,
                        egui::vec2(420.0, 180.0),
                        "Text",
                        480,
                    );
                },
            ));
            assert!(output.shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Rect(rect)
                    if (rect.rect.width() - 420.0).abs() < 0.1
                        && (rect.rect.height() - 180.0).abs() < 0.1
                        && rect.fill == Color32::TRANSPARENT)
            }));
        }
    }

    fn switch_frame(
        ctx: &egui::Context,
        checked: &mut bool,
        interactive: bool,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(160.0, 100.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let response = settings_switch_sized_stable_interactive(
                    ui,
                    "disabled_switch_test",
                    checked,
                    egui::vec2(46.0, 24.0),
                    interactive,
                );
                rect.set(response.rect);
            },
        )
        .drop_without_applying_deltas();
        rect.get()
    }

    #[test]
    fn disabled_stable_switch_ignores_pointer_click() {
        let ctx = egui::Context::default();
        let mut checked = false;
        let rect = switch_frame(&ctx, &mut checked, false, Vec::new());
        let pos = rect.center();

        for pressed in [true, false] {
            switch_frame(
                &ctx,
                &mut checked,
                false,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }

        assert!(!checked, "a disabled switch must not toggle on click");
    }
}
