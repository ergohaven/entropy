fn sm62_display_setting_tooltip(label: &str) -> Option<&'static str> {
    Some(match label {
        "Половинка" => "Выберите левую или правую половинку: её экран и настройки появятся рядом",
        "Half" => "Choose the left or right half to see its display preview and settings",
        "Режим по умолчанию" => "Что показывать на выбранном экране при обычной работе. «Выключен» гасит этот экран и его подсветку, не меняя сохранённую яркость",
        "Default mode" => "What the selected display shows during normal use. Off turns off this display and its backlight without changing the saved brightness",
        "Анимация ожидания через" => "Через какое время без нажатий включать анимацию корабля. «Без анимации» оставляет основной режим; в режиме «Корабль» анимация работает постоянно",
        "Enable standby mode after" => "How long to wait after the last key press before showing the spaceship animation. No animation keeps the default mode; Spaceship mode plays continuously",
        "Показывать раскладку при нажатии" => "При нажатии клавиши временно показывать окружающие её клавиши текущего слоя. В режиме «Раскладка» это отображение всегда включено",
        "Show layout on key press" => "Temporarily show nearby keys from the current layer when you press a key. This is always enabled in Layout mode",
        "Раскладка" => "Подписи клавиш на обоих экранах: английские или английские с дополнительными русскими буквами на основном слое. Язык ввода на компьютере не меняется",
        "Layout" => "Choose English key labels or English with added Russian letters on the base layer of both displays. This does not change the computer's input language",
        "Показывать раскладку в течение" => "Как долго оставлять изображение клавиш после отпускания клавиши, прежде чем вернуться к основному режиму. Применяется к обоим экранам",
        "Show layout for" => "How long to keep the key view after releasing a key before returning to the default mode. Applies to both displays",
        "Показывать текущую раскладку RU/EN" => "Показывать индикатор языка ввода, переданного компьютером, на обоих экранах. Индикатор не переключает язык ввода",
        "Show current layout RU/EN" => "Show the input language reported by the computer on both displays. The indicator does not switch the input language",
        "Дата на часах" => "Показывать дату рядом с часами на обоих экранах, когда выбран режим часов",
        "Date on clock" => "Show the date with the clock on both displays when Clock mode is selected",
        "Цветовая схема" => "Палитра обоих дисплеев, независимо от выбранной половинки",
        "Color scheme" => "Palette for both displays, regardless of the selected half",
        "Анимация звёзд" => "Движущийся звёздный фон в режимах часов и плеера на обоих экранах. На анимацию корабля не влияет",
        "Star animation" => "Animate the star background in Clock and Player modes on both displays. This does not affect the spaceship animation",
        _ => return None,
    })
}

// Shared editor only: the firmware retains its existing per-half fields.
// Rendering mixed stored values must not normalize or queue writes.
fn sm62_shared_toggle(
    ui: &mut egui::Ui,
    label: &str,
    id: &'static str,
    pair: Option<[u8; 2]>,
    russian: bool,
) -> Option<u8> {
    let width = ui.available_width();
    let mixed = pair.is_some_and(|p| p[0] != p[1]);
    let mut enabled = pair.is_some_and(|p| p.iter().all(|v| *v != 0));
    let mut picked = None;
    display_settings_row(ui, width, 54.0, label, true, 196.0, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let response = ui.add_enabled_ui(pair.is_some(), |ui| {
                crate::ui_style::settings_switch_sized_stable(ui, id, &mut enabled, Vec2::new(46.0,24.0))
            }).inner;
            if response.clicked() { picked = Some(u8::from(enabled)); }
            let disabled_tooltip = if pair.is_some() {
                sm62_display_setting_tooltip(label).unwrap_or_default()
            } else if russian {
                "Для этой настройки обновите прошивку SM62"
            } else {
                "Update SM62 firmware to enable this setting"
            };
            let response = response.on_disabled_hover_text(disabled_tooltip);
            if let Some(tooltip) = sm62_display_setting_tooltip(label) {
                response.on_hover_text(tooltip);
            }
            if mixed { ui.label(if russian { "Различаются" } else { "Mixed" }); }
        });
    });
    picked
}

fn split_display_group(ui: &mut egui::Ui, russian: bool, ru: &str, en: &str) {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    crate::ui_style::settings_list_group_heading(
        ui, ui.available_width(), metrics.settings_row_height(), if russian { ru } else { en },
    );
}

fn display_brightness_slider(
    ui: &mut egui::Ui,
    scale: f32,
    brightness: &mut u8,
) -> egui::Response {
    let value_color = Color32::from_gray(if ui.visuals().dark_mode { 230 } else { 55 });
    let value_width = 42.0 * scale;
    let track_width = (ui.available_width() - value_width - ui.spacing().item_spacing.x)
        .clamp(1.0, 146.0 * scale);
    ui.visuals_mut().selection.bg_fill = app_accent();
    ui.visuals_mut().widgets.active.bg_fill = app_accent();
    ui.visuals_mut().widgets.active.weak_bg_fill = app_accent();
    ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0_f32, app_accent());
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_sized(
            [value_width, 34.0 * scale],
            egui::Label::new(RichText::new(format!("{brightness}%")).size(12.0 * scale).color(value_color))
                .halign(egui::Align::RIGHT),
        );
        ui.spacing_mut().slider_width = track_width;
        ui.add_sized(
            [track_width, 34.0 * scale],
            egui::Slider::new(brightness, 0..=100)
                .step_by(1.0)
                .smart_aim(false)
                .show_value(false)
                .trailing_fill(true),
        )
    }).inner
}

const DISPLAY_TIMEOUT_MINUTES: [u16; 8] = [0, 1, 2, 5, 10, 15, 30, 60];

impl EntropyApp {
    fn draw_split_brightness_control(&self, ui: &mut egui::Ui, qsid: u16, current: u8) -> Option<u8> {
        let lang = self.app_settings.language;
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let width = ui.available_width();
        let draft_id = ui.make_persistent_id(("split_brightness_drag", self.settings_write_generation, qsid));
        let mut edit = None;
        let status_width = self.settings_write_status_width(metrics);
        display_settings_row(ui, width, metrics.settings_row_height(),
            crate::i18n::tr_catalog(lang, "display_settings.brightness"), true,
            metrics.value(200.0) + status_width, |ui| {
                let mut value = ui.ctx().data_mut(|data| data.remove_temp::<u8>(draft_id)).unwrap_or(current);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.draw_split_hardware_status(ui, qsid, metrics);
                    let response = display_brightness_slider(ui, metrics.scale, &mut value);
                    // A drag previews the value in the control, not a series of persistent SETs.
                    if ui.is_enabled() && response.is_pointer_button_down_on() {
                        ui.ctx().data_mut(|data| data.insert_temp(draft_id, value));
                    } else if ui.is_enabled() && (response.drag_stopped() || response.changed()) && value != current {
                        edit = Some(value);
                    }
                });
            });
        edit
    }

    fn draw_split_hardware_status(&self, ui: &mut egui::Ui, qsid: u16, metrics: crate::ui_style::ResponsiveMetrics) {
        if self.pending_settings_write_value(qsid).is_some()
            || !matches!(self.settings_write_status(qsid), Some(super::settings_write_queue::SettingsWriteStatus::Saved))
        {
            self.draw_settings_write_status(ui, qsid, metrics, false);
        } else {
            ui.allocate_space(egui::vec2(self.settings_write_status_width(metrics), metrics.settings_control_height()));
        }
    }

    fn draw_split_color_scheme(&self, ui: &mut egui::Ui, qsid: u16, current: u16) -> Option<u16> {
        let russian = self.app_settings.language == crate::i18n::Language::Russian;
        let labels = if russian {
            ["По умолчанию", "Янтарь", "Стальной синий", "Графит"]
        } else {
            ["Default", "Amber", "Steel blue", "Graphite"]
        }.map(str::to_owned);
        let mut picked = None;
        let width = ui.available_width();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let control_width = metrics.settings_control_width().min(width.max(1.0));
        display_settings_row(ui, width, metrics.settings_row_height(),
            if russian { "Цветовая схема" } else { "Color scheme" }, true,
            control_width + self.settings_write_status_width(metrics), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (_, choice) = crate::ui_style::modern_dropdown_select_sized(
                        ui, ui.make_persistent_id(("split_display_color_scheme", qsid)), &labels,
                        usize::from(current).min(labels.len() - 1), control_width,
                        metrics.settings_control_height(), metrics.settings_control_font_size(),
                    );
                    picked = choice.map(|index| index as u16).filter(|value| *value != current);
                    self.draw_split_hardware_status(ui, qsid, metrics);
                });
            });
        picked
    }

    fn draw_sm62_color_scheme(&mut self, ui: &mut egui::Ui) {
        let Some(old) = self.display_settings.sm62_color_scheme.map(u16::from) else { return; };
        let qsid = SM62_DISPLAY_SCHEME_QSID;
        let current = self.pending_settings_write_value(qsid).unwrap_or(old);
        if let Some(value) = self.draw_split_color_scheme(ui, qsid, current) {
            let label = if self.app_settings.language == crate::i18n::Language::Russian {
                "Цветовая схема"
            } else { "Color scheme" };
            self.queue_display_setting_write(label.to_owned(), qsid, old, value);
        }
    }

    fn draw_sm62_brightness_control(&mut self, ui: &mut egui::Ui) {
        if !self.display_settings.brightness_supported {
            return;
        }
        let qsid = SM62_DISPLAY_BRIGHTNESS_QSID;
        let old = u16::from(self.display_settings.confirmed_brightness);
        let current = self.pending_settings_write_value(qsid).unwrap_or(old) as u8;
        if let Some(value) = self.draw_split_brightness_control(ui, qsid, current) {
            self.queue_display_setting_write(
                crate::i18n::tr_catalog(self.app_settings.language, "display_settings.brightness").to_owned(),
                qsid, old, u16::from(value),
            );
        }
    }

    fn draw_split_display_timeout(&self, ui: &mut egui::Ui, qsid: u16, minutes: &[u16], selected: Option<usize>) -> Option<usize> {
        let lang = self.app_settings.language;
        let keys = [
            "display_settings.never", "display_settings.minute_1", "display_settings.minutes_2",
            "display_settings.minutes_5", "display_settings.minutes_10", "display_settings.minutes_15",
            "display_settings.minutes_30", "display_settings.minutes_60",
        ];
        let labels: Vec<String> = minutes.iter().map(|minute| {
            if let Some(index) = DISPLAY_TIMEOUT_MINUTES.iter().position(|v| v == minute) {
                crate::i18n::tr_catalog(lang, keys[index]).to_owned()
            } else if lang == crate::i18n::Language::Russian {
                format!("{minute} мин")
            } else {
                format!("{minute} min")
            }
        }).collect();
        let mut picked = None;
        let width = ui.available_width();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let control_width = metrics.settings_control_width().min(width.max(1.0));
        display_settings_row(ui, width, metrics.settings_row_height(),
            crate::i18n::tr_catalog(lang, "display_settings.display_timeout"), true,
            control_width + self.settings_write_status_width(metrics), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_enabled_ui(selected.is_some(), |ui| {
                        let (_, choice) = crate::ui_style::modern_dropdown_select_sized(
                            ui, ui.make_persistent_id(("split_display_timeout", qsid)), &labels,
                            selected.unwrap_or(4), control_width,
                            metrics.settings_control_height(), metrics.settings_control_font_size(),
                        );
                        picked = choice;
                    }).response.on_disabled_hover_text(if lang == crate::i18n::Language::Russian {
                        "Для этой настройки обновите прошивку SM62"
                    } else {
                        "Update SM62 firmware to enable this setting"
                    });
                    self.draw_split_hardware_status(ui, qsid, metrics);
                });
            });
        picked
    }

    fn draw_sm62_timeout_control(&mut self, ui: &mut egui::Ui) {
        let qsid = DISPLAY_TIMEOUT_QSID;
        let current = self.display_settings.display_timeout;
        let selected = self.display_settings.display_timeout_supported.then_some(usize::from(current));
        if let Some(index) = self.draw_split_display_timeout(ui, qsid, &DISPLAY_TIMEOUT_MINUTES, selected) {
            let old = u16::from(self.display_settings.confirmed_display_timeout);
            self.display_settings.display_timeout = index as u8;
            if self.explicit_display_setting_needs_write(qsid, old, index as u16) {
                self.queue_display_setting_write(
                    crate::i18n::tr_catalog(self.app_settings.language, "display_settings.display_timeout").to_owned(),
                    qsid, old, index as u16,
                );
            }
        }
    }
}

fn sm62_shared_controls(
    ui: &mut egui::Ui,
    side: usize,
    values: &mut [u8; 10],
    changed: &mut Vec<usize>,
    russian: bool,
    date: Option<&mut [u8; 2]>,
    hold: Option<&mut [u16; 2]>,
    language: Option<&mut [u8; 2]>,
    stars: Option<&mut [u8; 2]>,
) {
    split_display_shared_controls(ui, side, values, changed, russian, date, hold, language, stars, true, true, None);
}

fn split_display_shared_controls(
    ui: &mut egui::Ui,
    side: usize,
    values: &mut [u8; 10],
    changed: &mut Vec<usize>,
    russian: bool,
    date: Option<&mut [u8; 2]>,
    hold: Option<&mut [u16; 2]>,
    language: Option<&mut [u8; 2]>,
    stars: Option<&mut [u8; 2]>,
    layout_available: bool,
    show_unavailable: bool,
    appearance: Option<&mut dyn FnMut(&mut egui::Ui)>,
) {
    if !show_unavailable && !layout_available && date.is_none() && hold.is_none()
        && language.is_none() && stars.is_none() && appearance.is_none() {
        return;
    }
    ui.vertical_centered(|ui| {
        crate::ui_style::settings_section_header(
            ui,
            if russian {
                "Общие настройки экранов"
            } else {
                "Shared display settings"
            },
            if russian {
                "Изменения применяются к обоим экранам"
            } else {
                "Changes apply to both displays"
            },
        ).on_hover_text(if russian {
            "Эти настройки применяются сразу к обоим дисплеям, независимо от выбранной половинки"
        } else {
            "These settings apply to both displays, regardless of the selected half"
        });
    });
    if let Some(draw_appearance) = appearance {
        split_display_group(ui, russian, "Внешний вид", "Appearance");
        draw_appearance(ui);
    }
    if layout_available || show_unavailable || hold.is_some() || language.is_some() {
        split_display_group(ui, russian, "Раскладка и язык", "Layout and language");
    }
    if layout_available {
    let layout_labels = vec!["English".to_owned(), "English + Russian".to_owned()];
    let layout_selected = if values[4] == values[9] {
        values[4] as usize
    } else {
        usize::MAX
    };
    let layout_text = layout_labels.get(layout_selected).map(String::as_str)
        .unwrap_or(if russian { "Различаются" } else { "Mixed" });
    let width = ui.available_width();
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let control_width = metrics.settings_control_width().min(width.max(1.0));
    let mut picked_layout = None;
    display_settings_row(
        ui,
        width,
        54.0,
        if russian { "Раскладка" } else { "Layout" },
        true,
        control_width,
        |ui| {
            let id = ui.make_persistent_id("sm62_shared_layout");
            let response = crate::ui_style::modern_dropdown_button_sized(
                ui, id, layout_text, ui.visuals().text_color(), control_width,
                metrics.settings_control_height(), metrics.settings_control_font_size());
            picked_layout = crate::ui_style::modern_dropdown_popup_options(
                ui, id, &response, &layout_labels, layout_selected, control_width,
                metrics.settings_control_font_size());
        },
    );
    // Present the existing per-half Cyrillic flag as a shared layout choice.
    // Merely rendering a mixed pair must not normalize either stored value.
    if let Some(selected) = picked_layout {
        let value = selected as u8;
        for index in [4, 9] {
            if values[index] != value {
                values[index] = value;
                changed.push(index);
            }
        }
    }
    }
    if show_unavailable || hold.is_some() {
    let supported = hold.is_some();
    let pair = hold.as_deref().copied().unwrap_or([350;2]);
    let mixed = pair[0] != pair[1];
    let options: Vec<u16> = (300..=1000).step_by(100).collect();
    let labels: Vec<String> = options.iter().map(|n|format!("{n} {}",if russian {"мс"} else {"ms"})).collect();
    let selected = if mixed {usize::MAX} else {options.iter().position(|value|*value==pair[0]).unwrap_or(usize::MAX)};
    // Legacy values remain visible and untouched; they are not additional
    // selectable options and painting never clamps either half.
    let text = if mixed {if russian {"Различаются".to_owned()} else {"Mixed".to_owned()}}
        else {format!("{} {}",pair[0],if russian {"мс"} else {"ms"})};
    let mut picked = None;
    let width = ui.available_width();
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let control_width = metrics.settings_control_width().min(width.max(1.0));
    display_settings_row(ui,width,54.0,
        if russian { "Показывать раскладку в течение" } else { "Show layout for" },true,control_width,|ui| {
            ui.add_enabled_ui(supported,|ui| {
                let id=ui.make_persistent_id("sm62_shared_hold");
                let response=crate::ui_style::modern_dropdown_button_sized(ui,id,&text,ui.visuals().text_color(),control_width,metrics.settings_control_height(),metrics.settings_control_font_size());
                #[cfg(test)]
                ui.ctx().data_mut(|data|data.insert_temp(egui::Id::unique("sm62_hold_render_trigger"),response.rect));
                picked=crate::ui_style::modern_dropdown_popup_options(ui,id,&response,&labels,selected,control_width,metrics.settings_control_font_size());
                if mixed {response.on_hover_text(if russian {
                    format!("Левый: {} мс; правый: {} мс. Новое значение применяется к обоим.",pair[0],pair[1])
                } else {format!("Left: {} ms; right: {} ms. Editing applies to both.",pair[0],pair[1])});}
            });
        });
    if let Some(index)=picked {if let Some(pair)=hold {pair.fill(options[index]);}}
    }
    if show_unavailable || language.is_some() {
    if let Some(value) = sm62_shared_toggle(
        ui,
        if russian {
            "Показывать текущую раскладку RU/EN"
        } else {
            "Show current layout RU/EN"
        },
        "sm62_shared_language",
        language.as_deref().copied(),
        russian,
    ) {
        if let Some(pair) = language {
            pair.fill(value);
        }
    }
    }
    if show_unavailable || date.is_some() || stars.is_some() {
        split_display_group(ui, russian, "Часы и плеер", "Clock and player");
    }
    if show_unavailable || date.is_some() {
    if let Some(value) = sm62_shared_toggle(
        ui,
        if russian {
            "Дата на часах"
        } else {
            "Date on clock"
        },
        "sm62_shared_date",
        date.as_deref().copied(),
        russian,
    ) {
        if let Some(pair) = date {
            pair.fill(value);
        }
    }
    }
    if show_unavailable || stars.is_some() {
    // The selected half's ship scene owns its stars. Keep the saved shared
    // preference intact so Clock/Player can use it when selected again.
    let picked_stars = ui.add_enabled_ui(values[side * 5] != 2, |ui| {
        sm62_shared_toggle(
            ui,
            if russian { "Анимация звёзд" } else { "Star animation" },
            "sm62_shared_stars",
            stars.as_deref().copied(),
            russian,
        )
    }).inner;
    if let Some(value) = picked_stars {
        if let Some(pair) = stars {
            pair.fill(value);
        }
    }
    }
}

#[cfg(test)]
mod sm62_star_controls_tests {
    use super::*;

    #[test]
    fn selected_ship_scene_disables_stars_without_changing_saved_preference() {
        for side in 0..2 {
            for mode in [0, 1, 2] {
                for russian in [false, true] {
                    for initial in [[0, 1], [1, 1]] {
                        let ctx = egui::Context::default();
                        let mut values = [0, 0, 20, 1, 1, 2, 1, 20, 1, 1];
                        values[side * 5] = mode;
                        values[(1 - side) * 5] = if mode == 2 { 0 } else { 2 };
                        let before = values;
                        let mut stars = initial;
                        let mut changed = Vec::new();
                        let mut draw = |events| {
                            crate::app::discard_texture_deltas(ctx.run_pass(egui::RawInput {
                                events,
                                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 1000.0))),
                                ..Default::default()
                            }, |ctx| {
                                ctx.root_ui(|ui| egui::CentralPanel::default().show(ui, |ui| {
                                    sm62_shared_controls(ui, side, &mut values, &mut changed, russian, None, None, None, Some(&mut stars));
                                }));
                            }))
                        };
                        draw(vec![]);
                        let output = draw(vec![]);
                        let label = if russian { "Анимация звёзд" } else { "Star animation" };
                        let y = output.shapes.iter().find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.job.text == label => Some(text.pos.y + text.galley.size().y / 2.0),
                            _ => None,
                        }).expect("star row label");
                        let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect) if rect.rect.width() == 46.0 && rect.rect.height() == 24.0 && (rect.rect.center().y - y).abs() < 8.0 => Some(rect.rect.center()),
                            _ => None,
                        }).expect("star switch in its labeled row");
                        draw(vec![egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() },
                            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
                        drop(draw);
                        assert_eq!(values, before);
                        assert!(changed.is_empty());
                        assert_eq!(stars, if mode == 2 { initial } else { [u8::from(!initial.iter().all(|value| *value != 0)); 2] }, "side={side} mode={mode} russian={russian}");
                    }
                }
            }
        }
    }
}
