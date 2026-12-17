use super::*;

pub(super) fn led_palette_option(
    language: crate::i18n::Language,
    index: u8,
) -> crate::ui_style::SettingsPaletteOption {
    crate::ui_style::SettingsPaletteOption {
        label: crate::i18n::tr_text(language, layer_led_palette_name(index)),
        color: layer_led_palette_color(index),
        off: index == 0,
    }
}

#[derive(Clone, Copy)]
enum LayerLedRow {
    Group(&'static str),
    Brightness,
    Timeout,
    BtProfileColor(usize),
    LayerColor(usize),
}

#[derive(Clone, Copy)]
enum LayerLedColorTarget {
    BtProfile(usize),
    Layer(usize),
}

impl EntropyApp {
    pub(super) fn draw_layer_led_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
    ) {
        let lang = self.app_settings.language;
        let hid_ready = self.qmk_setting_transport_available();

        settings_page(
            ui,
            content_rect,
            crate::i18n::tr(lang, crate::i18n::Key::LayerLedsTitle),
            crate::i18n::tr(lang, crate::i18n::Key::LayerLedsDescription),
            |ui| {
                if !self.layer_led_settings.supported {
                    crate::ui_style::modal_empty_state(
                        ui,
                        crate::i18n::tr(lang, crate::i18n::Key::LayerLedsUnavailable),
                        Some(crate::i18n::tr(lang, crate::i18n::Key::LayerLedsEnableHint)),
                    );
                    return;
                }

                if !hid_ready {
                    crate::ui_style::modal_empty_state(
                        ui,
                        crate::i18n::tr(lang, crate::i18n::Key::LayerLedsConnect),
                        None,
                    );
                    return;
                }

                let rows = self.layer_led_rows();
                let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
                let list = allocate_adaptive_settings_list_viewport(
                    ui,
                    "layer_led_settings",
                    metrics,
                    rows.len(),
                    0.0,
                );
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(list.viewport);
                    ui.set_min_size(list.content_rect.size());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.draw_layer_led_editor_content(
                        ui,
                        list.first_visible_row..list.last_visible_row,
                        list.row_content_width,
                        list.row_height,
                        list.suppress_tooltips,
                        &rows,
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
            },
        );
    }

    fn layer_led_rows(&self) -> Vec<LayerLedRow> {
        let mut rows = Vec::new();
        let has_controls = self.layer_led_settings.brightness.is_some()
            || self.layer_led_settings.timeout.is_some();
        let has_profiles = !self.layer_led_settings.bt_profile_colors.is_empty();
        let has_layers = !self.layer_led_settings.layer_colors.is_empty();
        let show_groups = [has_controls, has_profiles, has_layers]
            .into_iter()
            .filter(|&present| present)
            .count()
            > 1;

        if show_groups && has_controls {
            rows.push(LayerLedRow::Group("device_sections.led_behavior"));
        }
        if self.layer_led_settings.brightness.is_some() {
            rows.push(LayerLedRow::Brightness);
        }
        if self.layer_led_settings.timeout.is_some() {
            rows.push(LayerLedRow::Timeout);
        }
        if show_groups && has_profiles {
            rows.push(LayerLedRow::Group(
                "device_sections.bluetooth_profile_colors",
            ));
        }
        rows.extend(
            (0..self.layer_led_settings.bt_profile_colors.len()).map(LayerLedRow::BtProfileColor),
        );
        if show_groups && has_layers {
            rows.push(LayerLedRow::Group("device_sections.layer_colors"));
        }
        rows.extend((0..self.layer_led_settings.layer_colors.len()).map(LayerLedRow::LayerColor));
        rows
    }

    fn draw_layer_led_editor_content(
        &mut self,
        ui: &mut egui::Ui,
        row_range: std::ops::Range<usize>,
        content_width: f32,
        row_height: f32,
        suppress_tooltips: bool,
        rows: &[LayerLedRow],
    ) {
        let scale = (row_height / 54.0).clamp(1.0, 1.12);
        let slider_width = 168.0 * scale;
        let value_width = 42.0 * scale;
        let slider_size = [slider_width, 18.0 * scale];
        let slider_control_width = slider_width + value_width;
        let swatch_width = crate::ui_style::settings_palette_swatch_size(scale).x;

        for row_idx in row_range {
            let Some(row) = rows.get(row_idx).copied() else {
                continue;
            };
            match row {
                LayerLedRow::Group(key) => {
                    crate::ui_style::settings_list_group_heading(
                        ui,
                        content_width,
                        row_height,
                        crate::i18n::tr_catalog(self.app_settings.language, key),
                    );
                }
                LayerLedRow::Brightness => {
                    let Some(setting) = self.layer_led_settings.brightness.clone() else {
                        continue;
                    };
                    let brightness_max = setting.max.max(1) as f32;
                    let displayed_value = self
                        .pending_settings_write_value(setting.qsid)
                        .unwrap_or(setting.value);
                    let mut value = (displayed_value as f32 / brightness_max * 100.0)
                        .round()
                        .clamp(0.0, 100.0);
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        content_width,
                        row_height,
                        crate::i18n::tr_catalog(
                            self.app_settings.language,
                            "advanced_settings.led_brightness",
                        ),
                        true,
                        if suppress_tooltips {
                            None
                        } else {
                            Some(crate::i18n::tr_catalog(
                                self.app_settings.language,
                                "advanced_settings.global_led_brightness_for_layer_color_lighting",
                            ))
                        },
                        slider_control_width,
                        |ui| {
                            let value_text = format!("{}%", value.round() as u8);
                            if self.draw_layer_led_slider_control(
                                ui,
                                scale,
                                row_height,
                                slider_width,
                                value_width,
                                slider_size,
                                &mut value,
                                0.0..=100.0,
                                value_text,
                                app_accent().gamma_multiply(0.5),
                                None,
                                suppress_tooltips,
                            ) {
                                let new_value = ((value / 100.0) * brightness_max)
                                    .round()
                                    .clamp(0.0, brightness_max)
                                    as u16;
                                if new_value != displayed_value {
                                    self.write_layer_led_numeric(
                                        setting.qsid,
                                        setting.width,
                                        setting.value,
                                        new_value,
                                        "Layer LED brightness",
                                    );
                                }
                            }
                        },
                    );
                }
                LayerLedRow::Timeout => {
                    let Some(setting) = self.layer_led_settings.timeout.clone() else {
                        continue;
                    };
                    let displayed_value = self
                        .pending_settings_write_value(setting.qsid)
                        .unwrap_or(setting.value);
                    let mut value = displayed_value as f32;
                    let timeout_unit = self.layer_led_settings.timeout_unit;
                    let tooltip_key = match timeout_unit {
                        LayerLedTimeoutUnit::Seconds => "advanced_settings.seconds_before_leds_turn_off_automatically_0_disables_timeout",
                        LayerLedTimeoutUnit::Minutes => "advanced_settings.minutes_before_leds_turn_off_automatically_0_disables_timeout",
                    };
                    let unit = match timeout_unit {
                        LayerLedTimeoutUnit::Seconds => SettingsFieldUnit::Seconds,
                        LayerLedTimeoutUnit::Minutes => SettingsFieldUnit::Minutes,
                    };
                    let suffix = match timeout_unit {
                        LayerLedTimeoutUnit::Seconds => "s",
                        LayerLedTimeoutUnit::Minutes => "m",
                    };
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        content_width,
                        row_height,
                        crate::i18n::tr_catalog(
                            self.app_settings.language,
                            "advanced_settings.led_timeout",
                        ),
                        true,
                        if suppress_tooltips {
                            None
                        } else {
                            Some(crate::i18n::tr_catalog(
                                self.app_settings.language,
                                tooltip_key,
                            ))
                        },
                        slider_control_width,
                        |ui| {
                            let raw_value = value.round() as u16;
                            let value_text = setting
                                .variants
                                .get(raw_value as usize)
                                .cloned()
                                .unwrap_or_else(|| {
                                    if raw_value == 0 {
                                        crate::i18n::tr_catalog(
                                            self.app_settings.language,
                                            "advanced_settings.off",
                                        )
                                        .to_string()
                                    } else {
                                        format!("{raw_value}{suffix}")
                                    }
                                });
                            if self.draw_layer_led_slider_control(
                                ui,
                                scale,
                                row_height,
                                slider_width,
                                value_width,
                                slider_size,
                                &mut value,
                                0.0..=setting.max.max(1) as f32,
                                value_text,
                                if ui.visuals().dark_mode {
                                    Color32::from_rgb(92, 92, 96)
                                } else {
                                    Color32::from_rgb(190, 184, 182)
                                },
                                Some(unit),
                                suppress_tooltips,
                            ) {
                                let new_value = value.round().clamp(0.0, setting.max as f32) as u16;
                                if new_value != displayed_value {
                                    self.write_layer_led_numeric(
                                        setting.qsid,
                                        setting.width,
                                        setting.value,
                                        new_value,
                                        "Layer LED timeout",
                                    );
                                }
                            }
                        },
                    );
                }
                LayerLedRow::BtProfileColor(profile) => {
                    let Some(setting) = self
                        .layer_led_settings
                        .bt_profile_colors
                        .get(profile)
                        .cloned()
                    else {
                        continue;
                    };
                    let profile_text = profile.to_string();
                    let label = crate::i18n::tr_catalog_format(
                        self.app_settings.language,
                        "advanced_settings.bt_profile_color",
                        &[("profile", profile_text.as_str())],
                    );
                    let tooltip = crate::i18n::tr_catalog_format(
                        self.app_settings.language,
                        "advanced_settings.led_palette_color_for_bluetooth_profile",
                        &[("profile", profile_text.as_str())],
                    );
                    self.draw_layer_led_color_row(
                        ui,
                        content_width,
                        row_height,
                        suppress_tooltips,
                        swatch_width,
                        scale,
                        &label,
                        &tooltip,
                        LayerLedColorTarget::BtProfile(profile),
                        setting,
                    );
                }
                LayerLedRow::LayerColor(layer) => {
                    let Some(setting) = self.layer_led_settings.layer_colors.get(layer).cloned()
                    else {
                        continue;
                    };
                    let label = self.layer_led_layer_label(layer);
                    let tooltip =
                        if matches!(self.app_settings.language, crate::i18n::Language::Russian) {
                            format!("Цвет подсветки, когда активен слой {layer}")
                        } else {
                            format!("LED palette color used when layer {layer} is active")
                        };
                    self.draw_layer_led_color_row(
                        ui,
                        content_width,
                        row_height,
                        suppress_tooltips,
                        swatch_width,
                        scale,
                        &label,
                        &tooltip,
                        LayerLedColorTarget::Layer(layer),
                        setting,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_layer_led_slider_control(
        &self,
        ui: &mut egui::Ui,
        scale: f32,
        row_height: f32,
        slider_width: f32,
        value_width: f32,
        slider_size: [f32; 2],
        value: &mut f32,
        range: std::ops::RangeInclusive<f32>,
        value_text: String,
        slider_fill: Color32,
        unit: Option<SettingsFieldUnit>,
        suppress_tooltips: bool,
    ) -> bool {
        ui.spacing_mut().item_spacing.x = 0.0;
        let dark = ui.visuals().dark_mode;
        ui.visuals_mut().selection.bg_fill = slider_fill;
        ui.visuals_mut().widgets.active.bg_fill = slider_fill;
        ui.visuals_mut().widgets.active.weak_bg_fill = slider_fill;
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0_f32, slider_fill);
        let mut changed = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_sized(
                [value_width, row_height],
                egui::Label::new(RichText::new(value_text).size(12.0 * scale).color(if dark {
                    Color32::from_gray(230)
                } else {
                    Color32::from_gray(55)
                }))
                .halign(egui::Align::RIGHT),
            );
            ui.spacing_mut().slider_width = slider_width;
            let slider = egui::Slider::new(value, range)
                .step_by(1.0)
                .show_value(false)
                .trailing_fill(true);
            let resp = ui.add_sized(slider_size, slider);
            let resp = if let Some(unit) = unit {
                settings_field_unit_tooltip(
                    resp,
                    self.app_settings.language,
                    suppress_tooltips,
                    unit,
                )
            } else {
                resp
            };
            changed = resp.changed();
        });
        changed
    }

    fn layer_led_layer_label(&self, layer: usize) -> String {
        self.layer_names
            .get(layer)
            .map(|name| name.trim())
            .filter(|name| !name.is_empty() && *name != layer.to_string())
            .map(|name| {
                let visible: String = name.chars().take(22).collect();
                if matches!(self.app_settings.language, crate::i18n::Language::Russian) {
                    format!("Слой {layer}: {visible}")
                } else {
                    format!("Layer {layer}: {visible}")
                }
            })
            .unwrap_or_else(|| {
                if matches!(self.app_settings.language, crate::i18n::Language::Russian) {
                    format!("Цвет слоя {layer}")
                } else {
                    format!("Layer {layer} color")
                }
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_layer_led_color_row(
        &mut self,
        ui: &mut egui::Ui,
        content_width: f32,
        row_height: f32,
        suppress_tooltips: bool,
        swatch_width: f32,
        scale: f32,
        label: &str,
        tooltip: &str,
        target: LayerLedColorTarget,
        setting: LayerLedColorSetting,
    ) {
        let qsids = setting.all_qsids().collect::<Vec<_>>();
        let current = self
            .pending_settings_write_value(setting.qsid)
            .unwrap_or(setting.value as u16)
            .min((LAYER_LED_PALETTE.len() - 1) as u16) as u8;
        crate::ui_style::settings_list_row_with_tooltip(
            ui,
            content_width,
            row_height,
            label,
            true,
            if suppress_tooltips {
                None
            } else {
                Some(tooltip)
            },
            swatch_width,
            |ui| {
                let popup_id = match target {
                    LayerLedColorTarget::BtProfile(profile) => {
                        ui.make_persistent_id(("layer_led_bt_profile_color_picker", profile))
                    }
                    LayerLedColorTarget::Layer(layer) => {
                        ui.make_persistent_id(("layer_led_layer_color_picker", layer))
                    }
                };
                let options: [_; LAYER_LED_PALETTE.len()] = std::array::from_fn(|index| {
                    led_palette_option(self.app_settings.language, index as u8)
                });
                if let Some(picked) = crate::ui_style::settings_palette_picker(
                    ui,
                    popup_id,
                    scale,
                    current as usize,
                    &options,
                ) {
                    self.write_layer_led_color(&qsids, setting.value, picked as u8);
                }
            },
        );
    }

    fn write_layer_led_color(&mut self, qsids: &[u16], old_value: u8, value: u8) {
        for qsid in qsids {
            self.queue_layer_led_setting_write(
                "Layer LED color".to_owned(),
                *qsid,
                1,
                old_value as u16,
                value as u16,
            );
        }
    }

    fn write_layer_led_numeric(
        &mut self,
        qsid: u16,
        width: u8,
        old_value: u16,
        value: u16,
        label: &str,
    ) {
        self.queue_layer_led_setting_write(label.to_owned(), qsid, width, old_value, value);
    }
}
