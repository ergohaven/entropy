#[test]
fn phenom_universal_settings_transport_reload_and_renderer() {
    use std::sync::{Arc, Mutex};
    let definition: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/phenom-universal-symbols-test1.json"
    ))
    .unwrap();
    let state = Arc::new(Mutex::new(std::collections::BTreeMap::from([
        (100u16, 0u16),
        (101, 0),
        (102, 0),
        (103, 0),
    ])));
    let attach = |state: Arc<Mutex<std::collections::BTreeMap<u16, u16>>>| {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        recorder.respond_by(move |r| {
            if r[..2] != [0xfe, 0x0a] && r[..2] != [0xfe, 0x0b] {
                return None;
            }
            let id = u16::from_le_bytes([r[2], r[3]]);
            let mut values = state.lock().unwrap();
            if !values.contains_key(&id) {
                return None;
            }
            let mut reply = *r;
            if r[1] == 0x0b {
                values.insert(id, u16::from_le_bytes([r[4], r[5]]));
            }
            let bytes = values[&id].to_le_bytes();
            if r[1] == 0x0a {
                reply = [0; 32];
                reply[1..3].copy_from_slice(&bytes);
            }
            Some(Ok(reply))
        });
        (hid, recorder)
    };
    let mut app = test_app();
    app.layout = Some(crate::keyboard::KeyboardLayout::from_vial_json(&definition).unwrap());
    app.layout_options_value = Some(3);
    let (hid, recorder) = attach(state.clone());
    app.module_settings =
        EntropyApp::read_module_settings(&definition, &[100, 101, 102, 103], &hid);
    app.hid_device = Some(hid.into());
    let group = app
        .module_settings
        .groups
        .iter()
        .position(|g| g.title == "Universal Symbols")
        .unwrap();
    let ctx = egui::Context::default();
    for (id, value) in [(100, 2), (101, 1), (102, 1), (103, 1)] {
        let field = app.module_settings.groups[group]
            .fields
            .iter()
            .find(|f| f.qsid == id)
            .unwrap()
            .clone();
        app.write_module_setting_value(group, &field, value);
        drain_hid_writes(&mut app, &ctx);
        assert_eq!(app.module_settings.value(id), value);
        assert_eq!(state.lock().unwrap()[&id], value);
    }
    assert_eq!(app.layout_options_value, Some(3));
    // New transport instance, same simulated device storage: no cached UI value.
    app.hid_device = None;
    let (reopened, _) = attach(state.clone());
    app.module_settings =
        EntropyApp::read_module_settings(&definition, &[100, 101, 102, 103], &reopened);
    for (id, value) in [(100, 2), (101, 1), (102, 1), (103, 1)] {
        assert_eq!(app.module_settings.value(id), value);
    }
    for id in 100..=103 {
        assert!(
            recorder
                .requests()
                .iter()
                .any(|r| r[..4] == [0xfe, 0x0b, id, 0])
        );
    }
    app.hid_device = Some(reopened.into());
    let before = app.module_settings.values.clone();
    let mut labels = Vec::new();
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::Shape::Vec(v) => {
                for s in v {
                    texts(s, out);
                }
            }
            _ => {}
        }
    }
    for _ in 0..2 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for i in 0..4 {
                app.draw_module_settings_field_row(ui, group, i, 700.0, 48.0, true);
            }
        });
        output.textures_delta.clear();
        labels.clear();
        for s in output.shapes {
            texts(&s.shape, &mut labels);
        }
    }
    for field in &app.module_settings.groups[group].fields {
        let expected =
            app.module_setting_label(app.module_settings.groups[group].kind, &field.title);
        assert!(labels.contains(&expected), "missing {expected}; {labels:?}");
    }
    assert_eq!(app.module_settings.values, before);
    assert_eq!(app.layout_options_value, Some(3));
}
