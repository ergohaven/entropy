use super::*;

#[derive(Clone, Debug, PartialEq)]
struct OneShotModifierChoice {
    label: String,
    left_value: u16,
    right_value: Option<u16>,
    mod_name: String,
}

fn mod_tap_choices(lgui: &str) -> Vec<(String, u16, Option<u16>, String)> {
    vec![
        (
            picker_mod_tap_label(0x2100),
            0x2100,
            Some(0x3100),
            "Ctrl".into(),
        ),
        (
            picker_mod_tap_label(0x2200),
            0x2200,
            Some(0x3200),
            "Shift".into(),
        ),
        (
            picker_mod_tap_label(0x2400),
            0x2400,
            Some(0x3400),
            "Alt".into(),
        ),
        (
            picker_mod_tap_label(0x2800),
            0x2800,
            Some(0x3800),
            lgui.to_string(),
        ),
        (
            picker_mod_tap_label(0x2300),
            0x2300,
            None,
            "Ctrl+Shift".into(),
        ),
        (
            picker_mod_tap_label(0x2500),
            0x2500,
            None,
            "Ctrl+Alt".into(),
        ),
        (
            picker_mod_tap_label(0x2900),
            0x2900,
            None,
            format!("Ctrl+{lgui}"),
        ),
        (
            picker_mod_tap_label(0x2600),
            0x2600,
            None,
            "Shift+Alt (LSA)".into(),
        ),
        (
            picker_mod_tap_label(0x2700),
            0x2700,
            None,
            "Meh (Ctrl+Shift+Alt)".into(),
        ),
        (
            picker_mod_tap_label(0x2A00),
            0x2A00,
            None,
            format!("Shift+{lgui}"),
        ),
        (
            picker_mod_tap_label(0x2F00),
            0x2F00,
            None,
            format!("Hyper (Ctrl+Shift+Alt+{})", gui_mod_name()),
        ),
    ]
}

fn one_shot_modifier_choices(gui_label: &str, gui_mod_name: &str) -> Vec<OneShotModifierChoice> {
    vec![
        OneShotModifierChoice {
            label: "OSM\nCtrl".into(),
            left_value: 0x52A1,
            right_value: Some(0x52B1),
            mod_name: "Ctrl".into(),
        },
        OneShotModifierChoice {
            label: "OSM\nShift".into(),
            left_value: 0x52A2,
            right_value: Some(0x52B2),
            mod_name: "Shift".into(),
        },
        OneShotModifierChoice {
            label: "OSM\nAlt".into(),
            left_value: 0x52A4,
            right_value: Some(0x52B4),
            mod_name: "Alt".into(),
        },
        OneShotModifierChoice {
            label: format!("OSM\n{gui_label}"),
            left_value: 0x52A8,
            right_value: Some(0x52B8),
            mod_name: gui_label.to_owned(),
        },
        OneShotModifierChoice {
            label: "OSM\nC+S".into(),
            left_value: 0x52A3,
            right_value: Some(0x52B3),
            mod_name: "Ctrl+Shift".into(),
        },
        OneShotModifierChoice {
            label: "OSM\nC+A".into(),
            left_value: 0x52A5,
            right_value: Some(0x52B5),
            mod_name: "Ctrl+Alt".into(),
        },
        OneShotModifierChoice {
            label: "OSM\nS+A".into(),
            left_value: 0x52A6,
            right_value: Some(0x52B6),
            mod_name: "Shift+Alt".into(),
        },
        OneShotModifierChoice {
            label: format!("OSM\nS+{gui_label}"),
            left_value: 0x52AA,
            right_value: Some(0x52BA),
            mod_name: format!("Shift+{gui_label}"),
        },
        OneShotModifierChoice {
            label: "OSM\nMeh".into(),
            left_value: 0x52A7,
            right_value: None,
            mod_name: "Meh (Ctrl+Shift+Alt)".into(),
        },
        OneShotModifierChoice {
            label: "OSM\nHyper".into(),
            left_value: 0x52AF,
            right_value: None,
            mod_name: format!("Hyper (Ctrl+Shift+Alt+{gui_mod_name})"),
        },
    ]
}

/// Universal Symbols controls and punctuation (native RMK actions).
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

    pub(super) fn has_visible_custom_keycodes(&self) -> bool {
        self.custom_keycodes
            .iter()
            .any(|(name, label, title, value)| {
                self.picker_value_supported(*value)
                    && self.custom_keycode_tab(name, label, title) == KeycodeTab::Custom
            })
    }

    pub(super) fn has_visible_bluetooth_keycodes(&self) -> bool {
        self.custom_keycodes
            .iter()
            .any(|(name, label, title, value)| {
                self.picker_value_supported(*value)
                    && is_bluetooth_custom_keycode(name, label, title)
            })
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
            // Presentation only. Require the complete named mode group; legacy
            // descriptors and same-caption unrelated keys keep their order.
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
            if mode_names
                .iter()
                .all(|name| entries.iter().any(|entry| entry.0 == *name))
            {
                let mut modes = Vec::with_capacity(mode_names.len());
                for name in mode_names {
                    let index = entries
                        .iter()
                        .position(|entry| entry.0 == name)
                        .expect("advertised distinct mode retained");
                    modes.push(entries.remove(index));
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
            .collect()
    }

    /// Custom keycodes as a section inside another chooser (e.g. the Tap
    /// Dance key picker). Returns the picked keycode.
    pub(super) fn show_custom_keycode_choice_section(&self, ui: &mut egui::Ui) -> Option<u16> {
        for (tab, heading) in [
            (
                KeycodeTab::Modifiers,
                tr_picker(self.language, "key_picker.section_layers"),
            ),
            (
                KeycodeTab::Custom,
                tr_picker(self.language, "key_picker.section_custom_keycodes"),
            ),
            (
                KeycodeTab::UniversalSymbols,
                tr_picker(self.language, "key_picker.section_universal_symbols"),
            ),
            (
                KeycodeTab::Special,
                crate::i18n::tr_catalog(self.language, "key_picker_text.international"),
            ),
        ] {
            if let Some(value) = self.show_device_keycode_tab_choice_section(ui, tab, heading) {
                return Some(value);
            }
        }
        None
    }

    pub(super) fn show_device_keycode_choice_section(
        &self,
        ui: &mut egui::Ui,
        bluetooth: bool,
    ) -> Option<u16> {
        self.show_device_keycode_tab_choice_section(
            ui,
            if bluetooth {
                KeycodeTab::Bluetooth
            } else {
                KeycodeTab::Custom
            },
            tr_picker(
                self.language,
                if bluetooth {
                    "key_picker.tab_bluetooth"
                } else {
                    "key_picker.section_custom_keycodes"
                },
            ),
        )
    }

    fn show_device_keycode_tab_choice_section(
        &self,
        ui: &mut egui::Ui,
        tab: KeycodeTab,
        heading: &'static str,
    ) -> Option<u16> {
        let rows = self.device_keycode_rows(tab, "");
        if rows.is_empty() {
            return None;
        }
        ui.add_space(2.0);
        show_section_heading(ui, heading);
        let picked = show_row_grid(ui, &rows);
        ui.add_space(8.0);
        match picked {
            Some(PickerAction::Assign(crate::keyboard::KeyBinding::Vial(value))) => Some(value),
            _ => None,
        }
    }

    /// Keycodes from the shared table that belong to the tab.
    pub(super) fn keycode_table_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        KEYCODES
            .iter()
            .filter(|kc| tab.vial_matches(kc) && self.vial_keycode_supported(kc))
            .map(|kc| self.table_keycode_row(tab, "", kc.value))
            .collect()
    }

    /// Layer actions. Each opens the layer chooser for its operation.
    pub(super) fn layer_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        let section = tr_picker(self.language, "key_picker.section_layers");
        let ops: [(u16, &'static str, &'static str); 6] = [
            (0x5220, "MO", "Hold to activate, release to return"),
            (0x5260, "TG", "Tap to toggle on/off"),
            (0x5280, "OSL", "Active for next keypress only"),
            (0x52C0, "TT", "Hold = MO, tap = toggle"),
            (0x5200, "TO", "Switch and stay on this layer"),
            (0x5240, "DF", "Set as permanent base layer"),
        ];
        let mut rows: Vec<PickerRow> = ops
            .iter()
            .map(|(base, op, hint)| {
                PickerRow::new(
                    tab,
                    section,
                    format!("Layer\n{op}"),
                    crate::i18n::tr_catalog(self.language, hint),
                    PickerAction::PickLayer(*base),
                )
                .with_aliases(*op)
            })
            .collect();
        rows.push(
            PickerRow::new(
                tab,
                section,
                "Layer\nLT",
                crate::i18n::tr_catalog(
                    self.language,
                    "key_picker_text.hold_activate_layer_tap_keycode_set_key_via_right_click_afterwards",
                ),
                PickerAction::PickLayer(0x4000),
            )
            .with_aliases("LT layer tap"),
        );
        // Advertised layer actions share this section, the search rows and
        // nested chooser, without inventing a code or another write path.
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
        for (label, left_value, right_value, mod_name) in [
            ("Ctrl", 0x00E0_u16, 0x00E4_u16, "Ctrl"),
            ("Shift", 0x00E1, 0x00E5, "Shift"),
            ("Alt", 0x00E2, 0x00E6, "Alt"),
            (gui, 0x00E3, 0x00E7, gui),
        ] {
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
        for choice in mod_key_choices(false) {
            let tooltip = mod_combo_tooltip(&choice.mod_name, choice.right_value.is_some());
            let mut row = PickerRow::new(
                tab,
                mod_key_section,
                choice.label,
                crate::i18n::tr_text(lang, &tooltip),
                PickerAction::PickModKey(choice.left_value),
            )
            .with_aliases(format!("Mod+Key {}", choice.mod_name));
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
            .with_aliases(format!("Mod-Tap MT {mod_name}"));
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
                .with_aliases(format!("One-Shot OSM {}", choice.mod_name));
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
                picker.action_firmware = firmware;
                picker.rynk_board = firmware == FirmwareFamily::Rynk;
                picker.supports_rmk_native_key_actions = firmware != FirmwareFamily::Qmk;
                picker.rmk_native_key_actions_allowed_for_target = true;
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
            picker.action_firmware = firmware;
            picker.rynk_board = firmware == FirmwareFamily::Rynk;
            let native_rmk = matches!(firmware, FirmwareFamily::Rmk | FirmwareFamily::Rynk);
            picker.supports_rmk_native_key_actions = native_rmk;
            picker.rmk_native_key_actions_allowed_for_target = true;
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
        for (value, modifier) in [(0x2900, "Ctrl"), (0x2A00, "Shift")] {
            let (label, _, right_value, mod_name) = choices
                .iter()
                .find(|(_, left_value, _, _)| *left_value == value)
                .expect("GUI Mod-Tap chord should be exposed in the picker");

            assert_eq!(*right_value, None);
            assert_eq!(
                label,
                &format!("Hold {modifier}+{}/key", crate::keycode::gui_sym())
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
