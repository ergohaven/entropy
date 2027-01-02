use rmk_types::action::{Action, KeyAction};

pub(crate) fn binding_contains_numero(binding: crate::keyboard::KeyBinding) -> bool {
    use crate::keyboard::KeyBinding;
    let is_numero = |a| matches!(a, Action::User(0xB4));
    match binding {
        KeyBinding::Rmk(KeyAction::Single(a) | KeyAction::Tap(a)) => is_numero(a),
        KeyBinding::Rmk(KeyAction::TapHold(a, b, _))
        | KeyBinding::VialTapHold {
            tap: a, hold: b, ..
        } => is_numero(a) || is_numero(b),
        _ => false,
    }
}

pub(crate) fn binding_contains_extended_russian_letter(
    binding: crate::keyboard::KeyBinding,
) -> bool {
    use crate::keyboard::KeyBinding;
    let extended = |a| matches!(a, Action::User(0xB5..=0xB7));
    match binding {
        KeyBinding::Rmk(KeyAction::Single(a) | KeyAction::Tap(a)) => extended(a),
        KeyBinding::Rmk(KeyAction::TapHold(a, b, _))
        | KeyBinding::VialTapHold {
            tap: a, hold: b, ..
        } => extended(a) || extended(b),
        _ => false,
    }
}

pub(crate) const USER_TOGGLE: u8 = 0x80;
pub(crate) const USER_SYNC: u8 = 0x81;
pub(crate) const USER_SET_ENGLISH: u8 = 0x82;
pub(crate) const USER_SET_RUSSIAN: u8 = 0x83;
pub(crate) const USER_TOGGLE_MACOS: u8 = 0x84;
pub(crate) const USER_SYMBOL_START: u8 = 0x90;
pub(crate) const USER_RUSSIAN_LETTER_START: u8 = 0xB0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UniversalSymbolControl {
    pub(crate) user_id: u8,
    pub(crate) action_label: &'static str,
    pub(crate) name: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UniversalSymbol {
    pub(crate) user_id: u8,
    pub(crate) symbol: char,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UniversalRussianLetter {
    pub(crate) user_id: u8,
    pub(crate) letter: char,
}

pub(crate) const CONTROLS: &[UniversalSymbolControl] = &[
    UniversalSymbolControl {
        user_id: USER_TOGGLE,
        action_label: "Toggle",
        name: "Universal Symbols: toggle English/Russian layout",
    },
    UniversalSymbolControl {
        user_id: USER_SYNC,
        action_label: "Sync",
        name: "Universal Symbols: sync firmware layout state without changing the OS",
    },
    UniversalSymbolControl {
        user_id: USER_SET_ENGLISH,
        action_label: "EN",
        name: "Universal Symbols: switch to English",
    },
    UniversalSymbolControl {
        user_id: USER_SET_RUSSIAN,
        action_label: "RU",
        name: "Universal Symbols: switch to Russian",
    },
    UniversalSymbolControl {
        user_id: USER_TOGGLE_MACOS,
        action_label: "macOS",
        name: "Universal Symbols: toggle PC/macOS Russian-layout mappings",
    },
];

pub(crate) const SYMBOLS: &[UniversalSymbol] = &[
    symbol(0, '.', "Full stop"),
    symbol(1, ',', "Comma"),
    symbol(2, ';', "Semicolon"),
    symbol(3, ':', "Colon"),
    symbol(4, '!', "Exclamation mark"),
    symbol(5, '?', "Question mark"),
    symbol(6, '/', "Slash"),
    symbol(7, '`', "Grave accent"),
    symbol(8, '~', "Tilde"),
    symbol(9, '\'', "Apostrophe"),
    symbol(10, '"', "Quotation mark"),
    symbol(11, '(', "Left parenthesis"),
    symbol(12, ')', "Right parenthesis"),
    symbol(13, '[', "Left bracket"),
    symbol(14, ']', "Right bracket"),
    symbol(15, '{', "Left brace"),
    symbol(16, '}', "Right brace"),
    symbol(17, '<', "Less-than sign"),
    symbol(18, '>', "Greater-than sign"),
    symbol(19, '-', "Hyphen-minus"),
    symbol(20, '+', "Plus sign"),
    symbol(21, '*', "Asterisk"),
    symbol(22, '=', "Equals sign"),
    symbol(23, '#', "Number sign"),
    symbol(24, '@', "At sign"),
    symbol(25, '$', "Dollar sign"),
    symbol(26, '%', "Percent sign"),
    symbol(27, '^', "Caret"),
    symbol(28, '&', "Ampersand"),
    symbol(29, '|', "Vertical bar"),
    symbol(30, '\\', "Backslash"),
    symbol(31, '_', "Underscore"),
    // 0xB0..=0xB3 remain reserved for the legacy Russian letters.
    UniversalSymbol {
        user_id: 0xB4,
        symbol: '№',
    },
];

pub(crate) const RUSSIAN_LETTERS: &[UniversalRussianLetter] = &[
    russian_letter(0, 'х'),
    russian_letter(1, 'б'),
    russian_letter(2, 'ю'),
    russian_letter(3, 'ъ'),
    // 0xB4 is the existing Numero action.
    russian_letter(5, 'ж'),
    russian_letter(6, 'э'),
    russian_letter(7, 'ё'),
];

const fn symbol(offset: u8, symbol: char, _name: &'static str) -> UniversalSymbol {
    UniversalSymbol {
        user_id: USER_SYMBOL_START + offset,
        symbol,
    }
}

const fn russian_letter(offset: u8, letter: char) -> UniversalRussianLetter {
    UniversalRussianLetter {
        user_id: USER_RUSSIAN_LETTER_START + offset,
        letter,
    }
}

/// Editor-only macro representation of an existing named native action.
/// This does not extend ordinary Vial/keymap keycodes.
pub(crate) fn macro_alias_for_user_id(id: u8) -> Option<u16> {
    user_id(KeyAction::Single(Action::User(id))).map(|id| 0x7E00 | u16::from(id))
}

pub(crate) fn macro_alias_user_id(value: u16) -> Option<u8> {
    if value & 0xFF00 != 0x7E00 { return None; }
    let id = value as u8;
    macro_alias_for_user_id(id).map(|_| id)
}

pub(crate) fn binding(user_id: u8) -> crate::keyboard::KeyBinding {
    KeyAction::Single(Action::User(user_id)).into()
}

pub(crate) fn user_id(action: KeyAction) -> Option<u8> {
    let KeyAction::Single(Action::User(user_id)) = action else {
        return None;
    };
    CONTROLS
        .iter()
        .any(|control| control.user_id == user_id)
        .then_some(user_id)
        .or_else(|| {
            SYMBOLS
                .iter()
                .any(|symbol| symbol.user_id == user_id)
                .then_some(user_id)
        })
        .or_else(|| {
            RUSSIAN_LETTERS
                .iter()
                .any(|letter| letter.user_id == user_id)
                .then_some(user_id)
        })
}

pub(crate) fn russian_letter_user_id(action: KeyAction) -> Option<u8> {
    let KeyAction::Single(Action::User(user_id)) = action else {
        return None;
    };
    RUSSIAN_LETTERS
        .iter()
        .any(|letter| letter.user_id == user_id)
        .then_some(user_id)
}

pub(crate) fn label_for_user_id(user_id: u8) -> Option<String> {
    CONTROLS
        .iter()
        .find(|control| control.user_id == user_id)
        .map(|control| format!("Universal\n{}", control.action_label))
        .or_else(|| {
            SYMBOLS
                .iter()
                .find(|symbol| symbol.user_id == user_id)
                .map(|symbol| format!("Universal\n{}", symbol.symbol))
        })
        .or_else(|| {
            RUSSIAN_LETTERS
                .iter()
                .find(|letter| letter.user_id == user_id)
                .map(|letter| format!("Universal\n{}", letter.letter))
        })
}

/// Semantic identity of shipped QMK language actions, independent of their
/// descriptor slot or user-facing label. Unknown LG_ names are not equivalents.
pub(crate) fn qmk_user_id(name: &str) -> Option<u8> {
    match name {
        "LG_TOGGLE" => return Some(USER_TOGGLE),
        "LG_SYNC" => return Some(USER_SYNC),
        "LG_SET_EN" => return Some(USER_SET_ENGLISH),
        "LG_SET_RU" => return Some(USER_SET_RUSSIAN),
        "LG_TG_MAC" => return Some(USER_TOGGLE_MACOS),
        _ => {}
    }
    let symbol = match name {
        "LG_DOT" => '.',
        "LG_COMMA" => ',',
        "LG_SCLN" => ';',
        "LG_COLON" => ':',
        "LG_EXLM" => '!',
        "LG_LPRN" => '(',
        "LG_RPRN" => ')',
        "LG_MINUS" => '-',
        "LG_PLUS" => '+',
        "LG_ASTR" => '*',
        "LG_EQUAL" => '=',
        "LG_BSLS" => '\\',
        "LG_UNDS" => '_',
        "LG_DQUO" => '"',
        "LG_QUES" => '?',
        "LG_SLASH" => '/',
        "LG_LBR" => '[',
        "LG_RBR" => ']',
        "LG_LCBR" => '{',
        "LG_RCBR" => '}',
        "LG_LT" => '<',
        "LG_GT" => '>',
        "LG_GRAVE" => '`',
        "LG_TILD" => '~',
        "LG_AT" => '@',
        "LG_HASH" => '#',
        "LG_DLR" => '$',
        "LG_CIRC" => '^',
        "LG_AMPR" => '&',
        "LG_PIPE" => '|',
        "LG_QUOTE" => '\'',
        "LG_NUM" => '№',
        "LG_PERC" => '%',
        _ => {
            let letter = match name {
                "LG_RU_BE" => 'б',
                "LG_RU_YU" => 'ю',
                "LG_RU_ZHE" => 'ж',
                "LG_RU_E" => 'э',
                "LG_RU_KHA" => 'х',
                "LG_RU_HRD_SGN" => 'ъ',
                "LG_RU_YO" => 'ё',
                _ => return None,
            };
            return RUSSIAN_LETTERS
                .iter()
                .find(|entry| entry.letter == letter)
                .map(|entry| entry.user_id);
        }
    };
    SYMBOLS
        .iter()
        .find(|entry| entry.symbol == symbol)
        .map(|entry| entry.user_id)
}

/// Ergohaven QMK actions that emit a key without changing the layout. The
/// other symbols can call a layout-switch macro from inside macro playback;
/// that is unsupported by some firmware and can recurse in a switch slot.
pub(crate) fn qmk_direct_macro_symbol_id(name: &str) -> Option<u8> {
    let id = qmk_user_id(name)?;
    (matches!(name, "LG_DOT" | "LG_COMMA" | "LG_SCLN" | "LG_COLON" | "LG_DQUO" | "LG_QUES" | "LG_SLASH" | "LG_PERC")
        || RUSSIAN_LETTERS.iter().any(|letter| letter.user_id == id))
        .then_some(id)
}

/// Presentation only: the binding still uses its original QMK descriptor slot.
pub(crate) struct QmkPresentation {
    pub(crate) label: String,
    pub(crate) russian_letter: bool,
    pub(crate) display_order: u16,
}

pub(crate) fn qmk_presentation(name: &str, label: &str) -> Option<QmkPresentation> {
    if !name.starts_with("LG_") {
        return None;
    }
    let suffix = label
        .strip_prefix("RuEn\n")
        .or_else(|| label.strip_prefix("Universal\n"))?;
    let control = match name {
        "LG_TOGGLE" => Some(USER_TOGGLE),
        "LG_SYNC" => Some(USER_SYNC),
        "LG_SET_EN" => Some(USER_SET_ENGLISH),
        "LG_SET_RU" => Some(USER_SET_RUSSIAN),
        "LG_TG_MAC" => Some(USER_TOGGLE_MACOS),
        _ => None,
    };
    let user_id = control
        .or_else(|| {
            SYMBOLS
                .iter()
                .find(|entry| entry.symbol.to_string() == suffix)
                .map(|entry| entry.user_id)
        })
        .or_else(|| {
            RUSSIAN_LETTERS
                .iter()
                .find(|entry| entry.letter.to_string() == suffix.to_lowercase())
                .map(|entry| entry.user_id)
        });
    Some(QmkPresentation {
        label: user_id
            .and_then(label_for_user_id)
            .unwrap_or_else(|| format!("Universal\n{suffix}")),
        russian_letter: name.starts_with("LG_RU_"),
        display_order: user_id.map(u16::from).unwrap_or(u16::MAX),
    })
}

/// Present legacy QMK language keys without changing descriptor slots/actions.
pub(crate) fn qmk_label(name: &str, label: &str) -> String {
    qmk_presentation(name, label)
        .map(|presentation| presentation.label)
        .unwrap_or_else(|| label.to_owned())
}

pub(crate) fn label(action: KeyAction) -> Option<String> {
    label_for_user_id(user_id(action)?)
}

/// Characters a Universal Symbols action types in the given input layout: the
/// direct output and the Shift output, when the action produces one.
///
/// Punctuation is typed in both layouts by design, while the Russian letter
/// actions only produce their letter while the Russian layout is active.
pub(crate) fn printable_output(
    action: KeyAction,
    key_output_layout: crate::keycode::KeyOutputLayout,
) -> Option<(char, Option<char>)> {
    let user_id = user_id(action)?;
    if let Some(entry) = SYMBOLS.iter().find(|symbol| symbol.user_id == user_id) {
        return Some((entry.symbol, None));
    }
    if key_output_layout != crate::keycode::KeyOutputLayout::Russian {
        return None;
    }
    RUSSIAN_LETTERS
        .iter()
        .find(|letter| letter.user_id == user_id)
        .map(|entry| {
            let uppercase = entry.letter.to_uppercase().next().unwrap_or(entry.letter);
            (entry.letter, Some(uppercase))
        })
}

pub(crate) fn tooltip(action: KeyAction) -> Option<String> {
    let user_id = user_id(action)?;
    CONTROLS
        .iter()
        .find(|control| control.user_id == user_id)
        .map(|control| control.name.to_owned())
        .or_else(|| {
            SYMBOLS
                .iter()
                .find(|symbol| symbol.user_id == user_id)
                .map(|symbol| {
                    format!(
                        "Universal Symbols: firmware types {} in English and Russian layouts",
                        symbol.symbol
                    )
                })
        })
        .or_else(|| {
            RUSSIAN_LETTERS
                .iter()
                .find(|letter| letter.user_id == user_id)
                .map(|letter| {
                    format!(
                        "Universal Symbols: firmware types {} in the Russian layout; hold Shift for uppercase",
                        letter.letter
                    )
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phenom_universal_appended_semantic_ids() {
        for (name, id) in [
            ("LG_EXLM", 0x94), ("LG_LPRN", 0x9b), ("LG_RPRN", 0x9c),
            ("LG_MINUS", 0xa3), ("LG_PLUS", 0xa4), ("LG_ASTR", 0xa5),
            ("LG_EQUAL", 0xa6), ("LG_BSLS", 0xae), ("LG_UNDS", 0xaf),
        ] { assert_eq!(qmk_user_id(name), Some(id)); }
    }

    #[test]
    fn qmk_semantic_identity_is_not_a_slot_or_display_label() {
        for (name, id) in [
            ("LG_DOT", 0x90),
            ("LG_QUOTE", 0x99),
            ("LG_NUM", 0xb4),
            ("LG_RU_KHA", 0xb0),
            ("LG_RU_YO", 0xb7),
            ("LG_TOGGLE", USER_TOGGLE),
            ("LG_TG_MAC", USER_TOGGLE_MACOS),
        ] {
            assert_eq!(qmk_user_id(name), Some(id));
            assert!(label_for_user_id(id).is_some());
        }
        for name in [
            "LG_UNKNOWN",
            "LG_SYMBOL",
            "LG_WORD",
            "EH_USR1",
            "Universal\n.",
        ] {
            assert_eq!(qmk_user_id(name), None);
        }
    }

    #[test]
    fn qmk_universal_labels_match_native_labels_without_changing_other_custom_keys() {
        for (name, legacy, user_id) in [
            ("LG_TOGGLE", "Toggle", USER_TOGGLE),
            ("LG_SYNC", "Sync", USER_SYNC),
            ("LG_SET_EN", "En", USER_SET_ENGLISH),
            ("LG_SET_RU", "Ru", USER_SET_RUSSIAN),
            ("LG_TG_MAC", "Mac Tg", USER_TOGGLE_MACOS),
        ] {
            assert_eq!(
                qmk_label(name, &format!("RuEn\n{legacy}")),
                label_for_user_id(user_id).unwrap()
            );
        }
        for entry in SYMBOLS {
            assert_eq!(
                qmk_label("LG_SYMBOL", &format!("RuEn\n{}", entry.symbol)),
                label_for_user_id(entry.user_id).unwrap()
            );
        }
        for entry in RUSSIAN_LETTERS {
            assert_eq!(
                qmk_label(
                    "LG_LETTER",
                    &format!("RuEn\n{}", entry.letter.to_uppercase())
                ),
                label_for_user_id(entry.user_id).unwrap()
            );
        }
        assert_eq!(qmk_label("LG_WORD", "RuEn\nword"), "Universal\nword");
        assert_eq!(qmk_label("LG_SET_M0", "RuEn\nM0"), "Universal\nM0");
        for (name, label) in [
            ("OTHER", "RuEn\nSync"),
            ("LG_SYNC", ""),
            ("LG_SYNC", "My label"),
            ("LG_SYNC", "Universal\nSync"),
        ] {
            assert_eq!(qmk_label(name, label), label);
        }
    }

    #[test]
    fn numero_catalog_entry_round_trips_native_action_without_shifting_legacy_ids() {
        use crate::keycode::KeyOutputLayout;

        let entry = SYMBOLS
            .iter()
            .find(|entry| entry.symbol == '№')
            .expect("Universal Symbols must include №");
        assert_eq!(entry.user_id, 0xB4);
        let binding = binding(entry.user_id);
        let action = binding.rmk_action().unwrap();
        assert_eq!(action, KeyAction::Single(Action::User(0xB4)));
        let mut buffer = [0u8; 32];
        let encoded = postcard::to_slice(&action, &mut buffer).unwrap();
        let decoded: KeyAction = postcard::from_bytes(encoded).unwrap();
        assert_eq!(decoded, action);
        assert_eq!(user_id(decoded), Some(0xB4));
        assert_eq!(label(decoded).as_deref(), Some("Universal\n№"));
        assert_eq!(russian_letter_user_id(decoded), None);
        for layout in [KeyOutputLayout::English, KeyOutputLayout::Russian] {
            assert_eq!(printable_output(decoded, layout), Some(('№', None)));
        }
        assert!(tooltip(decoded).unwrap().contains('№'));
        assert!(label(KeyAction::Single(Action::User(0xB8))).is_none());
        let mut ids = CONTROLS
            .iter()
            .map(|entry| entry.user_id)
            .chain(SYMBOLS.iter().map(|entry| entry.user_id))
            .chain(RUSSIAN_LETTERS.iter().map(|entry| entry.user_id))
            .collect::<Vec<_>>();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn firmware_table_preserves_legacy_ascii_punctuation_ids() {
        assert_eq!(SYMBOLS.len(), 33);
        let legacy = &SYMBOLS[..32];
        let ids = legacy.iter().map(|entry| entry.user_id).collect::<Vec<_>>();
        assert_eq!(ids, (0x90..0xB0).collect::<Vec<_>>());
        assert_eq!(
            legacy.iter().map(|entry| entry.symbol).collect::<String>(),
            ".,;:!?/`~'\"()[]{}<>-+*=#@$%^&|\\_"
        );
        assert!(legacy
            .iter()
            .all(|entry| entry.symbol.is_ascii_punctuation()));
    }

    #[test]
    fn russian_letter_table_has_stable_ids() {
        assert_eq!(RUSSIAN_LETTERS.len(), 7);
        assert_eq!(
            RUSSIAN_LETTERS
                .iter()
                .map(|entry| (entry.user_id, entry.letter))
                .collect::<Vec<_>>(),
            vec![
                (0xB0, 'х'),
                (0xB1, 'б'),
                (0xB2, 'ю'),
                (0xB3, 'ъ'),
                (0xB5, 'ж'),
                (0xB6, 'э'),
                (0xB7, 'ё')
            ]
        );
    }

    #[test]
    fn labels_decode_firmware_user_actions() {
        assert_eq!(
            label(binding(0x90).rmk_action().unwrap()).as_deref(),
            Some("Universal\n.")
        );
        assert_eq!(
            label(binding(USER_SYNC).rmk_action().unwrap()).as_deref(),
            Some("Universal\nSync")
        );
        assert_eq!(
            label(binding(USER_TOGGLE_MACOS).rmk_action().unwrap()).as_deref(),
            Some("Universal\nmacOS")
        );
        assert_eq!(
            label(binding(USER_RUSSIAN_LETTER_START).rmk_action().unwrap()).as_deref(),
            Some("Universal\nх")
        );
        assert!(label(KeyAction::Single(Action::User(0x70))).is_none());
    }

    #[test]
    fn printable_output_covers_symbols_and_russian_letters_only() {
        use crate::keycode::KeyOutputLayout;

        for layout in [KeyOutputLayout::English, KeyOutputLayout::Russian] {
            assert_eq!(
                printable_output(binding(0x90).rmk_action().unwrap(), layout),
                Some(('.', None))
            );
            assert_eq!(
                printable_output(binding(USER_TOGGLE).rmk_action().unwrap(), layout),
                None
            );
            assert_eq!(
                printable_output(KeyAction::Single(Action::User(0x70)), layout),
                None
            );
        }
    }

    #[test]
    fn russian_letter_actions_only_type_in_the_russian_layout() {
        use crate::keycode::KeyOutputLayout;

        let action = binding(USER_RUSSIAN_LETTER_START).rmk_action().unwrap();

        assert_eq!(
            printable_output(action, KeyOutputLayout::Russian),
            Some(('х', Some('Х')))
        );
        assert_eq!(printable_output(action, KeyOutputLayout::English), None);
    }

    #[test]
    fn every_universal_action_uses_the_same_two_line_label_shape() {
        let ids = CONTROLS
            .iter()
            .map(|entry| entry.user_id)
            .chain(SYMBOLS.iter().map(|entry| entry.user_id))
            .chain(RUSSIAN_LETTERS.iter().map(|entry| entry.user_id));

        for user_id in ids {
            let label = label_for_user_id(user_id).expect("known action should have a label");
            let (top, bottom) = label
                .split_once('\n')
                .expect("universal labels should have exactly two lines");
            assert_eq!(top, "Universal");
            assert!(!bottom.is_empty());
            assert!(!bottom.contains('\n'));
        }
    }
}
