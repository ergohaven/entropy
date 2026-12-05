
fn imperial_route_screen(app: &mut EntropyApp, ctx: &egui::Context) -> egui::FullOutput {
    let layout=app.layout.clone().unwrap();
    crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
        screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1200.0,1000.0))),..Default::default()
    }, |ui| {let rect=ui.max_rect();app.draw_settings_screen(ui,&layout,ctx,0.0,rect)}))
}

#[test]
fn imperial_module_route_rehydrated_tab_redirects_before_deferred_gate_and_keeps_shared_owner() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for data in [include_str!("test_fixtures/imperial_qube_definition.json"),include_str!("test_fixtures/imperial_qube_global_definition.json")] {
        for lang in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
            let ctx=egui::Context::default();let mut app=imperial_route_fixture(&ctx,data);app.app_settings.language=lang;
            let original=app.module_settings.clone();
            // A saved Modules tab can survive reconnect, including while its shared owner is loading.
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules,DeferredLoadStatus::Loading);
            app.main_menu_tab=MainMenuTab::Settings;app.settings_tab=SettingsTab::Modules;
            let out=imperial_route_screen(&mut app,&ctx);
            assert!(app.settings_tab==SettingsTab::Encoders,"saved Modules route must redirect");
            let texts=imperial_route_text(&out);
            assert!(texts.iter().any(|(s,_)|s==crate::i18n::tr_catalog(lang,"connection.loading_device_data")),"Encoders must await shared module owner: {texts:?}");
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules,DeferredLoadStatus::Loaded);
            for _ in 0..3 {imperial_route_screen(&mut app,&ctx);}
            assert!(app.settings_tab==SettingsTab::Encoders);
            app.settings_tab=SettingsTab::Display;
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules,DeferredLoadStatus::Loading);
            let texts=imperial_route_text(&imperial_route_screen(&mut app,&ctx));
            assert!(texts.iter().any(|(s,_)|s==crate::i18n::tr_catalog(lang,"connection.loading_device_data")));
            app.deferred_device_load.set_section_status(DeferredLoadSection::Modules,DeferredLoadStatus::Loaded);
            let texts=imperial_route_text(&imperial_route_screen(&mut app,&ctx));
            assert!(texts.iter().any(|(s,_)|s==crate::i18n::tr_catalog(lang,"display_settings.title")),"Display renders after loading");
            assert_eq!(format!("{original:?}"),format!("{:?}",app.module_settings));
        }
    }
}

#[test]
fn imperial_module_route_guard_keeps_unknown_standalone_k04_and_other_devices_unchanged() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for lang in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
        for (name,pid,bus,protocol,verified) in [
            ("Imperial44",0x0044,"Usb",FirmwareProtocol::Rynk,false),
            ("Imperial44",0x0044,"Bluetooth",FirmwareProtocol::Rynk,true),
            ("Imperial44",0x0044,"Usb",FirmwareProtocol::Vial,true),
            ("K:04",0x0074,"Usb",FirmwareProtocol::Rynk,true),
            ("K:03",0x0070,"Usb",FirmwareProtocol::Rynk,true),
            ("Other board",0x0036,"Usb",FirmwareProtocol::Rynk,true)] {
            let ctx=egui::Context::default();let mut app=imperial_route_fixture(&ctx,include_str!("test_fixtures/imperial_qube_definition.json"));
            let mut dev=device(name,0xE126,pid);dev.bus_type=bus.into();dev.firmware=protocol;
            app.device_manager.replace_devices(vec![dev]);
            if !verified {app.device_about_info=None;}
            let texts=labels(&mut app,&ctx,lang);
            assert!(texts.iter().any(|s|s==crate::i18n::tr_catalog(lang,"modules_settings.title")),"unrelated device retains Modules: {name}/{bus}");
            app.settings_tab=SettingsTab::Modules;imperial_route_screen(&mut app,&ctx);
            assert!(app.settings_tab==SettingsTab::Modules,"unrelated route unchanged");
        }
        // Explicit new product identifies Qube even before descriptor/values arrive.
        let ctx=egui::Context::default();let mut app=imperial_route_fixture(&ctx,include_str!("test_fixtures/imperial_qube_global_definition.json"));
        let mut dev=device("Imperial44 (Qube)",0xE126,0x0044);dev.firmware=FirmwareProtocol::Rynk;
        app.device_manager.replace_devices(vec![dev]);app.device_about_info=None;
        assert!(!labels(&mut app,&ctx,lang).iter().any(|s|s==crate::i18n::tr_catalog(lang,"modules_settings.title")));
    }
}

// Real generated Imperial44 Qube descriptors; pointer events exercise the production popup.
fn imperial_route_fixture(ctx: &egui::Context, data: &str) -> EntropyApp {
    let mut app = fixture(ctx);
    let definition: serde_json::Value = serde_json::from_str(data).unwrap();
    app.layout = Some(KeyboardLayout::from_vial_json(&definition).unwrap());
    app.supported_qmk_settings = definition["settings"].as_array().unwrap().iter()
        .flat_map(|g| g["fields"].as_array().unwrap()).map(|f| f["qsid"].as_u64().unwrap() as u16).collect();
    app.module_settings = EntropyApp::module_settings_from_definition(&definition, &app.supported_qmk_settings);
    for id in app.supported_qmk_settings.clone() { app.module_settings.set_value(id, 0); }
    let mut dev = device("Imperial44", 0xE126, 0x0044);
    dev.firmware = FirmwareProtocol::Rynk;
    app.device_about_info = Some(DeviceAboutInfo { definition_product_name: dev.definition_product_name(&definition),
        path: dev.path.clone(), vendor_id: dev.vendor_id, product_id: dev.product_id, ..Default::default() });
    app.device_manager.replace_devices(vec![dev]); app.selected_device = Some(0);
    app
}

fn imperial_route_menu(app: &mut EntropyApp, ctx: &egui::Context, lang: crate::i18n::Language, events: Vec<egui::Event>) -> egui::FullOutput {
    let layout = app.layout.clone().unwrap();
    crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0,1600.0))), events, ..Default::default()
    }, |ui| app.draw_layout_settings_dropdown(ui, &layout, lang,
        Some(egui::Rect::from_min_size(egui::pos2(500.0,0.0),egui::vec2(80.0,30.0))),false,false,true)))
}

fn imperial_route_text(output: &egui::FullOutput) -> Vec<(String, egui::Pos2)> {
    fn collect(shape: &egui::Shape, texts: &mut Vec<(String,egui::Pos2)>) {
        match shape { egui::Shape::Text(t) => texts.push((t.galley.text().into(),t.pos+t.galley.size()*0.5)),
            egui::Shape::Vec(v) => for s in v {collect(s,texts)}, _=>{} }
    }
    let mut texts=vec![]; for s in &output.shapes {collect(&s.shape,&mut texts)} texts
}

#[test]
fn imperial_module_route_removed_from_real_popup_ru_en_preserves_clickable_encoders_display() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for data in [include_str!("test_fixtures/imperial_qube_definition.json"),
        include_str!("test_fixtures/imperial_qube_universal_definition.json"),
        include_str!("test_fixtures/imperial_qube_global_definition.json"),
        include_str!("test_fixtures/imperial_qube_global_universal_definition.json")] {
        for lang in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
            let ctx=egui::Context::default(); let mut app=imperial_route_fixture(&ctx,data);
            let original=app.module_settings.clone();
            for _ in 0..3 {imperial_route_menu(&mut app,&ctx,lang,vec![]);}
            let output=imperial_route_menu(&mut app,&ctx,lang,vec![]);
            let texts=imperial_route_text(&output);
            // Exactly three separators between the four non-empty groups.
            let separators=output.shapes.iter().filter(|s| matches!(&s.shape,
                egui::Shape::LineSegment {points,..} if points[0].y==points[1].y && points[1].x-points[0].x>100.0)).count();
            assert_eq!(separators,3,"no phantom Modules separator");
            let modules=crate::i18n::tr_catalog(lang,"modules_settings.title");
            assert!(!texts.iter().any(|(s,_)|s==modules),"obsolete Modules route painted: {texts:?}");
            for (title,target) in [(crate::i18n::tr(lang,crate::i18n::Key::EncodersTitle),SettingsTab::Encoders),
                (crate::i18n::tr_catalog(lang,"display_settings.title"),SettingsTab::Display)] {
                let pos=texts.iter().find(|(s,_)|s==title).expect("preserved route").1;
                for pressed in [true,false] {imperial_route_menu(&mut app,&ctx,lang,vec![egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}]);}
                assert!(app.settings_tab==target,"click must open retained page");
                for _ in 0..3 {imperial_route_menu(&mut app,&ctx,lang,vec![]);}
            }
            assert_eq!(format!("{original:?}"),format!("{:?}",app.module_settings),"presentation retains original owner/values");
        }
    }
}
