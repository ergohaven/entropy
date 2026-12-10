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
            for (field, &code) in entry.keys.iter().enumerate() {
                let code = if code == old.keys[field] {
                    code
                } else {
                    mapped_code(code)?
                };
                check(
                    code.into(),
                    Some(old.keys[field].into()),
                    BindingTarget::ComboTrigger,
                    format!("Combo {index}, trigger {field}"),
                )?;
            }
            let native = entlayout_native_binding(
                bundle.version,
                entry.native_output.as_deref(),
                entry.rynk_output,
                target,
            )?;
            let raw = native.unwrap_or(KeyBinding::Vial(entry.output));
            let binding = if raw == old.output {
                raw
            } else {
                match native {
                    Some(binding) => binding,
                    None => mapped_code(entry.output)?.into(),
                }
            };
            check(
                binding,
                Some(old.output),
                BindingTarget::ComboOutput,
                format!("Combo {index}, output"),
            )?;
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
            for (code, previous) in [
                (entry.keycode, old.keycode),
                (entry.alt_keycode, old.alt_keycode),
            ] {
                let code = if code == previous {
                    code
                } else {
                    mapped_code(code)?
                };
                check(
                    code.into(),
                    Some(previous.into()),
                    BindingTarget::Key,
                    format!("Alt Repeat {index}"),
                )?;
            }
        }
        for (index, bytes) in entmacro_bytecode(&bundle.data.macros)?.iter().enumerate() {
            check_macro_action_assignments(
                &view,
                bytes,
                self.keycode_picker
                    .macro_texts
                    .get(index)
                    .map(Vec::as_slice),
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
