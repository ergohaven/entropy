use super::*;

/// QSID numbers are firmware-local: RMK BT colors overlap Macropad RGB.
pub(super) fn load_selected_display_settings(
    device: &crate::device::Device,
    connection: &crate::hid::HidDevice,
    supported: &[u16],
) -> anyhow::Result<DisplaySettingsState> {
    if device.supports_dedicated_display_settings() {
        load_display_settings(connection, supported)
    } else {
        Ok(DisplaySettingsState::default())
    }
}

fn vial_cache_dir() -> Option<std::path::PathBuf> {
    let dir = dirs::config_dir()?.join("entropy").join("vial_cache");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[cfg(not(target_arch = "wasm32"))]
fn connect_with_optional_rgb_retry<T>(
    may_reopen: bool,
    mut attempt: impl FnMut(bool, &mut bool) -> Result<T, String>,
) -> Result<T, String> {
    let mut retired_during_rgb = false;
    match attempt(false, &mut retired_during_rgb) {
        Err(_) if may_reopen && retired_during_rgb => attempt(true, &mut false),
        result => result,
    }
}

const VIAL_DEFINITION_CACHE_VERSION: u8 = 4;
const QMK_SETTINGS_CACHE_VERSION: u8 = 8;

#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct CachedVialDefinition {
    version: u8,
    runtime_firmware_version: String,
    json: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct QmkSettingsCacheContext {
    definition_size: u32,
    definition_fingerprint: u64,
    via_protocol: u16,
    vial_protocol: u32,
    runtime_firmware_version: String,
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct CachedQmkSettings {
    version: u8,
    context: QmkSettingsCacheContext,
    settings: Vec<u16>,
}

impl CachedQmkSettings {
    fn new(context: &QmkSettingsCacheContext, settings: &[u16]) -> Self {
        Self {
            version: QMK_SETTINGS_CACHE_VERSION,
            context: context.clone(),
            settings: settings.to_vec(),
        }
    }

    fn matches(&self, context: &QmkSettingsCacheContext) -> bool {
        self.version == QMK_SETTINGS_CACHE_VERSION && &self.context == context
    }
}

fn cache_component(value: &str) -> String {
    let mut component = String::with_capacity(value.len());
    let mut previous_was_sep = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            component.push(ch);
            previous_was_sep = false;
        } else if !previous_was_sep && !component.is_empty() {
            component.push('-');
            previous_was_sep = true;
        }
    }
    while component.ends_with('-') {
        component.pop();
    }
    if component.is_empty() {
        "unknown".to_owned()
    } else {
        component
    }
}

fn device_cache_key_with_identity(
    device: &crate::device::Device,
    keyboard_id: u64,
    include_manufacturer: bool,
    include_serial: bool,
) -> String {
    // RMK boards can report the same Vial keyboard id across different layouts.
    // Keep the cache tied to the concrete HID identity so one board's layout
    // definition cannot be reused for another board. Bluetooth addresses are
    // deliberately excluded from the canonical key: BlueZ can expose a new
    // address after clearing a bond even though the keyboard schema is unchanged.
    let mut parts = vec![
        format!("{keyboard_id:016x}"),
        format!("{:04x}", device.vendor_id),
        format!("{:04x}", device.product_id),
        cache_component(device.storage_name()),
    ];
    if include_manufacturer && !device.manufacturer.trim().is_empty() {
        parts.push(cache_component(&device.manufacturer));
    }
    if include_serial && !device.serial_number.trim().is_empty() {
        parts.push(cache_component(&device.serial_number));
    }
    parts.join("_")
}

fn device_cache_keys(device: &crate::device::Device, keyboard_id: u64) -> Vec<String> {
    if device.is_bluetooth_transport() {
        let mut keys = Vec::with_capacity(3);
        for (include_manufacturer, include_serial) in [(false, false), (true, false), (true, true)]
        {
            let key = device_cache_key_with_identity(
                device,
                keyboard_id,
                include_manufacturer,
                include_serial,
            );
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    } else {
        vec![device_cache_key_with_identity(
            device,
            keyboard_id,
            true,
            true,
        )]
    }
}

fn cached_vial_definition_file_name(cache_key: &str, definition_size: u32) -> String {
    format!("definition_v{VIAL_DEFINITION_CACHE_VERSION}_{cache_key}_{definition_size:08x}.json")
}

fn cached_vial_definition_path_in(
    cache_dir: &std::path::Path,
    cache_key: &str,
    definition_size: u32,
) -> std::path::PathBuf {
    cache_dir.join(cached_vial_definition_file_name(cache_key, definition_size))
}

fn cached_vial_definition_path(
    cache_key: &str,
    definition_size: u32,
) -> Option<std::path::PathBuf> {
    Some(cached_vial_definition_path_in(
        &vial_cache_dir()?,
        cache_key,
        definition_size,
    ))
}

fn cached_qmk_settings_path(cache_key: &str) -> Option<std::path::PathBuf> {
    Some(vial_cache_dir()?.join(format!("qmk_settings_{cache_key}.json")))
}

fn vial_definition_fingerprint(json: &serde_json::Value) -> Result<u64, serde_json::Error> {
    // FNV-1a is deterministic across app versions; cryptographic strength is unnecessary here.
    let mut hash = 0xcbf29ce484222325u64;
    for byte in serde_json::to_vec(json)? {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    Ok(hash)
}

fn qmk_settings_cache_context(
    definition_size: u32,
    json: &serde_json::Value,
    via_protocol: u16,
    vial_protocol: u32,
    runtime_firmware_version: &str,
) -> Result<QmkSettingsCacheContext, serde_json::Error> {
    Ok(QmkSettingsCacheContext {
        definition_size,
        definition_fingerprint: vial_definition_fingerprint(json)?,
        via_protocol,
        vial_protocol,
        runtime_firmware_version: runtime_firmware_version.trim().to_owned(),
    })
}

fn runtime_firmware_version_cache_token(version: Option<&str>) -> Option<&str> {
    version.map(str::trim).filter(|version| !version.is_empty())
}

fn parse_cached_vial_definition(
    text: &str,
    runtime_firmware_version: Option<&str>,
) -> Option<serde_json::Value> {
    let runtime_firmware_version = runtime_firmware_version_cache_token(runtime_firmware_version)?;
    let cached = serde_json::from_str::<CachedVialDefinition>(text).ok()?;
    (cached.version == VIAL_DEFINITION_CACHE_VERSION
        && cached.runtime_firmware_version == runtime_firmware_version)
        .then_some(cached.json)
}

fn load_cached_vial_definition_from_dir(
    cache_dir: &std::path::Path,
    cache_key: &str,
    definition_size: u32,
    runtime_firmware_version: Option<&str>,
) -> Option<serde_json::Value> {
    let path = cached_vial_definition_path_in(cache_dir, cache_key, definition_size);
    let text = std::fs::read_to_string(path).ok()?;
    parse_cached_vial_definition(&text, runtime_firmware_version)
}

fn load_cached_vial_definition(
    cache_keys: &[String],
    definition_size: u32,
    runtime_firmware_version: Option<&str>,
) -> Option<(serde_json::Value, String)> {
    let cache_dir = vial_cache_dir()?;
    cache_keys.iter().find_map(|cache_key| {
        load_cached_vial_definition_from_dir(
            &cache_dir,
            cache_key,
            definition_size,
            runtime_firmware_version,
        )
        .map(|json| (json, cache_key.clone()))
    })
}

fn save_cached_vial_definition(
    cache_key: &str,
    definition_size: u32,
    runtime_firmware_version: &str,
    json: &serde_json::Value,
) {
    let Some(path) = cached_vial_definition_path(cache_key, definition_size) else {
        return;
    };
    let cached = CachedVialDefinition {
        version: VIAL_DEFINITION_CACHE_VERSION,
        runtime_firmware_version: runtime_firmware_version.trim().to_owned(),
        json: json.clone(),
    };
    match serde_json::to_vec(&cached) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(path, bytes) {
                log::warn!("failed to write keyboard definition cache: {e}");
            }
        }
        Err(e) => log::warn!("failed to serialize keyboard definition cache: {e}"),
    }
}

fn parse_cached_qmk_settings(text: &str, context: &QmkSettingsCacheContext) -> Option<Vec<u16>> {
    let cached = serde_json::from_str::<CachedQmkSettings>(text).ok()?;
    cached.matches(context).then_some(cached.settings)
}

fn load_cached_qmk_settings(
    cache_keys: &[String],
    context: &QmkSettingsCacheContext,
) -> Option<(Vec<u16>, String)> {
    cache_keys.iter().find_map(|cache_key| {
        let path = cached_qmk_settings_path(cache_key)?;
        let text = std::fs::read_to_string(path).ok()?;
        parse_cached_qmk_settings(&text, context).map(|settings| (settings, cache_key.clone()))
    })
}

// Firmware builds may keep both their version and Vial definition unchanged.
// Discover capabilities on each connection; the disk cache is only a fallback.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiveQmkHostCapabilities {
    settings_confirmed: bool,
    extended_protocol: bool,
    lcd_clock: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl LiveQmkHostCapabilities {
    pub(crate) fn apply(self, layout: &mut KeyboardLayout) {
        layout.live_features.qmk_settings_confirmed = self.settings_confirmed;
        layout.live_features.extended_host_protocol = self.extended_protocol;
        layout.live_features.time |= self.lcd_clock;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn current_qmk_settings(
    definition: &serde_json::Value,
    query: impl FnOnce() -> anyhow::Result<Vec<u16>>,
    fallback: impl FnOnce() -> Option<Vec<u16>>,
) -> (Vec<u16>, LiveQmkHostCapabilities) {
    match query() {
        Ok(settings) => {
            let qmk = !is_rmk_vial_definition(definition);
            let phenom_clock = qmk && crate::qmk_hid_host::supports_phenom_lcd_clock(definition, &settings);
            let host = LiveQmkHostCapabilities {
                settings_confirmed: true,
                extended_protocol: phenom_clock || crate::qmk_hid_host::supports_extended_host_protocol(&settings),
                lcd_clock: phenom_clock
                    || (qmk && crate::qmk_hid_host::supports_legacy_lcd_clock(definition, &settings)),
            };
            (settings, host)
        }
        Err(error) => {
            log::warn!("live QMK capability query failed, using cached fallback: {error}");
            (
                fallback().unwrap_or_default(),
                LiveQmkHostCapabilities::default(),
            )
        }
    }
}

fn save_cached_qmk_settings(cache_key: &str, context: &QmkSettingsCacheContext, settings: &[u16]) {
    let Some(path) = cached_qmk_settings_path(cache_key) else {
        return;
    };
    match serde_json::to_vec(&CachedQmkSettings::new(context, settings)) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(path, bytes) {
                log::warn!("failed to write QMK settings cache: {e}");
            }
        }
        Err(e) => log::warn!("failed to serialize QMK settings cache: {e}"),
    }
}

pub(super) fn normalize_reported_layer_count(reported_layer_count: usize) -> usize {
    reported_layer_count.max(1)
}

pub(super) fn use_device_name_for_unnamed_layout(layout: &mut KeyboardLayout, device_name: &str) {
    if layout.name.trim().is_empty() || layout.name.eq_ignore_ascii_case("unknown") {
        let device_name = device_name.trim();
        if !device_name.is_empty() {
            layout.name = device_name.to_owned();
        }
    }
}

fn canonical_layout_device_name(device: &crate::device::Device) -> &str {
    if device.is_m4cr0pad_v3() {
        "M4CR0Pad v3"
    } else {
        device.name.as_str()
    }
}

#[test]
fn version_compat_connect_rejects_unknown_native_version() {
    let (device, recorder) = crate::hid::HidDevice::test_device();
    recorder.respond_by(|r| {
        let mut out = *r;
        out[3..6].copy_from_slice(&[3, 1, 0]);
        Some(Ok(out))
    });
    assert!(rmk_native_capabilities(&device).is_err());
    assert!(device.cached_rmk_native_capabilities().is_err());
    assert!(device
        .set_rmk_key_action(0, 0, 0, rmk_types::action::KeyAction::No)
        .is_err());
    assert!(recorder.requests().iter().all(|r| r[0] == 8));
}

#[test]
fn version_compat_connect_rejects_malformed_explicit_native_capabilities() {
    let (device, recorder) = crate::hid::HidDevice::test_device();
    recorder.respond_by(|r| {
        let mut out = *r;
        // An explicit RMK reply with no valid codec, not an unchanged QMK echo.
        out[4] = 1;
        Some(Ok(out))
    });
    assert!(rmk_native_capabilities(&device).is_err());
    assert!(device
        .encode_vial_binding(rmk_types::action::KeyAction::No.into())
        .is_err());
    assert!(recorder.requests().iter().all(|r| r[0] == 8));
}

fn rmk_native_capabilities(
    dev_conn: &crate::hid::HidDevice,
) -> anyhow::Result<crate::rmk_native::RmkNativeCapabilities> {
    dev_conn.get_rmk_native_capabilities()
}

fn firmware_layer_name(
    dev_conn: &crate::hid::HidDevice,
    qsid: u16,
) -> anyhow::Result<Option<String>> {
    match dev_conn.get_qmk_setting_string(qsid) {
        Ok(name) => Ok(Some(name)),
        Err(error) if crate::hid::is_transport_disconnect_error(&error) => Err(error),
        Err(error) => {
            log::warn!("get_qmk_setting_string(layer name qsid {qsid}): {error}");
            Ok(None)
        }
    }
}

pub(super) fn layer_name_sync_updates(
    names: &[String],
    current_names: &[Option<String>],
    supported_qmk_settings: &[u16],
) -> Vec<(u16, String)> {
    names
        .iter()
        .enumerate()
        .filter_map(|(layer, name)| {
            let qsid = u16::try_from(layer).ok()?.checked_add(200)?;
            if !supported_qmk_settings.contains(&qsid) {
                return None;
            }

            let current = current_names.get(layer)?.as_deref()?;
            let name = name.trim();
            if current == name {
                None
            } else {
                Some((qsid, name.to_owned()))
            }
        })
        .collect()
}

fn json_string_value(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn json_path_string(json: &serde_json::Value, path: &[&str]) -> Option<String> {
    let mut value = json;
    for key in path {
        value = value.get(*key)?;
    }
    json_string_value(value)
}

pub(super) fn firmware_version_from_vial_json(json: &serde_json::Value) -> Option<String> {
    [
        &["firmware", "version"][..],
        &["firmware", "firmware_version"][..],
        &["firmware", "firmwareVersion"][..],
        &["firmware_version"][..],
        &["firmwareVersion"][..],
        &["qmk_firmware_version"][..],
        &["qmkFirmwareVersion"][..],
    ]
    .into_iter()
    .find_map(|path| json_path_string(json, path))
}

fn manufacturer_for_about(device_manufacturer: &str, json: &serde_json::Value) -> String {
    let device_manufacturer = device_manufacturer.trim();
    if !device_manufacturer.is_empty() {
        return device_manufacturer.to_owned();
    }

    [&["manufacturer"][..], &["firmware", "manufacturer"][..]]
        .into_iter()
        .find_map(|path| json_path_string(json, path))
        .unwrap_or_default()
}

fn supports_battery_halves_from_vial_json(json: &serde_json::Value) -> bool {
    let candidates = [
        json.get("entropy").and_then(|v| v.get("batteryHalves")),
        json.get("entropy").and_then(|v| v.get("battery_halves")),
        json.get("features")
            .and_then(|v| v.get("entropyBatteryHalves")),
        json.get("features")
            .and_then(|v| v.get("entropy_battery_halves")),
    ];

    candidates.into_iter().flatten().any(|value| {
        value.as_bool().unwrap_or(false)
            || value
                .as_str()
                .map(|text| {
                    matches!(
                        text.trim().to_ascii_lowercase().as_str(),
                        "true" | "1" | "yes"
                    )
                })
                .unwrap_or(false)
    })
}

fn json_u16_value(value: &serde_json::Value) -> Option<u16> {
    match value {
        serde_json::Value::Number(number) => {
            number.as_u64().and_then(|value| u16::try_from(value).ok())
        }
        serde_json::Value::String(text) => {
            let trimmed = text.trim();
            let hex = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"));
            if let Some(hex) = hex {
                u16::from_str_radix(hex, 16).ok()
            } else {
                trimmed.parse::<u16>().ok()
            }
        }
        _ => None,
    }
}

fn json_path_u16(json: &serde_json::Value, path: &[&str]) -> Option<u16> {
    let mut value = json;
    for key in path {
        value = value.get(*key)?;
    }
    json_u16_value(value)
}

fn json_path_contains_rmk(json: &serde_json::Value, path: &[&str]) -> bool {
    json_path_string(json, path)
        .map(|value| value.to_ascii_lowercase().contains("rmk"))
        .unwrap_or(false)
}

fn is_rmk_vial_definition(json: &serde_json::Value) -> bool {
    let text_marker = [
        &["name"][..],
        &["manufacturer"][..],
        &["firmware", "name"][..],
        &["firmware", "manufacturer"][..],
    ]
    .into_iter()
    .any(|path| json_path_contains_rmk(json, path));
    if text_marker {
        return true;
    }

    json_path_u16(json, &["vendorId"]) == Some(0x4C4B)
        && json_path_u16(json, &["productId"]) == Some(0x4643)
}

fn vial_magic_keycodes(
    json: &serde_json::Value,
    capabilities: crate::rmk_native::RmkNativeCapabilities,
) -> u64 {
    // The oldest RMK K:03 definitions lack a firmware name and share their
    // VID/PID with QMK. Their Bluetooth profile and bond actions identify them.
    let legacy_rmk_k03 = json_path_u16(json, &["vendorId"]) == Some(0xE126)
        && json_path_u16(json, &["productId"]) == Some(0x0070)
        && json
            .get("customKeycodes")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|keys| {
                ["BT0", "BT_CLR"].iter().all(|&name| {
                    keys.iter().any(|key| {
                        key.get("name").and_then(serde_json::Value::as_str) == Some(name)
                    })
                })
            });
    if capabilities.version != 0 || is_rmk_vial_definition(json) || legacy_rmk_k03 {
        capabilities.magic_keycodes
    } else {
        crate::keycode::QMK_MAGIC_KEYCODE_ALL_MASK
    }
}

fn macro_ext_keycodes_disabled_reason(
    json: &serde_json::Value,
    rmk_vial_macro_ext_supported: bool,
) -> Option<MacroExtKeycodesDisabledReason> {
    (is_rmk_vial_definition(json) && !rmk_vial_macro_ext_supported)
        .then_some(MacroExtKeycodesDisabledReason::RmkVialMacroExtUnsupported)
}

fn supports_vial_macro_ext_keycodes(
    vial_protocol: u32,
    json: &serde_json::Value,
    rmk_vial_macro_ext_supported: bool,
) -> bool {
    vial_protocol >= 5
        && macro_ext_keycodes_disabled_reason(json, rmk_vial_macro_ext_supported).is_none()
}

impl EntropyApp {
    pub(super) fn start_connect(&mut self, device_idx: usize) {
        self.startup_device = None;
        self.start_connect_with_reconnect(device_idx, None);
    }

    pub(super) fn start_reconnect_connect(
        &mut self,
        device_idx: usize,
        reconnect: BluetoothReconnectState,
    ) {
        self.start_connect_with_reconnect(device_idx, Some(reconnect));
    }

    fn start_connect_with_reconnect(
        &mut self,
        device_idx: usize,
        reconnect: Option<BluetoothReconnectState>,
    ) {
        let previous_selected_device = self
            .selected_device
            .and_then(|index| self.device_manager.devices().get(index))
            .cloned();
        let dev = match self.device_manager.devices().get(device_idx) {
            Some(d) => d.clone(),
            None => {
                if let Some(reconnect) = reconnect {
                    self.schedule_bluetooth_reconnect_retry(reconnect, "device not found");
                } else {
                    self.status_msg = "Device not found".into();
                }
                return;
            }
        };
        let pending_identity = dev.stable_identity();
        if let ConnectState::Loading { cancel, .. } = &self.connect_state {
            self.selected_device = Some(device_idx);
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            if reconnect.is_none() {
                self.pending_device_connect = Some(pending_identity);
            }
            return;
        }
        if self.retiring_connects.len() >= MAX_CONNECT_WORKERS
            || self
                .retiring_connects
                .iter()
                .any(|retiring| retiring.device.may_share_physical_device(&dev))
        {
            if let Some(reconnect) = reconnect {
                self.schedule_bluetooth_reconnect_retry(
                    reconnect,
                    "Connect endpoint still retiring",
                );
            } else {
                if self.bluetooth_reconnect_active() {
                    self.clear_connected_keyboard_state(format!(
                        "Connecting to {}…",
                        dev.display_name_with_transport(&dev.name)
                    ));
                }
                if self.layout.is_none() {
                    self.selected_device = Some(device_idx);
                }
                self.pending_device_connect = Some(pending_identity);
            }
            return;
        }
        if self.hid_write_task_active() {
            if let Some(reconnect) = reconnect {
                self.schedule_bluetooth_reconnect_retry(reconnect, "HID write still active");
            } else {
                self.pending_device_connect = Some(pending_identity);
            }
            return;
        }
        if self.qmk_settings_write_pending() {
            if reconnect.is_none() {
                self.pending_device_connect = Some(pending_identity);
            }
            self.flush_pending_qmk_setting_writes();
            if self.qmk_settings_write_busy() {
                if let Some(reconnect) = reconnect {
                    self.schedule_bluetooth_reconnect_retry(
                        reconnect,
                        "QMK settings write still active",
                    );
                }
                return;
            }
        }
        // A different keyboard does not need the previous physical HID owner.
        // Hand it directly to that keyboard's existing background clock bridge
        // before clearing the UI connection; this keeps its lease continuous.
        if reconnect.is_none() {
            if let Some(previous) = previous_selected_device.as_ref() {
                self.handoff_selected_qmk_hid_host_bridge(previous, &dev);
            }
        }

        // The index is mutable discovery state, so bind it only when this
        // identity actually becomes the UI owner. A queued request must not
        // relabel the still-live layout/HID of the previous keyboard.
        self.selected_device = Some(device_idx);
        self.pending_device_connect = None;
        self.default_layout_device_reconciled = false;
        self.confirmed_firmware_layer_names = 0;
        self.default_layout_pending_layers = 0;
        self.default_layout_sync_retry_after = None;
        self.pending_layout_undo = false;
        self.pending_layer_write = None;

        if let Some(reconnect) = &reconnect {
            self.status_msg = crate::i18n::tr_catalog_format(
                self.app_settings.language,
                "connection.reconnecting",
                &[("device", &reconnect.display_name)],
            );
            self.hid_device = None;
            self.shared_hid_output = None;
            self.selected_key = None;
            self.selected_encoder = None;
            self.keycode_picker.reset_picker_session();
            self.keycode_picker.supports_universal_numero = false;
            self.keycode_picker.supports_extended_russian_letters = false;
            self.reset_matrix_tester_state();
        } else {
            self.status_msg = format!(
                "Connecting to {}…",
                dev.display_name_with_transport(&dev.name)
            );
            self.layout = None;
            self.selected_key = None;
            self.selected_encoder = None;
            self.selected_layer = 0;
            self.layer_write_task = None;
            self.combo_write_task = None;
            self.settings_write_task = None;
            self.vial_hid_task = None;
            self.deferred_device_load = DeferredDeviceLoadState::default();
            self.deferred_full_layout_action = None;
            self.reset_settings_write_context();
            self.qmk_settings_write_queue.clear();
            self.hid_device = None;
            self.shared_hid_output = None;
            self.undo_stack.clear();
            self.device_about_info = None;
            self.next_battery_refresh_at = None;
            self.combo_visible_count = 1;
            self.combo_undo_stack.clear();
            self.combo_descriptions.clear();
            self.combo_pick_target = None;
            self.combo_dirty = false;
            self.combo_synced_entries.clear();
            self.combo_undo_recovery = None;
            self.combo_edit_revision = self.combo_edit_revision.wrapping_add(1);
            self.combo_attempted_revision = None;
            self.combo_names_dirty = false;
            self.combo_colors_dirty = false;
            self.combo_term_dirty = false;
            self.auto_shift_options = AutoShiftOptionsState::default();
            self.auto_shift_timeout = None;
            self.auto_shift_timeout_text.clear();
            self.mouse_keys_settings = MouseKeysSettingsState::default();
            self.touchpad_settings = TouchpadSettingsState::default();
            self.bluetooth_settings = BluetoothSettingsState::default();
            self.tap_hold_settings = TapHoldSettingsState::default();
            self.magic_settings = MagicSettingsState::default();
            self.one_shot_settings = OneShotSettingsState::default();
            self.layer_led_settings = LayerLedSettingsState::default();
            self.alt_repeat_entries.clear();
            self.alt_repeat_names.clear();
            self.alt_repeat_descriptions.clear();
            self.alt_repeat_undo_stack.clear();
            self.selected_alt_repeat = 0;
            self.alt_repeat_visible_count = 1;
            self.alt_repeat_pick_target = None;
            self.rgb_settings = RgbSettingsState::default();
            self.display_settings = DisplaySettingsState::default();
            self.layout_options_value = None;
            self.encoder_visibility.clear();
            self.keycode_picker.reset_macro_editor();
            self.keycode_picker.macro_count = 0;
            self.keycode_picker.macro_texts.clear();
            self.keycode_picker.macro_names.clear();
            self.keycode_picker.macro_descriptions.clear();
            self.keycode_picker.macro_actions.clear();
            self.keycode_picker.mark_macros_clean();
            self.key_override_entries.clear();
            self.key_override_pending_slots.clear();
            self.key_override_dirty = false;
            self.key_override_names.clear();
            self.key_override_descriptions.clear();
            self.key_override_visible_count = 1;
            self.key_override_undo_stack.clear();
            self.selected_key_override = 0;
            self.key_override_pick_target = None;
            self.vial_unlocked = None;
            self.vial_unlock_keys.clear();
            self.reset_matrix_tester_state();
        }

        // Both ordinary selection and Bluetooth retry must release this
        // endpoint's aliases without stopping unrelated background displays.
        self.keycode_picker.reset_action_support();
        self.clear_qmk_hid_host_bridges_for_reconnect();
        let (tx, rx) = mpsc::channel();
        let now = std::time::Instant::now();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.connect_state = ConnectState::Loading {
            device: dev.clone(),
            rx,
            started_at: now,
            last_progress_at: now,
            cancel: cancel.clone(),
            reconnect,
        };

        #[cfg(test)]
        if let Some(requests) = &self.test_connect_requests {
            requests
                .send((dev, tx))
                .expect("test connect worker receiver");
            return;
        }
        let language = self.app_settings.language;
        let mut supplied_hid = self.connect_hid.take();
        // A borrowed/export session must never be replaced with a fresh
        // writable connection. Only the normal GUI connect owns its endpoint.
        let may_reopen = supplied_hid.is_none() && !self.headless;

        std::thread::spawn(move || {
            let progress = |message: &str| -> Result<(), String> {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return Err("Connect cancelled".to_owned());
                }
                let _ = tx.send(ConnectTaskMessage::Progress(message.to_owned()));
                Ok(())
            };
            let result = connect_with_optional_rgb_retry(may_reopen, |skip_rgb, retired_during_rgb| {
                if dev.firmware == FirmwareProtocol::Rynk {
                    return Self::connect_rynk(&dev, language, &progress);
                }
                use crate::hid::HidDevice;

                if skip_rgb {
                    progress("Reconnecting without RGB settings…")?;
                    log::info!("Opening a fresh HID session after the optional RGB read retired the previous one");
                } else {
                    progress("Opening HID device…")?;
                }
                log::info!(
                    "Opening HID device: {} {:04X}:{:04X}",
                    dev.name,
                    dev.vendor_id,
                    dev.product_id
                );
                let opened = match supplied_hid.take() {
                    Some(hid) => Ok(hid),
                    None => HidDevice::open_fresh_for(&dev),
                };
                let dev_conn = opened.map_err(|e| format!("Open failed: {e:#}"))?;
                let standby_animation_load = Self::device_uses_automatic_display_host_data(&dev)
                    .then(|| dev_conn.pause_standby_animation_for_load());
                // Publish the first usable SM62 layer without reading the other
                // fifteen layers and optional editor tables on the critical path.
                // The existing staged ledger keeps them unconfirmed until loaded.
                let staged_initial_load = dev_conn.is_bluetooth_transport() || dev.is_ergohaven_sm62();

                progress("Reading VIA protocol version…")?;
                log::info!("Getting protocol version…");
                let via_protocol = dev_conn
                    .get_protocol_version()
                    .map_err(|e| format!("VIA protocol read failed: {e:#}"))?;
                log::info!("VIA protocol version: {via_protocol}");

                progress("Reading keyboard ID…")?;
                let (vial_protocol, keyboard_id) = dev_conn
                    .get_keyboard_id()
                    .map_err(|e| format!("Keyboard ID read failed: {e:#}"))?;
                log::info!("Vial protocol: {vial_protocol}, keyboard id: {keyboard_id:016X}");
                let cache_keys = device_cache_keys(&dev, keyboard_id);
                let cache_key = &cache_keys[0];
                if !crate::hid::is_supported_via_protocol(via_protocol) {
                    return Err(format!("Unsupported VIA protocol version: {via_protocol}"));
                }
                if !matches!(vial_protocol, 0..=6) {
                    return Err(format!(
                        "Unsupported Vial protocol version: {vial_protocol}"
                    ));
                }

                let vial_unlock_status = match dev_conn.get_unlock_status() {
                    Ok(status) => Some(status),
                    Err(error) => {
                        log::warn!("Keyboard unlock status read failed during connect: {error:#}");
                        None
                    }
                };

                progress("Reading firmware version…")?;
                let runtime_firmware_version = match dev_conn.get_firmware_version() {
                    Ok(Some(version)) => {
                        log::info!("Runtime firmware version: {version}");
                        Some(version)
                    }
                    Ok(None) => {
                        log::info!("Runtime firmware version is not reported");
                        None
                    }
                    Err(e) => {
                        log::warn!(
                            "Runtime firmware version read failed, falling back to Vial JSON metadata: {e}"
                        );
                        None
                    }
                };

                let application_layout_probe = if let Some(version) = dev.application_layout_protocol_version() {
                    dev_conn.probe_application_layout_geometry(version)
                } else {
                    Ok(None)
                };
                let application_layout_probe_failed = application_layout_probe.is_err();
                let application_layout_geometry =
                    application_layout_probe.unwrap_or_else(|error| {
                        log::warn!(
                            "Application layout protocol capability is unconfirmed: {error:#}"
                        );
                        None
                    });
                let supports_application_layouts = application_layout_geometry.is_some();

                progress("Reading keyboard layout definition…")?;
                log::info!("Getting layout JSON…");
                let definition_size = dev_conn
                    .get_definition_size()
                    .map_err(|e| format!("Layout size read failed: {e:#}"))?;
                let runtime_firmware_cache_token =
                    runtime_firmware_version_cache_token(runtime_firmware_version.as_deref());
                let json = if let Some((cached, source_cache_key)) = load_cached_vial_definition(
                    &cache_keys,
                    definition_size,
                    runtime_firmware_cache_token,
                ) {
                    log::info!(
                        "Loaded keyboard definition from cache for keyboard id {keyboard_id:016X}, key {source_cache_key}, size {definition_size}"
                    );
                    if source_cache_key != *cache_key {
                        if let Some(runtime_firmware_version) = runtime_firmware_cache_token {
                            save_cached_vial_definition(
                                cache_key,
                                definition_size,
                                runtime_firmware_version,
                                &cached,
                            );
                        }
                    }
                    cached
                } else {
                    let json = dev_conn
                        .get_layout_json_with_size_and_progress(
                            definition_size,
                            |completed, total| {
                                if total > 0 {
                                    progress(&format!(
                                        "Reading keyboard layout definition… {completed}/{total}"
                                    ))
                                    .map_err(anyhow::Error::msg)?;
                                }
                                Ok(())
                            },
                        )
                        .map_err(|e| format!("Layout read failed: {e:#}"))?;
                    if let Some(runtime_firmware_version) = runtime_firmware_cache_token {
                        save_cached_vial_definition(
                            cache_key,
                            definition_size,
                            runtime_firmware_version,
                            &json,
                        );
                    } else {
                        log::info!(
                            "Runtime firmware version unavailable; keyboard definition and QMK settings caches disabled"
                        );
                    }
                    json
                };
                let firmware_version = crate::app::firmware_version_label(
                    runtime_firmware_version.as_deref(),
                    firmware_version_from_vial_json(&json).as_deref(),
                );
                let manufacturer = manufacturer_for_about(&dev.manufacturer, &json);
                let supports_battery_halves = supports_battery_halves_from_vial_json(&json);
                let battery_halves = if supports_battery_halves && !staged_initial_load {
                    progress("Reading split battery levels…")?;
                    match dev_conn.get_battery_halves() {
                        Ok(levels) => levels,
                        Err(e) => {
                            log::warn!("split battery levels read failed: {e}");
                            None
                        }
                    }
                } else {
                    None
                };

                let touchpad_settings_in_definition =
                    Self::layout_json_has_touchpad_settings(&json);
                let qmk_cache_context = runtime_firmware_cache_token.and_then(
                    |runtime_firmware_version| match qmk_settings_cache_context(
                        definition_size,
                        &json,
                        via_protocol,
                        vial_protocol,
                        runtime_firmware_version,
                    ) {
                        Ok(context) => Some(context),
                        Err(error) => {
                            log::warn!(
                                "failed to fingerprint keyboard definition; QMK settings cache disabled: {error}"
                            );
                            None
                        }
                    },
                );
                let (supported_qmk_settings, live_host_capabilities) = if vial_protocol >= 4 {
                    progress("Querying QMK settings…")?;
                    let (mut settings, live_host_capabilities) = current_qmk_settings(
                        &json,
                        || dev_conn.query_qmk_settings(),
                        || {
                            qmk_cache_context.as_ref().and_then(|context| {
                                load_cached_qmk_settings(&cache_keys, context)
                                    .map(|(settings, _)| settings)
                            })
                        },
                    );
                    // Early SM62 builds expose these QSIDs to GET but list them after
                    // 318/319. The paged QMK query advances by the highest ID in a
                    // page, so it can skip 230..239. Probe the actual device before
                    // deciding that its display controls are unavailable.
                    if dev.is_ergohaven_sm62()
                        && !(230..=239).all(|qsid| settings.contains(&qsid))
                    {
                        let probe = (230..=239)
                            .map(|qsid| dev_conn.get_qmk_setting_u8(qsid))
                            .collect::<anyhow::Result<Vec<_>>>();
                        if let Ok(values) = probe {
                            if values[0] <= 3 && values[5] <= 3
                                && values[2] <= 240 && values[7] <= 240
                                && [1, 3, 4, 6, 8, 9].iter().all(|index| values[*index] <= 1)
                            {
                                settings.extend(230..=239);
                                settings.sort_unstable();
                                settings.dedup();
                                log::info!("SM62 display settings available by direct probe");
                            }
                        }
                    }
                    if dev.is_ergohaven_sm62()
                        && (230..=239).all(|qsid| settings.contains(&qsid))
                        && ![240, 241].iter().all(|qsid| settings.contains(qsid))
                    {
                        let dates = [240, 241]
                            .iter()
                            .map(|qsid| dev_conn.get_qmk_setting_u8(*qsid))
                            .collect::<anyhow::Result<Vec<_>>>();
                        if let Ok(values) = dates {
                            if values.iter().all(|value| *value <= 1) {
                                settings.extend([240, 241]);
                                settings.sort_unstable();
                                settings.dedup();
                            }
                        }
                    }
                    if dev.is_ergohaven_sm62()
                        && (230..=239).all(|qsid| settings.contains(&qsid))
                        && ![242, 243].iter().all(|qsid| settings.contains(qsid))
                    {
                        let holds = [242, 243]
                            .iter()
                            .map(|qsid| dev_conn.get_qmk_setting_u16(*qsid))
                            .collect::<anyhow::Result<Vec<_>>>();
                        if let Ok(values) = holds {
                            if values.iter().all(|value| *value <= 10_000) {
                                settings.extend([242, 243]);
                                settings.sort_unstable();
                                settings.dedup();
                            }
                        }
                    }
                    if let Some(context) = qmk_cache_context.as_ref() {
                        save_cached_qmk_settings(cache_key, context, &settings);
                    }
                    (settings, live_host_capabilities)
                } else {
                    (Vec::new(), LiveQmkHostCapabilities::default())
                };
                let has_qmk_setting = |qsid: u16| supported_qmk_settings.contains(&qsid);

                progress("Parsing keyboard layout…")?;
                let mut layout = KeyboardLayout::from_vial_json(&json)
                    .map_err(|e| format!("Layout parse failed: {e}"))?;
                live_host_capabilities.apply(&mut layout);
                use_device_name_for_unnamed_layout(&mut layout, canonical_layout_device_name(&dev));

                progress("Reading layer count…")?;
                log::info!("Getting layer count…");
                let reported_layer_count = dev_conn
                    .get_layer_count()
                    .map(|c| c as usize)
                    .map_err(|e| format!("Layer count read failed: {e:#}"))?;
                let layer_count = normalize_reported_layer_count(reported_layer_count);
                if layer_count != reported_layer_count {
                    log::warn!(
                        "Device reported invalid layer count {reported_layer_count}; using {layer_count}"
                    );
                }
                log::info!("Layer count: {layer_count}");

                let num_keys = layout.keys.len();
                layout.layers =
                    vec![vec![crate::keyboard::KeyBinding::default(); num_keys]; layer_count];

                progress("Reading keymap…")?;
                let initial_layer_count = if staged_initial_load {
                    1
                } else {
                    layer_count
                };
                match dev_conn.get_keymap_buffer(initial_layer_count, layout.rows, layout.cols) {
                    Ok(buf) => {
                        for layer in 0..initial_layer_count {
                            for (ki, key) in layout.keys.iter().enumerate() {
                                let idx = layer * layout.rows * layout.cols
                                    + key.row as usize * layout.cols
                                    + key.col as usize;
                                if let Some(&kc) = buf.get(idx) {
                                    layout.layers[layer][ki] = kc.into();
                                }
                            }
                        }
                        log::info!("Keymap loaded from buffer");
                    }
                    Err(e) => {
                        if staged_initial_load {
                            return Err(format!("Initial staged layer read failed: {e:#}"));
                        }
                        log::warn!("get_keymap_buffer failed: {e}");
                        progress("Reading keymap (compatibility mode)…")?;
                        let mut fallback_error = None;
                        'layers: for layer in 0..initial_layer_count {
                            for (key_index, key) in layout.keys.iter().enumerate() {
                                match dev_conn.get_keycode(layer as u8, key.row, key.col) {
                                    Ok(keycode) => {
                                        layout.layers[layer][key_index] = keycode.into();
                                    }
                                    Err(error) => {
                                        fallback_error = Some(error);
                                        break 'layers;
                                    }
                                }
                            }
                        }
                        if let Some(error) = fallback_error {
                            log::warn!("keymap compatibility read failed: {error:#}");
                        } else {
                            log::info!("Keymap loaded with per-key compatibility reads");
                        }
                    }
                }

                let rmk_native_capabilities =
                    rmk_native_capabilities(&dev_conn).map_err(|error| {
                        format!("RMK native key-action capability read failed: {error:#}")
                    })?;
                // QMK implements the complete Magic range. RMK replies carry
                // an explicit bitmap; legacy RMK definitions remain empty so
                // unsupported writes cannot silently become KC_NO.
                let magic_keycodes = vial_magic_keycodes(&json, rmk_native_capabilities);
                dev_conn.set_vial_magic_keycodes(magic_keycodes);
                let supports_rmk_native_key_actions = rmk_native_capabilities.key_actions;
                let supports_universal_numero = rmk_native_capabilities.universal_numero;
                let supports_universal_symbols = rmk_native_capabilities.universal_symbols;
                let supports_universal_russian_letters = rmk_native_capabilities.russian_letters;
                let supports_extended_russian_letters = rmk_native_capabilities.extended_russian_letters;
                let supports_rmk_native_combo_output = rmk_native_capabilities.combo_output;
                let supports_rmk_native_tap_dance_actions =
                    rmk_native_capabilities.tap_dance_actions;
                let supports_rmk_combo_layers = rmk_native_capabilities.combo_layers;
                layout.live_features.layout |=
                    crate::rmk_native::supports_layout_sync(rmk_native_capabilities);
                if supports_rmk_native_key_actions {
                    let matrix_size = layout.rows.saturating_mul(layout.cols);
                    let native_actions = dev_conn
                        .get_rmk_native_key_actions_in_range(
                            0,
                            initial_layer_count.saturating_mul(matrix_size),
                        )
                        .map_err(|error| format!("RMK native key-action scan failed: {error:#}"))?;
                    let loaded =
                        crate::rmk_native::apply_rmk_native_actions(&mut layout, &native_actions);
                    log::info!("Loaded {loaded} lossless RMK key action(s)");
                }

                if layout.layer_names.len() < layer_count {
                    let start = layout.layer_names.len();
                    layout
                        .layer_names
                        .extend((start..layer_count).map(|layer| layer.to_string()));
                }
                layout.layer_names.truncate(layer_count);
                let mut current_firmware_layer_names = vec![None; layer_count];
                let mut layer_names_from_firmware = vec![false; layer_count];
                if has_qmk_setting(200) {
                    for (layer, current_firmware_name) in current_firmware_layer_names
                        .iter_mut()
                        .enumerate()
                        .take(initial_layer_count)
                    {
                        let qsid = 200 + layer as u16;
                        if !has_qmk_setting(qsid) {
                            continue;
                        }
                        if let Some(name) =
                            firmware_layer_name(&dev_conn, qsid).map_err(|error| {
                                format!("Layer name read failed for qsid {qsid}: {error:#}")
                            })?
                        {
                            *current_firmware_name = Some(name.clone());
                            // A successful empty read is an unnamed layer, not
                            // absent storage: do not resurrect a stale local name.
                            layout.layer_names[layer] = name;
                            layer_names_from_firmware[layer] = true;
                        }
                    }
                }

                let local_layer_names = load_saved_layer_names(&dev.name);
                layout.layer_names = super::device_connect_apply::resolve_layer_names(
                    &layout.layer_names,
                    &layer_names_from_firmware,
                    local_layer_names.as_deref(),
                    layer_count,
                );

                let layer_name_updates = (!staged_initial_load)
                    .then(|| {
                        layer_name_sync_updates(
                            &layout.layer_names,
                            &current_firmware_layer_names,
                            &supported_qmk_settings,
                        )
                    })
                    .unwrap_or_default();
                if !layer_name_updates.is_empty() {
                    progress("Syncing layer names…")?;
                    for (qsid, name) in layer_name_updates {
                        if let Err(e) = dev_conn.set_qmk_setting_string(qsid, &name) {
                            log::warn!(
                                "set_qmk_setting_string failed while syncing qsid {qsid}: {e}"
                            );
                        }
                    }
                }

                progress("Reading keyboard features…")?;
                if !layout.encoders.is_empty() {
                    layout.encoder_layers = vec![vec![0u16; layout.encoders.len()]; layer_count];
                    let encoder_count = layout.encoder_count();
                    for layer in 0..initial_layer_count {
                        let mut per_encoder = vec![(0u16, 0u16); encoder_count];
                        for (encoder_idx, encoder_values) in
                            per_encoder.iter_mut().enumerate().take(encoder_count)
                        {
                            match dev_conn.get_encoder(layer as u8, encoder_idx as u8) {
                                Ok((ccw, cw)) => *encoder_values = (ccw, cw),
                                Err(e) => log::warn!(
                                    "get_encoder(layer={}, idx={}): {}",
                                    layer,
                                    encoder_idx,
                                    e
                                ),
                            }
                        }
                        for (visual_idx, encoder) in layout.encoders.iter().enumerate() {
                            if let Some((ccw, cw)) = per_encoder.get(encoder.encoder_idx as usize) {
                                layout.encoder_layers[layer][visual_idx] =
                                    if encoder.direction == 0 { *ccw } else { *cw };
                            }
                        }
                    }
                }

                let layout_options_value = if layout.layout_options.is_empty() {
                    None
                } else {
                    match dev_conn.get_layout_options() {
                        Ok(value) => Some(value),
                        Err(e) => {
                            log::warn!("get_layout_options: {e}");
                            None
                        }
                    }
                };

                progress("Reading macros…")?;
                let (macro_texts, macro_memory_bytes) = match dev_conn.get_macro_count() {
                    Ok(count) => {
                        log::info!("Macro count: {count}");
                        match dev_conn.get_macro_buffer_size() {
                            Ok(size) => {
                                log::info!("Macro buffer size: {size}");
                                let macro_texts = if staged_initial_load {
                                    vec![Vec::new(); count as usize]
                                } else {
                                    match dev_conn.get_macro_buffer(size, count) {
                                        Ok(buf) => crate::hid::HidDevice::parse_macros(&buf, count),
                                        Err(e) => {
                                            log::warn!("get_macro_buffer: {e}");
                                            vec![Vec::new(); count as usize]
                                        }
                                    }
                                };
                                (macro_texts, Some(size))
                            }
                            Err(e) => {
                                log::warn!("get_macro_buffer_size: {e}");
                                (vec![Vec::new(); count as usize], None)
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("get_macro_count: {e}");
                        (Vec::new(), None)
                    }
                };

                let ((
                    tap_dance_count,
                    combo_count,
                    key_override_count,
                    reported_alt_repeat_count,
                    dynamic_feature_bits,
                ), action_evidence) = if vial_protocol >= 4 {
                    progress("Reading dynamic feature counts…")?;
                    match dev_conn.get_dynamic_entry_report() {
                        Ok(report) => report,
                        Err(e) => {
                            log::warn!("get_dynamic_entry_counts: {e}");
                            ((0, 0, 0, 0, 0), Default::default())
                        }
                    }
                } else {
                    ((0, 0, 0, 0, 0), Default::default())
                };
                let action_evidence = if live_host_capabilities.settings_confirmed
                    && rmk_native_capabilities.version == 0
                    && !is_rmk_vial_definition(&json)
                {
                    action_evidence.with_legacy_ruen_macro_slots(
                        vial_protocol,
                        &json,
                        &supported_qmk_settings,
                    )
                } else {
                    action_evidence
                };
                let vial_features = VialFeatureSupport {
                    action_firmware: if rmk_native_capabilities.version != 0 {
                        crate::action_support::FirmwareFamily::Rmk
                    } else if action_evidence.reports_qmk() {
                        crate::action_support::FirmwareFamily::Qmk
                    } else {
                        crate::action_support::FirmwareFamily::Unknown
                    },
                    action_evidence,
                    universal_macros: rmk_native_capabilities.universal_macros,
                    caps_word: dynamic_feature_bits & (1 << 0) != 0,
                    layer_lock: dynamic_feature_bits & (1 << 1) != 0,
                    persistent_default_layer: vial_protocol >= 5,
                    repeat_key: reported_alt_repeat_count > 0 || rmk_native_capabilities.repeat_key,
                    alt_repeat_key: reported_alt_repeat_count > 0,
                };

                progress("Reading combos…")?;
                let mut combo_entries = if staged_initial_load {
                    vec![ComboEntry::default(); combo_count as usize]
                } else {
                    let count = combo_count;
                    log::info!("Combo count: {count}");
                    let mut entries = Vec::new();
                    for i in 0..count {
                        match dev_conn.get_combo(i) {
                            Ok((keys, output)) => {
                                let layer = if supports_rmk_combo_layers {
                                    dev_conn.get_rmk_combo_layer(i).map_err(|error| {
                                        format!("RMK Combo layer {i} read failed: {error:#}")
                                    })?
                                } else {
                                    None
                                };
                                entries.push(ComboEntry::from_vial(keys, output, layer));
                            }
                            Err(e) => {
                                log::warn!("get_combo({i}): {e}");
                                entries.push(Default::default());
                            }
                        }
                    }
                    entries
                };

                let behavior_settings = if staged_initial_load {
                    BehaviorSettingsState::default()
                } else {
                    progress("Reading QMK settings values…")?;
                    Self::read_behavior_settings(&supported_qmk_settings, &dev_conn)
                };

                let touchpad_settings = if staged_initial_load {
                    TouchpadSettingsState::default()
                } else {
                    Self::read_touchpad_settings(&json, &supported_qmk_settings, &dev_conn)
                };

                progress("Reading Bluetooth settings…")?;
                let bluetooth_settings = if staged_initial_load {
                    BluetoothSettingsState::default()
                } else {
                    Self::read_bluetooth_settings(&json, &supported_qmk_settings, &dev_conn)
                };

                progress("Reading module settings…")?;
                let module_settings = if staged_initial_load {
                    let mut settings =
                        Self::module_settings_from_definition(&json, &supported_qmk_settings);
                    Self::read_initial_module_values(&mut settings, &dev_conn);
                    settings
                } else {
                    Self::read_module_settings(&json, &supported_qmk_settings, &dev_conn)
                };

                let layer_led_settings = if staged_initial_load {
                    LayerLedSettingsState::default()
                } else {
                    Self::read_layer_led_settings(
                        &json,
                        &supported_qmk_settings,
                        layer_count,
                        &dev_conn,
                    )
                };

                // Without a declared lighting backend, the generic RGB loader
                // has nothing to read (including devices with only Layer LEDs).
                let rgb_settings = if skip_rgb || staged_initial_load || layout.lighting_mode.is_none() {
                    RgbSettingsState::default()
                } else {
                    progress("Reading RGB settings…")?;
                    if !dev_conn.is_transport_available() {
                        return Err("HID transport retired before the RGB settings read".into());
                    }
                    let settings = load_rgb_settings(&dev_conn, &layout);
                    if !dev_conn.is_transport_available() {
                        *retired_during_rgb = true;
                        return Err("HID transport retired during the optional RGB settings read".into());
                    }
                    settings
                };

                let display_settings = if dev.supports_dedicated_display_settings()
                    && ((230..=239).all(|qsid| supported_qmk_settings.contains(&qsid))
                        || DISPLAY_COLOR_QSIDS
                            .iter()
                            .all(|qsid| supported_qmk_settings.contains(qsid)))
                {
                    progress("Reading display settings…")?;
                    load_selected_display_settings(&dev, &dev_conn, &supported_qmk_settings)
                        .map_err(|error| format!("Display settings read failed: {error:#}"))?
                } else {
                    DisplaySettingsState::default()
                };

                progress("Reading tap dance entries…")?;
                let mut tap_dance_entries = if staged_initial_load {
                    vec![crate::keycode_picker::TapDanceEntry::default(); tap_dance_count as usize]
                } else {
                    let count = tap_dance_count;
                    log::info!("Tap dance count: {count}");
                    let mut entries = Vec::new();
                    for i in 0..count {
                        match dev_conn.get_tap_dance(i) {
                            Ok((tap, hold, dtap, taphold, term)) => {
                                entries.push(crate::keycode_picker::TapDanceEntry {
                                    on_tap: tap.into(),
                                    on_hold: hold.into(),
                                    on_double_tap: dtap.into(),
                                    on_tap_hold: taphold.into(),
                                    tapping_term: term,
                                });
                            }
                            Err(e) => {
                                log::warn!("get_tap_dance({i}): {e}");
                                entries.push(Default::default());
                            }
                        }
                    }
                    entries
                };

                if !staged_initial_load
                    && (supports_rmk_native_combo_output || supports_rmk_native_tap_dance_actions)
                {
                    let native_actions = dev_conn
                        .get_rmk_native_dynamic_actions(
                            combo_entries.len(),
                            tap_dance_entries.len(),
                        )
                        .map_err(|error| {
                            format!("RMK native dynamic-action scan failed: {error:#}")
                        })?;
                    let loaded = crate::rmk_native::apply_rmk_native_dynamic_actions(
                        &mut combo_entries,
                        &mut tap_dance_entries,
                        combo_count as usize,
                        &native_actions,
                    );
                    log::info!("Loaded {loaded} lossless RMK dynamic action(s)");
                }

                progress("Reading key overrides…")?;
                let key_override_entries = if staged_initial_load {
                    vec![KeyOverrideEntry::default(); key_override_count as usize]
                } else {
                    let count = key_override_count;
                    log::info!("Key Override count: {count}");
                    let mut entries = Vec::new();
                    for i in 0..count {
                        match dev_conn.get_key_override(i) {
                            Ok((
                                trigger,
                                replacement,
                                layers,
                                trigger_mods,
                                negative_mod_mask,
                                suppressed_mods,
                                options,
                            )) => {
                                entries.push(KeyOverrideEntry {
                                    trigger: trigger.into(),
                                    replacement: replacement.into(),
                                    native: None,
                                    layers,
                                    trigger_mods,
                                    negative_mod_mask,
                                    suppressed_mods,
                                    options: KeyOverrideOptionsState::from_bits(options),
                                });
                            }
                            Err(e) => {
                                log::warn!("get_key_override({i}): {e}");
                                entries.push(Default::default());
                            }
                        }
                    }
                    entries
                };

                let alt_repeat_entries = if staged_initial_load {
                    vec![AltRepeatKeyEntry::default(); reported_alt_repeat_count as usize]
                } else {
                    let count = reported_alt_repeat_count;
                    log::info!("Alt Repeat count: {count}");
                    let mut entries = Vec::new();
                    for i in 0..count {
                        match dev_conn.get_alt_repeat_key(i) {
                            Ok((keycode, alt_keycode, allowed_mods, options)) => {
                                entries.push(AltRepeatKeyEntry {
                                    keycode,
                                    alt_keycode,
                                    allowed_mods,
                                    options: AltRepeatKeyOptionsState::from_bits(options),
                                });
                            }
                            Err(e) => {
                                log::warn!("get_alt_repeat_key({i}): {e}");
                                entries.push(Default::default());
                            }
                        }
                    }
                    entries
                };

                let macro_ext_keycodes_disabled_reason = macro_ext_keycodes_disabled_reason(
                    &json,
                    rmk_native_capabilities.vial_macro_ext,
                );
                let supports_macro_ext_keycodes = supports_vial_macro_ext_keycodes(
                    vial_protocol,
                    &json,
                    rmk_native_capabilities.vial_macro_ext,
                );
                let mut deferred_load = if staged_initial_load {
                    let definition_fingerprint = vial_definition_fingerprint(&json)
                        .map_err(|error| format!("Layout fingerprint failed: {error}"))?;
                    let modules_supported = module_settings.supported;
                    let touchpad_supported = touchpad_settings_in_definition
                        && [120u16, 121, 122, 123, 124]
                            .iter()
                            .all(|qsid| supported_qmk_settings.contains(qsid));
                    let bluetooth_supported =
                        Self::bluetooth_settings_supported(&json, &supported_qmk_settings);
                    let layer_leds_supported =
                        Self::layer_led_settings_supported(&json, &supported_qmk_settings);
                    DeferredDeviceLoadState::staged(DeferredDeviceLoadContext {
                        json: std::sync::Arc::new(json.clone()),
                        supported_qmk_settings: std::sync::Arc::new(supported_qmk_settings.clone()),
                        definition_fingerprint,
                        layer_count,
                        rows: layout.rows,
                        cols: layout.cols,
                        encoder_count: layout.encoder_count(),
                        macro_count: macro_texts.len().min(u8::MAX as usize) as u8,
                        macro_memory_bytes,
                        tap_dance_count,
                        combo_count,
                        key_override_count,
                        alt_repeat_count: reported_alt_repeat_count,
                        modules_supported,
                        touchpad_supported,
                        bluetooth_supported,
                        layer_leds_supported,
                        rgb_supported: layout.supports_rgb,
                        lighting_mode: layout.lighting_mode.clone(),
                        supports_rmk_native_key_actions,
                        supports_universal_numero,
                        supports_universal_symbols,
                        supports_universal_russian_letters,
                        supports_extended_russian_letters,
                        supports_rmk_native_combo_output,
                        supports_rmk_native_tap_dance_actions,
                        supports_rmk_combo_layers,
                    })
                } else {
                    DeferredDeviceLoadState::complete(layer_count)
                };
                if skip_rgb && layout.supports_rgb {
                    // The editor can use the fresh keymap, but the omitted
                    // lighting state must not be sold as a complete backup.
                    deferred_load.set_section_status(
                        DeferredLoadSection::Rgb,
                        DeferredLoadStatus::Failed("Failed to read RGB lighting settings".into()),
                    );
                }

                let native_rmk_marker = supports_rmk_native_key_actions
                    || supports_rmk_native_combo_output
                    || supports_rmk_native_tap_dance_actions
                    || supports_rmk_combo_layers;
                let legacy_qube = layout.live_features.time && layout.live_features.media;
                let firmware_update_target = crate::app::firmware_release_target_for_usb(
                    dev.vendor_id,
                    dev.product_id,
                    firmware_version.as_deref(),
                    &json,
                    legacy_qube,
                    native_rmk_marker,
                    Some(&dev.name),
                );

                let about_info = DeviceAboutInfo {
                    manufacturer,
                    product: dev.name.clone(),
                    definition_product_name: None,
                    vendor_id: dev.vendor_id,
                    product_id: dev.product_id,
                    path: dev.path.clone(),
                    firmware_version,
                    supports_application_layouts,
                    application_layout_geometry,
                    application_layout_probe_failed,
                    firmware_update_target,
                    supports_battery_halves,
                    battery_refresh_mode: BatteryRefreshMode::Legacy,
                    battery_halves,
                    via_protocol,
                    vial_protocol,
                    keyboard_id,
                    macro_entries: macro_texts.len(),
                    macro_memory_bytes,
                    supports_macro_delays: !macro_texts.is_empty(),
                    supports_macro_ext_keycodes,
                    macro_ext_keycodes_disabled_reason,
                    tap_dance_entries: tap_dance_entries.len(),
                    combo_entries: combo_entries.len(),
                    key_override_entries: key_override_entries.len(),
                    alt_repeat_entries: alt_repeat_entries.len(),
                    caps_word: vial_features.caps_word,
                    layer_lock: vial_features.layer_lock,
                    qmk_settings: !supported_qmk_settings.is_empty(),
                    rynk: None,
                };

                progress("Applying keyboard layout…")?;
                drop(standby_animation_load);
                Ok(ConnectResult {
                    device_name: dev.name.clone(),
                    keyboard_id,
                    vial_unlock_status,
                    hid_device: Some(dev_conn.into()),
                    about_info,
                    layer_names_from_firmware,
                    macro_texts,
                    supports_macro_ext_keycodes,
                    supports_rmk_native_key_actions,
                    supports_universal_numero,
                    supports_universal_symbols,
                    supports_universal_russian_letters,
                    supports_extended_russian_letters,
                    supports_rmk_native_combo_output,
                    supports_rmk_native_tap_dance_actions,
                    magic_keycodes,
                    supports_rmk_combo_layers,
                    macro_ext_keycodes_disabled_reason,
                    tap_dance_entries,
                    combo_entries,
                    combo_term: behavior_settings.combo_term,
                    auto_shift_options: behavior_settings.auto_shift_options,
                    auto_shift_timeout: behavior_settings.auto_shift_timeout,
                    mouse_keys_settings: behavior_settings.mouse_keys,
                    touchpad_settings,
                    bluetooth_settings,
                    module_settings,
                    tap_hold_settings: behavior_settings.tap_hold,
                    magic_settings: behavior_settings.magic,
                    one_shot_settings: behavior_settings.one_shot,
                    grave_escape_settings: behavior_settings.grave_escape,
                    layer_led_settings,
                    rgb_settings,
                    display_settings,
                    layout_options_value,
                    key_override_entries,
                    alt_repeat_entries,
                    vial_features,
                    layout,
                    layer_count,
                    supported_qmk_settings,
                    deferred_load,
                    rynk_read_losses: Vec::new(),
                })
            });

            let result = result.and_then(ConnectResult::require_live_transport);
            let _ = tx.send(ConnectTaskMessage::Done(Box::new(result)));
        });
    }

    pub(super) fn resume_pending_device_connect(&mut self) {
        if self.hid_write_task_owner_active()
            || self.qmk_settings_write_busy()
            || matches!(self.connect_state, ConnectState::Loading { .. })
        {
            return;
        }
        let Some(identity) = self.pending_device_connect.take() else {
            return;
        };
        let mut matches = self
            .device_manager
            .devices()
            .iter()
            .enumerate()
            .filter_map(|(index, device)| identity.matches(device).then_some(index));
        let Some(device_idx) = matches.next() else {
            self.selected_device = None;
            self.pending_device_connect = Some(identity);
            self.start_device_scan();
            return;
        };
        if matches.next().is_some() {
            self.selected_device = None;
            self.connect_state = ConnectState::SelectingDevice;
            self.status_msg.clear();
            return;
        }
        self.start_connect(device_idx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn live_capabilities_replace_cache_even_when_firmware_version_is_unchanged() {
        let (settings, host) = current_qmk_settings(
            &serde_json::Value::Null,
            || Ok((333..=371).collect()),
            || panic!("A successful discovery must not reuse pre-date cached capabilities"),
        );
        assert!(DATE_QSIDS.iter().all(|qsid| settings.contains(qsid)));
        assert!(host.extended_protocol);
        let (older, host) = current_qmk_settings(
            &serde_json::Value::Null,
            || Ok(vec![333]),
            || Some((333..=371).collect()),
        );
        assert!(
            !older.contains(&357),
            "Downgrades must also remove stale capabilities"
        );
        assert!(!host.extended_protocol);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn capability_query_failure_can_use_previous_cache() {
        assert_eq!(
            current_qmk_settings(
                &serde_json::Value::Null,
                || Err(anyhow::anyhow!("offline")),
                || Some(vec![333]),
            ),
            (vec![333], LiveQmkHostCapabilities::default())
        );
        let (cached, host) = current_qmk_settings(
            &serde_json::Value::Null,
            || Err(anyhow::anyhow!("timeout after firmware downgrade")),
            || Some((333..=371).collect()),
        );
        assert!(cached.contains(&357));
        assert!(
            !host.extended_protocol,
            "a cache must never authorize BA/AF on this connection"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn legacy_lcd_definition() -> serde_json::Value {
        serde_json::json!({
            "name": "Legacy LCD keyboard",
            "matrix": { "rows": 1, "cols": 1 },
            "layouts": { "keymap": [["0,0"]] },
            "settings": [{
                "name": "LCD settings",
                "fields": [
                    { "qsid": 318, "type": "integer" },
                    { "qsid": 319, "type": "select" }
                ]
            }]
        })
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn legacy_lcd_clock_is_applied_only_from_fresh_qmk_capabilities() {
        let definition = legacy_lcd_definition();
        let mut layout = KeyboardLayout::from_vial_json(&definition).unwrap();
        assert!(!layout.live_features.time);
        let (_, host) = current_qmk_settings(
            &definition,
            || Ok(vec![318, 319]),
            || panic!("fresh capabilities must win"),
        );
        host.apply(&mut layout);
        assert!(layout.live_features.time);
        assert!(!layout.live_features.extended_host_protocol);

        let (cached, host) = current_qmk_settings(
            &definition,
            || Err(anyhow::anyhow!("device unavailable")),
            || Some([318, 319].into_iter().chain(333..=371).collect()),
        );
        assert!(cached.contains(&318));
        let mut layout = KeyboardLayout::from_vial_json(&definition).unwrap();
        host.apply(&mut layout);
        assert!(!layout.live_features.time);
        assert!(!layout.live_features.extended_host_protocol);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn phenom_split_lcd_enables_time_and_date_only_with_live_display_fields() {
        let mut definition = legacy_lcd_definition();
        definition["settings"] = serde_json::json!([
            {"name":"Phenom left display", "fields":[
                {"qsid":450,"type":"select","title":"Default mode","variants":["Clock","Player","Layout"]},
                {"qsid":460,"type":"boolean","title":"Show date","bit":0}
            ]},
            {"name":"Phenom right display", "fields":[
                {"qsid":455,"type":"select","title":"Default mode","variants":["Clock","Player","Layout"]},
                {"qsid":461,"type":"boolean","title":"Show date","bit":0}
            ]}
        ]);
        let ids = [450, 455, 460, 461];
        let cap = |settings: &[u16]| current_qmk_settings(&definition, || Ok(settings.to_vec()), || None).1;
        let mut layout = KeyboardLayout::from_vial_json(&definition).unwrap();
        assert!(!layout.live_features.time);
        cap(&ids).apply(&mut layout);
        assert!(layout.live_features.time && layout.live_features.extended_host_protocol);
        assert!(!cap(&ids[..3]).lcd_clock);
        let (_, cached) = current_qmk_settings(&definition, || Err(anyhow::anyhow!("unavailable")), || Some(ids.to_vec()));
        assert!(!cached.lcd_clock && !cached.extended_protocol);
        definition["settings"][0]["fields"][0]["title"] = "Unrelated".into();
        let (_, mismatched) = current_qmk_settings(&definition, || Ok(ids.to_vec()), || None);
        assert!(!mismatched.lcd_clock && !mismatched.extended_protocol);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn legacy_lcd_inference_preserves_rmk_and_explicit_live_features() {
        let mut definition = legacy_lcd_definition();
        definition["firmware"] = serde_json::json!({ "name": "RMK" });
        let (_, host) = current_qmk_settings(&definition, || Ok(vec![318, 319]), || None);
        let mut layout = KeyboardLayout::from_vial_json(&definition).unwrap();
        host.apply(&mut layout);
        assert!(
            !layout.live_features.time,
            "QMK LCD inference is not an RMK capability"
        );
        layout.live_features.time = true;
        LiveQmkHostCapabilities::default().apply(&mut layout);
        assert!(
            layout.live_features.time,
            "retain explicit backend metadata"
        );
    }

    #[test]
    fn unnamed_m4cr0pad_definition_uses_hid_name_for_encoder_layout() {
        let json = serde_json::json!({
            "matrix": { "rows": 5, "cols": 3 },
            "layouts": {
                "keymap": [
                    [{ "x": 1.25 }, "1,0", "1,1", "1,2"],
                    ["0,1\n\n\n\n\n\n\n\n\ne", { "x": 0.25 }, "2,0", "2,1", "2,2"],
                    ["0,2", { "x": 0.25 }, "3,0", "3,1", "3,2"],
                    ["0,0\n\n\n\n\n\n\n\n\ne", { "x": 0.25 }, "4,0", "4,1", "4,2"]
                ]
            }
        });
        let mut layout = KeyboardLayout::from_vial_json(&json).unwrap();

        assert_eq!(layout.name, "Unknown");
        use_device_name_for_unnamed_layout(&mut layout, "M4CR0Pad v3");

        assert_eq!(layout.name, "M4CR0Pad v3");
        assert!(layout_uses_combined_encoder_press(&layout));
        assert_eq!(layout.encoders.len(), 2);

        let geometry = LayoutGeometry {
            offset_x: 0.0,
            offset_y: 0.0,
            unit: 64.0,
            padding: 3.0,
            layout_h: 256.0,
        };
        let key_rects = layout
            .keys
            .iter()
            .enumerate()
            .map(|(key_idx, key)| (key_idx, layout_physical_key_rect(key, geometry)))
            .collect::<Vec<_>>();
        let encoder_rect = layout
            .encoders
            .iter()
            .map(|encoder| layout_physical_encoder_rect(encoder, geometry))
            .reduce(|left, right| left.union(right))
            .unwrap();
        let press_rects = encoder_press_key_rects(&layout, &key_rects, &[(0, encoder_rect)], &[]);

        assert_eq!(press_rects.len(), 1);
        let press_key = &layout.keys[press_rects[0].key_idx];
        assert_eq!((press_key.row, press_key.col), (0, 2));
        assert_eq!(press_rects[0].press_rect.center(), encoder_rect.center());
    }

    #[test]
    fn corrupt_m4cr0pad_product_name_still_selects_combined_encoder_layout() {
        let device = crate::device::Device {
            name: "Ль".to_owned(),
            vendor_id: 0xE126,
            product_id: 0x0042,
            manufacturer: "Ergohaven".to_owned(),
            serial_number: "test-pad".to_owned(),
            bus_type: "Usb".to_owned(),
            path: "/dev/hidraw4".to_owned(),
            instance_token: "test-instance".to_owned(),
            firmware: FirmwareProtocol::Vial,
        };
        let mut layout = KeyboardLayout::from_vial_json(&serde_json::json!({
            "matrix": { "rows": 5, "cols": 3 },
            "layouts": {
                "keymap": [
                    [{ "x": 1.25 }, "1,0", "1,1", "1,2"],
                    ["0,1\n\n\n\n\n\n\n\n\ne", { "x": 0.25 }, "2,0", "2,1", "2,2"],
                    ["0,2", { "x": 0.25 }, "3,0", "3,1", "3,2"],
                    ["0,0\n\n\n\n\n\n\n\n\ne", { "x": 0.25 }, "4,0", "4,1", "4,2"]
                ]
            }
        }))
        .unwrap();

        use_device_name_for_unnamed_layout(&mut layout, canonical_layout_device_name(&device));

        assert_eq!(layout.name, "M4CR0Pad v3");
        assert!(layout_uses_combined_encoder_press(&layout));
        assert!(layout.keys.iter().any(|key| (key.row, key.col) == (0, 2)));
    }

    #[test]
    fn vial_layout_name_is_not_replaced_when_present() {
        let json = serde_json::json!({
            "name": "Firmware layout name",
            "matrix": { "rows": 1, "cols": 1 },
            "layouts": { "keymap": [["0,0"]] }
        });
        let mut layout = KeyboardLayout::from_vial_json(&json).unwrap();

        use_device_name_for_unnamed_layout(&mut layout, "M4CR0Pad v3");

        assert_eq!(layout.name, "Firmware layout name");
    }

    #[test]
    fn replacement_connect_cancels_the_only_active_worker_and_queues_identity() {
        let ctx = egui::Context::default();
        let creation_context = eframe::CreationContext::_new_kittest(ctx);
        let mut app = EntropyApp::new(&creation_context);
        let target = crate::device::Device {
            name: "M4CR0Pad v3".to_owned(),
            vendor_id: 0xE126,
            product_id: 0x0042,
            manufacturer: "Ergohaven".to_owned(),
            serial_number: "test-pad".to_owned(),
            bus_type: "Usb".to_owned(),
            path: "/dev/hidraw4".to_owned(),
            instance_token: "new-instance".to_owned(),
            firmware: FirmwareProtocol::Vial,
        };
        let identity = target.stable_identity();
        app.device_manager.replace_devices(vec![target]);
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        app.connect_state = ConnectState::Loading {
            device: app.device_manager.devices()[0].clone(),
            rx: std::sync::mpsc::channel().1,
            started_at: std::time::Instant::now(),
            last_progress_at: std::time::Instant::now(),
            cancel: cancel.clone(),
            reconnect: None,
        };

        app.start_connect(0);

        assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(app.pending_device_connect, Some(identity));
        assert!(matches!(app.connect_state, ConnectState::Loading { .. }));
    }

    #[test]
    fn reported_layer_count_is_never_zero() {
        assert_eq!(normalize_reported_layer_count(0), 1);
        assert_eq!(normalize_reported_layer_count(4), 4);
    }

    #[test]
    fn disconnect_after_initial_keymap_read_fails_rmk_capability_probe() {
        let (device, _) = crate::hid::HidDevice::test_device_with_fault_after_requests(Some((
            1,
            crate::hid::TestHidFault::Disconnect,
        )));

        device.get_keymap_buffer(1, 1, 1).unwrap();
        let error = rmk_native_capabilities(&device).unwrap_err();

        assert!(
            crate::hid::is_transport_disconnect_error(&error),
            "{error:#}"
        );
    }

    #[test]
    fn disconnect_after_initial_keymap_read_fails_layer_name_probe() {
        let (device, _) = crate::hid::HidDevice::test_device_with_fault_after_requests(Some((
            1,
            crate::hid::TestHidFault::Disconnect,
        )));

        device.get_keymap_buffer(1, 1, 1).unwrap();
        let error = firmware_layer_name(&device, 200).unwrap_err();

        assert!(
            crate::hid::is_transport_disconnect_error(&error),
            "{error:#}"
        );
    }

    #[test]
    fn timeout_after_initial_keymap_read_keeps_rmk_capability_probe_optional() {
        let (device, recorder) = crate::hid::HidDevice::test_device_with_fault_after_requests(
            Some((1, crate::hid::TestHidFault::Timeout)),
        );

        device.get_keymap_buffer(1, 1, 1).unwrap();

        assert_eq!(
            rmk_native_capabilities(&device).unwrap(),
            crate::rmk_native::RmkNativeCapabilities::default()
        );
        assert_eq!(
            device.cached_rmk_native_capabilities().unwrap(),
            crate::rmk_native::RmkNativeCapabilities::default()
        );
        assert!(device
            .encode_vial_binding(rmk_types::action::KeyAction::No.into())
            .is_err());
        assert!(device
            .set_rmk_key_action(0, 0, 0, rmk_types::action::KeyAction::No)
            .is_err());
        assert!(recorder.requests().iter().all(|r| r[0] != 7));
        assert_eq!(recorder.requests().len(), 2, "absence is cached");
        // Standard Vial keymaps remain usable without a native codec.
        device.get_keymap_buffer(1, 1, 1).unwrap();
    }

    #[test]
    fn timeout_after_initial_keymap_read_keeps_layer_name_probe_optional() {
        let (device, _) = crate::hid::HidDevice::test_device_with_fault_after_requests(Some((
            1,
            crate::hid::TestHidFault::Timeout,
        )));

        device.get_keymap_buffer(1, 1, 1).unwrap();

        assert_eq!(firmware_layer_name(&device, 200).unwrap(), None);
    }

    #[test]
    fn unsupported_layer_name_qsids_do_not_schedule_hid_requests() {
        let names = vec!["Main".to_owned(), "Nav".to_owned()];
        let current = vec![None, None];

        assert!(layer_name_sync_updates(&names, &current, &[1, 2, 3]).is_empty());
    }

    #[test]
    fn cleared_layer_name_sync_writes_empty_only_when_supported_and_read() {
        let names = vec![String::new(); 3];
        let current = vec![Some("Old".into()), None, Some("Old".into())];
        assert_eq!(
            layer_name_sync_updates(&names, &current, &[200, 201]),
            vec![(200, String::new())]
        );
    }

    #[test]
    fn layer_name_sync_only_writes_supported_changed_names() {
        let names = vec!["Main".to_owned(), "Nav".to_owned(), "Symbols".to_owned()];
        let current = vec![
            Some("Main".to_owned()),
            Some(String::new()),
            Some("Old symbols".to_owned()),
        ];

        assert_eq!(
            layer_name_sync_updates(&names, &current, &[200, 201]),
            vec![(201, "Nav".to_owned())]
        );
    }

    #[test]
    fn vial_magic_capabilities_distinguish_rmk_and_qmk_with_the_same_product_id() {
        let mut definition = serde_json::json!({
            "name": "Ergohaven K:03",
            "vendorId": "0xE126",
            "productId": "0x0070",
            "firmware": {"version": "4.2.0"}
        });
        let legacy = crate::rmk_native::RmkNativeCapabilities::default();
        assert_eq!(
            vial_magic_keycodes(&definition, legacy),
            crate::keycode::QMK_MAGIC_KEYCODE_ALL_MASK
        );

        definition["firmware"] = serde_json::json!({"version": "0.1.6"});
        definition["customKeycodes"] = serde_json::json!([{"name": "BT0"}, {"name": "BT_CLR"}]);
        assert_eq!(vial_magic_keycodes(&definition, legacy), 0);

        definition["firmware"]["name"] = serde_json::json!("RMK");
        definition.as_object_mut().unwrap().remove("customKeycodes");
        assert_eq!(vial_magic_keycodes(&definition, legacy), 0);

        let native = crate::rmk_native::RmkNativeCapabilities {
            version: 2,
            magic_keycodes: 0x7_3ff1_ffff,
            ..Default::default()
        };
        assert_eq!(vial_magic_keycodes(&definition, native), native.magic_keycodes);
    }

    #[test]
    fn rmk_default_vial_definition_disables_macro_ext_keycodes() {
        let json = serde_json::json!({
            "name": "RMK Keyboard",
            "vendorId": "0x4C4B",
            "productId": "0x4643"
        });

        assert!(!supports_vial_macro_ext_keycodes(6, &json, false));
        assert!(supports_vial_macro_ext_keycodes(6, &json, true));
    }

    #[test]
    fn non_rmk_vial_protocol_five_keeps_macro_ext_keycodes_enabled() {
        let json = serde_json::json!({
            "name": "Entropy Keyboard",
            "vendorId": "0xFEED",
            "productId": "0x0001"
        });

        assert!(supports_vial_macro_ext_keycodes(5, &json, false));
    }

    #[test]
    fn reads_firmware_version_from_embedded_firmware_metadata() {
        let json = serde_json::json!({
            "firmware": {
                "version": "4.0.5"
            },
            "firmwareVersion": "3.9.9"
        });

        assert_eq!(
            firmware_version_from_vial_json(&json).as_deref(),
            Some("4.0.5")
        );
    }

    #[test]
    fn reads_legacy_firmware_version_metadata() {
        let json = serde_json::json!({
            "firmwareVersion": "4.0.5"
        });

        assert_eq!(
            firmware_version_from_vial_json(&json).as_deref(),
            Some("4.0.5")
        );
    }

    #[test]
    fn about_manufacturer_falls_back_to_vial_metadata() {
        let json = serde_json::json!({
            "manufacturer": "Ergohaven"
        });

        assert_eq!(manufacturer_for_about("", &json), "Ergohaven");
    }

    #[test]
    fn about_manufacturer_prefers_the_hid_identity() {
        let json = serde_json::json!({
            "manufacturer": "Firmware fallback"
        });

        assert_eq!(manufacturer_for_about("  Ergohaven  ", &json), "Ergohaven");
    }

    #[test]
    fn reads_entropy_battery_halves_metadata() {
        let json = serde_json::json!({
            "entropy": {
                "batteryHalves": true
            }
        });

        assert!(supports_battery_halves_from_vial_json(&json));
    }

    fn cache_device(bus_type: &str, serial_number: &str) -> crate::device::Device {
        crate::device::Device {
            name: "K:04".to_owned(),
            vendor_id: 0xE126,
            product_id: 0x0074,
            manufacturer: "Ergohaven".to_owned(),
            serial_number: serial_number.to_owned(),
            bus_type: bus_type.to_owned(),
            path: if bus_type.eq_ignore_ascii_case("bluetooth") {
                format!("/org/bluez/hci0/dev_{}", serial_number.replace(':', "_"))
            } else {
                "/dev/hidraw4".to_owned()
            },
            instance_token: String::new(),
            firmware: FirmwareProtocol::Vial,
        }
    }

    #[test]
    fn bluetooth_schema_cache_key_survives_peer_address_changes() {
        let first = device_cache_keys(&cache_device("Bluetooth", "AA:BB:CC:DD:EE:01"), 0x1234);
        let second = device_cache_keys(&cache_device("Bluetooth", "AA:BB:CC:DD:EE:02"), 0x1234);

        assert_eq!(first[0], second[0]);
        assert_ne!(first.last(), second.last());
    }

    #[test]
    fn bluetooth_schema_cache_key_survives_kernel_and_bluez_metadata() {
        let kernel = cache_device("Bluetooth", "AA:BB:CC:DD:EE:01");
        let mut bluez = kernel.clone();
        bluez.manufacturer.clear();

        assert_eq!(
            device_cache_keys(&kernel, 0x1234)[0],
            device_cache_keys(&bluez, 0x1234)[0]
        );
    }

    #[test]
    fn usb_schema_cache_stays_bound_to_the_device_serial() {
        let first = device_cache_keys(&cache_device("Usb", "keyboard-1"), 0x1234);
        let second = device_cache_keys(&cache_device("Usb", "keyboard-2"), 0x1234);

        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert_ne!(first[0], second[0]);
    }

    #[test]
    fn vial_definition_cache_filename_includes_schema_version_and_size() {
        assert_eq!(
            cached_vial_definition_file_name("keyboard", 0x1234),
            "definition_v4_keyboard_00001234.json"
        );
        assert_ne!(
            cached_vial_definition_file_name("keyboard", 0x1234),
            cached_vial_definition_file_name("keyboard", 0x1235)
        );
    }

    fn cache_context(json: &serde_json::Value) -> QmkSettingsCacheContext {
        qmk_settings_cache_context(0x1234, json, 9, 6, "1.2.3").unwrap()
    }

    fn test_cache_dir(name: &str) -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "entropy-device-connect-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn cached_vial_definition_same_size_requires_direct_runtime_firmware_version() {
        let cache_dir = test_cache_dir("same-size-definition");
        let cache_key = "keyboard";
        let definition_size = 0x1234;
        let cached_json = serde_json::json!({"settings": [120]});
        let cached = CachedVialDefinition {
            version: VIAL_DEFINITION_CACHE_VERSION,
            runtime_firmware_version: "1.2.3".to_owned(),
            json: cached_json.clone(),
        };
        let path = cached_vial_definition_path_in(&cache_dir, cache_key, definition_size);
        std::fs::write(path, serde_json::to_vec(&cached).unwrap()).unwrap();

        assert_eq!(
            load_cached_vial_definition_from_dir(
                &cache_dir,
                cache_key,
                definition_size,
                Some("1.2.3")
            ),
            Some(cached_json)
        );
        assert_eq!(
            load_cached_vial_definition_from_dir(
                &cache_dir,
                cache_key,
                definition_size,
                Some("1.2.4")
            ),
            None
        );
        assert_eq!(
            load_cached_vial_definition_from_dir(&cache_dir, cache_key, definition_size, None),
            None
        );

        std::fs::remove_dir_all(cache_dir).unwrap();
    }

    #[test]
    fn qmk_settings_cache_reuses_matching_definition_and_protocol_metadata() {
        let context = cache_context(&serde_json::json!({"settings": [120, 121]}));
        let cached = CachedQmkSettings::new(&context, &[120, 121]);
        let text = serde_json::to_string(&cached).unwrap();

        assert_eq!(
            parse_cached_qmk_settings(&text, &context),
            Some(vec![120, 121])
        );
    }

    #[test]
    fn qmk_settings_cache_rejects_same_size_definition_changes() {
        let first_json = serde_json::json!({"settings": [120]});
        let second_json = serde_json::json!({"settings": [121]});
        assert_eq!(
            serde_json::to_vec(&first_json).unwrap().len(),
            serde_json::to_vec(&second_json).unwrap().len()
        );

        let first_context = cache_context(&first_json);
        let second_context = cache_context(&second_json);
        let cached = CachedQmkSettings::new(&first_context, &[120]);
        let text = serde_json::to_string(&cached).unwrap();

        assert_eq!(parse_cached_qmk_settings(&text, &second_context), None);
    }

    #[test]
    fn qmk_settings_cache_rejects_protocol_and_firmware_changes() {
        let context = cache_context(&serde_json::json!({"settings": [120]}));
        let cached = CachedQmkSettings::new(&context, &[120]);
        let text = serde_json::to_string(&cached).unwrap();

        let mut changed_size = context.clone();
        changed_size.definition_size += 1;
        assert_eq!(parse_cached_qmk_settings(&text, &changed_size), None);

        let mut changed_via_protocol = context.clone();
        changed_via_protocol.via_protocol += 1;
        assert_eq!(
            parse_cached_qmk_settings(&text, &changed_via_protocol),
            None
        );

        let mut changed_protocol = context.clone();
        changed_protocol.vial_protocol += 1;
        assert_eq!(parse_cached_qmk_settings(&text, &changed_protocol), None);

        let mut changed_firmware = context.clone();
        changed_firmware.runtime_firmware_version = "1.2.4".to_owned();
        assert_eq!(parse_cached_qmk_settings(&text, &changed_firmware), None);
    }

    #[test]
    fn runtime_firmware_version_cache_token_requires_a_direct_value() {
        assert_eq!(runtime_firmware_version_cache_token(None), None);
        assert_eq!(runtime_firmware_version_cache_token(Some("   ")), None);
        assert_eq!(
            runtime_firmware_version_cache_token(Some(" 1.2.3 ")),
            Some("1.2.3")
        );
    }

    #[test]
    fn qmk_settings_cache_rejects_legacy_unversioned_entries() {
        let context = cache_context(&serde_json::json!({"settings": [120]}));

        assert_eq!(parse_cached_qmk_settings("[120,121]", &context), None);
    }
}
