//! The picker's view of the current device's action contract. This is derived
//! from its existing live capability fields; it is not another saved setting or
//! independent feature registry. Catalog requirements live in action_support.
use super::*;
use crate::action_support::{Capabilities, FirmwareFamily, Requirement, Support};
use crate::keyboard::KeyBinding;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BindingTarget {
    Key,
    Encoder,
    ComboTrigger,
    ComboOutput,
    TapDance,
    OverrideTrigger,
    OverrideReplacement,
    AltRepeatTrigger,
    AltRepeatOutput,
    Macro,
    MacroHold,
}

/// Mirror QMK/Vial's Last Key recording and its alternate event dispatch.
/// KC_NO clears a field; KC_TRNS is an internal fallback, not an assignment.
fn alt_repeat_keycode_runs(value: u16, target: BindingTarget) -> bool {
    if matches!(value, 1 | 0x7C79 | crate::keycode::QK_ALT_REPEAT_KEY) {
        return false;
    }
    match target {
        BindingTarget::AltRepeatTrigger => !matches!(value,
            // process_last_key skips bare modifiers, Meh/Hyper and these layer keys.
            0x00E0..=0x00E7 | 0x0700 | 0x0F00 | 0x5200..=0x523F | 0x5260..=0x52DF
            | 0x7C77..=0x7C78 | 0x7C7B),
        BindingTarget::AltRepeatOutput => !matches!(value,
            // Alternate replay emits one press and release, not a second gesture.
            // Vial expands a packed right-hand chord to an 8-bit report mask
            // and ORs it into the keycode, which cannot replay it correctly.
            0x1000..=0x4FFF | 0x52C0..=0x52DF | 0x5600..=0x57FF),
        _ => false,
    }
}

impl KeycodePicker {
    pub(crate) fn action_capabilities(&self) -> Capabilities {
        Capabilities {
            firmware: if self.rynk_board {
                FirmwareFamily::Rynk
            } else if self.supports_rmk_native_key_actions {
                FirmwareFamily::Rmk
            } else {
                self.action_firmware
            },
            action_evidence: self.action_evidence,
            rgb: self.supports_rgb,
            lighting: self.lighting_backend,
            mouse_keys: self.supports_mouse_keys,
            macros: self.supports_macro,
            tap_dance: self.supports_tap_dance,
            combo: self.supports_combo,
            auto_shift: self.supports_auto_shift,
            caps_word: self.supports_caps_word,
            repeat_key: self.supports_repeat_key,
            alt_repeat_key: self.supports_alt_repeat_key,
            layer_lock: self.supports_layer_lock,
            persistent_default_layer: self.supports_persistent_default_layer,
            layers: self.layer_count,
            macro_count: self.macro_count,
            tap_dance_count: self.tap_dance_entries.len(),
            custom_count: self.custom_keycodes.len(),
            magic_keycodes: self.magic_keycodes,
        }
    }

    pub(crate) fn macro_capabilities(&self) -> crate::action_support::MacroCapabilities {
        let codec = crate::action_support::MacroCapabilities {
            extended: self.supports_macro_ext_keycodes,
            universal: self.supports_universal_macros,
            symbols: self.supports_universal_symbols,
            russian_letters: self.supports_universal_russian_letters,
            numero: self.supports_universal_numero,
            extended_russian_letters: self.supports_extended_russian_letters,
            ..Default::default()
        };
        if !codec.extended || !self.action_capabilities().uses_qmk_ruen_macro_slots() {
            return codec;
        }
        codec.with_qmk_direct_symbols(self.custom_keycodes.iter().filter_map(|(name, label, _, value)| {
            (!label.trim().is_empty() && crate::universal_symbols::qmk_direct_macro_symbol_id(name).is_some())
                .then_some(*value)
        }))
    }

    pub(crate) fn action_feature_support(&self, requirement: Requirement) -> Support {
        crate::action_support::requirement_support(requirement, &self.action_capabilities())
    }

    pub(crate) fn action_keycode_support(&self, value: u16) -> Support {
        let caps = self.action_capabilities();
        if (0x7E00..=0x7EFF).contains(&value) {
            // The exact descriptor slot is the support evidence, including
            // Ergohaven's extension beyond QMK's first 64 custom keys.
            let Some((name, label, _, _)) = self
                .custom_keycodes
                .iter()
                .find(|(_, _, _, advertised)| *advertised == value)
            else {
                return Support::Unsupported("Custom action is not advertised by this device");
            };
            if !crate::keycode::custom_keycode_assignable(name, label, caps.firmware) {
                return Support::Unsupported("Custom action is retired or reserved");
            }
            return Self::firmware_keycode_support(value, caps.firmware);
        }
        let support = crate::action_support::keycode_support(value, &caps);
        if !support.is_supported() {
            return support;
        }
        Self::firmware_keycode_support(value, caps.firmware)
    }

    fn firmware_keycode_support(value: u16, firmware: FirmwareFamily) -> Support {
        if matches!(firmware, FirmwareFamily::Rmk | FirmwareFamily::Rynk)
            && crate::rynk::keycode::vial_keycode_action(value).is_none()
        {
            return Support::Unsupported("The firmware has no action for this keycode");
        }
        Support::Supported
    }

    pub(crate) fn macro_binding_support(
        value: u16,
        held: bool,
        caps: &Capabilities,
        codec: crate::action_support::MacroCapabilities,
    ) -> Support {
        let support = crate::action_support::macro_keycode_support(value, held, caps, codec);
        if !support.is_supported() || crate::action_support::universal_macro_alias_id(value, caps.firmware).is_some() {
            return support;
        }
        Self::firmware_keycode_support(value, caps.firmware)
    }

    /// Admission for a NEW binding. Never use this to filter snapshots or erase
    /// existing assignments. Writers may preserve an unchanged binding and undo
    /// restores separately, but must not use a previous value to authorize edits.
    pub(crate) fn binding_support(&self, binding: KeyBinding, target: BindingTarget) -> Support {
        if matches!(target, BindingTarget::OverrideTrigger)
            && (matches!(binding, KeyBinding::Vial(0 | 1 | 0x00E0..=0x00E7))
                || matches!(binding,
                    KeyBinding::Rynk(rmk_types_rynk::action::KeyAction::No | rmk_types_rynk::action::KeyAction::Transparent)
                    | KeyBinding::Rmk(rmk_types::action::KeyAction::No | rmk_types::action::KeyAction::Transparent)))
        {
            return Support::Unsupported("This action cannot be a Key Override trigger");
        }
        if matches!(target, BindingTarget::Macro | BindingTarget::MacroHold) {
            return match binding {
                KeyBinding::Vial(value) => Self::macro_binding_support(
                    value,
                    target == BindingTarget::MacroHold,
                    &self.action_capabilities(),
                    self.macro_capabilities(),
                ),
                _ => Support::Unsupported("The macro codec does not accept native bindings"),
            };
        }
        if matches!(target, BindingTarget::AltRepeatTrigger | BindingTarget::AltRepeatOutput) {
            let KeyBinding::Vial(value) = binding else {
                return Support::Unsupported("Alt Repeat requires a Vial keycode");
            };
            if !self.supports_alt_repeat_key {
                return Support::Unsupported("The device does not advertise Alt Repeat");
            }
            if !alt_repeat_keycode_runs(value, target) {
                return Support::Unsupported("The Alt Repeat field cannot use this action");
            }
        }
        if target == BindingTarget::OverrideReplacement && !self.rynk_board {
            let KeyBinding::Vial(value) = binding else {
                return Support::Unsupported("Vial Key Override requires a Vial keycode");
            };
            let executable = if self.action_capabilities().firmware == FirmwareFamily::Rmk {
                // RMK's Vial adapter creates a Fork. Its mid-hold swap can
                // release/press Single actions, including LM, but not gestures.
                matches!(crate::rynk::keycode::vial_keycode_action(value), Some(
                    rmk_types_rynk::action::KeyAction::No | rmk_types_rynk::action::KeyAction::Single(_)))
            } else {
                // QMK strips packed modifiers and calls register_code(uint8_t),
                // not action_exec. Intersect these usages with the catalog below.
                value == 0 || (value < 0x2000 && matches!(value as u8, 0x04..=0xC2 | 0xCD..=0xE7))
            };
            if !executable {
                return Support::Unsupported("The firmware cannot register this Key Override replacement");
            }
        }
        if target == BindingTarget::TapDance {
            match binding {
                // There is no underlying matrix key to inherit at this output.
                KeyBinding::Vial(1) => return Support::Unsupported("Tap Dance output cannot inherit a key"),
                // QMK/Vial dispatches through one synthetic key position, not a
                // separate gesture lifecycle. RMK's Morse codec also rejects nesting.
                KeyBinding::Vial(0x2000..=0x4FFF | 0x52C0..=0x52DF | 0x5700..=0x57FF) => {
                    return Support::Unsupported("Tap Dance output cannot run another tap/hold gesture");
                }
                KeyBinding::Rynk(_) if !self.rynk_board => {
                    return Support::Unsupported("Vial Tap Dance cannot write a Rynk action directly");
                }
                _ => {}
            }
        }
        if target == BindingTarget::TapDance
            && matches!(
                self.action_capabilities().firmware,
                FirmwareFamily::Rmk | FirmwareFamily::Rynk
            )
        {
            // Inspect the native representation that is actually carried. The
            // Rynk display bridge intentionally refuses native-v1 bindings; that
            // refusal is not evidence that a native-v1 Single cannot execute.
            let single_or_no = match binding {
                KeyBinding::Rmk(action) => matches!(
                    action,
                    rmk_types::action::KeyAction::No | rmk_types::action::KeyAction::Single(_)
                ),
                KeyBinding::VialTapHold { .. } => false,
                binding => matches!(
                    crate::rynk::keycode::binding_action(binding),
                    Ok(rmk_types_rynk::action::KeyAction::No
                        | rmk_types_rynk::action::KeyAction::Single(_))
                ),
            };
            if !single_or_no {
                return Support::Unsupported(
                    "A Tap Dance field accepts only No or a single action",
                );
            }
        }
        if let KeyBinding::Vial(value) = binding {
            return self.action_keycode_support(value);
        }
        if !self.binding_target_native_actions_available(target) {
            return Support::Unsupported("The target does not support native actions");
        }
        let action = match binding {
            KeyBinding::Rynk(action) => action,
            KeyBinding::Rmk(action) => {
                // Inspect requirements without translating timing between wire
                // formats. A v1 target retains its original packed profile.
                let inspect = match action {
                    rmk_types::action::KeyAction::TapHold(tap, hold, _) => {
                        rmk_types::action::KeyAction::TapHold(tap, hold, Default::default())
                    }
                    action => action,
                };
                let converted = crate::rynk::native_v1::upgrade_native_v1_key_action(inspect);
                if !converted.losses.is_empty() {
                    return Support::Unsupported(
                        "The native action cannot be represented losslessly",
                    );
                }
                converted.action
            }
            KeyBinding::VialTapHold { tap, hold, .. } => {
                let action = rmk_types::action::KeyAction::TapHold(tap, hold, Default::default());
                let converted = crate::rynk::native_v1::upgrade_native_v1_key_action(action);
                if !converted.losses.is_empty() {
                    return Support::Unsupported(
                        "The native action cannot be represented losslessly",
                    );
                }
                converted.action
            }
            KeyBinding::Vial(_) => unreachable!(),
        };
        self.native_binding_support(action)
    }

    /// Native firmware target capability, independent of any UI request or
    /// host-mode endpoint qualification. Backend admission and picker context
    /// use this same inventory; inactive pickers do not disable backend writes.
    pub(super) fn binding_target_native_actions_available(&self, target: BindingTarget) -> bool {
        match target {
            BindingTarget::Key => self.supports_rmk_native_key_actions,
            BindingTarget::Encoder => self.rynk_board && self.supports_rmk_native_key_actions,
            BindingTarget::ComboOutput => self.supports_rmk_native_combo_output,
            BindingTarget::TapDance => self.supports_rmk_native_tap_dance_actions,
            BindingTarget::OverrideTrigger | BindingTarget::OverrideReplacement =>
                self.rynk_board && self.supports_rmk_native_key_actions,
            BindingTarget::ComboTrigger => self.rynk_board && self.supports_rmk_native_key_actions,
            BindingTarget::AltRepeatTrigger | BindingTarget::AltRepeatOutput
            | BindingTarget::Macro
            | BindingTarget::MacroHold => false,
        }
    }

    fn native_binding_support(&self, action: rmk_types_rynk::action::KeyAction) -> Support {
        use rmk_types_rynk::action::KeyAction;
        match action {
            KeyAction::No | KeyAction::Transparent => Support::Supported,
            KeyAction::Single(action) | KeyAction::Tap(action) => {
                self.native_action_support(action)
            }
            KeyAction::TapHold(tap, hold, _) => {
                let support = self.native_action_support(tap);
                if support.is_supported() {
                    self.native_action_support(hold)
                } else {
                    support
                }
            }
            KeyAction::Morse(index) => self.action_keycode_support(0x5700 + u16::from(index)),
            _ => Support::Unknown("The action has no declared capability requirements"),
        }
    }

    fn native_action_support(&self, action: rmk_types_rynk::action::Action) -> Support {
        use rmk_types_rynk::action::{Action, KeyAction};
        match action {
            Action::No | Action::Modifier(_) => Support::Supported,
            // Native readback and the tap-key editor can carry a plain HID
            // key as KeyWithModifier with an empty mask. Inspect the same
            // key's capability without rewriting the native payload.
            Action::KeyWithModifier(key, modifiers) if modifiers.into_packed_bits() == 0 => {
                self.native_action_support(Action::Key(rmk_types_rynk::keycode::KeyCode::Hid(key)))
            }
            Action::LayerOn(layer)
            | Action::LayerOff(layer)
            | Action::LayerToggle(layer)
            | Action::LayerToggleOnly(layer)
            | Action::DefaultLayer(layer)
            | Action::OneShotLayer(layer)
            | Action::LayerOnWithModifier(layer, _) => {
                if usize::from(layer) < self.layer_count {
                    Support::Supported
                } else {
                    Support::Unsupported("The layer does not exist on this device")
                }
            }
            Action::TriggerMacro(slot) => self.action_keycode_support(0x7700 + u16::from(slot)),
            Action::User(id) => {
                if let Some(value) = crate::keycode::rmk_magic_keycode(id) {
                    return self.action_keycode_support(value);
                }
                if crate::universal_symbols::label_for_user_id(id).is_some() {
                    let binding = crate::universal_symbols::binding(id);
                    if crate::universal_symbols::binding_contains_numero(binding) {
                        return if self.supports_universal_symbols && self.supports_universal_numero
                        {
                            Support::Supported
                        } else {
                            Support::Unknown("The firmware does not advertise Numero")
                        };
                    }
                    if crate::universal_symbols::russian_letter_user_id(
                        binding
                            .rmk_action()
                            .expect("universal symbol is a native user action"),
                    )
                    .is_some()
                    {
                        if !self.supports_universal_russian_letters
                            || (crate::universal_symbols::binding_contains_extended_russian_letter(
                                binding,
                            ) && !self.supports_extended_russian_letters)
                        {
                            return Support::Unknown(
                                "The firmware does not advertise this universal letter",
                            );
                        }
                        return Support::Supported;
                    }
                    return if self.supports_universal_symbols {
                        Support::Supported
                    } else {
                        Support::Unknown("The firmware does not advertise universal symbols")
                    };
                }
                self.action_keycode_support(0x7E00 + u16::from(id))
            }
            Action::Light(_) => {
                Support::Unsupported("The firmware does not execute native lighting actions")
            }
            action => match crate::rynk::keycode::exact_vial_keycode(KeyAction::Single(action)) {
                Some(value) => self.action_keycode_support(value),
                None => Support::Unknown("The action has no declared capability requirements"),
            },
        }
    }

    pub(super) fn picker_action_supported(&self, action: PickerAction) -> bool {
        self.picker_action_in_context(action).is_some()
    }

    // Constructor requirements remain with the live firmware adapter. Context
    // admission intersects these with the destination grammar; neither rows nor
    // direct dispatch may use a constructor to bypass that intersection.
    pub(super) fn picker_action_firmware_supported(&self, action: PickerAction) -> bool {
        match action {
            PickerAction::Assign(_) => true,
            PickerAction::PickLayer(base) => {
                crate::action_support::builder_support(
                    crate::action_support::ActionBuilder::Layer(base),
                    &self.action_capabilities(),
                )
                .is_supported()
                    && (base == 0x4000 || self.action_keycode_support(base).is_supported())
            }
            PickerAction::PickModKey(base) => crate::action_support::builder_support(
                crate::action_support::ActionBuilder::ModifierChord(base),
                &self.action_capabilities(),
            )
            .is_supported(),
            PickerAction::PickModTap(base) => crate::action_support::builder_support(
                crate::action_support::ActionBuilder::ModTap(base),
                &self.action_capabilities(),
            )
            .is_supported(),
            PickerAction::ChooseSlot(AdvancedSlotKind::Macro) => self
                .action_feature_support(Requirement::Macro)
                .is_supported(),
            PickerAction::ChooseSlot(AdvancedSlotKind::TapDance) => self
                .action_feature_support(Requirement::TapDance)
                .is_supported(),
        }
    }

    /// Drop permission evidence before selecting/reconnecting a device. Preserve
    /// editor contents, backups and the session's last selected tab.
    pub(crate) fn reset_action_support(&mut self) {
        self.action_firmware = FirmwareFamily::Unknown;
        self.action_evidence = Default::default();
        self.rynk_board = false;
        self.lighting_backend = crate::action_support::LightingBackend::Unknown;
        self.custom_keycodes.clear();
        self.layer_count = 0;
        self.macro_count = 0;
        self.supports_rgb = false;
        self.supports_mouse_keys = false;
        self.supports_macro = false;
        self.supports_tap_dance = false;
        self.supports_combo = false;
        self.supports_auto_shift = false;
        self.supports_caps_word = false;
        self.supports_repeat_key = false;
        self.supports_alt_repeat_key = false;
        self.supports_layer_lock = false;
        self.supports_persistent_default_layer = false;
        self.supports_rmk_native_key_actions = false;
        self.supports_universal_symbols = false;
        self.supports_universal_numero = false;
        self.supports_universal_russian_letters = false;
        self.supports_extended_russian_letters = false;
        self.supports_rmk_native_combo_output = false;
        self.supports_rmk_native_tap_dance_actions = false;
        self.supports_macro_ext_keycodes = false;
        self.supports_universal_macros = false;
        self.magic_keycodes = 0;
        // Disconnect revokes the complete request stack, including a suspended
        // parent. Closing only the child would revive stale picker authorship.
        self.reset_picker_session();
    }
}
