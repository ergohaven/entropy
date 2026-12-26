//! Admission derives from the active typed request and the live destination
//! owner. This module owns no session, return navigation, draft or permission.
use super::*;
use crate::keyboard::KeyBinding;
use std::hash::{Hash, Hasher};

impl KeycodePicker {
    /// A target is useful to backend capability checks even without a request;
    /// it is never evidence that an inactive picker may author a binding.
    pub(super) fn picker_assignment_target(&self) -> BindingTarget {
        match self.picker_destination() {
            Some(PickerDestination::External { target, .. }) => target,
            Some(PickerDestination::MacroStep { .. } | PickerDestination::MacroAppend { .. }) => {
                match self.macro_destination_kind() {
                    Some(MacroKeyPickKind::Down | MacroKeyPickKind::Up) => BindingTarget::MacroHold,
                    _ => BindingTarget::Macro,
                }
            }
            Some(PickerDestination::TapDanceField { .. }) => BindingTarget::TapDance,
            None => BindingTarget::Key,
        }
    }

    pub(super) fn contextual_key_pick(&self) -> bool {
        match (self.picker_destination(), self.picker_phase()) {
            (None, _) => false,
            (
                Some(PickerDestination::External {
                    target: BindingTarget::Key,
                    grammar: PickerGrammar::Full,
                    ..
                }),
                Some(PickerPhase::Action | PickerPhase::ResourceSlots(_)),
            ) => false,
            _ => true,
        }
    }

    fn picker_destination_valid(&self) -> bool {
        match self.picker_destination() {
            Some(PickerDestination::External { .. }) => true,
            Some(PickerDestination::MacroStep { slot, .. } | PickerDestination::MacroAppend { slot, .. }) => {
                slot < self.macro_count && self.macro_destination_kind().is_some()
            }
            Some(PickerDestination::TapDanceField { slot, .. }) => {
                slot < self.tap_dance_entries.len()
            }
            None => false,
        }
    }

    /// Host endpoint qualification applies only to an external request. Actual
    /// native target support stays with the backend admission owner; it neither
    /// establishes destination identity nor depends on the composition phase.
    pub(super) fn native_context_actions_available(&self) -> bool {
        if !self.picker_destination_valid() {
            return false;
        }
        match self.picker_destination() {
            Some(PickerDestination::External {
                target,
                grammar: PickerGrammar::Full,
                native_endpoint: true,
            }) => self.binding_target_native_actions_available(target),
            Some(PickerDestination::TapDanceField { .. }) => {
                self.tap_dance_native_actions_available()
            }
            _ => false,
        }
    }

    pub(super) fn context_universal_symbols_available(&self) -> bool {
        self.supports_universal_symbols
            && (self.native_context_actions_available()
                || (self.picker_destination_valid()
                    && self.picker_assignment_target() == BindingTarget::Macro
                    && crate::universal_symbols::CONTROLS
                        .iter()
                        .map(|item| item.user_id)
                        .chain(
                            crate::universal_symbols::SYMBOLS
                                .iter()
                                .map(|item| item.user_id),
                        )
                        .any(|id| {
                            self.binding_support(
                                KeyBinding::Vial(0x7E00 | u16::from(id)),
                                BindingTarget::Macro,
                            )
                            .is_supported()
                        })))
    }

    pub(super) fn context_universal_letters_available(&self) -> bool {
        self.supports_universal_russian_letters
            && (self.native_context_actions_available()
                || (self.picker_destination_valid()
                    && self.picker_assignment_target() == BindingTarget::Macro
                    && crate::universal_symbols::RUSSIAN_LETTERS
                        .iter()
                        .any(|item| {
                            self.binding_support(
                                KeyBinding::Vial(0x7E00 | u16::from(item.user_id)),
                                BindingTarget::Macro,
                            )
                            .is_supported()
                        })))
    }

    /// Only the macro codec's supported universal USER aliases may change
    /// representation. Every other native payload remains lossless or refused.
    fn picker_project_binding(&self, binding: KeyBinding) -> Option<KeyBinding> {
        if self.macro_step_destination().is_none() || matches!(binding, KeyBinding::Vial(_))
        {
            return Some(binding);
        }
        if self.action_capabilities().uses_qmk_ruen_macro_slots() {
            return None; // QMK rows carry their advertised Vial slot directly.
        }
        let id = match binding {
            KeyBinding::Rmk(action) => crate::universal_symbols::user_id(action),
            KeyBinding::Rynk(rmk_types_rynk::action::KeyAction::Single(
                rmk_types_rynk::action::Action::User(id),
            )) => crate::universal_symbols::binding(id)
                .rmk_action()
                .and_then(crate::universal_symbols::user_id),
            _ => None,
        }?;
        Some(KeyBinding::Vial(0x7E00 | u16::from(id)))
    }

    /// Destination grammar and actual codec/firmware admission are identical for
    /// a raw action and a completed composition. No phase may bypass either.
    fn picker_completed_binding_allowed(&self, binding: KeyBinding) -> bool {
        if !self.picker_destination_valid()
            || (!matches!(binding, KeyBinding::Vial(_)) && !self.native_context_actions_available())
            || !self
                .binding_support(binding, self.picker_assignment_target())
                .is_supported()
        {
            return false;
        }
        match self.picker_destination() {
            Some(PickerDestination::External {
                grammar: PickerGrammar::Full,
                ..
            }) => true,
            Some(PickerDestination::External {
                grammar: PickerGrammar::Regular { modifiers },
                ..
            }) => {
                let KeyBinding::Vial(value) = binding else {
                    return false;
                };
                value == 0
                    || self.is_regular_key_pick_value(value)
                    || (modifiers
                        && (matches!(value, 0x00E0..=0x00E7)
                            || ((0x0100..0x2000).contains(&value)
                                && self.is_regular_key_pick_value(value & 0x00FF))))
            }
            Some(PickerDestination::MacroStep { .. } | PickerDestination::MacroAppend { .. }
                | PickerDestination::TapDanceField { .. }) => true,
            None => false,
        }
    }

    fn picker_composition_key_allowed(&self, value: u16, is_mt: bool) -> bool {
        match self.picker_destination() {
            Some(PickerDestination::MacroStep { .. } | PickerDestination::MacroAppend { .. }) => KEYCODES
                .iter()
                .any(|key| key.value == value && is_mod_key_tap_key_choice(key)),
            Some(PickerDestination::External {
                grammar: PickerGrammar::Regular { modifiers, .. },
                ..
            }) => modifiers && self.is_regular_key_pick_value(value),
            Some(PickerDestination::External {
                grammar: PickerGrammar::Full,
                ..
            } | PickerDestination::TapDanceField { .. }) => {
                matches!(value, 0x00E0..=0x00E7)
                    || KEYCODES.iter().any(|key| {
                        key.value == value && self.pending_quantum_key_supported(key, is_mt)
                    })
                    || (is_mt
                        && self.native_context_actions_available()
                        && (0x7700..=0x77FF).contains(&value))
            }
            None => false,
        }
    }

    /// Validate a displayed/raw choice and its pending completed payload without
    /// changing either. Composition and destination mutation stay at the session
    /// dispatcher, which receives the raw (possibly codec-projected) choice.
    pub(super) fn picker_binding_in_context(&self, binding: KeyBinding) -> Option<KeyBinding> {
        let phase = self.picker_phase()?;
        let binding = self.picker_project_binding(binding)?;
        if !self.picker_completed_binding_allowed(binding) {
            return None;
        }
        match phase {
            PickerPhase::ModifierKey { base } | PickerPhase::TapKey { base, .. } => {
                let KeyBinding::Vial(value) = binding else {
                    return None;
                };
                let is_mt = matches!(phase, PickerPhase::TapKey { .. });
                if !self.picker_composition_key_allowed(value, is_mt) {
                    return None;
                }
                let composed = self.quantum_pending_binding(base, value, is_mt)?;
                self.picker_completed_binding_allowed(composed)
                    .then_some(binding)
            }
            PickerPhase::Layer { base } => {
                let KeyBinding::Vial(value) = binding else {
                    return None;
                };
                let same_operation = (0..self.layer_count.min(32)).any(|layer| {
                    crate::action_support::layer_builder_value(base, layer) == Some(value)
                });
                same_operation.then_some(binding)
            }
            PickerPhase::Action | PickerPhase::ResourceSlots(_) => Some(binding),
        }
    }

    pub(super) fn picker_action_in_context(&self, action: PickerAction) -> Option<PickerAction> {
        if !self.picker_destination_valid() || !self.picker_action_firmware_supported(action) {
            return None;
        }
        if let PickerAction::Assign(binding) = action {
            return self
                .picker_binding_in_context(binding)
                .map(PickerAction::Assign);
        }
        let composing = !matches!(
            self.picker_phase()?,
            PickerPhase::Action | PickerPhase::ResourceSlots(_)
        );
        let allowed = match action {
            PickerAction::Assign(_) => unreachable!(),
            PickerAction::PickModKey(base) | PickerAction::PickModTap(base) if !composing => {
                let is_mt = matches!(action, PickerAction::PickModTap(_));
                KEYCODES.iter().any(|key| {
                    (if is_mt {
                        is_8bit_tap_key_choice(key)
                    } else {
                        is_mod_key_tap_key_choice(key)
                    }) && self.picker_composition_key_allowed(key.value, is_mt)
                        && self.picker_completed_binding_allowed(key.value.into())
                        && self
                            .quantum_pending_binding(base, key.value, is_mt)
                            .is_some_and(|binding| self.picker_completed_binding_allowed(binding))
                })
            }
            PickerAction::PickLayer(base) if !composing => {
                (0..self.layer_count.min(32)).any(|layer| {
                    let Some(value) = crate::action_support::layer_builder_value(base, layer) else {
                        return false;
                    };
                    if base == 0x4000 {
                        KEYCODES.iter().any(|key| {
                            is_8bit_tap_key_choice(key)
                                && self.picker_composition_key_allowed(key.value, true)
                                && self.picker_completed_binding_allowed(key.value.into())
                                && self
                                    .quantum_pending_binding(
                                        base | ((layer as u16) << 8),
                                        key.value,
                                        true,
                                    )
                                    .is_some_and(|binding| {
                                        self.picker_completed_binding_allowed(binding)
                                    })
                        })
                    } else {
                        self.picker_completed_binding_allowed(KeyBinding::Vial(value))
                    }
                })
            }
            PickerAction::ChooseSlot(AdvancedSlotKind::Macro) => (0..self.macro_count.min(256))
                .any(|slot| {
                    self.picker_binding_in_context(KeyBinding::Vial(0x7700 + slot as u16))
                        .is_some()
                }),
            PickerAction::ChooseSlot(AdvancedSlotKind::TapDance) => {
                (0..self.tap_dance_entries.len().min(256)).any(|slot| {
                    self.picker_binding_in_context(KeyBinding::Vial(0x5700 + slot as u16))
                        .is_some()
                })
            }
            _ => false,
        };
        allowed.then_some(action)
    }

    pub(super) fn picker_context_fingerprint(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.picker_destination().hash(&mut hasher);
        // Debug retains the full original native profile, including timing that
        // must not be reduced to the action's display projection. Nothing is stored separately.
        format!("{:?}", self.picker_phase()).hash(&mut hasher);
        self.macro_destination_kind().hash(&mut hasher);
        self.picker_destination_valid().hash(&mut hasher);
        self.native_context_actions_available().hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qmk_picker() -> KeycodePicker {
        KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Qmk,
            layer_count: 4,
            macro_count: 2,
            supports_macro: true,
            supports_tap_dance: true,
            tap_dance_entries: vec![TapDanceEntry::default()],
            ..Default::default()
        }
    }

    #[test]
    fn inactive_picker_has_no_assignment_authorship() {
        let mut picker = qmk_picker();
        assert!(picker.picker_destination().is_none());
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        assert!(picker
            .picker_action_in_context(PickerAction::PickModKey(0x0100))
            .is_none());
        picker.set_assignment_target(BindingTarget::Encoder);
        picker.set_native_endpoint_permission(true);
        assert!(picker.picker_destination().is_none());
        assert!(!picker.native_context_actions_available());
        assert!(!picker.context_universal_symbols_available());
        assert!(picker
            .binding_support(4.into(), BindingTarget::Key)
            .is_supported());
    }

    #[test]
    fn context_identity_does_not_follow_the_native_endpoint_permission() {
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Basic);
        assert!(!picker.contextual_key_pick());
        picker.set_assignment_target(BindingTarget::Key);
        assert!(!picker.contextual_key_pick());
        picker.set_assignment_target(BindingTarget::Encoder);
        picker.rynk_board = true;
        picker.supports_rmk_native_key_actions = true;
        assert_eq!(picker.picker_assignment_target(), BindingTarget::Encoder);
        assert!(picker.contextual_key_pick());
        assert!(!picker.native_context_actions_available());
        picker.set_native_endpoint_permission(true);
        assert!(picker.native_context_actions_available());
        assert_eq!(picker.picker_assignment_target(), BindingTarget::Encoder);
        picker.set_assignment_target(BindingTarget::ComboTrigger);
        assert!(!picker.native_context_actions_available());
    }

    #[test]
    fn shared_universal_catalog_projects_only_executable_macro_aliases() {
        let mut picker = qmk_picker();
        picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_macro_step_picker(0, 0);
        picker.supports_macro_ext_keycodes = true;
        picker.supports_universal_macros = true;
        picker.supports_universal_symbols = true;
        picker.supports_universal_russian_letters = true;
        assert_eq!(picker.picker_assignment_target(), BindingTarget::Macro);
        assert!(!picker.native_context_actions_available());
        assert!(picker.context_universal_symbols_available());
        assert!(picker.context_universal_letters_available());
        let symbol = crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        assert_eq!(
            picker.picker_binding_in_context(symbol),
            Some(KeyBinding::Vial(0x7E90))
        );
        assert_eq!(
            picker.picker_binding_in_context(KeyBinding::Vial(0x7E90)),
            Some(KeyBinding::Vial(0x7E90))
        );
        assert_eq!(
            picker.picker_action_in_context(PickerAction::Assign(symbol)),
            Some(PickerAction::Assign(KeyBinding::Vial(0x7E90)))
        );
        for id in [0xB4, 0xB5, 0xB6, 0xB7] {
            assert!(picker
                .picker_binding_in_context(crate::universal_symbols::binding(id))
                .is_none());
        }
        picker.macro_actions[0][0] = MacroAction::Down(4);
        assert_eq!(picker.picker_assignment_target(), BindingTarget::MacroHold);
        assert!(!picker.context_universal_symbols_available());
        assert!(!picker.context_universal_letters_available());
        assert!(picker.picker_binding_in_context(symbol).is_none());
        picker.macro_actions[0][0] = MacroAction::Tap(4);
        picker.supports_universal_macros = false;
        assert!(!picker.context_universal_symbols_available());
        assert!(picker.picker_binding_in_context(symbol).is_none());
    }

    #[test]
    fn macro_composer_checks_both_raw_and_composed_codec_actions() {
        let mut picker = qmk_picker();
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_macro_step_picker(0, 0);
        assert!(picker.picker_binding_in_context(4.into()).is_some());
        assert!(!picker.picker_action_supported(PickerAction::PickModKey(0x0100)));
        assert!(picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 }));
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.supports_macro_ext_keycodes = true;
        assert_eq!(picker.picker_binding_in_context(4.into()), Some(4.into()));
        assert_eq!(
            picker.picker_binding_in_context(0x0222.into()),
            Some(0x0222.into())
        );
        assert!(picker.picker_binding_in_context(0x00E0.into()).is_none());
        assert!(picker.picker_binding_in_context(0x7700.into()).is_none());
        assert!(picker.result.is_none());
        assert_eq!(
            picker.picker_phase(),
            Some(PickerPhase::ModifierKey { base: 0x0100 })
        );
    }

    #[test]
    fn tap_dance_choices_follow_the_device_and_output_codec_not_a_field_allowlist() {
        for firmware in [
            crate::action_support::FirmwareFamily::Qmk,
            crate::action_support::FirmwareFamily::Rmk,
            crate::action_support::FirmwareFamily::Rynk,
        ] {
            let mut picker = qmk_picker();
            picker.action_firmware = firmware;
            picker.rynk_board = firmware == crate::action_support::FirmwareFamily::Rynk;
            picker.supports_caps_word = firmware == crate::action_support::FirmwareFamily::Qmk;
            for field in 0..=3 {
                picker.open_tap_dance_field_picker(0, field);
                let layer_mod = crate::action_support::layer_builder_value(0x5003, 2).unwrap();
                let lm = PickerAction::PickLayer(0x5003);
                assert!(picker.tab_rows(KeycodeTab::Modifiers).iter().any(|row| row.action == lm),
                    "LM builder: {firmware:?}, field {field}");
                for value in [layer_mod, 0x5222, 0x5262, 0x52A1, 0x7700] {
                    assert!(picker.picker_binding_in_context(value.into()).is_some(), "{firmware:?}, field {field}, {value:#x}");
                }
                assert!(!picker.picker_value_supported(0x7702));
                assert!(!picker.picker_value_supported(0x5083)); // Layer 4 does not exist.
                assert!(!picker.picker_value_supported(0x5700)); // Cannot nest the gesture engine.
                assert!(!picker.picker_value_supported(0x2104)); // Requires a separate tap/hold lifecycle.
                assert_eq!(picker.picker_value_supported(0x7C73), firmware == crate::action_support::FirmwareFamily::Qmk);
                assert!(picker.begin_picker_phase(PickerPhase::Layer { base: 0x5003 }));
                assert!(picker.assign_picker_binding(layer_mod.into()));
                assert_eq!([
                    picker.tap_dance_entries[0].on_tap,
                    picker.tap_dance_entries[0].on_hold,
                    picker.tap_dance_entries[0].on_double_tap,
                    picker.tap_dance_entries[0].on_tap_hold,
                ][field as usize], layer_mod.into());
            }
        }
    }

    #[test]
    fn tap_dance_fields_share_one_output_contract() {
        let mut picker = qmk_picker();
        for field in 0..=3 {
            picker.open_tap_dance_field_picker(0, field);
            assert_eq!(picker.picker_assignment_target(), BindingTarget::TapDance);
            for value in [0, 4, 0x00E0, 0x0222] {
                assert!(
                    picker.picker_binding_in_context(value.into()).is_some(),
                    "{field}: {value:#x}"
                );
            }
            for value in [0x5260, 0x5220, 0x7700] {
                assert!(picker.picker_binding_in_context(value.into()).is_some());
            }
            for value in [1, 0x2104, 0x4004, 0x52C0, 0x5700] {
                assert!(picker.picker_binding_in_context(value.into()).is_none());
            }
            assert!(!picker.picker_action_supported(PickerAction::PickModTap(0x2100)));
            assert!(!picker
                .picker_action_supported(PickerAction::ChooseSlot(AdvancedSlotKind::TapDance)));
            picker.cancel_picker_selection(false);
        }
    }

    #[test]
    fn tap_dance_native_capability_is_not_the_external_endpoint_flag() {
        let mut picker = qmk_picker();
        picker.supports_rmk_native_key_actions = true;
        picker.supports_rmk_native_tap_dance_actions = true;
        picker.supports_universal_symbols = true;
        let symbol = crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        for field in 0..=3 {
            picker.open_tap_dance_field_picker(0, field);
            assert!(!picker.native_endpoint_permission());
            assert!(picker.native_context_actions_available());
            assert_eq!(
                picker.picker_binding_in_context(symbol),
                Some(symbol),
                "field {field}: {:?}",
                picker.binding_support(symbol, BindingTarget::TapDance)
            );
            assert!(picker.picker_binding_in_context(0x7700.into()).is_some());
            picker.cancel_picker_selection(false);
        }
        picker.open_tap_dance_field_picker(0, 1);
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert!(picker.picker_binding_in_context(symbol).is_none());
        assert_eq!(
            picker.picker_binding_in_context(0x0222.into()),
            Some(0x0222.into())
        );
        picker.begin_picker_phase(PickerPhase::Action);
        picker.supports_rmk_native_tap_dance_actions = false;
        assert!(!picker.native_context_actions_available());
        assert!(picker.picker_binding_in_context(symbol).is_none());
        assert!(picker.picker_binding_in_context(0x7700.into()).is_some());
    }

    #[test]
    fn native_v1_tap_dance_single_keeps_its_payload_in_all_fields() {
        let mut picker = qmk_picker();
        picker.supports_rmk_native_key_actions = true;
        picker.supports_rmk_native_tap_dance_actions = true;
        let binding = KeyBinding::Rmk(rmk_types::action::KeyAction::Single(
            rmk_types::action::Action::LayerOn(2),
        ));
        picker.open_tap_dance_field_picker(0, 1);
        assert!(picker
            .binding_support(binding, BindingTarget::TapDance)
            .is_supported());
        assert_eq!(picker.picker_binding_in_context(binding), Some(binding));
        picker.cancel_picker_selection(false);
        picker.open_tap_dance_field_picker(0, 0);
        assert_eq!(picker.picker_binding_in_context(binding), Some(binding));
    }

    #[test]
    fn override_replacement_follows_the_firmware_execution_path() {
        let mut picker = qmk_picker();
        picker.open_key_override_replacement_picker();
        assert!(picker.picker_value_supported(0x0090), "QMK can register KC_LANG1 directly");
        assert!(!picker.picker_value_supported(0x5042), "QMK replacement is registered, not dispatched");

        picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
        picker.open_key_override_replacement_picker();
        assert!(picker.picker_action_supported(PickerAction::PickLayer(0x5002)), "RMK executes LM as a Single Fork output");
        assert!(picker.picker_value_supported(0x5042));
        assert!(!picker.picker_value_supported(0x2104), "A held Fork output swap cannot run a second gesture");
    }

    #[test]
    fn regular_choices_keep_the_onboarding_grammar_and_override_uses_action_support() {
        let mut picker = qmk_picker();
        picker.open_regular_key_picker_with_mod_key(false);
        assert!(picker.picker_binding_in_context(4.into()).is_some());
        assert!(picker.picker_binding_in_context(0x00E0.into()).is_none());
        assert!(picker.picker_binding_in_context(0x0222.into()).is_none());
        picker.open_regular_key_picker_with_mod_key(true);
        for value in [0x00E0, 0x0222, 0x0104] {
            assert!(picker.picker_binding_in_context(value.into()).is_some());
        }
        for value in [0x5220, 0x5260, 0x7700, 0x5700, 0x2104] {
            assert!(picker.picker_binding_in_context(value.into()).is_none());
        }
        picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
        picker.open_key_override_replacement_picker();
        assert!(picker.picker_binding_in_context(0x5220.into()).is_some());
        assert!(picker.picker_action_supported(PickerAction::PickLayer(0x5220)));
        assert!(picker.picker_binding_in_context(0x5260.into()).is_some());
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert!(picker.picker_binding_in_context(0x5220.into()).is_none());
        picker.open_key_override_trigger_picker(4);
        assert!(picker.picker_binding_in_context(0.into()).is_none());
        assert!(picker.picker_binding_in_context(0x00E0.into()).is_none());
        assert!(picker.picker_binding_in_context(4.into()).is_some());
    }

    #[test]
    fn global_pending_key_admission_checks_the_completed_destination_without_mutation() {
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Basic);
        picker.begin_picker_phase(PickerPhase::TapKey {
            base: 0x4300,
            original: None,
        });
        picker.layer_count = 2;
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.layer_count = 4;
        assert_eq!(picker.picker_binding_in_context(4.into()), Some(4.into()));
        assert!(picker.picker_binding_in_context(0x5260.into()).is_none());
        assert!(!picker.picker_action_supported(PickerAction::PickModKey(0x0100)));
        assert!(picker.result.is_none());
        assert_eq!(
            picker.picker_phase(),
            Some(PickerPhase::TapKey {
                base: 0x4300,
                original: None
            })
        );
    }

    #[test]
    fn common_modifier_builders_keep_macro_and_tap_dance_context() {
        let mut picker = qmk_picker();
        picker.supports_macro_ext_keycodes = true;
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_macro_step_picker(0, 0);
        assert!(picker.picker_action_supported(PickerAction::PickModKey(0x0100)));
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert!(picker.picker_binding_in_context(0x00E0.into()).is_none());
        assert_eq!(
            picker.picker_binding_in_context(0x0222.into()),
            Some(0x0222.into())
        );
        picker.supports_macro_ext_keycodes = false;
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.cancel_picker_selection(false);
        picker.open_tap_dance_field_picker(0, 1);
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert_eq!(picker.picker_assignment_target(), BindingTarget::TapDance);
        assert_eq!(picker.picker_binding_in_context(4.into()), Some(4.into()));
        picker.begin_picker_phase(PickerPhase::Action);
        assert_eq!(
            picker.picker_binding_in_context(0x0222.into()),
            Some(0x0222.into())
        );
        assert!(picker.picker_binding_in_context(0x7700.into()).is_some());
    }

    #[test]
    fn invalid_editor_targets_are_rejected_without_falling_back_to_key() {
        let mut picker = qmk_picker();
        picker.open_tap_dance_field_picker(1, 0);
        assert!(picker.picker_destination().is_none());
        picker.open_tap_dance_field_picker(0, 4);
        assert!(picker.picker_destination().is_none());
        picker.open_tap_dance_field_picker(0, 0);
        picker.tap_dance_entries.clear();
        assert_eq!(picker.picker_assignment_target(), BindingTarget::TapDance);
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.cancel_picker_selection(false);
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_macro_step_picker(0, 0);
        picker.macro_actions[0].clear();
        assert_eq!(picker.picker_assignment_target(), BindingTarget::Macro);
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.macro_actions[0] = vec![MacroAction::Tap(4)];
        picker.macro_count = 0;
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.macro_count = 1;
        picker.macro_actions[0][0] = MacroAction::Text("not a key step".into());
        assert!(picker.picker_binding_in_context(4.into()).is_none());
    }

    #[test]
    fn full_key_resource_editing_and_composition_have_distinct_catalogs() {
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Basic);
        assert!(!picker.contextual_key_pick());
        picker.begin_picker_phase(PickerPhase::ResourceSlots(AdvancedSlotKind::Macro));
        assert!(!picker.contextual_key_pick());
        picker.set_assignment_target(BindingTarget::ComboOutput);
        assert!(picker.contextual_key_pick());
        picker.set_assignment_target(BindingTarget::Key);
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert!(picker.contextual_key_pick());
    }

    #[test]
    fn optional_unknown_support_remains_unknown_and_is_not_authored() {
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Special);
        picker.supports_caps_word = false;
        assert!(matches!(
            picker.binding_support(0x7C73.into(), BindingTarget::Key),
            crate::action_support::Support::Unknown(_)
        ));
        assert!(picker.picker_binding_in_context(0x7C73.into()).is_none());
        picker.supports_caps_word = true;
        assert!(picker.picker_binding_in_context(0x7C73.into()).is_some());
    }

    #[test]
    fn resetting_device_support_revokes_the_request_stack_without_erasing_drafts() {
        let mut picker = qmk_picker();
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_full_key_picker(KeycodeTab::Modifiers);
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        picker.open_macro_step_picker(0, 0);
        picker.selected_tab = KeycodeTab::Special;
        let entries = picker.tap_dance_entries.clone();
        let actions = picker.macro_actions.clone();
        picker.reset_action_support();
        assert!(!picker.is_open());
        assert!(picker.picker_destination().is_none());
        assert!(picker.picker_phase().is_none());
        assert_eq!(picker.selected_tab, KeycodeTab::Special);
        assert_eq!(picker.tap_dance_entries, entries);
        assert_eq!(picker.macro_actions, actions);
        assert!(picker.picker_binding_in_context(4.into()).is_none());
        picker.cancel_picker_selection(false);
        assert!(!picker.is_open());
        assert!(picker
            .binding_support(4.into(), BindingTarget::Key)
            .is_supported());
    }

    #[test]
    fn fingerprint_includes_the_original_native_timing_payload() {
        use crate::keyboard::VialMorseProfile;
        use rmk_types::action::Action;
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Modifiers);
        let original = |raw| {
            Some(KeyBinding::VialTapHold {
                tap: Action::TriggerMacro(0),
                hold: Action::LayerOn(1),
                profile: VialMorseProfile { raw, index: 7 },
            })
        };
        picker.begin_picker_phase(PickerPhase::TapKey {
            base: 0x4100,
            original: original(180),
        });
        let first = picker.picker_context_fingerprint();
        picker.begin_picker_phase(PickerPhase::TapKey {
            base: 0x4100,
            original: original((1u64 << 45) | 180),
        });
        assert_ne!(first, picker.picker_context_fingerprint());
        let timing = picker.picker_context_fingerprint();
        picker.set_native_endpoint_permission(true);
        assert_ne!(timing, picker.picker_context_fingerprint());
    }

    #[test]
    fn context_fingerprint_tracks_macro_kind_and_pending_phase() {
        let mut picker = qmk_picker();
        picker.macro_actions = vec![vec![MacroAction::Tap(4)]];
        picker.open_macro_step_picker(0, 0);
        let tap = picker.picker_context_fingerprint();
        picker.macro_actions[0][0] = MacroAction::Up(4);
        let held = picker.picker_context_fingerprint();
        assert_ne!(tap, held);
        picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
        assert_ne!(held, picker.picker_context_fingerprint());
        assert_eq!(
            picker.picker_context_fingerprint(),
            picker.picker_context_fingerprint()
        );
    }

    #[test]
    fn native_key_override_shared_context_carries_universal_and_rejects_stale_endpoint() {
        let mut picker = qmk_picker();
        picker.rynk_board = true;
        picker.supports_rmk_native_key_actions = true;
        picker.supports_universal_symbols = true;
        let binding = crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        for target in [BindingTarget::OverrideTrigger, BindingTarget::OverrideReplacement] {
            let open = |picker: &mut KeycodePicker| match target {
                BindingTarget::OverrideTrigger => picker.open_native_key_override_trigger_picker(binding),
                _ => picker.open_native_key_override_replacement_picker(binding),
            };
            open(&mut picker);
            assert_eq!(picker.picker_assignment_target(), target);
            assert!(picker.context_universal_symbols_available());
            assert_eq!(picker.picker_binding_in_context(binding), Some(binding));
            assert!(picker.assign_picker_binding(binding));
            assert_eq!(picker.result, Some(binding));
            open(&mut picker);
            picker.rynk_board = false;
            assert!(!picker.assign_picker_binding(binding));
            assert!(picker.result.is_none());
            picker.rynk_board = true;
        }
        picker.reset_action_support();
        assert!(!picker.is_open());
        assert!(!picker.binding_support(binding, BindingTarget::OverrideReplacement).is_supported());
    }

    #[test]
    fn qmk_action_evidence_rebuilds_shared_catalog_without_changing_destination_grammar() {
        let mut picker = qmk_picker();
        picker.open_full_key_picker(KeycodeTab::Special);
        let code = KEYCODES.iter().find(|key| key.requirement == crate::action_support::Requirement::DynamicMacro).unwrap().value;
        assert!(picker.picker_binding_in_context(code.into()).is_none());
        let before = picker.row_fingerprint();
        let mut reply = [0u8; 32];
        reply[4..10].copy_from_slice(b"QMAF\x01\x04");
        reply[10] = crate::firmware_action_evidence::QmkOptionalAction::DynamicMacroRecording as u8;
        picker.action_evidence = crate::firmware_action_evidence::FirmwareActionEvidence::from_vial_dynamic_entries(&reply);
        assert_ne!(before, picker.row_fingerprint());
        assert_eq!(picker.picker_binding_in_context(code.into()), Some(code.into()));
        assert!(picker.tab_rows(KeycodeTab::Special).iter().any(|row| row.action == PickerAction::Assign(code.into())));
        picker.open_key_override_replacement_picker();
        assert!(picker.picker_binding_in_context(code.into()).is_none());
        picker.open_full_key_picker(KeycodeTab::Special);
        picker.reset_action_support();
        assert!(!picker.binding_support(code.into(), BindingTarget::Key).is_supported());
    }

}
