#[test]
fn phenom_universal_live_ui_modules_hide_legacy_controls_without_losing_values() {
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let mut app = test_app();
        app.app_settings.language = crate::i18n::Language::English;
        let definition: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/phenom-universal-symbols-test1.json"
        ))
        .unwrap();
        app.layout = Some(KeyboardLayout::from_vial_json(&definition).unwrap());
        app.layout.as_mut().unwrap().name = name.into();
        app.module_settings =
            EntropyApp::module_settings_from_definition(&definition, &[100, 101, 102, 103]);
        app.supported_qmk_settings = vec![100, 101, 102, 103];
        for (id, value) in [(100, 2), (101, 1), (102, 2), (103, 1)] {
            app.module_settings.values.insert(id, value);
        }
        let before = app.module_settings.values.clone();
        let ctx = egui::Context::default();
        let mut labels = vec![];
        for _ in 0..3 {
            let output = crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 1000.0),
                    )),
                    ..Default::default()
                },
                |ui| app.draw_module_settings_page(ui, ui.max_rect()),
            ));
            labels = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t)
                        if s.clip_rect
                            .intersects(t.galley.rect.translate(t.pos.to_vec2())) =>
                    {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }
        assert!(
            labels.iter().any(|s| s == "Modules settings"),
            "wrong destination: {labels:?}"
        );
        assert!(
            !labels.iter().any(|s| s == "Universal Symbols"),
            "legacy section still rendered: {labels:?}"
        );
        assert!(app.module_settings_rows().iter().all(|row| match row {
            ModuleSettingsRow::Section(g) | ModuleSettingsRow::Field { group_idx: g, .. } =>
                app.module_settings.groups[*g].title != "Universal Symbols",
            _ => true,
        }));
        assert_eq!(app.module_settings.values, before);
        assert_eq!(
            app.module_settings
                .groups
                .iter()
                .find(|g| g.title == "Universal Symbols")
                .unwrap()
                .fields
                .len(),
            4
        );
    }
}

#[test]
fn phenom_universal_live_ui_geometry_uses_existing_live_renderer() {
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let mut app = test_app();
        app.app_settings.language = crate::i18n::Language::English;
        app.app_settings.layout_sync_enabled = false;
        let definition: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/phenom-universal-symbols-test1.json"
        ))
        .unwrap();
        app.layout = Some(KeyboardLayout::from_vial_json(&definition).unwrap());
        app.layout.as_mut().unwrap().name = name.into();
        app.module_settings =
            EntropyApp::module_settings_from_definition(&definition, &[100, 101, 102, 103]);
        app.module_settings.values.insert(103, 1);
        app.supported_qmk_settings = vec![100, 101, 102, 103];
        let ctx = egui::Context::default();
        let mut labels = vec![];
        for _ in 0..3 {
            let output = crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 1000.0),
                    )),
                    ..Default::default()
                },
                |ui| app.draw_live_features_settings_page(ui, ui.max_rect()),
            ));
            labels = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t)
                        if s.clip_rect
                            .intersects(t.galley.rect.translate(t.pos.to_vec2())) =>
                    {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }
        assert!(
            labels.iter().any(|s| s == "Live Features"),
            "wrong destination: {labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|s| s == "Keyboard type for Universal Symbols"),
            "missing geometry: {labels:?}"
        );
        assert!(labels.iter().any(|s| s == "ISO"), "wrong value: {labels:?}");
        assert!(!app.app_settings.layout_sync_enabled);
    }
}

fn phenom_live_fixture() -> (EntropyApp, crate::hid::TestHidRecorder) {
    let mut app = EntropyApp::new_inert_for_test();
    let definition: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/phenom-universal-symbols-test1.json"
    ))
    .unwrap();
    app.layout = Some(KeyboardLayout::from_vial_json(&definition).unwrap());
    app.layout.as_mut().unwrap().name = "Phenom".into();
    app.supported_qmk_settings = vec![100, 101, 102, 103];
    app.module_settings =
        EntropyApp::module_settings_from_definition(&definition, &app.supported_qmk_settings);
    app.module_settings
        .values
        .extend([(100, 2), (101, 0), (102, 3), (103, 0)]);
    app.layout_options_value = Some(3);
    app.app_settings.language = crate::i18n::Language::English;
    app.app_settings.layout_sync_enabled = false;
    app.device_manager.replace_devices(vec![Device {
        name: "Phenom".into(),
        vendor_id: 0x1209,
        product_id: 0x2327,
        manufacturer: "Ergohaven".into(),
        serial_number: "test".into(),
        bus_type: "Usb".into(),
        path: "phenom-live-test".into(),
        instance_token: "test".into(),
        firmware: FirmwareProtocol::Vial,
    }]);
    app.selected_device = Some(0);
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    app.hid_device = Some(hid.into());
    (app, recorder)
}

fn phenom_live_frame(
    app: &mut EntropyApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    crate::app::discard_texture_deltas(ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 1000.0),
            )),
            events,
            ..Default::default()
        },
        |ui| app.draw_live_features_settings_page(ui, ui.max_rect()),
    ))
}
fn phenom_live_click(app: &mut EntropyApp, ctx: &egui::Context, pos: egui::Pos2) {
    for pressed in [true, false] {
        phenom_live_frame(
            app,
            ctx,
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
}
fn phenom_live_text(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"))
}

#[test]
fn phenom_universal_live_ui_popup_writes_verified_qsid103_with_sync_off() {
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        let (mut app, recorder) = phenom_live_fixture();
        app.layout.as_mut().unwrap().name = name.into();
        app.layout.as_mut().unwrap().custom_keycodes.clear();
        assert!(
            app.live_features_available_for_selected_device(),
            "geometry-only Phenom must have a Live destination"
        );
        recorder.respond_by(|r| {
            if r[..4] == [0xfe, 0x0b, 103, 0] {
                Some(Ok(*r))
            } else if r[..4] == [0xfe, 0x0a, 103, 0] {
                let mut reply = [0; 32];
                reply[1] = 1;
                Some(Ok(reply))
            } else {
                None
            }
        });
        let ctx = egui::Context::default();
        phenom_live_frame(&mut app, &ctx, vec![]);
        let frame = phenom_live_frame(&mut app, &ctx, vec![]);
        let pos = phenom_live_text(&frame, "ANSI");
        phenom_live_click(&mut app, &ctx, pos);
        let popup = phenom_live_frame(&mut app, &ctx, vec![]);
        let choice = phenom_live_text(&popup, "ISO");
        phenom_live_click(&mut app, &ctx, choice);
        drain_hid_writes(&mut app, &ctx);
        assert_eq!(app.module_settings.value(103), 1);
        assert!(
            recorder
                .requests()
                .iter()
                .any(|r| r[..4] == [0xfe, 0x0a, 103, 0]),
            "SET without verified GET"
        );
        assert!(
            recorder
                .requests()
                .iter()
                .all(|r| r[..4] == [0xfe, 0x0a, 103, 0] || r[..6] == [0xfe, 0x0b, 103, 0, 1, 0])
        );
        assert_eq!(app.layout_options_value, Some(3));
        assert_eq!(app.module_settings.value(100), 2);
        assert_eq!(app.module_settings.value(102), 3);
        assert!(!app.app_settings.layout_sync_enabled);
    }
}

#[test]
fn phenom_universal_live_ui_rapid_geometry_coalesces_unsent_values() {
    let (mut app, recorder) = phenom_live_fixture();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(Some(release_rx));
    let value = std::sync::Mutex::new(0u8);
    recorder.respond_by(move |r| {
        if r[..4] == [0xfe, 0x0b, 103, 0] {
            if let Some(rx) = release.lock().unwrap().take() {
                entered_tx.send(()).unwrap();
                rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
            }
            *value.lock().unwrap() = r[4];
            Some(Ok(*r))
        } else if r[..4] == [0xfe, 0x0a, 103, 0] {
            let mut reply = [0; 32];
            reply[1] = *value.lock().unwrap();
            Some(Ok(reply))
        } else {
            None
        }
    });
    let (group, field) = app.qmk_universal_field(103).unwrap();
    app.write_module_setting_value(group, &field, 1);
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    let ctx = egui::Context::default();
    phenom_live_frame(&mut app, &ctx, vec![]);
    let frame = phenom_live_frame(&mut app, &ctx, vec![]);
    let pos = phenom_live_text(&frame, "ISO");
    phenom_live_click(&mut app, &ctx, pos);
    let popup = phenom_live_frame(&mut app, &ctx, vec![]);
    let pos = phenom_live_text(&popup, "ANSI");
    phenom_live_click(&mut app, &ctx, pos);
    assert_eq!(
        app.pending_settings_write_value(103),
        Some(0),
        "selector disabled during same-owner settings worker"
    );
    for value in [1, 0] {
        app.write_module_setting_value(group, &field, value);
    }
    release_tx.send(()).unwrap();
    drain_hid_writes(&mut app, &ctx);
    let sets = recorder
        .requests()
        .iter()
        .filter(|r| r[1] == 0x0b)
        .map(|r| r[4])
        .collect::<Vec<_>>();
    assert_eq!(sets, vec![1, 0], "unsent geometry choices must coalesce");
    assert_eq!(app.module_settings.value(103), 0);
}

#[test]
fn universal_qmk_live_ui_reuses_geometry_route_on_other_supported_boards() {
    // Synthetic names on the pinned wire-contract fixture; these are not hardware captures.
    for name in ["SM62", "Macropad v3", "K03"] {
        let (mut app, recorder) = phenom_live_fixture();
        app.layout.as_mut().unwrap().name = name.into();
        app.layout.as_mut().unwrap().custom_keycodes.clear();
        assert!(app.live_features_available_for_selected_device(), "missing Live selector for {name}");
        assert!(app.qmk_universal_field(101).is_some());
        assert!(app.qmk_universal_field(103).is_some());
        assert!(app.module_settings_rows().iter().all(|row| match row {
            ModuleSettingsRow::Section(g) | ModuleSettingsRow::Field { group_idx: g, .. } =>
                app.module_settings.groups[*g].title != "Universal Symbols",
            _ => true,
        }));
        assert!(recorder.requests().is_empty());
    }
}

#[test]
fn universal_qmk_admission_requires_descriptor_and_advertisement() {
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        let (mut app, _) = phenom_live_fixture();
        app.layout.as_mut().unwrap().name = name.into();
        for id in [101, 103] {
            assert!(app.qmk_universal_field(id).is_some());
        }
        app.supported_qmk_settings.clear();
        for id in [101, 103] {
            assert!(app.qmk_universal_field(id).is_none());
        }
    }
    let (mut app, _) = phenom_live_fixture();
    app.supported_qmk_settings.retain(|qsid| *qsid != 103);
    for id in [101, 103] {
        assert!(app.qmk_universal_field(id).is_none());
    }
    app.supported_qmk_settings.push(103);
    for family in [crate::action_support::FirmwareFamily::Rmk, crate::action_support::FirmwareFamily::Rynk] {
        app.keycode_picker.action_firmware = family;
        assert!(app.qmk_universal_field(101).is_none());
        assert!(app.qmk_universal_field(103).is_none());
    }
    app.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Unknown;
    let group = app
        .module_settings
        .groups
        .iter_mut()
        .find(|g| g.title == "Universal Symbols")
        .unwrap();
    for field in &mut group.fields {
        field.title = "Different semantics".into();
    }
    for id in [101, 103] {
        assert!(app.qmk_universal_field(id).is_none());
    }
}

#[test]
fn phenom_universal_live_ui_geometry_unknown_or_offline_cannot_open_popup() {
    for unknown in [false, true] {
        let (mut app, recorder) = phenom_live_fixture();
        if unknown {
            app.module_settings.values.remove(&103);
        } else {
            app.hid_device = None;
        }
        let ctx = egui::Context::default();
        phenom_live_frame(&mut app, &ctx, vec![]);
        let frame = phenom_live_frame(&mut app, &ctx, vec![]);
        let pos = phenom_live_text(&frame, if unknown { "Unknown" } else { "ANSI" });
        phenom_live_click(&mut app, &ctx, pos);
        let popup = phenom_live_frame(&mut app, &ctx, vec![]);
        assert!(
            !popup
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="ISO")),
            "disabled geometry opened"
        );
        assert!(recorder.requests().is_empty());
    }
}

#[test]
fn universal_qmk_geometry_lost_readback_is_not_displayed_or_backed_up() {
    let (mut app, recorder) = phenom_live_fixture();
    let stored = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
    let device_value = stored.clone();
    use std::sync::atomic::Ordering::SeqCst;
    recorder.respond_by(move |r| match r[..4] {
        [0xfe, 0x0b, 103, 0] => {
            device_value.store(r[4], SeqCst);
            Some(Ok(*r))
        }
        [0xfe, 0x0a, 103, 0] => Some(Err("scripted GET failure".into())),
        _ => None,
    });
    assert!(app.entlayout_portable_settings_snapshot().iter().any(|s| s.qsid == 103 && s.value == 0));
    let (group, field) = app.qmk_universal_field(103).unwrap();
    app.write_module_setting_value(group, &field, 1);
    let ctx = egui::Context::default();
    drain_hid_writes(&mut app, &ctx);
    assert_eq!(stored.load(SeqCst), 1);
    assert_eq!(recorder.requests().iter().map(|r| r[1]).collect::<Vec<_>>(), [0x0b, 0x0a]);
    assert!(matches!(app.settings_write_status(103), Some(super::super::settings_write_queue::SettingsWriteStatus::Failed(_))));
    assert!(!app.entlayout_portable_settings_snapshot().iter().any(|s| s.qsid == 103), "stale geometry was exported");
    phenom_live_frame(&mut app, &ctx, vec![]);
    let frame = phenom_live_frame(&mut app, &ctx, vec![]);
    phenom_live_text(&frame, "Unknown");
    assert!(!frame.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if matches!(t.galley.text(), "ANSI" | "ISO"))));
    assert_eq!(recorder.requests().len(), 2, "paint must not retry the write");
}

#[test]
fn phenom_universal_live_ui_geometry_readback_mismatch_is_not_saved() {
    let (mut app, recorder) = phenom_live_fixture();
    // The device reports ANSI even though the previous confirmation and the
    // requested value were ISO. Publish the observation, not the old cache.
    app.module_settings.values.insert(103, 1);
    recorder.respond_by(|r| {
        if r[..4] == [0xfe, 0x0b, 103, 0] {
            Some(Ok(*r))
        } else if r[..4] == [0xfe, 0x0a, 103, 0] {
            Some(Ok([0; 32]))
        } else {
            None
        }
    });
    let (group, field) = app.qmk_universal_field(103).unwrap();
    app.write_module_setting_value(group, &field, 1);
    let ctx = egui::Context::default();
    for _ in 0..1000 {
        app.poll_settings_write(&ctx);
        if !app.hid_write_task_active() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(!app.hid_write_task_active());
    assert_eq!(app.module_settings.value(103), 0);
    assert!(app.entlayout_portable_settings_snapshot().iter().any(|s| s.qsid == 103 && s.value == 0));
    assert!(matches!(
        app.settings_write_status(103),
        Some(super::super::settings_write_queue::SettingsWriteStatus::Failed(_))
    ));
    assert_eq!(
        recorder.requests().iter().filter(|r| r[1] == 0x0b).count(),
        1
    );
}

#[test]
fn phenom_universal_live_ui_auto_same_value_does_not_set_and_both_chords_verify() {
    for name in ["Phenom", "Phenom Mini", "Phenom Micro"] {
        for desired in [0u16, 1] {
            for already in [false, true] {
                let (mut app, recorder) = phenom_live_fixture();
                app.layout.as_mut().unwrap().name = name.into();
                let value = std::sync::Mutex::new(if already {
                    desired as u8
                } else {
                    1 - desired as u8
                });
                recorder.respond_by(move |r| {
                    if r[..4] == [0xfe, 0x0a, 101, 0] {
                        let mut reply = [0; 32];
                        reply[1] = *value.lock().unwrap();
                        Some(Ok(reply))
                    } else if r[..4] == [0xfe, 0x0b, 101, 0] {
                        *value.lock().unwrap() = r[4];
                        Some(Ok(*r))
                    } else {
                        None
                    }
                });
                let (group, field) = app.qmk_universal_field(101).unwrap();
                app.write_module_setting_value(group, &field, desired);
                let ctx = egui::Context::default();
                drain_hid_writes(&mut app, &ctx);
                assert_eq!(
                    recorder.requests().iter().map(|r| r[1]).collect::<Vec<_>>(),
                    if already {
                        vec![0x0a]
                    } else {
                        vec![0x0a, 0x0b, 0x0a]
                    }
                );
                assert_eq!(app.module_settings.value(101), desired);
                assert_eq!(app.module_settings.value(100), 2);
                assert_eq!(app.module_settings.value(102), 3);
            }
        }
    }
}

#[test]
fn phenom_universal_live_ui_auto_read_failure_never_writes_blindly() {
    let (mut app, recorder) = phenom_live_fixture();
    recorder.respond_by(|r| {
        if r[..4] == [0xfe, 0x0a, 101, 0] {
            Some(Err("read failed".into()))
        } else {
            None
        }
    });
    let (group, field) = app.qmk_universal_field(101).unwrap();
    app.write_module_setting_value(group, &field, 1);
    let ctx = egui::Context::default();
    drain_hid_writes(&mut app, &ctx);
    assert_eq!(recorder.requests().len(), 1);
    assert_eq!(recorder.requests()[0][1], 0x0a);
    assert!(matches!(
        app.settings_write_status(101),
        Some(super::super::settings_write_queue::SettingsWriteStatus::Failed(_))
    ));
}

#[test]
fn phenom_universal_live_ui_generation_discards_old_result_and_pending_geometry() {
    let (mut app, recorder) = phenom_live_fixture();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(Some(release_rx));
    recorder.respond_by(move |r| {
        if r[..4] == [0xfe, 0x0a, 101, 0] {
            if let Some(rx) = release.lock().unwrap().take() {
                entered_tx.send(()).unwrap();
                rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
            }
            let mut reply = [0; 32];
            reply[1] = 1;
            Some(Ok(reply))
        } else {
            None
        }
    });
    let (group, field) = app.qmk_universal_field(101).unwrap();
    app.write_module_setting_value(group, &field, 1);
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    let (group, field) = app.qmk_universal_field(103).unwrap();
    app.write_module_setting_value(group, &field, 1);
    app.reset_settings_write_context();
    app.connection_generation = app.connection_generation.wrapping_add(1);
    app.device_manager.replace_devices(vec![Device {
        path: "replacement".into(),
        instance_token: "new".into(),
        ..app.device_manager.devices()[0].clone()
    }]);
    let (replacement, new_recorder) = crate::hid::HidDevice::test_device();
    app.hid_device = Some(replacement.into());
    app.module_settings.values.insert(101, 0);
    app.status_msg = "new connection".into();
    release_tx.send(()).unwrap();
    let ctx = egui::Context::default();
    drain_hid_writes(&mut app, &ctx);
    assert!(app.hid_device.is_some());
    assert_eq!(app.module_settings.value(101), 0);
    assert_eq!(app.status_msg, "new connection");
    assert_eq!(recorder.requests().len(), 1);
    assert!(new_recorder.requests().is_empty());
    assert!(app.pending_settings_write_value(103).is_none());
}

#[test]
fn phenom_universal_live_ui_disconnect_fails_pending_without_replaying() {
    let (mut app, recorder) = phenom_live_fixture();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release = std::sync::Mutex::new(Some(release_rx));
    recorder.respond_by(move |r| {
        if r[..4] == [0xfe, 0x0a, 101, 0] {
            if let Some(rx) = release.lock().unwrap().take() {
                entered_tx.send(()).unwrap();
                rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
            }
            Some(Err("HID device disconnected".into()))
        } else {
            None
        }
    });
    let (group, field) = app.qmk_universal_field(101).unwrap();
    app.write_module_setting_value(group, &field, 1);
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .unwrap();
    let (group, field) = app.qmk_universal_field(103).unwrap();
    app.write_module_setting_value(group, &field, 1);
    release_tx.send(()).unwrap();
    let ctx = egui::Context::default();
    drain_hid_writes(&mut app, &ctx);
    assert!(app.hid_device.is_none());
    assert!(app.pending_settings_write_value(103).is_none());
    assert_eq!(recorder.requests().len(), 1);
    assert!(matches!(
        app.settings_write_status(103),
        Some(super::super::settings_write_queue::SettingsWriteStatus::Failed(_))
    ));
}
