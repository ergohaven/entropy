//! Read-only, conservative cross-keyboard planning. The result is a TARGET
//! document, not a source document with a new header. Apply it through the usual
//! exact-import owner, with an identity mapping and the normal write preflight.
//!
//! No capability probes, persistence, HID writes, or profile-table allocation
//! happen here. Missing capabilities/capacity preserve the destination and are
//! reported. In particular, Rynk profile-table indices are not portable profiles.
use super::*;
use crate::application_layouts::{
    ApplicationLayout, ApplicationLayoutGeometry, APPLICATION_LAYOUT_UNSET_KEYCODE as UNSET,
    DEFAULT_APPLICATION_LAYOUT_ID as DEFAULT,
};
use crate::keyboard::KeyBinding;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct PreparedTransfer {
    pub(super) bundle: EntLayoutFile,
    pub(super) notes: Vec<String>,
    pub(super) summary: TransferSummary,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TransferPart {
    Keys, Encoders, Macros, TapDance, Combos, KeyOverrides, AltRepeat,
    Profiles, ProfileActions, EncoderStacks, Settings,
}

#[derive(Default)]
pub(super) struct TransferSummary {
    unmapped_keys: Vec<usize>,
    cleared_keys: Vec<usize>,
    unmapped_encoders: Vec<usize>,
    unavailable_layers: Vec<usize>,
    raw_profiles: Vec<String>,
    skipped: BTreeMap<TransferPart, Vec<usize>>,
    profile_names: BTreeSet<String>,
}

pub(super) struct TransferWarning {
    pub(super) text: String,
    pub(super) details: Vec<String>,
}

impl TransferSummary {
    pub(super) fn warnings(&self, language: crate::i18n::Language, notes: &[String]) -> Vec<TransferWarning> {
        let ru = language == crate::i18n::Language::Russian;
        let mut lines = Vec::new();
        if !self.unmapped_keys.is_empty() {
            lines.push(TransferWarning {
                text: if ru { format!("Не подходят по расположению: {} клавиш", self.unmapped_keys.len()) }
                    else { format!("Keys with no matching position: {}", self.unmapped_keys.len()) },
                details: self.unmapped_keys.iter().map(|i| if ru {
                    format!("Исходная клавиша {i}: нет подходящей позиции на целевой клавиатуре")
                } else { format!("Source key {i}: no matching position on the target keyboard") }).collect(),
            });
        }
        if !self.cleared_keys.is_empty() {
            lines.push(TransferWarning {
                text: if ru { format!("Без действий на целевой клавиатуре: {} клавиш", self.cleared_keys.len()) }
                    else { format!("Keys with no action on the target keyboard: {}", self.cleared_keys.len()) },
                details: self.cleared_keys.iter().map(|i| if ru {
                    format!("Целевая клавиша {i}: None на переносимых слоях — нет соответствия в исходной раскладке")
                } else { format!("Target key {i}: None on imported layers — no source correspondence") }).collect(),
            });
        }
        if !self.unmapped_encoders.is_empty() {
            lines.push(TransferWarning {
                text: if ru { "Часть назначений вращения энкодеров не переносится".into() }
                    else { "Some encoder turn actions cannot be transferred".into() },
                details: self.unmapped_encoders.iter().map(|i| if ru {
                    format!("Исходное направление энкодера {i}: нет соответствия на целевой клавиатуре; назначения всех слоёв и профилей для него не переносятся")
                } else { format!("Source encoder direction {i}: no target correspondence; its actions on all layers and profiles are not transferred") }).collect(),
            });
        }
        if !self.unavailable_layers.is_empty() {
            lines.push(TransferWarning {
                text: if ru { format!("На целевой клавиатуре нет {} слоёв", self.unavailable_layers.len()) }
                    else { format!("Layers unavailable on this keyboard: {}", self.unavailable_layers.len()) },
                details: self.unavailable_layers.iter().map(|i| if ru {
                    format!("Слой {i}: отсутствует в целевой прошивке и не записывается")
                } else { format!("Layer {i}: unavailable in the target firmware and not written") }).collect(),
            });
        }
        let labels: Vec<_> = self.skipped.keys().map(|part| match (part, ru) {
            (TransferPart::Keys, true) => "назначения клавиш",
            (TransferPart::Keys, false) => "key actions",
            (TransferPart::Encoders, true) => "назначения энкодеров",
            (TransferPart::Encoders, false) => "encoder actions",
            (TransferPart::Macros, true) => "макросы",
            (TransferPart::Macros, false) => "macros",
            (TransferPart::TapDance, _) => "Tap Dance",
            (TransferPart::Combos, true) => "комбинации клавиш",
            (TransferPart::Combos, false) => "key combos",
            (TransferPart::KeyOverrides, true) => "замены клавиш",
            (TransferPart::KeyOverrides, false) => "key overrides",
            (TransferPart::AltRepeat, true) => "альтернативный повтор",
            (TransferPart::AltRepeat, false) => "alternate repeat",
            (TransferPart::Profiles, true) => "профили приложений",
            (TransferPart::Profiles, false) => "app profiles",
            (TransferPart::ProfileActions, true) => "назначения в профилях",
            (TransferPart::ProfileActions, false) => "profile actions",
            (TransferPart::EncoderStacks, true) => "наборы действий энкодера",
            (TransferPart::EncoderStacks, false) => "encoder action sets",
            (TransferPart::Settings, true) => "настройки",
            (TransferPart::Settings, false) => "settings",
        }).collect();
        if !labels.is_empty() {
            lines.push(TransferWarning {
                text: format!("{}: {}", if ru { "Есть пропуски" } else { "Some items not transferred" }, labels.join(", ")),
                details: self.skipped.values().flatten().filter_map(|&i| notes.get(i)).cloned().collect(),
            });
        }
        if !self.profile_names.is_empty() {
            lines.push(TransferWarning {
                text: format!("{}: {}", if ru { "Профили уже существуют или несовместимы" } else { "Existing or incompatible profiles" },
                    self.profile_names.iter().map(|name| format!("«{name}»")).collect::<Vec<_>>().join(", ")),
                details: self.skipped.get(&TransferPart::Profiles).into_iter().flatten()
                    .filter_map(|&i| notes.get(i)).cloned().collect(),
            });
        }
        if !self.raw_profiles.is_empty() {
            lines.push(TransferWarning {
                text: if ru { "Служебные данные профилей остаются на исходной клавиатуре".into() }
                    else { "Firmware-specific profile data stays on the source keyboard".into() },
                details: self.raw_profiles.iter().map(|id| if ru {
                    format!("Профиль {id}: сырой архив прошивки не переносится между устройствами")
                } else { format!("Profile {id}: raw firmware archive is not copied across devices") }).collect(),
            });
        }
        lines
    }
}

/// Source-only pre-backup guard. Never consults a target or performs I/O.
pub(super) fn validate_transfer_source(source: &EntLayoutFile) -> Result<()> {
    validate_source(source).map(|_| ())
}

#[derive(Clone)]
enum Allocation {
    Pending,
    Visiting,
    Ready(usize),
    Failed(String),
}

#[derive(Clone, Copy)]
enum Place {
    Key,
    Encoder,
    Combo,
    ComboTrigger,
    TapDance,
    OverrideTrigger,
    OverrideReplacement,
    Profile,
}

/// Validated source profile control ordering. This is data interpretation, not
/// target capability discovery (which remains owned by the application).
#[derive(Clone, Copy)]
enum SourceControls {
    Legacy(ApplicationLayoutGeometry),
    Matrix {
        rows: usize,
        cols: usize,
        encoders: usize,
    },
}
impl SourceControls {
    fn count(self) -> usize {
        match self {
            Self::Legacy(g) => g.controls(),
            Self::Matrix {
                rows,
                cols,
                encoders,
            } => rows * cols + encoders * 2,
        }
    }
    fn key(self, row: u8, col: u8) -> Option<usize> {
        match self {
            Self::Legacy(g) => g.key(row, col),
            Self::Matrix { rows, cols, .. }
                if usize::from(row) < rows && usize::from(col) < cols =>
            {
                Some(usize::from(row) * cols + usize::from(col))
            }
            _ => None,
        }
    }
    fn encoder(self, index: u8, direction: u8) -> Option<usize> {
        match self {
            Self::Legacy(g) => g.encoder(index, direction),
            Self::Matrix {
                rows,
                cols,
                encoders,
            } if usize::from(index) < encoders && direction < 2 => {
                Some(rows * cols + usize::from(index) * 2 + usize::from(direction))
            }
            _ => None,
        }
    }
}

/// Validate BEFORE normalization. Target validators intentionally cannot do this
/// job: complete source profiles have the source's dimensions and namespace.
fn validate_source(source: &EntLayoutFile) -> Result<Option<SourceControls>> {
    anyhow::ensure!(
        source.format == ENTLAYOUT_FORMAT && (1..=13).contains(&source.version),
        "Unsupported cross-keyboard layout format/version"
    );
    let k = &source.keyboard;
    anyhow::ensure!(
        k.rows > 0
            && k.cols > 0
            && k.rows <= 256
            && k.cols <= 256
            && k.keys > 0
            && k.layers > 0
            && k.layers <= 256
            && k.encoders <= 256,
        "Invalid source keyboard dimensions"
    );
    anyhow::ensure!(
        source.data.keymap.len() == k.layers
            && source.data.keymap.iter().all(|l| l.len() == k.keys),
        "Inconsistent source keymap dimensions"
    );
    for (name, lengths) in [
        (
            "native",
            source
                .data
                .native_keymap
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
        ),
        (
            "Rynk",
            source.data.rynk_keymap.iter().map(Vec::len).collect(),
        ),
    ] {
        anyhow::ensure!(
            lengths.is_empty()
                || (lengths.len() == k.layers && lengths.iter().all(|&n| n == k.keys)),
            "Inconsistent {name} source keymap dimensions"
        );
    }
    anyhow::ensure!(
        source.data.layer_names.len() <= k.layers,
        "Too many source layer names"
    );
    let visual_encoders = source
        .data
        .source_layout
        .as_ref()
        .map(|g| g.encoders.len())
        .unwrap_or_else(|| source.data.encoder_keymap.first().map_or(0, Vec::len));
    anyhow::ensure!(
        source.data.encoder_keymap.len() <= k.layers
            && source
                .data
                .encoder_keymap
                .iter()
                .all(|l| l.len() == visual_encoders),
        "Inconsistent source encoder dimensions"
    );
    if let Some(g) = &source.data.source_layout {
        anyhow::ensure!(
            g.keys.len() == k.keys,
            "Source geometry/keymap width mismatch"
        );
        let mut custom = BTreeSet::new();
        for c in &g.custom_keycodes {
            anyhow::ensure!(
                c.index < 256 && !c.name.trim().is_empty() && custom.insert(c.index),
                "Invalid/duplicate source custom-keycode identity"
            );
        }
        let mut encoders = BTreeSet::new();
        for (i, p) in g.keys.iter().enumerate() {
            anyhow::ensure!(
                p.index == i
                    && usize::from(p.row) < k.rows
                    && usize::from(p.col) < k.cols
                    && valid_position([p.x, p.y, p.w, p.h, p.rotation, p.rotation_x, p.rotation_y]),
                "Invalid source key geometry at {i}"
            );
        }
        for (i, p) in g.encoders.iter().enumerate() {
            anyhow::ensure!(
                p.visual_index == i
                    && usize::from(p.encoder_idx) < k.encoders
                    && p.direction < 2
                    && encoders.insert((p.encoder_idx, p.direction))
                    && valid_position([p.x, p.y, p.w, p.h, p.rotation, p.rotation_x, p.rotation_y]),
                "Invalid source encoder geometry at {i}"
            );
        }
    }
    // Decode even shadowed native fields: an accompanying Rynk field must not
    // hide corrupt native data. The two authoritative encodings are ambiguous.
    for l in 0..k.layers {
        for i in 0..k.keys {
            validate_native_pair(
                source.version,
                source
                    .data
                    .native_keymap
                    .get(l)
                    .and_then(|v| v[i].as_deref()),
                source.data.rynk_keymap.get(l).and_then(|v| v[i]),
            )?;
        }
    }
    for entry in &source.data.combos.entries {
        entry.validate_triggers()?;
        validate_native_pair(
            source.version,
            entry.native_output.as_deref(),
            entry.rynk_output,
        )?;
        anyhow::ensure!(
            entry.layer.is_none_or(|l| usize::from(l) < k.layers),
            "Source Combo layer is out of bounds"
        );
    }
    for entry in &source.data.tap_dance.entries {
        let mut entry = entry.clone();
        for (_, native, rynk) in enttap_dance_fields(&mut entry) {
            validate_native_pair(source.version, native.as_deref(), *rynk)?;
        }
    }
    entmacro_bytecode(&source.data.macros)?;
    anyhow::ensure!(
        entmacro_count(&source.data.macros) <= 256 && source.data.tap_dance.entries.len() <= 256,
        "Source resource IDs exceed their wire width"
    );
    let complete = complete_entlayout_document(source);
    if let Some(pictograms) = &source.pictograms {
        let mut slots = BTreeSet::new();
        anyhow::ensure!(
            complete
                && pictograms.iter().all(|p| p.slot < 256
                    && p.bitmap.len() == PICTOGRAM_BYTES
                    && slots.insert((p.tap_dance, p.slot))),
            "Malformed or duplicate source pictogram payload"
        );
    }
    anyhow::ensure!(
        complete == source.application_layouts.is_some(),
        "Invalid complete source version/payload"
    );
    let Some(profiles) = &source.application_layouts else {
        anyhow::ensure!(
            source.application_raw_profiles.is_empty(),
            "Orphan source raw profile baselines"
        );
        return Ok(None);
    };
    let g = source
        .data
        .source_layout
        .as_ref()
        .context("Application source lacks geometry")?;
    anyhow::ensure!(
        profiles.contains_key(DEFAULT),
        "Application source lacks Default"
    );
    let controls = match source.version {
        MACROPAD_ENTLAYOUT_VERSION => {
            SourceControls::Legacy(ApplicationLayoutGeometry::legacy(7).unwrap())
        }
        SM62_ENTLAYOUT_VERSION => {
            SourceControls::Legacy(ApplicationLayoutGeometry::legacy(8).unwrap())
        }
        MATRIX_APPLICATION_ENTLAYOUT_VERSION | RYNK_APPLICATION_ENTLAYOUT_VERSION => {
            SourceControls::Matrix {
                rows: k.rows,
                cols: k.cols,
                encoders: k.encoders,
            }
        }
        _ => bail!("Unsupported complete source geometry version"),
    };
    anyhow::ensure!(
        controls.count() <= 255
            && k.layers == 16
            && source.data.layer_names.len() == 16
            && g.keys.iter().all(|p| controls.key(p.row, p.col).is_some())
            && g.encoders
                .iter()
                .all(|p| controls.encoder(p.encoder_idx, p.direction).is_some()),
        "Complete source geometry does not match its format"
    );
    if let SourceControls::Legacy(geometry) = controls {
        anyhow::ensure!(
            usize::from(geometry.rows()) == k.rows
                && usize::from(geometry.cols()) == k.cols
                && usize::from(geometry.encoders()) == k.encoders,
            "Invalid legacy source geometry"
        );
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for (id, name) in &source.application_categories {
        anyhow::ensure!(
            !id.trim().is_empty()
                && !name.trim().is_empty()
                && name.trim().chars().count() <= 48
                && ids.insert(id.as_str())
                && names.insert(name.trim().to_lowercase()),
            "Invalid source application category"
        );
    }
    anyhow::ensure!(
        g.encoders.is_empty() || source.data.encoder_keymap.len() == 16,
        "Complete source encoder layers are incomplete"
    );
    let native_library = profiles[DEFAULT].native_library.as_deref();
    for (id, p) in profiles {
        anyhow::ensure!(
            !id.trim().is_empty()
                && id == &p.id
                && p.layers.len() == 16
                && p.layers.iter().all(|l| l.len() == controls.count())
                && p.layer_names.len() == 16
                && p.encoder_stacks.len() == 16
                && p.encoder_stacks
                    .iter()
                    .all(|s| matches!(s.len(), 0 | 2..=4)),
            "Invalid source application dimensions/identity: {id}"
        );
        if source.version == RYNK_APPLICATION_ENTLAYOUT_VERSION {
            anyhow::ensure!(
                native_library.is_some_and(|s| !s.trim().is_empty())
                    && p.native_library.as_deref() == native_library
                    && p.native_layers.len() == 16
                    && p.native_layers.iter().all(|l| l.len() == controls.count())
                    && p.native_layers
                        .iter()
                        .flatten()
                        .all(|&b| crate::rynk::keycode::binding_action(b).is_ok()),
                "Invalid native source application payload/namespace: {id}"
            );
        } else {
            anyhow::ensure!(
                p.native_layers.is_empty() && p.native_library.is_none(),
                "Native application payload in non-native source format: {id}"
            );
        }
        if source.version == MATRIX_APPLICATION_ENTLAYOUT_VERSION {
            let occupied: BTreeSet<_> = g
                .keys
                .iter()
                .filter_map(|k| controls.key(k.row, k.col))
                .chain(
                    g.encoders
                        .iter()
                        .filter_map(|e| controls.encoder(e.encoder_idx, e.direction)),
                )
                .collect();
            anyhow::ensure!(
                p.layers.iter().all(|l| l
                    .iter()
                    .enumerate()
                    .all(|(i, &v)| occupied.contains(&i) == (v != UNSET))),
                "Incomplete source matrix profile occupancy: {id}"
            );
        }
        if source.version != MACROPAD_ENTLAYOUT_VERSION {
            anyhow::ensure!(
                p.encoder_stacks.iter().all(Vec::is_empty),
                "Encoder stacks in non-Macropad source: {id}"
            );
        }
        if let Some(id) = p.custom_category_id.as_deref() {
            anyhow::ensure!(
                !id.starts_with("custom:") || ids.contains(id),
                "Missing source category: {id}"
            );
        }
    }
    if source.version == RYNK_APPLICATION_ENTLAYOUT_VERSION {
        let default = &profiles[DEFAULT];
        for layer in 0..16 {
            for (index, key) in g.keys.iter().enumerate() {
                let control = controls
                    .key(key.row, key.col)
                    .context("Invalid native source control")?;
                let file =
                    entlayout_native_key_action(source, layer, index, NativeTarget::AsWritten)?
                        .unwrap_or(KeyBinding::Vial(source.data.keymap[layer][index]));
                let file = crate::rynk::keycode::binding_action(file)
                    .context("Native source device section uses a foreign action codec")?;
                let profile =
                    crate::rynk::keycode::binding_action(default.native_layers[layer][control])?;
                anyhow::ensure!(
                    crate::rynk::keycode::identical(file, profile),
                    "Native source Default/device key mismatch at layer {layer}, key {index}"
                );
            }
        }
    }
    for (id, raw) in &source.application_raw_profiles {
        anyhow::ensure!(
            source.version == SM62_ENTLAYOUT_VERSION && id != DEFAULT && profiles.contains_key(id),
            "Invalid source raw archive baseline identity"
        );
        crate::qmk_hid_host::validate_device_profile_raw(raw)?;
    }
    Ok(Some(controls))
}

fn valid_position(v: [f32; 7]) -> bool {
    v.iter().all(|v| v.is_finite()) && v[2] > 0.0 && v[3] > 0.0
}

fn validate_native_pair(
    version: u16,
    native: Option<&str>,
    rynk: Option<rmk_types_rynk::action::KeyAction>,
) -> Result<()> {
    if let Some(encoded) = native {
        entlayout_native_binding(version, Some(encoded), None, NativeTarget::AsWritten)?;
        if version != crate::rynk::entlayout::NATIVE_V2_ENTLAYOUT_VERSION
            && !encoded.starts_with("vial-profile:")
        {
            let bytes = BASE64_STANDARD.decode(encoded)?;
            let (_, rest) = postcard::take_from_bytes::<rmk_types::action::KeyAction>(&bytes)?;
            anyhow::ensure!(rest.is_empty(), "Trailing native action payload");
        }
    }
    anyhow::ensure!(
        native.is_none() || rynk.is_none(),
        "Ambiguous native and Rynk action payloads"
    );
    Ok(())
}

/// Reserve even EMPTY target resource slots that an existing binding references.
/// Filling one would otherwise change an unmatched key's current no-op behavior.
#[derive(Default)]
struct Reserved {
    macros: BTreeSet<usize>,
    dances: BTreeSet<usize>,
}
impl Reserved {
    fn code(&mut self, code: u16) {
        match code {
            0x7700..=0x77ff => {
                self.macros.insert(usize::from(code - 0x7700));
            }
            0x5700..=0x57ff => {
                self.dances.insert(usize::from(code - 0x5700));
            }
            _ => {}
        }
    }
    fn binding(&mut self, binding: KeyBinding) {
        // Serde preserves every field, including timing. Only named resource
        // variants are interpreted; numeric profile fields are never keycodes.
        fn visit(r: &mut Reserved, value: &serde_json::Value) {
            match value {
                serde_json::Value::Object(o) => {
                    for (k, v) in o {
                        if let Some(id) = v.as_u64() {
                            match k.as_str() {
                                "TriggerMacro" => {
                                    r.macros.insert(id as usize);
                                }
                                "Morse" => {
                                    r.dances.insert(id as usize);
                                }
                                "Vial" => {
                                    if let Ok(code) = u16::try_from(id) {
                                        r.code(code);
                                    }
                                }
                                _ => {}
                            }
                        }
                        visit(r, v);
                    }
                }
                serde_json::Value::Array(a) => {
                    for v in a {
                        visit(r, v);
                    }
                }
                _ => {}
            }
        }
        // KeyBinding's serialization is infallible for the current model.
        if let Ok(value) = serde_json::to_value(binding) {
            visit(self, &value);
        }
    }
    fn document(bundle: &EntLayoutFile) -> Result<Self> {
        let mut r = Self::default();
        for icon in bundle.pictograms.iter().flatten() {
            if icon.tap_dance {
                r.dances.insert(icon.slot);
            } else {
                r.macros.insert(icon.slot);
            }
        }
        for code in bundle
            .data
            .keymap
            .iter()
            .flatten()
            .chain(bundle.data.encoder_keymap.iter().flatten())
        {
            r.code(*code);
        }
        for (l, keys) in bundle.data.keymap.iter().enumerate() {
            for i in 0..keys.len() {
                if let Some(b) = entlayout_native_key_action(bundle, l, i, NativeTarget::AsWritten)?
                {
                    r.binding(b);
                }
            }
        }
        for e in &bundle.data.combos.entries {
            for binding in e.trigger_bindings() {
                r.binding(binding);
            }
            r.binding(entlayout_dynamic_binding(
                bundle.version,
                e.output,
                e.native_output.as_deref(),
                e.rynk_output,
                NativeTarget::AsWritten,
            )?);
        }
        for e in &bundle.data.tap_dance.entries {
            let mut e = e.clone();
            for (code, native, rynk) in enttap_dance_fields(&mut e) {
                r.binding(entlayout_dynamic_binding(
                    bundle.version,
                    *code,
                    native.as_deref(),
                    *rynk,
                    NativeTarget::AsWritten,
                )?);
            }
        }
        for e in &bundle.data.key_overrides.entries {
            let entry = entkey_override_model(bundle.version, e, NativeTarget::AsWritten)?;
            r.binding(entry.trigger); r.binding(entry.replacement);
            if entry.native.is_some() {
                let config = crate::rynk::dynamic::fork(&entry)?;
                r.binding(KeyBinding::Rynk(config.negative_output));
            }
        }
        for e in &bundle.data.alt_repeat.entries {
            r.code(e.keycode);
            r.code(e.alt_keycode);
        }
        for bytes in entmacro_bytecode(&bundle.data.macros)? {
            // Unknown old macro operations may contain opaque resource IDs. In
            // that case keep every empty slot reserved rather than guessing.
            if walk_macro(&bytes, |c| {
                r.code(c);
                Ok(c)
            })
            .is_err()
            {
                r.macros.extend(0..entmacro_count(&bundle.data.macros));
                r.dances.extend(0..bundle.data.tap_dance.entries.len());
            }
        }
        if let Some(profiles) = &bundle.application_layouts {
            for p in profiles.values() {
                for &code in p.layers.iter().flatten() {
                    if code != UNSET {
                        r.code(code);
                    }
                }
                for &binding in p.native_layers.iter().flatten() {
                    r.binding(binding);
                }
                for e in p.encoder_stacks.iter().flatten() {
                    r.code(e.clockwise);
                    r.code(e.counter_clockwise);
                }
            }
        }
        Ok(r)
    }
}

/// Strict bytecode walk, preserving text/delay bytes and Vial's FFxx escape.
/// Unknown operations cannot be certified to contain no resource references.
fn walk_macro(bytes: &[u8], mut map: impl FnMut(u16) -> Result<u16>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        anyhow::ensure!(bytes[i] != 0, "Macro contains an embedded slot terminator");
        if bytes[i] != 1 {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let op = *bytes.get(i + 1).context("Truncated macro opcode")?;
        let n = match op {
            1..=3 => 3,
            4..=7 => 4,
            _ => bail!("Opaque macro opcode {op:#04x}"),
        };
        let part = bytes.get(i..i + n).context("Truncated macro operation")?;
        anyhow::ensure!(
            !part[2..].contains(&0),
            "Macro operation contains a terminator"
        );
        if op == 4 {
            out.extend_from_slice(part);
        } else {
            let raw = if n == 3 {
                u16::from(part[2])
            } else {
                u16::from_le_bytes([part[2], part[3]])
            };
            let code = if n == 4 && raw > 0xff00 {
                (raw & 255) << 8
            } else {
                raw
            };
            let code = map(code)?;
            anyhow::ensure!(code != 0, "Macro key operation cannot encode KC_NO");
            let kind = if op > 4 { op - 4 } else { op };
            if code < 256 {
                out.extend_from_slice(&[1, kind, code as u8]);
            } else {
                let wire = if code & 255 == 0 {
                    0xff00 | (code >> 8)
                } else {
                    code
                };
                anyhow::ensure!(
                    wire & 255 != 0 && wire >> 8 != 0,
                    "Macro keycode has no lossless wire form"
                );
                out.extend_from_slice(&[1, kind + 4, wire as u8, (wire >> 8) as u8]);
            }
        }
        i += n;
    }
    Ok(out)
}

struct Planner<'a> {
    app: &'a EntropyApp,
    source: &'a EntLayoutFile,
    target_layout: &'a KeyboardLayout,
    bundle: EntLayoutFile,
    notes: Vec<String>,
    summary: TransferSummary,
    source_macros: Vec<Vec<u8>>,
    macros: Vec<Vec<u8>>,
    macro_map: Vec<Allocation>,
    dance_map: Vec<Allocation>,
    reserved: Reserved,
    rynk: bool,
    dynamics_writable: bool,
}

impl EntropyApp {
    /// A pure planner. Requires the existing confirmed target snapshot; a cold
    /// cache is an error, never a request to perform HID or filesystem work.
    pub(super) fn prepare_cross_keyboard_import(
        &self,
        source: &EntLayoutFile,
        mapping: &EntLayoutImportMapping,
        include_settings: bool,
    ) -> Result<PreparedTransfer> {
        let source_controls = validate_source(source)?;
        #[cfg(not(target_arch = "wasm32"))]
        let prepared = self
            .gui_entlayout_preparation
            .as_ref()
            .filter(|r| self.gui_entlayout_owner_matches(r))
            .and_then(|r| r.document.clone());
        #[cfg(target_arch = "wasm32")]
        let prepared: Option<EntLayoutFile> = None;
        let baseline = prepared.or_else(|| self.entlayout_snapshot()).context(
            "Target snapshot is unconfirmed; finish loading the keyboard before transfer",
        )?;
        let target_layout = self.layout.as_ref().context("No target keyboard")?;
        validate_mapping(mapping, source, &baseline)?;
        let target_settings = baseline.data.portable_settings.clone();
        let reserved = Reserved::document(&baseline)?;
        let macros = entmacro_bytecode(&baseline.data.macros)?;
        anyhow::ensure!(
            macros.len() == self.keycode_picker.macro_count,
            "Target macro snapshot does not cover every slot"
        );
        let summary = TransferSummary {
            unmapped_keys: mapping.key_mapping.iter().enumerate()
                .filter_map(|(i, v)| v.is_none().then_some(i)).collect(),
            cleared_keys: (0..baseline.keyboard.keys)
                .filter(|i| !mapping.key_mapping.iter().flatten().any(|target| target == i)).collect(),
            unmapped_encoders: mapping.encoder_mapping.iter().enumerate()
                .filter_map(|(i, v)| v.is_none().then_some(i)).collect(),
            unavailable_layers: (baseline.keyboard.layers..source.keyboard.layers).collect(),
            raw_profiles: source.application_raw_profiles.keys().cloned().collect(),
            ..Default::default()
        };
        let mut p = Planner {
            app: self,
            source,
            target_layout,
            rynk: baseline.keyboard.firmware == FirmwareProtocol::Rynk,
            // Mirror the APPLY owner, not native capability or guessed RMK/Rynk equivalence.
            dynamics_writable: !self.current_device_is_likely_rmk(),
            bundle: baseline,
            notes: Vec::new(),
            summary,
            macros,
            reserved,
            source_macros: entmacro_bytecode(&source.data.macros)?,
            macro_map: vec![Allocation::Pending; entmacro_count(&source.data.macros)],
            dance_map: vec![Allocation::Pending; source.data.tap_dance.entries.len()],
        };
        p.note(
            "Unmapped target keys become None; existing profiles and shared resources are preserved",
            "Несопоставленные целевые клавиши получат None; существующие профили и общие ресурсы сохранятся",
        );
        if source.keyboard.layers > p.bundle.keyboard.layers {
            p.note(
                format!(
                    "Source layers {}..{} have no target firmware layer and are not written",
                    p.bundle.keyboard.layers,
                    source.keyboard.layers - 1
                ),
                format!(
                    "Исходные слои {}..{} отсутствуют в целевой прошивке и не записываются",
                    p.bundle.keyboard.layers,
                    source.keyboard.layers - 1
                ),
            );
        }
        for (map, en, ru) in [
            (&mapping.key_mapping, "Keys not transferred", "Не переносятся клавиши"),
            (&mapping.encoder_mapping, "Encoder directions not transferred", "Не переносятся направления энкодеров"),
        ] {
            let unmapped = map.iter().enumerate()
                .filter_map(|(i, target)| target.is_none().then_some(i.to_string()))
                .collect::<Vec<_>>();
            if !unmapped.is_empty() {
                // One compact loss summary per control kind; preserve every
                // source index instead of repeating a sentence for each layer.
                let indices = unmapped.join(", ");
                p.note(
                    format!("{en}: {} ({indices})", unmapped.len()),
                    format!("{ru}: {} ({indices})", unmapped.len()),
                );
            }
        }
        p.import_resources();
        p.import_keys(mapping)?;
        p.import_profiles(mapping, source_controls)?;
        if !source.application_raw_profiles.is_empty() {
            p.note(
                "Source raw firmware profile archives are not copied across devices",
                "Сырые архивы профилей исходной прошивки не переносятся между устройствами",
            );
        }
        // Keep TARGET raw baselines for untouched profiles. Default is never raw.
        p.import_settings(include_settings);
        // A transfer is not a hardware restore. Omit unchanged settings instead
        // of reissuing their SETs (some have side effects even at the same value).
        p.bundle.data.portable_settings.retain(|setting| {
            include_settings
                && target_settings.iter().any(|old| {
                    ent_portable_setting_contracts_match(old, setting) && old.value != setting.value
                })
        });
        p.bundle.data.rgb = None;
        p.bundle.pictograms = None;
        p.bundle.data.layout_element_visibility = None;
        p.bundle.data.macros.bytecode_base64 =
            p.macros.iter().map(|b| BASE64_STANDARD.encode(b)).collect();
        p.bundle.data.macros.texts.clear();
        // Do not call validate_entlayout_file: its strict variant can probe HID.
        // The parent runs normal validation/preflight after this read-only plan.
        Ok(PreparedTransfer {
            bundle: p.bundle,
            notes: p.notes,
            summary: p.summary,
        })
    }
}

fn validate_mapping(
    mapping: &EntLayoutImportMapping,
    source: &EntLayoutFile,
    target: &EntLayoutFile,
) -> Result<()> {
    anyhow::ensure!(
        mapping.key_mapping.len() == source.keyboard.keys
            && mapping.encoder_mapping.len() == bundle_source_encoder_count(source),
        "Mapping does not cover source geometry"
    );
    for (map, count) in [
        (&mapping.key_mapping, target.keyboard.keys),
        (
            &mapping.encoder_mapping,
            bundle_source_encoder_count(target),
        ),
    ] {
        let mut seen = BTreeSet::new();
        anyhow::ensure!(
            map.iter().flatten().all(|&i| i < count && seen.insert(i)),
            "Mapping is out of bounds or not one-to-one"
        );
    }
    Ok(())
}

impl Planner<'_> {
    fn note(&mut self, en: impl Into<String>, ru: impl Into<String>) {
        self.notes.push(
            if self.app.app_settings.language == crate::i18n::Language::Russian {
                ru.into()
            } else {
                en.into()
            },
        );
    }

    fn loss(&mut self, part: TransferPart, en: impl Into<String>, ru: impl Into<String>) {
        self.summary.skipped.entry(part).or_default().push(self.notes.len());
        self.note(en, ru);
    }

    fn skip(&mut self, part: TransferPart, place: impl std::fmt::Display, error: impl std::fmt::Display) {
        self.summary.skipped.entry(part).or_default().push(self.notes.len());
        let place = place.to_string();
        let error = error.to_string();
        if self.app.app_settings.language == crate::i18n::Language::Russian {
            self.notes.push(format!(
                "Пропущено: {} — {}; целевые данные сохранены",
                russian_place(&place),
                russian_reason(&error)
            ));
        } else {
            self.notes
                .push(format!("Skipped {place}: {error}; target content retained"));
        }
    }

    fn code(&mut self, code: u16) -> Result<u16> {
        let code = match code {
            0x7700..=0x77ff => 0x7700 + self.macro_slot(usize::from(code - 0x7700))? as u16,
            0x5700..=0x57ff => 0x5700 + self.dance_slot(usize::from(code - 0x5700))? as u16,
            0x7e00..=0x7eff => self.custom(code)?,
            _ => code,
        };
        // Layer numbers are stable, not independently remapped per profile.
        check_layer_keycode(code, self.bundle.keyboard.layers)
            .map_err(|_| anyhow::anyhow!("Unavailable target layer in {code:#06x}"))?;
        if (0x5000..0x5200).contains(&code) {
            anyhow::ensure!(
                usize::from((code >> 5) & 15) < self.bundle.keyboard.layers,
                "Unavailable layer-mod layer"
            );
        }
        anyhow::ensure!(
            code != UNSET,
            "UNSET is only valid as application inheritance"
        );
        if crate::keycode::qmk_magic_keycode_index(code).is_some() {
            anyhow::ensure!(
                crate::keycode::qmk_magic_keycode_supported(
                    self.app.keycode_picker.magic_keycodes,
                    code
                ),
                "Unsupported target QMK Magic action {code:#06x}"
            );
        }
        anyhow::ensure!(
            !matches!(code, 0x7c77 | 0x7c78),
            "TriLayer depends on device-specific layer settings"
        );
        if self.rynk
            || self.app.keycode_picker.supports_rmk_native_key_actions
            || self.app.current_device_is_likely_rmk()
        {
            crate::rynk::keycode::binding_action(KeyBinding::Vial(code))?;
        }
        Ok(code)
    }

    fn custom(&self, code: u16) -> Result<u16> {
        let source = self
            .source
            .data
            .source_layout
            .as_ref()
            .context("Custom keycode has no source symbolic identity")?;
        let index = usize::from(code - 0x7e00);
        let entry = source
            .custom_keycodes
            .iter()
            .find(|c| c.index == index)
            .context("Undeclared device-specific custom keycode")?;
        let candidates: Vec<_> = self
            .target_layout
            .custom_keycodes
            .iter()
            .enumerate()
            .filter(|(_, c)| c.name == entry.name)
            .collect();
        anyhow::ensure!(
            source
                .custom_keycodes
                .iter()
                .filter(|c| c.name == entry.name)
                .count()
                == 1,
            "Ambiguous source custom action {}",
            entry.name
        );
        let [(target, _)] = candidates.as_slice() else {
            bail!(
                "Custom action {} has no unique target equivalent",
                entry.name
            );
        };
        anyhow::ensure!(
            *target < 256,
            "Target custom action index exceeds wire width"
        );
        Ok(0x7e00 + *target as u16)
    }

    fn macro_slot(&mut self, source: usize) -> Result<usize> {
        match self
            .macro_map
            .get(source)
            .context("Missing source macro slot")?
            .clone()
        {
            Allocation::Ready(i) => return Ok(i),
            Allocation::Visiting => bail!("Cyclic macro/Tap Dance dependency at macro {source}"),
            Allocation::Failed(e) => bail!("{e}"),
            Allocation::Pending => {}
        }
        self.macro_map[source] = Allocation::Visiting;
        let result = self.allocate_macro(source);
        self.macro_map[source] = match &result {
            Ok(i) => Allocation::Ready(*i),
            Err(e) => Allocation::Failed(e.to_string()),
        };
        result
    }

    fn allocate_macro(&mut self, source: usize) -> Result<usize> {
        let bytes = self.source_macros[source].clone();
        anyhow::ensure!(
            !bytes.is_empty(),
            "Source macro {source} is empty, not transferable content"
        );
        let bytes = walk_macro(&bytes, |c| self.code(c))?;
        let view = self.app.action_admission_view(self.bundle.keyboard.layers, self.macros.len(), self.bundle.data.tap_dance.entries.len());
        crate::app::action_admission::check_macro_action_assignments(&view, &bytes, None).map_err(anyhow::Error::msg)?;
        if self.rynk {
            let (_, losses) = crate::rynk::macros::vial_macro_ops(&bytes);
            anyhow::ensure!(
                losses.is_empty(),
                "Macro {source} has no lossless Rynk representation: {losses:?}"
            );
        } else if !self.app.keycode_picker.supports_macro_ext_keycodes {
            walk_macro(&bytes, |code| {
                anyhow::ensure!(code < 256, "Target lacks extended macro keycodes");
                Ok(code)
            })?;
        }
        anyhow::ensure!(!self.rynk, "Rynk macro pool has no lossless cached baseline exposed to this planner; writing its Vial projection could replace opaque target macro ops");
        if let Some(i) = self.macros.iter().position(|old| old == &bytes) {
            return Ok(i);
        }
        anyhow::ensure!(
            self.dynamics_writable,
            "Existing RMK safety-mode apply skips dynamic resources"
        );
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(session) = self.app.hid_device.as_ref().and_then(|s| s.as_rynk()) {
            anyhow::ensure!(
                session.capabilities().macros_writable,
                "Target Rynk macros are read-only"
            );
        }
        let capacity = self
            .app
            .device_about_info
            .as_ref()
            .and_then(|i| i.macro_memory_bytes)
            .context("Target macro byte capacity is unconfirmed (slot count is not capacity)")?;
        let slot = (0..self.macros.len())
            .find(|&i| {
                self.macros[i].is_empty()
                    && !self.reserved.macros.contains(&i)
                    && !has_name(&self.bundle.data.macros.names, i)
                    && !has_name(&self.bundle.data.macros.descriptions, i)
            })
            .context("No unoccupied, unreferenced target macro slot")?;
        let mut candidate = self.macros.clone();
        candidate[slot] = bytes;
        let used =
            crate::keycode_picker::macro_storage_used(&candidate, candidate.len(), self.rynk);
        anyhow::ensure!(
            used <= usize::from(capacity),
            "Macro {source} would need {used} bytes, target has {capacity}"
        );
        self.macros = candidate;
        copy_string(
            &mut self.bundle.data.macros.names,
            slot,
            &self.source.data.macros.names,
            source,
        );
        copy_string(
            &mut self.bundle.data.macros.descriptions,
            slot,
            &self.source.data.macros.descriptions,
            source,
        );
        Ok(slot)
    }

    fn dance_slot(&mut self, source: usize) -> Result<usize> {
        match self
            .dance_map
            .get(source)
            .context("Missing source Tap Dance slot")?
            .clone()
        {
            Allocation::Ready(i) => return Ok(i),
            Allocation::Visiting => {
                bail!("Cyclic macro/Tap Dance dependency at Tap Dance {source}")
            }
            Allocation::Failed(e) => bail!("{e}"),
            Allocation::Pending => {}
        }
        self.dance_map[source] = Allocation::Visiting;
        let result = self.allocate_dance(source);
        self.dance_map[source] = match &result {
            Ok(i) => Allocation::Ready(*i),
            Err(e) => Allocation::Failed(e.to_string()),
        };
        result
    }

    fn allocate_dance(&mut self, source: usize) -> Result<usize> {
        let mut entry = self.source.data.tap_dance.entries[source].clone();
        anyhow::ensure!(
            !dance_empty(&entry, self.source.version)?,
            "Source Tap Dance {source} is empty, not transferable content"
        );
        for (code, native, rynk) in enttap_dance_fields(&mut entry) {
            let binding = entlayout_dynamic_binding(
                self.source.version,
                *code,
                native.as_deref(),
                *rynk,
                NativeTarget::AsWritten,
            )?;
            let binding = self.binding(binding, Place::TapDance)?;
            write_parts(binding, code, native, rynk)?;
        }
        for (i, old) in self.bundle.data.tap_dance.entries.iter().enumerate() {
            if same_dance(old, self.bundle.version, &entry, self.bundle.version)?
                && self.dance_slot_compatible(i, &entry, false)
            {
                return Ok(i);
            }
        }
        anyhow::ensure!(
            self.dynamics_writable,
            "Existing RMK safety-mode apply skips dynamic resources"
        );
        let slot = (0..self.bundle.data.tap_dance.entries.len())
            .find(|&i| {
                dance_empty(&self.bundle.data.tap_dance.entries[i], self.bundle.version)
                    .unwrap_or(false)
                    && !self.reserved.dances.contains(&i)
                    && !has_name(&self.bundle.data.tap_dance.names, i)
                    && self.dance_slot_compatible(i, &entry, true)
            })
            .context("No unoccupied, unreferenced target Tap Dance slot")?;
        self.bundle.data.tap_dance.entries[slot] = entry;
        copy_string(
            &mut self.bundle.data.tap_dance.names,
            slot,
            &self.source.data.tap_dance.names,
            source,
        );
        Ok(slot)
    }

    fn dance_slot_compatible(
        &self,
        index: usize,
        entry: &EntTapDanceEntry,
        require_empty: bool,
    ) -> bool {
        if !self.rynk {
            return true;
        }
        if !require_empty
            && self
                .dance_map
                .iter()
                .any(|a| matches!(a, Allocation::Ready(i) if *i == index))
        {
            return true; // Already certified or allocated by this plan.
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(session) = self.app.hid_device.as_ref().and_then(|s| s.as_rynk()) {
            let morses = session.morses(); // Cached snapshot only: never read_morses().
            if morses.len() != self.bundle.data.tap_dance.entries.len() {
                return false;
            }
            let Some(morse) = morses.get(index) else {
                return false;
            };
            if require_empty && (!morse.actions.is_empty() || morse.profile != Default::default()) {
                return false;
            }
            if !crate::rynk::dynamic::tap_dance_entry(morse).1.is_empty() {
                return false;
            }
            let Ok([on_tap, on_hold, on_double_tap, on_tap_hold]) =
                dance_bindings(entry, self.bundle.version)
            else {
                return false;
            };
            let entry = crate::keycode_picker::TapDanceEntry {
                on_tap,
                on_hold,
                on_double_tap,
                on_tap_hold,
                tapping_term: entry.tapping_term,
            };
            let max = usize::from(session.capabilities().max_patterns_per_key);
            let Ok(expected) =
                crate::rynk::dynamic::merge_tap_dance(&Default::default(), &entry, max)
            else {
                return false;
            };
            if !require_empty && *morse != expected {
                return false;
            }
            return crate::rynk::dynamic::merge_tap_dance(morse, &entry, max)
                .is_ok_and(|merged| merged == expected);
        }
        false
    }

    fn source_universal_id(&self, binding: KeyBinding) -> Option<u8> {
        let id = match binding {
            KeyBinding::Rmk(rmk_types::action::KeyAction::Single(
                rmk_types::action::Action::User(id),
            )) => id,
            KeyBinding::Rynk(rmk_types_rynk::action::KeyAction::Single(
                rmk_types_rynk::action::Action::User(id),
            )) => id,
            KeyBinding::Vial(code) if (0x7e00..=0x7eff).contains(&code) => {
                let entry = self
                    .source
                    .data
                    .source_layout
                    .as_ref()?
                    .custom_keycodes
                    .iter()
                    .find(|entry| entry.index == usize::from(code - 0x7e00))?;
                return crate::universal_symbols::qmk_user_id(&entry.name);
            }
            _ => return None,
        };
        crate::universal_symbols::user_id(rmk_types::action::KeyAction::Single(
            rmk_types::action::Action::User(id),
        ))
    }

    fn binding(&mut self, binding: KeyBinding, place: Place) -> Result<KeyBinding> {
        // Resolve meaning before generic native/custom conversion: a native
        // universal ID is not a QMK descriptor slot, even if labels look alike.
        let binding = if let Some(id) = self.source_universal_id(binding) {
            self.universal_binding(id)?
        } else {
            match binding {
                KeyBinding::Vial(code) => KeyBinding::Vial(self.code(code)?),
                KeyBinding::Rmk(action) => KeyBinding::Rmk(self.v1_key(action)?),
                KeyBinding::VialTapHold { tap, hold, profile } => KeyBinding::VialTapHold {
                    tap: self.v1_action(tap)?,
                    hold: self.v1_action(hold)?,
                    profile,
                },
                KeyBinding::Rynk(action) => KeyBinding::Rynk(self.rynk_key(action)?),
            }
        };
        let binding = if self.rynk {
            crate::rynk::keycode::rynk_board_binding(binding)
                .context("Native action conversion would lose profile/behavior")?
        } else {
            crate::rynk::keycode::vial_board_binding(
                binding,
                self.app.keycode_picker.supports_rmk_native_key_actions,
            )
            .context("Rynk action has no lossless Vial/native-v1 representation")?
        };
        if self.rynk {
            let action = crate::rynk::keycode::binding_action(binding)?;
            if matches!(place, Place::TapDance) {
                anyhow::ensure!(
                    matches!(
                        action,
                        rmk_types_rynk::action::KeyAction::No
                            | rmk_types_rynk::action::KeyAction::Single(_)
                    ),
                    "Rynk Tap Dance fields require No or Single actions"
                );
            }
            crate::rynk::keycode::check_magic_action(
                action,
                self.app.keycode_picker.magic_keycodes,
            )?;
        }
        let binding = if !self.rynk && matches!(place, Place::ComboTrigger) {
            KeyBinding::Vial(crate::rynk::dynamic::vial_combo_trigger(binding)?)
        } else if !self.rynk && matches!(place, Place::OverrideTrigger | Place::OverrideReplacement) {
            let entry = KeyOverrideEntry { trigger: binding, ..Default::default() };
            KeyBinding::Vial(crate::rynk::dynamic::vial_key_override(&entry)?.0)
        } else { binding };
        if !matches!(binding, KeyBinding::Vial(_)) && !self.rynk {
            let supported = match place {
                Place::Key => self.app.keycode_picker.supports_rmk_native_key_actions,
                Place::Combo => self.app.keycode_picker.supports_rmk_native_combo_output,
                Place::TapDance => {
                    self.app
                        .keycode_picker
                        .supports_rmk_native_tap_dance_actions
                }
                Place::Profile | Place::Encoder | Place::ComboTrigger | Place::OverrideTrigger | Place::OverrideReplacement => false,
            };
            anyhow::ensure!(
                supported,
                "Target does not support native actions in this control"
            );
            self.check_vial_native(binding)?;
            if matches!(place, Place::TapDance) {
                anyhow::ensure!(
                    matches!(
                        binding,
                        KeyBinding::Rmk(
                            rmk_types::action::KeyAction::No
                                | rmk_types::action::KeyAction::Single(_)
                        )
                    ),
                    "Vial Tap Dance fields cannot hold compound native actions"
                );
            }
        }
        if matches!(place, Place::Encoder) {
            anyhow::ensure!(
                self.rynk || matches!(binding, KeyBinding::Vial(_)),
                "Native encoder has no lossless target representation"
            );
        }
        let context = match place {
            Place::Key | Place::Profile => crate::keycode_picker::BindingTarget::Key,
            Place::Encoder => crate::keycode_picker::BindingTarget::Encoder,
            Place::Combo => crate::keycode_picker::BindingTarget::ComboOutput,
            Place::ComboTrigger => crate::keycode_picker::BindingTarget::ComboTrigger,
            Place::TapDance => crate::keycode_picker::BindingTarget::TapDance,
            Place::OverrideTrigger if binding.is_no() => crate::keycode_picker::BindingTarget::Key,
            Place::OverrideTrigger => crate::keycode_picker::BindingTarget::OverrideTrigger,
            Place::OverrideReplacement => crate::keycode_picker::BindingTarget::OverrideReplacement,
        };
        let layers = if matches!(place, Place::Profile) { crate::application_layouts::APPLICATION_LAYOUT_LAYER_COUNT } else { self.bundle.keyboard.layers };
        let view = self.app.action_admission_view(layers, self.macros.len(), self.bundle.data.tap_dance.entries.len());
        crate::app::action_admission::check_assignment_with_picker(&view, binding, None, context).map_err(anyhow::Error::msg)?;
        Ok(binding)
    }

    fn v1_key(
        &mut self,
        key: rmk_types::action::KeyAction,
    ) -> Result<rmk_types::action::KeyAction> {
        use rmk_types::action::KeyAction as K;
        Ok(match key {
            K::No | K::Transparent => key,
            K::Single(a) => K::Single(self.v1_action(a)?),
            K::Tap(a) => K::Tap(self.v1_action(a)?),
            K::TapHold(a, b, profile) => {
                K::TapHold(self.v1_action(a)?, self.v1_action(b)?, profile)
            }
            K::Morse(i) => K::Morse(self.dance_slot(usize::from(i))?.try_into()?),
            _ => bail!("Unknown native-v1 composite action"),
        })
    }
    fn rynk_key(
        &mut self,
        key: rmk_types_rynk::action::KeyAction,
    ) -> Result<rmk_types_rynk::action::KeyAction> {
        use rmk_types_rynk::action::KeyAction as K;
        Ok(match key {
            K::No | K::Transparent => key,
            K::Single(a) => K::Single(self.rynk_action(a)?),
            K::Tap(a) => K::Tap(self.rynk_action(a)?),
            K::TapHold(a, b, profile) => {
                anyhow::ensure!(profile == u8::MAX, "Rynk TapHold profile index {profile} is device-scoped; the document has no transferable profile table");
                K::TapHold(self.rynk_action(a)?, self.rynk_action(b)?, profile)
            }
            K::Morse(i) => K::Morse(self.dance_slot(usize::from(i))?.try_into()?),
            _ => bail!("Unknown Rynk composite action"),
        })
    }

    /// Check only cached codec capabilities. Profile-table matching requires
    /// readback which is forbidden in a preview, so resolved v2 timing is skipped
    /// unless it can be represented verbatim by a v1 target.
    fn check_vial_native(&self, binding: KeyBinding) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let vial = self
                .app
                .hid_device
                .as_ref()
                .and_then(|s| s.as_vial())
                .context("Target native codec capabilities are unconfirmed")?;
            let caps = (*vial
                .native_capabilities
                .lock()
                .map_err(|_| anyhow::anyhow!("Native capability lock is poisoned"))?)
            .context("Target native codec capabilities are unconfirmed")?;
            if caps.version == 2 {
                match binding {
                    KeyBinding::VialTapHold { .. } => bail!("Resolved Vial v2 TapHold needs an exact target profile-table match; no table read is allowed during preview"),
                    KeyBinding::Rmk(rmk_types::action::KeyAction::TapHold(_, _, profile)) => {
                        anyhow::ensure!(u32::from(profile) == 0 && caps.profile_resolution,
                            "Packed TapHold timing has no confirmed target profile-table match");
                        return Ok(()); // Explicit inherited-default profile, not a copied index.
                    }
                    _ => {}
                }
            }
            crate::vial_native::encode(binding, caps.version, |_, _, _| {
                bail!("Target profile-table match is unconfirmed")
            })?;
            Ok(())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = binding;
            bail!("Target native codec capabilities are unconfirmed")
        }
    }

    fn user(&self, id: u8) -> Result<u8> {
        let picker = &self.app.keycode_picker;
        if let Some(code) = crate::keycode::rmk_magic_keycode(id) {
            anyhow::ensure!(
                crate::keycode::qmk_magic_keycode_supported(picker.magic_keycodes, code),
                "Unsupported native QMK Magic action"
            );
            return Ok(id);
        }
        if crate::universal_symbols::label_for_user_id(id).is_some() {
            return match self.universal_binding(id)? {
                KeyBinding::Vial(code) => Ok(u8::try_from(code - 0x7e00)?),
                _ => Ok(id),
            };
        }
        Ok(u8::try_from(self.custom(0x7e00 + u16::from(id))? - 0x7e00)?)
    }

    fn universal_binding(&self, id: u8) -> Result<KeyBinding> {
        let picker = &self.app.keycode_picker;
        let native = match id {
            0x80..=0x84 | 0x90..=0xaf => picker.supports_universal_symbols,
            0xb0..=0xb3 => picker.supports_universal_russian_letters,
            0xb4 => picker.supports_universal_numero,
            0xb5..=0xb7 => picker.supports_extended_russian_letters,
            _ => false,
        };
        if native {
            return Ok(crate::universal_symbols::binding(id));
        }
        anyhow::ensure!(!self.rynk, "Target does not support this universal action");
        let candidates: Vec<_> = self
            .target_layout
            .custom_keycodes
            .iter()
            .enumerate()
            .filter(|(_, entry)| crate::universal_symbols::qmk_user_id(&entry.name) == Some(id))
            .map(|(index, _)| index)
            .collect();
        let [index] = candidates.as_slice() else {
            bail!("Universal action {id:#04x} has no unique target equivalent");
        };
        anyhow::ensure!(*index < 256, "Target universal action exceeds wire width");
        Ok(KeyBinding::Vial(0x7e00 + *index as u16))
    }

    fn import_resources(&mut self) {
        for i in 0..self.source_macros.len() {
            if !self.source_macros[i].is_empty() {
                match self.macro_slot(i) {
                    Ok(slot) => self.note(format!("Macro {i} → target slot {slot} (identical content reuses its existing slot)",),
                        format!("Макрос {i} → целевой слот {slot}; одинаковое содержимое использует существующий слот")),
                    Err(e) => self.skip(TransferPart::Macros, format!("macro {i}"), e),
                }
            }
        }
        for i in 0..self.source.data.tap_dance.entries.len() {
            if !dance_empty(&self.source.data.tap_dance.entries[i], self.source.version)
                .unwrap_or(false)
            {
                match self.dance_slot(i) {
                    Ok(slot) => self.note(format!("Tap Dance {i} → target slot {slot} (identical content reuses its existing slot)"),
                        format!("Tap Dance {i} → целевой слот {slot}; одинаковое содержимое использует существующий слот")),
                    Err(e) => self.skip(TransferPart::TapDance, format!("Tap Dance {i}"), e),
                }
            }
        }
        for i in 0..self.source.data.combos.entries.len() {
            let entry = self.source.data.combos.entries[i].clone();
            if entry.trigger_bindings().all(|binding| binding == KeyBinding::Vial(0))
                && entry.output == 0
                && entry.native_output.is_none()
                && entry.rynk_output.is_none()
            {
                continue;
            }
            if let Err(e) = self.combo(i, entry) {
                self.skip(TransferPart::Combos, format!("Combo {i}"), e);
            }
        }
        for i in 0..self.source.data.key_overrides.entries.len() {
            let entry = self.source.data.key_overrides.entries[i].clone();
            let model = match entkey_override_model(self.source.version, &entry, NativeTarget::AsWritten) {
                Ok(model) => model,
                Err(error) => { self.skip(TransferPart::KeyOverrides, format!("key override {i}"), error); continue; }
            };
            if model.trigger.is_no() && model.replacement.is_no() && model.native.is_none() {
                continue;
            }
            if let Err(e) = self.override_entry(i, entry) {
                self.skip(TransferPart::KeyOverrides, format!("key override {i}"), e);
            }
        }
        for i in 0..self.source.data.alt_repeat.entries.len() {
            let entry = self.source.data.alt_repeat.entries[i].clone();
            if entry.keycode == 0 && entry.alt_keycode == 0 {
                continue;
            }
            if let Err(e) = self.alt_repeat(i, entry) {
                self.skip(TransferPart::AltRepeat, format!("Alt Repeat {i}"), e);
            }
        }
    }

    fn combo(&mut self, source: usize, mut entry: EntComboEntry) -> Result<()> {
        // Cross-keyboard Rynk apply still preserves its complete dynamic pool.
        anyhow::ensure!(!self.rynk, "The portable Rynk writer retains existing Combo resources");
        anyhow::ensure!(entry.extra_keys.is_empty(), "Vial supports at most four Combo triggers");
        anyhow::ensure!(
            self.source.data.combos.term.is_none()
                || self.source.data.combos.term == self.bundle.data.combos.term,
            "Source/global Combo term differs; changing it would affect existing target Combos"
        );
        anyhow::ensure!(
            entry.layer.is_none() || self.rynk || self.app.supports_rmk_combo_layers,
            "Target lacks layer-specific Combos"
        );
        anyhow::ensure!(
            entry
                .layer
                .is_none_or(|l| usize::from(l) < self.bundle.keyboard.layers),
            "Missing Combo layer"
        );
        let mut keys = [0; 4];
        for (code, binding) in keys.iter_mut().zip(entry.trigger_bindings()) {
            *code = crate::rynk::dynamic::vial_combo_trigger(self.binding(binding, Place::ComboTrigger)?)?;
        }
        entry.keys = keys;
        entry.native_keys = None;
        let binding = entlayout_dynamic_binding(
            self.source.version,
            entry.output,
            entry.native_output.as_deref(),
            entry.rynk_output,
            NativeTarget::AsWritten,
        )?;
        let binding = self.binding(binding, Place::Combo)?;
        write_parts(
            binding,
            &mut entry.output,
            &mut entry.native_output,
            &mut entry.rynk_output,
        )?;
        for old in &self.bundle.data.combos.entries {
            if same_serialized(old, &entry)? {
                return Ok(());
            }
            let keys = |e: &EntComboEntry| {
                e.keys
                    .iter()
                    .copied()
                    .filter(|&c| c != 0)
                    .collect::<BTreeSet<_>>()
            };
            anyhow::ensure!(
                keys(old).is_empty() || keys(old) != keys(&entry),
                "Conflicting target Combo trigger"
            );
        }
        let slot = self
            .bundle
            .data
            .combos
            .entries
            .iter()
            .enumerate()
            .find(|(i, e)| {
                e.keys == [0; 4]
                    && e.native_keys.is_none()
                    && e.extra_keys.is_empty()
                    && e.output == 0
                    && e.native_output.is_none()
                    && e.rynk_output.is_none()
                    && !has_name(&self.bundle.data.combos.names, *i)
            })
            .map(|(i, _)| i)
            .context("No unoccupied target Combo slot")?;
        anyhow::ensure!(
            self.dynamics_writable,
            "Existing RMK safety-mode apply skips dynamic resources"
        );
        self.bundle.data.combos.entries[slot] = entry;
        copy_string(
            &mut self.bundle.data.combos.names,
            slot,
            &self.source.data.combos.names,
            source,
        );
        if let Some(&color) = self.source.data.combos.colors.get(source) {
            if self.bundle.data.combos.colors.len() <= slot {
                self.bundle.data.combos.colors.resize(slot + 1, 0);
            }
            self.bundle.data.combos.colors[slot] = color;
        }
        Ok(())
    }

    fn override_entry(&mut self, source: usize, mut entry: EntKeyOverrideEntry) -> Result<()> {
        let mut model = entkey_override_model(self.source.version, &entry, NativeTarget::AsWritten)?;
        // Opaque state cannot cross a native-library namespace. Canonical rules
        // can use the normal semantic action/resource mapper losslessly.
        if model.native.is_some() {
            let canonical = KeyOverrideEntry { native: None, ..model.clone() };
            anyhow::ensure!(crate::rynk::dynamic::identical_fork(
                &crate::rynk::dynamic::fork(&model)?, &crate::rynk::dynamic::fork(&canonical)?),
                "Native Fork state is not portable across libraries");
            model.native = None;
        }
        model.trigger = self.binding(model.trigger, Place::OverrideTrigger)?;
        model.replacement = self.binding(model.replacement, Place::OverrideReplacement)?;
        if !self.rynk { crate::rynk::dynamic::vial_key_override(&model)?; }
        entry = entkey_override_snapshot(&model)?;
        let layers = self.bundle.keyboard.layers.min(16);
        let mask = if layers == 16 {
            u16::MAX
        } else {
            (1u16 << layers) - 1
        };
        anyhow::ensure!(
            entry.layers == u16::MAX || entry.layers & !mask == 0,
            "Key override references missing layers"
        );
        // The target snapshot now retains complete Fork backing; occupancy is
        // checked through that owner, never through a projected zero word.
        for old in &self.bundle.data.key_overrides.entries {
            if same_serialized(old, &entry)? {
                return Ok(());
            }
            anyhow::ensure!(
                {
                    let old = entkey_override_model(self.bundle.version, old, NativeTarget::AsWritten)?;
                    old.trigger.is_no() || old.trigger != model.trigger
                },
                "Conflicting target key override trigger"
            );
        }
        let slot = self
            .bundle
            .data
            .key_overrides
            .entries
            .iter()
            .enumerate()
            .find(|(i, e)| {
                entkey_override_model(self.bundle.version, e, NativeTarget::AsWritten)
                    .is_ok_and(|entry| if self.rynk {
                        crate::rynk::dynamic::fork(&entry).is_ok_and(|fork|
                            crate::rynk::dynamic::identical_fork(&fork, &rmk_types_rynk::fork::Fork::empty()))
                    } else { entry.trigger.is_no() && entry.replacement.is_no() })
                    && !has_name(&self.bundle.data.key_overrides.names, *i)
            })
            .map(|(i, _)| i)
            .context("No unoccupied target key override slot")?;
        anyhow::ensure!(
            self.dynamics_writable || self.rynk,
            "Existing RMK safety-mode apply skips dynamic resources"
        );
        self.bundle.data.key_overrides.entries[slot] = entry;
        copy_string(
            &mut self.bundle.data.key_overrides.names,
            slot,
            &self.source.data.key_overrides.names,
            source,
        );
        Ok(())
    }

    fn alt_repeat(&mut self, source: usize, mut entry: EntAltRepeatEntry) -> Result<()> {
        entry.keycode = self.code(entry.keycode)?;
        entry.alt_keycode = self.code(entry.alt_keycode)?;
        self.app.check_action_assignment(entry.keycode.into(), None, crate::keycode_picker::BindingTarget::Key).map_err(anyhow::Error::msg)?;
        self.app.check_action_assignment(entry.alt_keycode.into(), None, crate::keycode_picker::BindingTarget::Key).map_err(anyhow::Error::msg)?;
        for old in &self.bundle.data.alt_repeat.entries {
            if same_serialized(old, &entry)? {
                return Ok(());
            }
            anyhow::ensure!(
                old.keycode == 0 || old.keycode != entry.keycode,
                "Conflicting target Alt Repeat trigger"
            );
        }
        let slot = self
            .bundle
            .data
            .alt_repeat
            .entries
            .iter()
            .enumerate()
            .find(|(i, e)| {
                e.keycode == 0
                    && e.alt_keycode == 0
                    && !has_name(&self.bundle.data.alt_repeat.names, *i)
            })
            .map(|(i, _)| i)
            .context("No unoccupied target Alt Repeat slot")?;
        anyhow::ensure!(
            self.dynamics_writable,
            "Existing RMK safety-mode apply skips dynamic resources"
        );
        self.bundle.data.alt_repeat.entries[slot] = entry;
        copy_string(
            &mut self.bundle.data.alt_repeat.names,
            slot,
            &self.source.data.alt_repeat.names,
            source,
        );
        Ok(())
    }

    fn import_keys(&mut self, mapping: &EntLayoutImportMapping) -> Result<()> {
        let layers = self.source.keyboard.layers.min(self.bundle.keyboard.layers);
        // Baseline snapshots can omit an all-empty optional native matrix.
        self.bundle
            .data
            .native_keymap
            .resize_with(self.bundle.keyboard.layers, || {
                vec![None; self.bundle.keyboard.keys]
            });
        self.bundle
            .data
            .rynk_keymap
            .resize_with(self.bundle.keyboard.layers, || {
                vec![None; self.bundle.keyboard.keys]
            });
        let mapped: BTreeSet<_> = mapping.key_mapping.iter().flatten().copied().collect();
        for l in 0..layers {
            // A geometry hole is None, not the target's previous assignment.
            // Clear native sidecars too, otherwise their old action wins over 0.
            for i in 0..self.bundle.keyboard.keys {
                if !mapped.contains(&i) {
                    write_parts(
                        KeyBinding::Vial(0),
                        &mut self.bundle.data.keymap[l][i],
                        &mut self.bundle.data.native_keymap[l][i],
                        &mut self.bundle.data.rynk_keymap[l][i],
                    )?;
                }
            }
            for (i, target) in mapping.key_mapping.iter().enumerate() {
                let Some(target) = *target else {
                    continue;
                };
                let source =
                    entlayout_native_key_action(self.source, l, i, NativeTarget::AsWritten)?
                        .unwrap_or(KeyBinding::Vial(self.source.data.keymap[l][i]));
                match self.binding(source, Place::Key) {
                    Ok(binding) => write_parts(
                        binding,
                        &mut self.bundle.data.keymap[l][target],
                        &mut self.bundle.data.native_keymap[l][target],
                        &mut self.bundle.data.rynk_keymap[l][target],
                    )?,
                    Err(e) => self.skip(TransferPart::Keys, format!("layer {l} key {i} → {target}"), e),
                }
            }
            for (i, target) in mapping.encoder_mapping.iter().enumerate() {
                let Some(target) = *target else {
                    continue;
                };
                let occupied_stack = self
                    .bundle
                    .application_layouts
                    .as_ref()
                    .and_then(|p| p.get(DEFAULT))
                    .and_then(|p| p.encoder_stacks.get(l))
                    .is_some_and(|s| !s.is_empty());
                let source_stack = self
                    .source
                    .application_layouts
                    .as_ref()
                    .and_then(|p| p.get(DEFAULT))
                    .and_then(|p| p.encoder_stacks.get(l))
                    .is_some_and(|s| !s.is_empty());
                if occupied_stack && !source_stack {
                    self.skip(TransferPart::Encoders, format!("layer {l} encoder turn {i} → {target}"),
                        "Existing Default encoder stack owns both turns; direct source turns cannot replace it without changing coupled behavior");
                    continue;
                }
                let Some(&code) = self
                    .source
                    .data
                    .encoder_keymap
                    .get(l)
                    .and_then(|v| v.get(i))
                else {
                    continue;
                };
                let source = native_profile_encoder_binding(self.source, l, i)
                    .unwrap_or(KeyBinding::Vial(code));
                match self.binding(source, Place::Encoder) {
                    Ok(binding) => {
                        // A native Rynk encoder is carried by Default.native_layers,
                        // not by the u16 encoder projection in the device section.
                        let native_geometry =
                            self.app.application_layout_target_geometry().filter(|g| {
                                self.rynk
                                    && g.native()
                                    && self
                                        .bundle
                                        .application_layouts
                                        .as_ref()
                                        .is_some_and(|p| p.contains_key(DEFAULT))
                            });
                        if let Some(geometry) = native_geometry {
                            let e = &self.target_layout.encoders[target];
                            let control = geometry
                                .encoder(e.encoder_idx, e.direction)
                                .context("Invalid target encoder control")?;
                            let default = self
                                .bundle
                                .application_layouts
                                .as_mut()
                                .and_then(|p| p.get_mut(DEFAULT))
                                .context("Missing target Default")?;
                            set_profile_binding(default, geometry, l, control, binding)?;
                            self.bundle.data.encoder_keymap[l][target] = default.layers[l][control];
                        } else {
                            // Ordinary documents have no native encoder field.
                            // Only an EXACT word representation can cross here.
                            let code = match binding {
                                KeyBinding::Vial(code) => Some(code),
                                KeyBinding::Rynk(action) => {
                                    crate::rynk::keycode::exact_vial_keycode(action)
                                }
                                _ => None,
                            };
                            if let Some(code) = code {
                                self.bundle.data.encoder_keymap[l][target] = code;
                            } else {
                                self.skip(TransferPart::Encoders, format!("layer {l} encoder turn {i} → {target}"),
                                    "Native encoder has no lossless target representation without a native Default document");
                            }
                        }
                    }
                    Err(e) => self.skip(TransferPart::Encoders, format!("layer {l} encoder turn {i} → {target}"), e),
                }
            }
            if let Some(name) = self.source.data.layer_names.get(l) {
                self.bundle.data.layer_names[l] = name.clone();
            }
        }
        Ok(())
    }

    fn import_settings(&mut self, include: bool) {
        if !include {
            if !self.source.data.portable_settings.is_empty() {
                self.note(
                    "Source portable settings were not selected; target settings retained",
                    "Перенос общих настроек не выбран; сохранены настройки целевого устройства",
                );
            }
            return;
        }
        let settings = self
            .source
            .data
            .portable_settings
            .iter()
            .filter(|s| {
                self.source
                    .data
                    .portable_settings
                    .iter()
                    .filter(|other| other.qsid == s.qsid)
                    .count()
                    == 1
            })
            .cloned()
            .collect::<Vec<_>>();
        let duplicates = self
            .source
            .data
            .portable_settings
            .iter()
            .filter(|s| {
                self.source
                    .data
                    .portable_settings
                    .iter()
                    .filter(|other| other.qsid == s.qsid)
                    .count()
                    != 1
            })
            .map(|s| s.qsid)
            .collect::<BTreeSet<_>>();
        for qsid in duplicates {
            self.loss(
                TransferPart::Settings, format!("Portable setting QSID {qsid} skipped: duplicate source register"),
                format!(
                    "Общая настройка QSID {qsid} пропущена: регистр повторяется в исходном файле"
                ),
            );
        }
        let plan = plan_entlayout_portable_settings_import(
            &settings,
            &self.bundle.data.portable_settings,
            &[],
        );
        if plan.report.unsupported > 0 || plan.report.incompatible > 0 {
            self.loss(TransferPart::Settings, format!("Portable settings skipped: {} unsupported, {} incompatible/invalid contracts", plan.report.unsupported, plan.report.incompatible),
                format!("Общие настройки пропущены: {} не поддерживаются, {} имеют несовместимое или некорректное описание", plan.report.unsupported, plan.report.incompatible));
        }
        for source in &settings {
            if !ent_portable_setting_is_valid(source)
                || !self
                    .bundle
                    .data
                    .portable_settings
                    .iter()
                    .any(|target| ent_portable_setting_contracts_match(source, target))
            {
                self.loss(TransferPart::Settings, format!("Portable setting QSID {} skipped: unsupported or incompatible target contract", source.qsid),
                    format!("Общая настройка QSID {} пропущена: целевой регистр не поддерживается или его описание несовместимо", source.qsid));
            }
        }
        for setting in plan.compatible {
            if let Some(target) = self
                .bundle
                .data
                .portable_settings
                .iter_mut()
                .find(|s| s.qsid == setting.qsid)
            {
                *target = setting;
            }
        }
        self.note("Only validated portable settings contracts are imported; RGB, layout options/visibility, pictograms and text expansion remain target-owned",
            "Переносятся только общие настройки с проверенным совместимым описанием; RGB, варианты и видимость раскладки, пиктограммы и автозамена остаются целевыми");
    }

    fn import_profiles(
        &mut self,
        mapping: &EntLayoutImportMapping,
        controls: Option<SourceControls>,
    ) -> Result<()> {
        let Some(geometry) = self
            .app
            .application_layout_target_geometry()
            .filter(|_| self.bundle.application_layouts.is_some())
        else {
            if let Some(source) = &self.source.application_layouts {
                for id in source.keys().filter(|id| id.as_str() != DEFAULT) {
                    self.loss(TransferPart::Profiles, format!("Skipped application profile {id}: target has no confirmed application-profile support"),
                        format!("Профиль приложения {id} пропущен: поддержка профилей на целевом устройстве не подтверждена"));
                }
            }
            return Ok(());
        };
        // Sync visible Default controls with the adapted physical map, resolving
        // target UNSET inheritance without touching matrix holes or native turns.
        let mut default = self
            .bundle
            .application_layouts
            .as_ref()
            .and_then(|p| p.get(DEFAULT))
            .cloned()
            .context("Target application library lacks Default")?;
        for l in 0..16.min(self.bundle.keyboard.layers) {
            for (i, key) in self.target_layout.keys.iter().enumerate() {
                let Some(control) = geometry.key(key.row, key.col) else {
                    continue;
                };
                let b = entlayout_native_key_action(&self.bundle, l, i, NativeTarget::AsWritten)?
                    .unwrap_or(KeyBinding::Vial(self.bundle.data.keymap[l][i]));
                set_profile_binding(&mut default, geometry, l, control, b)?;
            }
            for (i, e) in self.target_layout.encoders.iter().enumerate() {
                let Some(control) = geometry.encoder(e.encoder_idx, e.direction) else {
                    continue;
                };
                // Native turn actions have already been written into Default.
                let b = if geometry.native() {
                    default.native_layers[l][control]
                } else {
                    KeyBinding::Vial(self.bundle.data.encoder_keymap[l][i])
                };
                set_profile_binding(&mut default, geometry, l, control, b)?;
            }
            if let Some(name) = self.bundle.data.layer_names.get(l) {
                default.layer_names[l] = name.clone();
            }
        }
        if let Some(source_default) = self
            .source
            .application_layouts
            .as_ref()
            .and_then(|p| p.get(DEFAULT))
        {
            self.profile_stacks(source_default, &mut default, geometry, mapping, DEFAULT);
        }
        self.bundle
            .application_layouts
            .as_mut()
            .unwrap()
            .insert(DEFAULT.to_owned(), default.clone());
        let (Some(source_profiles), Some(source_controls)) =
            (&self.source.application_layouts, controls)
        else {
            return Ok(());
        };
        let source_geometry = self
            .source
            .data
            .source_layout
            .as_ref()
            .context("Missing validated source geometry")?;
        for (id, source) in source_profiles {
            if id == DEFAULT {
                continue;
            }
            if self
                .bundle
                .application_layouts
                .as_ref()
                .unwrap()
                .contains_key(id)
            {
                self.summary.profile_names.insert(source.name.clone());
                self.skip(
                    TransferPart::Profiles, format!("application profile {id}"),
                    "target profile ID already exists (no implicit overwrite)",
                );
                continue;
            }
            if self
                .bundle
                .application_layouts
                .as_ref()
                .unwrap()
                .iter()
                .any(|(id, p)| id.as_str() != DEFAULT && identities_conflict(source, p))
            {
                self.summary.profile_names.insert(source.name.clone());
                self.skip(
                    TransferPart::Profiles, format!("application profile {id}"),
                    "executable/window-title rule overlaps an existing or earlier imported rule",
                );
                continue;
            }
            let mut profile = source.clone();
            // New profile controls that do not map start from adapted Default,
            // never from zeros and never from the source's geometry.
            profile.layers = default.layers.clone();
            profile.native_layers = default.native_layers.clone();
            profile.native_library = if geometry.native() {
                self.app.application_layout_device_key()
            } else {
                None
            };
            profile.encoder_stacks = default.encoder_stacks.clone();
            profile.user_edit_revision = 0;
            for l in 0..16 {
                for (i, target) in mapping.key_mapping.iter().enumerate() {
                    let Some(target) = *target else {
                        continue;
                    };
                    let sk = &source_geometry.keys[i];
                    let Some(sc) = source_controls.key(sk.row, sk.col) else {
                        continue;
                    };
                    let tk = &self.target_layout.keys[target];
                    let Some(tc) = geometry.key(tk.row, tk.col) else {
                        continue;
                    };
                    self.profile_control(source, &mut profile, geometry, l, sc, tc, id)?;
                }
                for (i, target) in mapping.encoder_mapping.iter().enumerate() {
                    let Some(target) = *target else {
                        continue;
                    };
                    let se = &source_geometry.encoders[i];
                    let Some(sc) = source_controls.encoder(se.encoder_idx, se.direction) else {
                        continue;
                    };
                    let te = &self.target_layout.encoders[target];
                    let Some(tc) = geometry.encoder(te.encoder_idx, te.direction) else {
                        continue;
                    };
                    self.profile_control(source, &mut profile, geometry, l, sc, tc, id)?;
                }
            }
            self.profile_stacks(source, &mut profile, geometry, mapping, id);
            self.merge_category(&mut profile);
            self.bundle
                .application_layouts
                .as_mut()
                .unwrap()
                .insert(id.clone(), profile);
            self.note(format!("Application profile {id}: adapted to target controls; unmatched or skipped controls inherit adapted Default"),
                format!("Профиль приложения {id}: адаптирован к целевым элементам; несопоставленные и пропущенные элементы взяты из адаптированного Default"));
        }
        Ok(())
    }

    fn profile_control(
        &mut self,
        source: &ApplicationLayout,
        target: &mut ApplicationLayout,
        geometry: ApplicationLayoutGeometry,
        layer: usize,
        from: usize,
        to: usize,
        id: &str,
    ) -> Result<()> {
        let code = source.layers[layer][from];
        // Native Rynk layers are authoritative, even when their u16 projection
        // is zero or happens to equal the host's UNSET sentinel.
        if source.native_layers.is_empty() && code == UNSET {
            if !geometry.matrix() {
                target.layers[layer][to] = UNSET;
            }
            // Matrix profiles require complete occupied controls. Inheritance
            // is materialized from adapted Default, which seeded this profile.
            return Ok(());
        }
        let binding = if source.native_layers.is_empty() {
            KeyBinding::Vial(code)
        } else {
            source.native_layers[layer][from]
        };
        match self.binding(binding, Place::Profile) {
            Ok(b) => set_profile_binding(target, geometry, layer, to, b)?,
            Err(e) => self.skip(
                TransferPart::ProfileActions, format!("profile {id} layer {layer} control {from} → {to}"),
                e,
            ),
        }
        Ok(())
    }

    fn profile_stacks(
        &mut self,
        source: &ApplicationLayout,
        target: &mut ApplicationLayout,
        geometry: ApplicationLayoutGeometry,
        mapping: &EntLayoutImportMapping,
        id: &str,
    ) {
        if source.encoder_stacks.iter().all(Vec::is_empty)
            && (id == DEFAULT
                || target.encoder_stacks.iter().all(Vec::is_empty)
                || mapping.encoder_mapping.iter().all(Option::is_none))
        {
            return;
        }
        let Some(source_geometry) = self.source.data.source_layout.as_ref() else {
            return;
        };
        let turn = |direction| {
            source_geometry
                .encoders
                .iter()
                .position(|e| e.encoder_idx == 0 && e.direction == direction)
                .and_then(|i| mapping.encoder_mapping[i])
                .and_then(|i| self.target_layout.encoders.get(i))
        };
        let directions = match (turn(0), turn(1)) {
            (Some(a), Some(b))
                if geometry.presets()
                    && a.encoder_idx == 0
                    && b.encoder_idx == 0
                    && a.direction != b.direction =>
            {
                Some(a.direction)
            }
            _ => None,
        };
        let Some(ccw_direction) = directions else {
            self.skip(
                TransferPart::EncoderStacks, format!("encoder stacks in profile {id}"),
                "target/mapping cannot represent Macropad encoder stacks",
            );
            return;
        };
        for l in 0..16 {
            let mut stack = source.encoder_stacks[l].clone();
            let result = (|| -> Result<()> {
                for e in &mut stack {
                    e.counter_clockwise = self.code(e.counter_clockwise)?;
                    e.clockwise = self.code(e.clockwise)?;
                    if ccw_direction == 1 {
                        std::mem::swap(&mut e.counter_clockwise, &mut e.clockwise);
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => target.encoder_stacks[l] = stack,
                Err(e) => self.skip(TransferPart::EncoderStacks, format!("profile {id} layer {l} encoder stack"), e),
            }
        }
    }

    fn merge_category(&mut self, profile: &mut ApplicationLayout) {
        let Some(source_id) = profile.custom_category_id.clone() else {
            return;
        };
        let Some((_, name)) = self
            .source
            .application_categories
            .iter()
            .find(|(id, _)| id == &source_id)
        else {
            return;
        };
        if let Some((id, _)) = self
            .bundle
            .application_categories
            .iter()
            .find(|(_, n)| n.trim().eq_ignore_ascii_case(name.trim()))
        {
            profile.custom_category_id = Some(id.clone());
            return;
        }
        let mut id = source_id;
        if self
            .bundle
            .application_categories
            .iter()
            .any(|(old, _)| old == &id)
        {
            let mut i = 1;
            loop {
                id = format!("custom:transfer-{i}");
                if !self
                    .bundle
                    .application_categories
                    .iter()
                    .any(|(old, _)| old == &id)
                {
                    break;
                }
                i += 1;
            }
        }
        self.bundle
            .application_categories
            .push((id.clone(), name.clone()));
        profile.custom_category_id = Some(id);
    }
}

// Both action revisions have the same resource-bearing leaf variants. Explicit
// allow-listing prevents future opaque variants from escaping reference remap.
macro_rules! remap_action {
    ($self:ident, $action:ident, $ty:path) => {{
        use $ty as A;
        Ok(match $action {
            A::TriggerMacro(i) => A::TriggerMacro($self.macro_slot(usize::from(i))?.try_into()?),
            A::User(i) => A::User($self.user(i)?),
            A::LayerOn(l)
            | A::LayerOff(l)
            | A::LayerToggle(l)
            | A::DefaultLayer(l)
            | A::LayerToggleOnly(l)
            | A::OneShotLayer(l)
            | A::PersistentDefaultLayer(l)
            | A::LayerOnWithModifier(l, _) => {
                anyhow::ensure!(
                    usize::from(l) < $self.bundle.keyboard.layers,
                    "Unavailable native layer {l}"
                );
                $action
            }
            A::TriLayerLower | A::TriLayerUpper => {
                bail!("Native TriLayer depends on device-specific layer settings")
            }
            A::No
            | A::Key(_)
            | A::Modifier(_)
            | A::KeyWithModifier(_, _)
            | A::OneShotModifier(_)
            | A::OneShotKey(_)
            | A::Light(_)
            | A::KeyboardControl(_)
            | A::Special(_) => $action,
            _ => bail!("Unsupported/opaque native action variant"),
        })
    }};
}
impl Planner<'_> {
    fn v1_action(
        &mut self,
        action: rmk_types::action::Action,
    ) -> Result<rmk_types::action::Action> {
        remap_action!(self, action, rmk_types::action::Action)
    }
    fn rynk_action(
        &mut self,
        action: rmk_types_rynk::action::Action,
    ) -> Result<rmk_types_rynk::action::Action> {
        remap_action!(self, action, rmk_types_rynk::action::Action)
    }
}

fn write_parts(
    binding: KeyBinding,
    code: &mut u16,
    native: &mut Option<String>,
    rynk: &mut Option<rmk_types_rynk::action::KeyAction>,
) -> Result<()> {
    match binding {
        KeyBinding::Vial(c) => {
            *code = c;
            *native = None;
            *rynk = None;
        }
        KeyBinding::Rynk(a) => {
            *code = 0;
            *native = None;
            *rynk = Some(a);
        }
        binding => {
            let encoded = encode_native_binding(binding)
                .context("Native binding exceeds lossless document encoding")?;
            *code = 0;
            *native = Some(encoded);
            *rynk = None;
        }
    }
    Ok(())
}

fn set_profile_binding(
    p: &mut ApplicationLayout,
    geometry: ApplicationLayoutGeometry,
    layer: usize,
    control: usize,
    binding: KeyBinding,
) -> Result<()> {
    if geometry.native() {
        let action = crate::rynk::keycode::binding_action(binding)?;
        p.native_layers
            .get_mut(layer)
            .and_then(|l| l.get_mut(control))
            .context("Target native profile dimensions are incomplete")?
            .clone_from(&KeyBinding::Rynk(action));
        // u16 is only a compatibility projection; the full action above owns it.
        p.layers[layer][control] = crate::rynk::keycode::exact_vial_keycode(action).unwrap_or(0);
    } else {
        let KeyBinding::Vial(code) = binding else {
            bail!("Non-native profile cannot store native binding");
        };
        p.layers
            .get_mut(layer)
            .and_then(|l| l.get_mut(control))
            .context("Target profile dimensions are incomplete")?
            .clone_from(&code);
    }
    Ok(())
}

fn dance_bindings(e: &EntTapDanceEntry, version: u16) -> Result<[KeyBinding; 4]> {
    let mut e = e.clone();
    let mut out = [KeyBinding::Vial(0); 4];
    for (i, (code, native, rynk)) in enttap_dance_fields(&mut e).into_iter().enumerate() {
        out[i] = entlayout_dynamic_binding(
            version,
            *code,
            native.as_deref(),
            *rynk,
            NativeTarget::AsWritten,
        )?;
    }
    Ok(out)
}
fn dance_empty(e: &EntTapDanceEntry, version: u16) -> Result<bool> {
    Ok(dance_bindings(e, version)?.iter().all(|b| b.is_no()))
}
fn same_dance(a: &EntTapDanceEntry, av: u16, b: &EntTapDanceEntry, bv: u16) -> Result<bool> {
    Ok(a.tapping_term == b.tapping_term && dance_bindings(a, av)? == dance_bindings(b, bv)?)
}
fn same_serialized<T: Serialize>(a: &T, b: &T) -> Result<bool> {
    Ok(serde_json::to_value(a)? == serde_json::to_value(b)?)
}
fn has_name(names: &[String], index: usize) -> bool {
    names.get(index).is_some_and(|n| !n.trim().is_empty())
}
fn copy_string(target: &mut Vec<String>, index: usize, source: &[String], from: usize) {
    if target.len() <= index {
        target.resize(index + 1, String::new());
    }
    target[index] = source.get(from).cloned().unwrap_or_default();
}
fn identities_conflict(a: &ApplicationLayout, b: &ApplicationLayout) -> bool {
    let a_title = a.title_contains.trim().to_lowercase();
    let b_title = b.title_contains.trim().to_lowercase();
    // Include generic-vs-title-specific overlap, not just identical titles.
    (a_title.contains(&b_title) || b_title.contains(&a_title))
        && crate::application_layouts::application_identities_match(
            std::iter::once(a.executable.as_str())
                .chain(a.application_identities.iter().map(String::as_str)),
            std::iter::once(b.executable.as_str())
                .chain(b.application_identities.iter().map(String::as_str)),
        )
}

/// UI notes use the selected language; identifiers and numeric locations stay
/// verbatim. This is intentionally local to the planner, not a second catalog.
fn russian_place(place: &str) -> String {
    if let Some(id) = place.strip_prefix("application profile ") {
        return format!("профиль приложения {id}");
    }
    if let Some(id) = place.strip_prefix("encoder stacks in profile ") {
        return format!("стеки энкодера профиля {id}");
    }
    if let Some(id) = place.strip_prefix("macro ") {
        return format!("макрос {id}");
    }
    if let Some(id) = place.strip_prefix("key override ") {
        return format!("переопределение клавиш {id}");
    }
    if place.starts_with("layer ") {
        return place
            .replacen("layer ", "слой ", 1)
            .replacen(" key ", ", клавиша ", 1)
            .replacen(" encoder turn ", ", направление энкодера ", 1);
    }
    if let Some((id, location)) = place
        .strip_prefix("profile ")
        .and_then(|s| s.rsplit_once(" layer "))
    {
        return format!(
            "профиль {id}, слой {}",
            location.replacen(" control ", ", элемент ", 1).replacen(
                " encoder stack",
                ", стек энкодера",
                1
            )
        );
    }
    place.to_owned() // Tap Dance / Combo / Alt Repeat are the product names.
}

fn russian_reason(reason: &str) -> String {
    // Dynamic values (slot, profile index, packed size) are retained separately
    // without leaking an English-only sentence into ordinary preview copy.
    let translations = [
        ("Cyclic macro/Tap Dance", "Циклическая зависимость макросов или Tap Dance"),
        ("Existing Default encoder stack", "Существующий стек энкодера Default управляет обоими направлениями; прямые назначения исходного энкодера не заменяют его связанное поведение"),
        ("Missing source macro", "Отсутствует исходный слот макроса"),
        ("Missing source Tap Dance", "Отсутствует исходный слот Tap Dance"),
        ("is empty, not transferable content", "Пустой исходный слот не является переносимым содержимым"),
        ("No unoccupied, unreferenced target macro", "Нет свободного неиспользуемого слота макроса"),
        ("No unoccupied, unreferenced target Tap Dance", "Нет свободного неиспользуемого слота Tap Dance с совместимым нативным содержимым"),
        ("No unoccupied target Combo", "Нет свободного слота Combo"),
        ("No unoccupied target key override", "Нет свободного слота переопределения клавиш"),
        ("No unoccupied target Alt Repeat", "Нет свободного слота Alt Repeat"),
        ("macro byte capacity is unconfirmed", "Объём памяти макросов не подтверждён; число слотов не определяет доступный объём"),
        ("would need", "Недостаточно байтовой ёмкости памяти макросов"),
        ("no lossless Rynk representation", "Макрос нельзя преобразовать в Rynk без потери операций"),
        ("lacks extended macro keycodes", "Целевая прошивка не поддерживает расширенные коды макросов"),
        ("Opaque macro opcode", "Неизвестная операция макроса может содержать непереносимую ссылку"),
        ("Truncated macro", "Операция макроса обрезана"),
        ("terminator", "Операция макроса содержит недопустимый разделитель слотов"),
        ("Macro key operation", "Операция макроса не может содержать пустую клавишу"),
        ("Macro keycode has no lossless wire form", "Код операции макроса нельзя записать без потерь"),
        ("RMK safety-mode", "Текущий режим безопасности RMK пропускает запись общих динамических ресурсов"),
        ("Rynk macros are read-only", "Макросы целевого Rynk доступны только для чтения"),
        ("Rynk macro pool has no lossless", "Для пула макросов Rynk нет доступной планировщику полной нативной копии; запись проекции может стереть непредставимые операции целевых макросов"),
        ("Rynk Combo slot occupancy", "По проекции кодов триггера нельзя доказать, что нативный слот Combo Rynk свободен"),
        ("Rynk fork slot occupancy", "По переносимой проекции нельзя доказать, что нативный слот переопределения Rynk свободен"),
        ("Resolved Vial v2 TapHold", "Для полного профиля TapHold Vial v2 требуется точное совпадение в таблице целевой прошивки; предварительный просмотр не читает эту таблицу"),
        ("Packed TapHold timing", "Для полного тайминга TapHold не подтверждено точное совпадение в таблице профилей целевой прошивки"),
        ("Target profile-table match", "Совпадение в таблице целевых профилей не подтверждено"),
        ("native codec capabilities are unconfirmed", "Возможности целевого нативного кодека не подтверждены"),
        ("Native capability lock", "Состояние нативных возможностей временно недоступно"),
        ("Rynk TapHold profile index", "Индекс профиля TapHold Rynk привязан к устройству; файл не содержит переносимой таблицы профилей"),
        ("conversion would lose profile/behavior", "Преобразование нативного действия изменило бы профиль или поведение"),
        ("no lossless Vial/native-v1 representation", "Для действия Rynk нет представления Vial/native-v1 без потерь"),
        ("does not support native actions in this control", "Целевой элемент не поддерживает нативные действия"),
        ("Tap Dance fields", "Поле Tap Dance допускает только пустое или одиночное действие, а не составной TapHold"),
        ("Native encoder has no lossless", "Для нативного действия энкодера нет целевого представления без потерь"),
        ("Source/global Combo term differs", "Общий таймаут исходных Combo отличается; его изменение затронуло бы существующие целевые Combo"),
        ("lacks layer-specific Combos", "Целевая прошивка не поддерживает привязку Combo к слою"),
        ("Missing Combo layer", "На целевом устройстве отсутствует слой Combo"),
        ("Conflicting target Combo", "Существующий целевой Combo использует такой же триггер"),
        ("Conflicting target key override", "Существующее переопределение использует такой же триггер"),
        ("Conflicting target Alt Repeat", "Существующий Alt Repeat использует такой же триггер"),
        ("missing layers", "Переопределение ссылается на отсутствующие целевые слои"),
        ("Unavailable target layer", "Действие ссылается на отсутствующий целевой слой"),
        ("Unavailable layer-mod layer", "Для сочетания слоя с модификатором отсутствует целевой слой"),
        ("Unavailable native layer", "Нативное действие ссылается на отсутствующий целевой слой"),
        ("QMK Magic", "Целевая прошивка не поддерживает это действие QMK Magic"),
        ("Custom keycode has no source", "Для пользовательского кода не сохранено исходное символьное имя"),
        ("Undeclared device-specific custom", "У аппаратно-зависимого кода нет объявленного символьного имени"),
        ("Ambiguous source custom", "Исходное имя пользовательского действия неоднозначно"),
        ("Custom action", "У пользовательского действия нет однозначного целевого аналога"),
        ("wire width", "Индекс ресурса не помещается в формат целевой прошивки"),
        ("TriLayer depends", "TriLayer зависит от аппаратно-зависимых настроек слоёв"),
        ("target profile ID already exists", "Целевой профиль с таким ID уже существует; неявная перезапись запрещена"),
        ("executable/window-title rule overlaps", "Правило приложения и заголовка окна пересекается с существующим или ранее перенесённым правилом"),
        ("cannot represent Macropad encoder stacks", "Целевая геометрия или сопоставление не поддерживает такие стеки энкодера Macropad"),
        ("Unknown native", "Неизвестное составное нативное действие"),
        ("Unknown Rynk", "Неизвестное составное действие Rynk"),
        ("Unsupported/opaque native", "Неподдерживаемое нативное действие может содержать неизвестные ссылки"),
        ("UNSET", "Маркер наследования допустим только внутри профиля приложения"),
        ("has no RMK action", "Целевая прошивка RMK не поддерживает этот код клавиши"),
        ("quick-tap bits", "Целевой нативный кодек v1 не может сохранить полные quick-tap биты профиля v2"),
        ("unsupported by Vial v2", "Нативный кодек Vial v2 не поддерживает это действие управления клавиатурой"),
    ];
    let translated = translations
        .iter()
        .find_map(|&(needle, ru)| reason.contains(needle).then_some(ru));
    let Some(translated) = translated else {
        return format!("Нет подтверждённого преобразования без потерь: {reason}");
    };
    let numbers = reason
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '(' | ')' | '[' | ']')))
        .filter(|w| !w.is_empty() && (w.starts_with("0x") || w.chars().all(|c| c.is_ascii_digit())))
        .collect::<Vec<_>>();
    if numbers.is_empty() {
        translated.to_owned()
    } else {
        format!("{translated} [{}]", numbers.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> EntropyApp {
        let mut app = super::super::tests::module_app();
        app.layer_names = vec!["Base".into()];
        app.layout.as_mut().unwrap().encoder_layers.truncate(1);
        app
    }
    fn subset(mut source: EntLayoutFile, count: usize) -> EntLayoutFile {
        source.keyboard.keys = count;
        source
            .data
            .source_layout
            .as_mut()
            .unwrap()
            .keys
            .truncate(count);
        for l in &mut source.data.keymap {
            l.truncate(count);
        }
        for l in &mut source.data.native_keymap {
            l.truncate(count);
        }
        for l in &mut source.data.rynk_keymap {
            l.truncate(count);
        }
        source.data.layer_names.truncate(source.keyboard.layers);
        source
    }
    fn mapping(source: &EntLayoutFile, keys: Vec<Option<usize>>) -> EntLayoutImportMapping {
        EntLayoutImportMapping {
            exact_layout: false,
            key_mapping: keys,
            encoder_mapping: vec![None; bundle_source_encoder_count(source)],
        }
    }
    #[test]
    fn phenom_universal_native_to_qmk_transfer_uses_appended_slots() {
        use rmk_types::action::{Action, KeyAction};
        let definition: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/phenom-universal-symbols-test1.json")).unwrap();
        let mut target = fixture();
        let custom = KeyboardLayout::from_vial_json(&definition).unwrap().custom_keycodes;
        target.keycode_picker.action_firmware = crate::action_support::FirmwareFamily::Qmk;
        target.keycode_picker.custom_keycodes = custom.iter().enumerate()
            .map(|(i,k)| (k.name.clone(),k.label.clone(),k.title.clone(),0x7e00+i as u16)).collect();
        target.layout.as_mut().unwrap().custom_keycodes = custom;
        let mut source_app = fixture();
        source_app.keycode_picker.supports_rmk_native_key_actions = true;
        source_app.keycode_picker.supports_universal_symbols = true;
        let ids = [0x94, 0x9b, 0x9c, 0xa3, 0xa4, 0xa5, 0xa6, 0xae, 0xaf];
        for (i,id) in ids.into_iter().enumerate() {
            source_app.layout.as_mut().unwrap().layers[0][i] = KeyBinding::Rmk(KeyAction::Single(Action::User(id)));
        }
        let source = subset(source_app.entlayout_snapshot().unwrap(), 9);
        let prepared = target.prepare_cross_keyboard_import(&source, &mapping(&source,(0..9).map(Some).collect()), false).unwrap();
        assert_eq!(&prepared.bundle.data.keymap[0][..9], &(0x7e4c..0x7e55).collect::<Vec<_>>());
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let stored = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
        let peer = stored.clone();
        recorder.respond_by(move |r| {
            if r[0] != 4 && r[0] != 5 { return None; }
            let mut keys = peer.lock().unwrap();
            let address = (r[1], r[2], r[3]);
            let mut reply = *r;
            if r[0] == 5 { keys.insert(address, [r[4], r[5]]); }
            reply[4..6].copy_from_slice(keys.get(&address).unwrap_or(&[0,0]));
            Some(Ok(reply))
        });
        target.hid_device = Some(hid.into());
        let applied = target.apply_entlayout(&prepared.bundle).unwrap();
        assert!(applied.0.lines.is_empty(), "{:?}", applied.0);
        for (i, code) in (0x7e4c..0x7e55).enumerate() {
            assert_eq!(target.layout.as_ref().unwrap().layers[0][i], KeyBinding::Vial(code));
            assert!(recorder.requests().iter().any(|r| r[0] == 0x05 && r[4..6] == code.to_be_bytes()));
        }
    }

    #[test]
    fn planner_clears_unmatched_target_keys_without_hid_reads_or_mutation() {
        let mut target = fixture();
        target.layout.as_mut().unwrap().layers[0].fill(KeyBinding::Vial(9));
        let mut source = subset(target.entlayout_snapshot().unwrap(), 3);
        source.data.keymap[0] = vec![4, 5, 6];
        source.data.source_layout = None; // Old files need explicit manual mapping.
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        target.hid_device = Some(hid.into());
        let before = serde_json::to_value(target.entlayout_snapshot().unwrap()).unwrap();
        let result = target
            .prepare_cross_keyboard_import(
                &source,
                &mapping(&source, vec![Some(1), None, Some(0)]),
                false,
            )
            .unwrap();
        assert_eq!(&result.bundle.data.keymap[0][..3], &[6, 4, 0]);
        let after = serde_json::to_value(target.entlayout_snapshot().unwrap()).unwrap();
        // Timestamps are snapshot metadata, not application mutations.
        let mut before = before;
        let mut after = after;
        before.as_object_mut().unwrap().remove("created_at");
        after.as_object_mut().unwrap().remove("created_at");
        assert_eq!(before, after);
        assert!(recorder.requests().is_empty());
    }
    #[test]
    fn macro_merge_reserves_empty_referenced_target_slots_and_checks_bytes() {
        let mut target = fixture();
        target.keycode_picker.macro_count = 3;
        target.keycode_picker.supports_macro = true;
        target.keycode_picker.macro_texts = vec![b"occupied".to_vec(), Vec::new(), Vec::new()];
        target.device_about_info = Some(DeviceAboutInfo {
            macro_memory_bytes: Some(64),
            ..Default::default()
        });
        target
            .deferred_device_load
            .set_section_status(DeferredLoadSection::Macros, DeferredLoadStatus::Loaded);
        target.layout.as_mut().unwrap().layers[0][0] = KeyBinding::Vial(0x7701);
        target.layout.as_mut().unwrap().layers[0][1] = KeyBinding::Vial(9);
        let mut source = subset(target.entlayout_snapshot().unwrap(), 1);
        source.data.keymap[0][0] = 0x7700;
        source.data.macros.bytecode_base64 = vec![BASE64_STANDARD.encode(b"copy")];
        let map = mapping(&source, vec![Some(1)]);
        let result = target
            .prepare_cross_keyboard_import(&source, &map, false)
            .unwrap();
        let bytes = entmacro_bytecode(&result.bundle.data.macros).unwrap();
        assert_eq!(
            bytes,
            vec![b"occupied".to_vec(), Vec::new(), b"copy".to_vec()]
        );
        assert_eq!(&result.bundle.data.keymap[0][..2], &[0, 0x7702]);
        target
            .device_about_info
            .as_mut()
            .unwrap()
            .macro_memory_bytes = Some(12);
        let result = target
            .prepare_cross_keyboard_import(&source, &map, false)
            .unwrap();
        assert_eq!(result.bundle.data.keymap[0][1], 9);
        assert_eq!(
            entmacro_bytecode(&result.bundle.data.macros).unwrap(),
            target.keycode_picker.macro_texts
        );
        assert!(result
            .notes
            .iter()
            .any(|n| n.contains("bytes") || n.contains("байт")));
    }
    #[test]
    fn malformed_native_dimensions_fail_before_normalization() {
        let target = fixture();
        let mut source = target.entlayout_snapshot().unwrap();
        source.data.native_keymap = vec![vec![None]];
        assert!(validate_transfer_source(&source).is_err());
    }
    #[test]
    fn macro_references_are_remapped_without_reinterpreting_text() {
        let input = [b'A', 1, 5, 0x77, 0xff, 1, 4, 201, 1];
        assert_eq!(
            walk_macro(&input, |c| Ok(if c == 0x7700 { 0x7703 } else { c })).unwrap(),
            [b'A', 1, 5, 3, 0x77, 1, 4, 201, 1]
        );
    }
    #[test]
    fn opaque_or_truncated_macros_cannot_hide_dependencies() {
        for bytes in [&[1, 8][..], &[1, 5, 1][..], &[b'A', 0, b'B'][..]] {
            assert!(walk_macro(bytes, Ok).is_err());
        }
    }
    #[test]
    fn reservation_keeps_recursive_native_resources_and_profiles_distinct() {
        use rmk_types::action::{Action, KeyAction};
        let mut reserved = Reserved::default();
        reserved.binding(KeyBinding::Rmk(KeyAction::TapHold(
            Action::TriggerMacro(7),
            Action::LayerOn(3),
            Default::default(),
        )));
        reserved.binding(KeyBinding::Rmk(KeyAction::Morse(4)));
        assert_eq!(reserved.macros, BTreeSet::from([7]));
        assert_eq!(reserved.dances, BTreeSet::from([4]));
    }
}
