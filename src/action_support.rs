//! Admission policy for NEW assignments, not display/backup recognition.
//! Capabilities contain only evidence already reported by the connected device.
//! Native RMK/Rynk callers must additionally intersect with the existing decoder.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum FirmwareFamily {
    #[default]
    Unknown,
    Qmk,
    Rmk,
    Rynk,
}

/// Exact lighting backend advertised by the current descriptor. The generic
/// RGB flag alone cannot establish which QMK keycodes the device implements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum LightingBackend {
    #[default]
    Unknown,
    RgbLight,
    BacklightRgbLight,
    RgbMatrix,
}

impl LightingBackend {
    pub(crate) fn from_descriptor(mode: Option<&str>) -> Self {
        match mode {
            Some("qmk_rgblight") => Self::RgbLight,
            Some("qmk_backlight_rgblight") => Self::BacklightRgbLight,
            Some("vialrgb") => Self::RgbMatrix,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Support {
    Supported,
    Unsupported(&'static str),
    Unknown(&'static str),
}

impl Support {
    pub(crate) fn is_supported(self) -> bool {
        matches!(self, Self::Supported)
    }

    pub(crate) fn reason(self) -> Option<&'static str> {
        match self {
            Self::Supported => None,
            Self::Unsupported(reason) | Self::Unknown(reason) => Some(reason),
        }
    }
}

/// Every catalog action must choose a requirement explicitly. There is no
/// default requirement and no permissive catch-all in the policy match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Requirement {
    Unknown,
    Core,
    ModifierChord,
    ModTap,
    LayerTap,
    Layer,
    LayerMod,
    OneShotModifier,
    Macro,
    TapDance,
    Custom,
    Magic(u8),
    Rgb,
    Backlight,
    RgbLight,
    RgbMatrix,
    RgbLightEffect,
    Mouse,
    Combo,
    AutoShift,
    CapsWord,
    RepeatKey,
    AltRepeatKey,
    LayerLock,
    PersistentDefaultLayer,
    DynamicMacro,
    GraveEscape,
    Bootloader,
    EepromReset,
    SpaceCadet,
    Make,
    Debug,
    KeyLock,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Capabilities {
    pub(crate) firmware: FirmwareFamily,
    pub(crate) action_evidence: crate::firmware_action_evidence::FirmwareActionEvidence,
    pub(crate) rgb: bool,
    pub(crate) lighting: LightingBackend,
    pub(crate) mouse_keys: bool,
    pub(crate) macros: bool,
    pub(crate) tap_dance: bool,
    pub(crate) combo: bool,
    pub(crate) auto_shift: bool,
    pub(crate) caps_word: bool,
    pub(crate) repeat_key: bool,
    pub(crate) alt_repeat_key: bool,
    pub(crate) layer_lock: bool,
    pub(crate) persistent_default_layer: bool,
    pub(crate) layers: usize,
    pub(crate) macro_count: usize,
    pub(crate) tap_dance_count: usize,
    pub(crate) custom_count: usize,
    pub(crate) magic_keycodes: u64,
}

/// A positive flag is evidence; a false optional flag alone is not proof
/// that the firmware disabled the feature. Unknown is never assignment-ready.
pub(crate) fn requirement_support(requirement: Requirement, caps: &Capabilities) -> Support {
    match requirement {
        Requirement::Unknown => Support::Unknown("Action requirement is not classified"),
        Requirement::Core
        | Requirement::ModifierChord
        | Requirement::ModTap
        | Requirement::OneShotModifier
        | Requirement::Bootloader
        | Requirement::EepromReset => Support::Supported,
        Requirement::Layer | Requirement::LayerTap | Requirement::LayerMod => {
            positive(caps.layers > 0, "Layer count is not reported")
        }
        Requirement::Macro => {
            if caps.macro_count == 0 {
                Support::Unsupported("No macro slots reported")
            } else {
                positive(caps.macros, "Macro support is not reported")
            }
        }
        Requirement::TapDance => {
            if caps.tap_dance_count == 0 {
                Support::Unsupported("No Tap Dance slots reported")
            } else {
                positive(caps.tap_dance, "Tap Dance support is not reported")
            }
        }
        Requirement::Custom => {
            if caps.custom_count > 0 {
                Support::Supported
            } else {
                Support::Unsupported("No descriptor-defined custom keys")
            }
        }
        Requirement::Magic(index) => {
            if index >= crate::keycode::QMK_MAGIC_KEYCODE_COUNT {
                Support::Unsupported("Invalid Magic action index")
            } else if caps.magic_keycodes & (1u64 << index) != 0 {
                Support::Supported
            } else {
                Support::Unsupported("Magic action is not in the reported capability mask")
            }
        }
        Requirement::Rgb => positive(caps.rgb, "RGB support is not reported"),
        Requirement::Backlight => {
            lighting_support(caps, caps.lighting == LightingBackend::BacklightRgbLight)
        }
        Requirement::RgbLight => lighting_support(
            caps,
            matches!(
                caps.lighting,
                LightingBackend::RgbLight | LightingBackend::BacklightRgbLight
            ),
        ),
        Requirement::RgbMatrix => {
            lighting_support(caps, caps.lighting == LightingBackend::RgbMatrix)
        }
        // A backend declaration proves its controls, not each compiled effect.
        // The current descriptor/protocol has no positive per-preset report.
        Requirement::RgbLightEffect => {
            let known = (0x782b..=0x7833).map(|keycode| caps.action_evidence.rgblight_preset_action(keycode));
            if known.clone().any(|value| value == Some(true)) {
                requirement_support(Requirement::RgbLight, caps)
            } else {
                explicit_support(known.flatten().next().map(|_| false))
            }
        }
        Requirement::Mouse => positive(caps.mouse_keys, "Mouse-key support is not reported"),
        Requirement::Combo => positive(caps.combo, "Combo support is not reported"),
        Requirement::AutoShift => positive(caps.auto_shift, "Auto Shift support is not reported"),
        Requirement::CapsWord => positive(caps.caps_word, "Caps Word support is not reported"),
        Requirement::RepeatKey => positive(caps.repeat_key, "Repeat Key support is not reported"),
        Requirement::AltRepeatKey => positive(
            caps.alt_repeat_key,
            "Alternate Repeat support is not reported",
        ),
        Requirement::LayerLock => positive(caps.layer_lock, "Layer Lock support is not reported"),
        Requirement::PersistentDefaultLayer => positive(
            caps.persistent_default_layer,
            "Persistent default layer support is not reported",
        ),
        Requirement::DynamicMacro => match caps.firmware {
            FirmwareFamily::Rmk | FirmwareFamily::Rynk => {
                Support::Unsupported("Firmware has no Dynamic Macro recording action")
            }
            FirmwareFamily::Unknown | FirmwareFamily::Qmk => optional_action_support(
                caps, crate::firmware_action_evidence::QmkOptionalAction::DynamicMacroRecording,
            ),
        },
        // The native decoder explicitly implements these primitives as actions
        // (src/rynk/keycode.rs). Its caller still validates the actual decoder;
        // optional QMK builds have no equivalent feature report today.
        Requirement::GraveEscape | Requirement::SpaceCadet => match caps.firmware {
            FirmwareFamily::Rmk | FirmwareFamily::Rynk => Support::Supported,
            FirmwareFamily::Unknown | FirmwareFamily::Qmk => optional_action_support(caps,
                if requirement == Requirement::GraveEscape {
                    crate::firmware_action_evidence::QmkOptionalAction::GraveEscape
                } else {
                    crate::firmware_action_evidence::QmkOptionalAction::SpaceCadet
                }),
        },
        Requirement::Make => optional_action_support(caps, crate::firmware_action_evidence::QmkOptionalAction::Make),
        Requirement::Debug => optional_action_support(caps, crate::firmware_action_evidence::QmkOptionalAction::Debug),
        Requirement::KeyLock => optional_action_support(caps, crate::firmware_action_evidence::QmkOptionalAction::KeyLock),
    }
}

fn explicit_support(evidence: Option<bool>) -> Support {
    match evidence {
        Some(true) => Support::Supported,
        Some(false) => Support::Unsupported("The firmware reports no executable action for this keycode"),
        None => Support::Unknown("Optional action support is not reported by this firmware"),
    }
}

fn optional_action_support(caps: &Capabilities, action: crate::firmware_action_evidence::QmkOptionalAction) -> Support {
    if matches!(caps.firmware, FirmwareFamily::Rmk | FirmwareFamily::Rynk) {
        return Support::Unsupported("This optional QMK action is not implemented by the native firmware");
    }
    explicit_support(caps.action_evidence.optional_action(action))
}

fn lighting_support(caps: &Capabilities, matching_backend: bool) -> Support {
    if caps.lighting == LightingBackend::Unknown {
        Support::Unknown("Lighting backend is not reported")
    } else if !matching_backend {
        Support::Unsupported("Action requires a different lighting backend")
    } else {
        positive(caps.rgb, "RGB support is not reported")
    }
}

/// Protocol layer primitives. The shared picker, builder validation and
/// feature grammar use this one operation inventory, not UI-owned subsets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LayerOperation {
    pub(crate) base: u16,
    pub(crate) name: &'static str,
    pub(crate) hint: &'static str,
    pub(crate) tap_macro: bool,
    pub(crate) held_macro: bool,
}

pub(crate) const LAYER_OPERATIONS: &[LayerOperation] = &[
    LayerOperation { base: 0x5220, name: "MO", hint: "Hold to activate, release to return", tap_macro: false, held_macro: true },
    LayerOperation { base: 0x5260, name: "TG", hint: "Tap to toggle on/off", tap_macro: true, held_macro: false },
    LayerOperation { base: 0x5280, name: "OSL", hint: "Active for next keypress only", tap_macro: true, held_macro: false },
    LayerOperation { base: 0x52C0, name: "TT", hint: "Hold = MO, tap = toggle", tap_macro: false, held_macro: false },
    LayerOperation { base: 0x5200, name: "TO", hint: "Switch and stay on this layer", tap_macro: true, held_macro: false },
    LayerOperation { base: 0x5240, name: "DF", hint: "Set as permanent base layer", tap_macro: true, held_macro: false },
    LayerOperation { base: 0x52E0, name: "PDF", hint: "key_picker.layer_pdf_tooltip", tap_macro: true, held_macro: false },
    LayerOperation { base: 0x4000, name: "LT", hint: "key_picker_text.hold_activate_layer_tap_keycode_set_key_via_right_click_afterwards", tap_macro: false, held_macro: false },
];

/// QMK/Vial LM packs the layer in bits 5..8 and the sided modifier in bits 0..4.
pub(crate) fn layer_mod_parts(value: u16) -> Option<(u16, u16)> {
    (value & 0xFE00 == 0x5000).then_some(((value >> 5) & 0xF, value & 0x1F))
}

/// Encode only the protocol's layer field, retaining modifier/tap payloads.
/// Invalid masks, unknown operations and out-of-range layers are not choices.
pub(crate) fn layer_builder_value(base: u16, layer: usize) -> Option<u16> {
    if base & 0xF000 == 0x4000 {
        return (layer < 16).then(|| (base & 0xF0FF) | ((layer as u16) << 8));
    }
    if let Some((_, mods)) = layer_mod_parts(base) {
        return (layer < 16 && mods & 0xF != 0)
            .then(|| 0x5000 | ((layer as u16) << 5) | mods);
    }
    LAYER_OPERATIONS.iter().any(|op| op.base == base & 0xFFE0 && op.base != 0x4000)
        .then_some(())
        .filter(|_| layer < 32)
        .map(|_| (base & 0xFFE0) | layer as u16)
}

/// An unfinished picker constructor is not a final keycode: its tap key
/// has not been chosen yet. Validate the constructor's own requirements.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ActionBuilder {
    Layer(u16),
    ModifierChord(u16),
    ModTap(u16),
}

pub(crate) fn builder_support(builder: ActionBuilder, caps: &Capabilities) -> Support {
    match builder {
        ActionBuilder::Layer(base) => match layer_builder_value(base, 0) {
            Some(_) if base & 0xF000 == 0x4000 => requirement_support(Requirement::LayerTap, caps),
            Some(value) => keycode_support(value, caps),
            None => Support::Unsupported("The layer constructor is not classified"),
        },
        ActionBuilder::ModifierChord(base)
            if (0x0100..=0x1F00).contains(&base) && base & 0xFF == 0 =>
        {
            modifier_support(base >> 8)
        }
        ActionBuilder::ModTap(base) if (0x2000..=0x3F00).contains(&base) && base & 0xFF == 0 => {
            modifier_support((base >> 8) & 0x1F)
        }
        _ => Support::Unsupported("The action constructor is not classified"),
    }
}

/// Bytecode execution is a different contract from a keymap assignment.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MacroCapabilities {
    pub(crate) extended: bool,
    pub(crate) universal: bool,
    pub(crate) symbols: bool,
    pub(crate) russian_letters: bool,
    pub(crate) numero: bool,
    pub(crate) extended_russian_letters: bool,
    /// Connection-local proof for the actual QMK descriptor slots, not RMK aliases.
    pub(crate) qmk_direct_symbols: [u64; 4],
}

impl MacroCapabilities {
    pub(crate) fn with_qmk_direct_symbols(mut self, slots: impl Iterator<Item = u16>) -> Self {
        for value in slots {
            if let Some((word, mask)) = Self::qmk_symbol_slot(value) {
                self.qmk_direct_symbols[word] |= mask;
            }
        }
        self
    }

    pub(crate) fn supports_qmk_direct_symbol(self, value: u16) -> bool {
        Self::qmk_symbol_slot(value).is_some_and(|(word, mask)| self.qmk_direct_symbols[word] & mask != 0)
    }

    fn qmk_symbol_slot(value: u16) -> Option<(usize, u64)> {
        if !(0x7E00..=0x7EFF).contains(&value) {
            return None;
        }
        let slot = usize::from(value - 0x7E00);
        Some((slot / 64, 1 << (slot % 64)))
    }
}

impl Capabilities {
    pub(crate) fn uses_qmk_ruen_macro_slots(&self) -> bool {
        match self.firmware {
            FirmwareFamily::Qmk => true,
            FirmwareFamily::Unknown => self.action_evidence.reports_legacy_ruen_macro_slots(),
            FirmwareFamily::Rmk | FirmwareFamily::Rynk => false,
        }
    }
}

/// The native Rynk editor bridge is lossless for every named User action.
/// Vial firmware retains its separately advertised, narrower alias codec.
pub(crate) fn universal_macro_alias_id(value: u16, firmware: FirmwareFamily) -> Option<u8> {
    if firmware == FirmwareFamily::Qmk {
        return None;
    }
    if firmware != FirmwareFamily::Rynk
        && !matches!(value, 0x7E80..=0x7E84 | 0x7E90..=0x7EB3)
    {
        return None;
    }
    crate::universal_symbols::macro_alias_user_id(value)
}

pub(crate) fn macro_keycode_support(
    value: u16,
    held: bool,
    caps: &Capabilities,
    codec: MacroCapabilities,
) -> Support {
    if !caps.macros || caps.macro_count == 0 {
        return Support::Unsupported("The firmware has no writable macro slots");
    }
    if value >= 0x0100 && !codec.extended {
        return Support::Unsupported("The firmware does not support extended macro keycodes");
    }
    if caps.uses_qmk_ruen_macro_slots() && (0x7E00..=0x7EFF).contains(&value) {
        // QMK carries the descriptor's real keyboard keycode through the
        // extended Tap opcode. Never reinterpret it as an RMK USER alias.
        return if held {
            Support::Unsupported("QMK Universal Symbols support Tap only")
        } else {
            positive(codec.supports_qmk_direct_symbol(value), "The QMK macro cannot safely execute this descriptor action")
        };
    }
    if let Some(id) = universal_macro_alias_id(value, caps.firmware) {
        if held {
            return Support::Unsupported("Universal macro aliases support Tap only");
        }
        let russian = crate::universal_symbols::RUSSIAN_LETTERS.iter().any(|letter| letter.user_id == id);
        let native = crate::universal_symbols::binding(id);
        return positive(
            codec.universal && codec.symbols
                && (!russian || codec.russian_letters)
                && (!crate::universal_symbols::binding_contains_numero(native) || codec.numero)
                && (!crate::universal_symbols::binding_contains_extended_russian_letter(native) || codec.extended_russian_letters),
            "The firmware does not advertise this macro action",
        );
    }
    // Neither slot bytecode nor a modifier chord has a physical key to inherit.
    if matches!(value, 0 | 1 | 0xFF00..=0xFFFF)
        || ((0x0100..0x2000).contains(&value) && value as u8 == 1)
    {
        return Support::Unsupported("The macro step cannot encode this key action");
    }
    let support = keycode_support(value, caps);
    if !support.is_supported() {
        return support;
    }
    match caps.firmware {
        FirmwareFamily::Rynk | FirmwareFamily::Rmk => {
            // Rynk sends MacroOps directly; RMK's Vial codec unwraps Single/Tap
            // to the same MacroOps, but only with its advertised extended grant.
            if crate::rynk::macros::rmk_macro_runtime_supports(value, held) {
                Support::Supported
            } else {
                Support::Unsupported("The macro runtime does not execute this action for the selected step")
            }
        }
        FirmwareFamily::Qmk | FirmwareFamily::Unknown => {
            vial_macro_runtime_support(value, held, caps.firmware == FirmwareFamily::Qmk)
        }
    }
}

fn vial_macro_runtime_support(value: u16, held: bool, qmk: bool) -> Support {
    // QMK's byte-sized ops go through send_string; Mod+Key goes through
    // register_code16/unregister_code16. Catalog admission already checked the
    // named usage (including media, mouse, and the chord payload).
    if value < 0x2000 {
        return Support::Supported;
    }
    // Vial's remaining 16-bit ops use action_exec at one synthetic matrix
    // position. LM is a direct press/release (ACT_LAYER_MODS), unlike LT/TT.
    if LAYER_OPERATIONS.iter().any(|op| {
        op.base == value & 0xFFE0 && if held { op.held_macro } else { op.tap_macro }
    }) {
        return Support::Supported;
    }
    // For confirmed QMK, the ordinary quantum processors also run from that
    // position. Admit feature-gated, self-contained controls as complete taps.
    // Do not admit tapping gestures, unknown custom handlers, resets, or
    // actions that can record/replay another action or reconfigure held keys.
    let executes_on_qmk = if held {
        value & 0xFE00 == 0x5000
    } else {
        crate::keycode::KEYCODES.iter().any(|key| {
            key.value == value && matches!(key.requirement,
                Requirement::Backlight | Requirement::RgbLight | Requirement::RgbMatrix
                | Requirement::RgbLightEffect | Requirement::Combo | Requirement::AutoShift
                | Requirement::CapsWord | Requirement::GraveEscape | Requirement::LayerLock
                | Requirement::Debug)
        })
    };
    if executes_on_qmk {
        positive(qmk, "QMK macro execution is not reported by this firmware")
    } else {
        Support::Unsupported("The macro runtime does not execute this action for the selected step")
    }
}

/// A layer index has no portable meaning on a different keyboard.
pub(crate) fn macro_keycode_has_layer_index(value: u16) -> bool {
    value & 0xF000 == 0x4000 || value & 0xFE00 == 0x5000
        || LAYER_OPERATIONS.iter().any(|op| op.base == value & 0xFFE0)
}

fn positive(reported: bool, missing: &'static str) -> Support {
    if reported {
        Support::Supported
    } else {
        Support::Unknown(missing)
    }
}

/// First honor the catalog's explicit requirement, then validate structure
/// and resources. Only the listed protocol-v6 wire shapes can bypass catalog
/// lookup; recognizing arbitrary u16 values (or HID-page holes) is not evidence.
pub(crate) fn keycode_support(value: u16, caps: &Capabilities) -> Support {
    let requirement = if let Some(key) = crate::keycode::KEYCODES
        .iter()
        .find(|key| key.value == value)
    {
        key.requirement
    } else {
        match value {
            0x0100..=0x1FFF => Requirement::ModifierChord,
            0x2000..=0x3FFF => Requirement::ModTap,
            0x4000..=0x4FFF => Requirement::LayerTap,
            0x5000..=0x51FF => Requirement::LayerMod,
            0x5200..=0x529F | 0x52C0..=0x52DF => Requirement::Layer,
            0x52A0..=0x52BF => Requirement::OneShotModifier,
            0x52E0..=0x52FF => Requirement::PersistentDefaultLayer,
            0x5700..=0x57FF => Requirement::TapDance,
            0x7700..=0x77FF => Requirement::Macro,
            0x7E00..=0x7E3F => Requirement::Custom,
            _ => return Support::Unsupported("Unclassified keycode"),
        }
    };
    if requirement == Requirement::RgbLightEffect {
        let support = explicit_support(caps.action_evidence.rgblight_preset_action(value));
        return if support.is_supported() { requirement_support(Requirement::RgbLight, caps) } else { support };
    }
    let support = requirement_support(requirement, caps);
    if !support.is_supported() {
        return support;
    }
    match value {
        0x0100..=0x3FFF => {
            let modifiers = modifier_support((value >> 8) & 0x1F);
            if !modifiers.is_supported() {
                return modifiers;
            }
            // The wire can hold only an eight-bit tap key. In particular,
            // mouse keys still require their own positive capability evidence.
            keycode_support(value & 0xFF, caps)
        }
        0x4000..=0x4FFF => {
            let layer = in_bounds(
                usize::from((value >> 8) & 0xF),
                caps.layers,
                "Layer index exceeds reported count",
            );
            if !layer.is_supported() {
                return layer;
            }
            keycode_support(value & 0xFF, caps)
        }
        0x5000..=0x51FF => {
            let layer = in_bounds(
                usize::from((value >> 5) & 0xF),
                caps.layers,
                "Layer index exceeds reported count",
            );
            if !layer.is_supported() {
                return layer;
            }
            modifier_support(value & 0x1F)
        }
        0x5200..=0x529F | 0x52C0..=0x52FF => in_bounds(
            usize::from(value & 0x1F),
            caps.layers,
            "Layer index exceeds reported count",
        ),
        0x52A0..=0x52BF => modifier_support(value & 0x1F),
        0x5700..=0x57FF => in_bounds(
            usize::from(value - 0x5700),
            caps.tap_dance_count,
            "Tap Dance slot exceeds reported count",
        ),
        0x7700..=0x77FF => in_bounds(
            usize::from(value - 0x7700),
            caps.macro_count,
            "Macro slot exceeds reported count",
        ),
        0x7E00..=0x7E3F => in_bounds(
            usize::from(value - 0x7E00),
            caps.custom_count,
            "Custom key exceeds descriptor count",
        ),
        // Reached only for an explicitly classified catalog action. Unknown
        // values already returned above; no default-allow wire range exists.
        _ => support,
    }
}

fn modifier_support(bits: u16) -> Support {
    if bits & 0xF == 0 {
        Support::Unsupported("Modifier action has no modifier bits")
    } else {
        Support::Supported
    }
}

fn in_bounds(index: usize, count: usize, reason: &'static str) -> Support {
    if index < count {
        Support::Supported
    } else {
        Support::Unsupported(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reported_caps() -> Capabilities {
        Capabilities {
            firmware: FirmwareFamily::Qmk,
            action_evidence: Default::default(),
            rgb: true,
            lighting: LightingBackend::RgbLight,
            mouse_keys: true,
            macros: true,
            tap_dance: true,
            combo: true,
            auto_shift: true,
            caps_word: true,
            repeat_key: true,
            alt_repeat_key: true,
            layer_lock: true,
            persistent_default_layer: true,
            layers: 4,
            macro_count: 2,
            tap_dance_count: 3,
            custom_count: 2,
            magic_keycodes: crate::keycode::QMK_MAGIC_KEYCODE_ALL_MASK,
        }
    }

    #[test]
    fn lighting_and_lock_identities_match_protocol_v6() {
        // Lighting: pinned Vial v6 table + quantum/keycodes.h. QK_LOCK: firmware header.
        for (name, value) in [
            ("QK_LOCK", 0x7C59),
            ("RGB_TOG", 0x7820),
            ("RGB_MOD", 0x7821),
            ("RGB_RMOD", 0x7822),
            ("RGB_HUI", 0x7823),
            ("RGB_HUD", 0x7824),
            ("RGB_SAI", 0x7825),
            ("RGB_SAD", 0x7826),
            ("RGB_VAI", 0x7827),
            ("RGB_VAD", 0x7828),
            ("RGB_SPI", 0x7829),
            ("RGB_SPD", 0x782A),
        ] {
            let key = crate::keycode::KEYCODES
                .iter()
                .find(|key| key.name == name)
                .unwrap();
            assert_eq!(key.value, value, "{name}");
        }
    }

    #[test]
    fn rgb_flag_alone_never_proves_the_lighting_keycode_backend() {
        let caps = Capabilities {
            rgb: true,
            ..Capabilities::default()
        };
        assert_eq!(
            requirement_support(Requirement::Rgb, &caps),
            Support::Supported
        );
        assert!(matches!(
            keycode_support(0x7820, &caps),
            Support::Unknown(_)
        ));
    }

    #[test]
    fn curated_lighting_controls_have_explicit_catalog_requirements() {
        let groups: &[(Requirement, &[(&str, u16)])] = &[
            (
                Requirement::Backlight,
                &[
                    ("BL_ON", 0x7800),
                    ("BL_OFF", 0x7801),
                    ("BL_TOGG", 0x7802),
                    ("BL_DEC", 0x7803),
                    ("BL_INC", 0x7804),
                    ("BL_STEP", 0x7805),
                    ("BL_BRTG", 0x7806),
                ],
            ),
            (
                Requirement::RgbLightEffect,
                &[
                    ("RGB_M_P", 0x782B),
                    ("RGB_M_B", 0x782C),
                    ("RGB_M_R", 0x782D),
                    ("RGB_M_SW", 0x782E),
                    ("RGB_M_SN", 0x782F),
                    ("RGB_M_K", 0x7830),
                    ("RGB_M_X", 0x7831),
                    ("RGB_M_G", 0x7832),
                    ("RGB_M_T", 0x7833),
                ],
            ),
            (
                Requirement::RgbMatrix,
                &[
                    ("RM_ON", 0x7840),
                    ("RM_OFF", 0x7841),
                    ("RM_TOGG", 0x7842),
                    ("RM_NEXT", 0x7843),
                    ("RM_PREV", 0x7844),
                    ("RM_HUEU", 0x7845),
                    ("RM_HUED", 0x7846),
                    ("RM_SATU", 0x7847),
                    ("RM_SATD", 0x7848),
                    ("RM_VALU", 0x7849),
                    ("RM_VALD", 0x784A),
                    ("RM_SPDU", 0x784B),
                    ("RM_SPDD", 0x784C),
                ],
            ),
        ];
        for &(requirement, keys) in groups {
            for &(name, value) in keys {
                let key = crate::keycode::KEYCODES.iter().find(|key| key.name == name);
                assert!(key.is_some(), "Missing catalog lighting action {name}");
                let key = key.unwrap();
                assert_eq!(key.value, value, "{name}");
                assert_eq!(key.requirement, requirement, "{name}");
            }
        }
        for key in crate::keycode::KEYCODES
            .iter()
            .filter(|key| (0x7820..=0x782A).contains(&key.value))
        {
            assert_eq!(key.requirement, Requirement::RgbLight, "{}", key.name);
        }
    }

    #[test]
    fn lighting_backends_require_exact_descriptor_and_positive_rgb_evidence() {
        for (descriptor, backend) in [
            (None, LightingBackend::Unknown),
            (Some("none"), LightingBackend::Unknown),
            (Some("QMK_RGBLIGHT"), LightingBackend::Unknown),
            (Some("qmk_rgblight"), LightingBackend::RgbLight),
            (
                Some("qmk_backlight_rgblight"),
                LightingBackend::BacklightRgbLight,
            ),
            (Some("vialrgb"), LightingBackend::RgbMatrix),
        ] {
            assert_eq!(LightingBackend::from_descriptor(descriptor), backend);
            for rgb in [false, true] {
                let caps = Capabilities {
                    lighting: backend,
                    rgb,
                    ..Capabilities::default()
                };
                for (requirement, compatible) in [
                    (
                        Requirement::Backlight,
                        backend == LightingBackend::BacklightRgbLight,
                    ),
                    (
                        Requirement::RgbLight,
                        matches!(
                            backend,
                            LightingBackend::RgbLight | LightingBackend::BacklightRgbLight
                        ),
                    ),
                    (
                        Requirement::RgbMatrix,
                        backend == LightingBackend::RgbMatrix,
                    ),
                ] {
                    let support = requirement_support(requirement, &caps);
                    if backend == LightingBackend::Unknown || (compatible && !rgb) {
                        assert!(
                            matches!(support, Support::Unknown(_)),
                            "{descriptor:?} {requirement:?}"
                        );
                    } else if !compatible {
                        assert!(
                            matches!(support, Support::Unsupported(_)),
                            "{descriptor:?} {requirement:?}"
                        );
                    } else {
                        assert_eq!(
                            support,
                            Support::Supported,
                            "{descriptor:?} {requirement:?}"
                        );
                    }
                }
                assert!(matches!(
                    requirement_support(Requirement::RgbLightEffect, &caps),
                    Support::Unknown(_)
                ));
            }
        }
    }

    #[test]
    fn optional_actions_require_their_own_positive_evidence() {
        let none = Capabilities::default();
        let all = reported_caps();
        let cases: &[(Requirement, u16, fn(&mut Capabilities))] = &[
            (Requirement::Rgb, 0x7820, |caps| caps.rgb = false),
            (Requirement::Mouse, 0x00CD, |caps| caps.mouse_keys = false),
            (Requirement::Combo, 0x7C52, |caps| caps.combo = false),
            (Requirement::AutoShift, 0x7C15, |caps| {
                caps.auto_shift = false
            }),
            (Requirement::CapsWord, 0x7C73, |caps| caps.caps_word = false),
            (Requirement::RepeatKey, 0x7C79, |caps| {
                caps.repeat_key = false
            }),
            (Requirement::AltRepeatKey, 0x7C7A, |caps| {
                caps.alt_repeat_key = false
            }),
            (Requirement::LayerLock, 0x7C7B, |caps| {
                caps.layer_lock = false
            }),
            (Requirement::PersistentDefaultLayer, 0x52E0, |caps| {
                caps.persistent_default_layer = false
            }),
        ];
        for &(requirement, value, disable) in cases {
            let mut isolated = all;
            disable(&mut isolated);
            assert!(
                matches!(
                    requirement_support(requirement, &isolated),
                    Support::Unknown(_)
                ),
                "{requirement:?}"
            );
            assert!(
                !keycode_support(value, &isolated).is_supported(),
                "{value:#06x}"
            );
            assert!(
                matches!(requirement_support(requirement, &none), Support::Unknown(_)),
                "{requirement:?}"
            );
            assert!(
                !keycode_support(value, &none).is_supported(),
                "{value:#06x}"
            );
            assert_eq!(
                requirement_support(requirement, &all),
                Support::Supported,
                "{requirement:?}"
            );
            assert_eq!(
                keycode_support(value, &all),
                Support::Supported,
                "{value:#06x}"
            );
        }
        assert!(!requirement_support(Requirement::Unknown, &all).is_supported());
    }

    #[test]
    fn unfinished_builders_validate_their_own_requirements_and_shape() {
        let caps = reported_caps();
        for builder in [
            ActionBuilder::Layer(0x4000),
            // An LT template can carry an old layer: selection replaces it.
            ActionBuilder::Layer(0x4F00),
            ActionBuilder::Layer(0x5220),
            ActionBuilder::ModifierChord(0x0100),
            ActionBuilder::ModTap(0x2100),
        ] {
            assert!(builder_support(builder, &caps).is_supported(), "{builder:?}");
        }
        assert_eq!(layer_builder_value(0x4F00, 3), Some(0x4300));
        assert!(!keycode_support(0x4F04, &caps).is_supported());
        for builder in [
            ActionBuilder::Layer(0x5000),
            ActionBuilder::Layer(0xFFFF),
            ActionBuilder::ModifierChord(0x0104),
            ActionBuilder::ModifierChord(0x1000),
            ActionBuilder::ModTap(0x2000),
        ] {
            assert!(!builder_support(builder, &caps).is_supported(), "{builder:?}");
        }
        assert!(
            !builder_support(ActionBuilder::Layer(0x4000), &Capabilities::default()).is_supported()
        );
        assert!(!builder_support(
            ActionBuilder::Layer(0x52E0),
            &Capabilities {
                persistent_default_layer: false,
                ..caps
            }
        )
        .is_supported());
        assert!(
            builder_support(ActionBuilder::ModTap(0x2100), &Capabilities::default()).is_supported()
        );
    }

    #[test]
    fn macro_codec_is_not_a_keymap_permission_fallback() {
        let caps = reported_caps();
        let extended = MacroCapabilities {
            extended: true,
            ..Default::default()
        };
        assert!(macro_keycode_support(0x0004, false, &caps, extended).is_supported());
        assert!(macro_keycode_support(0x0104, false, &caps, extended).is_supported());
        assert!(macro_keycode_support(0x5221, true, &caps, extended).is_supported());
        assert!(macro_keycode_support(0x5261, false, &caps, extended).is_supported());
        for (code, held) in [
            (0, false),
            (1, false),
            (0x2104, false),
            (0x5700, false),
            (0x7700, false),
            (0x7C53, false),
            (0x5261, true),
            (0x5221, false),
        ] {
            assert!(
                !macro_keycode_support(code, held, &caps, extended).is_supported(),
                "{code:#06x} held={held}"
            );
        }
        assert!(
            !macro_keycode_support(0x0104, false, &caps, MacroCapabilities::default())
                .is_supported()
        );
        assert!(
            !macro_keycode_support(0x0004, false, &Capabilities::default(), extended)
                .is_supported()
        );
    }

    #[test]
    fn macro_layer_mod_requires_reported_extended_playback_and_hold_edges() {
        let extended = MacroCapabilities {
            extended: true,
            ..Default::default()
        };
        // LM(1, RCtrl + RShift); its layer and modifier are real wire fields.
        let lm = 0x5033;
        for firmware in [FirmwareFamily::Qmk, FirmwareFamily::Rmk, FirmwareFamily::Rynk] {
            let caps = Capabilities { firmware, ..reported_caps() };
            assert!(macro_keycode_support(lm, true, &caps, extended).is_supported(), "{firmware:?}");
            assert!(!macro_keycode_support(lm, false, &caps, extended).is_supported());
            assert!(!macro_keycode_support(lm, true, &caps, MacroCapabilities::default()).is_supported());
            for bad in [0x5030, 0x5093] { // right-hand flag without modifiers; unreported layer 4
                assert!(!macro_keycode_support(bad, true, &caps, extended).is_supported());
            }
        }
        let unknown = Capabilities { firmware: FirmwareFamily::Unknown, ..reported_caps() };
        assert!(matches!(macro_keycode_support(lm, true, &unknown, extended), Support::Unknown(_)));
    }

    #[test]
    fn macro_extension_uses_runtime_shape_and_live_feature_support() {
        let extended = MacroCapabilities { extended: true, ..Default::default() };
        let qmk = reported_caps();
        let rmk = Capabilities { firmware: FirmwareFamily::Rmk, ..qmk };
        let rynk = Capabilities { firmware: FirmwareFamily::Rynk, ..qmk };
        for caps in [qmk, rmk, rynk] {
            for held in [false, true] {
                for bad in [0x0101, 0x2104, 0x4104, 0x52C1, 0x5700, 0x7700, 0x7C00, 0x7C03, 0x7E00] {
                    assert!(!macro_keycode_support(bad, held, &caps, extended).is_supported(), "{bad:#06x} {caps:?}");
                }
            }
            assert!(macro_keycode_support(0x7C73, false, &caps, extended).is_supported()); // Caps Word Toggle
            assert!(!macro_keycode_support(0x7C73, true, &caps, extended).is_supported());
            let no_caps_word = Capabilities { caps_word: false, ..caps };
            assert!(!macro_keycode_support(0x7C73, false, &no_caps_word, extended).is_supported());
        }
        // Native/Vial-RMK dispatch OSM as a single action; QMK uses action tapping.
        assert!(!macro_keycode_support(0x52A2, false, &qmk, extended).is_supported());
        for caps in [rmk, rynk] {
            assert!(macro_keycode_support(0x52A2, false, &caps, extended).is_supported());
            assert!(!macro_keycode_support(0x52A2, true, &caps, extended).is_supported());
            assert!(!macro_keycode_support(0x7820, false, &caps, extended).is_supported());
            // RMK repeats only a HID key; QMK may re-enter a quantum action.
            assert!(macro_keycode_support(0x7C79, false, &caps, extended).is_supported());
            assert!(!macro_keycode_support(0x7C79, true, &caps, extended).is_supported());
        }
        assert!(!macro_keycode_support(0x7C79, false, &qmk, extended).is_supported());
        assert!(macro_keycode_support(0x7820, false, &qmk, extended).is_supported()); // RGBLight Toggle
    }

    #[test]
    fn macro_aliases_require_their_codec_and_tap_context() {
        let caps = Capabilities {
            firmware: FirmwareFamily::Rmk,
            ..reported_caps()
        };
        let codec = MacroCapabilities {
            extended: true,
            universal: true,
            symbols: true,
            russian_letters: false,
            ..Default::default()
        };
        for code in [0x7E80, 0x7E90] {
            assert!(macro_keycode_support(code, false, &caps, codec).is_supported());
            assert!(!macro_keycode_support(code, true, &caps, codec).is_supported());
        }
        assert!(!macro_keycode_support(0x7EB0, false, &caps, codec).is_supported());
        assert!(macro_keycode_support(
            0x7EB0,
            false,
            &caps,
            MacroCapabilities {
                russian_letters: true,
                ..codec
            }
        )
        .is_supported());
        assert!(!macro_keycode_support(
            0x7E90,
            false,
            &caps,
            MacroCapabilities {
                extended: false,
                ..codec
            }
        )
        .is_supported());
        assert!(!macro_keycode_support(
            0x7E90,
            false,
            &caps,
            MacroCapabilities {
                universal: false,
                ..codec
            }
        )
        .is_supported());
    }

    #[test]
    fn ordinary_macros_never_prove_dynamic_macro_recording() {
        for firmware in [
            FirmwareFamily::Unknown,
            FirmwareFamily::Qmk,
            FirmwareFamily::Rmk,
            FirmwareFamily::Rynk,
        ] {
            let caps = Capabilities {
                firmware,
                ..reported_caps()
            };
            assert_eq!(keycode_support(0x7700, &caps), Support::Supported);
            for value in 0x7C53..=0x7C57 {
                let support = keycode_support(value, &caps);
                match firmware {
                    FirmwareFamily::Unknown | FirmwareFamily::Qmk => {
                        assert!(matches!(support, Support::Unknown(_)))
                    }
                    FirmwareFamily::Rmk | FirmwareFamily::Rynk => {
                        assert!(matches!(support, Support::Unsupported(_)))
                    }
                }
                assert!(!support.is_supported());
            }
        }
    }

    #[test]
    fn qmk_family_does_not_prove_unreported_optional_features() {
        for firmware in [FirmwareFamily::Unknown, FirmwareFamily::Qmk] {
            let caps = Capabilities {
                firmware,
                ..reported_caps()
            };
            for value in [
                0x7C02, 0x7C59, 0x7C14, 0x7C16, 0x7C18, 0x7C19, 0x7C1A, 0x7C1B, 0x7C1C, 0x7C1D,
                0x7C1E,
            ] {
                assert!(
                    matches!(keycode_support(value, &caps), Support::Unknown(_)),
                    "{value:#06x}"
                );
            }
        }
        // These are explicit implementations in the existing native decoder,
        // not an optional feature inferred from a firmware-family name.
        for firmware in [FirmwareFamily::Rmk, FirmwareFamily::Rynk] {
            let caps = Capabilities {
                firmware,
                ..reported_caps()
            };
            for value in [
                0x7C00, 0x7C03, 0x7C16, 0x7C18, 0x7C19, 0x7C1A, 0x7C1B, 0x7C1C, 0x7C1D, 0x7C1E,
            ] {
                assert_eq!(
                    keycode_support(value, &caps),
                    Support::Supported,
                    "{value:#06x}"
                );
            }
        }
    }

    #[test]
    fn magic_actions_use_only_their_own_reported_bit() {
        for index in 0..crate::keycode::QMK_MAGIC_KEYCODE_COUNT {
            let value = 0x7000 + u16::from(index);
            let caps = Capabilities {
                magic_keycodes: 1u64 << index,
                ..Capabilities::default()
            };
            assert_eq!(keycode_support(value, &caps), Support::Supported);
            let other = 0x7000 + u16::from((index + 1) % crate::keycode::QMK_MAGIC_KEYCODE_COUNT);
            assert!(!keycode_support(other, &caps).is_supported());
            assert!(!keycode_support(value, &Capabilities::default()).is_supported());
        }
        assert!(!requirement_support(Requirement::Magic(64), &reported_caps()).is_supported());
        assert!(!keycode_support(0x7023, &reported_caps()).is_supported());
    }

    #[test]
    fn structural_actions_check_layers_and_modifier_masks() {
        let caps = reported_caps();
        for base in [0x5200, 0x5220, 0x5240, 0x5260, 0x5280, 0x52C0, 0x52E0] {
            assert_eq!(
                keycode_support(base + 3, &caps),
                Support::Supported,
                "{base:#06x}"
            );
            assert!(
                matches!(keycode_support(base + 4, &caps), Support::Unsupported(_)),
                "{base:#06x}"
            );
            assert!(!keycode_support(base, &Capabilities::default()).is_supported());
        }
        for value in [0x2104, 0x3104, 0x4304, 0x5061, 0x5078, 0x52A1, 0x52B8] {
            assert_eq!(
                keycode_support(value, &caps),
                Support::Supported,
                "{value:#06x}"
            );
        }
        for value in [
            0x4404, 0x5081, 0x1004, 0x2004, 0x3004, 0x5000, 0x5010, 0x52A0, 0x52B0,
        ] {
            assert!(
                matches!(keycode_support(value, &caps), Support::Unsupported(_)),
                "{value:#06x}"
            );
        }
        let full = Capabilities { layers: 32, ..caps };
        for value in [
            0x4F04, 0x51E1, 0x521F, 0x523F, 0x525F, 0x527F, 0x529F, 0x52DF, 0x52FF,
        ] {
            assert_eq!(
                keycode_support(value, &full),
                Support::Supported,
                "{value:#06x}"
            );
        }
        assert!(!keycode_support(0x5300, &full).is_supported());
        let nonpersistent = Capabilities {
            persistent_default_layer: false,
            ..caps
        };
        assert_eq!(keycode_support(0x5243, &nonpersistent), Support::Supported);
        assert!(!keycode_support(0x52E3, &nonpersistent).is_supported());
    }

    #[test]
    fn structural_tap_keys_are_recursively_admitted() {
        let caps = reported_caps();
        let no_mouse = Capabilities {
            mouse_keys: false,
            ..caps
        };
        for value in [0x01CD, 0x21CD, 0x43CD] {
            assert_eq!(
                keycode_support(value, &caps),
                Support::Supported,
                "{value:#06x}"
            );
            assert!(
                matches!(keycode_support(value, &no_mouse), Support::Unknown(_)),
                "{value:#06x}"
            );
        }
        for value in [0x01C3, 0x21C3, 0x43C3, 0x0102, 0x2103, 0x43FF] {
            assert!(
                !keycode_support(value, &caps).is_supported(),
                "{value:#06x}"
            );
        }
    }

    #[test]
    fn slots_require_both_resource_evidence_and_count_bounds() {
        let caps = reported_caps();
        for value in [0x7700, 0x7701, 0x5700, 0x5702, 0x7E00, 0x7E01] {
            assert_eq!(
                keycode_support(value, &caps),
                Support::Supported,
                "{value:#06x}"
            );
            assert!(!keycode_support(value, &Capabilities::default()).is_supported());
        }
        for value in [0x7702, 0x5703, 0x7E02] {
            assert!(
                matches!(keycode_support(value, &caps), Support::Unsupported(_)),
                "{value:#06x}"
            );
        }
        for (requirement, value) in [
            (Requirement::Macro, 0x7700),
            (Requirement::TapDance, 0x5700),
            (Requirement::Custom, 0x7E00),
        ] {
            assert_eq!(requirement_support(requirement, &caps), Support::Supported);
            assert!(!requirement_support(requirement, &Capabilities::default()).is_supported());
            let no_features = Capabilities {
                macros: false,
                tap_dance: false,
                ..caps
            };
            if requirement != Requirement::Custom {
                assert!(matches!(
                    keycode_support(value, &no_features),
                    Support::Unknown(_)
                ));
            }
        }
        let full = Capabilities {
            macro_count: 256,
            tap_dance_count: 256,
            custom_count: usize::MAX,
            ..caps
        };
        for value in [0x77FF, 0x57FF, 0x7E3F] {
            assert_eq!(
                keycode_support(value, &full),
                Support::Supported,
                "{value:#06x}"
            );
        }
        for value in [0x7E40, 0x7E80, 0x7E90, 0x7EFF] {
            assert!(
                !keycode_support(value, &full).is_supported(),
                "{value:#06x}"
            );
        }
    }

    #[test]
    fn catalog_is_explicit_and_unclassified_wires_are_denied() {
        let caps = reported_caps();
        let mut values = std::collections::HashSet::new();
        for key in crate::keycode::KEYCODES {
            assert_ne!(key.requirement, Requirement::Unknown, "{}", key.name);
            assert!(values.insert(key.value), "duplicate {}", key.name);
            if let Requirement::Magic(index) = key.requirement {
                assert_eq!(key.value, 0x7000 + u16::from(index));
            }
            // Every catalog requirement participates in admission, including
            // denied/unknown entries that remain available to display readers.
            assert_eq!(
                keycode_support(key.value, &caps),
                requirement_support(key.requirement, &caps),
                "{}",
                key.name
            );
        }
        assert_eq!(values.len(), 310);
        for value in [
            2, 3, 0x00C3, 0x00C4, 0x00FF, 0x5300, 0x56FF, 0x5800, 0x7023, 0x7C04, 0x7C50, 0x7807,
            0x7810, 0x7834, 0x784D, 0x7A00, 0x7A22, 0x7E40, 0xFFFF,
        ] {
            assert!(
                matches!(keycode_support(value, &caps), Support::Unsupported(_)),
                "{value:#06x}"
            );
        }
    }

    #[test]
    fn baseline_assignments_do_not_require_optional_evidence() {
        let caps = Capabilities::default();
        for value in [0, 1, 0x0004, 0x0028, 0x00E0, 0x00E7, 0x021E, 0x0104] {
            assert_eq!(
                keycode_support(value, &caps),
                Support::Supported,
                "{value:#06x}"
            );
        }
        assert_eq!(
            requirement_support(Requirement::Core, &caps),
            Support::Supported
        );
        assert_eq!(Support::Supported.reason(), None);
        assert!(Support::Supported.is_supported());
        for support in [Support::Unknown("missing"), Support::Unsupported("absent")] {
            assert!(!support.is_supported());
            assert!(support.reason().is_some());
        }
    }

    #[test]
    fn rynk_universal_native_alias_extension_keeps_vial_codec_limits() {
        let mut caps = reported_caps();
        let codec = MacroCapabilities {
            extended: true, universal: true, symbols: true,
            russian_letters: true, numero: true, extended_russian_letters: true,
            ..Default::default()
        };
        for family in [FirmwareFamily::Qmk, FirmwareFamily::Rmk, FirmwareFamily::Rynk] {
            caps.firmware = family;
            for code in [0x7E80, 0x7E94, 0x7EB0] {
                assert_eq!(macro_keycode_support(code, false, &caps, codec).is_supported(), family != FirmwareFamily::Qmk);
            }
            for code in 0x7EB4..=0x7EB7 {
                assert_eq!(macro_keycode_support(code, false, &caps, codec).is_supported(), family == FirmwareFamily::Rynk);
                assert!(!macro_keycode_support(code, true, &caps, codec).is_supported());
            }
            assert!(!macro_keycode_support(0x7E85, false, &caps, codec).is_supported());
        }
    }

}
