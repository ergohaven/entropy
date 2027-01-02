// Real classic_qube Imperial44 descriptor plus generate_vial_config metadata.
// Transport/storage are simulated by the existing Rynk board fixture.
fn imperial_definition() -> serde_json::Value {
    serde_json::from_str(include_str!("test_fixtures/imperial_qube_definition.json")).unwrap()
}

#[test]
fn imperial_qube_global_cold_product_keeps_legacy_identity_and_cache_namespace() {
    let mut legacy = rynk_device("cold-imperial44");
    legacy.name = "Imperial44".into(); legacy.product_id = 0x0044;
    let mut current = legacy.clone(); current.name = "Imperial44 (Qube)".into();
    assert_eq!(current.display_name_with_transport("Imperial44"), "Imperial44 (Qube)");
    assert_eq!(current.stable_identity(), legacy.stable_identity());
    assert!(legacy.stable_identity().matches(&current));
    assert_eq!(current.display_name_cache_key(), legacy.display_name_cache_key());
    for bus in ["Usb", "Bluetooth"] {
        legacy.bus_type = bus.into();
        assert_eq!(legacy.display_name_with_transport(&legacy.name), if bus == "Usb" {"Imperial44 (USB)"} else {"Imperial44 (Bluetooth)"});
    }
}

fn imperial_presentation_texts(output: &egui::FullOutput) -> Vec<String> {
    fn collect(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, texts)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for shape in &output.shapes { collect(&shape.shape, &mut texts); }
    texts
}

#[test]
fn imperial_qube_presentation_connect_selection_layout_and_about_keep_identity() {
    assert_imperial_qube_presentation(imperial_definition());
}

#[test]
fn imperial_qube_presentation_universal_connect_selection_layout_and_about_keep_identity() {
    assert_imperial_qube_presentation(serde_json::from_str(include_str!(
        "test_fixtures/imperial_qube_universal_definition.json")).unwrap());
}

#[test]
fn imperial_qube_presentation_requires_verified_definition_not_usb_or_encoder_count() {
    let mut dev = rynk_device("imperial-qualifiers");
    dev.name = "Imperial44".into();
    dev.product_id = 0x0044;
    let original = dev.clone();
    let json = imperial_definition();
    assert_eq!(dev.definition_product_name(&json), Some("Imperial44 (Qube)"));
    // classic_qube also stamps the release asset into its half-board definitions;
    // only the dongle advertises Qube display settings (build.rs).
    let mut half_definition = json.clone();
    half_definition["settings"].as_array_mut().unwrap().retain(|group| group["name"] != "Qube display");
    assert_eq!(dev.definition_product_name(&half_definition), None);
    for asset in [serde_json::Value::Null, serde_json::json!("imperial44"), serde_json::json!("op36-qube"), serde_json::json!(["imperial-qube"])] {
        let mut definition = json.clone();
        definition["entropy"]["firmwareUpdate"]["asset"] = asset;
        assert_eq!(dev.definition_product_name(&definition), None);
        assert_eq!(dev.display_name_with_transport(&dev.name), "Imperial44 (USB)");
    }
    let mut definition = json.clone();
    definition["firmware"]["name"] = serde_json::json!("QMK");
    assert_eq!(dev.definition_product_name(&definition), None);
    for (vendor, product) in [(0xFFFF, 0x0044), (0xE126, 0x0036), (0xE126, 0x0070), (0xE126, 0x00BE), (0xE126, 0x0074)] {
        dev.vendor_id = vendor; dev.product_id = product;
        assert_eq!(dev.definition_product_name(&json), None);
    }
    dev = original.clone();
    dev.bus_type = "Bluetooth".into();
    assert_eq!(dev.definition_product_name(&json), None);
    assert_eq!(dev.display_name_with_transport(&dev.name), "Imperial44 (Bluetooth)");
    dev = original;
    dev.firmware = FirmwareProtocol::Vial;
    assert_eq!(dev.definition_product_name(&json), None);
    assert_eq!(dev.display_name_with_transport(&dev.name), "Imperial44 (USB)");
}

fn assert_imperial_qube_presentation(json: serde_json::Value) {
    assert_imperial_qube_product_presentation(json, "Imperial44");
}

#[test]
fn imperial_qube_global_connected_product_rendering_preserves_raw_about_and_legacy_storage() {
    for data in [include_str!("test_fixtures/imperial_qube_global_definition.json"),
        include_str!("test_fixtures/imperial_qube_global_universal_definition.json")] {
        assert_imperial_qube_product_presentation(serde_json::from_str(data).unwrap(), "Imperial44(Qube)");
    }
}

fn assert_imperial_qube_product_presentation(json: serde_json::Value, product: &str) {
    assert_classic_qube_product_presentation(json, product, 0x0044, 8, 2, "Imperial44 (Qube)", "Imperial44");
}

// Rynk shares a live link by PhysicalId. Every simulated attachment must get
// its own endpoint, even for different descriptors running on the same thread.
fn qube_presentation_path(model: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!("qube-presentation-{model}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn assert_classic_qube_product_presentation(json: serde_json::Value, product: &str, pid: u16, rows: u8, encoders: u8, display: &str, storage: &str) {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let mut stored = Stored::new(rows, 6, 1);
    stored.definition = compressed(json.clone());
    stored.caps = caps::HOST_TIME | caps::HOST_MEDIA;
    for id in 336..=338 { stored.settings.insert(id, vec![1]); }
    for group in json["settings"].as_array().unwrap() { for f in group["fields"].as_array().unwrap() { if let Some(id)=f["qsid"].as_u64() { stored.settings.insert(id as u16, vec![0]); } } }
    stored.settings.insert(352, vec![0]);
    // Real protocol reads require an action for each physical encoder.
    for id in 0..encoders { stored.encoders.insert((0, id), Default::default()); }
    let (board, state) = board(stored);
    let path = qube_presentation_path(storage);
    let _held = link(&path, &board);
    let mut dev = rynk_device(&path);
    dev.name = product.into();
    dev.product_id = pid;
    let identity = dev.stable_identity();
    let cache_key = dev.display_name_cache_key();
    // Cold discovery cannot distinguish these same-VID/PID USB products.
    assert_eq!(dev.display_name_with_transport(&dev.name), if product == storage { format!("{storage} (USB)") } else { display.to_owned() });
    let result = EntropyApp::connect_rynk(&dev, crate::i18n::Language::English, &|_| Ok(())).unwrap();
    assert_eq!(result.device_name, storage);
    assert_eq!(result.about_info.product, product);
    assert_eq!(result.layout.name, KeyboardLayout::from_vial_json(&json).unwrap().name);
    assert!(state.lock().unwrap().writes().is_empty());

    let ctx = egui::Context::default();
    let mut app = EntropyApp::new_inert_for_test();
    app.headless = true;
    app.device_manager.replace_devices(vec![dev.clone()]);
    // Simulate an existing, normalized but topology-blind presentation cache.
    app.device_display_names.insert(cache_key.clone(), "Imperial44".into());
    let (tx, requests) = mpsc::channel();
    app.test_connect_requests = Some(tx);
    app.start_connect(0);
    let (_, tx) = requests.try_recv().unwrap();
    tx.send(ConnectTaskMessage::Done(Box::new(Ok(result)))).unwrap();
    app.poll_connect(&ctx);
    assert_eq!(app.device_display_names[&cache_key], display);
    assert_eq!(app.status_msg, format!("Connected: {display}"));
    assert_eq!(app.current_device_name, storage, "saved names retain their namespace");
    let current = &app.device_manager.devices()[0];
    assert_eq!(current.stable_identity(), identity);
    assert_eq!(current.display_name_cache_key(), cache_key);
    assert_eq!(current.path, path);
    assert_eq!(current.bus_type, "Usb");

    for lang in [crate::i18n::Language::English, crate::i18n::Language::Russian] {
        app.app_settings.language = lang;
        for (frame, page) in [0, 0, 1, 1, 2, 2].into_iter().enumerate() {
            let output = crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))),
                ..Default::default()
            }, |ui| {
                let rect = ui.max_rect();
                match page {
                    0 => app.draw_device_selection_empty_state(ui, rect),
                    1 => {
                        let tab = egui::Rect::from_min_size(egui::pos2(350.0, 20.0), egui::vec2(100.0, 28.0));
                        ui.ctx().data_mut(|d| d.insert_temp(device_dropdown_open_id(), true));
                        app.draw_layout_device_dropdown(ui, &ctx, lang, Some(tab), true, false, false);
                    }
                    _ => app.draw_about_device_page(ui, rect),
                }
            }));
            if frame % 2 == 0 { continue; } // egui Area has an initial sizing pass.
            let texts = imperial_presentation_texts(&output);
            assert!(texts.iter().any(|t| t.contains(display)), "page {page}: {texts:?}");
            assert!(!texts.iter().any(|t| t.contains(&format!("{storage} (USB)"))), "{texts:?}");
        }
    }
    assert_eq!(app.device_about_info.as_ref().unwrap().product, product);
    assert!(state.lock().unwrap().writes().is_empty(), "presentation writes no firmware state");
}
