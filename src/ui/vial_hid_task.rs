use super::*;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "universal_geometry_hid_diagnostic_tests.rs"]
mod universal_geometry_hid_diagnostic_tests;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub(super) struct UniversalGeometryWrite {
    device: crate::device::Device,
    generation: u64,
    packed: u32,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub(super) struct LayerNameWrite {
    pub(super) device: crate::device::Device,
    pub(super) device_key: String,
    pub(super) layout_id: String,
    pub(super) generation: u64,
    pub(super) layer: usize,
    pub(super) name: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn layer_name_write_error(language: crate::i18n::Language, error: &str) -> String {
    use super::application_layout_runtime::app_layout_text;
    let reason = match error {
        "device changed" => app_layout_text(language, "устройство изменилось", "device changed"),
        "device is busy" => app_layout_text(language, "устройство занято", "device is busy"),
        "device is disconnected" => {
            app_layout_text(language, "устройство отключено", "device is disconnected")
        }
        "layer data is not ready" => {
            app_layout_text(language, "данные слоя не готовы", "layer data is not ready")
        }
        "layer name readback mismatch" => app_layout_text(
            language,
            "прочитанное имя слоя не совпадает",
            "layer name readback mismatch",
        ),
        _ => error,
    };
    format!(
        "{}: {reason}",
        app_layout_text(language, "Имя слоя не сохранено", "Layer name not saved")
    )
}

impl EntropyApp {
    // Complete imports are transactional only on the host. Keep captured-target
    // uncertainty across earlier successful writes if a later layer fails, and
    // never treat a SET acknowledgement as proof of stored bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn write_complete_import_layer_names(&mut self, names: &[String]) -> Vec<usize> {
        if self.firmware != FirmwareProtocol::Vial {
            return Vec::new();
        }
        let Some(device) = self
            .selected_device
            .and_then(|i| self.device_manager.devices().get(i))
            .cloned()
        else {
            return vec![0];
        };
        let Some(device_key) = self.application_layout_device_key() else {
            return vec![0];
        };
        let generation = self.connection_generation;
        let mut confirmed = Vec::new();
        for (layer, name) in names.iter().enumerate().take(self.layer_count) {
            let qsid = 200 + layer as u16;
            if !self.supported_qmk_settings.contains(&qsid) {
                continue;
            }
            let Some(hid) = self.hid_device.as_ref() else {
                return vec![layer];
            };
            let expected = crate::hid::HidDevice::normalized_qmk_setting_string(name.trim());
            let Ok(current) = hid.get_qmk_setting_string(qsid) else {
                return vec![layer];
            };
            if current != expected {
                self.uncertain_layer_names.push(LayerNameWrite {
                    device: device.clone(),
                    device_key: device_key.clone(),
                    layout_id: crate::application_layouts::DEFAULT_APPLICATION_LAYOUT_ID.into(),
                    generation,
                    layer,
                    name: name.trim().into(),
                });
                if hid.set_qmk_setting_string(qsid, name.trim()).is_err()
                    || !matches!(hid.get_qmk_setting_string(qsid), Ok(actual) if actual == expected)
                {
                    return vec![layer];
                }
            }
            confirmed.push(layer);
        }
        self.uncertain_layer_names.retain(|r| {
            !(r.device_key == device_key
                && r.generation == generation
                && r.device.path == device.path
                && r.device.instance_token == device.instance_token
                && confirmed.contains(&r.layer))
        });
        for layer in confirmed {
            if layer < 16 {
                self.confirmed_firmware_layer_names |= 1u16 << layer;
            }
            // Publish the same verified name to both existing caches. Default
            // reconciliation reads layout.layer_names, not just self.layer_names;
            // leaving it stale can restore an old label after a successful import.
            let actual = crate::hid::HidDevice::normalized_qmk_setting_string(names[layer].trim());
            if let Some(name) = self.layer_names.get_mut(layer) {
                *name = actual.clone();
            }
            if let Some(name) = self.layout.as_mut().and_then(|l| l.layer_names.get_mut(layer)) {
                *name = actual;
            }
        }
        Vec::new()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn queue_universal_geometry_write(&mut self, packed: u32) {
        let Some(device) = self
            .selected_device
            .and_then(|i| self.device_manager.devices().get(i))
            .cloned()
        else {
            return;
        };
        self.pending_universal_geometry = Some(UniversalGeometryWrite {
            device,
            generation: self.connection_generation,
            packed,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn maybe_start_universal_geometry_write(&mut self, ctx: &egui::Context) {
        let Some(mut request) = self.pending_universal_geometry.clone() else {
            return;
        };
        if request.generation != self.connection_generation
            || !self
                .selected_device
                .and_then(|i| self.device_manager.devices().get(i))
                .is_some_and(|device| {
                    device.path == request.device.path
                        && device.instance_token == request.device.instance_token
                        && device.permits_hid_target(&request.device)
                })
        {
            self.pending_universal_geometry = None;
            return;
        }
        // Layout options share one packed word. Preserve later edits to other
        // fields while waiting for the owner; this is still the same session.
        request.packed = self.layout_options_value.unwrap_or(request.packed);
        match self.start_vial_hid_operation(ctx, VialHidOperation::UniversalGeometryWrite(request))
        {
            VialHidTaskStart::Started => self.pending_universal_geometry = None,
            VialHidTaskStart::Busy => {}
            VialHidTaskStart::NoDevice => {
                self.pending_universal_geometry = None;
                self.status_msg = "Universal Symbols: device is disconnected".into();
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn selected_layer_names_uncertain(&self) -> bool {
        let key = self.application_layout_device_key();
        self.uncertain_layer_names.iter().any(|r| {
            key.as_ref() == Some(&r.device_key)
                && self
                    .selected_device
                    .and_then(|i| self.device_manager.devices().get(i))
                    .is_some_and(|d| {
                        d.path == r.device.path
                            && d.instance_token == r.device.instance_token
                            && d.permits_hid_target(&r.device)
                    })
        })
    }

    // Explicit consumers may recover uncertainty with GET only. Repaints never
    // call this, and the host Default remains the user's draft, not a read cache.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn confirm_uncertain_layer_names(&mut self) -> anyhow::Result<()> {
        let key = self.application_layout_device_key();
        let requests: Vec<_> = self
            .uncertain_layer_names
            .iter()
            .filter(|r| {
                key.as_ref() == Some(&r.device_key)
                    && self
                        .selected_device
                        .and_then(|i| self.device_manager.devices().get(i))
                        .is_some_and(|d| {
                            d.path == r.device.path
                                && d.instance_token == r.device.instance_token
                                && d.permits_hid_target(&r.device)
                        })
            })
            .cloned()
            .collect();
        if requests.is_empty() {
            return Ok(());
        }
        anyhow::ensure!(
            !self.hid_write_task_active(),
            layer_name_write_error(self.app_settings.language, "device is busy")
        );
        for request in requests {
            anyhow::ensure!(self.selected_device.and_then(|i| self.device_manager.devices().get(i))
                .is_some_and(|d| d.path == request.device.path
                    && d.instance_token == request.device.instance_token
                    && d.permits_hid_target(&request.device)), layer_name_write_error(self.app_settings.language, "device changed"));
            let hid = self.hid_device.as_ref().ok_or_else(|| {
                anyhow::anyhow!(layer_name_write_error(self.app_settings.language, "device is disconnected"))
            })?;
            let actual = hid.get_qmk_setting_string(200 + request.layer as u16)
                .map_err(|error| {
                    anyhow::anyhow!(layer_name_write_error(self.app_settings.language, &error.to_string()))
                })?;
            if request.layer < 16 { self.confirmed_firmware_layer_names |= 1u16 << request.layer; }
            if let Some(name) = self.layer_names.get_mut(request.layer) { *name = actual.clone(); }
            if let Some(name) = self.layout.as_mut().and_then(|l| l.layer_names.get_mut(request.layer)) {
                *name = actual;
            }
            self.uncertain_layer_names.retain(|r| {
                r.device_key != request.device_key
                    || r.layer != request.layer
                    || r.generation != request.generation
                    || r.device.path != request.device.path
                    || r.device.instance_token != request.device.instance_token
            });
        }
        self.keycode_picker.layer_names = self.layer_names.clone();
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn maybe_start_layer_name_write(&mut self, ctx: &egui::Context) {
        while let Some(request) = self.pending_layer_name_writes.front() {
            let target_matches = request.generation == self.connection_generation
                && self.application_layout_device_key().as_ref() == Some(&request.device_key)
                && self
                    .selected_device
                    .and_then(|i| self.device_manager.devices().get(i))
                    .is_some_and(|device| {
                        device.path == request.device.path
                            && device.instance_token == request.device.instance_token
                            && device.permits_hid_target(&request.device)
                    });
            if !target_matches {
                self.status_msg =
                    layer_name_write_error(self.app_settings.language, "device changed");
                self.pending_layer_name_writes.pop_front();
                continue;
            }
            if self.hid_device.is_none() && !self.hid_write_task_owner_active() {
                self.status_msg =
                    layer_name_write_error(self.app_settings.language, "device is disconnected");
                self.pending_layer_name_writes.pop_front();
                continue;
            }
            // Required cold reads belong to this queue, including during exit.
            // Ordinary background admission may be blocked by the queued write.
            match self.deferred_device_load.layer_status(request.layer) {
                DeferredLoadStatus::NotLoaded => {
                    if let Some(context) = self.deferred_device_load.context.clone() {
                        let layer = request.layer;
                        let operation = VialHidOperation::Deferred(
                            super::device_deferred_load::DeferredLoadRequest::Layer {
                                layer,
                                context,
                            },
                        );
                        if self.start_vial_hid_operation(ctx, operation)
                            == VialHidTaskStart::Started
                        {
                            self.deferred_device_load
                                .set_layer_status(layer, DeferredLoadStatus::Loading);
                        }
                        break;
                    }
                    self.status_msg = layer_name_write_error(
                        self.app_settings.language,
                        "layer data is not ready",
                    );
                    self.pending_layer_name_writes.pop_front();
                    continue;
                }
                DeferredLoadStatus::Loading => break,
                DeferredLoadStatus::Failed(_) => {
                    self.status_msg = layer_name_write_error(
                        self.app_settings.language,
                        "layer data is not ready",
                    );
                    self.pending_layer_name_writes.pop_front();
                    continue;
                }
                _ => {}
            }
            let operation = VialHidOperation::LayerNameWrite(request.clone());
            if self.start_vial_hid_operation(ctx, operation) == VialHidTaskStart::Started {
                self.pending_layer_name_writes.pop_front();
            }
            break;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
const BATTERY_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5 * 60);
#[cfg(not(target_arch = "wasm32"))]
const BATTERY_VIEW_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(not(target_arch = "wasm32"))]
const BATTERY_VIEW_MIN_REFRESH_GAP: std::time::Duration = std::time::Duration::from_secs(10);
#[cfg(not(target_arch = "wasm32"))]
const BATTERY_REFRESH_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(not(target_arch = "wasm32"))]
const BATTERY_INCOMPLETE_REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);
#[cfg(not(target_arch = "wasm32"))]
const INITIAL_BATTERY_REFRESH_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg(not(target_arch = "wasm32"))]
fn battery_refresh_delay(battery: Option<crate::hid::BatteryHalves>) -> std::time::Duration {
    if battery.is_some_and(crate::hid::BatteryHalves::is_complete) {
        BATTERY_REFRESH_INTERVAL
    } else {
        BATTERY_INCOMPLETE_REFRESH_INTERVAL
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub(super) enum VialHidOperation {
    ResidentExportPreparation {
        source: super::entlayout::ResidentPreparationSource,
        deadline: std::time::Instant,
        import_backup: bool,
    },
    UniversalGeometryWrite(UniversalGeometryWrite),
    Sm62Fps { q: [u8;32], cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
    LayerNameWrite(LayerNameWrite),
    UnlockStart,
    UnlockPoll,
    Lock,
    Matrix {
        rows: usize,
        cols: usize,
        remember_ever_pressed: bool,
    },
    BatteryRefresh,
    BatteryStatusRefresh,
    KeyWrite {
        layer: usize,
        key_index: usize,
        row: u8,
        col: u8,
        old_binding: crate::keyboard::KeyBinding,
        binding: crate::keyboard::KeyBinding,
        is_undo: bool,
    },
    EncoderWrite {
        layer: usize,
        encoder_visual_index: usize,
        encoder_index: u8,
        direction: u8,
        old_keycode: u16,
        keycode: u16,
        is_undo: bool,
    },
    MacroWrite {
        macros: Vec<Vec<u8>>,
        revision: u64,
        capabilities: crate::action_support::Capabilities,
        macro_capabilities: crate::action_support::MacroCapabilities,
    },
    BackgroundUpload {
        path: std::path::PathBuf,
        fallback: [u8; 3],
        scale: crate::app::StandbyBackgroundScale,
    },
    BackgroundClear,
    BackgroundSpeed {
        old_percent: u16,
        percent: u16,
    },
    StartupImageUpload {
        path: std::path::PathBuf,
        fallback: [u8; 3],
    },
    StartupImageClear,
    PictogramLoad {
        preserve_editor: bool,
    },
    PictogramUpload {
        library: crate::app::PictogramLibrary,
    },
    PictogramSlotUpload {
        library: crate::app::PictogramLibrary,
        kind: crate::app::PictogramKind,
        slot: usize,
    },
    Deferred(super::device_deferred_load::DeferredLoadRequest),
    /// `--export-layout` from the console: the standalone export's read-only
    /// pipeline, run over this connection while it is lent.
    #[cfg(unix)]
    ConsoleExport {
        device: crate::device::Device,
        deadline: std::time::Instant,
        /// The console request it answers.
        request: u64,
    },
}

#[cfg(not(target_arch = "wasm32"))]
impl VialHidOperation {
    fn display_diagnostic_label(&self) -> Option<&'static str> {
        match self {
            Self::UnlockStart => Some("unlock-start"),
            Self::UnlockPoll => Some("unlock-poll"),
            Self::Lock => Some("lock"),
            Self::PictogramLoad { .. } => Some("pictogram-load"),
            Self::PictogramUpload { .. } => Some("pictogram-upload"),
            Self::PictogramSlotUpload { .. } => Some("pictogram-slot-upload"),
            _ => None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum VialHidOutcome {
    ResidentExportPrepared(String),
    UniversalGeometryWritten,
    Sm62Fps([u8;32]),
    LayerNameWritten(String),
    UnlockStarted {
        unlocked: bool,
        keys: Vec<(u8, u8)>,
    },
    UnlockPolled {
        unlocked: bool,
        in_progress: bool,
        counter: u8,
    },
    Locked,
    Matrix(Vec<bool>),
    Battery(Option<crate::hid::BatteryHalves>),
    KeyWritten,
    EncoderWritten,
    /// What of the macros the board does not run, by macro.
    MacrosWritten(Vec<(usize, crate::rynk::macros::MacroLoss)>),
    /// Nothing was written: the macros need more than the `capacity` the
    /// keyboard reported to this write.
    MacrosOverMemory {
        capacity: u16,
        error: String,
    },
    BackgroundUploaded(crate::app::standby_background::BackgroundUploadResult),
    BackgroundCleared,
    BackgroundCancelled {
        cleared: bool,
    },
    BackgroundSpeedSet,
    StartupImageUploaded(crate::app::standby_background::StartupImageUploadResult),
    StartupImageCleared,
    PictogramsLoaded(crate::app::PictogramLibrary),
    PictogramsUploaded(crate::app::PictogramLibrary),
    Deferred(super::device_deferred_load::DeferredLoadPayload),
    #[cfg(unix)]
    ConsoleExported(super::headless_export::Reply),
}

#[cfg(not(target_arch = "wasm32"))]
struct VialHidTaskResult {
    hid_device: Option<crate::device_session::DeviceSession>,
    operation: VialHidOperation,
    outcome: Result<VialHidOutcome, String>,
    disconnected: bool,
    generation: u64,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct VialHidTask {
    receiver: std::sync::mpsc::Receiver<VialHidTaskResult>,
    target: Option<crate::device::Device>,
    operation: VialHidOperation,
    generation: u64,
    progress: std::sync::Arc<std::sync::atomic::AtomicU32>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VialHidTaskStart {
    Started,
    Busy,
    NoDevice,
}

#[cfg(not(target_arch = "wasm32"))]
fn run_vial_hid_operation_with_progress(
    hid: &crate::device_session::DeviceSession,
    operation: VialHidOperation,
    progress: &std::sync::atomic::AtomicU32,
    cancel: &std::sync::atomic::AtomicBool,
) -> anyhow::Result<VialHidOutcome> {
    match operation {
        VialHidOperation::ResidentExportPreparation { source, deadline, import_backup } => {
            let prepare = || super::entlayout::prepare_gui_resident_document(hid, source, deadline, cancel);
            let output = if import_backup { hid.shared_output() } else { None };
            match output {
                Some(output) => output.with_host_output_paused(prepare),
                None => prepare(),
            }.map(VialHidOutcome::ResidentExportPrepared)
        }
        VialHidOperation::UniversalGeometryWrite(request) => {
            let hid = hid.require_vial()?;
            hid.set_layout_options(request.packed)?;
            let actual = hid.get_layout_options()?;
            anyhow::ensure!(
                actual == request.packed,
                "Universal Symbols readback mismatch: expected {}, got {}",
                request.packed,
                actual
            );
            Ok(VialHidOutcome::UniversalGeometryWritten)
        }
        VialHidOperation::Sm62Fps { q, cancel } => {
            anyhow::ensure!(!cancel.load(std::sync::atomic::Ordering::Acquire), "FPS measurement cancelled");
            hid.require_vial()?.usb_send(&q).map(VialHidOutcome::Sm62Fps)
        }
        VialHidOperation::LayerNameWrite(request) => {
            let qsid = 200 + request.layer as u16;
            hid.set_qmk_setting_string(qsid, &request.name)?;
            let actual = hid.get_qmk_setting_string(qsid)?;
            let expected = crate::hid::HidDevice::normalized_qmk_setting_string(&request.name);
            anyhow::ensure!(actual == expected, "layer name readback mismatch");
            Ok(VialHidOutcome::LayerNameWritten(actual))
        }
        VialHidOperation::UnlockStart => {
            let (unlocked, in_progress, keys) = hid.get_unlock_status_with_progress()?;
            if !unlocked && !in_progress {
                hid.unlock_start()?;
            }
            Ok(VialHidOutcome::UnlockStarted {
                unlocked: unlocked && !in_progress,
                keys,
            })
        }
        VialHidOperation::UnlockPoll => {
            let (unlocked, in_progress, counter) = hid.unlock_poll()?;
            Ok(VialHidOutcome::UnlockPolled {
                unlocked,
                in_progress,
                counter,
            })
        }
        VialHidOperation::Lock => {
            hid.lock()?;
            Ok(VialHidOutcome::Locked)
        }
        VialHidOperation::Matrix { rows, cols, .. } => hid
            .get_switch_matrix(rows, cols)
            .map(VialHidOutcome::Matrix),
        VialHidOperation::BatteryRefresh => hid.get_battery_halves().map(VialHidOutcome::Battery),
        VialHidOperation::BatteryStatusRefresh => hid
            .as_rynk()
            .ok_or_else(|| anyhow::anyhow!("Rynk battery status requires a Rynk connection"))?
            .cached_split_battery()
            .map(|battery| VialHidOutcome::Battery(Some(battery))),
        VialHidOperation::KeyWrite {
            layer,
            row,
            col,
            binding,
            ..
        } => hid
            .set_key_binding(layer as u8, row, col, binding)
            .map(|()| VialHidOutcome::KeyWritten),
        VialHidOperation::EncoderWrite {
            layer,
            encoder_index,
            direction,
            keycode,
            ..
        } => hid
            .set_encoder(layer as u8, encoder_index, direction, keycode)
            .map(|()| VialHidOutcome::EncoderWritten),
        VialHidOperation::MacroWrite { macros,
            capabilities,
            macro_capabilities,
            .. } => {
            let size = hid.get_macro_buffer_size()?;
            // Compare with GET from this exact serialized owner, not the dirty
            // editor. Approve the complete buffer before the first SET.
            let count = hid.get_macro_count()?;
            let previous = hid.get_macro_buffer(size, count)?;
            let previous = crate::hid::HidDevice::parse_macros(&previous, count);
            for (index, bytes) in macros.iter().enumerate() {
                if index >= usize::from(count) && !bytes.is_empty() {
                    anyhow::bail!("Macro slot exceeds the device's reported capacity");
                }
                super::action_admission::check_macro_assignments_with_policy(
                    capabilities,
                    macro_capabilities,
                    bytes,
                    previous.get(index).map(Vec::as_slice),
                )
                .map_err(anyhow::Error::msg)?;
            }
            // The size read here may be the first the editor learns: an
            // overflow comes back with it instead of as a failed write.
            let buffer = match hid.encode_macros(&macros, size) {
                Ok(buffer) => buffer,
                Err(error) => {
                    return Ok(VialHidOutcome::MacrosOverMemory {
                        capacity: size,
                        error: format!("{error:#}"),
                    })
                }
            };
            hid.set_macro_buffer(&buffer).map(VialHidOutcome::MacrosWritten)
        }
        VialHidOperation::BackgroundUpload {
            path,
            fallback,
            scale,
        } => hid
            .require_vial()?
            .upload_standby_background(&path, fallback, scale, progress, cancel)
            .map(|result| match result {
                Some(upload) => VialHidOutcome::BackgroundUploaded(upload),
                None => VialHidOutcome::BackgroundCancelled {
                    cleared: progress.load(std::sync::atomic::Ordering::Relaxed) >= 150,
                },
            }),
        VialHidOperation::BackgroundClear => {
            hid.require_vial()?.clear_standby_background()?;
            Ok(VialHidOutcome::BackgroundCleared)
        }
        VialHidOperation::BackgroundSpeed { percent, .. } => {
            hid.require_vial()?.set_standby_background_speed(percent)?;
            Ok(VialHidOutcome::BackgroundSpeedSet)
        }
        VialHidOperation::StartupImageUpload { path, fallback } => hid
            .require_vial()?
            .upload_startup_image(&path, fallback, progress)
            .map(VialHidOutcome::StartupImageUploaded),
        VialHidOperation::StartupImageClear => {
            hid.require_vial()?.clear_startup_image()?;
            Ok(VialHidOutcome::StartupImageCleared)
        }
        VialHidOperation::PictogramLoad { .. } => hid
            .require_vial()?
            .load_pictograms(progress)
            .map(VialHidOutcome::PictogramsLoaded),
        VialHidOperation::PictogramUpload { library } => hid
            .require_vial()?
            .upload_pictograms(library, progress)
            .map(VialHidOutcome::PictogramsUploaded),
        VialHidOperation::PictogramSlotUpload {
            library,
            kind,
            slot,
        } => hid
            .require_vial()?
            .upload_pictogram_slot(library, kind, slot, progress)
            .map(VialHidOutcome::PictogramsUploaded),
        VialHidOperation::Deferred(request) => {
            super::device_deferred_load::run_deferred_load(hid.require_vial()?, &request)
                .map(VialHidOutcome::Deferred)
        }
        #[cfg(unix)]
        VialHidOperation::ConsoleExport {
            device, deadline, ..
        } => Ok(VialHidOutcome::ConsoleExported(
            super::headless_export::export_lent_keyboard(hid.require_vial()?, device, deadline, cancel,
            ),
        )),
    }
}

#[cfg(test)]
fn run_vial_hid_operation(
    hid: &crate::device_session::DeviceSession,
    operation: VialHidOperation,
) -> anyhow::Result<VialHidOutcome> {
    let progress = std::sync::atomic::AtomicU32::new(0);
    run_vial_hid_operation_with_progress(
        hid,
        operation,
        &progress,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

impl EntropyApp {
    // A handle borrowed by a same-session worker is still a connection, not
    // a disconnect. Never lend that readiness to another selected instance.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn universal_geometry_connection_ready(&self) -> bool {
        self.hid_device.is_some()
            || self.vial_hid_task.as_ref().is_some_and(|task| {
                task.generation == self.connection_generation
                    && task.target.as_ref().is_some_and(|target| {
                        self.selected_device
                            .and_then(|i| self.device_manager.devices().get(i))
                            .is_some_and(|device| {
                                device.path == target.path
                                    && device.instance_token == target.instance_token
                                    && device.permits_hid_target(target)
                            })
                    })
            })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn schedule_initial_battery_refresh(&mut self) {
        self.next_battery_refresh_at = self
            .device_about_info
            .as_ref()
            .filter(|info| info.supports_battery_halves)
            .map(|_| std::time::Instant::now() + INITIAL_BATTERY_REFRESH_DELAY);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn schedule_battery_refresh_for_result(
        &mut self,
        battery: Option<crate::hid::BatteryHalves>,
    ) {
        self.next_battery_refresh_at = self
            .device_about_info
            .as_ref()
            .filter(|info| info.supports_battery_halves)
            .map(|info| {
                let delay = if info.battery_refresh_mode.is_view_driven() {
                    BATTERY_VIEW_REFRESH_INTERVAL
                } else {
                    battery_refresh_delay(battery)
                };
                std::time::Instant::now() + delay
            });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn maybe_start_periodic_battery_refresh(
        &mut self,
        ctx: &egui::Context,
        main_window_hidden_to_tray: bool,
        battery_view_attended: bool,
    ) {
        let Some(info) = self.device_about_info.as_ref().filter(|info| info.supports_battery_halves)
        else {
            self.battery_view_visible = false;
            return;
        };
        let mode = info.battery_refresh_mode;
        let view_driven = mode.is_view_driven();
        let reconnecting = self.bluetooth_reconnect_active();
        let visible =
            view_driven && !main_window_hidden_to_tray && !reconnecting && battery_view_attended;
        let was_visible = std::mem::replace(&mut self.battery_view_visible, visible);
        if main_window_hidden_to_tray || reconnecting || (view_driven && !visible) {
            return;
        }
        let now = std::time::Instant::now();
        let Some(next_refresh_at) = self.next_battery_refresh_at else {
            // A refresh in flight owns the next deadline.
            return;
        };
        // On return, refresh promptly unless we just read (or tried to read)
        // the battery. Brief tab/focus changes should not hammer the link.
        let resume_window = BATTERY_VIEW_REFRESH_INTERVAL - BATTERY_VIEW_MIN_REFRESH_GAP;
        let refresh_on_return = visible && !was_visible && next_refresh_at <= now + resume_window;
        if now < next_refresh_at && !refresh_on_return {
            ctx.request_repaint_after(next_refresh_at.saturating_duration_since(now));
            return;
        }
        if refresh_on_return {
            self.next_battery_refresh_at = Some(now);
        }

        if view_driven
            && (self.hid_write_lifecycle_busy() || self.unlock_open || self.vial_unlock_polling)
        {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
            return;
        }
        let operation = match mode {
            BatteryRefreshMode::RynkCached => VialHidOperation::BatteryStatusRefresh,
            BatteryRefreshMode::RynkMapped => VialHidOperation::BatteryRefresh,
            BatteryRefreshMode::Legacy => VialHidOperation::BatteryRefresh,
        };
        match self.start_vial_hid_operation(ctx, operation) {
            VialHidTaskStart::Started => {
                self.next_battery_refresh_at = None;
            }
            VialHidTaskStart::Busy => {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            VialHidTaskStart::NoDevice => {
                self.next_battery_refresh_at = Some(now + BATTERY_REFRESH_RETRY_INTERVAL);
                ctx.request_repaint_after(BATTERY_REFRESH_RETRY_INTERVAL);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn vial_hid_task_active(&self) -> bool {
        self.vial_hid_task.is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn vial_hid_background_layer_active(&self) -> bool {
        self.vial_hid_task.as_ref().is_some_and(|task| {
            matches!(
                &task.operation,
                VialHidOperation::Deferred(request) if request.is_background_layer()
            )
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn vial_hid_task_blocks_user_action(&self) -> bool {
        self.vial_hid_task.is_some() && !self.vial_hid_background_layer_active()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn cancel_background_upload(&self) {
        if let Some(task) = &self.vial_hid_task {
            if matches!(task.operation, VialHidOperation::BackgroundUpload { .. }) {
                task.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    /// Stops a console export whose console has gone; the connection comes
    /// back as soon as the export notices.
    #[cfg(unix)]
    pub(super) fn cancel_console_export(&self) {
        if let Some(task) = &self.vial_hid_task {
            if matches!(task.operation, VialHidOperation::ConsoleExport { .. }) {
                task.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn standby_background_upload_progress(&self) -> Option<f32> {
        self.vial_hid_task.as_ref().and_then(|task| {
            matches!(task.operation, VialHidOperation::BackgroundUpload { .. })
                .then(|| task.progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0)
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn startup_image_upload_progress(&self) -> Option<f32> {
        self.vial_hid_task.as_ref().and_then(|task| {
            matches!(task.operation, VialHidOperation::StartupImageUpload { .. })
                .then(|| task.progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0)
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn another_hid_owner_or_write_is_pending(&self) -> bool {
        self.layer_write_task.is_some()
            || self.combo_write_task.is_some()
            || self.settings_write_task.is_some()
            || self.qmk_settings_write_busy()
            || self.qmk_settings_write_pending()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_vial_hid_operation(
        &mut self,
        ctx: &egui::Context,
        operation: VialHidOperation,
    ) -> VialHidTaskStart {
        self.start_vial_hid_operation_with_runner(
            ctx,
            operation,
            run_vial_hid_operation_with_progress,
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_vial_hid_operation_with_runner(
        &mut self,
        ctx: &egui::Context,
        operation: VialHidOperation,
        run: impl FnOnce(
            &crate::device_session::DeviceSession,
            VialHidOperation,
            &std::sync::atomic::AtomicU32,
            &std::sync::atomic::AtomicBool,
        ) -> anyhow::Result<VialHidOutcome>
        + Send
        + 'static,
    ) -> VialHidTaskStart {
        // Capture strict recovery intent before moving the serialized owner to
        // the worker. Compatibility fallbacks cannot confirm uncertain data.
        let operation = match operation {
            VialHidOperation::Deferred(request) if
                request.layer().is_some_and(|layer| {
                    self.deferred_device_load.import_layer_unconfirmed(layer)
                })
                || request.section().is_some_and(|section| {
                    self.deferred_device_load.import_section_unconfirmed(section)
                }) => {
                VialHidOperation::Deferred(super::device_deferred_load::DeferredLoadRequest::Recovery(Box::new(request)),
                )
            }
            operation => operation,
        };
        if self.vial_hid_task.is_some() || self.another_hid_owner_or_write_is_pending() {
            return VialHidTaskStart::Busy;
        }
        let Some(hid_device) = self.hid_device.take() else {
            return VialHidTaskStart::NoDevice;
        };

        if matches!(operation, VialHidOperation::UnlockStart | VialHidOperation::UnlockPoll)
            && self.vial_unlock_event_pause.is_none()
        {
            self.vial_unlock_event_pause = hid_device.pause_application_event_polling();
        }

        if matches!(operation, VialHidOperation::PictogramLoad { .. }) {
            self.display_settings.pictograms.loading = true;
            self.display_settings.pictograms.load_failure = None;
        }
        // SET can mutate even when its acknowledgement or subsequent GET fails.
        // Invalidate before handing ownership to the worker, not on completion.
        if let VialHidOperation::LayerNameWrite(request) = &operation {
            self.uncertain_layer_names.retain(|old| {
                old.device_key != request.device_key
                    || old.layer != request.layer
                    || old.device.path != request.device.path
                    || old.device.instance_token != request.device.instance_token
            });
            self.uncertain_layer_names.push(request.clone());
        }
        let generation = self.connection_generation;
        let (sender, receiver) = std::sync::mpsc::channel();
        let repaint_ctx = ctx.clone();
        let task_operation = operation.clone();
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let worker_progress = progress.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let diagnostic_label = operation.display_diagnostic_label();
        if let Some(label) = diagnostic_label {
            let target = self
                .selected_device
                .and_then(|index| self.device_manager.devices().get(index))
                .map(|device| device.path.as_str());
            log::debug!(
                "Display operation started: {label} generation={generation} target={target:?}"
            );
        }
        #[cfg(test)]
        let config_root = super::app_storage::test_config_root();
        let event_pause = hid_device.pause_application_event_polling();
        std::thread::spawn(move || {
            let _event_pause = event_pause;
            // A console export runs a whole app here, which reads settings.
            #[cfg(test)]
            super::app_storage::adopt_test_config_root(config_root);
            let started = std::time::Instant::now();
            #[cfg(target_os = "macos")]
            let _hid_lock = hid_device.macos_hid_operation_lock();

            let outcome = run(
                &hid_device,
                operation.clone(),
                &worker_progress,
                &worker_cancel,
            );
            let disconnected = match &outcome {
                Err(error) => crate::hid::is_disconnect_error(error),
                // A lent export answers its console whatever became of the
                // connection; whether the connection survived it is told here.
                #[cfg(unix)]
                Ok(VialHidOutcome::ConsoleExported(_)) => !hid_device.is_transport_available(),
                Ok(_) => false,
            };
            if let Some(label) = diagnostic_label {
                match &outcome {
                    Ok(_) => log::debug!(
                        "Display operation completed: {label} generation={generation} elapsed_ms={}",
                        started.elapsed().as_millis(),
                    ),
                    Err(error) => log::debug!(
                        "Display operation failed: {label} generation={generation} elapsed_ms={} disconnected={disconnected} error={error:#}",
                        started.elapsed().as_millis(),
                    ),
                }
            }
            let hid_device = (!disconnected).then_some(hid_device);
            let outcome = outcome.map_err(|error| format!("{error:#}"));
            let _ = sender.send(VialHidTaskResult {
                hid_device,
                operation,
                outcome,
                disconnected,
                generation,
            });
            repaint_ctx.request_repaint();
        });
        self.vial_hid_task = Some(VialHidTask {
            target: self
                .selected_device
                .and_then(|i| self.device_manager.devices().get(i))
                .cloned(),
            receiver,
            operation: task_operation,
            generation,
            progress,
            cancel,
        });
        VialHidTaskStart::Started
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_vial_unlock(&mut self, ctx: &egui::Context) -> VialHidTaskStart {
        self.start_vial_hid_operation(ctx, VialHidOperation::UnlockStart)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_vial_unlock_poll(&mut self, ctx: &egui::Context) -> VialHidTaskStart {
        self.start_vial_hid_operation(ctx, VialHidOperation::UnlockPoll)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_vial_lock(&mut self, ctx: &egui::Context) -> VialHidTaskStart {
        self.start_vial_hid_operation(ctx, VialHidOperation::Lock)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_vial_matrix_poll(
        &mut self,
        ctx: &egui::Context,
        rows: usize,
        cols: usize,
        remember_ever_pressed: bool,
    ) -> VialHidTaskStart {
        self.start_vial_hid_operation(
            ctx,
            VialHidOperation::Matrix {
                rows,
                cols,
                remember_ever_pressed,
            },
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn maybe_start_macro_write(&mut self, ctx: &egui::Context) {
        if !self.keycode_picker.macros_dirty
            || self.keycode_picker.is_open()
            || self.hid_write_task_active()
            || self.keycode_picker.macro_attempted_revision
                == Some(self.keycode_picker.macro_edit_revision)
        {
            return;
        }
        if self.unlock_open || self.vial_unlock_polling {
            return;
        }
        if self.is_vial_locked() {
            // Preserve the dirty edit for an explicit unlock; do not reopen a
            // cancelled preflight just because the picker closed.
            return;
        }

        let revision = self.keycode_picker.macro_edit_revision;
        if let Some((used, capacity)) = self
            .macro_memory_use()
            .filter(|(used, capacity)| used > capacity)
        {
            // The firmware cannot hold these macros; keep the edit dirty so
            // shortening them retries, and do not spend a round trip on it.
            self.keycode_picker.macro_attempted_revision = Some(revision);
            self.status_msg = crate::i18n::tr_catalog_format(
                self.app_settings.language,
                "status_messages.macro_memory_full",
                &[
                    ("used", &used.to_string()),
                    ("capacity", &capacity.to_string()),
                ],
            );
            return;
        }
        let operation = VialHidOperation::MacroWrite {
            macros: self.keycode_picker.macro_texts.clone(),
            revision,
            capabilities: self.keycode_picker.action_capabilities(),
            macro_capabilities: self.keycode_picker.macro_capabilities(),
        };
        match self.start_vial_hid_operation(ctx, operation) {
            VialHidTaskStart::Started => {
                // A later edit can set this again while the snapshot is being
                // written; completion must not clear that newer dirty state.
                self.keycode_picker.macros_dirty = false;
                self.keycode_picker.macro_attempted_revision = Some(revision);
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "status_messages.macros_saving",
                )
                .into();
            }
            VialHidTaskStart::Busy => {}
            VialHidTaskStart::NoDevice => {
                self.keycode_picker.macro_attempted_revision = Some(revision);
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "status_messages.macro_write_error",
                    &[("error", "device handle is not available")],
                );
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn cancel_gui_resident_worker(&self) {
        if let Some(task) = &self.vial_hid_task {
            if matches!(task.operation, VialHidOperation::ResidentExportPreparation { .. }) {
                task.cancel.store(true, std::sync::atomic::Ordering::Release);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_vial_hid_task(&mut self, ctx: &egui::Context) {
        self.maybe_start_gui_entlayout_preparation(ctx);
        self.poll_vial_hid_task_with_settings_save(ctx, save_app_settings);
        self.maybe_start_layer_name_write(ctx);
        self.maybe_start_universal_geometry_write(ctx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll_vial_hid_task_with_settings_save(
        &mut self,
        ctx: &egui::Context,
        save_settings: impl FnOnce(&AppSettings),
    ) {
        let received = match self.vial_hid_task.as_ref() {
            Some(task) => task.receiver.try_recv(),
            None => return,
        };

        let result = match received {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                let task = self
                    .vial_hid_task
                    .take()
                    .expect("Keyboard HID task checked above");
                if task.generation == self.connection_generation {
                    self.hid_device = None;
                    self.finish_vial_hid_error(
                        task.operation,
                        "Keyboard HID worker stopped".to_owned(),
                        true,
                    );
                }
                self.resume_pending_device_connect();
                return;
            }
        };

        // Never return a borrowed handle (or its completion) to a different
        // selected physical instance, even if selection changed before the
        // connection generation was advanced.
        let target_matches = self
            .vial_hid_task
            .as_ref()
            .and_then(|task| task.target.as_ref())
            .is_none_or(|target| {
                self.selected_device
                    .and_then(|i| self.device_manager.devices().get(i))
                    .is_some_and(|device| {
                        device.path == target.path
                            && device.instance_token == target.instance_token
                            && device.permits_hid_target(target)
                    })
            });
        self.vial_hid_task = None;
        if result.generation != self.connection_generation || !target_matches {
            if matches!(result.operation, VialHidOperation::ResidentExportPreparation { .. }) {
                self.fail_gui_entlayout_preparation("Keyboard owner changed".into());
            }
            return;
        }

        self.hid_device = result.hid_device;
        match result.outcome {
            Ok(VialHidOutcome::ResidentExportPrepared(json)) => {
                self.finish_gui_entlayout_preparation(json)
            }
            // The UI already shows the latest choice. An older completion must
            // never replace a newer pending edit.
            Ok(VialHidOutcome::UniversalGeometryWritten) => {}
            Ok(VialHidOutcome::Sm62Fps(reply)) => {
                if let VialHidOperation::Sm62Fps { q, .. } = result.operation { self.finish_sm62_fps(q,Ok(reply)); }
            }
            Ok(VialHidOutcome::LayerNameWritten(actual)) => {
                if let VialHidOperation::LayerNameWrite(request) = result.operation {
                    if !self
                        .selected_device
                        .and_then(|i| self.device_manager.devices().get(i))
                        .is_some_and(|device| {
                            device.path == request.device.path
                                && device.instance_token == request.device.instance_token
                                && device.permits_hid_target(&request.device)
                        })
                    {
                        return;
                    }
                    if request.layer < 16 { self.confirmed_firmware_layer_names |= 1u16 << request.layer; }
                    // Completion belongs to the captured Default, never the
                    // profile selected while HID was borrowed by this worker.
                    if let Some(name) = self.layer_names.get_mut(request.layer) {
                        *name = actual.clone();
                    }
                    if let Some(layout) = self.layout.as_mut() {
                        if let Some(name) = layout.layer_names.get_mut(request.layer) {
                            *name = actual.clone();
                        }
                    }
                    self.uncertain_layer_names.retain(|old| {
                        old.device_key != request.device_key
                            || old.layer != request.layer
                            || old.generation != request.generation
                            || old.device.path != request.device.path
                            || old.device.instance_token != request.device.instance_token
                    });
                    if !self.selected_layer_names_uncertain() {
                        save_layer_names(&self.layer_names, &self.current_device_name);
                    }
                    if let Some(profile) = self
                        .app_settings
                        .application_layouts
                        .get_mut(&request.device_key)
                        .and_then(|s| s.layouts.get_mut(&request.layout_id))
                    {
                        if profile.layer_names.get(request.layer) == Some(&request.name) {
                            profile.set_layer_name(request.layer, actual);
                            save_settings(&self.app_settings);
                        }
                    }
                }
            }
            Ok(VialHidOutcome::UnlockStarted { unlocked, keys }) => {
                self.finish_vial_unlock_start(unlocked, keys);
            }
            Ok(VialHidOutcome::UnlockPolled {
                unlocked,
                in_progress,
                counter,
            }) => {
                self.finish_vial_unlock_poll(unlocked, in_progress, counter);
            }
            Ok(VialHidOutcome::Locked) => {
                self.finish_vial_lock();
            }
            Ok(VialHidOutcome::Matrix(pressed)) => {
                let remember_ever_pressed = match &result.operation {
                    VialHidOperation::Matrix {
                        remember_ever_pressed,
                        ..
                    } => *remember_ever_pressed,
                    _ => false,
                };
                self.finish_matrix_tester_poll(pressed, remember_ever_pressed);
                if self.app_settings.sticky_layout_window {
                    ctx.request_repaint_of(
                        super::layout_indicator_window::sticky_layout_viewport_id(),
                    );
                }
            }
            Ok(VialHidOutcome::Battery(battery)) => {
                if let Some(info) = self.device_about_info.as_mut() {
                    info.battery_halves = battery;
                }
                self.schedule_battery_refresh_for_result(battery);
            }
            Ok(VialHidOutcome::KeyWritten) => {
                if let VialHidOperation::KeyWrite {
                    layer,
                    key_index,
                    old_binding,
                    binding,
                    is_undo,
                    ..
                } = result.operation
                {
                    self.finish_keycode_write(layer, key_index, old_binding, binding, is_undo);
                }
            }
            Ok(VialHidOutcome::EncoderWritten) => {
                if let VialHidOperation::EncoderWrite {
                    layer,
                    encoder_visual_index,
                    encoder_index,
                    direction,
                    old_keycode,
                    keycode,
                    is_undo,
                } = result.operation
                {
                    self.finish_encoder_write(
                        layer,
                        encoder_visual_index,
                        encoder_index,
                        direction,
                        old_keycode,
                        keycode,
                        is_undo,
                    );
                }
            }
            Ok(VialHidOutcome::MacrosWritten(losses)) => {
                let VialHidOperation::MacroWrite { revision, .. } = &result.operation else {
                    unreachable!("macro outcome must come from a macro write operation");
                };
                if self.keycode_picker.macro_edit_revision == *revision {
                    self.keycode_picker.mark_macros_clean();
                }
                let language = self.app_settings.language;
                self.status_msg =
                    crate::i18n::tr_catalog(language, "status_messages.macros_saved").into();
                if !losses.is_empty() {
                    // As an import would: the editor still shows what the
                    // board left out, so say it where it is seen.
                    let message =
                        crate::rynk::entlayout::describe_macro_write_losses(language, &losses);
                    log::warn!("{message}");
                    self.import_report_title = crate::i18n::tr_catalog(
                        language,
                        "status_messages.macros_saved_with_losses_title",
                    )
                    .into();
                    self.import_report_body = message;
                    self.import_report_open = true;
                }
            }
            Ok(VialHidOutcome::MacrosOverMemory { capacity, error }) => {
                let VialHidOperation::MacroWrite { revision, .. } = &result.operation else {
                    unreachable!("macro outcome must come from a macro write operation");
                };
                // With the memory known, the edit reads as over it: it stays
                // to be shortened and no longer counts as a pending write.
                if let Some(info) = self.device_about_info.as_mut() {
                    info.macro_memory_bytes = Some(capacity);
                }
                self.keycode_picker.macros_dirty = true;
                self.keycode_picker.macro_attempted_revision =
                    (self.keycode_picker.macro_edit_revision == *revision).then_some(*revision);
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "status_messages.macro_write_error",
                    &[("error", &error)],
                );
            }
            Ok(VialHidOutcome::BackgroundUploaded(upload)) => {
                self.app_settings.standby_background_source_path = Some(upload.source_path.clone());
                save_settings(&self.app_settings);
                self.display_settings.clock_background_kind = upload.kind;
                self.display_settings.clock_background_frames = upload.frame_count;
                self.display_settings.clock_background_bytes = upload.total_size;
                self.display_settings.clock_background_file_name = Some(upload.file_name);
                self.display_settings.clock_background_preview = Some(upload.preview);
                self.display_settings.clock_background_preview_revision = self
                    .display_settings
                    .clock_background_preview_revision
                    .wrapping_add(1);
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.background_uploaded",
                )
                .into();
            }
            Ok(VialHidOutcome::BackgroundCancelled { cleared: false }) => {
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.upload_cancelled",
                )
                .into();
            }
            Ok(
                VialHidOutcome::BackgroundCleared
                | VialHidOutcome::BackgroundCancelled { cleared: true },
            ) => {
                self.display_settings.clock_background_kind = 0;
                self.display_settings.clock_background_frames = 0;
                self.display_settings.clock_background_bytes = 0;
                self.display_settings.clock_background_file_name = None;
                self.display_settings.clock_background_preview = None;
                self.display_settings.clock_background_preview_revision = self
                    .display_settings
                    .clock_background_preview_revision
                    .wrapping_add(1);
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    if matches!(result.operation, VialHidOperation::BackgroundUpload { .. }) {
                        "display_settings.upload_cancelled"
                    } else {
                        "display_settings.background_cleared"
                    },
                )
                .into();
            }
            Ok(VialHidOutcome::BackgroundSpeedSet) => {
                let VialHidOperation::BackgroundSpeed { percent, .. } = result.operation else {
                    unreachable!("background speed outcome must come from a speed operation");
                };
                self.display_settings.clock_background_speed_percent = percent;
                self.display_settings
                    .confirmed_clock_background_speed_percent = percent;
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.background_speed_saved",
                )
                .into();
            }
            Ok(VialHidOutcome::StartupImageUploaded(upload)) => {
                self.display_settings.startup_image_present = true;
                self.display_settings.startup_image_bytes = upload.total_size;
                self.display_settings.startup_image_file_name = Some(upload.file_name);
                self.display_settings.startup_image_preview_rgba = upload.preview_rgba;
                self.display_settings.startup_image_preview_revision = self
                    .display_settings
                    .startup_image_preview_revision
                    .wrapping_add(1);
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.startup_image_uploaded",
                )
                .into();
            }
            Ok(VialHidOutcome::StartupImageCleared) => {
                self.display_settings.startup_image_present = false;
                self.display_settings.startup_image_bytes = 0;
                self.display_settings.startup_image_file_name = None;
                self.display_settings.startup_image_preview_rgba.clear();
                self.display_settings.startup_image_preview_revision = self
                    .display_settings
                    .startup_image_preview_revision
                    .wrapping_add(1);
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.startup_image_cleared",
                )
                .into();
            }
            Ok(VialHidOutcome::PictogramsLoaded(library)) => {
                self.display_settings.pictograms.load_failure = None;
                self.display_settings.pictograms.supported = Some(true);
                self.display_settings.pictograms.loaded = true;
                self.display_settings.pictograms.loading = false;
                self.display_settings.pictograms.library = library;
                self.display_settings.pictograms.preserve_editor_on_load = false;
                if !matches!(
                    result.operation,
                    VialHidOperation::PictogramLoad {
                        preserve_editor: true
                    }
                ) {
                    self.restore_pictogram_editor_from_device();
                }
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.pictograms_loaded",
                )
                .into();
            }
            Ok(VialHidOutcome::PictogramsUploaded(library)) => {
                self.display_settings.pictograms.load_failure = None;
                self.display_settings.pictograms.preserve_editor_on_load = false;
                self.display_settings.pictograms.supported = Some(true);
                self.display_settings.pictograms.loaded = true;
                self.display_settings.pictograms.loading = false;
                self.display_settings.pictograms.saving = false;
                self.display_settings.pictograms.library = library;
                self.status_msg = crate::i18n::tr_catalog(
                    self.app_settings.language,
                    "display_settings.pictograms_saved",
                )
                .into();
            }
            Ok(VialHidOutcome::Deferred(payload)) => {
                if matches!(
                    &result.operation,
                    VialHidOperation::Deferred(request) if request.is_background_layer()
                ) {
                    self.deferred_device_load.mark_background_layer_finished();
                }
                self.finish_deferred_device_load(payload);
            }
            #[cfg(unix)]
            Ok(VialHidOutcome::ConsoleExported(reply)) => {
                if let VialHidOperation::ConsoleExport { request, .. } = result.operation {
                    self.finish_console_export(request, reply);
                }
                if result.disconnected {
                    // The export lost the connection it borrowed: recover it
                    // as after any operation's disconnect.
                    self.finish_vial_hid_error(
                        result.operation,
                        "HID device disconnected during a console export".to_owned(),
                        true,
                    );
                }
            }
            Err(error) => {
                self.finish_vial_hid_error(result.operation, error, result.disconnected);
            }
        }

        self.continue_pending_settings_writes(ctx);
        self.resume_pending_device_connect();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_keycode_write(
        &mut self,
        layer: usize,
        key_index: usize,
        old_binding: crate::keyboard::KeyBinding,
        binding: crate::keyboard::KeyBinding,
        is_undo: bool,
    ) {
        if let Some(layout) = self.layout.as_mut() {
            layout.set_key_binding(layer, key_index, binding);
        }
        if !is_undo {
            self.undo_stack.push(UndoAction::Key {
                layer,
                key_idx: key_index,
                old_binding,
            });
        }
        self.refresh_layer_picker_content_flags();
        self.status_msg = "✓ Saved".into();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    fn finish_encoder_write(
        &mut self,
        layer: usize,
        encoder_visual_index: usize,
        encoder_index: u8,
        direction: u8,
        old_keycode: u16,
        keycode: u16,
        is_undo: bool,
    ) {
        if let Some(layout) = self.layout.as_mut() {
            layout.set_encoder_keycode(layer, encoder_visual_index, keycode);
        }
        if !is_undo {
            self.undo_stack.push(UndoAction::Encoder {
                layer,
                encoder_visual_idx: encoder_visual_index,
                old_kc: old_keycode,
            });
        }
        self.status_msg = format!(
            "Assigned encoder {encoder_index} direction {direction} on layer {}",
            layer + 1
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn rollback_single_write(&mut self, operation: &VialHidOperation) {
        match operation {
            VialHidOperation::KeyWrite {
                layer,
                key_index,
                old_binding,
                binding,
                is_undo,
                ..
            } => {
                if let Some(layout) = self.layout.as_mut() {
                    if layout.get_key_binding(*layer, *key_index) == *binding {
                        layout.set_key_binding(*layer, *key_index, *old_binding);
                    }
                }
                if *is_undo {
                    self.undo_stack.push(UndoAction::Key {
                        layer: *layer,
                        key_idx: *key_index,
                        old_binding: *binding,
                    });
                }
                self.refresh_layer_picker_content_flags();
            }
            VialHidOperation::EncoderWrite {
                layer,
                encoder_visual_index,
                old_keycode,
                keycode,
                is_undo,
                ..
            } => {
                if let Some(layout) = self.layout.as_mut() {
                    if layout.get_encoder_keycode(*layer, *encoder_visual_index) == *keycode {
                        layout.set_encoder_keycode(*layer, *encoder_visual_index, *old_keycode);
                    }
                }
                if *is_undo {
                    self.undo_stack.push(UndoAction::Encoder {
                        layer: *layer,
                        encoder_visual_idx: *encoder_visual_index,
                        old_kc: *keycode,
                    });
                }
            }
            _ => {}
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_vial_lock(&mut self) {
        self.vial_unlocked = Some(false);
        // A protected settings page must not remain interactive after lock.
        self.main_menu_tab = MainMenuTab::Keyboard;
        self.matrix_tester_pressed.clear();
        self.matrix_tester_unlock_prompted = false;
        self.matrix_tester_lock_checked = false;
        if self.app_settings.sticky_layout_window {
            self.app_settings.sticky_layout_window = false;
            self.pending_layout_indicator_open_after_unlock = false;
            self.sticky_layout_last_size = None;
            save_app_settings(&self.app_settings);
            self.status_msg = crate::i18n::tr_catalog(
                self.app_settings.language,
                "ui.sticky_layout_closed_due_to_lock",
            )
            .into();
        } else {
            self.status_msg =
                crate::i18n::tr_catalog(self.app_settings.language, "dynamic_status.device_locked")
                    .into();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_vial_hid_error(
        &mut self,
        operation: VialHidOperation,
        error: String,
        disconnected: bool,
    ) {
        if matches!(&operation, VialHidOperation::ResidentExportPreparation { .. }) {
            self.fail_gui_entlayout_preparation(error.clone());
        }
        if let VialHidOperation::Sm62Fps { q, .. } = &operation { self.finish_sm62_fps(*q,Err(error.clone())); }
        match &operation {
            VialHidOperation::PictogramLoad { .. } => {
                self.display_settings.pictograms.loading = false;
                self.display_settings.pictograms.load_failure =
                    Some((self.connection_generation, error.clone()));
                // Only the QUERY's explicit command/format rejection establishes
                // unsupported storage (these errors originate in load_pictograms).
                // Status/transport/read failures leave capability unconfirmed so
                // Choose can retry, but loaded=false still prevents assignments.
                if self.display_settings.pictograms.supported != Some(true)
                    && matches!(
                        error.as_str(),
                        "pictogram command 0xC0 is unsupported" | "unsupported pictogram format"
                    )
                {
                    self.display_settings.pictograms.supported = Some(false);
                }
            }
            VialHidOperation::PictogramUpload { .. }
            | VialHidOperation::PictogramSlotUpload { .. } => {
                let pictograms = &mut self.display_settings.pictograms;
                // Flash/transport errors can leave even the old library uncertain.
                // Invalidate the device snapshot, not the user's editor; the next
                // storage read preserves that editor and confirms the actual bytes.
                pictograms.loaded = false;
                pictograms.loading = false;
                pictograms.saving = false;
                pictograms.load_failure = None;
                pictograms.preserve_editor_on_load = true;
                pictograms.library = PictogramLibrary::default();
                pictograms.upload_due = None;
            }
            #[cfg(unix)]
            VialHidOperation::ConsoleExport { request, .. } => {
                self.finish_console_export(
                    *request,
                    super::headless_export::Reply::Failed {
                        message: format!("The export stopped: {error}"),
                    },
                );
            }
            _ => {}
        }

        if let VialHidOperation::MacroWrite { revision, .. } = &operation {
            self.keycode_picker.macros_dirty = true;
            self.keycode_picker.macro_attempted_revision =
                (self.keycode_picker.macro_edit_revision == *revision).then_some(*revision);
            self.status_msg = crate::i18n::tr_catalog_format(
                self.app_settings.language,
                "status_messages.macro_write_error",
                &[("error", &error)],
            );
        }

        if matches!(
            &operation,
            VialHidOperation::KeyWrite { .. } | VialHidOperation::EncoderWrite { .. }
        ) {
            self.rollback_single_write(&operation);
            self.status_msg = match operation {
                VialHidOperation::EncoderWrite { .. } => {
                    format!("Set encoder failed: {error}")
                }
                _ => format!("Write error: {error}"),
            };
            if disconnected && !self.begin_bluetooth_reconnect(error.clone()) {
                self.clear_connected_keyboard_state(error);
            }
            return;
        }

        if disconnected {
            // Connection cleanup owns device state, but an uncertain write must
            // not erase the user's independent editor. Carry the invalidated
            // snapshot through cleanup; never restore a confirmed device library.
            let draft = matches!(
                operation,
                VialHidOperation::PictogramUpload { .. }
                    | VialHidOperation::PictogramSlotUpload { .. }
                    | VialHidOperation::PictogramLoad {
                        preserve_editor: true
                    }
            )
            .then(|| {
                let mut draft = std::mem::take(&mut self.display_settings.pictograms);
                draft.supported = None;
                draft.loaded = false;
                draft.loading = false;
                draft.saving = false;
                draft.library = PictogramLibrary::default();
                draft
            });
            if !self.begin_bluetooth_reconnect(error.clone()) {
                self.clear_connected_keyboard_state(error);
            }
            if let Some(draft) = draft {
                self.display_settings.pictograms = draft;
            }
            return;
        }

        match operation {
            VialHidOperation::UniversalGeometryWrite(_) => {
                self.status_msg = format!("Universal Symbols: {error}");
            }
            VialHidOperation::ResidentExportPreparation { .. } => {
                self.fail_gui_entlayout_preparation(error)
            }
            VialHidOperation::Sm62Fps { .. } => {} // Session already recorded its terminal error above.
            VialHidOperation::UnlockStart => self.fail_vial_unlock_start(error),
            VialHidOperation::LayerNameWrite(_) => {
                self.status_msg = layer_name_write_error(self.app_settings.language, &error);
            }
            VialHidOperation::UnlockPoll => self.fail_vial_unlock_poll(error),
            VialHidOperation::Lock => {
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "dynamic_status.lock_failed",
                    &[("error", &error)],
                );
            }
            VialHidOperation::Matrix { .. } => self.fail_matrix_tester_poll(error),
            VialHidOperation::BatteryRefresh | VialHidOperation::BatteryStatusRefresh => {
                log::warn!("Battery refresh failed: {error}");
                if matches!(operation, VialHidOperation::BatteryStatusRefresh) {
                    if let Some(battery) = self.device_about_info.as_mut().and_then(|info| info.battery_halves.as_mut()) {
                        battery.usb_powered = [None; 2];
                    }
                }
                self.next_battery_refresh_at =
                    Some(std::time::Instant::now() + BATTERY_REFRESH_RETRY_INTERVAL);
            }
            VialHidOperation::KeyWrite { .. } | VialHidOperation::EncoderWrite { .. } => {
                unreachable!("single writes are handled before disconnect processing")
            }
            VialHidOperation::MacroWrite { .. } => {
                // The localized error and edit-gated dirty state were set above.
            }
            VialHidOperation::BackgroundUpload { .. } | VialHidOperation::BackgroundClear => {
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "display_settings.background_error",
                    &[("error", &error)],
                );
            }
            VialHidOperation::BackgroundSpeed { old_percent, .. } => {
                self.display_settings.clock_background_speed_percent = old_percent;
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "display_settings.background_speed_error",
                    &[("error", &error)],
                );
            }
            VialHidOperation::StartupImageUpload { .. } | VialHidOperation::StartupImageClear => {
                self.status_msg = crate::i18n::tr_catalog_format(
                    self.app_settings.language,
                    "display_settings.startup_image_error",
                    &[("error", &error)],
                );
            }
            VialHidOperation::PictogramLoad { .. } => {
                self.status_msg = format!(
                    "{}: {error}",
                    crate::i18n::tr_catalog(
                        self.app_settings.language,
                        "display_settings.pictograms_firmware_required",
                    )
                );
            }
            VialHidOperation::PictogramUpload { .. }
            | VialHidOperation::PictogramSlotUpload { .. } => {
                self.status_msg = format!(
                    "{}: {error}",
                    crate::i18n::tr_catalog(
                        self.app_settings.language,
                        "display_settings.pictograms_status",
                    )
                );
            }
            VialHidOperation::Deferred(request) => {
                log::warn!("Deferred Bluetooth device load failed: {error}");
                if request.is_background_layer() {
                    self.deferred_device_load.mark_background_layer_finished();
                }
                self.fail_deferred_device_load(&request, error);
            }
            // Answered before the disconnect handling.
            #[cfg(unix)]
            VialHidOperation::ConsoleExport { .. } => {}
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn deferred_vial_hid_task_blocks_keyboard(&self) -> bool {
        self.vial_hid_task
            .as_ref()
            .map(|task| match &task.operation {
                VialHidOperation::Deferred(request) => request.blocks_keyboard(),
                _ => false,
            })
            .unwrap_or(false)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod repeat_lifecycle_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32};
    use std::time::{Duration, Instant};

    fn app() -> (EntropyApp, egui::Context, crate::hid::TestHidRecorder) {
        let mut app = EntropyApp::new_inert_for_test();
        assert!(app.device_manager.devices().is_empty());
        assert!(matches!(app.update_check, UpdateCheckState::Idle));
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.app_settings.language = crate::i18n::Language::Russian;
        app.display_settings.supported = true;
        app.display_settings.clock_settings_supported = true;
        app.display_settings.clock_background_asset_supported = true;
        app.display_settings.pictograms.supported = Some(true);
        app.display_settings.pictograms.loaded = true;
        app.keycode_picker.macro_count = 4;
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        for family in ["display_preview", "clock_montserrat"] {
            fonts.families.insert(
                egui::FontFamily::Name(family.into()),
                fonts.families[&egui::FontFamily::Proportional].clone(),
            );
        }
        ctx.set_fonts(fonts);
        (app, ctx, recorder)
    }

    fn frame(
        app: &mut EntropyApp,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        crate::app::discard_texture_deltas(ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 1000.0),
                )),
                events,
                ..Default::default()
            },
            |ui| app.draw_display_settings_page(ui, ui.max_rect()),
        ))
    }

    fn text_position(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing rendered text: {label}"))
    }

    fn tab(app: &mut EntropyApp, ctx: &egui::Context, label: &str) {
        let output = frame(app, ctx, Vec::new());
        let pos = text_position(&output, label);
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }

    fn poll(app: &mut EntropyApp, ctx: &egui::Context, saved: &mut usize) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.vial_hid_task_active() {
            assert!(
                Instant::now() < deadline,
                "same-session worker did not finish"
            );
            app.poll_vial_hid_task_with_settings_save(ctx, |_| *saved += 1);
            frame(app, ctx, Vec::new());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn repeat_lifecycle_two_pictogram_uploads_use_one_app_and_remain_renderable() {
        let (mut app, ctx, recorder) = app();
        tab(&mut app, &ctx, "Пиктограммы");
        let generation = app.connection_generation;
        let mut saved = 0;
        for byte in [0xAA, 0x55] {
            recorder.respond_with(test_pictogram_upload_responses(true, 0));
            app.display_settings.pictograms.source_levels =
                pictogram_bitmap_levels(&[byte; PICTOGRAM_BYTES]);
            assert!(app.apply_current_pictogram(&ctx));
            frame(&mut app, &ctx, Vec::new());
            poll(&mut app, &ctx, &mut saved);
            assert_eq!(app.connection_generation, generation);
            assert!(app.hid_device.is_some());
            assert!(app.display_settings.pictograms.loaded);
            assert!(!app.display_settings.pictograms.loading);
            assert!(!app.vial_hid_task_blocks_user_action());
            let output = frame(&mut app, &ctx, Vec::new());
            text_position(&output, "Выбрать");
            tab(&mut app, &ctx, "Выбрать");
            assert!(
                egui::Popup::is_any_open(&ctx),
                "Select did not reopen after upload"
            );
            egui::Popup::close_all(&ctx);
        }
        assert_eq!(saved, 0);
        assert_eq!(
            recorder.requests().iter().filter(|r| r[0] == 0xC9).count(),
            2
        );
    }

    fn directory() -> tempfile::TempDir {
        let root = std::env::var_os("ENTROPY_TEST_ARTIFACT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        tempfile::Builder::new()
            .prefix("repeat-lifecycle-")
            .tempdir_in(root)
            .unwrap()
    }

    #[test]
    fn repeat_lifecycle_failed_recovery_read_stops_until_explicit_retry() {
        let (mut app, ctx, recorder) = app();
        tab(&mut app, &ctx, "Пиктограммы");
        let before = app.display_settings.pictograms.library.clone();
        app.display_settings.pictograms.editor_name = "Unsaved draft".into();
        let draft = app.display_settings.pictograms.source_levels.clone();
        recorder.respond_with(test_pictogram_upload_responses(true, 4));
        // A real firmware error on the automatic recovery QUERY, not a timeout
        // or an unsupported capability. Known support must remain known.
        let mut read_error = [0; 32];
        read_error[0] = 0xC0;
        read_error[1] = 4;
        recorder.respond_with([read_error]);
        assert!(app.apply_current_pictogram(&ctx));
        for _ in 0..30 {
            app.poll_vial_hid_task_with_settings_save(&ctx, |_| panic!("no settings write"));
            frame(&mut app, &ctx, Vec::new());
            std::thread::sleep(Duration::from_millis(2));
        }
        let queries = recorder.requests().iter().filter(|r| r[0] == 0xC0).count();
        assert_eq!(
            queries, 2,
            "upload QUERY + one recovery QUERY, not a render-driven retry loop"
        );
        assert!(!app.vial_hid_task_active());
        assert_eq!(app.display_settings.pictograms.supported, Some(true));
        assert!(!app.display_settings.pictograms.loaded);
        assert_eq!(app.display_settings.pictograms.source_levels, draft);
        assert_eq!(app.display_settings.pictograms.editor_name, "Unsaved draft");
        assert!(
            app.display_settings
                .pictograms
                .load_failure
                .as_ref()
                .unwrap()
                .1
                .contains("status 4")
        );
        // Merely navigating away and back is not a recovery attempt.
        tab(&mut app, &ctx, "Экран ожидания");
        tab(&mut app, &ctx, "Пиктограммы");
        assert_eq!(
            recorder.requests().iter().filter(|r| r[0] == 0xC0).count(),
            2
        );
        // The existing Select control is an explicit read retry boundary when
        // the snapshot is unknown; it must never seed another upload itself.
        recorder.respond_with(test_pictogram_read_responses(&before));
        tab(&mut app, &ctx, "Выбрать");
        poll(&mut app, &ctx, &mut 0);
        assert!(app.display_settings.pictograms.loaded);
        assert_eq!(app.display_settings.pictograms.library, before);
        assert!(app.display_settings.pictograms.load_failure.is_none());
        assert_eq!(app.display_settings.pictograms.source_levels, draft);
        recorder.respond_with(test_pictogram_upload_responses(true, 0));
        assert!(app.apply_current_pictogram(&ctx));
        poll(&mut app, &ctx, &mut 0);
        assert!(app.hid_device.is_some());
        assert!(app.display_settings.pictograms.loaded);
    }

    #[test]
    fn repeat_lifecycle_stale_read_result_cannot_overwrite_successor_state() {
        let (mut app, ctx, _) = app();
        let (release, gate) = std::sync::mpsc::channel();
        assert_eq!(
            app.start_vial_hid_operation_with_runner(
                &ctx,
                VialHidOperation::PictogramLoad {
                    preserve_editor: true
                },
                move |_, _, _, _| {
                    gate.recv_timeout(Duration::from_secs(3)).unwrap();
                    anyhow::bail!("old read failed")
                },
            ),
            VialHidTaskStart::Started
        );
        app.connection_generation += 1;
        app.display_settings.pictograms = PictogramSettingsState::default();
        app.display_settings.pictograms.editor_name = "Successor".into();
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.vial_hid_task_active() {
            assert!(Instant::now() < deadline);
            app.poll_vial_hid_task_with_settings_save(&ctx, |_| panic!("no save"));
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(app.hid_device.is_none(), "stale HID handle was restored");
        assert!(app.display_settings.pictograms.load_failure.is_none());
        assert_eq!(app.display_settings.pictograms.editor_name, "Successor");
    }

    fn start_background(
        app: &mut EntropyApp,
        ctx: &egui::Context,
        directory: &std::path::Path,
        gate: Option<std::sync::mpsc::Receiver<()>>,
    ) {
        let path = directory.join("source.png");
        let red = if app.display_settings.clock_background_preview_revision == 0 {
            32
        } else {
            224
        };
        image::RgbaImage::from_pixel(8, 8, image::Rgba([red, 87, 120, 255]))
            .save(&path)
            .unwrap();
        let cache = directory.join("cache.ehbg");
        assert_eq!(
            app.start_vial_hid_operation_with_runner(
                ctx,
                VialHidOperation::BackgroundUpload {
                    path,
                    fallback: [0; 3],
                    scale: StandbyBackgroundScale::Fill
                },
                move |hid, operation, progress: &AtomicU32, cancel: &AtomicBool| {
                    if let Some(gate) = gate {
                        gate.recv_timeout(Duration::from_secs(3)).unwrap();
                    }
                    let VialHidOperation::BackgroundUpload {
                        path,
                        fallback,
                        scale,
                    } = operation
                    else {
                        panic!("wrong operation")
                    };
                    let hid = hid.require_vial().unwrap();
                    hid.upload_standby_background_with_cache(
                        &path,
                        fallback,
                        scale,
                        progress,
                        cancel,
                        |package| Ok(std::fs::write(&cache, package)?),
                    )
                    .map(|upload| match upload {
                        Some(upload) => VialHidOutcome::BackgroundUploaded(upload),
                        None => VialHidOutcome::BackgroundCancelled {
                            cleared: progress.load(std::sync::atomic::Ordering::Relaxed) >= 150,
                        },
                    })
                },
            ),
            VialHidTaskStart::Started
        );
    }

    #[test]
    fn repeat_lifecycle_two_standby_uploads_keep_same_handle_and_gui_live() {
        let (mut app, ctx, recorder) = app();
        tab(&mut app, &ctx, "Экран ожидания");
        let directory = directory();
        let generation = app.connection_generation;
        let mut saved = 0;
        let mut previous_package = Vec::new();
        for revision in 1..=2 {
            recorder
                .respond_with(crate::app::standby_background::test_background_upload_responses(0));
            let (release, gate) = std::sync::mpsc::channel();
            start_background(&mut app, &ctx, directory.path(), Some(gate));
            // Deterministically stalled worker, not HID. GUI polling/rendering
            // must remain independent while the original owner is in-flight.
            let started = Instant::now();
            for _ in 0..3 {
                app.poll_vial_hid_task_with_settings_save(&ctx, |_| panic!("worker is gated"));
                let output = frame(&mut app, &ctx, Vec::new());
                text_position(&output, "Отмена");
                assert!(app.standby_background_upload_progress().is_some());
            }
            assert!(started.elapsed() < Duration::from_secs(2));
            release.send(()).unwrap();
            poll(&mut app, &ctx, &mut saved);
            assert_eq!(
                app.display_settings.clock_background_preview_revision,
                revision
            );
            assert!(app.standby_background_upload_progress().is_none());
            assert!(!app.vial_hid_task_blocks_user_action());
            assert!(app.hid_device.is_some());
            assert_eq!(app.connection_generation, generation);
            let output = frame(&mut app, &ctx, Vec::new());
            text_position(&output, "Загрузить");
            text_position(&output, "Сбросить");
            assert!(
                std::fs::metadata(directory.path().join("cache.ehbg"))
                    .unwrap()
                    .len()
                    > 256
            );
            let package = std::fs::read(directory.path().join("cache.ehbg")).unwrap();
            assert_ne!(
                package, previous_package,
                "second upload must replace different pixels"
            );
            previous_package = package;
        }
        assert_eq!(saved, 2);
        assert_eq!(
            recorder.requests().iter().filter(|r| r[0] == 0xB3).count(),
            2
        );
    }

    #[test]
    fn repeat_lifecycle_failed_or_cancelled_standby_upload_can_retry() {
        for cancel_first in [false, true] {
            let (mut app, ctx, recorder) = app();
            tab(&mut app, &ctx, "Экран ожидания");
            let directory = directory();
            let mut saved = 0;
            let generation = app.connection_generation;
            let (release, gate) = std::sync::mpsc::channel();
            if !cancel_first {
                recorder.respond_with(
                    crate::app::standby_background::test_background_upload_responses(4),
                );
            }
            start_background(&mut app, &ctx, directory.path(), Some(gate));
            if cancel_first {
                app.cancel_background_upload();
            }
            release.send(()).unwrap();
            poll(&mut app, &ctx, &mut saved);
            assert!(app.hid_device.is_some());
            assert_eq!(saved, 0);
            assert_eq!(app.display_settings.clock_background_preview_revision, 0);
            if cancel_first {
                assert!(recorder.requests().is_empty());
            } else {
                assert!(app.status_msg.contains("status 4"));
            }
            recorder
                .respond_with(crate::app::standby_background::test_background_upload_responses(0));
            start_background(&mut app, &ctx, directory.path(), None);
            poll(&mut app, &ctx, &mut saved);
            assert_eq!(saved, 1);
            assert_eq!(app.connection_generation, generation);
            assert!(app.hid_device.is_some());
            assert!(!app.vial_hid_task_blocks_user_action());
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn vial_macro_worker_fixture(
    count: u8,
    size: u16,
    fault: Option<(usize, crate::hid::TestHidFault)>,
) -> (EntropyApp, crate::hid::TestHidRecorder) {
    let mut app = EntropyApp::new_inert_for_test();
    let (hid, recorder) = crate::hid::HidDevice::test_device_with_fault_after_requests(fault);
    recorder.respond_by(move |request| {
        let mut reply = [0; 32];
        match request[0] {
            0x0C => reply[..2].copy_from_slice(&[0x0C, count]),
            0x0D => {
                reply[0] = 0x0D;
                reply[1..3].copy_from_slice(&size.to_be_bytes());
            }
            // This fixture starts with an empty firmware macro pool.
            0x0E => reply[..4].copy_from_slice(&request[..4]),
            _ => return None,
        }
        Some(Ok(reply))
    });
    app.hid_device = Some(hid.into());
    app.keycode_picker.macro_count = usize::from(count);
    app.keycode_picker.supports_macro = count > 0;
    (app, recorder)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn poll_until_vial_hid_idle(app: &mut EntropyApp, ctx: &egui::Context) {
    // This is a deadlock guard, not a keyboard latency requirement. Wait for
    // the real worker result and pass it unchanged through the completion owner.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while let Some(task) = app.vial_hid_task.as_mut() {
        match task
            .receiver
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        {
            Ok(result) => {
                let (sender, receiver) = std::sync::mpsc::channel();
                sender.send(result).unwrap();
                task.receiver = receiver;
            }
            // Let the production owner apply its channel-failure path too.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                panic!("Keyboard HID worker did not complete before the deadlock guard");
            }
        }
        app.poll_vial_hid_task(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::KeyBinding;

    fn single_key_layout(keycode: u16) -> KeyboardLayout {
        KeyboardLayout {
            name: "Async key write".into(),
            rows: 1,
            cols: 1,
            keys: vec![PhysicalKey {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                row: 0,
                col: 0,
                label: String::new(),
                rotation: 0.0,
                rotation_x: 0.0,
                rotation_y: 0.0,
                layout_condition: None,
            }],
            encoders: vec![],
            layers: vec![vec![keycode.into()]],
            encoder_layers: vec![vec![]],
            native_encoder_layers: Vec::new(), native_matrix_layers: Vec::new(),
            layer_names: vec!["Layer 0".into()],
            custom_keycodes: vec![],
            layout_options: vec![],
            live_features: Default::default(),
            supports_rgb: false,
            lighting_mode: None,
            firmware: FirmwareProtocol::Vial,
        }
    }

    fn background_layer_context() -> std::sync::Arc<DeferredDeviceLoadContext> {
        std::sync::Arc::new(DeferredDeviceLoadContext {
            json: std::sync::Arc::new(serde_json::json!({})),
            supported_qmk_settings: std::sync::Arc::new(Vec::new()),
            definition_fingerprint: 1,
            layer_count: 2,
            rows: 1,
            cols: 15,
            encoder_count: 0,
            macro_count: 0,
            macro_memory_bytes: None,
            tap_dance_count: 0,
            combo_count: 0,
            key_override_count: 0,
            alt_repeat_count: 0,
            modules_supported: false,
            touchpad_supported: false,
            bluetooth_supported: false,
            layer_leds_supported: false,
            rgb_supported: false,
            lighting_mode: None,
            supports_rmk_native_key_actions: false,
            supports_universal_numero: false,
            supports_universal_symbols: false,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            supports_rmk_native_combo_output: false,
            supports_rmk_native_tap_dance_actions: false,
            supports_rmk_combo_layers: false,
        })
    }

    #[test]
    fn unlock_session_suppresses_event_polls_between_workers_until_complete() {
        let ctx=egui::Context::default();
        let mut app=EntropyApp::new_inert_for_test();
        let (hid,recorder)=crate::hid::HidDevice::test_device();
        let shared=hid.shared_output().unwrap().for_host_bridge_with_sm62(
            crate::qmk_hid_host::HostDataMode::default(),false,true,
        );
        let (other,_)=crate::hid::HidDevice::test_device();
        let other_output=other.shared_output().unwrap().for_host_bridge_with_sm62(
            crate::qmk_hid_host::HostDataMode::default(),false,true,
        );
        // Wire boundary: while a physical unlock is pending, real QMK VIA
        // echoes/gates E6 instead of returning its expected 5A event header.
        let state=std::sync::Arc::new(std::sync::Mutex::new((false,false,0u8)));
        let firmware=state.clone();
        recorder.respond_by(move |r| {
            let mut s=firmware.lock().unwrap();let mut out=[0u8;32];
            match r[..2] {
                [0xfe,5]=>{out.fill(255);out[..4].copy_from_slice(&[s.0 as u8,s.1 as u8,0,0]);}
                [0xfe,6]=>{s.1=true;}
                [0xfe,7]=>{s.2+=1;if s.2==3{s.0=true;s.1=false;}out[..3].copy_from_slice(&[s.0 as u8,s.1 as u8,3-s.2]);}
                [0xe6,8]=>{
                    if s.1{return Some(Err("HID timeout: firmware gates E6 during unlock".into()));}
                    out[..3].copy_from_slice(&[0xe6,8,0x5a]);
                }
                _=>return None,
            }
            Some(Ok(out))
        });
        app.hid_device=Some(hid.into());app.firmware=FirmwareProtocol::Vial;
        app.layout=Some(single_key_layout(4));app.unlock_open=true;
        assert_eq!(app.start_vial_unlock(&ctx),VialHidTaskStart::Started);
        poll_until_vial_hid_idle(&mut app,&ctx);
        assert!(app.vial_unlock_polling&&state.lock().unwrap().1);
        for _ in 0..3 {
            let event=shared.poll_application_layout_event(&[0xe6,8,0xa5,0,0]);
            assert!(matches!(event,Ok(None)),"background event poll escaped between unlock workers: {event:?}");
            assert!(!shared.write_application_layout_event_state(&[0xe8,8,0,0,0,0,0,0,0]).unwrap());
            assert!(other_output.poll_application_layout_event(&[0xe6,8,0xa5,0,0]).unwrap().is_some(),"must not pause an unrelated keyboard");
            assert_eq!(app.start_vial_unlock_poll(&ctx),VialHidTaskStart::Started);
            poll_until_vial_hid_idle(&mut app,&ctx);
        }
        assert_eq!(app.vial_unlocked,Some(true));assert!(!app.unlock_open);
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(1);
        loop {
            if shared.poll_application_layout_event(&[0xe6,8,0xa5,0,0]).unwrap().is_some(){break;}
            assert!(std::time::Instant::now()<deadline,"event polling did not resume after completion");
            std::thread::yield_now();
        }
        assert_eq!(recorder.requests().iter().filter(|r|r[0]==0xe6).count(),1);
        assert_eq!(recorder.requests().iter().filter(|r|r[..2]==[0xfe,6]).count(),1);
    }

    #[test]
    fn unlock_session_pause_releases_on_failed_start_and_disconnect() {
        for fail_start in [false,true] {
            let ctx=egui::Context::default();let mut app=EntropyApp::new_inert_for_test();
            let (hid,recorder)=crate::hid::HidDevice::test_device();
            let shared=hid.shared_output().unwrap().for_host_bridge_with_sm62(crate::qmk_hid_host::HostDataMode::default(),false,true,
            );
            recorder.respond_by(move |r| {
                if r[..2]==[0xfe,5] {let mut a=[255;32];a[..4].copy_from_slice(&[0,0,0,0]);return Some(Ok(a));}
                if r[..2]==[0xfe,6]&&fail_start{return Some(Err("HID device disconnected".into()));}
                None
            });
            app.hid_device=Some(hid.into());app.firmware=FirmwareProtocol::Vial;
            app.layout=Some(single_key_layout(4));app.unlock_open=true;
            assert_eq!(app.start_vial_unlock(&ctx),VialHidTaskStart::Started);
            poll_until_vial_hid_idle(&mut app,&ctx);
            if !fail_start {
                assert!(shared.poll_application_layout_event(&[0xe6,8,0xa5,0,0]).unwrap().is_none());
                app.clear_connected_keyboard_state("test disconnect");
            }
            assert!(app.vial_unlock_event_pause.is_none());
            let deadline=std::time::Instant::now()+std::time::Duration::from_secs(1);
            while shared.poll_application_layout_event(&[0xe6,8,0xa5,0,0]).unwrap().is_none() {
                assert!(std::time::Instant::now()<deadline);std::thread::yield_now();
            }
        }
    }

    #[test]
    fn protocol_neutral_operations_send_the_same_vial_requests() {
        use rmk_types::action::{Action, KeyAction};
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        // Fixture begins after connection discovery: retain operation-only golden traffic.
        *hid.native_capabilities.lock().unwrap() = Some(crate::rmk_native::RmkNativeCapabilities {
            version: 1,
            key_actions: true,
            ..Default::default()
        });
        let hid = crate::device_session::DeviceSession::from(hid);
        crate::golden_frames::fake_rmk_keyboard_with_macro_count(&recorder, 2);
        let key_write = |binding| VialHidOperation::KeyWrite {
            layer: 1,
            key_index: 0,
            row: 2,
            col: 3,
            old_binding: KeyBinding::Vial(0),
            binding,
            is_undo: false,
        };
        let operations = [
            VialHidOperation::LayerNameWrite(LayerNameWrite {
                device: crate::device::test_usb_device("3-3", 5, 0x0071),
                device_key: String::new(),
                layout_id: String::new(),
                generation: 0,
                layer: 1,
                name: "Nav".into(),
            }),
            VialHidOperation::UnlockStart,
            VialHidOperation::UnlockPoll,
            VialHidOperation::Lock,
            VialHidOperation::Matrix {
                rows: 2,
                cols: 3,
                remember_ever_pressed: false,
            },
            VialHidOperation::BatteryRefresh,
            key_write(KeyBinding::Vial(0x04)),
            key_write(KeyBinding::Rmk(KeyAction::Single(Action::User(0x90)))),
            VialHidOperation::EncoderWrite {
                layer: 0,
                encoder_visual_index: 1,
                encoder_index: 0,
                direction: 1,
                old_keycode: 0,
                keycode: 0x80,
                is_undo: false,
            },
            VialHidOperation::MacroWrite {
                macros: vec![b"ab".to_vec(), Vec::new()],
                revision: 1,
                capabilities: crate::action_support::Capabilities {
                    firmware: crate::action_support::FirmwareFamily::Rmk,
                    macro_count: 2,
                    macros: true,
                    ..Default::default()
                },
                macro_capabilities: Default::default(),
            },
        ];
        for operation in operations {
            run_vial_hid_operation(&hid, operation).unwrap();
        }
        crate::golden_frames::assert_vial_frames("hid_operations", &recorder.requests());
    }

    #[test]
    fn a_macro_write_with_losses_opens_the_report_as_an_import_would() {
        use crate::rynk::macros::MacroLoss;
        let language = crate::i18n::Language::English;
        let rynk = vec![(0, MacroLoss::Byte(0xD0)), (0, MacroLoss::Byte(0x96))];
        for losses in [rynk, Vec::new()] {
            let mut app = EntropyApp::new_inert_for_test();
            app.app_settings.language = language;
            let ctx = egui::Context::default();
            let operation = VialHidOperation::MacroWrite {
                macros: vec!["a\u{416}".as_bytes().to_vec()],
                revision: 0,
                capabilities: Default::default(),
                macro_capabilities: Default::default(),
            };
            let (sender, receiver) = std::sync::mpsc::channel();
            app.vial_hid_task = Some(VialHidTask {
                target: None,
                receiver,
                operation: operation.clone(),
                generation: app.connection_generation,
                progress: Default::default(),
                cancel: Default::default(),
            });
            sender
                .send(VialHidTaskResult {
                    hid_device: None,
                    operation,
                    outcome: Ok(VialHidOutcome::MacrosWritten(losses.clone())),
                    disconnected: false,
                    generation: app.connection_generation,
                })
                .unwrap();

            app.poll_vial_hid_task_with_settings_save(&ctx, |_| panic!("no settings write"));

            assert_eq!(
                app.status_msg,
                crate::i18n::tr_catalog(language, "status_messages.macros_saved")
            );
            if losses.is_empty() {
                assert!(!app.import_report_open, "a Vial board stores the bytes");
                continue;
            }
            assert!(app.import_report_open);
            assert_eq!(
                app.import_report_title,
                crate::i18n::tr_catalog(language, "status_messages.macros_saved_with_losses_title")
            );
            assert_eq!(
                app.import_report_body,
                crate::rynk::entlayout::describe_macro_write_losses(language, &losses)
            );
        }
    }

    #[test]
    fn pending_unlock_is_not_ready_and_does_not_restart_physical_hold() {
        // The firmware keeps the unlocked bit set if another unlock sequence
        // starts on an unlocked board, but gates normal commands while pending.
        for unlocked in [0, 1] {
            let (hid, recorder) = crate::hid::HidDevice::test_device();
            let hid = crate::device_session::DeviceSession::from(hid);
            let mut status = [0xFF; 32];
            status[..4].copy_from_slice(&[unlocked, 1, 0, 0]);
            recorder.respond_with([status]);
            let result = run_vial_hid_operation(&hid, VialHidOperation::UnlockStart).unwrap();
            assert!(matches!(
                result,
                VialHidOutcome::UnlockStarted {
                    unlocked: false,
                    ..
                }
            ));
            assert_eq!(
                recorder.requests().len(),
                1,
                "an existing physical hold must not receive another FE06"
            );
            assert!(recorder.requests()[0].starts_with(&[0xFE, 5]));
        }
    }

    #[test]
    fn pending_unlock_status_is_not_exposed_as_available_for_normal_commands() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let mut status = [0xFF; 32];
        status[..4].copy_from_slice(&[1, 1, 0, 0]);
        recorder.respond_with([status]);
        let (ready, keys) = hid.get_unlock_status().unwrap();
        assert!(!ready);
        assert_eq!(keys, vec![(0, 0)]);
    }

    #[test]
    fn pending_unlock_poll_does_not_complete_on_the_unlocked_bit_alone() {
        let mut app = EntropyApp::new_inert_for_test();
        app.unlock_open = true;
        app.finish_vial_unlock_start(false, vec![(0, 0)]);
        app.finish_vial_unlock_poll(true, true, 10);
        assert!(app.unlock_open && app.vial_unlock_polling);
        assert_eq!(app.vial_unlocked, Some(false));
        app.finish_vial_unlock_poll(true, false, 0);
        assert!(!app.unlock_open && !app.vial_unlock_polling);
        assert_eq!(app.vial_unlocked, Some(true));
    }

    #[test]
    fn stopped_unlock_poll_releases_ui_instead_of_polling_forever() {
        let mut app = EntropyApp::new_inert_for_test();
        app.unlock_open = true;
        app.finish_vial_unlock_start(false, vec![(0, 0)]);
        app.finish_vial_unlock_poll(false, false, 0);
        assert!(!app.unlock_open && !app.vial_unlock_polling);
        assert_eq!(app.vial_unlocked, Some(false));
        assert!(app.macro_auto_unlock_cancelled);
    }

    #[test]
    fn unlock_start_uses_status_then_start_commands() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);

        let outcome = run_vial_hid_operation(&hid, VialHidOperation::UnlockStart).unwrap();

        assert!(matches!(
            outcome,
            VialHidOutcome::UnlockStarted {
                unlocked: false,
                ..
            }
        ));
        let requests = recorder.requests();
        assert_eq!(&requests[0][..2], &[0xFE, 0x05]);
        assert_eq!(&requests[1][..2], &[0xFE, 0x06]);
    }

    #[test]
    fn matrix_poll_uses_via_switch_matrix_command() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);

        let outcome = run_vial_hid_operation(
            &hid,
            VialHidOperation::Matrix {
                rows: 2,
                cols: 3,
                remember_ever_pressed: true,
            },
        )
        .unwrap();

        assert!(matches!(
            outcome,
            VialHidOutcome::Matrix(pressed) if pressed == vec![false; 6]
        ));
        let requests = recorder.requests();
        assert_eq!(&requests[0][..2], &[0x02, 0x03]);
    }

    #[test]
    fn successful_lock_exits_protected_settings_pages() {
        for tab in [SettingsTab::Macros, SettingsTab::TapDance] {
            let ctx = egui::Context::default();
            let mut app = EntropyApp::new_inert_for_test();
            let (hid, recorder) = crate::hid::HidDevice::test_device();
            app.hid_device = Some(hid.into());
            app.firmware = FirmwareProtocol::Vial;
            app.layout = Some(single_key_layout(0x0004));
            app.vial_unlocked = Some(true);
            app.main_menu_tab = MainMenuTab::Advanced;
            app.settings_tab = tab;

            assert_eq!(app.start_vial_lock(&ctx), VialHidTaskStart::Started);
            poll_until_vial_hid_idle(&mut app, &ctx);

            assert_eq!(app.vial_unlocked, Some(false));
            assert!(app.main_menu_tab == MainMenuTab::Keyboard);
            assert!(app.settings_tab == tab);
            assert_eq!(&recorder.requests()[0][..2], &[0xFE, 0x08]);
        }
    }

    #[test]
    fn unavailable_device_does_not_exit_settings_page() {
        let ctx = egui::Context::default();
        let mut app = EntropyApp::new_inert_for_test();
        app.firmware = FirmwareProtocol::Vial;
        app.layout = Some(single_key_layout(0x0004));
        app.vial_unlocked = Some(true);
        app.main_menu_tab = MainMenuTab::Advanced;
        app.settings_tab = SettingsTab::Macros;

        assert_eq!(app.start_vial_lock(&ctx), VialHidTaskStart::NoDevice);
        assert_eq!(app.vial_unlocked, Some(true));
        assert!(app.main_menu_tab == MainMenuTab::Advanced);
    }

    #[test]
    fn unlock_poll_and_lock_use_vial_commands() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);

        let _ = run_vial_hid_operation(&hid, VialHidOperation::UnlockPoll).unwrap();
        let _ = run_vial_hid_operation(&hid, VialHidOperation::Lock).unwrap();

        let requests = recorder.requests();
        assert_eq!(&requests[0][..2], &[0xFE, 0x07]);
        assert_eq!(&requests[1][..2], &[0xFE, 0x08]);
    }

    #[test]
    fn stale_rmk_confirmation_timeout_retries_status_only() {
        let (hid, recorder) = crate::hid::HidDevice::test_device_with_fault_after_requests(Some((
            1,
            crate::hid::TestHidFault::Timeout,
        )));
        let mut stale_poll = [0u8; 32];
        stale_poll[..3].copy_from_slice(&[0, 1, 0]);
        recorder.respond_with([stale_poll]);

        let error = hid.unlock_poll().unwrap_err();
        assert!(format!("{error:#}").contains("failed to read keyboard unlock status"));

        let requests = recorder.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(&requests[0][..2], &[0xFE, 0x07]);
        assert_eq!(&requests[1][..2], &[0xFE, 0x05]);

        // The physical keys are now released; firmware reports the latched
        // result. The retry must not send another poll and re-arm old RMK.
        let mut released_status = [0xFFu8; 32];
        released_status[..2].copy_from_slice(&[1, 0]);
        recorder.respond_with([released_status]);

        assert_eq!(hid.unlock_poll().unwrap(), (true, false, 0));
        let requests = recorder.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(&requests[2][..2], &[0xFE, 0x05]);
    }

    #[test]
    fn still_pending_unlock_remains_pending_after_confirmation() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);
        let mut poll = [0u8; 32];
        poll[..3].copy_from_slice(&[1, 1, 0]);
        let mut status = [0xFFu8; 32];
        status[..4].copy_from_slice(&[1, 1, 0, 0]);
        recorder.respond_with([poll, status]);

        let outcome = run_vial_hid_operation(&hid, VialHidOperation::UnlockPoll).unwrap();

        assert!(matches!(
            outcome,
            VialHidOutcome::UnlockPolled {
                unlocked: true,
                in_progress: true,
                counter: 0,
            }
        ));

        let mut completed_status = [0xFFu8; 32];
        completed_status[..2].copy_from_slice(&[1, 0]);
        recorder.respond_with([completed_status]);

        let outcome = run_vial_hid_operation(&hid, VialHidOperation::UnlockPoll).unwrap();
        assert!(matches!(
            outcome,
            VialHidOutcome::UnlockPolled {
                unlocked: true,
                in_progress: false,
                counter: 0,
            }
        ));
        let requests = recorder.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(&requests[0][..2], &[0xFE, 0x07]);
        assert_eq!(&requests[1][..2], &[0xFE, 0x05]);
        assert_eq!(&requests[2][..2], &[0xFE, 0x05]);
    }

    #[test]
    fn battery_refresh_uses_the_existing_vial_transport() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);

        let outcome = run_vial_hid_operation(&hid, VialHidOperation::BatteryRefresh).unwrap();

        assert!(matches!(outcome, VialHidOutcome::Battery(_)));
        let requests = recorder.requests();
        assert_eq!(requests.len(), 5);
        assert!(
            requests
                .iter()
                .all(|request| &request[..3] == [0x08, 0xE8, 0x01])
        );
    }

    #[test]
    fn incomplete_split_battery_results_retry_soon() {
        assert_eq!(
            battery_refresh_delay(Some(crate::hid::BatteryHalves {
                left: Some(80),
                right: Some(75),
                ..Default::default()
            })),
            BATTERY_REFRESH_INTERVAL
        );
        assert_eq!(
            battery_refresh_delay(Some(crate::hid::BatteryHalves {
                left: Some(80),
                right: None,
                ..Default::default()
            })),
            BATTERY_INCOMPLETE_REFRESH_INTERVAL
        );
        assert_eq!(
            battery_refresh_delay(None),
            BATTERY_INCOMPLETE_REFRESH_INTERVAL
        );
    }

    #[test]
    fn key_and_encoder_writes_use_the_serialized_vial_transport() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let hid = crate::device_session::DeviceSession::from(hid);

        let key_outcome = run_vial_hid_operation(
            &hid,
            VialHidOperation::KeyWrite {
                layer: 0,
                key_index: 0,
                row: 2,
                col: 3,
                old_binding: 0x0004.into(),
                binding: 0.into(),
                is_undo: false,
            },
        )
        .unwrap();
        let encoder_outcome = run_vial_hid_operation(
            &hid,
            VialHidOperation::EncoderWrite {
                layer: 1,
                encoder_visual_index: 0,
                encoder_index: 2,
                direction: 1,
                old_keycode: 0,
                keycode: 0x0005,
                is_undo: false,
            },
        )
        .unwrap();

        assert!(matches!(key_outcome, VialHidOutcome::KeyWritten));
        assert!(matches!(encoder_outcome, VialHidOutcome::EncoderWritten));
        let requests = recorder.requests();
        assert_eq!(&requests[0][..6], &[0x05, 0, 2, 3, 0, 0]);
        assert_eq!(&requests[1][..4], &[0x04, 0, 2, 3]);
        assert_eq!(&requests[2][..7], &[0xFE, 0x04, 1, 2, 1, 0, 5]);
    }

    #[test]
    fn macro_write_uses_the_serialized_background_transport() {
        let ctx = egui::Context::default();
        let (mut app, recorder) = vial_macro_worker_fixture(32, 64, None);
        let mut macros = vec![Vec::new(); 32];
        macros[0] = vec![b'x'; 30];
        app.keycode_picker.macro_texts = macros;
        app.keycode_picker.mark_macros_dirty();

        app.maybe_start_macro_write(&ctx);

        assert!(app.vial_hid_task_active());
        assert!(app.hid_device.is_none());
        assert!(!app.keycode_picker.macros_dirty);

        poll_until_vial_hid_idle(&mut app, &ctx);

        assert!(app.hid_device.is_some());
        assert!(!app.keycode_picker.macros_dirty, "{}", app.status_msg);
        let requests = recorder.requests();
        assert_eq!(requests.len(), 7);
        assert_eq!(requests[0][0], 0x0D);
        assert_eq!(requests[1][0], 0x0C);
        assert_eq!(&requests[2][..4], &[0x0E, 0, 0, 28]);
        assert_eq!(&requests[3][..4], &[0x0E, 0, 28, 28]);
        assert_eq!(&requests[4][..4], &[0x0F, 0, 0, 28]);
        assert_eq!(&requests[5][..4], &[0x0F, 0, 28, 28]);
        assert_eq!(&requests[6][..4], &[0x0F, 0, 56, 6]);
    }

    #[test]
    fn failed_background_macro_write_waits_for_a_new_edit_before_retrying() {
        let ctx = egui::Context::default();
        // Fail the first SET, after size, count and the two prior-buffer GETs.
        let (mut app, recorder) =
            vial_macro_worker_fixture(32, 64, Some((4, crate::hid::TestHidFault::Timeout)));
        app.keycode_picker.macro_texts = vec![Vec::new(); 32];
        app.keycode_picker.mark_macros_dirty();
        let failed_revision = app.keycode_picker.macro_edit_revision;

        app.maybe_start_macro_write(&ctx);
        poll_until_vial_hid_idle(&mut app, &ctx);

        assert!(app.keycode_picker.macros_dirty);
        assert_eq!(
            app.keycode_picker.macro_attempted_revision,
            Some(failed_revision)
        );
        let requests = recorder.requests();
        assert_eq!(requests.len(), 5);
        assert_eq!(&requests[4][..4], &[0x0F, 0, 0, 28]);
        app.maybe_start_macro_write(&ctx);
        assert!(!app.vial_hid_task_active());
        assert_eq!(recorder.requests(), requests);
    }

    #[test]
    fn disconnect_during_prior_macro_read_revokes_write_permission() {
        let ctx = egui::Context::default();
        let (mut app, recorder) =
            vial_macro_worker_fixture(2, 64, Some((2, crate::hid::TestHidFault::Disconnect)));
        app.layout = Some(single_key_layout(0x0004));
        app.vial_unlocked = Some(true);
        app.keycode_picker.macro_texts = vec![b"ab".to_vec(), Vec::new()];
        app.keycode_picker.mark_macros_dirty();
        let generation = app.connection_generation;

        app.maybe_start_macro_write(&ctx);
        assert!(app.vial_hid_task_active());
        poll_until_vial_hid_idle(&mut app, &ctx);

        assert_eq!(app.connection_generation, generation.wrapping_add(1));
        assert!(app.hid_device.is_none());
        assert!(app.layout.is_none());
        assert!(!app.keycode_picker.supports_macro);
        assert_eq!(app.keycode_picker.macro_count, 0);
        assert!(app.status_msg.contains("HID device disconnected"));
        assert_eq!(
            recorder
                .requests()
                .iter()
                .map(|request| request[0])
                .collect::<Vec<_>>(),
            [0x0D, 0x0C, 0x0E]
        );
    }

    #[test]
    fn a_new_macro_edit_after_failure_can_start_another_write() {
        let ctx = egui::Context::default();
        let (mut app, _) = vial_macro_worker_fixture(32, 64, None);
        app.keycode_picker.macro_texts = vec![Vec::new(); 32];
        app.keycode_picker.mark_macros_dirty();
        let failed_revision = app.keycode_picker.macro_edit_revision;
        app.keycode_picker.macro_attempted_revision = Some(failed_revision);

        app.maybe_start_macro_write(&ctx);
        assert!(!app.vial_hid_task_active());

        app.keycode_picker.macro_texts[0].push(b'x');
        app.keycode_picker.mark_macros_dirty();
        assert_ne!(app.keycode_picker.macro_edit_revision, failed_revision);
        app.maybe_start_macro_write(&ctx);
        assert!(app.vial_hid_task_active());
        poll_until_vial_hid_idle(&mut app, &ctx);
        assert!(!app.keycode_picker.macros_dirty);
    }

    #[test]
    fn macro_memory_use_counts_the_vial_buffer_only_when_the_board_reports_its_size() {
        let mut app = EntropyApp::new_inert_for_test();
        app.keycode_picker.macro_texts = vec![b"abc".to_vec(), Vec::new()];
        assert_eq!(app.macro_memory_use(), None);

        app.device_about_info = Some(DeviceAboutInfo::default());
        assert_eq!(app.macro_memory_use(), None);

        app.device_about_info.as_mut().unwrap().macro_memory_bytes = Some(2048);
        assert_eq!(app.macro_memory_use(), Some((5, 2048)));
    }

    #[test]
    fn macro_memory_use_counts_a_rynk_board_pool_in_ops() {
        let mut app = EntropyApp::new_inert_for_test();
        let mut layout = crate::keyboard::KeyboardLayout::from_vial_json(&serde_json::json!({
            "matrix": {"rows": 1, "cols": 1},
            "layouts": {"keymap": [["0,0"]]}
        }))
        .unwrap();
        layout.firmware = FirmwareProtocol::Rynk;
        app.layout = Some(layout);
        app.keycode_picker.macro_count = 2;
        app.keycode_picker.macro_texts = vec![b"ab".to_vec(), Vec::new()];
        app.device_about_info = Some(DeviceAboutInfo {
            macro_memory_bytes: Some(4096),
            ..Default::default()
        });

        // Two characters of two bytes and the slot's length byte, then one
        // byte for the empty slot; Vial's buffer would count 4.
        assert_eq!(app.macro_memory_use(), Some((6, 4096)));
    }

    #[test]
    fn macro_write_over_the_keyboard_memory_is_not_started_and_stays_dirty() {
        let ctx = egui::Context::default();
        let (mut app, recorder) = vial_macro_worker_fixture(2, 16, None);
        app.device_about_info = Some(DeviceAboutInfo {
            macro_memory_bytes: Some(16),
            ..Default::default()
        });
        app.keycode_picker.macro_texts = vec![vec![b'x'; 15], Vec::new()];
        app.keycode_picker.mark_macros_dirty();
        let revision = app.keycode_picker.macro_edit_revision;

        app.maybe_start_macro_write(&ctx);

        assert!(!app.vial_hid_task_active());
        assert!(app.hid_device.is_some());
        assert!(recorder.requests().is_empty());
        assert!(app.keycode_picker.macros_dirty);
        assert_eq!(app.keycode_picker.macro_attempted_revision, Some(revision));
        assert_eq!(
            app.status_msg,
            crate::i18n::tr_catalog_format(
                app.app_settings.language,
                "status_messages.macro_memory_full",
                &[("used", "17"), ("capacity", "16")],
            )
        );

        app.keycode_picker.macro_texts[0].pop();
        app.keycode_picker.mark_macros_dirty();
        assert_eq!(app.macro_memory_use(), Some((16, 16)));
        app.maybe_start_macro_write(&ctx);
        assert!(app.vial_hid_task_active());
        poll_until_vial_hid_idle(&mut app, &ctx);
        assert!(!app.keycode_picker.macros_dirty);
    }

    #[test]
    fn macro_write_is_not_blocked_when_the_board_did_not_report_its_memory() {
        let ctx = egui::Context::default();
        let (mut app, _) = vial_macro_worker_fixture(2, 64, None);
        app.device_about_info = Some(DeviceAboutInfo::default());
        app.keycode_picker.macro_texts = vec![vec![b'x'; 15], Vec::new()];
        app.keycode_picker.mark_macros_dirty();

        app.maybe_start_macro_write(&ctx);

        assert!(app.vial_hid_task_active());
        poll_until_vial_hid_idle(&mut app, &ctx);
        assert!(!app.keycode_picker.macros_dirty);
    }

    #[test]
    fn assigning_a_key_updates_ui_before_the_hid_round_trip_finishes() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.layout = Some(single_key_layout(0x0004));

        assert!(app.assign_keycode(&ctx, 0, 0, 0));
        assert!(app.vial_hid_task_active());
        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0);
        assert!(app.undo_stack.is_empty());

        poll_until_vial_hid_idle(&mut app, &ctx);

        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0);
        assert!(matches!(
            app.undo_stack.last(),
            Some(UndoAction::Key {
                layer: 0,
                key_idx: 0,
                old_binding: KeyBinding::Vial(0x0004),
            })
        ));
        assert_eq!(recorder.requests().len(), 2);
    }

    #[test]
    fn background_layer_does_not_disable_user_actions_and_queued_undo_runs_next() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let context = background_layer_context();
        let mut layout = single_key_layout(0x0004);
        layout.layers.push(vec![0.into()]);
        layout.layer_names.push("Layer 1".into());
        layout.encoder_layers.push(Vec::new());
        app.layout = Some(layout);
        app.deferred_device_load = DeferredDeviceLoadState::staged((*context).clone());
        app.undo_stack.push(UndoAction::Key {
            layer: 0,
            key_idx: 0,
            old_binding: 0.into(),
        });
        app.hid_device = Some(hid.into());

        assert_eq!(
            app.start_vial_hid_operation(
                &ctx,
                VialHidOperation::Deferred(
                    super::device_deferred_load::DeferredLoadRequest::BackgroundLayerStep {
                        layer: 1,
                        step: BackgroundLayerStep::Keymap { local_offset: 0 },
                        context,
                    },
                ),
            ),
            VialHidTaskStart::Started
        );
        assert!(app.vial_hid_background_layer_active());
        assert!(!app.hid_user_action_busy());

        app.undo(&ctx);

        assert!(app.pending_layout_undo);
        assert_eq!(app.undo_stack.len(), 1);

        for _ in 0..100 {
            app.poll_vial_hid_task(&ctx);
            app.maybe_start_pending_layout_undo(&ctx);
            if !app.vial_hid_task_active() && !app.pending_layout_undo {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert!(!app.pending_layout_undo);
        assert!(!app.vial_hid_task_active());
        assert!(app.undo_stack.is_empty());
        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0);
        assert_eq!(
            app.deferred_device_load.layer_status(1),
            DeferredLoadStatus::NotLoaded
        );
        let requests = recorder.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0][0], 0x12);
        assert_eq!(requests[1][0], 0x05);
        assert_eq!(requests[2][0], 0x04);
    }

    #[test]
    fn background_layer_queues_layer_operation_and_runs_it_before_more_loading() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let context = background_layer_context();
        let mut layout = single_key_layout(0x0004);
        layout.layers.push(vec![0.into()]);
        layout.layer_names.push("Layer 1".into());
        layout.encoder_layers.push(Vec::new());
        app.layout = Some(layout);
        app.deferred_device_load = DeferredDeviceLoadState::staged((*context).clone());
        app.hid_device = Some(hid.into());

        assert_eq!(
            app.start_vial_hid_operation(
                &ctx,
                VialHidOperation::Deferred(
                    super::device_deferred_load::DeferredLoadRequest::BackgroundLayerStep {
                        layer: 1,
                        step: BackgroundLayerStep::Keymap { local_offset: 0 },
                        context,
                    },
                ),
            ),
            VialHidTaskStart::Started
        );
        assert!(app.vial_hid_background_layer_active());
        assert!(!app.hid_user_action_busy());

        app.apply_layer_snapshot(
            0,
            LayerSnapshot {
                keycodes: vec![0.into()],
                encoder_keycodes: Vec::new(),
                native_encoder_bindings: Vec::new(),
            },
            "layer_actions.fill_none",
        );

        assert!(app.pending_layer_write.is_some());
        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0x0004);

        for _ in 0..100 {
            app.poll_vial_hid_task(&ctx);
            app.maybe_start_pending_layer_write();
            app.poll_layer_write(&ctx);
            if !app.vial_hid_task_active()
                && app.pending_layer_write.is_none()
                && app.layer_write_task.is_none()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert!(app.pending_layer_write.is_none());
        assert!(app.layer_write_task.is_none());
        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0);
        assert!(matches!(
            app.undo_stack.last(),
            Some(UndoAction::Layer {
                layer: 0,
                old: LayerSnapshot { keycodes, .. },
                requires_firmware: true,
            }) if keycodes == &[0x0004.into()]
        ));
        let requests = recorder.requests();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0][0], 0x12);
        assert_eq!(requests[1][0], 0x05);
        assert_eq!(requests[2][0], 0x04);
    }

    #[test]
    fn unlocked_auto_shift_remains_visible_and_writable_during_a_background_read() {
        let ctx = egui::Context::default();
        let mut app = EntropyApp::new_inert_for_test();
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.firmware = FirmwareProtocol::Vial;
        app.layout = Some(single_key_layout(0x0004));
        app.auto_shift_options = AutoShiftOptionsState::from_bits(0);
        app.auto_shift_timeout = Some(175);
        app.open_auto_shift_settings_page();
        assert!(app.unlock_open);
        app.finish_vial_unlock_poll(true, false, 0);
        assert!(!app.unlock_open);

        let context = background_layer_context();
        assert_eq!(
            app.start_vial_hid_operation(
                &ctx,
                VialHidOperation::Deferred(
                    super::device_deferred_load::DeferredLoadRequest::BackgroundLayerStep {
                        layer: 1,
                        step: BackgroundLayerStep::Keymap { local_offset: 0 },
                        context,
                    },
                ),
            ),
            VialHidTaskStart::Started
        );
        assert!(app.hid_device.is_none());
        let frame = crate::app::discard_texture_deltas(ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 1000.0),
                )),
                ..Default::default()
            },
            |ui| app.draw_auto_shift_settings_page(ui, ui.max_rect(), false),
        ));
        let label = crate::i18n::tr_catalog(app.app_settings.language, "common.timeout");
        assert!(frame.shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text) if text.galley.text() == label
        )));
        assert!(app.settings_write_queue.is_empty());

        app.queue_auto_shift_setting_write("Enable", 3, 0, 1);
        app.queue_auto_shift_setting_write("Timeout", 4, 175, 220);
        assert!(!app.auto_shift_options.enabled);
        assert_eq!(app.auto_shift_timeout, Some(175));
        assert_eq!(app.pending_settings_write_value(3), Some(1));
        assert_eq!(app.pending_settings_write_value(4), Some(220));

        poll_until_vial_hid_idle(&mut app, &ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while app.qmk_settings_write_busy() {
            app.poll_settings_write(&ctx);
            assert!(std::time::Instant::now() < deadline, "Auto Shift writes stalled");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(app.auto_shift_options.enabled);
        assert_eq!(app.auto_shift_timeout, Some(220));
        let requests = recorder.requests();
        assert_eq!(requests.first().map(|request| request[0]), Some(0x12));
        let writes: Vec<_> = requests.iter().filter(|r| r[..2] == [0xFE, 0x0B]).collect();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0][2..5], [3, 0, 1]);
        assert_eq!(writes[1][2..6], [4, 0, 220, 0]);
    }

    #[test]
    fn config_writes_wait_for_background_layer_and_keep_transport_available() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = EntropyApp::new(&creation_context);
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let context = background_layer_context();
        app.deferred_device_load = DeferredDeviceLoadState::staged((*context).clone());
        app.module_settings.set_value(134, 0);
        app.layer_led_settings = LayerLedSettingsState {
            brightness: Some(LayerLedNumericSetting {
                min: 0,
                loaded: true,
                qsid: 316,
                width: 2,
                value: 32,
                max: 255,
                variants: Vec::new(),
            }),
            supported: true,
            ..LayerLedSettingsState::default()
        };
        app.hid_device = Some(hid.into());

        assert_eq!(
            app.start_vial_hid_operation(
                &ctx,
                VialHidOperation::Deferred(
                    super::device_deferred_load::DeferredLoadRequest::BackgroundLayerStep {
                        layer: 1,
                        step: BackgroundLayerStep::Keymap { local_offset: 0 },
                        context,
                    },
                ),
            ),
            VialHidTaskStart::Started
        );
        assert!(app.hid_device.is_none());
        assert!(app.qmk_setting_transport_available());

        app.queue_module_setting_write(
            "Left Modules".to_owned(),
            "Mode".to_owned(),
            "Mode".to_owned(),
            134,
            1,
            0,
            3,
        );
        app.queue_layer_led_setting_write("Layer LED brightness".to_owned(), 316, 2, 32, 128);

        assert!(app.settings_write_task.is_none());
        assert_eq!(app.pending_settings_write_value(134), Some(3));
        assert_eq!(app.pending_settings_write_value(316), Some(128));

        for _ in 0..500 {
            app.poll_vial_hid_task(&ctx);
            app.poll_settings_write(&ctx);
            if !app.vial_hid_task_active() && !app.qmk_settings_write_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert!(!app.vial_hid_task_active());
        assert!(!app.qmk_settings_write_busy());
        assert_eq!(app.module_settings.value(134), 3);
        assert_eq!(
            app.layer_led_settings
                .brightness
                .as_ref()
                .map(|setting| setting.value),
            Some(128)
        );

        let requests = recorder.requests();
        let module_set = requests.iter().position(|request| {
            request[0] == 0xFE
                && request[1] == 0x0B
                && u16::from_le_bytes([request[2], request[3]]) == 134
        });
        let layer_led_set = requests.iter().position(|request| {
            request[0] == 0xFE
                && request[1] == 0x0B
                && u16::from_le_bytes([request[2], request[3]]) == 316
        });
        assert_eq!(requests.first().map(|request| request[0]), Some(0x12));
        assert!(module_set.is_some_and(|index| index > 0));
        assert!(layer_led_set.is_some_and(|index| Some(index) > module_set));
        let layer_led_requests = requests
            .iter()
            .filter(|request| {
                request[0] == 0xFE
                    && matches!(request[1], 0x0A | 0x0B)
                    && u16::from_le_bytes([request[2], request[3]]) == 316
            })
            .collect::<Vec<_>>();
        assert_eq!(layer_led_requests.len(), 2);
        assert_eq!(layer_led_requests[0][1], 0x0B);
        assert_eq!(layer_led_requests[1][1], 0x0A);
    }

    #[test]
    fn completion_wait_preserves_worker_channel_failure_handling() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let ctx = egui::Context::default();
        let (mut app, _scans) = EntropyApp::new_isolated_hid_for_test();
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        app.hid_device = Some(hid.into());
        app.layout = Some(single_key_layout(0x0005));
        assert_eq!(
            app.start_vial_hid_operation_with_runner(
                &ctx,
                VialHidOperation::Lock,
                |_, _, _, _| panic!("injected HID worker failure"),
            ),
            VialHidTaskStart::Started
        );

        poll_until_vial_hid_idle(&mut app, &ctx);

        assert!(!app.vial_hid_task_active());
        assert!(app.hid_device.is_none());
        assert!(
            app.layout.is_none(),
            "the real owner applies disconnect cleanup"
        );
        assert!(app.undo_stack.is_empty());
        assert_eq!(app.status_msg, "Keyboard HID worker stopped");
        assert!(recorder.requests().is_empty());
    }

    #[test]
    fn failed_background_key_write_rolls_back_the_optimistic_value() {
        let _storage = crate::app::app_storage::ScopedTempConfig::new();
        let ctx = egui::Context::default();
        let (mut app, _scans) = EntropyApp::new_isolated_hid_for_test();
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        let mut readback_delay = Some(std::time::Duration::from_millis(250));
        recorder.respond_by(move |request| {
            if request[0] == 0x04 {
                // A slow readback must still reach the rollback assertions.
                if let Some(delay) = readback_delay.take() {
                    std::thread::sleep(delay);
                }
            }
            None
        });
        app.hid_device = Some(hid.into());
        app.layout = Some(single_key_layout(0x0004));

        assert!(app.assign_keycode(&ctx, 0, 0, 0x0005));
        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0x0005);

        poll_until_vial_hid_idle(&mut app, &ctx);

        assert_eq!(app.layout.as_ref().unwrap().get_keycode(0, 0), 0x0004);
        assert!(app.undo_stack.is_empty());
        assert!(app.status_msg.starts_with("Write error:"));
        assert!(app.hid_device.is_some());
        let requests = recorder.requests();
        assert_eq!(
            requests.len(),
            5,
            "one SET and all four mismatching readbacks"
        );
        assert_eq!(&requests[0][..6], &[0x05, 0, 0, 0, 0, 5]);
        for request in &requests[1..] {
            assert_eq!(&request[..4], &[0x04, 0, 0, 0]);
        }
    }
}
