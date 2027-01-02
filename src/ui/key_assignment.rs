use super::*;

impl EntropyApp {
    pub(super) fn apply_picker_results(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.hid_user_action_busy() {
            return;
        }

        if let Some(binding) = self.keycode_picker.result.take() {
            // Alt Repeat has only ordinary-keycode fields; never project a
            // native binding to its display word when authoring this target.
            if self.alt_repeat_pick_target.is_some() && !matches!(binding, crate::keyboard::KeyBinding::Vial(_)) {
                self.status_msg = "Action assignment refused: Alt Repeat requires an ordinary keycode".into();
                return;
            }
            let Some(binding) = self.board_binding(binding) else {
                self.status_msg = self.board_refusal();
                return;
            };
            let kc_value = binding.vial_keycode();
            // Guard specialized authorship before undo, draft mutation or SET.
            let specialized = if let Some((index, field)) = self.combo_pick_target {
                self.combo_entries.get(index).map(|entry| match field {
                    ComboPickField::Trigger(key) => (Some(entry.keys[key]), crate::keycode_picker::BindingTarget::ComboTrigger),
                    ComboPickField::Output => (Some(entry.output), crate::keycode_picker::BindingTarget::ComboOutput),
                })
            } else if let Some(field) = self.key_override_pick_target {
                let index = self.selected_key_override.min(self.key_override_entries.len().saturating_sub(1));
                self.key_override_entries.get(index).map(|entry| match field {
                    KeyOverridePickField::Trigger => (Some(entry.trigger.into()), crate::keycode_picker::BindingTarget::OverrideTrigger),
                    KeyOverridePickField::Replacement => (Some(entry.replacement.into()), crate::keycode_picker::BindingTarget::OverrideReplacement),
                })
            } else if let Some(field) = self.alt_repeat_pick_target {
                let index = self.selected_alt_repeat.min(self.alt_repeat_entries.len().saturating_sub(1));
                self.alt_repeat_entries.get(index).map(|entry| (Some(match field {
                    AltRepeatPickField::LastKey => entry.keycode,
                    AltRepeatPickField::AltKey => entry.alt_keycode,
                }.into()), field.binding_target()))
            } else { None };
            let proposed_override = if let Some(field) = self.key_override_pick_target {
                let index = self.selected_key_override.min(self.key_override_entries.len().saturating_sub(1));
                if let Some(entry) = self.key_override_entries.get(index) {
                    let mut proposed = entry.clone();
                    Self::initialize_key_override_entry(&mut proposed);
                    if self.hid_device.as_ref().is_some_and(|device| device.is_rynk()) && proposed.native.is_none() {
                        match crate::rynk::dynamic::fork(entry) {
                            Ok(source) => proposed.native = Some(source),
                            Err(error) => { self.status_msg = format!("Action assignment refused: {error}"); return; }
                        }
                    }
                    match field {
                        KeyOverridePickField::Trigger => proposed.trigger = binding,
                        KeyOverridePickField::Replacement => proposed.replacement = binding,
                    }
                    Self::normalize_key_override_entry(&mut proposed);
                    if let Some(device) = self.hid_device.as_ref() {
                        if let Err(error) = device.preflight_key_override(index as u8, &proposed) {
                            self.status_msg = format!("Action assignment refused: {error}");
                            return;
                        }
                    }
                    Some((index, proposed))
                } else { None }
            } else { None };
            if let Some((previous, target)) = specialized {
                if !self.admit_action_assignment(binding, previous, target) { return; }
            } else if let Some((layer, index)) = self.selected_encoder {
                let previous = self.application_layout_current_encoder_binding(index)
                    .or_else(|| self.layout.as_ref().map(|layout| layout.get_encoder_binding(layer, index)));
                if !self.admit_action_assignment(binding, previous, crate::keycode_picker::BindingTarget::Encoder) { return; }
                if !matches!(binding, crate::keyboard::KeyBinding::Vial(_)) && !self.application_layout_editor_active {
                    self.status_msg = "Action assignment refused: native encoder actions require an application profile".into();
                    return;
                }
            } else if let Some((layer, index)) = self.selected_key {
                let previous = self.application_layout_current_key_binding(index)
                    .or_else(|| self.layout.as_ref().map(|layout| layout.get_key_binding(layer, index)));
                if !self.admit_action_assignment(binding, previous, crate::keycode_picker::BindingTarget::Key) { return; }
            }
            if let Some((combo_idx, field)) = self.combo_pick_target.take() {
                if let Some(previous) = self.combo_entries.get(combo_idx) {
                    let mut combo = previous.clone();
                    match field {
                        ComboPickField::Trigger(key_idx) => {
                            combo.keys[key_idx] = if self.rynk_board_connected() {
                                binding
                            } else {
                                match crate::rynk::dynamic::vial_combo_trigger(binding) {
                                    Ok(code) => code.into(),
                                    Err(error) => { self.status_msg = format!("Action assignment refused: {error}"); return; }
                                }
                            };
                        }
                        ComboPickField::Output => {
                            combo.output = match binding {
                                crate::keyboard::KeyBinding::Vial(value) => {
                                    crate::keyboard::KeyBinding::Vial(
                                        crate::keycode::normalize_output_symbol_keycode(value),
                                    )
                                }
                                crate::keyboard::KeyBinding::Rmk(_)
                                | crate::keyboard::KeyBinding::VialTapHold { .. }
                                | crate::keyboard::KeyBinding::Rynk(_) => binding,
                            };
                        }
                    }
                    if &combo != previous {
                        self.push_combo_undo();
                        self.combo_entries[combo_idx] = combo;
                        self.mark_combo_dirty();
                    }
                }
            } else if self.key_override_pick_target.take().is_some() {
                if let Some((idx, proposed)) = proposed_override {
                    self.push_key_override_undo();
                    self.key_override_entries[idx] = proposed;
                    self.write_key_override(idx);
                }
            } else if let Some(field) = self.alt_repeat_pick_target.take() {
                let idx = self
                    .selected_alt_repeat
                    .min(self.alt_repeat_entries.len().saturating_sub(1));
                if self.alt_repeat_entries.get(idx).is_some_and(|entry| match field {
                    AltRepeatPickField::LastKey => entry.keycode != kc_value,
                    AltRepeatPickField::AltKey => entry.alt_keycode != kc_value,
                }) {
                    self.push_alt_repeat_undo();
                    let entry = &mut self.alt_repeat_entries[idx];
                    match field {
                        AltRepeatPickField::LastKey => entry.keycode = kc_value,
                        AltRepeatPickField::AltKey => entry.alt_keycode = kc_value,
                    }
                    self.write_alt_repeat_entry(idx);
                }
            } else if let Some((layer, encoder_visual_idx)) = self.selected_encoder {
                #[cfg(not(target_arch = "wasm32"))]
                if self.application_layout_editor_active {
                    if self.assign_application_layout_encoder_binding(encoder_visual_idx, binding).is_none() {
                        self.assign_encoder_keycode(ctx, layer, encoder_visual_idx, kc_value);
                    }
                } else if !self.assign_encoder_keycode(ctx, layer, encoder_visual_idx, kc_value) {
                    self.keycode_picker.result = Some(binding);
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if let Some(layout) = &mut self.layout {
                    layout.set_encoder_keycode(layer, encoder_visual_idx, kc_value);
                }
                if is_alt_repeat_keycode(kc_value) {
                    self.open_alt_repeat_window_compact();
                }
            } else if let Some((layer, ki)) = self.selected_key {
                #[cfg(not(target_arch = "wasm32"))]
                if self.application_layout_editor_active {
                    if self.assign_application_layout_binding(ki, binding).is_none() {
                        self.assign_key_binding(ctx, layer, ki, binding);
                    }
                } else if !self.assign_key_binding(ctx, layer, ki, binding) {
                    self.keycode_picker.result = Some(binding);
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if let Some(layout) = &mut self.layout {
                    layout.set_key_binding(layer, ki, binding);
                }
                if is_alt_repeat_keycode(kc_value) {
                    self.open_alt_repeat_window_compact();
                }
            }
            self.selected_key = None;
            self.selected_encoder = None;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn assign_encoder_keycode(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        encoder_visual_idx: usize,
        kc_value: u16,
    ) -> bool {
        if let Some(assigned) = self.assign_application_layout_encoder(encoder_visual_idx, kc_value)
        {
            return assigned;
        }
        self.assign_encoder_keycode_with_mode(ctx, layer, encoder_visual_idx, kc_value, false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assign_encoder_keycode_with_mode(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        encoder_visual_idx: usize,
        kc_value: u16,
        is_undo: bool,
    ) -> bool {
        if self.qmk_settings_write_busy() {
            self.status_msg =
                crate::i18n::tr_catalog(self.app_settings.language, "settings_write.busy")
                    .to_owned();
            return false;
        }
        let encoder = match self
            .layout
            .as_ref()
            .and_then(|l| l.encoders.get(encoder_visual_idx))
        {
            Some(e) => e.clone(),
            None => return true,
        };
        let old_kc = self
            .layout
            .as_ref()
            .map(|l| l.get_encoder_keycode(layer, encoder_visual_idx))
            .unwrap_or(0);

        if !is_undo && !self.admit_action_assignment(kc_value.into(), Some(old_kc.into()), crate::keycode_picker::BindingTarget::Encoder) {
            return true;
        }
        let operation = super::vial_hid_task::VialHidOperation::EncoderWrite {
            layer,
            encoder_visual_index: encoder_visual_idx,
            encoder_index: encoder.encoder_idx,
            direction: encoder.direction,
            old_keycode: old_kc,
            keycode: kc_value,
            is_undo,
        };
        match self.start_vial_hid_operation(ctx, operation) {
            super::vial_hid_task::VialHidTaskStart::Started => {
                if let Some(layout) = &mut self.layout {
                    layout.set_encoder_keycode(layer, encoder_visual_idx, kc_value);
                }
                self.status_msg = "Saving…".into();
                true
            }
            super::vial_hid_task::VialHidTaskStart::Busy => false,
            super::vial_hid_task::VialHidTaskStart::NoDevice => {
                if !is_undo {
                    self.undo_stack.push(UndoAction::Encoder {
                        layer,
                        encoder_visual_idx,
                        old_kc,
                    });
                }
                if let Some(layout) = &mut self.layout {
                    layout.set_encoder_keycode(layer, encoder_visual_idx, kc_value);
                }
                self.status_msg =
                    "Read-only: encoder changed locally, firmware write disabled for this device"
                        .into();
                true
            }
        }
    }

    pub(super) fn open_picker_for_target(
        &mut self,
        key_target: Option<usize>,
        encoder_target: Option<usize>,
    ) {
        self.selected_key = key_target.map(|ki| (self.selected_layer, ki));
        self.selected_encoder = encoder_target.map(|ei| (self.selected_layer, ei));
        // Keep the session's last selected tab. KeycodePicker starts on Basic
        // for each app launch; the target's current binding must not override it.
        self.keycode_picker
            .open_full_key_picker(self.keycode_picker.selected_tab);
        self.keycode_picker
            .set_assignment_target(if key_target.is_some() {
                crate::keycode_picker::BindingTarget::Key
            } else {
                crate::keycode_picker::BindingTarget::Encoder
            });
        self.keycode_picker.set_native_endpoint_permission(key_target.is_some()
                || (self.rynk_board_connected() && self.application_layout_editor_active && encoder_target.is_some()));
        self.keycode_picker.layer_names = if self.application_layout_editor_active {
            self.application_layout_editor_layer_names()
        } else {
            self.layer_names.clone()
        };
    }

    /// Whether the editor holds a Rynk board's layout. Asked of the layout,
    /// not the session, which a write takes away while it runs.
    pub(super) fn rynk_board_connected(&self) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|layout| layout.firmware == FirmwareProtocol::Rynk)
    }

    /// `binding` as the connected board takes it: on a Rynk board the native
    /// v1 actions the picker builds become Rynk ones, on a Vial board the Rynk
    /// actions another board's layer brought become keycodes or native v1.
    /// `None` when that would change the action, and the target stays as it
    /// is; `board_refusal` says why.
    pub(super) fn board_binding(
        &self,
        binding: crate::keyboard::KeyBinding,
    ) -> Option<crate::keyboard::KeyBinding> {
        if self.rynk_board_connected() {
            crate::rynk::keycode::rynk_board_binding(binding)
        } else {
            crate::rynk::keycode::vial_board_binding(
                binding,
                self.keycode_picker.supports_rmk_native_key_actions,
            )
        }
    }

    pub(super) fn board_refusal(&self) -> String {
        let key = if self.rynk_board_connected() {
            "rynk_import.not_on_rynk"
        } else {
            "rynk_import.not_on_vial"
        };
        crate::i18n::tr_catalog(self.app_settings.language, key).into()
    }

    pub(super) fn handle_secondary_target(
        &mut self,
        ctx: &egui::Context,
        ctrl_held: bool,
        binding: crate::keyboard::KeyBinding,
        key_target: Option<usize>,
        encoder_target: Option<usize>,
    ) {
        let kc = binding.vial_keycode();
        let native_tap_hold_base = match binding {
            crate::keyboard::KeyBinding::Rmk(action) => {
                crate::rmk_native::rmk_macro_tap_hold_parts(action).map(|(_, base)| base)
            }
            crate::keyboard::KeyBinding::VialTapHold { hold, .. } => {
                crate::rmk_native::tap_hold_retarget_base(hold)
            }
            crate::keyboard::KeyBinding::Rynk(action) => {
                crate::rynk::native_v1::v1_label_action(action)
                    .and_then(crate::rmk_native::rmk_macro_tap_hold_parts)
                    .map(|(_, base)| base)
            }
            _ => None,
        };
        if let Some(base) = native_tap_hold_base {
            if ctrl_held && base & 0xF000 != 0x4000 {
                if let Some(ki) = key_target {
                    self.drop_queued_middle_click_assignment(self.selected_layer, ki);
                    self.pending_handed_swap = Some((
                        self.selected_layer,
                        ki,
                        crate::rmk_native::toggle_handed_vial_binding(binding),
                    ));
                }
            } else {
                self.open_picker_for_target(key_target, encoder_target);
                self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey { base, original: Some(binding) });
            }
            self.secondary_click_handled = true;
            return;
        }
        // A Rynk mod-tap without a keycode reads through its v1 label.
        let native = match binding {
            crate::keyboard::KeyBinding::Rmk(action) => Some(action),
            crate::keyboard::KeyBinding::Rynk(action) => {
                crate::rynk::native_v1::v1_label_action(action)
            }
            crate::keyboard::KeyBinding::Vial(_)
            | crate::keyboard::KeyBinding::VialTapHold { .. } => None,
        };
        if let Some(action) = native {
            if let Some(parts) = crate::rmk_native::rmk_mod_tap_parts(action) {
                if ctrl_held {
                    if let Some(ki) = key_target {
                        let swapped = match binding {
                            crate::keyboard::KeyBinding::Rynk(action) => {
                                crate::rynk::keycode::key_binding(
                                    crate::rynk::keycode::toggle_handed_key_action(action),
                                )
                            }
                            _ => crate::keyboard::KeyBinding::Rmk(
                                crate::rmk_native::toggle_handed_key_action(action),
                            ),
                        };
                        self.drop_queued_middle_click_assignment(self.selected_layer, ki);
                        self.pending_handed_swap = Some((self.selected_layer, ki, swapped));
                    }
                } else {
                    self.open_picker_for_target(key_target, encoder_target);
                    self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey {
                        base: parts.vial_base(), original: Some(binding),
                    });
                }
                self.secondary_click_handled = true;
                return;
            }
        }
        if !ctrl_held {
            if let Some(target_layer) = vial_layer_target(kc) {
                if target_layer != self.selected_layer {
                    self.jump_back_stack.push(self.selected_layer);
                    self.selected_layer = target_layer;
                    self.hover_layer = None;
                }
                self.secondary_click_handled = true;
                return;
            }
        }
        if ctrl_held {
            if kc & 0xF000 == 0x4000 {
                self.open_picker_for_target(key_target, encoder_target);
                self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey { base: kc & 0xFF00, original: None });
                self.secondary_click_handled = true;
            } else if let Some(swapped) = toggle_handed_modifier(kc) {
                if let Some(visual_idx) = encoder_target {
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.hid_write_task_active() {
                        self.selected_key = None;
                        self.selected_encoder = Some((self.selected_layer, visual_idx));
                        self.keycode_picker.result = Some(swapped.into());
                    } else {
                        self.assign_encoder_keycode(ctx, self.selected_layer, visual_idx, swapped);
                    }
                    #[cfg(target_arch = "wasm32")]
                    if let Some(layout) = &mut self.layout {
                        layout.set_encoder_keycode(self.selected_layer, visual_idx, swapped);
                    }
                } else if let Some(ki) = key_target {
                    self.drop_queued_middle_click_assignment(self.selected_layer, ki);
                    self.pending_handed_swap = Some((
                        self.selected_layer,
                        ki,
                        crate::keyboard::KeyBinding::Vial(swapped),
                    ));
                }
                self.secondary_click_handled = true;
            } else {
                if let Some(base) = vial_layer_retarget_base(kc) {
                    self.open_picker_for_target(key_target, encoder_target);
                    self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::Layer { base });
                    self.secondary_click_handled = true;
                }
            }
            if self.secondary_click_handled {
                return;
            }
        }
        if (0x7700..=0x77FF).contains(&kc) {
            let macro_n = (kc - 0x7700) as u8;
            self.keycode_picker.macro_inline_selected = Some(macro_n);
            self.open_macro_settings_page();
            self.secondary_click_handled = true;
            return;
        }
        if (0x5700..=0x57FF).contains(&kc) {
            let td_n = (kc - 0x5700) as u8;
            self.keycode_picker.tap_dance_editor_open = Some(td_n);
            self.open_tap_dance_settings_page();
            self.secondary_click_handled = true;
            return;
        }
        if is_mouse_keycode(kc) && self.mouse_keys_settings.supported {
            self.open_mouse_keys_settings_page();
            self.secondary_click_handled = true;
            return;
        }
        if is_alt_repeat_keycode(kc) {
            self.open_alt_repeat_window_compact();
            self.secondary_click_handled = true;
            return;
        }
        let is_layer_key = vial_layer_target(kc).is_some();
        let pending_base: Option<u16> = if is_layer_key {
            None
        } else if (0x2000..0x4000).contains(&kc)
            || ((0x0100..0x2000).contains(&kc) && (kc & 0xFF) != 0)
        {
            Some(kc & 0xFF00)
        } else {
            None
        };
        if let Some(base) = pending_base {
            self.open_picker_for_target(key_target, encoder_target);
            if kc >= 0x2000 {
                self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey { base, original: None });
            } else {
                self.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::ModifierKey { base });
            }
            self.secondary_click_handled = true;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn assign_keycode(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        ki: usize,
        kc_value: u16,
    ) -> bool {
        self.assign_key_binding(ctx, layer, ki, kc_value.into())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn assign_key_binding(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        ki: usize,
        binding: crate::keyboard::KeyBinding,
    ) -> bool {
        if let Some(assigned) = self.assign_application_layout_binding(ki, binding) {
            return assigned;
        }
        self.assign_key_binding_with_mode(ctx, layer, ki, binding, false)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assign_key_binding_with_mode(
        &mut self,
        ctx: &egui::Context,
        layer: usize,
        ki: usize,
        binding: crate::keyboard::KeyBinding,
        is_undo: bool,
    ) -> bool {
        if self.qmk_settings_write_busy() {
            self.status_msg =
                crate::i18n::tr_catalog(self.app_settings.language, "settings_write.busy")
                    .to_owned();
            return false;
        }
        let old_binding = self
            .layout
            .as_ref()
            .map(|l| l.get_key_binding(layer, ki))
            .unwrap_or_default();

        let key = match self.layout.as_ref().and_then(|l| l.keys.get(ki)) {
            Some(k) => k.clone(),
            None => return true,
        };

        if !is_undo && !self.admit_action_assignment(binding, Some(old_binding), crate::keycode_picker::BindingTarget::Key) {
            return true;
        }
        let commit_local_assignment = |this: &mut Self, record_undo: bool| {
            if record_undo {
                this.undo_stack.push(UndoAction::Key {
                    layer,
                    key_idx: ki,
                    old_binding,
                });
            }
            if let Some(layout) = &mut this.layout {
                layout.set_key_binding(layer, ki, binding);
            }
            this.refresh_layer_picker_content_flags();
        };

        let operation = super::vial_hid_task::VialHidOperation::KeyWrite {
            layer,
            key_index: ki,
            row: key.row,
            col: key.col,
            old_binding,
            binding,
            is_undo,
        };
        match self.start_vial_hid_operation(ctx, operation) {
            super::vial_hid_task::VialHidTaskStart::Started => {
                // Apply the edit immediately in memory. The worker owns the HID
                // round trip; failures reconcile this optimistic value.
                commit_local_assignment(self, false);
                self.status_msg = "Saving…".into();
                true
            }
            super::vial_hid_task::VialHidTaskStart::Busy => false,
            super::vial_hid_task::VialHidTaskStart::NoDevice => {
                commit_local_assignment(self, !is_undo);
                self.status_msg =
                    "Read-only: key changed locally, firmware write disabled for this device"
                        .into();
                true
            }
        }
    }

    fn middle_click_binding(&self) -> crate::keyboard::KeyBinding {
        crate::keyboard::KeyBinding::Vial(if self.app_settings.middle_click_assigns_transparent {
            0x0001
        } else {
            0x0000
        })
    }

    /// Assign the configured middle-click value on the selected layer without
    /// opening the picker. If a HID write is already in flight, the assignment
    /// is queued so rapid clicks are not lost.
    pub(super) fn request_middle_click_key_assignment(&mut self, ctx: &egui::Context, ki: usize) {
        let layer = self.selected_layer;
        let binding = self.middle_click_binding();
        // The assignment supersedes older deferred edits of this key: a picker
        // result not yet applied and a handed swap waiting for Ctrl release.
        if self.keycode_picker.result.is_some()
            && self.combo_pick_target.is_none()
            && self.key_override_pick_target.is_none()
            && self.alt_repeat_pick_target.is_none()
            && self.selected_encoder.is_none()
            && self.selected_key == Some((layer, ki))
        {
            self.keycode_picker.result = None;
            self.selected_key = None;
        }
        if self
            .pending_handed_swap
            .is_some_and(|(l, k, _)| l == layer && k == ki)
        {
            self.pending_handed_swap = None;
        }
        let already_assigned = self
            .layout
            .as_ref()
            .map(|l| l.get_key_binding(layer, ki) == binding)
            .unwrap_or(true);
        if already_assigned {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.assign_key_binding(ctx, layer, ki, binding) {
            self.queue_pending_middle_click_assignment(PendingMiddleClickAssignment::Key {
                layer,
                key_idx: ki,
                binding,
                generation: self.connection_generation,
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            if let Some(layout) = &mut self.layout {
                layout.set_key_binding(layer, ki, binding);
            }
        }
    }

    /// Assign the configured middle-click value to an encoder slot.
    pub(super) fn request_middle_click_encoder_assignment(
        &mut self,
        ctx: &egui::Context,
        encoder_visual_idx: usize,
    ) {
        let layer = self.selected_layer;
        let keycode = self.middle_click_binding().vial_keycode();
        // The assignment supersedes a picker result not yet applied to this slot.
        if self.keycode_picker.result.is_some()
            && self.combo_pick_target.is_none()
            && self.key_override_pick_target.is_none()
            && self.alt_repeat_pick_target.is_none()
            && self.selected_encoder == Some((layer, encoder_visual_idx))
        {
            self.keycode_picker.result = None;
            self.selected_encoder = None;
        }
        let already_assigned = self
            .layout
            .as_ref()
            .map(|l| l.get_encoder_keycode(layer, encoder_visual_idx) == keycode)
            .unwrap_or(true);
        if already_assigned {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.assign_encoder_keycode(ctx, layer, encoder_visual_idx, keycode) {
            self.queue_pending_middle_click_assignment(PendingMiddleClickAssignment::Encoder {
                layer,
                encoder_visual_idx,
                keycode,
                generation: self.connection_generation,
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            if let Some(layout) = &mut self.layout {
                layout.set_encoder_keycode(layer, encoder_visual_idx, keycode);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn queue_pending_middle_click_assignment(&mut self, assignment: PendingMiddleClickAssignment) {
        self.pending_middle_click_assignments
            .retain(|pending| !same_middle_click_target(*pending, assignment));
        self.pending_middle_click_assignments.push(assignment);
    }

    /// A newer deferred edit of this key supersedes an older queued assignment.
    fn drop_queued_middle_click_assignment(&mut self, layer: usize, key_idx: usize) {
        self.pending_middle_click_assignments.retain(|assignment| {
            !matches!(
                assignment,
                PendingMiddleClickAssignment::Key { layer: l, key_idx: k, .. }
                    if *l == layer && *k == key_idx
            )
        });
    }

    /// A whole-layer write (paste, fill, undo) supersedes queued middle-click
    /// assignments of keys and encoders on that layer.
    pub(super) fn drop_queued_middle_click_assignments_for_layer(&mut self, layer: usize) {
        self.pending_middle_click_assignments
            .retain(|assignment| match assignment {
                PendingMiddleClickAssignment::Key { layer: l, .. }
                | PendingMiddleClickAssignment::Encoder { layer: l, .. } => *l != layer,
            });
    }

    /// Apply queued middle-click assignments once the HID handle is free again.
    /// Assignments from a previous connection are dropped; targets that already
    /// have the intended value are skipped without a write.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn flush_pending_middle_click_assignments(&mut self, ctx: &egui::Context) {
        if self.pending_middle_click_assignments.is_empty() {
            return;
        }
        let generation = self.connection_generation;
        self.pending_middle_click_assignments
            .retain(|assignment| match assignment {
                PendingMiddleClickAssignment::Key { generation: g, .. }
                | PendingMiddleClickAssignment::Encoder { generation: g, .. } => *g == generation,
            });
        while !self.pending_middle_click_assignments.is_empty() {
            if self.hid_write_task_active() {
                return;
            }
            let applied = match self.pending_middle_click_assignments[0] {
                PendingMiddleClickAssignment::Key {
                    layer,
                    key_idx,
                    binding,
                    ..
                } => {
                    let already_assigned = self
                        .layout
                        .as_ref()
                        .map(|l| l.get_key_binding(layer, key_idx) == binding)
                        .unwrap_or(true);
                    already_assigned || self.assign_key_binding(ctx, layer, key_idx, binding)
                }
                PendingMiddleClickAssignment::Encoder {
                    layer,
                    encoder_visual_idx,
                    keycode,
                    ..
                } => {
                    let already_assigned = self
                        .layout
                        .as_ref()
                        .map(|l| l.get_encoder_keycode(layer, encoder_visual_idx) == keycode)
                        .unwrap_or(true);
                    already_assigned
                        || self.assign_encoder_keycode(ctx, layer, encoder_visual_idx, keycode)
                }
            };
            if !applied {
                return;
            }
            self.pending_middle_click_assignments.remove(0);
        }
    }

    /// Reload all keycodes from device in background.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn load_from_device(&mut self) {
        if let Some(idx) = self.selected_device {
            self.start_connect(idx);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn undo(&mut self, ctx: &egui::Context) {
        if self.vial_hid_background_layer_active() {
            self.pending_layout_undo = true;
            self.deferred_device_load.defer_background_for_user_input();
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            return;
        }
        self.perform_layout_undo(ctx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn maybe_start_pending_layout_undo(&mut self, ctx: &egui::Context) {
        if !self.pending_layout_undo
            || self.vial_hid_background_layer_active()
            || self.hid_user_action_busy()
        {
            return;
        }
        self.pending_layout_undo = false;
        self.perform_layout_undo(ctx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn perform_layout_undo(&mut self, ctx: &egui::Context) {
        let Some(action) = self.undo_stack.pop() else {
            return;
        };
        match action {
            UndoAction::ApplicationLayoutLayer {
                device_key,
                layout_id,
                layer,
                old_keycodes,
            } => {
                if let Some(profile) = self
                    .app_settings
                    .application_layouts
                    .get_mut(&device_key)
                    .and_then(|settings| settings.layouts.get_mut(&layout_id))
                {
                    for (control, keycode) in old_keycodes.into_iter().enumerate() {
                        profile.set_binding(layer, control, keycode);
                    }
                    save_app_settings(&self.app_settings);
                    self.refresh_layer_picker_content_flags();
                }
            }
            UndoAction::ApplicationLayoutControl {
                device_key,
                layout_id,
                layer,
                control,
                old_keycode,
            } => self.undo_application_layout_control(
                &device_key,
                &layout_id,
                layer,
                control,
                old_keycode,
            ),
            UndoAction::Key {
                layer,
                key_idx,
                old_binding,
            } => {
                if !self.assign_key_binding_with_mode(ctx, layer, key_idx, old_binding, true) {
                    self.undo_stack.push(UndoAction::Key {
                        layer,
                        key_idx,
                        old_binding,
                    });
                }
            }
            UndoAction::Encoder {
                layer,
                encoder_visual_idx,
                old_kc,
            } => {
                if !self.assign_encoder_keycode_with_mode(
                    ctx,
                    layer,
                    encoder_visual_idx,
                    old_kc,
                    true,
                ) {
                    self.undo_stack.push(UndoAction::Encoder {
                        layer,
                        encoder_visual_idx,
                        old_kc,
                    });
                }
            }
            UndoAction::Layer {
                layer,
                old,
                requires_firmware,
            } => {
                self.undo_layer_snapshot(layer, old, requires_firmware);
            }
        }
    }
}

fn same_middle_click_target(
    left: PendingMiddleClickAssignment,
    right: PendingMiddleClickAssignment,
) -> bool {
    match (left, right) {
        (
            PendingMiddleClickAssignment::Key {
                layer: left_layer,
                key_idx: left_key,
                ..
            },
            PendingMiddleClickAssignment::Key {
                layer: right_layer,
                key_idx: right_key,
                ..
            },
        ) => left_layer == right_layer && left_key == right_key,
        (
            PendingMiddleClickAssignment::Encoder {
                layer: left_layer,
                encoder_visual_idx: left_encoder,
                ..
            },
            PendingMiddleClickAssignment::Encoder {
                layer: right_layer,
                encoder_visual_idx: right_encoder,
                ..
            },
        ) => left_layer == right_layer && left_encoder == right_encoder,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmk_types::action::{Action, KeyAction};
    use rmk_types::keycode::HidKeyCode;
    use rmk_types::modifier::ModifierCombination;

    #[test]
    fn layout_picker_reopens_full_context_with_session_tab_and_qualified_native_gate() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        for firmware in [FirmwareProtocol::Vial, FirmwareProtocol::Rynk] {
            for profile_active in [false, true] {
                for key_target in [false, true] {
                    let mut app = EntropyApp::new_inert_for_test();
                    let mut layout = test_layout(&[0x0004], &[0x0005]);
                    layout.firmware = firmware;
                    app.layout = Some(layout);
                    app.application_layout_editor_active = profile_active;
                    app.selected_layer = 2;
                    app.layer_names = vec!["Base".into(), "Nav".into()];
                    let expected_names = if profile_active {
                        app.application_layout_editor_layer_names()
                    } else {
                        app.layer_names.clone()
                    };
                    app.keycode_picker
                        .open_key_override_trigger_picker(0x0004);
                    app.keycode_picker.open_regular_key_picker_with_mod_key(true);
                    app.keycode_picker.selected_tab = crate::keycode_picker::KeycodeTab::Modifiers;
                    app.keycode_picker.result = Some(0x0006.into());
                    app.keycode_picker.begin_picker_phase(crate::keycode_picker::PickerPhase::TapKey { base: 0x2100, original: Some(0x2104.into()) });
                    app.keycode_picker.tap_dance_editor_open = Some(0);
                    app.keycode_picker.macro_inline_selected = Some(0);

                    app.open_picker_for_target(key_target.then_some(0), (!key_target).then_some(0));

                    assert!(app.keycode_picker.is_open());
                    assert!(app.keycode_picker.result.is_none());
                    assert_eq!(app.selected_key, key_target.then_some((2, 0)));
                    assert_eq!(app.selected_encoder, (!key_target).then_some((2, 0)));
                    assert_eq!(
                        app.keycode_picker.selected_tab,
                        crate::keycode_picker::KeycodeTab::Modifiers,
                    );
                    assert_eq!(app.keycode_picker.layer_names, expected_names);
                    assert_eq!(
                        app.keycode_picker.native_endpoint_permission(),
                        key_target || (firmware == FirmwareProtocol::Rynk && profile_active),
                    );
                    assert!(app.keycode_picker.regular_grammar().is_none());
                    assert_eq!(app.keycode_picker.picker_phase(), Some(crate::keycode_picker::PickerPhase::Action));
                    assert!(app.keycode_picker.picker_value_supported(0));
                    assert!(app.keycode_picker.modifier_key_base().is_none());
                    assert!(app.keycode_picker.tap_key_base().is_none());
                    assert!(app.keycode_picker.original_tap_hold().is_none());
                    assert!(app.keycode_picker.layer_picker_base().is_none());
                    assert!(app.keycode_picker.tap_dance_editor_open.is_none());
                    assert!(app.keycode_picker.macro_inline_selected.is_none());
                    assert!(app.undo_stack.is_empty());
                    assert_eq!(
                        app.layout.as_ref().unwrap().get_key_binding(0, 0),
                        0x0004.into(),
                    );
                    assert_eq!(
                        app.layout.as_ref().unwrap().get_encoder_keycode(0, 0),
                        0x0005,
                    );
                }
            }
        }
    }

    #[test]
    fn right_click_reopens_macro_tap_hold_without_changing_the_hold() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        for (hold, base) in [
            (Action::LayerOn(3), 0x4300),
            (Action::Modifier(ModifierCombination::RCTRL), 0x3100),
        ] {
            let mut app = EntropyApp::new(&creation_context);
            app.handle_secondary_target(
                &ctx,
                false,
                KeyAction::TapHold(Action::TriggerMacro(5), hold, Default::default()).into(),
                Some(0),
                None,
            );
            assert!(app.secondary_click_handled);
            assert!(app.keycode_picker.is_open());
            assert_eq!(app.keycode_picker.tap_key_base(), Some(base));
            assert!(app.keycode_picker.native_endpoint_permission());
        }
    }

    #[test]
    fn right_click_reopens_native_mod_tap_tap_key_picker() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let action = KeyAction::TapHold(
            Action::KeyWithModifier(HidKeyCode::LeftBracket, ModifierCombination::LSHIFT),
            Action::Modifier(ModifierCombination::RCTRL),
            Default::default(),
        );

        app.handle_secondary_target(
            &ctx,
            false,
            crate::keyboard::KeyBinding::Rmk(action),
            Some(0),
            None,
        );

        assert!(app.secondary_click_handled);
        assert!(app.keycode_picker.is_open());
        assert_eq!(
            app.keycode_picker.tap_key_base(),
            Some(0x2000 | ((ModifierCombination::RCTRL.into_packed_bits() as u16) << 8))
        );
        assert!(app.keycode_picker.native_endpoint_permission());
    }

    #[test]
    fn macro_tap_hold_v2_readback_can_retarget_without_losing_profile_or_hold() {
        assert_macro_tap_hold_readback_retarget(2);
    }

    #[test]
    fn macro_tap_hold_v1_readback_can_retarget_without_losing_profile_or_hold() {
        assert_macro_tap_hold_readback_retarget(1);
    }

    fn assert_macro_tap_hold_readback_retarget(version: u8) {
        use crate::keyboard::{KeyBinding, VialMorseProfile};
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        for (hold, base) in [
            (Action::LayerOn(3), 0x4300),
            (Action::Modifier(ModifierCombination::RCTRL), 0x3100),
        ] {
            let ctx = egui::Context::default();
            let mut app = EntropyApp::new_inert_for_test();
            let mut layout = test_layout(&[0], &[]);
            layout.layers.resize(4, vec![KeyBinding::Vial(0)]);
            layout.encoder_layers.resize_with(4, Vec::new);
            app.keycode_picker.layer_count = layout.layers.len();
            app.layout = Some(layout);
            app.keycode_picker.supports_rmk_native_key_actions = true;
            let profile = VialMorseProfile {
                raw: (1u64 << 45) | 180,
                index: 7,
            };
            let source = if version == 2 {
                KeyBinding::VialTapHold {
                    tap: Action::TriggerMacro(5),
                    hold,
                    profile,
                }
            } else {
                KeyAction::TapHold(Action::TriggerMacro(5), hold, 180.into()).into()
            };
            let wire = crate::vial_native::encode(source, version, |raw, index, inherited| {
                assert_eq!(
                    (raw, index, inherited),
                    (profile.raw, Some(profile.index), false)
                );
                Ok(profile.index)
            })
            .unwrap();
            let decoded = crate::vial_native::decode(&wire, version, |index| {
                assert_eq!(index, profile.index);
                Ok(profile.raw)
            })
            .unwrap();
            assert_eq!(decoded, source);
            assert_eq!(
                crate::rmk_native::apply_rmk_native_actions(
                    app.layout.as_mut().unwrap(),
                    &[crate::rmk_native::RmkNativeActionAt {
                        flat_index: 0,
                        action: decoded
                    }],
                ),
                1
            );
            let binding = app.layout.as_ref().unwrap().get_key_binding(0, 0);
            app.handle_secondary_target(&ctx, false, binding, Some(0), None);
            assert!(app.secondary_click_handled);
            assert!(app.keycode_picker.is_open());
            assert_eq!(app.keycode_picker.tap_key_base(), Some(base));
            let _ = crate::app::discard_texture_deltas(
                ctx.run_ui(
                    egui::RawInput {
                        // A second key in the same frame must not overwrite the first
                        // result after the retargeting context has been consumed.
                        events: [egui::Key::B, egui::Key::C]
                            .into_iter()
                            .map(|key| egui::Event::Key {
                                key,
                                physical_key: Some(key),
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            })
                            .collect(),
                        ..Default::default()
                    },
                    |_ui| {
                        app.keycode_picker.show(
                            &ctx,
                            crate::keycode_picker::DeferredPickerDataState::Ready,
                            crate::keycode_picker::DeferredPickerDataState::Ready,
                        );
                    },
                ),
            );
            let tap = Action::KeyWithModifier(HidKeyCode::B, ModifierCombination::default());
            let expected = if version == 2 {
                KeyBinding::VialTapHold { tap, hold, profile }
            } else {
                KeyAction::TapHold(tap, hold, 180.into()).into()
            };
            assert_eq!(app.keycode_picker.result, Some(expected));
            app.apply_picker_results(&ctx);
            let edited = app.layout.as_ref().unwrap().get_key_binding(0, 0);
            assert_eq!(edited, expected);
            let wire = crate::vial_native::encode(edited, version, |raw, index, inherited| {
                assert_eq!(
                    (raw, index, inherited),
                    (profile.raw, Some(profile.index), false)
                );
                Ok(profile.index)
            })
            .unwrap();
            assert_eq!(
                crate::vial_native::decode(&wire, version, |_| Ok(profile.raw)).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn right_click_reopens_gui_chord_mod_tap_tap_key_picker() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());

        for (keycode, base) in [(0x2904, 0x2900), (0x2A04, 0x2A00)] {
            let mut app = EntropyApp::new(&creation_context);
            app.handle_secondary_target(
                &ctx,
                false,
                crate::keyboard::KeyBinding::Vial(keycode),
                Some(0),
                None,
            );

            assert!(app.secondary_click_handled);
            assert!(app.keycode_picker.is_open());
            assert_eq!(app.keycode_picker.tap_key_base(), Some(base));
        }
    }

    #[test]
    fn universal_symbol_can_be_assigned_to_combo_output() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let binding =
            crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        app.combo_entries = vec![ComboEntry::default()];
        app.combo_pick_target = Some((0, ComboPickField::Output));
        app.keycode_picker.supports_rmk_native_combo_output = true;
        app.keycode_picker.supports_universal_symbols = true;
        app.keycode_picker.result = Some(binding);

        app.apply_picker_results(&ctx);

        assert_eq!(app.combo_entries[0].output, binding);
        assert!(app.combo_dirty);
    }

    #[test]
    fn native_action_is_rejected_for_combo_trigger_even_with_a_selected_key() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let binding =
            crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        app.combo_entries = vec![ComboEntry::default()];
        app.combo_pick_target = Some((0, ComboPickField::Trigger(0)));
        app.selected_key = Some((0, 0));
        app.keycode_picker.supports_rmk_native_combo_output = true;
        app.keycode_picker.supports_universal_symbols = true;
        app.keycode_picker.language = crate::i18n::Language::English;
        app.keycode_picker.result = Some(binding);

        app.apply_picker_results(&ctx);

        assert_eq!(app.combo_entries[0].keys[0], crate::keyboard::KeyBinding::Vial(0));
        assert!(!app.combo_dirty);
        assert_eq!(
            app.status_msg,
            "Action assignment refused: The target does not support native actions"
        );
    }

    #[test]
    fn dual_role_key_override_trigger_is_written_without_truncation() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let (hid_device, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid_device.into());
        app.key_override_entries = vec![KeyOverrideEntry::default()];
        app.key_override_pick_target = Some(KeyOverridePickField::Trigger);
        app.keycode_picker.result = Some(0x2204.into());

        app.apply_picker_results(&ctx);

        assert_eq!(app.key_override_entries[0].trigger, crate::keyboard::KeyBinding::Vial(0x2204));
        let request = recorder
            .requests()
            .into_iter()
            .find(|request| request[..4] == [0xFE, 0x0D, 0x06, 0])
            .expect("Key Override write should reach the Vial transport");
        assert_eq!(&request[4..6], &0x2204u16.to_le_bytes());
    }

    #[test]
    fn native_action_is_rejected_for_key_override_without_clearing_it() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let binding =
            crate::universal_symbols::binding(crate::universal_symbols::USER_SYMBOL_START);
        app.key_override_entries = vec![KeyOverrideEntry {
            trigger: 0x0004.into(),
            ..Default::default()
        }];
        app.key_override_pick_target = Some(KeyOverridePickField::Trigger);
        app.selected_key = Some((0, 0));
        app.keycode_picker.supports_universal_symbols = true;
        app.keycode_picker.language = crate::i18n::Language::English;
        app.keycode_picker.result = Some(binding);

        app.apply_picker_results(&ctx);

        assert_eq!(app.key_override_entries[0].trigger, crate::keyboard::KeyBinding::Vial(0x0004));
        assert_eq!(
            app.status_msg,
            "Action assignment refused: The target does not support native actions"
        );
    }

    #[test]
    fn mouse_key_secondary_action_requires_exposed_mouse_settings() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);

        app.handle_secondary_target(
            &ctx,
            false,
            crate::keyboard::KeyBinding::Vial(0x00CD),
            Some(0),
            None,
        );
        assert!(!app.secondary_click_handled);
        assert!(!matches!(app.settings_tab, SettingsTab::MouseKeys));

        app.mouse_keys_settings.supported = true;
        app.handle_secondary_target(
            &ctx,
            false,
            crate::keyboard::KeyBinding::Vial(0x00CD),
            Some(0),
            None,
        );
        assert!(app.secondary_click_handled);
        assert!(matches!(app.settings_tab, SettingsTab::MouseKeys));
    }

    fn test_layout(keycodes: &[u16], encoder_keycodes: &[u16]) -> KeyboardLayout {
        KeyboardLayout {
            name: "Test".into(),
            rows: 8,
            cols: 8,
            keys: keycodes
                .iter()
                .enumerate()
                .map(|(idx, _)| PhysicalKey {
                    x: idx as f32,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    row: (idx / 8) as u8,
                    col: (idx % 8) as u8,
                    label: idx.to_string(),
                    rotation: 0.0,
                    rotation_x: 0.0,
                    rotation_y: 0.0,
                    layout_condition: None,
                })
                .collect(),
            encoders: encoder_keycodes
                .iter()
                .enumerate()
                .map(|(idx, _)| PhysicalEncoder {
                    x: idx as f32,
                    y: 2.0,
                    w: 1.0,
                    h: 1.0,
                    label: idx.to_string(),
                    encoder_idx: idx as u8,
                    direction: 0,
                    rotation: 0.0,
                    rotation_x: 0.0,
                    rotation_y: 0.0,
                    layout_condition: None,
                })
                .collect(),
            layers: vec![keycodes.iter().copied().map(Into::into).collect()],
            encoder_layers: vec![encoder_keycodes.to_vec()],
            native_encoder_layers: Vec::new(), native_matrix_layers: Vec::new(),
            layer_names: vec![],
            custom_keycodes: vec![],
            layout_options: vec![],
            supports_rgb: false,
            lighting_mode: None,
            firmware: FirmwareProtocol::Vial,
            live_features: Default::default(),
        }
    }

    #[test]
    fn middle_click_clear_writes_kc_no_and_records_undo() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x0004, 0x0005], &[]));

        app.request_middle_click_key_assignment(&ctx, 0);

        assert_eq!(
            app.layout.as_ref().unwrap().get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0)
        );
        assert!(matches!(
            app.undo_stack.last(),
            Some(UndoAction::Key {
                layer: 0,
                key_idx: 0,
                old_binding: crate::keyboard::KeyBinding::Vial(0x0004),
            })
        ));
        assert!(app.pending_middle_click_assignments.is_empty());
    }

    #[test]
    fn middle_click_clear_skips_already_empty_key() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x0000], &[]));

        app.request_middle_click_key_assignment(&ctx, 0);

        assert!(app.undo_stack.is_empty());
        assert!(app.pending_middle_click_assignments.is_empty());
    }

    #[test]
    fn middle_click_clears_encoder_slot_and_records_undo() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[], &[0x00E9]));

        app.request_middle_click_encoder_assignment(&ctx, 0);

        assert_eq!(app.layout.as_ref().unwrap().get_encoder_keycode(0, 0), 0);
        assert!(matches!(
            app.undo_stack.last(),
            Some(UndoAction::Encoder {
                layer: 0,
                encoder_visual_idx: 0,
                old_kc: 0x00E9,
            })
        ));
        assert!(app.pending_middle_click_assignments.is_empty());
    }

    #[test]
    fn middle_click_transparent_setting_assigns_inherit_to_keys_and_encoders() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.app_settings.middle_click_assigns_transparent = true;
        app.layout = Some(test_layout(&[0x0004], &[0x00E9]));

        app.request_middle_click_key_assignment(&ctx, 0);
        app.request_middle_click_encoder_assignment(&ctx, 0);

        let layout = app.layout.as_ref().unwrap();
        assert_eq!(
            layout.get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0x0001)
        );
        assert_eq!(layout.get_encoder_keycode(0, 0), 0x0001);
        assert_eq!(app.undo_stack.len(), 2);
    }

    #[test]
    fn middle_click_clear_supersedes_parked_picker_result() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x0004], &[]));
        app.selected_key = Some((0, 0));
        app.keycode_picker.result = Some(crate::keyboard::KeyBinding::Vial(0x0006));

        app.request_middle_click_key_assignment(&ctx, 0);
        app.apply_picker_results(&ctx);

        assert!(app.keycode_picker.result.is_none());
        assert_eq!(
            app.layout.as_ref().unwrap().get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0)
        );
    }

    #[test]
    fn middle_click_clear_cancels_pending_handed_swap() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x00E1], &[]));
        app.pending_handed_swap = Some((0, 0, crate::keyboard::KeyBinding::Vial(0x00E5)));

        app.request_middle_click_key_assignment(&ctx, 0);

        assert!(app.pending_handed_swap.is_none());
        assert_eq!(
            app.layout.as_ref().unwrap().get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0)
        );
    }

    #[test]
    fn handed_swap_drops_queued_middle_click_assignment_for_same_key() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x00E1], &[]));
        app.pending_middle_click_assignments
            .push(PendingMiddleClickAssignment::Key {
                layer: 0,
                key_idx: 0,
                binding: crate::keyboard::KeyBinding::Vial(0),
                generation: app.connection_generation,
            });

        app.handle_secondary_target(
            &ctx,
            true,
            crate::keyboard::KeyBinding::Vial(0x00E1),
            Some(0),
            None,
        );

        assert!(app.pending_middle_click_assignments.is_empty());
        assert!(app.pending_handed_swap.is_some());
    }

    #[test]
    fn layer_snapshot_write_drops_queued_middle_click_assignments_for_that_layer() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x0004, 0x0005], &[]));
        let generation = app.connection_generation;
        app.pending_middle_click_assignments = vec![
            PendingMiddleClickAssignment::Key {
                layer: 0,
                key_idx: 0,
                binding: crate::keyboard::KeyBinding::Vial(0),
                generation,
            },
            PendingMiddleClickAssignment::Encoder {
                layer: 0,
                encoder_visual_idx: 0,
                keycode: 0,
                generation,
            },
            PendingMiddleClickAssignment::Key {
                layer: 1,
                key_idx: 0,
                binding: crate::keyboard::KeyBinding::Vial(0),
                generation,
            },
        ];

        app.apply_layer_snapshot(
            0,
            LayerSnapshot {
                keycodes: vec![
                    crate::keyboard::KeyBinding::Vial(0x0007),
                    crate::keyboard::KeyBinding::Vial(0x0008),
                ],
                encoder_keycodes: vec![],
                native_encoder_bindings: Vec::new(),
            },
            "layer_actions.paste",
        );

        // Only the pasted layer's assignments are superseded.
        assert_eq!(
            app.pending_middle_click_assignments,
            vec![PendingMiddleClickAssignment::Key {
                layer: 1,
                key_idx: 0,
                binding: crate::keyboard::KeyBinding::Vial(0),
                generation,
            }]
        );
    }

    #[test]
    fn busy_middle_click_assignments_are_queued_deduped_and_flushed() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        app.layout = Some(test_layout(&[0x0004, 0x0005], &[]));
        let (hid_device, _recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid_device.into());

        // First assignment takes the HID handle for its write task.
        app.request_middle_click_key_assignment(&ctx, 0);
        assert!(app.hid_write_task_active());

        // Clicks while the write is in flight queue once per target.
        app.request_middle_click_key_assignment(&ctx, 1);
        app.request_middle_click_key_assignment(&ctx, 1);
        assert_eq!(app.pending_middle_click_assignments.len(), 1);

        for _ in 0..400 {
            app.poll_vial_hid_task(&ctx);
            app.flush_pending_middle_click_assignments(&ctx);
            if !app.hid_write_task_active() && app.pending_middle_click_assignments.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        assert!(app.pending_middle_click_assignments.is_empty());
        assert!(!app.hid_write_task_active());
        let layout = app.layout.as_ref().unwrap();
        assert_eq!(
            layout.get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0)
        );
        assert_eq!(
            layout.get_key_binding(0, 1),
            crate::keyboard::KeyBinding::Vial(0)
        );
        assert_eq!(app.undo_stack.len(), 2);
    }

    /// An app on a Rynk board serving `stored`, with the one-key test layout.
    fn rynk_app(
        ctx: &egui::Context,
        name: &str,
    ) -> (
        EntropyApp,
        std::sync::Arc<std::sync::Mutex<crate::rynk::session::testing::Stored>>,
    ) {
        use crate::rynk::session::testing::{board, link, Stored};
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let mut layout = test_layout(&[0x0004, 0x0005], &[]);
        layout.firmware = FirmwareProtocol::Rynk;
        app.layout = Some(layout);
        let (board, state) = board(Stored::new(8, 8, 1));
        let session = crate::rynk::session::RynkSession::new(link(name, &board));
        app.hid_device = Some(session.into());
        (app, state)
    }

    fn finish_write(app: &mut EntropyApp, ctx: &egui::Context) {
        for _ in 0..400 {
            app.poll_vial_hid_task(ctx);
            if !app.hid_write_task_active() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the key write did not finish");
    }

    #[test]
    fn a_universal_symbol_reaches_a_rynk_board_as_its_rynk_action() {
        use rmk_types_rynk::action::{Action, KeyAction};
        let ctx = egui::Context::default();
        let (mut app, state) = rynk_app(&ctx, "picker-universal-symbol");
        app.keycode_picker.rynk_board = true;
        app.keycode_picker.supports_rmk_native_key_actions = true;
        app.keycode_picker.supports_universal_symbols = true;
        let user_id = crate::universal_symbols::USER_SYMBOL_START;
        app.selected_key = Some((0, 0));
        app.keycode_picker.result = Some(crate::universal_symbols::binding(user_id));

        app.apply_picker_results(&ctx);
        finish_write(&mut app, &ctx);

        let expected = KeyAction::Single(Action::User(user_id));
        let held = app.layout.as_ref().unwrap().get_key_binding(0, 0);
        assert_eq!(crate::rynk::keycode::binding_action(held), Ok(expected));
        assert_eq!(state.lock().unwrap().keymap[0], expected);
    }

    #[test]
    fn a_rynk_board_refuses_a_pick_that_would_change_on_the_way() {
        let ctx = egui::Context::default();
        let (mut app, state) = rynk_app(&ctx, "picker-custom-profile");
        let custom = KeyAction::TapHold(
            Action::Key(rmk_types::keycode::KeyCode::Hid(HidKeyCode::A)),
            Action::Modifier(ModifierCombination::LCTRL),
            rmk_types::morse::MorseProfile::from(0x4000_00C8),
        );
        app.selected_key = Some((0, 0));
        app.keycode_picker.result = Some(crate::keyboard::KeyBinding::Rmk(custom));

        app.apply_picker_results(&ctx);

        assert!(!app.hid_write_task_active());
        assert_eq!(
            app.layout.as_ref().unwrap().get_key_binding(0, 0),
            crate::keyboard::KeyBinding::Vial(0x0004)
        );
        assert!(state.lock().unwrap().writes().is_empty());
        assert_eq!(
            app.status_msg,
            crate::i18n::tr_catalog(app.app_settings.language, "rynk_import.not_on_rynk")
        );
    }

    #[test]
    fn right_click_handles_a_rynk_mod_tap_without_a_keycode() {
        use rmk_types_rynk::action::{Action, KeyAction};
        use rmk_types_rynk::keycode::HidKeyCode;
        use rmk_types_rynk::modifier::ModifierCombination;
        let ctx = egui::Context::default();
        let (mut app, _state) = rynk_app(&ctx, "picker-handed-swap");
        // A profile index no keycode spells keeps the key a Rynk action.
        let action = KeyAction::TapHold(
            Action::KeyWithModifier(HidKeyCode::LeftBracket, ModifierCombination::LSHIFT),
            Action::Modifier(ModifierCombination::RCTRL),
            3,
        );
        let binding = crate::keyboard::KeyBinding::Rynk(action);
        assert_eq!(crate::rynk::keycode::key_binding(action), binding);

        app.handle_secondary_target(&ctx, true, binding, Some(0), None);
        assert!(app.secondary_click_handled);
        let swapped = crate::rynk::keycode::toggle_handed_key_action(action);
        assert_eq!(
            app.pending_handed_swap,
            Some((0, 0, crate::rynk::keycode::key_binding(swapped)))
        );

        app.handle_secondary_target(&ctx, false, binding, Some(0), None);
        assert!(app.keycode_picker.is_open());
        assert_eq!(
            app.keycode_picker.tap_key_base(),
            Some(0x2000 | ((ModifierCombination::RCTRL.into_packed_bits() as u16) << 8))
        );
    }

    #[test]
    fn a_pick_made_while_a_write_runs_still_goes_as_a_rynk_action() {
        use rmk_types_rynk::action::{Action, KeyAction};
        let ctx = egui::Context::default();
        let (mut app, state) = rynk_app(&ctx, "picker-during-write");
        app.keycode_picker.rynk_board = true;
        app.keycode_picker.supports_rmk_native_key_actions = true;
        app.keycode_picker.supports_universal_symbols = true;
        // The first write takes the session until it returns.
        assert!(app.assign_key_binding(&ctx, 0, 1, crate::keyboard::KeyBinding::Vial(0x0006)));
        assert!(app.hid_write_task_active());
        let user_id = crate::universal_symbols::USER_SYMBOL_START;
        app.selected_key = Some((0, 0));
        app.keycode_picker.result = Some(crate::universal_symbols::binding(user_id));

        // The pick waits for the write, then goes as the board takes it.
        app.apply_picker_results(&ctx);
        finish_write(&mut app, &ctx);
        app.apply_picker_results(&ctx);
        finish_write(&mut app, &ctx);

        let expected = KeyAction::Single(Action::User(user_id));
        let held = app.layout.as_ref().unwrap().get_key_binding(0, 0);
        assert_eq!(crate::rynk::keycode::binding_action(held), Ok(expected));
        assert_eq!(state.lock().unwrap().keymap[0], expected);
    }
}
