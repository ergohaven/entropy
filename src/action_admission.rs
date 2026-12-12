//! Admission at authorship/write owners, never at snapshot/export readers.
//! Previous values are evidence only for the exact destination being edited.
use super::*;
use crate::keyboard::KeyBinding;
use crate::keycode_picker::BindingTarget;

pub(super) fn check_assignment_with_picker(
    picker: &KeycodePicker,
    binding: KeyBinding,
    previous: Option<KeyBinding>,
    target: BindingTarget,
) -> Result<(), String> {
    if previous == Some(binding) {
        return Ok(());
    }
    let support = picker.binding_support(binding, target);
    if support.is_supported() {
        Ok(())
    } else {
        let reason = support
            .reason()
            .unwrap_or("firmware support is not established");
        if picker.language == crate::i18n::Language::Russian {
            log::debug!("Action assignment refused: {reason}");
            Err(match support {
                crate::action_support::Support::Unknown(_) => "Назначение отклонено: прошивка не подтверждает поддержку этого действия".into(),
                _ => "Назначение отклонено: действие недоступно для текущей прошивки или выбранного назначения".into(),
            })
        } else {
            Err(format!("Action assignment refused: {reason}"))
        }
    }
}

pub(super) fn check_macro_action_assignments(
    picker: &KeycodePicker,
    bytes: &[u8],
    previous: Option<&[u8]>,
) -> Result<(), String> {
    check_macro_assignments_with_policy(
        picker.action_capabilities(),
        picker.macro_capabilities(),
        bytes,
        previous,
    )
}

pub(super) fn check_macro_assignments_with_policy(
    caps: crate::action_support::Capabilities,
    codec: crate::action_support::MacroCapabilities,
    bytes: &[u8],
    previous: Option<&[u8]>,
) -> Result<(), String> {
    use crate::keycode_picker::MacroAction;
    if previous == Some(bytes) {
        return Ok(());
    }
    let support = crate::action_support::requirement_support(
        crate::action_support::Requirement::Macro,
        &caps,
    );
    if !support.is_supported() {
        return Err(format!(
            "Action assignment refused: {}",
            support.reason().unwrap_or("macro support is unknown")
        ));
    }
    let previous = previous
        .map(crate::keycode_picker::decode_macro_actions)
        .unwrap_or_default();
    for (index, action) in crate::keycode_picker::decode_macro_actions(bytes)
        .into_iter()
        .enumerate()
    {
        if previous.get(index) == Some(&action) {
            continue;
        }
        match action {
            MacroAction::Tap(code) | MacroAction::Down(code) | MacroAction::Up(code) => {
                let held = !matches!(action, MacroAction::Tap(_));
                let support = KeycodePicker::macro_binding_support(code, held, &caps, codec);
                if !support.is_supported() {
                    return Err(format!("Action assignment refused: {}", support.reason().unwrap_or("macro support is unknown")));
                }
            }
            MacroAction::Raw(_) => return Err("Action assignment refused: a new opaque macro operation has no declared firmware support".into()),
            MacroAction::Text(_) | MacroAction::Delay(_) => {}
        }
    }
    Ok(())
}

impl EntropyApp {
    /// A request-local derived view for imported pools/profile layers. It never
    /// replaces or mutates live picker state (including unsaved resource edits).
    pub(super) fn action_admission_view(
        &self,
        layers: usize,
        macros: usize,
        tap_dances: usize,
    ) -> KeycodePicker {
        let source = &self.keycode_picker;
        let caps = source.action_capabilities();
        let mut view = KeycodePicker::default();
        view.language = self.app_settings.language;
        view.action_firmware = caps.firmware;
        view.action_evidence = caps.action_evidence;
        view.rynk_board = source.rynk_board;
        view.supports_rgb = caps.rgb;
        view.lighting_backend = caps.lighting;
        view.supports_mouse_keys = caps.mouse_keys;
        view.supports_macro = caps.macros;
        view.supports_tap_dance = caps.tap_dance;
        view.supports_combo = caps.combo;
        view.supports_auto_shift = caps.auto_shift;
        view.supports_caps_word = caps.caps_word;
        view.supports_repeat_key = caps.repeat_key;
        view.supports_alt_repeat_key = caps.alt_repeat_key;
        view.supports_layer_lock = caps.layer_lock;
        view.supports_persistent_default_layer = caps.persistent_default_layer;
        // These live counts are firmware capacities, not the number of occupied
        // slots. A document may fill empty slots but cannot enlarge the device.
        view.layer_count = layers.min(caps.layers);
        view.macro_count = macros.min(caps.macro_count);
        view.tap_dance_entries
            .resize(tap_dances.min(caps.tap_dance_count), Default::default());
        view.custom_keycodes = source.custom_keycodes.clone();
        view.magic_keycodes = caps.magic_keycodes;
        view.supports_rmk_native_key_actions = source.supports_rmk_native_key_actions;
        view.supports_rmk_native_combo_output = source.supports_rmk_native_combo_output;
        view.supports_rmk_native_tap_dance_actions = source.supports_rmk_native_tap_dance_actions;
        view.supports_macro_ext_keycodes = source.supports_macro_ext_keycodes;
        view.supports_universal_macros = source.supports_universal_macros;
        view.supports_universal_symbols = source.supports_universal_symbols;
        view.supports_universal_russian_letters = source.supports_universal_russian_letters;
        view.supports_extended_russian_letters = source.supports_extended_russian_letters;
        view.supports_universal_numero = source.supports_universal_numero;
        view
    }

    pub(super) fn check_action_assignment(
        &self,
        binding: KeyBinding,
        previous: Option<KeyBinding>,
        target: BindingTarget,
    ) -> Result<(), String> {
        check_assignment_with_picker(&self.keycode_picker, binding, previous, target)
    }

    /// A refusal consumes the user's attempt. `false` from assignment owners is
    /// reserved for a busy transport and must not queue denied actions forever.
    pub(super) fn admit_action_assignment(
        &mut self,
        binding: KeyBinding,
        previous: Option<KeyBinding>,
        target: BindingTarget,
    ) -> bool {
        match self.check_action_assignment(binding, previous, target) {
            Ok(()) => true,
            Err(reason) => {
                self.status_msg = reason;
                false
            }
        }
    }

    pub(super) fn application_control_binding_target(&self, control: usize) -> BindingTarget {
        if self
            .application_layout_target_geometry()
            .is_some_and(|geometry| {
                (0..geometry.encoders()).any(|index| {
                    (0..2).any(|direction| geometry.encoder(index, direction) == Some(control))
                })
            })
        {
            BindingTarget::Encoder
        } else {
            BindingTarget::Key
        }
    }

    pub(super) fn check_application_profile_assignments(
        &self,
        source: &crate::application_layouts::ApplicationLayout,
        previous: Option<&crate::application_layouts::ApplicationLayout>,
        view: &KeycodePicker,
    ) -> Result<(), String> {
        for (layer, codes) in source.layers.iter().enumerate() {
            for control in 0..codes.len() {
                let binding = source.binding(layer, control).ok_or_else(|| {
                    "Action assignment refused: incomplete application profile".to_owned()
                })?;
                if binding
                    == KeyBinding::Vial(
                        crate::application_layouts::APPLICATION_LAYOUT_UNSET_KEYCODE,
                    )
                {
                    continue;
                }
                check_assignment_with_picker(
                    view,
                    binding,
                    previous.and_then(|p| p.binding(layer, control)),
                    self.application_control_binding_target(control),
                )?;
            }
        }
        for (layer, stack) in source.encoder_stacks.iter().enumerate() {
            for (index, action) in stack.iter().enumerate() {
                let old = previous
                    .and_then(|p| p.encoder_stacks.get(layer))
                    .and_then(|s| s.get(index));
                for (binding, previous) in [
                    (action.counter_clockwise, old.map(|a| a.counter_clockwise)),
                    (action.clockwise, old.map(|a| a.clockwise)),
                ] {
                    if binding == crate::application_layouts::APPLICATION_LAYOUT_UNSET_KEYCODE {
                        continue;
                    }
                    check_assignment_with_picker(
                        view,
                        binding.into(),
                        previous.map(Into::into),
                        BindingTarget::Encoder,
                    )?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn check_combo_action_assignments(&self) -> Result<(), String> {
        for (index, entry) in self.combo_entries.iter().enumerate() {
            let old = self.combo_synced_entries.get(index);
            for (field, &code) in entry.keys.iter().enumerate() {
                self.check_action_assignment(
                    code.into(),
                    old.map(|e| e.keys[field].into()),
                    BindingTarget::ComboTrigger,
                )?;
            }
            self.check_action_assignment(
                entry.output,
                old.map(|e| e.output),
                BindingTarget::ComboOutput,
            )?;
            if old.is_none_or(|old| old.keys != entry.keys || old.output != entry.output) {
                if let Some(vial) = self.hid_device.as_ref().and_then(|device| device.as_vial()) {
                    for code in entry.keys {
                        vial.validate_vial_magic_keycode(code)
                            .map_err(|error| error.to_string())?;
                    }
                    if let KeyBinding::Vial(code) = entry.output {
                        vial.validate_vial_magic_keycode(code)
                            .map_err(|error| error.to_string())?;
                    } else {
                        vial.preflight_vial_dynamic(entry.output, false)
                            .map_err(|error| error.to_string())?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn check_tap_dance_action_assignments(&self) -> Result<(), String> {
        for (index, entry) in self.keycode_picker.tap_dance_entries.iter().enumerate() {
            let old = self
                .keycode_picker
                .tap_dance_synced_entries
                .get(index)
                .map(|e| [e.on_tap, e.on_hold, e.on_double_tap, e.on_tap_hold]);
            for (field, binding) in [
                entry.on_tap,
                entry.on_hold,
                entry.on_double_tap,
                entry.on_tap_hold,
            ]
            .into_iter()
            .enumerate()
            {
                self.check_action_assignment(
                    binding,
                    old.map(|e| e[field]),
                    BindingTarget::TapDance,
                )?;
            }
            if self.keycode_picker.tap_dance_synced_entries.get(index) != Some(entry) {
                if let Some(vial) = self.hid_device.as_ref().and_then(|device| device.as_vial()) {
                    for binding in [
                        entry.on_tap,
                        entry.on_hold,
                        entry.on_double_tap,
                        entry.on_tap_hold,
                    ] {
                        if let KeyBinding::Vial(code) = binding {
                            vial.validate_vial_magic_keycode(code)
                                .map_err(|error| error.to_string())?;
                        } else {
                            vial.preflight_vial_dynamic(binding, true)
                                .map_err(|error| error.to_string())?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qmk_picker() -> KeycodePicker {
        let mut picker = KeycodePicker::default();
        picker.action_firmware = crate::action_support::FirmwareFamily::Qmk;
        picker.layer_count = 4;
        picker.supports_macro = true;
        picker.macro_count = 2;
        picker
    }

    #[test]
    fn new_unreported_actions_are_denied_but_exact_destination_values_survive() {
        let picker = qmk_picker();
        let binding = KeyBinding::Vial(0x7C53);
        assert!(check_assignment_with_picker(&picker, binding, None, BindingTarget::Key).is_err());
        assert!(
            check_assignment_with_picker(&picker, binding, Some(binding), BindingTarget::Key)
                .is_ok()
        );
        // A value at another position is not passed as destination evidence.
        assert!(
            check_assignment_with_picker(&picker, binding, Some(4.into()), BindingTarget::Key)
                .is_err()
        );
        assert!(
            check_assignment_with_picker(&picker, 0x7700.into(), None, BindingTarget::Key).is_ok()
        );
    }

    #[test]
    fn macro_preservation_is_same_operation_and_same_position_only() {
        let mut picker = qmk_picker();
        picker.supports_macro_ext_keycodes = true;
        let old = [1, 5, 0x53, 0x7C]; // tap an unreported Dynamic Macro action
        assert!(check_macro_action_assignments(&picker, &old, Some(&old)).is_ok());
        assert!(check_macro_action_assignments(&picker, &old, None).is_err());
        let changed = [1, 6, 0x53, 0x7C]; // changing tap to down is new authorship
        assert!(check_macro_action_assignments(&picker, &changed, Some(&old)).is_err());
    }

    #[test]
    fn import_view_cannot_expand_reported_capacity_or_change_dirty_drafts() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let mut app = EntropyApp::new_inert_for_test();
        app.keycode_picker = qmk_picker();
        app.keycode_picker.supports_tap_dance = true;
        app.keycode_picker.tap_dance_entries = vec![crate::keycode_picker::TapDanceEntry {
            on_tap: 0x7C53.into(),
            ..Default::default()
        }];
        app.keycode_picker.tap_dance_dirty = true;
        let draft = app.keycode_picker.tap_dance_entries.clone();
        let view = app.action_admission_view(16, 3, 2);
        assert!(
            check_assignment_with_picker(&view, 0x7701.into(), None, BindingTarget::Key).is_ok()
        );
        assert!(
            check_assignment_with_picker(&view, 0x7702.into(), None, BindingTarget::Key).is_err()
        );
        assert!(
            check_assignment_with_picker(&view, 0x5700.into(), None, BindingTarget::Key).is_ok()
        );
        assert!(
            check_assignment_with_picker(&view, 0x5701.into(), None, BindingTarget::Key).is_err()
        );
        assert_eq!(view.layer_count, 4);
        assert_eq!(
            view.action_capabilities().lighting,
            app.keycode_picker.action_capabilities().lighting
        );
        assert_eq!(app.keycode_picker.macro_count, 2);
        assert_eq!(app.keycode_picker.tap_dance_entries, draft);
        assert!(app.keycode_picker.tap_dance_dirty);
    }
}
