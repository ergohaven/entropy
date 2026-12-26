use crate::device::Device;
use crate::firmware::FirmwareProtocol;
use crate::hid::hid_protocol::vial_reply_is_uncorrelated;
#[cfg(test)]
use crate::hid::hid_protocol::{
    CMD_VIAL_GET_ENCODER, CMD_VIAL_QMK_SETTINGS_GET, CMD_VIA_VIAL_PREFIX,
};
use anyhow::{bail, Context, Result};
use futures_lite::{future, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use zbus::blocking::connection::Builder as ConnectionBuilder;
use zbus::blocking::fdo::ObjectManagerProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::fdo::ManagedObjects;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub(crate) const BLUEZ_DESTINATION: &str = "org.bluez";
const BLUEZ_GATT_PREFIX: &str = "bluez-gatt:";
pub(crate) const DEVICE_INTERFACE: &str = "org.bluez.Device1";
pub(crate) const SERVICE_INTERFACE: &str = "org.bluez.GattService1";
pub(crate) const CHARACTERISTIC_INTERFACE: &str = "org.bluez.GattCharacteristic1";
const DESCRIPTOR_INTERFACE: &str = "org.bluez.GattDescriptor1";
const HID_SERVICE_UUID: &str = "1812";
const REPORT_MAP_CHARACTERISTIC_UUID: &str = "2a4b";
const REPORT_CHARACTERISTIC_UUID: &str = "2a4d";
const REPORT_REFERENCE_DESCRIPTOR_UUID: &str = "2908";
// UUIDv5(DNS) values shared with RMK's vendor Vial transport.
const VIAL_GATT_SERVICE_UUID: &str = "8cfa65ff-3b6d-55f3-8b67-49693930420d";
const VIAL_GATT_INPUT_UUID: &str = "7a115e75-ae8e-51b4-9f46-dbd15af07dc3";
const VIAL_GATT_OUTPUT_UUID: &str = "70ca58d5-fdbf-5497-a33f-d1e8e1698678";
const BLUEZ_METHOD_TIMEOUT: Duration = Duration::from_secs(5);
const BLUEZ_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const BLUEZ_REPLY_TIMEOUT: Duration = Duration::from_millis(2_500);
// RMK requests a 7.5 ms connection interval after pairing. BlueZ does not
// reliably forward the input notification to every desktop stack, so the
// direct-GATT fallback also reads the characteristic. Waiting 40 ms before
// every fallback read multiplied a single BLE round trip across every startup
// and keymap request. One connection interval is enough; a response that is
// not ready yet is rejected by `response_matches` and retried safely.
const BLUEZ_REPLY_POLL_INTERVAL: Duration = Duration::from_millis(8);
// GET_ENCODER and QMK_SETTINGS_GET do not echo an identifier in successful
// replies. BlueZ may therefore surface the previous characteristic value or a
// late notification before RMK has processed the new request. Give every reply
// path four 7.5 ms connection intervals to become fresh.
const BLUEZ_UNCORRELATED_REPLY_SETTLE: Duration = Duration::from_millis(32);

fn reply_settle_for_command(data: &[u8]) -> Duration {
    if vial_reply_is_uncorrelated(data) {
        BLUEZ_UNCORRELATED_REPLY_SETTLE
    } else {
        Duration::ZERO
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CharacteristicSummary {
    path: String,
    service: String,
    uuid: String,
    flags: Vec<String>,
    value: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DescriptorSummary {
    path: String,
    characteristic: String,
    uuid: String,
    value: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VialGattEndpoints {
    service: String,
    input: String,
    output: String,
    output_write_types: Vec<GattWriteType>,
    transport: VialGattTransport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VialGattTransport {
    Vendor,
    Hid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GattWriteType {
    Request,
    Command,
}

impl GattWriteType {
    fn bluez_name(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Command => "command",
        }
    }
}

#[derive(Clone, Debug)]
struct BluezDeviceSummary {
    name: String,
    address: String,
    modalias: String,
    paired: bool,
}

pub(crate) fn is_bluez_gatt_path(path: &str) -> bool {
    path.starts_with(BLUEZ_GATT_PREFIX)
}

fn bluez_service_path(path: &str) -> Option<&str> {
    path.strip_prefix(BLUEZ_GATT_PREFIX)
        .filter(|path| path.starts_with('/'))
}

pub(crate) fn bluez_connection() -> Result<Connection> {
    ConnectionBuilder::system()
        .context("Failed to create BlueZ D-Bus connection builder")?
        .method_timeout(BLUEZ_METHOD_TIMEOUT)
        .build()
        .context("Failed to connect to the BlueZ system bus")
}

pub(crate) fn managed_objects(connection: &Connection) -> Result<ManagedObjects> {
    let proxy = ObjectManagerProxy::builder(connection)
        .destination(BLUEZ_DESTINATION)
        .context("Invalid BlueZ D-Bus destination")?
        .path("/")
        .context("Invalid BlueZ object manager path")?
        .build()
        .context("Failed to create the BlueZ object manager proxy")?;
    proxy
        .get_managed_objects()
        .context("Failed to enumerate BlueZ GATT objects")
}

pub(crate) fn property_string(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<String> {
    properties
        .get(name)
        .and_then(|value| <&str>::try_from(value).ok())
        .map(str::to_owned)
}

pub(crate) fn property_bool(properties: &HashMap<String, OwnedValue>, name: &str) -> Option<bool> {
    properties
        .get(name)
        .and_then(|value| bool::try_from(value).ok())
}

pub(crate) fn property_path(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<String> {
    properties
        .get(name)
        .and_then(|value| <&ObjectPath<'_>>::try_from(value).ok())
        .map(ToString::to_string)
}

pub(crate) fn property_strings(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Vec<String> {
    properties
        .get(name)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .unwrap_or_default()
}

fn property_bytes(properties: &HashMap<String, OwnedValue>, name: &str) -> Vec<u8> {
    properties
        .get(name)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<u8>::try_from(value).ok())
        .unwrap_or_default()
}

pub(crate) fn interface_properties<'a>(
    interfaces: &'a HashMap<zbus::names::OwnedInterfaceName, HashMap<String, OwnedValue>>,
    interface: &str,
) -> Option<&'a HashMap<String, OwnedValue>> {
    interfaces
        .iter()
        .find(|(name, _)| name.as_str() == interface)
        .map(|(_, properties)| properties)
}

fn uuid_matches(value: &str, short: &str) -> bool {
    value.eq_ignore_ascii_case(short)
        || value.eq_ignore_ascii_case(&format!("0000{short}-0000-1000-8000-00805f9b34fb"))
}

fn collect_bluez_summaries(
    objects: &ManagedObjects,
) -> (
    HashMap<String, BluezDeviceSummary>,
    HashMap<String, String>,
    HashMap<String, String>,
    Vec<CharacteristicSummary>,
    Vec<DescriptorSummary>,
) {
    let mut devices = HashMap::new();
    let mut hid_services = HashMap::new();
    let mut vendor_services = HashMap::new();
    let mut characteristics = Vec::new();
    let mut descriptors = Vec::new();

    for (path, interfaces) in objects {
        let path = path.to_string();
        if let Some(properties) = interface_properties(interfaces, DEVICE_INTERFACE) {
            let name = property_string(properties, "Alias")
                .or_else(|| property_string(properties, "Name"))
                .unwrap_or_else(|| "RMK Keyboard".to_owned());
            devices.insert(
                path.clone(),
                BluezDeviceSummary {
                    name,
                    address: property_string(properties, "Address").unwrap_or_default(),
                    modalias: property_string(properties, "Modalias").unwrap_or_default(),
                    paired: property_bool(properties, "Paired").unwrap_or(false),
                },
            );
        }

        if let Some(properties) = interface_properties(interfaces, SERVICE_INTERFACE) {
            let uuid = property_string(properties, "UUID").unwrap_or_default();
            if let Some(device) = property_path(properties, "Device") {
                if uuid_matches(&uuid, HID_SERVICE_UUID) {
                    hid_services.insert(path.clone(), device);
                } else if uuid_matches(&uuid, VIAL_GATT_SERVICE_UUID) {
                    vendor_services.insert(path.clone(), device);
                }
            }
        }

        if let Some(properties) = interface_properties(interfaces, CHARACTERISTIC_INTERFACE) {
            characteristics.push(CharacteristicSummary {
                path: path.clone(),
                service: property_path(properties, "Service").unwrap_or_default(),
                uuid: property_string(properties, "UUID").unwrap_or_default(),
                flags: property_strings(properties, "Flags"),
                value: property_bytes(properties, "Value"),
            });
        }

        if let Some(properties) = interface_properties(interfaces, DESCRIPTOR_INTERFACE) {
            descriptors.push(DescriptorSummary {
                path,
                characteristic: property_path(properties, "Characteristic").unwrap_or_default(),
                uuid: property_string(properties, "UUID").unwrap_or_default(),
                value: property_bytes(properties, "Value"),
            });
        }
    }

    (
        devices,
        hid_services,
        vendor_services,
        characteristics,
        descriptors,
    )
}

/// Restrict the existing resolver BEFORE any ReadValue calls. Opening B must
/// never read A's report map/descriptors (even if A is stalled or retiring).
fn retain_service_summaries(
    service: &str,
    hid_services: &mut HashMap<String, String>,
    vendor_services: &mut HashMap<String, String>,
    characteristics: &mut Vec<CharacteristicSummary>,
    descriptors: &mut Vec<DescriptorSummary>,
) {
    hid_services.retain(|path, _| path == service);
    vendor_services.retain(|path, _| path == service);
    characteristics.retain(|characteristic| {
        characteristic.service == service
            && characteristic
                .path
                .rsplit_once('/')
                .map(|(parent, _)| parent)
                == Some(service)
    });
    descriptors.retain(|descriptor| {
        characteristics.iter().any(|characteristic| {
            descriptor.characteristic == characteristic.path
                && descriptor.path.rsplit_once('/').map(|(parent, _)| parent)
                    == Some(characteristic.path.as_str())
        })
    });
}

fn resolved_bluez_summaries(
    connection: &Connection,
    objects: &ManagedObjects,
    only_service: Option<&str>,
) -> (
    HashMap<String, BluezDeviceSummary>,
    HashMap<String, String>,
    HashMap<String, String>,
    Vec<CharacteristicSummary>,
    Vec<DescriptorSummary>,
) {
    let (devices, mut hid_services, mut vendor_services, mut characteristics, mut descriptors) =
        collect_bluez_summaries(objects);
    if let Some(service) = only_service {
        retain_service_summaries(
            service,
            &mut hid_services,
            &mut vendor_services,
            &mut characteristics,
            &mut descriptors,
        );
    }

    for characteristic in characteristics.iter_mut().filter(|characteristic| {
        characteristic.value.is_empty()
            && uuid_matches(&characteristic.uuid, REPORT_MAP_CHARACTERISTIC_UUID)
    }) {
        let read_options = HashMap::<&str, Value<'_>>::new();
        match characteristic_proxy(connection, &characteristic.path).and_then(|proxy| {
            proxy
                .call::<_, _, Vec<u8>>("ReadValue", &(read_options,))
                .context("Failed to read the BlueZ HID Report Map")
        }) {
            Ok(value) => characteristic.value = value,
            Err(error) => log::debug!(
                "BlueZ HID Report Map unavailable at {}: {error:#}",
                characteristic.path
            ),
        }
    }

    for descriptor in descriptors.iter_mut().filter(|descriptor| {
        descriptor.value.len() < 2
            && uuid_matches(&descriptor.uuid, REPORT_REFERENCE_DESCRIPTOR_UUID)
    }) {
        let read_options = HashMap::<&str, Value<'_>>::new();
        match descriptor_proxy(connection, &descriptor.path).and_then(|proxy| {
            proxy
                .call::<_, _, Vec<u8>>("ReadValue", &(read_options,))
                .context("Failed to read the BlueZ HID Report Reference")
        }) {
            Ok(value) => descriptor.value = value,
            Err(error) => log::debug!(
                "BlueZ HID Report Reference unavailable at {}: {error:#}",
                descriptor.path
            ),
        }
    }

    (
        devices,
        hid_services,
        vendor_services,
        characteristics,
        descriptors,
    )
}

fn advertised_write_types(output: &CharacteristicSummary) -> Vec<GattWriteType> {
    let mut output_write_types = Vec::with_capacity(2);
    if output
        .flags
        .iter()
        .any(|flag| flag.eq_ignore_ascii_case("write"))
    {
        output_write_types.push(GattWriteType::Request);
    }
    if output
        .flags
        .iter()
        .any(|flag| flag.eq_ignore_ascii_case("write-without-response"))
    {
        output_write_types.push(GattWriteType::Command);
    }
    output_write_types
}

fn select_vendor_vial_endpoints(
    vendor_services: &HashMap<String, String>,
    characteristics: &[CharacteristicSummary],
) -> Vec<VialGattEndpoints> {
    vendor_services
        .keys()
        .filter_map(|service| {
            let input = characteristics.iter().find(|characteristic| {
                characteristic.service == *service
                    && uuid_matches(&characteristic.uuid, VIAL_GATT_INPUT_UUID)
                    && characteristic
                        .flags
                        .iter()
                        .any(|flag| flag.eq_ignore_ascii_case("notify"))
            })?;
            let output = characteristics.iter().find(|characteristic| {
                characteristic.service == *service
                    && uuid_matches(&characteristic.uuid, VIAL_GATT_OUTPUT_UUID)
                    && characteristic.flags.iter().any(|flag| {
                        flag.eq_ignore_ascii_case("write")
                            || flag.eq_ignore_ascii_case("write-without-response")
                    })
            })?;
            let output_write_types = advertised_write_types(output);
            (!output_write_types.is_empty()).then(|| VialGattEndpoints {
                service: service.clone(),
                input: input.path.clone(),
                output: output.path.clone(),
                output_write_types,
                transport: VialGattTransport::Vendor,
            })
        })
        .collect()
}

fn select_hid_vial_endpoints(
    hid_services: &HashMap<String, String>,
    characteristics: &[CharacteristicSummary],
    descriptors: &[DescriptorSummary],
) -> Vec<VialGattEndpoints> {
    let mut endpoints = Vec::new();
    for service in hid_services.keys() {
        let reports: Vec<&CharacteristicSummary> = characteristics
            .iter()
            .filter(|characteristic| {
                characteristic.service == *service
                    && uuid_matches(&characteristic.uuid, REPORT_CHARACTERISTIC_UUID)
            })
            .collect();

        let report_map = characteristics
            .iter()
            .find(|characteristic| {
                characteristic.service == *service
                    && uuid_matches(&characteristic.uuid, REPORT_MAP_CHARACTERISTIC_UUID)
            })
            .map(|characteristic| characteristic.value.as_slice())
            .filter(|value| !value.is_empty());
        let vial_report_id = report_map.and_then(crate::hid::vial_report_id_from_hid_descriptor);
        let report_reference = |characteristic: &CharacteristicSummary| {
            descriptors
                .iter()
                .find(|descriptor| {
                    descriptor.characteristic == characteristic.path
                        && uuid_matches(&descriptor.uuid, REPORT_REFERENCE_DESCRIPTOR_UUID)
                })
                .and_then(|descriptor| {
                    (descriptor.value.len() >= 2)
                        .then(|| (descriptor.value[0], descriptor.value[1]))
                })
        };

        let (input, output) = if let Some(vial_report_id) = vial_report_id {
            (
                reports.iter().find(|characteristic| {
                    report_reference(characteristic) == Some((vial_report_id, 1))
                        && characteristic
                            .flags
                            .iter()
                            .any(|flag| flag.eq_ignore_ascii_case("notify"))
                }),
                reports.iter().find(|characteristic| {
                    report_reference(characteristic) == Some((vial_report_id, 2))
                        && characteristic.flags.iter().any(|flag| {
                            flag.eq_ignore_ascii_case("write")
                                || flag.eq_ignore_ascii_case("write-without-response")
                        })
                }),
            )
        } else if reports.len() == 2 && report_map.is_none() {
            // Backward-compatible fallback for older BlueZ/RMK combinations
            // that expose a dedicated Vial HID service but do not cache its
            // Report Map or Report Reference values. A cached map without the
            // Vial usage is another two-report service, such as Rynk's.
            (
                reports.iter().find(|characteristic| {
                    characteristic
                        .flags
                        .iter()
                        .any(|flag| flag.eq_ignore_ascii_case("notify"))
                }),
                reports.iter().find(|characteristic| {
                    characteristic.flags.iter().any(|flag| {
                        flag.eq_ignore_ascii_case("write")
                            || flag.eq_ignore_ascii_case("write-without-response")
                    })
                }),
            )
        } else {
            continue;
        };
        let (Some(input), Some(output)) = (input, output) else {
            continue;
        };
        // Prefer an acknowledged ATT Write Request when available. Some BlueZ
        // and RMK combinations only authorize Write Without Response, so keep
        // every advertised mode and let the live transport remember the first
        // one that completes a Vial round trip.
        let output_write_types = advertised_write_types(output);
        endpoints.push(VialGattEndpoints {
            service: service.clone(),
            input: input.path.clone(),
            output: output.path.clone(),
            output_write_types,
            transport: VialGattTransport::Hid,
        });
    }
    endpoints
}

fn select_vial_endpoints(
    vendor_services: &HashMap<String, String>,
    hid_services: &HashMap<String, String>,
    characteristics: &[CharacteristicSummary],
    descriptors: &[DescriptorSummary],
) -> Vec<VialGattEndpoints> {
    let mut endpoints = select_vendor_vial_endpoints(vendor_services, characteristics);
    let vendor_devices: Vec<&String> = endpoints
        .iter()
        .filter_map(|endpoint| vendor_services.get(&endpoint.service))
        .collect();

    endpoints.extend(
        select_hid_vial_endpoints(hid_services, characteristics, descriptors)
            .into_iter()
            .filter(|endpoint| {
                hid_services
                    .get(&endpoint.service)
                    .is_none_or(|device| !vendor_devices.contains(&device))
            }),
    );
    endpoints
}

pub(crate) fn parse_bluez_modalias(modalias: &str) -> (u16, u16) {
    let lower = modalias.to_ascii_lowercase();
    let Some(vendor_start) = lower.find(":v").map(|index| index + 2) else {
        return (0, 0);
    };
    let Some(product_marker) = lower[vendor_start..].find('p') else {
        return (0, 0);
    };
    let product_marker = vendor_start + product_marker;
    let vendor = lower[vendor_start..product_marker]
        .get(..4)
        .and_then(|value| u16::from_str_radix(value, 16).ok())
        .unwrap_or(0);
    let product = lower[product_marker + 1..]
        .get(..4)
        .and_then(|value| u16::from_str_radix(value, 16).ok())
        .unwrap_or(0);
    (vendor, product)
}

fn devices_from_objects(connection: &Connection, objects: &ManagedObjects) -> Vec<Device> {
    let (devices, hid_services, vendor_services, characteristics, descriptors) =
        resolved_bluez_summaries(connection, objects, None);
    select_vial_endpoints(
        &vendor_services,
        &hid_services,
        &characteristics,
        &descriptors,
    )
    .into_iter()
    .filter_map(|endpoints| {
        let device_path = service_device_path(objects, &endpoints.service)?;
        let summary = devices.get(&device_path)?;
        if !summary.paired {
            return None;
        }
        let (vendor_id, product_id) = parse_bluez_modalias(&summary.modalias);
        Some(Device {
            name: summary.name.clone(),
            vendor_id,
            product_id,
            manufacturer: String::new(),
            serial_number: summary.address.clone(),
            bus_type: "Bluetooth".to_owned(),
            path: format!("{BLUEZ_GATT_PREFIX}{}", endpoints.service),
            instance_token: endpoints.service.clone(),
            firmware: FirmwareProtocol::Vial,
        })
    })
    .collect()
}

pub(crate) fn scan_devices() -> Vec<Device> {
    let result = (|| -> Result<Vec<Device>> {
        static SCAN_CONNECTION: OnceLock<Mutex<Option<Connection>>> = OnceLock::new();
        let mut connection = SCAN_CONNECTION
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if connection.is_none() {
            *connection = Some(bluez_connection()?);
        }
        let active_connection = connection
            .as_ref()
            .context("BlueZ scan connection was not initialized")?;
        let objects = match managed_objects(active_connection) {
            Ok(objects) => objects,
            Err(error) => {
                *connection = None;
                return Err(error);
            }
        };
        Ok(devices_from_objects(active_connection, &objects))
    })();
    match result {
        Ok(devices) => devices,
        Err(error) => {
            log::debug!("BlueZ Vial scan unavailable: {error:#}");
            Vec::new()
        }
    }
}

/// Return the last completed BlueZ scan and refresh it on a dedicated worker.
/// USB discovery must never wait for a stalled D-Bus call.
pub(crate) fn scan_devices_cached_nonblocking() -> Vec<Device> {
    static SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    static SCAN_CACHE: OnceLock<Mutex<Vec<Device>>> = OnceLock::new();

    let cache = SCAN_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let cached = cache
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();

    if SCAN_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        std::thread::spawn(|| {
            let devices = scan_devices();
            *SCAN_CACHE
                .get_or_init(|| Mutex::new(Vec::new()))
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = devices;
            SCAN_IN_FLIGHT.store(false, Ordering::Release);
        });
    }

    cached
}

fn service_device_path(objects: &ManagedObjects, service: &str) -> Option<String> {
    let service_path = objects.keys().find(|path| path.as_str() == service)?;
    let properties = interface_properties(objects.get(service_path)?, SERVICE_INTERFACE)?;
    property_path(properties, "Device")
}

/// Validate BOTH the service's Device property and that Device1's address.
/// A cached service path is not permission to connect a different BlueZ owner.
fn validated_service_owner(
    objects: &ManagedObjects,
    service: &str,
    expected: &Device,
) -> Result<String> {
    let owner = service_device_path(objects, service)
        .context("BlueZ Vial service no longer belongs to a Bluetooth device")?;
    let owner_path = objects
        .keys()
        .find(|path| path.as_str() == owner)
        .context("BlueZ owning device disappeared")?;
    let properties = interface_properties(
        objects.get(owner_path).context("Missing BlueZ owner")?,
        DEVICE_INTERFACE,
    )
    .context("Missing BlueZ Device1 identity")?;
    let address = property_string(properties, "Address").context("Missing BlueZ owning address")?;
    validate_service_identity(service, &owner, &address, expected)?;
    Ok(owner)
}

fn validate_service_identity(
    service: &str,
    owner: &str,
    address: &str,
    expected: &Device,
) -> Result<()> {
    let normalize_address = |value: &str| -> Option<String> {
        let normalized: String = value
            .chars()
            .filter(|c| !matches!(c, ':' | '-' | '_'))
            .collect();
        (normalized.len() == 12 && normalized.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| normalized.to_ascii_lowercase())
    };
    let address = normalize_address(address).context("Invalid BlueZ owning address")?;
    let expected_path_address = crate::device::bluez_path_address(&expected.path)
        .context("Invalid reserved BlueZ owning address")?;
    if bluez_service_path(&expected.path) != Some(service)
        || service.rsplit_once('/').map(|(parent, _)| parent) != Some(owner)
        || crate::device::bluez_path_address(owner).as_deref() != Some(address.as_str())
        || expected_path_address != address
        || (!expected.serial_number.is_empty()
            && normalize_address(&expected.serial_number).as_deref() != Some(address.as_str()))
    {
        bail!("BlueZ service identity changed or belongs to a different physical device");
    }
    Ok(())
}

/// A paired entry is also listed while asleep. Do not have a background host
/// page it merely because it appears in the device picker.
pub(crate) fn host_data_endpoint_connected(device: &Device) -> bool {
    let check = || -> Result<bool> {
        let service = bluez_service_path(&device.path).context("Invalid BlueZ service")?;
        let connection = bluez_connection()?;
        let owner = validated_service_owner(&managed_objects(&connection)?, service, device)?;
        let proxy = Proxy::new(&connection, BLUEZ_DESTINATION, owner.as_str(), DEVICE_INTERFACE)?;
        Ok(proxy.get_property::<bool>("Connected")? && proxy.get_property::<bool>("ServicesResolved")?)
    };
    check().unwrap_or(false)
}

pub(crate) fn ensure_device_connected(connection: &Connection, device_path: &str) -> Result<()> {
    let proxy = Proxy::new(connection, BLUEZ_DESTINATION, device_path, DEVICE_INTERFACE)
        .context("Failed to create the BlueZ device proxy")?;
    let connected = proxy.get_property::<bool>("Connected").unwrap_or(false);
    if !connected {
        proxy
            .call::<_, _, ()>("Connect", &())
            .context("Failed to connect the Bluetooth keyboard")?;
    }

    let deadline = Instant::now() + BLUEZ_CONNECT_TIMEOUT;
    loop {
        let connected = proxy.get_property::<bool>("Connected").unwrap_or(false);
        let resolved = proxy
            .get_property::<bool>("ServicesResolved")
            .unwrap_or(false);
        if connected && resolved {
            return Ok(());
        }
        if Instant::now() >= deadline {
            bail!("Bluetooth keyboard connected, but its GATT services were not resolved");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn endpoints_for_service(
    connection: &Connection,
    objects: &ManagedObjects,
    service: &str,
) -> Option<VialGattEndpoints> {
    let (_, hid_services, vendor_services, characteristics, descriptors) =
        resolved_bluez_summaries(connection, objects, Some(service));
    select_vendor_vial_endpoints(&vendor_services, &characteristics)
        .into_iter()
        .chain(select_hid_vial_endpoints(
            &hid_services,
            &characteristics,
            &descriptors,
        ))
        .find(|endpoints| endpoints.service == service)
}

pub(crate) fn characteristic_proxy<'a>(
    connection: &'a Connection,
    path: &'a str,
) -> Result<Proxy<'a>> {
    Proxy::new(
        connection,
        BLUEZ_DESTINATION,
        path,
        CHARACTERISTIC_INTERFACE,
    )
    .context("Failed to create a BlueZ GATT characteristic proxy")
}

fn descriptor_proxy<'a>(connection: &'a Connection, path: &'a str) -> Result<Proxy<'a>> {
    Proxy::new(connection, BLUEZ_DESTINATION, path, DESCRIPTOR_INTERFACE)
        .context("Failed to create a BlueZ GATT descriptor proxy")
}

pub(crate) fn value_bytes(value: &Value<'_>) -> Option<Vec<u8>> {
    let array: &zbus::zvariant::Array<'_> = value.downcast_ref().ok()?;
    array.iter().map(|item| u8::try_from(item).ok()).collect()
}

struct NotificationListener {
    connection: Connection,
    input_path: String,
    stop_tx: async_channel::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl NotificationListener {
    fn shutdown(&mut self) {
        let _ = self.stop_tx.try_send(());
        if let Ok(input) = characteristic_proxy(&self.connection, &self.input_path) {
            let _ = input.call::<_, _, ()>("StopNotify", &());
        }
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                log::debug!("BlueZ Vial notification listener panicked during shutdown");
            }
        }
    }
}

impl Drop for NotificationListener {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_notification_listener(
    input_path: String,
    notification_tx: mpsc::Sender<Vec<u8>>,
) -> Result<NotificationListener> {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (stop_tx, stop_rx) = async_channel::bounded(1);
    let listener_input_path = input_path.clone();
    let thread = std::thread::Builder::new()
        .name("entropy-bluez-vial-notify".to_owned())
        .spawn(move || {
            let result: Result<()> = future::block_on(async {
                let connection = bluez_connection()?;
                let properties = zbus::fdo::PropertiesProxy::builder(connection.inner())
                    .destination(BLUEZ_DESTINATION)
                    .context("Invalid BlueZ D-Bus destination")?
                    .path(listener_input_path.as_str())
                    .context("Invalid BlueZ Vial input path")?
                    .build()
                    .await
                    .context("Failed to create the BlueZ properties proxy")?;
                let mut changes = properties
                    .receive_properties_changed()
                    .await
                    .context("Failed to listen for BlueZ Vial notifications")?;
                zbus::Proxy::new(
                    connection.inner(),
                    BLUEZ_DESTINATION,
                    listener_input_path.as_str(),
                    CHARACTERISTIC_INTERFACE,
                )
                .await
                .context("Failed to create a BlueZ GATT characteristic proxy")?
                .call::<_, _, ()>("StartNotify", &())
                .await
                .context("Failed to subscribe to BlueZ Vial replies")?;
                ready_tx
                    .send(Ok(connection.clone()))
                    .map_err(|_| anyhow::anyhow!("BlueZ listener startup receiver disappeared"))?;
                loop {
                    let change = future::race(
                        async {
                            let _ = stop_rx.recv().await;
                            None
                        },
                        changes.next(),
                    )
                    .await;
                    let Some(change) = change else {
                        break;
                    };
                    let arguments = change
                        .args()
                        .context("Malformed BlueZ PropertiesChanged signal")?;
                    let Some(value) = arguments.changed_properties().get("Value") else {
                        continue;
                    };
                    let Some(bytes) = value_bytes(value) else {
                        continue;
                    };
                    if notification_tx.send(bytes).is_err() {
                        break;
                    }
                }
                zbus::AsyncDrop::async_drop(changes).await;
                Ok(())
            });
            if let Err(error) = result {
                let _ = ready_tx.send(Err(format!("{error:#}")));
                log::debug!("BlueZ Vial notification listener stopped: {error:#}");
            }
        })
        .context("Failed to start the BlueZ notification listener")?;

    let connection = ready_rx
        .recv_timeout(BLUEZ_METHOD_TIMEOUT)
        .context("BlueZ notification listener startup timed out")?
        .map_err(anyhow::Error::msg)?;
    Ok(NotificationListener {
        connection,
        input_path,
        stop_tx,
        thread: Some(thread),
    })
}

fn normalize_notification(bytes: &[u8]) -> Option<[u8; 32]> {
    let payload = match bytes.len() {
        32 => bytes,
        33 if bytes[0] == 0 => &bytes[1..],
        _ => return None,
    };
    let mut response = [0u8; 32];
    response.copy_from_slice(payload);
    Some(response)
}

pub(crate) struct LinuxBleDevice {
    connection: Connection,
    input_path: String,
    output_path: String,
    output_write_types: Vec<GattWriteType>,
    // Legacy RMK firmware exposes Vial through HOGP, which BlueZ owns. Keep
    // kernel writes only for that compatibility path; the vendor service uses
    // D-Bus for both directions.
    hid_writer: Option<crate::hid::LinuxBluetoothHidWriter>,
    preferred_write_type: AtomicUsize,
    notifications: Mutex<mpsc::Receiver<Vec<u8>>>,
    listener_control: Mutex<Option<NotificationListener>>,
    command_lock: Mutex<()>,
}

impl LinuxBleDevice {
    pub(crate) fn open(device: &Device) -> Result<Self> {
        let service = bluez_service_path(&device.path)
            .context("Invalid BlueZ Vial device path")?
            .to_owned();
        let connection = bluez_connection()?;
        let initial_objects = managed_objects(&connection)?;
        let device_path = validated_service_owner(&initial_objects, &service, device)?;
        crate::hid::claim_open_target(device)?;
        ensure_device_connected(&connection, &device_path)?;

        let objects = managed_objects(&connection)?;
        if validated_service_owner(&objects, &service, device)? != device_path {
            bail!("BlueZ service owner changed during connection");
        }
        let endpoints = endpoints_for_service(&connection, &objects, &service)
            .context("BlueZ Vial GATT characteristics are unavailable")?;
        log::info!(
            "BlueZ {:?} Vial endpoints: input={}, output={}, write_types={:?}",
            endpoints.transport,
            endpoints.input,
            endpoints.output,
            endpoints.output_write_types
        );
        let (notification_tx, notification_rx) = mpsc::channel();
        let listener_control =
            spawn_notification_listener(endpoints.input.clone(), notification_tx)?;
        let hid_writer = if endpoints.transport == VialGattTransport::Hid {
            match crate::hid::LinuxBluetoothHidWriter::open(device) {
                Ok(writer) => {
                    log::info!(
                        "Using legacy Linux HID writes with BlueZ GATT replies for {}",
                        device.name
                    );
                    Some(writer)
                }
                Err(error) => {
                    log::debug!(
                        "Legacy Linux Bluetooth HID output unavailable for {}: {error:#}; \
                         falling back to direct BlueZ GATT writes",
                        device.name
                    );
                    None
                }
            }
        } else {
            log::info!("Using vendor BlueZ GATT transport for {}", device.name);
            None
        };

        Ok(Self {
            connection,
            input_path: endpoints.input,
            output_path: endpoints.output,
            output_write_types: endpoints.output_write_types,
            hid_writer,
            preferred_write_type: AtomicUsize::new(0),
            notifications: Mutex::new(notification_rx),
            listener_control: Mutex::new(Some(listener_control)),
            command_lock: Mutex::new(()),
        })
    }

    fn write_value_with_type(&self, data: &[u8], write_type: GattWriteType) -> Result<()> {
        if data.len() > 32 {
            bail!(
                "Bluetooth GATT command too long — {} bytes, max 32 bytes",
                data.len()
            );
        }

        let mut payload = [0u8; 32];
        payload[..data.len()].copy_from_slice(data);
        let mut options = HashMap::<&str, Value<'_>>::new();
        options.insert("type", Value::from(write_type.bluez_name()));
        characteristic_proxy(&self.connection, &self.output_path)?
            .call::<_, _, ()>("WriteValue", &(payload.as_slice(), options))
            .context("Failed to write the BlueZ Vial request")
    }

    pub(crate) fn write_output_report(&self, data: &[u8]) -> Result<()> {
        let _command_guard = self
            .command_lock
            .lock()
            .map_err(|_| anyhow::anyhow!("BlueZ Vial command lock poisoned"))?;
        if let Some(writer) = &self.hid_writer {
            return writer
                .write_output_report(data)
                .context("Failed to write the Bluetooth Vial request through Linux HID");
        }
        let preferred = self
            .preferred_write_type
            .load(Ordering::Relaxed)
            .min(self.output_write_types.len().saturating_sub(1));
        self.write_value_with_type(data, self.output_write_types[preferred])
    }

    fn send_with_write_type(
        &self,
        data: &[u8],
        notifications: &mpsc::Receiver<Vec<u8>>,
        write_type: GattWriteType,
        response_matches: &impl Fn(&[u8; 32]) -> bool,
    ) -> Result<[u8; 32]> {
        while notifications.try_recv().is_ok() {}

        self.write_value_with_type(data, write_type)?;
        let reply_not_before = Instant::now() + reply_settle_for_command(data);

        self.wait_for_reply(data, notifications, reply_not_before, response_matches)
    }

    fn wait_for_reply(
        &self,
        data: &[u8],
        notifications: &mpsc::Receiver<Vec<u8>>,
        reply_not_before: Instant,
        response_matches: &impl Fn(&[u8; 32]) -> bool,
    ) -> Result<[u8; 32]> {
        let deadline = Instant::now() + BLUEZ_REPLY_TIMEOUT;
        let mut last_unrelated = None;
        let mut last_read_error = None;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match notifications.recv_timeout(remaining.min(BLUEZ_REPLY_POLL_INTERVAL)) {
                Ok(bytes) => {
                    let Some(response) = normalize_notification(&bytes) else {
                        last_unrelated = Some(format!(
                            "invalid Bluetooth Vial reply length {}",
                            bytes.len()
                        ));
                        continue;
                    };
                    if response_matches(&response) && Instant::now() >= reply_not_before {
                        return Ok(response);
                    }
                    last_unrelated = Some(format!(
                        "stale or early Bluetooth Vial notification {:02X?}",
                        &response[..data.len().clamp(3, 8)]
                    ));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("Bluetooth GATT disconnected while waiting for a Vial reply")
                }
            }

            if Instant::now() < reply_not_before {
                continue;
            }

            let read_options = HashMap::<&str, Value<'_>>::new();
            match characteristic_proxy(&self.connection, &self.input_path)?
                .call::<_, _, Vec<u8>>("ReadValue", &(read_options,))
            {
                Ok(bytes) => {
                    let Some(response) = normalize_notification(&bytes) else {
                        last_unrelated = Some(format!(
                            "invalid Bluetooth Vial read length {}",
                            bytes.len()
                        ));
                        continue;
                    };
                    if response_matches(&response) {
                        return Ok(response);
                    }
                    last_unrelated = Some(format!(
                        "stale Bluetooth Vial read {:02X?}",
                        &response[..data.len().clamp(3, 8)]
                    ));
                }
                Err(error) => {
                    last_read_error = Some(format!("{error:#}"));
                }
            }
        }

        bail!(
            "{}",
            last_unrelated
                .or_else(|| last_read_error.map(|error| format!(
                    "Bluetooth timeout; direct reply read failed: {error}"
                )))
                .unwrap_or_else(|| {
                    "Bluetooth timeout — keyboard did not respond".to_owned()
                })
        )
    }

    pub(crate) fn send(
        &self,
        data: &[u8],
        response_matches: impl Fn(&[u8; 32]) -> bool,
    ) -> Result<[u8; 32]> {
        let _command_guard = self
            .command_lock
            .lock()
            .map_err(|_| anyhow::anyhow!("BlueZ Vial command lock poisoned"))?;
        let notifications = self
            .notifications
            .lock()
            .map_err(|_| anyhow::anyhow!("BlueZ Vial notification lock poisoned"))?;
        if let Some(writer) = &self.hid_writer {
            while notifications.try_recv().is_ok() {}
            writer
                .write_output_report(data)
                .context("Failed to write the Bluetooth Vial request through Linux HID")?;
            let reply_not_before = Instant::now() + reply_settle_for_command(data);
            return self.wait_for_reply(data, &notifications, reply_not_before, &response_matches);
        }

        let preferred = self
            .preferred_write_type
            .load(Ordering::Relaxed)
            .min(self.output_write_types.len().saturating_sub(1));
        let mut errors = Vec::with_capacity(self.output_write_types.len());

        for index in std::iter::once(preferred)
            .chain((0..self.output_write_types.len()).filter(|index| *index != preferred))
        {
            let write_type = self.output_write_types[index];
            match self.send_with_write_type(data, &notifications, write_type, &response_matches) {
                Ok(response) => {
                    if index != preferred {
                        log::info!(
                            "BlueZ Vial switched to {} writes after {} did not complete",
                            write_type.bluez_name(),
                            self.output_write_types[preferred].bluez_name()
                        );
                    }
                    self.preferred_write_type.store(index, Ordering::Relaxed);
                    return Ok(response);
                }
                Err(error) => {
                    errors.push(format!("{}: {error:#}", write_type.bluez_name()));
                }
            }
        }

        bail!(
            "Bluetooth Vial request failed over all advertised write modes: {}",
            errors.join("; ")
        )
    }
}

impl Drop for LinuxBleDevice {
    fn drop(&mut self) {
        if let Ok(mut control) = self.listener_control.lock() {
            control.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn characteristic(
        path: &str,
        service: &str,
        uuid: &str,
        flags: &[&str],
    ) -> CharacteristicSummary {
        CharacteristicSummary {
            path: path.to_owned(),
            service: service.to_owned(),
            uuid: uuid.to_owned(),
            flags: flags.iter().map(|flag| (*flag).to_owned()).collect(),
            value: Vec::new(),
        }
    }

    fn descriptor(
        path: &str,
        characteristic: &str,
        report_id: u8,
        report_type: u8,
    ) -> DescriptorSummary {
        DescriptorSummary {
            path: path.to_owned(),
            characteristic: characteristic.to_owned(),
            uuid: REPORT_REFERENCE_DESCRIPTOR_UUID.to_owned(),
            value: vec![report_id, report_type],
        }
    }

    #[test]
    fn opening_b_never_resolves_a_or_cross_owned_characteristics() {
        let a = "/org/bluez/hci0/dev_AA_AA_AA_AA_AA_AA/service0010";
        let b = "/org/bluez/hci0/dev_BB_BB_BB_BB_BB_BB/service0010";
        let mut hid_services =
            HashMap::from([(a.into(), "owner-a".into()), (b.into(), "owner-b".into())]);
        let mut vendor_services = HashMap::new();
        let characteristic = |path: String, service: &str| CharacteristicSummary {
            path,
            service: service.into(),
            uuid: REPORT_MAP_CHARACTERISTIC_UUID.into(),
            flags: vec![],
            value: vec![],
        };
        let mut characteristics = vec![
            characteristic(format!("{a}/char1"), a),
            characteristic(format!("{b}/char1"), b),
            characteristic(format!("{a}/spoof"), b),
        ];
        let descriptor = |path: String, characteristic: String| DescriptorSummary {
            path,
            characteristic,
            uuid: REPORT_REFERENCE_DESCRIPTOR_UUID.into(),
            value: vec![],
        };
        let mut descriptors = vec![
            descriptor(format!("{a}/char1/desc1"), format!("{a}/char1")),
            descriptor(format!("{b}/char1/desc1"), format!("{b}/char1")),
            descriptor(format!("{a}/char1/spoof"), format!("{b}/char1")),
        ];
        retain_service_summaries(
            b,
            &mut hid_services,
            &mut vendor_services,
            &mut characteristics,
            &mut descriptors,
        );
        assert_eq!(hid_services.len(), 1);
        assert!(hid_services.contains_key(b));
        assert_eq!(characteristics.len(), 1);
        assert_eq!(characteristics[0].path, format!("{b}/char1"));
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[0].path, format!("{b}/char1/desc1"));
    }

    #[test]
    fn bluez_open_validates_service_owning_address_before_connecting() {
        let owner = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF";
        let service = format!("{owner}/service0010");
        let mut device = Device {
            name: "Test".into(),
            vendor_id: 0x1209,
            product_id: 0x1234,
            manufacturer: String::new(),
            serial_number: "AA:BB:CC:DD:EE:FF".into(),
            bus_type: "Bluetooth".into(),
            path: format!("bluez-gatt:{service}"),
            instance_token: service.clone(),
            firmware: FirmwareProtocol::Vial,
        };
        assert!(validate_service_identity(&service, owner, "aa:bb:cc:dd:ee:ff", &device).is_ok());
        assert!(validate_service_identity(&service, owner, "11:22:33:44:55:66", &device).is_err());
        assert!(validate_service_identity(
            &service,
            "/org/bluez/hci0/dev_11_22_33_44_55_66",
            "AA:BB:CC:DD:EE:FF",
            &device
        )
        .is_err());
        device.serial_number = "11:22:33:44:55:66".into();
        assert!(validate_service_identity(&service, owner, "AA:BB:CC:DD:EE:FF", &device).is_err());
        device.serial_number.clear();
        assert!(validate_service_identity(&service, owner, "AA:BB:CC:DD:EE:FF", &device).is_ok());
        assert!(validate_service_identity(&service, owner, "", &device).is_err());
    }

    #[test]
    fn selects_dedicated_rmk_vial_hid_service() {
        let services = HashMap::from([
            ("/service/keyboard".to_owned(), "/device".to_owned()),
            ("/service/vial".to_owned(), "/device".to_owned()),
        ]);
        let mut characteristics = vec![
            characteristic(
                "/service/vial/input",
                "/service/vial",
                "00002a4d-0000-1000-8000-00805f9b34fb",
                &["read", "notify"],
            ),
            characteristic(
                "/service/vial/output",
                "/service/vial",
                "2a4d",
                &["read", "write", "write-without-response"],
            ),
        ];
        for index in 0..5 {
            characteristics.push(characteristic(
                &format!("/service/keyboard/report{index}"),
                "/service/keyboard",
                "2a4d",
                if index == 1 {
                    &["read", "write"]
                } else {
                    &["read", "notify"]
                },
            ));
        }

        let endpoints = select_hid_vial_endpoints(&services, &characteristics, &[]);

        assert_eq!(
            endpoints,
            vec![VialGattEndpoints {
                service: "/service/vial".to_owned(),
                input: "/service/vial/input".to_owned(),
                output: "/service/vial/output".to_owned(),
                output_write_types: vec![GattWriteType::Request, GattWriteType::Command],
                transport: VialGattTransport::Hid,
            }]
        );
    }

    /// K:04 Mini on Rynk: a second HID service of two reports carries Rynk
    /// (usage page 0xFF14), and BlueZ has its Report Map.
    #[test]
    fn a_cached_report_map_without_vial_is_not_a_vial_service() {
        let services = HashMap::from([("/service0033".to_owned(), "/device".to_owned())]);
        let mut report_map =
            characteristic("/service0033/char0036", "/service0033", "2a4b", &["read"]);
        report_map.value = vec![
            0x06, 0x14, 0xFF, 0x09, 0x61, 0xA1, 0x01, 0x09, 0x62, 0x15, 0x00, 0x26, 0xFF, 0x00,
            0x75, 0x08, 0x95, 0x20, 0x81, 0x02, 0x09, 0x63, 0x15, 0x00, 0x91, 0x02, 0xC0,
        ];
        let mut characteristics = vec![
            characteristic(
                "/service0033/char003c",
                "/service0033",
                "2a4d",
                &["read", "notify"],
            ),
            characteristic(
                "/service0033/char0040",
                "/service0033",
                "2a4d",
                &["read", "write-without-response", "write"],
            ),
        ];

        // Without the map, two reports still read as a Vial service.
        assert_eq!(
            select_hid_vial_endpoints(&services, &characteristics, &[]).len(),
            1
        );
        characteristics.push(report_map);
        assert_eq!(
            select_hid_vial_endpoints(&services, &characteristics, &[]),
            []
        );
    }

    #[test]
    fn prefers_vendor_vial_service_over_hogp_for_the_same_device() {
        let vendor_services = HashMap::from([("/service/vendor".to_owned(), "/device".to_owned())]);
        let hid_services = HashMap::from([("/service/combined".to_owned(), "/device".to_owned())]);
        let characteristics = vec![
            characteristic(
                "/service/vendor/input",
                "/service/vendor",
                VIAL_GATT_INPUT_UUID,
                &["read", "notify", "encrypt-read"],
            ),
            characteristic(
                "/service/vendor/output",
                "/service/vendor",
                VIAL_GATT_OUTPUT_UUID,
                &["write", "write-without-response", "encrypt-write"],
            ),
            characteristic(
                "/service/combined/input",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "notify"],
            ),
            characteristic(
                "/service/combined/output",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "write", "write-without-response"],
            ),
        ];

        let endpoints =
            select_vial_endpoints(&vendor_services, &hid_services, &characteristics, &[]);

        assert_eq!(
            endpoints,
            vec![VialGattEndpoints {
                service: "/service/vendor".to_owned(),
                input: "/service/vendor/input".to_owned(),
                output: "/service/vendor/output".to_owned(),
                output_write_types: vec![GattWriteType::Request, GattWriteType::Command],
                transport: VialGattTransport::Vendor,
            }]
        );
    }

    #[test]
    fn uses_only_the_write_modes_advertised_by_bluez() {
        let services = HashMap::from([("/service/vial".to_owned(), "/device".to_owned())]);
        let request_characteristics = vec![
            characteristic(
                "/service/vial/input",
                "/service/vial",
                "2a4d",
                &["read", "notify"],
            ),
            characteristic(
                "/service/vial/output",
                "/service/vial",
                "2a4d",
                &["read", "write"],
            ),
        ];
        let command_characteristics = vec![
            characteristic(
                "/service/vial/input",
                "/service/vial",
                "2a4d",
                &["read", "notify"],
            ),
            characteristic(
                "/service/vial/output",
                "/service/vial",
                "2a4d",
                &["read", "write-without-response"],
            ),
        ];

        assert_eq!(
            select_hid_vial_endpoints(&services, &request_characteristics, &[])[0]
                .output_write_types,
            vec![GattWriteType::Request]
        );
        assert_eq!(
            select_hid_vial_endpoints(&services, &command_characteristics, &[])[0]
                .output_write_types,
            vec![GattWriteType::Command]
        );
    }

    #[test]
    fn selects_vial_report_when_another_report_has_an_empty_reference() {
        let services = HashMap::from([("/service/combined".to_owned(), "/device".to_owned())]);
        let vial_report_map = vec![
            0x06, 0x60, 0xFF, // Usage Page 0xFF60
            0x09, 0x61, // Usage 0x61
            0xA1, 0x01, // Application collection
            0x85, 0x05, // Report ID 5
            0x09, 0x62, // Usage input
            0x81, 0x02, // Input
            0x09, 0x63, // Usage output
            0x91, 0x02, // Output
            0xC0, // End collection
        ];
        let mut report_map = characteristic(
            "/service/combined/report_map",
            "/service/combined",
            REPORT_MAP_CHARACTERISTIC_UUID,
            &["read"],
        );
        report_map.value = vial_report_map;
        let characteristics = vec![
            report_map,
            characteristic(
                "/service/combined/malformed_report",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "notify"],
            ),
            characteristic(
                "/service/combined/keyboard_input",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "notify"],
            ),
            characteristic(
                "/service/combined/keyboard_output",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "write"],
            ),
            characteristic(
                "/service/combined/vial_input",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "notify"],
            ),
            characteristic(
                "/service/combined/vial_output",
                "/service/combined",
                REPORT_CHARACTERISTIC_UUID,
                &["read", "write", "write-without-response"],
            ),
        ];
        let mut empty_reference = descriptor(
            "/service/combined/malformed_report/reference",
            "/service/combined/malformed_report",
            0,
            0,
        );
        empty_reference.value.clear();
        let descriptors = vec![
            empty_reference,
            descriptor(
                "/service/combined/keyboard_input/reference",
                "/service/combined/keyboard_input",
                1,
                1,
            ),
            descriptor(
                "/service/combined/keyboard_output/reference",
                "/service/combined/keyboard_output",
                1,
                2,
            ),
            descriptor(
                "/service/combined/vial_input/reference",
                "/service/combined/vial_input",
                5,
                1,
            ),
            descriptor(
                "/service/combined/vial_output/reference",
                "/service/combined/vial_output",
                5,
                2,
            ),
        ];

        assert_eq!(
            select_hid_vial_endpoints(&services, &characteristics, &descriptors),
            vec![VialGattEndpoints {
                service: "/service/combined".to_owned(),
                input: "/service/combined/vial_input".to_owned(),
                output: "/service/combined/vial_output".to_owned(),
                output_write_types: vec![GattWriteType::Request, GattWriteType::Command],
                transport: VialGattTransport::Hid,
            }]
        );
    }

    #[test]
    fn ignores_non_rmk_hid_services() {
        let services = HashMap::from([("/service/keyboard".to_owned(), "/device".to_owned())]);
        let characteristics = vec![characteristic(
            "/service/keyboard/input",
            "/service/keyboard",
            "2a4d",
            &["read", "notify"],
        )];

        assert!(select_hid_vial_endpoints(&services, &characteristics, &[]).is_empty());
    }

    #[test]
    fn parses_bluez_bluetooth_modalias() {
        assert_eq!(
            parse_bluez_modalias("bluetooth:vE126p0041d0100"),
            (0xE126, 0x0041)
        );
        assert_eq!(parse_bluez_modalias(""), (0, 0));
    }

    #[test]
    fn normalizes_report_id_less_bluez_notifications() {
        let response = [7u8; 32];
        assert_eq!(normalize_notification(&response), Some(response));

        let mut prefixed = [0u8; 33];
        prefixed[1..].copy_from_slice(&response);
        assert_eq!(normalize_notification(&prefixed), Some(response));
        assert_eq!(normalize_notification(&[0u8; 31]), None);
    }

    #[test]
    fn delays_replies_only_for_uncorrelated_vial_gets() {
        let mut command = [0u8; 32];
        command[0] = CMD_VIA_VIAL_PREFIX;
        command[1] = CMD_VIAL_GET_ENCODER;
        assert_eq!(
            reply_settle_for_command(&command),
            BLUEZ_UNCORRELATED_REPLY_SETTLE
        );

        command[1] = CMD_VIAL_QMK_SETTINGS_GET;
        assert_eq!(
            reply_settle_for_command(&command),
            BLUEZ_UNCORRELATED_REPLY_SETTLE
        );

        command[1] = 0x00;
        assert_eq!(reply_settle_for_command(&command), Duration::ZERO);
    }
}
