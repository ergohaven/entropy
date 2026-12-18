use super::*;

// Field grammar and mutation stay here; all choices render in the main picker.
impl KeycodePicker {
    pub(super) fn is_tap_dance_regular_key(&self, value: u16) -> bool {
        KEYCODES.iter().any(|kc| {
            kc.value == value && is_mod_key_tap_key_choice(kc) && !kc.name.starts_with("RGB_")
        })
    }

    fn tap_dance_layer_key_pick_kind(field: TapDanceField) -> MacroKeyPickKind {
        match field {
            TapDanceField::Tap | TapDanceField::DoubleTap => MacroKeyPickKind::Tap,
            TapDanceField::Hold | TapDanceField::TapHold => MacroKeyPickKind::Down,
        }
    }

    fn tap_dance_macros_allowed_in_field(&self, field: TapDanceField) -> bool {
        matches!(field, TapDanceField::Tap | TapDanceField::DoubleTap)
            || self.tap_dance_native_actions_available()
    }

    /// The field owner is the single grammar for raw and composed choices.
    /// Firmware/codec support is intersected by the common context, never
    /// inferred here from a catalog label or a display projection.
    fn tap_dance_value_allowed(&self, value: u16, field: TapDanceField) -> bool {
        value == 0
            || matches!(value, 0x00E0..=0x00E7)
            || self.is_tap_dance_regular_key(value)
            || ((0x0100..0x2000).contains(&value) && self.is_tap_dance_regular_key(value & 0x00FF))
            || ((0x7700..=0x77FF).contains(&value) && self.tap_dance_macros_allowed_in_field(field))
            || self.custom_keycodes.iter().any(|(_, _, _, advertised)| *advertised == value)
            || self.layer_action_value_allowed(value, Self::tap_dance_layer_key_pick_kind(field))
    }

    pub(super) fn tap_dance_binding_allowed(
        &self,
        binding: crate::keyboard::KeyBinding,
        field: TapDanceField,
    ) -> bool {
        use crate::keyboard::KeyBinding;
        use rmk_types_rynk::action::{Action, KeyAction};
        let action = match binding {
            KeyBinding::Vial(value) => return self.tap_dance_value_allowed(value, field),
            KeyBinding::Rmk(action) => {
                // The display bridge rejects native-v1 by design. Inspect its
                // actual Single/No shape and lossless upgrade, not that bridge.
                if !matches!(action, rmk_types::action::KeyAction::No | rmk_types::action::KeyAction::Single(_)) {
                    return false;
                }
                let converted = crate::rynk::native_v1::upgrade_native_v1_key_action(action);
                if !converted.losses.is_empty() {
                    return false;
                }
                converted.action
            }
            KeyBinding::Rynk(action) => action,
            KeyBinding::VialTapHold { .. } => return false,
        };
        if !matches!(action, KeyAction::No | KeyAction::Single(_)) {
            return false;
        }
        if matches!(action, KeyAction::Single(Action::User(id)) if crate::universal_symbols::label_for_user_id(id).is_some()) {
            return true;
        }
        crate::rynk::keycode::exact_vial_keycode(action)
            .is_some_and(|value| self.tap_dance_value_allowed(value, field))
    }

    pub(super) fn tap_dance_native_actions_available(&self) -> bool {
        self.supports_rmk_native_key_actions && self.supports_rmk_native_tap_dance_actions
    }

    pub(super) fn set_tap_dance_field(&mut self, n: usize, field: u8, value: u16) {
        self.set_tap_dance_binding(
            n,
            field,
            crate::keyboard::KeyBinding::Vial(crate::keycode::normalize_output_symbol_keycode(
                value,
            )),
        );
    }

    pub(super) fn set_tap_dance_binding(
        &mut self,
        n: usize,
        field: u8,
        value: crate::keyboard::KeyBinding,
    ) {
        if crate::universal_symbols::binding_contains_extended_russian_letter(value)
            && !self.supports_extended_russian_letters
        {
            return;
        }
        if crate::universal_symbols::binding_contains_numero(value)
            && !self.supports_universal_numero
        {
            return;
        }
        if n >= self.tap_dance_entries.len() {
            return;
        }
        let value = if self.rynk_board {
            match crate::rynk::keycode::rynk_board_binding(value) {
                Some(value) => value,
                None => return,
            }
        } else {
            value
        };
        let current = match self.tap_dance_entries.get(n) {
            Some(td) => match field {
                0 => td.on_tap,
                1 => td.on_hold,
                2 => td.on_double_tap,
                3 => td.on_tap_hold,
                _ => return,
            },
            None => return,
        };
        if current == value {
            return;
        }
        if !self.binding_support(value, BindingTarget::TapDance).is_supported() {
            return;
        }
        self.push_tap_dance_undo(n);
        if let Some(td) = self.tap_dance_entries.get_mut(n) {
            match field {
                0 => td.on_tap = value,
                1 => td.on_hold = value,
                2 => td.on_double_tap = value,
                3 => td.on_tap_hold = value,
                _ => {}
            }
        }
        self.tap_dance_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_dance_custom_keycodes_are_available_for_all_fields() {
        let picker = KeycodePicker {
            custom_keycodes: vec![("TEST".into(), "Test".into(), "Test action".into(), 0x7E00)],
            ..Default::default()
        };
        for field in [TapDanceField::Tap, TapDanceField::Hold, TapDanceField::DoubleTap, TapDanceField::TapHold] {
            assert!(picker.tap_dance_binding_allowed(0x7E00.into(), field), "field {field:?} should allow advertised custom keycodes");
        }
    }

    #[test]
    fn tap_dance_macros_include_rmk_hold_actions() {
        let rmk = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_rmk_native_tap_dance_actions: true,
            ..Default::default()
        };
        let legacy = KeycodePicker::default();
        for field in [TapDanceField::Tap, TapDanceField::Hold, TapDanceField::DoubleTap, TapDanceField::TapHold] {
            assert!(rmk.tap_dance_macros_allowed_in_field(field));
            assert_eq!(
                legacy.tap_dance_macros_allowed_in_field(field),
                matches!(field, TapDanceField::Tap | TapDanceField::DoubleTap)
            );
        }
        assert_eq!(TapDanceField::from_wire(4), None);
    }

    #[test]
    fn tap_dance_native_actions_require_the_target_capability() {
        let available = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_rmk_native_tap_dance_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            ..Default::default()
        };
        assert!(available.tap_dance_native_actions_available());

        for unavailable in [
            KeycodePicker {
                supports_rmk_native_key_actions: false,
                supports_rmk_native_tap_dance_actions: true,
                ..Default::default()
            },
            KeycodePicker {
                supports_rmk_native_key_actions: true,
                supports_rmk_native_tap_dance_actions: false,
                ..Default::default()
            },
        ] {
            assert!(!unavailable.tap_dance_native_actions_available());
        }
    }

    #[test]
    fn universal_symbols_can_be_assigned_to_all_tap_dance_fields() {
        let binding =
            crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_rmk_native_tap_dance_actions: true,
            supports_universal_symbols: true,
            tap_dance_entries: vec![TapDanceEntry::default()],
            ..Default::default()
        };

        for field in 0..=3 {
            picker.set_tap_dance_binding(0, field, binding);
        }

        let entry = &picker.tap_dance_entries[0];
        assert_eq!(entry.on_tap, binding);
        assert_eq!(entry.on_hold, binding);
        assert_eq!(entry.on_double_tap, binding);
        assert_eq!(entry.on_tap_hold, binding);
    }

    #[test]
    fn extended_russian_letters_are_gated_in_all_tap_dance_fields() {
        for rynk_board in [false, true] {
            for id in 0xB5..=0xB7 {
                let binding = crate::universal_symbols::binding(id);
                let mut picker = KeycodePicker {
                    supports_rmk_native_key_actions: true,
                    supports_rmk_native_tap_dance_actions: true,
                    supports_universal_russian_letters: true,
                    tap_dance_entries: vec![TapDanceEntry::default()],
                    rynk_board,
                    ..Default::default()
                };
                for field in 0..=3 {
                    picker.set_tap_dance_binding(0, field, binding);
                }
                assert_eq!(picker.tap_dance_entries[0], TapDanceEntry::default());
                picker.supports_extended_russian_letters = true;
                for field in 0..=3 {
                    picker.set_tap_dance_binding(0, field, binding);
                }
                let entry = &picker.tap_dance_entries[0];
                for actual in [entry.on_tap, entry.on_hold, entry.on_double_tap, entry.on_tap_hold] {
                    if rynk_board {
                        assert_eq!(crate::rynk::keycode::binding_action(actual), Ok(
                            rmk_types_rynk::action::KeyAction::Single(rmk_types_rynk::action::Action::User(id))
                        ));
                    } else {
                        assert_eq!(actual, binding);
                    }
                }
            }
        }
    }

    #[test]
    fn a_rynk_board_takes_tap_dance_picks_as_rynk_actions() {
        let user_id = crate::universal_symbols::USER_SYMBOL_START;
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_rmk_native_tap_dance_actions: true,
            supports_universal_symbols: true,
            tap_dance_entries: vec![TapDanceEntry::default()],
            rynk_board: true,
            ..Default::default()
        };

        picker.set_tap_dance_binding(0, 1, crate::universal_symbols::binding(user_id));

        let on_hold = picker.tap_dance_entries[0].on_hold;
        assert!(!matches!(on_hold, crate::keyboard::KeyBinding::Rmk(_)));
        assert_eq!(
            crate::rynk::keycode::binding_action(on_hold),
            Ok(rmk_types_rynk::action::KeyAction::Single(
                rmk_types_rynk::action::Action::User(user_id)
            ))
        );
    }
}
