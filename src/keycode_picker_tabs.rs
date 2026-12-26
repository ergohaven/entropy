use super::*;

#[derive(Clone, Debug, PartialEq)]
struct OneShotModifierChoice {
    label: String,
    left_value: u16,
    right_value: Option<u16>,
    mod_name: String,
}

fn mod_tap_choices(lgui: &str) -> Vec<(String, u16, Option<u16>, String)> {
    super::keycode_picker_constructors::modifier_mask_pairs()
        .map(|(left, right)| {
            let left_value = 0x2000 | (left << 8);
            (
                picker_mod_tap_label(left_value),
                left_value,
                Some(0x2000 | (right << 8)),
                super::keycode_picker_constructors::modifier_name(left, lgui),
            )
        })
        .collect()
}

fn one_shot_modifier_choices(gui_label: &str, gui_mod_name: &str) -> Vec<OneShotModifierChoice> {
    super::keycode_picker_constructors::modifier_mask_pairs()
        .map(|(left, right)| OneShotModifierChoice {
            label: super::keycode_picker_constructors::one_shot_modifier_label(left, gui_label),
            left_value: 0x52A0 | left,
            right_value: Some(0x52A0 | right),
            mod_name: super::keycode_picker_constructors::modifier_name(
                left,
                if left == 0x0F { gui_mod_name } else { gui_label },
            ),
        })
        .collect()
}

/// Shared Universal Symbols catalog. Context admission projects native actions
/// to codec-specific aliases only where the destination requires them.
pub(super) fn universal_symbol_rows(
    language: crate::i18n::Language,
    supports_numero: bool,
) -> Vec<PickerRow> {
    let tab = KeycodeTab::UniversalSymbols;
    let mut rows = Vec::new();
    for control in crate::universal_symbols::CONTROLS {
        let label = crate::universal_symbols::label_for_user_id(control.user_id)
            .expect("universal symbol control should have a display label");
        rows.push(
            PickerRow::new(
                tab,
                "",
                label,
                crate::i18n::tr_text(language, control.name),
                PickerAction::Assign(crate::universal_symbols::binding(control.user_id)),
            )
            .with_aliases(control.action_label),
        );
    }
    for symbol in crate::universal_symbols::SYMBOLS {
        if symbol.user_id == 0xB4 && !supports_numero {
            continue;
        }
        let label = crate::universal_symbols::label_for_user_id(symbol.user_id)
            .expect("universal symbol should have a display label");
        let tooltip = format!(
            "Universal Symbols: firmware types {} in English and Russian layouts",
            symbol.symbol
        );
        rows.push(
            PickerRow::new(
                tab,
                "",
                label,
                crate::i18n::tr_text(language, &tooltip),
                PickerAction::Assign(crate::universal_symbols::binding(symbol.user_id)),
            )
            .with_aliases(symbol.symbol.to_string()),
        );
    }
    rows
}

/// Universal Russian letters, attributed to the tab and section showing them.
pub(super) fn universal_russian_letter_rows(
    language: crate::i18n::Language,
    tab: KeycodeTab,
    section: &'static str,
    extended: bool,
) -> Vec<PickerRow> {
    crate::universal_symbols::RUSSIAN_LETTERS
        .iter()
        .filter(|letter| letter.user_id <= 0xB3 || extended)
        .map(|letter| {
            let binding = crate::universal_symbols::binding(letter.user_id);
            let label = crate::universal_symbols::label_for_user_id(letter.user_id)
                .expect("universal Russian letter should have a display label");
            let tooltip = binding
                .rmk_action()
                .and_then(crate::universal_symbols::tooltip)
                .unwrap_or_default();
            PickerRow::new(
                tab,
                section,
                label,
                crate::i18n::tr_text(language, &tooltip),
                PickerAction::Assign(binding),
            )
            .with_aliases(letter.letter.to_string())
        })
        .collect()
}

fn device_layer_action_caption(name: &str) -> Option<&'static str> {
    match name {
        "LNEXT" => Some("Layer\nNext"),
        "LPREV" => Some("Layer\nPrev"),
        _ => None,
    }
}

impl KeycodePicker {
    pub(super) fn custom_keycode_pairs(&self) -> Vec<crate::keyboard::CustomKeycode> {
        self.custom_keycodes
            .iter()
            .map(|(name, label, title, _)| crate::keyboard::CustomKeycode {
                name: name.clone(),
                label: label.clone(),
                title: title.clone(),
            })
            .collect()
    }

    /// Share routing between tabs, search, reopening and embedded choosers.
    pub(super) fn custom_keycode_tab(&self, name: &str, label: &str, title: &str) -> KeycodeTab {
        if device_layer_action_caption(name).is_some() {
            return KeycodeTab::Modifiers;
        }
        if !self.supports_rmk_native_key_actions {
            if let Some(presentation) = crate::universal_symbols::qmk_presentation(name, label) {
                return if presentation.russian_letter {
                    KeycodeTab::Special
                } else {
                    KeycodeTab::UniversalSymbols
                };
            }
        }
        if is_bluetooth_custom_keycode(name, label, title) {
            KeycodeTab::Bluetooth
        } else {
            KeycodeTab::Custom
        }
    }

    /// Device-defined keycodes, retaining their original Vial binding values.
    pub(super) fn custom_keycode_rows(&self, bluetooth: bool) -> Vec<PickerRow> {
        let tab = if bluetooth {
            KeycodeTab::Bluetooth
        } else {
            KeycodeTab::Custom
        };
        self.device_keycode_rows(tab, "")
    }

    pub(super) fn device_keycode_rows(
        &self,
        tab: KeycodeTab,
        section: &'static str,
    ) -> Vec<PickerRow> {
        let mut entries: Vec<_> = self
            .custom_keycodes
            .iter()
            .filter(|(name, label, title, value)| {
                self.picker_value_supported(*value)
                    && self.custom_keycode_tab(name, label, title) == tab
            })
            .collect();
        if tab == KeycodeTab::Modifiers {
            // Backward before forward; never reorder the descriptor bindings.
            entries.sort_by_key(|(name, _, _, _)| name != "LPREV");
        }
        if matches!(tab, KeycodeTab::UniversalSymbols | KeycodeTab::Special) {
            // Match RMK display order, never descriptor/firmware slot order.
            entries.sort_by_key(|(name, label, _, _)| {
                crate::universal_symbols::qmk_presentation(name, label)
                    .map(|presentation| presentation.display_order)
                    .unwrap_or(u16::MAX)
            });
        }
        if tab == KeycodeTab::Custom {
            // Presentation only. Require the complete named common mode group;
            // optional side groups follow only when advertised. Never move slots.
            let mode_names = [
                "EH_NORMAL",
                "EH_SNP",
                "EH_SCR",
                "EH_TXT",
                "EH_L_NORMAL",
                "EH_L_SNP",
                "EH_L_SCR",
                "EH_L_TXT",
                "EH_R_NORMAL",
                "EH_USR1",
                "EH_USR2",
                "EH_USR3",
            ];
            if mode_names[..4]
                .iter()
                .all(|name| entries.iter().any(|entry| entry.0 == *name))
            {
                let mut modes = Vec::with_capacity(mode_names.len());
                for name in mode_names {
                    if let Some(index) = entries.iter().position(|entry| entry.0 == name) {
                        modes.push(entries.remove(index));
                    }
                }
                modes.append(&mut entries);
                entries = modes;
            }
        }
        entries
            .into_iter()
            .map(|(name, label, title, value)| {
                let tip = if title.trim().is_empty() {
                    name.as_str()
                } else {
                    title.as_str()
                };
                let caption = device_layer_action_caption(name);
                let row = PickerRow::new(
                    tab,
                    section,
                    caption.unwrap_or(label.as_str()),
                    crate::i18n::tr_text(self.language, tip),
                    PickerAction::Assign(crate::keyboard::KeyBinding::Vial(*value)),
                )
                .with_aliases(name);
                if caption.is_some() {
                    row.with_aliases(label)
                } else {
                    row
                }
            })
            .filter_map(|row| self.picker_row_in_context(row))
            .collect()
    }

    /// Keycodes from the shared table that belong to the tab.
    pub(super) fn keycode_table_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        KEYCODES
            .iter()
            .filter(|kc| tab.vial_matches(kc) && self.vial_keycode_supported(kc))
            .filter_map(|kc| self.picker_row_in_context(self.table_keycode_row(tab, "", kc.value)))
            .collect()
    }

    /// Layer actions. Each opens the layer chooser for its operation.
    pub(super) fn layer_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        let section = tr_picker(self.language, "key_picker.section_layers");
        let mut rows: Vec<_> = crate::action_support::LAYER_OPERATIONS.iter().map(|op| {
            PickerRow::new(
                tab, section, format!("Layer\n{}", op.name),
                crate::i18n::tr_catalog(self.language, op.hint),
                PickerAction::PickLayer(op.base),
            ).with_aliases(op.name)
        }).collect();
        for (left, right) in keycode_picker_constructors::modifier_mask_pairs() {
            let name = keycode_picker_constructors::modifier_caption(left, gui_label(false));
            let modifier = keycode_picker_constructors::modifier_name(left, gui_label(false));
            let row = PickerRow::new(
                tab, section, format!("LM\n{name}"),
                crate::i18n::tr_catalog_format(self.language, "key_picker.layer_mod_tooltip", &[("modifier", &modifier)]),
                PickerAction::PickLayer(0x5000 | left),
            ).with_secondary(PickerAction::PickLayer(0x5000 | right))
                .with_aliases(format!("LM Layer Mod {}", keycode_picker_constructors::modifier_aliases(left, gui_label(false))));
            rows.push(row);
        }
        rows.extend(self.device_keycode_rows(tab, section));
        rows
    }

    /// The Mods tab: plain modifiers, layer actions, Mod+Key chords,
    /// Mod-Taps and One-Shot modifiers. Right click picks the right-hand
    /// variant where the firmware has one.
    pub(super) fn modifier_rows(&self) -> Vec<PickerRow> {
        let tab = KeycodeTab::Modifiers;
        let lang = self.language;
        let gui = gui_label(false);
        let mut rows = Vec::new();

        let plain_section = tr_picker(lang, "key_picker.section_plain_modifiers");
        for (index, (_, label, _, _)) in
            super::keycode_picker_constructors::primitive_modifiers(gui)
                .into_iter()
                .enumerate()
        {
            let left_value = 0x00E0 + index as u16;
            let right_value = 0x00E4 + index as u16;
            let mod_name = label;
            if !self.picker_value_supported(left_value) && !self.picker_value_supported(right_value)
            {
                continue;
            }
            let right_name = crate::keycode::find_keycode(right_value)
                .map(|kc| kc.name)
                .unwrap_or_default();
            rows.push(
                self.vial_row(
                    tab,
                    plain_section,
                    left_value,
                    label,
                    crate::i18n::tr_text(lang, &plain_modifier_tooltip(mod_name)),
                )
                .with_aliases(right_name)
                .with_secondary(PickerAction::Assign(
                    crate::keyboard::KeyBinding::Vial(right_value),
                )),
            );
        }

        rows.extend(self.layer_rows(tab));

        let mod_key_section = tr_picker(lang, "key_picker.section_mod_key");
        for choice in mod_key_choices() {
            let tooltip = mod_combo_tooltip(&choice.mod_name, choice.right_value.is_some());
            let mut row = PickerRow::new(
                tab,
                mod_key_section,
                choice.label,
                crate::i18n::tr_text(lang, &tooltip),
                PickerAction::PickModKey(choice.left_value),
            )
            .with_aliases(format!("Mod+Key {}", choice.mod_name))
            .with_aliases(super::keycode_picker_constructors::modifier_aliases(
                choice.left_value >> 8,
                gui,
            ));
            if let Some(right_value) = choice.right_value {
                row = row.with_secondary(PickerAction::PickModKey(right_value));
            }
            rows.push(row);
        }

        let mod_tap_section = tr_picker(lang, "key_picker.section_mod_tap");
        for (label, left_value, right_value, mod_name) in mod_tap_choices(gui) {
            let tooltip = mod_tap_tooltip(&mod_name, right_value.is_some());
            let mut row = PickerRow::new(
                tab,
                mod_tap_section,
                label,
                crate::i18n::tr_text(lang, &tooltip),
                PickerAction::PickModTap(left_value),
            )
            .with_aliases(format!("Mod-Tap MT {mod_name}"))
            .with_aliases(super::keycode_picker_constructors::modifier_aliases(
                (left_value >> 8) & 0x1F,
                gui,
            ));
            if let Some(right_value) = right_value {
                row = row.with_secondary(PickerAction::PickModTap(right_value));
            }
            rows.push(row);
        }

        let one_shot_section = tr_picker(lang, "key_picker.section_one_shot_mod");
        for choice in one_shot_modifier_choices(gui, gui_mod_name()) {
            let tooltip = one_shot_modifier_tooltip(&choice.mod_name, choice.right_value.is_some());
            let mut row = self
                .vial_row(
                    tab,
                    one_shot_section,
                    choice.left_value,
                    choice.label,
                    crate::i18n::tr_text(lang, &tooltip),
                )
                .with_aliases(format!("One-Shot OSM {}", choice.mod_name))
                .with_aliases(super::keycode_picker_constructors::modifier_aliases(
                    choice.left_value & 0x1F,
                    gui,
                ));
            if let Some(right_value) = choice.right_value {
                row = row.with_secondary(PickerAction::Assign(crate::keyboard::KeyBinding::Vial(
                    right_value,
                )));
            }
            rows.push(row);
        }

        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_layer_cycles_share_mods_order_and_support_gate_across_firmware() {
        use crate::action_support::FirmwareFamily;
        use crate::keyboard::KeyBinding;
        for firmware in [
            FirmwareFamily::Qmk,
            FirmwareFamily::Rmk,
            FirmwareFamily::Rynk,
        ] {
            for advertised in [
                vec![],
                vec!["LNEXT"],
                vec!["LPREV"],
                vec!["LNEXT", "LPREV"],
                vec!["LPREV", "LNEXT"],
            ] {
                let mut picker = KeycodePicker::default();
                picker.open_full_key_picker(KeycodeTab::Basic);
                picker.action_firmware = firmware;
                picker.rynk_board = firmware == FirmwareFamily::Rynk;
                picker.supports_rmk_native_key_actions = firmware != FirmwareFamily::Qmk;
                picker.set_native_endpoint_permission(true);
                picker.layer_count = 16;
                // Firmware slot order and index must not dictate display order.
                // RMK's Vial decoder accepts only USER00..63; QMK's descriptor
                // also advertises Ergohaven slots beyond that wire boundary.
                let first_value = if firmware == FirmwareFamily::Qmk {
                    0x7E41
                } else {
                    0x7E05
                };
                picker.custom_keycodes = advertised
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        let label = if *name == "LNEXT" {
                            "Next\nLayer"
                        } else {
                            "Prev\nLayer"
                        };
                        (
                            name.to_string(),
                            label.into(),
                            name.to_string(),
                            first_value + index as u16,
                        )
                    })
                    .collect();
                let original = picker.custom_keycodes.clone();
                let rows = picker.device_keycode_rows(KeycodeTab::Modifiers, "");
                let expected: Vec<_> = ["LPREV", "LNEXT"]
                    .into_iter()
                    .filter(|name| advertised.contains(name))
                    .map(|name| {
                        let code = original.iter().find(|entry| entry.0 == name).unwrap().3;
                        (
                            if name == "LPREV" {
                                "Layer\nPrev"
                            } else {
                                "Layer\nNext"
                            },
                            code,
                        )
                    })
                    .collect();
                assert_eq!(rows.len(), expected.len());
                for (row, (caption, code)) in rows.iter().zip(expected) {
                    assert_eq!(row.label, caption);
                    assert_eq!(row.action, PickerAction::Assign(KeyBinding::Vial(code)));
                    assert!(picker
                        .binding_support(KeyBinding::Vial(code), BindingTarget::Key)
                        .is_supported());
                    assert!(picker
                        .tab_rows(KeycodeTab::Modifiers)
                        .iter()
                        .any(|entry| entry.action == row.action));
                    picker.select_tab_for_keycode(code);
                    assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
                }
                assert!(picker.custom_keycode_rows(false).is_empty());
                assert_eq!(picker.custom_keycodes, original);
                // Neither a nonzero layer count nor other custom actions grant
                // support for a code the connected descriptor did not provide.
                assert!(!picker.picker_value_supported(0x7E02));
                picker.search.query = "layer".into();
                picker.refresh_vial_search_results();
                for row in &rows {
                    assert!(picker
                        .search
                        .results()
                        .iter()
                        .any(|hit| hit.action == row.action && hit.tab == KeycodeTab::Modifiers));
                }
                picker.reset_action_support();
                picker.refresh_vial_search_results();
                assert!(picker
                    .device_keycode_rows(KeycodeTab::Modifiers, "")
                    .is_empty());
                assert!(!picker
                    .search
                    .results()
                    .iter()
                    .any(|hit| rows.iter().any(|row| row.action == hit.action)));
                assert!(!picker.picker_value_supported(first_value));
                if firmware != FirmwareFamily::Qmk {
                    picker.action_firmware = firmware;
                    picker.rynk_board = firmware == FirmwareFamily::Rynk;
                    picker.supports_rmk_native_key_actions = true;
                    picker.custom_keycodes.push((
                        "LNEXT".into(),
                        "Layer\nNext".into(),
                        "Next layer".into(),
                        0x7E41,
                    ));
                    assert!(!picker.picker_value_supported(0x7E41));
                    assert!(picker
                        .device_keycode_rows(KeycodeTab::Modifiers, "")
                        .is_empty());
                }
            }
        }
    }

    #[test]
    fn phenom_universal_picker_keeps_appended_qmk_bindings() {
        let definition: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/phenom-universal-symbols-test1.json")).unwrap();
        let layout = crate::keyboard::KeyboardLayout::from_vial_json(&definition).unwrap();
        let mut picker = KeycodePicker::default();
        // Current upstream admits rows through the active picker destination.
        picker.open_full_key_picker(KeycodeTab::UniversalSymbols);
        picker.action_firmware = crate::action_support::FirmwareFamily::Qmk;
        picker.custom_keycodes = layout.custom_keycodes.into_iter().enumerate().map(|(i,k)| (k.name,k.label,k.title,0x7e00+i as u16)).collect();
        let rows = picker.device_keycode_rows(KeycodeTab::UniversalSymbols, "");
        for code in 0x7e4c..0x7e55 {
            assert!(rows.iter().any(|r| r.action == PickerAction::Assign(crate::keyboard::KeyBinding::Vial(code))), "missing {code:#x}");
        }
        assert_eq!(picker.custom_keycodes[75].0, "EH_R_NORMAL");
    }

    #[test]
    fn rmk_ruen_retirement_preserves_advertised_qmk_helpers() {
        use crate::action_support::FirmwareFamily;
        use crate::keyboard::KeyBinding;
        for firmware in [
            FirmwareFamily::Unknown,
            FirmwareFamily::Qmk,
            FirmwareFamily::Rmk,
            FirmwareFamily::Rynk,
        ] {
            let mut picker = KeycodePicker::default();
            picker.open_full_key_picker(KeycodeTab::Basic);
            picker.action_firmware = firmware;
            picker.rynk_board = firmware == FirmwareFamily::Rynk;
            let native_rmk = matches!(firmware, FirmwareFamily::Rmk | FirmwareFamily::Rynk);
            picker.supports_rmk_native_key_actions = native_rmk;
            picker.set_native_endpoint_permission(true);
            picker.custom_keycodes = ["LG_WORD", "LG_MOD", "LG_STORE", "LG_REVERT", "RESERVED"]
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    (
                        name.into(),
                        if name == "RESERVED" {
                            String::new()
                        } else {
                            "RuEn\nhelper".into()
                        },
                        name.into(),
                        0x7E00 + index as u16,
                    )
                })
                .collect();
            picker.custom_keycodes.push((
                "LNEXT".into(),
                "Next\nLayer".into(),
                "Switch to next layer".into(),
                0x7E05,
            ));
            picker.custom_keycodes.push((
                "LG_TOGGLE".into(),
                "RuEn\nToggle".into(),
                "Toggle input language".into(),
                0x7E06,
            ));
            let original = picker.custom_keycodes.clone();
            for code in 0x7E00..=0x7E04 {
                let expected = code != 0x7E04 && !native_rmk;
                assert_eq!(
                    picker
                        .binding_support(KeyBinding::Vial(code), BindingTarget::Key)
                        .is_supported(),
                    expected,
                    "{firmware:?}: {code:#06x}"
                );
                let tabs = picker.visible_vial_tabs();
                assert_eq!(
                    tabs.iter().any(|tab| picker
                        .tab_rows(*tab)
                        .iter()
                        .any(|row| row.action == PickerAction::Assign(KeyBinding::Vial(code)))),
                    expected
                );
                assert_eq!(
                    tabs.iter().any(|tab| picker
                        .device_keycode_rows(*tab, "")
                        .iter()
                        .any(|row| row.action == PickerAction::Assign(KeyBinding::Vial(code)))),
                    expected
                );
            }
            picker.search.query = "helper".into();
            picker.refresh_vial_search_results();
            assert_eq!(
                picker.search.results().len(),
                if native_rmk { 0 } else { 4 }
            );
            assert!(picker.picker_value_supported(0x7E05));
            assert!(picker.picker_value_supported(0x7E06));
            // Existing mappings and backup metadata remain lossless, including
            // the slots following the retired actions.
            assert_eq!(picker.custom_keycodes, original);
            assert_eq!(picker.custom_keycode_pairs().len(), original.len());
        }
    }

    #[test]
    fn one_shot_modifier_choices_include_shift_gui_chord() {
        let choices = one_shot_modifier_choices("GUI", "GUI");
        let shift_gui = choices
            .iter()
            .find(|choice| choice.left_value == 0x52AA)
            .expect("OS_LSG should be exposed as a one-shot modifier chord");

        assert_eq!(shift_gui.right_value, Some(0x52BA));
        assert_eq!(shift_gui.label, "OSM\nS+GUI");
        assert_eq!(shift_gui.mod_name, "Shift+GUI");
    }

    #[test]
    fn mod_tap_choices_include_gui_chords() {
        let choices = mod_tap_choices(crate::keycode::gui_label(false));
        for (value, modifier, short) in [(0x2900, "Ctrl", "C"), (0x2A00, "Shift", "S")] {
            let (label, _, right_value, mod_name) = choices
                .iter()
                .find(|(_, left_value, _, _)| *left_value == value)
                .expect("GUI Mod-Tap chord should be exposed in the picker");

            assert_eq!(*right_value, Some(value | 0x1000));
            assert_eq!(
                label,
                &format!("Hold {short}+{}/key", crate::keycode::gui_sym())
            );
            assert_eq!(
                mod_name,
                &format!("{modifier}+{}", crate::keycode::gui_label(false))
            );
        }
    }

    #[test]
    fn one_shot_modifier_choices_cover_mod_key_chords() {
        let values: Vec<u16> = one_shot_modifier_choices("GUI", "GUI")
            .iter()
            .map(|choice| choice.left_value)
            .collect();

        for value in [0x52A3, 0x52A5, 0x52A6, 0x52AA, 0x52A7, 0x52AF] {
            assert!(
                values.contains(&value),
                "missing one-shot modifier chord {value:#06X}"
            );
        }
    }
}
