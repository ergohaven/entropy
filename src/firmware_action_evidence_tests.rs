use super::{FirmwareActionEvidence, QmkOptionalAction};

fn report(flags: u16, presets: u16) -> [u8; 32] {
    let mut response = [0; 32];
    response[..4].copy_from_slice(&[4, 8, 16, 2]);
    response[4..10].copy_from_slice(b"QMAF\x01\x04");
    response[10..12].copy_from_slice(&flags.to_le_bytes());
    response[12..14].copy_from_slice(&presets.to_le_bytes());
    response[31] = 3;
    response
}

#[test]
fn old_firmware_and_echoes_stay_unknown() {
    let mut legacy = [0; 32];
    legacy[..4].copy_from_slice(&[4, 8, 16, 2]);
    legacy[31] = 3;
    let mut echo = [0; 32];
    echo[..3].copy_from_slice(&[0xfe, 0x0d, 0]);
    for response in [legacy, echo, [0xff; 32], [0; 32]] {
        let evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&response);
        assert!(!evidence.reports_qmk());
        assert_eq!(
            evidence.optional_action(QmkOptionalAction::DynamicMacroRecording),
            None
        );
        assert_eq!(
            evidence.optional_action(QmkOptionalAction::GraveEscape),
            None
        );
        assert_eq!(evidence.rgblight_preset_action(0x782b), None);
    }
}

#[test]
fn each_compiler_flag_grants_only_its_action() {
    let actions = [
        QmkOptionalAction::DynamicMacroRecording,
        QmkOptionalAction::GraveEscape,
        QmkOptionalAction::SpaceCadet,
        QmkOptionalAction::KeyLock,
        QmkOptionalAction::Debug,
        QmkOptionalAction::Make,
    ];
    for (bit, selected) in actions.iter().copied().enumerate() {
        let evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&report(1 << bit, 0));
        assert!(evidence.reports_qmk());
        for action in actions {
            assert_eq!(evidence.optional_action(action), Some(action == selected));
        }
        assert_eq!(evidence.rgblight_preset_action(0x782b), Some(false));
    }
}

#[test]
fn zero_flags_are_an_explicit_report_not_missing_evidence() {
    let evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&report(0, 0));
    assert!(evidence.reports_qmk());
    assert_eq!(
        evidence.optional_action(QmkOptionalAction::DynamicMacroRecording),
        Some(false)
    );
    assert_eq!(
        evidence.optional_action(QmkOptionalAction::GraveEscape),
        Some(false)
    );
}

#[test]
fn malformed_future_and_truncated_reports_do_not_grant_identity_or_actions() {
    let response = report(u16::MAX, u16::MAX);
    for length in 0..32 {
        assert_eq!(
            FirmwareActionEvidence::from_vial_dynamic_entries(&response[..length]),
            FirmwareActionEvidence::default()
        );
    }
    let mut oversized = response.to_vec();
    oversized.push(0);
    assert_eq!(
        FirmwareActionEvidence::from_vial_dynamic_entries(&oversized),
        FirmwareActionEvidence::default()
    );
    for (offset, value) in [(4, b'R'), (8, 0), (8, 2), (9, 0), (9, 3), (9, 5)] {
        let mut malformed = response;
        malformed[offset] = value;
        assert_eq!(
            FirmwareActionEvidence::from_vial_dynamic_entries(&malformed),
            FirmwareActionEvidence::default()
        );
    }
}

#[test]
fn rgb_preset_bits_are_exact_actions_not_backend_or_mode_ranges() {
    for bit in 0..9 {
        let evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&report(0, 1 << bit));
        for keycode in 0x782b..=0x7833 {
            assert_eq!(
                evidence.rgblight_preset_action(keycode),
                Some(keycode == 0x782b + bit)
            );
        }
        for keycode in [0x782a, 0x7834, 0x7840, 0xffff] {
            assert_eq!(evidence.rgblight_preset_action(keycode), None);
        }
        assert_eq!(
            evidence.optional_action(QmkOptionalAction::DynamicMacroRecording),
            Some(false)
        );
    }
}

#[test]
fn unknown_bits_do_not_enable_known_actions() {
    let evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&report(0xffc0, 0xfe00));
    assert!(evidence.reports_qmk());
    assert_eq!(
        evidence.optional_action(QmkOptionalAction::DynamicMacroRecording),
        Some(false)
    );
    assert_eq!(evidence.rgblight_preset_action(0x782b), Some(false));
}


#[test]
fn actual_hid_reply_retains_counts_and_connection_action_evidence() {
    let (device, recorder) = crate::hid::HidDevice::test_device();
    let response = report(QmkOptionalAction::DynamicMacroRecording as u16, 0);
    recorder.respond_by(move |_| Some(Ok(response)));
    let (counts, evidence) = device.get_dynamic_entry_report().unwrap();
    assert_eq!(counts, (4, 8, 16, 2, 3));
    assert!(evidence.reports_qmk());
    assert_eq!(evidence.optional_action(QmkOptionalAction::DynamicMacroRecording), Some(true));
    assert_eq!(recorder.requests().len(), 1);
    assert_eq!(&recorder.requests()[0][..3], &[0xfe, 0x0d, 0]);
}

#[test]
fn optional_action_policy_grants_only_the_explicit_feature_not_the_qmk_family() {
    use crate::action_support::{Capabilities, FirmwareFamily, Requirement, Support, requirement_support};
    let pairs = [
        (QmkOptionalAction::DynamicMacroRecording, Requirement::DynamicMacro),
        (QmkOptionalAction::GraveEscape, Requirement::GraveEscape),
        (QmkOptionalAction::SpaceCadet, Requirement::SpaceCadet),
        (QmkOptionalAction::KeyLock, Requirement::KeyLock),
        (QmkOptionalAction::Debug, Requirement::Debug),
        (QmkOptionalAction::Make, Requirement::Make),
    ];
    let mut caps = Capabilities {firmware: FirmwareFamily::Qmk, ..Default::default()};
    for (_, requirement) in pairs {
        assert!(matches!(requirement_support(requirement, &caps), Support::Unknown(_)));
    }
    for (enabled, requirement) in pairs {
        caps.action_evidence = FirmwareActionEvidence::from_vial_dynamic_entries(&report(enabled as u16, 0));
        assert!(requirement_support(requirement, &caps).is_supported());
        for (other, requirement) in pairs {
            assert_eq!(requirement_support(requirement, &caps).is_supported(), enabled == other);
        }
        assert!(!requirement_support(Requirement::RgbLightEffect, &caps).is_supported());
        caps.firmware = FirmwareFamily::Rynk;
        assert!(!requirement_support(Requirement::DynamicMacro, &caps).is_supported());
        caps.firmware = FirmwareFamily::Qmk;
    }
}
