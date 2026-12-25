use super::*;
use crate::keyboard::KeyBinding;
use std::collections::BTreeSet;

fn catalog_picker() -> KeycodePicker {
    let mut picker = KeycodePicker {
        action_firmware: crate::action_support::FirmwareFamily::Qmk,
        language: crate::i18n::Language::English,
        layer_count: 4,
        supports_macro: true,
        macro_count: 1,
        supports_macro_ext_keycodes: true,
        supports_mouse_keys: true,
        supports_combo: true,
        supports_auto_shift: true,
        supports_caps_word: true,
        supports_repeat_key: true,
        supports_alt_repeat_key: true,
        supports_layer_lock: true,
        supports_persistent_default_layer: true,
        supports_rgb: true,
        lighting_backend: crate::action_support::LightingBackend::RgbLight,
        magic_keycodes: crate::keycode::QMK_MAGIC_KEYCODE_ALL_MASK,
        macro_actions: vec![vec![MacroAction::Tap(4)]],
        macro_texts: vec![vec![1, 1, 4]],
        ..Default::default()
    };
    picker.open_full_key_picker(KeycodeTab::Modifiers);
    picker
}

fn actions(rows: &[PickerRow]) -> Vec<PickerAction> {
    rows.iter().flat_map(|row| std::iter::once(row.action).chain(row.secondary)).collect()
}

#[test]
fn modifier_families_cover_every_nonempty_protocol_mask_and_both_sides() {
    let picker = catalog_picker();
    let rows = picker.tab_rows(KeycodeTab::Modifiers);
    let actions = actions(&rows);
    for bits in (1u16..=0x1F).filter(|bits| bits & 0xF != 0) {
        for action in [
            PickerAction::PickModKey(bits << 8),
            PickerAction::PickModTap(0x2000 | bits << 8),
            PickerAction::Assign(KeyBinding::Vial(0x52A0 | bits)),
        ] {
            assert!(actions.contains(&action), "missing generated modifier choice {action:?}");
        }
    }
    for row in rows {
        assert_eq!(picker.picker_action_in_context(row.action), Some(row.action));
        if let Some(secondary) = row.secondary {
            assert_eq!(picker.picker_action_in_context(secondary), Some(secondary));
        }
    }
}

#[test]
fn supported_layer_modifiers_and_persistent_default_have_shared_builders() {
    let picker = catalog_picker();
    let actions = actions(&picker.tab_rows(KeycodeTab::Modifiers));
    assert!(actions.contains(&PickerAction::PickLayer(0x52E0)), "supported persistent default missing");
    for bits in (1u16..=0x1F).filter(|bits| bits & 0xF != 0) {
        assert!(actions.contains(&PickerAction::PickLayer(0x5000 | bits)), "missing LM modifier mask {bits:#x}");
    }
}

#[test]
fn every_admitted_named_catalog_key_has_a_visible_or_secondary_choice() {
    let picker = catalog_picker();
    let actions: Vec<_> = KeycodeTab::VIAL_TABS.iter()
        .flat_map(|tab| actions(&picker.tab_rows(*tab))).collect();
    let missing: Vec<_> = KEYCODES.iter().filter(|key| {
        let action = PickerAction::Assign(KeyBinding::Vial(key.value));
        picker.picker_action_in_context(action).is_some() && !actions.contains(&action)
    }).map(|key| (key.name, key.value)).collect();
    assert!(missing.is_empty(), "admitted catalog keys absent from the shared picker: {missing:?}");
}

#[test]
fn complete_macro_catalog_still_rejects_non_codec_actions_without_mutation() {
    let mut picker = catalog_picker();
    picker.open_macro_step_picker(0, 0);
    let before = (picker.macro_actions.clone(), picker.macro_texts.clone(), picker.macro_names.clone(), picker.macro_descriptions.clone());
    let rows: Vec<_> = KeycodeTab::VIAL_TABS.iter().flat_map(|tab| picker.tab_rows(*tab)).collect();
    let offered = actions(&rows);
    for action in [PickerAction::PickModTap(0x2100), PickerAction::PickLayer(0x4000), PickerAction::PickLayer(0x5001), PickerAction::Assign(KeyBinding::Vial(0x7C00))] {
        assert!(!offered.contains(&action), "macro must not offer {action:?}");
        assert!(picker.picker_action_in_context(action).is_none());
    }
    for bits in (1u16..=0x1F).filter(|bits| bits & 0xF != 0) {
        assert!(offered.contains(&PickerAction::PickModKey(bits << 8)), "macro chord mask {bits:#x} absent");
    }
    assert!(!picker.assign_picker_binding(KeyBinding::Vial(0x5001)));
    assert_eq!((picker.macro_actions.clone(), picker.macro_texts.clone(), picker.macro_names.clone(), picker.macro_descriptions.clone()), before);
    assert!(picker.macro_undo_stack.is_empty());
    assert!(!picker.macros_dirty);
}

#[test]
fn generated_right_chord_reaches_macro_codec_and_existing_dirty_owner() {
    let mut picker = catalog_picker();
    picker.open_macro_step_picker(0, 0);
    let before = (picker.macro_actions.clone(), picker.macro_texts.clone(), picker.macro_names.clone(), picker.macro_descriptions.clone());
    assert!(picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x1D00 }));
    assert!(picker.assign_picker_binding(KeyBinding::Vial(0x0004)));
    assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x1D04)]);
    assert_eq!(decode_macro_actions(&picker.macro_texts[0]), picker.macro_actions[0]);
    assert!(picker.macros_dirty);
    assert!(picker.macro_undo_stack.is_empty(), "the direct setter must retain its existing editor-history ownership");
    assert!(picker.result.is_none());
    assert_ne!((picker.macro_actions.clone(), picker.macro_texts.clone(), picker.macro_names.clone(), picker.macro_descriptions.clone()), before);
}

#[test]
fn shared_catalog_search_tracks_all_direct_modifier_choices() {
    let mut picker = catalog_picker();
    let mods = picker.tab_rows(KeycodeTab::Modifiers);
    let all: BTreeSet<_> = actions(&mods).iter().filter_map(|action| match action {
        PickerAction::PickModKey(base) => Some(*base),
        _ => None,
    }).collect();
    assert_eq!(all.len(), 30);
    picker.search.query = format!("Ctrl Alt {}", crate::keycode::gui_sym());
    picker.refresh_vial_search_results();
    assert!(picker.search.results().iter().any(|row| row.action == PickerAction::PickModKey(0x0D00)), "generated combination must be searchable by its modifier names");
}

#[test]
fn shared_layer_encoder_is_bounded_and_preserves_tap_and_modifier_payloads() {
    use crate::action_support::layer_builder_value;
    for (base, layer, expected) in [(0x500D, 2, 0x504D), (0x501D, 2, 0x505D), (0x51FD, 2, 0x505D), (0x4004, 3, 0x4304), (0x5240, 2, 0x5242), (0x52E0, 31, 0x52FF)] {
        assert_eq!(layer_builder_value(base, layer), Some(expected));
    }
    for (base, layer) in [(0x5000, 0), (0x5010, 0), (0x500D, 16), (0x4004, 16), (0x5240, 32), (0x7C00, 0)] {
        assert_eq!(layer_builder_value(base, layer), None);
    }
}

#[test]
fn generated_layer_mod_selector_click_commits_exact_protocol_bits() {
    let mut picker = catalog_picker();
    picker.perform_picker_action(PickerAction::PickLayer(0x501D));
    assert_eq!(picker.picker_phase(), Some(PickerPhase::Layer { base: 0x501D }));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = |picker: &mut KeycodePicker, events| {
        crate::app::discard_texture_deltas(ctx.run_ui(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 900.0))),
            events, ..Default::default()
        }, |ui| picker.show(ui.ctx(), DeferredPickerDataState::Ready, DeferredPickerDataState::Ready)))
    };
    let _ = frame(&mut picker, vec![]);
    let _ = frame(&mut picker, vec![]);
    let output = frame(&mut picker, vec![]);
    let bounds = output.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
        .find_map(|(_, node)| (node.role() == egui::accesskit::Role::Button && node.label() == Some("Layer 2")).then(|| node.bounds()).flatten())
        .expect("the real shared numeric layer selector must expose Layer 2");
    let pos = egui::pos2(((bounds.x0 + bounds.x1) * 0.5) as f32, ((bounds.y0 + bounds.y1) * 0.5) as f32);
    for pressed in [true, false] {
        let _ = frame(&mut picker, vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        }]);
    }
    assert_eq!(picker.result, Some(KeyBinding::Vial(0x505D)));
    assert!(!picker.is_open());
}
