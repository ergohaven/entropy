//! Focused real-application checks for the typed picker's lifecycle and seams.
//! No device is opened: these exercise the actual picker, codecs, state owners,
//! egui input path, catalog/search and capability reset in the application crate.
use super::*;
use crate::keyboard::KeyBinding;

fn picker_fixture() -> KeycodePicker {
    KeycodePicker {
        action_firmware: crate::action_support::FirmwareFamily::Qmk,
        language: crate::i18n::Language::English,
        layer_count: 4,
        layer_names: vec![
            "Base".into(),
            "Nav".into(),
            "Symbols".into(),
            "Media".into(),
        ],
        macro_count: 1,
        supports_macro: true,
        macro_actions: vec![vec![MacroAction::Tap(4)]],
        macro_texts: vec![Vec::new()],
        macro_names: vec!["Example".into()],
        supports_tap_dance: true,
        tap_dance_entries: vec![TapDanceEntry::default()],
        tap_dance_names: vec!["Example dance".into()],
        ..Default::default()
    }
}

#[test]
fn macro_selection_returns_to_exact_parent_session_and_updates_only_macro() {
    let mut picker = picker_fixture();
    picker.open_full_key_picker(KeycodeTab::Special);
    picker.set_native_endpoint_permission(true);
    picker.perform_picker_action(PickerAction::ChooseSlot(AdvancedSlotKind::Macro));
    assert!(matches!(
        picker.picker_phase(),
        Some(PickerPhase::ResourceSlots(AdvancedSlotKind::Macro))
    ));
    let parent = picker.picker_destination();
    let other_draft = picker.tap_dance_entries.clone();
    picker.open_macro_step_picker(0, 0);
    assert!(matches!(
        picker.picker_destination(),
        Some(PickerDestination::MacroStep { slot: 0, action: 0 })
    ));
    assert!(picker.assign_picker_binding(KeyBinding::Vial(5)));
    assert_eq!(picker.macro_actions[0], vec![MacroAction::Tap(5)]);
    assert!(picker.macros_dirty);
    assert_eq!(picker.tap_dance_entries, other_draft);
    assert!(!picker.tap_dance_dirty);
    assert!(picker.result.is_none());
    assert!(picker.is_open());
    assert_eq!(picker.picker_destination(), parent);
    assert!(picker.native_endpoint_permission());
    assert!(matches!(
        picker.picker_phase(),
        Some(PickerPhase::ResourceSlots(AdvancedSlotKind::Macro))
    ));
    assert_eq!(picker.selected_tab, KeycodeTab::Special);
}

#[test]
fn tap_dance_selection_uses_its_owner_and_preserves_parent_navigation() {
    let mut picker = picker_fixture();
    picker.open_full_key_picker(KeycodeTab::Symbols);
    let parent = picker.picker_destination();
    let macro_draft = picker.macro_actions.clone();
    picker.open_tap_dance_field_picker(0, 0);
    assert!(matches!(
        picker.picker_destination(),
        Some(PickerDestination::TapDanceField { slot: 0, .. })
    ));
    // The existing TD output owner normalizes the physical ISO '#' key.
    assert!(picker.assign_picker_binding(KeyBinding::Vial(0x0032)));
    assert_eq!(
        picker.tap_dance_entries[0].on_tap,
        KeyBinding::Vial(crate::keycode::normalize_output_symbol_keycode(0x0032))
    );
    assert_eq!(picker.tap_dance_entries[0].on_hold, KeyBinding::default());
    assert!(picker.tap_dance_dirty);
    assert_eq!(picker.tap_dance_undo_stack.len(), 1);
    assert_eq!(picker.macro_actions, macro_draft);
    assert!(!picker.macros_dirty);
    assert!(picker.result.is_none());
    assert_eq!(picker.picker_destination(), parent);
    assert_eq!(picker.selected_tab, KeycodeTab::Symbols);
}

#[test]
fn escape_then_cancel_preserves_drafts_and_parent_request() {
    let mut picker = picker_fixture();
    picker.supports_macro_ext_keycodes = true;
    picker.open_full_key_picker(KeycodeTab::Special);
    picker.set_assignment_target(BindingTarget::ComboOutput);
    picker.set_native_endpoint_permission(true);
    let parent = picker.picker_destination();
    let actions = picker.macro_actions.clone();
    let dances = picker.tap_dance_entries.clone();
    picker.open_macro_step_picker(0, 0);
    picker.search.query = "Ctrl".into();
    picker.perform_picker_action(PickerAction::PickModKey(0x0100));
    assert!(matches!(
        picker.picker_phase(),
        Some(PickerPhase::ModifierKey { base: 0x0100 })
    ));
    assert!(picker.search.query.is_empty());
    picker.cancel_picker_selection(true);
    assert!(matches!(picker.picker_phase(), Some(PickerPhase::Action)));
    assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
    assert!(matches!(
        picker.picker_destination(),
        Some(PickerDestination::MacroStep { .. })
    ));
    picker.cancel_picker_selection(false);
    assert_eq!(picker.picker_destination(), parent);
    assert_eq!(picker.selected_tab, KeycodeTab::Special);
    assert!(picker.native_endpoint_permission());
    assert_eq!(picker.macro_actions, actions);
    assert_eq!(picker.tap_dance_entries, dances);
    assert!(!picker.macros_dirty && !picker.tap_dance_dirty);
    assert!(picker.result.is_none());
    picker.close_from_backdrop();
    assert!(!picker.is_open());
    assert!(picker.picker_destination().is_none());
    assert!(picker.picker_phase().is_none());
}

fn key_frame(picker: &mut KeycodePicker, ctx: &egui::Context, modifiers: egui::Modifiers) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 1000.0),
        )),
        events: vec![egui::Event::Key {
            key: egui::Key::M,
            physical_key: Some(egui::Key::M),
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    };
    let _ = crate::app::discard_texture_deltas(ctx.run_ui(input, |ui| {
        picker.show(
            ui.ctx(),
            DeferredPickerDataState::Ready,
            DeferredPickerDataState::Ready,
        )
    }));
}

#[test]
fn physical_capture_and_direct_assignment_use_same_codec_gate() {
    let modifiers = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    let value = egui_key_to_qmk(egui::Key::M, modifiers).unwrap();
    let mut picker = picker_fixture();
    picker.open_macro_step_picker(0, 0);
    assert!(!picker.assign_picker_binding(KeyBinding::Vial(value)));
    assert_eq!(picker.macro_actions[0], vec![MacroAction::Tap(4)]);
    let ctx = egui::Context::default();
    setup_picker_test_fonts(&ctx);
    key_frame(&mut picker, &ctx, modifiers);
    assert!(picker.is_open());
    assert_eq!(picker.macro_actions[0], vec![MacroAction::Tap(4)]);
    assert!(!picker.macros_dirty);
    picker.supports_macro_ext_keycodes = true;
    key_frame(&mut picker, &ctx, modifiers);
    assert!(!picker.is_open());
    assert_eq!(picker.macro_actions[0], vec![MacroAction::Tap(value)]);
    assert!(picker.macros_dirty);
    assert!(picker.result.is_none());
}

#[test]
fn context_change_invalidates_cached_search_and_rejects_stale_click() {
    let mut picker = picker_fixture();
    picker.open_full_key_picker(KeycodeTab::Special);
    picker.search.query = "M0".into();
    picker.refresh_vial_search_results();
    let stale = picker
        .search
        .results()
        .iter()
        .find(|row| row.action == PickerAction::Assign(KeyBinding::Vial(0x7700)))
        .unwrap()
        .clone();
    let old_fingerprint = picker.row_fingerprint();
    picker.open_macro_step_picker(0, 0);
    assert_ne!(old_fingerprint, picker.row_fingerprint());
    picker.search.query = "M0".into();
    picker.refresh_vial_search_results();
    assert!(!picker
        .search
        .results()
        .iter()
        .any(|row| row.action == stale.action));
    picker.perform_picker_action(stale.action);
    assert!(picker.is_open());
    assert_eq!(picker.macro_actions[0], vec![MacroAction::Tap(4)]);
    assert!(!picker.macros_dirty);
    assert!(picker.result.is_none());
}

#[test]
fn device_reset_revokes_session_and_search_without_erasing_drafts() {
    let mut picker = picker_fixture();
    picker.open_full_key_picker(KeycodeTab::Modifiers);
    picker.set_native_endpoint_permission(true);
    picker.open_macro_step_picker(0, 0);
    picker.search.query = "KC_A".into();
    picker.refresh_vial_search_results();
    let actions = picker.macro_actions.clone();
    let dances = picker.tap_dance_entries.clone();
    let tab = picker.selected_tab;
    picker.reset_action_support();
    assert!(!picker.is_open());
    assert!(picker.picker_destination().is_none());
    assert!(picker.picker_phase().is_none());
    assert!(picker.search.query.is_empty());
    assert!(picker.search.results().is_empty());
    assert!(!picker.native_endpoint_permission());
    assert_eq!(picker.selected_tab, tab);
    assert_eq!(picker.macro_actions, actions);
    assert_eq!(picker.tap_dance_entries, dances);
    assert!(!picker.assign_picker_binding(KeyBinding::Vial(5)));
    assert_eq!(picker.macro_actions, actions);
    assert!(!picker.macros_dirty && !picker.tap_dance_dirty);
    assert!(picker.result.is_none());
}
