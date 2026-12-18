use super::*;
use super::text_expander_settings_ui::TextExpanderPageRow;

fn excluded_application_label(key: &str) -> &str {
    match key.strip_prefix("gnome:") {
        Some(identity) => identity.strip_suffix(".desktop").unwrap_or(identity),
        None => key,
    }
}

fn text_width_for_font(ui: &egui::Ui, text: &str, font_id: &FontId) -> f32 {
    ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font_id.clone(), ui.visuals().text_color())
            .size()
            .x
    })
}

fn truncate_prefixed_text_to_width(
    ui: &egui::Ui,
    prefix: &str,
    text: &str,
    font_id: &FontId,
    max_width: f32,
) -> String {
    let full = format!("{prefix}{text}");
    if text_width_for_font(ui, &full, font_id) <= max_width {
        return full;
    }

    let char_count = text.chars().count();
    let mut low = 0usize;
    let mut high = char_count;
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = format!("{}{}…", prefix, text.chars().take(mid).collect::<String>());
        if text_width_for_font(ui, &candidate, font_id) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }

    format!("{}{}…", prefix, text.chars().take(low).collect::<String>())
}

impl EntropyApp {
    pub(super) fn open_text_expander_rule_editor(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
        field: TextExpanderRuleField,
    ) {
        self.text_expander_rule_editor = Some((idx, field));
        self.text_expander_rule_editor_focus_pending = true;
        egui::Popup::close_all(ctx);
    }

    pub(super) fn draw_text_expander_editor_content(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TextExpanderPageRow],
        content_width: f32,
        row_height: f32,
        metrics: crate::ui_style::ResponsiveMetrics,
        suppress_tooltips: bool,
        focused_control: bool,
    ) {
        let lang = self.app_settings.language;
        let switch_size = metrics.size(46.0, 24.0);
        let tooltip = |text: &'static str| (!suppress_tooltips).then_some(text);

        for &page_row in rows {
            match page_row {
                TextExpanderPageRow::Group(key) => {
                    let heading = crate::ui_style::settings_list_group_heading(
                        ui, content_width, row_height, crate::i18n::tr_catalog(lang, key),
                    );
                    if key == "text_expander.rules_group" && !suppress_tooltips {
                        heading.on_hover_text(crate::i18n::tr_catalog(lang, "text_expander.quick_help"));
                    }
                    continue;
                }
                TextExpanderPageRow::Setup(index) => {
                    #[cfg(not(target_os = "windows"))]
                    self.draw_text_expander_setup_row(
                        index, ui, content_width, row_height, metrics, lang, suppress_tooltips,
                    );
                    #[cfg(target_os = "windows")]
                    let _ = index;
                    continue;
                }
                _ => {}
            }

            if page_row == TextExpanderPageRow::Enabled {
                let mut enabled = self.app_settings.text_expander_enabled;
                let control = |ui: &mut egui::Ui| {
                    crate::ui_style::settings_switch_sized_stable(
                        ui,
                        "text_expander_enabled",
                        &mut enabled,
                        switch_size,
                    );
                };
                if focused_control {
                    settings_guided_value_row(ui, content_width, row_height, switch_size, control);
                } else {
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        content_width,
                        row_height,
                        crate::i18n::tr_catalog(lang, "text_expander.enabled_label"),
                        true,
                        tooltip(crate::i18n::tr_catalog(lang, "text_expander.enabled_tooltip")),
                        switch_size.x,
                        control,
                    );
                }
                if enabled != self.app_settings.text_expander_enabled {
                    self.app_settings.text_expander_enabled = enabled;
                    self.save_text_expander_settings();
                }
                continue;
            }

            if page_row == TextExpanderPageRow::ExcludedApplications {
                let blacklist_entries =
                    parse_text_expander_blacklist(&self.app_settings.text_expander_app_blacklist);
                #[cfg(target_os = "linux")]
                let gnome_exclusions = crate::app_discovery::gnome_shell_integration_needed();
                #[cfg(not(target_os = "linux"))]
                let gnome_exclusions = false;
                let add_tooltip = crate::i18n::tr_catalog(lang, if gnome_exclusions {
                    "text_expander.blacklist_add_gnome_tooltip"
                } else {
                    "text_expander.blacklist_add_tooltip"
                });
                #[cfg(target_os = "linux")]
                let running_choices = std::cell::OnceCell::new();
                let application_name = |key: &str| {
                    #[cfg(target_os = "linux")]
                    if gnome_exclusions && key.starts_with("gnome:") {
                        let choices = running_choices.get_or_init(|| {
                            let discovery = crate::app_discovery::application_discovery_snapshot();
                            crate::app_discovery::running_application_choices(&discovery.available)
                        });
                        if let Some(name) = crate::app_discovery::gnome_exclusion_display_name(key, choices) {
                            return name.to_owned();
                        }
                    }
                    excluded_application_label(key).to_owned()
                };
                let control_width = metrics.value(250.0).min(content_width);
                let mut add_app: Option<String> = None;
                let mut remove_app: Option<String> = None;
                let control = |ui: &mut egui::Ui| {
                        let control_rect = ui.max_rect();
                        let dark = ui.visuals().dark_mode;
                        let chip_height = metrics.value(26.0);
                        let gap = metrics.value(6.0);
                        let add_width = metrics.value(44.0);
                        let more_width = metrics.value(42.0);
                        let visible_count = blacklist_entries.len().min(2);
                        let has_more = blacklist_entries.len() > visible_count;
                        let reserved_right =
                            add_width + if has_more { gap + more_width } else { 0.0 };
                        let chip_width = if visible_count > 0 {
                            ((control_width - reserved_right - gap * visible_count as f32)
                                / visible_count as f32)
                                .clamp(metrics.value(70.0), metrics.value(96.0))
                        } else {
                            0.0
                        };
                        let y = control_rect.center().y - chip_height / 2.0;
                        let mut x = control_rect.left();

                        if blacklist_entries.is_empty() {
                            let hint_rect = egui::Rect::from_min_max(
                                control_rect.left_top(),
                                egui::pos2(
                                    control_rect.right() - add_width - gap,
                                    control_rect.bottom(),
                                ),
                            );
                            ui.painter().text(
                                hint_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                crate::i18n::tr_catalog(lang, "text_expander.no_blacklist_apps"),
                                FontId::proportional(metrics.value(12.0)),
                                app_muted_text(dark),
                            );
                        }

                        for app_name in blacklist_entries.iter().take(visible_count) {
                            let name = application_name(app_name);
                            let display = if name.chars().count() > 14 {
                                format!("{}…", name.chars().take(13).collect::<String>())
                            } else {
                                name.to_owned()
                            };
                            let chip_rect = egui::Rect::from_min_size(
                                egui::pos2(x, y),
                                egui::vec2(chip_width, chip_height),
                            );
                            let resp = ui
                                .interact(
                                    chip_rect,
                                    ui.make_persistent_id((
                                        "text_expander_blacklist_chip",
                                        app_name,
                                    )),
                                    Sense::click(),
                                )
                                .on_hover_text(name);
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let fill = if resp.hovered() {
                                crate::ui_style::hover_fill(dark)
                            } else {
                                crate::ui_style::surface_fill(dark)
                            };
                            ui.painter().rect(
                                chip_rect,
                                8.0,
                                fill,
                                crate::ui_style::modal_outline_stroke(dark),
                                egui::StrokeKind::Inside,
                            );
                            let text_clip_rect = egui::Rect::from_min_max(
                                egui::pos2(chip_rect.left() + metrics.value(7.0), chip_rect.top()),
                                egui::pos2(
                                    chip_rect.right() - metrics.value(24.0),
                                    chip_rect.bottom(),
                                ),
                            );
                            ui.painter().with_clip_rect(text_clip_rect).text(
                                egui::pos2(
                                    chip_rect.left() + metrics.value(9.0),
                                    chip_rect.center().y,
                                ),
                                egui::Align2::LEFT_CENTER,
                                display,
                                FontId::proportional(metrics.value(11.5)),
                                ui.visuals().text_color(),
                            );
                            ui.painter().text(
                                egui::pos2(
                                    chip_rect.right() - metrics.value(11.0),
                                    chip_rect.center().y,
                                ),
                                egui::Align2::CENTER_CENTER,
                                "×",
                                FontId::proportional(metrics.value(13.0)),
                                app_muted_text(dark),
                            );
                            if resp.clicked() {
                                remove_app = Some(app_name.clone());
                            }
                            x += chip_width + gap;
                        }

                        if has_more {
                            let remaining = blacklist_entries.len() - visible_count;
                            let more_rect = egui::Rect::from_min_size(
                                egui::pos2(control_rect.right() - add_width - gap - more_width, y),
                                egui::vec2(more_width, chip_height),
                            );
                            let popup_id =
                                ui.make_persistent_id("text_expander_blacklist_more_popup");
                            let more_resp = ui.interact(
                                more_rect,
                                ui.make_persistent_id("text_expander_blacklist_more_chip"),
                                Sense::click(),
                            );
                            if more_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if more_resp.clicked() {
                                egui::Popup::toggle_id(ui.ctx(), popup_id);
                            }
                            let more_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                            let fill = if more_resp.hovered() || more_open {
                                crate::ui_style::hover_fill(dark)
                            } else {
                                crate::ui_style::surface_fill(dark)
                            };
                            ui.painter().rect(
                                more_rect,
                                8.0,
                                fill,
                                crate::ui_style::modal_outline_stroke(dark),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                more_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("+{remaining}"),
                                FontId::proportional(metrics.value(12.0)),
                                ui.visuals().text_color(),
                            );
                            crate::ui_style::popup_below_widget(
                                ui,
                                popup_id,
                                &more_resp,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(control_width);
                                    ui.set_max_width(control_width);
                                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                                    let option_height = metrics.value(30.0);
                                    let option_spacing = metrics.value(2.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(compact_dropdown_popup_height(
                                            blacklist_entries.len(),
                                            option_height,
                                            option_spacing,
                                        ))
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.set_min_width(control_width);
                                            for app_name in blacklist_entries.iter() {
                                                let name = application_name(app_name);
                                                let display = if name.chars().count() > 28 {
                                                    format!(
                                                        "{}…",
                                                        name
                                                            .chars()
                                                            .take(27)
                                                            .collect::<String>()
                                                    )
                                                } else {
                                                    name.to_owned()
                                                };
                                                let (option_rect, option_resp) = ui
                                                    .allocate_exact_size(
                                                        egui::vec2(control_width, option_height),
                                                        Sense::click(),
                                                    );
                                                let option_resp = option_resp.on_hover_text(name);
                                                if option_resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                let option_fill = if option_resp.hovered() {
                                                    crate::ui_style::hover_fill(dark)
                                                } else {
                                                    Color32::TRANSPARENT
                                                };
                                                ui.painter().rect_filled(
                                                    option_rect,
                                                    7.0,
                                                    option_fill,
                                                );
                                                let text_clip_rect = egui::Rect::from_min_max(
                                                    egui::pos2(
                                                        option_rect.left() + metrics.value(8.0),
                                                        option_rect.top(),
                                                    ),
                                                    egui::pos2(
                                                        option_rect.right() - metrics.value(28.0),
                                                        option_rect.bottom(),
                                                    ),
                                                );
                                                ui.painter().with_clip_rect(text_clip_rect).text(
                                                    egui::pos2(
                                                        option_rect.left() + metrics.value(10.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::LEFT_CENTER,
                                                    display,
                                                    FontId::proportional(metrics.value(12.0)),
                                                    ui.visuals().text_color(),
                                                );
                                                ui.painter().text(
                                                    egui::pos2(
                                                        option_rect.right() - metrics.value(12.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::CENTER_CENTER,
                                                    "×",
                                                    FontId::proportional(metrics.value(13.0)),
                                                    app_muted_text(dark),
                                                );
                                                if option_resp.clicked() {
                                                    remove_app = Some(app_name.clone());
                                                    egui::Popup::close_all(ui.ctx());
                                                }
                                            }
                                        });
                                },
                            );
                        }

                        let add_rect = egui::Rect::from_min_size(
                            egui::pos2(control_rect.right() - add_width, y),
                            egui::vec2(add_width, chip_height),
                        );
                        let add_popup_id =
                            ui.make_persistent_id("text_expander_blacklist_add_window_popup");
                        let add_resp = ui
                            .interact(
                                add_rect,
                                ui.make_persistent_id("text_expander_blacklist_add_window_chip"),
                                Sense::click(),
                            )
                            .on_hover_text(add_tooltip);
                        if add_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if add_resp.clicked() {
                            egui::Popup::toggle_id(ui.ctx(), add_popup_id);
                        }
                        let add_open = egui::Popup::is_id_open(ui.ctx(), add_popup_id);
                        let fill = if add_resp.hovered() || add_open {
                            crate::ui_style::hover_fill(dark)
                        } else {
                            crate::ui_style::surface_fill(dark)
                        };
                        ui.painter().rect(
                            add_rect,
                            8.0,
                            fill,
                            crate::ui_style::modal_outline_stroke(dark),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            add_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(metrics.value(15.0)),
                            ui.visuals().text_color(),
                        );
                        crate::ui_style::popup_below_widget(
                            ui,
                            add_popup_id,
                            &add_resp,
                            egui::PopupCloseBehavior::CloseOnClickOutside,
                            |ui| {
                                ui.set_min_width(control_width);
                                ui.set_max_width(control_width);
                                ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                                if gnome_exclusions {
                                    if add_resp.clicked() {
                                        crate::app_discovery::refresh_application_discovery();
                                    }
                                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                                }
                                let window_candidates = self.text_expander_window_candidates(&blacklist_entries);
                                let option_height = metrics.value(34.0);
                                let option_spacing = metrics.value(2.0);
                                egui::ScrollArea::vertical()
                                    .max_height(compact_dropdown_popup_height(
                                        window_candidates.len(),
                                        option_height,
                                        option_spacing,
                                    ))
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.set_min_width(control_width);
                                        if window_candidates.is_empty() {
                                            let (option_rect, hint) = ui.allocate_exact_size(
                                                egui::vec2(control_width, option_height),
                                                Sense::hover(),
                                            );
                                            if gnome_exclusions {
                                                hint.on_hover_text(add_tooltip);
                                            }
                                            ui.painter().text(
                                                egui::pos2(
                                                    option_rect.left() + metrics.value(10.0),
                                                    option_rect.center().y,
                                                ),
                                                egui::Align2::LEFT_CENTER,
                                                crate::i18n::tr_catalog(
                                                    lang,
                                                    "text_expander.no_windows_hint",
                                                ),
                                                FontId::proportional(metrics.value(12.0)),
                                                app_muted_text(dark),
                                            );
                                        } else {
                                            for candidate in window_candidates.iter() {
                                                let title = if candidate.title.is_empty() {
                                                    application_name(&candidate.exe)
                                                } else {
                                                    format!(
                                                        "{} — {}",
                                                        candidate.title, candidate.exe
                                                    )
                                                };
                                                let display = if title.chars().count() > 30 {
                                                    format!(
                                                        "{}…",
                                                        title.chars().take(29).collect::<String>()
                                                    )
                                                } else {
                                                    title
                                                };
                                                let (option_rect, option_resp) = ui
                                                    .allocate_exact_size(
                                                        egui::vec2(control_width, option_height),
                                                        Sense::click(),
                                                    );
                                                if option_resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                let option_fill = if option_resp.hovered() {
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
                                                        option_rect.left() + metrics.value(10.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::LEFT_CENTER,
                                                    display,
                                                    FontId::proportional(metrics.value(12.0)),
                                                    ui.visuals().text_color(),
                                                );
                                                if option_resp.clicked() {
                                                    add_app = Some(candidate.exe.clone());
                                                    egui::Popup::close_all(ui.ctx());
                                                }
                                            }
                                        }
                                    });
                            },
                        );
                };
                if focused_control {
                    settings_guided_value_row(
                        ui,
                        content_width,
                        row_height,
                        egui::vec2(control_width, row_height),
                        control,
                    );
                } else {
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        content_width,
                        row_height,
                        crate::i18n::tr_catalog(lang, "text_expander.blacklist_label"),
                        true,
                        tooltip(crate::i18n::tr_catalog(lang, "text_expander.blacklist_tooltip")),
                        control_width,
                        control,
                    );
                }
                if let Some(app_name) = add_app {
                    self.add_text_expander_blacklist_app(&app_name);
                }
                if let Some(app_name) = remove_app {
                    self.remove_text_expander_blacklist_app(&app_name);
                }
                continue;
            }

            if page_row == TextExpanderPageRow::RulesFolder {
                let button_width = metrics.value(118.0);
                crate::ui_style::settings_list_row_with_tooltip(
                    ui,
                    content_width,
                    row_height,
                    crate::i18n::tr_catalog(lang, "text_expander.rules_file_label"),
                    true,
                    tooltip(crate::i18n::tr_catalog(
                        lang,
                        "text_expander.rules_file_tooltip",
                    )),
                    button_width,
                    |ui| {
                        if crate::ui_style::modern_button(
                            ui,
                            crate::i18n::tr_catalog(lang, "text_expander.open_rules_file"),
                            egui::vec2(button_width, metrics.settings_control_height()),
                            true,
                        )
                        .clicked()
                        {
                            self.open_text_expander_rules_folder();
                        }
                    },
                );
                continue;
            }

            if page_row == TextExpanderPageRow::ExtraFiles {
                let control_width = metrics.value(250.0);
                let mut add_file: Option<String> = None;
                let mut remove_file: Option<usize> = None;
                crate::ui_style::settings_list_row_with_tooltip(
                    ui,
                    content_width,
                    row_height,
                    crate::i18n::tr_catalog(lang, "text_expander.extra_rules_file_label"),
                    true,
                    tooltip(crate::i18n::tr_catalog(
                        lang,
                        "text_expander.extra_rules_file_select_tooltip",
                    )),
                    control_width,
                    |ui| {
                        let control_rect = ui.max_rect();
                        let dark = ui.visuals().dark_mode;
                        let chip_height = metrics.value(26.0);
                        let gap = metrics.value(6.0);
                        let add_width = metrics.value(44.0);
                        let selected_count = self.app_settings.text_expander_rule_files.len();
                        let visible_count = selected_count.min(2);
                        let has_more = selected_count > visible_count;
                        let more_width = metrics.value(42.0);
                        let reserved_right =
                            add_width + if has_more { gap + more_width } else { 0.0 };
                        let shared_chip_width = if visible_count > 0 {
                            let available_width = control_width - reserved_right - gap;
                            ((control_width - reserved_right - gap * visible_count as f32)
                                / visible_count as f32)
                                .clamp(
                                    metrics.value(64.0),
                                    available_width.max(metrics.value(64.0)),
                                )
                        } else {
                            0.0
                        };
                        let y = control_rect.center().y - chip_height / 2.0;
                        let mut x = control_rect.left();

                        for (file_idx, file_name) in self
                            .app_settings
                            .text_expander_rule_files
                            .iter()
                            .take(visible_count)
                            .enumerate()
                        {
                            let file_ok = load_text_expansion_rules_from_path(
                                &text_expander_extra_rules_path(file_name),
                            )
                            .is_some();
                            let prefix = if file_ok { "✓ " } else { "⚠ " };
                            let file_font_id = FontId::proportional(metrics.value(11.0));
                            let available_chip_width = control_width - reserved_right - gap;
                            let chip_width = if visible_count == 1 {
                                let natural_width = text_width_for_font(
                                    ui,
                                    &format!("{prefix}{file_name}"),
                                    &file_font_id,
                                ) + metrics.value(32.0);
                                natural_width.clamp(
                                    metrics.value(64.0),
                                    available_chip_width.max(metrics.value(64.0)),
                                )
                            } else {
                                shared_chip_width
                            };
                            let chip_rect = egui::Rect::from_min_size(
                                egui::pos2(x, y),
                                egui::vec2(chip_width, chip_height),
                            );
                            let resp = ui.interact(
                                chip_rect,
                                ui.make_persistent_id(("text_expander_rules_file_chip", file_name)),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let fill = if resp.hovered() {
                                crate::ui_style::hover_fill(dark)
                            } else {
                                crate::ui_style::surface_fill(dark)
                            };
                            ui.painter().rect(
                                chip_rect,
                                8.0,
                                fill,
                                crate::ui_style::modal_outline_stroke(dark),
                                egui::StrokeKind::Inside,
                            );
                            let text_clip_rect = egui::Rect::from_min_max(
                                egui::pos2(chip_rect.left() + metrics.value(8.0), chip_rect.top()),
                                egui::pos2(
                                    chip_rect.right() - metrics.value(24.0),
                                    chip_rect.bottom(),
                                ),
                            );
                            let display = truncate_prefixed_text_to_width(
                                ui,
                                prefix,
                                file_name,
                                &file_font_id,
                                text_clip_rect.width(),
                            );
                            ui.painter().with_clip_rect(text_clip_rect).text(
                                egui::pos2(
                                    chip_rect.left() + metrics.value(8.0),
                                    chip_rect.center().y,
                                ),
                                egui::Align2::LEFT_CENTER,
                                display,
                                file_font_id,
                                ui.visuals().text_color(),
                            );
                            ui.painter().text(
                                egui::pos2(
                                    chip_rect.right() - metrics.value(10.0),
                                    chip_rect.center().y,
                                ),
                                egui::Align2::CENTER_CENTER,
                                "×",
                                FontId::proportional(metrics.value(13.0)),
                                app_muted_text(dark),
                            );
                            if resp.clicked() {
                                remove_file = Some(file_idx);
                            }
                            x += chip_width + gap;
                        }

                        if has_more {
                            let remaining = selected_count - visible_count;
                            let more_rect = egui::Rect::from_min_size(
                                egui::pos2(control_rect.right() - add_width - gap - more_width, y),
                                egui::vec2(more_width, chip_height),
                            );
                            let popup_id =
                                ui.make_persistent_id("text_expander_rules_files_more_popup");
                            let more_resp = ui.interact(
                                more_rect,
                                ui.make_persistent_id("text_expander_rules_files_more_chip"),
                                Sense::click(),
                            );
                            if more_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if more_resp.clicked() {
                                egui::Popup::toggle_id(ui.ctx(), popup_id);
                            }
                            let more_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                            let fill = if more_resp.hovered() || more_open {
                                crate::ui_style::hover_fill(dark)
                            } else {
                                crate::ui_style::surface_fill(dark)
                            };
                            ui.painter().rect(
                                more_rect,
                                8.0,
                                fill,
                                crate::ui_style::modal_outline_stroke(dark),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                more_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("+{remaining}"),
                                FontId::proportional(metrics.value(12.0)),
                                ui.visuals().text_color(),
                            );
                            crate::ui_style::popup_below_widget(
                                ui,
                                popup_id,
                                &more_resp,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(control_width);
                                    ui.set_max_width(control_width);
                                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                                    let option_height = metrics.value(30.0);
                                    let option_spacing = metrics.value(2.0);
                                    egui::ScrollArea::vertical()
                                        .max_height(compact_dropdown_popup_height(
                                            selected_count,
                                            option_height,
                                            option_spacing,
                                        ))
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.set_min_width(control_width);
                                            for (file_idx, file_name) in self
                                                .app_settings
                                                .text_expander_rule_files
                                                .iter()
                                                .enumerate()
                                            {
                                                let file_ok = load_text_expansion_rules_from_path(
                                                    &text_expander_extra_rules_path(file_name),
                                                )
                                                .is_some();
                                                let display = if file_name.chars().count() > 28 {
                                                    format!(
                                                        "{}…",
                                                        file_name
                                                            .chars()
                                                            .take(27)
                                                            .collect::<String>()
                                                    )
                                                } else {
                                                    file_name.clone()
                                                };
                                                let (option_rect, option_resp) = ui
                                                    .allocate_exact_size(
                                                        egui::vec2(control_width, option_height),
                                                        Sense::click(),
                                                    );
                                                if option_resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                let option_fill = if option_resp.hovered() {
                                                    crate::ui_style::hover_fill(dark)
                                                } else {
                                                    Color32::TRANSPARENT
                                                };
                                                ui.painter().rect_filled(
                                                    option_rect,
                                                    7.0,
                                                    option_fill,
                                                );
                                                let prefix = if file_ok { "✓ " } else { "⚠ " };
                                                let text_clip_rect = egui::Rect::from_min_max(
                                                    egui::pos2(
                                                        option_rect.left() + metrics.value(10.0),
                                                        option_rect.top(),
                                                    ),
                                                    egui::pos2(
                                                        option_rect.right() - metrics.value(28.0),
                                                        option_rect.bottom(),
                                                    ),
                                                );
                                                ui.painter().with_clip_rect(text_clip_rect).text(
                                                    egui::pos2(
                                                        option_rect.left() + metrics.value(10.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::LEFT_CENTER,
                                                    format!("{prefix}{display}"),
                                                    FontId::proportional(metrics.value(12.0)),
                                                    ui.visuals().text_color(),
                                                );
                                                ui.painter().text(
                                                    egui::pos2(
                                                        option_rect.right() - metrics.value(12.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::CENTER_CENTER,
                                                    "×",
                                                    FontId::proportional(metrics.value(13.0)),
                                                    app_muted_text(dark),
                                                );
                                                if option_resp.clicked() {
                                                    remove_file = Some(file_idx);
                                                    egui::Popup::close_all(ui.ctx());
                                                }
                                            }
                                        });
                                },
                            );
                        }

                        let add_rect = egui::Rect::from_min_size(
                            egui::pos2(control_rect.right() - add_width, y),
                            egui::vec2(add_width, chip_height),
                        );
                        let add_popup_id =
                            ui.make_persistent_id("text_expander_rules_files_add_popup");
                        let add_resp = ui
                            .interact(
                                add_rect,
                                ui.make_persistent_id("text_expander_rules_files_add_chip"),
                                Sense::click(),
                            )
                            .on_hover_text(crate::i18n::tr_catalog(
                                lang,
                                "text_expander.extra_rules_file_add_tooltip",
                            ));
                        if add_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if add_resp.clicked() {
                            egui::Popup::toggle_id(ui.ctx(), add_popup_id);
                        }
                        let add_open = egui::Popup::is_id_open(ui.ctx(), add_popup_id);
                        let fill = if add_resp.hovered() || add_open {
                            crate::ui_style::hover_fill(dark)
                        } else {
                            crate::ui_style::surface_fill(dark)
                        };
                        ui.painter().rect(
                            add_rect,
                            8.0,
                            fill,
                            crate::ui_style::modal_outline_stroke(dark),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            add_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(metrics.value(15.0)),
                            ui.visuals().text_color(),
                        );
                        crate::ui_style::popup_below_widget(
                            ui,
                            add_popup_id,
                            &add_resp,
                            egui::PopupCloseBehavior::CloseOnClickOutside,
                            |ui| {
                                let selected_files =
                                    self.app_settings.text_expander_rule_files.clone();
                                let options =
                                    text_expander_available_extra_rule_files(&selected_files);
                                ui.set_min_width(control_width);
                                ui.set_max_width(control_width);
                                ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                                let option_height = metrics.value(30.0);
                                let option_spacing = metrics.value(2.0);
                                egui::ScrollArea::vertical()
                                    .max_height(compact_dropdown_popup_height(
                                        options.len(),
                                        option_height,
                                        option_spacing,
                                    ))
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.set_min_width(control_width);
                                        if options.is_empty() {
                                            let (option_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(control_width, option_height),
                                                Sense::hover(),
                                            );
                                            ui.painter().text(
                                                egui::pos2(
                                                    option_rect.left() + metrics.value(10.0),
                                                    option_rect.center().y,
                                                ),
                                                egui::Align2::LEFT_CENTER,
                                                crate::i18n::tr_catalog(
                                                    lang,
                                                    "text_expander.no_extra_rules_files",
                                                ),
                                                FontId::proportional(metrics.value(12.0)),
                                                app_muted_text(dark),
                                            );
                                        } else {
                                            for option in options.iter() {
                                                let display = if option.chars().count() > 28 {
                                                    format!(
                                                        "{}…",
                                                        option.chars().take(27).collect::<String>()
                                                    )
                                                } else {
                                                    option.clone()
                                                };
                                                let (option_rect, option_resp) = ui
                                                    .allocate_exact_size(
                                                        egui::vec2(control_width, option_height),
                                                        Sense::click(),
                                                    );
                                                if option_resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                let option_fill = if option_resp.hovered() {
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
                                                        option_rect.left() + metrics.value(10.0),
                                                        option_rect.center().y,
                                                    ),
                                                    egui::Align2::LEFT_CENTER,
                                                    display,
                                                    FontId::proportional(metrics.value(12.0)),
                                                    ui.visuals().text_color(),
                                                );
                                                if option_resp.clicked() {
                                                    add_file = Some(option.clone());
                                                    egui::Popup::close_all(ui.ctx());
                                                }
                                            }
                                        }
                                    });
                            },
                        );
                    },
                );
                if let Some(file_name) = add_file {
                    self.app_settings.text_expander_rule_files.push(file_name);
                    self.text_expander_rules_signature =
                        text_expander_rules_signature(&self.app_settings.text_expander_rule_files);
                    save_app_settings(&self.app_settings);
                    self.sync_text_expander_runtime();
                }
                if let Some(file_idx) = remove_file {
                    self.remove_text_expander_rules_file(file_idx);
                }
                continue;
            }

            if page_row == TextExpanderPageRow::EmptyRules {
                let control_width = metrics.value(250.0);
                crate::ui_style::settings_list_row_with_tooltip(
                    ui,
                    content_width,
                    row_height,
                    crate::i18n::tr_catalog(lang, "text_expander.empty_rules_label"),
                    true,
                    tooltip(crate::i18n::tr_catalog(
                        lang,
                        "text_expander.empty_rules_tooltip",
                    )),
                    control_width,
                    |ui| {
                        let rect = ui.max_rect();
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            crate::i18n::tr_catalog(lang, "text_expander.empty_rules_hint"),
                            FontId::proportional(metrics.value(12.0)),
                            app_muted_text(ui.visuals().dark_mode),
                        );
                    },
                );
                continue;
            }
            let TextExpanderPageRow::Rule(idx) = page_row else {
                continue;
            };
            let Some(original_rule) = self.app_settings.text_expansion_rules.get(idx).cloned()
            else {
                continue;
            };
            let mut rule = original_rule.clone();
            let mut delete_rule = false;
            let mut edit_rule = None;
            let mut changed = false;
            let issue = self.text_expander_rule_issue(idx, &rule);
            let label = format!(
                "{}{} {}",
                if issue.is_some() { "⚠ " } else { "" },
                crate::i18n::tr_catalog(lang, "text_expander.rule_label"),
                idx + 1
            );
            // The rule's text gets the available column space, not a fixed
            // compact slot that leaves long replacements needlessly clipped.
            let control_width = (content_width - metrics.value(104.0)).max(0.0);
            let rule_tooltip = issue
                .map(|key| crate::i18n::tr_catalog(lang, key))
                .unwrap_or_else(|| crate::i18n::tr_catalog(lang, "text_expander.rule_tooltip"));
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                content_width,
                row_height,
                label.as_str(),
                true,
                tooltip(rule_tooltip),
                control_width,
                |ui| {
                    let control_rect = ui.max_rect();
                    let field_height = metrics.settings_control_height();
                    let switch_size = metrics.size(34.0, 20.0);
                    let trigger_width = metrics.value(100.0).min(control_width * 0.28);
                    let delete_size = egui::vec2(metrics.value(30.0), field_height);
                    let gap = metrics.value(8.0);
                    let switch_gap = metrics.value(8.0);
                    let replacement_width = (control_width
                        - switch_size.x
                        - switch_gap
                        - trigger_width
                        - gap
                        - delete_size.x
                        - gap)
                        .max(0.0);
                    let top = control_rect.center().y - field_height / 2.0;
                    let switch_top = control_rect.center().y - switch_size.y / 2.0;
                    let mut x = control_rect.left();

                    let switch_rect =
                        egui::Rect::from_min_size(egui::pos2(x, switch_top), switch_size);
                    x += switch_size.x + switch_gap;
                    let trigger_rect = egui::Rect::from_min_size(
                        egui::pos2(x, top),
                        egui::vec2(trigger_width, field_height),
                    );
                    x += trigger_width + gap;
                    let replacement_rect = egui::Rect::from_min_size(
                        egui::pos2(x, top),
                        egui::vec2(replacement_width, field_height),
                    );
                    let delete_rect = egui::Rect::from_min_size(
                        egui::pos2(control_rect.right() - delete_size.x, top),
                        delete_size,
                    );

                    let mut rule_enabled = rule.enabled;
                    let mut switch_resp = None;
                    crate::ui_style::allocate_ui_at_rect(ui, switch_rect, |ui| {
                        switch_resp = Some(crate::ui_style::settings_switch_sized_stable(
                            ui,
                            ("text_expander_rule_enabled", idx),
                            &mut rule_enabled,
                            switch_size,
                        ).on_hover_text(crate::i18n::tr_catalog(lang, "text_expander.rule_enabled_tooltip")));
                    });
                    if switch_resp.is_some_and(|resp| resp.changed()) {
                        rule.enabled = rule_enabled;
                        changed = true;
                    }

                    let mut trigger_resp = None;
                    crate::ui_style::allocate_ui_at_rect(ui, trigger_rect, |ui| {
                        trigger_resp = Some(
                            crate::ui_style::modern_text_preview_field_sized(
                                ui,
                                ui.make_persistent_id(("text_expander_trigger", idx)),
                                &rule.trigger,
                                trigger_width,
                                field_height,
                                crate::i18n::tr_catalog(lang, "text_expander.trigger_hint"),
                            )
                            .on_hover_text(crate::i18n::tr_catalog(
                                lang,
                                "text_expander.trigger_tooltip",
                            )),
                        );
                    });
                    if let Some(resp) = trigger_resp {
                        if resp.clicked() {
                            edit_rule = Some(TextExpanderRuleField::Trigger);
                        }
                    }

                    let replacement_id = ui.make_persistent_id(("text_expander_replacement", idx));
                    let mut replacement_resp = None;
                    crate::ui_style::allocate_ui_at_rect(ui, replacement_rect, |ui| {
                        replacement_resp = Some(
                            super::text_expander_emoji::color_emoji_preview_field(
                                ui,
                                replacement_id,
                                &rule.replacement,
                                replacement_width,
                                field_height,
                                crate::i18n::tr_catalog(lang, "text_expander.replacement_hint"),
                            )
                            .on_hover_text(crate::i18n::tr_catalog(
                                lang,
                                "text_expander.replacement_tooltip",
                            )),
                        );
                    });
                    if let Some(resp) = replacement_resp {
                        if resp.clicked() {
                            edit_rule = Some(TextExpanderRuleField::Replacement);
                        }
                    }

                    let mut delete_clicked = false;
                    crate::ui_style::allocate_ui_at_rect(ui, delete_rect, |ui| {
                        delete_clicked =
                            crate::ui_style::modern_row_action_button(ui, "×", delete_size, true)
                                .on_hover_text(crate::i18n::tr_catalog(lang, "text_expander.delete_rule_tooltip"))
                                .clicked();
                    });
                    if delete_clicked {
                        delete_rule = true;
                    }
                },
            );

            if let Some(field) = edit_rule {
                self.open_text_expander_rule_editor(ui.ctx(), idx, field);
            }

            if delete_rule {
                if let Some((open_idx, field)) = self.text_expander_rule_editor {
                    if open_idx == idx {
                        self.text_expander_rule_editor = None;
                    } else if open_idx > idx {
                        self.text_expander_rule_editor = Some((open_idx - 1, field));
                    }
                }
                let removed_rule = self.app_settings.text_expansion_rules.remove(idx);
                self.text_expander_deleted_rules.push((idx, removed_rule));
                self.save_text_expander_settings();
            } else if changed && rule != original_rule {
                if let Some(stored_rule) = self.app_settings.text_expansion_rules.get_mut(idx) {
                    *stored_rule = rule;
                }
                self.queue_text_expander_settings_save();
            }
        }
    }
}
