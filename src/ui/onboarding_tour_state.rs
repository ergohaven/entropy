#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TourTarget {
    DeviceSelector,
    LayerSwitcher,
    KeyboardArea,
    #[cfg(not(target_arch = "wasm32"))]
    ExportLayout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TourStep {
    Device,
    Practice,
    Layers,
    #[cfg(not(target_arch = "wasm32"))]
    Backup,
    Explore,
}

pub(crate) const ONBOARDING_TOUR_STEPS: &[TourStep] = &[
    TourStep::Device,
    TourStep::Practice,
    TourStep::Layers,
    #[cfg(not(target_arch = "wasm32"))]
    TourStep::Backup,
    TourStep::Explore,
];

#[derive(Default)]
pub(crate) struct TourState {
    pub(crate) active: bool,
    pub(crate) step: usize,
    pub(crate) practice_picker: Option<Box<crate::keycode_picker::KeycodePicker>>,
    pub(crate) practice_assigned: bool,
    pub(crate) feature: Option<FeatureTutorial>,
}

/// Stable flags in the app settings; independent of page order and firmware slots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum TutorialFeature {
    KeyOverride = 1,
    Combo = 2,
    Macro = 4,
    TapDance = 8,
    AltRepeat = 16,
    Autolayer = 32,
    TextExpander = 64,
    AutoShift = 128,
}

#[derive(Clone, Copy)]
pub(crate) struct FeatureTutorial {
    pub(crate) feature: TutorialFeature,
    pub(crate) step: usize,
    pub(crate) started_at: f64,
}

impl FeatureTutorial {
    pub(crate) fn new(feature: TutorialFeature, now: f64) -> Self {
        Self {
            feature,
            step: 0,
            started_at: now,
        }
    }

    /// A legacy profile has no first-run state. Claim only this feature, once.
    pub(crate) fn begin(feature: TutorialFeature, seen: &mut Option<u8>, now: f64) -> Option<Self> {
        let seen = seen.as_mut()?;
        let flag = feature as u8;
        if *seen & flag != 0 {
            return None;
        }
        *seen |= flag;
        Some(Self::new(feature, now))
    }

    pub(crate) fn go_to(&mut self, step: usize, now: f64) {
        self.step = step;
        self.replay(now);
    }

    pub(crate) fn replay(&mut self, now: f64) {
        self.started_at = now;
    }

    pub(crate) fn elapsed(self, now: f64, reduced_motion: bool) -> f32 {
        if reduced_motion {
            TUTORIAL_SECONDS
        } else {
            ((now - self.started_at) as f32).clamp(0.0, TUTORIAL_SECONDS)
        }
    }
}

pub(crate) const TUTORIAL_SECONDS: f32 = 2.45;

/// One visible stage of a simulated condition → action flow.
pub(crate) struct TutorialFlowCell {
    pub(crate) label: &'static str,
    pub(crate) states: &'static [(f32, &'static str)],
}

impl FeatureTutorial {
    pub(crate) fn autolayer_flow(self) -> Option<&'static [TutorialFlowCell]> {
        const LINK: &[TutorialFlowCell] = &[
            TutorialFlowCell {
                label: "feature_tutorial.flow_app",
                states: &[(0.0, "feature_tutorial.flow_editor")],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_rule",
                states: &[(0.0, "—"), (0.65, "feature_tutorial.flow_linked")],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_layout",
                states: &[(0.0, "Default"), (1.15, "feature_tutorial.flow_editing")],
            },
        ];
        const FOCUS: &[TutorialFlowCell] = &[
            TutorialFlowCell {
                label: "feature_tutorial.flow_app",
                states: &[
                    (0.0, "feature_tutorial.flow_browser"),
                    (0.45, "feature_tutorial.flow_editor"),
                ],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_rule",
                states: &[
                    (0.0, "feature_tutorial.flow_no_rule"),
                    (0.72, "feature_tutorial.flow_linked"),
                ],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_layout",
                states: &[(0.0, "Default"), (1.16, "feature_tutorial.flow_editing")],
            },
        ];
        const FALLBACK: &[TutorialFlowCell] = &[
            TutorialFlowCell {
                label: "feature_tutorial.flow_app",
                states: &[
                    (0.0, "feature_tutorial.flow_editor"),
                    (0.45, "feature_tutorial.flow_browser"),
                ],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_rule",
                states: &[
                    (0.0, "feature_tutorial.flow_linked"),
                    (0.72, "feature_tutorial.flow_no_rule"),
                ],
            },
            TutorialFlowCell {
                label: "feature_tutorial.flow_layout",
                states: &[(0.0, "feature_tutorial.flow_editing"), (1.16, "Default")],
            },
        ];
        match (self.feature, self.step) {
            (TutorialFeature::Autolayer, 0) => Some(LINK),
            (TutorialFeature::Autolayer, 1) => Some(FOCUS),
            (TutorialFeature::Autolayer, 2) => Some(FALLBACK),
            _ => None,
        }
    }
}

/// A read-only recipe in the same order as the macro editor's action rows.
pub(crate) struct TutorialProgram {
    pub(crate) slot: usize,
    pub(crate) initial: TutorialMacroPreview,
    pub(crate) steps: &'static [TutorialMacroStep],
}

#[derive(Clone, Copy)]
pub(crate) enum TutorialMacroAction {
    Text(&'static str),
    Tap(u16),
    Press(u16),
    Release(u16),
}

#[derive(Clone, Copy)]
pub(crate) enum TutorialMacroCursor {
    At(usize),
    SelectSuffix(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct TutorialMacroPreview {
    pub(crate) text: &'static str,
    pub(crate) cursor: Option<TutorialMacroCursor>,
}

impl TutorialMacroPreview {
    const fn new(text: &'static str) -> Self {
        Self { text, cursor: None }
    }

    const fn with_caret(text: &'static str, caret: usize) -> Self {
        Self {
            text,
            cursor: Some(TutorialMacroCursor::At(caret)),
        }
    }

    const fn selecting_suffix(text: &'static str, chars: usize) -> Self {
        Self {
            text,
            cursor: Some(TutorialMacroCursor::SelectSuffix(chars)),
        }
    }
}

pub(crate) struct TutorialMacroStep {
    pub(crate) at: f32,
    pub(crate) action: TutorialMacroAction,
    pub(crate) outcome: Option<TutorialMacroPreview>,
}

impl TutorialMacroStep {
    const fn new(
        at: f32,
        action: TutorialMacroAction,
        outcome: Option<TutorialMacroPreview>,
    ) -> Self {
        Self {
            at,
            action,
            outcome,
        }
    }
}

const REPLY: &str = "feature_tutorial.macro_reply_example";
const SNIPPET: &str = "print()";
const MACRO_REPLY: &[TutorialMacroStep] = &[TutorialMacroStep::new(
    0.65,
    TutorialMacroAction::Text(REPLY),
    Some(TutorialMacroPreview::new(REPLY)),
)];
const MACRO_SNIPPET: &[TutorialMacroStep] = &[
    TutorialMacroStep::new(
        0.62,
        TutorialMacroAction::Text(SNIPPET),
        Some(TutorialMacroPreview::with_caret(SNIPPET, SNIPPET.len())),
    ),
    TutorialMacroStep::new(
        1.21,
        TutorialMacroAction::Tap(0x0050),
        Some(TutorialMacroPreview::with_caret(SNIPPET, SNIPPET.len() - 1)),
    ),
];
const ORDER: &str = "feature_tutorial.macro_order_example";
const SHIFT: u16 = 0x00E1;
const MACRO_SELECT_NUMBER: &[TutorialMacroStep] = &[
    TutorialMacroStep::new(0.46, TutorialMacroAction::Press(SHIFT), None),
    TutorialMacroStep::new(
        0.74,
        TutorialMacroAction::Tap(0x0050),
        Some(TutorialMacroPreview::selecting_suffix(ORDER, 1)),
    ),
    TutorialMacroStep::new(
        1.10,
        TutorialMacroAction::Tap(0x0050),
        Some(TutorialMacroPreview::selecting_suffix(ORDER, 2)),
    ),
    TutorialMacroStep::new(
        1.46,
        TutorialMacroAction::Tap(0x0050),
        Some(TutorialMacroPreview::selecting_suffix(ORDER, 3)),
    ),
    TutorialMacroStep::new(1.86, TutorialMacroAction::Release(SHIFT), None),
];

impl FeatureTutorial {
    pub(crate) fn program(self) -> Option<TutorialProgram> {
        let (initial, steps) = match (self.feature, self.step) {
            (TutorialFeature::Macro, 0) => (TutorialMacroPreview::new("—"), MACRO_REPLY),
            (TutorialFeature::Macro, 1) => (TutorialMacroPreview::new("—"), MACRO_SNIPPET),
            (TutorialFeature::Macro, 2) => (
                TutorialMacroPreview::selecting_suffix(ORDER, 0),
                MACRO_SELECT_NUMBER,
            ),
            _ => return None,
        };
        Some(TutorialProgram {
            slot: self.step,
            initial,
            steps,
        })
    }
}

// A lesson supplies examples, not editable bindings. Positions are measured in
// keycap pitches relative to the center and stay fixed across its scenes.
pub(crate) struct TutorialKey {
    pub(crate) usage: u16,
    pub(crate) position: f32,
    pub(crate) reveal_at: Option<f32>,
}

impl TutorialKey {
    const fn new(usage: u16, position: f32) -> Self {
        Self {
            usage,
            position,
            reveal_at: None,
        }
    }

    const fn revealed(usage: u16, position: f32, reveal_at: f32) -> Self {
        Self {
            usage,
            position,
            reveal_at: Some(reveal_at),
        }
    }
}

pub(crate) struct TutorialScene {
    pub(crate) title: &'static str,
    pub(crate) body: &'static str,
    pub(crate) keys: &'static [TutorialKey],
    /// Key index, press start, release time. Multiple presses can overlap.
    pub(crate) presses: &'static [(usize, f32, f32)],
    /// Key index, replacement usage. Morphs when the first outcome appears.
    pub(crate) replacement: Option<(usize, u16)>,
    /// Ordered snapshots of the outcome beneath the keycaps.
    pub(crate) outcomes: &'static [(f32, &'static str)],
}

impl TutorialFeature {
    pub(crate) const fn scene_count(self) -> usize {
        match self {
            Self::Macro => 3,
            Self::TapDance => 4,
            Self::Autolayer | Self::TextExpander | Self::AutoShift => 3,
            _ => 2,
        }
    }

    pub(crate) fn scene(self, step: usize) -> TutorialScene {
        use TutorialFeature::*;
        const A: TutorialKey = TutorialKey::new(0x0004, 0.0);
        const HOLD_SHIFT: &[TutorialKey] = &[A, TutorialKey::revealed(0x0005, 1.0, 1.08)];
        const TAP_HOLD_CTRL: &[TutorialKey] = &[A, TutorialKey::revealed(0x0006, 1.0, 1.28)];
        const BACKSPACE: TutorialKey = TutorialKey::new(0x002A, 0.0);
        const SHIFT_BACKSPACE: &[TutorialKey] =
            &[TutorialKey::revealed(0x00E1, -1.0, 0.29), BACKSPACE];
        const LEFT: TutorialKey = TutorialKey::new(0x0050, 0.0);
        const ALT_REPEAT: &[TutorialKey] = &[LEFT, TutorialKey::revealed(0x7C7A, 1.0, 0.94)];
        // Show the assignable macro actions, not example physical keys.
        const REPLY_KEYS: &[TutorialKey] = &[TutorialKey::new(0x7700, 0.0)]; // M0
        const SNIPPET_KEYS: &[TutorialKey] = &[TutorialKey::new(0x7701, 0.0)]; // M1
        const SELECT_NUMBER_KEYS: &[TutorialKey] = &[TutorialKey::new(0x7702, 0.0)]; // M2
        const EXPANSION: &[TutorialKey] = &[
            TutorialKey::new(0x0033, -1.0),
            TutorialKey::new(0x0010, 0.0),
            TutorialKey::new(0x0004, 1.0),
        ];
        const COMBO: &[TutorialKey] = &[
            TutorialKey::new(0x0009, -0.5),
            TutorialKey::new(0x000D, 0.5),
        ];
        const AUTO_SHIFT_SCOPE: &[TutorialKey] = &[A, TutorialKey::new(0x001E, 1.0)]; // A and 1
                                                                                      // The example playback uses a 450 ms threshold, not the live setting.
        const DEMO_HOLD: f32 = 0.45;
        match (self, step.min(self.scene_count() - 1)) {
            (KeyOverride, 0) => TutorialScene {
                title: "feature_tutorial.key_override_title_1",
                body: "feature_tutorial.key_override_body_1",
                keys: &[BACKSPACE],
                presses: &[(0, 0.62, 0.98)],
                replacement: None,
                outcomes: &[(0.67, "feature_tutorial.deletes_left")],
            },
            (KeyOverride, _) => TutorialScene {
                title: "feature_tutorial.key_override_title_2",
                body: "feature_tutorial.key_override_body_2",
                keys: SHIFT_BACKSPACE,
                presses: &[(0, 0.47, TUTORIAL_SECONDS), (1, 1.16, 1.48)],
                replacement: Some((1, 0x004C)),
                outcomes: &[(1.18, "Backspace → Delete")],
            },
            (Combo, 0) => TutorialScene {
                title: "feature_tutorial.combo_title_1",
                body: "feature_tutorial.combo_body_1",
                keys: COMBO,
                presses: &[(0, 0.51, 0.83), (1, 1.18, 1.51)],
                replacement: None,
                outcomes: &[(0.60, "F"), (1.29, "F · J")],
            },
            (Combo, _) => TutorialScene {
                title: "feature_tutorial.combo_title_2",
                body: "feature_tutorial.combo_body_2",
                keys: COMBO,
                presses: &[(0, 0.73, 1.24), (1, 0.73, 1.24)],
                replacement: None,
                outcomes: &[(0.93, "Esc")],
            },
            (Macro, 0) => TutorialScene {
                title: "feature_tutorial.macro_title_1",
                body: "feature_tutorial.macro_body_1",
                keys: REPLY_KEYS,
                presses: &[(0, 0.28, 0.49)],
                replacement: None,
                outcomes: &[],
            },
            (Macro, 1) => TutorialScene {
                title: "feature_tutorial.macro_title_2",
                body: "feature_tutorial.macro_body_2",
                keys: SNIPPET_KEYS,
                presses: &[(0, 0.28, 0.49)],
                replacement: None,
                outcomes: &[],
            },
            (Macro, 2) => TutorialScene {
                title: "feature_tutorial.macro_title_3",
                body: "feature_tutorial.macro_body_3",
                keys: SELECT_NUMBER_KEYS,
                presses: &[(0, 0.25, 0.44)],
                replacement: None,
                outcomes: &[],
            },
            (TapDance, 0) => TutorialScene {
                title: "feature_tutorial.tap_dance_title_1",
                body: "feature_tutorial.tap_dance_body_1",
                keys: &[A],
                presses: &[(0, 0.58, 0.74)],
                replacement: None,
                outcomes: &[(1.02, "A ×1 → A")],
            },
            (TapDance, 1) => TutorialScene {
                title: "feature_tutorial.tap_dance_title_2",
                body: "feature_tutorial.tap_dance_body_2",
                keys: &[A],
                presses: &[(0, 0.58, 0.74), (0, 0.90, 1.06)],
                replacement: Some((0, 0x0029)),
                outcomes: &[(1.24, "A ×2 → Esc")],
            },
            (TapDance, 2) => TutorialScene {
                title: "feature_tutorial.tap_dance_title_3",
                body: "feature_tutorial.tap_dance_body_3",
                keys: HOLD_SHIFT,
                presses: &[(0, 0.49, 1.90), (1, 1.34, 1.52)],
                replacement: Some((0, 0x00E1)),
                outcomes: &[
                    (0.96, "feature_tutorial.tap_dance_shift_held"),
                    (1.42, "feature_tutorial.tap_dance_hold_recap"),
                ],
            },
            (TapDance, 3) => TutorialScene {
                title: "feature_tutorial.tap_dance_title_4",
                body: "feature_tutorial.tap_dance_body_4",
                keys: TAP_HOLD_CTRL,
                presses: &[(0, 0.35, 0.51), (0, 0.68, 2.00), (1, 1.57, 1.75)],
                replacement: Some((0, 0x00E0)),
                outcomes: &[
                    (1.14, "feature_tutorial.tap_dance_ctrl_held"),
                    (1.65, "feature_tutorial.tap_dance_tap_hold_recap"),
                ],
            },
            (Autolayer, 0) => TutorialScene {
                title: "feature_tutorial.autolayer_title_1",
                body: "feature_tutorial.autolayer_body_1",
                keys: &[],
                presses: &[],
                replacement: None,
                outcomes: &[],
            },
            (Autolayer, 1) => TutorialScene {
                title: "feature_tutorial.autolayer_title_2",
                body: "feature_tutorial.autolayer_body_2",
                keys: &[],
                presses: &[],
                replacement: None,
                outcomes: &[],
            },
            (Autolayer, 2) => TutorialScene {
                title: "feature_tutorial.autolayer_title_3",
                body: "feature_tutorial.autolayer_body_3",
                keys: &[],
                presses: &[],
                replacement: None,
                outcomes: &[],
            },
            (TextExpander, 0) => TutorialScene {
                title: "feature_tutorial.expander_title_1",
                body: "feature_tutorial.expander_body_1",
                keys: &[],
                presses: &[],
                replacement: None,
                outcomes: &[(0.05, "feature_tutorial.expander_rule_example")],
            },
            (TextExpander, 1) => TutorialScene {
                title: "feature_tutorial.expander_title_2",
                body: "feature_tutorial.expander_body_2",
                keys: EXPANSION,
                presses: &[(0, 0.49, 0.63), (1, 0.82, 0.96), (2, 1.14, 1.28)],
                replacement: None,
                outcomes: &[
                    (0.54, ";▏"),
                    (0.87, ";m▏"),
                    (1.19, ";ma▏"),
                    (1.59, "me@example.com▏"),
                ],
            },
            (TextExpander, 2) => TutorialScene {
                title: "feature_tutorial.expander_title_3",
                body: "feature_tutorial.expander_body_3",
                keys: EXPANSION,
                presses: &[(0, 0.49, 0.63), (1, 0.82, 0.96), (2, 1.14, 1.28)],
                replacement: None,
                outcomes: &[
                    (0.54, ";▏"),
                    (0.87, ";m▏"),
                    (1.19, ";ma▏"),
                    (1.59, "feature_tutorial.expander_excluded_example"),
                ],
            },
            (AutoShift, 0) => TutorialScene {
                title: "feature_tutorial.auto_shift_title_1",
                body: "feature_tutorial.auto_shift_body_1",
                keys: &[A],
                presses: &[(0, 0.45, 0.61), (0, 1.15, 2.03)],
                replacement: None,
                outcomes: &[(0.61, "a"), (1.15 + DEMO_HOLD, "aA")],
            },
            (AutoShift, 1) => TutorialScene {
                title: "feature_tutorial.auto_shift_title_2",
                body: "feature_tutorial.auto_shift_body_2",
                keys: AUTO_SHIFT_SCOPE,
                presses: &[(0, 0.37, 1.04), (1, 1.31, 2.01)],
                replacement: None,
                outcomes: &[(0.37 + DEMO_HOLD, "A"), (1.31, "A1")],
            },
            (AutoShift, 2) => TutorialScene {
                title: "feature_tutorial.auto_shift_title_3",
                body: "feature_tutorial.auto_shift_body_3",
                keys: &[A],
                presses: &[(0, 0.40, 2.05)],
                replacement: None,
                outcomes: &[
                    (0.40 + DEMO_HOLD, "A"),
                    (1.39, "AA"),
                    (1.59, "AAA"),
                    (1.79, "AAAA"),
                    (1.99, "AAAAA"),
                ],
            },
            (AltRepeat, 0) => TutorialScene {
                title: "feature_tutorial.alt_repeat_title_1",
                body: "feature_tutorial.alt_repeat_body_1",
                keys: &[LEFT],
                presses: &[(0, 0.58, 0.92)],
                replacement: None,
                outcomes: &[(0.79, "feature_tutorial.alt_repeat_recap_1")],
            },
            (AltRepeat, _) => TutorialScene {
                title: "feature_tutorial.alt_repeat_title_2",
                body: "feature_tutorial.alt_repeat_body_2",
                keys: ALT_REPEAT,
                presses: &[(0, 0.58, 0.92), (1, 1.27, 1.63)],
                replacement: None,
                outcomes: &[
                    (0.79, "feature_tutorial.alt_repeat_recap_1"),
                    (1.38, "feature_tutorial.alt_repeat_recap_2"),
                ],
            },
            _ => unreachable!("tutorial scene count must match the scene table"),
        }
    }
}
