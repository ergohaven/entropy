
#[test]
fn imperial_qube_display_retained_native_write_reload_keeps_global_owner_and_no_spurious_writes() {
    use crate::rynk::session::testing::{board,link,Stored};
    use rmk_types_rynk::protocol::rynk::Cmd;
    for universal in [false,true] {
        let definition=imperial_global_definition(universal);let ids=vec![336,337,338,340,342,352];
        let mut stored=Stored::new(1,1,1);for id in &ids {stored.settings.insert(*id,vec![0]);}
        let (board,state)=board(stored);let mut app=test_app();
        app.layout=Some(KeyboardLayout::from_vial_json(&definition).unwrap());
        app.module_settings=EntropyApp::module_settings_from_definition(&definition,&ids);
        for id in &ids {app.module_settings.set_value(*id,0);}
        app.hid_device=Some(crate::rynk::session::RynkSession::new(link("imperial-display-native",&board)).into());
        let ctx=egui::Context::default();
        for language in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
            app.app_settings.language=language;
            let out=crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1000.0,800.0))),..Default::default()},|ui|app.draw_display_settings_page(ui,ui.max_rect())));
            let texts=k04_threshold_painted_text(&out);
            for key in ["modules_settings.display_background","modules_settings.display_text_size"] {assert!(texts.iter().any(|(s,_)|s==crate::i18n::tr_catalog(language,key)));}
        }
        assert!(state.lock().unwrap().writes().is_empty());
        for (qsid,value) in [(336,37),(337,1),(338,1)] {
            let (index,field)=app.module_settings.groups.iter().enumerate().find_map(|(i,g)|g.fields.iter().find(|f|f.qsid==qsid).map(|f|(i,f.clone()))).unwrap();
            app.write_module_setting_value(index,&field,value);drain_hid_writes(&mut app,&ctx);
            assert_eq!(state.lock().unwrap().settings[&qsid],vec![value as u8]);
        }
        app.module_settings=EntropyApp::read_module_settings(&definition,&ids,app.hid_device.as_ref().unwrap().as_rynk().unwrap());
        assert_eq!([app.module_settings.value(336),app.module_settings.value(337),app.module_settings.value(338),app.module_settings.value(352)],[37,1,1,0]);
        assert_eq!(state.lock().unwrap().writes(),vec![Cmd::SetSetting;3]);
        assert!(app.global_encoder_settings_group().is_some());
    }
}
