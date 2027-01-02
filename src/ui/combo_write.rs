use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ComboWritePlan {
    Clean,
    Incomplete { index: usize },
    Write { index: usize, entry: ComboEntry },
}

fn combo_entry_is_writable(entry: &ComboEntry) -> bool {
    let trigger_count = entry.trigger_bindings().filter(|&key| key != 0u16.into()).count();
    let is_empty = trigger_count == 0 && entry.output.is_no();
    is_empty || (trigger_count >= 2 && !entry.output.is_no())
}

pub(super) fn next_combo_write(
    entries: &[ComboEntry],
    synced_entries: &[ComboEntry],
) -> ComboWritePlan {
    let mut first_incomplete = None;

    for (index, entry) in entries.iter().enumerate() {
        if synced_entries.get(index) == Some(entry) {
            continue;
        }
        if combo_entry_is_writable(entry) {
            return ComboWritePlan::Write {
                index,
                entry: entry.clone(),
            };
        }
        first_incomplete.get_or_insert(index);
    }

    first_incomplete
        .map(|index| ComboWritePlan::Incomplete { index })
        .unwrap_or(ComboWritePlan::Clean)
}

fn record_combo_write_success(
    entries: &[ComboEntry],
    synced_entries: &mut Vec<ComboEntry>,
    index: usize,
    entry: ComboEntry,
) -> bool {
    if synced_entries.len() <= index {
        synced_entries.resize(index + 1, ComboEntry::default());
    }
    synced_entries[index] = entry;
    entries != synced_entries.as_slice()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct ComboWriteTask {
    pub(super) receiver: std::sync::mpsc::Receiver<ComboWriteResult>,
    pub(super) revision: u64,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct ComboWriteResult {
    pub(super) hid_device: Option<crate::device_session::DeviceSession>,
    pub(super) index: usize,
    pub(super) entry: ComboEntry,
    pub(super) revision: u64,
    pub(super) result: Result<(), String>,
}

impl EntropyApp {
    pub(super) fn mark_combo_dirty(&mut self) {
        self.combo_dirty = true;
        self.combo_edit_revision = self.combo_edit_revision.wrapping_add(1);
        self.combo_attempted_revision = None;
        self.combo_undo_recovery = None;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn hid_write_task_owner_active(&self) -> bool {
        self.layer_write_task.is_some()
            || self.combo_write_task.is_some()
            || self.settings_write_task.is_some()
            || self.vial_hid_task_active()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn hid_write_task_active(&self) -> bool {
        self.hid_write_task_owner_active() || !self.settings_write_queue.is_empty()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn hid_write_lifecycle_busy(&self) -> bool {
        self.firmware_flash.owns_device() || self.hid_write_task_active() || self.qmk_settings_write_pending()
            || !self.pending_layer_name_writes.is_empty()
            || self.pending_universal_geometry.is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn hid_user_action_busy(&self) -> bool {
        self.layer_write_task.is_some()
            || self.combo_write_task.is_some()
            || self.settings_write_task.is_some()
            || self.vial_hid_task_blocks_user_action()
            || !self.settings_write_queue.is_empty()
            || self.qmk_settings_write_pending()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn maybe_start_combo_write(&mut self, ctx: &egui::Context) {
        if self.hid_write_task_active()
            || self.combo_attempted_revision == Some(self.combo_edit_revision)
        {
            return;
        }

        let revision = self.combo_edit_revision;
        let Some(plan) = super::app_lifecycle::combo_write_lifecycle_plan(
            self.combo_dirty,
            self.keycode_picker.is_open(),
            &self.combo_entries,
            &self.combo_synced_entries,
        ) else {
            return;
        };
        match plan {
            ComboWritePlan::Clean => {
                self.combo_dirty = false;
                self.combo_attempted_revision = None;
                self.combo_undo_recovery = None;
            }
            ComboWritePlan::Incomplete { index } => {
                self.combo_attempted_revision = Some(revision);
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "status_messages.combo_incomplete",
                    &[("index", &index.to_string())],
                );
            }
            ComboWritePlan::Write { index, entry } => {
                self.combo_attempted_revision = Some(revision);
                // Approve the entire dirty revision before the first SET.
                if let Err(reason) = self.check_combo_action_assignments() {
                    self.status_msg = reason;
                    return;
                }
                let Some(hid_device) = self.hid_device.take() else {
                    self.status_msg = crate::i18n::tr_catalog_format(
                        self.app_settings.language,
                        "status_messages.combo_write_error",
                        &[(
                            "error",
                            crate::i18n::tr_catalog(
                                self.app_settings.language,
                                "status_messages.device_unavailable",
                            ),
                        )],
                    );
                    return;
                };

                let task_entry = entry.clone();
                // Snapshot the whole pending revision, not just the selected
                // slot. Every worker revalidates its own snapshot, so a newer
                // edit while the handle is borrowed cannot reuse stale approval.
                let pending_entries: Vec<_> = self.combo_entries.iter().enumerate()
                    .filter(|(i, entry)| self.combo_synced_entries.get(*i) != Some(*entry) && combo_entry_is_writable(entry))
                    .map(|(index, entry)| (index, entry.clone()))
                    .collect();
                let supports_rmk_combo_layers = self.supports_rmk_combo_layers;
                let (sender, receiver) = std::sync::mpsc::channel();
                let event_pause = hid_device.pause_application_event_polling();
                std::thread::spawn(move || {
                    let _event_pause = event_pause;
                    #[cfg(target_os = "macos")]
                    let _hid_lock = hid_device.macos_hid_operation_lock();

                    let write_result = (|| -> anyhow::Result<()> {
                        for (index, entry) in &pending_entries {
                            hid_device.preflight_combo_entry((*index).try_into()?, entry, true, supports_rmk_combo_layers)?;
                        }
                        hid_device.set_combo_entry(
                            index as u8,
                            &task_entry,
                            true,
                            supports_rmk_combo_layers,
                        )
                    })();
                    let disconnected = write_result
                        .as_ref()
                        .err()
                        .map(crate::hid::is_disconnect_error)
                        .unwrap_or(false);
                    let result = write_result.map_err(|error| error.to_string());
                    let hid_device = (!disconnected).then_some(hid_device);
                    let _ = sender.send(ComboWriteResult {
                        hid_device,
                        index,
                        entry: task_entry,
                        revision,
                        result,
                    });
                });
                self.combo_write_task = Some(ComboWriteTask { receiver, revision });
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "status_messages.combos_saving",
                )
                .into();
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_combo_write(&mut self, ctx: &egui::Context) {
        let result = match self.combo_write_task.as_ref() {
            Some(task) => task.receiver.try_recv(),
            None => return,
        };

        match result {
            Ok(result) => {
                self.combo_write_task = None;
                self.finish_combo_write(result);
                self.continue_pending_settings_writes(ctx);
                self.resume_pending_device_connect();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                let task = self
                    .combo_write_task
                    .take()
                    .expect("combo write task checked above");
                self.hid_device = None;
                self.combo_dirty = self.combo_entries != self.combo_synced_entries;
                self.combo_attempted_revision =
                    (self.combo_edit_revision == task.revision).then_some(task.revision);
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "status_messages.combo_write_error",
                    &[(
                        "error",
                        crate::i18n::tr_catalog(
                            self.app_settings.language,
                            "status_messages.combo_write_task_stopped",
                        ),
                    )],
                );
                self.continue_pending_settings_writes(ctx);
                self.resume_pending_device_connect();
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_combo_write(&mut self, result: ComboWriteResult) {
        self.hid_device = result.hid_device;
        match result.result {
            Ok(()) => {
                self.combo_dirty = record_combo_write_success(
                    &self.combo_entries,
                    &mut self.combo_synced_entries,
                    result.index,
                    result.entry,
                );
                self.combo_attempted_revision = None;
                if !self.combo_dirty {
                    self.combo_undo_recovery = None;
                    self.status_msg = crate::i18n::tr_catalog(
                        self.app_settings.language,
                        "status_messages.combos_saved",
                    )
                    .into();
                }
            }
            Err(error) => {
                self.combo_dirty = self.combo_entries != self.combo_synced_entries;
                self.combo_attempted_revision =
                    (self.combo_edit_revision == result.revision).then_some(result.revision);
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "status_messages.combo_write_error",
                    &[("error", &error)],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(keys: [u16; 4], output: u16) -> ComboEntry {
        ComboEntry {
            keys: keys.map(crate::keyboard::KeyBinding::Vial),
            output: output.into(),
            layer: None,
            ..Default::default()
        }
    }

    #[test]
    fn incomplete_combo_is_not_scheduled_for_device_write() {
        let entries = [combo([0x5220, 0x0005, 0, 0], 0)];
        let synced = [ComboEntry::default()];

        assert_eq!(
            next_combo_write(&entries, &synced),
            ComboWritePlan::Incomplete { index: 0 }
        );
    }

    #[test]
    fn combo_requires_two_triggers_and_an_output() {
        assert!(combo_entry_is_writable(&ComboEntry::default()));
        assert!(!combo_entry_is_writable(&combo([0x0004, 0, 0, 0], 0x0005)));
        assert!(!combo_entry_is_writable(&combo([0x0004, 0x0005, 0, 0], 0)));
        assert!(combo_entry_is_writable(&combo(
            [0x0004, 0x0005, 0, 0],
            0x0006
        )));
    }

    #[test]
    fn clearing_combo_is_scheduled_as_valid_deletion() {
        let entries = [ComboEntry::default()];
        let synced = [combo([0x0004, 0x0005, 0, 0], 0x0006)];

        assert_eq!(
            next_combo_write(&entries, &synced),
            ComboWritePlan::Write {
                index: 0,
                entry: ComboEntry::default(),
            }
        );
    }

    #[test]
    fn layer_only_change_is_scheduled_for_device_write() {
        let mut changed = combo([0x0004, 0x0005, 0, 0], 0x0006);
        changed.layer = Some(2);
        let synced = [combo([0x0004, 0x0005, 0, 0], 0x0006)];

        assert_eq!(
            next_combo_write(std::slice::from_ref(&changed), &synced),
            ComboWritePlan::Write {
                index: 0,
                entry: changed,
            }
        );
    }

    #[test]
    fn only_changed_combo_slot_is_scheduled() {
        let unchanged = combo([0x0004, 0x0005, 0, 0], 0x0006);
        let changed = combo([0x0007, 0x0008, 0, 0], 0x0009);
        let previous = combo([0x0007, 0x0008, 0, 0], 0x000A);

        assert_eq!(
            next_combo_write(
                &[unchanged.clone(), changed.clone(), unchanged.clone()],
                &[unchanged.clone(), previous, unchanged]
            ),
            ComboWritePlan::Write {
                index: 1,
                entry: changed,
            }
        );
    }

    #[test]
    fn newer_edit_remains_pending_after_in_flight_write_completes() {
        let old = combo([0x0004, 0x0005, 0, 0], 0x0006);
        let requested = combo([0x0007, 0x0008, 0, 0], 0x0009);
        let latest = combo([0x000A, 0x000B, 0, 0], 0x000C);
        let mut synced = vec![old];

        let dirty =
            record_combo_write_success(std::slice::from_ref(&latest), &mut synced, 0, requested);

        assert!(dirty);
        assert_eq!(
            next_combo_write(std::slice::from_ref(&latest), &synced),
            ComboWritePlan::Write {
                index: 0,
                entry: latest,
            }
        );
    }
}
