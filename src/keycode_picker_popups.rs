use super::*;

pub(super) fn is_8bit_tap_key_choice(kc: &crate::keycode::Keycode) -> bool {
    kc.value != 0
        && kc.value != 0x0001
        && kc.value < 0x0100
        && !matches!(kc.value, 0x0087..=0x0094)
        && matches!(
            kc.category,
            KeycodeCategory::Basic
                | KeycodeCategory::Function
                | KeycodeCategory::Navigation
                | KeycodeCategory::Numpad
                | KeycodeCategory::Media
                | KeycodeCategory::Mouse
                | KeycodeCategory::Modifier
        )
}

pub(super) fn is_shifted_hid_key_choice(kc: &crate::keycode::Keycode) -> bool {
    (0x0100..0x2000).contains(&kc.value)
        && (kc.value & 0x00FF) != 0
        && matches!(
            kc.category,
            KeycodeCategory::Basic
                | KeycodeCategory::Function
                | KeycodeCategory::Navigation
                | KeycodeCategory::Numpad
        )
}

pub(super) fn is_mod_key_tap_key_choice(kc: &crate::keycode::Keycode) -> bool {
    (is_8bit_tap_key_choice(kc) && !matches!(kc.category, KeycodeCategory::Modifier))
        || is_shifted_hid_key_choice(kc)
}

pub(super) fn picker_shifted_number_label(
    value: u16,
    key_legend_layout: KeyLegendLayout,
) -> Option<String> {
    crate::key_legends::number_row_label(value, key_legend_layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_function_keys_are_regular_popup_choices() {
        for value in 0x0068..=0x0073 {
            let keycode = KEYCODES
                .iter()
                .find(|keycode| keycode.value == value)
                .expect("extended function key should exist in the shared catalog");
            assert!(is_8bit_tap_key_choice(keycode));
            assert!(is_mod_key_tap_key_choice(keycode));
        }
    }
}
