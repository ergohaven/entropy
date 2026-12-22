#[test]
fn velvet_final_page_enabled_first_single_heading_and_sorted_timeout_real_set_reload() {
    use crate::rynk::session::testing::{board,link,Stored};
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let d:serde_json::Value=serde_json::from_str(include_str!("test_fixtures/velvet_final_qube_definition.json")).unwrap();
    let ordered=[6,7,8,9,0,10,11,12,13,1,2,3,4,5,14,15,16,17,18,19];
    for (name, lang) in [("Ergohaven Velvet", crate::i18n::Language::Russian), ("Velvet (Qube)", crate::i18n::Language::English)] {
        let mut d = d.clone();
        d["name"] = name.into();
        if name == "Ergohaven Velvet" {
            d["settings"].as_array_mut().unwrap().retain(|group| group["name"] != "Qube display");
            d["entropy"].as_object_mut().unwrap().remove("firmwareUpdate");
        }
        let mut app=velvet_auto_layer_app();app.app_settings.language=lang;
        app.layout=Some(KeyboardLayout::from_vial_json(&d).unwrap());app.layout.as_mut().unwrap().firmware=FirmwareProtocol::Rynk;
        app.module_settings=EntropyApp::module_settings_from_definition(&d,&(0..500).collect::<Vec<_>>());
        let mut stored=Stored::new(8,6,16);for f in &app.module_settings.fields{stored.settings.insert(f.qsid,vec![0]);}
        let (board,state)=board(stored);app.hid_device=Some(crate::rynk::session::RynkSession::new(link("velvet-final",&board)).into());
        let rows=app.module_settings_rows();let ids:Vec<_>=rows.iter().filter_map(|row| match row {ModuleSettingsRow::Field{group_idx,field_idx}=>Some(app.module_settings.groups[*group_idx].fields[*field_idx].qsid),_=>None}).collect();
        assert_eq!(ids[0],334,"existing enabled toggle must precede DPI");assert_eq!(ids.iter().filter(|id|**id==334).count(),1);
        assert_eq!(ids.iter().copied().filter(|id| matches!(id, 324 | 339 | 335 | 141)).collect::<Vec<_>>(), [324, 339, 335, 141]);
        assert!(!ids.iter().any(|id| matches!(id, 336..=338)));
        let ctx=egui::Context::default();let mut text=vec![];for _ in 0..5{text=phenom_page_frame(&mut app,&ctx,vec![]);}
        assert_eq!(text.iter().filter(|(s,_)|s==crate::i18n::tr_catalog(lang,"modules_settings.trackball_title")).count(),1);
        let gi=app.module_settings.groups.iter().position(|g|g.fields.iter().any(|f|f.qsid==324)).unwrap();let fi=app.module_settings.groups[gi].fields.iter().position(|f|f.qsid==324).unwrap();
        let mut h=egui_kittest::Harness::builder().with_accessibility_check(false).allow_missing_glyphs().build_ui_state(move|ui,app:&mut EntropyApp|app.draw_module_settings_field_row(ui,gi,fi,700.0,54.0,false),app);
        h.run();assert!(state.lock().unwrap().writes().is_empty());
        for (position,wire) in ordered.into_iter().enumerate(){h.get_by_role(Role::Slider).set_value_accesskit(position as f64);h.run_steps(1);drain_hid_writes(h.state_mut(),&ctx);assert_eq!(state.lock().unwrap().settings.get(&324),Some(&vec![wire]));let loaded=EntropyApp::read_module_settings(&d,&[324],h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());assert_eq!(loaded.value(324),wire as u16);}
        h.state_mut().module_settings.set_value(324,255);h.run_steps(1);assert_eq!(h.state().module_settings.value(324),255);assert_eq!(h.state().pending_settings_write_value(324),None);
    }
}
