use super::*;
use crate::keyboard::KeyBinding;
use crate::rynk::keycode::identical;
use rmk_types::action::{
    Action as V1Action, KeyAction as V1KeyAction, KeyboardAction as V1Control,
};
use rmk_types_rynk::action::{Action, KeyAction, KeyboardAction};
use rmk_types_rynk::keycode::{HidKeyCode, KeyCode};

/// A one-row, three-key keyboard with the given first layer.
fn app_with(layer: Vec<KeyBinding>) -> EntropyApp {
    let json = serde_json::json!({
        "matrix": {"rows": 1, "cols": 3},
        "layouts": {"keymap": [["0,0", "0,1", "0,2"]]}
    });
    let mut layout = KeyboardLayout::from_vial_json(&json).unwrap();
    layout.layers = vec![layer];
    let mut app = EntropyApp::new_inert_for_test();
    app.layout = Some(layout);
    app
}

fn exported(app: &EntropyApp) -> EntLayoutFile {
    let json = serde_json::to_string(&app.entlayout_snapshot().unwrap()).unwrap();
    match read_entlayout_document(&json).unwrap() {
        EntLayoutDocument::Device(file) => file,
        EntLayoutDocument::Application(_) => panic!("device layout expected"),
    }
}

#[test]
fn qmk_micro_home_row_actions_import_as_native_tap_hold() {
    use rmk_types::keycode::HidKeyCode as Hid;
    use rmk_types::modifier::ModifierCombination as Mod;

    // QMK f6d3d4d5: phenom_micro/keymaps/v1/keymap.c. The GUI/Scroll
    // action chooses its hold modifier from the source matrix half.
    let cases = [
        (0, "HRM_GUI_SCR", 1, V1Action::User(29), Mod::LGUI),
        (0, "HRM_GUI_SCR", 6, V1Action::User(29), Mod::RGUI),
        (
            7,
            "HRM_RGUI_EXLM",
            1,
            V1Action::KeyWithModifier(Hid::Kc1, Mod::LSHIFT),
            Mod::RGUI,
        ),
        (
            54,
            "HRM_LALT_LPRN",
            1,
            V1Action::KeyWithModifier(Hid::Kc9, Mod::LSHIFT),
            Mod::LALT,
        ),
        (
            55,
            "HRM_LCTL_RPRN",
            1,
            V1Action::KeyWithModifier(Hid::Kc0, Mod::LSHIFT),
            Mod::LCTRL,
        ),
        (
            56,
            "HRM_RCTL_LCBR",
            6,
            V1Action::KeyWithModifier(Hid::LeftBracket, Mod::LSHIFT),
            Mod::RCTRL,
        ),
        (
            57,
            "HRM_RALT_RCBR",
            6,
            V1Action::KeyWithModifier(Hid::RightBracket, Mod::LSHIFT),
            Mod::RALT,
        ),
    ];
    for (index, name, row, tap, hold) in cases {
        let mut source = app_with(vec![KeyBinding::Vial(0x7e00 + index); 3]);
        source.layout.as_mut().unwrap().custom_keycodes = vec![crate::keyboard::CustomKeycode {
            name: name.into(),
            label: name.into(),
            title: name.into(),
        }];
        let mut bundle = exported(&source);
        bundle.keyboard.name = "Ergohaven Phenom Micro".into();
        bundle.keyboard.rows = 10;
        let metadata = bundle.data.source_layout.as_mut().unwrap();
        metadata.custom_keycodes[0].index = index as usize;
        metadata.keys[0].row = row;

        let mut target = app_with(vec![KeyBinding::Vial(4); 3]);
        target.keycode_picker.supports_rmk_native_key_actions = true;
        target.layout.as_mut().unwrap().custom_keycodes = (0..=29)
            .map(|slot| crate::keyboard::CustomKeycode {
                name: if slot == 29 {
                    "EH_SCR".into()
                } else {
                    format!("RESERVED_{slot}")
                },
                label: if slot == 29 { "Scroll".into() } else { String::new() },
                title: String::new(),
            })
            .collect();
        let mapping = EntLayoutImportMapping {
            exact_layout: false,
            key_mapping: vec![Some(0), None, None],
            encoder_mapping: Vec::new(),
        };
        target
            .apply_entlayout_local_state(&bundle, &mapping, false)
            .unwrap();
        let expected = V1KeyAction::TapHold(tap, V1Action::Modifier(hold), Default::default());
        assert_eq!(
            target.layout.as_ref().unwrap().layers[0][0],
            KeyBinding::Rmk(expected),
            "{name}, row {row}"
        );

        let (hid, recorder) = native_v1_board(false);
        target.hid_device = Some(hid.into());
        let scroll = &target.layout.as_ref().unwrap().custom_keycodes[29];
        target.keycode_picker.custom_keycodes = vec![(
            scroll.name.clone(),
            scroll.label.clone(),
            scroll.title.clone(),
            0x7e1d,
        )];
        target.layout.as_mut().unwrap().layers[0][0] = KeyBinding::Vial(4);
        let (failures, _) = target
            .apply_entlayout_firmware_state(&bundle, &mapping)
            .unwrap();
        assert!(failures.is_empty(), "{failures:?}");
        assert!(recorder
            .requests()
            .iter()
            .any(|request| request[..3] == [7, 0xe8, 3]));
        assert_eq!(
            target
                .hid_device
                .as_ref()
                .unwrap()
                .require_vial()
                .unwrap()
                .get_rmk_key_action(0, 0, 0)
                .unwrap(),
            KeyBinding::Rmk(expected)
        );

        let layout = target.layout.as_ref().unwrap();
        let limits = target.entlayout_keycode_import_limits();
        let binding = map_entlayout_key_binding(
            0x7e00 + index,
            &bundle,
            0,
            layout,
            limits,
            NativeTarget::Rynk,
            true,
        );
        assert_eq!(
            binding,
            KeyBinding::Rynk(crate::rynk::native_v1::upgrade_native_v1_key_action(expected).action)
        );
        assert!(target
            .entlayout_rynk_losses(&bundle, &mapping, &Default::default(), &[])
            .unwrap()
            .is_empty());

        // QMK targets and files without source names keep their existing path.
        assert_eq!(
            map_entlayout_key_binding(
                0x7e00 + index,
                &bundle,
                0,
                layout,
                limits,
                NativeTarget::Vial,
                false
            ),
            KeyBinding::Vial(0)
        );
        bundle.data.source_layout = None;
        assert!(matches!(
            map_entlayout_key_binding(
                0x7e00 + index,
                &bundle,
                0,
                layout,
                limits,
                NativeTarget::Rynk,
                true
            ),
            KeyBinding::Vial(_)
        ));
    }
}

#[test]
fn combo_trigger_backup_preserves_profile_and_rejects_vial_downgrade() {
    let mut source = app_with(vec![KeyBinding::Vial(4); 3]);
    let tap_hold = KeyAction::TapHold(Action::User(180), Action::LayerOn(1), 5);
    let model = ComboEntry {
        keys: [KeyBinding::Rynk(tap_hold), KeyBinding::Vial(5), KeyBinding::Vial(0), KeyBinding::Vial(0)],
        output: KeyBinding::Vial(6),
        ..ComboEntry::default()
    };
    source.combo_entries = vec![model.clone()];
    let bundle = exported(&source);
    assert_eq!(bundle.version, crate::rynk::entlayout::RYNK_ENTLAYOUT_VERSION);
    let combo = &bundle.data.combos.entries[0];
    assert_eq!(combo.keys, [0, 5, 0, 0]);
    assert_eq!(combo.model(bundle.version, NativeTarget::Rynk).unwrap(), model);
    let (vial, recorder) = crate::hid::HidDevice::test_device();
    assert!(preflight_vial_entlayout(&vial.into(), &bundle).unwrap_err().to_string().contains("lossless Vial keycode"));
    assert!(recorder.requests().is_empty());
    let legacy = ComboEntry::from_vial([4, 5, 0, 0], 6, None);
    assert_eq!(serde_json::to_value(EntComboEntry::from_model(&legacy)).unwrap(), serde_json::json!({"keys":[4,5,0,0], "output":6}));
}

#[test]
fn rynk_actions_export_as_version_11_and_read_back() {
    let user = KeyAction::Single(Action::User(90));
    // A profile index no keycode spells: the JSON keeps it.
    let tap_hold = KeyAction::TapHold(
        Action::Key(KeyCode::Hid(HidKeyCode::A)),
        Action::LayerOn(2),
        5,
    );
    let mut app = app_with(vec![
        KeyBinding::Rynk(user),
        KeyBinding::Vial(0x05),
        KeyBinding::Rynk(tap_hold),
    ]);
    app.combo_entries = vec![ComboEntry {
        keys: [0x04, 0x05, 0, 0].map(crate::keyboard::KeyBinding::Vial),
        output: KeyBinding::Rynk(user),
        layer: Some(1),
        ..Default::default()
    }];
    app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry {
        on_hold: KeyBinding::Rynk(user),
        tapping_term: 200,
        ..Default::default()
    }];

    let bundle = exported(&app);
    assert_eq!(
        bundle.version,
        crate::rynk::entlayout::RYNK_ENTLAYOUT_VERSION
    );
    assert!(native_keymap_is_empty(&bundle.data.native_keymap));
    let key = |index| entlayout_native_key_action(&bundle, 0, index, NativeTarget::Rynk).unwrap();
    assert!(matches!(key(0), Some(KeyBinding::Rynk(action)) if identical(action, user)));
    assert_eq!(key(1), None);
    assert_eq!(bundle.data.keymap[0][1], 0x05);
    assert!(matches!(key(2), Some(KeyBinding::Rynk(action)) if identical(action, tap_hold)));
    let combo = &bundle.data.combos.entries[0];
    assert_eq!(
        entlayout_dynamic_binding(
            bundle.version,
            combo.output,
            combo.native_output.as_deref(),
            combo.rynk_output,
            NativeTarget::Rynk
        )
        .unwrap(),
        KeyBinding::Rynk(user)
    );
    assert_eq!(bundle.data.tap_dance.entries[0].rynk_on_hold, Some(user));

    // A Vial board takes these only as native v1 actions, and the error lists
    // every place it cannot.
    use crate::rynk::entlayout::BindingPlace;
    let lang = app.app_settings.language;
    let refused = |places: &[(BindingPlace, KeyAction)]| {
        std::iter::once(crate::i18n::tr_catalog(lang, "entlayout.off_vial").to_owned())
            .chain(places.iter().map(|(place, action)| {
                crate::rynk::entlayout::describe_place(lang, *place, &format!("{action:?}"))
            }))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        app.validate_entlayout_file(&bundle)
            .unwrap_err()
            .to_string(),
        refused(&[
            (BindingPlace::Key { layer: 0, key: 0 }, user),
            (BindingPlace::Key { layer: 0, key: 2 }, tap_hold),
            (BindingPlace::ComboOutput { index: 0 }, user),
            (BindingPlace::TapDance { index: 0, field: 1 }, user),
        ]),
        "firmware without native actions takes none of them"
    );
    app.keycode_picker.supports_rmk_native_key_actions = true;
    app.keycode_picker.supports_rmk_native_combo_output = true;
    app.keycode_picker.supports_rmk_native_tap_dance_actions = true;
    assert_eq!(
        app.validate_entlayout_file(&bundle)
            .unwrap_err()
            .to_string(),
        refused(&[(BindingPlace::Key { layer: 0, key: 2 }, tap_hold)]),
        "v1 has no form for a profile from the table"
    );

    // Without Rynk actions an export stays version 7.
    let plain = exported(&app_with(vec![KeyBinding::Vial(0x04); 3]));
    assert_eq!(plain.version, ENTLAYOUT_VERSION);
    assert!(rynk_keymap_is_empty(&plain.data.rynk_keymap));
    assert!(serde_json::to_value(&plain).unwrap()["data"]
        .get("rynk_keymap")
        .is_none());
}

#[test]
fn native_fields_decode_by_file_version_and_target() {
    let usb = V1KeyAction::Single(V1Action::KeyboardControl(V1Control::OutputUsb));
    let encoded = encode_native_key_action(usb).unwrap();
    assert_eq!(
        entlayout_native_binding(7, Some(&encoded), None, NativeTarget::Vial).unwrap(),
        Some(KeyBinding::Rmk(usb))
    );
    assert_eq!(
        entlayout_native_binding(7, Some(&encoded), None, NativeTarget::Rynk).unwrap(),
        Some(KeyBinding::Rynk(KeyAction::Single(Action::User(38))))
    );
    // The same bytes mean different actions: version 10 wrote the Rynk layout.
    let bytes = BASE64_STANDARD.encode([2, 17, 6]);
    assert_eq!(
        entlayout_native_binding(10, Some(&bytes), None, NativeTarget::AsWritten).unwrap(),
        Some(KeyBinding::Rynk(KeyAction::Single(
            Action::KeyboardControl(KeyboardAction::CapsWordToggle)
        )))
    );
    assert_eq!(
        entlayout_native_binding(10, Some(&bytes), None, NativeTarget::Vial).unwrap(),
        Some(KeyBinding::Rmk(V1KeyAction::Single(
            V1Action::KeyboardControl(V1Control::CapsWordToggle)
        ))),
        "a Vial board gets the v1 form"
    );
    assert_eq!(
        entlayout_native_binding(7, Some(&bytes), None, NativeTarget::Vial).unwrap(),
        Some(KeyBinding::Rmk(V1KeyAction::Single(
            V1Action::KeyboardControl(V1Control::OutputBluetooth)
        )))
    );
    let user = KeyAction::Single(Action::User(70));
    assert_eq!(
        entlayout_native_binding(11, Some(&encoded), Some(user), NativeTarget::AsWritten).unwrap(),
        Some(KeyBinding::Rynk(user)),
        "a Rynk field wins over a native one"
    );
    assert_eq!(
        entlayout_native_binding(11, None, Some(user), NativeTarget::Vial).unwrap(),
        Some(KeyBinding::Rmk(V1KeyAction::Single(V1Action::User(70))))
    );
    assert_eq!(
        entlayout_native_binding(7, None, None, NativeTarget::Rynk).unwrap(),
        None
    );

    // The version itself is readable; its native actions need a board that
    // takes native actions.
    let mut bundle = exported(&app_with(vec![KeyBinding::Vial(0x04); 3]));
    bundle.version = crate::rynk::entlayout::NATIVE_V2_ENTLAYOUT_VERSION;
    let mut app = app_with(vec![KeyBinding::Vial(0x04); 3]);
    app.validate_entlayout_file(&bundle).unwrap();
    bundle.data.native_keymap = vec![vec![Some(bytes), None, None]];
    assert!(app.validate_entlayout_file(&bundle).is_err());
    app.keycode_picker.supports_rmk_native_key_actions = true;
    app.validate_entlayout_file(&bundle).unwrap();
}

/// A Vial board on native v1 firmware that keeps the actions it is sent.
fn native_v1_board(universal_symbols: bool) -> (crate::hid::HidDevice, crate::hid::TestHidRecorder) {
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    let mut stored = std::collections::HashMap::new();
    recorder.respond_by(move |request| {
        // Run discovery through the real handler before importing. This fixture
        // previously began post-discovery without recording its negotiated v1.
        if request[..3] == [0x08, 0xE8, 0x02] {
            let mut response = *request;
            response[3] = 1;
            response[4] = 1 | (u8::from(universal_symbols) << 1); // Not Numero.
            return Some(Ok(response));
        }
        // Ergohaven namespace, native key action.
        if request[1..3] != [0xE8, 0x03] {
            return None;
        }
        let mut response = [0; 32];
        response[..4].copy_from_slice(&request[..4]);
        let place = (request[4], request[5], request[6]);
        if request[0] == 0x07 {
            stored.insert(place, request[8..8 + usize::from(request[7])].to_vec());
        } else {
            let payload = stored.get(&place).cloned().unwrap_or(vec![0]);
            response[5] = payload.len() as u8;
            response[6..6 + payload.len()].copy_from_slice(&payload);
        }
        Some(Ok(response))
    });
    let caps = hid.get_rmk_native_capabilities().unwrap();
    assert_eq!(caps.version, 1);
    assert!(caps.key_actions);
    assert!(!caps.universal_numero);
    assert_eq!(caps.universal_symbols, universal_symbols);
    (hid, recorder)
}

#[test]
fn a_version_10_layout_goes_to_a_vial_board_as_native_v1_actions() {
    // A universal symbol, as the K:04 backup from a Rynk test build holds it.
    let symbol = BASE64_STANDARD.encode([2, 19, 0x82]);
    let mut bundle = exported(&app_with(vec![KeyBinding::Vial(0x04); 3]));
    bundle.version = crate::rynk::entlayout::NATIVE_V2_ENTLAYOUT_VERSION;
    bundle.data.keymap[0][1] = 0;
    bundle.data.native_keymap = vec![vec![None, Some(symbol), None]];

    let mut app = app_with(vec![KeyBinding::Vial(0x04); 3]);
    app.layer_count = 1;
    app.keycode_picker.supports_rmk_native_key_actions = true;
    app.keycode_picker.supports_universal_symbols = true;
    let (hid, recorder) = native_v1_board(true);
    app.hid_device = Some(hid.into());
    app.validate_entlayout_file(&bundle).unwrap();
    let (failures, _, _) = app.apply_entlayout(&bundle).unwrap();
    assert!(failures.is_empty(), "{failures:?}");

    let v1 = V1KeyAction::Single(V1Action::User(0x82));
    assert_eq!(
        app.layout.as_ref().unwrap().layers[0][1],
        KeyBinding::Rmk(v1)
    );
    let writes = recorder
        .requests()
        .into_iter()
        .filter(|request| request[..3] == [0x07, 0xE8, 0x03])
        .map(|request| request[3..11].to_vec())
        .collect::<Vec<_>>();
    // Protocol v1, layer 0, row 0, col 1, and the file's three bytes.
    assert_eq!(writes, [vec![1, 0, 0, 1, 3, 2, 19, 0x82]]);
}

#[test]
fn a_rynk_import_lists_what_it_would_lose_before_writing() {
    let debug = V1KeyAction::Single(V1Action::KeyboardControl(V1Control::DebugToggle));
    let source = app_with(vec![
        KeyBinding::Rmk(debug),
        KeyBinding::Vial(0xFFFF),
        KeyBinding::Vial(0x06),
    ]);
    let bundle = exported(&source);
    let target = app_with(vec![KeyBinding::Vial(0x04); 3]);
    let mapping = target.entlayout_import_mapping(&bundle).unwrap();
    let capabilities = rmk_types_rynk::protocol::rynk::DeviceCapabilities {
        max_macros: 32,
        macro_space_size: 4096,
        ..Default::default()
    };
    let losses = target
        .entlayout_rynk_losses(&bundle, &mapping, &capabilities, &[])
        .unwrap();
    use crate::rynk::entlayout::{BindingPlace, ImportLoss};
    assert_eq!(
        losses,
        [
            ImportLoss::NativeV1 {
                place: BindingPlace::Key { layer: 0, key: 0 },
                loss: crate::rynk::native_v1::NativeV1Loss::KeyboardAction(V1Control::DebugToggle),
            },
            ImportLoss::Binding {
                place: BindingPlace::Key { layer: 0, key: 1 },
                error: crate::rynk::keycode::KeyBindingError::UnsupportedKeycode(0xFFFF),
            },
        ]
    );
    let message =
        crate::rynk::entlayout::describe_import_losses(target.app_settings.language, &losses);
    assert_eq!(message.lines().count(), 3, "{message}");
    assert!(!message.contains('{'), "{message}");

    let mut blocked = exported(&app_with(vec![
        KeyBinding::Vial(0x7000),
        KeyBinding::Vial(0x06),
        KeyBinding::Vial(0x07),
    ]));
    let untouched = serde_json::to_value(&blocked).unwrap();
    let error = target
        .settle_rynk_losses(&mut blocked, &capabilities, &[], false)
        .unwrap_err();
    assert!(error.to_string().contains("0x7000"), "{error}");
    assert_eq!(serde_json::to_value(&blocked).unwrap(), untouched);

    // Nothing to lose: an import of what a Rynk board holds.
    let clean = exported(&app_with(vec![
        KeyBinding::Vial(0x04),
        KeyBinding::Vial(0x05),
        KeyBinding::Vial(0x06),
    ]));
    let mapping = target.entlayout_import_mapping(&clean).unwrap();
    assert_eq!(
        target
            .entlayout_rynk_losses(&clean, &mapping, &capabilities, &[])
            .unwrap(),
        []
    );
}

/// A board with `slots` of each dynamic entry and of macros.
fn with_slots(mut app: EntropyApp, slots: usize) -> EntropyApp {
    app.combo_entries = vec![ComboEntry::default(); slots];
    app.keycode_picker.tap_dance_entries = vec![Default::default(); slots];
    app.key_override_entries = vec![KeyOverrideEntry::default(); slots];
    app.keycode_picker.macro_count = slots;
    app.keycode_picker.macro_texts = vec![Vec::new(); slots];
    app
}

fn macros_of(bundle: &EntLayoutFile) -> Vec<Vec<u8>> {
    entmacro_bytecode(&bundle.data.macros).unwrap()
}

#[test]
fn rynk_losses_wait_for_consent_and_then_go_as_over_vial() {
    use crate::rynk::entlayout::{describe_import_losses, EntLayoutLossesNeedConsent};
    let debug = V1KeyAction::Single(V1Action::KeyboardControl(V1Control::DebugToggle));
    let mut source = with_slots(
        app_with(vec![
            KeyBinding::Rmk(debug),
            KeyBinding::Vial(0xFFFF),
            KeyBinding::Vial(0x06),
        ]),
        4,
    );
    source.combo_entries[0] = ComboEntry {
        keys: [0x04, 0xFFFF, 0, 0].map(crate::keyboard::KeyBinding::Vial),
        output: KeyBinding::Vial(0xFFFF),
        layer: None,
        ..Default::default()
    };
    // The import skips a combo for a layer the target lacks: it stays.
    source.combo_entries[1] = ComboEntry {
        keys: [0xFFFF, 0x04, 0, 0].map(crate::keyboard::KeyBinding::Vial),
        output: KeyBinding::Vial(0x05),
        layer: Some(9),
        ..Default::default()
    };
    source.combo_entries[2] = ComboEntry {
        keys: [0x04, 0x05, 0x06, 0].map(crate::keyboard::KeyBinding::Vial),
        output: KeyBinding::Vial(0x07),
        layer: None,
        ..Default::default()
    };
    source.keycode_picker.tap_dance_entries[0] = crate::keycode_picker::TapDanceEntry {
        on_tap: KeyBinding::Vial(0x04),
        on_hold: KeyBinding::Vial(0x4104),
        tapping_term: 200,
        ..Default::default()
    };
    source.key_override_entries[0] = KeyOverrideEntry {
        trigger: 0x04.into(),
        replacement: 0xFFFF.into(),
        layers: 0xFFFF,
        ..Default::default()
    };
    source.keycode_picker.macro_texts[0] = b"h\xd0i\x01\x01\x00".to_vec();
    source.keycode_picker.macro_texts[1] = b"xyz".to_vec();
    let mut bundle = exported(&source);
    let target = with_slots(app_with(vec![KeyBinding::Vial(0x04); 3]), 4);
    // Room for "hi" and the empty slots, not for "xyz" as well.
    let capabilities = rmk_types_rynk::protocol::rynk::DeviceCapabilities {
        max_combos: 4,
        max_combo_keys: 2,
        max_macros: 4,
        macro_space_size: 10,
        max_morse: 4,
        max_patterns_per_key: 8,
        max_forks: 4,
        ..Default::default()
    };
    let mapping = target.entlayout_import_mapping(&bundle).unwrap();
    let losses = target
        .entlayout_rynk_losses(&bundle, &mapping, &capabilities, &[])
        .unwrap();
    assert_eq!(losses.len(), 9, "{losses:#?}");

    let untouched = serde_json::to_value(&bundle).unwrap();
    let error = target
        .settle_rynk_losses(&mut bundle, &capabilities, &[], false)
        .unwrap_err();
    let consent = error.downcast::<EntLayoutLossesNeedConsent>().unwrap();
    assert_eq!(
        consent.message,
        describe_import_losses(target.app_settings.language, &losses)
    );
    assert_eq!(serde_json::to_value(&bundle).unwrap(), untouched);

    target
        .settle_rynk_losses(&mut bundle, &capabilities, &[], true)
        .unwrap();
    let data = &bundle.data;
    assert_eq!(data.keymap[0][1..], [0, 0x06]);
    assert!(
        matches!(
            entlayout_native_key_action(&bundle, 0, 0, NativeTarget::Rynk).unwrap(),
            Some(KeyBinding::Rynk(_))
        ),
        "a native v1 action goes as its upgrade"
    );
    let combos = &data.combos.entries;
    assert_eq!((combos[0].keys, combos[0].output), ([0x04, 0, 0, 0], 0));
    assert_eq!((combos[1].keys[0], combos[1].layer), (0xFFFF, Some(9)));
    assert_eq!((combos[2].keys, combos[2].output), ([0; 4], 0));
    let tap_dance = &data.tap_dance.entries[0];
    assert_eq!(
        (tap_dance.on_tap, tap_dance.on_hold, tap_dance.tapping_term),
        (0x04, 0, 200)
    );
    let key_override = &data.key_overrides.entries[0];
    assert_eq!((key_override.trigger, key_override.replacement), (0x04, 0));
    assert_eq!(
        macros_of(&bundle)[..2],
        [b"hi".to_vec(), Vec::new()],
        "the lost op goes, then the macro past the buffer"
    );
    let left = target
        .entlayout_rynk_losses(&bundle, &mapping, &capabilities, &[])
        .unwrap();
    assert!(
        left.iter()
            .all(crate::rynk::entlayout::ImportLoss::stays_when_accepted),
        "{left:#?}"
    );
    assert_eq!(left.len(), 1);
}

#[test]
fn a_rynk_import_without_losses_never_asks() {
    let source = with_slots(app_with(vec![KeyBinding::Vial(0x04); 3]), 4);
    let mut bundle = exported(&source);
    let untouched = serde_json::to_value(&bundle).unwrap();
    let target = with_slots(app_with(vec![KeyBinding::Vial(0x05); 3]), 4);
    let capabilities = rmk_types_rynk::protocol::rynk::DeviceCapabilities {
        max_combos: 4,
        max_combo_keys: 4,
        max_macros: 4,
        macro_space_size: 4096,
        max_morse: 4,
        max_patterns_per_key: 8,
        max_forks: 4,
        ..Default::default()
    };
    target
        .settle_rynk_losses(&mut bundle, &capabilities, &[], false)
        .unwrap();
    assert_eq!(serde_json::to_value(&bundle).unwrap(), untouched);
}

/// A target with the file's own geometry and slots, so that the import maps
/// every keycode to itself.
fn corpus_target(bundle: &EntLayoutFile) -> (EntropyApp, EntLayoutImportMapping) {
    let data = &bundle.data;
    let mut app = app_with(Vec::new());
    let layout = app.layout.as_mut().unwrap();
    layout.layers = data
        .keymap
        .iter()
        .map(|keys| vec![KeyBinding::Vial(0); keys.len()])
        .collect();
    layout.encoder_layers = data
        .encoder_keymap
        .iter()
        .map(|encoders| vec![0; encoders.len()])
        .collect();
    let custom = |name: String, label: String, title: String| crate::keyboard::CustomKeycode {
        name,
        label,
        title,
    };
    layout.custom_keycodes = match &data.source_layout {
        Some(source) => {
            let mut keycodes = source.custom_keycodes.clone();
            keycodes.sort_by_key(|keycode| keycode.index);
            keycodes
                .into_iter()
                .map(|keycode| custom(keycode.name, keycode.label, keycode.title))
                .collect()
        }
        None => (0..64)
            .map(|index| custom(format!("USER{index:02}"), String::new(), String::new()))
            .collect(),
    };
    app.layer_count = data.keymap.len();
    app.combo_entries = vec![ComboEntry::default(); data.combos.entries.len()];
    app.keycode_picker.tap_dance_entries = vec![Default::default(); data.tap_dance.entries.len()];
    app.key_override_entries = vec![KeyOverrideEntry::default(); data.key_overrides.entries.len()];
    app.keycode_picker.macro_count = entmacro_count(&data.macros);
    app.keycode_picker.macro_texts = vec![Vec::new(); app.keycode_picker.macro_count];
    let width = |layers: &[Vec<u16>]| layers.iter().map(Vec::len).max().unwrap_or(0);
    let mapping = EntLayoutImportMapping {
        exact_layout: true,
        key_mapping: (0..width(&data.keymap)).map(Some).collect(),
        encoder_mapping: (0..width(&data.encoder_keymap)).map(Some).collect(),
    };
    (app, mapping)
}

/// Real .entlayout files on a K:04 on Rynk: `ENTROPY_RYNK_CORPUS` names them,
/// separated by `:`, and `ENTROPY_RYNK_CORPUS_LOSSY` the ones that must ask
/// first. They stay out of the repository. Accepted, a file must leave
/// nothing behind but native v1 upgrades.
#[test]
#[ignore = "needs ENTROPY_RYNK_CORPUS"]
fn real_files_ask_only_where_they_lose() {
    let paths = |name| {
        let mut paths: Vec<String> = std::env::var(name)
            .unwrap_or_default()
            .split(':')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        paths.sort();
        paths
    };
    let corpus = paths("ENTROPY_RYNK_CORPUS");
    assert!(!corpus.is_empty(), "ENTROPY_RYNK_CORPUS");
    // K:04 on Rynk: 32 of each, the doubled macro buffer.
    let capabilities = rmk_types_rynk::protocol::rynk::DeviceCapabilities {
        max_combos: 32,
        max_combo_keys: 4,
        max_macros: 32,
        macro_space_size: 4096,
        max_morse: 32,
        max_patterns_per_key: 8,
        max_forks: 32,
        ..Default::default()
    };
    let mut asked = Vec::new();
    for path in corpus {
        let json = std::fs::read_to_string(&path).unwrap();
        let mut bundle = match read_entlayout_document(&json).unwrap() {
            EntLayoutDocument::Device(file) => file,
            EntLayoutDocument::Application(_) => panic!("{path}: device layout expected"),
        };
        let (app, mapping) = corpus_target(&bundle);
        let losses = app
            .entlayout_rynk_losses(&bundle, &mapping, &capabilities, &[])
            .unwrap();
        eprintln!("{path}: v{}, {} losses", bundle.version, losses.len());
        for loss in &losses {
            eprintln!("  {loss:?}");
        }
        if losses.is_empty() {
            continue;
        }
        app.lenient_rynk_entlayout(&mut bundle, &capabilities, &[])
            .unwrap();
        let left: Vec<_> = app
            .entlayout_rynk_losses(&bundle, &mapping, &capabilities, &[])
            .unwrap()
            .into_iter()
            .filter(|loss| !loss.stays_when_accepted())
            .collect();
        assert_eq!(left, [], "{path}");
        asked.push(path);
    }
    assert_eq!(asked, paths("ENTROPY_RYNK_CORPUS_LOSSY"));
}

#[test]
fn native_override_entlayout_serde_keeps_full_fork_and_reserved_bits() {
    use rmk_types_rynk::fork::{Fork, ForkOptions};
    let mut source = Fork {
        trigger: KeyAction::TapHold(Action::User(180), Action::LayerOn(1), 7),
        negative_output: KeyAction::TapHold(Action::User(181), Action::LayerOn(2), 9),
        positive_output: KeyAction::Morse(3),
        layers: 0x1234_5678, bindable: true,
        options: ForkOptions::from_bits(0xc9),
        ..Fork::empty()
    };
    source.match_any.leds = rmk_types_rynk::led_indicator::LedIndicator::from_bits(0xe2);
    source.match_none.leds = rmk_types_rynk::led_indicator::LedIndicator::from_bits(0xa1);
    let mut app = app_with(vec![4.into(); 3]);
    app.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&source).0];
    let document = exported(&app);
    assert_eq!(document.version, crate::rynk::entlayout::RYNK_ENTLAYOUT_VERSION);
    let entry = &document.data.key_overrides.entries[0];
    assert_eq!(entry.trigger, 0, "display projection is not the import payload");
    assert_eq!(entry.rynk_trigger, Some(source.trigger));
    assert_eq!(entry.rynk_fork.as_ref().unwrap().options, 0xc9);
    let restored = entkey_override_model(document.version, entry, NativeTarget::Rynk).unwrap();
    assert!(crate::rynk::dynamic::identical_fork(&crate::rynk::dynamic::fork(&restored).unwrap(), &source));
    assert!(entkey_override_model(document.version, entry, NativeTarget::Vial).is_err());
}

#[test]
fn historical_override_json_shape_and_native_v1_fields_remain_readable() {
    let json = r#"{"trigger":4,"replacement":5,"layers":65535,"trigger_mods":2,"negative_mod_mask":0,"suppressed_mods":2,"options":135}"#;
    let mut entry: EntKeyOverrideEntry = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_value(&entry).unwrap(), serde_json::from_str::<serde_json::Value>(json).unwrap());
    let legacy = entkey_override_model(7, &entry, NativeTarget::Vial).unwrap();
    assert_eq!(legacy.trigger, KeyBinding::Vial(4));
    assert_eq!(legacy.replacement, KeyBinding::Vial(5));
    let native = V1KeyAction::Single(V1Action::User(180));
    entry.native_replacement = encode_native_binding(KeyBinding::Rmk(native));
    entry.replacement = 0;
    let restored = entkey_override_model(7, &entry, NativeTarget::Rynk).unwrap();
    assert_eq!(restored.replacement, KeyBinding::Rynk(KeyAction::Single(Action::User(180))));
    assert!(entkey_override_model(7, &entry, NativeTarget::Vial).is_err());
}

#[test]
fn native_override_entlayout_apply_writes_full_fork_and_local_backup() {
    let _storage = crate::app::app_storage::ScopedTempConfig::new();
    use crate::rynk::session::{RynkSession, testing::{board, link, Stored}};
    use rmk_types_rynk::fork::Fork;
    let a = Action::Key(KeyCode::Hid(HidKeyCode::A));
    let b = Action::Key(KeyCode::Hid(HidKeyCode::B));
    let mut source = Fork::new(KeyAction::TapHold(a, b, 7), KeyAction::TapHold(b, a, 9),
        KeyAction::TapHold(a, b, 11), Default::default(), Default::default(), Default::default(), true);
    source.match_any.leds = source.match_any.leds.with_caps_lock(true);
    source.layers = 0x10001;
    let mut author = app_with(vec![4.into(); 3]);
    author.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&source).0];
    author.key_override_entries[0].replacement = KeyBinding::Rynk(KeyAction::TapHold(b, a, 13));
    let document = exported(&author);
    let mut stored = Stored::new(1, 3, 1);
    stored.capabilities.max_forks = 1;
    stored.forks = vec![source];
    let (board, stored) = board(stored);
    let session = RynkSession::new(link("entlayout-native-override-full-path", &board));
    let mut target = app_with(vec![4.into(); 3]);
    target.hid_device = Some(session.into());
    target.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&source).0];
    target.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Rynk;
    target.keycode_picker.rynk_board = true;
    target.keycode_picker.supports_rmk_native_key_actions = true;
    target.keycode_picker.layer_count = 1;
    target.layer_count = 1;
    let mapping = target.entlayout_import_mapping(&document).unwrap();
    let (failures, _) = target.apply_entlayout_firmware_state(&document, &mapping).unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    target.apply_entlayout_local_state(&document, &mapping, false).unwrap();
    let expected = Fork { positive_output: KeyAction::TapHold(b, a, 13), ..source };
    assert!(crate::rynk::dynamic::identical_fork(&stored.lock().unwrap().forks[0], &expected));
    let backup = exported(&target);
    let restored = entkey_override_model(backup.version, &backup.data.key_overrides.entries[0], NativeTarget::Rynk).unwrap();
    assert!(crate::rynk::dynamic::identical_fork(&crate::rynk::dynamic::fork(&restored).unwrap(), &expected));
}

#[test]
fn vial_override_import_rejects_late_native_payload_before_keymap_set() {
    let mut source = app_with(vec![4.into(); 3]);
    source.key_override_entries = vec![KeyOverrideEntry {
        trigger: 4.into(), replacement: 5.into(), layers: u16::MAX,
        options: KeyOverrideOptionsState::from_bits(0x87), ..Default::default()
    }; 2];
    source.key_override_entries[1].replacement = KeyBinding::Rynk(KeyAction::Single(Action::User(180)));
    let document = exported(&source);
    let mut target = app_with(vec![5.into(); 3]);
    target.key_override_entries = vec![KeyOverrideEntry::default(); 2];
    target.layer_count = 1;
    target.keycode_picker.layer_count = 1;
    let (hid, recorder) = crate::hid::HidDevice::test_device();
    target.hid_device = Some(hid.into());
    let mapping = target.entlayout_import_mapping(&document).unwrap();
    assert!(preflight_vial_entlayout(target.hid_device.as_ref().unwrap(), &document).is_err());
    assert!(target.apply_entlayout_firmware_state(&document, &mapping).is_err());
    assert!(recorder.requests().is_empty(), "late native override must stop even earlier keymap writes");
    assert_eq!(target.layout.as_ref().unwrap().layers[0], vec![KeyBinding::Vial(5); 3]);
}
