/// Primitive identities in the protocol's modifier nibble. These are label
/// metadata, not an inventory of allowed combinations; bit 0x10 selects the side.
pub(super) fn primitive_modifiers(gui: &str) -> [(u16, &str, &str, &str); 4] {
    [
        (0x01, "Ctrl", "C", "CTL"),
        (0x02, "Shift", "S", "SFT"),
        (0x04, "Alt", "A", "ALT"),
        (0x08, gui, gui, "GUI"),
    ]
}

/// Every nonempty protocol modifier combination, paired with its right-hand
/// variant. Show single modifiers first, then pairs, triples and all four;
/// numeric mask order is stable within each group.
pub(super) fn modifier_mask_pairs() -> impl Iterator<Item = (u16, u16)> {
    (1..=4).flat_map(|count| {
        (1u16..=0x0F)
            .filter(move |bits| bits.count_ones() == count)
            .map(|bits| (bits, bits | 0x10))
    })
}

/// Readable component names, including combinations without a catalog caption.
pub(super) fn modifier_names(bits: u16, gui: &str) -> String {
    primitive_modifiers(gui)
        .into_iter()
        .filter(|(bit, _, _, _)| bits & bit != 0)
        .map(|(_, name, _, _)| name)
        .collect::<Vec<_>>()
        .join("+")
}

/// Retain familiar Meh/Hyper names without hiding their component identities.
pub(super) fn modifier_name(bits: u16, gui: &str) -> String {
    let names = modifier_names(bits, gui);
    match bits & 0x0F {
        0x07 => format!("Meh ({names})"),
        0x0F => format!("Hyper ({names})"),
        _ => names,
    }
}

/// Compact components for generated combinations without a legacy caption.
pub(super) fn modifier_short_names(bits: u16, gui: &str) -> String {
    primitive_modifiers(gui).into_iter()
        .filter(|(bit, _, _, _)| bits & bit != 0)
        .map(|(_, _, short, _)| short)
        .collect::<Vec<_>>().join("+")
}

/// One-shot captions retain the existing compact component convention.
pub(super) fn one_shot_modifier_label(bits: u16, gui: &str) -> String {
    let bits = bits & 0x0F;
    let name = match bits {
        0x07 => "Meh".to_owned(),
        0x0F => "Hyper".to_owned(),
        _ if bits.count_ones() == 1 => modifier_names(bits, gui),
        _ => primitive_modifiers(gui)
            .into_iter()
            .filter(|(bit, _, _, _)| bits & bit != 0)
            .map(|(_, _, short, _)| short)
            .collect::<Vec<_>>()
            .join("+"),
    };
    format!("OSM\n{name}")
}

/// A paired row can be found by either side's human or protocol names. Reverse
/// component order also preserves existing aliases such as Super+Shift; short
/// protocol initials preserve names such as LSA without a combination registry.
pub(super) fn modifier_aliases(bits: u16, gui: &str) -> String {
    let components: Vec<_> = primitive_modifiers(gui)
        .into_iter()
        .filter(|(bit, _, _, _)| bits & bit != 0)
        .collect();
    let mut aliases = vec![
        modifier_names(bits, gui),
        components.iter().map(|(_, name, _, _)| *name).collect::<Vec<_>>().join(" "),
        components
            .iter()
            .rev()
            .map(|(_, name, _, _)| *name)
            .collect::<Vec<_>>()
            .join("+"),
    ];
    for (side, prefix) in [("Left", "L"), ("Right", "R")] {
        aliases.push(
            components
                .iter()
                .map(|(_, name, _, _)| format!("{side} {name}"))
                .collect::<Vec<_>>()
                .join("+"),
        );
        aliases.push(
            components
                .iter()
                .map(|(_, name, _, _)| format!("{prefix}{name}"))
                .collect::<Vec<_>>()
                .join("+"),
        );
        aliases.push(
            components
                .iter()
                .map(|(_, _, _, qmk)| format!("{prefix}{qmk}"))
                .collect::<Vec<_>>()
                .join("+"),
        );
        aliases.push(
            components
                .iter()
                .map(|(_, _, _, qmk)| format!("MOD_{prefix}{qmk}"))
                .collect::<Vec<_>>()
                .join("|"),
        );
        let initials: String = components
            .iter()
            .filter_map(|(_, _, _, qmk)| qmk.chars().next())
            .collect();
        aliases.push(format!("{prefix}{initials}"));
    }
    aliases.join(" ")
}
