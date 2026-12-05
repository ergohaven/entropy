#[test]
fn op36_module_route_display_retains_real_writer_reload_and_no_paint_writes() {
    use crate::rynk::session::testing::{board,link,Stored};
    use rmk_types_rynk::protocol::rynk::Cmd;
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for data in [include_str!("test_fixtures/op36_qube_definition.json"),
        include_str!("test_fixtures/op36_named_qube_universal_definition.json")] {
        let definition:serde_json::Value=serde_json::from_str(data).unwrap();
        let ids=vec![336,337,338];
        let mut stored=Stored::new(1,1,1);
        for id in &ids {stored.settings.insert(*id,vec![0]);}
        let (board,state)=board(stored); let mut app=test_app();
        let layout=KeyboardLayout::from_vial_json(&definition).unwrap();
        app.layout=Some(layout.clone());
        app.module_settings=EntropyApp::module_settings_from_definition(&definition,&ids);
        app.device_manager.replace_devices(vec![crate::device::Device {
            name:"OP36 (Qube)".into(),vendor_id:0xE126,product_id:0x0036,manufacturer:"Ergohaven".into(),
            serial_number:String::new(),bus_type:"Usb".into(),path:"op36-module-route-display".into(),
            instance_token:String::new(),firmware:FirmwareProtocol::Rynk,
        }]);
        app.selected_device=Some(0);
        app.hid_device=Some(crate::rynk::session::RynkSession::new(link("op36-module-route-display",&board)).into());
        app.module_settings=EntropyApp::read_module_settings(&definition,&ids,app.hid_device.as_ref().unwrap().as_rynk().unwrap());
        let ctx=egui::Context::default();
        for language in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
            app.app_settings.language=language;
            app.main_menu_tab=MainMenuTab::Settings; app.settings_tab=SettingsTab::Modules;
            let out=crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
                screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1000.0,800.0))),..Default::default()
            },|ui| {let rect=ui.max_rect();app.draw_settings_screen(ui,&layout,&ctx,0.0,rect)}));
            assert!(app.settings_tab==SettingsTab::Display);
            let texts=k04_threshold_painted_text(&out);
            for key in ["modules_settings.display_background","modules_settings.display_text_size"] {
                assert!(texts.iter().any(|(s,_)|s==crate::i18n::tr_catalog(language,key)));
            }
        }
        assert!(state.lock().unwrap().writes().is_empty());
        for (qsid,value) in [(336,37),(337,1),(338,1)] {
            let (index,field)=app.module_settings.groups.iter().enumerate().find_map(|(i,g)|
                g.fields.iter().find(|f|f.qsid==qsid).map(|f|(i,f.clone()))).unwrap();
            app.write_module_setting_value(index,&field,value); drain_hid_writes(&mut app,&ctx);
            assert_eq!(state.lock().unwrap().settings[&qsid],vec![value as u8]);
        }
        app.module_settings=EntropyApp::read_module_settings(&definition,&ids,app.hid_device.as_ref().unwrap().as_rynk().unwrap());
        assert_eq!([app.module_settings.value(336),app.module_settings.value(337),app.module_settings.value(338)],[37,1,1]);
        let state=state.lock().unwrap();
        assert_eq!(state.writes(),vec![Cmd::SetSetting;3]);
        assert_eq!(state.received.iter().filter(|cmd|**cmd==Cmd::GetSetting).count(),6);
    }
}
