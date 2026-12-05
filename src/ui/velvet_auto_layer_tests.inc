fn velvet_auto_layer_app() -> EntropyApp {
    let mut app = velvet_trackball_app();
    let d: serde_json::Value = serde_json::from_str(include_str!("test_fixtures/velvet_autolayer_qube_definition.json")).unwrap();
    app.module_settings = EntropyApp::module_settings_from_definition(&d, &(0..500).collect::<Vec<_>>());
    for id in app.module_settings.fields.iter().map(|f| f.qsid).collect::<Vec<_>>() { app.module_settings.set_value(id, 1); }
    app.module_settings.set_value(135, 0); app.module_settings.set_value(339, 2); app.module_settings.set_value(335, 0);
    app
}

#[test]
fn velvet_auto_key_shared_copy_painted_and_hover_ru_en() {
    let mut failures = Vec::new();
    for (lang, label, tooltip) in [
        (crate::i18n::Language::Russian, "Выключение автослоя по клавише", "Выключение автослоя при нажатии обычной клавиши"),
        (crate::i18n::Language::English, "Auto layer deactivate on key", "Deactivate the auto layer when an ordinary key is pressed"),
    ] {
        let mut app = velvet_auto_layer_app();
        app.app_settings.language = lang;
        let field = app.module_settings.fields.iter().find(|f| f.qsid == 335).unwrap();
        assert_eq!(field.title, "Auto layer deactivate on key");
        let actual_label = app.module_setting_label(ModuleSettingsGroupKind::AutoLayer, &field.title);
        let before = app.module_settings.values.clone();
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut text = vec![];
        for _ in 0..5 { text = phenom_page_frame(&mut app, &ctx, vec![]); }
        if text.iter().filter(|(s, _)| s == label).count() != 1 {
            failures.push(format!("{lang:?}: painted field335 label expected {label:?}, actual {actual_label:?}"));
        }
        let pos = text.iter().find(|(s, _)| s == &actual_label).expect("actual field335 label is painted").1.center();
        for _ in 0..12 { text = phenom_page_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos)]); }
        assert!(text.iter().any(|(s, _)| s == tooltip), "{lang:?}: missing actual hover {tooltip:?}");
        println!("{lang:?}: painted field335={actual_label:?}; hover={tooltip:?}");
        assert_eq!(app.module_settings.values, before);
        assert!(app.settings_write_task.is_none());
        assert_eq!(app.pending_settings_write_value(335), None);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn velvet_auto_layer_painted_ru_en_all_modes_order_hover_stable_geometry() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
        let mut app=velvet_auto_layer_app(); app.app_settings.language=lang;
        let mut h=egui_kittest::Harness::builder().with_size(egui::vec2(1400.0,1600.0)).with_accessibility_check(false).allow_missing_glyphs()
            .build_ui_state(|ui,app:&mut EntropyApp|app.draw_module_settings_page(ui,ui.max_rect()),app);
        let ctx=egui::Context::default(); ctx.global_style_mut(|s|s.interaction.tooltip_delay=0.0);
        let deactivate=if lang==crate::i18n::Language::Russian {"Выключение автослоя по клавише"}else{"Auto layer deactivate on key"};
        let threshold=crate::i18n::tr_catalog(lang,"modules_settings.k04_threshold");
        for mode in 0..4 {
            h.state_mut().module_settings.set_value(135,mode);h.run();
            assert_eq!(h.get_all_by_role(Role::Slider).count(),if mode==0{2}else{3});
            let mut reference=None;
            for raw in [0,9,10,99,100,255] {
                h.state_mut().module_settings.set_value(339,raw);
                let before=h.state().module_settings.values.clone();
                let mut text=vec![];for _ in 0..5{text=phenom_page_frame(h.state_mut(),&ctx,vec![]);}
                let rect=|s:&str|text.iter().find(|(t,_)|t==s).unwrap_or_else(||panic!("missing {s}: {text:?}")).1;
                let timeout=rect(crate::i18n::tr_catalog(lang,"modules_settings.auto_layer_timeout"));
                let t=rect(threshold);let d=rect(deactivate);
                let sticky=rect(crate::i18n::tr_catalog(lang,"modules_settings.velvet_trackball_sticky"));
                assert!(timeout.center().y<t.center().y&&t.center().y<d.center().y&&d.center().y<sticky.center().y);
                let geometry=(t,d,sticky,rect(crate::i18n::tr_catalog(lang,"modules_settings.k04_threshold_less")),rect(crate::i18n::tr_catalog(lang,"modules_settings.k04_threshold_more")));
                if let Some(expected)=reference{assert_eq!(geometry,expected);}else{reference=Some(geometry);}
                assert!(!text.iter().any(|(s,_)|s==&raw.to_string()),"threshold has no raw suffix");
                assert_eq!(h.state().module_settings.values,before);
                assert!(h.state().settings_write_task.is_none());assert_eq!(h.state().pending_settings_write_value(339),None);
            }
            for (label,hint) in [(threshold,crate::i18n::tr_catalog(lang,"modules_settings.k04_threshold_tooltip")),(deactivate,crate::i18n::tr_catalog(lang,"modules_settings.phenom_auto_key_tooltip"))] {
                let mut text=vec![];for _ in 0..5{text=phenom_page_frame(h.state_mut(),&ctx,vec![]);}
                let pos=text.iter().find(|(s,_)|s==label).unwrap().1.center();
                for _ in 0..12{text=phenom_page_frame(h.state_mut(),&ctx,vec![egui::Event::PointerMoved(pos)]);}
                assert!(text.iter().any(|(s,_)|s==hint),"missing hover {hint}");
            }
        }
    }
}

#[test]
fn velvet_auto_layer_real_rynk_threshold_edit_and_toggle_set_reload() {
    use crate::rynk::session::testing::{board,link,Stored};
    use egui::accesskit::Role;use egui_kittest::kittest::Queryable;
    let definition=serde_json::from_str(include_str!("test_fixtures/velvet_autolayer_qube_definition.json")).unwrap();
    for id in [339,335] {
        let mut app=velvet_auto_layer_app();let mut stored=Stored::new(8,6,16);
        for (&key,&value) in &app.module_settings.values {stored.settings.insert(key,vec![value as u8]);}
        let (board,state)=board(stored);app.hid_device=Some(crate::rynk::session::RynkSession::new(link("velvet-autolayer",&board)).into());
        let gi=app.module_settings.groups.iter().position(|g|g.fields.iter().any(|f|f.qsid==id)).unwrap();
        let fi=app.module_settings.groups[gi].fields.iter().position(|f|f.qsid==id).unwrap();
        let mut h=egui_kittest::Harness::builder().with_accessibility_check(false).allow_missing_glyphs()
            .build_ui_state(move|ui,app:&mut EntropyApp|app.draw_module_settings_field_row(ui,gi,fi,700.0,54.0,false),app);
        h.run();assert!(state.lock().unwrap().writes().is_empty());
        if id==339 {
            for value in [0,1,50,99,100] {
                h.get_by_role(Role::Slider).set_value_accesskit(f64::from(value));h.run_steps(1);
                drain_hid_writes(h.state_mut(),&egui::Context::default());
                assert_eq!(state.lock().unwrap().settings.get(&339),Some(&vec![value as u8]));
                let loaded=EntropyApp::read_module_settings(&definition,&[339],h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());assert_eq!(loaded.value(339),value);
            }
            let rect=h.get_by_role(Role::Slider).rect();
            for (pos,value) in [(rect.left_center(),0u16),(rect.right_center(),100)] {
                h.drag_at(pos);h.run_steps(1);h.drop_at(pos);h.run_steps(1);
                drain_hid_writes(h.state_mut(),&egui::Context::default());
                assert_eq!(state.lock().unwrap().settings.get(&339),Some(&vec![value as u8]));
                let loaded=EntropyApp::read_module_settings(&definition,&[339],h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());assert_eq!(loaded.value(339),value);
            }
        } else {
            // Locate the actual painted switch by its responsive proportions.
            let ctx=egui::Context::default();
            for value in [1u16,0] {
                let mut switch=None;
                for _ in 0..5 {
                    let out=crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput::default(),|ui|h.state_mut().draw_module_settings_field_row(ui,gi,fi,700.0,54.0,false)));
                    switch=out.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Rect(r) if r.rect.height()>10.0&&r.rect.height()<35.0&&(1.8..2.2).contains(&(r.rect.width()/r.rect.height()))=>Some(r.rect.center()),_=>None});
                }
                let pos=switch.expect("painted switch");
                for pressed in [true,false] {let _ = crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput{events:vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE}],..Default::default()},|ui|h.state_mut().draw_module_settings_field_row(ui,gi,fi,700.0,54.0,false)));}
                drain_hid_writes(h.state_mut(),&ctx);
                assert_eq!(state.lock().unwrap().settings.get(&335),Some(&vec![value as u8]));
                let loaded=EntropyApp::read_module_settings(&definition,&[335],h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());assert_eq!(loaded.value(335),value);
            }
        }
        for (&key,&value) in &velvet_auto_layer_app().module_settings.values {if key!=id{assert_eq!(state.lock().unwrap().settings.get(&key),Some(&vec![value as u8]));}}
    }
}

#[test]
fn velvet_auto_layer_exact_contract_and_legacy_absence_guards() {
    let mut app=velvet_auto_layer_app();let gi=app.module_settings.groups.iter().position(|g|g.kind==ModuleSettingsGroupKind::AutoLayer).unwrap();
    let field=app.module_settings.groups[gi].fields.iter().find(|f|f.qsid==339).unwrap().clone();
    assert!(app.k04_threshold_field(ModuleSettingsGroupKind::AutoLayer,&field));
    for qsid in [334,338,340] {let mut f=field.clone();f.qsid=qsid;assert!(!app.k04_threshold_field(ModuleSettingsGroupKind::AutoLayer,&f));}
    for max in [99,101] {let mut f=field.clone();f.max=max;assert!(!app.k04_threshold_field(ModuleSettingsGroupKind::AutoLayer,&f));}
    app.layout.as_mut().unwrap().firmware=FirmwareProtocol::Vial;assert!(!app.k04_threshold_field(ModuleSettingsGroupKind::AutoLayer,&field));
    let legacy=velvet_trackball_app();assert!(!legacy.module_settings.fields.iter().any(|f|matches!(f.qsid,335|339)));
    assert_eq!(legacy.module_settings.fields.iter().filter(|f|f.qsid==334).count(),1);
}
