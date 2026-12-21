fn velvet_trackball_app() -> EntropyApp {
    let definition: serde_json::Value = serde_json::from_str(include_str!("test_fixtures/velvet_named_qube_universal_definition.json")).unwrap();
    let mut app = phenom_speed_app();
    app.layout = Some(KeyboardLayout::from_vial_json(&definition).unwrap());
    app.layout.as_mut().unwrap().firmware = FirmwareProtocol::Rynk;
    app.module_settings = EntropyApp::module_settings_from_definition(&definition, &(0..500).collect::<Vec<_>>());
    for id in app.module_settings.fields.iter().map(|f| f.qsid).collect::<Vec<_>>() { app.module_settings.set_value(id, 1); }
    app.module_settings.set_value(135, 0);
    app
}

#[test]
fn velvet_trackball_page_ru_en_all_modes_order_copy_sliders_and_no_paint_writes() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
        let mut app = velvet_trackball_app();
        app.app_settings.language = lang;
        let owners = format!("{:?}", app.module_settings.groups);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 1400.0))
            .with_accessibility_check(false).allow_missing_glyphs()
            .build_ui_state(|ui, app: &mut EntropyApp| app.draw_module_settings_page(ui, ui.max_rect()), app);
        for mode in 0..4 {
            h.state_mut().module_settings.set_value(135, mode);
            let before = h.state().module_settings.values.clone();
            h.run();
            assert_eq!(h.get_all_by_role(Role::Slider).count(), if mode == 0 { 1 } else { 2 });
            let ctx = egui::Context::default();
            let mut painted = vec![];
            for _ in 0..5 { painted = phenom_page_frame(h.state_mut(), &ctx, vec![]); }
            let y = |label: &str| painted.iter().find(|(s, _)| s == label).unwrap_or_else(|| panic!("missing {label}: {painted:?}")).1.center().y;
            for key in ["modules_settings.module_side", "modules_settings.phenom_module_type", "modules_settings.title"] {
                assert!(!painted.iter().any(|(s, _)| s == crate::i18n::tr_catalog(lang, key)));
            }
            let titles = ["Ball DPI", "Acceleration", "Ball axis", "Mode"];
            let labels: Vec<_> = titles.iter().map(|title| h.state().module_setting_label(ModuleSettingsGroupKind::Other, title)).collect();
            let ys: Vec<_> = labels.iter().map(|label| y(label)).collect();
            assert!(ys.windows(2).all(|p| p[0] < p[1]));
            assert_eq!(painted.iter().filter(|(s, _)| s == crate::i18n::tr_catalog(lang, "modules_settings.trackball_title")).count(), 1);
            let reference_def = &k04_slider_definitions()["vial_qube.json"];
            let mut reference = series_ui_app(reference_def, FirmwareProtocol::Rynk, 1, 2, mode);
            reference.app_settings.language = lang;
            let fixed = h.state().velvet_fixed_trackball_group().unwrap();
            assert_eq!(fixed.1, ModuleSettingsGroupKind::Right);
            let mut hover_fields = vec![];
            let mut local = vec![];
            for field in &h.state().module_settings.groups[fixed.0].fields {
                if matches!(field.title.as_str(), "Mode" | "Sticky mode" | "Trackball enabled") { continue; }
                assert_eq!(h.state().module_setting_label(ModuleSettingsGroupKind::Other, &field.title), reference.module_setting_label(ModuleSettingsGroupKind::Right, &field.title));
                assert_eq!(h.state().module_setting_tooltip(ModuleSettingsGroupKind::Other, field), reference.module_setting_tooltip(ModuleSettingsGroupKind::Right, field));
                let visible = h.state().module_settings.groups[fixed.0].field_visible_for_pointer_mode(field, [PointerModeKind::Normal, PointerModeKind::Sniper, PointerModeKind::Scroll, PointerModeKind::Text][mode as usize]);
                let label = h.state().module_setting_label(ModuleSettingsGroupKind::Other, &field.title);
                let row_visible = h.state().module_settings_rows().iter().any(|row| matches!(row,
                    ModuleSettingsRow::Field { group_idx, field_idx } if *group_idx == fixed.0
                        && h.state().module_settings.groups[*group_idx].fields[*field_idx].qsid == field.qsid));
                assert_eq!(row_visible, visible, "{} mode {mode}", field.title);
                if visible { assert!(painted.iter().any(|(s, _)| s == &label)); }
                if visible { hover_fields.push((label.clone(), h.state().module_setting_tooltip(ModuleSettingsGroupKind::Other, field))); }
                if visible && matches!(field.qsid, 127..=129 | 138 | 148 | 328 | 330) { local.push(label); }
                assert!(!h.state().phenom_ball_rotation_field(ModuleSettingsGroupKind::Other, field));
            }
            for label in &local { assert!(ys[3] < y(label)); }
            for key in ["modules_settings.k04_threshold", "modules_settings.auto_layer_deactivate_on_key"] {
                assert!(!painted.iter().any(|(s, _)| s == crate::i18n::tr_catalog(lang, key)), "never invent unadvertised Velvet controls");
            }
            ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
            for (label, hint) in hover_fields {
                let pos = painted.iter().find(|(s, _)| s == &label).unwrap().1.center();
                let mut hovered = vec![];
                for _ in 0..12 { hovered = phenom_page_frame(h.state_mut(), &ctx, vec![egui::Event::PointerMoved(pos)]); }
                assert!(hovered.iter().any(|(s, _)| s == &hint), "missing hover {hint}");
            }
            let auto = ["Auto layer in Normal", "Auto layer in Sniper", "Auto layer in Scroll", "Auto layer in Text"][mode as usize];
            let section = y(crate::i18n::tr_catalog(lang, "modules_settings.phenom_auto_section"));
            let activation = y(&h.state().module_setting_label(ModuleSettingsGroupKind::AutoLayer, auto));
            let number = y(crate::i18n::tr_catalog(lang, "modules_settings.phenom_auto_number"));
            let timeout = y(crate::i18n::tr_catalog(lang, "modules_settings.auto_layer_timeout"));
            let sticky_label = if lang == crate::i18n::Language::Russian { "Фиксация режима трекбола" } else { "Sticky trackball mode" };
            let sticky = y(sticky_label);
            assert!(ys[3] < section && section < activation && activation < number && number < timeout && timeout < sticky);
            assert_eq!(h.state().module_settings.values, before);
            assert_eq!(format!("{:?}", h.state().module_settings.groups), owners);
            assert!(h.state().settings_write_task.is_none());
            for id in before.keys() { assert_eq!(h.state().pending_settings_write_value(*id), None); }
        }
    }
}

#[test]
fn velvet_trackball_real_rynk_sliders_rotation_set_reload_preserve_other_fields() {
    use crate::rynk::session::testing::{board, link, Stored};
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let definition = serde_json::from_str(include_str!("test_fixtures/velvet_named_qube_universal_definition.json")).unwrap();
    for id in [127, 128, 129, 324] {
        let mut app = velvet_trackball_app();
        let mut stored = Stored::new(8, 6, 16);
        for (&key, &value) in &app.module_settings.values { stored.settings.insert(key, vec![value as u8]); }
        let (board, state) = board(stored);
        app.hid_device = Some(crate::rynk::session::RynkSession::new(link("velvet-trackball", &board)).into());
        let gi = app.module_settings.groups.iter().position(|g| g.fields.iter().any(|f| f.qsid == id)).unwrap();
        let fi = app.module_settings.groups[gi].fields.iter().position(|f| f.qsid == id).unwrap();
        let mut h = egui_kittest::Harness::builder().with_accessibility_check(false).allow_missing_glyphs()
            .build_ui_state(move |ui, app: &mut EntropyApp| app.draw_module_settings_field_row(ui, gi, fi, 700.0, 48.0, false), app);
        h.run();
        assert!(state.lock().unwrap().writes().is_empty());
        let edits = if id == 324 { vec![0, 1, 2, 3, 4, 5] } else { vec![1, 64, 128, 255] };
        for displayed in edits {
            let raw = if id == 324 { displayed } else { 256 - displayed };
            let before = state.lock().unwrap().settings.clone();
            let count = state.lock().unwrap().writes().len();
            h.get_by_role(Role::Slider).set_value_accesskit(f64::from(displayed)); h.run_steps(1);
            drain_hid_writes(h.state_mut(), &egui::Context::default());
            let after = state.lock().unwrap();
            assert_eq!(after.writes().len(), count + 1);
            assert_eq!(after.settings.get(&id), Some(&vec![raw as u8]));
            for (key, value) in before { if key != id { assert_eq!(after.settings.get(&key), Some(&value)); } }
            drop(after);
            let loaded = EntropyApp::read_module_settings(&definition, &[id], h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());
            assert_eq!(loaded.value(id), raw);
        }
        // Unknown loaded values are displayed without normalizing the device.
        for raw in [0, 9, 255] {
            h.state_mut().module_settings.set_value(id, raw); h.run_steps(1);
            assert_eq!(h.state().module_settings.value(id), raw);
            assert_eq!(h.state().pending_settings_write_value(id), None);
        }
    }
    let mut app = velvet_trackball_app();
    let mut stored = Stored::new(8, 6, 16);
    for (&key, &value) in &app.module_settings.values { stored.settings.insert(key, vec![value as u8]); }
    let (board, state) = board(stored);
    app.hid_device = Some(crate::rynk::session::RynkSession::new(link("velvet-rotation", &board)).into());
    let ctx = egui::Context::default();
    for (wire, label) in ["0°", "90°", "180°", "270°"].iter().enumerate() {
        app.module_settings.set_value(131, (wire as u16 + 1) % 4);
        let mut text = vec![];
        for _ in 0..5 { text = rotation_frame(&mut app, &ctx, 131, vec![]); }
        let button = text.iter().find(|(s, _)| s.ends_with('°')).unwrap().1.center();
        rotation_click(&mut app, &ctx, 131, button);
        for _ in 0..5 { text = rotation_frame(&mut app, &ctx, 131, vec![]); }
        let option = text.iter().rev().find(|(s, _)| s == label).unwrap().1.center();
        rotation_click(&mut app, &ctx, 131, option);
        assert_eq!(app.pending_settings_write_value(131), Some(wire as u16));
        drain_hid_writes(&mut app, &ctx);
        assert_eq!(state.lock().unwrap().settings.get(&131), Some(&vec![wire as u8]));
        let loaded = EntropyApp::read_module_settings(&definition, &[131], app.hid_device.as_ref().unwrap().as_rynk().unwrap());
        assert_eq!(loaded.value(131), wire as u16);
    }
    assert_eq!(state.lock().unwrap().writes().len(), 4);
}

#[test]
fn velvet_trackball_guards_preserve_standalone_protocol_and_descriptor_side() {
    let mut app = velvet_trackball_app();
    app.layout.as_mut().unwrap().name = "Velvet".into();
    app.module_settings.groups.retain(|g| g.title != "Qube display");
    assert!(!app.velvet_qube_trackball_page());
    assert!(app.module_presentation_model());
    assert!(app.qube_display_fields().is_empty());
    app.layout.as_mut().unwrap().name = "Unrelated keyboard".into();
    assert!(!app.module_presentation_model());
    let mut app = velvet_trackball_app();
    app.layout.as_mut().unwrap().firmware = FirmwareProtocol::Vial;
    assert!(!app.velvet_qube_trackball_page());
    let mut app = velvet_trackball_app();
    // A mismatched/unknown side contract must not silently become LEFT.
    let gi = app.velvet_fixed_trackball_group().unwrap().0;
    app.module_settings.groups[gi].fields.iter_mut().find(|f| f.qsid == 135).unwrap().qsid = 134;
    assert!(app.velvet_fixed_trackball_group().is_none());
}
