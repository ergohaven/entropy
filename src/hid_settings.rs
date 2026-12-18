use super::hid_parse::{parse_switch_matrix_payload, parse_vialrgb_supported_effects_payload};
use super::hid_protocol::*;
use super::HidDevice;

/// Layer names land in a 16-byte firmware buffer (15 data bytes + NUL). The
/// name is `%`-decoded by the firmware, so what must fit is the *decoded* length
/// — the on-wire escaped form can be longer.
const QMK_STRING_MAX_DECODED_BYTES: usize = 15;

/// Escape `%` as `%%` and pack `value` into the wire payload, stopping at a whole
/// character so it never splits a UTF-8 codepoint or a `%%` pair. Honours two
/// limits: `max_decoded` bytes after the firmware un-escapes it (so it isn't cut
/// mid-character inside firmware's own buffer) and `max_escaped` on-wire bytes.
fn truncate_qmk_string_payload(value: &str, max_decoded: usize, max_escaped: usize) -> Vec<u8> {
    let mut payload: Vec<u8> = Vec::with_capacity(max_escaped.min(value.len() + 1));
    let mut decoded_len = 0usize;
    for ch in value.chars() {
        let decoded = ch.len_utf8();
        let escaped = if ch == '%' { 2 } else { decoded };
        if decoded_len + decoded > max_decoded || payload.len() + escaped > max_escaped {
            break;
        }
        if ch == '%' {
            payload.push(b'%');
            payload.push(b'%');
        } else {
            let mut buf = [0u8; 4];
            payload.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
        decoded_len += decoded;
    }
    payload
}

use anyhow::{Context, Result};

/// What a string setting carries after its id, as `set_qmk_setting_string`
/// sends it: escaped, cut to fit, NUL-terminated. A Rynk board takes the same
/// bytes for the same id.
pub(crate) fn qmk_setting_string_value(value: &str) -> Vec<u8> {
    // The 28 bytes after a Vial report's id, one of them for the NUL.
    let mut payload = truncate_qmk_string_payload(value, QMK_STRING_MAX_DECODED_BYTES, 27);
    payload.push(0);
    payload
}

fn decode_qmk_setting_string(response: &[u8; MSG_LEN], qsid: u16) -> Result<String> {
    if response[0] != 0 {
        anyhow::bail!("qmk setting get error or unsupported qsid: {qsid}");
    }
    let bytes = &response[1..];
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    let value = std::str::from_utf8(&bytes[..end])
        .with_context(|| format!("qmk setting {qsid} returned invalid UTF-8"))?;
    Ok(value.trim().to_owned())
}

fn qmk_setting_set_succeeded(command: &[u8; MSG_LEN], response: &[u8; MSG_LEN]) -> bool {
    // Vial/QMK returns a status byte. RMK built-in behavior settings echo the
    // complete SET report, while RMK device settings replace only byte zero
    // with the success status.
    response[0] == 0 || response == command
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct BatteryHalves {
    pub(crate) left: Option<u8>,
    pub(crate) right: Option<u8>,
    /// Physical left and right; unknown is distinct from battery power.
    pub(crate) usb_powered: [Option<bool>; 2],
}

impl BatteryHalves {
    pub(crate) fn readings(self) -> [(Option<u8>, Option<bool>); 2] {
        [(self.left, self.usb_powered[0]), (self.right, self.usb_powered[1])]
    }

    pub(crate) fn is_complete(self) -> bool {
        self.left.is_some() && self.right.is_some()
    }
}

const BATTERY_HALVES_READ_ATTEMPTS: usize = 5;
const BATTERY_HALVES_READ_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

// A read-only event poll is also the firmware capability handshake. Old Vial
// builds cannot produce this signature; a version string alone is insufficient.
fn application_layout_poll_supported(response: &[u8; MSG_LEN]) -> bool {
    response[0] == 0xE6
        && response[1] == crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION
        && response[2] == 0x5A
}

fn format_via_firmware_version(value: u32) -> Option<String> {
    if value == 0 {
        return None;
    }

    let major = value >> 16;
    let minor = (value >> 8) & 0xFF;
    let patch = value & 0xFF;
    Some(crate::app::format_firmware_version(major, minor, patch))
}

fn battery_level_from_response(flags: u8, valid_bit: u8, value: u8) -> Option<u8> {
    if flags & valid_bit == 0 || value == 0xFF || value > 100 {
        None
    } else {
        Some(value)
    }
}

fn parse_battery_halves_response(resp: &[u8; MSG_LEN]) -> Result<Option<BatteryHalves>> {
    if resp[0] != CMD_VIA_CUSTOM_GET_VALUE
        || resp[1] != ERGOHAVEN_CUSTOM_NAMESPACE
        || resp[2] != ERGOHAVEN_CUSTOM_BATTERY_HALVES
    {
        anyhow::bail!("unexpected Ergohaven battery halves response");
    }

    if resp[3] != ERGOHAVEN_BATTERY_HALVES_VERSION {
        log::warn!(
            "unsupported Ergohaven battery halves response version: {}",
            resp[3]
        );
        return Ok(None);
    }

    let flags = resp[4];
    let halves = BatteryHalves {
        left: battery_level_from_response(flags, 0x01, resp[5]),
        right: battery_level_from_response(flags, 0x02, resp[6]),
        ..Default::default()
    };
    Ok(Some(halves))
}

#[cfg(not(target_arch = "wasm32"))]
impl HidDevice {
    pub fn get_battery_halves(&self) -> Result<Option<BatteryHalves>> {
        let mut latest = None;
        for attempt in 0..BATTERY_HALVES_READ_ATTEMPTS {
            latest = self.get_battery_halves_once()?;
            if latest.is_some_and(BatteryHalves::is_complete) {
                break;
            }
            if attempt + 1 < BATTERY_HALVES_READ_ATTEMPTS {
                std::thread::sleep(BATTERY_HALVES_READ_RETRY_DELAY);
            }
        }
        Ok(latest)
    }

    fn get_battery_halves_once(&self) -> Result<Option<BatteryHalves>> {
        let mut cmd = [0u8; MSG_LEN];
        cmd[0] = CMD_VIA_CUSTOM_GET_VALUE;
        cmd[1] = ERGOHAVEN_CUSTOM_NAMESPACE;
        cmd[2] = ERGOHAVEN_CUSTOM_BATTERY_HALVES;
        let resp = self.usb_send(&cmd)?;
        parse_battery_halves_response(&resp)
    }

    pub fn supports_application_layout_protocol(&self) -> bool {
        self.probe_application_layout_protocol().unwrap_or(false)
    }

    /// A missing transport reply is unknown, not an old firmware rejection.
    pub fn probe_application_layout_protocol(&self) -> Result<bool> {
        self.probe_application_layout_protocol_version(7)
    }

    pub fn probe_application_layout_protocol_version(&self, version: u8) -> Result<bool> {
        Ok(self.probe_application_layout_geometry(version)?.is_some())
    }

    pub(crate) fn probe_application_layout_geometry(&self, version: u8) -> Result<Option<crate::application_layouts::ApplicationLayoutGeometry>> {
        use crate::application_layouts::ApplicationLayoutGeometry as Geometry;
        anyhow::ensure!(matches!(version, 7 | 8 | 9), "Unsupported application layout protocol");
        // Zero acknowledgement is read-only and never consumes an event.
        let response = self.usb_send(&[0xE6, version, 0xA5, 0, 0])?;
        if response[..3] != [0xe6, version, 0x5a] { return Ok(None); }
        if version != 9 { return Ok(Geometry::legacy(version)); }
        static NONCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let nonce = NONCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let reply = self.usb_send(&Geometry::request(nonce))?;
        let Some(geometry) = Geometry::capability(&reply, nonce) else { return Ok(None); };
        let json = self.get_layout_json()?;
        let layout = crate::keyboard::KeyboardLayout::from_vial_json(&json)?;
        Ok(geometry.descriptor(&layout))
    }

    pub fn get_firmware_version(&self) -> Result<Option<String>> {
        let resp = self.usb_send(&[CMD_VIA_GET_KEYBOARD_VALUE, VIA_FIRMWARE_VERSION])?;
        if resp[0] != CMD_VIA_GET_KEYBOARD_VALUE || resp[1] != VIA_FIRMWARE_VERSION {
            anyhow::bail!("unexpected firmware version response");
        }

        Ok(format_via_firmware_version(u32::from_be_bytes([
            resp[2], resp[3], resp[4], resp[5],
        ])))
    }

    pub fn get_layout_options(&self) -> Result<u32> {
        let resp = self.usb_send(&[CMD_VIA_GET_KEYBOARD_VALUE, VIA_LAYOUT_OPTIONS])?;
        if resp.len() < 6 {
            anyhow::bail!("layout options response too short");
        }
        Ok(u32::from_be_bytes([resp[2], resp[3], resp[4], resp[5]]))
    }

    pub fn set_layout_options(&self, options: u32) -> Result<()> {
        let bytes = options.to_be_bytes();
        let _ = self.usb_send(&[
            CMD_VIA_SET_KEYBOARD_VALUE,
            VIA_LAYOUT_OPTIONS,
            bytes[0],
            bytes[1],
            bytes[2],
            bytes[3],
        ])?;
        Ok(())
    }

    pub fn query_qmk_settings(&self) -> Result<Vec<u16>> {
        let mut supported = Vec::new();
        let mut cur = 0u16;

        let mut reached_end = false;
        for _ in 0..1024 {
            let mut cmd = [0u8; 32];
            cmd[0] = CMD_VIA_VIAL_PREFIX;
            cmd[1] = CMD_VIAL_QMK_SETTINGS_QUERY;
            cmd[2..4].copy_from_slice(&cur.to_le_bytes());
            let resp = self.usb_send(&cmd)?;
            if super::response_echoes_vial_command(&cmd, &resp) {
                anyhow::bail!("qmk settings query unsupported by firmware");
            }

            let mut next = cur;
            for chunk in resp.chunks_exact(2) {
                let qsid = u16::from_le_bytes([chunk[0], chunk[1]]);
                next = next.max(qsid);
                if qsid != 0xFFFF {
                    supported.push(qsid);
                }
            }

            if next == 0xFFFF {
                reached_end = true;
                break;
            }
            if next == cur {
                anyhow::bail!("qmk settings query did not advance from qsid: {cur}");
            }
            cur = next;
        }
        if !reached_end {
            anyhow::bail!("qmk settings query did not reach terminator");
        }

        supported.sort_unstable();
        supported.dedup();
        Ok(supported)
    }

    pub fn get_qmk_setting_u8(&self, qsid: u16) -> Result<u8> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_GET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());
        let resp = self.usb_send(&cmd)?;
        if resp[0] != 0 {
            anyhow::bail!("qmk setting get error or unsupported qsid: {qsid}");
        }
        Ok(resp[1])
    }

    pub fn set_qmk_setting_u8(&self, qsid: u16, value: u8) -> Result<()> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_SET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());
        cmd[4] = value;
        let resp = self.usb_send(&cmd)?;
        if !qmk_setting_set_succeeded(&cmd, &resp) {
            anyhow::bail!("qmk setting set error or unsupported qsid: {qsid}");
        }
        Ok(())
    }

    pub fn get_qmk_setting_u16(&self, qsid: u16) -> Result<u16> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_GET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());
        let resp = self.usb_send(&cmd)?;
        if resp[0] != 0 {
            anyhow::bail!("qmk setting get error or unsupported qsid: {qsid}");
        }
        Ok(u16::from_le_bytes([resp[1], resp[2]]))
    }

    pub fn set_qmk_setting_u16(&self, qsid: u16, value: u16) -> Result<()> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_SET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());
        cmd[4..6].copy_from_slice(&value.to_le_bytes());
        let resp = self.usb_send(&cmd)?;
        if !qmk_setting_set_succeeded(&cmd, &resp) {
            anyhow::bail!("qmk setting set error or unsupported qsid: {qsid}");
        }
        Ok(())
    }

    pub fn get_qmk_setting_string(&self, qsid: u16) -> Result<String> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_GET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());
        let resp = self.usb_send(&cmd)?;
        decode_qmk_setting_string(&resp, qsid)
    }

    /// Decoded value that fits the same firmware/wire budgets as the setter.
    pub(crate) fn normalized_qmk_setting_string(value: &str) -> String {
        String::from_utf8(truncate_qmk_string_payload(value, QMK_STRING_MAX_DECODED_BYTES, 27))
            .expect("QMK string truncation preserves UTF-8")
            .replace("%%", "%")
            // GET trims after decoding; truncation can expose whitespace even
            // when the UI proposal itself had no leading/trailing whitespace.
            .trim()
            .to_owned()
    }

    pub fn set_qmk_setting_string(&self, qsid: u16, value: &str) -> Result<()> {
        let mut cmd = [0u8; 32];
        cmd[0] = CMD_VIA_VIAL_PREFIX;
        cmd[1] = CMD_VIAL_QMK_SETTINGS_SET;
        cmd[2..4].copy_from_slice(&qsid.to_le_bytes());

        // Escape '%' as '%%' and pack into the fixed payload, truncating only at
        // whole characters — never mid-codepoint and never splitting a '%%' pair,
        // either of which would leave a corrupted string in firmware. Bound by
        // both the firmware label buffer (decoded) and the wire packet (escaped).
        let max_len = cmd.len().saturating_sub(4);
        let wire_budget = max_len.saturating_sub(1); // reserve one byte for the null terminator
        let payload = truncate_qmk_string_payload(value, QMK_STRING_MAX_DECODED_BYTES, wire_budget);
        cmd[4..4 + payload.len()].copy_from_slice(&payload);
        cmd[4 + payload.len()] = 0;

        let resp = self.usb_send(&cmd)?;
        if !qmk_setting_set_succeeded(&cmd, &resp) {
            anyhow::bail!("qmk setting set error or unsupported qsid: {qsid}");
        }
        Ok(())
    }

    pub fn get_qmk_rgblight_brightness(&self) -> Result<u8> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, QMK_RGBLIGHT_BRIGHTNESS])?;
        Ok(resp[2])
    }

    pub fn set_qmk_rgblight_brightness(&self, value: u8) -> Result<()> {
        self.usb_send(&[CMD_VIA_LIGHTING_SET_VALUE, QMK_RGBLIGHT_BRIGHTNESS, value])?;
        Ok(())
    }

    pub fn get_qmk_rgblight_effect(&self) -> Result<u8> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, QMK_RGBLIGHT_EFFECT])?;
        Ok(resp[2])
    }

    pub fn set_qmk_rgblight_effect(&self, value: u8) -> Result<()> {
        self.usb_send(&[CMD_VIA_LIGHTING_SET_VALUE, QMK_RGBLIGHT_EFFECT, value])?;
        Ok(())
    }

    pub fn get_qmk_rgblight_effect_speed(&self) -> Result<u8> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, QMK_RGBLIGHT_EFFECT_SPEED])?;
        Ok(resp[2])
    }

    pub fn set_qmk_rgblight_effect_speed(&self, value: u8) -> Result<()> {
        self.usb_send(&[CMD_VIA_LIGHTING_SET_VALUE, QMK_RGBLIGHT_EFFECT_SPEED, value])?;
        Ok(())
    }

    pub fn get_qmk_rgblight_color(&self) -> Result<(u8, u8)> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, QMK_RGBLIGHT_COLOR])?;
        Ok((resp[2], resp[3]))
    }

    pub fn set_qmk_rgblight_color(&self, hue: u8, saturation: u8) -> Result<()> {
        self.usb_send(&[
            CMD_VIA_LIGHTING_SET_VALUE,
            QMK_RGBLIGHT_COLOR,
            hue,
            saturation,
        ])?;
        Ok(())
    }

    pub fn save_rgb(&self) -> Result<()> {
        self.usb_send(&[CMD_VIA_LIGHTING_SAVE])?;
        Ok(())
    }

    pub fn get_vialrgb_info(&self) -> Result<(u16, u8)> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_INFO])?;
        let data = &resp[2..];
        Ok((u16::from_le_bytes([data[0], data[1]]), data[2]))
    }

    pub fn get_vialrgb_supported_effects(&self) -> Result<Vec<u16>> {
        let mut effects = vec![0u16];
        let mut max_effect = 0u16;
        while max_effect < 0xFFFF {
            let mut cmd = [0u8; MSG_LEN];
            cmd[0] = CMD_VIA_LIGHTING_GET_VALUE;
            cmd[1] = VIALRGB_GET_SUPPORTED;
            cmd[2..4].copy_from_slice(&max_effect.to_le_bytes());
            let resp = self.usb_send(&cmd)?;
            let batch_max =
                parse_vialrgb_supported_effects_payload(&resp[2..], &mut effects, max_effect);
            if batch_max == 0xFFFF || batch_max == max_effect {
                break;
            }
            max_effect = batch_max;
        }
        effects.sort_unstable();
        Ok(effects)
    }

    pub fn get_vialrgb_mode(&self) -> Result<(u16, u8, u8, u8, u8)> {
        let resp = self.usb_send(&[CMD_VIA_LIGHTING_GET_VALUE, VIALRGB_GET_MODE])?;
        let data = &resp[2..];
        Ok((
            u16::from_le_bytes([data[0], data[1]]),
            data[2],
            data[3],
            data[4],
            data[5],
        ))
    }

    pub fn set_vialrgb_mode(
        &self,
        mode: u16,
        speed: u8,
        hue: u8,
        saturation: u8,
        brightness: u8,
    ) -> Result<()> {
        let mut cmd = [0u8; MSG_LEN];
        cmd[0] = CMD_VIA_LIGHTING_SET_VALUE;
        cmd[1] = VIALRGB_SET_MODE;
        cmd[2..4].copy_from_slice(&mode.to_le_bytes());
        cmd[4] = speed;
        cmd[5] = hue;
        cmd[6] = saturation;
        cmd[7] = brightness;
        self.usb_send(&cmd)?;
        Ok(())
    }

    pub fn get_switch_matrix(&self, rows: usize, cols: usize) -> Result<Vec<bool>> {
        let resp = self.usb_send(&[CMD_VIA_GET_KEYBOARD_VALUE, VIA_SWITCH_MATRIX_STATE])?;
        // Matrix data is packed row-by-row, each row padded to whole bytes with the
        // most significant byte first (same for QMK and RMK firmware).
        Ok(parse_switch_matrix_payload(&resp[2..], rows, cols))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_vial_status_and_rmk_echo_setting_set_responses() {
        let mut command = [0u8; MSG_LEN];
        command[0] = CMD_VIA_VIAL_PREFIX;
        command[1] = CMD_VIAL_QMK_SETTINGS_SET;
        command[2..4].copy_from_slice(&7u16.to_le_bytes());
        command[4..6].copy_from_slice(&175u16.to_le_bytes());

        let vial_success = [0u8; MSG_LEN];
        let mut rmk_device_setting_success = command;
        rmk_device_setting_success[0] = 0;
        let rmk_builtin_success = command;

        assert!(qmk_setting_set_succeeded(&command, &vial_success));
        assert!(qmk_setting_set_succeeded(
            &command,
            &rmk_device_setting_success
        ));
        assert!(qmk_setting_set_succeeded(&command, &rmk_builtin_success));
    }

    #[test]
    fn rejects_qmk_setting_set_error_response() {
        let mut command = [0u8; MSG_LEN];
        command[0] = CMD_VIA_VIAL_PREFIX;
        command[1] = CMD_VIAL_QMK_SETTINGS_SET;
        command[2..4].copy_from_slice(&7u16.to_le_bytes());

        let mut error = [0u8; MSG_LEN];
        error[0] = u8::MAX;

        assert!(!qmk_setting_set_succeeded(&command, &error));
    }

    #[test]
    fn truncate_short_ascii_is_unchanged() {
        assert_eq!(truncate_qmk_string_payload("BASE", 15, 27), b"BASE");
    }

    #[test]
    fn truncate_percent_is_escaped_and_not_split() {
        assert_eq!(truncate_qmk_string_payload("a%b", 15, 27), b"a%%b");
        // Wire budget only fits `a` plus one byte: the `%%` pair must not split.
        assert_eq!(truncate_qmk_string_payload("a%", 15, 2), b"a");
    }

    #[test]
    fn truncate_multibyte_on_codepoint_boundary() {
        // "🙂" is 4 bytes; a 3-byte wire budget fits nothing, output stays valid.
        let out = truncate_qmk_string_payload("🙂", 15, 3);
        assert!(out.is_empty());
        assert!(std::str::from_utf8(&out).is_ok());

        // Two emoji (8 bytes) with a 5-byte wire budget keeps one whole emoji.
        let out = truncate_qmk_string_payload("🙂🙂", 15, 5);
        assert_eq!(out, "🙂".as_bytes());
        assert!(std::str::from_utf8(&out).is_ok());
    }

    #[test]
    fn truncate_cyrillic_on_codepoint_boundary() {
        // Each Cyrillic letter is 2 bytes; a 5-byte wire budget keeps two.
        let out = truncate_qmk_string_payload("СЛОЙ", 15, 5);
        assert_eq!(out, "СЛ".as_bytes());
        assert!(std::str::from_utf8(&out).is_ok());
    }

    #[test]
    fn truncate_respects_decoded_label_limit() {
        // The wire budget is generous, but the firmware label buffer (decoded)
        // binds first: four 4-byte emoji (16 decoded bytes) keep only three,
        // never splitting the fourth mid-codepoint.
        let out = truncate_qmk_string_payload("🙂🙂🙂🙂", 15, 27);
        assert_eq!(out, "🙂🙂🙂".as_bytes());
        assert_eq!(out.len(), 12);
        assert!(std::str::from_utf8(&out).is_ok());

        // Sixteen ASCII chars decode to 16 bytes; only fifteen may be stored.
        let out = truncate_qmk_string_payload("0123456789ABCDEF", 15, 27);
        assert_eq!(out, b"0123456789ABCDE");
    }

    #[test]
    fn truncate_production_set_string_bounds_layer_name() {
        // Exercise the exact limits set_qmk_setting_string uses (15 decoded / 27
        // wire) so those production values can't regress silently.
        let out = truncate_qmk_string_payload("МАКРОСЛОЙ", QMK_STRING_MAX_DECODED_BYTES, 27);
        assert!(out.len() <= QMK_STRING_MAX_DECODED_BYTES);
        assert!(std::str::from_utf8(&out).is_ok());
    }

    #[test]
    fn qmk_setting_string_rejects_invalid_utf8_instead_of_replacing_it() {
        let mut response = [0u8; MSG_LEN];
        response[1] = 0xEA;

        let error = decode_qmk_setting_string(&response, 201).unwrap_err();

        assert!(error.to_string().contains("invalid UTF-8"));
    }

    #[test]
    fn qmk_setting_string_decodes_valid_utf8() {
        let mut response = [0u8; MSG_LEN];
        response[1..9].copy_from_slice("Слой".as_bytes());

        assert_eq!(decode_qmk_setting_string(&response, 201).unwrap(), "Слой");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn sm62_capability_never_falls_back_to_macropad_and_read_only_stays_exact() {
        for (reply_version, transport_error) in [(8,false),(7,false),(9,false),(8,true)] {
            let session=crate::hid::ReadOnlyHidSession::default();
            let (hid,recorder)=HidDevice::test_read_only_device(session);
            recorder.respond_by(move |r| {
                if r[0]!=0xe6 {return None;}
                if transport_error {return Some(Err("unavailable transport".into()));}
                let mut reply=[0;32];reply[..3].copy_from_slice(&[0xe6,reply_version,0x5a]);Some(Ok(reply))
            });
            let result=hid.probe_application_layout_protocol_version(8);
            if transport_error {assert!(result.is_err());} else {assert_eq!(result.unwrap(),reply_version==8);}
            assert_eq!(recorder.requests().len(),1);
            assert_eq!(&recorder.requests()[0][..5],&[0xe6,8,0xa5,0,0]);
            for denied in [[0xe6,8,0xa5,1,0],[0xe6,8,0xa5,0,1],[0xe6,10,0xa5,0,0],[0xe5,8,0,0,0]] {
                assert!(hid.usb_send(&denied).is_err());
            }
            assert_eq!(recorder.requests().len(),1,"denied write reached transport");
        }
        // Generic matrix geometry adds valid v9 reads; it does not admit event
        // acknowledgements, dirty padding, unknown versions or schema guesses.
        let (hid, recorder) = HidDevice::test_read_only_device(crate::hid::ReadOnlyHidSession::default());
        recorder.respond_by(|p| Some(Ok(*p)));
        for version in [7, 8, 9] {
            let poll = [0xe6, version, 0xa5, 0, 0];
            assert_eq!(&hid.usb_send(&poll).unwrap()[..5], &poll);
            for index in [2, 3, 4] {
                let mut bad = poll;
                bad[index] ^= 1;
                assert!(hid.usb_send(&bad).is_err(), "v{version} poll byte {index}");
            }
            let mut padded = [0; 32];
            padded[..5].copy_from_slice(&poll);
            padded[31] = 1;
            assert!(hid.usb_send(&padded).is_err(), "v{version} poll padding");
        }
        let query = crate::application_layouts::ApplicationLayoutGeometry::request(0x12345678);
        assert_eq!(hid.usb_send(&query).unwrap(), query);
        for index in [1, 2, 3, 8, 31] {
            let mut bad = query;
            bad[index] ^= 0x40;
            assert!(hid.usb_send(&bad).is_err(), "v9 geometry byte {index}");
        }
        for version in [0, 6, 10, 255] {
            assert!(hid.usb_send(&[0xe6, version, 0xa5, 0, 0]).is_err());
        }
        assert_eq!(recorder.requests().len(), 4, "malformed/unknown probe reached transport");
    }

    #[test]
    fn application_layout_probe_requires_exact_live_protocol_response() {
        let mut response = [0u8; MSG_LEN];
        response[..3].copy_from_slice(&[
            0xE6,
            crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION,
            0x5A,
        ]);
        assert!(application_layout_poll_supported(&response));
        response[1] = 0;
        assert!(!application_layout_poll_supported(&response));
        response[1] = crate::application_layouts::APPLICATION_LAYOUT_PROTOCOL_VERSION;
        response[2] = 0;
        assert!(!application_layout_poll_supported(&response));
        assert!(!application_layout_poll_supported(&[0u8; MSG_LEN]));
    }

    #[test]
    fn formats_via_firmware_version_as_semver() {
        assert_eq!(
            format_via_firmware_version(0x0004_0005).as_deref(),
            Some("4.0.5")
        );
        assert_eq!(
            format_via_firmware_version(0x0001_0000).as_deref(),
            Some("1.0")
        );
        assert_eq!(
            format_via_firmware_version(0x0002_0000).as_deref(),
            Some("2.0")
        );
    }

    #[test]
    fn treats_zero_firmware_version_as_not_reported() {
        assert_eq!(format_via_firmware_version(0), None);
    }

    #[test]
    fn parses_ergo_battery_halves_response() {
        let mut resp = [0u8; MSG_LEN];
        resp[0] = CMD_VIA_CUSTOM_GET_VALUE;
        resp[1] = ERGOHAVEN_CUSTOM_NAMESPACE;
        resp[2] = ERGOHAVEN_CUSTOM_BATTERY_HALVES;
        resp[3] = ERGOHAVEN_BATTERY_HALVES_VERSION;
        resp[4] = 0x03;
        resp[5] = 87;
        resp[6] = 64;

        assert_eq!(
            parse_battery_halves_response(&resp).unwrap(),
            Some(BatteryHalves {
                left: Some(87),
                right: Some(64),
                ..Default::default()
            })
        );
    }

    #[test]
    fn keeps_ergo_battery_halves_with_unknown_levels() {
        let mut resp = [0u8; MSG_LEN];
        resp[0] = CMD_VIA_CUSTOM_GET_VALUE;
        resp[1] = ERGOHAVEN_CUSTOM_NAMESPACE;
        resp[2] = ERGOHAVEN_CUSTOM_BATTERY_HALVES;
        resp[3] = ERGOHAVEN_BATTERY_HALVES_VERSION;
        resp[4] = 0x02;
        resp[5] = 90;
        resp[6] = 0xFF;

        assert_eq!(
            parse_battery_halves_response(&resp).unwrap(),
            Some(BatteryHalves {
                left: None,
                right: None,
                ..Default::default()
            })
        );
    }
}
