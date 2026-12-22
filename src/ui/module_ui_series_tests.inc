fn series_ui_app(
    definition: &serde_json::Value,
    firmware: FirmwareProtocol,
    side: usize,
    module: u16,
    mode: u16,
) -> EntropyApp {
    let mut app = phenom_speed_app();
    let mut layout = crate::keyboard::KeyboardLayout::from_vial_json(definition).unwrap();
    layout.firmware = firmware;
    app.layout = Some(layout);
    app.module_settings =
        EntropyApp::module_settings_from_definition(definition, &(0..500).collect::<Vec<_>>());
    app.module_settings.set_selected_module_group(side);
    let selector = app.module_settings.groups[side]
        .module_selector_field()
        .unwrap()
        .qsid;
    app.module_settings.set_value(selector, module);
    app.module_settings.set_value(134 + side as u16, mode);
    app
}

fn k04_power_definition(mut definition: serde_json::Value) -> serde_json::Value {
    for (side, qsid) in [153, 154].into_iter().enumerate() {
        definition["settings"][side]["fields"].as_array_mut().unwrap().push(
            serde_json::json!({"type": "boolean", "title": "Touchpad power saving", "qsid": qsid, "bit": 0}),
        );
    }
    definition
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn k04_touchpad_power_painted_next_to_gestures_with_localized_help() {
    for (name, definition) in k04_slider_definitions() {
        let definition = k04_power_definition(definition);
        for side in 0..=1 {
            for (lang, label, hint) in [
                (
                    crate::i18n::Language::English,
                    "Touchpad power saving",
                    "Turn on for longer battery life, or turn off for a more responsive first touchpad movement.",
                ),
                (
                    crate::i18n::Language::Russian,
                    "Режим энергосбережения",
                    "Включите для большей автономности АКБ, выключите для отзывчивости первого движения тачпада",
                ),
            ] {
                let mut app = series_ui_app(&definition, FirmwareProtocol::Rynk, side, 3, 0);
                app.app_settings.language = lang;
                let kind = app.module_settings.groups[side].kind;
                let gestures = app.module_setting_label(kind, "Touch gestures");
                let axis = app.module_setting_label(kind, "Touch axis");
                let before = app.module_settings.values.clone();
                let ctx = egui::Context::default();
                let mut painted = vec![];
                for _ in 0..6 {
                    painted = phenom_page_frame(&mut app, &ctx, vec![]);
                }
                let row = |text: &str| {
                    painted
                        .iter()
                        .find(|(s, _)| s == text)
                        .unwrap_or_else(|| panic!("{name} side {side}: missing {text}"))
                        .1
                };
                let pos = row(label).center();
                assert!(
                    row(&gestures).center().y < pos.y && pos.y < row(&axis).center().y,
                    "{name} side {side}: power saving must follow gestures before rotation"
                );
                ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
                for _ in 0..12 {
                    painted =
                        phenom_page_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos)]);
                }
                assert!(
                    painted.iter().any(|(s, _)| s == hint.trim_end_matches('.')),
                    "missing help: {hint}"
                );
                assert_eq!(app.module_settings.values, before);
                assert!(app.settings_write_task.is_none());
            }
        }
    }
}

#[test]
fn k04_touchpad_power_requires_series_advertisement_and_selected_touchpad() {
    for (name, original) in k04_slider_definitions() {
        let candidate = k04_power_definition(original.clone());
        let mut malformed = candidate.clone();
        malformed["settings"][0]["fields"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["bit"] = 1.into();
        for (definition, firmware, supported, valid_side_mask) in [
            (&candidate, FirmwareProtocol::Rynk, true, 0b11),
            (&original, FirmwareProtocol::Rynk, true, 0b00),
            (&candidate, FirmwareProtocol::Rynk, false, 0b00),
            (&malformed, FirmwareProtocol::Rynk, true, 0b10),
            (&candidate, FirmwareProtocol::Vial, true, 0b00),
        ] {
            for side in 0..=1 {
                for module in 0..=3 {
                    let mut app = series_ui_app(definition, firmware, side, module, 0);
                    if !supported {
                        app.module_settings = EntropyApp::module_settings_from_definition(
                            definition,
                            &(0..500)
                                .filter(|id| !matches!(*id, 153 | 154))
                                .collect::<Vec<_>>(),
                        );
                        app.module_settings.set_selected_module_group(side);
                        app.module_settings.set_value(149 + side as u16, module);
                    }
                    let observed: Vec<_> = app
                        .module_settings_rows()
                        .into_iter()
                        .filter_map(|row| {
                            let ModuleSettingsRow::Field {
                                group_idx,
                                field_idx,
                            } = row
                            else {
                                return None;
                            };
                            let field = &app.module_settings.groups[group_idx].fields[field_idx];
                            field
                                .title
                                .eq_ignore_ascii_case("Touchpad power saving")
                                .then_some((group_idx, field.qsid))
                        })
                        .collect();
                    let valid_side = valid_side_mask & (1 << side) != 0;
                    let expected = if valid_side && module == 3 {
                        vec![(side, 153 + side as u16)]
                    } else {
                        vec![]
                    };
                    assert_eq!(
                        observed, expected,
                        "{name} side {side} module {module} {firmware:?}, valid descriptor: {valid_side}"
                    );
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn k04_touchpad_power_switch_writes_one_side_and_reloads_both() {
    use crate::rynk::session::testing::{Stored, board, link};
    use rmk_types_rynk::protocol::rynk::Cmd;

    let definition = k04_power_definition(k04_slider_definitions().remove("vial.json").unwrap());
    for side in 0..=1 {
        let id = 153 + side as u16;
        let other_id = 154 - side as u16;
        let mut stored = Stored::new(8, 8, 1);
        stored.settings.extend([(id, vec![1]), (other_id, vec![1])]);
        let (board, state) = board(stored);
        let session = crate::rynk::session::RynkSession::new(link("k04-touchpad-power", &board));
        let mut app = series_ui_app(&definition, FirmwareProtocol::Rynk, side, 3, 0);
        let loaded = EntropyApp::read_module_settings(&definition, &[id, other_id], &session);
        assert_eq!((loaded.value(id), loaded.value(other_id)), (1, 1));
        app.module_settings.set_value(id, loaded.value(id));
        app.hid_device = Some(session.into());
        let field_idx = app.module_settings.groups[side]
            .fields
            .iter()
            .position(|f| f.qsid == id)
            .unwrap();
        let ctx = egui::Context::default();
        let pos = std::cell::Cell::new(egui::Pos2::ZERO);
        let frame = |app: &mut EntropyApp, events| {
            crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let start = ui.next_widget_position();
                    let half_switch_width =
                        crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx()).value(23.0);
                    pos.set(start + egui::vec2(700.0 - half_switch_width, 24.0));
                    app.draw_module_settings_field_row(ui, side, field_idx, 700.0, 48.0, false);
                },
            ));
        };
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        assert!(state.lock().unwrap().writes().is_empty());
        for (index, raw) in [0, 1].into_iter().enumerate() {
            for pressed in [true, false] {
                frame(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(pos.get()),
                        egui::Event::PointerButton {
                            pos: pos.get(),
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            assert_eq!(app.pending_settings_write_value(id), Some(raw));
            drain_hid_writes(&mut app, &ctx);
            assert_eq!(
                state.lock().unwrap().writes(),
                vec![Cmd::SetSetting; index + 1]
            );
            let session = app.hid_device.as_ref().unwrap().as_rynk().unwrap();
            let loaded = EntropyApp::read_module_settings(&definition, &[id, other_id], session);
            assert_eq!((loaded.value(id), loaded.value(other_id)), (raw, 1));
        }
    }
}

#[test]
fn module_series_k04_rmk_all_six_descriptors_order_copy_and_painted_controls() {
    let definitions: std::collections::BTreeMap<String, serde_json::Value> = serde_json::from_str(
        include_str!("../../tests/fixtures/k04-rmk-module-ui-series.json"),
    )
    .unwrap();
    assert_eq!(definitions.len(), 6);
    let phenom: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/phenom-qmk-settings-a39f2668.json"
    ))
    .unwrap();
    for (variant, definition) in definitions {
        for language in [
            crate::i18n::Language::Russian,
            crate::i18n::Language::English,
        ] {
            for side in 0..=1 {
                for (k_module, p_module) in [(2, 1), (3, 2)] {
                    for mode in 0..=3 {
                        let mut app = series_ui_app(
                            &definition,
                            FirmwareProtocol::Rynk,
                            side,
                            k_module,
                            mode,
                        );
                        let mut reference = phenom_speed_app();
                        reference.module_settings = EntropyApp::module_settings_from_definition(
                            &phenom,
                            &(0..500).collect::<Vec<_>>(),
                        );
                        reference.module_settings.set_selected_module_group(side);
                        reference
                            .module_settings
                            .set_value(372 + side as u16, p_module);
                        app.app_settings.language = language;
                        reference.app_settings.language = language;
                        let before = app.module_settings.values.clone();
                        let owners = format!("{:?}", app.module_settings.groups);
                        let kind = app.module_settings.groups[side].kind;
                        let fields = app.module_settings.groups[side].fields.clone();
                        for field in &fields {
                            assert_eq!(
                                app.module_setting_label(kind, &field.title),
                                reference.module_setting_label(kind, &field.title),
                                "{variant}: {}",
                                field.title
                            );
                            assert_eq!(
                                app.module_setting_tooltip(kind, field),
                                reference.module_setting_tooltip(kind, field),
                                "{variant}: {}",
                                field.title
                            );
                            // Sliders are approved; Phenom's rotation origins remain excluded.
                            assert!(!app.phenom_ball_rotation_field(kind, field));
                            assert!(!app.phenom_left_touch_rotation_field(kind, field));
                            assert_eq!(
                                app.phenom_mode_speed_field(kind, field),
                                (124..=129).contains(&field.qsid)
                            );
                        }
                        let auto = app
                            .module_settings
                            .groups
                            .iter()
                            .find(|g| g.kind == ModuleSettingsGroupKind::AutoLayer)
                            .unwrap();
                        for field in &auto.fields {
                            assert_eq!(
                                app.module_setting_label(auto.kind, &field.title),
                                reference.module_setting_label(auto.kind, &field.title)
                            );
                            assert_eq!(
                                app.module_setting_tooltip(auto.kind, field),
                                reference.module_setting_tooltip(auto.kind, field)
                            );
                            assert_eq!(
                                app.phenom_auto_timeout_field(auto.kind, field),
                                field.qsid == 324,
                                "K04 keeps its six advertised preset indices"
                            );
                        }
                        let rows = app.module_settings_rows();
                        let visible: Vec<_> = rows
                            .iter()
                            .filter_map(|row| {
                                if let ModuleSettingsRow::Field {
                                    group_idx,
                                    field_idx,
                                } = row
                                {
                                    Some((
                                        *group_idx,
                                        app.module_settings.groups[*group_idx].fields[*field_idx]
                                            .title
                                            .as_str(),
                                    ))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        let position = |title: &str| {
                            visible
                                .iter()
                                .position(|(_, t)| t.eq_ignore_ascii_case(title))
                                .unwrap()
                        };
                        let shared = if k_module == 2 {
                            vec!["Module", "Ball DPI", "Acceleration", "Ball axis", "Mode"]
                        } else {
                            vec![
                                "Module",
                                "Touch DPI",
                                "Acceleration",
                                "Touch gestures",
                                "Touch axis",
                                "Mode",
                            ]
                        };
                        let places: Vec<_> = shared.iter().map(|t| position(t)).collect();
                        assert!(
                            places.windows(2).all(|p| p[0] < p[1]),
                            "{variant}: {visible:?}"
                        );
                        assert!(position("Sticky mode") > position("Auto layer timeout"));
                        assert!(position("Auto layer timeout") > position("Auto layer"));
                        let ctx = egui::Context::default();
                        let mut painted = vec![];
                        for _ in 0..6 {
                            painted = phenom_page_frame(&mut app, &ctx, vec![]);
                        }
                        let ys: Vec<_> = shared
                            .iter()
                            .map(|t| {
                                let label = app.module_setting_label(kind, t);
                                painted
                                    .iter()
                                    .find(|(s, _)| s == &label)
                                    .unwrap_or_else(|| panic!("{variant}: missing {label}"))
                                    .1
                                    .center()
                                    .y
                            })
                            .collect();
                        assert!(ys.windows(2).all(|p| p[0] < p[1]));
                        if mode == 0 {
                            ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
                            let rotation = if k_module == 2 {
                                "Ball axis"
                            } else {
                                "Touch axis"
                            };
                            let field = fields.iter().find(|f| f.title == rotation).unwrap();
                            let label = app.module_setting_label(kind, rotation);
                            let hint = app.module_setting_tooltip(kind, field);
                            let pos = painted
                                .iter()
                                .find(|(s, _)| s == &label)
                                .unwrap()
                                .1
                                .center();
                            for _ in 0..12 {
                                painted = phenom_page_frame(
                                    &mut app,
                                    &ctx,
                                    vec![egui::Event::PointerMoved(pos)],
                                );
                            }
                            assert!(
                                painted.iter().any(|(s, _)| s == &hint),
                                "{variant}: missing hover {hint}"
                            );
                        }
                        assert_eq!(app.module_settings.values, before);
                        assert_eq!(format!("{:?}", app.module_settings.groups), owners);
                    }
                }
            }
        }
    }
}

#[test]
fn module_series_phenom_family_keeps_presentation_and_k04_vial_remains_original() {
    let phenom: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/phenom-qmk-settings-a39f2668.json"
    ))
    .unwrap();
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        let mut app = phenom_speed_app();
        app.layout.as_mut().unwrap().name = name.into();
        app.module_settings =
            EntropyApp::module_settings_from_definition(&phenom, &(0..500).collect::<Vec<_>>());
        app.module_settings.set_value(372, 1);
        let rows = app.module_settings_field_rows(
            0,
            Some(ModuleDeviceKind::Trackball),
            Some(PointerModeKind::Normal),
        );
        let titles: Vec<_> = rows
            .iter()
            .filter_map(|r| {
                if let ModuleSettingsRow::Field { field_idx, .. } = r {
                    Some(
                        app.module_settings.groups[0].fields[*field_idx]
                            .title
                            .as_str(),
                    )
                } else {
                    None
                }
            })
            .collect();
        assert!(
            titles.iter().position(|s| *s == "Ball DPI") < titles.iter().position(|s| *s == "Mode")
        );
    }
    let defs: std::collections::BTreeMap<String, serde_json::Value> = serde_json::from_str(
        include_str!("../../tests/fixtures/k04-rmk-module-ui-series.json"),
    )
    .unwrap();
    for def in defs.values() {
        let app = series_ui_app(def, FirmwareProtocol::Vial, 0, 2, 0);
        let rows = app.module_settings_field_rows(
            0,
            Some(ModuleDeviceKind::Trackball),
            Some(PointerModeKind::Normal),
        );
        let ids: Vec<_> = rows
            .iter()
            .filter_map(|r| {
                if let ModuleSettingsRow::Field { field_idx, .. } = r {
                    Some(*field_idx)
                } else {
                    None
                }
            })
            .collect();
        assert!(
            ids.windows(2).all(|p| p[0] < p[1]),
            "unapproved Vial K04 order changed"
        );
    }
}
