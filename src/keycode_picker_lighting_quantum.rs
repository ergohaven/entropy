use super::*;

// Lighting controls of the RGB tab: caption, shared catalog name, tooltip.
const BACKLIGHT_KEYS: &[(&str, &str, &str)] = &[
    ("Toggle", "BL_TOGG", "Toggle backlight on/off"),
    (
        "Cycle",
        "BL_STEP",
        "Cycle through backlight brightness levels",
    ),
    ("Breathing", "BL_BRTG", "Toggle breathing effect on/off"),
    ("On", "BL_ON", "Turn backlight on"),
    ("Off", "BL_OFF", "Turn backlight off"),
    ("Brightness -", "BL_DEC", "Decrease backlight brightness"),
    ("Brightness +", "BL_INC", "Increase backlight brightness"),
];

// QMK rgblight.
const RGB_UNDERGLOW_KEYS: &[(&str, &str, &str)] = &[
    ("Toggle", "RGB_TOG", "Toggle RGB lighting on/off"),
    (
        "Prev Mode",
        "RGB_RMOD",
        "Switch to previous RGB animation mode",
    ),
    ("Next Mode", "RGB_MOD", "Switch to next RGB animation mode"),
    ("Hue -", "RGB_HUD", "Decrease color hue"),
    ("Hue +", "RGB_HUI", "Increase color hue"),
    ("Saturation -", "RGB_SAD", "Decrease color saturation"),
    ("Saturation +", "RGB_SAI", "Increase color saturation"),
    ("Brightness -", "RGB_VAD", "Decrease brightness"),
    ("Brightness +", "RGB_VAI", "Increase brightness"),
    ("Speed -", "RGB_SPD", "Decrease animation speed"),
    ("Speed +", "RGB_SPI", "Increase animation speed"),
    // The existing Effect captions are aliases of mode stepping, not extra wires.
    ("Effect -", "RGB_RMOD", "Previous RGB effect"),
    ("Effect +", "RGB_MOD", "Next RGB effect"),
];

// These are RGBLight presets, not RGB Matrix modes. Their catalog requirement
// remains Unknown until a genuine per-effect availability report exists.
const RGB_UNDERGLOW_MODE_KEYS: &[(&str, &str, &str)] = &[
    (
        "Plain",
        "RGB_M_P",
        "RGB underglow: solid color, no animation",
    ),
    (
        "Breathe",
        "RGB_M_B",
        "RGB underglow: breathing effect — smooth brightness fade",
    ),
    (
        "Rainbow",
        "RGB_M_R",
        "RGB underglow: rainbow gradient across all LEDs",
    ),
    (
        "Swirl",
        "RGB_M_SW",
        "RGB underglow: swirling rainbow pattern",
    ),
    (
        "Snake",
        "RGB_M_SN",
        "RGB underglow: snake animation moving across LEDs",
    ),
    (
        "Knight",
        "RGB_M_K",
        "RGB underglow: Knight Rider scanning effect",
    ),
    (
        "Xmas",
        "RGB_M_X",
        "RGB underglow: alternating red and green like Christmas lights",
    ),
    (
        "Gradient",
        "RGB_M_G",
        "RGB underglow: static gradient effect",
    ),
    (
        "Test",
        "RGB_M_T",
        "RGB underglow: test mode — cycles through R, G, B",
    ),
];

const RGB_MATRIX_CONTROL_KEYS: &[(&str, &str, &str)] = &[
    ("On", "RM_ON", "Turn RGB Matrix on"),
    ("Off", "RM_OFF", "Turn RGB Matrix off"),
    ("Toggle", "RM_TOGG", "Toggle RGB Matrix on/off"),
    ("Previous", "RM_PREV", "Previous RGB Matrix animation"),
    ("Next", "RM_NEXT", "Next RGB Matrix animation"),
    ("Hue -", "RM_HUED", "Decrease RGB Matrix hue"),
    ("Hue +", "RM_HUEU", "Increase RGB Matrix hue"),
    ("Saturation -", "RM_SATD", "Decrease RGB Matrix saturation"),
    ("Saturation +", "RM_SATU", "Increase RGB Matrix saturation"),
    ("Brightness -", "RM_VALD", "Decrease RGB Matrix brightness"),
    ("Brightness +", "RM_VALU", "Increase RGB Matrix brightness"),
    ("Speed -", "RM_SPDD", "Decrease RGB Matrix animation speed"),
    ("Speed +", "RM_SPDU", "Increase RGB Matrix animation speed"),
];

impl KeycodePicker {
    /// Lighting controls in the order the RGB tab shows them. The long
    /// caption stays searchable as an alias of the compact keycap label.
    pub(super) fn rgb_rows(&self) -> Vec<PickerRow> {
        let sections: [(&'static str, &[(&str, &str, &str)]); 4] = [
            ("key_picker_text.backlight", BACKLIGHT_KEYS),
            ("key_picker_text.rgb_underglow", RGB_UNDERGLOW_KEYS),
            ("key_picker_text.rgb_underglow", RGB_UNDERGLOW_MODE_KEYS),
            (
                "key_picker_text.rgb_matrix_controls",
                RGB_MATRIX_CONTROL_KEYS,
            ),
        ];
        let mut rows = Vec::new();
        for (heading_key, keys) in sections {
            let heading = crate::i18n::tr_catalog(self.language, heading_key);
            for (label, name, tip) in keys {
                let Some(key) = crate::keycode::KEYCODES
                    .iter()
                    .find(|key| key.name == *name)
                else {
                    continue;
                };
                if !self.picker_value_supported(key.value) {
                    continue;
                }
                rows.push(
                    self.vial_row(
                        KeycodeTab::Rgb,
                        heading,
                        key.value,
                        picker_action_label(label),
                        crate::i18n::tr_catalog(self.language, tip),
                    )
                    .with_aliases(*label),
                );
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_support::LightingBackend;

    fn row_values(picker: &KeycodePicker) -> Vec<u16> {
        picker
            .rgb_rows()
            .iter()
            .map(|row| match row.action {
                PickerAction::Assign(crate::keyboard::KeyBinding::Vial(value)) => value,
                _ => panic!("lighting rows must assign catalog Vial keycodes"),
            })
            .collect()
    }

    #[test]
    fn lighting_rows_keep_control_order_with_correct_backend_wires() {
        let underglow = vec![
            0x7820, 0x7822, 0x7821, 0x7824, 0x7823, 0x7826, 0x7825, 0x7828, 0x7827, 0x782A, 0x7829,
            0x7822, 0x7821,
        ];
        let mut combined = vec![0x7802, 0x7805, 0x7806, 0x7800, 0x7801, 0x7803, 0x7804];
        combined.extend_from_slice(&underglow);
        let matrix = vec![
            0x7840, 0x7841, 0x7842, 0x7844, 0x7843, 0x7846, 0x7845, 0x7848, 0x7847, 0x784A, 0x7849,
            0x784C, 0x784B,
        ];
        for (lighting_backend, expected) in [
            (LightingBackend::Unknown, vec![]),
            (LightingBackend::RgbLight, underglow),
            (LightingBackend::BacklightRgbLight, combined),
            (LightingBackend::RgbMatrix, matrix),
        ] {
            let mut picker = KeycodePicker {
                supports_rgb: true,
                lighting_backend,
                ..Default::default()
            };
            picker.open_full_key_picker(KeycodeTab::Rgb);
            assert_eq!(row_values(&picker), expected, "{lighting_backend:?}");
            // Compiled presets are not proven by a lighting backend declaration.
            assert!(row_values(&picker)
                .iter()
                .all(|value| !(0x782B..=0x7834).contains(value)));
            picker.supports_rgb = false;
            assert!(picker.rgb_rows().is_empty());
        }
    }

    #[test]
    fn lighting_rows_require_backend_evidence_not_just_rgb() {
        let picker = KeycodePicker {
            supports_rgb: true,
            lighting_backend: LightingBackend::Unknown,
            ..Default::default()
        };
        assert!(picker.rgb_rows().is_empty());
    }
}
