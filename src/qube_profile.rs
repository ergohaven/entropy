//! Qube presentation policy only; never a transport or descriptor capability grant.
//! USB metadata, codecs, settings values and persisted namespaces remain with their owners.
use crate::firmware::FirmwareProtocol;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModulesPage {
    None,
    GlobalEncoders,
    Trackball,
    Modular,
}

#[derive(Debug)]
pub(crate) struct QubeProfile {
    pub product_id: u16,
    pub caption: &'static str,
    pub storage: &'static str,
    pub asset: Option<&'static str>,
    pub modules: ModulesPage,
    aliases: &'static [&'static str],
    legacy_caption: Option<&'static str>,
    standalone_moduleless_names: &'static [&'static str],
}

// One table, explicit model differences. Classic PIDs are shared with standalone boards.
pub(crate) const PROFILES: [QubeProfile; 7] = [
    QubeProfile {
        product_id: 0x0036,
        caption: "OP36 (Qube)",
        storage: "OP36",
        asset: Some("op36-qube"),
        modules: ModulesPage::None,
        aliases: &["op36"],
        legacy_caption: None,
        standalone_moduleless_names: &["OP36", "Ergohaven OP36"],
    },
    QubeProfile {
        product_id: 0x0070,
        caption: "K03 (Qube)",
        storage: "K:03",
        asset: Some("k03-qube"),
        modules: ModulesPage::GlobalEncoders,
        aliases: &["k03"],
        legacy_caption: None,
        standalone_moduleless_names: &[],
    },
    QubeProfile {
        product_id: 0x0044,
        caption: "Imperial44 (Qube)",
        storage: "Imperial44",
        asset: Some("imperial44-qube"),
        modules: ModulesPage::GlobalEncoders,
        aliases: &["imperial44"],
        legacy_caption: Some("Imperial44(Qube)"),
        standalone_moduleless_names: &[],
    },
    QubeProfile {
        product_id: 0x00BE,
        caption: "Velvet (Qube)",
        storage: "Velvet",
        asset: Some("velvet-qube"),
        modules: ModulesPage::Trackball,
        aliases: &["velvet"],
        legacy_caption: None,
        standalone_moduleless_names: &[],
    },
    QubeProfile {
        product_id: 0x0071,
        caption: "K:04 (Qube)",
        storage: "K:04",
        asset: None,
        modules: ModulesPage::Modular,
        aliases: &["k04"],
        legacy_caption: None,
        standalone_moduleless_names: &[],
    },
    QubeProfile {
        product_id: 0x0072,
        caption: "K:04 Mini (Qube)",
        storage: "K:04 Mini",
        asset: None,
        modules: ModulesPage::Modular,
        aliases: &["k04mini", "k04qubemini"],
        legacy_caption: None,
        standalone_moduleless_names: &[],
    },
    QubeProfile {
        product_id: 0x0073,
        caption: "K:04 Micro (Qube)",
        storage: "K:04 Micro",
        asset: None,
        modules: ModulesPage::Modular,
        aliases: &["k04micro", "k04qubemicro"],
        legacy_caption: None,
        standalone_moduleless_names: &[],
    },
];

impl QubeProfile {
    pub(crate) fn matches_caption(&self, name: &str) -> bool {
        name == self.caption || self.legacy_caption == Some(name)
    }
}

/// Candidate only: callers must still require the explicit firmware/definition marker.
pub(crate) fn classic_candidate(
    vendor: u16,
    product: u16,
    firmware: FirmwareProtocol,
    bluetooth: bool,
) -> Option<&'static QubeProfile> {
    if vendor != 0xE126 || firmware != FirmwareProtocol::Rynk || bluetooth {
        return None;
    }
    PROFILES
        .iter()
        .find(|p| p.product_id == product && p.asset.is_some())
}

/// Metadata from the connected definition, not an unbound cached product name.
#[derive(Clone, Copy)]
pub(crate) struct BoundDefinition<'a> {
    pub path: &'a str,
    pub vendor: u16,
    pub product: u16,
    pub caption: Option<&'a str>,
}

fn bound_caption<'a>(
    device: &crate::device::Device,
    definition: Option<BoundDefinition<'a>>,
) -> Option<&'a str> {
    definition
        .filter(|d| {
            d.path == device.path && d.vendor == device.vendor_id && d.product == device.product_id
        })
        .and_then(|d| d.caption)
}

/// Shared-PID qualification; a model candidate alone never grants a Qube route.
pub(crate) fn selected_profile(
    device: &crate::device::Device,
    definition: Option<BoundDefinition<'_>>,
) -> Option<&'static QubeProfile> {
    let profile = classic_candidate(device.vendor_id, device.product_id, device.firmware, false)?;
    // Preserve Velvet's transport-neutral bound-definition route. Global encoder
    // routes and explicit firmware markers retain their existing USB-only gate.
    if device.is_bluetooth_transport() && profile.modules != ModulesPage::Trackball {
        return None;
    }
    (device.named_classic_qube() == Some(profile.caption)
        || bound_caption(device, definition) == Some(profile.caption))
    .then_some(profile)
}

/// Compatibility policy for OP36 standalone as well as Qube. This does not
/// qualify it as a Qube device or change any other protocol/capability gate.
pub(crate) fn selected_without_modules(
    device: &crate::device::Device,
    definition: Option<BoundDefinition<'_>>,
) -> bool {
    device.vendor_id == 0xE126
        && PROFILES.iter().any(|p| {
            p.product_id == device.product_id
                && p.modules == ModulesPage::None
                && (p
                    .standalone_moduleless_names
                    .contains(&device.name.as_str())
                    || p.matches_caption(&device.name)
                    || bound_caption(device, definition) == Some(p.caption))
        })
}

/// Definition-driven presentation retains the existing legacy layout aliases.
/// `explicit` distinguishes a Qube layout name from a shared standalone name.
pub(crate) fn layout_profile(
    name: &str,
    firmware: FirmwareProtocol,
) -> Option<(&'static QubeProfile, bool)> {
    if firmware != FirmwareProtocol::Rynk {
        return None;
    }
    let normalized: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let normalized = normalized.strip_prefix("ergohaven").unwrap_or(&normalized);
    PROFILES.iter().find_map(|p| {
        p.aliases.iter().find_map(|alias| {
            if normalized == *alias {
                Some((p, alias.contains("qube")))
            } else if !alias.contains("qube") && normalized.strip_suffix("qube") == Some(*alias) {
                Some((p, true))
            } else {
                None
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qube_profile_layout_aliases_reject_unknown_and_malformed_names() {
        for name in [
            "Other",
            "K04 Qube Mini Qube",
            "K04 Qube Micro Qube",
            "K04 Mini Pro",
            "Velvet Qube Qube",
        ] {
            assert!(
                layout_profile(name, FirmwareProtocol::Rynk).is_none(),
                "{name}"
            );
        }
        for name in [
            "K:04",
            "K:04 Qube",
            "K:04 Mini",
            "K:04 Mini Qube",
            "K:04 Qube Mini",
            "K:04 Micro",
            "K:04 Micro Qube",
            "K:04 Qube Micro",
        ] {
            assert_eq!(
                layout_profile(name, FirmwareProtocol::Rynk)
                    .unwrap()
                    .0
                    .modules,
                ModulesPage::Modular
            );
            assert!(layout_profile(name, FirmwareProtocol::Vial).is_none());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestoredPage {
    Encoders,
    Display,
    App,
}

/// Readiness remains descriptor/firmware gated by the caller, not by PID.
pub(crate) fn restored_modules_page(encoders_ready: bool, display_ready: bool) -> RestoredPage {
    if encoders_ready {
        RestoredPage::Encoders
    } else if display_ready {
        RestoredPage::Display
    } else {
        RestoredPage::App
    }
}
