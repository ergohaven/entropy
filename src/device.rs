#[cfg(not(target_arch = "wasm32"))]
#[path = "usb_discovery.rs"]
mod usb_discovery;
#[cfg(any(target_os = "macos", test))]
#[path = "macos_usb_metadata.rs"]
pub(crate) mod macos_usb_metadata;
#[cfg(any(target_os = "macos", test))]
#[path = "macos_usb_discovery.rs"]
mod macos_usb_discovery;
use crate::firmware::FirmwareProtocol;

const ERGOHAVEN_VENDOR_ID: u16 = 0xE126;
const ERGOHAVEN_DISPLAY_MACROPAD_PRODUCT_IDS: [u16; 2] = [0x0041, 0x0042];
const M4CR0PAD_V2_PRODUCT_ID: u16 = 0x0041;
const M4CR0PAD_V3_PRODUCT_ID: u16 = 0x0042;
const SM62_PRODUCT_ID: u16 = 0x00B2;
const K04_QUBE_PRODUCT_ID_START: u16 = 0x0071;
const K04_QUBE_PRODUCT_ID_END: u16 = 0x0073;

/// UI product label only. Keep reported names unchanged for identity and storage.
pub(crate) fn product_display_name(vendor_id: u16, product_id: u16, reported: &str) -> &str {
    if vendor_id == ERGOHAVEN_VENDOR_ID && product_id == M4CR0PAD_V3_PRODUCT_ID {
        "Macropad"
    } else {
        reported
    }
}

/// Extract only a trailing advertised BT profile; never rewrite device identity.
fn split_bluetooth_profile_name(name: &str) -> Option<(&str, &str)> {
    let (model, profile) = name.trim().rsplit_once(char::is_whitespace)?;
    let index = profile.strip_prefix("BT")?;
    let model = model.trim_end();
    (!model.is_empty() && !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some((model, profile))
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeviceIdentity {
    vendor_id: u16,
    product_id: u16,
    serial_number: String,
    manufacturer: String,
    product_name: String,
    bluetooth: bool,
}

impl DeviceIdentity {
    pub(crate) fn matches(&self, device: &Device) -> bool {
        if self.bluetooth != device.is_bluetooth_transport()
            || self.vendor_id != device.vendor_id
            || self.product_id != device.product_id
        {
            return false;
        }

        let serial_number = normalized_device_identity(&device.serial_number);
        if !self.serial_number.is_empty() {
            return self.serial_number == serial_number;
        }

        serial_number.is_empty()
            && self.manufacturer == normalized_device_identity(&device.manufacturer)
            && self.product_name == normalized_device_identity(device.storage_name())
    }
}

/// Represents a connected Vial/HID keyboard device.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Device {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: String,
    pub serial_number: String,
    #[serde(default)]
    pub bus_type: String,
    /// HID path used by Vial.
    pub path: String,
    /// Identifies one concrete OS enumeration of this HID endpoint. On Linux
    /// `/dev/hidrawN` can be reused after a quick unplug/replug, so the path
    /// alone is not enough to decide that the existing open handle is alive.
    #[serde(default)]
    pub(crate) instance_token: String,
    pub firmware: FirmwareProtocol,
}

fn describe_devices(vial: usize, rynk: usize) -> String {
    match (vial, rynk) {
        (0, 0) => "Found 0 device(s)".to_string(),
        (_, 0) => format!("Found {vial} Vial device(s)"),
        (0, _) => format!("Found {rynk} Rynk device(s)"),
        (_, _) => format!("Found {vial} Vial and {rynk} Rynk device(s)"),
    }
}

impl Device {
    /// Explicit firmware product marker, never inferred from USB or shared PID alone.
    pub(crate) fn is_named_k03_qube(&self) -> bool {
        self.product_id == 0x0070 && self.named_classic_qube().is_some()
    }
    /// Firmware markers are board-scoped; standalone shares these product IDs.
    pub(crate) fn classic_qube_names(&self) -> Option<(&'static str, &'static str, &'static str)> {
        let profile = self.classic_qube_profile()?;
        Some((profile.caption, profile.storage, profile.asset?))
    }
    pub(crate) fn classic_qube_profile(&self) -> Option<&'static crate::qube_profile::QubeProfile> {
        crate::qube_profile::classic_candidate(self.vendor_id, self.product_id, self.firmware, self.is_bluetooth_transport())
    }
    pub(crate) fn named_classic_qube(&self) -> Option<&'static str> {
        self.classic_qube_profile().filter(|p| p.matches_caption(&self.name)).map(|p| p.caption)
    }
    /// Keep pre-rename user settings/cache namespaces, not transport diagnostics.
    pub(crate) fn storage_name(&self) -> &str {
        self.classic_qube_profile().filter(|p| p.matches_caption(&self.name))
            .map_or(self.name.as_str(), |p| p.storage)
    }
    /// The dedicated customization page implements only these two protocols.
    /// Other LCD/OLED devices keep their definition-driven settings routes;
    /// QSID numbers are firmware-local and cannot identify this protocol.
    pub(crate) fn supports_dedicated_display_settings(&self) -> bool {
        self.firmware == FirmwareProtocol::Vial
            && (self.is_ergohaven_display_macropad() || self.is_ergohaven_sm62())
    }

    /// Repair discovery metadata before it reaches UI and connection identity.
    /// Linux can expose a truncated USB product string and may transiently
    /// report zero VID/PID while the canonical sysfs HID path has both values.
    fn normalize_discovered_identity(&mut self) {
        #[cfg(target_os = "linux")]
        if self.vendor_id == 0 || self.product_id == 0 {
            if let Some((vendor_id, product_id)) = linux_hid_vid_pid(&self.instance_token) {
                self.vendor_id = vendor_id;
                self.product_id = product_id;
            }
        }

        if self.is_m4cr0pad_v3() {
            self.name = "M4CR0Pad v3".to_owned();
        }
    }

    /// Conservative physical reservation policy shared by the UI and transport.
    /// Endpoint equality always wins; a proven USB parent precedes serial hints.
    /// Missing serials do not prove that two same-model keyboards are distinct.
    pub(crate) fn may_share_physical_device(&self, other: &Device) -> bool {
        if (!self.path.is_empty() && self.path.eq_ignore_ascii_case(&other.path))
            || (!self.instance_token.is_empty() && self.instance_token == other.instance_token)
        {
            return true;
        }
        // USB serials and Bluetooth addresses are unrelated namespaces. Known
        // Ergohaven product families, however, use the same assigned PID ranges
        // on both transports. Distinct families may coexist; unknown products
        // and two endpoints of the same family retain the conservative fallback.
        if self.vendor_id == ERGOHAVEN_VENDOR_ID
            && other.vendor_id == ERGOHAVEN_VENDOR_ID
            && self.product_id != 0
            && other.product_id != 0
            && ((self.is_ergohaven_display_macropad() != other.is_ergohaven_display_macropad())
                || (self.is_ergohaven_sm62() != other.is_ergohaven_sm62())
                || (self.is_ergohaven_phenom() != other.is_ergohaven_phenom())
                || (self.is_k04_qube() != other.is_k04_qube()))
        {
            return false;
        }
        if let (Some(left), Some(right)) = (
            self.linux_usb_physical_parent(),
            other.linux_usb_physical_parent(),
        ) {
            return left == right;
        }
        let left = self.physical_aliases();
        let right = other.physical_aliases();
        if left.iter().any(|alias| right.contains(alias)) {
            return true;
        }
        if !left.is_empty() && !right.is_empty() {
            // USB manufacturer serials and Bluetooth addresses are different
            // namespaces: disagreement across transports does not by itself
            // prove that a dual-mode keyboard is a different physical device.
            if self.is_bluetooth_transport() != other.is_bluetooth_transport() {
                return true;
            }
            return false;
        }
        // Bluetooth service metadata may be absent or disagree with hidraw's
        // VID/PID. Without addresses it cannot prove physical separation.
        if self.is_bluetooth_transport() || other.is_bluetooth_transport() {
            return true;
        }
        self.vendor_id == 0
            || other.vendor_id == 0
            || self.product_id == 0
            || other.product_id == 0
            || (self.vendor_id == other.vendor_id && self.product_id == other.product_id)
    }

    /// OS USB-device parent, not a serial, interface, or durable board identity.
    /// Parse only the canonical Linux USB HID shape emitted by device_instance_token.
    /// Unknown layouts preserve the existing conservative reservation policy.
    fn linux_usb_physical_parent(&self) -> Option<&str> {
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
        #[cfg(target_os = "linux")]
        {
            if !self.bus_type.eq_ignore_ascii_case("usb") || self.is_bluetooth_transport() {
                return None;
            }
            let digits =
                |value: &str| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
            if !digits(self.path.strip_prefix("/dev/hidraw")?) {
                return None;
            }
            let canonical = self.instance_token.strip_prefix("sysfs:")?;
            let relative = canonical.strip_prefix("/sys/devices/")?;
            if relative
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
            {
                return None;
            }
            let (interface_path, hid) = canonical.rsplit_once('/')?;
            // PCI/interface names also contain colons; split only the HID basename.
            let parts: Vec<_> = hid.split(':').collect();
            if parts.len() != 3 && parts.len() != 5 {
                return None;
            }
            if parts.len() == 5 && (!digits(parts[3]) || !digits(parts[4])) {
                return None;
            }
            let (product, enumeration) = parts[2].split_once('.')?;
            let hex = |value: &str| {
                !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            };
            if parts[0] != "0003"
                || parts[1].len() != 4
                || !hex(parts[1])
                || product.len() != 4
                || !hex(product)
                || !hex(enumeration)
                || u16::from_str_radix(parts[1], 16).ok()? != self.vendor_id
                || u16::from_str_radix(product, 16).ok()? != self.product_id
            {
                return None;
            }
            let (parent, interface) = interface_path.rsplit_once('/')?;
            let usb_device = parent.rsplit('/').next()?;
            let (bus, ports) = usb_device.split_once('-')?;
            if !digits(bus)
                || !ports.split('.').all(digits)
                || !parent.contains(&format!("/usb{bus}/"))
            {
                return None;
            }
            let (configuration, number) = interface
                .strip_prefix(usb_device)?
                .strip_prefix(':')?
                .split_once('.')?;
            if !digits(configuration) || !digits(number) {
                return None;
            }
            Some(parent)
        }
    }

    fn physical_aliases(&self) -> Vec<String> {
        let mut aliases = Vec::new();
        let serial = normalized_device_identity(&self.serial_number);
        if !serial.is_empty() {
            aliases.push(serial);
        }
        if let Some(address) = bluez_path_address(&self.path) {
            if !aliases.contains(&address) {
                aliases.push(address);
            }
        }
        aliases
    }

    /// Strong identity for an actual open, deliberately stricter than the
    /// conservative reservation overlap policy. Product names are not identity.
    pub(crate) fn permits_hid_target(&self, actual: &Device) -> bool {
        #[cfg(target_os = "linux")]
        if actual.path.starts_with("/dev/hidraw")
            && (!actual.instance_token.starts_with("sysfs:")
                || (self.path == actual.path && !self.instance_token.starts_with("sysfs:")))
        {
            return false;
        }
        if let Some(expected_parent) = self.linux_usb_physical_parent() {
            if actual.linux_usb_physical_parent() != Some(expected_parent) {
                return false;
            }
        }
        let bluetooth = self.is_bluetooth_transport();
        if bluetooth != actual.is_bluetooth_transport() {
            return false;
        }
        let expected_address = self.bluetooth_address();
        let actual_address = actual.bluetooth_address();
        let same_address =
            bluetooth && expected_address.is_some() && expected_address == actual_address;
        // BlueZ's Modalias may be absent or differ from the kernel's IDs. Only
        // a proven matching Bluetooth address can override that metadata, never
        // a product/manufacturer string or a missing serial.
        if (self.vendor_id != actual.vendor_id || self.product_id != actual.product_id)
            && !same_address
        {
            return false;
        }
        let serial_matches = if bluetooth {
            !self.serial_number.trim().is_empty()
                && normalized_device_identity(&self.serial_number)
                    == normalized_device_identity(&actual.serial_number)
        } else {
            !self.serial_number.trim().is_empty() && self.serial_number == actual.serial_number
        };
        if !self.serial_number.trim().is_empty() && !serial_matches && !same_address {
            return false;
        }
        // Reject internally contradictory cached/service identities as well.
        for description in [self, actual] {
            if bluez_path_address(&description.path).is_some()
                && description.bluetooth_address().is_none()
            {
                return false;
            }
        }
        if bluez_path_address(&self.path).is_some() && !same_address {
            return false;
        }
        let same_path = self.path == actual.path;
        if same_path
            && !self.instance_token.is_empty()
            && self.instance_token != actual.instance_token
        {
            return false;
        }
        // Serial-less fallback by VID/PID/name is unsafe. A path-encoded owning
        // Bluetooth address is strong evidence, not a serial-less substitution.
        if !serial_matches && !same_address {
            return same_path
                && !self.path.is_empty()
                && (!cfg!(target_os = "linux") || !self.instance_token.is_empty());
        }
        true
    }

    fn bluetooth_address(&self) -> Option<String> {
        if !self.is_bluetooth_transport() {
            return None;
        }
        let path_address = bluez_path_address(&self.path);
        let serial = normalized_device_identity(&self.serial_number);
        if let Some(path_address) = path_address {
            return (serial.is_empty() || serial == path_address).then_some(path_address);
        }
        (serial.len() == 12 && serial.bytes().all(|b| b.is_ascii_hexdigit())).then_some(serial)
    }

    pub(crate) fn stable_identity(&self) -> DeviceIdentity {
        DeviceIdentity {
            vendor_id: self.vendor_id,
            product_id: self.product_id,
            serial_number: normalized_device_identity(&self.serial_number),
            manufacturer: normalized_device_identity(&self.manufacturer),
            product_name: normalized_device_identity(self.storage_name()),
            bluetooth: self.is_bluetooth_transport(),
        }
    }

    pub fn is_bluetooth_transport(&self) -> bool {
        self.bus_type.eq_ignore_ascii_case("bluetooth") || {
            let path = self.path.to_ascii_lowercase();
            path.contains("bth") || path.contains("bluetooth") || path.starts_with("bluez-gatt:")
        }
    }

    #[cfg(target_os = "linux")]
    pub fn uses_bluez_gatt_transport(&self) -> bool {
        crate::linux_ble::is_bluez_gatt_path(&self.path)
    }

    pub fn display_name_cache_key(&self) -> String {
        format!(
            "{}\x1f{:04x}\x1f{:04x}\x1f{}\x1f{}\x1f{}",
            self.path,
            self.vendor_id,
            self.product_id,
            self.manufacturer,
            self.serial_number,
            self.storage_name()
        )
    }

    /// K03 standalone and Qube share VID/PID and the USB product string.
    /// Only the connected board's explicit model metadata qualifies this label;
    /// USB transport, screen capabilities and six encoders alone do not.
    pub(crate) fn definition_product_name(&self, definition: &serde_json::Value) -> Option<&'static str> {
        // The release asset is also present on descriptor-sharing half boards.
        // Display fields are advertised only by the actual Qube dongle.
        let qube_display = definition.get("settings").and_then(serde_json::Value::as_array)
            .is_some_and(|groups| groups.iter().any(|group| {
                group.get("name").and_then(serde_json::Value::as_str) == Some("Qube display")
                    && group.get("fields").and_then(serde_json::Value::as_array)
                        .is_some_and(|fields| [336, 337, 338].into_iter().all(|id| {
                            fields.iter().any(|field| field.get("qsid").and_then(serde_json::Value::as_u64) == Some(id))
                        }))
            }));
        let (caption, _, asset) = self.classic_qube_names()?;
        (qube_display
            && definition.pointer("/firmware/name").and_then(serde_json::Value::as_str) == Some("RMK")
            && definition.pointer("/entropy/firmwareUpdate/asset").and_then(serde_json::Value::as_str) == Some(asset))
            .then_some(caption)
    }

    pub fn display_name_with_transport(&self, display_name: &str) -> String {
        if let Some(caption) = self.named_classic_qube() { return caption.to_owned(); }
        // Keep the firmware-reported model name for storage and device identity,
        // but expose the short product name requested by the desktop UI.
        if self.vendor_id == ERGOHAVEN_VENDOR_ID {
            match self.product_id {
                M4CR0PAD_V2_PRODUCT_ID => return "Macropad v2".to_owned(),
                M4CR0PAD_V3_PRODUCT_ID => {
                    return product_display_name(self.vendor_id, self.product_id, display_name)
                        .to_owned();
                }
                _ => {}
            }
        }
        // Linux can occasionally expose a truncated USB product string. The
        // assigned VID/PID is the stable identity for both Macropad revisions.
        let display_name = display_name.trim();
        if self.is_bluetooth_transport() {
            let displayed = split_bluetooth_profile_name(display_name);
            // Descriptor labels may omit a profile or retain an old one.
            // Prefer the current advertised name without changing either source.
            let reported = split_bluetooth_profile_name(&self.name);
            if let Some((_, profile)) = reported.or(displayed) {
                let model = displayed.map_or(display_name, |(model, _)| model);
                format!("{model} ({profile})")
            } else {
                format!("{display_name} (Bluetooth)")
            }
        } else if self.is_k04_qube()
            || self.classic_qube_names().is_some_and(|(caption, _, _)| display_name == caption)
        {
            display_name.to_owned()
        } else {
            format!("{display_name} (USB)")
        }
    }

    pub(crate) fn is_ergohaven_display_macropad(&self) -> bool {
        self.vendor_id == ERGOHAVEN_VENDOR_ID
            && ERGOHAVEN_DISPLAY_MACROPAD_PRODUCT_IDS.contains(&self.product_id)
    }

    pub(crate) fn application_layout_protocol_version(&self) -> Option<u8> {
        if self.firmware != FirmwareProtocol::Vial { return None; }
        if self.is_ergohaven_sm62() { Some(8) }
        else if self.is_ergohaven_display_macropad() { Some(7) }
        else if self.is_ergohaven_phenom() { Some(9) }
        else { None }
    }

    pub(crate) fn sm62_host_rule_key(&self) -> Option<String> {
        if !self.is_ergohaven_sm62() || self.firmware != FirmwareProtocol::Vial
            || self.is_bluetooth_transport() {
            return None;
        }
        // SM62 retains Vial GUI's magic prefix before the RP2040 hardware ID.
        // Also accept the historical bare hardware format, with the same key.
        // RP2040 firmware formats hardware_id_t as 32 hex digits:
        // the flash's eight-byte unique ID followed by eight zero bytes.
        // This is a half identity, NOT pair identity or HID authorization.
        let serial = self.serial_number.trim().to_ascii_uppercase();
        let serial = serial.strip_prefix("VIAL:F64C2B3C:").unwrap_or(&serial);
        if serial.len() != 32 || !serial.bytes().all(|b| b.is_ascii_hexdigit())
            || &serial[16..] != "0000000000000000"
            || serial[..16].bytes().all(|b| b == b'0')
            || serial[..16].bytes().all(|b| b == b'F') {
            return None;
        }
        Some(format!("sm62-half-v1:{:04x}:{:04x}:{serial}", self.vendor_id, self.product_id))
    }

    pub(crate) fn application_layout_storage_key(&self, key: String) -> String {
        if self.is_ergohaven_phenom() {
            format!("{key}-phenom-{:04x}", self.product_id)
        } else if self.is_ergohaven_sm62() {
            // SM62's Vial UID and factory serial identify a model, not a unit.
            // Scope cached drafts to the actual OS enumeration. This is a cache
            // namespace only, never permission to skip device readback.
            #[cfg(not(target_arch = "wasm32"))]
            {
                return crate::qmk_hid_host::sm62_owner_library_key(&key, &self.instance_token);
            }
            #[cfg(target_arch = "wasm32")]
            { format!("{key}-sm62") }
        }
        else if self.is_ergohaven_display_macropad() && !self.is_m4cr0pad_v3() {
            format!("{key}-m4cr0pad-v2")
        } else { key }
    }

    pub(crate) fn is_ergohaven_sm62(&self) -> bool {
        self.vendor_id == ERGOHAVEN_VENDOR_ID && self.product_id == SM62_PRODUCT_ID
    }

    pub(crate) fn is_ergohaven_phenom(&self) -> bool {
        self.vendor_id == ERGOHAVEN_VENDOR_ID && matches!(self.product_id, 0x0052..=0x0054)
    }

    pub(crate) fn is_m4cr0pad_v3(&self) -> bool {
        self.vendor_id == ERGOHAVEN_VENDOR_ID && self.product_id == M4CR0PAD_V3_PRODUCT_ID
    }

    fn is_k04_qube(&self) -> bool {
        self.vendor_id == ERGOHAVEN_VENDOR_ID
            && (K04_QUBE_PRODUCT_ID_START..=K04_QUBE_PRODUCT_ID_END).contains(&self.product_id)
    }

    /// The published standalone builds have a left central and a right
    /// peripheral. On BLE the OS may omit modalias IDs; in that case use
    /// the IDs in the board's own definition, not the advertised name.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn is_k04_standalone(&self, definition: &serde_json::Value) -> bool {
        Self::k04_series_definition_product(definition).is_some_and(|product| {
            matches!(product, 0x0074..=0x0076)
                && (self.vendor_id == 0 || self.vendor_id == ERGOHAVEN_VENDOR_ID)
                && (self.product_id == 0 || self.product_id == product)
        })
    }

    pub(crate) fn k04_series_definition_product(definition: &serde_json::Value) -> Option<u16> {
        let definition_id = |key| {
            let value = definition.get(key)?;
            if let Some(raw) = value.as_str() {
                u16::from_str_radix(raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))?, 16).ok()
            } else {
                u16::try_from(value.as_u64()?).ok()
            }
        };
        let vendor = definition_id("vendorId")?;
        let product = definition_id("productId")?;
        (vendor == ERGOHAVEN_VENDOR_ID && matches!(product, 0x0071..=0x0076)).then_some(product)
    }

    /// A Rynk board as its bus describes it; `path` is the link's id.
    #[cfg(not(target_arch = "wasm32"))]
    fn from_rynk_board(board: crate::rynk::transport::FoundBoard) -> Self {
        Self {
            name: board
                .product
                .unwrap_or_else(|| "Unknown Keyboard".to_owned()),
            vendor_id: board.vendor_id,
            product_id: board.product_id,
            manufacturer: board.manufacturer.unwrap_or_default(),
            serial_number: board.serial.unwrap_or_default(),
            bus_type: if board.bluetooth { "Bluetooth" } else { "Usb" }.to_owned(),
            path: board.id.0,
            instance_token: String::new(),
            firmware: FirmwareProtocol::Rynk,
        }
    }
}

/// Rynk boards a scan found. Finding them opens nothing, so the USB-only scan
/// may take the USB ones too.
#[cfg(not(target_arch = "wasm32"))]
fn rynk_devices(found: std::io::Result<Vec<crate::rynk::transport::FoundBoard>>) -> Vec<Device> {
    match found {
        Ok(boards) => boards.into_iter().map(Device::from_rynk_board).collect(),
        Err(error) => {
            log::warn!("Rynk scan failed: {error}");
            Vec::new()
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn device_instance_token(path: &str) -> String {
    use std::os::unix::fs::MetadataExt;

    // The devtmpfs node can reuse both `/dev/hidrawN` and its device number
    // after a quick replug. The sysfs HID instance path ends in a kernel
    // enumeration id (for example `.0007`) and therefore changes for every
    // concrete USB attachment.
    let sysfs_device = std::path::Path::new(path).file_name().map(|name| {
        std::path::Path::new("/sys/class/hidraw")
            .join(name)
            .join("device")
    });
    if let Some(sysfs_device) = sysfs_device {
        if let Ok(canonical) = std::fs::canonicalize(&sysfs_device) {
            if let Ok(metadata) = std::fs::metadata(&canonical) {
                return format!(
                    "sysfs:{}:{}:{}",
                    canonical.display(),
                    metadata.dev(),
                    metadata.ino()
                );
            }
            return format!("sysfs:{}", canonical.display());
        }
    }

    // A devtmpfs path/device number is not a concrete hidraw enumeration.
    // Missing sysfs identity must remain unavailable rather than becoming the
    // path itself (which can be immediately reused by another attachment).
    if path.starts_with("/dev/hidraw") {
        return String::new();
    }
    std::fs::metadata(path)
        .map(|metadata| {
            format!(
                "dev:{}:{}:{}",
                metadata.dev(),
                metadata.ino(),
                metadata.rdev()
            )
        })
        .unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn device_instance_token(path: &str) -> String {
    path.to_owned()
}

#[cfg(target_os = "linux")]
fn linux_hid_vid_pid(instance_token: &str) -> Option<(u16, u16)> {
    let basename = instance_token.strip_prefix("sysfs:")?.rsplit('/').next()?;
    let mut parts = basename.split(':');
    if parts.next()? != "0003" {
        return None;
    }
    let vendor = u16::from_str_radix(parts.next()?, 16).ok()?;
    let product = parts.next()?.split_once('.')?.0;
    Some((vendor, u16::from_str_radix(product, 16).ok()?))
}

/// Address alias encoded in BlueZ's owning Device1 object path. This is
/// platform independent so imported/cached device descriptions compare alike.
pub(crate) fn bluez_path_address(path: &str) -> Option<String> {
    let path = path.strip_prefix("bluez-gatt:").unwrap_or(path);
    let owner = path.split('/').find_map(|part| part.strip_prefix("dev_"))?;
    let parts: Vec<_> = owner.split('_').collect();
    if parts.len() != 6
        || parts
            .iter()
            .any(|p| p.len() != 2 || !p.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    Some(parts.concat().to_ascii_lowercase())
}

fn normalized_device_identity(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Synthetic USB enumeration for identity and inert-owner tests on every OS.
/// These paths are fixture labels only; this helper never opens a device.
#[cfg(test)]
pub(crate) fn test_usb_device(port: &str, hidraw: u8, product_id: u16) -> Device {
    Device {
        name: "USB identity fixture".into(),
        vendor_id: 0xE126,
        product_id,
        manufacturer: "fixture".into(),
        serial_number: "vial:f64c2b3c".into(),
        bus_type: "Usb".into(),
        path: format!("/dev/hidraw{hidraw}"),
        instance_token: format!("sysfs:/sys/devices/pci0000:00/controller/usb3/{port}/{port}:1.1/0003:E126:{product_id:04X}.00{hidraw:02X}:23:{}", 1000 + u16::from(hidraw)),
        firmware: FirmwareProtocol::Vial,
    }
}

/// Scans for connected Vial HID keyboard devices.
pub struct DeviceManager {
    devices: Vec<Device>,
    last_counts: Option<(usize, usize)>,
}

impl DeviceManager {
    /// No devices and no scan: the caller supplies them.
    pub(crate) fn empty() -> Self {
        Self {
            devices: vec![],
            last_counts: None,
        }
    }

    pub fn new() -> Self {
        #[cfg(not(target_os = "macos"))]
        {
            let mut manager = Self::empty();
            manager.scan();
            manager
        }

        // Do not scan here on macOS: hidapi pumps the run loop during enumeration,
        // which can re-enter winit while its event handler is still active.
        #[cfg(target_os = "macos")]
        {
            Self::empty()
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn test_linux_usb_metadata_snapshot(case: u8) -> Result<Vec<Device>, String> {
        usb_discovery::linux_fixture_snapshot(case)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn scan_usb_devices() -> Result<Vec<Device>, String> {
        let mut devices = usb_discovery::scan()?;
        devices.extend(rynk_devices(crate::rynk::transport::scan_usb()));
        Ok(devices)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn scan_devices() -> Result<Vec<Device>, String> {
        let mut devices = Vec::new();

        #[cfg(target_os = "macos")]
        if crate::hid::macos_hid_scan_disabled_for_rosetta() {
            return Ok(devices);
        }

        #[cfg(target_os = "macos")]
        let _hid_lock = crate::hid::macos_hid_operation_lock();
        let api = hidapi::HidApi::new().map_err(|error| format!("HID scan failed: {error}"))?;
        let mut sm62_interfaces = 0usize;
        let mut sm62_vial_interfaces = 0usize;
        for info in api.device_list() {
            if info.vendor_id() == ERGOHAVEN_VENDOR_ID && info.product_id() == SM62_PRODUCT_ID {
                sm62_interfaces += 1;
                let vial_interface = info.usage_page() == 0xFF60 && info.usage() == 0x61;
                if vial_interface {
                    sm62_vial_interfaces += 1;
                }
                log::info!(
                    "SM62 HID scan: usage_page=0x{:04X} usage=0x{:04X} interface={} vial={} path={}",
                    info.usage_page(), info.usage(), info.interface_number(),
                    vial_interface, info.path().to_string_lossy()
                );
            }
            // A Rynk board paired over Bluetooth; Linux reaches it over GATT.
            #[cfg(not(target_os = "linux"))]
            if crate::hid::is_rynk_report(info) {
                let mut device = crate::hid::rynk_report_device(info);
                device.path = crate::rynk::transport::hid_reports::id(&device.path).0;
                devices.push(device);
            }
            // Filter: Vial usage page 0xFF60, usage 0x61
            if info.usage_page() == 0xFF60 && info.usage() == 0x61 {
                let path = info.path().to_string_lossy().to_string();
                let mut device = Device {
                    name: info
                        .product_string()
                        .unwrap_or("Unknown Keyboard")
                        .to_string(),
                    vendor_id: info.vendor_id(),
                    product_id: info.product_id(),
                    manufacturer: info.manufacturer_string().unwrap_or("").to_string(),
                    serial_number: info.serial_number().unwrap_or("").to_string(),
                    bus_type: format!("{:?}", info.bus_type()),
                    instance_token: device_instance_token(&path),
                    path,
                    firmware: FirmwareProtocol::Vial,
                };
                device.normalize_discovered_identity();
                devices.push(device);
            }
        }

        if sm62_interfaces > 0 && sm62_vial_interfaces == 0 {
            log::warn!("SM62 USB interfaces are present, but none expose the Vial usage 0xFF60:0x0061");
        }

        #[cfg(target_os = "linux")]
        {
            deduplicate_kernel_bluetooth_devices(&mut devices);
            let bluez_devices = crate::linux_ble::scan_devices_cached_nonblocking();
            merge_bluez_vial_devices(&mut devices, bluez_devices);
        }

        let rynk = rynk_devices(crate::rynk::transport::scan());
        #[cfg(target_os = "linux")]
        drop_vial_twins_of_rynk_boards(&mut devices, &rynk);
        devices.extend(rynk);
        Ok(devices)
    }

    pub fn scan(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.apply_scan_result(Self::scan_devices());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_scan_result(&mut self, result: Result<Vec<Device>, String>) {
        match result {
            Ok(devices) => self.replace_devices(devices),
            Err(error) => log::warn!("{error}"),
        }
    }

    #[cfg(all(test, not(target_os = "macos")))]
    pub(crate) fn test_macos_usb_registry_snapshot(case: u8) -> Result<Vec<Device>, String> {
        macos_usb_discovery::registry_tests::snapshot(case)
    }

    pub fn replace_devices(&mut self, devices: Vec<Device>) {
        if let Some(summary) = self.update_devices(devices) {
            log::info!("{summary}");
        }
    }

    pub(crate) fn reset_scan_summary(&mut self) {
        self.last_counts = None;
    }

    fn update_devices(&mut self, devices: Vec<Device>) -> Option<String> {
        self.devices = devices;
        let (mut vial, mut rynk) = (0, 0);
        for device in &self.devices {
            match device.firmware {
                FirmwareProtocol::Vial => vial += 1,
                FirmwareProtocol::Rynk => rynk += 1,
            }
        }
        if self.last_counts.replace((vial, rynk)) == Some((vial, rynk)) {
            return None;
        }
        Some(describe_devices(vial, rynk))
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }
}

#[cfg(target_os = "linux")]
fn normalized_bluetooth_identity(value: &str) -> String {
    normalized_device_identity(value)
}

#[cfg(target_os = "linux")]
fn deduplicate_kernel_bluetooth_devices(devices: &mut Vec<Device>) {
    let mut seen = std::collections::HashSet::new();
    devices.retain(|device| {
        if !device.is_bluetooth_transport() || device.uses_bluez_gatt_transport() {
            return true;
        }
        let identity = normalized_bluetooth_identity(&device.serial_number);
        identity.is_empty() || seen.insert((identity, device.vendor_id, device.product_id))
    });
}

#[cfg(target_os = "linux")]
fn merge_bluez_vial_devices(devices: &mut Vec<Device>, bluez_devices: Vec<Device>) {
    for mut bluez_device in bluez_devices {
        let bluez_identity = normalized_bluetooth_identity(&bluez_device.serial_number);
        let matching_kernel_hid = if bluez_identity.is_empty() {
            None
        } else {
            devices
                .iter()
                .find(|device| {
                    device.is_bluetooth_transport()
                        && !device.uses_bluez_gatt_transport()
                        && normalized_bluetooth_identity(&device.serial_number) == bluez_identity
                })
                .cloned()
        };

        if let Some(kernel_hid) = matching_kernel_hid {
            // BlueZ can expose the resolved GATT service one scan before its
            // Modalias metadata, and that metadata can use a different product
            // id from the kernel HID endpoint. The matching Bluetooth address
            // proves both endpoints belong to the same keyboard, so keep the
            // kernel HID identity unconditionally. Otherwise an in-flight
            // reconnect stops recognizing the keyboard when transport switches.
            bluez_device.vendor_id = kernel_hid.vendor_id;
            bluez_device.product_id = kernel_hid.product_id;
            if bluez_device.manufacturer.trim().is_empty() {
                bluez_device.manufacturer = kernel_hid.manufacturer;
            }
            devices.retain(|device| {
                !device.is_bluetooth_transport()
                    || device.uses_bluez_gatt_transport()
                    || normalized_bluetooth_identity(&device.serial_number) != bluez_identity
            });
            log::info!(
                "Using direct BlueZ GATT for paired Bluetooth device {}",
                bluez_device.name
            );
        }
        devices.push(bluez_device);
    }
}

/// A Rynk board over Bluetooth also shows HID endpoints a Vial scan may take
/// for its own, and the board speaks no Vial on any of them: its Rynk entry
/// is the only one listed.
#[cfg(target_os = "linux")]
fn drop_vial_twins_of_rynk_boards(devices: &mut Vec<Device>, rynk: &[Device]) {
    let addresses: Vec<String> = rynk
        .iter()
        .filter(|board| board.is_bluetooth_transport())
        .map(|board| normalized_bluetooth_identity(&board.serial_number))
        .filter(|address| !address.is_empty())
        .collect();
    devices.retain(|device| {
        !device.is_bluetooth_transport()
            || !addresses.contains(&normalized_bluetooth_identity(&device.serial_number))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("device_usb_identity_tests.rs");

    fn test_device(bus_type: &str, path: &str) -> Device {
        Device {
            name: "Test Keyboard".to_owned(),
            vendor_id: 0x1209,
            product_id: 0x2327,
            manufacturer: "Entropy".to_owned(),
            serial_number: "serial".to_owned(),
            bus_type: bus_type.to_owned(),
            path: path.to_owned(),
            instance_token: path.to_owned(),
            firmware: FirmwareProtocol::Vial,
        }
    }

    #[test]
    fn scan_summary_only_repeats_after_a_change() {
        let mut manager = DeviceManager::empty();
        assert_eq!(
            manager.update_devices(vec![]).as_deref(),
            Some("Found 0 device(s)")
        );
        assert_eq!(manager.update_devices(vec![]), None);

        let a = test_device("Usb", "a");
        let mut b = test_device("Usb", "b");
        assert_eq!(
            manager.update_devices(vec![a.clone()]).as_deref(),
            Some("Found 1 Vial device(s)")
        );
        assert_eq!(manager.update_devices(vec![b.clone()]), None);
        assert_eq!(manager.devices()[0].path, "b");

        b.firmware = FirmwareProtocol::Rynk;
        assert_eq!(
            manager.update_devices(vec![b.clone()]).as_deref(),
            Some("Found 1 Rynk device(s)")
        );
        assert_eq!(
            manager.update_devices(vec![a.clone(), b.clone()]).as_deref(),
            Some("Found 1 Vial and 1 Rynk device(s)")
        );
        assert_eq!(manager.update_devices(vec![b, a]), None);
        assert_eq!(
            manager.update_devices(vec![]).as_deref(),
            Some("Found 0 device(s)")
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn failed_scans_preserve_inventory_and_pending_diagnostics_summary() {
        let mut manager = DeviceManager::empty();
        let device = test_device("Usb", "a");
        manager.apply_scan_result(Err("initial scan failed".into()));
        assert_eq!(manager.last_counts, None);
        manager.apply_scan_result(Ok(vec![device.clone()]));
        manager.apply_scan_result(Err("scan failed".into()));
        assert_eq!(manager.devices()[0].path, "a");
        assert_eq!(manager.update_devices(vec![device.clone()]), None);

        manager.reset_scan_summary();
        manager.apply_scan_result(Err("scan failed".into()));
        assert_eq!(
            manager.update_devices(vec![device.clone()]).as_deref(),
            Some("Found 1 Vial device(s)")
        );
        assert_eq!(manager.update_devices(vec![device]), None);
    }

    #[test]
    fn physical_reservation_policy_is_conservative_and_symmetric() {
        let a = test_device("Usb", "endpoint-A");
        let mut b = a.clone();
        b.path = "endpoint-B".into();
        b.instance_token = b.path.clone();
        assert!(a.may_share_physical_device(&b));
        b.serial_number = "different-serial".into();
        assert!(!a.may_share_physical_device(&b));
        assert!(!b.may_share_physical_device(&a));
        b.path = a.path.clone();
        assert!(a.may_share_physical_device(&b));
        b.path = "endpoint-B".into();
        b.serial_number.clear();
        assert!(a.may_share_physical_device(&b));
        assert!(b.may_share_physical_device(&a));
        b.name = "Not identity evidence".into();
        assert!(a.may_share_physical_device(&b));
    }

    #[test]
    fn known_ergohaven_product_families_do_not_overlap_across_transports() {
        for left_pid in [0x0041, 0x0052, 0x0071, 0x00b2] {
            for right_pid in [0x0041, 0x0052, 0x0071, 0x00b2] {
                let mut usb = test_device("Usb", "usb-endpoint");
                usb.vendor_id = ERGOHAVEN_VENDOR_ID;
                usb.product_id = left_pid;
                usb.serial_number = "vial:f64c2b3c".into();
                let mut bluetooth = test_device("Bluetooth", "bluetooth-endpoint");
                bluetooth.vendor_id = ERGOHAVEN_VENDOR_ID;
                bluetooth.product_id = right_pid;
                bluetooth.serial_number = "AA:BB:CC:DD:EE:FF".into();
                assert_eq!(usb.may_share_physical_device(&bluetooth), left_pid == right_pid);
                assert_eq!(bluetooth.may_share_physical_device(&usb), left_pid == right_pid);
                bluetooth.path = usb.path.clone();
                assert!(usb.may_share_physical_device(&bluetooth));
            }
        }
    }

    #[test]
    fn physical_reservation_covers_bluez_address_and_hidraw_aliases() {
        let mut a = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010",
        );
        a.serial_number.clear();
        let mut b = test_device("Bluetooth", "/dev/hidraw9");
        b.serial_number = "aa:bb:cc:dd:ee:ff".into();
        b.product_id += 1;
        assert!(a.may_share_physical_device(&b));
        assert!(b.may_share_physical_device(&a));
        b.serial_number = "11:22:33:44:55:66".into();
        assert!(!a.may_share_physical_device(&b));
        b.serial_number.clear();
        assert!(a.may_share_physical_device(&b));
    }

    #[test]
    fn strict_open_never_substitutes_same_product_different_serial() {
        let a = test_device("Usb", "endpoint-A");
        let mut b = a.clone();
        b.serial_number = "different-serial".into();
        assert!(!a.permits_hid_target(&b));
        b.path = "fallback".into();
        b.instance_token = b.path.clone();
        assert!(!a.permits_hid_target(&b));
        b.serial_number = a.serial_number.clone();
        assert!(a.permits_hid_target(&b));
        b.product_id += 1;
        assert!(!a.permits_hid_target(&b));
    }

    #[test]
    fn strict_open_rejects_reused_instance_and_serial_less_fallback() {
        let mut a = test_device("Usb", "endpoint-A");
        let mut b = a.clone();
        b.instance_token = "reused-enumeration".into();
        assert!(!a.permits_hid_target(&b));
        a.serial_number.clear();
        b = a.clone();
        assert!(a.permits_hid_target(&b));
        b.path = "fallback".into();
        b.instance_token = "fallback-instance".into();
        assert!(!a.permits_hid_target(&b));
    }

    #[test]
    fn strict_bluetooth_fallback_requires_owning_address() {
        let mut a = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010",
        );
        a.serial_number = "AA:BB:CC:DD:EE:FF".into();
        let mut b = a.clone();
        b.path = "/dev/hidraw9".into();
        b.instance_token = "sysfs:/fake/kernel.0001".into();
        b.serial_number = "aa-bb-cc-dd-ee-ff".into();
        assert!(a.permits_hid_target(&b));
        b.serial_number = "11:22:33:44:55:66".into();
        assert!(!a.permits_hid_target(&b));
        a.serial_number = b.serial_number.clone();
        assert!(!a.permits_hid_target(&b));
    }

    #[test]
    fn strong_bluez_address_survives_missing_or_different_modalias() {
        let mut expected = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010",
        );
        expected.serial_number.clear();
        expected.vendor_id = 0;
        expected.product_id = 0;
        let mut kernel = test_device("Bluetooth", "/dev/hidraw7");
        kernel.serial_number = "AA:BB:CC:DD:EE:FF".into();
        kernel.instance_token = "sysfs:/fake/kernel.0002".into();
        assert!(expected.permits_hid_target(&kernel));
        kernel.serial_number = "11:22:33:44:55:66".into();
        assert!(!expected.permits_hid_target(&kernel));
    }

    #[test]
    fn usb_serial_and_bluetooth_address_are_not_proof_of_distinct_hardware() {
        let mut usb = test_device("Usb", "usb-endpoint");
        usb.serial_number = "manufacturer-serial".into();
        let mut bluetooth = test_device("Bluetooth", "bluetooth-endpoint");
        bluetooth.serial_number = "AA:BB:CC:DD:EE:FF".into();
        assert!(usb.may_share_physical_device(&bluetooth));
        assert!(bluetooth.may_share_physical_device(&usb));
    }

    #[test]
    fn hex_usb_serial_is_not_bluetooth_address_provenance() {
        let mut usb = test_device("Usb", "usb-endpoint");
        usb.serial_number = "123456789abc".into();
        let mut bluetooth = test_device("Bluetooth", "bluetooth-endpoint");
        bluetooth.serial_number = "AA:BB:CC:DD:EE:FF".into();
        assert!(usb.may_share_physical_device(&bluetooth));
        assert!(bluetooth.may_share_physical_device(&usb));
    }

    #[test]
    fn display_macropad_and_other_ergohaven_bluetooth_product_are_distinct() {
        let mut macropad = test_device("Usb", "usb-macropad");
        macropad.vendor_id = ERGOHAVEN_VENDOR_ID;
        macropad.product_id = 0x0042;
        macropad.serial_number = "vial:f64c2b3c".into();
        let mut bluetooth = test_device("Bluetooth", "bluetooth-keyboard");
        bluetooth.vendor_id = ERGOHAVEN_VENDOR_ID;
        bluetooth.product_id = 0x00A1;
        bluetooth.serial_number = "AA:BB:CC:DD:EE:FF".into();

        assert!(!macropad.may_share_physical_device(&bluetooth));
        assert!(!bluetooth.may_share_physical_device(&macropad));

        bluetooth.product_id = 0x0041;
        assert!(macropad.may_share_physical_device(&bluetooth));
        assert!(bluetooth.may_share_physical_device(&macropad));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn missing_or_path_only_hidraw_instance_fails_closed() {
        let mut expected = test_device("Usb", "/dev/hidraw999999999");
        assert!(device_instance_token(&expected.path).is_empty());
        assert!(!expected.permits_hid_target(&expected));
        expected.instance_token.clear();
        assert!(!expected.permits_hid_target(&expected));
        expected.instance_token = "sysfs:/fake/kernel.0001".into();
        assert!(expected.permits_hid_target(&expected));
        let mut reused = expected.clone();
        reused.instance_token = "sysfs:/fake/kernel.0002".into();
        assert!(!expected.permits_hid_target(&reused));
    }

    #[test]
    fn detects_bluetooth_from_bus_type() {
        let device = test_device("Bluetooth", "IOService:/AppleUserHIDDevice");

        assert!(device.is_bluetooth_transport());
    }

    #[test]
    fn detects_bluetooth_from_path_hint() {
        let device = test_device("Unknown", "IOService:/AppleBluetoothHIDKeyboard");

        assert!(device.is_bluetooth_transport());
    }

    #[test]
    fn leaves_usb_transport_unmarked() {
        let device = test_device("Usb", "IOService:/AppleUserUSBHostHIDDevice");

        assert!(!device.is_bluetooth_transport());
    }

    #[test]
    fn suffixes_regular_usb_display_name() {
        let mut device = test_device("Usb", "IOService:/AppleUserUSBHostHIDDevice");
        device.vendor_id = ERGOHAVEN_VENDOR_ID;
        device.product_id = K04_QUBE_PRODUCT_ID_END + 1;

        assert_eq!(
            device.display_name_with_transport("Ergohaven K:04"),
            "Ergohaven K:04 (USB)"
        );
    }

    #[test]
    fn macropad_product_label_does_not_change_identity_or_storage_keys() {
        let mut device = test_device("Usb", "/dev/hidraw4");
        device.vendor_id = ERGOHAVEN_VENDOR_ID;
        device.product_id = M4CR0PAD_V3_PRODUCT_ID;
        device.name = "M4CR0Pad v3".to_owned();
        let identity = device.stable_identity();
        let key = device.display_name_cache_key();
        for reported in ["M4CR0Pad v3", "Macropad v3", "Ль", ""] {
            assert_eq!(
                product_display_name(device.vendor_id, device.product_id, reported),
                "Macropad"
            );
            assert_eq!(device.display_name_with_transport(reported), "Macropad");
        }
        assert_eq!(device.name, "M4CR0Pad v3");
        assert_eq!(device.stable_identity(), identity);
        assert_eq!(device.display_name_cache_key(), key);
        assert!(identity.matches(&device));
        for (vendor, product) in [(0xE126, 0x0041), (0xE126, 0x0074), (0x1234, 0x0042)] {
            assert_eq!(
                product_display_name(vendor, product, "Original name"),
                "Original name"
            );
        }
    }

    #[test]
    fn m4cr0pad_v2_uses_revision_name_when_usb_product_string_is_corrupt() {
        let mut device = test_device("Usb", "/dev/hidraw4");
        device.name = "Ль".to_owned();
        device.vendor_id = ERGOHAVEN_VENDOR_ID;
        device.product_id = M4CR0PAD_V2_PRODUCT_ID;

        assert_eq!(
            device.display_name_with_transport(&device.name),
            "Macropad v2"
        );
    }

    #[test]
    fn m4cr0pad_v3_uses_short_product_name_when_usb_product_string_is_corrupt() {
        let mut device = test_device("Usb", "/dev/hidraw4");
        device.name = "Ль".to_owned();
        device.vendor_id = ERGOHAVEN_VENDOR_ID;
        device.product_id = M4CR0PAD_V3_PRODUCT_ID;

        assert!(device.is_m4cr0pad_v3());
        assert_eq!(device.display_name_with_transport(&device.name), "Macropad");
    }

    #[test]
    fn sm62_is_identified_by_usb_identity_even_with_an_unexpected_name() {
        let mut device = test_device("Usb", "/dev/hidraw4");
        device.name = "Unknown keyboard".to_owned();
        device.vendor_id = ERGOHAVEN_VENDOR_ID;
        device.product_id = SM62_PRODUCT_ID;
        assert!(device.is_ergohaven_sm62());
        device.product_id = M4CR0PAD_V3_PRODUCT_ID;
        assert!(!device.is_ergohaven_sm62());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn discovery_normalizes_corrupt_name_before_device_list_is_built() {
        let mut device = test_device("Usb", "/dev/hidraw4");
        device.name = "Ль".to_owned();
        device.vendor_id = 0;
        device.product_id = 0;
        device.instance_token =
            "sysfs:/sys/devices/pci0000:00/usb1/1-2/1-2:1.1/0003:E126:0042.0007:23:1000".to_owned();

        device.normalize_discovered_identity();

        assert_eq!(device.vendor_id, ERGOHAVEN_VENDOR_ID);
        assert_eq!(device.product_id, M4CR0PAD_V3_PRODUCT_ID);
        assert_eq!(device.name, "M4CR0Pad v3");
        assert_eq!(device.display_name_with_transport(&device.name), "Macropad");
    }

    #[test]
    fn leaves_all_k04_qube_usb_display_names_unmarked() {
        for product_id in K04_QUBE_PRODUCT_ID_START..=K04_QUBE_PRODUCT_ID_END {
            let mut device = test_device("Usb", "IOService:/AppleUserUSBHostHIDDevice");
            device.vendor_id = ERGOHAVEN_VENDOR_ID;
            device.product_id = product_id;

            assert_eq!(
                device.display_name_with_transport("Ergohaven K:04"),
                "Ergohaven K:04"
            );
        }
    }

    #[test]
    fn suffixes_bluetooth_display_name() {
        let device = test_device("Bluetooth", "/dev/hidraw7");

        assert_eq!(
            device.display_name_with_transport("Ergohaven K:04"),
            "Ergohaven K:04 (Bluetooth)"
        );
    }

    #[test]
    fn bluetooth_profile_labels_preserve_reported_identity() {
        let mut device = test_device("Bluetooth", "/dev/hidraw7");
        for (reported, label, expected) in [
            ("K:04 BT0", "K:04 BT0", "K:04 (BT0)"),
            ("K:04 BT1", "K:04 BT1", "K:04 (BT1)"),
            ("K:04 BT10", "K:04 BT10", "K:04 (BT10)"),
            ("K:04 BT0", "K:04", "K:04 (BT0)"),
            ("K:04 BT1", "K:04 BT0", "K:04 (BT1)"),
            ("Other keyboard", "Custom model BT2", "Custom model (BT2)"),
            (" K:04\tBT0 ", " K:04\tBT0 ", "K:04 (BT0)"),
        ] {
            device.name = reported.to_owned();
            let identity = device.stable_identity();
            let cache_key = device.display_name_cache_key();
            assert_eq!(device.display_name_with_transport(label), expected);
            assert_eq!(device.name, reported);
            assert_eq!(device.stable_identity(), identity);
            assert_eq!(device.display_name_cache_key(), cache_key);
        }
        for name in ["K:04", "K:04 BT", "K:04 XBT0", "K:04 BTeam", "K:04 BT0 Custom"] {
            device.name = name.to_owned();
            assert_eq!(device.display_name_with_transport(name), format!("{name} (Bluetooth)"));
        }
        device.bus_type = "Usb".to_owned();
        device.path = "/dev/hidraw7".to_owned();
        device.name = "K:04 BT0".to_owned();
        assert_eq!(device.display_name_with_transport(&device.name), "K:04 BT0 (USB)");
    }

    #[test]
    fn bluetooth_identity_survives_hid_path_changes() {
        let mut before = test_device("Bluetooth", "/dev/hidraw4");
        before.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut after = before.clone();
        after.path = "/dev/hidraw9".to_owned();
        after.serial_number = "c6-9e-29-c4-f4-c7".to_owned();

        assert!(before.stable_identity().matches(&after));
    }

    #[test]
    fn bluetooth_identity_rejects_a_different_serial_number() {
        let mut expected = test_device("Bluetooth", "/dev/hidraw4");
        expected.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut other = expected.clone();
        other.serial_number = "D7:AF:3A:D5:05:D8".to_owned();

        assert!(!expected.stable_identity().matches(&other));
    }

    #[test]
    fn serial_less_identity_requires_matching_product_metadata() {
        let mut expected = test_device("Bluetooth", "/dev/hidraw4");
        expected.serial_number.clear();
        let mut same_model = expected.clone();
        same_model.path = "/dev/hidraw9".to_owned();
        let mut other_model = same_model.clone();
        other_model.name = "Other Keyboard".to_owned();

        assert!(expected.stable_identity().matches(&same_model));
        assert!(!expected.stable_identity().matches(&other_model));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detects_bluez_gatt_transport_path() {
        let device = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service0010",
        );

        assert!(device.uses_bluez_gatt_transport());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn normalizes_bluez_and_hidraw_bluetooth_addresses_equally() {
        assert_eq!(
            normalized_bluetooth_identity("AA:BB:CC:DD:EE:FF"),
            normalized_bluetooth_identity("aa-bb-cc-dd-ee-ff")
        );
    }

    /// K:04 Mini on Rynk over Bluetooth: its Rynk-over-HID service passes for
    /// a Vial one, so the board was listed twice.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_rynk_board_over_bluetooth_is_listed_once() {
        let mut rynk = test_device("Bluetooth", "ble:C6:57:73:4E:6B:51");
        rynk.serial_number = "C6:57:73:4E:6B:51".to_owned();
        rynk.firmware = FirmwareProtocol::Rynk;
        let mut gatt_twin = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_57_73_4E_6B_51/service0033",
        );
        gatt_twin.serial_number = "C6:57:73:4E:6B:51".to_owned();
        let mut hidraw_twin = test_device("Bluetooth", "/dev/hidraw2");
        hidraw_twin.serial_number = "c6:57:73:4e:6b:51".to_owned();
        let mut other = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
        );
        other.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let usb = test_device("Usb", "/dev/hidraw0");
        let mut devices = vec![gatt_twin, hidraw_twin, other, usb];

        drop_vial_twins_of_rynk_boards(&mut devices, std::slice::from_ref(&rynk));

        let paths: Vec<&str> = devices.iter().map(|device| device.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
                "/dev/hidraw0",
            ]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prefers_bluez_gatt_over_matching_kernel_hid_device() {
        let mut kernel_hid = test_device("Bluetooth", "/dev/hidraw7");
        kernel_hid.serial_number = "c6:9e:29:c4:f4:c7".to_owned();
        let mut bluez = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
        );
        bluez.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut devices = vec![kernel_hid.clone()];

        merge_bluez_vial_devices(&mut devices, vec![bluez]);

        assert_eq!(devices.len(), 1);
        assert!(devices[0].uses_bluez_gatt_transport());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn bluez_transport_keeps_kernel_identity_while_services_settle() {
        let mut kernel_hid = test_device("Bluetooth", "/dev/hidraw7");
        kernel_hid.serial_number = "c6:9e:29:c4:f4:c7".to_owned();
        let identity = kernel_hid.stable_identity();
        let mut bluez = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
        );
        bluez.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        bluez.vendor_id = 0xE126;
        bluez.product_id = 0x0041;
        bluez.manufacturer.clear();
        let mut devices = vec![kernel_hid];

        merge_bluez_vial_devices(&mut devices, vec![bluez]);

        assert_eq!(devices.len(), 1);
        assert!(devices[0].uses_bluez_gatt_transport());
        assert_eq!(devices[0].vendor_id, 0x1209);
        assert_eq!(devices[0].product_id, 0x2327);
        assert_eq!(devices[0].manufacturer, "Entropy");
        assert!(identity.matches(&devices[0]));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_bluez_gatt_when_kernel_hid_is_unavailable() {
        let bluez = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
        );
        let mut devices = Vec::new();

        merge_bluez_vial_devices(&mut devices, vec![bluez.clone()]);

        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].path, bluez.path);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn usb_device_does_not_hide_bluez_gatt_fallback() {
        let mut usb = test_device("Usb", "/dev/hidraw2");
        usb.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut bluez = test_device(
            "Bluetooth",
            "bluez-gatt:/org/bluez/hci0/dev_C6_9E_29_C4_F4_C7/service002a",
        );
        bluez.serial_number = usb.serial_number.clone();
        let mut devices = vec![usb];

        merge_bluez_vial_devices(&mut devices, vec![bluez]);

        assert_eq!(devices.len(), 2);
        assert!(devices[1].uses_bluez_gatt_transport());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn deduplicates_kernel_hid_collections_for_one_bluetooth_device() {
        let mut first = test_device("Bluetooth", "/dev/hidraw4");
        first.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut second = first.clone();
        second.path = "/dev/hidraw6".to_owned();
        let mut devices = vec![first.clone(), second];

        deduplicate_kernel_bluetooth_devices(&mut devices);

        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].path, first.path);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_distinct_bluetooth_identities() {
        let mut first = test_device("Bluetooth", "/dev/hidraw4");
        first.serial_number = "C6:9E:29:C4:F4:C7".to_owned();
        let mut second = first.clone();
        second.path = "/dev/hidraw6".to_owned();
        second.serial_number = "D7:AF:3A:D5:05:D8".to_owned();
        let mut devices = vec![first, second];

        deduplicate_kernel_bluetooth_devices(&mut devices);

        assert_eq!(devices.len(), 2);
    }
}
#[cfg(all(test, target_os = "linux"))]
mod usb_parent_tests {
    use super::*;

    #[test]
    fn generic_usb_serial_does_not_merge_distinct_parents() {
        let a = test_usb_device("3-3", 5, 0x42);
        for product in [0x42, 0xA1] {
            let mut b = test_usb_device("3-2", 9, product);
            assert!(!a.may_share_physical_device(&b));
            assert!(!b.may_share_physical_device(&a));
            b.serial_number.clear();
            assert!(!a.may_share_physical_device(&b));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn generic_usb_serial_never_allows_opening_another_parent() {
        let a = test_usb_device("3-3", 5, 0x42);
        let mut b = test_usb_device("3-2", 9, 0x42);
        assert!(!a.permits_hid_target(&b));
        assert!(!b.permits_hid_target(&a));
        b.instance_token = "sysfs:/fake/kernel.0001".into();
        assert!(!a.permits_hid_target(&b));
        assert!(a.permits_hid_target(&a));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn generic_usb_serial_composite_interfaces_remain_reserved() {
        let a = test_usb_device("3-3", 5, 0x42);
        let mut b = test_usb_device("3-3", 6, 0x42);
        b.instance_token = b.instance_token.replace(":1.1/", ":1.2/");
        assert!(a.may_share_physical_device(&b));
        assert!(a.permits_hid_target(&b));
        b.serial_number = "different-interface-hint".into();
        assert!(a.may_share_physical_device(&b));
        assert!(b.may_share_physical_device(&a));
        assert!(!a.permits_hid_target(&b));
    }

    #[test]
    fn unknown_usb_parent_and_bluetooth_keep_conservative_reservations() {
        let a = test_usb_device("3-3", 5, 0x43);
        let original = test_usb_device("3-2", 9, 0xA1);
        for token in [
            "",
            "fallback-instance",
            "sysfs:/fake/kernel.0001",
            "sysfs:/sys/devices/virtual/hidraw/0003:E126:00A1.0024",
        ] {
            let mut b = original.clone();
            b.instance_token = token.into();
            assert!(b.linux_usb_physical_parent().is_none());
            assert!(a.may_share_physical_device(&b));
            assert!(b.may_share_physical_device(&a));
        }
        let mut bluetooth = original;
        bluetooth.bus_type = "Bluetooth".into();
        bluetooth.serial_number = "AA:BB:CC:DD:EE:FF".into();
        assert!(bluetooth.linux_usb_physical_parent().is_none());
        assert!(a.may_share_physical_device(&bluetooth));
        assert!(bluetooth.may_share_physical_device(&a));
    }

    #[test]
    fn usb_parent_never_overrides_endpoint_or_reenumeration_fences() {
        let a = test_usb_device("3-3", 5, 0x42);
        let mut b = test_usb_device("3-2", 9, 0x42);
        b.path = a.path.clone();
        assert!(a.may_share_physical_device(&b));
        assert!(!a.permits_hid_target(&b));
        b.path = "/dev/hidraw99".into();
        b.instance_token = a.instance_token.clone();
        assert!(a.may_share_physical_device(&b));
        b = a.clone();
        b.instance_token = b.instance_token.replace(".0005", ".0100");
        assert_eq!(a.linux_usb_physical_parent(), b.linux_usb_physical_parent());
        assert!(a.may_share_physical_device(&b));
        assert!(!a.permits_hid_target(&b));
    }

    #[test]
    fn usb_parent_preserves_complete_controller_and_nested_hub_hierarchy() {
        let a = test_usb_device("3-3", 5, 0x42);
        let mut other_controller = a.clone();
        other_controller.path = "/dev/hidraw7".into();
        other_controller.instance_token = a
            .instance_token
            .replace("/controller/", "/other-controller/");
        assert!(!a.may_share_physical_device(&other_controller));
        let mut hub_a = test_usb_device("3-3.2", 5, 0x42);
        let mut hub_b = test_usb_device("3-3.3", 9, 0x42);
        hub_a.instance_token = hub_a.instance_token.replace("/usb3/", "/usb3/3-3/");
        hub_b.instance_token = hub_b.instance_token.replace("/usb3/", "/usb3/3-3/");
        assert!(hub_a
            .linux_usb_physical_parent()
            .unwrap()
            .ends_with("/3-3/3-3.2"));
        assert!(!hub_a.may_share_physical_device(&hub_b));
        let mut no_metadata = a.clone();
        no_metadata.instance_token = no_metadata
            .instance_token
            .strip_suffix(":23:1005")
            .unwrap()
            .into();
        assert_eq!(
            a.linux_usb_physical_parent(),
            no_metadata.linux_usb_physical_parent()
        );
    }

    #[test]
    fn malformed_usb_parent_never_grants_separation() {
        let a = test_usb_device("3-3", 5, 0x42);
        for (from, to) in [
            ("/3-3:1.1/", "/3-2:1.1/"),
            ("0003:E126", "0005:E126"),
            ("E126:0042", "E126:00A1"),
            ("/usb3/", "/usb9/"),
            (":23:1005", ":dev:ino"),
            ("/3-3/", "/../3-3/"),
            ("/3-3/", "//3-3/"),
            (".0005", ".xxxx"),
        ] {
            let mut b = a.clone();
            b.path = "/dev/hidraw9".into();
            b.instance_token = b.instance_token.replace(from, to);
            assert!(b.linux_usb_physical_parent().is_none(), "{from} -> {to}");
            assert!(a.may_share_physical_device(&b));
        }
        for bus in ["", "Unknown", "Bluetooth", "I2c"] {
            let mut b = a.clone();
            b.bus_type = bus.into();
            assert!(b.linux_usb_physical_parent().is_none());
        }
        for path in ["/dev/hidraw", "/dev/hidraw5/extra", "endpoint-A"] {
            let mut b = a.clone();
            b.path = path.into();
            assert!(b.linux_usb_physical_parent().is_none());
        }
    }
}
