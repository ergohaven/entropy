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

impl EntropyApp {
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
        let native_actions =
            self.keycode_picker.supports_rmk_native_key_actions || self.entlayout_target_is_rynk();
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
            try_map_entlayout_keycode(code, bundle, layout, limits)
            .with_context(|| format!("Action assignment refused: cannot map imported keycode {code:#06x}; nothing was written"))
        };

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
                let binding = imported_key_binding(
                    bundle,
                    layer,
                    index,
                    layout,
                    limits,
                    target,
                    native_actions,
                    old,
                )?;
                check(
                    binding,
                    old,
                    BindingTarget::Key,
                    format!("Layer {target_layer}, key {destination}"),
                )?;
            }
        }
        for (layer, codes) in bundle.data.encoder_keymap.iter().enumerate() {
            let Some(target_layer) = map_layer_index(layer, self.layer_count) else {
                continue;
            };
            for (index, &_code) in codes.iter().enumerate() {
                let Some(destination) = mapping.encoder_mapping.get(index).copied().flatten()
                else {
                    continue;
                };
                let old = layout
                    .encoders
                    .get(destination)
                    .map(|_| layout.get_encoder_binding(target_layer, destination));
                let binding = imported_encoder_binding(bundle, layer, index, layout, limits, old)?;
                check(
                    binding,
                    old,
                    BindingTarget::Encoder,
                    format!("Layer {target_layer}, encoder {destination}"),
                )?;
            }
        }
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
            let settings = self.application_layout_settings();
            for (id, source) in profiles {
                let previous = settings.and_then(|settings| settings.layouts.get(id));
                self.check_application_profile_assignments(source, previous, &profile_view)
                    .map_err(|reason| anyhow::anyhow!("Application profile {id}: {reason}"))?;
            }
        }
        Ok(())
    }
}
