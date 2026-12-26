//! Connection-local, explicit firmware action evidence; never infer QMK from
//! a board name, Vial version, macro slot count or absence of a native endpoint.
//!
//! QMK owner: quantum/vial.c and quantum/vial_optional_actions.h. The existing
//! FE 0D 00 reply keeps counts at 0..3 and legacy flags at 31. Its extension is
//! 4..7 = "QMAF", 8 = revision 1, 9 = payload length 4, 10..11 = action flags LE,
//! 12..13 = RGBLight preset ACTION mask LE, 14..30 = reserved. This is format
//! identity, not a public firmware release version or a universal QMK claim.
//!
//! Decode the raw 32-byte payload (no HID report ID), before the existing count
//! parser discards its middle bytes. Missing, malformed and future revisions
//! retain Unknown. Even recognized evidence does not grant editor/transport
//! permissions: callers must intersect it with the destination grammar.

const REPORT_LEN: usize = 32;
const REPORT_MAGIC: &[u8; 4] = b"QMAF";
const REPORT_VERSION: u8 = 1;
const REPORT_PAYLOAD_LEN: u8 = 4;
const OPTIONAL_ACTION_MASK: u16 = 0x003f;
const RGBLIGHT_PRESET_MASK: u16 = 0x01ff;
const RGBLIGHT_PRESET_FIRST: u16 = 0x782b;
const RGBLIGHT_PRESET_LAST: u16 = 0x7833;

/// These bits prove compiled core dispatch, not arbitrary keyboard/user hooks.
/// Recording is independent of VIA/Vial macro slots and macro bytecode support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub(crate) enum QmkOptionalAction {
    DynamicMacroRecording = 1 << 0,
    GraveEscape = 1 << 1,
    SpaceCadet = 1 << 2,
    KeyLock = 1 << 3,
    /// Both the debug-toggle handler and usable console output are compiled.
    Debug = 1 << 4,
    /// Types a host `qmk compile`/`qmk flash` command; does not compile on device.
    Make = 1 << 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct QmkOptionalActionReport {
    optional_actions: u16,
    rgblight_preset_actions: u16,
}

/// Carry this value with the connected device and reset it on disconnect.
/// `None` report is Unknown, not QMK and not proof of disabled features.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct FirmwareActionEvidence {
    qmk: Option<QmkOptionalActionReport>,
    legacy_ruen_macro_slots: bool,
}

impl FirmwareActionEvidence {
    pub(crate) fn from_vial_dynamic_entries(response: &[u8]) -> Self {
        if response.len() != REPORT_LEN
            || &response[4..8] != REPORT_MAGIC
            || response[8] != REPORT_VERSION
            || response[9] != REPORT_PAYLOAD_LEN
        {
            return Self::default();
        }
        Self {
            qmk: Some(QmkOptionalActionReport {
                optional_actions: u16::from_le_bytes([response[10], response[11]])
                    & OPTIONAL_ACTION_MASK,
                rgblight_preset_actions: u16::from_le_bytes([response[12], response[13]])
                    & RGBLIGHT_PRESET_MASK,
            }),
            ..Self::default()
        }
    }

    /// Older Ergohaven Vial firmware exposes the RuEn implementation through
    /// its QMK settings and named descriptor keys, but predates QMAF. This is
    /// evidence for direct RuEn macro taps only, not for other QMK actions.
    pub(crate) fn with_legacy_ruen_macro_slots(
        mut self,
        vial_protocol: u32,
        definition: &serde_json::Value,
        live_qsids: &[u16],
    ) -> Self {
        self.legacy_ruen_macro_slots = vial_protocol == 6
            && [100, 101, 102].iter().all(|id| live_qsids.contains(id))
            && definition["settings"].as_array().is_some_and(|groups| {
                groups.iter().any(|group| {
                    group["name"] == "RuEn"
                        && group["fields"].as_array().is_some_and(|fields| {
                            fields.iter().any(|field| {
                                field["qsid"] == 100
                                    && field["type"] == "select"
                                    && field["title"] == "RuEn Toggle Mode"
                                    && field["variants"].as_array().is_some_and(|modes| {
                                        modes.iter().map(serde_json::Value::as_str)
                                            .eq([Some("Default"), Some("M0"), Some("M1M2")])
                                    })
                            })
                        })
                })
            })
            && definition["customKeycodes"].as_array().is_some_and(|keys| {
                ["LG_SET_M0", "LG_SET_M1M2", "LG_SET_DFLT"].iter().all(|name| {
                    keys.iter()
                        .filter(|key| key["name"].as_str() == Some(*name))
                        .count() == 1
                })
            });
        self
    }

    pub(crate) fn reports_legacy_ruen_macro_slots(self) -> bool {
        self.legacy_ruen_macro_slots
    }

    /// Positive protocol identity only. A missing native extension is not QMK.
    pub(crate) fn reports_qmk(self) -> bool {
        self.qmk.is_some()
    }

    /// Some(true): compiled action. Some(false): explicitly not reported by
    /// this recognized format. None: legacy/unknown firmware. Never collapse
    /// unknown into an unconditional permission (or use it to identify QMK).
    pub(crate) fn optional_action(self, action: QmkOptionalAction) -> Option<bool> {
        self.qmk
            .map(|report| report.optional_actions & action as u16 != 0)
    }

    /// Evidence for one exact RGBLight preset keycode, not all RGB actions.
    /// A lighting backend/effect enum alone is insufficient: current QMK has
    /// no preset action handlers and deliberately reports a zero mask.
    /// Out-of-domain values remain Unknown, even with a recognized report.
    pub(crate) fn rgblight_preset_action(self, keycode: u16) -> Option<bool> {
        if !(RGBLIGHT_PRESET_FIRST..=RGBLIGHT_PRESET_LAST).contains(&keycode) {
            return None;
        }
        let bit = keycode - RGBLIGHT_PRESET_FIRST;
        self.qmk
            .map(|report| report.rgblight_preset_actions & (1u16 << bit) != 0)
    }
}

#[cfg(test)]
#[path = "firmware_action_evidence_tests.rs"]
mod tests;
