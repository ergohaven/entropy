#[test]
fn op36_module_route_restored_tab_redirects_to_display_before_shared_deferred_gate() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for data in [include_str!("test_fixtures/op36_qube_definition.json"),
        include_str!("test_fixtures/op36_named_qube_universal_definition.json")] {
        for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
            let ctx = egui::Context::default();
            let mut app = op36_route_fixture(&ctx, data, "OP36 (Qube)");
            app.app_settings.language = lang;
            let original = format!("{:?}", app.module_settings);
            app.main_menu_tab = MainMenuTab::Settings;
            app.settings_tab = SettingsTab::Modules;
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules, DeferredLoadStatus::Loading);
            let texts = k03_route_text(&k03_route_screen(&mut app, &ctx));
            assert!(app.settings_tab == SettingsTab::Display, "OP36 must not redirect to nonexistent Encoders or AppSettings");
            assert!(texts.iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang, "connection.loading_device_data")));
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules, DeferredLoadStatus::Loaded);
            let texts = k03_route_text(&k03_route_screen(&mut app, &ctx));
            assert!(texts.iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang, "display_settings.title")));
            assert_eq!(format!("{:?}", app.module_settings), original);
            // Obsolete Encoders routes cannot reveal an empty encoder page either.
            app.settings_tab = SettingsTab::Encoders;
            k03_route_screen(&mut app, &ctx);
            assert!(app.settings_tab != SettingsTab::Encoders);
        }
    }
}

#[test]
fn op36_module_route_standalone_and_shared_pid_guards_use_real_identity() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let standalone: serde_json::Value = serde_json::from_str(include_str!("test_fixtures/op36_standalone_definition.json")).unwrap();
    for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
        let ctx = egui::Context::default();
        let mut app = op36_route_fixture(&ctx, include_str!("test_fixtures/op36_qube_definition.json"), "OP36");
        app.layout = Some(KeyboardLayout::from_vial_json(&standalone).unwrap());
        app.module_settings = EntropyApp::module_settings_from_definition(&standalone, &[]);
        app.device_about_info = None;
        app.deferred_device_load.set_section_status(DeferredLoadSection::Modules, DeferredLoadStatus::NotLoaded);
        let texts = labels(&mut app, &ctx, lang);
        assert!(!texts.iter().any(|s| s == crate::i18n::tr_catalog(lang,"modules_settings.title")));
        assert!(!texts.iter().any(|s| s == crate::i18n::tr(lang,crate::i18n::Key::EncodersTitle)));
        app.settings_tab = SettingsTab::Modules;
        k03_route_screen(&mut app,&ctx);
        assert!(app.settings_tab == SettingsTab::AppSettings);
        // Same VID/PID on an unrelated board does not retire its Modules page.
        for (name,vid,pid) in [("Other board",0xE126,0x0036),("OP36",0x1234,0x0036),("OP36",0xE126,0x0074)] {
            let mut app = fixture(&ctx);
            app.device_manager.replace_devices(vec![device(name,vid,pid)]);
            app.selected_device=Some(0);
            assert!(labels(&mut app,&ctx,lang).iter().any(|s|s==crate::i18n::tr_catalog(lang,"modules_settings.title")));
            app.settings_tab=SettingsTab::Modules;
            k03_route_screen(&mut app,&ctx);
            assert!(app.settings_tab==SettingsTab::Modules);
        }
        // A verified definition may identify a legacy product, but never a stale different path.
        let mut app = op36_route_fixture(&ctx,include_str!("test_fixtures/op36_qube_definition.json"),"Other board");
        assert!(!app.module_settings_route_available(app.layout.as_ref().unwrap()));
        app.device_about_info.as_mut().unwrap().path = "another-device".into();
        assert!(app.module_settings_route_available(app.layout.as_ref().unwrap()));
    }
}

// Real generated OP36 definitions; only transport I/O is simulated.
fn op36_route_fixture(ctx: &egui::Context, data: &str, name: &str) -> EntropyApp {
    let mut app = k03_route_fixture(ctx, data);
    let mut dev = device(name, 0xE126, 0x0036);
    dev.firmware = FirmwareProtocol::Rynk;
    let definition: serde_json::Value = serde_json::from_str(data).unwrap();
    app.device_about_info = Some(DeviceAboutInfo {
        definition_product_name: dev.definition_product_name(&definition),
        path: dev.path.clone(), vendor_id: dev.vendor_id, product_id: dev.product_id,
        ..Default::default()
    });
    app.device_manager.replace_devices(vec![dev]);
    app
}

#[test]
fn op36_module_route_popup_ru_en_has_no_modules_or_encoders_and_display_is_clickable() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for data in [include_str!("test_fixtures/op36_qube_definition.json"),
        include_str!("test_fixtures/op36_named_qube_universal_definition.json")] {
        for name in ["OP36", "OP36 (Qube)"] {
            for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
                let ctx = egui::Context::default();
                let mut app = op36_route_fixture(&ctx, data, name);
                app.app_settings.language = lang;
                if name == "OP36 (Qube)" { app.device_about_info = None; }
                let original = format!("{:?}", app.module_settings);
                for _ in 0..3 { k03_route_menu(&mut app, &ctx, lang, vec![]); }
                let out = k03_route_menu(&mut app, &ctx, lang, vec![]);
                let texts = k03_route_text(&out);
                for title in [crate::i18n::tr_catalog(lang, "modules_settings.title"),
                    crate::i18n::tr(lang, crate::i18n::Key::EncodersTitle)] {
                    assert!(!texts.iter().any(|(s,_)| s == title), "OP36 paints unavailable route {title}");
                }
                let separators = out.shapes.iter().filter(|s| matches!(&s.shape,
                    egui::Shape::LineSegment {points,..} if points[0].y == points[1].y && points[1].x-points[0].x > 100.0)).count();
                assert_eq!(separators, 2, "no phantom empty-group separator");
                let pos = texts.iter().find(|(s,_)| s == crate::i18n::tr_catalog(lang, "display_settings.title")).unwrap().1;
                for pressed in [true,false] { k03_route_menu(&mut app, &ctx, lang, vec![
                    egui::Event::PointerMoved(pos), egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default()
                    }]); }
                assert!(app.settings_tab == SettingsTab::Display);
                assert_eq!(format!("{:?}", app.module_settings), original);
            }
        }
    }
}
