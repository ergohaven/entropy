//! Presentation identity for the five action editors. Their owners still store
//! and edit the metadata; this module does not own any settings or drafts.
use crate::i18n::{tr_catalog, Language};
use crate::keyboard::KeyBinding;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum ActionSlot {
    Macro(usize),
    TapDance(usize),
    Combo(usize),
    KeyOverride(usize),
    AltRepeat(usize),
}

impl ActionSlot {
    pub(crate) fn from_resource_keycode(code: u16) -> Option<Self> {
        match code {
            0x7700..=0x77ff => Some(Self::Macro(usize::from(code - 0x7700))),
            0x5700..=0x57ff => Some(Self::TapDance(usize::from(code - 0x5700))),
            _ => None,
        }
    }

    pub(crate) fn direct_binding(binding: KeyBinding) -> Option<Self> {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types_rynk::action::{Action as RynkAction, KeyAction as RynkKeyAction};
        match binding {
            KeyBinding::Vial(code) => Self::from_resource_keycode(code),
            KeyBinding::Rmk(
                KeyAction::Single(Action::TriggerMacro(slot))
                | KeyAction::Tap(Action::TriggerMacro(slot))
                | KeyAction::TapHold(Action::TriggerMacro(slot), _, _),
            )
            | KeyBinding::VialTapHold {
                tap: Action::TriggerMacro(slot),
                ..
            }
            | KeyBinding::Rynk(
                RynkKeyAction::Single(RynkAction::TriggerMacro(slot))
                | RynkKeyAction::Tap(RynkAction::TriggerMacro(slot))
                | RynkKeyAction::TapHold(RynkAction::TriggerMacro(slot), _, _),
            ) => Some(Self::Macro(usize::from(slot))),
            KeyBinding::Rmk(KeyAction::Morse(slot))
            | KeyBinding::Rynk(RynkKeyAction::Morse(slot)) => {
                Some(Self::TapDance(usize::from(slot)))
            }
            _ => None,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Macro(n)
            | Self::TapDance(n)
            | Self::Combo(n)
            | Self::KeyOverride(n)
            | Self::AltRepeat(n) => n,
        }
    }

    pub(crate) fn resource_title(self, name: &str) -> String {
        let slot = self.index();
        let (prefix, kind) = match self {
            Self::Macro(_) => ("M", "macro"),
            Self::TapDance(_) => ("TD", "tap dance"),
            _ => unreachable!("only directly assigned resources have a resource title"),
        };
        match nonblank(name) {
            Some(name) => format!("{name} — {kind} {slot}"),
            None => format!("{prefix}{slot} — {kind} {slot}"),
        }
    }

    pub(crate) fn rule_title(self, language: Language, name: &str) -> String {
        let kind = tr_catalog(
            language,
            match self {
                Self::Combo(_) => "ui.combo_title",
                Self::KeyOverride(_) => "ui.key_overrides_title",
                Self::AltRepeat(_) => "ui.alt_repeat_title",
                _ => unreachable!("only conditional entries have a rule title"),
            },
        );
        let note = tr_catalog(language, "action_description.rule_note");
        let number = self.index() + 1; // Rule editors use one-based slot numbers.
        match nonblank(name) {
            Some(name) => format!("{note}: {kind} #{number} — {name}"),
            None => format!("{note}: {kind} #{number}"),
        }
    }

    pub(crate) fn description_field(
        self,
        ui: &mut egui::Ui,
        language: Language,
        size: egui::Vec2,
        value: &mut String,
    ) {
        let (limit, align) = match self {
            Self::Macro(_) => (
                crate::keycode_picker::MACRO_DESCRIPTION_CHAR_LIMIT,
                egui::Align::Min,
            ),
            Self::TapDance(_) => (96, egui::Align::Min),
            _ => (12, egui::Align::Center),
        };
        let response = crate::ui_style::modern_text_field_sized(
            ui,
            ui.make_persistent_id(("action_description", self)),
            value,
            size.x,
            size.y,
            self.description_label(language),
            limit,
            align,
        );
        if response.changed() && matches!(self, Self::Macro(_)) {
            // The existing macro editor also clamps replacements/paste.
            if let Some((end, _)) = value.char_indices().nth(limit) {
                value.truncate(end);
            }
        }
        if matches!(
            self,
            Self::Combo(_) | Self::KeyOverride(_) | Self::AltRepeat(_)
        ) {
            response.on_hover_text(tr_catalog(
                language,
                "alt_repeat_editor.stored_locally_in_entropy",
            ));
        }
    }

    pub(crate) fn description_label(self, language: Language) -> &'static str {
        tr_catalog(
            language,
            match self {
                Self::Macro(_) => "macro_editor.macro_description",
                Self::TapDance(_) => "action_sections.tap_dance_description",
                _ => "rule_editor_metadata.description",
            },
        )
    }

    pub(crate) fn description_help(self, language: Language) -> &'static str {
        tr_catalog(
            language,
            match self {
                Self::Macro(_) => "macro_editor.optional_description_for_this_macro",
                Self::TapDance(_) => "action_sections.tap_dance_description_help",
                _ => "rule_editor_metadata.description_tip",
            },
        )
    }
}

pub(crate) fn nonblank(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Use one note body formatter for resource tooltips and conditional rule notes.
pub(crate) fn append_note(text: &mut String, heading: Option<&str>, description: &str) {
    let Some(description) = nonblank(description) else {
        return;
    };
    if let Some(heading) = heading {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(heading);
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(description);
}
