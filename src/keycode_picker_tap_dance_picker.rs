use super::*;

// Mutation stays here; admission belongs to the shared device binding policy.
impl KeycodePicker {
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
        let mut picker = KeycodePicker {
            custom_keycodes: vec![("TEST".into(), "Test".into(), "Test action".into(), 0x7E00)],
            tap_dance_entries: vec![TapDanceEntry::default()],
            ..Default::default()
        };
        for field in 0..=3 {
            picker.open_tap_dance_field_picker(0, field);
            assert!(picker.picker_value_supported(0x7E00));
            assert!(!picker.picker_value_supported(0x7E01));
            picker.cancel_picker_selection(false);
        }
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
