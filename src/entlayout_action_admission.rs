//! Import-only admission. Export/backup validation must remain lossless and
//! must not ask whether a previously stored action could be authored today.
use super::*;
use crate::app::action_admission::{check_assignment_with_picker, check_macro_action_assignments};
use crate::keyboard::KeyBinding;
use crate::keycode_picker::BindingTarget;

pub(super) fn imported_key_binding(
    bundle: &EntLayoutFile,
    layer: usize,
    index: usize,
    layout: &KeyboardLayout,
    limits: EntLayoutKeycodeImportLimits,
    target: NativeTarget,
    native_actions: bool,
    previous: Option<KeyBinding>,
) -> Result<KeyBinding> {
    let code = *bundle
        .data
        .keymap
        .get(layer)
        .and_then(|codes| codes.get(index))
        .context("Missing imported key")?;
    let native = entlayout_native_key_action(bundle, layer, index, target)?;
    let raw = native.unwrap_or(KeyBinding::Vial(code));
    if previous == Some(raw) {
        return Ok(raw);
    }
    match native {
        Some(binding) => Ok(binding),
        None => try_map_entlayout_key_binding(code, bundle, index, layout, limits, target, native_actions)
            .with_context(|| format!("Action assignment refused: cannot map layer {layer} key {index}; nothing was written")),
    }
}

pub(super) fn imported_encoder_binding(
    bundle: &EntLayoutFile,
    layer: usize,
    index: usize,
    layout: &KeyboardLayout,
    limits: EntLayoutKeycodeImportLimits,
    previous: Option<KeyBinding>,
) -> Result<KeyBinding> {
    let code = *bundle
        .data
        .encoder_keymap
        .get(layer)
        .and_then(|codes| codes.get(index))
        .context("Missing imported encoder")?;
    let native = native_profile_encoder_binding(bundle, layer, index);
    let raw = native.unwrap_or(KeyBinding::Vial(code));
    if previous == Some(raw) {
        return Ok(raw);
    }
    match native {
        Some(binding) => Ok(binding),
        None => try_map_entlayout_keycode(code, bundle, layout, limits).map(Into::into)
            .with_context(|| format!("Action assignment refused: cannot map layer {layer} encoder {index}; nothing was written")),
    }
}

struct ImportedBinding {
    source: (usize, usize),
    destination: (usize, usize),
    binding: KeyBinding,
    previous: Option<KeyBinding>,
    target: BindingTarget,
}

impl EntropyApp {
    fn visit_import_bindings(
        &self,
        bundle: &EntLayoutFile,
        mapping: &EntLayoutImportMapping,
        mut visit: impl FnMut(ImportedBinding) -> Result<()>,
    ) -> Result<()> {
        let layout = self
            .layout
            .as_ref()
            .context("No connected layout for action admission")?;
        let limits = self.entlayout_keycode_import_limits();
        let target = self.entlayout_native_target();
        let native_actions =
            self.keycode_picker.supports_rmk_native_key_actions || self.entlayout_target_is_rynk();
        for (layer, codes) in bundle.data.keymap.iter().enumerate() {
            let Some(target_layer) = map_layer_index(layer, self.layer_count) else {
                continue;
            };
            for (index, &_code) in codes.iter().enumerate() {
                let Some(destination) = mapping.key_mapping.get(index).copied().flatten() else {
                    continue;
                };
                let old = layout
                    .keys
                    .get(destination)
                    .map(|_| layout.get_key_binding(target_layer, destination));
                let binding =
                    imported_key_binding(bundle, layer, index, layout, limits, target, native_actions, old)?;
                visit(ImportedBinding {
                    source: (layer, index),
                    destination: (target_layer, destination),
                    binding,
                    previous: old,
                    target: BindingTarget::Key,
                })?;
            }
        }
        for (layer, codes) in bundle.data.encoder_keymap.iter().enumerate() {
            let Some(target_layer) = map_layer_index(layer, self.layer_count) else {
                continue;
            };
            for (index, &_code) in codes.iter().enumerate() {
                let Some(destination) = mapping.encoder_mapping.get(index).copied().flatten() else {
                    continue;
                };
                let old = layout
                    .encoders
                    .get(destination)
                    .map(|_| layout.get_encoder_binding(target_layer, destination));
                let binding = imported_encoder_binding(bundle, layer, index, layout, limits, old)?;
                visit(ImportedBinding {
                    source: (layer, index),
                    destination: (target_layer, destination),
                    binding,
                    previous: old,
                    target: BindingTarget::Encoder,
                })?;
            }
        }
        Ok(())
    }

    // Match snapshot semantics. Only Default inherits the current physical
    // layout when its host profile is absent or a control is still unset.
    fn previous_import_profile(&self, id: &str, layout: &KeyboardLayout)
        -> Option<std::borrow::Cow<'_, crate::application_layouts::ApplicationLayout>>
    {
        use crate::application_layouts::{DEFAULT_APPLICATION_LAYOUT_ID, DeviceApplicationLayouts};
        use std::borrow::Cow;
        let previous = self.application_layout_settings().and_then(|s| s.layouts.get(id));
        if id != DEFAULT_APPLICATION_LAYOUT_ID || self.entlayout_target_is_rynk() {
            return previous.map(Cow::Borrowed);
        }
        let layers = Self::base_application_layers(layout);
        let mut profile = match previous {
            Some(profile) => profile.clone(),
            None => {
                let mut default = DeviceApplicationLayouts::default().layouts.remove(id)?;
                default.layers = layers.to_vec();
                return Some(Cow::Owned(default));
            }
        };
        for (row, base) in profile.layers.iter_mut().zip(layers) {
            for (cell, inherited) in row.iter_mut().zip(base) {
                if *cell == crate::application_layouts::APPLICATION_LAYOUT_UNSET_KEYCODE {
                    *cell = inherited;
                }
            }
        }
        Some(Cow::Owned(profile))
    }

    pub(super) fn preflight_entlayout_action_assignments(
        &self,
        bundle: &EntLayoutFile,
        mapping: &EntLayoutImportMapping,
    ) -> Result<()> {
        let layout = self
            .layout
            .as_ref()
            .context("No connected layout for action admission")?;
        let target = self.entlayout_native_target();
        // Reported counts are capacities, not occupied entries. Filling empty
        // slots never authorizes growing beyond the current firmware's pools.
        let limits = self.entlayout_keycode_import_limits();
        let macros = limits.macro_count;
        let dances = limits.tap_dance_count;
        let view = self.action_admission_view(limits.layer_count, macros, dances);
        let check = |binding, previous, context, place: String| {
            check_assignment_with_picker(&view, binding, previous, context)
                .map_err(|reason| anyhow::anyhow!("{place}: {reason}"))
        };
        let mapped_code = |code| {
            try_map_entlayout_keycode(code, bundle, layout, limits).with_context(|| {
                format!(
                    "Action assignment refused: cannot map imported keycode {code:#06x}; nothing was written"
                )
            })
        };

        self.visit_import_bindings(bundle, mapping, |entry| {
            let (layer, destination) = entry.destination;
            let kind = if matches!(entry.target, BindingTarget::Encoder) {
                "encoder"
            } else {
                "key"
            };
            check(
                entry.binding,
                entry.previous,
                entry.target,
                format!("Layer {layer}, {kind} {destination}"),
            )
        })?;
        for (index, entry) in bundle
            .data
            .combos
            .entries
            .iter()
            .enumerate()
            .take(self.combo_entries.len())
        {
            let old = &self.combo_entries[index];
            // The portable Rynk writer retains the entire target Combo pool.
            #[cfg(not(target_arch = "wasm32"))]
            if target == NativeTarget::Rynk && self.portable_import_active() {
                break;
            }
            // Use the writer's remapping before checking the exact proposed bindings.
            let Some(remapped) = remap_entcombo_entry(entry, bundle, layout, limits) else {
                // Unsupported layer scopes are deliberately skipped by the writer.
                if entry.layer.is_some_and(|layer| usize::from(layer) >= layout.layers.len()) {
                    continue;
                }
                bail!("Combo {index}: cannot map an imported trigger or output; nothing was written");
            };
            let proposed = remapped.model(bundle.version, target)?;
            for (field, binding) in proposed.trigger_bindings().enumerate() {
                let previous = old.trigger_bindings().nth(field);
                check(
                    binding,
                    previous,
                    BindingTarget::ComboTrigger,
                    format!("Combo {index}, trigger {field}"),
                )?;
            }
            check(
                proposed.output,
                Some(old.output),
                BindingTarget::ComboOutput,
                format!("Combo {index}, output"),
            )?;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(device) = self.hid_device.as_ref() {
                let changes = (old.keys != proposed.keys || old.extra_keys != proposed.extra_keys || old.output != proposed.output,
                    old.layer != proposed.layer);
                if (changes.0 || changes.1) && proposed.layer.is_some()
                    && !(self.supports_rmk_combo_layers || target == NativeTarget::Rynk) {
                    bail!("target firmware does not support layer-specific Combos");
                }
                if changes.0 && proposed.output.is_vial_native() && !self.keycode_picker.supports_rmk_native_combo_output {
                    bail!("target firmware does not support native RMK Combo outputs");
                }
                device.preflight_combo_entry(index.try_into().context("Too many Combos")?, &proposed, changes.0, changes.1)?;
            }
        }
        for (index, entry) in bundle.data.tap_dance.entries.iter().enumerate() {
            let old = self
                .keycode_picker
                .tap_dance_entries
                .get(index)
                .map(|entry| {
                    [
                        entry.on_tap,
                        entry.on_hold,
                        entry.on_double_tap,
                        entry.on_tap_hold,
                    ]
                });
            for (field, (code, native, rynk)) in [
                (entry.on_tap, &entry.native_on_tap, entry.rynk_on_tap),
                (entry.on_hold, &entry.native_on_hold, entry.rynk_on_hold),
                (
                    entry.on_double_tap,
                    &entry.native_on_double_tap,
                    entry.rynk_on_double_tap,
                ),
                (
                    entry.on_tap_hold,
                    &entry.native_on_tap_hold,
                    entry.rynk_on_tap_hold,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let previous = old.map(|fields| fields[field]);
                let native =
                    entlayout_native_binding(bundle.version, native.as_deref(), rynk, target)?;
                let raw = native.unwrap_or(KeyBinding::Vial(code));
                let binding = if previous == Some(raw) {
                    raw
                } else {
                    match native {
                        Some(binding) => binding,
                        None => mapped_code(code)?.into(),
                    }
                };
                check(
                    binding,
                    previous,
                    BindingTarget::TapDance,
                    format!("Tap Dance {index}, field {field}"),
                )?;
            }
        }
        for (index, entry) in bundle
            .data
            .key_overrides
            .entries
            .iter()
            .enumerate()
            .take(self.key_override_entries.len())
        {
            let old = &self.key_override_entries[index];
            let mapped = remap_entkey_override_entry(entry, bundle, layout, limits)
                .context("Key Override dependency mapping failed")?;
            let model = entkey_override_model(bundle.version, &mapped, target)?;
            if let Some(device) = self.hid_device.as_ref() {
                device.preflight_key_override(index as u8, &model)?;
            }
            for (binding, previous, context) in [
                (model.trigger, old.trigger, if model.trigger.is_no() { BindingTarget::Key } else { BindingTarget::OverrideTrigger }),
                (model.replacement, old.replacement, BindingTarget::OverrideReplacement),
            ] {
                check(binding, Some(previous), context, format!("Key Override {index}"))?;
            }
            // Check the effective negative branch, including pass-through
            // retargeting when the trigger changed, at this same destination.
            if model.native.is_some() && self.entlayout_target_is_rynk() {
                let config = crate::rynk::dynamic::fork(&model)?;
                let previous = crate::rynk::dynamic::fork(old).ok()
                    .map(|config| crate::rynk::keycode::key_binding(config.negative_output));
                check(crate::rynk::keycode::key_binding(config.negative_output), previous, BindingTarget::OverrideReplacement,
                    format!("Key Override {index}, negative output"))?;
            }
        }
        for (index, entry) in bundle
            .data
            .alt_repeat
            .entries
            .iter()
            .enumerate()
            .take(self.alt_repeat_entries.len())
        {
            let old = &self.alt_repeat_entries[index];
            for (code, previous, context) in [
                (entry.keycode, old.keycode, BindingTarget::AltRepeatTrigger),
                (entry.alt_keycode, old.alt_keycode, BindingTarget::AltRepeatOutput),
            ] {
                let code = if code == previous {
                    code
                } else {
                    mapped_code(code)?
                };
                check(
                    code.into(),
                    Some(previous.into()),
                    context,
                    format!("Alt Repeat {index}"),
                )?;
            }
        }
        for (index, bytes) in entmacro_bytecode(&bundle.data.macros)?.iter().enumerate() {
            let previous = self.keycode_picker.macro_texts.get(index).map(Vec::as_slice);
            if view.action_capabilities().uses_qmk_ruen_macro_slots() {
                let codec = view.macro_capabilities();
                let old_steps = previous.map(crate::keycode_picker::decode_macro_actions).unwrap_or_default();
                for (step, action) in crate::keycode_picker::decode_macro_actions(bytes).into_iter().enumerate() {
                    // A legacy numeric slot must not turn a different board's
                    // action (or a native RMK alias) into a QMK symbol by accident.
                    let crate::keycode_picker::MacroAction::Tap(code) = action else { continue };
                    if old_steps.get(step) == Some(&action) || !codec.supports_qmk_direct_symbol(code) {
                        continue;
                    }
                    let source = bundle.data.source_layout.as_ref().and_then(|source| {
                        source.custom_keycodes.iter().find(|entry| entry.index == usize::from(code - 0x7E00))
                    });
                    let target = view.custom_keycodes.iter().find(|(_, _, _, slot)| *slot == code);
                    anyhow::ensure!(source.zip(target).is_some_and(|(source, (name, _, _, _))| &source.name == name),
                        "Macro {index}, step {step}: QMK Universal Symbol descriptor does not match the target; nothing was written");
                }
            }
            check_macro_action_assignments(
                &view,
                bytes,
                previous,
            )
            .map_err(|reason| anyhow::anyhow!("Macro {index}: {reason}"))?;
        }
        if let Some(profiles) = &bundle.application_layouts {
            let profile_view = self.action_admission_view(
                crate::application_layouts::APPLICATION_LAYOUT_LAYER_COUNT,
                macros,
                dances,
            );
            for (id, source) in profiles {
                let previous = self.previous_import_profile(id, layout);
                self.check_application_profile_assignments(source, previous.as_deref(), &profile_view)
                    .map_err(|reason| anyhow::anyhow!("Application profile {id}: {reason}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl EntropyApp {
    // Work only on the owned import document. A declined preview drops it,
    // and a retry recomputes the list against the live destination.
    pub(super) fn review_transparent_replacements(
        &self,
        bundle: &mut EntLayoutFile,
        accepted: Option<&str>,
    ) -> Result<()> {
        use crate::application_layouts::{APPLICATION_LAYOUT_LAYER_COUNT, APPLICATION_LAYOUT_UNSET_KEYCODE};
        let mapping = self.entlayout_import_mapping(bundle)?;
        let limits = self.entlayout_keycode_import_limits();
        let view = self.action_admission_view(limits.layer_count, limits.macro_count, limits.tap_dance_count);
        let lang = self.app_settings.language;
        let tr = |key| crate::i18n::tr_catalog(lang, key);
        let direction = |d| {
            if d == 0 {
                tr("entlayout.turn_left")
            } else {
                tr("entlayout.turn_right")
            }
        };
        let mut rows = Vec::new();
        let mut cleared = Vec::new();
        let replacement = |picker: &KeycodePicker, binding, old, target| {
            let KeyBinding::Vial(code) = binding else {
                return None;
            };
            if code <= 1 || old == Some(binding) || picker.binding_support(binding, target).is_supported() {
                return None;
            }
            // Unknown codes and native actions remain subject to strict admission.
            let action = crate::keycode::find_keycode(code)?;
            Some(format!("{} ({code})", action.name))
        };
        // Only mirror a repair when both source representations carried the
        // same action. An independently authored Default is allowed to differ.
        let mut repaired_controls = std::collections::BTreeSet::new();
        let mut edits = Vec::new();
        let layout = self.layout.as_ref().context("No connected layout")?;
        self.visit_import_bindings(bundle, &mapping, |entry| {
            let Some(action) = replacement(&view, entry.binding, entry.previous, entry.target) else {
                return Ok(());
            };
            let (mapped, dest) = entry.destination;
            let encoder = matches!(entry.target, BindingTarget::Encoder);
            let place = if encoder {
                let e = layout.encoders.get(dest).context("Missing target encoder")?;
                format!(
                    "{} {} {}",
                    tr("entlayout.encoder_slot"),
                    e.encoder_idx,
                    direction(e.direction)
                )
            } else {
                format!("{} {dest}", tr("entlayout.key_slot"))
            };
            rows.push(format!(
                "{} {mapped}, {place} — {action}",
                tr("entlayout.layer_slot")
            ));
            if bundle.application_layouts.is_some() {
                let control = if encoder {
                    Self::application_control_for_encoder(layout, dest)
                } else {
                    Self::application_control_for_key(layout, dest)
                };
                if let Some(control) = control {
                    repaired_controls.insert((mapped, control, entry.binding.vial_keycode()));
                }
            }
            edits.push((encoder, entry.source));
            Ok(())
        })?;
        for (encoder, (layer, index)) in edits {
            let layers = if encoder {
                &mut bundle.data.encoder_keymap
            } else {
                &mut bundle.data.keymap
            };
            layers[layer][index] = 1;
        }

        if let Some(profiles) = &mut bundle.application_layouts {
            let view = self.action_admission_view(
                APPLICATION_LAYOUT_LAYER_COUNT,
                limits.macro_count,
                limits.tap_dance_count,
            );
            let geometry = self.application_layout_target_geometry();
            for (id, profile) in profiles {
                let baseline = self.previous_import_profile(id, layout);
                let previous = baseline.as_deref();
                // The report parser gives newlines and tabs structural meaning.
                let title = format!("{} [{id}]", profile.name).replace(char::is_control, " ");
                for layer in 0..profile.layers.len() {
                    for control in 0..profile.layers[layer].len() {
                        let binding = profile
                            .binding(layer, control)
                            .context("Incomplete application profile")?;
                        if binding == KeyBinding::Vial(APPLICATION_LAYOUT_UNSET_KEYCODE) {
                            continue;
                        }
                        let old = if id == crate::application_layouts::DEFAULT_APPLICATION_LAYOUT_ID
                            && repaired_controls.contains(&(layer, control, binding.vial_keycode()))
                        {
                            None
                        } else {
                            previous.and_then(|p| p.binding(layer, control))
                        };
                        let target = self.application_control_binding_target(control);
                        let Some(action) = replacement(&view, binding, old, target) else {
                            continue;
                        };
                        let encoder = geometry.and_then(|g| {
                            (0..g.encoders()).find_map(|i| {
                                (0..2).find(|&d| g.encoder(i, d) == Some(control)).map(|d| (i, d))
                            })
                        });
                        let place = match encoder {
                            Some((i, d)) => format!("{} {i} {}", tr("entlayout.encoder_slot"), direction(d)),
                            None => match geometry.and_then(|g| {
                                // Layout alternatives can share a control. Only
                                // name a physical key when it is unambiguous.
                                let mut indices = layout.keys.iter().enumerate().filter_map(|(i, key)| {
                                    (g.key(key.row, key.col) == Some(control)).then_some(i)
                                });
                                let index = indices.next()?;
                                indices.next().is_none().then_some(index)
                            }) {
                                Some(index) => format!("{} {index}", tr("entlayout.key_slot")),
                                None => format!("{} {control}", tr("entlayout.control_slot")),
                            },
                        };
                        rows.push(format!(
                            "{title} · {} {layer}, {place} — {action}",
                            tr("entlayout.layer_slot")
                        ));
                        anyhow::ensure!(
                            profile.set_keycode(layer, control, 1),
                            "Cannot replace profile binding"
                        );
                    }
                }
                let mut changed = false;
                for (layer, stack) in profile.encoder_stacks.iter_mut().enumerate() {
                    for (slot, action) in stack.iter_mut().enumerate() {
                        let old = previous
                            .and_then(|p| p.encoder_stacks.get(layer))
                            .and_then(|s| s.get(slot));
                        for (d, code, before) in [
                            (0, &mut action.counter_clockwise, old.map(|a| a.counter_clockwise)),
                            (1, &mut action.clockwise, old.map(|a| a.clockwise)),
                        ] {
                            if *code == APPLICATION_LAYOUT_UNSET_KEYCODE {
                                continue;
                            }
                            if let Some(name) = replacement(
                                &view,
                                (*code).into(),
                                before.map(Into::into),
                                BindingTarget::Encoder,
                            ) {
                                cleared.push(format!(
                                    "{title} · {} {layer}, {} {slot} {} — {name}",
                                    tr("entlayout.layer_slot"),
                                    tr("entlayout.stack_slot"),
                                    direction(d)
                                ));
                                // Stack slots have no fall-through. Match set_encoder_stack.
                                *code = 0;
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    profile.bump_revision();
                }
            }
        }
        if !rows.is_empty() || !cleared.is_empty() {
            self.validate_entlayout_file(bundle)?;
            self.preflight_entlayout_action_assignments(bundle, &mapping)?;
            let mut message = tr("entlayout.transparent_hint").to_owned();
            if !rows.is_empty() {
                message.push('\n');
                message.push_str(tr("entlayout.transparent_detail"));
            }
            for (heading, items) in [("entlayout.transparent_list", rows), ("entlayout.clear_stack_list", cleared)] {
                if !items.is_empty() {
                    message.push_str(&format!("\n\n{}:\n{}", tr(heading), items.join("\n")));
                }
            }
            if accepted != Some(message.as_str()) {
                return Err(crate::rynk::entlayout::EntLayoutLossesNeedConsent { message }.into());
            }
        }
        Ok(())
    }
}
