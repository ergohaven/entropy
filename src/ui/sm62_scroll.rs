// Keep the existing preview beside a standard settings list. The same
// 18-point right gutter (12 gap + 6 track) is used by other settings viewports.
const SM62_DISPLAY_PREVIEW_WIDTH: f32 = 245.0;
const SM62_DISPLAY_PANEL_GAP: f32 = 20.0;
fn sm62_display_scroll<R>(
    ui: &mut egui::Ui,
    body: egui::Rect,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let gutter = metrics.settings_content_width() - metrics.settings_row_content_width();
    let width = body.width().min(
        SM62_DISPLAY_PREVIEW_WIDTH + SM62_DISPLAY_PANEL_GAP + crate::ui_style::settings_page_list_width(ui),
    );
    let column =
        egui::Rect::from_center_size(body.center(), egui::vec2(width, body.height().max(1.0)));
    let track = egui::Rect::from_min_max(
        egui::pos2(column.right() - metrics.value(6.0), column.top()),
        column.max,
    );
    let viewport = egui::Rect::from_min_max(
        column.min,
        egui::pos2(
            (column.right() - gutter).max(column.left() + 1.0),
            column.bottom(),
        ),
    );
    let pending_offset =
        ui.data_mut(|data| data.remove_temp::<f32>(sm62_display_scroll_offset_id()));
    let output = crate::ui_style::allocate_ui_at_rect(ui, viewport, |ui| {
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            let area = egui::ScrollArea::vertical()
                .id_salt("sm62_display_settings")
                .auto_shrink([false, false])
                .max_height(viewport.height())
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            match pending_offset {
                Some(offset) => area.vertical_scroll_offset(offset),
                None => area,
            }
            .show(ui, |ui| {
                ui.set_min_width(viewport.width());
                add(ui)
            })
        })
        .inner
    })
    .inner;
    let max_offset = (output.content_size.y - output.inner_rect.height()).max(0.0);
    let mut offset = output.state.clamped_offset().y;
    if max_offset > 0.5 {
        let height = (track.height() * output.inner_rect.height() / output.content_size.y)
            .clamp(24.0_f32.min(track.height()), track.height());
        let response = ui.interact(
            track,
            output.id.with("floating_track"),
            egui::Sense::click_and_drag(),
        );
        if response.clicked() || response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                offset = ((pos.y - track.top() - height / 2.0)
                    / (track.height() - height).max(1.0))
                .clamp(0.0, 1.0)
                    * max_offset;
                scroll_sm62_display_to(ui.ctx(), offset);
                ui.ctx().request_repaint();
            }
        } else if response.hovered() {
            let delta = ui.input(|input| input.smooth_scroll_delta.y);
            if delta != 0.0 {
                offset = (offset - delta).clamp(0.0, max_offset);
                scroll_sm62_display_to(ui.ctx(), offset);
                ui.ctx().request_repaint();
            }
        }
        crate::ui_style::paint_floating_scrollbar_handle(
            ui,
            track,
            height,
            offset / max_offset,
            response.hovered() || response.dragged(),
        );
    }
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::unique("sm62_scroll_fixture"),
            (output.id, max_offset),
        )
    });
    output
}

pub(super) fn split_display_body(
    ui: &mut egui::Ui,
    preview: impl FnOnce(&mut egui::Ui, f32),
    controls: impl FnOnce(&mut egui::Ui),
) {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let settings_width = metrics.settings_row_content_width_for(crate::ui_style::settings_page_list_width(ui));
    let body = ui.available_rect_before_wrap();
    sm62_display_scroll(ui, body, |ui| {
        let wide = ui.available_width() + 0.1
            >= SM62_DISPLAY_PREVIEW_WIDTH + SM62_DISPLAY_PANEL_GAP + settings_width;
        let column = |ui: &mut egui::Ui| {
            ui.set_width(settings_width.min(ui.available_width()));
            ui.spacing_mut().item_spacing.y = 0.0;
            controls(ui);
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.set_width(SM62_DISPLAY_PREVIEW_WIDTH);
                    preview(ui, SM62_DISPLAY_PREVIEW_WIDTH);
                });
                ui.add_space(SM62_DISPLAY_PANEL_GAP);
                ui.vertical(column);
            });
        } else {
            ui.vertical_centered(|ui| preview(ui, 210.0));
            ui.add_space(10.0);
            ui.vertical_centered(column);
        }
    });
}

fn sm62_display_scroll_offset_id() -> egui::Id {
    egui::Id::unique("sm62_display_settings_offset")
}

// egui keeps the scroll offset to itself and ScrollArea takes a new one as it
// shows, so the SM62 settings scroll there on their next pass.
fn scroll_sm62_display_to(ctx: &egui::Context, offset: f32) {
    ctx.data_mut(|data| data.insert_temp(sm62_display_scroll_offset_id(), offset));
}
