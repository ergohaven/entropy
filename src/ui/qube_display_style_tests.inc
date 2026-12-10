#[test]
fn qube_display_brightness_slider_painted_percent_stable_ru_en() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for width in [400.0, 520.0, 900.0, 1800.0] {
        for (lang, title) in [
            (crate::i18n::Language::Russian, "Яркость подсветки"),
            (crate::i18n::Language::English, "Backlight brightness"),
        ] {
            let mut app = test_app();
            app.app_settings.language = lang;
            app.module_settings = EntropyApp::module_settings_from_definition(
                &qube_display_definition(), &[336, 337, 338]);
            let mut h = egui_kittest::Harness::builder()
                .with_size(egui::vec2(width, 800.0))
                .with_accessibility_check(false).allow_missing_glyphs()
                .build_ui_state(|ui, app: &mut EntropyApp| {
                    app.draw_display_settings_page(ui, ui.max_rect());
                }, app);
            let mut frozen = None;
            for value in [0, 9, 10, 99, 100, 255] {
                h.state_mut().module_settings.set_value(336, value);
                h.run();
                let slider = h.get_by_role(Role::Slider).rect();
                assert!(h.query_by_role(Role::TextInput).is_none());
                let text = k04_threshold_painted_text(h.output());
                let label = text.iter().find(|(s, _)| s == title).expect("backlight label").1;
                let percent = text.iter().find(|(s, _)| s == &format!("{value}%")).expect("painted percent").1;
                assert!(percent.left() > slider.right());
                assert!((percent.center().y - slider.center().y).abs() < 1.0);
                println!("BRIGHTNESS_LAYOUT width={width} value={value} slider={slider:?} percent={percent:?} label={label:?}");
                assert!(percent.right() <= width, "percent clipped at {width}: {percent:?}");
                let rows = ["modules_settings.display_background", "modules_settings.display_text_size"].map(|key| {
                    text.iter().find(|(s, _)| s == crate::i18n::tr_catalog(lang, key)).unwrap().1
                });
                let positions = (slider, label, rows, percent.right());
                if let Some(expected) = frozen { assert_eq!(positions, expected, "digit-dependent layout {value}"); }
                frozen = Some(positions);
                assert_eq!(h.state().module_settings.value(336), value);
                assert_eq!(h.state().pending_settings_write_value(336), None);
                assert!(h.state().settings_write_task.is_none());
            }
        }
    }
}

#[test]
fn qube_display_brightness_unsent_coalescing_preserves_inflight_and_discrete_order() {
    use crate::rynk::session::testing::{board, link, Stored};
    use rmk_types_rynk::protocol::rynk::Cmd;
    for exact_contract in [true, false] {
        let mut app = test_app();
        app.module_settings = EntropyApp::module_settings_from_definition(
            &qube_display_definition(), &[336, 337, 338]);
        if !exact_contract { app.module_settings.groups[0].fields[0].max = 255; }
        let (board, state) = board(Stored::new(1, 1, 1));
        app.hid_device = Some(crate::rynk::session::RynkSession::new(link("brightness-coalesce", &board)).into());
        let fields = app.module_settings.groups[0].fields.clone();
        app.write_module_setting_value(0, &fields[0], 9);
        assert!(app.settings_write_task.is_some());
        assert!(app.hid_device.is_none(), "real settings writer owns the handle");
        for (index, value) in [(0, 10), (1, 1), (0, 99), (1, 0), (2, 1), (0, 100), (2, 0)] {
            app.write_module_setting_value(0, &fields[index], value);
        }
        drain_hid_writes(&mut app, &egui::Context::default());
        let s = state.lock().unwrap();
        assert_eq!(s.writes(), vec![Cmd::SetSetting; if exact_contract {6} else {8}],
            "one in-flight + final unsent brightness + four ordered selectors, scoped to exact contract");
        for (id, value) in [(336, 100), (337, 0), (338, 0)] {
            assert_eq!(s.settings.get(&id), Some(&vec![value]));
        }
    }
}

#[test]
fn qube_display_brightness_all_models_match_k04_track_and_keep_contracts() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let definitions = k04_slider_definitions();
    let reference = definitions.values().next().unwrap();
    for width in [520.0, 900.0, 1800.0] {
        for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
            let mut modules = series_ui_app(reference, FirmwareProtocol::Rynk, 0, 2, 0);
            modules.app_settings.language = lang;
            let mut reference_h = egui_kittest::Harness::builder()
                .with_size(egui::vec2(width, 1200.0)).with_accessibility_check(false)
                .allow_missing_glyphs().build_ui_state(|ui, app: &mut EntropyApp| {
                    app.draw_module_settings_page(ui, ui.max_rect());
                }, modules);
            reference_h.run();
            let track = reference_h.get_by_role(Role::Slider).rect();
            for name in ["K:04 Qube", "K:04 Mini Qube", "K:04 Micro Qube", "K:03 WE Qube",
                "Imperial44 WE Qube", "OP36 Qube", "Velvet WE Qube", "Velvet UI Qube"] {
                let mut app = test_app();
                let mut layout = crate::keyboard::KeyboardLayout::from_vial_json(reference).unwrap();
                layout.name = name.to_owned(); layout.firmware = FirmwareProtocol::Rynk;
                app.layout = Some(layout); app.app_settings.language = lang;
                app.module_settings = EntropyApp::module_settings_from_definition(
                    &qube_display_definition(), &[336, 337, 338]);
                let contract = app.module_settings.groups.clone();
                let mut h = egui_kittest::Harness::builder()
                    .with_size(egui::vec2(width, 1200.0)).with_accessibility_check(false)
                    .allow_missing_glyphs().build_ui_state(|ui, app: &mut EntropyApp| {
                        app.draw_display_settings_page(ui, ui.max_rect());
                    }, app);
                h.run();
                let actual = h.get_by_role(Role::Slider).rect();
                assert_eq!((actual.left(), actual.right(), actual.height()),
                    (track.left(), track.right(), track.height()), "{name} / {lang:?} / {width}");
                assert_eq!(format!("{:?}", h.state().module_settings.groups), format!("{contract:?}"));
                h.state_mut().module_settings = EntropyApp::module_settings_from_definition(
                    &qube_display_definition(), &[]);
                h.run();
                assert!(h.query_by_role(Role::Slider).is_none(), "no fabricated control for {name}");
            }
        }
    }
}

#[test]
fn qube_display_brightness_layout_stable_through_real_writer_handoff() {
    use crate::rynk::session::testing::{board, link, Stored};
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for width in [400.0, 900.0] {
        let mut app = test_app();
        app.module_settings = EntropyApp::module_settings_from_definition(
            &qube_display_definition(), &[336, 337, 338]);
        let (board, state) = board(Stored::new(1, 1, 1));
        app.hid_device = Some(crate::rynk::session::RynkSession::new(link("brightness-layout", &board)).into());
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(width, 800.0)).with_accessibility_check(false)
            .allow_missing_glyphs().build_ui_state(|ui, app: &mut EntropyApp| {
                app.draw_display_settings_page(ui, ui.max_rect());
            }, app);
        h.run();
        let positions = |h: &egui_kittest::Harness<EntropyApp>| {
            let text = k04_threshold_painted_text(h.output());
            (h.get_by_role(Role::Slider).rect(),
                ["modules_settings.display_background", "modules_settings.display_text_size"].map(|key| {
                    text.iter().find(|(s, _)| s == crate::i18n::tr_catalog(h.state().app_settings.language, key)).unwrap().1
                }))
        };
        let frozen = positions(&h);
        for value in [9.0, 10.0, 99.0, 100.0] {
            h.get_by_role(Role::Slider).set_value_accesskit(value); h.run_steps(1);
            assert!(h.state().hid_device.is_none());
            assert!(h.state().settings_write_task.is_some());
            assert_eq!(positions(&h), frozen);
        }
        drain_hid_writes(h.state_mut(), &egui::Context::default());
        h.run(); assert_eq!(positions(&h), frozen);
        assert_eq!(state.lock().unwrap().settings.get(&336), Some(&vec![100]));
        assert_eq!(state.lock().unwrap().writes().len(), 2);
        let track = h.get_by_role(Role::Slider).rect();
        h.hover_at(track.right_center()); h.run_steps(1);
        h.drag_at(track.right_center()); h.run_steps(1);
        for percent in [90.0, 10.0, 9.0, 0.0] {
            let pos = egui::pos2(egui::lerp(track.left()..=track.right(), percent / 100.0), track.center().y);
            h.hover_at(pos); h.run_steps(1);
            assert_eq!(positions(&h), frozen, "pointer drag layout {percent}");
            assert!(h.state().hid_device.is_none());
        }
        h.drop_at(track.left_center()); h.run_steps(1);
        assert_eq!(positions(&h), frozen);
        drain_hid_writes(h.state_mut(), &egui::Context::default());
        h.run(); assert_eq!(positions(&h), frozen);
        let loaded = EntropyApp::read_module_settings(&qube_display_definition(), &[336],
            h.state().hid_device.as_ref().unwrap().as_rynk().unwrap());
        assert_eq!(loaded.value(336), 0);
    }
}

// Real page paint comparison against the unchanged Modules renderer.
#[test]
fn qube_display_style_matches_frozen_module_metrics_ru_en() {
    fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2, f32)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.pos, t.galley.job.sections[0].format.font_id.size)),
            egui::Shape::Vec(v) => for s in v { texts(s, out); },
            _ => {}
        }
    }
    for width in [520.0, 900.0, 1200.0, 1800.0] {
        for lang in [crate::i18n::Language::Russian, crate::i18n::Language::English] {
            let ctx = egui::Context::default();
            let mut app = test_app();
            app.app_settings.language = lang;
            let mut definition = qube_display_definition();
            definition["settings"].as_array_mut().unwrap().push(serde_json::json!({"name":"Left module","fields":[
                {"type":"select","title":"Module","qsid":140,"variants":["None","Encoder","Trackball","Touchpad"]}
            ]}));
            app.module_settings = EntropyApp::module_settings_from_definition(&definition, &[140,336,337,338]);
            let render = |app: &mut EntropyApp, display: bool| {
                let mut out = ctx.run_ui(egui::RawInput {screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width,800.0))),..Default::default()}, |ui| {
                    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width,800.0));
                    if display {app.draw_display_settings_page(ui,rect)} else {app.draw_module_settings_page(ui,rect)}
                });
                out.textures_delta.clear();
                let mut labels=Vec::new();
                for s in &out.shapes {texts(&s.shape,&mut labels);}
                let edges: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
                    egui::Shape::LineSegment {points,..} if (points[0].y-points[1].y).abs()<0.1 && (points[1].x-points[0].x)>250.0 => Some((points[0].x,points[1].x)),_=>None
                }).collect();
                (labels,edges)
            };
            let (reference, edges) = render(&mut app,false);
            let label=reference.iter().find(|(s,_,_)| s=="Тип модуля" || s=="Module type").expect("module type paint");
            println!("FROZEN_MODULE width={width} lang={lang:?} label={label:?} edges={edges:?}");
            let metrics=crate::ui_style::ResponsiveMetrics::from_ctx(&ctx);
            let list_width=metrics.settings_page_content_width(width).min(width);
            let expected_left=(width-list_width)/2.0;
            let expected_row_width=metrics.settings_row_content_width_for(list_width);
            assert!((label.1.x-(expected_left+2.0)).abs()<0.1,"original reference moved");
            assert_eq!(label.2,13.0);
            assert!(edges.iter().all(|&(left,right)| (left-expected_left).abs()<0.1 && (right-left-expected_row_width).abs()<0.1));
            for brightness in [0,9,10,99,100] {
                for choice in [0,1] {
                    app.module_settings.set_value(336,brightness);
                    app.module_settings.set_value(337,choice);
                    app.module_settings.set_value(338,choice);
                    let before=app.module_settings.values.clone();
                    let (display,display_edges)=render(&mut app,true);
                    for key in ["modules_settings.display_brightness","modules_settings.display_background","modules_settings.display_text_size"] {
                        let title=crate::i18n::tr_catalog(lang,key);
                        let actual=display.iter().find(|(s,_,_)|s==title).expect("display label paint");
                        assert!((actual.1.x-label.1.x).abs()<0.1,"Display label column differs from frozen Modules: {actual:?} vs {label:?}");
                        assert_eq!(actual.2,label.2,"Display font differs from Modules");
                    }
                    let reference_control=reference.iter().find(|(s,_,_)|s=="Нет" || s=="None").expect("module selector paint");
                    for raw in ["Black", "Blue", "Compact", "Large"] {
                        let caption=module_setting_variant_label(lang,raw);
                        if let Some(actual)=display.iter().find(|(s,_,_)|s==&caption) {
                            assert_eq!(actual.1.x,reference_control.1.x,"selector ink column differs from Modules");
                            assert_eq!(actual.2,reference_control.2,"selector font differs from Modules");
                        }
                    }
                    assert_eq!(display_edges.len(),3);
                    assert!(display_edges.iter().all(|&edge|edge==edges[0]),"Display row/control right edge must match Modules: {display_edges:?} vs {edges:?}");
                    assert_eq!(app.module_settings.values,before,"paint must not write");
                    let (after,after_edges)=render(&mut app,false);
                    assert_eq!(after,reference,"page switch moved Modules");
                    assert_eq!(after_edges,edges);
                }
            }
        }
    }
}
