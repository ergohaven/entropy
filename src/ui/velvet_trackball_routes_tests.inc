#[test]
fn velvet_trackball_menu_ru_en_pointer_and_shared_display_deferred_owner() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for (data, qube) in [
        (include_str!("test_fixtures/velvet_qube_definition.json"), true),
        (include_str!("test_fixtures/velvet_named_qube_universal_definition.json"), true),
        (include_str!("test_fixtures/velvet_final_qube_definition.json"), false),
    ] {
        let mut definition: serde_json::Value = serde_json::from_str(data).unwrap();
        if !qube {
            definition["name"] = "Ergohaven Velvet".into();
            definition["settings"].as_array_mut().unwrap().retain(|group| group["name"] != "Qube display");
            definition["entropy"].as_object_mut().unwrap().remove("firmwareUpdate");
        }
        let data = definition.to_string();
        for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
            let ctx = egui::Context::default();
            let mut app = k03_route_fixture(&ctx, &data);
            app.layout.as_mut().unwrap().firmware = FirmwareProtocol::Rynk;
            let mut dev = device(if qube { "Velvet (Qube)" } else { "Ergohaven Velvet" }, 0xE126, 0x00BE);
            dev.firmware = FirmwareProtocol::Rynk;
            app.device_manager.replace_devices(vec![dev]); app.device_about_info = None;
            app.app_settings.language = lang;
            let before = format!("{:?}", app.module_settings);
            for _ in 0..3 { k03_route_menu(&mut app, &ctx, lang, vec![]); }
            let out = k03_route_menu(&mut app, &ctx, lang, vec![]);
            let texts = k03_route_text(&out);
            assert!(!texts.iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang, "modules_settings.title")));
            assert_eq!(texts.iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang, "display_settings.title")), qube);
            let pos = texts.iter().find(|(s,_)| s == crate::i18n::tr_catalog(lang, "modules_settings.trackball_title")).unwrap().1;
            for pressed in [true, false] { k03_route_menu(&mut app, &ctx, lang, vec![egui::Event::PointerMoved(pos),
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]); }
            assert!(app.settings_tab == SettingsTab::Modules);
            app.main_menu_tab = MainMenuTab::Settings;
            for &tab in if qube { &[SettingsTab::Modules, SettingsTab::Display][..] } else { &[SettingsTab::Modules][..] } {
                app.settings_tab = tab;
                app.deferred_device_load.set_section_status(DeferredLoadSection::Modules, DeferredLoadStatus::Loading);
                assert!(k03_route_text(&k03_route_screen(&mut app, &ctx)).iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang,"connection.loading_device_data")));
                app.deferred_device_load.set_section_status(DeferredLoadSection::Modules, DeferredLoadStatus::Loaded);
                let painted = k03_route_text(&k03_route_screen(&mut app, &ctx));
                let title = if tab == SettingsTab::Modules {"modules_settings.trackball_title"} else {"display_settings.title"};
                assert!(painted.iter().any(|(s,_)| s == crate::i18n::tr_catalog(lang, title)));
            }
            assert_eq!(format!("{:?}", app.module_settings), before);
        }
    }
}
