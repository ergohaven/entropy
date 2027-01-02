//! Real layout/menu/file-dispatch code with controlled picker, HID and desktop inputs.
//! Each test owns an isolated output root, including settings and auto-backups.

impl super::EntropyApp {
    pub(crate) fn test_unattended_resident_snapshot_available(&self) -> bool {
        self.entlayout_snapshot().is_some()
    }
}

// These historical complete-import fixtures model pre-schema2 firmware. Keep
// their stateful resource replies, but explicitly reject optional resident
// negotiation at the OS HID boundary instead of returning ambiguous zeros.
// A case-specific reply/error always wins, including malformed capability tests.
pub(super) trait LegacyResidentFixture {
    fn respond_as_legacy(
        &self,
        responder: impl FnMut(&[u8; 32]) -> Option<Result<[u8; 32], String>> + Send + 'static,
    );
}
impl LegacyResidentFixture for crate::hid::TestHidRecorder {
    fn respond_as_legacy(
        &self,
        mut responder: impl FnMut(&[u8; 32]) -> Option<Result<[u8; 32], String>> + Send + 'static,
    ) {
        self.respond_by(move |p| {
            responder(p).or_else(|| {
                (p[..3] == [0xeb, 8, 0xa5] && matches!(p[3], 1 | 2 | 3)
                    && p[8..].iter().all(|b| *b == 0)).then_some(Ok(*p))
            })
        });
    }
}


fn assert_legacy_archive_negotiation(requests: &[[u8; 32]]) {
    assert_eq!(requests.len(), 3, "schema3, schema2, then correlated v1 fallback");
    for (request, schema) in requests.iter().zip([3, 2, 1]) {
        assert_eq!(request[..4], [0xeb, 8, 0xa5, schema]);
        assert!(request[8..].iter().all(|byte| *byte == 0), "capability-only traffic");
    }
}

include!("entlayout_review_fixes_tests.rs");
include!("phenom_application_tests.inc");

fn drain_pending_layout_import(app: &mut EntropyApp, ctx: &egui::Context, now: f64) {
    // Full-device transfers need headroom when integration tests run in parallel.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.import_pending() || app.vial_hid_task_active() || app.gui_entlayout_preparation.is_some() {
        assert!(std::time::Instant::now() < deadline, "import lifecycle stalled: {}", app.status_msg);
        app.tick_layout_import_lifecycle_for_test(ctx, now);
        std::thread::yield_now();
    }
}

fn assert_imported_profile_content_and_authorship(
    actual: &std::collections::BTreeMap<String, crate::application_layouts::ApplicationLayout>,
    source: &std::collections::BTreeMap<String, crate::application_layouts::ApplicationLayout>,
    previous: &std::collections::BTreeMap<String, crate::application_layouts::ApplicationLayout>,
) {
    let mut expected = source.clone();
    for (id, profile) in &mut expected {
        // Explicit imports create local intent, never copy file provenance.
        profile.user_edit_revision = previous.get(id)
            .map_or(0, |old| old.user_edit_revision).wrapping_add(1).max(1);
    }
    // Keep every binding, name, rule and other serialized field in the equality.
    assert_eq!(actual, &expected);
}

#[test]
fn complete_macropad_import_rejects_sm62_profile_width_before_hid() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (app, packets, application) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.application_layouts.as_mut().unwrap().get_mut(&application).unwrap().layers = vec![vec![4; 62];16];
    let before = packets.requests().len();
    assert!(app.validate_entlayout_file(&bundle).is_err(), "SM62 controls cannot enter a Macropad profile store");
    assert_eq!(packets.requests().len(), before);
}

#[test]
fn gui_export_recovers_uncertain_names_at_ready_entry() {
    gui_export_uncertain_names("ready", true);
}

#[test]
fn gui_export_uncertain_names_read_error_stays_fail_closed() {
    gui_export_uncertain_names("ready", false);
}

#[test]
fn gui_export_uncertain_names_waits_for_borrowed_hid() {
    gui_export_uncertain_names("borrowed", true);
}

#[test]
fn gui_export_uncertain_names_recovers_after_real_full_load() {
    gui_export_uncertain_names("cold", true);
}

fn gui_export_uncertain_names(mode: &str, recovered: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.current_device_name = "Macropad".into();
    app.app_settings.language = crate::i18n::Language::English;
    app.deferred_device_load = DeferredDeviceLoadState::complete(8);
    for profile in app
        .application_layout_settings_mut()
        .unwrap()
        .layouts
        .values_mut()
    {
        profile.seed_unset_keycodes(
            [[4; crate::application_layouts::APPLICATION_LAYOUT_CONTROL_COUNT];
                crate::application_layouts::APPLICATION_LAYOUT_LAYER_COUNT],
        );
    }
    app.app_settings.application_layouts.insert(
        "unrelated-device".into(),
        DeviceApplicationLayouts::default(),
    );
    let fail_get = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let fail = fail_get.clone();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let mut gate = Some(release_rx);
    let mut name = String::new();
    let held_opcode = if mode == "borrowed" { 0xfe } else { 0x12 };
    recorder.respond_as_legacy(move |r| {
        if (r[0] == held_opcode && (r[0] != 0xfe || r[1] == 0x08)) && gate.is_some() {
            entered_tx.send(()).unwrap();
            gate.take()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            return Some(Ok([0; 32]));
        }
        if r[..4] == [0xfe, 0x0b, 200, 0] {
            let end = r[4..].iter().position(|b| *b == 0).unwrap_or(28);
            name = String::from_utf8(r[4..4 + end].to_vec()).unwrap();
            Some(Ok([0; 32]))
        } else if r[..4] == [0xfe, 0x0a, 200, 0] {
            if fail.load(std::sync::atomic::Ordering::SeqCst) {
                return Some(Ok([0xff; 32]));
            }
            let mut response = [0; 32];
            response[1..1 + name.len()].copy_from_slice(name.as_bytes());
            Some(Ok(response))
        } else if r[0] == 0x12 {
            Some(Ok([0; 32]))
        } else {
            None
        }
    });
    let ctx = egui::Context::default();
    // Finish ordinary first-frame binding/catalog initialization before taking
    // preservation snapshots; export is not responsible for those migrations.
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.rename_application_layout_layer(DEFAULT_APPLICATION_LAYOUT_ID, 0, "Draft".into());
    app.poll_vial_hid_task(&ctx);
    assert!(app.defer_exit_until_hid_write_returns(&ctx));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while app.hid_write_lifecycle_busy() {
        app.poll_vial_hid_task(&ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.finish_deferred_exit_after_hid_write(&ctx);
    assert!(
        !app.exit_after_hid_write,
        "failed readback blocked exit drain"
    );
    assert!(app.selected_layer_names_uncertain());
    assert!(app.entlayout_snapshot().is_none());
    assert!(app.write_entlayout_auto_backup().is_err());
    save_app_settings(&app.app_settings);
    let settings = serde_json::to_value(&app.app_settings).unwrap();
    let persisted = std::fs::read(app_settings_path()).unwrap();
    let path = storage.path().join("recovered.entlayout");
    std::fs::write(&path, b"existing destination").unwrap();
    let reads = recorder
        .requests()
        .iter()
        .filter(|r| r[..2] == [0xfe, 0x0a])
        .count();
    fail_get.store(!recovered, std::sync::atomic::Ordering::SeqCst);
    if mode == "cold" {
        app.deferred_device_load = DeferredDeviceLoadState::staged(DeferredDeviceLoadContext {
            json: std::sync::Arc::new(serde_json::json!({})),
            supported_qmk_settings: std::sync::Arc::new(vec![]),
            definition_fingerprint: 42,
            layer_count: 8,
            rows: 5,
            cols: 3,
            encoder_count: 1,
            macro_count: 0,
            macro_memory_bytes: Some(0),
            tap_dance_count: 0,
            combo_count: 0,
            key_override_count: 0,
            alt_repeat_count: 0,
            modules_supported: false,
            touchpad_supported: false,
            bluetooth_supported: false,
            layer_leds_supported: false,
            rgb_supported: false,
            lighting_mode: None,
            supports_rmk_native_key_actions: false,
            supports_universal_numero: false,
            supports_universal_symbols: false,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            supports_rmk_native_combo_output: false,
            supports_rmk_native_tap_dance_actions: false,
            supports_rmk_combo_layers: false,
        });
    } else if mode == "borrowed" {
        assert_eq!(
            app.start_vial_hid_operation(&ctx, crate::app::vial_hid_task::VialHidOperation::Lock),
            crate::app::vial_hid_task::VialHidTaskStart::Started
        );
    }
    crate::app::file_dialog::set_test_dialog_result(Some(path.clone()));
    app.request_entlayout_export_after_full_load();
    if mode != "ready" {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
            if entered_rx.try_recv().is_ok() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "deferred read never started: {}",
                app.status_msg
            );
            std::thread::yield_now();
        }
        assert!(app.hid_device.is_none());
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
        // Release before assertions so a failing regression cannot strand a worker.
        release_tx.send(()).unwrap();
        assert!(
            app.deferred_full_layout_action_pending(),
            "export discarded while HID was borrowed: {}",
            app.status_msg
        );
        assert!(app.pending_file_dialog.is_none());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while app.deferred_full_layout_action_pending() || app.vial_hid_task_active() {
            app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
            assert!(
                std::time::Instant::now() < deadline,
                "export never finished: {}",
                app.status_msg
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    assert!(
        recorder
            .requests()
            .iter()
            .filter(|r| r[..2] == [0xfe, 0x0a])
            .count()
            > reads,
        "normal export never reached read-only recovery: {}",
        app.status_msg
    );
    if recovered {
        assert!(
            app.pending_file_dialog.is_some(),
            "recovery did not reach picker: {}",
            app.status_msg
        );
        assert!(!app.selected_layer_names_uncertain());
        assert_eq!(app.layer_names[0], "Draft");
        app.poll_file_dialog(&ctx);
        let bundle: EntLayoutFile = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        app.validate_entlayout_file(&bundle).unwrap();
        assert_eq!(bundle.data.layer_names[0], "Draft");
    } else {
        assert!(app.pending_file_dialog.is_none());
        assert!(
            app.status_msg.contains("Layer name not saved"),
            "{}",
            app.status_msg
        );
        assert!(app.selected_layer_names_uncertain());
        assert!(app.entlayout_snapshot().is_none());
        assert!(app.write_entlayout_auto_backup().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"existing destination");
    }
    assert_eq!(
        recorder
            .requests()
            .iter()
            .filter(|r| r[..2] == [0xfe, 0x0b])
            .count(),
        1,
        "automatic SET retry"
    );
    assert!(
        !recorder
            .requests()
            .iter()
            .any(|r| matches!(r[0], 0x05 | 0x07 | 0x0f)),
        "export mutated device data"
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), settings);
    assert_eq!(std::fs::read(app_settings_path()).unwrap(), persisted);
}

#[test]
fn uncertain_layer_name_blocks_unchecked_snapshot_and_auto_backup() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let ctx = egui::Context::default();
    app.deferred_device_load = DeferredDeviceLoadState::complete(16);
    recorder.respond_as_legacy(|request| {
        if request[..2] == [0xfe, 0x0b] { Some(Ok([0; 32])) }
        else if request[..2] == [0xfe, 0x0a] { Some(Ok([0xff; 32])) }
        else { None }
    });
    app.rename_application_layout_layer(
        crate::application_layouts::DEFAULT_APPLICATION_LAYOUT_ID,
        0,
        "Draft".into(),
    );
    app.poll_vial_hid_task(&ctx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while app.hid_write_lifecycle_busy() {
        app.poll_vial_hid_task(&ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(app.selected_layer_names_uncertain());
    assert!(
        app.entlayout_snapshot().is_none(),
        "unchecked snapshot treated uncertainty as current"
    );
    assert!(app.write_entlayout_auto_backup().is_err());
}

#[test]
fn macropad_layer_name_get_failure_rolls_back_host_publication() {
    assert_layer_name_failure_rolls_back(false);
}

#[test]
fn macropad_layer_name_set_failure_rolls_back_host_publication() {
    assert_layer_name_failure_rolls_back(true);
}

fn assert_layer_name_failure_rolls_back(fail_set: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    app.current_device_name = "M4CR0Pad v3".into();
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("names.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .layers[0][0] = 99;
    save_app_settings(&app.app_settings);
    let before = serde_json::to_value(&app.app_settings).unwrap();
    let persisted = std::fs::read(app_settings_path()).unwrap();
    let names_path = layer_names_path(&app.current_device_name);
    std::fs::create_dir_all(names_path.parent().unwrap()).unwrap();
    std::fs::write(&names_path, b"old sidecar").unwrap();
    app.supported_qmk_settings = vec![200];
    let mut keys = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| {
        if request[0] == 0xfe
            && matches!(request[1], 0x0a | 0x0b)
            && request[2..4] == 200u16.to_le_bytes()
        {
            if request[1] == if fail_set { 0x0b } else { 0x0a } {
                return Some(Err("injected layer-name failure".into()));
            }
            let mut response = *request;
            response[4..].fill(0);
            return Some(Ok(response));
        }
        match request[0] {
            0x05 => {
                keys.insert(
                    (request[1], request[2], request[3]),
                    [request[4], request[5]],
                );
                Some(Ok([0; 32]))
            }
            0x04 => {
                let mut response = [0; 32];
                if let Some(code) = keys.get(&(request[1], request[2], request[3])) {
                    response[4..6].copy_from_slice(code);
                }
                Some(Ok(response))
            }
            _ => None,
        }
    });
    let result = app.import_entlayout_from_path(&path);
    assert!(
        result.is_err(),
        "supported layer-name failure must not report complete: {result:?}"
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert_eq!(std::fs::read(app_settings_path()).unwrap(), persisted);
    assert_eq!(std::fs::read(names_path).unwrap(), b"old sidecar");
    assert!(!macro_metadata_path(&app.current_device_name).exists());
}
#[test]
fn macropad_cold_json_export_discovers_and_reads_pictograms() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.display_settings.pictograms.supported = None;
    let mut library = PictogramLibrary::blank();
    library.set_colored(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES], [1, 2, 3]);
    let mut responses = std::collections::VecDeque::from(
        crate::app::pictograms::test_pictogram_read_responses(&library),
    );
    recorder.respond_as_legacy(move |request| {
        matches!(request[0], 0xc0 | 0xca | 0xcb)
            .then(|| Ok(responses.pop_front().expect("unexpected pictogram request")))
    });
    let json = app.entlayout_export_json().unwrap().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["pictograms"][0]["bitmap"],
        serde_json::json!(vec![0x55; PICTOGRAM_BYTES])
    );
    assert_eq!(app.display_settings.pictograms.supported, Some(true));
    assert!(app.display_settings.pictograms.loaded);
    assert!(recorder.requests().iter().any(|request| request[0] == 0xc0));
}

#[test]
fn macropad_ordinary_import_retries_unconfirmed_capability_after_transport_recovers() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let previous_profiles = app.application_layout_settings().unwrap().layouts.clone();
    let bundle = app.entlayout_snapshot().unwrap();
    let input = storage.path().join("retry.entlayout");
    write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
    let original_input = std::fs::read(&input).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    save_app_settings(&app.app_settings);
    let saved = std::fs::read(app_settings_path()).unwrap();
    let info = app.device_about_info.as_mut().unwrap();
    info.supports_application_layouts = false;
    info.application_layout_probe_failed = true;
    let recovered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let transport = recovered.clone();
    let mut keys = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| {
        let mut response = [0; 32];
        match request[0] {
            0xe6 => {
                assert_eq!(
                    &request[..5],
                    &[
                        0xe6,
                        crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION,
                        0xa5,
                        0,
                        0
                    ]
                );
                assert!(request[5..].iter().all(|byte| *byte == 0));
                if !transport.load(std::sync::atomic::Ordering::SeqCst) {
                    return Some(Err("injected capability read failure".into()));
                }
                response[..3].copy_from_slice(&[
                    0xe6,
                    crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION,
                    0x5a,
                ]);
            }
            0x05 => {
                keys.insert(
                    (request[1], request[2], request[3]),
                    [request[4], request[5]],
                );
            }
            0x04 => {
                if let Some(code) = keys.get(&(request[1], request[2], request[3])) {
                    response[4..6].copy_from_slice(code);
                }
            }
            _ => return None,
        }
        Some(Ok(response))
    });
    assert!(app.import_entlayout_from_path(&input).is_err());
    assert!(
        recorder.requests().iter().any(|r| r[0] == 0xe6),
        "ordinary import must reach read-only retry"
    );
    assert!(recorder.requests().iter().all(|r| r[0] == 0xe6));
    assert!(
        app.device_about_info
            .as_ref()
            .unwrap()
            .application_layout_probe_failed
    );
    assert!(app.application_layout_device_key().is_none());
    assert!(!storage.path().join("entropy/backups").exists());
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert_eq!(std::fs::read(app_settings_path()).unwrap(), saved);
    assert_eq!(std::fs::read(&input).unwrap(), original_input);
    recovered.store(true, std::sync::atomic::Ordering::SeqCst);
    let report = app.import_entlayout_from_path(&input).unwrap();
    assert!(report.contains("Layout import complete"));
    assert!(
        !app.device_about_info
            .as_ref()
            .unwrap()
            .application_layout_probe_failed
    );
    assert!(app.application_layout_device_key().is_some());
    assert_imported_profile_content_and_authorship(
        &app.application_layout_settings().unwrap().layouts,
        bundle.application_layouts.as_ref().unwrap(),
        &previous_profiles,
    );
    assert!(recorder.requests().iter().any(|r| r[0] == 0x05));
}

#[test]
fn macropad_ordinary_import_malformed_sources_never_probe_or_read_macro_capacity() {
    for (malformed, unconfirmed) in ["geometry", "profile", "resource", "keymap", "macro"]
        .into_iter()
        .flat_map(|malformed| [false, true].map(|unconfirmed| (malformed, unconfirmed)))
    {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, application) = fixture();
        app.keycode_picker.macro_count = 1;
        app.keycode_picker.macro_texts = vec!["x".into()];
        let mut bundle = app.entlayout_snapshot().unwrap();
        bundle.data.macros.bytecode_base64 = vec![BASE64_STANDARD.encode(b"x")];
        match malformed {
            "geometry" => bundle.data.source_layout.as_mut().unwrap().keys[0].w = 0.0,
            "profile" => {
                bundle
                    .application_layouts
                    .as_mut()
                    .unwrap()
                    .get_mut(&application)
                    .unwrap()
                    .layers
                    .pop();
            }
            "resource" => {
                bundle
                    .application_layouts
                    .as_mut()
                    .unwrap()
                    .get_mut(&application)
                    .unwrap()
                    .layers[0][0] = 0x77ff
            }
            "keymap" => {
                bundle.data.keymap[0].pop();
            }
            "macro" => bundle.data.macros.bytecode_base64 = vec!["invalid base64!".into()],
            _ => unreachable!(),
        }
        let input = storage.path().join("malformed.entlayout");
        write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
        let original = std::fs::read(&input).unwrap();
        let before = serde_json::to_value(&app.app_settings).unwrap();
        let info = app.device_about_info.as_mut().unwrap();
        info.supports_application_layouts = !unconfirmed;
        info.application_layout_probe_failed = unconfirmed;
        assert!(
            app.import_entlayout_from_path(&input).is_err(),
            "{malformed}"
        );
        assert!(
            recorder.requests().is_empty(),
            "{malformed}: {:?}",
            recorder.requests()
        );
        assert!(!storage.path().join("entropy/backups").exists());
        assert!(!app_settings_path().exists());
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert_eq!(std::fs::read(input).unwrap(), original);
    }
}

#[test]
fn macropad_ordinary_import_does_not_retry_explicit_unsupported_or_wrong_identity() {
    for mismatch in ["unsupported", "vendor", "product", "path", "non-macropad"] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        let bundle = app.entlayout_snapshot().unwrap();
        let input = storage.path().join("refused.entlayout");
        write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
        let info = app.device_about_info.as_mut().unwrap();
        info.supports_application_layouts = false;
        info.application_layout_probe_failed = mismatch != "unsupported";
        match mismatch {
            "vendor" => info.vendor_id ^= 1,
            "product" => info.product_id ^= 1,
            "path" => info.path.push_str("-other"),
            "non-macropad" => {
                let mut device = app.device_manager.devices()[0].clone();
                device.product_id = 0x0071;
                device.name = "K:04".into();
                app.device_manager.replace_devices(vec![device]);
            }
            _ => {}
        }
        assert!(app.import_entlayout_from_path(&input).is_err());
        assert!(recorder.requests().is_empty(), "{mismatch}");
        assert!(app.application_layout_device_key().is_none());
        assert!(!storage.path().join("entropy/backups").exists());
        assert!(!app_settings_path().exists());
    }
}

#[test]
fn macropad_ordinary_import_retry_rejection_never_grants_capability() {
    for version in [
        crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION,
        255,
    ] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        let bundle = app.entlayout_snapshot().unwrap();
        let input = storage.path().join("rejected-probe.entlayout");
        write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
        let before = serde_json::to_value(&app.app_settings).unwrap();
        let info = app.device_about_info.as_mut().unwrap();
        info.supports_application_layouts = false;
        info.application_layout_probe_failed = true;
        recorder.respond_as_legacy(move |request| {
            (request[0] == 0xe6).then(|| {
                let mut response = [0; 32];
                response[..3].copy_from_slice(&[
                    0xe6,
                    version,
                    if version == 255 { 0x5a } else { 0xa5 },
                ]);
                Ok(response)
            })
        });
        assert!(app.import_entlayout_from_path(&input).is_err());
        assert_eq!(recorder.requests().len(), 1);
        assert_eq!(recorder.requests()[0][0], 0xe6);
        assert!(
            !app.device_about_info
                .as_ref()
                .unwrap()
                .application_layout_probe_failed
        );
        assert!(app.application_layout_device_key().is_none());
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert!(!storage.path().join("entropy/backups").exists());
        assert!(!app_settings_path().exists());
        assert!(app.import_entlayout_from_path(&input).is_err());
        assert_eq!(
            recorder.requests().len(),
            1,
            "explicit unsupported must not retry"
        );
    }
}

#[test]
fn macropad_cold_import_discovers_pictograms_before_validation_and_backup() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let mut library = PictogramLibrary::blank();
    library.set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.pictograms = Some(vec![EntLayoutPictogram {
        tap_dance: false,
        slot: 0,
        bitmap: vec![0x55; PICTOGRAM_BYTES],
        color: library.color(PictogramKind::Macro, 0).unwrap(),
    }]);
    let path = storage.path().join("fresh.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.display_settings.pictograms.supported = None;
    let mut responses = crate::app::pictograms::test_pictogram_read_responses(&library);
    responses.extend(crate::app::pictograms::test_pictogram_read_responses(
        &library,
    ));
    recorder.respond_with(responses);
    let report = app.import_entlayout_from_path(&path).unwrap();
    assert!(report.contains("Layout import complete"));
    assert_eq!(app.display_settings.pictograms.supported, Some(true));
    assert_eq!(app.display_settings.pictograms.library, library);
    let backup = std::fs::read_dir(storage.path().join("entropy/backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(backup).unwrap()).unwrap();
    assert_eq!(
        value["pictograms"][0]["bitmap"],
        serde_json::json!(vec![0x55; PICTOGRAM_BYTES])
    );
}

#[test]
fn macropad_json_export_rejects_unportable_application_resources() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    app.display_settings.pictograms.supported = Some(false);
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .layers[15][14] = 0x77ff;
    assert!(
        app.entlayout_export_json().unwrap().is_err(),
        "headless serializer must enforce the same strict portability checks as the GUI writer"
    );
}

#[test]
fn macropad_cold_export_explicit_unsupported_is_not_a_transport_error() {
    for format_rejection in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        app.display_settings.pictograms.supported = None;
        recorder.respond_as_legacy(move |request| {
            (request[0] == 0xc0).then(|| {
                let mut response = [0; 32];
                if format_rejection {
                    response[0] = 0xc0;
                    response[2] = 255;
                }
                Ok(response)
            })
        });
        let path = storage.path().join("unsupported.entlayout");
        app.write_entlayout_export(&path);
        assert!(path.exists(), "{}", app.status_msg);
        assert_eq!(app.display_settings.pictograms.supported, Some(false));
        assert!(!app.display_settings.pictograms.loaded);
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(value.get("pictograms").is_none());
        assert_eq!(
            recorder
                .requests()
                .iter()
                .filter(|request| request[0] == 0xc0)
                .count(),
            1
        );
    }
}

#[test]
fn macropad_cold_query_and_read_errors_abort_export_and_import_without_publication() {
    for failure in [0xc0, 0xca, 0xcb] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        let mut library = PictogramLibrary::blank();
        library.set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
        let bundle = app.entlayout_snapshot().unwrap();
        let input = storage.path().join("input.entlayout");
        write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
        save_app_settings(&app.app_settings);
        let settings = std::fs::read(app_settings_path()).unwrap();
        let before = serde_json::to_value(&app.app_settings).unwrap();
        app.display_settings.pictograms.supported = None;
        let read_responses = crate::app::pictograms::test_pictogram_read_responses(&library);
        let mut responses = std::collections::VecDeque::from(read_responses.clone());
        recorder.respond_as_legacy(move |request| {
            if request[0] == failure {
                return Some(Err("injected pictogram failure".into()));
            }
            matches!(request[0], 0xc0 | 0xca | 0xcb).then(|| Ok(responses.pop_front().unwrap()))
        });
        let output = storage.path().join("existing.entlayout");
        std::fs::write(&output, b"existing backup").unwrap();
        app.write_entlayout_export(&output);
        assert_eq!(std::fs::read(&output).unwrap(), b"existing backup");
        assert!(app.status_msg.contains("failed") || app.status_msg.contains("incomplete"), "{}", app.status_msg);
        assert_eq!(app.display_settings.pictograms.supported, None);
        assert!(!app.display_settings.pictograms.loaded);
        // Reset the stateful read sequence for an independent normal import.
        let mut responses = std::collections::VecDeque::from(read_responses);
        recorder.respond_as_legacy(move |request| {
            if request[0] == failure {
                return Some(Err("injected pictogram failure".into()));
            }
            matches!(request[0], 0xc0 | 0xca | 0xcb).then(|| Ok(responses.pop_front().unwrap()))
        });
        assert!(app.import_entlayout_from_path(&input).is_err());
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert_eq!(std::fs::read(app_settings_path()).unwrap(), settings);
        assert!(!storage.path().join("entropy/backups").exists());
        assert!(
            recorder
                .requests()
                .iter()
                .all(|request| matches!(request[0], 0xc0 | 0xca | 0xcb))
        );
    }
}

#[test]
fn macropad_pictogram_busy_preparation_rejects_without_hid_or_export_write() {
    for saving in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        app.display_settings.pictograms.loading = !saving;
        app.display_settings.pictograms.saving = saving;
        let path = storage.path().join("busy.entlayout");
        app.write_entlayout_export(&path);
        assert!(!path.exists());
        assert!(recorder.requests().is_empty());
        assert!(app.entlayout_export_json().unwrap().is_err());
    }
}

#[test]
fn macropad_cold_export_without_prior_host_profiles_still_includes_device_pictograms() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.app_settings.application_layouts.clear();
    app.display_settings.pictograms.supported = None;
    let mut library = PictogramLibrary::blank();
    library.set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    recorder.respond_with(crate::app::pictograms::test_pictogram_read_responses(
        &library,
    ));
    let value: serde_json::Value =
        serde_json::from_str(&app.entlayout_export_json().unwrap().unwrap()).unwrap();
    assert_eq!(value["version"], 9);
    assert!(value["application_layouts"][DEFAULT_APPLICATION_LAYOUT_ID].is_object());
    assert_eq!(value["data"]["layer_names"][0], "Firmware 0");
    assert_eq!(
        value["application_layouts"][DEFAULT_APPLICATION_LAYOUT_ID]["layer_names"][0],
        "Firmware 0"
    );
    assert_eq!(
        value["pictograms"][0]["bitmap"],
        serde_json::json!(vec![0x55; PICTOGRAM_BYTES])
    );
    assert!(!app_settings_path().exists());
}

#[test]
fn legacy_layer_name_failure_remains_an_ordinary_firmware_issue() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.version = ENTLAYOUT_VERSION;
    bundle.application_layouts = None;
    bundle.pictograms = None;
    app.supported_qmk_settings = vec![200];
    recorder.respond_as_legacy(|request| {
        (request[0] == 0xfe && request[1] == 0x0a && request[2] == 200)
            .then(|| Err("injected name read failure".into()))
    });
    let path = storage.path().join("legacy.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    let report = app.import_entlayout_from_path(&path).unwrap();
    assert!(report.contains("Firmware issues:"));
    assert!(report.contains("layer names (layers 0)"));
}

#[test]
fn macropad_cold_query_status_error_retains_unknown_and_allows_read_retry() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.display_settings.pictograms.supported = None;
    recorder.respond_as_legacy(|request| {
        (request[0] == 0xc0).then(|| {
            let mut response = [0; 32];
            response[0] = 0xc0;
            response[1] = 1;
            Ok(response)
        })
    });
    assert!(app.entlayout_export_json().unwrap().is_err());
    assert_eq!(app.display_settings.pictograms.supported, None);
    assert!(!app.display_settings.pictograms.loaded);
    recorder.respond_as_legacy(|_| None);
    let library = PictogramLibrary::blank();
    recorder.respond_with(crate::app::pictograms::test_pictogram_read_responses(
        &library,
    ));
    assert!(app.entlayout_export_json().unwrap().is_ok());
    assert_eq!(app.display_settings.pictograms.supported, Some(true));
    assert!(app.display_settings.pictograms.loaded);
}

use super::*;
use crate::application_layouts::{
    DEFAULT_APPLICATION_LAYOUT_ID, DetectedApplication, DeviceApplicationLayouts,
};

#[test]
fn host_resource_combo_accepted_set_failed_get_refuses_stale_export() {
    exercise_failed_resource_export(0);
}
#[test]
fn host_resource_tap_dance_accepted_set_failed_get_refuses_stale_export() {
    exercise_failed_resource_export(1);
}
#[test]
fn host_resource_key_override_accepted_set_failed_get_refuses_stale_export() {
    exercise_failed_resource_export(2);
}
#[test]
fn host_resource_alt_repeat_accepted_set_failed_get_refuses_stale_export() {
    exercise_failed_resource_export(3);
}
fn exercise_failed_resource_export(kind: usize) {
    let (get,set)=match kind {0=>(3,4),1=>(1,2),2=>(5,6),_=>(7,8)};
    for sm62 in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture_for(sm62);
        app.combo_entries = vec![ComboEntry::default()];
        app.keycode_picker.tap_dance_entries = vec![Default::default()];
        app.key_override_entries = vec![Default::default()];
        app.alt_repeat_entries = vec![Default::default()];
        // The simulated dynamic-entry report below advertises Alt Repeat only for kind 3.
        app.keycode_picker.supports_alt_repeat_key = kind == 3;
        let section=match kind {0=>DeferredLoadSection::Combos,1=>DeferredLoadSection::TapDance,2=>DeferredLoadSection::KeyOverrides,_=>DeferredLoadSection::AltRepeat};
        let mut context=app.deferred_device_load.context.as_ref().map(|c|(**c).clone());
        if context.is_none() {
            context=Some(DeferredDeviceLoadContext { supports_universal_numero: false,
                json:std::sync::Arc::new(serde_json::json!({})),supported_qmk_settings:Default::default(),
                definition_fingerprint:42,layer_count:app.layer_count,rows:if sm62 {10}else{5},cols:if sm62 {7}else{3},
                encoder_count:if sm62 {0}else{1},macro_count:0,macro_memory_bytes:Some(16),
                combo_count:if kind==0 {1}else{0},tap_dance_count:if kind==1 {1}else{0},
                key_override_count:if kind==2 {1}else{0},alt_repeat_count:if kind==3 {1}else{0},
                modules_supported:false,touchpad_supported:false,bluetooth_supported:false,layer_leds_supported:false,rgb_supported:false,lighting_mode:None,
                supports_rmk_native_key_actions:false,supports_universal_symbols:false,supports_universal_russian_letters:false, supports_extended_russian_letters: false,
                supports_rmk_native_combo_output:false,supports_rmk_native_tap_dance_actions:false,supports_rmk_combo_layers:false,
            });
        }
        app.deferred_device_load=DeferredDeviceLoadState::staged(context.unwrap());
        for layer in 0..app.layer_count {app.deferred_device_load.set_layer_status(layer,DeferredLoadStatus::Loaded);}
        app.deferred_device_load.set_section_status(section,DeferredLoadStatus::Loaded);
        let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.data.keymap = app.layout.as_ref().unwrap().layers.iter()
            .map(|layer| layer.iter().map(|binding| binding.vial_keycode()).collect()).collect();
        bundle.data.encoder_keymap = app.layout.as_ref().unwrap().encoder_layers.clone();
        let original=bundle.clone();
        match kind {
            0 => {bundle.data.combos.entries[0].keys=[4,5,0,0];bundle.data.combos.entries[0].output=6;}
            1 => bundle.data.tap_dance.entries[0].on_tap=4,
            2 => {bundle.data.key_overrides.entries[0].trigger=4;bundle.data.key_overrides.entries[0].replacement=5;}
            _ => {bundle.data.alt_repeat.entries[0].keycode=4;bundle.data.alt_repeat.entries[0].alt_keycode=5;}
        }
        let physical = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let memory = physical.clone();
        let broken=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let failure=broken.clone();
        recorder.respond_as_legacy(move |r| {
            // Wire opcodes from hid_protocol.rs; production constants are private.
            if r[0] == 0xfe && r[1] == 0x0d {
                if r[2] == set {
                    *memory.lock().unwrap()=r[4..].to_vec();
                    return Some(Ok([0; 32]));
                }
                if r[2] == get {
                    if failure.load(std::sync::atomic::Ordering::SeqCst) {
                        return Some(Err("injected accepted SET then failed GET".into()));
                    }
                    let mut response=[0;32];response[1..29].copy_from_slice(&memory.lock().unwrap());
                    return Some(Ok(response));
                }
            }
            None
        });
        let before=serde_json::to_vec(&app.app_settings).unwrap();
        let input = storage.path().join("changed.entlayout");
        write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
        assert!(app.import_entlayout_from_path(&input).is_err());
        assert!(physical.lock().unwrap().iter().any(|byte|*byte!=0),"SET not exercised kind={kind}");
        assert_eq!(serde_json::to_vec(&app.app_settings).unwrap(),before);
        assert!(!matches!(app.entlayout_export_json(), Some(Ok(_))), "accepted resource SET left stale export confirmed; sm62={sm62} kind={kind}");
        let export=storage.path().join("recovered.entlayout");
        broken.store(false,std::sync::atomic::Ordering::SeqCst);
        crate::app::file_dialog::set_test_dialog_result(Some(export.clone()));
        app.request_entlayout_export_after_full_load();
        let ctx=egui::Context::default();
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
        while !export.exists() && std::time::Instant::now()<deadline {
            app.tick_layout_import_lifecycle_for_test(&ctx,1.0);app.poll_file_dialog(&ctx);std::thread::yield_now();
        }
        assert!(export.exists(),"recovery stalled kind={kind}: {}",app.status_msg);
        let recovered:EntLayoutFile=serde_json::from_slice(&std::fs::read(&export).unwrap()).unwrap();
        match kind {
            0=>assert_eq!(serde_json::to_value(&recovered.data.combos.entries).unwrap(),serde_json::to_value(&bundle.data.combos.entries).unwrap()),
            1=>assert_eq!(serde_json::to_value(&recovered.data.tap_dance.entries).unwrap(),serde_json::to_value(&bundle.data.tap_dance.entries).unwrap()),
            2=>assert_eq!(serde_json::to_value(&recovered.data.key_overrides.entries).unwrap(),serde_json::to_value(&bundle.data.key_overrides.entries).unwrap()),
            _=>assert_eq!(serde_json::to_value(&recovered.data.alt_repeat.entries).unwrap(),serde_json::to_value(&bundle.data.alt_repeat.entries).unwrap()),
        }
        let writes=recorder.requests().iter().filter(|r|r[..3]==[0xfe,0x0d,set]).count();
        write_entlayout_file(&input,&original,app.app_settings.language).unwrap();
        app.import_entlayout_from_path(&input).unwrap();
        assert!(recorder.requests().iter().filter(|r|r[..3]==[0xfe,0x0d,set]).count()>writes,"stale equality suppressed correction kind={kind}");
        assert!(physical.lock().unwrap().iter().all(|byte|*byte==0));
    }
}

#[test]
fn import_lifecycle_ticks_keep_fixture_discovery_inputs() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _recorder, _) = fixture();
    let ctx = egui::Context::default();
    let (scan_requests, scans) = std::sync::mpsc::channel();
    app.test_device_scan_requests = Some(scan_requests);
    let foreground = DetectedApplication {
        executable: "fixture-foreground".into(),
        display_name: "Fixture foreground".into(),
        ..Default::default()
    };
    let snapshot = crate::app_discovery::ApplicationDiscoverySnapshot {
        foreground: Some(foreground.clone()),
        ..Default::default()
    };
    // A worker borrowing the session must not make real discovery eligible.
    let session = app.hid_device.take();
    crate::app_discovery::with_test_application_discovery(snapshot, || {
        for now in [1.0, 60.0] {
            app.tick_layout_import_lifecycle_for_test(&ctx, now);
            assert_eq!(
                app.application_discovery.foreground.as_ref(),
                Some(&foreground)
            );
            assert!(
                scans.try_recv().is_err(),
                "synthetic import tick started device discovery"
            );
        }
    });
    app.tick_layout_import_lifecycle_for_test(&ctx, 61.0);
    assert!(app.application_discovery.foreground.is_none());
    app.hid_device = session;
}

pub(super) fn fixture() -> (EntropyApp, crate::hid::TestHidRecorder, String) {
    fixture_for(false)
}

fn fixture_for(sm62: bool) -> (EntropyApp, crate::hid::TestHidRecorder, String) {
    let mut app = EntropyApp::new_inert_for_test();
    // Most cases model firmware with explicitly unsupported custom icon storage.
    // Cold-connection regressions override this to None and script production reads.
    app.display_settings.pictograms.supported = Some(false);
    let device = Device {
        name: if sm62 { "SM62" } else { "M4CR0Pad v3" }.into(),
        vendor_id: 0xE126,
        product_id: if sm62 { 0x00b2 } else { 0x0042 },
        manufacturer: "Ergohaven".into(),
        serial_number: "layout-test".into(),
        bus_type: "Usb".into(),
        path: "inert-entlayout-macropad".into(),
        instance_token: "layout-test".into(),
        firmware: FirmwareProtocol::Vial,
    };
    app.device_about_info = Some(DeviceAboutInfo {
        supports_application_layouts: true,
        vendor_id: device.vendor_id,
        product_id: device.product_id,
        path: device.path.clone(),
        ..Default::default()
    });
    app.device_manager.replace_devices(vec![device]);
    app.selected_device = Some(0);
    app.current_keyboard_id = Some(42);
    let mut layout = KeyboardLayout::from_vial_json(&serde_json::json!({
        "name": "M4CR0Pad v3", "matrix": {"rows": 5, "cols": 3},
        "layouts": {"keymap": [["1,0", "1,1", "0,2", "0,0\n\n\n\n\n\n\n\n\ne"]]}
    }))
    .unwrap();
    let mut other_direction = layout.encoders[0].clone();
    other_direction.direction = 1 - other_direction.direction;
    other_direction.x += 1.0;
    layout.encoders.push(other_direction);
    if sm62 {
        let keys: Vec<String> = crate::application_layouts::SM62_APPLICATION_POSITIONS.iter()
            .map(|(r,c)| format!("{r},{c}")).collect();
        layout = KeyboardLayout::from_vial_json(&serde_json::json!({
            "name":"SM62", "matrix":{"rows":10,"cols":7}, "layouts":{"keymap":[keys]}
        })).unwrap();
    }
    let layers = if sm62 {16} else {8};
    layout.layers = vec![vec![4.into(); layout.keys.len()]; layers];
    layout.encoder_layers = vec![vec![5; layout.encoders.len()]; layers];
    // This manually connected fixture declares a confirmed legacy QMK schema.
    layout.live_features.qmk_settings_confirmed = true;
    app.layout = Some(layout);
    app.layer_count = layers;
    app.layer_names = (0..layers).map(|i| format!("Firmware {i}")).collect();
    app.keycode_picker.macro_texts.clear();
    app.vial_unlocked = Some(true);
    app.default_layout_device_reconciled = true;
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    // Synthetic firmware memory, not a bypass of production writeback validation.
    let mut keys = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| match request[0] {
        0x05 => {
            keys.insert(
                (request[1], request[2], request[3]),
                [request[4], request[5]],
            );
            Some(Ok([0; 32]))
        }
        0x04 => {
            let mut response = [0; 32];
            if let Some(code) = keys.get(&(request[1], request[2], request[3])) {
                response[4..6].copy_from_slice(code);
            }
            Some(Ok(response))
        }
        _ => None,
    });
    app.shared_hid_output = hid.shared_output();
    app.hid_device = Some(hid.into());
    let key = app.application_layout_device_key().unwrap();
    let mut settings = DeviceApplicationLayouts::default();
    if sm62 { settings.layouts.get_mut(DEFAULT_APPLICATION_LAYOUT_ID).unwrap().layers = vec![vec![4;62];16]; }
    let application = settings.create_for_application(&DetectedApplication {
        executable: "entropy".into(),
        display_name: "Entropy".into(),
        ..Default::default()
    });
    settings
        .layouts
        .get_mut(&application)
        .unwrap()
        .set_keycode(0, 0, 7);
    settings
        .layouts
        .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
        .unwrap()
        .set_keycode(0, 0, 6);
    settings
        .layouts
        .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
        .unwrap()
        .layer_names[0] = "My Default".into();
    app.app_settings.application_layouts.insert(key, settings);
    for id in [DEFAULT_APPLICATION_LAYOUT_ID, application.as_str()] {
        if sm62 { continue; }
        app.application_layout_settings_mut()
            .unwrap()
            .layouts
            .get_mut(id)
            .unwrap()
            .set_encoder_stack(
                0,
                vec![
                    crate::application_layouts::EncoderStackAction {
                        name: "Volume".into(),
                        counter_clockwise: 0x0104,
                        clockwise: 0x0105,
                    },
                    crate::application_layouts::EncoderStackAction {
                        name: "Scroll".into(),
                        counter_clockwise: 0x0204,
                        clockwise: 0x0205,
                    },
                ],
            );
    }
    (app, recorder, application)
}

fn display_backup_fixture() -> (EntropyApp, crate::hid::TestHidRecorder) {
    let (mut app, recorder, _) = fixture();
    // Match the Default profile so the display-only HID fixture needs no key writes.
    app.layout.as_mut().unwrap().layers[0][0] = 6.into();
    (app, recorder)
}

#[test]
fn macropad_import_keeps_host_traffic_off_hid_after_unlock() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder) = display_backup_fixture();
    let clock_blue = CLOCK_TEXT_COLOR_QSIDS[2];
    app.supported_qmk_settings = vec![clock_blue];
    app.display_settings.supported = true;
    app.display_settings.clock_settings_supported = true;
    app.display_settings.confirmed_clock_text_color[2] = 70;
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("restore.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.display_settings.confirmed_clock_text_color[2] = 0;

    let host = app.shared_hid_output.as_ref().unwrap().for_host_bridge(
        crate::qmk_hid_host::HostDataMode {
            layout: true,
            ..Default::default()
        },
        true,
    );
    let host = std::sync::Arc::new(host);
    let host_probe = std::sync::Arc::downgrade(&host);
    let event_state = [0xe8, 7, 0, 0, 0, 0, 0, 0, 0];
    let mut clock_value = 0;
    recorder.respond_as_legacy(move |packet| {
        let [lo, hi] = clock_blue.to_le_bytes();
        let mut response = [0; 32];
        match packet[..4] {
            [0xfe, op @ (0x0a | 0x0b), a, b] if (a, b) == (lo, hi) => {
                // A host report entering the transport during SET or readback
                // could fill the same helper queue and fail the request.
                if host_probe
                    .upgrade()
                    .unwrap()
                    .write_application_layout_event_state(&event_state)
                    .unwrap()
                {
                    return Some(Err("simulated full HID helper queue".into()));
                }
                if op == 0x0b {
                    clock_value = packet[4];
                } else {
                    response[1] = clock_value;
                }
            }
            _ => return None,
        }
        Some(Ok(response))
    });

    app.vial_unlocked = Some(false);
    app.finish_vial_unlock_start(false, vec![(0, 0)]);
    app.finish_vial_unlock_poll(true, false, 0);
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(app.display_settings.confirmed_clock_text_color[2], 70);
    assert!(!recorder.requests().iter().any(|p| p[..9] == event_state));
    assert!(host.write_application_layout_event_state(&event_state).unwrap());
}

#[test]
fn macropad_import_resends_unchanged_host_profile_when_output_resumes() {
    assert_macropad_import_resends_host_profile(false);
}

#[test]
fn macropad_failed_import_resends_unchanged_host_profile_when_output_resumes() {
    assert_macropad_import_resends_host_profile(true);
}

fn assert_macropad_import_resends_host_profile(fail_write: bool) {
    use crate::qmk_hid_host::{HostProtocol, test_start_bridge};
    use std::time::{Duration, Instant};

    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("restore.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    if fail_write {
        recorder.respond_as_legacy(|packet| {
            (packet[0] == 0x05).then(|| Err("injected keymap SET failure".into()))
        });
    }

    let mut target = app.device_manager.devices()[0].clone();
    // The Linux bridge also checks that its synthetic HID path still exists.
    target.path = path.to_string_lossy().into_owned();
    app.device_about_info.as_mut().unwrap().path = target.path.clone();
    app.device_manager.replace_devices(vec![target.clone()]);
    let mut bridge = test_start_bridge(
        target.clone(),
        Default::default(),
        app.shared_hid_output.clone(),
        None,
        HostProtocol::Selected(true),
        || None,
    );
    bridge.set_selected_application_layout_support(true);
    bridge.bind_selected_application_layout_device(app.application_layout_device_key().unwrap());
    let settings = app.application_layout_settings().unwrap();
    let snapshot = settings.snapshot_for_layout(&settings.layouts[&application]);
    assert!(snapshot.active);
    bridge.set_application_layout_snapshot(snapshot);
    app.qmk_hid_hosts.insert(target.path, bridge);

    let wait_for_commit = |after: usize| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !recorder.requests()[after..]
            .iter()
            .any(|p| p[..3] == [0xe3, 7, 1])
        {
            assert!(
                Instant::now() < deadline,
                "no active profile COMMIT after packet {after}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_for_commit(0);
    let before = recorder.requests().len();
    let result = app.import_entlayout_from_path(&path);
    if fail_write {
        let error = result.unwrap_err().to_string();
        assert!(error.contains("failed to set keycode"), "{error}");
    } else {
        result.unwrap();
    }
    // Firmware may have dropped the active overlay during the pause. A
    // keepalive alone cannot reactivate it even when the profile is unchanged.
    wait_for_commit(before);
}

#[test]
fn sm62_pending_import_excludes_host_traffic_during_backup_preparation() {
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture_for(true);
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.macro_texts = vec![Vec::new()];
    app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
    let bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
    let path = storage.path().join("restore.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();

    let host = Arc::new(app.shared_hid_output.as_ref().unwrap().for_host_bridge_with_sm62(
        crate::qmk_hid_host::HostDataMode::default(), true, true,
    ));
    let host_probe = Arc::downgrade(&host);
    let event = [0xe8, 8, 0, 0, 0, 0, 0, 0, 0];
    let heartbeat = [0xb6, 1];
    let (read_tx, read_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mut first_query = true;
    recorder.respond_as_legacy(move |packet| match packet[0] {
        0x0d => {
            // Both the preflight and final validation read macro capacity.
            host_probe.upgrade().unwrap().write_application_layout_event_state(&event).unwrap();
            let mut response = [0; 32];
            response[2] = 8;
            Some(Ok(response))
        }
        0xeb if first_query => {
            first_query = false;
            read_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Some(Ok(*packet)) // Explicit rejection of the first resident schema.
        }
        _ => None,
    });
    let (output_tx, output_rx) = mpsc::channel();
    recorder.on_output(move |packet| {
        if packet == heartbeat {
            output_tx.send(()).unwrap();
        }
    });

    let ctx = egui::Context::default();
    app.deferred_device_load
        .mark_import_section_unconfirmed(DeferredLoadSection::Macros);
    assert!(!app.prepare_pending_entlayout_import_backup(&ctx, &path).unwrap());
    read_rx.recv_timeout(Duration::from_secs(2))
        .unwrap_or_else(|error| panic!("backup did not start: {error}; {}", app.import_report_body));

    // The worker already suppresses event requests, so try a normal host report.
    let (attempt_tx, attempt_rx) = mpsc::channel();
    let writer_host = Arc::clone(&host);
    let writer = std::thread::spawn(move || {
        attempt_tx.send(()).unwrap();
        writer_host.write_output_report(&heartbeat).unwrap();
    });
    attempt_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let output_interleaved = output_rx.recv_timeout(Duration::from_millis(100)).is_ok();
    release_tx.send(()).unwrap();
    writer.join().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.vial_hid_task_active() {
        assert!(Instant::now() < deadline, "import backup worker stalled");
        app.poll_vial_hid_task(&ctx);
        std::thread::yield_now();
    }
    assert!(app.gui_entlayout_preparation.as_ref().unwrap().document.is_some());
    let requests = recorder.requests();
    assert_eq!(requests.iter().filter(|p| p[0] == 0x0d).count(), 2);
    assert!(requests.iter().any(|p| p[..2] == heartbeat));
    let event_interleaved = requests.iter().any(|p| p[..9] == event);
    assert_eq!((event_interleaved, output_interleaved), (false, false), "host traffic reached backup preparation (macro reads, resident worker)");
}

#[test]
fn macropad_display_settings_round_trip_through_entlayout() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder) = display_backup_fixture();
    app.supported_qmk_settings = [DISPLAY_BRIGHTNESS_QSID, CLOCK_STYLE_QSID]
        .into_iter()
        .chain(DISPLAY_COLOR_QSIDS)
        .collect();
    app.display_settings.supported = true;
    app.display_settings.brightness_supported = true;
    app.display_settings.clock_settings_supported = true;
    app.display_settings.confirmed_brightness = 46;
    app.display_settings.brightness = 59; // A draft is not device state.
    app.display_settings.confirmed_clock_style = 5;
    app.display_settings.confirmed_color = [11, 22, 33];

    let bundle = app.entlayout_snapshot().unwrap();
    let archived: EntLayoutFile =
        serde_json::from_slice(&serde_json::to_vec(&bundle).unwrap()).unwrap();
    let saved: Vec<_> = archived
        .data
        .portable_settings
        .iter()
        .map(|setting| (setting.qsid, setting.value))
        .collect();
    assert_eq!(
        saved,
        vec![(318, 46), (320, 11), (321, 22), (322, 33), (339, 5)]
    );

    app.display_settings.confirmed_brightness = 100;
    app.display_settings.confirmed_clock_style = 0;
    app.display_settings.confirmed_color = [0; 3];
    let mut firmware = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |packet| {
        let qsid = u16::from_le_bytes([packet[2], packet[3]]);
        let mut response = [0; 32];
        match packet[..2] {
            [0xfe, 0x0b] => {
                firmware.insert(qsid, packet[4]);
            }
            [0xfe, 0x0a] => {
                response[1] = firmware.get(&qsid).copied().unwrap_or_default();
            }
            _ => return None,
        }
        Some(Ok(response))
    });

    let mapping = app.entlayout_import_mapping(&archived).unwrap();
    let (failures, report) = app
        .apply_entlayout_firmware_state(&archived, &mapping)
        .unwrap();
    assert!(failures.is_empty(), "{:?}", failures.lines);
    assert_eq!(report.imported, 5);
    assert_eq!(app.display_settings.confirmed_brightness, 46);
    assert_eq!(app.display_settings.brightness, 46);
    assert_eq!(app.display_settings.confirmed_clock_style, 5);
    assert_eq!(app.display_settings.confirmed_color, [11, 22, 33]);
    let requests = recorder.requests();
    for (qsid, value) in saved {
        let [lo, hi] = qsid.to_le_bytes();
        assert!(requests
            .iter()
            .any(|request| request[..5] == [0xfe, 0x0b, lo, hi, value as u8]));
        assert!(requests
            .iter()
            .any(|request| request[..4] == [0xfe, 0x0a, lo, hi]));
    }
}

#[test]
fn macropad_display_import_restores_clock_color_after_accent_side_effect() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder) = display_backup_fixture();
    let accent = DISPLAY_COLOR_QSIDS[0];
    let clock = CLOCK_TEXT_COLOR_QSIDS[0];
    app.supported_qmk_settings = vec![accent, clock];
    app.display_settings.supported = true;
    app.display_settings.clock_settings_supported = true;
    app.display_settings.confirmed_color[0] = 50;
    app.display_settings.confirmed_clock_text_color[0] = 20;
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.portable_settings.reverse();
    app.display_settings.confirmed_color[0] = 20;

    let mut accent_value = 20;
    let mut clock_value = 20;
    recorder.respond_as_legacy(move |packet| {
        let qsid = u16::from_le_bytes([packet[2], packet[3]]);
        let mut response = [0; 32];
        match (packet[0], packet[1], qsid) {
            (0xfe, 0x0b, qsid) if qsid == accent => {
                accent_value = packet[4];
                clock_value = accent_value;
            }
            (0xfe, 0x0b, qsid) if qsid == clock => clock_value = packet[4],
            (0xfe, 0x0a, qsid) if qsid == accent => response[1] = accent_value,
            (0xfe, 0x0a, qsid) if qsid == clock => response[1] = clock_value,
            _ => return None,
        }
        Some(Ok(response))
    });

    let mapping = app.entlayout_import_mapping(&bundle).unwrap();
    let (failures, report) = app
        .apply_entlayout_firmware_state(&bundle, &mapping)
        .unwrap();
    assert!(failures.is_empty(), "{:?}", failures.lines);
    assert_eq!(report.imported, 2);
    let saved = app.entlayout_snapshot().unwrap().data.portable_settings;
    assert_eq!(
        saved
            .iter()
            .map(|setting| setting.value)
            .collect::<Vec<_>>(),
        [50, 20]
    );
    let writes: Vec<_> = recorder
        .requests()
        .iter()
        .filter(|packet| packet[..2] == [0xfe, 0x0b])
        .map(|packet| (u16::from_le_bytes([packet[2], packet[3]]), packet[4]))
        .collect();
    assert_eq!(writes, [(accent, 50), (clock, 20)]);
}

#[test]
fn macropad_display_failed_readback_requires_refresh_before_backup() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder) = display_backup_fixture();
    let qsid = DISPLAY_BRIGHTNESS_QSID;
    let [lo, hi] = qsid.to_le_bytes();
    app.supported_qmk_settings = vec![qsid];
    app.display_settings.supported = true;
    app.display_settings.brightness_supported = true;
    app.display_settings.confirmed_brightness = 42;
    let bundle = app.entlayout_snapshot().unwrap();
    app.display_settings.confirmed_brightness = 70;
    recorder.respond_as_legacy(move |packet| match packet[..4] {
        [0xfe, 0x0b, l, h] if (l, h) == (lo, hi) => Some(Ok([0; 32])),
        [0xfe, 0x0a, l, h] if (l, h) == (lo, hi) => Some(Ok([1; 32])),
        _ => None,
    });

    let mapping = app.entlayout_import_mapping(&bundle).unwrap();
    let (failures, report) = app
        .apply_entlayout_firmware_state(&bundle, &mapping)
        .unwrap();
    assert!(!failures.is_empty());
    assert_eq!(report.failed, 1);
    assert_eq!(app.display_settings.confirmed_brightness, 70);
    assert!(app.entlayout_snapshot().is_none());

    recorder.respond_as_legacy(move |packet| {
        let mut response = [0; 32];
        response[1] = 42;
        (packet[..4] == [0xfe, 0x0a, lo, hi]).then_some(Ok(response))
    });
    app.confirm_entlayout_macropad_display().unwrap();
    assert_eq!(
        app.entlayout_snapshot().unwrap().data.portable_settings[0].value,
        42
    );
}

#[test]
fn macropad_display_reconnect_refuses_cached_backup() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _) = display_backup_fixture();
    let mut device = app.device_manager.devices()[0].clone();
    device.bus_type = "Bluetooth".into();
    app.device_manager.replace_devices(vec![device]);
    app.supported_qmk_settings = vec![DISPLAY_BRIGHTNESS_QSID];
    app.display_settings.supported = true;
    app.display_settings.brightness_supported = true;
    app.display_settings.confirmed_brightness = 42;
    assert_eq!(
        app.entlayout_snapshot().unwrap().data.portable_settings[0].value,
        42
    );

    assert!(app.begin_bluetooth_reconnect("test disconnect"));
    assert!(app.layout.is_some());
    assert!(app.entlayout_snapshot().is_none());
    assert!(app.prepared_entlayout_snapshot().is_err());
}

#[test]
fn macropad_display_import_skips_unsupported_and_invalid_settings() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.supported_qmk_settings = vec![DISPLAY_BRIGHTNESS_QSID, CLOCK_STYLE_QSID];
    app.display_settings.supported = true;
    app.display_settings.brightness_supported = true;
    app.display_settings.clock_settings_supported = true;
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.portable_settings[0].value = 101;
    app.supported_qmk_settings = vec![DISPLAY_BRIGHTNESS_QSID];
    let plan = plan_entlayout_portable_settings_import(
        &bundle.data.portable_settings,
        &app.entlayout_portable_settings_snapshot(),
        &[],
    );
    assert!(plan.compatible.is_empty());
    assert_eq!(plan.report.incompatible, 1);
    assert_eq!(plan.report.unsupported, 1);

    let (mut sm62, _, _) = fixture_for(true);
    sm62.supported_qmk_settings = vec![DISPLAY_TIMEOUT_QSID];
    sm62.display_settings.supported = true;
    sm62.display_settings.display_timeout_supported = true;
    assert!(sm62.entlayout_portable_settings_snapshot().is_empty());
}

#[test]
fn sm62_complete_import_rejects_encoder_stacks_before_writes() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,recorder,application)=fixture_for(true);
    let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
    bundle.application_layouts.as_mut().unwrap().get_mut(&application).unwrap().encoder_stacks[15]=vec![crate::application_layouts::EncoderStackAction {
        name:"Not a physical SM62 key".into(),counter_clockwise:4,clockwise:5
    };2];
    assert!(app.validate_entlayout_file(&bundle).is_err());
    assert!(recorder.requests().is_empty());
}

#[test]
fn sm62_complete_backup_preserves_empty_custom_groups_only_for_its_device() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture_for(true);
    let category = app.application_layout_settings_mut().unwrap().create_category("Пустая группа").unwrap();
    app.app_settings.application_layouts.insert("unrelated-device".into(), Default::default());
    app.app_settings.application_layouts.get_mut("unrelated-device").unwrap().create_category("Not bundled").unwrap();
    let json = app.entlayout_export_json().unwrap().unwrap();
    let bundle: EntLayoutFile = serde_json::from_str(&json).unwrap();
    assert_eq!(bundle.application_categories.iter().find(|(id,_)|id == &category).map(|(_,n)|n.as_str()),Some("Пустая группа"));
    assert!(!bundle.application_categories.iter().any(|(_,n)| n == "Not bundled"));
    assert_legacy_archive_negotiation(&recorder.requests());
}

#[test]
fn sm62_old_td0_rejects_legacy_raw_td_references_before_backup_or_hid() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    for place in 0..5 {
        let (mut app, recorder, _) = fixture_for(true);
        app.keycode_picker.tap_dance_entries.clear();
        let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.version = 7;
        bundle.application_layouts = None;
        bundle.application_categories.clear();
        match place {
            0 => bundle.data.keymap[15][61] = 0x5700,
            1 => bundle.data.combos.entries.push(EntComboEntry {keys:[4,5,0,0],output:0x5700,native_output:None,rynk_output:None,layer:None, ..Default::default()}),
            2 => bundle.data.key_overrides.entries.push(EntKeyOverrideEntry {trigger:4,replacement:0x5700,layers:0xffff,trigger_mods:0,negative_mod_mask:0,suppressed_mods:0,options:0, ..Default::default() }),
            3 => bundle.data.alt_repeat.entries.push(EntAltRepeatEntry {keycode:4,alt_keycode:0x5700,allowed_mods:0,options:0}),
            4 => bundle.data.combos.entries.push(EntComboEntry {keys:[0x5700,5,0,0],output:4,native_output:None,rynk_output:None,layer:None, ..Default::default()}),
            _ => unreachable!(),
        }
        let path=storage.path().join(format!("td-{place}.entlayout"));
        write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
        let before=serde_json::to_value(&app.app_settings).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err(),"TD0 accepted legacy reference at {place}");
        assert!(recorder.requests().is_empty(),"validation must precede backup/HID");
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn sm62_complete_import_refuses_unrepresentable_portable_settings_before_any_write() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,recorder,_)=fixture_for(true);
    let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
    bundle.data.portable_settings.push(EntPortableSetting {
        id:"touchpad_flags".into(),qsid:124,width:EntPortableSettingWidth::U8,
        value:3,variants:vec![],module:None,
    });
    let path=storage.path().join("unsupported.entlayout");
    write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
    let before=serde_json::to_value(&app.app_settings).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err(),"complete SM62 import must not report success with skipped settings");
    assert!(recorder.requests().is_empty());
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn sm62_full_macro_slots_capacity_and_changed_last_byte_verified_not_trimmed() {
    // Stateful OS-HID boundary model, not firmware interoperability evidence.
    // OLD has 6066 bytes; current has 5224. Never model current as 6066.
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    for (capacity,body_len,fits) in [(6066usize,5957usize,true),(5224,5957,false),(5224,5115,true)] {
        let (mut app,recorder,_)=fixture_for(true);
        app.keycode_picker.macro_count=109;
        app.keycode_picker.supports_macro = true;
        app.keycode_picker.macro_texts=vec![vec![];109];
        app.keycode_picker.macro_texts[108]=vec![b'a';body_len];
        app.keycode_picker.macro_names=vec![String::new();109];
        app.keycode_picker.macro_names[108]="Последний макрос".into();
        app.application_layout_settings_mut().unwrap().provision_builtin_presets(None);
        for profile in app.application_layout_settings_mut().unwrap().layouts.values_mut() { profile.set_keycode(15,61,0x776c); }
        let bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
        app.keycode_picker.macro_texts=vec![vec![];109];
        let memory=std::sync::Arc::new(std::sync::Mutex::new(vec![0xa5;capacity]));
        let shared=memory.clone();
        let mut keys=std::collections::BTreeMap::new();
        recorder.respond_as_legacy(move |request| match request[0] {
            0x0d => {let mut r=[0;32];r[1..3].copy_from_slice(&(capacity as u16).to_be_bytes());Some(Ok(r))},
            0x0e|0x0f => {
                let offset=u16::from_be_bytes([request[1],request[2]]) as usize;
                let len=request[3] as usize;
                assert!(offset+len<=capacity);
                let mut memory=shared.lock().unwrap(); let mut r=[0;32];
                if request[0]==0x0f {memory[offset..offset+len].copy_from_slice(&request[4..4+len]);}
                else {r[4..4+len].copy_from_slice(&memory[offset..offset+len]);}
                Some(Ok(r))
            },
            0x05 => {keys.insert((request[1],request[2],request[3]),[request[4],request[5]]);Some(Ok([0;32]))},
            0x04 => {let mut r=[0;32];if let Some(v)=keys.get(&(request[1],request[2],request[3])) {r[4..6].copy_from_slice(v);}Some(Ok(r))},
            _ => None,
        });
        let path=storage.path().join(format!("macros-{capacity}.entlayout"));
        write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
        let before=serde_json::to_value(&app.app_settings).unwrap();
        let result=app.import_entlayout_from_path(&path);
        if fits {
            result.unwrap();
            assert_eq!(app.keycode_picker.macro_texts[108],vec![b'a';body_len]);
            let bytes=memory.lock().unwrap();
            assert_eq!(bytes[capacity-1],0,"last physical byte is uploaded separator, not stale 0xa5");
            assert_eq!(bytes[capacity-2],b'a');
            assert!(recorder.requests().iter().any(|r|r[0]==0x0f && u16::from_be_bytes([r[1],r[2]]) as usize +r[3] as usize == capacity));
            assert!(recorder.requests().iter().any(|r|r[0]==0x0e && u16::from_be_bytes([r[1],r[2]]) as usize +r[3] as usize == capacity));
            let key=app.application_layout_device_key().unwrap();
            assert!(load_app_settings().application_layouts[&key].layouts.values().all(|p|p.layers[15][61]==0x776c));
        } else {
            assert!(result.unwrap_err().to_string().contains("capacity"));
            assert!(recorder.requests().iter().all(|r|r[0]==0x0d),"capacity refusal precedes any write or backup");
            assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
            assert!(memory.lock().unwrap().iter().all(|v|*v==0xa5));
        }
    }
}

#[test]
fn sm62_old_td0_rejects_current_td32_and_every_profile_last_key_without_publication() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut source,_,_)=fixture_for(true);
    source.application_layout_settings_mut().unwrap().provision_builtin_presets(None);
    source.keycode_picker.tap_dance_entries=vec![Default::default();32];
    let with_resources=source.entlayout_snapshot_with_profiles(None).unwrap();
    let (mut target,recorder,_)=fixture_for(true);
    target.keycode_picker.tap_dance_entries.clear();
    let mut cases=vec![with_resources.clone()];
    for id in with_resources.application_layouts.as_ref().unwrap().keys() {
        let mut bundle=with_resources.clone();
        bundle.data.tap_dance.entries.clear();
        bundle.application_layouts.as_mut().unwrap().get_mut(id).unwrap().layers[15][61]=0x571f;
        cases.push(bundle);
    }
    let before=serde_json::to_value(&target.app_settings).unwrap();
    for (index,bundle) in cases.iter().enumerate() {
        let path=storage.path().join(format!("unsupported-td-{index}.entlayout"));
        write_entlayout_file(&path,bundle,target.app_settings.language).unwrap();
        assert!(target.import_entlayout_from_path(&path).is_err(),"case {index}");
        assert_eq!(serde_json::to_value(&target.app_settings).unwrap(),before);
        assert!(recorder.requests().is_empty());
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn sm62_legacy_import_rejects_all_slot_overflows_before_mutation() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    for kind in 0..4 {
        let (mut app,recorder,_)=fixture_for(true);
        app.keycode_picker.macro_count=1;
        app.combo_entries=vec![Default::default()];
        app.key_override_entries=vec![Default::default()];
        app.alt_repeat_entries=vec![Default::default()];
        let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.version=7;bundle.application_layouts=None;bundle.application_categories.clear();
        bundle.data.keymap[0][0]=44;
        match kind {
            0=>bundle.data.macros.bytecode_base64=vec![BASE64_STANDARD.encode(b"a");2],
            1=>bundle.data.combos.entries=vec![EntComboEntry{keys:[4,5,0,0],output:6,native_output:None,rynk_output:None,layer:None, ..Default::default()};2],
            2=>bundle.data.key_overrides.entries=vec![EntKeyOverrideEntry{trigger:4,replacement:5,layers:65535,trigger_mods:0,negative_mod_mask:0,suppressed_mods:0,options:0, ..Default::default() };2],
            3=>bundle.data.alt_repeat.entries=vec![EntAltRepeatEntry{keycode:4,alt_keycode:5,allowed_mods:0,options:0};2],
            _=>unreachable!(),
        }
        let path=storage.path().join(format!("overflow-{kind}.entlayout"));
        write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
        let before=serde_json::to_value(&app.app_settings).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err(),"slot overflow kind {kind} was trimmed");
        assert!(recorder.requests().is_empty(),"pure slot validation must precede any HID");
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn sm62_legacy_macro_capacity_overflow_precedes_keymap_write_and_backup() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,recorder,_)=fixture_for(true);
    app.keycode_picker.macro_count=109;
    let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
    bundle.version=7;bundle.application_layouts=None;bundle.application_categories.clear();
    bundle.data.keymap[0][0]=44;
    bundle.data.macros.bytecode_base64=vec![BASE64_STANDARD.encode(vec![b'a';5957])];
    recorder.respond_as_legacy(|q|if q[0]==0x0d {let mut r=[0;32];r[1..3].copy_from_slice(&5224u16.to_be_bytes());Some(Ok(r))}else{None});
    let path=storage.path().join("legacy6066.entlayout");
    write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
    let before=serde_json::to_value(&app.app_settings).unwrap();
    let error=app.import_entlayout_from_path(&path).expect_err("legacy OLD bytes must not partially reach current");
    assert!(error.to_string().contains("capacity"),"{error:#}");
    assert!(recorder.requests().iter().any(|r|r[0]==0x0d),"target capacity must actually be queried");
    assert!(recorder.requests().iter().all(|r|r[0]==0x0d));
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn sm62_legacy_layout_preserves_global_text_expander() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,_,_)=fixture_for(true);
    app.app_settings.text_expander_enabled=true;
    app.app_settings.text_expander_app_blacklist="Global protected application".into();
    app.app_settings.text_expansion_rules=vec![crate::text_expander::TextExpansionRule{enabled:true,trigger:";protected".into(),replacement:"Existing global rule".into()}];
    app.app_settings.text_expander_rule_files=normalize_text_expander_rule_files(&["protected.json".into()]);
    save_text_expansion_rules(&app.app_settings.text_expansion_rules);
    let primary=std::fs::read(text_expander_rules_path()).unwrap();
    let extra_path=text_expander_extra_rules_path("protected.json");
    std::fs::create_dir_all(extra_path.parent().unwrap()).unwrap();
    std::fs::write(&extra_path,b"[{\"enabled\":true,\"trigger\":\";existing\",\"replacement\":\"Protected extra file\"}]").unwrap();
    let extra=std::fs::read(&extra_path).unwrap();
    let before=serde_json::to_value(&app.app_settings).unwrap();
    let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
    bundle.version=7;bundle.application_layouts=None;bundle.application_categories.clear();
    bundle.data.text_expander=EntTextExpanderData::default();
    let path=storage.path().join("legacy-no-global.entlayout");
    write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
    let report=app.import_entlayout_from_path(&path).unwrap();
    assert!(!report.contains("Text Expander"),"SM62 report must not claim global settings were imported: {report}");
    let after=serde_json::to_value(load_app_settings()).unwrap();
    for (key,value) in before.as_object().unwrap() {
        if key.starts_with("text_expander") || key=="text_expansion_rules" { assert_eq!(&after[key],value,"global {key} changed"); }
    }
    assert_eq!(std::fs::read(text_expander_rules_path()).unwrap(),primary);
    assert_eq!(std::fs::read(extra_path).unwrap(),extra);
}

#[test]
fn sm62_layer_specific_combo_refusal_precedes_changed_keymap_write() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,recorder,_)=fixture_for(true);
    app.combo_entries=vec![ComboEntry{keys:[4,5,0,0].map(crate::keyboard::KeyBinding::Vial),output:6.into(),layer:Some(0), ..Default::default()}];
    app.layout.as_mut().unwrap().layers[0][0]=44.into();
    let bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
    app.layout.as_mut().unwrap().layers[0][0]=4.into();
    let path=storage.path().join("layer-combo.entlayout");
    write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty(),"unsupported layer-specific Combo discovered after keymap writes");
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn sm62_legacy_td32_checks_all_raw_and_native_action_dependencies_before_mutation() {
    let storage=crate::app::app_storage::ScopedTempConfig::new();
    for code in [0x77ff,0x7700,0x571f,0x521f] {
        for field in 0..4 {
            let (mut app,recorder,_)=fixture_for(true);
            app.keycode_picker.macro_count=109;
            app.keycode_picker.tap_dance_entries=vec![Default::default();32];
            let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
            bundle.version=7;bundle.application_layouts=None;bundle.application_categories.clear();
            bundle.data.keymap[0][0]=44;
            bundle.data.tap_dance.entries.truncate(1);
            let entry=&mut bundle.data.tap_dance.entries[0];
            match field {0=>entry.on_tap=code,1=>entry.on_hold=code,2=>entry.on_double_tap=code,3=>entry.on_tap_hold=code,_=>unreachable!()}
            let path=storage.path().join("legacy-td-dependency.entlayout");
            write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
            let error=app.import_entlayout_from_path(&path).expect_err("legacy TD action was silently skipped or bound to unrelated target data");
            assert!(error.to_string().contains("Tap Dance dependency"),"code={code:#x} field={field}: {error:#}");
            assert!(recorder.requests().is_empty());
            assert!(!storage.path().join("entropy/backups").exists());
        }
    }
    for field in 0..4 {
        let (mut app,recorder,_)=fixture_for(true);
        app.keycode_picker.tap_dance_entries=vec![Default::default();32];
        let mut bundle=app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.version=7;bundle.application_layouts=None;bundle.application_categories.clear();
        let encoded=encode_native_binding(crate::keyboard::KeyBinding::VialTapHold {
            tap:rmk_types::action::Action::TriggerMacro(255),
            hold:rmk_types::action::Action::TriggerMacro(255),
            profile:crate::keyboard::VialMorseProfile{raw:0,index:0},
        }).unwrap();
        let entry=&mut bundle.data.tap_dance.entries[0];
        match field {0=>entry.native_on_tap=Some(encoded),1=>entry.native_on_hold=Some(encoded),2=>entry.native_on_double_tap=Some(encoded),3=>entry.native_on_tap_hold=Some(encoded),_=>unreachable!()}
        let path=storage.path().join("legacy-native-td.entlayout");
        write_entlayout_file(&path,&bundle,app.app_settings.language).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err());
        assert!(recorder.requests().is_empty());
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn sm62_unified_export_discriminates_geometry_and_keeps_all_profiles() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture_for(true);
    app.application_layout_settings_mut().unwrap().layouts.get_mut(&application).unwrap().set_keycode(15,61,5);
    let json = app.entlayout_export_json().unwrap().unwrap();
    let bundle: EntLayoutFile = serde_json::from_str(&json).unwrap();
    assert_eq!(bundle.version,10, "SM62 must not masquerade as a v9 Macropad backup");
    assert_eq!(bundle.keyboard.keys,62);
    assert_eq!(bundle.application_layouts.as_ref().unwrap()[&application].layers[15][61],5);
    assert!(bundle.application_layouts.as_ref().unwrap().values().all(|p| p.layers.iter().all(|l| l.len()==62)));
    let (macropad, recorder, _) = fixture();
    assert!(macropad.validate_entlayout_file(&bundle).is_err());
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_unified_export_contains_every_profile_independent_of_selection() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let mut expected = app.application_layout_settings().unwrap().layouts.clone();
    // Local owner intent is deliberately excluded from portable documents.
    for profile in expected.values_mut() { profile.user_edit_revision = 0; }
    for selection in [DEFAULT_APPLICATION_LAYOUT_ID, application.as_str()] {
        app.application_layout_settings_mut()
            .unwrap()
            .editor_layout_id = selection.into();
        let value: serde_json::Value =
            serde_json::from_str(&app.entlayout_export_json().unwrap().unwrap()).unwrap();
        assert_eq!(value["version"], 9);
        assert_eq!(
            value["application_layouts"],
            serde_json::to_value(&expected).unwrap()
        );
    }
}

#[test]
fn macropad_unified_import_restores_profiles_matching_and_persisted_device_only() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let key = app.application_layout_device_key().unwrap();
    app.app_settings
        .application_layouts
        .insert("other-keyboard".into(), DeviceApplicationLayouts::default());
    let other_before = app.app_settings.application_layouts["other-keyboard"].clone();
    let source = app.application_layout_settings().unwrap().layouts.clone();
    let path = storage.path().join("all.entlayout");
    app.write_entlayout_export(&path);
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .remove(&application);
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
        .unwrap()
        .layers[15][14] = 42;
    let report = app.import_entlayout_from_path(&path).unwrap();
    assert!(report.contains("App profiles: 2"), "{report}");
    assert!(
        !report.contains("Text Expander"),
        "global text expansion settings were not imported"
    );
    let reloaded: AppSettings = load_app_settings();
    for (id, expected) in source {
        let actual = &reloaded.application_layouts[&key].layouts[&id];
        assert_eq!(actual.layers, expected.layers);
        assert_eq!(actual.layer_names, expected.layer_names);
        assert_eq!(actual.encoder_stacks, expected.encoder_stacks);
        assert_eq!(actual.executable, expected.executable);
        assert_eq!(
            actual.application_identities,
            expected.application_identities
        );
        assert_eq!(actual.name, expected.name);
    }
    assert_eq!(reloaded.application_layouts["other-keyboard"], other_before);
}

#[test]
fn macropad_unified_invalid_profile_rejected_before_backup_persistence_or_hid() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let path = storage.path().join("invalid.entlayout");
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle
        .application_layouts
        .as_mut()
        .unwrap()
        .get_mut(&application)
        .unwrap()
        .layers
        .pop();
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
    assert!(!app_settings_path().exists());
}

#[test]
fn macropad_unified_persistence_failure_keeps_memory_and_hid_untouched() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let path = storage.path().join("all.entlayout");
    app.write_entlayout_export(&path);
    let before = serde_json::to_value(&app.app_settings).unwrap();
    std::fs::create_dir_all(app_settings_path()).unwrap();
    let error = app.import_entlayout_from_path(&path).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Failed to save Macropad layouts")
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_unified_shared_macros_and_tap_dance_round_trip_every_profile() { shared_resources_round_trip_every_profile(false); }

#[test]
fn sm62_unified_shared_resources_and_categories_round_trip_every_control() { shared_resources_round_trip_every_profile(true); }
#[test]
fn host_managed_full_export_import_retains_sm62_raw_baselines_and_host_rules() { shared_resources_round_trip_every_profile(true); }

fn shared_resources_round_trip_every_profile(sm62: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture_for(sm62);
    let mut macro_memory = vec![0; 64];
    macro_memory[..11].copy_from_slice(b"macro body\0");
    let mut key_memory = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| {
        let mut response = [0; 32];
        match request[0] {
            0x05 => {
                key_memory.insert(
                    (request[1], request[2], request[3]),
                    [request[4], request[5]],
                );
                Some(Ok(response))
            }
            0x04 => {
                if let Some(code) = key_memory.get(&(request[1], request[2], request[3])) {
                    response[4..6].copy_from_slice(code);
                }
                Some(Ok(response))
            }
            0x0d => {
                response[2] = 64;
                Some(Ok(response))
            }
            0x0e | 0x0f => {
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                if request[0] == 0x0f {
                    macro_memory[offset..offset + len].copy_from_slice(&request[4..4 + len]);
                } else {
                    response[4..4 + len].copy_from_slice(&macro_memory[offset..offset + len]);
                }
                Some(Ok(response))
            }
            _ => None,
        }
    });
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.supports_macro = true;
    app.keycode_picker.macro_texts = vec![b"macro body".to_vec()];
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry::default()];
    app.keycode_picker.supports_tap_dance = true;
    for profile in app
        .application_layout_settings_mut()
        .unwrap()
        .layouts
        .values_mut()
    {
        for (layer, codes) in profile.layers.iter_mut().enumerate() {
            codes[0] = 0x7700;
            codes[if sm62 {61} else {14}] = 0x5700;
            profile.layer_names[layer] = format!("Resource {layer}");
        }
        if !sm62 {
            profile.encoder_stacks[0][0].clockwise = 0x7700;
            profile.encoder_stacks[0][1].counter_clockwise = 0x5700;
        }
    }
    let category=app.application_layout_settings_mut().unwrap().create_category("Keyboard projects").unwrap();
    app.application_layout_settings_mut().unwrap().set_layout_category_id(&application,&category);
    app.app_settings.application_layouts.insert("other-device".into(),Default::default());
    let unrelated=app.app_settings.application_layouts["other-device"].clone();
    let mut raw_baselines = std::collections::BTreeMap::new();
    if sm62 {
        let library = app.application_layout_settings().unwrap();
        let snapshot = library.snapshot_for_layout(&library.layouts[&application]);
        let packets = crate::qmk_hid_host::test_application_layout_transmission_packets(&snapshot);
        let mut raw = packets[0].to_vec(); raw.extend_from_slice(packets.last().unwrap());
        for p in &packets[1..packets.len()-1] { match p[0] {
            0xe2 => raw.extend_from_slice(&p[5..5+usize::from(p[4])*2]),
            0xe7 => raw.extend_from_slice(&p[5..5+usize::from(p[4])]),
            0xe9 => raw.extend_from_slice(&p[4..10+usize::from(p[5])]),
            0xe4 => raw.extend_from_slice(&p[3..4+usize::from(p[3])]), _ => panic!("unexpected FULL packet")
        }}
        crate::qmk_hid_host::validate_device_profile_raw(&raw).unwrap();
        raw_baselines.insert(application.clone(), raw);
        app.application_layout_settings_mut().unwrap().device_raw_profiles = raw_baselines.clone();
    }
    let expected = app.application_layout_settings().unwrap().layouts.clone();
    let path = storage.path().join("resources.entlayout");
    app.write_entlayout_export(&path);
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .remove(&application);
    let previous_profiles = app.application_layout_settings().unwrap().layouts.clone();
    app.import_entlayout_from_path(&path).unwrap();
    let persisted: AppSettings =
        serde_json::from_slice(&std::fs::read(app_settings_path()).unwrap()).unwrap();
    let key = app.application_layout_device_key().unwrap();
    assert_imported_profile_content_and_authorship(
        &persisted.application_layouts[&key].layouts, &expected, &previous_profiles,
    );
    assert_eq!(persisted.application_layouts[&key].category_names[&category],"Keyboard projects");
    if sm62 { assert_eq!(persisted.application_layouts[&key].device_raw_profiles, raw_baselines); }
    assert_eq!(persisted.application_layouts["other-device"],unrelated);
    assert_eq!(app.keycode_picker.macro_texts, vec![b"macro body".to_vec()]);
}

#[test]
fn macropad_unified_export_rejects_invalid_resource_without_overwriting_destination() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let path = storage.path().join("all.entlayout");
    std::fs::write(&path, b"keep").unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .layers[15][14] = 0x77ff;
    app.write_entlayout_export(&path);
    assert_eq!(std::fs::read(path).unwrap(), b"keep");
}

#[test]
fn macropad_unified_geometry_and_shared_dependencies_are_validated_before_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let original = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("invalid.entlayout");
    for variant in 0..7 {
        let mut bundle = original.clone();
        match variant {
            0 => bundle.keyboard.keys += 1,
            1 => bundle.keyboard.layers += 1,
            2 => bundle
                .application_layouts
                .as_mut()
                .unwrap()
                .get_mut(&application)
                .unwrap()
                .layer_names
                .pop()
                .map(|_| ())
                .unwrap(),
            3 => bundle
                .application_layouts
                .as_mut()
                .unwrap()
                .get_mut(&application)
                .unwrap()
                .encoder_stacks[15]
                .push(crate::application_layouts::EncoderStackAction {
                    name: "Invalid".into(),
                    counter_clockwise: 4,
                    clockwise: 5,
                }),
            4 => {
                bundle
                    .application_layouts
                    .as_mut()
                    .unwrap()
                    .get_mut(&application)
                    .unwrap()
                    .layers[15][14] = 0x77ff
            }
            5 => {
                bundle
                    .application_layouts
                    .as_mut()
                    .unwrap()
                    .get_mut(&application)
                    .unwrap()
                    .executable = "different".into()
            }
            _ => bundle.data.source_layout.as_mut().unwrap().keys[0].w = 0.0,
        }
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        let before = serde_json::to_value(&app.app_settings).unwrap();
        assert!(
            app.import_entlayout_from_path(&path).is_err(),
            "variant {variant}"
        );
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert!(recorder.requests().is_empty());
        assert!(!storage.path().join("entropy/backups").exists());
        assert!(!app_settings_path().exists());
    }
}

#[test]
fn macropad_unified_remaps_custom_resources_in_every_key_and_encoder_stack() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let custom = |name: &str| crate::keyboard::CustomKeycode {
        name: name.into(),
        label: name.into(),
        title: name.into(),
    };
    app.layout.as_mut().unwrap().custom_keycodes = vec![custom("First"), custom("Second")];
    for profile in app
        .application_layout_settings_mut()
        .unwrap()
        .layouts
        .values_mut()
    {
        for layer in &mut profile.layers {
            layer.fill(0x7e00);
        }
        for stack in &mut profile.encoder_stacks {
            *stack = vec![
                crate::application_layouts::EncoderStackAction {
                    name: "Resource".into(),
                    clockwise: 0x7e00,
                    counter_clockwise: 0x7e01
                };
                2
            ];
        }
    }
    let path = storage.path().join("custom.entlayout");
    app.write_entlayout_export(&path);
    let layout = app.layout.as_mut().unwrap();
    layout.custom_keycodes.swap(0, 1);
    app.keycode_picker.custom_keycodes = layout
        .custom_keycodes
        .iter()
        .enumerate()
        .map(|(i, k)| {
            (k.name.clone(), k.label.clone(), k.title.clone(), 0x7e00 + i as u16)
        })
        .collect();
    app.import_entlayout_from_path(&path).unwrap();
    let persisted: AppSettings =
        serde_json::from_slice(&std::fs::read(app_settings_path()).unwrap()).unwrap();
    for profile in persisted.application_layouts[&app.application_layout_device_key().unwrap()]
        .layouts
        .values()
    {
        assert!(profile.layers.iter().flatten().all(|code| *code == 0x7e01));
        assert!(
            profile
                .encoder_stacks
                .iter()
                .flatten()
                .all(|action| action.clockwise == 0x7e01 && action.counter_clockwise == 0x7e00)
        );
    }
}

#[test]
fn macropad_unified_export_includes_confirmed_shared_pictograms() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = true;
    app.display_settings.pictograms.library.set_colored(
        PictogramKind::Macro,
        0,
        &[0x55; PICTOGRAM_BYTES],
        [1, 2, 3],
    );
    let value: serde_json::Value =
        serde_json::from_str(&app.entlayout_export_json().unwrap().unwrap()).unwrap();
    assert_eq!(
        value["pictograms"][0]["bitmap"],
        serde_json::json!(vec![0x55; PICTOGRAM_BYTES])
    );
    assert_eq!(
        value["pictograms"][0]["color"],
        serde_json::json!([1, 2, 3])
    );
}

#[test]
fn macropad_unified_import_restores_pictograms_with_real_hid_transfer_and_readback() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.layout.as_mut().unwrap().layers[0][0] = 6.into();
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = true;
    app.display_settings.pictograms.library.set_colored(
        PictogramKind::Macro,
        0,
        &[0x55; PICTOGRAM_BYTES],
        [1, 2, 3],
    );
    let expected = app.display_settings.pictograms.library.clone();
    let path = storage.path().join("pictograms.entlayout");
    app.write_entlayout_export(&path);
    app.display_settings.pictograms.library = PictogramLibrary::blank();
    let mut responses = crate::app::pictograms::test_pictogram_upload_responses(true, 0);
    responses.extend(crate::app::pictograms::test_pictogram_read_responses(
        &expected,
    ));
    recorder.respond_with(responses);
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(app.display_settings.pictograms.library, expected);
    assert!(recorder.requests().iter().any(|request| request[0] == 0xc9));
}

// Stateful wire boundary: only COMMIT changes firmware; reads are generated
// from committed bytes, never from the import's staged host library.
fn assert_pictogram_import_cache_recovery(failure: Option<&'static str>) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = true;
    let mut bundle = app.entlayout_snapshot().unwrap();
    // Isolate pictogram cache recovery: a differing host Default overlay must
    // not introduce unrelated key/encoder mutations before the injected error.
    // Partial keymap mutation has its own fail-closed export regression.
    bundle.data.keymap = app.layout.as_ref().unwrap().layers.iter()
        .map(|layer| layer.iter().map(|binding| binding.vial_keycode()).collect()).collect();
    bundle.data.encoder_keymap = app.layout.as_ref().unwrap().encoder_layers.clone();
    bundle.pictograms = Some(
        (0..2)
            .map(|slot| EntLayoutPictogram {
                tap_dance: false,
                slot,
                bitmap: vec![0x55 + slot as u8; PICTOGRAM_BYTES],
                color: [1, 2, 3],
            })
            .collect(),
    );
    let input = storage.path().join("two-icons.entlayout");
    write_entlayout_file(&input, &bundle, app.app_settings.language).unwrap();
    save_app_settings(&app.app_settings);
    let settings = std::fs::read(app_settings_path()).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    if failure == Some("late") {
        app.supported_qmk_settings = vec![200];
    }
    let committed = std::sync::Arc::new(std::sync::Mutex::new(PictogramLibrary::blank()));
    let firmware = committed.clone();
    let mut commits = 0;
    let mut failed = false;
    let mut slot = 0;
    let mut record = Vec::new();
    let mut reads = std::collections::VecDeque::new();
    let mut keys = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| {
        let mut reply = [0; 32];
        reply[0] = request[0];
        match request[0] {
            0xc0 => {
                if !failed
                    && ((failure == Some("second-query") && commits == 1)
                        || (failure == Some("readback") && commits == 2))
                {
                    failed = true;
                    return Some(Err("injected post-commit query failure".into()));
                }
                let readback = if !failed && failure == Some("mismatch") && commits == 2 {
                    failed = true;
                    PictogramLibrary::blank()
                } else {
                    firmware.lock().unwrap().clone()
                };
                reads = crate::app::pictograms::test_pictogram_read_responses(&readback).into();
                reply = reads.pop_front().unwrap();
                reply[17] = crate::app::pictograms::test_pictogram_upload_responses(true, 0)[0][17];
            }
            0xca | 0xcb => reply = reads.pop_front().expect("unexpected read"),
            0xc7 => {
                assert_eq!(request[1], 0);
                slot = u16::from_le_bytes([request[2], request[3]]) as usize;
                record.clear();
            }
            0xc8 => {
                assert_eq!(
                    u16::from_le_bytes([request[1], request[2]]) as usize * 29,
                    record.len()
                );
                record.extend_from_slice(&request[3..]);
            }
            0xc9 => {
                firmware.lock().unwrap().set_colored(
                    PictogramKind::Macro,
                    slot,
                    &record[4..4 + PICTOGRAM_BYTES],
                    record[..3].try_into().unwrap(),
                );
                commits += 1;
            }
            0xfe if failure == Some("late") && request[1] == 0x0a => {
                return Some(Err("injected late layer-name failure".into()));
            }
            0x05 => {
                keys.insert(
                    (request[1], request[2], request[3]),
                    [request[4], request[5]],
                );
            }
            0x04 => {
                if let Some(code) = keys.get(&(request[1], request[2], request[3])) {
                    reply[4..6].copy_from_slice(code);
                }
            }
            _ => return None,
        }
        Some(Ok(reply))
    });
    let result = app.import_entlayout_from_path(&input);
    assert_eq!(result.is_err(), failure.is_some(), "{result:?}");
    let actual = committed.lock().unwrap().clone();
    assert!(
        actual.bitmap(PictogramKind::Macro, 0).is_some(),
        "first COMMIT must reach firmware"
    );
    if failure.is_some() {
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert_eq!(std::fs::read(app_settings_path()).unwrap(), settings);
        assert!(
            !app.display_settings.pictograms.loaded,
            "uncertain import must invalidate confirmed cache"
        );
        assert_eq!(
            app.display_settings.pictograms.library,
            PictogramLibrary::blank(),
            "never publish unverified staged bytes"
        );
    } else {
        assert!(app.display_settings.pictograms.loaded);
        assert_eq!(app.display_settings.pictograms.library, actual);
    }
    let prior_requests = recorder.requests().len();
    let output = storage.path().join("after-import.entlayout");
    app.write_entlayout_export(&output);
    let exported: EntLayoutFile = serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
    let icons = exported.pictograms.unwrap();
    assert_eq!(
        icons.len(),
        if failure == Some("second-query") {
            1
        } else {
            2
        }
    );
    for icon in icons {
        assert_eq!(
            actual.bitmap(PictogramKind::Macro, icon.slot),
            Some(icon.bitmap.as_slice())
        );
        assert_eq!(
            actual.color(PictogramKind::Macro, icon.slot),
            Some(icon.color)
        );
    }
    assert_eq!(
        recorder.requests()[prior_requests..]
            .iter()
            .any(|r| r[0] == 0xc0),
        failure.is_some(),
        "ordinary export must refresh uncertain firmware and reuse confirmed success"
    );
}

#[test]
fn macropad_partial_pictogram_import_refreshes_export_after_second_query_failure() {
    assert_pictogram_import_cache_recovery(Some("second-query"));
}

#[test]
fn macropad_pictogram_import_refreshes_export_after_readback_failure() {
    assert_pictogram_import_cache_recovery(Some("readback"));
}

#[test]
fn macropad_pictogram_import_refreshes_export_after_readback_mismatch() {
    assert_pictogram_import_cache_recovery(Some("mismatch"));
}

#[test]
fn macropad_pictogram_import_refreshes_export_after_late_firmware_failure() {
    assert_pictogram_import_cache_recovery(Some("late"));
}

#[test]
fn macropad_pictogram_import_success_retains_confirmed_cache() {
    assert_pictogram_import_cache_recovery(None);
}

#[test]
fn macropad_unified_invalid_pictogram_rejected_before_backup_or_hid() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.pictograms = Some(vec![EntLayoutPictogram {
        tap_dance: false,
        slot: 999,
        bitmap: vec![1],
        color: [1, 2, 3],
    }]);
    let path = storage.path().join("invalid-icon.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
    assert!(!app_settings_path().exists());
}

#[test]
fn macropad_unified_pictogram_transfer_failure_preserves_persisted_profiles() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = true;
    app.display_settings
        .pictograms
        .library
        .set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    let path = storage.path().join("icon.entlayout");
    app.write_entlayout_export(&path);
    app.display_settings.pictograms.library = PictogramLibrary::blank();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .layers[0][0] = 99;
    save_app_settings(&app.app_settings);
    let bytes = std::fs::read(app_settings_path()).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    recorder.respond_with(vec![[0; 32]]);
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert_eq!(std::fs::read(app_settings_path()).unwrap(), bytes);
}

#[test]
fn macropad_unified_ambiguous_application_identity_is_rejected_without_mutation() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    let mut profile = bundle
        .application_layouts
        .as_mut()
        .unwrap()
        .remove(&application)
        .unwrap();
    profile.id = "different-id".into();
    bundle
        .application_layouts
        .as_mut()
        .unwrap()
        .insert(profile.id.clone(), profile);
    let path = storage.path().join("ambiguous.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    assert!(
        app.import_entlayout_from_path(&path)
            .unwrap_err()
            .to_string()
            .contains("Ambiguous")
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert!(recorder.requests().is_empty());
    assert!(!app_settings_path().exists());
}

#[test]
fn macropad_unified_export_reads_supported_pictograms_before_writing() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let mut library = PictogramLibrary::blank();
    library.set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = false;
    recorder.respond_with(crate::app::pictograms::test_pictogram_read_responses(
        &library,
    ));
    let path = storage.path().join("loaded.entlayout");
    app.write_entlayout_export(&path);
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        value["pictograms"][0]["bitmap"],
        serde_json::json!(vec![0x55; PICTOGRAM_BYTES])
    );
}

#[test]
fn macropad_unified_rejects_unrestorable_shared_tap_dance_dependency_before_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry::default()];
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.tap_dance.entries[0].on_tap = 0x77ff;
    bundle
        .application_layouts
        .as_mut()
        .unwrap()
        .get_mut(&application)
        .unwrap()
        .layers[15][14] = 0x5700;
    let path = storage.path().join("invalid-shared.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn macropad_unified_duplicate_profile_identity_is_rejected_before_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let bundle = app.entlayout_snapshot().unwrap();
    let mut json = serde_json::to_string(&bundle).unwrap();
    let profile = &bundle.application_layouts.as_ref().unwrap()[&application];
    let member = format!(
        "{}:{}",
        serde_json::to_string(&application).unwrap(),
        serde_json::to_string(profile).unwrap()
    );
    json = json.replacen(&member, &format!("{member},{member}"), 1);
    let path = storage.path().join("duplicate-profile.entlayout");
    std::fs::write(&path, json).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn macropad_unified_import_preserves_unrelated_global_pictogram_library_bytes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let icons = vec![SavedPictogram {
        origin: PictogramOrigin::Legacy,
        name: "Unrelated disk library".into(),
        color: [1, 2, 3],
        bitmap: vec![0x55; PICTOGRAM_BYTES],
    }];
    write_pictogram_file(&pictogram_library_path(), &icons).unwrap();
    let bytes = std::fs::read(pictogram_library_path()).unwrap();
    let path = storage.path().join("all.entlayout");
    app.write_entlayout_export(&path);
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(std::fs::read(pictogram_library_path()).unwrap(), bytes);
}

#[test]
fn macropad_unified_import_reads_cold_target_library_without_erasing_other_slots() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.layout.as_mut().unwrap().layers[0][0] = 6.into();
    app.display_settings.pictograms.supported = Some(true);
    app.display_settings.pictograms.loaded = true;
    app.display_settings
        .pictograms
        .library
        .set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    let path = storage.path().join("cold-target.entlayout");
    app.write_entlayout_export(&path);
    let mut target = PictogramLibrary::blank();
    target.set(PictogramKind::TapDance, 1, &[0xaa; PICTOGRAM_BYTES]);
    let mut expected = target.clone();
    expected.set(PictogramKind::Macro, 0, &[0x55; PICTOGRAM_BYTES]);
    app.display_settings.pictograms.library = PictogramLibrary::blank();
    app.display_settings.pictograms.loaded = false;
    let mut responses = crate::app::pictograms::test_pictogram_read_responses(&target);
    responses.extend(crate::app::pictograms::test_pictogram_upload_responses(
        true, 0,
    ));
    responses.extend(crate::app::pictograms::test_pictogram_read_responses(
        &expected,
    ));
    recorder.respond_with(responses);
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(app.display_settings.pictograms.library, expected);
}

#[test]
fn macropad_unified_unknown_custom_action_is_rejected_on_keys_and_encoder_stacks() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let path = storage.path().join("unknown-custom.entlayout");
    for encoder in [false, true] {
        let mut bundle = app.entlayout_snapshot().unwrap();
        let profile = bundle
            .application_layouts
            .as_mut()
            .unwrap()
            .get_mut(&application)
            .unwrap();
        if encoder {
            profile.encoder_stacks[0][0].clockwise = 0x7eff;
        } else {
            profile.layers[15][14] = 0x7eff;
        }
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err());
        assert!(recorder.requests().is_empty());
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn application_import_rejects_foreign_geometry_without_persisting() {
    for (target_sm62, offline) in [(false, false), (true, false), (false, true), (true, true)] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, application) = fixture_for(target_sm62);
        if offline {
            app.app_settings.last_application_layout_device_key = app.application_layout_device_key();
            app.selected_device = None;
        }
        let mut source = app.application_layout_settings().unwrap().layouts[&application].clone();
        let foreign_width = if target_sm62 { 15 } else { 62 };
        source.layers = vec![vec![4; foreign_width]; 16];
        source.encoder_stacks.iter_mut().for_each(Vec::clear);
        let path = storage.path().join("foreign.entlayout");
        write_application_entlayout(&path, source, app.app_settings.language).unwrap();
        let before = serde_json::to_vec(&app.app_settings).unwrap();
        let destination = app_settings_path();
        std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
        std::fs::write(&destination, &before).unwrap();
        assert!(app.import_application_layout_from_path(&path, &application).is_err(),
            "foreign profile width {foreign_width} accepted by target SM62={target_sm62}");
        assert_eq!(std::fs::read(&destination).unwrap(), before);
        assert_eq!(serde_json::to_vec(&app.app_settings).unwrap(), before);
        assert!(recorder.requests().is_empty());
    }
}

#[test]
fn application_renderer_rejects_persisted_foreign_geometry() {
    for target_sm62 in [false, true] {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let (app, _, application) = fixture_for(target_sm62);
        let mut source = app.application_layout_settings().unwrap().layouts[&application].clone();
        source.layers = vec![vec![42; if target_sm62 { 15 } else { 62 }]; 16];
        let layout = app.layout.as_ref().unwrap();
        let rendered = EntropyApp::application_layout_rendered_copy_for_profile(layout, Some(&source));
        for layer in 0..layout.layers.len() {
            for key in 0..layout.keys.len() {
                assert_eq!(rendered.get_key_binding(layer, key), layout.get_key_binding(layer, key));
            }
        }
    }
}

#[test]
fn macropad_application_navigation_round_trip_reloads_all_keys() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let path = _storage.path().join("navigation.entlayout");
    // Synthetic descriptor slots used by the navigation payload.
    app.keycode_picker.custom_keycodes = [("FIXTURE_ACTION_A", 0x7e05), ("FIXTURE_ACTION_B", 0x7e06)]
        .into_iter()
        .map(|(name, code)| (name.into(), name.into(), name.into(), code))
        .collect();
    let source = if let Ok(private_path) = std::env::var("ENTROPY_PROFILE_REPLAY") {
        assert!(
            app.import_application_layout_from_path(Path::new(&private_path), &application)
                .is_err(),
            "the obsolete input must not be accepted as a layout"
        );
        let bytes = std::fs::read(private_path).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        // Replay only the captured content, not its obsolete file envelope.
        serde_json::from_value(value["profile"].clone()).unwrap()
    } else {
        let profile = app
            .application_layout_settings_mut()
            .unwrap()
            .layouts
            .get_mut(&application)
            .unwrap();
        profile.layers[0][..5].copy_from_slice(&[4, 0x00A9, 0x0073, 0x7E05, 0x7E06]);
        let source = profile.clone();
        source
    };
    let source: crate::application_layouts::ApplicationLayout = source;
    write_application_entlayout(&path, source.clone(), app.app_settings.language).unwrap();
    let before = app.application_layout_settings().unwrap().clone();
    app.import_application_layout_from_path(&path, &application)
        .unwrap();
    // Restore through the production writer and reader. All 16x15 controls
    // and encoder stacks must survive disk reload.
    let modern = _storage.path().join("navigation.entlayout");
    app.write_application_layout_export(&modern, &application)
        .unwrap();
    let profile = app
        .application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap();
    profile.layers[0].fill(42);
    profile.layer_names[0] = "Changed".into();
    profile.encoder_stacks[0].clear();
    app.import_application_layout_from_path(&modern, &application)
        .unwrap();
    let restored: AppSettings =
        serde_json::from_slice(&std::fs::read(app_settings_path()).unwrap()).unwrap();
    let key = app.application_layout_device_key().unwrap();
    let target = &restored.application_layouts[&key].layouts[&application];
    assert_eq!(target.layers, source.layers);
    assert_eq!(target.layer_names, source.layer_names);
    assert_eq!(target.encoder_stacks, source.encoder_stacks);
    assert_eq!(target.id, before.layouts[&application].id);
    assert_eq!(
        restored.application_layouts[&key].layouts[DEFAULT_APPLICATION_LAYOUT_ID],
        before.layouts[DEFAULT_APPLICATION_LAYOUT_ID]
    );
    assert_eq!(
        restored.application_layouts[&key].active_layout_id,
        before.active_layout_id
    );
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_application_entlayout_envelope_is_versioned_and_not_a_device_layout() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let path = _storage.path().join("application.entlayout");
    app.write_application_layout_export(&path, &application)
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["format"], "entropy.layout");
    assert_eq!(value["version"], 8);
    assert_eq!(value["scope"], "application");
    let before = serde_json::to_value(&app.app_settings).unwrap();
    let error = app
        .import_entlayout_from_path(&path)
        .unwrap_err()
        .to_string();
    assert!(error.contains("single application"), "{error}");
    assert!(error.contains("Export layout"), "{error}");
    assert!(!error.contains("Import into application"), "{error}");
    app.app_settings.language = crate::i18n::Language::Russian;
    let russian_error = app
        .import_entlayout_from_path(&path)
        .unwrap_err()
        .to_string();
    assert!(
        russian_error.contains("только одну раскладку приложения"),
        "{russian_error}"
    );
    assert!(
        russian_error.contains("«Экспорт раскладки»"),
        "{russian_error}"
    );
    assert!(
        !russian_error.contains("Импорт в приложение"),
        "{russian_error}"
    );
    app.app_settings.language = crate::i18n::Language::English;
    assert!(recorder.requests().is_empty());
    assert!(!app_settings_path().exists());
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .set_keycode(0, 0, 42);
    app.import_application_layout_from_path(&path, &application)
        .unwrap();
    assert_eq!(
        app.application_layout_settings().unwrap().layouts[&application].layers[0][0],
        7
    );
    let mut invalid = value.clone();
    invalid["version"] = serde_json::json!(9);
    std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert!(
        app.import_application_layout_from_path(&path, &application)
            .is_err()
    );
    assert!(recorder.requests().is_empty());
    // Characterize unchanged Default/device schema and explicit target boundary.
    let mut device = app.entlayout_snapshot().unwrap();
    device.version = 7;
    device.application_layouts = None;
    let device_path = _storage.path().join("default.entlayout");
    write_entlayout_file(&device_path, &device, app.app_settings.language).unwrap();
    let device_value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&device_path).unwrap()).unwrap();
    assert_eq!(device_value["format"], "entropy.layout");
    assert_eq!(device_value["version"], 7);
    assert!(device_value.get("scope").is_none());
    let before = serde_json::to_value(&app.app_settings).unwrap();
    assert!(
        app.import_application_layout_from_path(&device_path, &application)
            .is_err()
    );
    for (format, version, scope) in [
        ("entropy.layout", 7, Some("application")),
        ("entropy.layout", 8, Some("unknown")),
        ("entropy.layout", 8, None),
        ("entropy.application-layout", 2, None),
        ("entropy.application-layout", 1, Some("application")),
    ] {
        let mut malformed = value.clone();
        malformed["format"] = serde_json::json!(format);
        malformed["version"] = serde_json::json!(version);
        if let Some(scope) = scope {
            malformed["scope"] = serde_json::json!(scope);
        } else {
            malformed.as_object_mut().unwrap().remove("scope");
        }
        std::fs::write(&path, serde_json::to_vec(&malformed).unwrap()).unwrap();
        assert!(
            app.import_application_layout_from_path(&path, &application)
                .is_err()
        );
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    }
}

#[test]
fn macropad_application_native_picker_only_offers_entlayout() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    for export in [true, false] {
        crate::app::file_dialog::set_test_dialog_result(None);
        app.application_layout_file_dialog(application.clone(), export);
        let options = crate::app::file_dialog::test_dialog_options();
        assert!(options.contains(".entlayout"), "{options}");
        assert!(options.contains("\"entlayout\""), "{options}");
        assert!(!options.contains("entapp"), "{options}");
        app.poll_file_dialog(&egui::Context::default());
    }
}

#[test]
fn macropad_application_rejects_legacy_format_and_other_extensions_without_changes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    let profile = app.application_layout_settings().unwrap().layouts[&application].clone();
    for extension in ["entlayout", "entapp"] {
        let path = storage.path().join(format!("legacy.{extension}"));
        std::fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "format": "entropy.application-layout", "version": 1, "profile": profile
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(
            app.import_application_layout_from_path(&path, &application)
                .is_err()
        );
    }
    let modern = storage.path().join("modern.entlayout");
    app.write_application_layout_export(&modern, &application)
        .unwrap();
    for extension in ["entapp", "json"] {
        let path = storage.path().join(format!("modern.{extension}"));
        std::fs::copy(&modern, &path).unwrap();
        assert!(
            app.import_application_layout_from_path(&path, &application)
                .is_err()
        );
        assert!(
            app.write_application_layout_export(&path, &application)
                .is_err()
        );
    }
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert!(!app_settings_path().exists());
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_entlayout_duplicate_fields_rejected_before_any_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let device = serde_json::to_value(app.entlayout_snapshot().unwrap()).unwrap();
    let path = storage.path().join("duplicate.entlayout");
    app.write_application_layout_export(&path, &application)
        .unwrap();
    let profile: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let before = serde_json::to_value(&app.app_settings).unwrap();
    let backups = app_settings_path().parent().unwrap().join("backups");
    for (value, field, contents, application_scope) in [
        (&device, "version", &device["version"], false),
        (&device, "data", &device["data"], false),
        (&device, "keymap", &device["data"]["keymap"], false),
        (&profile, "version", &profile["version"], true),
        (&profile, "profile", &profile["profile"], true),
        (&profile, "layers", &profile["profile"]["layers"], true),
    ] {
        let json = serde_json::to_string(value).unwrap();
        let member = format!("\"{field}\":{}", serde_json::to_string(contents).unwrap());
        let duplicate = json.replacen(&member, &format!("{member},{member}"), 1);
        assert_ne!(duplicate, json);
        std::fs::write(&path, duplicate).unwrap();
        let error = if application_scope {
            app.import_application_layout_from_path(&path, &application)
                .unwrap_err()
        } else {
            app.import_entlayout_from_path(&path).unwrap_err()
        };
        assert!(
            format!("{error:#}").contains("duplicate field"),
            "{field}: {error:#}"
        );
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
        assert!(!app_settings_path().exists());
        assert!(!backups.exists());
        assert!(recorder.requests().is_empty());
    }
}

#[test]
fn macropad_application_file_round_trip_targets_only_explicit_profile() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .set_encoder_stack(
            0,
            vec![
                crate::application_layouts::EncoderStackAction {
                    name: "Zoom".into(),
                    counter_clockwise: 0x0104,
                    clockwise: 0x0105,
                },
                crate::application_layouts::EncoderStackAction {
                    name: "Scroll".into(),
                    counter_clockwise: 0x0204,
                    clockwise: 0x0205,
                },
            ],
        );
    let before = app.application_layout_settings().unwrap().clone();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("application.entlayout");
    app.write_application_layout_export(&path, &application)
        .unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .set_keycode(0, 0, 42);
    app.import_application_layout_from_path(&path, &application)
        .unwrap();
    let settings = app.application_layout_settings().unwrap();
    assert_eq!(
        settings.layouts[&application].layers,
        before.layouts[&application].layers
    );
    assert_eq!(
        settings.layouts[&application].encoder_stacks,
        before.layouts[&application].encoder_stacks
    );
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID],
        before.layouts[DEFAULT_APPLICATION_LAYOUT_ID]
    );
    assert_eq!(settings.active_layout_id, before.active_layout_id);
    assert!(
        recorder.requests().is_empty(),
        "profile import must not rewrite shared firmware state"
    );
}

#[test]
fn macropad_application_persistence_failure_keeps_memory_library_and_existing_destination() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let input = _storage.path().join("application.entlayout");
    app.write_application_layout_export(&input, &application)
        .unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&application)
        .unwrap()
        .set_keycode(0, 0, 42);
    let before = serde_json::to_value(&app.app_settings).unwrap();
    write_pictogram_file(
        &pictogram_library_path(),
        &app.app_settings.saved_pictograms,
    )
    .unwrap();
    let library_before = std::fs::read(pictogram_library_path()).unwrap();
    // A directory at the destination makes atomic persist fail even as root.
    let destination = app_settings_path();
    std::fs::create_dir(&destination).unwrap();
    let sentinel = destination.join("keep");
    std::fs::write(&sentinel, b"untouched").unwrap();
    let error = app
        .import_application_layout_from_path(&input, &application)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Failed to save application layout"),
        "{error:#}"
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    assert_eq!(
        std::fs::read(pictogram_library_path()).unwrap(),
        library_before
    );
    assert_eq!(std::fs::read(sentinel).unwrap(), b"untouched");
    assert!(recorder.requests().is_empty());
    // PersistError owns the temporary file until the reported error is dropped.
    drop(error);
    assert!(
        std::fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".tmp"))
    );
}

#[test]
fn macropad_application_menu_has_only_unified_layout_actions() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    app.application_layout_settings_mut()
        .unwrap()
        .editor_layout_id = application;
    let ctx = egui::Context::default();
    let mut texts = Vec::new();
    for _ in 0..2 {
        let output = crate::app::discard_texture_deltas(ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| {
                app.draw_layout_device_dropdown(
                    ui,
                    &ctx,
                    crate::i18n::Language::English,
                    Some(egui::Rect::from_min_size(
                        egui::pos2(400.0, 0.0),
                        egui::vec2(80.0, 30.0),
                    )),
                    true,
                    false,
                    false,
                );
            },
        ));
        texts = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
    }
    assert!(
        !texts.iter().any(|text| text == "Export application: Entropy"),
        "{texts:?}"
    );
    assert!(
        !texts
            .iter()
            .any(|text| text == "Import into application: Entropy"),
        "{texts:?}"
    );
}

#[test]
fn macropad_unified_menu_clicks_complete_picker_and_file_dispatch() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for export in [true, false] {
        exercise_unified_menu_lifecycle(export, true, 0);
        exercise_unified_menu_lifecycle(export, false, 0);
    }
}

#[test]
fn macropad_unified_import_cold_load_failure_can_retry_from_nondefault_menu() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for failing_read in [0x12, 0x0e] {
        exercise_unified_menu_lifecycle(false, true, failing_read);
        exercise_unified_menu_lifecycle(false, false, failing_read);
    }
}

fn exercise_unified_menu_lifecycle(export: bool, nondefault: bool, failing_read: u8) {
    exercise_unified_device_menu_lifecycle(export, nondefault, failing_read, false, false);
}

#[test]
fn sm62_unified_menu_clicks_complete_picker_and_file_dispatch() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for export in [true,false] {
        for nondefault in [true,false] {
            exercise_unified_device_menu_lifecycle(export, nondefault, 0, true, false);
        }
    }
}

#[test]
fn sm62_unified_import_cold_keymap_and_macro_failures_retry_from_both_profiles() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for read in [0x12,0x0e] { for nondefault in [false,true] {
        exercise_unified_device_menu_lifecycle(false,nondefault,read,true,false);
    }}
}

#[test]
fn sm62_ordinary_picker_captures_exact_device_before_selection_changes() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for export in [true,false] { exercise_unified_device_menu_lifecycle(export,true,0,true,true); }
}

fn exercise_unified_device_menu_lifecycle(export: bool, nondefault: bool, failing_read: u8, sm62: bool, switch_device: bool) {
    let cold_failure = failing_read != 0;
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (mut app, recorder, application) = fixture_for(sm62);
    if sm62 {
        // Resource-free control: an empty cache with a nonzero slot count is
        // not a fully read device. Resource-bearing cases set their real count.
        app.keycode_picker.macro_count=0;
        app.keycode_picker.macro_names.clear();
        app.keycode_picker.macro_descriptions.clear();
        let settings=app.application_layout_settings_mut().unwrap();
        settings.provision_builtin_presets(None);
        // Populate this backup stress fixture explicitly; SM62 no longer auto-seeds presets.
        for preset in crate::application_layouts::builtin_application_layout_presets() {
            settings.create_from_preset(&preset);
        }
        let empty=settings.create_category("Пустая группа").unwrap();
        let custom=settings.create_category("Мои проекты").unwrap();
        settings.set_layout_category_id(&application,&custom);
        settings.layouts.get_mut(&application).unwrap().name="Редактор — профиль".into();
        assert!(!empty.is_empty());
        assert_eq!(settings.layouts.len(),16,"Default + all 14 builtins + custom profile");
        let options=app.application_layout_editor_options();
        let groups=app.application_layout_editor_grouped_options(&options);
        assert_eq!(groups.len(),7,"six nonempty builtin groups plus custom; empty category is not a header");
        assert_eq!(groups.iter().map(|(_,p)|p.len()).sum::<usize>(),15);
    }
    // Match the eager USB connection constructor, not an empty default ledger.
    app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
    let selection = if nondefault {
        application.clone()
    } else {
        DEFAULT_APPLICATION_LAYOUT_ID.into()
    };
    app.application_layout_settings_mut()
        .unwrap()
        .editor_layout_id = selection.clone();
    // Fully specified saved profiles: runtime inheritance normalization must
    // not be mistaken for import corruption in the persisted comparison.
    for profile in app
        .application_layout_settings_mut()
        .unwrap()
        .layouts
        .values_mut()
    {
        profile.seed_unset_keycodes(std::array::from_fn(|_| vec![4; if sm62 {62} else {15}]));
        if sm62 { profile.set_keycode(15,61,0x0009); }
    }
    if failing_read == 0x0e {
        app.keycode_picker.macro_count = 1;
        app.keycode_picker.supports_macro = true;
        app.keycode_picker.macro_texts = vec![b"m".to_vec()];
        app.keycode_picker.macro_names = vec!["Shared macro".into()];
        for profile in app
            .application_layout_settings_mut()
            .unwrap()
            .layouts
            .values_mut()
        {
            profile.set_keycode(0, 1, 0x7700);
        }
    }
    let source = app.application_layout_settings().unwrap().layouts.clone();
    let source_categories=app.application_layout_settings().unwrap().category_names.clone();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clicked.entlayout");
    if !export {
        app.write_entlayout_export(&path);
        for (id, profile) in &mut app.application_layout_settings_mut().unwrap().layouts {
            profile.set_keycode(0, 0, 88);
            profile.layer_names[0] = "damaged name".into();
            profile.encoder_stacks.clear();
            if id != DEFAULT_APPLICATION_LAYOUT_ID {
                profile.application_identities.clear();
            }
        }
    }
    if cold_failure {
        app.deferred_device_load = DeferredDeviceLoadState::staged(DeferredDeviceLoadContext {
            json: std::sync::Arc::new(serde_json::json!({})),
            supported_qmk_settings: std::sync::Arc::new(vec![]),
            definition_fingerprint: 42,
            layer_count: if sm62 {16} else {8},
            rows: if sm62 {10} else {5},
            cols: if sm62 {7} else {3},
            encoder_count: if sm62 {0} else {1},
            macro_count: if failing_read == 0x0e { 1 } else { 0 },
            macro_memory_bytes: Some(8),
            tap_dance_count: 0,
            combo_count: 0,
            key_override_count: 0,
            alt_repeat_count: 0,
            modules_supported: false,
            touchpad_supported: false,
            bluetooth_supported: false,
            layer_leds_supported: false,
            rgb_supported: false,
            lighting_mode: None,
            supports_rmk_native_key_actions: false,
            supports_universal_numero: false,
            supports_universal_symbols: false,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            supports_rmk_native_combo_output: false,
            supports_rmk_native_tap_dance_actions: false,
            supports_rmk_combo_layers: false,
        });
        let mut fail_once = true;
        let mut keys = std::collections::BTreeMap::new();
        let mut macros = [0u8; 8];
        macros[..3].copy_from_slice(b"old");
        recorder.respond_as_legacy(move |request| match request[0] {
            opcode if opcode == failing_read && fail_once => {
                entered_tx.send(()).unwrap();
                release_rx
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .expect("release cold read");
                fail_once = false;
                Some(Err("injected cold layout read failure".into()))
            }
            0x12 => Some(Ok([0; 32])),
            0x0d => {
                let mut response = [0; 32];
                response[2] = 8;
                Some(Ok(response))
            }
            0x0e => {
                let mut response = [0; 32];
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                response[4..4 + len].copy_from_slice(&macros[offset..offset + len]);
                Some(Ok(response))
            }
            0x0f => {
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                macros[offset..offset + len].copy_from_slice(&request[4..4 + len]);
                Some(Ok([0; 32]))
            }
            0x05 => {
                keys.insert(
                    (request[1], request[2], request[3]),
                    [request[4], request[5]],
                );
                Some(Ok([0; 32]))
            }
            0x04 => {
                let mut response = [0; 32];
                if let Some(code) = keys.get(&(request[1], request[2], request[3])) {
                    response[4..6].copy_from_slice(code);
                }
                Some(Ok(response))
            }
            _ => None,
        });
    }
    let ctx = egui::Context::default();
    let draw = |app: &mut EntropyApp, events| {
        crate::app::discard_texture_deltas(ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                app.draw_layout_device_dropdown(
                    ui,
                    &ctx,
                    crate::i18n::Language::English,
                    Some(egui::Rect::from_min_size(
                        egui::pos2(400.0, 0.0),
                        egui::vec2(80.0, 30.0),
                    )),
                    true,
                    false,
                    false,
                );
            },
        ))
    };
    let _ = draw(&mut app, vec![]);
    let output = draw(&mut app, vec![]);
    let label = if export {
        "Export layout"
    } else {
        "Import layout"
    };
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    crate::app::file_dialog::set_test_dialog_result(Some(path.clone()));
    for pressed in [true, false] {
        let _ = draw(
            &mut app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    if cold_failure {
        // Keep the real HID worker in flight across a native background tick.
        // Fast local replies used to hide accidental discovery of the fake device.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            app.tick_layout_import_lifecycle_for_test(&ctx, 0.1);
            if entered_rx.try_recv().is_ok() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "cold read did not start: {}",
                app.status_msg
            );
            std::thread::yield_now();
        }
        assert!(app.hid_device.is_none());
        let generation = app.connection_generation;
        app.tick_layout_import_lifecycle_for_test(&ctx, 0.1);
        release_tx.send(()).unwrap();
        assert!(
            matches!(app.device_scan_state, DeviceScanState::Idle),
            "synthetic lifecycle must not start real HID discovery while the worker owns the device"
        );
        assert_eq!(app.connection_generation, generation);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline && app.deferred_full_layout_action_pending() {
            app.tick_layout_import_lifecycle_for_test(&ctx, 0.1);
            std::thread::yield_now();
        }
        assert!(
            !app.deferred_full_layout_action_pending(),
            "failed cold load leaves ordinary import waiting forever: {}",
            app.status_msg
        );
        assert!(app.status_msg.contains("failed"), "{}", app.status_msg);
        assert!(app.pending_file_dialog.is_none());
        assert!(!app.import_pending());
        assert!(!recorder.requests().iter().any(|request| request[0] == 0x05));
        // Retry using the same ordinary menu, not an importer or readiness override.
        let _ = draw(&mut app, vec![]);
        for pressed in [true, false] {
            let _ = draw(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline && app.pending_file_dialog.is_none() {
            app.tick_layout_import_lifecycle_for_test(&ctx, 0.2);
            std::thread::yield_now();
        }
    }
    let portal_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.pending_file_dialog.is_none()
        && (app.deferred_full_layout_action_pending() || app.gui_entlayout_preparation.is_some() || app.vial_hid_task_active()) {
        assert!(std::time::Instant::now() < portal_deadline, "picker preparation stalled: {}", app.status_msg);
        app.tick_layout_import_lifecycle_for_test(&ctx, 0.3);
        std::thread::yield_now();
    }
    let expected = if export {
        crate::app::file_dialog::FileDialogAction::ExportEntlayout
    } else {
        crate::app::file_dialog::FileDialogAction::ImportEntlayout
    };
    assert_eq!(
        app.pending_file_dialog.as_ref().map(|pending| &pending.0),
        Some(&expected),
        "read={failing_read:#x}, nondefault={nondefault}, action={:?}, busy={}, gaps={:?}, status={}",
        app.deferred_full_layout_action,
        app.hid_write_lifecycle_busy(),
        app.entlayout_export_gaps(),
        app.status_msg
    );
    if switch_device {
        let before=serde_json::to_value(&app.app_settings).unwrap();
        let bytes=std::fs::read(&path).ok();
        let packet_cursor = recorder.requests().len();
        let mut other=app.device_manager.devices()[0].clone();
        other.serial_number="another-sm62".into(); other.path="other-sm62-endpoint".into();
        app.device_manager.replace_devices(vec![other]);
        // The target fence must not rely solely on a UI generation counter.
        app.poll_file_dialog(&ctx);
        assert!(app.status_msg.contains("changed"),"picker target was not captured: {}",app.status_msg);
        app.tick_layout_import_lifecycle_for_test(&ctx,1.0);
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(),before);
        assert_eq!(std::fs::read(&path).ok(),bytes);
        assert_eq!(recorder.requests().len(), packet_cursor, "stale target caused additional traffic");
        assert!(!app.import_pending());
        return;
    }
    // Keep NONDEFAULT selected across completion and production lifecycle dispatch.
    app.application_layout_settings_mut()
        .unwrap()
        .active_layout_id = application.clone();
    app.poll_file_dialog(&ctx);
    assert!(app.pending_file_dialog.is_none());
    if !export {
        assert!(app.import_pending());
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
        drain_pending_layout_import(&mut app, &ctx, 1.2);
        assert!(!app.import_pending(), "{}", app.status_msg);
        assert!(app.import_report_open, "{}", app.status_msg);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !app.selected_layer_data_ready() && std::time::Instant::now() < deadline {
            app.tick_layout_import_lifecycle_for_test(&ctx, 2.0);
            std::thread::yield_now();
        }
        assert!(app.selected_layer_data_ready(),
            "post-import layer remains blocked: {:?}, staged={}",
            app.deferred_device_load.layer_status(app.selected_layer),
            app.deferred_device_load.is_staged());
        let key = app.application_layout_device_key().unwrap();
        assert_eq!(
            load_app_settings().application_layouts[&key].layouts[&application].layers[0][0],
            7,
            "read={failing_read:#x}, nondefault={nondefault}: {}",
            app.import_report_body,
        );
    }
    assert!(path.exists());
    assert_eq!(
        app.application_layout_settings().unwrap().layouts[&application].layers[0][0],
        7
    );
    if export {
        if sm62 {
            assert_legacy_archive_negotiation(&recorder.requests());
        } else { assert!(recorder.requests().is_empty()); }
    } else {
        let key = app.application_layout_device_key().unwrap();
        let restored = load_app_settings();
        if sm62 { assert_eq!(restored.application_layouts[&key].category_names,source_categories); }
        if failing_read == 0x0e {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while app.hid_device.is_none() && std::time::Instant::now() < deadline {
                app.poll_vial_hid_task(&ctx);
                std::thread::yield_now();
            }
            assert_eq!(app.keycode_picker.macro_texts, vec![b"m".to_vec()]);
            let buffer = app
                .hid_device
                .as_ref()
                .unwrap()
                .get_macro_buffer(8, 1)
                .unwrap();
            assert_eq!(
                crate::hid::HidDevice::parse_macros(&buffer, 1),
                vec![b"m".to_vec()]
            );
            assert_eq!(app.keycode_picker.macro_names[0], "Shared macro");
            assert!(
                std::fs::read_to_string(macro_metadata_path(&app.current_device_name))
                    .unwrap()
                    .contains("Shared macro")
            );
        }
        if sm62 && failing_read == 0 {
            app.app_settings=restored.clone();
            let mut first: serde_json::Value=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let mut second: serde_json::Value=serde_json::from_str(&app.entlayout_export_json().unwrap().unwrap()).unwrap();
            first.as_object_mut().unwrap().remove("created_at");
            second.as_object_mut().unwrap().remove("created_at");
            fn differences(a:&serde_json::Value,b:&serde_json::Value,path:String,out:&mut Vec<String>) {
                if a==b {return;}
                match (a,b) {
                    (serde_json::Value::Object(x),serde_json::Value::Object(y)) => for key in x.keys().chain(y.keys()).collect::<std::collections::BTreeSet<_>>() { differences(&a[key],&b[key],format!("{path}/{key}"),out); },
                    (serde_json::Value::Array(x),serde_json::Value::Array(y)) if x.len()==y.len() => for (i,(a,b)) in x.iter().zip(y).enumerate() {differences(a,b,format!("{path}/{i}"),out);},
                    _ => out.push(format!("{path}: {a} != {b}")),
                }
            }
            let mut diff=Vec::new(); differences(&first,&second,String::new(),&mut diff);
            assert!(diff.is_empty(),"full payload after production settings reload and second export: {diff:#?}");
        }
        for (id, expected) in source {
            let actual = &restored.application_layouts[&key].layouts[&id];
            assert_eq!(actual.layers, expected.layers);
            assert_eq!(actual.layer_names, expected.layer_names);
            assert_eq!(actual.encoder_stacks, expected.encoder_stacks);
            assert_eq!(actual.executable, expected.executable);
            assert_eq!(
                actual.application_identities,
                expected.application_identities
            );
            assert_eq!(actual.name, expected.name);
        }
    }
}

#[test]
fn macropad_application_picker_dispatch_keeps_captured_target_when_selection_changes() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    use crate::app::file_dialog::FileDialogAction;
    let (mut app, recorder, application) = fixture();
    let other = app
        .application_layout_settings_mut()
        .unwrap()
        .create_for_application(&DetectedApplication {
            executable: "other".into(),
            display_name: "Other".into(),
            ..Default::default()
        });
    let original = app.application_layout_settings().unwrap().clone();
    app.keycode_picker.macro_texts = vec![b"shared macro".to_vec()];
    app.keycode_picker.macro_names = vec!["Shared macro".into()];
    app.combo_entries = vec![ComboEntry {
        keys: [4, 5, 0, 0].map(crate::keyboard::KeyBinding::Vial),
        output: 6.into(),
        layer: None,
        ..Default::default()
    }];
    app.app_settings.saved_pictograms.push(SavedPictogram {
        origin: PictogramOrigin::Legacy,
        name: "Shared artwork".into(),
        color: [1, 2, 3],
        bitmap: vec![0x55; PICTOGRAM_BYTES],
    });
    let shared_before = serde_json::to_value(&app.app_settings.saved_pictograms).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("captured.entlayout");
    let ctx = egui::Context::default();
    for export in [true, false] {
        if !export {
            app.application_layout_settings_mut()
                .unwrap()
                .layouts
                .get_mut(&other)
                .unwrap()
                .set_keycode(0, 0, 99);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let action = if export {
            FileDialogAction::ExportApplicationLayout(application.clone())
        } else {
            FileDialogAction::ImportApplicationLayout(other.clone())
        };
        app.pending_file_dialog = Some((action, app.connection_generation, rx));
        app.application_layout_settings_mut()
            .unwrap()
            .editor_layout_id = DEFAULT_APPLICATION_LAYOUT_ID.into();
        tx.send(Some(path.clone())).unwrap();
        app.poll_file_dialog(&ctx);
        assert!(app.pending_file_dialog.is_none());
        assert!(!app.status_msg.contains("failed"), "{}", app.status_msg);
    }
    let settings = app.application_layout_settings().unwrap();
    assert_eq!(
        settings.layouts[&other].layers,
        original.layouts[&application].layers
    );
    assert_eq!(
        settings.layouts[&other].encoder_stacks,
        original.layouts[&application].encoder_stacks
    );
    assert_eq!(settings.layouts[&other].executable, "other");
    assert_eq!(settings.layouts[&other].id, other);
    assert_eq!(
        settings.layouts[&application],
        original.layouts[&application]
    );
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID],
        original.layouts[DEFAULT_APPLICATION_LAYOUT_ID]
    );
    assert_eq!(
        serde_json::to_value(&app.app_settings.saved_pictograms).unwrap(),
        shared_before
    );
    let persisted: AppSettings =
        serde_json::from_slice(&std::fs::read(app_settings_path()).unwrap()).unwrap();
    assert_eq!(
        app.keycode_picker.macro_texts,
        vec![b"shared macro".to_vec()]
    );
    assert_eq!(app.keycode_picker.macro_names, vec!["Shared macro"]);
    assert_eq!(app.combo_entries[0].keys, [4, 5, 0, 0].map(crate::keyboard::KeyBinding::Vial));
    assert_eq!(
        persisted.application_layouts,
        app.app_settings.application_layouts
    );
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_application_export_rejects_unimportable_keys_and_encoder_actions_without_writing() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let path = _storage.path().join("unsupported.entlayout");
    std::fs::write(&path, b"existing export").unwrap();
    for code in [
        0x2000, 0x5700, 0x5F00, 0x7700, 0x7E00, 0x7E04, 0x7E07, 0x7EFF,
    ] {
        for encoder in [false, true] {
            let profile = app
                .application_layout_settings_mut()
                .unwrap()
                .layouts
                .get_mut(&application)
                .unwrap();
            profile.set_keycode(0, 0, if encoder { 4 } else { code });
            profile.encoder_stacks[0][0].clockwise = if encoder { code } else { 0x00A9 };
            let error = app
                .write_application_layout_export(&path, &application)
                .unwrap_err()
                .to_string();
            assert!(error.contains("Safe resource remapping"), "{error}");
            assert_eq!(std::fs::read(&path).unwrap(), b"existing export");
        }
    }
}

#[test]
fn macropad_application_import_rejects_shared_resource_ids_without_partial_changes() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("resource.entlayout");
    for code in [0x7700, 0x5700, 0x5f00, 0x7e00] {
        app.application_layout_settings_mut()
            .unwrap()
            .layouts
            .get_mut(&application)
            .unwrap()
            .set_keycode(0, 0, code);
        std::fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "format": "entropy.layout", "version": 8, "scope": "application",
                "profile": app.application_layout_settings().unwrap().layouts[&application]
            }))
            .unwrap(),
        )
        .unwrap();
        let before = serde_json::to_value(&app.app_settings).unwrap();
        let error = app
            .import_application_layout_from_path(&path, &application)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Safe resource remapping"), "{error}");
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
    }
    assert!(recorder.requests().is_empty());
}

#[test]
fn macropad_application_picker_rejects_stale_connection_and_deleted_target() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stale.entlayout");
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending_file_dialog = Some((
        crate::app::file_dialog::FileDialogAction::ExportApplicationLayout(application.clone()),
        app.connection_generation,
        rx,
    ));
    app.connection_generation += 1;
    tx.send(Some(path.clone())).unwrap();
    app.poll_file_dialog(&egui::Context::default());
    assert!(!path.exists());
    app.write_application_layout_export(&path, &application)
        .unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .remove(&application);
    let before = serde_json::to_value(&app.app_settings).unwrap();
    assert!(
        app.import_application_layout_from_path(&path, &application)
            .is_err()
    );
    assert!(
        app.import_application_layout_from_path(&path, DEFAULT_APPLICATION_LAYOUT_ID)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), before);
}

#[test]
fn macropad_default_universal_reordered_mapping_imports_encoders_losslessly_and_keeps_stacks() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let stacks = app.application_layout_settings().unwrap().layouts[DEFAULT_APPLICATION_LAYOUT_ID]
        .encoder_stacks
        .clone();
    let other = app.application_layout_settings().unwrap().layouts[&application].clone();
    let mut bundle = app.entlayout_snapshot().unwrap();
    // Historical ordinary device file remains Default-only.
    bundle.version = 7;
    bundle.application_layouts = None;
    bundle.keyboard.layout_hash = "reordered source".into();
    bundle.data.source_layout.as_mut().unwrap().keys.swap(0, 1);
    for layer in &mut bundle.data.keymap {
        layer.swap(0, 1);
    }
    for layer in &mut bundle.data.native_keymap {
        layer.swap(0, 1);
    }
    bundle.data.keymap[0][0] = 11;
    bundle.data.keymap[0][1] = 12;
    bundle.data.encoder_keymap[0][0] = 0x0104;
    bundle.data.encoder_keymap[0][1] = 0x0205;
    let mapping = app.entlayout_import_mapping(&bundle).unwrap();
    assert!(!mapping.exact_layout);
    assert_eq!(mapping.key_mapping[0], Some(1));
    assert_eq!(mapping.key_mapping[1], Some(0));
    app.apply_entlayout(&bundle).unwrap();
    let layout = app.layout.as_ref().unwrap();
    assert_eq!(layout.get_keycode(0, 0), 12);
    assert_eq!(layout.get_keycode(0, 1), 11);
    assert_eq!(layout.get_encoder_keycode(0, 0), 0x0104);
    assert_eq!(layout.get_encoder_keycode(0, 1), 0x0205);
    let settings = app.application_layout_settings().unwrap();
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].encoder_stacks,
        stacks
    );
    assert_eq!(settings.layouts[&application], other);
    let rendered = app.application_layout_rendered_copy(layout);
    assert_eq!(rendered.get_keycode(0, 0), 12);
    assert_eq!(rendered.get_encoder_keycode(0, 0), 0x0104);
    assert_eq!(rendered.get_encoder_keycode(0, 1), 0x0205);
}

#[test]
fn macropad_default_export_uses_default_storage_not_device_or_active_application() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let settings = app.application_layout_settings_mut().unwrap();
    settings.active_layout_id = application.clone();
    settings.editor_layout_id = application;
    let before = serde_json::to_value(app.application_layout_settings().unwrap()).unwrap();
    let bundle = app.entlayout_snapshot().unwrap();
    assert_eq!(
        bundle.data.keymap[0][0], 6,
        "Default export must include pending/local Default edits"
    );
    assert_eq!(bundle.data.layer_names[0], "My Default");
    assert_eq!(
        bundle.keyboard.layers, 8,
        "Default overlay must not invent device layers"
    );
    assert_eq!(bundle.data.layer_names.len(), bundle.keyboard.layers);
    assert_eq!(
        bundle.data.keymap[0][1], 4,
        "unset profile control must inherit firmware, not export 0xffff"
    );
    assert_eq!(bundle.data.encoder_keymap[0][0], 5);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("exported-default.entlayout");
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending_file_dialog = Some((
        crate::app::file_dialog::FileDialogAction::ExportEntlayout,
        app.connection_generation,
        rx,
    ));
    tx.send(Some(path.clone())).unwrap();
    app.poll_file_dialog(&egui::Context::default());
    let written: EntLayoutFile =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(written.data.keymap, bundle.data.keymap);
    assert_eq!(written.data.layer_names, bundle.data.layer_names);
    assert_eq!(
        serde_json::to_value(app.application_layout_settings().unwrap()).unwrap(),
        before
    );
}

#[test]
fn macropad_default_import_updates_rendered_default_and_preserves_application_profiles() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let profile_before =
        serde_json::to_value(&app.application_layout_settings().unwrap().layouts[&application])
            .unwrap();
    let mut bundle = app.entlayout_snapshot().unwrap();
    // Historical ordinary device file remains Default-only.
    bundle.version = 7;
    bundle.application_layouts = None;
    bundle.data.keymap[0][0] = 9;
    bundle.data.layer_names[0] = "Restored Default".into();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("default.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    let ctx = egui::Context::default();
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending_file_dialog = Some((
        crate::app::file_dialog::FileDialogAction::ImportEntlayout,
        app.connection_generation,
        rx,
    ));
    tx.send(Some(path)).unwrap();
    app.poll_file_dialog(&ctx);
    let (path, generation) = app
        .pending_entlayout_import_path
        .take()
        .expect("picker result queues import");
    assert_eq!(generation, app.connection_generation);
    let before_import = app.entlayout_snapshot().unwrap();
    app.import_entlayout_from_path(&path).unwrap();
    let backup_dir = _storage.path().join("entropy/backups");
    let backups: Vec<_> = std::fs::read_dir(&backup_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(backups.len(), 1, "import must persist its real auto-backup");
    let backup: EntLayoutFile =
        serde_json::from_slice(&std::fs::read(&backups[0]).unwrap()).unwrap();
    assert_eq!(backup.data.keymap, before_import.data.keymap);
    let persisted: AppSettings =
        serde_json::from_slice(&std::fs::read(app_settings_path()).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&persisted.application_layouts).unwrap(),
        serde_json::to_value(&app.app_settings.application_layouts).unwrap()
    );
    assert_eq!(
        read_pictogram_file(&pictogram_library_path()).unwrap(),
        app.app_settings.saved_pictograms
    );
    assert!(
        recorder
            .requests()
            .iter()
            .any(|r| r[..6] == [0x05, 0, 1, 0, 0, 9]),
        "real keymap write was not reached"
    );
    assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 9);
    let rendered = app.application_layout_rendered_copy(app.layout.as_ref().unwrap());
    assert_eq!(
        rendered.get_keycode(0, 0),
        9,
        "import is invisible while cached Default still wins"
    );
    let settings = app.application_layout_settings().unwrap();
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names[0],
        "Restored Default"
    );
    assert_eq!(
        serde_json::to_value(&settings.layouts[&application]).unwrap(),
        profile_before
    );
}

#[test]
fn macropad_import_while_application_active_preserves_profiles_and_unmapped_default_controls() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    {
        let settings = app.application_layout_settings_mut().unwrap();
        settings.active_layout_id = application.clone();
        settings.editor_layout_id = application.clone();
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .set_keycode(0, 1, 10);
    }
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.macro_texts = vec![b"macro body".to_vec()];
    app.keycode_picker.macro_names = vec!["Macro name".into()];
    app.combo_entries = vec![ComboEntry {
        keys: [4, 5, 0, 0].map(crate::keyboard::KeyBinding::Vial),
        output: 6.into(),
        layer: None,
        ..Default::default()
    }];
    app.combo_names = vec!["Combo name".into()];
    app.app_settings.saved_pictograms.push(SavedPictogram {
        origin: PictogramOrigin::Legacy,
        name: "Keep artwork".into(),
        color: [1, 2, 3],
        bitmap: vec![0x55; PICTOGRAM_BYTES],
    });
    let icons_before = serde_json::to_value(&app.app_settings.saved_pictograms).unwrap();
    let app_before =
        serde_json::to_value(&app.application_layout_settings().unwrap().layouts[&application])
            .unwrap();
    let mut bundle = app.entlayout_snapshot().unwrap();
    // Historical ordinary device file remains Default-only.
    bundle.version = 7;
    bundle.application_layouts = None;
    bundle.data.keymap[0][0] = 11;
    let mut mapping = app.entlayout_import_mapping(&bundle).unwrap();
    mapping.key_mapping[1] = None;
    app.apply_entlayout(&bundle).unwrap();
    // Exercise a partial universal mapping separately: only key 0 is imported.
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
        .unwrap()
        .set_keycode(0, 1, 12);
    app.apply_entlayout_local_state(&bundle, &mapping, true)
        .unwrap();
    let settings = app.application_layout_settings().unwrap();
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layers[0][0],
        11
    );
    assert_eq!(
        settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layers[0][1],
        12
    );
    assert_eq!(settings.active_layout_id, application);
    assert_eq!(settings.editor_layout_id, application);
    assert_eq!(
        serde_json::to_value(&settings.layouts[&application]).unwrap(),
        app_before
    );
    assert_eq!(app.keycode_picker.macro_texts, vec![b"macro body".to_vec()]);
    assert_eq!(app.keycode_picker.macro_names, vec!["Macro name"]);
    assert_eq!(app.combo_entries[0].keys, [4, 5, 0, 0].map(crate::keyboard::KeyBinding::Vial));
    assert_eq!(
        serde_json::to_value(&app.app_settings.saved_pictograms).unwrap(),
        icons_before
    );
    let persisted: AppSettings =
        serde_json::from_str(&std::fs::read_to_string(app_settings_path()).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&persisted.application_layouts).unwrap(),
        serde_json::to_value(&app.app_settings.application_layouts).unwrap()
    );
}

#[test]
fn k04_standard_layout_round_trip_does_not_touch_saved_macropad_profiles() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let mut keyboard = app.device_manager.devices()[0].clone();
    keyboard.name = "K:04".into();
    keyboard.product_id = 0x0004;
    app.device_manager.replace_devices(vec![keyboard]);
    let before = serde_json::to_value(&app.app_settings.application_layouts).unwrap();
    assert!(!app.application_layouts_supported());
    let bundle = app.entlayout_snapshot().unwrap();
    assert_eq!(bundle.keyboard.layers, 8);
    assert_eq!(bundle.data.keymap[0][0], 4);
    assert_eq!(bundle.data.layer_names[0], "Firmware 0");
    app.apply_entlayout(&bundle).unwrap();
    assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 4);
    assert_eq!(
        serde_json::to_value(&app.app_settings.application_layouts).unwrap(),
        before
    );
}

#[test]
fn macropad_menu_clicks_queue_standard_import_export_without_application_gating() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    for (label_key, expected) in [
        ("Import layout", DeferredFullLayoutAction::ImportEntlayout),
        ("Export layout", DeferredFullLayoutAction::ExportEntlayout),
    ] {
        let (mut app, _, application) = fixture();
        app.application_layout_settings_mut()
            .unwrap()
            .active_layout_id = application;
        // Force the real action to queue instead of invoking an OS file picker.
        app.deferred_device_load = DeferredDeviceLoadState::complete(8);
        app.deferred_device_load
            .set_layer_status(0, DeferredLoadStatus::NotLoaded);
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(400.0, 0.0), egui::vec2(80.0, 30.0));
        let draw = |app: &mut EntropyApp, events| {
            crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.draw_layout_device_dropdown(
                        ui,
                        &ctx,
                        crate::i18n::Language::English,
                        Some(rect),
                        true,
                        false,
                        false,
                    )
                },
            ))
        };
        draw(&mut app, vec![]);
        let output = draw(&mut app, vec![]);
        let label = crate::i18n::tr_catalog(crate::i18n::Language::English, label_key);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("menu label missing: {label}"));
        for pressed in [true, false] {
            draw(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(app.deferred_full_layout_action, Some(expected));
    }
}

#[test]
fn reviewed_macro_slot_overflow_rejected_on_import_and_export() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.macro_texts = vec![b"a".to_vec(), b"b".to_vec()];
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("overflow.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
    std::fs::write(&path, b"keep").unwrap();
    app.write_entlayout_export(&path);
    assert_eq!(std::fs::read(path).unwrap(), b"keep");
}

#[test]
fn reviewed_macro_capacity_counts_terminators_before_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.keycode_picker.macro_count = 2;
    app.keycode_picker.macro_texts = vec![b"abc".to_vec(), b"de".to_vec()];
    recorder.respond_as_legacy(|request| {
        if request[0] == 0x0d {
            let mut r = [0; 32];
            r[2] = 6;
            Some(Ok(r))
        } else {
            None
        }
    });
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("overflow.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(!storage.path().join("entropy/backups").exists());
    assert!(recorder.requests().iter().all(|r| r[0] == 0x0d));
    std::fs::write(&path, b"keep").unwrap();
    app.write_entlayout_export(&path);
    assert_eq!(std::fs::read(path).unwrap(), b"keep");
}

#[test]
fn sm62_eager_import_success_and_noop_finalize_readiness() {
    for nondefault in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, application) = fixture_for(true);
        app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
        let selected = if nondefault { application } else { DEFAULT_APPLICATION_LAYOUT_ID.into() };
        app.application_layout_settings_mut().unwrap().editor_layout_id = selected.clone();
        let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.data.keymap[0][0] = 42;
        let mut keys = std::collections::BTreeMap::new();
        recorder.respond_as_legacy(move |request| {
            let mut response = [0; 32];
            match request[0] {
                0x05 => {
                    keys.insert((request[1], request[2], request[3]), [request[4], request[5]]);
                    Some(Ok(response))
                }
                0x04 => {
                    response[4..6].copy_from_slice(keys.get(&(request[1], request[2], request[3])).unwrap());
                    Some(Ok(response))
                }
                _ => None,
            }
        });
        let path = storage.path().join("ready.entlayout");
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        app.import_entlayout_from_path(&path).unwrap();
        assert!(app.selected_layer_data_ready(), "verified eager import left layer blocked");
        assert!(app.deferred_device_load.all_layers_ready());
        assert!(!app.deferred_device_load.has_unconfirmed_import_data());
        let writes = recorder.requests().iter().filter(|r| r[0] == 0x05).count();
        assert!(writes > 0);
        app.import_entlayout_from_path(&path).unwrap();
        assert_eq!(recorder.requests().iter().filter(|r| r[0] == 0x05).count(), writes);
        assert!(app.selected_layer_data_ready());
        assert_eq!(app.application_layout_settings().unwrap().editor_layout_id, selected);
    }
}

#[test]
fn sm62_eager_import_failed_get_and_mismatch_remain_fail_closed() {
    for mismatch in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture_for(true);
        app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
        let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
        bundle.data.keymap[0][0] = 42;
        recorder.respond_as_legacy(move |request| match request[0] {
            0x05 => Some(Ok([0; 32])),
            0x04 if mismatch => Some(Ok([0; 32])),
            0x04 => Some(Err("injected accepted SET / failed GET".into())),
            _ => None,
        });
        save_app_settings(&app.app_settings);
        let before = std::fs::read(app_settings_path()).unwrap();
        let profiles = serde_json::to_value(&app.app_settings).unwrap();
        let path = storage.path().join("failed.entlayout");
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err());
        assert!(recorder.requests().iter().any(|r| r[0] == 0x05));
        assert!(!app.selected_layer_data_ready());
        assert!(app.deferred_device_load.import_layer_unconfirmed(0));
        assert_eq!(std::fs::read(app_settings_path()).unwrap(), before);
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), profiles);
        let export = storage.path().join("preserved.entlayout");
        std::fs::write(&export, b"keep").unwrap();
        app.write_entlayout_export(&export);
        assert_eq!(std::fs::read(export).unwrap(), b"keep");
    }
}

// Exercise the ordinary menu/picker/queued import, not a direct importer call.
#[test]
fn sm62_eager_failed_import_lifecycle_requires_reconnect_without_fake_retry() {
    for macros in [false, true] {
        for mismatch in [false, true] {
            for nondefault in [false, true] {
                let storage = crate::app::app_storage::ScopedTempConfig::new();
                let (mut app, recorder, application) = fixture_for(true);
                app.app_settings.language = crate::i18n::Language::English;
                app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
                let selected = if nondefault { application } else { DEFAULT_APPLICATION_LAYOUT_ID.into() };
                app.application_layout_settings_mut().unwrap().editor_layout_id = selected.clone();
                if macros {
                    app.keycode_picker.macro_count = 1;
                    app.keycode_picker.supports_macro = true;
                    app.keycode_picker.macro_texts = vec![b"old".to_vec()];
                }
                let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
                if macros { bundle.data.macros.bytecode_base64 = vec![BASE64_STANDARD.encode(b"new")]; }
                else { bundle.data.keymap[0][0] = 42; }
                let path = storage.path().join("failed-lifecycle.entlayout");
                write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
                let accepted = std::sync::Arc::new(std::sync::Mutex::new((Vec::new(), Vec::new())));
                let device_storage = accepted.clone();
                recorder.respond_as_legacy(move |request| match request[0] {
                    0x05 => {
                        device_storage.lock().unwrap().0.extend_from_slice(&request[4..6]);
                        Some(Ok([0; 32]))
                    }
                    0x0f => {
                        let len = request[3] as usize;
                        device_storage.lock().unwrap().1.extend_from_slice(&request[4..4+len]);
                        Some(Ok([0; 32]))
                    }
                    0x04 | 0x0e if mismatch => Some(Ok([0; 32])),
                    0x04 | 0x0e => Some(Err("injected accepted SET / failed GET".into())),
                    0x0d => { let mut reply = [0;32]; reply[2] = 8; Some(Ok(reply)) },
                    _ => None,
                });
                let ctx = egui::Context::default();
                let draw_menu = |app: &mut EntropyApp, events| crate::app::discard_texture_deltas(ctx.run_ui(
                    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0,900.0))), events, ..Default::default() },
                    |ui| app.draw_layout_device_dropdown(ui, &ctx, crate::i18n::Language::English,
                        Some(egui::Rect::from_min_size(egui::pos2(400.0,0.0),egui::vec2(80.0,30.0))), true,false,false)));
                let click = |app: &mut EntropyApp, label: &str| {
                    let _ = draw_menu(app, vec![]);
                    let output = draw_menu(app, vec![]);
                    let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos + text.galley.size()*0.5),
                        _ => None,
                    }).unwrap_or_else(|| panic!("missing menu item {label}"));
                    for pressed in [true,false] {
                        let _ = draw_menu(app, vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton {
                            pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
                    }
                };
                // Initialize the production runtime/catalog before measuring import changes.
                app.tick_layout_import_lifecycle_for_test(&ctx, 0.0);
                app.application_layout_settings_mut().unwrap().editor_layout_id = selected.clone();
                let _ = draw_menu(&mut app, vec![]);
                let _ = draw_menu(&mut app, vec![]);
                save_app_settings(&app.app_settings);
                let persisted = std::fs::read(app_settings_path()).unwrap();
                let profiles = app.application_layout_settings().unwrap().layouts.clone();
                crate::app::file_dialog::set_test_dialog_result(Some(path));
                click(&mut app, "Import layout");
                assert!(app.pending_file_dialog.is_some());
                app.poll_file_dialog(&ctx);
                assert!(app.import_pending());
                app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
                app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
                drain_pending_layout_import(&mut app, &ctx, 1.2);
                assert!(!app.import_pending());
                // Latest upstream exposes terminal import failures in a report,
                // not status text alone. Retain that UI contract while continuing
                // to exercise the uncertain-cache recovery gates after dismissal.
                assert!(app.import_report_open);
                assert_eq!(app.import_report_body, app.status_msg);
                assert!(app.status_msg.contains("failed"), "{}", app.status_msg);
                app.import_report_open = false;
                let writes = recorder.requests().iter().filter(|r| matches!(r[0],0x05|0x0f)).count();
                assert!(
                    writes > 0,
                    "must fail after an accepted SET (macros={macros}, mismatch={mismatch}, nondefault={nondefault}): {}",
                    app.status_msg
                );
                let accepted_bytes = accepted.lock().unwrap().clone();
                if macros {
                    assert!(accepted_bytes.1.starts_with(b"new\0"), "macro SET was not accepted: {accepted_bytes:?}");
                    assert!(app.deferred_device_load.import_section_unconfirmed(DeferredLoadSection::Macros));
                    assert_eq!(app.keycode_picker.macro_texts, vec![b"old".to_vec()]);
                } else {
                    assert!(accepted_bytes.0.starts_with(&[0,42]), "key SET was not accepted: {accepted_bytes:?}");
                    assert!(app.deferred_device_load.import_layer_unconfirmed(0));
                }
                assert!(app.deferred_device_load.has_unconfirmed_import_data());
                assert_eq!(app.application_layout_settings().unwrap().layouts, profiles);
                assert_eq!(std::fs::read(app_settings_path()).unwrap(), persisted);
                // Ordinary repaint/ticks must terminate visibly, never fake readiness or retry SET.
                for frame in 2..5 { app.tick_layout_import_lifecycle_for_test(&ctx, frame as f64); }
                assert!(!app.selected_layer_data_ready(), "uncertain resource must not expose a stale editor");
                for language in [crate::i18n::Language::English, crate::i18n::Language::Russian] {
                    app.app_settings.language = language;
                    let output = crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput::default(), |ui| app.draw_deferred_keyboard_overlay(ui)));
                    let text = output.shapes.iter().filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()), _ => None,
                    }).collect::<Vec<_>>().join("\n");
                    let instruction = if language == crate::i18n::Language::English { "Disconnect and reconnect" } else { "Отключите и снова подключите" };
                    assert!(text.contains(instruction), "endless loading instead of actionable terminal error: {text}");
                    assert!(!text.contains(crate::i18n::tr_catalog(language,"connection.loading_layer_data")));
                    assert!(!text.contains(crate::i18n::tr_catalog(language,"connection.retry_device_data")), "no read context: Retry would be fake");
                    app.settings_tab = if macros { SettingsTab::Macros } else { SettingsTab::LayoutImageExport };
                    let output = crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput::default(), |ui| {
                        assert!(app.draw_deferred_settings_gate(ui, ui.max_rect()));
                    }));
                    let settings_text = output.shapes.iter().filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()), _ => None,
                    }).collect::<Vec<_>>().join("\n");
                    assert!(settings_text.contains(instruction), "settings also need a terminal error: {settings_text}");
                    assert!(!settings_text.contains(crate::i18n::tr_catalog(language,"connection.retry_device_data")));
                }
                app.app_settings.language = crate::i18n::Language::English;
                app.request_image_export_after_full_load();
                assert!(!app.deferred_full_layout_action_pending());
                // An already-admitted action must also terminate if uncertainty appears later.
                app.deferred_full_layout_action = Some(DeferredFullLayoutAction::ExportEntlayout);
                app.tick_layout_import_lifecycle_for_test(&ctx, 5.0);
                assert!(!app.deferred_full_layout_action_pending());
                for label in ["Export layout", "Import layout"] {
                    click(&mut app, label);
                    app.tick_layout_import_lifecycle_for_test(&ctx, 5.0);
                    assert!(!app.deferred_full_layout_action_pending(), "new explicit action hangs with no read context");
                    assert!(app.pending_file_dialog.is_none());
                    assert!(!app.import_pending());
                    assert!(app.status_msg.contains("Disconnect and reconnect"), "{}",app.status_msg);
                }
                let export = storage.path().join("preserve.entlayout");
                std::fs::write(&export,b"keep").unwrap();
                app.write_entlayout_export(&export);
                assert_eq!(std::fs::read(export).unwrap(),b"keep");
                assert_eq!(recorder.requests().iter().filter(|r| matches!(r[0],0x05|0x0f)).count(),writes);
                assert!(app.deferred_device_load.has_unconfirmed_import_data());
                assert_eq!(app.application_layout_settings().unwrap().editor_layout_id,selected);
                assert_eq!(app.application_layout_settings().unwrap().layouts,profiles);
                assert_eq!(std::fs::read(app_settings_path()).unwrap(),persisted);
            }
        }
    }
}

#[test]
fn sm62_eager_import_publication_confirms_only_affected_caches() {
    let mut state = DeferredDeviceLoadState::complete(16);
    state.set_layer_status(3, DeferredLoadStatus::Failed("unrelated failure".into()));
    state.mark_import_layer_unconfirmed(0);
    state.mark_import_section_unconfirmed(DeferredLoadSection::Macros);
    state.confirm_import_publication();
    assert_eq!(state.layer_status(0), DeferredLoadStatus::Loaded);
    assert_eq!(state.section_status(DeferredLoadSection::Macros), DeferredLoadStatus::Loaded);
    assert_eq!(state.layer_status(3), DeferredLoadStatus::Failed("unrelated failure".into()));
    assert!(!state.has_unconfirmed_import_data());
}

#[test]
fn host_p1_02_partial_keymap_import_refuses_stale_export() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture_for(true);
    app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
    let mut bundle = app.entlayout_snapshot_with_profiles(None).unwrap();
    bundle.data.keymap[0][0] = 42;
    recorder.respond_as_legacy(|request| {
        matches!(request[0], 0x04 | 0x05).then_some(Ok([0; 32]))
    });
    let before = serde_json::to_vec(&app.app_settings).unwrap();
    let path = storage.path().join("partial-keymap.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().iter().any(|request| request[0] == 0x05));
    assert_eq!(serde_json::to_vec(&app.app_settings).unwrap(), before);
    let export = storage.path().join("preserve.entlayout");
    std::fs::write(&export, b"keep existing backup").unwrap();
    app.write_entlayout_export(&export);
    assert_eq!(std::fs::read(export).unwrap(), b"keep existing backup");
    assert!(!app.deferred_full_layout_action_ready(DeferredFullLayoutAction::ExportEntlayout));
}

#[test]
fn host_p1_02_accepted_macro_set_failed_get_export_recovery() {
    for sm62 in [true, false] { exercise_uncertain_macro_import(sm62, 1, false); }
}

#[test]
fn host_p1_02_macro_mismatch_corrective_equal_cache_import() {
    for sm62 in [true, false] { exercise_uncertain_macro_import(sm62, 2, true); }
}

#[test]
fn host_p1_02_macro_success_and_confirmed_equality_controls() {
    for sm62 in [true, false] { exercise_uncertain_macro_import(sm62, 0, false); }
}

fn exercise_uncertain_macro_import(sm62: bool, fault: u8, corrective: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture_for(sm62);
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.supports_macro = true;
    app.keycode_picker.macro_texts = vec![b"old".to_vec()];
    app.keycode_picker.macro_names = vec!["Keep draft metadata".into()];
    app.deferred_device_load = DeferredDeviceLoadState::staged(DeferredDeviceLoadContext { supports_universal_numero: false,
        json: std::sync::Arc::new(serde_json::json!({})),
        supported_qmk_settings: std::sync::Arc::new(vec![]),
        definition_fingerprint: 42, layer_count: app.layer_count,
        rows: if sm62 {10} else {5}, cols: if sm62 {7} else {3},
        encoder_count: if sm62 {0} else {1}, macro_count: 1,
        macro_memory_bytes: Some(16), tap_dance_count: 0, combo_count: 0,
        key_override_count: 0, alt_repeat_count: 0, modules_supported: false,
        touchpad_supported: false, bluetooth_supported: false, layer_leds_supported: false,
        rgb_supported: false, lighting_mode: None, supports_rmk_native_key_actions: false,
        supports_universal_symbols: false, supports_universal_russian_letters: false, supports_extended_russian_letters: false,
        supports_rmk_native_combo_output: false, supports_rmk_native_tap_dance_actions: false,
        supports_rmk_combo_layers: false,
    });
    for layer in 0..app.layer_count {
        app.deferred_device_load.set_layer_status(layer, DeferredLoadStatus::Loaded);
    }
    app.deferred_device_load.set_section_status(DeferredLoadSection::Macros, DeferredLoadStatus::Loaded);
    let original = app.entlayout_snapshot_with_profiles(None).unwrap();
    let mut bundle = original.clone();
    // Avoid unrelated keymap changes: this case isolates the shared macro boundary.
    bundle.data.keymap = app.layout.as_ref().unwrap().layers.iter()
        .map(|l| l.iter().map(|b| b.vial_keycode()).collect()).collect();
    bundle.data.encoder_keymap = app.layout.as_ref().unwrap().encoder_layers.clone();
    bundle.data.macros.bytecode_base64 = vec![BASE64_STANDARD.encode(b"changed")];
    let memory = std::sync::Arc::new(std::sync::Mutex::new(b"old\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec()));
    let firmware = memory.clone();
    let mut pending_fault = false;
    let mut fault_used = false;
    let mut keys = std::collections::BTreeMap::new();
    recorder.respond_as_legacy(move |request| {
        let mut response = [0; 32];
        match request[0] {
            0x05 => {
                keys.insert((request[1], request[2], request[3]), [request[4], request[5]]);
                Some(Ok(response))
            }
            0x04 => {
                response[4..6].copy_from_slice(keys.get(&(request[1], request[2], request[3])).unwrap_or(&[0, 4]));
                Some(Ok(response))
            }
            0x0d => { response[2] = 16; Some(Ok(response)) }
            0x0f => {
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                firmware.lock().unwrap()[offset..offset+len].copy_from_slice(&request[4..4+len]);
                pending_fault = !fault_used;
                Some(Ok(response))
            }
            0x0e => {
                if pending_fault && fault != 0 {
                    pending_fault = false; fault_used = true;
                    if fault == 1 { return Some(Err("injected accepted SET then GET failure".into())); }
                    response[4] = b'x'; return Some(Ok(response));
                }
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                response[4..4+len].copy_from_slice(&firmware.lock().unwrap()[offset..offset+len]);
                Some(Ok(response))
            }
            _ => None,
        }
    });
    save_app_settings(&app.app_settings);
    let settings_bytes = std::fs::read(app_settings_path()).unwrap();
    let settings = serde_json::to_value(&app.app_settings).unwrap();
    let path = storage.path().join("uncertain.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    let result = app.import_entlayout_from_path(&path);
    assert_eq!(&memory.lock().unwrap()[..8], b"changed\0", "{result:?}");
    let requests = recorder.requests();
    assert_eq!(requests.iter().filter(|r| r[0] == 0x0f).count(), 1);
    assert_eq!(requests.iter().filter(|r| r[0] == 0x0e).count(), 1, "no hidden read retries");
    if fault == 0 {
        result.unwrap();
        // Existing successful import invalidates staged layers/resources; verify
        // equality only against a freshly read confirmed macro cache below.
    } else {
        let error = result.unwrap_err();
        assert!(error.to_string().contains(if fault == 1 {"failed to read macro buffer"} else {"mismatch"}), "{error:#}");
        assert_eq!(std::fs::read(app_settings_path()).unwrap(), settings_bytes);
        assert_eq!(serde_json::to_value(&app.app_settings).unwrap(), settings);
        assert_eq!(app.keycode_picker.macro_texts, vec![b"old".to_vec()]);
        assert_eq!(app.keycode_picker.macro_names, vec!["Keep draft metadata"]);
        let export = storage.path().join("must-not-export-stale.entlayout");
        std::fs::write(&export, b"keep destination").unwrap();
        // Explicit writers may recover by GET. The unattended snapshot must
        // refuse stale bytes; exercise ordinary recovery through the queue below.
        assert!(app.entlayout_snapshot().is_none(), "unconfirmed macro bytes entered a portable snapshot");
        assert_eq!(std::fs::read(&export).unwrap(), b"keep destination", "ordinary export published stale confirmed macro bytes");
        assert!(!app.deferred_full_layout_action_ready(DeferredFullLayoutAction::ExportEntlayout));
        if corrective {
            let mut correction = bundle.clone();
            correction.data.macros = original.data.macros;
            write_entlayout_file(&path, &correction, app.app_settings.language).unwrap();
            app.import_entlayout_from_path(&path).unwrap();
            assert_eq!(&memory.lock().unwrap()[..4], b"old\0", "stale equality suppressed corrective SET");
        }
    }
    // Real ordinary export lifecycle must obtain a fresh physical GET, then
    // export the physical bytes, without reconnect or manually repairing caches.
    // The import invalidates layers too on success: healthy layer reads return 0.
    let export = storage.path().join("recovered.entlayout");
    crate::app::file_dialog::set_test_dialog_result(Some(export.clone()));
    let before_gets = recorder.requests().iter().filter(|r| r[0] == 0x0e).count();
    app.request_entlayout_export_after_full_load();
    let ctx = egui::Context::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !export.exists() && std::time::Instant::now() < deadline {
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
        app.poll_file_dialog(&ctx);
        std::thread::yield_now();
    }
    assert!(export.exists(), "ordinary recovery export stalled: {} {:?}", app.status_msg, app.entlayout_export_gaps());
    let recovered: EntLayoutFile = serde_json::from_slice(&std::fs::read(export).unwrap()).unwrap();
    let expected = if corrective {b"old".to_vec()} else {b"changed".to_vec()};
    assert_eq!(entmacro_bytecode(&recovered.data.macros).unwrap(), vec![expected]);
    assert!(recorder.requests().iter().filter(|r| r[0] == 0x0e).count() > before_gets);
    // Confirmed equality is allowed to suppress a redundant mutation.
    let writes = recorder.requests().iter().filter(|r| r[0] == 0x0f).count();
    write_entlayout_file(&path, &recovered, app.app_settings.language).unwrap();
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(recorder.requests().iter().filter(|r| r[0] == 0x0f).count(), writes);
}

#[test]
fn reviewed_changed_macro_upload_requires_readback() {
    changed_macro_upload_requires_readback(0);
}

#[test]
fn dirty_or_attempted_editor_macro_draft_is_not_confirmed_equal_data() {
    for draft_state in [1, 2] {
        changed_macro_upload_requires_readback(draft_state);
    }
}

#[test]
fn public_macro_export_recovers_physical_bytes_or_preserves_destination() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.macro_texts = vec![b"stale".to_vec()];
    app.deferred_device_load.set_section_status(DeferredLoadSection::Macros, DeferredLoadStatus::Failed("unconfirmed prior write".into()));
    let healthy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reply_healthy = healthy.clone();
    recorder.respond_as_legacy(move |request| {
        let mut response = [0u8; 32];
        match request[0] {
            0x0d => response[2] = 16,
            0x0e => {
                if !reply_healthy.load(std::sync::atomic::Ordering::SeqCst) {
                    return Some(Err("injected recovery GET failure".into()));
                }
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                let bytes = b"physical\0\0\0\0\0\0\0\0";
                response[4..4+len].copy_from_slice(&bytes[offset..offset+len]);
            }
            _ => return None,
        }
        Some(Ok(response))
    });
    let destination = storage.path().join("public-macro-recovery.entlayout");
    std::fs::write(&destination, b"keep destination").unwrap();
    app.write_entlayout_export(&destination);
    assert_eq!(std::fs::read(&destination).unwrap(), b"keep destination");
    assert!(app.entlayout_snapshot().is_none());
    healthy.store(true, std::sync::atomic::Ordering::SeqCst);
    app.write_entlayout_export(&destination);
    let exported: EntLayoutFile = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(entmacro_bytecode(&exported.data.macros).unwrap(), vec![b"physical".to_vec()]);
    assert!(!recorder.requests().iter().any(|request| request[0] == 0x0f));
}

fn changed_macro_upload_requires_readback(draft_state: u8) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.supports_macro = true;
    app.keycode_picker.macro_texts = vec![b"old".to_vec()];
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.macros.bytecode_base64 = vec![BASE64_STANDARD.encode(b"changed")];
    bundle.data.keymap = app
        .layout
        .as_ref()
        .unwrap()
        .layers
        .iter()
        .map(|l| l.iter().map(|b| b.vial_keycode()).collect())
        .collect();
    let mut physical = vec![0u8; 64];
    physical[..4].copy_from_slice(b"old\0");
    let memory = std::sync::Arc::new(std::sync::Mutex::new(physical));
    let firmware = memory.clone();
    recorder.respond_as_legacy(move |request| {
        let mut response = [0; 32];
        match request[0] {
            0x0d => {
                response[2] = 64;
                Some(Ok(response))
            }
            0x0f => {
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                firmware.lock().unwrap()[offset..offset + len]
                    .copy_from_slice(&request[4..4 + len]);
                Some(Ok(response))
            }
            0x0e => {
                let offset = u16::from_be_bytes([request[1], request[2]]) as usize;
                let len = request[3] as usize;
                response[4..4 + len]
                    .copy_from_slice(&firmware.lock().unwrap()[offset..offset + len]);
                Some(Ok(response))
            }
            _ => None,
        }
    });
    let path = storage.path().join("changed.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    if draft_state != 0 {
        app.keycode_picker.macro_texts = vec![b"changed".to_vec()];
        app.deferred_device_load.set_section_status(DeferredLoadSection::Macros, DeferredLoadStatus::Loaded);
        if draft_state == 1 {
            app.keycode_picker.mark_macros_dirty();
        } else {
            app.keycode_picker.macros_dirty = false;
            app.keycode_picker.macro_attempted_revision = Some(app.keycode_picker.macro_edit_revision);
        }
    }
    app.import_entlayout_from_path(&path).unwrap();
    assert_eq!(&memory.lock().unwrap()[..8], b"changed\0");
    assert!(recorder.requests().iter().any(|r| r[0] == 0x0f));
    assert!(
        recorder.requests().iter().any(|r| r[0] == 0x0e),
        "upload was never read back"
    );
    let exported: EntLayoutFile = serde_json::from_str(&app.entlayout_export_json().unwrap().unwrap()).unwrap();
    assert_eq!(entmacro_bytecode(&exported.data.macros).unwrap(), vec![b"changed".to_vec()]);
}

#[test]
fn reviewed_source_dependencies_checked_in_firmware_and_shared_resources() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry::default()];
    app.keycode_picker.macro_texts.clear();
    app.keycode_picker.macro_names.clear();
    assert!(
        app.validate_entlayout_file(&app.entlayout_snapshot().unwrap())
            .is_ok()
    );
    for variant in 0..4 {
        let mut bundle = app.entlayout_snapshot().unwrap();
        match variant {
            0 => bundle.data.tap_dance.entries[0].on_tap = 0x7700,
            1 => bundle.data.keymap[0][0] = 0x7700,
            2 => bundle.data.keymap[0][0] = 0x7eff,
            _ => bundle.data.encoder_keymap[0][0] = 0x7eff,
        }
        assert!(
            app.validate_entlayout_file(&bundle).is_err(),
            "accepted variant {variant}"
        );
    }
}

#[test]
fn reviewed_merged_application_identity_uses_runtime_normalization() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (app, _, application) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    let profiles = bundle.application_layouts.as_mut().unwrap();
    let mut duplicate = profiles[&application].clone();
    duplicate.id = "duplicate".into();
    duplicate.title_contains = " WINDOW ".into();
    profiles.get_mut(&application).unwrap().title_contains = "window".into();
    profiles.insert(duplicate.id.clone(), duplicate);
    assert!(app.validate_entlayout_file(&bundle).is_err());
}

#[test]
fn reviewed_each_sidecar_failure_prevents_publication_and_preserves_reload() {
    for variant in 0..6 {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        let paths = [
            macro_metadata_path(&app.current_device_name),
            combo_names_path(&app.current_device_name),
            combo_colors_path(&app.current_device_name),
            tap_dance_names_path(&app.current_device_name),
            key_override_names_path(&app.current_device_name),
            alt_repeat_names_path(&app.current_device_name),
        ];
        save_app_settings(&app.app_settings);
        let before = std::fs::read(app_settings_path()).unwrap();
        for (index, path) in paths.iter().enumerate() {
            if index == variant {
                std::fs::create_dir_all(path).unwrap();
            } else {
                std::fs::write(path, b"[]").unwrap();
            }
        }
        let path = storage.path().join("sidecars.entlayout");
        let bundle = app.entlayout_snapshot().unwrap();
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        assert!(
            app.import_entlayout_from_path(&path).is_err(),
            "sidecar {variant} silently lost"
        );
        assert!(
            recorder.requests().iter().all(|r| r[0] == 0x0d),
            "{:?}",
            recorder.requests()
        );
        assert_eq!(std::fs::read(app_settings_path()).unwrap(), before);
        for (index, path) in paths.iter().enumerate() {
            if index != variant {
                assert_eq!(std::fs::read(path).unwrap(), b"[]");
            }
        }
        assert_eq!(
            serde_json::to_value(load_app_settings()).unwrap(),
            serde_json::from_slice::<serde_json::Value>(&before).unwrap()
        );
    }
}

#[test]
fn reviewed_unified_export_excludes_global_text_expansion() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.app_settings.text_expander_app_blacklist = "private-global-app".into();
    let exported = app.entlayout_export_json().unwrap().unwrap();
    assert!(!exported.contains("private-global-app"));
}

#[test]
fn reviewed_category_definitions_round_trip_without_rebinding_target_category() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut source, _, application) = fixture();
    let category = source
        .application_layout_settings_mut()
        .unwrap()
        .create_category("Source category")
        .unwrap();
    source
        .application_layout_settings_mut()
        .unwrap()
        .set_layout_category_id(&application, &category);
    let path = storage.path().join("category.entlayout");
    source.write_entlayout_export(&path);
    let (mut target, _, _) = fixture();
    let unrelated = target
        .application_layout_settings_mut()
        .unwrap()
        .create_category("Unrelated category")
        .unwrap();
    assert_eq!(category, unrelated);
    target.import_entlayout_from_path(&path).unwrap();
    let reloaded = load_app_settings();
    let settings = &reloaded.application_layouts[&target.application_layout_device_key().unwrap()];
    let imported = settings.category_id_for_layout(&settings.layouts[&application]);
    assert_ne!(imported, unrelated);
    assert_eq!(settings.category_names[&imported], "Source category");
    assert_eq!(settings.category_names[&unrelated], "Unrelated category");
}

#[test]
fn reviewed_native_resource_dependencies_cannot_bypass_source_limits() {
    use rmk_types::action::{Action, KeyAction};
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (app, _, _) = fixture();
    for action in [
        KeyAction::Single(Action::TriggerMacro(0)),
        KeyAction::Morse(0),
        KeyAction::Single(Action::LayerOn(15)),
    ] {
        let mut bundle = app.entlayout_snapshot().unwrap();
        bundle.data.native_keymap[0][0] = encode_native_key_action(action);
        assert!(
            app.validate_entlayout_file(&bundle).is_err(),
            "accepted native {action:?}"
        );
    }
}

#[test]
fn reviewed_sidecars_reload_every_shared_metadata_field() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry::default()];
    app.combo_entries = vec![ComboEntry::default()];
    app.key_override_entries = vec![KeyOverrideEntry::default()];
    app.alt_repeat_entries = vec![AltRepeatKeyEntry::default()];
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.macros.names = vec!["macro name".into()];
    bundle.data.macros.descriptions = vec!["macro description".into()];
    bundle.data.combos.names = vec!["combo name".into()];
    bundle.data.combos.colors = vec![0x123456];
    bundle.data.tap_dance.names = vec!["tap name".into()];
    bundle.data.key_overrides.names = vec!["override name".into()];
    bundle.data.alt_repeat.names = vec!["repeat name".into()];
    let path = storage.path().join("metadata.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.import_entlayout_from_path(&path).unwrap();
    let name = &app.current_device_name;
    assert_eq!(load_macro_metadata(name).names, vec!["macro name"]);
    assert_eq!(
        load_macro_metadata(name).descriptions,
        vec!["macro description"]
    );
    assert_eq!(load_combo_names(name), vec!["combo name"]);
    assert_eq!(load_combo_colors(name), vec![0x123456]);
    assert_eq!(load_tap_dance_names(name), vec!["tap name"]);
    assert_eq!(load_key_override_names(name), vec!["override name"]);
    assert_eq!(load_alt_repeat_names(name), vec!["repeat name"]);
}

#[test]
fn reviewed_sidecars_rollback_on_hardware_failure() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let paths = [
        macro_metadata_path(&app.current_device_name),
        combo_names_path(&app.current_device_name),
        combo_colors_path(&app.current_device_name),
        tap_dance_names_path(&app.current_device_name),
        key_override_names_path(&app.current_device_name),
        alt_repeat_names_path(&app.current_device_name),
    ];
    for path in &paths {
        std::fs::write(path, b"[]").unwrap();
    }
    save_app_settings(&app.app_settings);
    let before = std::fs::read(app_settings_path()).unwrap();
    let bundle = app.entlayout_snapshot().unwrap();
    let path = storage.path().join("failure.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    recorder.respond_as_legacy(|request| {
        if request[0] == 0x05 {
            Some(Err("injected transfer failure".into()))
        } else {
            None
        }
    });
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert_eq!(std::fs::read(app_settings_path()).unwrap(), before);
    for path in &paths {
        assert_eq!(std::fs::read(path).unwrap(), b"[]");
    }
}

#[test]
fn reviewed_duplicate_and_missing_category_definitions_rejected_before_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, application) = fixture();
    let category = app
        .application_layout_settings_mut()
        .unwrap()
        .create_category("Category")
        .unwrap();
    app.application_layout_settings_mut()
        .unwrap()
        .set_layout_category_id(&application, &category);
    let original = app.entlayout_snapshot().unwrap();
    for variant in 0..3 {
        let mut bundle = original.clone();
        match variant {
            0 => bundle
                .application_categories
                .push(bundle.application_categories[0].clone()),
            1 => bundle.application_categories.clear(),
            _ => bundle.application_categories[0].1.clear(),
        }
        let path = storage.path().join("category-invalid.entlayout");
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        assert!(app.import_entlayout_from_path(&path).is_err());
        assert!(recorder.requests().is_empty());
        assert!(!storage.path().join("entropy/backups").exists());
    }
}

#[test]
fn reviewed_sidecar_partial_persist_failure_rolls_back_existing_and_new_files() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let existing = storage.path().join("existing.json");
    let new = storage.path().join("new.json");
    let blocked = storage.path().join("blocked.json");
    std::fs::write(&existing, b"[\"original\"]").unwrap();
    {
        let mut sidecars = EntLayoutSidecars::default();
        for path in [&existing, &new, &blocked] {
            sidecars.stage(path.clone(), &vec!["imported"]).unwrap();
        }
        // Fail a late rename after earlier entries have already been committed.
        std::fs::create_dir(&blocked).unwrap();
        assert!(sidecars.persist().is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"[\"imported\"]");
    }
    assert_eq!(std::fs::read(&existing).unwrap(), b"[\"original\"]");
    assert!(!new.exists());
    assert!(blocked.is_dir());
}

#[test]
fn reviewed_final_merged_rules_check_alias_overlap_for_existing_ids() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, application) = fixture();
    let other = app
        .application_layout_settings_mut()
        .unwrap()
        .create_for_application(&DetectedApplication {
            executable: "other-app".into(),
            display_name: "Other".into(),
            ..Default::default()
        });
    app.application_layout_settings_mut()
        .unwrap()
        .layouts
        .get_mut(&other)
        .unwrap()
        .application_identities = vec!["entropy".into()];
    let mut bundle = app.entlayout_snapshot().unwrap();
    // Other is not imported, but remains part of the resulting device set.
    bundle.application_layouts.as_mut().unwrap().remove(&other);
    assert!(
        bundle
            .application_layouts
            .as_ref()
            .unwrap()
            .contains_key(&application)
    );
    assert!(app.validate_entlayout_file(&bundle).is_err());
}

#[test]
fn ordinary_layout_import_waits_for_unlock_and_cancel_discards_it() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.vial_unlocked = Some(false);
    let ctx = egui::Context::default();
    app.begin_entlayout_import(_storage.path().join("not-read-before-unlock.entlayout"));
    assert!(app.unlock_open);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
    assert!(app.pending_entlayout_import_path.is_some());
    assert!(recorder.requests().is_empty());
    app.dismiss_vial_unlock_preflight();
    assert!(app.pending_entlayout_import_path.is_none());
    app.finish_vial_unlock_start(true, vec![]);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.2);
    assert!(recorder.requests().is_empty());
}

#[test]
fn ordinary_layout_import_refuses_locked_direct_call_before_backup_or_writes() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.version = 7;
    bundle.application_layouts = None;
    let path = storage.path().join("locked.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.vial_unlocked = Some(false);
    assert!(app.import_entlayout_from_path(&path).is_err());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn ordinary_layout_import_restores_macro_and_tap_dance_after_unlock() {
    ordinary_macro_restore(true);
}

#[test]
fn ordinary_layout_import_reports_silently_ignored_macro_write() {
    ordinary_macro_restore(false);
}

fn ordinary_macro_restore(accept_write: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    // An ordinary v7 document, with a Tap Dance that invokes macro 0.
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.supports_macro = true;
    app.keycode_picker.macro_texts = vec![b"restored".to_vec()];
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry::default()];
    app.keycode_picker.supports_tap_dance = true;
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.version = 7;
    bundle.application_layouts = None;
    bundle.data.tap_dance.entries[0].on_tap = 0x7700;
    // Keep an equal cache in the success case to model EEPROM reset after reflash.
    if !accept_write {
        app.keycode_picker.macro_texts = vec![b"old".to_vec()];
    } else {
        // Reflash/reset invalidates physical confirmation, even if an editor
        // buffer still equals the imported file. Force the real GET boundary.
        app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
        app.deferred_device_load.mark_import_section_unconfirmed(DeferredLoadSection::Macros);
    }
    let memory = std::sync::Arc::new(std::sync::Mutex::new(vec![0u8; 64]));
    let firmware = memory.clone();
    let mut keys = std::collections::BTreeMap::new();
    let mut tap_dance = [0u8; 10];
    recorder.respond_as_legacy(move |r| {
        let mut response = [0; 32];
        match r[0] {
            0x05 => {
                keys.insert((r[1], r[2], r[3]), [r[4], r[5]]);
                Some(Ok(response))
            }
            0x04 => {
                if let Some(code) = keys.get(&(r[1], r[2], r[3])) { response[4..6].copy_from_slice(code); }
                Some(Ok(response))
            }
            0xfe if r[1] == 0x0d && r[2] == 0x02 => {
                tap_dance.copy_from_slice(&r[4..14]);
                Some(Ok(response))
            }
            0xfe if r[1] == 0x0d && r[2] == 0x01 => {
                response[1..11].copy_from_slice(&tap_dance);
                Some(Ok(response))
            }
            0x0d => {
                response[2] = 64;
                Some(Ok(response))
            }
            0x0f => {
                if accept_write {
                    let offset = u16::from_be_bytes([r[1], r[2]]) as usize;
                    let len = r[3] as usize;
                    firmware.lock().unwrap()[offset..offset + len].copy_from_slice(&r[4..4 + len]);
                }
                Some(Ok(response))
            }
            0x0e => {
                let offset = u16::from_be_bytes([r[1], r[2]]) as usize;
                let len = r[3] as usize;
                response[4..4 + len]
                    .copy_from_slice(&firmware.lock().unwrap()[offset..offset + len]);
                Some(Ok(response))
            }
            _ => None,
        }
    });
    let path = storage.path().join("ordinary.entlayout");
    write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
    app.vial_unlocked = Some(false);
    app.begin_entlayout_import(path);
    let ctx = egui::Context::default();
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
    assert!(recorder.requests().is_empty());
    app.finish_vial_unlock_start(false, vec![(0, 0)]);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.15);
    assert!(recorder.requests().is_empty());
    app.finish_vial_unlock_poll(true, false, 0);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.2);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.3);
    drain_pending_layout_import(&mut app, &ctx, 1.4);
    assert!(app.import_report_open);
    assert!(app.pending_entlayout_import_path.is_none());
    if accept_write {
        assert_eq!(&memory.lock().unwrap()[..9], b"restored\0", "{} / {}", app.status_msg, app.import_report_body);
        assert_eq!(
            app.keycode_picker.tap_dance_entries[0]
                .on_tap
                .vial_keycode(),
            0x7700
        );
    } else {
        assert_eq!(app.keycode_picker.macro_texts, vec![b"old".to_vec()]);
        assert!(
            app.import_report_body
                .contains("Macro bytecode readback mismatch"),
            "{}",
            app.import_report_body
        );
    }
    assert!(recorder.requests().iter().any(|r| r[0] == 0x0f));
    assert!(recorder.requests().iter().any(|r| r[0] == 0x0e));
}

#[test]
fn ordinary_layout_import_discards_stale_connection_after_unlock() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.vial_unlocked = Some(false);
    app.begin_entlayout_import(storage.path().join("stale.entlayout"));
    app.connection_generation = app.connection_generation.wrapping_add(1);
    app.finish_vial_unlock_start(true, vec![]);
    let ctx = egui::Context::default();
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
    assert!(app.pending_entlayout_import_path.is_none());
    assert!(recorder.requests().is_empty());
    assert!(!storage.path().join("entropy/backups").exists());
}

#[test]
fn ordinary_layout_import_unlock_failure_opens_report() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    app.vial_unlocked = Some(false);
    app.begin_entlayout_import(storage.path().join("pending.entlayout"));
    app.fail_vial_unlock_start("synthetic transport failure".into());
    assert!(app.pending_entlayout_import_path.is_none());
    assert!(!app.unlock_open);
    assert!(app.import_report_open);
    assert!(app
        .import_report_body
        .contains("synthetic transport failure"));
    assert!(recorder.requests().is_empty());
}

#[test]
fn uncertain_macro_write_blocks_snapshot_until_read_only_recovery() {
    for partial_set in [false, true] {
        let storage = crate::app::app_storage::ScopedTempConfig::new();
        let (mut app, recorder, _) = fixture();
        app.keycode_picker.macro_count = 1;
        app.keycode_picker.supports_macro = true;
        app.keycode_picker.macro_texts = vec![vec![b'x'; 40]];
        let mut bundle = app.entlayout_snapshot().unwrap();
        bundle.version = 7;
        bundle.application_layouts = None;
        app.keycode_picker.macro_texts = vec![b"old".to_vec()];
        app.deferred_device_load = DeferredDeviceLoadState::complete(app.layer_count);
        let failing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let fail = failing.clone();
        let memory = std::sync::Arc::new(std::sync::Mutex::new(vec![0u8; 64]));
        let firmware = memory.clone();
        recorder.respond_as_legacy(move |r| {
            let mut response = [0; 32];
            let offset = u16::from_be_bytes([r[1], r[2]]) as usize;
            let len = r[3] as usize;
            match r[0] {
                0x0d => {
                    response[2] = 64;
                    Some(Ok(response))
                }
                0x0f => {
                    if partial_set && offset >= 28 {
                        return Some(Err("partial SET".into()));
                    }
                    firmware.lock().unwrap()[offset..offset + len].copy_from_slice(&r[4..4 + len]);
                    Some(Ok(response))
                }
                0x0e => {
                    if fail.load(std::sync::atomic::Ordering::SeqCst) {
                        return Some(Err("GET failed".into()));
                    }
                    response[4..4 + len]
                        .copy_from_slice(&firmware.lock().unwrap()[offset..offset + len]);
                    Some(Ok(response))
                }
                _ => None,
            }
        });
        let path = storage.path().join("uncertain.entlayout");
        write_entlayout_file(&path, &bundle, app.app_settings.language).unwrap();
        app.import_entlayout_from_path(&path).unwrap();
        assert_eq!(app.keycode_picker.macro_texts, vec![b"old".to_vec()]);
        assert!(!app.deferred_full_layout_action_ready(DeferredFullLayoutAction::ExportEntlayout));
        assert!(app.entlayout_snapshot().is_none());
        assert!(app.write_entlayout_auto_backup().is_err());
        assert!(app.entlayout_export_json().unwrap().is_err());
        app.request_entlayout_export_after_full_load();
        assert!(app.deferred_full_layout_action.is_none());
        app.request_entlayout_import_after_full_load();
        assert!(app.deferred_full_layout_action.is_none());
        assert!(app.entlayout_snapshot().is_none());
        let writes = recorder.requests().iter().filter(|r| r[0] == 0x0f).count();
        failing.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(app.entlayout_export_json().unwrap().is_ok());
        assert_eq!(
            app.keycode_picker.macro_texts,
            crate::hid::HidDevice::parse_macros(&memory.lock().unwrap(), 1)
        );
        assert!(app.deferred_full_layout_action_ready(DeferredFullLayoutAction::ExportEntlayout));
        assert_eq!(
            writes,
            recorder.requests().iter().filter(|r| r[0] == 0x0f).count()
        );
    }
}

#[test]
fn gui_import_confirms_macros_after_borrowed_hid_returns() {
    for staged in [false, true] {
        for borrowed in [false, true] {
            gui_macro_confirmation(
                DeferredFullLayoutAction::ImportEntlayout,
                staged,
                borrowed,
                true,
            );
        }
    }
}

#[test]
fn gui_export_confirms_macros_after_borrowed_hid_returns() {
    for staged in [false, true] {
        for borrowed in [false, true] {
            gui_macro_confirmation(
                DeferredFullLayoutAction::ExportEntlayout,
                staged,
                borrowed,
                true,
            );
        }
    }
}

#[test]
fn gui_macro_confirmation_failure_after_borrowed_hid_stops_without_retry() {
    for action in [
        DeferredFullLayoutAction::ImportEntlayout,
        DeferredFullLayoutAction::ExportEntlayout,
    ] {
        gui_macro_confirmation(action, false, true, false);
    }
}

fn gui_macro_confirmation(
    action: DeferredFullLayoutAction,
    staged: bool,
    borrowed: bool,
    readable: bool,
) {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, recorder, _) = fixture();
    let ctx = egui::Context::default();
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.keycode_picker.macro_count = 1;
    app.keycode_picker.macro_texts = vec![b"stale editor bytes".to_vec()];
    app.deferred_device_load = if staged {
        DeferredDeviceLoadState::staged(DeferredDeviceLoadContext {
            json: std::sync::Arc::new(serde_json::json!({})),
            supported_qmk_settings: std::sync::Arc::new(vec![]),
            definition_fingerprint: 42,
            layer_count: 8,
            rows: 5,
            cols: 3,
            encoder_count: 0,
            macro_count: 1,
            macro_memory_bytes: Some(64),
            tap_dance_count: 0,
            combo_count: 0,
            key_override_count: 0,
            alt_repeat_count: 0,
            modules_supported: false,
            touchpad_supported: false,
            bluetooth_supported: false,
            layer_leds_supported: false,
            rgb_supported: false,
            lighting_mode: None,
            supports_rmk_native_key_actions: false,
            supports_universal_numero: false,
            supports_universal_symbols: false,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            supports_rmk_native_combo_output: false,
            supports_rmk_native_tap_dance_actions: false,
            supports_rmk_combo_layers: false,
        })
    } else {
        DeferredDeviceLoadState::complete(app.layer_count)
    };
    for layer in 0..app.layer_count {
        app.deferred_device_load
            .set_layer_status(layer, DeferredLoadStatus::Loaded);
    }
    app.deferred_device_load.set_section_status(
        DeferredLoadSection::Macros,
        DeferredLoadStatus::Failed("Macro write has not been confirmed".into()),
    );
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    recorder.respond_as_legacy(move |r| {
        let mut response = [0; 32];
        match r[0] {
            0xfe if r[1] == 0x08 => {
                entered_tx.send(()).unwrap();
                release_rx
                    .recv_timeout(std::time::Duration::from_secs(3))
                    .unwrap();
            }
            0x0d => response[2] = 64,
            0x0e => {
                if !readable {
                    return Some(Err("macro recovery GET failed".into()));
                }
                let mut firmware = [0; 64];
                firmware[..9].copy_from_slice(b"firmware\0");
                let offset = u16::from_be_bytes([r[1], r[2]]) as usize;
                let len = r[3] as usize;
                response[4..4 + len].copy_from_slice(&firmware[offset..offset + len]);
            }
            _ => return None,
        }
        Some(Ok(response))
    });
    let before = recorder.requests().len();
    if borrowed {
        assert_eq!(
            app.start_vial_hid_operation(&ctx, crate::app::vial_hid_task::VialHidOperation::Lock),
            crate::app::vial_hid_task::VialHidTaskStart::Started
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(app.hid_device.is_none());
    }
    crate::app::file_dialog::set_test_dialog_result(None);
    match action {
        DeferredFullLayoutAction::ImportEntlayout => app.request_entlayout_import_after_full_load(),
        DeferredFullLayoutAction::ExportEntlayout => app.request_entlayout_export_after_full_load(),
        _ => unreachable!(),
    }
    if borrowed {
        // A native frame must retain the request while the real worker owns HID.
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
        release_tx.send(()).unwrap();
        assert_eq!(app.deferred_full_layout_action, Some(action));
        assert!(app.pending_file_dialog.is_none());
        assert!(app.entlayout_snapshot().is_none());
        assert!(!recorder.requests()[before..].iter().any(|r| r[0] == 0x0e));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while app.deferred_full_layout_action_pending() || app.vial_hid_task_active() {
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
        assert!(
            std::time::Instant::now() < deadline,
            "menu action never resumed: {}",
            app.status_msg
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    if readable {
        let expected = if matches!(action, DeferredFullLayoutAction::ImportEntlayout) {
            crate::app::file_dialog::FileDialogAction::ImportEntlayout
        } else {
            crate::app::file_dialog::FileDialogAction::ExportEntlayout
        };
        assert_eq!(
            app.pending_file_dialog.as_ref().map(|pending| &pending.0),
            Some(&expected)
        );
        assert_eq!(app.keycode_picker.macro_texts, vec![b"firmware".to_vec()]);
        assert!(app.entlayout_snapshot().is_some());
        app.poll_file_dialog(&ctx); // Cancel without importing or writing an export.
    } else {
        assert!(app.pending_file_dialog.is_none());
        assert!(
            app.status_msg.contains("failed to read macro buffer"),
            "{}",
            app.status_msg
        );
        assert!(app.entlayout_snapshot().is_none());
        assert_eq!(
            app.keycode_picker.macro_texts,
            vec![b"stale editor bytes".to_vec()]
        );
    }
    let reads = recorder.requests().iter().filter(|r| r[0] == 0x0e).count();
    assert!(reads > 0);
    for _ in 0..3 {
        app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    }
    assert_eq!(
        recorder.requests().iter().filter(|r| r[0] == 0x0e).count(),
        reads,
        "confirmation repeated after the action completed or failed"
    );
    assert!(
        !recorder.requests()[before..]
            .iter()
            .any(|r| matches!(r[0], 0x05 | 0x07 | 0x0f)),
        "macro confirmation must not retry device writes"
    );
}

#[test]
fn transparent_import_reviews_both_directions_and_profiles_before_writing() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, id) = fixture();
    let path = storage.path().join("brightness.entlayout");
    let mut bundle = app.entlayout_snapshot().unwrap();
    bundle.data.encoder_keymap[4] = vec![30759, 30760];
    bundle.data.keymap[1][0] = 30759;
    let profile = bundle.application_layouts.as_mut().unwrap().get_mut(&id).unwrap();
    profile.set_keycode(6, 13, 30760);
    profile.encoder_stacks[0][1].clockwise = 30759;
    let source = serde_json::to_vec(&bundle).unwrap();
    std::fs::write(&path, &source).unwrap();
    let review = |app: &mut EntropyApp| {
        app.import_entlayout_from_path(&path).unwrap_err()
            .downcast::<crate::rynk::entlayout::EntLayoutLossesNeedConsent>().unwrap().message
    };
    let message = review(&mut app);
    assert!(message.contains("Layer 4, encoder 0 counterclockwise"), "{message}");
    assert!(message.contains("Layer 4, encoder 0 clockwise"));
    assert!(message.contains("Layer 6, encoder 0 counterclockwise"));
    assert!(message.contains("encoder stack slot 1 clockwise"));
    let (transparent, cleared) = message.split_once("KC_NO").unwrap();
    assert!(transparent.contains("KC_TRNS"));
    assert!(!transparent.contains("encoder stack slot"));
    assert!(cleared.contains("encoder stack slot 1 clockwise"));
    assert_eq!(message.matches("RGB_VAI (30759)").count(), 3);
    assert_eq!(message.matches("RGB_VAD (30760)").count(), 2);
    assert_eq!(std::fs::read(&path).unwrap(), source);
    app.entlayout_losses_accepted = Some((path.clone(), "outdated preview".into()));
    assert_eq!(review(&mut app), message);
    app.review_transparent_replacements(&mut bundle, Some(&message)).unwrap();
    assert_eq!(bundle.data.encoder_keymap[4], [1, 1]);
    assert_eq!(bundle.data.keymap[1][0], 1);
    let profile = &bundle.application_layouts.as_ref().unwrap()[&id];
    assert_eq!(profile.layers[6][13], 1);
    assert_eq!(profile.encoder_stacks[0][1].clockwise, 0);
    assert_eq!(profile.encoder_stacks[0][1].counter_clockwise, 0x0204);
    assert_eq!(profile.layers[0][0], 7);
    app.entlayout_losses_accepted = Some((path.clone(), message));
    app.import_entlayout_from_path(&path).unwrap();
    let restored = &app.application_layout_settings().unwrap().layouts[&id];
    assert_eq!(restored.layers[6][13], 1);
    assert_eq!(restored.encoder_stacks[0][1].clockwise, 0);
    let saved = crate::app::app_storage::load_app_settings();
    let key = app.application_layout_device_key().unwrap();
    let persisted = &saved.application_layouts[&key].layouts[&id];
    assert_eq!(persisted.encoder_stacks, restored.encoder_stacks);
    assert_eq!(persisted.layers[6][13], 1);
    let mut normalized = restored.clone();
    normalized.set_encoder_stack(0, restored.encoder_stacks[0].clone());
    assert_eq!(normalized.encoder_stacks, restored.encoder_stacks);
    assert_eq!(std::fs::read(&path).unwrap(), source);
}

#[test]
fn transparent_import_keeps_existing_assignments_and_rejects_unmapped_actions() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let mut bundle = app.entlayout_snapshot().unwrap();
    app.layout.as_mut().unwrap().encoder_layers[4][0] = 30759;
    bundle.data.encoder_keymap[4][0] = 30759;
    app.review_transparent_replacements(&mut bundle, None).unwrap();
    assert_eq!(bundle.data.encoder_keymap[4][0], 30759);

    bundle.data.encoder_keymap[4][1] = 0x7EFF;
    let error = app.review_transparent_replacements(&mut bundle, None).unwrap_err();
    assert!(!error.is::<crate::rynk::entlayout::EntLayoutLossesNeedConsent>());
    assert_eq!(bundle.data.encoder_keymap[4][1], 0x7EFF);
}

#[test]
fn new_import_does_not_reuse_consent_after_interrupted_preparation() {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let path = storage.path().join("retry.entlayout");
    app.begin_entlayout_import(path.clone());
    app.entlayout_losses_accepted = Some((path.clone(), "previous review".into()));
    let ctx = egui::Context::default();
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.0);
    app.tick_layout_import_lifecycle_for_test(&ctx, 1.1);
    assert!(app.import_report_open);
    app.begin_entlayout_import(path);
    assert!(app.entlayout_losses_accepted.is_none());
}

#[test]
fn transparent_import_respects_default_inheritance_and_reordered_controls() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    app.layout.as_mut().unwrap().encoder_layers[4][0] = 30759;
    let original = app.app_settings.application_layouts.clone();
    app.app_settings.application_layouts.clear();
    let mut source = app.entlayout_snapshot().unwrap();
    assert_eq!(source.application_layouts.as_ref().unwrap()["default"].layers[4][13], 30759);
    app.review_transparent_replacements(&mut source, None).unwrap();
    app.app_settings.application_layouts = original;
    app.application_layout_settings_mut().unwrap().layouts.get_mut("default").unwrap()
        .layers[4][13] = crate::application_layouts::APPLICATION_LAYOUT_UNSET_KEYCODE;
    app.review_transparent_replacements(&mut source, None).unwrap();
    app.preflight_entlayout_action_assignments(&source, &app.entlayout_import_mapping(&source).unwrap()).unwrap();

    source.version = 7;
    source.application_layouts = None;
    source.keyboard.layout_hash = "reordered".into();
    source.data.source_layout.as_mut().unwrap().keys.swap(0, 1);
    source.data.keymap[4][0] = 30760;
    let mapping = app.entlayout_import_mapping(&source).unwrap();
    assert_eq!(mapping.key_mapping[0], Some(1));
    let review = app.review_transparent_replacements(&mut source, None).unwrap_err()
        .downcast::<crate::rynk::entlayout::EntLayoutLossesNeedConsent>().unwrap();
    assert!(review.message.contains("Layer 4, key 1 — RGB_VAD"));
    assert_eq!(source.data.keymap[4][0], 1);
    assert_eq!(source.data.encoder_keymap[4][0], 30759);
}

#[test]
fn transparent_import_repairs_matching_default_but_keeps_independent_edits() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, _) = fixture();
    let default = app.application_layout_settings_mut().unwrap().layouts.get_mut("default").unwrap();
    default.set_keycode(4, 13, 30759);
    default.set_keycode(4, 14, 7);
    let mut source = app.entlayout_snapshot().unwrap();
    assert_eq!(source.data.encoder_keymap[4][0], 30759);
    source.data.encoder_keymap[4][1] = 30760;
    let review = app.review_transparent_replacements(&mut source, None).unwrap_err()
        .downcast::<crate::rynk::entlayout::EntLayoutLossesNeedConsent>().unwrap();
    assert_eq!(review.message.matches("RGB_VAI").count(), 2);
    assert_eq!(source.data.encoder_keymap[4], [1, 1]);
    assert_eq!(&source.application_layouts.unwrap()["default"].layers[4][13..], &[1, 7]);
}

#[test]
fn transparent_import_does_not_guess_between_alternate_keys() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, id) = fixture();
    let geometry = app.application_layout_target_geometry().unwrap();
    let keys = &app.layout.as_ref().unwrap().keys;
    assert_eq!(geometry.key(keys[0].row, keys[0].col), Some(0));
    assert_eq!(keys.iter().filter(|k| geometry.key(k.row, k.col) == Some(0)).count(), 1);
    let layout = app.layout.as_mut().unwrap();
    layout.keys.push(layout.keys[0].clone());
    for layer in &mut layout.layers {
        layer.push(layer[0]);
    }
    let mut source = app.entlayout_snapshot().unwrap();
    source.application_layouts.as_mut().unwrap().get_mut(&id).unwrap()
        .set_keycode(1, 0, 30759);
    let review = app.review_transparent_replacements(&mut source, None).unwrap_err()
        .downcast::<crate::rynk::entlayout::EntLayoutLossesNeedConsent>().unwrap();
    assert!(review.message.contains("Layer 1, control 0 — RGB_VAI"), "{}", review.message);
    assert!(!review.message.contains("Layer 1, key 0"));
}
