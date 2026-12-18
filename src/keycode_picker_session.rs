//! One transient request owns destination, composition and suspended navigation.
use super::{AdvancedSlotKind, BindingTarget, KeycodePicker, KeycodeTab, MacroKeyPickKind};
use crate::keyboard::KeyBinding;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PickerGrammar {
    Full,
    Regular {
        modifiers: bool,
        momentary_layers: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TapDanceField {
    Tap,
    Hold,
    DoubleTap,
    TapHold,
}

impl TapDanceField {
    pub(crate) fn from_wire(field: u8) -> Option<Self> {
        Some(match field {
            0 => Self::Tap,
            1 => Self::Hold,
            2 => Self::DoubleTap,
            3 => Self::TapHold,
            _ => return None,
        })
    }
    pub(crate) fn wire(self) -> u8 {
        match self {
            Self::Tap => 0,
            Self::Hold => 1,
            Self::DoubleTap => 2,
            Self::TapHold => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PickerDestination {
    External {
        target: BindingTarget,
        grammar: PickerGrammar,
        native_endpoint: bool,
    },
    MacroStep {
        slot: usize,
        action: usize,
    },
    MacroAppend {
        slot: usize,
        at: usize,
        kind: MacroKeyPickKind,
    },
    TapDanceField {
        slot: usize,
        field: TapDanceField,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickerPhase {
    Action,
    ModifierKey {
        base: u16,
    },
    TapKey {
        base: u16,
        original: Option<KeyBinding>,
    },
    Layer {
        base: u16,
    },
    ResourceSlots(AdvancedSlotKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PickerSession {
    pub(crate) destination: PickerDestination,
    pub(crate) phase: PickerPhase,
    pub(crate) suspended: Option<Box<SuspendedPickerSession>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SuspendedPickerSession {
    pub(crate) session: PickerSession,
    pub(crate) tab: KeycodeTab,
}

impl PickerSession {
    pub(crate) fn external(
        target: BindingTarget,
        grammar: PickerGrammar,
        native_endpoint: bool,
    ) -> Self {
        Self {
            destination: PickerDestination::External {
                target,
                grammar,
                native_endpoint,
            },
            phase: PickerPhase::Action,
            suspended: None,
        }
    }
}

impl KeycodePicker {
    pub(crate) fn is_open(&self) -> bool {
        self.session.is_some()
    }
    pub(crate) fn picker_destination(&self) -> Option<PickerDestination> {
        self.session.as_ref().map(|session| session.destination)
    }
    pub(crate) fn picker_phase(&self) -> Option<PickerPhase> {
        self.session.as_ref().map(|session| session.phase)
    }
    pub(crate) fn begin_picker_phase(&mut self, phase: PickerPhase) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        session.phase = phase;
        self.search.reset();
        true
    }
    pub(crate) fn native_endpoint_permission(&self) -> bool {
        matches!(
            self.picker_destination(),
            Some(PickerDestination::External {
                native_endpoint: true,
                ..
            })
        )
    }
    pub(crate) fn set_assignment_target(&mut self, requested: BindingTarget) {
        if let Some(PickerSession {
            destination: PickerDestination::External { target, .. },
            ..
        }) = self.session.as_mut()
        {
            *target = requested;
        }
    }
    pub(crate) fn set_native_endpoint_permission(&mut self, allowed: bool) {
        if let Some(PickerSession {
            destination:
                PickerDestination::External {
                    native_endpoint, ..
                },
            ..
        }) = self.session.as_mut()
        {
            *native_endpoint = allowed;
        }
    }
    pub(crate) fn advanced_slot_kind(&self) -> Option<AdvancedSlotKind> {
        match self.picker_phase() {
            Some(PickerPhase::ResourceSlots(kind)) => Some(kind),
            _ => None,
        }
    }
    pub(crate) fn regular_grammar(&self) -> Option<(bool, bool)> {
        match self.picker_destination() {
            Some(PickerDestination::External {
                grammar:
                    PickerGrammar::Regular {
                        modifiers,
                        momentary_layers,
                    },
                ..
            }) => Some((modifiers, momentary_layers)),
            _ => None,
        }
    }
    pub(crate) fn modifier_key_base(&self) -> Option<u16> {
        match self.picker_phase() {
            Some(PickerPhase::ModifierKey { base }) => Some(base),
            _ => None,
        }
    }
    pub(crate) fn tap_key_base(&self) -> Option<u16> {
        match self.picker_phase() {
            Some(PickerPhase::TapKey { base, .. }) => Some(base),
            _ => None,
        }
    }
    pub(crate) fn layer_picker_base(&self) -> Option<u16> {
        match self.picker_phase() {
            Some(PickerPhase::Layer { base }) => Some(base),
            _ => None,
        }
    }
    pub(crate) fn original_tap_hold(&self) -> Option<KeyBinding> {
        match self.picker_phase() {
            Some(PickerPhase::TapKey { original, .. }) => original,
            _ => None,
        }
    }
    pub(crate) fn macro_step_destination(&self) -> Option<(usize, usize)> {
        match self.picker_destination() {
            Some(PickerDestination::MacroStep { slot, action }) => Some((slot, action)),
            Some(PickerDestination::MacroAppend { slot, at, .. }) => Some((slot, at)),
            _ => None,
        }
    }

    pub(super) fn macro_destination_kind(&self) -> Option<MacroKeyPickKind> {
        match self.picker_destination()? {
            PickerDestination::MacroStep { slot, action } => self.macro_key_pick_kind(slot, action),
            PickerDestination::MacroAppend { slot, at, kind }
                if slot < self.macro_count && self.macro_actions.get(slot)?.len() == at =>
            {
                Some(kind)
            }
            _ => None,
        }
    }
    pub(crate) fn tap_dance_destination(&self) -> Option<(usize, u8)> {
        match self.picker_destination() {
            Some(PickerDestination::TapDanceField { slot, field }) => Some((slot, field.wire())),
            _ => None,
        }
    }
    fn open_external_session(&mut self, target: BindingTarget, grammar: PickerGrammar) {
        self.popup_state.on_close(super::PopupKey::PickerWindow);
        self.session = Some(PickerSession::external(target, grammar, false));
        self.result = None;
        self.search.reset();
    }
    fn open_nested_session(&mut self, destination: PickerDestination) {
        let suspended = self.session.take().map(|session| {
            Box::new(SuspendedPickerSession {
                session,
                tab: self.selected_tab,
            })
        });
        self.popup_state.on_close(super::PopupKey::PickerWindow);
        self.session = Some(PickerSession {
            destination,
            phase: PickerPhase::Action,
            suspended,
        });
        self.result = None;
        self.search.reset();
        self.selected_tab = KeycodeTab::Basic;
    }
    pub(crate) fn open_macro_step_picker(&mut self, slot: usize, action: usize) {
        if self.macro_key_pick_kind(slot, action).is_some() {
            self.open_nested_session(PickerDestination::MacroStep { slot, action });
        }
    }
    pub(super) fn open_macro_append_picker(&mut self, slot: usize, kind: MacroKeyPickKind) {
        if slot >= self.macro_count {
            return;
        }
        if let Some(at) = self.macro_actions.get(slot).map(Vec::len) {
            self.open_nested_session(PickerDestination::MacroAppend { slot, at, kind });
        }
    }
    pub(crate) fn open_tap_dance_field_picker(&mut self, slot: usize, wire_field: u8) {
        let Some(field) = TapDanceField::from_wire(wire_field) else {
            return;
        };
        if slot < self.tap_dance_entries.len() {
            self.open_nested_session(PickerDestination::TapDanceField { slot, field });
        }
    }
    /// Finish only this selection; the suspended parent owns its exact phase/tab.
    pub(super) fn finish_picker_session(&mut self) {
        let suspended = self.session.take().and_then(|session| session.suspended);
        if let Some(parent) = suspended {
            self.session = Some(parent.session);
            self.selected_tab = parent.tab;
        }
        self.search.reset();
    }
    pub(crate) fn cancel_picker_selection(&mut self, back_one_phase: bool) {
        self.result = None;
        if back_one_phase
            && matches!(
                self.picker_phase(),
                Some(
                    PickerPhase::ModifierKey { .. }
                        | PickerPhase::TapKey { .. }
                        | PickerPhase::Layer { .. }
                        | PickerPhase::ResourceSlots(_)
                )
            )
        {
            let return_to_builders =
                !matches!(self.picker_phase(), Some(PickerPhase::ResourceSlots(_)));
            self.begin_picker_phase(PickerPhase::Action);
            if return_to_builders {
                self.selected_tab = KeycodeTab::Modifiers;
            }
            return;
        }
        self.finish_picker_session();
    }
    pub(crate) fn close_from_backdrop(&mut self) {
        self.cancel_picker_selection(false);
    }
    /// Disconnect/page reset drops the full request stack, unlike child cancel.
    pub(crate) fn reset_picker_session(&mut self) {
        self.session = None;
        self.result = None;
        self.search.reset();
    }
    pub(crate) fn open_full_key_picker(&mut self, selected_tab: KeycodeTab) {
        self.open_external_session(BindingTarget::Key, PickerGrammar::Full);
        self.macro_inline_selected = None;
        self.tap_dance_editor_open = None;
        self.selected_tab = selected_tab;
    }
    pub(crate) fn open_regular_key_picker_with_mod_key(&mut self, modifiers: bool) {
        self.open_external_session(
            BindingTarget::Key,
            PickerGrammar::Regular {
                modifiers,
                momentary_layers: false,
            },
        );
    }
    pub(crate) fn open_key_override_replacement_picker(&mut self, momentary_layers: bool) {
        self.open_external_session(
            BindingTarget::OverrideReplacement,
            PickerGrammar::Regular {
                modifiers: true,
                momentary_layers,
            },
        );
    }
    pub(crate) fn open_key_override_trigger_picker(&mut self, current_value: u16) {
        self.open_full_key_picker(KeycodeTab::Basic);
        self.set_assignment_target(BindingTarget::OverrideTrigger);
        if self.picker_value_supported(current_value) {
            self.select_tab_for_keycode(current_value);
        }
    }
    /// Fork endpoints carry full native actions; legacy Vial fields retain their grammar.
    fn open_native_key_override_picker(&mut self, target: BindingTarget, current: KeyBinding) {
        self.open_external_session(target, PickerGrammar::Full);
        self.set_native_endpoint_permission(self.rynk_board && self.supports_rmk_native_key_actions);
        if self.picker_binding_in_context(current).is_some() {
            self.select_tab_for_binding(current);
        }
    }

    pub(crate) fn open_native_key_override_trigger_picker(&mut self, current: KeyBinding) {
        self.open_native_key_override_picker(BindingTarget::OverrideTrigger, current);
    }

    pub(crate) fn open_native_key_override_replacement_picker(&mut self, current: KeyBinding) {
        self.open_native_key_override_picker(BindingTarget::OverrideReplacement, current);
    }

}
