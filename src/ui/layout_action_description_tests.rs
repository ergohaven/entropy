use super::*;

fn example() -> EntropyApp {
    let ctx = egui::Context::default();
    let mut app = EntropyApp::new(&eframe::CreationContext::_new_kittest(ctx));
    app.app_settings.language = crate::i18n::Language::English;
    app.selected_layer = 0;
    app.keycode_picker.macro_names = vec!["Shared name".into(), "Shared name".into()];
    app.keycode_picker.macro_descriptions = vec!["First macro".into(), "Second macro".into()];
    app.keycode_picker.tap_dance_descriptions = vec!["Tap twice".into()];
    app.combo_entries = vec![
        ComboEntry {
            keys: [4, 5, 0, 0].map(crate::keyboard::KeyBinding::Vial),
            layer: Some(0),
            output: 6.into(),
            ..Default::default()
        },
        ComboEntry {
            keys: [4, 0, 0, 0].map(crate::keyboard::KeyBinding::Vial),
            ..Default::default()
        },
    ];
    app.combo_names = vec!["Shared name".into(), String::new()];
    app.combo_descriptions = vec!["Two keys together".into(), " \t ".into()];
    app.key_override_entries = vec![
        KeyOverrideEntry {
            trigger: 4.into(),
            replacement: 7.into(),
            layers: 1,
            options: KeyOverrideOptionsState {
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        },
        KeyOverrideEntry {
            trigger: 4.into(),
            layers: 1,
            ..Default::default()
        },
    ];
    app.key_override_descriptions = vec!["Only with Shift".into(), "Disabled override".into()];
    app.alt_repeat_entries = vec![
        AltRepeatKeyEntry {
            keycode: 4,
            alt_keycode: 8,
            options: AltRepeatKeyOptionsState {
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        },
        AltRepeatKeyEntry {
            keycode: 5,
            alt_keycode: 9,
            ..Default::default()
        },
        AltRepeatKeyEntry {
            alt_keycode: 10,
            options: AltRepeatKeyOptionsState {
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    app.alt_repeat_descriptions = vec![
        "Repeat in reverse".into(),
        "Disabled repeat".into(),
        "Unconfigured repeat".into(),
    ];
    app
}

#[test]
fn layout_hover_shows_conditional_notes_only_at_their_related_keys() {
    let mut app = example();
    app.selected_layer = 0;
    let tip =
        |app: &EntropyApp, code: u16| app.layout_binding_hover_text(code.into(), &[], true, true);
    let first = tip(&app, 4);
    assert!(first.contains("Two keys together"), "{first}");
    assert!(
        first.contains("Rule note: Combo #1 — Shared name"),
        "{first}"
    );
    assert!(!first.contains("Combo #2"), "{first}");
    assert!(first.contains("Only with Shift"), "{first}");
    assert!(!first.contains("Disabled override"));
    assert!(!first.contains("Repeat in reverse"));
    assert!(tip(&app, 5).contains("Two keys together"));
    for unrelated in [0, 1, 6, 7, 8, 9] {
        let unrelated = tip(&app, unrelated);
        assert!(!unrelated.contains("Two keys together"));
        assert!(!unrelated.contains("Only with Shift"));
        assert!(!unrelated.contains("Repeat in reverse"));
    }
    let alt_repeat = tip(&app, 0x7C7A);
    assert!(alt_repeat.contains("Repeat in reverse"), "{alt_repeat}");
    assert!(!alt_repeat.contains("Disabled repeat"));
    assert!(!alt_repeat.contains("Unconfigured repeat"));
    app.selected_layer = 1;
    assert!(!tip(&app, 4).contains("Two keys together"));
    assert!(!tip(&app, 4).contains("Only with Shift"));
}

#[test]
fn alternate_repeat_fallback_is_a_rule_note_on_the_activation_binding_only() {
    let mut app = example();
    app.alt_repeat_entries[2].options.default_to_this_alt_key = true;
    app.alt_repeat_descriptions[2] = "  Fallback route  ".into();
    let tip = |code: u16| app.layout_binding_hover_text(code.into(), &[], false, true);
    let activation = tip(0x7C7A);
    assert!(
        activation.contains("Alt Repeat #3\nFallback route"),
        "{activation}"
    );
    assert!(!tip(0x7C79).contains("Fallback route"));
    assert!(!tip(10).contains("Fallback route"));
    assert!(!tip(4).contains("Two keys together"));
}

#[test]
fn layer_preview_keeps_related_notes_without_emitting_a_second_binding_tooltip() {
    let mut app = example();
    let momentary_layer = 0x5221u16;
    app.combo_entries[0].keys[0] = momentary_layer.into();
    let notes = app.layout_binding_hover_text(momentary_layer.into(), &[], true, false);
    assert_eq!(
        notes,
        "Rule note: Combo #1 — Shared name\nTwo keys together"
    );
    app.selected_layer = 1;
    assert!(app
        .layout_binding_hover_text(momentary_layer.into(), &[], true, false)
        .is_empty());
}

#[test]
fn layout_hover_uses_exact_resource_slots_across_native_and_vial_bindings() {
    use crate::keyboard::{KeyBinding, VialMorseProfile};
    use rmk_types::action::{Action, KeyAction};
    use rmk_types_rynk::action::{Action as RynkAction, KeyAction as RynkKeyAction};
    let app = example();
    for binding in [
        KeyBinding::Vial(0x7701),
        KeyBinding::Rmk(KeyAction::Tap(Action::TriggerMacro(1))),
        KeyBinding::Rynk(RynkKeyAction::Single(RynkAction::TriggerMacro(1))),
        KeyBinding::VialTapHold {
            tap: Action::TriggerMacro(1),
            hold: Action::No,
            profile: VialMorseProfile { raw: 0, index: 0 },
        },
    ] {
        let tip = app.layout_binding_hover_text(binding, &[], true, true);
        assert_eq!(tip.matches("Second macro").count(), 1, "{binding:?}: {tip}");
        assert!(!tip.contains("First macro"), "{binding:?}: {tip}");
    }
    for binding in [
        KeyBinding::Vial(0x5700),
        KeyBinding::Rynk(RynkKeyAction::Morse(0)),
    ] {
        assert!(app
            .layout_binding_hover_text(binding, &[], true, true)
            .contains("Tap twice"));
    }
}

#[test]
fn native_override_hover_uses_full_trigger_and_upper_layer_mask() {
    use crate::keyboard::KeyBinding;
    use rmk_types_rynk::action::{Action, KeyAction};
    use rmk_types_rynk::fork::{Fork, ForkOptions};

    let mut app = example();
    let mut fork = Fork::empty();
    fork.trigger = KeyAction::Single(Action::User(180));
    fork.positive_output = KeyAction::Single(Action::User(181));
    fork.layers = 1 << 18;
    fork.options = ForkOptions::from_bits(0x81);
    app.key_override_entries = vec![crate::rynk::dynamic::key_override_entry(&fork).0];
    app.selected_layer = 18;
    let trigger = KeyBinding::Rynk(fork.trigger);
    assert!(app
        .layout_binding_hover_text(trigger, &[], true, true)
        .contains("Only with Shift"));
    let replacement = KeyBinding::Rynk(fork.positive_output);
    assert!(!app
        .layout_binding_hover_text(replacement, &[], true, true)
        .contains("Only with Shift"));
    app.selected_layer = 2;
    assert!(!app
        .layout_binding_hover_text(trigger, &[], true, true)
        .contains("Only with Shift"));
}
