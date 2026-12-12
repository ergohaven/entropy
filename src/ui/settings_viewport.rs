use super::*;

pub(crate) struct SettingsPageResponse<R> {
    pub(crate) inner: R,
    pub(crate) header_response: egui::Response,
}

/// Shared Config/Advanced page frame. Pages provide content, never their own
/// title offsets or a second available-height calculation. Specialized editors
/// retain their contents inside the same navigation/content bounds.
pub(crate) fn settings_page<R>(
    ui: &mut egui::Ui,
    content_rect: egui::Rect,
    title: &str,
    description: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> SettingsPageResponse<R> {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    crate::ui_style::allocate_ui_at_rect(ui, content_rect, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(content_rect));
        ui.vertical_centered(|ui| {
            ui.add_space(metrics.value(18.0));
            let header_response = crate::ui_style::settings_section_header(ui, title, description);
            ui.add_space(metrics.value(24.0));
            SettingsPageResponse {
                inner: add_contents(ui),
                header_response,
            }
        })
        .inner
    })
    .inner
}

/// Reserve the same footer geometry used by fixed_settings_action_bar_rect.
/// The final gap keeps the button ink inside the page's lower boundary.
pub(crate) fn settings_action_bar_reserve(
    metrics: crate::ui_style::ResponsiveMetrics,
    button_size: egui::Vec2,
) -> f32 {
    metrics.value(26.0) + button_size.y / 2.0 + metrics.value(8.0)
}

pub(crate) fn responsive_settings_editor_scale(ctx: &egui::Context) -> f32 {
    crate::ui_style::ResponsiveMetrics::from_ctx(ctx).scale
}

pub(crate) fn responsive_settings_visible_rows(
    ctx: &egui::Context,
    available_height: f32,
    total_rows: usize,
    bottom_reserve: f32,
) -> usize {
    let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(ctx).settings_row_height();
    visible_settings_rows_for_height(available_height, total_rows, bottom_reserve, row_height)
}

fn visible_settings_rows_for_height(
    available_height: f32,
    total_rows: usize,
    bottom_reserve: f32,
    row_height: f32,
) -> usize {
    if total_rows == 0 {
        return 1;
    }

    let usable_height = (available_height - bottom_reserve).max(row_height);
    let rows_that_fit = (usable_height / row_height).floor().max(1.0) as usize;
    rows_that_fit.min(total_rows)
}

pub(crate) struct AdaptiveSettingsListViewport {
    pub(crate) viewport: egui::Rect,
    pub(crate) content_rect: egui::Rect,
    pub(crate) track_rect: egui::Rect,
    pub(crate) handle_height: f32,
    pub(crate) scroll_ratio: f32,
    pub(crate) track_hovered: bool,
    pub(crate) suppress_tooltips: bool,
    pub(crate) first_visible_row: usize,
    pub(crate) last_visible_row: usize,
    pub(crate) row_content_width: f32,
    pub(crate) row_height: f32,
    pub(crate) has_scrollbar: bool,
    pub(crate) scroll_offset: f32,
    pub(crate) content_height: f32,
}

/// Returns a footer rectangle anchored to the settings viewport, not to its
/// scrolling content. Page-level actions rendered here therefore stay centered
/// while the list scrolls or its scrollbar appears.
pub(crate) fn fixed_settings_action_bar_rect(
    viewport: egui::Rect,
    metrics: crate::ui_style::ResponsiveMetrics,
    button_size: egui::Vec2,
    button_count: usize,
    gap: f32,
) -> egui::Rect {
    let width = button_size.x * button_count as f32 + gap * button_count.saturating_sub(1) as f32;
    egui::Rect::from_center_size(
        egui::pos2(viewport.center().x, viewport.bottom() + metrics.value(26.0)),
        egui::vec2(width, button_size.y),
    )
}

pub(crate) fn allocate_adaptive_settings_list_viewport(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
) -> AdaptiveSettingsListViewport {
    allocate_adaptive_settings_list_viewport_with_row_height(
        ui,
        id_salt,
        metrics,
        total_rows,
        bottom_reserve,
        metrics.settings_row_height(),
    )
}

/// Queue one reveal intent on the existing viewport owner. Logical rows are
/// resolved after the next inventory/height update; no second scroll state.
pub(crate) fn request_settings_list_row_visible(
    ui: &egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    row: usize,
) {
    let id = ui.scope_id().with((id_salt, "reveal_row"));
    ui.ctx().data_mut(|data| data.insert_temp(id, row));
    ui.ctx().request_repaint();
}

pub(crate) fn allocate_adaptive_settings_list_viewport_with_row_height(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
    row_height: f32,
) -> AdaptiveSettingsListViewport {
    let viewport_width = crate::ui_style::settings_page_list_width(ui);
    let row_content_width = metrics.settings_row_content_width_for(viewport_width);
    let visible_rows = visible_settings_rows_for_height(
        ui.available_height(),
        total_rows,
        bottom_reserve,
        row_height,
    );
    let list_height = row_height * visible_rows as f32;
    let content_height = row_height * total_rows as f32;
    let max_offset = (content_height - list_height).max(0.0);
    let offset_id = ui.scope_id().with((id_salt, "smooth_offset"));
    let target_id = ui.scope_id().with((id_salt, "smooth_target"));
    let mut scroll_offset = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<f32>(offset_id).unwrap_or(0.0))
        .clamp(0.0, max_offset);
    let mut target_offset = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<f32>(target_id).unwrap_or(scroll_offset))
        .clamp(0.0, max_offset);
    let (viewport, _) =
        ui.allocate_exact_size(egui::vec2(viewport_width, list_height), Sense::hover());

    let track_width = metrics.value(6.0);
    let track_rect = egui::Rect::from_min_max(
        egui::pos2(viewport.right() - track_width, viewport.top()),
        egui::pos2(viewport.right(), viewport.bottom()),
    );
    let scrollbar_resp = if max_offset > 0.0 {
        Some(ui.interact(
            track_rect.expand2(egui::vec2(metrics.value(5.0), 0.0)),
            ui.scope_id().with((id_salt, "scrollbar")),
            Sense::click_and_drag(),
        ))
    } else {
        None
    };

    let mut scroll_active = false;
    let popup_open = egui::Popup::is_any_open(ui.ctx());
    let viewport_hovered = !popup_open
        && ui.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|pos| viewport.contains(pos))
        });
    let scroll_delta = if viewport_hovered {
        ui.input(|i| i.smooth_scroll_delta.y)
    } else {
        0.0
    };
    if scroll_delta.abs() > 0.0 && max_offset > 0.0 {
        scroll_active = true;
        target_offset = (target_offset - scroll_delta * 0.72).clamp(0.0, max_offset);
    }

    let handle_height = if max_offset > 0.0 {
        (list_height / content_height * viewport.height())
            .clamp(metrics.value(42.0), viewport.height())
    } else {
        viewport.height()
    };
    if let Some(resp) = &scrollbar_resp {
        if (resp.dragged() || resp.clicked()) && max_offset > 0.0 {
            if let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) {
                scroll_active = true;
                let travel = (track_rect.height() - handle_height).max(1.0);
                let t = ((pointer_pos.y - track_rect.top() - handle_height / 2.0) / travel)
                    .clamp(0.0, 1.0);
                target_offset = t * max_offset;
                scroll_offset = target_offset;
            }
        }
    }

    let reveal_id = ui.scope_id().with((id_salt, "reveal_row"));
    if let Some(row) = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<usize>(reveal_id))
    {
        if total_rows > 0 {
            let top = row.min(total_rows - 1) as f32 * row_height;
            let bottom = top + row_height;
            if top < target_offset {
                target_offset = top;
            } else if bottom > target_offset + list_height {
                target_offset = bottom - list_height;
            }
            // Reveal immediately, even when adding also opens a child editor.
            // Later wheel/drag updates continue using the same smooth owner.
            target_offset = target_offset.clamp(0.0, max_offset);
            scroll_offset = target_offset;
        }
    }

    if (scroll_offset - target_offset).abs() > 0.35 {
        scroll_offset += (target_offset - scroll_offset) * 0.42;
        scroll_active = true;
        ui.ctx().request_repaint();
    } else {
        scroll_offset = target_offset;
    }
    scroll_offset = scroll_offset.clamp(0.0, max_offset);
    target_offset = target_offset.clamp(0.0, max_offset);
    ui.ctx().data_mut(|d| {
        d.insert_persisted(offset_id, scroll_offset);
        d.insert_persisted(target_id, target_offset);
    });

    let first_visible_row = (scroll_offset / row_height).floor() as usize;
    let row_y_offset = scroll_offset - first_visible_row as f32 * row_height;
    let last_visible_row = (first_visible_row + visible_rows + 1).min(total_rows);
    let visible_row_count = last_visible_row.saturating_sub(first_visible_row);
    let content_rect = egui::Rect::from_min_size(
        egui::pos2(viewport.left(), viewport.top() - row_y_offset),
        egui::vec2(row_content_width, row_height * visible_row_count as f32),
    );
    let track_hovered = scrollbar_resp
        .as_ref()
        .map(|resp| resp.hovered() || resp.dragged())
        .unwrap_or(false);

    AdaptiveSettingsListViewport {
        viewport,
        content_rect,
        track_rect,
        handle_height,
        scroll_ratio: if max_offset > 0.0 {
            scroll_offset / max_offset
        } else {
            0.0
        },
        track_hovered,
        suppress_tooltips: scroll_active || ui.input(|i| i.pointer.primary_down()),
        first_visible_row,
        last_visible_row,
        row_content_width,
        row_height,
        has_scrollbar: max_offset > 0.0,
        scroll_offset,
        content_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport_reveal_test_frame(
        ctx: &egui::Context,
        slot: usize,
        total_rows: usize,
        reveal_after_layout: Option<usize>,
    ) -> AdaptiveSettingsListViewport {
        let mut result = None;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 640.0),
                )),
                ..Default::default()
            },
            |ui| {
                let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
                result = Some(allocate_adaptive_settings_list_viewport_with_row_height(
                    ui,
                    ("macro_reveal_fixture", slot),
                    metrics,
                    total_rows,
                    metrics.value(140.0),
                    metrics.value(62.0),
                ));
                if let Some(row) = reveal_after_layout {
                    request_settings_list_row_visible(ui, ("macro_reveal_fixture", slot), row);
                }
            },
        );
        output.drop_without_applying_deltas();
        result.unwrap()
    }

    #[test]
    fn appended_row_reveal_uses_updated_inventory_and_is_one_shot() {
        let ctx = egui::Context::default();
        let initial = viewport_reveal_test_frame(&ctx, 0, 8, Some(25));
        assert_eq!(initial.scroll_offset, 0.0);
        let appended = viewport_reveal_test_frame(&ctx, 0, 26, None);
        assert!(25.0 * appended.row_height - appended.scroll_offset >= -0.1);
        assert!(
            26.0 * appended.row_height - appended.scroll_offset <= appended.viewport.height() + 0.1,
            "new row must be fully visible"
        );
        viewport_reveal_test_frame(&ctx, 0, 26, Some(0));
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 26, None).scroll_offset,
            0.0
        );
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 26, None).scroll_offset,
            0.0,
            "old append must not keep snapping the list back"
        );
    }

    #[test]
    fn row_reveal_is_scoped_to_the_owner_and_clamps_when_content_shrinks() {
        let ctx = egui::Context::default();
        viewport_reveal_test_frame(&ctx, 0, 8, Some(25));
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 1, 26, None).scroll_offset,
            0.0
        );
        let original = viewport_reveal_test_frame(&ctx, 0, 26, None);
        assert!(
            original.scroll_offset > 0.0,
            "the intent belongs to the original slot only"
        );
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 3, None).scroll_offset,
            0.0
        );
    }


    #[test]
    fn settings_list_uses_all_rows_that_fit_large_windows() {
        let ctx = egui::Context::default();
        let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx).settings_row_height();

        assert_eq!(
            responsive_settings_visible_rows(&ctx, row_height * 9.0, 8, row_height),
            8
        );
    }

    #[test]
    fn settings_list_still_scrolls_when_rows_do_not_fit() {
        let ctx = egui::Context::default();
        let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx).settings_row_height();

        assert_eq!(
            responsive_settings_visible_rows(&ctx, row_height * 5.0, 8, row_height),
            4
        );
    }

    #[test]
    fn taller_keycap_rows_scroll_by_their_actual_height() {
        let ctx = egui::Context::default();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx);
        let row_height = metrics.value(62.0);
        assert!(((row_height - metrics.value(54.0)) / 2.0 - metrics.value(4.0)).abs() < 0.001);
        assert_eq!(
            visible_settings_rows_for_height(row_height * 5.0 + 54.1, 7, 54.0, row_height),
            5
        );
        assert_eq!(
            visible_settings_rows_for_height(row_height * 7.0 + 54.1, 7, 54.0, row_height),
            7
        );
    }

    fn page_frame(
        ctx: &egui::Context,
        height: f32,
        description: &str,
        events: Vec<egui::Event>,
    ) -> (AdaptiveSettingsListViewport, egui::Rect, egui::FullOutput) {
        let mut result = None;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, height),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
                let page = ui.max_rect().shrink2(egui::vec2(20.0, 40.0));
                let page_response = settings_page(ui, page, "Autolayer", description, |ui| {
                    let buttons = metrics.size(126.0, 34.0);
                    let list = allocate_adaptive_settings_list_viewport(
                        ui,
                        "shared_page_geometry",
                        metrics,
                        8,
                        settings_action_bar_reserve(metrics, buttons),
                    );
                    let actions = fixed_settings_action_bar_rect(
                        list.viewport,
                        metrics,
                        buttons,
                        2,
                        metrics.value(10.0),
                    );
                    assert!(actions.bottom() <= page.bottom());
                    assert!((list.viewport.center().x - page.center().x).abs() < 0.01);
                    (list, actions)
                });
                assert!(
                    page_response.header_response.rect.bottom()
                        < page_response.inner.0.viewport.top()
                );
                result = Some(page_response.inner);
            },
        );
        let (list, actions) = result.unwrap();
        (list, actions, output)
    }

    #[test]
    fn settings_page_shows_every_row_that_fits_without_a_page_cap() {
        let ctx = egui::Context::default();
        let (list, _, output) = page_frame(&ctx, 900.0, "Automatic application layouts", vec![]);
        assert!(!list.has_scrollbar);
        assert_eq!(list.first_visible_row, 0);
        assert_eq!(list.last_visible_row, 8);
        assert!((list.viewport.height() - list.row_height * 8.0).abs() < 0.01);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn settings_page_compact_list_reaches_last_row_without_moving_actions() {
        let ctx = egui::Context::default();
        let (before, actions, output) =
            page_frame(&ctx, 480.0, "Automatic application layouts", vec![]);
        assert!(before.has_scrollbar);
        let pointer = egui::pos2(
            before.track_rect.center().x,
            before.track_rect.bottom() - 1.0,
        );
        output.drop_without_applying_deltas();
        let (_, _, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![egui::Event::PointerMoved(pointer)],
        );
        output.drop_without_applying_deltas();
        let (_, _, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        output.drop_without_applying_deltas();
        let (after, after_actions, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(after.first_visible_row > 0);
        assert_eq!(after.last_visible_row, 8);
        assert!(
            (after.scroll_offset - (after.content_height - after.viewport.height())).abs() < 0.01
        );
        assert_eq!(actions, after_actions);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn settings_page_title_only_and_localized_headers_keep_footer_in_bounds() {
        for description in [
            "",
            "Настройте автоматическое переключение раскладок для приложений",
        ] {
            let ctx = egui::Context::default();
            let (list, _, output) = page_frame(&ctx, 480.0, description, vec![]);
            assert!(list.has_scrollbar);
            assert!(list.viewport.top() > 40.0);
            output.drop_without_applying_deltas();
        }
    }

    fn measured_settings_row(width: f32, native_scale: f32) -> (f32, f32, egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(native_scale);
        let mut geometry = None;
        let output = ctx.run_ui(input, |ui| {
            let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
            let page = ui.max_rect().shrink2(egui::vec2(20.0, 40.0));
            settings_page(ui, page, "Settings", "Responsive row geometry", |ui| {
                let list =
                    allocate_adaptive_settings_list_viewport(ui, "width_probe", metrics, 1, 0.0);
                let mut control = egui::Rect::NOTHING;
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(list.viewport);
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        list.row_content_width,
                        list.row_height,
                        "Settings width probe",
                        true,
                        None,
                        metrics.settings_control_width(),
                        |ui| {
                            control = ui
                                .allocate_exact_size(
                                    metrics.size(168.0, 32.0),
                                    egui::Sense::hover(),
                                )
                                .0;
                        },
                    );
                });
                assert!(
                    list.viewport.left() >= page.left() && list.viewport.right() <= page.right()
                );
                geometry = Some((list.viewport, control));
            });
        });
        let font = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Settings width probe" => {
                    Some(text.galley.job.sections[0].format.font_id.size)
                }
                _ => None,
            })
            .expect("shared settings label must be painted");
        let (viewport, control) = geometry.unwrap();
        output.drop_without_applying_deltas();
        (viewport.width(), font, control, viewport)
    }

    #[test]
    fn settings_rows_expand_on_wide_windows_without_scaling_controls_or_labels() {
        for native_scale in [1.0, 2.0] {
            let compact = measured_settings_row(900.0, native_scale);
            let wide = measured_settings_row(1600.0, native_scale);
            assert!(
                wide.0 > compact.0 + 100.0,
                "wide window kept a narrow settings column: {} -> {}",
                compact.0,
                wide.0
            );
            assert!(
                (wide.1 - compact.1).abs() < 0.01,
                "width must not scale label fonts"
            );
            assert_eq!(
                wide.2.size(),
                compact.2.size(),
                "width must not scale controls"
            );
            assert!(
                (wide.2.right() - (wide.3.right() - 18.0 * (wide.2.width() / 168.0))).abs() < 0.1
            );
        }
        let narrow = measured_settings_row(480.0, 1.0);
        let very_wide = measured_settings_row(3200.0, 1.0);
        assert!(
            narrow.0 < 470.0,
            "compact list must shrink below the baseline to fit the page bounds"
        );
        assert!(
            very_wide.0 <= 720.0,
            "ultrawide lists retain a readable maximum width"
        );
    }

    #[test]
    fn standard_settings_pages_use_the_shared_frame() {
        let pages = [
            ("Autolayer", include_str!("application_layouts_settings.rs")),
            ("App", include_str!("app_settings.rs")),
            ("Alt Repeat", include_str!("alt_repeat_settings.rs")),
            ("Auto Shift", include_str!("auto_shift_settings.rs")),
            ("Bluetooth", include_str!("bluetooth_settings.rs")),
            ("Combo", include_str!("combo_settings.rs")),
            ("Display", include_str!("display_settings.rs")),
            ("Encoders", include_str!("encoder_visibility_settings.rs")),
            ("Grave Escape", include_str!("grave_escape_settings.rs")),
            ("Key Overrides", include_str!("key_override_settings.rs")),
            ("Layer LEDs", include_str!("layer_led_settings.rs")),
            ("Layout export", include_str!("layout_image_export.rs")),
            ("Layout options", include_str!("layout_options_settings.rs")),
            (
                "Macro and Tap Dance",
                include_str!("macro_tap_dance_settings.rs"),
            ),
            ("Magic", include_str!("magic_settings.rs")),
            ("Modules", include_str!("module_settings.rs")),
            ("Mouse Keys", include_str!("mouse_keys_settings.rs")),
            ("RGB", include_str!("rgb_settings.rs")),
            ("Tap Hold", include_str!("tap_hold_settings.rs")),
            ("Text Expander", include_str!("text_expander_settings.rs")),
            ("Touchpad", include_str!("touchpad_settings.rs")),
            (
                "Universal Symbols setup",
                include_str!("universal_symbols_setup.rs"),
            ),
            ("About", include_str!("about_device.rs")),
        ];
        for (name, source) in pages {
            assert!(
                source.contains("settings_page("),
                "{name} bypasses the common page frame"
            );
            assert!(
                !source.contains("allocate_adaptive_settings_list_viewport_capped"),
                "{name} imposes a page-specific row cap"
            );
        }
    }

    #[test]
    fn fixed_action_bar_stays_centered_on_the_viewport() {
        let ctx = egui::Context::default();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx);
        let viewport = egui::Rect::from_min_size(egui::pos2(35.0, 80.0), egui::vec2(470.0, 216.0));
        let rect =
            fixed_settings_action_bar_rect(viewport, metrics, egui::vec2(110.0, 34.0), 2, 8.0);

        assert_eq!(rect.center().x, viewport.center().x);
        assert!(rect.top() > viewport.bottom());
    }
}
