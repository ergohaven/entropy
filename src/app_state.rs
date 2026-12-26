#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub(crate) static TRAY_QUIT_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub(crate) static TRAY_RESTORE_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) const MATRIX_TESTER_POLL_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(16);
pub(crate) const MATRIX_TESTER_BLUETOOTH_POLL_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(80);
pub(crate) const MATRIX_TESTER_LOCK_CHECK_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(750);
pub(crate) const UI_SCALE_MIN: f32 = 0.5;
pub(crate) const UI_SCALE_MAX: f32 = 2.0;
pub(crate) const UI_SCALE_STEP: f32 = 0.1;
pub(crate) const TEXT_EXPANDER_SAVE_DEBOUNCE_SECS: f64 = 0.45;
pub(crate) const ONBOARDING_TOUR_VERSION: u16 = 1;
pub(crate) const COMBO_NO_COLOR: u32 = 0x000000;
pub(crate) const COMBO_COLOR_SEED_PALETTE: [u32; 16] = [
    0xC48490, 0x9280B8, 0x749AD4, 0xD29C5C, 0xC07458, 0x589E94, 0xB28A6A, 0x8A9A66, 0xB070A8,
    0x6F94B8, 0xB6A05F, 0x7DA986, 0xC18B74, 0x8F8BC0, 0xC2A078, 0x6FA4A0,
];

use super::typing_trainer_symbols::{
    record_symbol_attempt, weighted_symbol_text, TypingTrainerCharacterStatsMap,
    TYPING_TRAINER_SYMBOL_COUNTS,
};
use super::*;

/// Legacy files did not record authorship. Never infer it from display RGB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PictogramOrigin {
    #[default]
    Legacy,
    User,
    Stock,
}

impl PictogramOrigin {
    fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SavedPictogram {
    pub(crate) name: String,
    pub(crate) color: [u8; 3],
    pub(crate) bitmap: Vec<u8>,
    #[serde(default, skip_serializing_if = "PictogramOrigin::is_legacy")]
    pub(crate) origin: PictogramOrigin,
}

/// Entropy-only visibility of physical positions, independent of the firmware keymap.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LayoutElementVisibility {
    #[serde(default)]
    pub(crate) hidden_keys: std::collections::BTreeSet<(u8, u8)>,
    #[serde(default)]
    pub(crate) hidden_encoders: std::collections::BTreeSet<u8>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct AppSettings {
    #[serde(default = "default_guided_settings_enabled")]
    pub(crate) guided_settings_enabled: bool,
    #[serde(default)]
    pub(crate) reduce_guided_motion: bool,
    /// Local cosmetic choices, keyed by the same stable device identity as encoder visibility.
    #[serde(default)]
    pub(crate) layout_element_visibility:
        std::collections::BTreeMap<String, LayoutElementVisibility>,
    /// Local Display view selection for each Phenom device, in left/right order.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) phenom_display_views: std::collections::BTreeMap<String, [bool; 2]>,
    /// Tracks each device whose model-wide encoder visibility was imported locally.
    #[serde(default)]
    pub(crate) migrated_fixed_encoder_visibility: std::collections::BTreeSet<String>,
    /// Per-device application layouts. Kept in Entropy settings so the base
    /// Vial keymap remains the reliable fallback when Entropy is not running.
    #[serde(default)]
    pub(crate) application_layouts:
        std::collections::BTreeMap<String, crate::application_layouts::DeviceApplicationLayouts>,
    /// Host rules only, scoped to the approved RP2040 USB-half hardware serial.
    /// Never contains Default, bindings, deletion intents or active selection.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) sm62_host_rules: std::collections::BTreeMap<String,
        std::collections::BTreeMap<String, crate::application_layouts::Sm62HostRule>>,
    /// Last Macropad application-layout profile opened by the user. Keeping
    /// this small identity lets Entropy continue resolving foreground apps and
    /// editing saved profiles while the USB device is temporarily offline.
    #[serde(default)]
    pub(crate) last_application_layout_device_key: Option<String>,
    /// Stable physical identity, scoped by Vial UID and hardware revision. Never HID paths.
    #[serde(default)]
    pub(crate) application_layout_bindings: std::collections::BTreeMap<String, (u16, u16, String)>,
    #[serde(default)]
    pub(crate) last_application_layout_device_name: Option<String>,
    #[serde(default)]
    pub(crate) minimize_to_tray_on_close: bool,
    #[serde(default)]
    pub(crate) close_to_tray_behavior: CloseToTrayBehavior,
    #[serde(default)]
    pub(crate) launch_at_startup: bool,
    #[serde(default)]
    pub(crate) launch_minimized: bool,
    #[serde(default)]
    pub(crate) preferred_startup_device: Option<StartupDevicePreference>,
    #[serde(default)]
    pub(crate) app_update_notifications: bool,
    #[serde(default)]
    pub(crate) firmware_update_notifications: bool,
    #[serde(default = "default_show_shifted_number_symbols")]
    pub(crate) show_shifted_number_symbols: bool,
    #[serde(default = "default_layer_hover_preview")]
    pub(crate) layer_hover_preview: bool,
    #[serde(default)]
    pub(crate) middle_click_assigns_transparent: bool,
    #[serde(default)]
    pub(crate) sticky_layout_window: bool,
    #[serde(default = "default_sticky_layout_always_on_top")]
    pub(crate) sticky_layout_always_on_top: bool,
    #[serde(default = "default_sticky_layout_opacity")]
    pub(crate) sticky_layout_opacity: f32,
    #[serde(default)]
    pub(crate) sticky_layout_visibility_mode: StickyLayoutVisibilityMode,
    #[serde(default)]
    pub(crate) sticky_layout_dark_mode: bool,
    #[serde(default)]
    pub(crate) sticky_layout_window_size: Option<[f32; 2]>,
    #[serde(default)]
    pub(crate) window_size: Option<[f32; 2]>,
    #[serde(
        default,
        alias = "dark_mode",
        deserialize_with = "deserialize_theme_preference"
    )]
    pub(crate) theme_preference: egui::ThemePreference,
    #[serde(default = "crate::i18n::default_language")]
    pub(crate) language: crate::i18n::Language,
    #[serde(default = "default_encoder_hover_enlarge")]
    pub(crate) encoder_hover_enlarge: bool,
    #[serde(default = "default_show_made_by_signature")]
    pub(crate) show_made_by_signature: bool,
    #[serde(default)]
    pub(crate) key_legend_layout: KeyLegendLayout,
    #[serde(default)]
    pub(crate) layout_image_export: LayoutImageExportState,
    #[serde(default)]
    pub(crate) standby_background_scale: StandbyBackgroundScale,
    #[serde(default)]
    pub(crate) standby_background_source_path: Option<String>,
    #[serde(default)]
    pub(crate) saved_pictograms: Vec<SavedPictogram>,
    #[serde(default = "default_app_accent_color")]
    pub(crate) accent_color: AppAccentColor,
    #[serde(default = "default_ui_scale")]
    pub(crate) ui_scale: f32,
    #[serde(default)]
    pub(crate) diagnostics_enabled: bool,
    #[serde(default)]
    pub(crate) onboarding_tour_seen_version: u16,
    // Missing in existing profiles: do not replay first-run tutorials after an upgrade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) feature_tutorials_seen: Option<u8>,
    #[serde(default)]
    pub(crate) text_expander_enabled: bool,
    #[serde(default)]
    pub(crate) text_expander_app_blacklist: String,
    #[serde(default)]
    pub(crate) text_expander_rule_files: Vec<String>,
    #[serde(default)]
    pub(crate) text_expansion_rules: Vec<crate::text_expander::TextExpansionRule>,
    #[serde(default = "default_layout_sync_enabled")]
    pub(crate) layout_sync_enabled: bool,
    /// Rynk boards whose host data keeps going while they are not selected,
    /// across restarts and replugs: each one selected before.
    #[serde(default)]
    pub(crate) rynk_host_boards: Vec<RynkHostBoard>,
    #[serde(default)]
    pub(crate) typing_trainer: TypingTrainerSettings,
    #[serde(default)]
    pub(crate) typing_trainer_history: Vec<TypingTrainerRunRecord>,
}

/// A Rynk board and the host data its bridge sent when it was last selected.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RynkHostBoard {
    pub(crate) identity: crate::device::DeviceIdentity,
    #[serde(default)]
    pub(crate) time: bool,
    #[serde(default)]
    pub(crate) volume: bool,
    #[serde(default)]
    pub(crate) layout: bool,
    #[serde(default)]
    pub(crate) media: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub(crate) enum CloseToTrayBehavior {
    #[default]
    Ask,
    Close,
    Tray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StickyLayoutVisibilityMode {
    LayoutAndPresses,
    PressedOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StandbyBackgroundScale {
    Fit,
    #[default]
    Fill,
    Stretch,
}

impl Default for StickyLayoutVisibilityMode {
    fn default() -> Self {
        Self::LayoutAndPresses
    }
}

pub(crate) fn default_show_shifted_number_symbols() -> bool {
    true
}

pub(crate) fn default_layer_hover_preview() -> bool {
    true
}

pub(crate) fn default_encoder_hover_enlarge() -> bool {
    true
}

pub(crate) fn default_show_made_by_signature() -> bool {
    true
}

pub(crate) fn default_sticky_layout_always_on_top() -> bool {
    true
}

pub(crate) fn default_sticky_layout_opacity() -> f32 {
    1.0
}

pub(crate) fn default_app_accent_color() -> AppAccentColor {
    AppAccentColor::Rose
}

pub(crate) fn default_ui_scale() -> f32 {
    1.0
}

pub(crate) fn default_layout_sync_enabled() -> bool {
    true
}

pub(crate) fn clamp_ui_scale(scale: f32) -> f32 {
    let scale = if scale.is_finite() {
        scale
    } else {
        default_ui_scale()
    };
    (scale / UI_SCALE_STEP)
        .round()
        .mul_add(UI_SCALE_STEP, 0.0)
        .clamp(UI_SCALE_MIN, UI_SCALE_MAX)
}

fn default_guided_settings_enabled() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            guided_settings_enabled: default_guided_settings_enabled(),
            reduce_guided_motion: false,
            layout_element_visibility: std::collections::BTreeMap::new(),
            phenom_display_views: Default::default(),
            migrated_fixed_encoder_visibility: std::collections::BTreeSet::new(),
            application_layouts: std::collections::BTreeMap::new(),
            sm62_host_rules: std::collections::BTreeMap::new(),
            last_application_layout_device_key: None,
            application_layout_bindings: Default::default(),
            last_application_layout_device_name: None,
            minimize_to_tray_on_close: false,
            close_to_tray_behavior: CloseToTrayBehavior::Ask,
            launch_at_startup: false,
            launch_minimized: false,
            preferred_startup_device: None,
            app_update_notifications: false,
            firmware_update_notifications: false,
            show_shifted_number_symbols: default_show_shifted_number_symbols(),
            layer_hover_preview: default_layer_hover_preview(),
            middle_click_assigns_transparent: false,
            sticky_layout_window: false,
            sticky_layout_always_on_top: default_sticky_layout_always_on_top(),
            sticky_layout_opacity: default_sticky_layout_opacity(),
            sticky_layout_visibility_mode: StickyLayoutVisibilityMode::default(),
            sticky_layout_dark_mode: false,
            sticky_layout_window_size: None,
            window_size: None,
            theme_preference: egui::ThemePreference::System,
            language: crate::i18n::default_language(),
            encoder_hover_enlarge: default_encoder_hover_enlarge(),
            show_made_by_signature: default_show_made_by_signature(),
            key_legend_layout: KeyLegendLayout::default(),
            layout_image_export: LayoutImageExportState::default(),
            standby_background_scale: StandbyBackgroundScale::default(),
            standby_background_source_path: None,
            saved_pictograms: Vec::new(),
            accent_color: default_app_accent_color(),
            ui_scale: default_ui_scale(),
            diagnostics_enabled: false,
            onboarding_tour_seen_version: 0,
            feature_tutorials_seen: Some(0),
            text_expander_enabled: false,
            text_expander_app_blacklist: String::new(),
            text_expander_rule_files: Vec::new(),
            text_expansion_rules: Vec::new(),
            layout_sync_enabled: default_layout_sync_enabled(),
            rynk_host_boards: Vec::new(),
            typing_trainer: TypingTrainerSettings::default(),
            typing_trainer_history: Vec::new(),
        }
    }
}

#[cfg(test)]
mod app_settings_tests {
    use super::*;

    #[test]
    fn tap_dance_keycap_keeps_slot_label_and_tooltip_keeps_custom_name() {
        let names = &["t1".to_owned()];
        assert_eq!(
            keycode_label_with_macro_names(0x5700, &[], &[], &[], names, KeyLegendLayout::English),
            "TD0"
        );
        assert_eq!(
            keycode_tooltip_with_macro_names(0x5700, &[], &[], &[], &[], names),
            "t1 — tap dance 0"
        );
        assert_eq!(
            keycode_label_with_macro_names(0x5700, &[], &[], &[], &[], KeyLegendLayout::English),
            "TD0"
        );
    }

    #[test]
    fn guided_settings_defaults_on_and_preserves_a_saved_opt_out() {
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(old.guided_settings_enabled);
        assert!(AppSettings::default().guided_settings_enabled);
        let off: AppSettings = serde_json::from_str(r#"{"guided_settings_enabled":false}"#).unwrap();
        let saved = serde_json::to_string(&off).unwrap();
        let restored: AppSettings = serde_json::from_str(&saved).unwrap();
        assert!(!restored.guided_settings_enabled);
    }

    #[test]
    fn app_settings_default_theme_follows_system() {
        assert_eq!(AppSettings::default().theme_preference, egui::ThemePreference::System);
    }

    #[test]
    fn app_settings_preserves_legacy_theme_choices() {
        for (old_value, preference) in [
            (true, egui::ThemePreference::Dark),
            (false, egui::ThemePreference::Light),
        ] {
            let settings: AppSettings =
                serde_json::from_value(serde_json::json!({"dark_mode": old_value})).unwrap();
            assert_eq!(settings.theme_preference, preference);
            let saved = serde_json::to_value(settings).unwrap();
            assert!(saved.get("dark_mode").is_none());
            let restored: AppSettings = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.theme_preference, preference);
        }
    }

    #[test]
    fn app_settings_deserializes_legacy_settings_without_dark_mode() {
        let settings: AppSettings = serde_json::from_str(r#"{"language":"english"}"#).unwrap();

        assert_eq!(settings.theme_preference, egui::ThemePreference::System);
        assert!(!settings.launch_minimized);
        assert!(!settings.middle_click_assigns_transparent);
        assert_eq!(
            settings.standby_background_scale,
            StandbyBackgroundScale::Fill
        );
    }

    #[test]
    fn standby_background_fill_is_the_default() {
        assert_eq!(
            AppSettings::default().standby_background_scale,
            StandbyBackgroundScale::Fill
        );
    }

    #[test]
    fn app_settings_no_longer_embed_symbol_training_stats() {
        let json = serde_json::to_value(AppSettings::default()).unwrap();

        assert!(json.get("typing_trainer_symbol_stats").is_none());
    }
}

pub(crate) fn keycode_label_with_macro_names(
    value: u16,
    custom: &[crate::keyboard::CustomKeycode],
    layer_names: &[String],
    macro_names: &[String],
    _tap_dance_names: &[String],
    key_legend_layout: KeyLegendLayout,
) -> String {
    if (0x7700..=0x77FF).contains(&value) {
        let idx = (value - 0x7700) as usize;
        if let Some(name) = macro_custom_name(macro_names, idx) {
            return format!("M{}\n{}", idx, name);
        }
        return format!("M{}", idx);
    }
    if (0x5700..=0x57FF).contains(&value) {
        let idx = (value - 0x5700) as usize;
        // Keep the slot identifier on the keycap; the custom name belongs in
        // the tooltip and editor, not on the macropad preview.
        return format!("TD{}", idx);
    }
    keycode_label_with_names_and_layout(value, custom, layer_names, key_legend_layout)
}

pub(crate) fn keycode_tooltip_with_macro_names(
    value: u16,
    custom: &[crate::keyboard::CustomKeycode],
    layer_names: &[String],
    macro_names: &[String],
    macro_descriptions: &[String],
    tap_dance_names: &[String],
) -> String {
    use crate::action_description::{append_note, ActionSlot};
    if let Some(slot) = ActionSlot::from_resource_keycode(value) {
        let names = match slot {
            ActionSlot::Macro(_) => macro_names,
            _ => tap_dance_names,
        };
        let mut tip = slot.resource_title(names.get(slot.index()).map_or("", String::as_str));
        if matches!(slot, ActionSlot::Macro(_)) {
            if let Some(description) = macro_descriptions.get(slot.index()) {
                append_note(&mut tip, None, description);
            }
        }
        return tip;
    }
    keycode_tooltip(value, custom, layer_names)
}

pub(crate) fn key_binding_label_with_macro_names(
    binding: crate::keyboard::KeyBinding,
    custom: &[crate::keyboard::CustomKeycode],
    layer_names: &[String],
    macro_names: &[String],
    tap_dance_names: &[String],
    key_legend_layout: KeyLegendLayout,
) -> String {
    match binding {
        crate::keyboard::KeyBinding::Vial(value) => keycode_label_with_macro_names(
            value,
            custom,
            layer_names,
            macro_names,
            tap_dance_names,
            key_legend_layout,
        ),
        crate::keyboard::KeyBinding::VialTapHold { tap, hold, profile } => format!(
            "Vial TapHold {tap:?} / {hold:?} (profile {}: {:#x})",
            profile.index, profile.raw
        ),
        crate::keyboard::KeyBinding::Rmk(action) => {
            if let Some(label) = crate::universal_symbols::label(action) {
                return label;
            }
            if let Some(parts) = crate::rmk_native::rmk_mod_tap_parts(action) {
                let hold = crate::keycode::mod_tap_hold_label(
                    &crate::keycode::modifier_label_from_bits(parts.hold_modifier_bits() as u16),
                );
                let tap = keycode_label_with_names_and_layout(
                    parts.tap_value(),
                    custom,
                    layer_names,
                    key_legend_layout,
                );
                return format!("{hold}\n{tap}");
            }
            if let Some((tap, base)) = crate::rmk_native::rmk_macro_tap_hold_parts(action) {
                let hold = if base & 0xF000 == 0x4000 {
                    format!("L{}", (base >> 8) & 0x0F)
                } else {
                    crate::keycode::mod_tap_hold_label(
                        &crate::keycode::modifier_label_from_bits((base >> 8) & 0x1F),
                    )
                };
                let tap = keycode_label_with_macro_names(
                    tap,
                    custom,
                    layer_names,
                    macro_names,
                    tap_dance_names,
                    key_legend_layout,
                );
                return format!("{hold}\n{tap}");
            }
            "RMK\nAction".to_owned()
        }
        crate::keyboard::KeyBinding::Rynk(action) => {
            match crate::rynk::native_v1::v1_label_action(action) {
                Some(action) => key_binding_label_with_macro_names(
                    action.into(),
                    custom,
                    layer_names,
                    macro_names,
                    tap_dance_names,
                    key_legend_layout,
                ),
                None => crate::rynk::native_v1::fallback_label(action),
            }
        }
    }
}

/// Characters a key binding types in the given input layout: the direct output
/// and the Shift output, when the binding produces one.
///
/// Mirrors [`key_binding_label_with_macro_names`] in how it decodes a binding,
/// so both firmware protocols and RMK-native actions are handled in one place.
pub(crate) fn key_binding_printable_output(
    binding: crate::keyboard::KeyBinding,
    key_output_layout: crate::keycode::KeyOutputLayout,
) -> Option<(char, Option<char>)> {
    match binding {
        crate::keyboard::KeyBinding::Vial(value) => {
            crate::keycode::printable_output(value, key_output_layout)
        }
        crate::keyboard::KeyBinding::VialTapHold { tap, .. } => {
            rmk_action_printable_output(rmk_types::action::KeyAction::Tap(tap), key_output_layout)
        }
        crate::keyboard::KeyBinding::Rmk(action) => {
            if let Some(parts) = crate::rmk_native::rmk_mod_tap_parts(action) {
                return crate::keycode::printable_output(parts.tap_value(), key_output_layout);
            }
            rmk_action_printable_output(action, key_output_layout)
        }
        crate::keyboard::KeyBinding::Rynk(action) => {
            crate::rynk::native_v1::v1_label_action(action)
                .and_then(|action| key_binding_printable_output(action.into(), key_output_layout))
        }
    }
}

/// Decodes RMK key actions by what they type when tapped: Universal Symbols,
/// a key press, or a key press with modifiers held.
fn rmk_action_printable_output(
    action: rmk_types::action::KeyAction,
    key_output_layout: crate::keycode::KeyOutputLayout,
) -> Option<(char, Option<char>)> {
    use rmk_types::action::{Action, KeyAction};
    use rmk_types::keycode::KeyCode;

    let tap = match action {
        KeyAction::Single(action) | KeyAction::Tap(action) => action,
        KeyAction::TapHold(tap, _, _) => tap,
        _ => return None,
    };
    match tap {
        Action::User(_) => {
            crate::universal_symbols::printable_output(KeyAction::Single(tap), key_output_layout)
        }
        Action::Key(KeyCode::Hid(key)) => {
            crate::keycode::printable_output(key as u16, key_output_layout)
        }
        Action::KeyWithModifier(key, modifiers) => {
            let modifier_bits = u16::from(modifiers.into_packed_bits()) & 0x0F;
            let keycode = (modifier_bits << 8) | key as u16;
            crate::keycode::printable_output(keycode, key_output_layout)
        }
        _ => None,
    }
}

pub(crate) fn key_binding_tooltip_with_macro_names(
    binding: crate::keyboard::KeyBinding,
    custom: &[crate::keyboard::CustomKeycode],
    layer_names: &[String],
    macro_names: &[String],
    macro_descriptions: &[String],
    tap_dance_names: &[String],
) -> String {
    match binding {
        crate::keyboard::KeyBinding::Vial(value) => keycode_tooltip_with_macro_names(
            value,
            custom,
            layer_names,
            macro_names,
            macro_descriptions,
            tap_dance_names,
        ),
        crate::keyboard::KeyBinding::VialTapHold { tap, hold, profile } => format!(
            "Vial TapHold {tap:?} / {hold:?}; packed profile {:#x}, index {}",
            profile.raw, profile.index
        ),
        crate::keyboard::KeyBinding::Rmk(action) => {
            if let Some(tooltip) = crate::universal_symbols::tooltip(action) {
                return tooltip;
            }
            if let Some(parts) = crate::rmk_native::rmk_mod_tap_parts(action) {
                let hold =
                    crate::keycode::modifier_label_from_bits(parts.hold_modifier_bits() as u16);
                let tap = keycode_label_with_names_and_layout(
                    parts.tap_value(),
                    custom,
                    layer_names,
                    KeyLegendLayout::English,
                )
                .replace('\n', " ");
                return format!(
                    "RMK Mod Tap — tap for {tap}, hold for {hold}\nRight click to change tap key\nCtrl+right-click to switch left/right side"
                );
            }
            if let Some((tap, base)) = crate::rmk_native::rmk_macro_tap_hold_parts(action) {
                let tap = keycode_tooltip_with_macro_names(
                    tap,
                    custom,
                    layer_names,
                    macro_names,
                    macro_descriptions,
                    tap_dance_names,
                );
                let hold = if base & 0xF000 == 0x4000 {
                    format!("MO({})", (base >> 8) & 0x0F)
                } else {
                    crate::keycode::modifier_label_from_bits((base >> 8) & 0x1F)
                };
                return format!(
                    "RMK Tap Hold — tap: {tap}, hold: {hold}\nRight click to change tap key"
                );
            }
            format!("Native RMK key action: {action:?}")
        }
        crate::keyboard::KeyBinding::Rynk(action) => {
            match crate::rynk::native_v1::v1_label_action(action) {
                Some(action) => key_binding_tooltip_with_macro_names(
                    action.into(),
                    custom,
                    layer_names,
                    macro_names,
                    macro_descriptions,
                    tap_dance_names,
                ),
                None => format!("Native RMK key action: {action:?}"),
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;

#[derive(Debug, Clone, Default)]
pub(crate) struct VialFeatureSupport {
    /// A positive protocol identity. Missing legacy evidence stays Unknown.
    pub(crate) action_firmware: crate::action_support::FirmwareFamily,
    pub(crate) action_evidence: crate::firmware_action_evidence::FirmwareActionEvidence,
    pub(crate) universal_macros: bool,
    pub(crate) caps_word: bool,
    pub(crate) layer_lock: bool,
    pub(crate) persistent_default_layer: bool,
    pub(crate) repeat_key: bool,
    pub(crate) alt_repeat_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacroExtKeycodesDisabledReason {
    RmkVialMacroExtUnsupported,
}

/// How the connected device's per-half battery readings are refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BatteryRefreshMode {
    #[default]
    Legacy,
    /// The firmware maps the percentages to physical sides itself.
    RynkMapped,
    /// The firmware's role-to-side and USB-power semantics are known.
    RynkCached,
}

impl BatteryRefreshMode {
    pub(crate) fn is_view_driven(self) -> bool {
        self != Self::Legacy
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DeviceAboutInfo {
    pub(crate) manufacturer: String,
    pub(crate) product: String,
    /// Presentation only, qualified by the connected board definition.
    /// Never replaces the bus product string or name-based storage keys.
    pub(crate) definition_product_name: Option<&'static str>,
    pub(crate) vendor_id: u16,
    pub(crate) product_id: u16,
    pub(crate) path: String,
    pub(crate) firmware_version: Option<String>,
    pub(crate) supports_application_layouts: bool,
    pub(crate) application_layout_geometry: Option<crate::application_layouts::ApplicationLayoutGeometry>,
    // Connection-local only; never a persisted editor/runtime authority grant.
    pub(crate) application_layout_probe_failed: bool,
    pub(crate) firmware_update_target: Option<FirmwareReleaseTarget>,
    pub(crate) supports_battery_halves: bool,
    pub(crate) battery_refresh_mode: BatteryRefreshMode,
    pub(crate) battery_halves: Option<crate::hid::BatteryHalves>,
    pub(crate) via_protocol: u16,
    pub(crate) vial_protocol: u32,
    pub(crate) keyboard_id: u64,
    pub(crate) macro_entries: usize,
    pub(crate) macro_memory_bytes: Option<u16>,
    pub(crate) supports_macro_delays: bool,
    pub(crate) supports_macro_ext_keycodes: bool,
    pub(crate) macro_ext_keycodes_disabled_reason: Option<MacroExtKeycodesDisabledReason>,
    pub(crate) tap_dance_entries: usize,
    pub(crate) combo_entries: usize,
    pub(crate) key_override_entries: usize,
    pub(crate) alt_repeat_entries: usize,
    pub(crate) caps_word: bool,
    pub(crate) layer_lock: bool,
    pub(crate) qmk_settings: bool,
    /// What a Rynk board told about itself; `None` over Vial.
    pub(crate) rynk: Option<RynkAboutInfo>,
}

/// A Rynk board's `GetErgohavenInfo` as About Device shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RynkAboutInfo {
    /// The firmware's Ergohaven revision of the Rynk table.
    pub(crate) revision: u16,
    /// `ErgohavenInfo::caps` bits.
    pub(crate) caps: u32,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DeferredLoadSection {
    Macros,
    Combos,
    TapDance,
    KeyOverrides,
    AltRepeat,
    BehaviorSettings,
    Modules,
    Touchpad,
    Bluetooth,
    LayerLeds,
    Rgb,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeferredFullLayoutAction {
    ImportEntlayout,
    ExportEntlayout,
    OpenImageExport,
}

#[cfg(not(target_arch = "wasm32"))]
impl DeferredLoadSection {
    pub(crate) const ALL: [Self; 11] = [
        Self::Macros,
        Self::Combos,
        Self::TapDance,
        Self::KeyOverrides,
        Self::AltRepeat,
        Self::BehaviorSettings,
        Self::Modules,
        Self::Touchpad,
        Self::Bluetooth,
        Self::LayerLeds,
        Self::Rgb,
    ];
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum DeferredLoadStatus {
    #[default]
    NotLoaded,
    Loading,
    Loaded,
    NotNeeded,
    Failed(String),
}

#[cfg(not(target_arch = "wasm32"))]
impl DeferredLoadStatus {
    pub(crate) fn ready(&self) -> bool {
        matches!(self, Self::Loaded | Self::NotNeeded)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundLayerStep {
    Keymap { local_offset: usize },
    NativeActions,
    Encoder { encoder_index: usize },
    FirmwareName,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundLayerStepResult {
    Keymap {
        local_offset: usize,
        keycodes: Vec<u16>,
    },
    NativeActions(Vec<crate::rmk_native::RmkNativeActionAt>),
    Encoder {
        encoder_index: usize,
        keycodes: (u16, u16),
    },
    FirmwareName(Option<String>),
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct BackgroundLayerData {
    pub(crate) layer: usize,
    pub(crate) keymap: Vec<u16>,
    pub(crate) native_actions: Vec<crate::rmk_native::RmkNativeActionAt>,
    pub(crate) encoders: Vec<(u16, u16)>,
    pub(crate) firmware_name: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Default)]
struct BackgroundLayerProgress {
    layer: usize,
    keymap: Vec<u16>,
    native_actions: Vec<crate::rmk_native::RmkNativeActionAt>,
    native_actions_attempted: bool,
    encoders: Vec<(u16, u16)>,
    firmware_name: Option<String>,
    firmware_name_attempted: bool,
}

/// Immutable metadata needed to finish a staged Bluetooth load through the
/// existing serialized HID owner. Mutable device values deliberately live in
/// EntropyApp, not in this context.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub(crate) struct DeferredDeviceLoadContext {
    pub(crate) json: std::sync::Arc<serde_json::Value>,
    pub(crate) supported_qmk_settings: std::sync::Arc<Vec<u16>>,
    pub(crate) definition_fingerprint: u64,
    pub(crate) layer_count: usize,
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) encoder_count: usize,
    pub(crate) macro_count: u8,
    pub(crate) macro_memory_bytes: Option<u16>,
    pub(crate) tap_dance_count: u8,
    pub(crate) combo_count: u8,
    pub(crate) key_override_count: u8,
    pub(crate) alt_repeat_count: u8,
    pub(crate) modules_supported: bool,
    pub(crate) touchpad_supported: bool,
    pub(crate) bluetooth_supported: bool,
    pub(crate) layer_leds_supported: bool,
    pub(crate) rgb_supported: bool,
    pub(crate) lighting_mode: Option<String>,
    pub(crate) supports_rmk_native_key_actions: bool,
    pub(crate) supports_universal_numero: bool,
    pub(crate) supports_universal_symbols: bool,
    pub(crate) supports_universal_russian_letters: bool,
    pub(crate) supports_extended_russian_letters: bool,
    pub(crate) supports_rmk_native_combo_output: bool,
    pub(crate) supports_rmk_native_tap_dance_actions: bool,
    pub(crate) supports_rmk_combo_layers: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl DeferredDeviceLoadContext {
    pub(crate) fn supports_section(&self, section: DeferredLoadSection) -> bool {
        match section {
            DeferredLoadSection::Macros => self.macro_count > 0,
            DeferredLoadSection::Combos => self.combo_count > 0,
            DeferredLoadSection::TapDance => self.tap_dance_count > 0,
            DeferredLoadSection::KeyOverrides => self.key_override_count > 0,
            DeferredLoadSection::AltRepeat => self.alt_repeat_count > 0,
            DeferredLoadSection::BehaviorSettings => self
                .supported_qmk_settings
                .iter()
                .any(|qsid| matches!(*qsid, 1..=7 | 9..=27)),
            DeferredLoadSection::Modules => self.modules_supported,
            DeferredLoadSection::Touchpad => self.touchpad_supported,
            DeferredLoadSection::Bluetooth => self.bluetooth_supported,
            DeferredLoadSection::LayerLeds => self.layer_leds_supported,
            DeferredLoadSection::Rgb => self.rgb_supported,
        }
    }

    fn compatible_with(&self, other: &Self) -> bool {
        self.definition_fingerprint == other.definition_fingerprint
            && self.layer_count == other.layer_count
            && self.rows == other.rows
            && self.cols == other.cols
            && self.encoder_count == other.encoder_count
            && self.macro_count == other.macro_count
            && self.macro_memory_bytes == other.macro_memory_bytes
            && self.tap_dance_count == other.tap_dance_count
            && self.combo_count == other.combo_count
            && self.key_override_count == other.key_override_count
            && self.alt_repeat_count == other.alt_repeat_count
            && self.supported_qmk_settings == other.supported_qmk_settings
            && self.modules_supported == other.modules_supported
            && self.touchpad_supported == other.touchpad_supported
            && self.bluetooth_supported == other.bluetooth_supported
            && self.layer_leds_supported == other.layer_leds_supported
            && self.rgb_supported == other.rgb_supported
            && self.lighting_mode == other.lighting_mode
            && self.supports_rmk_native_key_actions == other.supports_rmk_native_key_actions
            && self.supports_universal_numero == other.supports_universal_numero
            && self.supports_universal_symbols == other.supports_universal_symbols
            && self.supports_universal_russian_letters == other.supports_universal_russian_letters
            && self.supports_extended_russian_letters == other.supports_extended_russian_letters
            && self.supports_rmk_native_combo_output == other.supports_rmk_native_combo_output
            && self.supports_rmk_native_tap_dance_actions
                == other.supports_rmk_native_tap_dance_actions
            && self.supports_rmk_combo_layers == other.supports_rmk_combo_layers
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Default)]
pub(crate) struct DeferredDeviceLoadState {
    pub(crate) context: Option<std::sync::Arc<DeferredDeviceLoadContext>>,
    section_statuses: std::collections::BTreeMap<DeferredLoadSection, DeferredLoadStatus>,
    layer_statuses: Vec<DeferredLoadStatus>,
    // Failed full imports may have mutated firmware while preserving host drafts.
    unconfirmed_import_sections: std::collections::BTreeSet<DeferredLoadSection>,
    unconfirmed_import_layers: std::collections::BTreeSet<usize>,
    background_layer_progress: Option<BackgroundLayerProgress>,
    background_layer_resume_at: Option<std::time::Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
const BACKGROUND_LAYER_INITIAL_IDLE: std::time::Duration = std::time::Duration::from_millis(750);
#[cfg(not(target_arch = "wasm32"))]
const BACKGROUND_LAYER_BETWEEN_REQUESTS: std::time::Duration = std::time::Duration::from_millis(80);
#[cfg(not(target_arch = "wasm32"))]
const BACKGROUND_LAYER_AFTER_USER_INPUT: std::time::Duration =
    std::time::Duration::from_millis(600);

#[cfg(not(target_arch = "wasm32"))]
impl DeferredDeviceLoadState {
    pub(crate) fn staged(context: DeferredDeviceLoadContext) -> Self {
        let context = std::sync::Arc::new(context);
        let section_statuses = DeferredLoadSection::ALL
            .into_iter()
            .map(|section| {
                let status = if context.supports_section(section) {
                    DeferredLoadStatus::NotLoaded
                } else {
                    DeferredLoadStatus::NotNeeded
                };
                (section, status)
            })
            .collect();
        let mut layer_statuses = vec![DeferredLoadStatus::NotLoaded; context.layer_count.max(1)];
        layer_statuses[0] = DeferredLoadStatus::Loaded;
        Self {
            context: Some(context),
            section_statuses,
            layer_statuses,
            unconfirmed_import_sections: Default::default(),
            unconfirmed_import_layers: Default::default(),
            background_layer_progress: None,
            background_layer_resume_at: Some(
                std::time::Instant::now() + BACKGROUND_LAYER_INITIAL_IDLE,
            ),
        }
    }

    pub(crate) fn complete(layer_count: usize) -> Self {
        Self {
            context: None,
            section_statuses: DeferredLoadSection::ALL
                .into_iter()
                .map(|section| (section, DeferredLoadStatus::Loaded))
                .collect(),
            layer_statuses: vec![DeferredLoadStatus::Loaded; layer_count.max(1)],
            unconfirmed_import_sections: Default::default(),
            unconfirmed_import_layers: Default::default(),
            background_layer_progress: None,
            background_layer_resume_at: None,
        }
    }

    pub(crate) fn is_staged(&self) -> bool {
        self.context.is_some()
    }

    pub(crate) fn section_status(&self, section: DeferredLoadSection) -> DeferredLoadStatus {
        self.section_statuses
            .get(&section)
            .cloned()
            .unwrap_or(DeferredLoadStatus::Loaded)
    }

    pub(crate) fn set_section_status(
        &mut self,
        section: DeferredLoadSection,
        status: DeferredLoadStatus,
    ) {
        if matches!(status, DeferredLoadStatus::Loaded) {
            self.unconfirmed_import_sections.remove(&section);
        }
        self.section_statuses.insert(section, status);
    }

    pub(crate) fn mark_import_section_unconfirmed(&mut self, section: DeferredLoadSection) {
        self.unconfirmed_import_sections.insert(section);
        self.set_section_status(section, DeferredLoadStatus::NotLoaded);
    }

    pub(crate) fn import_section_unconfirmed(&self, section: DeferredLoadSection) -> bool {
        self.unconfirmed_import_sections.contains(&section)
    }

    pub(crate) fn mark_import_layer_unconfirmed(&mut self, layer: usize) {
        self.unconfirmed_import_layers.insert(layer);
        if self.layer_statuses.len() <= layer {
            self.layer_statuses.resize(layer + 1, DeferredLoadStatus::Loaded);
        }
        self.set_layer_status(layer, DeferredLoadStatus::NotLoaded);
    }

    pub(crate) fn import_layer_unconfirmed(&self, layer: usize) -> bool {
        self.unconfirmed_import_layers.contains(&layer)
    }

    pub(crate) fn has_unconfirmed_import_data(&self) -> bool {
        !self.unconfirmed_import_sections.is_empty() || !self.unconfirmed_import_layers.is_empty()
    }

    pub(crate) fn confirm_import_publication(&mut self) {
        // Eager USB loads have no deferred context to repair invalidated caches.
        // Only the fully verified, locally applied import may restore readiness.
        // Staged loads intentionally reread these caches through their scheduler.
        if !self.is_staged() {
            for section in &self.unconfirmed_import_sections {
                self.section_statuses.insert(*section, DeferredLoadStatus::Loaded);
            }
            for layer in &self.unconfirmed_import_layers {
                if let Some(status) = self.layer_statuses.get_mut(*layer) {
                    *status = DeferredLoadStatus::Loaded;
                }
            }
        }
        self.unconfirmed_import_sections.clear();
        self.unconfirmed_import_layers.clear();
    }

    pub(crate) fn section_supported(&self, section: DeferredLoadSection) -> bool {
        self.context
            .as_ref()
            .map(|context| context.supports_section(section))
            .unwrap_or(false)
    }

    pub(crate) fn layer_status(&self, layer: usize) -> DeferredLoadStatus {
        self.layer_statuses
            .get(layer)
            .cloned()
            .unwrap_or(DeferredLoadStatus::Loaded)
    }

    pub(crate) fn set_layer_status(&mut self, layer: usize, status: DeferredLoadStatus) {
        if matches!(status, DeferredLoadStatus::Loaded) {
            self.unconfirmed_import_layers.remove(&layer);
        }
        if !matches!(&status, DeferredLoadStatus::NotLoaded)
            && self
                .background_layer_progress
                .as_ref()
                .is_some_and(|progress| progress.layer == layer)
        {
            self.background_layer_progress = None;
        }
        if let Some(current) = self.layer_statuses.get_mut(layer) {
            *current = status;
        }
    }

    pub(crate) fn next_unloaded_layer(&self) -> Option<usize> {
        self.layer_statuses
            .iter()
            .position(|status| matches!(status, DeferredLoadStatus::NotLoaded))
    }

    pub(crate) fn first_incomplete_layer(&self) -> Option<(usize, DeferredLoadStatus)> {
        self.layer_statuses
            .iter()
            .enumerate()
            .find(|(_, status)| !status.ready())
            .map(|(layer, status)| (layer, status.clone()))
    }

    pub(crate) fn all_layers_ready(&self) -> bool {
        self.layer_statuses.iter().all(DeferredLoadStatus::ready)
    }

    pub(crate) fn background_layer_resume_delay(&self) -> Option<std::time::Duration> {
        self.background_layer_resume_at
            .and_then(|resume_at| resume_at.checked_duration_since(std::time::Instant::now()))
    }

    #[cfg(test)]
    pub(crate) fn allow_background_layer_now_for_test(&mut self) {
        self.background_layer_resume_at = None;
    }

    pub(crate) fn mark_background_layer_finished(&mut self) {
        self.defer_background_for(BACKGROUND_LAYER_BETWEEN_REQUESTS);
    }

    pub(crate) fn defer_background_for_user_input(&mut self) {
        self.defer_background_for(BACKGROUND_LAYER_AFTER_USER_INPUT);
    }

    fn defer_background_for(&mut self, duration: std::time::Duration) {
        let resume_at = std::time::Instant::now() + duration;
        self.background_layer_resume_at = Some(
            self.background_layer_resume_at
                .map(|current| current.max(resume_at))
                .unwrap_or(resume_at),
        );
    }

    pub(crate) fn next_background_layer_step(&self) -> Option<(usize, BackgroundLayerStep)> {
        let context = self.context.as_ref()?;
        let progress = self.background_layer_progress.as_ref().filter(|progress| {
            matches!(
                self.layer_status(progress.layer),
                DeferredLoadStatus::NotLoaded
            )
        });
        let layer = progress
            .map(|progress| progress.layer)
            .or_else(|| self.next_unloaded_layer())?;
        let loaded_keycodes = progress.map(|progress| progress.keymap.len()).unwrap_or(0);
        let layer_keycodes = context.rows.checked_mul(context.cols)?;
        if loaded_keycodes < layer_keycodes {
            return Some((
                layer,
                BackgroundLayerStep::Keymap {
                    local_offset: loaded_keycodes * 2,
                },
            ));
        }

        if context.supports_rmk_native_key_actions
            && !progress
                .map(|progress| progress.native_actions_attempted)
                .unwrap_or(false)
        {
            return Some((layer, BackgroundLayerStep::NativeActions));
        }

        let loaded_encoders = progress
            .map(|progress| progress.encoders.len())
            .unwrap_or(0);
        if loaded_encoders < context.encoder_count {
            return Some((
                layer,
                BackgroundLayerStep::Encoder {
                    encoder_index: loaded_encoders,
                },
            ));
        }

        let qsid = u16::try_from(layer).ok()?.checked_add(200)?;
        let needs_firmware_name = context.supported_qmk_settings.contains(&qsid);
        if needs_firmware_name
            && !progress
                .map(|progress| progress.firmware_name_attempted)
                .unwrap_or(false)
        {
            return Some((layer, BackgroundLayerStep::FirmwareName));
        }

        None
    }

    pub(crate) fn record_background_layer_step(
        &mut self,
        layer: usize,
        result: BackgroundLayerStepResult,
    ) -> Result<Option<BackgroundLayerData>, String> {
        let context = self
            .context
            .clone()
            .ok_or_else(|| "background layer result arrived outside a staged load".to_owned())?;
        if !matches!(self.layer_status(layer), DeferredLoadStatus::NotLoaded) {
            return Err(format!(
                "background layer {layer} result arrived while the layer was not pending"
            ));
        }
        let layer_keycodes = context
            .rows
            .checked_mul(context.cols)
            .ok_or_else(|| "background layer dimensions overflow".to_owned())?;
        let progress =
            self.background_layer_progress
                .get_or_insert_with(|| BackgroundLayerProgress {
                    layer,
                    ..Default::default()
                });
        if progress.layer != layer {
            return Err(format!(
                "background layer {layer} result interrupted layer {}",
                progress.layer
            ));
        }

        match result {
            BackgroundLayerStepResult::Keymap {
                local_offset,
                keycodes,
            } => {
                let expected_offset = progress.keymap.len() * 2;
                if local_offset != expected_offset
                    || keycodes.is_empty()
                    || progress.keymap.len() + keycodes.len() > layer_keycodes
                {
                    return Err(format!(
                        "invalid background keymap chunk for layer {layer}: offset={local_offset}, expected={expected_offset}, keycodes={}",
                        keycodes.len()
                    ));
                }
                progress.keymap.extend(keycodes);
            }
            BackgroundLayerStepResult::NativeActions(actions) => {
                if progress.keymap.len() != layer_keycodes
                    || progress.native_actions_attempted
                    || !context.supports_rmk_native_key_actions
                {
                    return Err(format!(
                        "unexpected native key-action step for layer {layer}"
                    ));
                }
                progress.native_actions = actions;
                progress.native_actions_attempted = true;
            }
            BackgroundLayerStepResult::Encoder {
                encoder_index,
                keycodes,
            } => {
                if progress.keymap.len() != layer_keycodes
                    || encoder_index != progress.encoders.len()
                    || encoder_index >= context.encoder_count
                {
                    return Err(format!(
                        "invalid background encoder step for layer {layer}: encoder={encoder_index}"
                    ));
                }
                progress.encoders.push(keycodes);
            }
            BackgroundLayerStepResult::FirmwareName(firmware_name) => {
                let qsid = u16::try_from(layer)
                    .ok()
                    .and_then(|layer| layer.checked_add(200));
                if progress.keymap.len() != layer_keycodes
                    || progress.encoders.len() != context.encoder_count
                    || !qsid.is_some_and(|qsid| context.supported_qmk_settings.contains(&qsid))
                {
                    return Err(format!(
                        "unexpected background layer-name step for layer {layer}"
                    ));
                }
                progress.firmware_name = firmware_name;
                progress.firmware_name_attempted = true;
            }
        }

        let qsid = u16::try_from(layer)
            .ok()
            .and_then(|layer| layer.checked_add(200));
        let firmware_name_ready = !qsid
            .is_some_and(|qsid| context.supported_qmk_settings.contains(&qsid))
            || progress.firmware_name_attempted;
        let native_actions_ready =
            !context.supports_rmk_native_key_actions || progress.native_actions_attempted;
        let complete = progress.keymap.len() == layer_keycodes
            && native_actions_ready
            && progress.encoders.len() == context.encoder_count
            && firmware_name_ready;
        if !complete {
            return Ok(None);
        }

        let progress = self
            .background_layer_progress
            .take()
            .expect("completed background layer progress exists");
        Ok(Some(BackgroundLayerData {
            layer,
            keymap: progress.keymap,
            native_actions: progress.native_actions,
            encoders: progress.encoders,
            firmware_name: progress.firmware_name,
        }))
    }

    pub(crate) fn clear_background_layer_progress(&mut self, layer: usize) {
        if self
            .background_layer_progress
            .as_ref()
            .is_some_and(|progress| progress.layer == layer)
        {
            self.background_layer_progress = None;
        }
    }

    pub(crate) fn merge_loaded_from(&mut self, previous: &Self) {
        let compatible = self
            .context
            .as_ref()
            .zip(previous.context.as_ref())
            .map(|(current, previous)| current.compatible_with(previous))
            .unwrap_or(false);
        if !compatible {
            return;
        }

        for section in DeferredLoadSection::ALL {
            if matches!(previous.section_status(section), DeferredLoadStatus::Loaded)
                && self.section_supported(section)
            {
                self.set_section_status(section, DeferredLoadStatus::Loaded);
            }
        }
        for layer in 0..self.layer_statuses.len() {
            if matches!(previous.layer_status(layer), DeferredLoadStatus::Loaded) {
                self.set_layer_status(layer, DeferredLoadStatus::Loaded);
            }
        }
    }
}

/// Result sent back from the background connect thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct ConnectResult {
    pub(crate) device_name: String,
    /// Stable Vial keyboard definition id used for per-keyboard local settings.
    pub(crate) keyboard_id: u64,
    /// Lock state and physical unlock keys reported by Vial during connect.
    pub(crate) vial_unlock_status: Option<(bool, Vec<(u8, u8)>)>,
    /// Open HID connection used during loading; kept for live writes just like vial-gui.
    pub(crate) hid_device: Option<crate::device_session::DeviceSession>,
    pub(crate) layout: KeyboardLayout,
    pub(crate) layer_count: usize,
    /// Device/protocol summary shown by the About Device page.
    pub(crate) about_info: DeviceAboutInfo,
    /// Macro bytecode entries read from device
    pub(crate) macro_texts: Vec<Vec<u8>>,
    /// Vial protocol >= 5 supports 2-byte keycodes in macros.
    pub(crate) supports_macro_ext_keycodes: bool,
    /// Firmware exposes the lossless RMK KeyAction Get/Set extension.
    pub(crate) supports_rmk_native_key_actions: bool,
    /// Firmware implements native EN/RU Universal Symbols actions.
    pub(crate) supports_universal_numero: bool,
    pub(crate) supports_universal_symbols: bool,
    /// Firmware implements native Russian-letter Universal Symbols actions.
    pub(crate) supports_universal_russian_letters: bool,
    pub(crate) supports_extended_russian_letters: bool,
    /// Firmware accepts native RMK actions as Combo outputs.
    pub(crate) supports_rmk_native_combo_output: bool,
    /// Firmware accepts native RMK actions in Tap Dance fields.
    pub(crate) supports_rmk_native_tap_dance_actions: bool,
    /// QMK Magic actions accepted by this target; bit index is keycode - 0x7000.
    pub(crate) magic_keycodes: u64,
    /// Firmware can restrict each Combo to one active layer.
    pub(crate) supports_rmk_combo_layers: bool,
    pub(crate) macro_ext_keycodes_disabled_reason: Option<MacroExtKeycodesDisabledReason>,
    /// Tap dance entries
    pub(crate) tap_dance_entries: Vec<crate::keycode_picker::TapDanceEntry>,
    /// Combo entries
    pub(crate) combo_entries: Vec<ComboEntry>,
    /// Global combo timeout/term from QMK settings, if supported
    pub(crate) combo_term: Option<u16>,
    /// Auto Shift flags from QMK settings, if supported
    pub(crate) auto_shift_options: AutoShiftOptionsState,
    /// Auto Shift timeout from QMK settings, if supported
    pub(crate) auto_shift_timeout: Option<u16>,
    /// Mouse Keys settings from QMK settings, if supported (qsid 9..=17)
    pub(crate) mouse_keys_settings: MouseKeysSettingsState,
    /// Ergohaven K:03 Pro touchpad settings from QMK settings, if supported
    pub(crate) touchpad_settings: TouchpadSettingsState,
    /// Bluetooth settings from RMK/Vial QMK settings, if supported
    pub(crate) bluetooth_settings: BluetoothSettingsState,
    /// Keyboard-specific module settings from QMK Settings, if supported
    pub(crate) module_settings: ModuleSettingsState,
    /// Tap-Hold settings from QMK settings, if supported
    pub(crate) tap_hold_settings: TapHoldSettingsState,
    /// Magic settings from QMK settings, if supported
    pub(crate) magic_settings: MagicSettingsState,
    /// One Shot Keys settings from QMK settings, if supported
    pub(crate) one_shot_settings: OneShotSettingsState,
    /// Grave Escape settings from QMK settings, if supported (qsid 1 bits 0..=3)
    pub(crate) grave_escape_settings: GraveEscapeSettingsState,
    /// Ergohaven LED settings from QMK settings, if supported
    pub(crate) layer_led_settings: LayerLedSettingsState,
    /// Runtime RGB settings, if supported by the current Vial/QMK lighting backend
    pub(crate) rgb_settings: RgbSettingsState,
    /// LCD accent color, if exposed by the keyboard firmware.
    pub(crate) display_settings: DisplaySettingsState,
    /// Vial layout/display option bitfield, if exposed by `layouts.labels`
    pub(crate) layout_options_value: Option<u32>,
    /// Key Override entries
    pub(crate) key_override_entries: Vec<KeyOverrideEntry>,
    /// Alt Repeat entries
    pub(crate) alt_repeat_entries: Vec<AltRepeatKeyEntry>,
    /// Feature bits reported by Vial dynamic entries.
    pub(crate) vial_features: VialFeatureSupport,
    /// Per-layer flag: true where the firmware returned a stored layer name via
    /// QSID read, so locally-saved names are only applied to the rest.
    pub(crate) layer_names_from_firmware: Vec<bool>,
    /// QMK setting ids the firmware exposes, so later layer-name writes can tell
    /// unsupported storage apart from a transport error.
    pub(crate) supported_qmk_settings: Vec<u16>,
    /// Readiness and immutable metadata for Bluetooth data loaded after the
    /// first usable layer is shown.
    pub(crate) deferred_load: DeferredDeviceLoadState,
    /// What the editor cannot show of the entries a Rynk board holds.
    pub(crate) rynk_read_losses: Vec<(
        crate::rynk::dynamic::DynamicSlot,
        u8,
        crate::rynk::dynamic::DynamicLoss,
    )>,
}

impl ConnectResult {
    /// A partially read snapshot is not a connection after its owner retires.
    pub(crate) fn require_live_transport(self) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.hid_device.as_ref().is_none_or(|hid| !hid.is_transport_available()) {
            return Err("HID transport retired or unavailable during connection setup; reconnect the device and retry".to_owned());
        }
        Ok(self)
    }
}


#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum ConnectTaskMessage {
    Progress(String),
    Done(Box<Result<ConnectResult, String>>),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub(crate) struct BluetoothReconnectState {
    pub(crate) identity: DeviceIdentity,
    pub(crate) display_name: String,
    pub(crate) retry_attempt: u8,
    pub(crate) next_attempt_at: std::time::Instant,
}

#[cfg(not(target_arch = "wasm32"))]
impl BluetoothReconnectState {
    pub(crate) fn new(identity: DeviceIdentity, display_name: String) -> Self {
        Self {
            identity,
            display_name,
            retry_attempt: 0,
            next_attempt_at: std::time::Instant::now(),
        }
    }

    pub(crate) fn schedule_retry(mut self, now: std::time::Instant) -> Self {
        let delay = bluetooth_reconnect_retry_delay(self.retry_attempt);
        self.retry_attempt = self.retry_attempt.saturating_add(1);
        self.next_attempt_at = now + delay;
        self
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bluetooth_reconnect_retry_delay(retry_attempt: u8) -> std::time::Duration {
    match retry_attempt {
        0 => std::time::Duration::from_millis(500),
        1 => std::time::Duration::from_secs(1),
        _ => std::time::Duration::from_secs(2),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum ConnectState {
    Idle,
    SelectingDevice,
    Reconnecting(BluetoothReconnectState),
    Loading {
        /// Physical endpoint snapshot, independent of the mutable selected index.
        device: Device,
        rx: mpsc::Receiver<ConnectTaskMessage>,
        started_at: std::time::Instant,
        last_progress_at: std::time::Instant,
        cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        reconnect: Option<BluetoothReconnectState>,
    },
}

/// Bound connection-thread accumulation even if a cancelled task never returns.
/// Transport helpers have their own global resource/reservation bound.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MAX_CONNECT_WORKERS: usize = 2;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct RetiringConnect {
    pub(crate) device: Device,
    pub(crate) rx: mpsc::Receiver<ConnectTaskMessage>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum DeviceScanState {
    Idle,
    Scanning {
        rx: mpsc::Receiver<Result<Vec<Device>, String>>,
        started_at: std::time::Instant,
        generation: u64,
        timeout_logged: bool,
        usb_only: bool,
    },
}

pub(crate) fn toggle_handed_modifier(value: u16) -> Option<u16> {
    match value {
        0x00E0 => Some(0x00E4),
        0x00E4 => Some(0x00E0),
        0x00E1 => Some(0x00E5),
        0x00E5 => Some(0x00E1),
        0x00E2 => Some(0x00E6),
        0x00E6 => Some(0x00E2),
        0x00E3 => Some(0x00E7),
        0x00E7 => Some(0x00E3),
        0x52A1 => Some(0x52B1),
        0x52B1 => Some(0x52A1),
        0x52A2 => Some(0x52B2),
        0x52B2 => Some(0x52A2),
        0x52A4 => Some(0x52B4),
        0x52B4 => Some(0x52A4),
        0x52A8 => Some(0x52B8),
        0x52B8 => Some(0x52A8),
        _ => {
            let base = value & 0xFF00;
            let low = value & 0x00FF;
            match base {
                0x2100 => Some(0x3100 | low),
                0x3100 => Some(0x2100 | low),
                0x2200 => Some(0x3200 | low),
                0x3200 => Some(0x2200 | low),
                0x2400 => Some(0x3400 | low),
                0x3400 => Some(0x2400 | low),
                0x2800 => Some(0x3800 | low),
                0x3800 => Some(0x2800 | low),
                _ => None,
            }
        }
    }
}

pub(crate) fn vial_layer_target(kc: u16) -> Option<usize> {
    if let Some((layer, _)) = crate::action_support::layer_mod_parts(kc) {
        Some(usize::from(layer))
    } else if (0x5200..0x5300).contains(&kc) {
        let op = (kc >> 5) & 0x7;
        // QK_ONE_SHOT_MOD also lives in the 0x52xx range (op=5), but it is a
        // modifier keycode, not a layer key. Do not preview/jump layers for OSM.
        (op != 5).then_some((kc & 0x1F) as usize)
    } else if kc & 0xF000 == 0x4000 {
        Some(((kc >> 8) & 0xF) as usize)
    } else {
        None
    }
}

pub(crate) fn vial_layer_op_target(kc: u16) -> Option<(u16, usize)> {
    if (0x5200..0x5300).contains(&kc) {
        let op = (kc >> 5) & 0x7;
        (op != 5).then_some((op, (kc & 0x1F) as usize))
    } else {
        None
    }
}

pub(crate) fn vial_layer_retarget_base(kc: u16) -> Option<u16> {
    crate::action_support::layer_builder_value(kc, 0)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ComboEntry {
    pub(crate) keys: [crate::keyboard::KeyBinding; 4],
    /// Ordered firmware triggers beyond the four editable positions.
    pub(crate) extra_keys: Vec<crate::keyboard::KeyBinding>,
    pub(crate) output: crate::keyboard::KeyBinding,
    pub(crate) layer: Option<u8>,
}

impl ComboEntry {
    pub(crate) fn from_vial(keys: [u16; 4], output: u16, layer: Option<u8>) -> Self {
        Self { keys: keys.map(Into::into), output: output.into(), layer, ..Self::default() }
    }

    pub(crate) fn trigger_bindings(&self) -> impl Iterator<Item = crate::keyboard::KeyBinding> + '_ {
        self.keys.into_iter().chain(self.extra_keys.iter().copied())
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) enum StickyLayoutTapDanceState {
    #[default]
    Idle,
    Pressed {
        entry: usize,
        pressed_at: std::time::Instant,
        tap_count: u8,
        hold_active: bool,
    },
    WaitingForSecondTap {
        entry: usize,
        released_at: std::time::Instant,
    },
}

/// Only an explicit whole-slot Clear checkpoints the description. This is
/// slot-scoped so undoing an action never rewinds newer edits in other slots.
#[derive(Clone, Debug)]
pub(crate) struct RuleMetadataUndo {
    pub(crate) slot: usize,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ComboUndoSnapshot {
    pub(crate) entries: Vec<ComboEntry>,
    pub(crate) metadata: Option<RuleMetadataUndo>,
    pub(crate) colors: Vec<u32>,
    pub(crate) term: Option<u16>,
    pub(crate) selected: usize,
    pub(crate) visible_count: usize,
}

pub(crate) fn combo_color_palette(len: usize) -> Vec<u32> {
    (0..len).map(combo_default_color).collect()
}

pub(crate) fn combo_default_color(idx: usize) -> u32 {
    COMBO_COLOR_SEED_PALETTE
        .get(idx)
        .copied()
        .unwrap_or_else(|| combo_generated_color(idx))
}

pub(crate) fn combo_color32(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    )
}

pub(crate) fn normalize_combo_colors(colors: &mut Vec<u32>, len: usize) {
    let start = colors.len();
    colors.truncate(len);
    for _ in start..len {
        colors.push(COMBO_NO_COLOR);
    }

    let palette = combo_color_palette(len);
    let mut used = Vec::new();
    for color in colors.iter_mut() {
        if *color == COMBO_NO_COLOR {
            continue;
        }
        if !used.contains(color) {
            used.push(*color);
            continue;
        }
        if let Some(replacement) = palette
            .iter()
            .copied()
            .find(|candidate| *candidate != COMBO_NO_COLOR && !used.contains(candidate))
        {
            *color = replacement;
            used.push(replacement);
        } else {
            *color = COMBO_NO_COLOR;
        }
    }
}

pub(crate) fn migrate_legacy_combo_default_colors(colors: &mut [u32]) {
    if !colors.is_empty()
        && colors
            .iter()
            .enumerate()
            .all(|(idx, color)| *color == combo_default_color(idx))
    {
        colors.fill(COMBO_NO_COLOR);
    }
}

fn combo_generated_color(idx: usize) -> u32 {
    let hue = ((idx as f32 * 0.618_034) % 1.0 + 0.96) % 1.0;
    hsl_to_rgb_u32(hue, 0.34, 0.60)
}

fn hsl_to_rgb_u32(h: f32, s: f32, l: f32) -> u32 {
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let r = hue_to_rgb(p, q, h + 1.0 / 3.0);
    let g = hue_to_rgb(p, q, h);
    let b = hue_to_rgb(p, q, h - 1.0 / 3.0);
    ((float_to_u8(r) as u32) << 16) | ((float_to_u8(g) as u32) << 8) | float_to_u8(b) as u32
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

fn float_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyOverrideOptionsState {
    pub(crate) activation_trigger_down: bool,
    pub(crate) activation_required_mod_down: bool,
    pub(crate) activation_negative_mod_up: bool,
    pub(crate) one_mod: bool,
    pub(crate) no_reregister_trigger: bool,
    pub(crate) no_unregister_on_other_key_down: bool,
    pub(crate) enabled: bool,
}

impl KeyOverrideOptionsState {
    pub(crate) fn from_bits(bits: u8) -> Self {
        Self {
            activation_trigger_down: bits & (1 << 0) != 0,
            activation_required_mod_down: bits & (1 << 1) != 0,
            activation_negative_mod_up: bits & (1 << 2) != 0,
            one_mod: bits & (1 << 3) != 0,
            no_reregister_trigger: bits & (1 << 4) != 0,
            no_unregister_on_other_key_down: bits & (1 << 5) != 0,
            enabled: bits & (1 << 7) != 0,
        }
    }

    pub(crate) fn bits(&self) -> u8 {
        (self.activation_trigger_down as u8)
            | (self.activation_required_mod_down as u8) << 1
            | (self.activation_negative_mod_up as u8) << 2
            | (self.one_mod as u8) << 3
            | (self.no_reregister_trigger as u8) << 4
            | (self.no_unregister_on_other_key_down as u8) << 5
            | (self.enabled as u8) << 7
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct KeyOverrideEntry {
    pub(crate) trigger: crate::keyboard::KeyBinding,
    pub(crate) replacement: crate::keyboard::KeyBinding,
    /// Original native Fork backing for fields not exposed by the Vial-shaped
    /// editor. Edits merge into this source; snapshots and backups retain it.
    pub(crate) native: Option<rmk_types_rynk::fork::Fork>,
    pub(crate) layers: u16,
    pub(crate) trigger_mods: u8,
    pub(crate) negative_mod_mask: u8,
    pub(crate) suppressed_mods: u8,
    pub(crate) options: KeyOverrideOptionsState,
}

impl PartialEq for KeyOverrideEntry {
    fn eq(&self, other: &Self) -> bool {
        self.trigger == other.trigger && self.replacement == other.replacement
            && self.layers == other.layers && self.trigger_mods == other.trigger_mods
            && self.negative_mod_mask == other.negative_mod_mask
            && self.suppressed_mods == other.suppressed_mods && self.options == other.options
            && match (&self.native, &other.native) {
                (None, None) => true,
                (Some(a), Some(b)) => crate::rynk::dynamic::identical_fork(a, b),
                _ => false,
            }
    }
}
impl Eq for KeyOverrideEntry {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AltRepeatKeyOptionsState {
    pub(crate) default_to_this_alt_key: bool,
    pub(crate) bidirectional: bool,
    pub(crate) ignore_mod_handedness: bool,
    pub(crate) enabled: bool,
}

impl AltRepeatKeyOptionsState {
    pub(crate) fn from_bits(bits: u8) -> Self {
        Self {
            default_to_this_alt_key: bits & (1 << 0) != 0,
            bidirectional: bits & (1 << 1) != 0,
            ignore_mod_handedness: bits & (1 << 2) != 0,
            enabled: bits & (1 << 3) != 0,
        }
    }

    pub(crate) fn bits(self) -> u8 {
        (self.default_to_this_alt_key as u8)
            | ((self.bidirectional as u8) << 1)
            | ((self.ignore_mod_handedness as u8) << 2)
            | ((self.enabled as u8) << 3)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AltRepeatKeyEntry {
    pub(crate) keycode: u16,
    pub(crate) alt_keycode: u16,
    pub(crate) allowed_mods: u8,
    pub(crate) options: AltRepeatKeyOptionsState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct QmkSettingValueSet {
    words: [u64; 4],
}

impl QmkSettingValueSet {
    pub(crate) fn mark(&mut self, qsid: u16) {
        let word = usize::from(qsid) / u64::BITS as usize;
        let bit = usize::from(qsid) % u64::BITS as usize;
        if let Some(bits) = self.words.get_mut(word) {
            *bits |= 1u64 << bit;
        }
    }

    pub(crate) fn contains(self, qsid: u16) -> bool {
        let word = usize::from(qsid) / u64::BITS as usize;
        let bit = usize::from(qsid) % u64::BITS as usize;
        self.words
            .get(word)
            .map(|bits| bits & (1u64 << bit) != 0)
            .unwrap_or(false)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AutoShiftOptionsState {
    pub(crate) enabled: bool,
    pub(crate) enable_for_modifiers: bool,
    pub(crate) no_special: bool,
    pub(crate) no_numeric: bool,
    pub(crate) no_alpha: bool,
    pub(crate) enable_keyrepeat: bool,
    pub(crate) disable_keyrepeat_timeout: bool,
    /// Whether qsid 3 was read successfully or acknowledged by the firmware.
    pub(crate) loaded: bool,
}

impl AutoShiftOptionsState {
    pub(crate) fn from_bits(bits: u8) -> Self {
        Self {
            enabled: bits & (1 << 0) != 0,
            enable_for_modifiers: bits & (1 << 1) != 0,
            no_special: bits & (1 << 2) != 0,
            no_numeric: bits & (1 << 3) != 0,
            no_alpha: bits & (1 << 4) != 0,
            enable_keyrepeat: bits & (1 << 5) != 0,
            disable_keyrepeat_timeout: bits & (1 << 6) != 0,
            loaded: true,
        }
    }

    pub(crate) fn bits(self) -> u8 {
        (self.enabled as u8)
            | ((self.enable_for_modifiers as u8) << 1)
            | ((self.no_special as u8) << 2)
            | ((self.no_numeric as u8) << 3)
            | ((self.no_alpha as u8) << 4)
            | ((self.enable_keyrepeat as u8) << 5)
            | ((self.disable_keyrepeat_timeout as u8) << 6)
    }
}

/// Mirrors Vial GUI Mouse keys settings (qsid 9..=17). All values are u16.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MouseKeysSettingsState {
    /// qsid 9: Delay between pressing a movement key and cursor movement
    pub(crate) delay: u16,
    /// qsid 10: Time between cursor movements in milliseconds
    pub(crate) interval: u16,
    /// qsid 11: Step size
    pub(crate) max_speed: u16,
    /// qsid 12: Maximum cursor speed at which acceleration stops
    pub(crate) time_to_max: u16,
    /// qsid 13: Time until maximum cursor speed is reached
    pub(crate) move_delta: u16,
    /// qsid 14: Delay between pressing a wheel key and wheel movement
    pub(crate) wheel_delay: u16,
    /// qsid 15: Time between wheel movements
    pub(crate) wheel_interval: u16,
    /// qsid 16: Maximum number of scroll steps per scroll action
    pub(crate) wheel_max_speed: u16,
    /// qsid 17: Time until maximum scroll speed is reached
    pub(crate) wheel_time_to_max: u16,
    /// Whether any of the qsids were readable (firmware support flag)
    pub(crate) supported: bool,
    /// Mouse-key qsids whose values were read successfully or acknowledged.
    pub(crate) loaded_qsids: QmkSettingValueSet,
}

/// Ergohaven K:03 Pro touchpad settings exposed by firmware QMK Settings.
#[derive(Clone, Debug, Default)]
pub(crate) struct TouchpadSettingsState {
    /// qsid 120: touchpad DPI/CPI, either direct value or select index depending on definition
    pub(crate) dpi: u16,
    /// qsid 120 variants when the firmware exposes DPI as a select setting
    pub(crate) dpi_variants: Vec<String>,
    /// qsid 121: sensitivity in sniper mode
    pub(crate) sniper_sens: u8,
    /// qsid 122: sensitivity in scroll mode
    pub(crate) scroll_sens: u8,
    /// qsid 123: sensitivity in text mode
    pub(crate) text_sens: u8,
    /// qsid 124 bits 0..=2: invert scroll, acceleration, sticky mode
    pub(crate) bits: u8,
    /// qsid 142: auto layer enable, if exposed by this firmware
    pub(crate) auto_layer_enable: bool,
    /// Whether qsid 142 is exposed by this firmware
    pub(crate) auto_layer_enable_supported: bool,
    /// qsid 143: auto layer select, if exposed by this firmware
    pub(crate) auto_layer: u8,
    /// qsid 143 variants when exposed by this firmware
    pub(crate) auto_layer_variants: Vec<String>,
    /// Whether qsid 120..124 were readable and advertised by firmware definition/query
    pub(crate) supported: bool,
    /// Touchpad qsids whose values were read successfully or acknowledged.
    pub(crate) loaded_qsids: QmkSettingValueSet,
}

impl TouchpadSettingsState {
    pub(crate) fn bit(&self, bit: u8) -> bool {
        self.bits & (1 << bit) != 0
    }

    pub(crate) fn set_bit(&mut self, bit: u8, enabled: bool) {
        if enabled {
            self.bits |= 1 << bit;
        } else {
            self.bits &= !(1 << bit);
        }
    }

    pub(crate) fn auto_layer_supported(&self) -> bool {
        self.auto_layer_enable_supported && !self.auto_layer_variants.is_empty()
    }

    pub(crate) fn row_count(&self) -> usize {
        7 + self.auto_layer_enable_supported as usize + self.auto_layer_supported() as usize
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BluetoothSelectSetting {
    pub(crate) loaded: bool,
    pub(crate) portable: bool,
    pub(crate) qsid: u16,
    pub(crate) width: u8,
    pub(crate) value: u16,
    pub(crate) variants: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BluetoothBooleanSetting {
    pub(crate) qsid: u16,
    pub(crate) value: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BluetoothProfileColorSetting {
    pub(crate) profile: usize,
    pub(crate) setting: BluetoothSelectSetting,
}

/// RMK wireless settings exposed by the Bluetooth settings tab in Vial.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BluetoothSettingsState {
    /// Whether the halves show yellow/green battery charging status on their LEDs
    pub(crate) charge_indicator: Option<BluetoothBooleanSetting>,
    /// Palette color index for each firmware-supported Bluetooth profile
    pub(crate) profile_colors: Vec<BluetoothProfileColorSetting>,
    /// Whether any Bluetooth setting was readable and advertised by firmware
    pub(crate) supported: bool,
}

impl BluetoothSettingsState {
    pub(crate) fn row_count(&self) -> usize {
        self.charge_indicator.is_some() as usize + self.profile_colors.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModuleSettingKind {
    Boolean,
    Integer,
    Select,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModuleDeviceKind {
    None,
    Encoder,
    Trackball,
    Touchpad,
    Other,
}

impl ModuleDeviceKind {
    pub(crate) fn from_variant(variant: &str) -> Self {
        match variant.trim().to_ascii_lowercase().as_str() {
            "none" => Self::None,
            "encoder" => Self::Encoder,
            "trackball" => Self::Trackball,
            "touchpad" | "trackpad" => Self::Touchpad,
            _ => Self::Other,
        }
    }

    pub(crate) fn is_pointing(self) -> bool {
        matches!(self, Self::Trackball | Self::Touchpad)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PointerModeKind {
    Normal,
    Sniper,
    Scroll,
    Text,
    Other,
}

impl PointerModeKind {
    pub(crate) fn from_variant(variant: &str) -> Self {
        match variant.trim().to_ascii_lowercase().as_str() {
            "normal" => Self::Normal,
            "sniper" => Self::Sniper,
            "scroll" => Self::Scroll,
            "text" => Self::Text,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ModuleSettingField {
    pub(crate) title: String,
    pub(crate) qsid: u16,
    pub(crate) kind: ModuleSettingKind,
    pub(crate) bit: u8,
    /// Boolean firmware setting that owns a Vial layout-display option.
    /// When present, Entropy derives that option from this setting instead of
    /// exposing a second manual control under Display Presets.
    pub(crate) layout_option: Option<usize>,
    pub(crate) width: u8,
    pub(crate) min: u16,
    pub(crate) max: u16,
    pub(crate) variants: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModuleSettingsGroupKind {
    Left,
    Right,
    AutoLayer,
    Other,
}

impl ModuleSettingsGroupKind {
    pub(crate) fn field_base_title<'a>(self, title: &'a str) -> &'a str {
        if matches!(self, Self::Left | Self::Right) {
            title
                .get(..5)
                .filter(|prefix| {
                    prefix.eq_ignore_ascii_case("left ") || prefix.eq_ignore_ascii_case("right ")
                })
                .and_then(|_| title.get(5..))
                .unwrap_or(title)
        } else {
            title
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ModuleSettingsGroup {
    pub(crate) title: String,
    pub(crate) kind: ModuleSettingsGroupKind,
    pub(crate) fields: Vec<ModuleSettingField>,
}

impl ModuleSettingsGroup {
    pub(crate) fn is_global_encoder_settings(&self) -> bool {
        if self.is_k03_global_encoder_step() { return true; }
        self.kind == ModuleSettingsGroupKind::Other
            && self.title.eq_ignore_ascii_case("Encoders")
            && self.fields.len() == 2
            && ["Encoder interval", "Encoder steps"].iter().all(|title| {
                self.fields.iter().any(|field| {
                    field.title.eq_ignore_ascii_case(title)
                        && field.kind == ModuleSettingKind::Select
                })
            })
    }

    pub(crate) fn is_k03_global_encoder_step(&self) -> bool {
        self.kind == ModuleSettingsGroupKind::Other && self.title == "Encoders"
            && self.fields.len() == 1 && self.fields[0].qsid == 352
            && self.fields[0].title == "Encoder steps"
            && self.fields[0].kind == ModuleSettingKind::Select && self.fields[0].width == 1
            && self.fields[0].variants == ["1", "2", "3", "4", "5", "6", "7", "8"]
    }

    pub(crate) fn module_selector_field(&self) -> Option<&ModuleSettingField> {
        self.fields.iter().find(|field| {
            matches!(field.kind, ModuleSettingKind::Select)
                && self
                    .kind
                    .field_base_title(&field.title)
                    .trim()
                    .eq_ignore_ascii_case("module")
                && field.variants.iter().any(|variant| {
                    ModuleDeviceKind::from_variant(variant) != ModuleDeviceKind::Other
                })
        })
    }

    pub(crate) fn supports_module_kind(&self, kind: ModuleDeviceKind) -> bool {
        self.module_selector_field().is_some_and(|field| {
            field
                .variants
                .iter()
                .any(|variant| ModuleDeviceKind::from_variant(variant) == kind)
        })
    }

    pub(crate) fn mode_selector_field(&self) -> Option<&ModuleSettingField> {
        self.fields.iter().find(|field| {
            matches!(field.kind, ModuleSettingKind::Select)
                && self
                    .kind
                    .field_base_title(&field.title)
                    .trim()
                    .eq_ignore_ascii_case("mode")
                && field
                    .variants
                    .iter()
                    .any(|variant| PointerModeKind::from_variant(variant) != PointerModeKind::Other)
        })
    }

    pub(crate) fn selected_module_kind(&self, value: u16) -> Option<ModuleDeviceKind> {
        let field = self.module_selector_field()?;
        field
            .variants
            .get(value as usize)
            .map(|variant| ModuleDeviceKind::from_variant(variant))
    }

    pub(crate) fn selected_pointer_mode(&self, value: u16) -> Option<PointerModeKind> {
        let field = self.mode_selector_field()?;
        field
            .variants
            .get(value as usize)
            .map(|variant| PointerModeKind::from_variant(variant))
    }

    pub(crate) fn field_visible_for_module(
        &self,
        field: &ModuleSettingField,
        selected: ModuleDeviceKind,
    ) -> bool {
        let title = self
            .kind
            .field_base_title(&field.title)
            .trim()
            .to_ascii_lowercase();
        match title.as_str() {
            "module" => true,
            "encoder interval" | "encoder steps" => selected == ModuleDeviceKind::Encoder,
            "ball axis" | "ball dpi" => selected == ModuleDeviceKind::Trackball,
            "touch axis" | "touch dpi" | "touch gestures" => selected == ModuleDeviceKind::Touchpad,
            "mode"
            | "scroll sens"
            | "scroll sensitivity"
            | "sniper sens"
            | "sniper sensitivity"
            | "text sens"
            | "text sensitivity"
            | "invert scroll"
            | "invert scroll vertical"
            | "invert scroll horizontal"
            | "invert text"
            | "invert text vertical"
            | "invert text horizontal"
            | "acceleration"
            | "sticky mode"
            | "led blinks" => selected.is_pointing(),
            _ => true,
        }
    }

    pub(crate) fn field_visible_for_pointer_mode(
        &self,
        field: &ModuleSettingField,
        selected: PointerModeKind,
    ) -> bool {
        if selected == PointerModeKind::Other {
            return true;
        }
        let title = self
            .kind
            .field_base_title(&field.title)
            .trim()
            .to_ascii_lowercase();
        match title.as_str() {
            "sniper sens" | "sniper sensitivity" | "auto layer in sniper" => {
                selected == PointerModeKind::Sniper
            }
            "scroll sens"
            | "scroll sensitivity"
            | "invert scroll"
            | "invert scroll vertical"
            | "invert scroll horizontal"
            | "auto layer in scroll" => selected == PointerModeKind::Scroll,
            "text sens"
            | "text sensitivity"
            | "invert text"
            | "invert text vertical"
            | "invert text horizontal"
            | "auto layer in text" => selected == PointerModeKind::Text,
            "auto layer in normal" => selected == PointerModeKind::Normal,
            _ => true,
        }
    }

    pub(crate) fn field_visible_for_selection(
        &self,
        field: &ModuleSettingField,
        selected_module: Option<ModuleDeviceKind>,
        selected_mode: Option<PointerModeKind>,
    ) -> bool {
        match self.kind {
            ModuleSettingsGroupKind::Left | ModuleSettingsGroupKind::Right => {
                selected_module
                    .map(|selected| self.field_visible_for_module(field, selected))
                    .unwrap_or(true)
                    && selected_mode
                        .map(|selected| self.field_visible_for_pointer_mode(field, selected))
                        .unwrap_or(true)
            }
            ModuleSettingsGroupKind::AutoLayer => selected_mode
                .map(|selected| self.field_visible_for_pointer_mode(field, selected))
                .unwrap_or(true),
            ModuleSettingsGroupKind::Other => true,
        }
    }
}

/// Keyboard-specific module settings exposed by firmware QMK Settings.
#[derive(Clone, Debug, Default)]
pub(crate) struct ModuleSettingsState {
    pub(crate) fields: Vec<ModuleSettingField>,
    pub(crate) groups: Vec<ModuleSettingsGroup>,
    pub(crate) selected_module_group: usize,
    pub(crate) values: std::collections::BTreeMap<u16, u16>,
    pub(crate) supported: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ModuleSettingWritebackError {
    SetFailed(String),
    ReadbackFailed(String),
    ReadbackMismatch { expected: u16, actual: u16 },
}

pub(crate) const MODULE_SETTING_READBACK_ATTEMPTS: usize = 3;

impl std::fmt::Display for ModuleSettingWritebackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SetFailed(error) => write!(f, "set failed: {error}"),
            Self::ReadbackFailed(error) => write!(f, "read-back failed: {error}"),
            Self::ReadbackMismatch { expected, actual } => {
                write!(f, "read back {actual}, expected {expected}")
            }
        }
    }
}

impl ModuleSettingsState {
    pub(crate) fn is_trackball_page(&self) -> bool {
        self.is_pointing_page(&["trackball"])
    }

    pub(crate) fn is_touchpad_page(&self) -> bool {
        self.is_pointing_page(&["touchpad", "trackpad"])
    }

    fn is_pointing_page(&self, names: &[&str]) -> bool {
        let mut has_pointing_group = false;
        let only_pointing_groups = self.groups.iter().all(|group| match group.kind {
            ModuleSettingsGroupKind::AutoLayer => true,
            ModuleSettingsGroupKind::Other => {
                // These controls have their own Encoders route and do not
                // turn a dedicated pointing page into a mixed module page.
                if group.is_global_encoder_settings() {
                    return true;
                }
                let is_pointing = group
                    .title
                    .split(|character: char| !character.is_ascii_alphanumeric())
                    .any(|word| names.iter().any(|name| word.eq_ignore_ascii_case(name)));
                has_pointing_group |= is_pointing;
                is_pointing
            }
            ModuleSettingsGroupKind::Left | ModuleSettingsGroupKind::Right => false,
        });
        has_pointing_group && only_pointing_groups
    }

    pub(crate) fn selected_module_group(&self) -> Option<usize> {
        let selected = self.groups.get(self.selected_module_group)?;
        if matches!(
            selected.kind,
            ModuleSettingsGroupKind::Left | ModuleSettingsGroupKind::Right
        ) {
            Some(self.selected_module_group)
        } else {
            self.groups.iter().position(|group| {
                matches!(
                    group.kind,
                    ModuleSettingsGroupKind::Left | ModuleSettingsGroupKind::Right
                )
            })
        }
    }

    pub(crate) fn set_selected_module_group(&mut self, group_idx: usize) {
        let Some(group) = self.groups.get(group_idx) else {
            return;
        };
        if matches!(
            group.kind,
            ModuleSettingsGroupKind::Left | ModuleSettingsGroupKind::Right
        ) {
            self.selected_module_group = group_idx;
        }
    }

    pub(crate) fn value(&self, qsid: u16) -> u16 {
        self.values.get(&qsid).copied().unwrap_or(0)
    }

    pub(crate) fn set_value(&mut self, qsid: u16, value: u16) {
        self.values.insert(qsid, value);
    }

    pub(crate) fn write_verified_value(
        &mut self,
        qsid: u16,
        expected: u16,
        write: impl FnOnce() -> Result<(), String>,
        mut read_back: impl FnMut() -> Result<u16, String>,
    ) -> Result<u16, ModuleSettingWritebackError> {
        write().map_err(ModuleSettingWritebackError::SetFailed)?;

        let mut last_error = None;
        for _ in 0..MODULE_SETTING_READBACK_ATTEMPTS {
            match read_back() {
                Ok(actual) if actual == expected => {
                    self.set_value(qsid, actual);
                    return Ok(actual);
                }
                Ok(actual) => {
                    last_error =
                        Some(ModuleSettingWritebackError::ReadbackMismatch { expected, actual });
                }
                Err(error) => {
                    return Err(ModuleSettingWritebackError::ReadbackFailed(error));
                }
            }
        }

        Err(last_error.expect("module setting readback attempts must be non-zero"))
    }
}

/// Mirrors Vial GUI Tap-Hold settings. Values are QMK settings qsids.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TapHoldSettingsState {
    /// qsid 7: Global tap-vs-hold decision window in milliseconds
    pub(crate) tapping_term: u16,
    /// qsid 22: Prefer hold for nested taps
    pub(crate) permissive_hold: bool,
    /// qsid 23: Prefer hold as soon as another key is pressed
    pub(crate) hold_on_other_key_press: bool,
    /// qsid 24: Send tap when a dual-role key is held and released alone
    pub(crate) retro_tapping: bool,
    /// qsid 25: Tap-then-hold repeat window in milliseconds
    pub(crate) quick_tap_term: u16,
    /// qsid 18: Delay between register_code and unregister_code in tap_code
    pub(crate) tap_code_delay: u16,
    /// qsid 19: Delay for LT/MT keys when tap key is KC_CAPS_LOCK
    pub(crate) tap_hold_caps_delay: u16,
    /// qsid 20: Number of taps needed for TT(layer) toggle
    pub(crate) tapping_toggle: u16,
    /// qsid 26: Same-hand chords prefer tap for tap-hold keys
    pub(crate) chordal_hold: bool,
    /// qsid 27: Fast-typing timeout that forces MT/LT tap behavior
    pub(crate) flow_tap: u16,
    /// Bitset of tap-hold qsids advertised by this firmware.
    pub(crate) supported_qsids: u64,
    /// Tap-hold qsids whose values were read successfully or acknowledged.
    pub(crate) loaded_qsids: QmkSettingValueSet,
    /// Whether qsid 7 was readable (firmware support flag)
    pub(crate) supported: bool,
}

impl TapHoldSettingsState {
    pub(crate) fn set_qsid_supported(&mut self, qsid: u16) {
        if qsid < u64::BITS as u16 {
            self.supported_qsids |= 1u64 << qsid;
        }
    }

    pub(crate) fn supports_qsid(&self, qsid: u16) -> bool {
        qsid < u64::BITS as u16 && self.supported_qsids & (1u64 << qsid) != 0
    }

    pub(crate) fn set_qsid_loaded(&mut self, qsid: u16) {
        self.loaded_qsids.mark(qsid);
    }

    pub(crate) fn qsid_loaded(&self, qsid: u16) -> bool {
        self.loaded_qsids.contains(qsid)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MagicSettingsState {
    /// qsid 21 bits 0..=9: QMK Magic runtime swaps/options
    pub(crate) bits: u16,
    /// Whether qsid 21 was readable (firmware support flag)
    pub(crate) supported: bool,
}

impl MagicSettingsState {
    pub(crate) fn bit(self, bit: u8) -> bool {
        self.bits & (1u16 << bit) != 0
    }

    pub(crate) fn set_bit(&mut self, bit: u8, enabled: bool) {
        if enabled {
            self.bits |= 1u16 << bit;
        } else {
            self.bits &= !(1u16 << bit);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct OneShotSettingsState {
    /// qsid 5: Tap count that makes a one-shot key stay held until tapped again
    pub(crate) tap_toggle: u8,
    /// qsid 6: Timeout in milliseconds before one-shot state is released
    pub(crate) timeout: u16,
    /// Bitset of one-shot qsids advertised by this firmware.
    pub(crate) supported_qsids: u64,
    /// Whether at least one one-shot setting was readable.
    pub(crate) supported: bool,
}

impl OneShotSettingsState {
    pub(crate) fn set_qsid_supported(&mut self, qsid: u16) {
        if qsid < u64::BITS as u16 {
            self.supported_qsids |= 1u64 << qsid;
        }
    }

    pub(crate) fn supports_qsid(&self, qsid: u16) -> bool {
        qsid < u64::BITS as u16 && self.supported_qsids & (1u64 << qsid) != 0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GraveEscapeSettingsState {
    /// qsid 1 bits 0..=3: force Esc when Alt/Ctrl/GUI/Shift is held for KC_GESC.
    pub(crate) bits: u8,
    /// Whether qsid 1 was readable (firmware support flag)
    pub(crate) supported: bool,
}

impl GraveEscapeSettingsState {
    pub(crate) fn bit(self, bit: u8) -> bool {
        self.bits & (1 << bit) != 0
    }

    pub(crate) fn set_bit(&mut self, bit: u8, enabled: bool) {
        if enabled {
            self.bits |= 1 << bit;
        } else {
            self.bits &= !(1 << bit);
        }
    }
}

/// QMK behavior values that are not needed to draw the first keyboard layer.
///
/// Bluetooth reads these through the serialized deferred-load owner when the
/// user opens a page that needs them. USB keeps loading them during connect.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BehaviorSettingsState {
    pub(crate) combo_term: Option<u16>,
    pub(crate) auto_shift_options: AutoShiftOptionsState,
    pub(crate) auto_shift_timeout: Option<u16>,
    pub(crate) mouse_keys: MouseKeysSettingsState,
    pub(crate) tap_hold: TapHoldSettingsState,
    pub(crate) magic: MagicSettingsState,
    pub(crate) one_shot: OneShotSettingsState,
    pub(crate) grave_escape: GraveEscapeSettingsState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerLedColorSetting {
    /// Firmware layer identity, present only for a verified U8 palette contract.
    /// Legacy reads have no portable layer contract.
    pub(crate) portable_layer: Option<usize>,
    pub(crate) portable_profile: Option<usize>,
    pub(crate) qsid: u16,
    pub(crate) linked_qsids: Vec<u16>,
    pub(crate) value: u8,
    /// False when the displayed fallback did not come from a successful read.
    pub(crate) loaded: bool,
}

impl LayerLedColorSetting {
    pub(crate) fn new(qsid: u16, value: u8) -> Self {
        Self {
            portable_layer: None,
            portable_profile: None,
            qsid,
            linked_qsids: Vec::new(),
            value,
            loaded: true,
        }
    }

    pub(crate) fn with_linked_qsids(qsid: u16, linked_qsids: Vec<u16>, value: u8) -> Self {
        Self {
            portable_layer: None,
            portable_profile: None,
            qsid,
            linked_qsids,
            value,
            loaded: true,
        }
    }

    pub(crate) fn all_qsids(&self) -> impl Iterator<Item = u16> + '_ {
        std::iter::once(self.qsid).chain(self.linked_qsids.iter().copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerLedTimeoutUnit {
    Minutes,
    Seconds,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerLedNumericSetting {
    pub(crate) min: u16,
    pub(crate) loaded: bool,
    pub(crate) qsid: u16,
    pub(crate) width: u8,
    pub(crate) value: u16,
    pub(crate) max: u16,
    pub(crate) variants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LayerLedSettingsState {
    /// Palette color index for each firmware-supported Bluetooth profile
    pub(crate) bt_profile_colors: Vec<LayerLedColorSetting>,
    /// Palette color index for each firmware-supported logical layer
    pub(crate) layer_colors: Vec<LayerLedColorSetting>,
    /// Global LED brightness, clamped by firmware to the advertised max
    pub(crate) brightness: Option<LayerLedNumericSetting>,
    /// LED timeout, 0 disables timeout
    pub(crate) timeout: Option<LayerLedNumericSetting>,
    pub(crate) timeout_unit: LayerLedTimeoutUnit,
    /// Whether any Ergohaven LED QMK setting was readable (firmware support flag)
    pub(crate) supported: bool,
}

impl LayerLedSettingsState {
    pub(crate) fn set_value(&mut self, qsid: u16, value: u16) -> bool {
        if let Some(setting) = self
            .brightness
            .as_mut()
            .filter(|setting| setting.qsid == qsid)
        {
            setting.value = value.min(setting.max);
            setting.loaded = true;
            return true;
        }
        if let Some(setting) = self.timeout.as_mut().filter(|setting| setting.qsid == qsid) {
            setting.value = value.min(setting.max);
            setting.loaded = true;
            return true;
        }

        let color = value.min((LAYER_LED_PALETTE.len() - 1) as u16) as u8;
        for setting in self
            .bt_profile_colors
            .iter_mut()
            .chain(self.layer_colors.iter_mut())
        {
            if setting.qsid == qsid || setting.linked_qsids.contains(&qsid) {
                setting.value = color;
                setting.loaded = true;
                return true;
            }
        }
        false
    }
}

impl Default for LayerLedSettingsState {
    fn default() -> Self {
        Self {
            bt_profile_colors: Vec::new(),
            layer_colors: Vec::new(),
            brightness: None,
            timeout: None,
            timeout_unit: LayerLedTimeoutUnit::Minutes,
            supported: false,
        }
    }
}

pub(crate) const LAYER_LED_PALETTE: [&str; 25] = [
    "Off",
    "White",
    "Red",
    "Orange",
    "Goldenrod",
    "Gold",
    "Yellow",
    "Chartreuse",
    "Lime",
    "Green",
    "Spring Green",
    "Turquoise",
    "Teal",
    "Cyan",
    "Azure",
    "Sky",
    "Blue",
    "Indigo",
    "Purple",
    "Magenta",
    "Pink",
    "Coral",
    "Salmon",
    "Warm White",
    "Amber",
];

pub(crate) fn layer_led_palette_name(index: u8) -> &'static str {
    LAYER_LED_PALETTE
        .get(index as usize)
        .copied()
        .unwrap_or("Unknown")
}

pub(crate) const LAYER_LED_PALETTE_HSV: [(u8, u8, u8); 25] = [
    (0, 0, 0),
    (0, 0, 255),
    (0, 255, 255),
    (16, 255, 255),
    (27, 255, 255),
    (38, 255, 255),
    (53, 255, 255),
    (74, 255, 255),
    (90, 255, 255),
    (106, 255, 255),
    (117, 255, 255),
    (128, 255, 255),
    (138, 255, 170),
    (149, 255, 255),
    (160, 255, 255),
    (165, 255, 255),
    (170, 255, 255),
    (186, 255, 255),
    (202, 255, 255),
    (213, 255, 255),
    (234, 180, 255),
    (8, 176, 255),
    (14, 128, 255),
    (32, 64, 255),
    (22, 255, 255),
];

pub(crate) fn layer_led_palette_color(index: u8) -> Color32 {
    let (h, s, v) = LAYER_LED_PALETTE_HSV
        .get(index as usize)
        .copied()
        .unwrap_or((0, 0, 0));
    if v == 0 {
        Color32::from_rgb(18, 18, 20)
    } else {
        let pastel_s = (s as f32 / 255.0 * 0.68).clamp(0.0, 1.0);
        let pastel_v = (v as f32 / 255.0 * 0.82 + 0.12).clamp(0.0, 0.96);
        Color32::from(egui::ecolor::Hsva::new(
            h as f32 / 255.0,
            pastel_s,
            pastel_v,
            1.0,
        ))
    }
}

pub(crate) fn layer_led_outline_color(index: u8) -> Color32 {
    let (h, s, v) = LAYER_LED_PALETTE_HSV
        .get(index as usize)
        .copied()
        .unwrap_or((0, 0, 0));
    if v == 0 {
        Color32::from_rgb(18, 18, 20)
    } else {
        let pastel_s = (s as f32 / 255.0 * 0.26).clamp(0.0, 1.0);
        let pastel_v = (v as f32 / 255.0 * 0.48 + 0.22).clamp(0.0, 0.72);
        Color32::from(egui::ecolor::Hsva::new(
            h as f32 / 255.0,
            pastel_s,
            pastel_v,
            1.0,
        ))
    }
}

pub(crate) fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub(crate) fn layer_led_hover_fill(index: u8, dark: bool) -> Color32 {
    let (h, s, v) = LAYER_LED_PALETTE_HSV
        .get(index as usize)
        .copied()
        .unwrap_or((0, 0, 0));
    let base = crate::ui_style::hover_fill(dark);
    if v == 0 {
        base
    } else {
        let tint_s = (s as f32 / 255.0 * 0.22).clamp(0.0, 1.0);
        let tint_v = if dark { 0.36 } else { 0.92 };
        let tint = Color32::from(egui::ecolor::Hsva::new(
            h as f32 / 255.0,
            tint_s,
            tint_v,
            1.0,
        ));
        blend_color(base, tint, if dark { 0.62 } else { 0.52 })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RgbSupportKind {
    #[default]
    None,
    QmkRgblight,
    VialRgb,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RgbSettingsState {
    /// Every exported channel came from a successful device read.
    pub(crate) loaded: bool,
    pub(crate) supported: bool,
    pub(crate) kind: RgbSupportKind,
    pub(crate) effect: u16,
    pub(crate) brightness: u8,
    pub(crate) speed: u8,
    pub(crate) hue: u8,
    pub(crate) saturation: u8,
    pub(crate) max_brightness: u8,
    pub(crate) supported_effects: Vec<u16>,
    pub(crate) last_enabled_effect: u16,
}

pub(crate) const DISPLAY_COLOR_QSIDS: [u16; 3] = [320, 321, 322];
pub(crate) const DISPLAY_BUTTON_STYLE_QSID: u16 = 323;
pub(crate) const DISPLAY_BRIGHTNESS_QSID: u16 = 318;
pub(crate) const SM62_DISPLAY_BRIGHTNESS_QSID: u16 = 250;
pub(crate) const SM62_DISPLAY_SCHEME_QSID: u16 = 251;
pub(crate) const SPLIT_DISPLAY_SCHEME_COUNT: u8 = 4;
pub(crate) const DISPLAY_TIMEOUT_QSID: u16 = 319;
pub(crate) const DISPLAY_BACKGROUND_COLOR_QSIDS: [u16; 3] = [330, 331, 332];
pub(crate) const CLOCK_TEXT_COLOR_QSIDS: [u16; 3] = [333, 334, 335];
pub(crate) const CLOCK_BACKGROUND_COLOR_QSIDS: [u16; 3] = [336, 337, 338];
pub(crate) const CLOCK_STYLE_QSID: u16 = 339;
pub(crate) const CLOCK_SIZE_QSID: u16 = 340;
pub(crate) const CLOCK_ALIGNMENT_QSID: u16 = 341;
pub(crate) const CLOCK_DELAY_QSID: u16 = 342;
pub(crate) const CLOCK_COLON_BLINK_QSID: u16 = 343;
pub(crate) const CLOCK_INFO_COLOR_QSIDS: [u16; 3] = [344, 345, 346];
pub(crate) const CLOCK_BACKGROUND_DIM_QSID: u16 = 347;
pub(crate) const CLOCK_VISIBLE_QSID: u16 = 348;
pub(crate) const CLOCK_OPACITY_QSID: u16 = 349;
pub(crate) const CLOCK_INFO_VISIBLE_QSID: u16 = 350;
pub(crate) const CLOCK_INFO_OPACITY_QSID: u16 = 351;
pub(crate) const CLOCK_MODIFIERS_VISIBLE_QSID: u16 = 352;
pub(crate) const CLOCK_MODIFIERS_COLOR_QSIDS: [u16; 3] = [353, 354, 355];
pub(crate) const CLOCK_MODIFIERS_OPACITY_QSID: u16 = 356;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const CLOCK_COLORS_FOLLOWING_ACCENT: [[u16; 3]; 3] = [
    CLOCK_TEXT_COLOR_QSIDS,
    CLOCK_INFO_COLOR_QSIDS,
    CLOCK_MODIFIERS_COLOR_QSIDS,
];

pub(crate) const DATE_QSIDS: [u16; 15] = [
    357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 369, 370, 371,
];
pub(crate) const DATE_DEFAULT: [u8; 15] =
    [0, 100, 255, 255, 255, 0, 1, 1, 0, 7, 100, 1, 255, 255, 255];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisplaySettingsState {
    pub(crate) unconfirmed_qsids: std::collections::BTreeSet<u16>,
    pub(crate) sm62_supported: bool,
    pub(crate) sm62_values: [u8; 10],
    pub(crate) confirmed_sm62_values: [u8; 10],
    pub(crate) sm62_stars_supported: bool,
    pub(crate) sm62_stars_values: [u8; 2],
    pub(crate) confirmed_sm62_stars_values: [u8; 2],
    pub(crate) sm62_screens_off_supported: bool,
    pub(crate) sm62_screens_off_values: [u8; 2],
    pub(crate) confirmed_sm62_screens_off_values: [u8; 2],
    pub(crate) sm62_language_supported: bool,
    pub(crate) sm62_language_values: [u8; 2],
    pub(crate) confirmed_sm62_language_values: [u8; 2],
    pub(crate) sm62_date_supported: bool,
    pub(crate) sm62_hold_supported: bool,
    pub(crate) sm62_hold_ms: [u16; 2],
    pub(crate) confirmed_sm62_hold_ms: [u16; 2],
    pub(crate) sm62_date_values: [u8; 2],
    pub(crate) confirmed_sm62_date_values: [u8; 2],
    pub(crate) date_supported: bool,
    pub(crate) standby_controls_supported: bool,
    pub(crate) date: [u8; 15],
    pub(crate) confirmed_date: [u8; 15],
    pub(crate) supported: bool,
    pub(crate) color: [u8; 3],
    pub(crate) confirmed_color: [u8; 3],
    pub(crate) background_color_supported: bool,
    pub(crate) background_color: [u8; 3],
    pub(crate) confirmed_background_color: [u8; 3],
    pub(crate) sm62_color_scheme: Option<u8>,
    pub(crate) brightness_supported: bool,
    pub(crate) brightness: u8,
    pub(crate) confirmed_brightness: u8,
    pub(crate) button_style_supported: bool,
    pub(crate) button_style: u8,
    pub(crate) confirmed_button_style: u8,
    pub(crate) startup_image_supported: bool,
    pub(crate) startup_image_present: bool,
    pub(crate) startup_image_bytes: u32,
    pub(crate) startup_image_max_bytes: u32,
    pub(crate) startup_image_file_name: Option<String>,
    pub(crate) startup_image_preview_rgba: Vec<u8>,
    pub(crate) startup_image_preview_revision: u64,
    pub(crate) clock_settings_supported: bool,
    pub(crate) clock_text_color: [u8; 3],
    pub(crate) confirmed_clock_text_color: [u8; 3],
    pub(crate) clock_overlay_controls_supported: bool,
    pub(crate) clock_visible: bool,
    pub(crate) confirmed_clock_visible: bool,
    pub(crate) clock_opacity: u8,
    pub(crate) confirmed_clock_opacity: u8,
    pub(crate) clock_info_visible: bool,
    pub(crate) confirmed_clock_info_visible: bool,
    pub(crate) clock_info_opacity: u8,
    pub(crate) confirmed_clock_info_opacity: u8,
    pub(crate) clock_modifiers_visible: bool,
    pub(crate) confirmed_clock_modifiers_visible: bool,
    pub(crate) clock_modifiers_color: [u8; 3],
    pub(crate) confirmed_clock_modifiers_color: [u8; 3],
    pub(crate) clock_modifiers_opacity: u8,
    pub(crate) confirmed_clock_modifiers_opacity: u8,
    pub(crate) clock_info_color_supported: bool,
    pub(crate) clock_info_color: [u8; 3],
    pub(crate) confirmed_clock_info_color: [u8; 3],
    pub(crate) clock_background_asset_supported: bool,
    pub(crate) clock_background_kind: u8,
    pub(crate) clock_background_frames: u8,
    pub(crate) clock_background_bytes: u32,
    pub(crate) clock_background_max_bytes: u32,
    pub(crate) clock_background_max_frames: u8,
    pub(crate) clock_background_speed_supported: bool,
    pub(crate) clock_background_speed_percent: u16,
    pub(crate) confirmed_clock_background_speed_percent: u16,
    pub(crate) clock_background_speed_write_due: Option<std::time::Instant>,
    pub(crate) clock_background_file_name: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) clock_background_preview: Option<standby_background::BackgroundPreview>,
    pub(crate) clock_background_preview_revision: u64,
    pub(crate) clock_background_dim_supported: bool,
    pub(crate) clock_background_dim: u8,
    pub(crate) confirmed_clock_background_dim: u8,
    pub(crate) clock_background_color: [u8; 3],
    pub(crate) confirmed_clock_background_color: [u8; 3],
    pub(crate) clock_style: u8,
    pub(crate) confirmed_clock_style: u8,
    pub(crate) clock_size: u8,
    pub(crate) confirmed_clock_size: u8,
    pub(crate) clock_alignment: u8,
    pub(crate) confirmed_clock_alignment: u8,
    pub(crate) clock_delay: u8,
    pub(crate) confirmed_clock_delay: u8,
    pub(crate) clock_colon_blink_supported: bool,
    pub(crate) clock_colon_blink: bool,
    pub(crate) confirmed_clock_colon_blink: bool,
    pub(crate) display_timeout_supported: bool,
    pub(crate) display_timeout: u8,
    pub(crate) confirmed_display_timeout: u8,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pictograms: PictogramSettingsState,
}

impl DisplaySettingsState {
    pub(in crate::app) fn reconcile_display_readback(&mut self, qsid: u16, readback: u16) {
        self.unconfirmed_qsids.remove(&qsid);
        if (246..=247).contains(&qsid) && self.sm62_stars_supported {
            let side = (qsid - 246) as usize;
            self.sm62_stars_values[side] = readback.min(1) as u8;
            self.confirmed_sm62_stars_values[side] = readback.min(1) as u8;
            return;
        }
        if (248..=249).contains(&qsid) && self.sm62_screens_off_supported {
            let side = (qsid - 248) as usize;
            self.sm62_screens_off_values[side] = readback.min(1) as u8;
            self.confirmed_sm62_screens_off_values[side] = readback.min(1) as u8;
            return;
        }
        if (244..=245).contains(&qsid) && self.sm62_language_supported {
            let side = (qsid - 244) as usize;
            self.sm62_language_values[side] = readback.min(1) as u8;
            self.confirmed_sm62_language_values[side] = readback.min(1) as u8;
            return;
        }
        if (242..=243).contains(&qsid) && self.sm62_hold_supported {
            let side = (qsid - 242) as usize;
            self.sm62_hold_ms[side] = readback.min(10_000);
            self.confirmed_sm62_hold_ms[side] = readback.min(10_000);
            return;
        }
        if (240..=241).contains(&qsid) && self.sm62_date_supported {
            let side = (qsid - 240) as usize;
            self.sm62_date_values[side] = readback.min(1) as u8;
            self.confirmed_sm62_date_values[side] = readback.min(1) as u8;
            return;
        }
        if (230..=239).contains(&qsid) && self.sm62_supported {
            let index = (qsid - 230) as usize;
            self.sm62_values[index] = readback.min(255) as u8;
            self.confirmed_sm62_values[index] = readback.min(255) as u8;
            return;
        }
        if qsid == SM62_DISPLAY_SCHEME_QSID && self.sm62_supported {
            self.sm62_color_scheme = u8::try_from(readback).ok().filter(|v| *v < SPLIT_DISPLAY_SCHEME_COUNT);
            return;
        }
        let value = readback.min(u8::MAX as u16) as u8;
        if let Some(index) = DATE_QSIDS.iter().position(|q| *q == qsid) {
            self.date[index] = value;
            self.confirmed_date[index] = value;
        } else if let Some(index) = DISPLAY_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.color[index] = value;
            self.confirmed_color[index] = value;
        } else if let Some(index) = DISPLAY_BACKGROUND_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.background_color[index] = value;
            self.confirmed_background_color[index] = value;
        } else if qsid == DISPLAY_BRIGHTNESS_QSID
            || (self.sm62_supported && qsid == SM62_DISPLAY_BRIGHTNESS_QSID)
        {
            self.brightness = value.min(100);
            self.confirmed_brightness = value.min(100);
        } else if qsid == DISPLAY_BUTTON_STYLE_QSID {
            self.button_style = value.min(32);
            self.confirmed_button_style = value.min(32);
        } else if let Some(index) = CLOCK_TEXT_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.clock_text_color[index] = value;
            self.confirmed_clock_text_color[index] = value;
        } else if let Some(index) = CLOCK_BACKGROUND_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.clock_background_color[index] = value;
            self.confirmed_clock_background_color[index] = value;
        } else if let Some(index) = CLOCK_INFO_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.clock_info_color[index] = value;
            self.confirmed_clock_info_color[index] = value;
        } else if let Some(index) = CLOCK_MODIFIERS_COLOR_QSIDS
            .iter()
            .position(|candidate| *candidate == qsid)
        {
            self.clock_modifiers_color[index] = value;
            self.confirmed_clock_modifiers_color[index] = value;
        } else if qsid == CLOCK_VISIBLE_QSID {
            self.clock_visible = value != 0;
            self.confirmed_clock_visible = value != 0;
        } else if qsid == CLOCK_OPACITY_QSID {
            self.clock_opacity = value.min(100);
            self.confirmed_clock_opacity = value.min(100);
        } else if qsid == CLOCK_INFO_VISIBLE_QSID {
            self.clock_info_visible = value != 0;
            self.confirmed_clock_info_visible = value != 0;
        } else if qsid == CLOCK_INFO_OPACITY_QSID {
            self.clock_info_opacity = value.min(100);
            self.confirmed_clock_info_opacity = value.min(100);
        } else if qsid == CLOCK_MODIFIERS_VISIBLE_QSID {
            self.clock_modifiers_visible = value != 0;
            self.confirmed_clock_modifiers_visible = value != 0;
        } else if qsid == CLOCK_MODIFIERS_OPACITY_QSID {
            self.clock_modifiers_opacity = value.min(100);
            self.confirmed_clock_modifiers_opacity = value.min(100);
        } else if qsid == CLOCK_STYLE_QSID {
            self.clock_style = value.min(9);
            self.confirmed_clock_style = value.min(9);
        } else if qsid == CLOCK_SIZE_QSID {
            self.clock_size = value.min(3);
            self.confirmed_clock_size = value.min(3);
        } else if qsid == CLOCK_ALIGNMENT_QSID {
            self.clock_alignment = value.min(2);
            self.confirmed_clock_alignment = value.min(2);
        } else if qsid == CLOCK_DELAY_QSID {
            self.clock_delay = value.min(7);
            self.confirmed_clock_delay = value.min(7);
        } else if qsid == CLOCK_COLON_BLINK_QSID {
            self.clock_colon_blink = value != 0;
            self.confirmed_clock_colon_blink = value != 0;
        } else if qsid == CLOCK_BACKGROUND_DIM_QSID {
            self.clock_background_dim = value.min(100);
            self.confirmed_clock_background_dim = value.min(100);
        } else if qsid == DISPLAY_TIMEOUT_QSID {
            self.display_timeout = value.min(7);
            self.confirmed_display_timeout = value.min(7);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn invalidate_macropad_accent_dependents(&mut self, accent_qsid: u16) {
        if let Some(channel) = DISPLAY_COLOR_QSIDS.iter().position(|&qsid| qsid == accent_qsid) {
            self.unconfirmed_qsids.extend(
                CLOCK_COLORS_FOLLOWING_ACCENT.iter().map(|qsids| qsids[channel]),
            );
        }
    }
}

impl Default for DisplaySettingsState {
    fn default() -> Self {
        Self {
            unconfirmed_qsids: Default::default(),
            sm62_supported: false,
            sm62_values: [0, 0, 20, 1, 1, 2, 1, 20, 1, 1],
            confirmed_sm62_values: [0, 0, 20, 1, 1, 2, 1, 20, 1, 1],
            sm62_stars_supported: false,
            sm62_stars_values: [1, 1],
            confirmed_sm62_stars_values: [1, 1],
            sm62_screens_off_supported: false,
            sm62_screens_off_values: [0, 0],
            confirmed_sm62_screens_off_values: [0, 0],
            sm62_language_supported: false,
            sm62_language_values: [1, 1],
            confirmed_sm62_language_values: [1, 1],
            sm62_date_supported: false,
            sm62_hold_supported: false,
            sm62_hold_ms: [350; 2],
            confirmed_sm62_hold_ms: [350; 2],
            sm62_date_values: [1, 1],
            confirmed_sm62_date_values: [1, 1],
            date_supported: false,
            standby_controls_supported: false,
            date: DATE_DEFAULT,
            confirmed_date: DATE_DEFAULT,
            supported: false,
            color: [209, 177, 139],
            confirmed_color: [209, 177, 139],
            background_color_supported: false,
            background_color: [0, 0, 0],
            confirmed_background_color: [0, 0, 0],
            sm62_color_scheme: None,
            brightness_supported: false,
            brightness: 100,
            confirmed_brightness: 100,
            button_style_supported: false,
            button_style: 0,
            confirmed_button_style: 0,
            startup_image_supported: false,
            startup_image_present: false,
            startup_image_bytes: 0,
            startup_image_max_bytes: 0,
            startup_image_file_name: None,
            startup_image_preview_rgba: Vec::new(),
            startup_image_preview_revision: 0,
            clock_settings_supported: false,
            clock_text_color: [209, 177, 139],
            confirmed_clock_text_color: [209, 177, 139],
            clock_overlay_controls_supported: false,
            clock_visible: true,
            confirmed_clock_visible: true,
            clock_opacity: 100,
            confirmed_clock_opacity: 100,
            clock_info_visible: true,
            confirmed_clock_info_visible: true,
            clock_info_opacity: 100,
            confirmed_clock_info_opacity: 100,
            clock_modifiers_visible: true,
            confirmed_clock_modifiers_visible: true,
            clock_modifiers_color: [209, 177, 139],
            confirmed_clock_modifiers_color: [209, 177, 139],
            clock_modifiers_opacity: 100,
            confirmed_clock_modifiers_opacity: 100,
            clock_info_color_supported: false,
            clock_info_color: [209, 177, 139],
            confirmed_clock_info_color: [209, 177, 139],
            clock_background_asset_supported: false,
            clock_background_kind: 0,
            clock_background_frames: 0,
            clock_background_bytes: 0,
            clock_background_max_bytes: 0,
            clock_background_max_frames: 0,
            clock_background_speed_supported: false,
            clock_background_speed_percent: 100,
            confirmed_clock_background_speed_percent: 100,
            clock_background_speed_write_due: None,
            clock_background_file_name: None,
            #[cfg(not(target_arch = "wasm32"))]
            clock_background_preview: None,
            clock_background_preview_revision: 0,
            clock_background_dim_supported: false,
            clock_background_dim: 30,
            confirmed_clock_background_dim: 30,
            clock_background_color: [0, 0, 0],
            confirmed_clock_background_color: [0, 0, 0],
            clock_style: 0,
            confirmed_clock_style: 0,
            clock_size: 2,
            confirmed_clock_size: 2,
            clock_alignment: 1,
            confirmed_clock_alignment: 1,
            clock_delay: 7,
            confirmed_clock_delay: 7,
            clock_colon_blink_supported: false,
            clock_colon_blink: false,
            confirmed_clock_colon_blink: false,
            display_timeout_supported: false,
            display_timeout: 4,
            confirmed_display_timeout: 4,
            #[cfg(not(target_arch = "wasm32"))]
            pictograms: PictogramSettingsState::default(),
        }
    }
}

fn read_display_setting_u8(dev_conn: &crate::hid::HidDevice, qsid: u16) -> anyhow::Result<u8> {
    dev_conn
        .get_qmk_setting_u8(qsid)
        .map_err(|error| anyhow::anyhow!("QSID {qsid} read failed: {error:#}"))
}

fn read_display_rgb(dev_conn: &crate::hid::HidDevice, qsids: [u16; 3]) -> anyhow::Result<[u8; 3]> {
    Ok([
        read_display_setting_u8(dev_conn, qsids[0])?,
        read_display_setting_u8(dev_conn, qsids[1])?,
        read_display_setting_u8(dev_conn, qsids[2])?,
    ])
}

pub(crate) fn load_display_settings(
    dev_conn: &crate::hid::HidDevice,
    supported_qmk_settings: &[u16],
) -> anyhow::Result<DisplaySettingsState> {
    if (230..=239).all(|qsid| supported_qmk_settings.contains(&qsid)) {
        let mut state = DisplaySettingsState::default();
        state.sm62_supported = true;
        state.supported = true;
        if supported_qmk_settings.contains(&SM62_DISPLAY_BRIGHTNESS_QSID) {
            let brightness = read_display_setting_u8(dev_conn, SM62_DISPLAY_BRIGHTNESS_QSID)?;
            anyhow::ensure!(brightness <= 100, "Invalid SM62 display brightness: {brightness}");
            state.brightness_supported = true;
            state.brightness = brightness;
            state.confirmed_brightness = brightness;
        }
        if supported_qmk_settings.contains(&SM62_DISPLAY_SCHEME_QSID) {
            let scheme = read_display_setting_u8(dev_conn, SM62_DISPLAY_SCHEME_QSID)?;
            anyhow::ensure!(scheme < SPLIT_DISPLAY_SCHEME_COUNT, "Invalid SM62 color scheme: {scheme}");
            state.sm62_color_scheme = Some(scheme);
        }
        state.display_timeout_supported = supported_qmk_settings.contains(&DISPLAY_TIMEOUT_QSID);
        if state.display_timeout_supported {
            let timeout = read_display_setting_u8(dev_conn, DISPLAY_TIMEOUT_QSID)?;
            anyhow::ensure!(timeout <= 7, "Invalid SM62 display timeout index: {timeout}");
            state.display_timeout = timeout;
            state.confirmed_display_timeout = timeout;
        }
        for (index, qsid) in (230..=239).enumerate() {
            state.sm62_values[index] = read_display_setting_u8(dev_conn, qsid)?;
        }
        state.confirmed_sm62_values = state.sm62_values;
        state.sm62_stars_supported = [246, 247].iter().all(|q| supported_qmk_settings.contains(q));
        state.sm62_screens_off_supported = [248, 249].iter().all(|q| supported_qmk_settings.contains(q));
        if state.sm62_stars_supported {
            for side in 0..2 { state.sm62_stars_values[side] = read_display_setting_u8(dev_conn, 246 + side as u16)?; }
            state.confirmed_sm62_stars_values = state.sm62_stars_values;
        }
        if state.sm62_screens_off_supported {
            for side in 0..2 { state.sm62_screens_off_values[side] = read_display_setting_u8(dev_conn, 248 + side as u16)?; }
            state.confirmed_sm62_screens_off_values = state.sm62_screens_off_values;
        }
        state.sm62_language_supported = [244, 245].iter().all(|qsid| supported_qmk_settings.contains(qsid));
        if state.sm62_language_supported {
            for (side, qsid) in [244, 245].iter().enumerate() {
                state.sm62_language_values[side] = read_display_setting_u8(dev_conn, *qsid)?;
            }
            state.confirmed_sm62_language_values = state.sm62_language_values;
        }
        state.sm62_date_supported = [240, 241].iter().all(|qsid| supported_qmk_settings.contains(qsid));
        if state.sm62_date_supported {
            for (side, qsid) in [240, 241].iter().enumerate() {
                state.sm62_date_values[side] = read_display_setting_u8(dev_conn, *qsid)?;
            }
            state.confirmed_sm62_date_values = state.sm62_date_values;
        }
        if [242, 243].iter().all(|qsid| supported_qmk_settings.contains(qsid)) {
            let hold = [242, 243].map(|qsid| dev_conn.get_qmk_setting_u16(qsid));
            if let [Ok(left), Ok(right)] = hold {
                if left <= 10_000 && right <= 10_000 {
                    state.sm62_hold_supported = true;
                    state.sm62_hold_ms = [left, right];
                    state.confirmed_sm62_hold_ms = [left, right];
                }
            }
        }
        return Ok(state);
    }
    if !DISPLAY_COLOR_QSIDS
        .iter()
        .all(|qsid| supported_qmk_settings.contains(qsid))
    {
        return Ok(DisplaySettingsState::default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    let cached_background;
    let color = read_display_rgb(dev_conn, DISPLAY_COLOR_QSIDS)?;
    let background_color_supported = DISPLAY_BACKGROUND_COLOR_QSIDS
        .iter()
        .all(|qsid| supported_qmk_settings.contains(qsid));
    let background_color = if background_color_supported {
        read_display_rgb(dev_conn, DISPLAY_BACKGROUND_COLOR_QSIDS)?
    } else {
        [0, 0, 0]
    };
    let brightness_supported = supported_qmk_settings.contains(&DISPLAY_BRIGHTNESS_QSID);
    let brightness = if brightness_supported {
        read_display_setting_u8(dev_conn, DISPLAY_BRIGHTNESS_QSID)?.min(100)
    } else {
        100
    };
    let button_style_supported = supported_qmk_settings.contains(&DISPLAY_BUTTON_STYLE_QSID);
    let button_style = if button_style_supported {
        read_display_setting_u8(dev_conn, DISPLAY_BUTTON_STYLE_QSID)?.min(32)
    } else {
        0
    };
    #[cfg(not(target_arch = "wasm32"))]
    let startup_image_info = match dev_conn.get_startup_image_info() {
        Ok(info) => Some(info),
        Err(error) if crate::hid::is_disconnect_error(&error) => return Err(error),
        Err(error) => {
            log::debug!("startup image probe unavailable: {error:#}");
            None
        }
    };
    #[cfg(target_arch = "wasm32")]
    let startup_image_info: Option<crate::app::standby_background::StartupImageInfo> = None;
    #[cfg(not(target_arch = "wasm32"))]
    let startup_image_preview_rgba = if startup_image_info.is_some_and(|info| info.present) {
        match dev_conn.get_startup_image_preview(background_color) {
            Ok(preview) => preview,
            Err(error) if crate::hid::is_disconnect_error(&error) => return Err(error),
            Err(error) => {
                log::debug!("startup image preview unavailable: {error:#}");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    #[cfg(target_arch = "wasm32")]
    let startup_image_preview_rgba = Vec::new();
    let clock_settings_supported = CLOCK_TEXT_COLOR_QSIDS
        .iter()
        .chain(CLOCK_BACKGROUND_COLOR_QSIDS.iter())
        .copied()
        .chain([
            CLOCK_STYLE_QSID,
            CLOCK_SIZE_QSID,
            CLOCK_ALIGNMENT_QSID,
            CLOCK_DELAY_QSID,
            DISPLAY_TIMEOUT_QSID,
        ])
        .all(|qsid| supported_qmk_settings.contains(&qsid));
    let clock_text_color = if clock_settings_supported {
        read_display_rgb(dev_conn, CLOCK_TEXT_COLOR_QSIDS)?
    } else {
        color
    };
    let clock_overlay_controls_supported = [
        CLOCK_VISIBLE_QSID,
        CLOCK_OPACITY_QSID,
        CLOCK_INFO_VISIBLE_QSID,
        CLOCK_INFO_OPACITY_QSID,
        CLOCK_MODIFIERS_VISIBLE_QSID,
        CLOCK_MODIFIERS_OPACITY_QSID,
    ]
    .into_iter()
    .chain(CLOCK_MODIFIERS_COLOR_QSIDS)
    .all(|qsid| supported_qmk_settings.contains(&qsid));
    let clock_visible = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_VISIBLE_QSID)? != 0
    } else {
        true
    };
    let clock_opacity = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_OPACITY_QSID)?.min(100)
    } else {
        100
    };
    let clock_info_visible = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_INFO_VISIBLE_QSID)? != 0
    } else {
        true
    };
    let clock_info_opacity = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_INFO_OPACITY_QSID)?.min(100)
    } else {
        100
    };
    let clock_modifiers_visible = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_MODIFIERS_VISIBLE_QSID)? != 0
    } else {
        true
    };
    let clock_modifiers_color = if clock_overlay_controls_supported {
        read_display_rgb(dev_conn, CLOCK_MODIFIERS_COLOR_QSIDS)?
    } else {
        color
    };
    let clock_modifiers_opacity = if clock_overlay_controls_supported {
        read_display_setting_u8(dev_conn, CLOCK_MODIFIERS_OPACITY_QSID)?.min(100)
    } else {
        100
    };
    let clock_info_color_supported = clock_settings_supported
        && CLOCK_INFO_COLOR_QSIDS
            .iter()
            .all(|qsid| supported_qmk_settings.contains(qsid));
    let clock_info_color = if clock_info_color_supported {
        read_display_rgb(dev_conn, CLOCK_INFO_COLOR_QSIDS)?
    } else {
        color
    };
    let clock_background_dim_supported =
        clock_settings_supported && supported_qmk_settings.contains(&CLOCK_BACKGROUND_DIM_QSID);
    let clock_background_dim = if clock_background_dim_supported {
        read_display_setting_u8(dev_conn, CLOCK_BACKGROUND_DIM_QSID)?.min(100)
    } else {
        30
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (
        clock_background_asset_supported,
        clock_background_kind,
        clock_background_frames,
        clock_background_bytes,
        clock_background_max_bytes,
        clock_background_max_frames,
        clock_background_speed_supported,
        clock_background_speed_percent,
    ) = {
        let info = if clock_background_dim_supported {
            match dev_conn.get_standby_background_info() {
                Ok(info) => Some(info),
                Err(error) if crate::hid::is_disconnect_error(&error) => return Err(error),
                Err(error) => {
                    log::warn!("standby background probe failed: {error:#}");
                    None
                }
            }
        } else {
            None
        };
        cached_background = info.and_then(standby_background::restore_background_preview);
        (
            info.is_some(),
            info.map_or(0, |value| value.kind),
            info.map_or(0, |value| value.frame_count),
            info.map_or(0, |value| value.total_size),
            info.map_or(0, |value| value.max_size),
            info.map_or(0, |value| value.max_frames),
            info.is_some_and(|value| value.format_version >= 4),
            info.map_or(100, |value| value.speed_percent),
        )
    };
    #[cfg(target_arch = "wasm32")]
    let (
        clock_background_asset_supported,
        clock_background_kind,
        clock_background_frames,
        clock_background_bytes,
        clock_background_max_bytes,
        clock_background_max_frames,
        clock_background_speed_supported,
        clock_background_speed_percent,
    ) = (false, 0, 0, 0, 0, 0, false, 100);
    let clock_background_color = if clock_settings_supported {
        read_display_rgb(dev_conn, CLOCK_BACKGROUND_COLOR_QSIDS)?
    } else {
        [0, 0, 0]
    };
    let clock_style = clock_settings_supported
        .then(|| read_display_setting_u8(dev_conn, CLOCK_STYLE_QSID).map(|value| value.min(9)))
        .transpose()?
        .unwrap_or(0);
    let clock_size = clock_settings_supported
        .then(|| read_display_setting_u8(dev_conn, CLOCK_SIZE_QSID).map(|value| value.min(3)))
        .transpose()?
        .unwrap_or(2);
    let clock_alignment = clock_settings_supported
        .then(|| read_display_setting_u8(dev_conn, CLOCK_ALIGNMENT_QSID).map(|value| value.min(2)))
        .transpose()?
        .unwrap_or(1);
    let clock_delay = clock_settings_supported
        .then(|| read_display_setting_u8(dev_conn, CLOCK_DELAY_QSID).map(|value| value.min(7)))
        .transpose()?
        .unwrap_or(7);
    let clock_colon_blink_supported =
        clock_settings_supported && supported_qmk_settings.contains(&CLOCK_COLON_BLINK_QSID);
    let clock_colon_blink = clock_colon_blink_supported
        .then(|| read_display_setting_u8(dev_conn, CLOCK_COLON_BLINK_QSID).map(|value| value != 0))
        .transpose()?
        .unwrap_or(false);
    let display_timeout = clock_settings_supported
        .then(|| read_display_setting_u8(dev_conn, DISPLAY_TIMEOUT_QSID).map(|value| value.min(7)))
        .transpose()?
        .unwrap_or(4);
    let date_supported = DATE_QSIDS[..10]
        .iter()
        .all(|q| supported_qmk_settings.contains(q));
    let mut date = DATE_DEFAULT;
    if date_supported {
        for (i, q) in DATE_QSIDS.iter().enumerate() {
            if supported_qmk_settings.contains(q) {
                date[i] = read_display_setting_u8(dev_conn, *q)?;
            }
        }
    }
    let mut state = DisplaySettingsState {
        unconfirmed_qsids: Default::default(),
        sm62_supported: false,
        sm62_values: [0, 0, 20, 1, 1, 2, 1, 20, 1, 1],
        confirmed_sm62_values: [0, 0, 20, 1, 1, 2, 1, 20, 1, 1],
        sm62_stars_supported: false,
            sm62_stars_values: [1, 1],
            confirmed_sm62_stars_values: [1, 1],
            sm62_screens_off_supported: false,
            sm62_screens_off_values: [0, 0],
            confirmed_sm62_screens_off_values: [0, 0],
            sm62_language_supported: false,
            sm62_language_values: [1, 1],
            confirmed_sm62_language_values: [1, 1],
            sm62_date_supported: false,
        sm62_hold_supported: false,
        sm62_hold_ms: [350; 2],
        confirmed_sm62_hold_ms: [350; 2],
        sm62_date_values: [1, 1],
        confirmed_sm62_date_values: [1, 1],
        date_supported,
        standby_controls_supported: DATE_QSIDS
            .iter()
            .all(|q| supported_qmk_settings.contains(q)),
        date,
        confirmed_date: date,
        supported: true,
        color,
        confirmed_color: color,
        background_color_supported,
        background_color,
        confirmed_background_color: background_color,
        sm62_color_scheme: None,
        brightness_supported,
        brightness,
        confirmed_brightness: brightness,
        button_style_supported,
        button_style,
        confirmed_button_style: button_style,
        startup_image_supported: startup_image_info.is_some(),
        startup_image_present: startup_image_info.is_some_and(|info| info.present),
        startup_image_bytes: startup_image_info.map_or(0, |info| info.total_size),
        startup_image_max_bytes: startup_image_info.map_or(0, |info| info.max_size),
        startup_image_file_name: None,
        startup_image_preview_rgba,
        startup_image_preview_revision: 0,
        clock_settings_supported,
        clock_text_color,
        confirmed_clock_text_color: clock_text_color,
        clock_overlay_controls_supported,
        clock_visible,
        confirmed_clock_visible: clock_visible,
        clock_opacity,
        confirmed_clock_opacity: clock_opacity,
        clock_info_visible,
        confirmed_clock_info_visible: clock_info_visible,
        clock_info_opacity,
        confirmed_clock_info_opacity: clock_info_opacity,
        clock_modifiers_visible,
        confirmed_clock_modifiers_visible: clock_modifiers_visible,
        clock_modifiers_color,
        confirmed_clock_modifiers_color: clock_modifiers_color,
        clock_modifiers_opacity,
        confirmed_clock_modifiers_opacity: clock_modifiers_opacity,
        clock_info_color_supported,
        clock_info_color,
        confirmed_clock_info_color: clock_info_color,
        clock_background_asset_supported,
        clock_background_kind,
        clock_background_frames,
        clock_background_bytes,
        clock_background_max_bytes,
        clock_background_max_frames,
        clock_background_speed_supported,
        clock_background_speed_percent,
        confirmed_clock_background_speed_percent: clock_background_speed_percent,
        clock_background_speed_write_due: None,
        clock_background_file_name: None,
        #[cfg(not(target_arch = "wasm32"))]
        clock_background_preview: None,
        clock_background_preview_revision: 0,
        clock_background_dim_supported,
        clock_background_dim,
        confirmed_clock_background_dim: clock_background_dim,
        clock_background_color,
        confirmed_clock_background_color: clock_background_color,
        clock_style,
        confirmed_clock_style: clock_style,
        clock_size,
        confirmed_clock_size: clock_size,
        clock_alignment,
        confirmed_clock_alignment: clock_alignment,
        clock_delay,
        confirmed_clock_delay: clock_delay,
        clock_colon_blink_supported,
        clock_colon_blink,
        confirmed_clock_colon_blink: clock_colon_blink,
        display_timeout,
        confirmed_display_timeout: display_timeout,
        display_timeout_supported: clock_settings_supported,
        #[cfg(not(target_arch = "wasm32"))]
        pictograms: PictogramSettingsState::default(),
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(preview) = cached_background {
        state.clock_background_preview = Some(preview.preview);
        state.clock_background_file_name =
            (!preview.file_name.is_empty()).then_some(preview.file_name);
        state.clock_background_preview_revision = 1;
    }
    Ok(state)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod display_settings_load_tests {
    use super::*;

    #[test]
    fn sm62_timeout_loads_saved_index_without_generic_clock_bundle() {
        let (hid, recorder) = crate::hid::HidDevice::test_device();
        hid.set_qmk_setting_u8(DISPLAY_TIMEOUT_QSID, 6).unwrap();
        let qsids: Vec<_> = (230..=249).chain([DISPLAY_TIMEOUT_QSID]).collect();
        let state = load_display_settings(&hid, &qsids).unwrap();
        assert_eq!(state.display_timeout, 6);
        assert_eq!(state.confirmed_display_timeout, 6);
        assert!(!state.clock_settings_supported);
        assert!(!recorder.requests().is_empty());
    }

    #[test]
    fn sm62_defaults_layout_hold_to_350ms_on_both_halves() {
        let state = DisplaySettingsState::default();
        assert_eq!(state.sm62_hold_ms, [350; 2]);
        assert_eq!(state.confirmed_sm62_hold_ms, [350; 2]);
        let (hid, _) = crate::hid::HidDevice::test_device();
        let state = load_display_settings(&hid, &(230..=239).collect::<Vec<_>>()).unwrap();
        assert_eq!(state.sm62_hold_ms, [350; 2]);
        assert_eq!(state.confirmed_sm62_hold_ms, [350; 2]);
        assert!(!state.sm62_hold_supported);
    }

    #[test]
    fn sm62_reads_independent_left_and_right_display_settings() {
        let (hid, _) = crate::hid::HidDevice::test_device();
        let expected = [0, 0, 20, 1, 1, 2, 1, 45, 0, 0];
        for (index, value) in expected.iter().enumerate() {
            hid.set_qmk_setting_u8(230 + index as u16, *value).unwrap();
        }
        hid.set_qmk_setting_u8(240, 1).unwrap();
        hid.set_qmk_setting_u8(241, 0).unwrap();
        hid.set_qmk_setting_u16(242, 125).unwrap();
        hid.set_qmk_setting_u16(243, 2_500).unwrap();
        hid.set_qmk_setting_u8(244, 0).unwrap();
        hid.set_qmk_setting_u8(245, 1).unwrap();
        hid.set_qmk_setting_u8(246, 0).unwrap();
        hid.set_qmk_setting_u8(247, 1).unwrap();
        hid.set_qmk_setting_u8(248, 1).unwrap();
        hid.set_qmk_setting_u8(249, 0).unwrap();
        let mut qsids: Vec<u16> = (230..=239).collect();
        qsids.extend([240, 241, 242, 243, 244, 245, 246, 247, 248, 249]);
        let state = load_display_settings(&hid, &qsids).unwrap();
        assert!(state.sm62_supported);
        assert!(state.sm62_date_supported);
        assert!(state.supported);
        assert_eq!(state.sm62_values, expected);
        assert_eq!(state.confirmed_sm62_values, expected);
        assert_eq!(state.sm62_date_values, [1, 0]);
        assert_eq!(state.confirmed_sm62_date_values, [1, 0]);
        assert!(state.sm62_hold_supported);
        assert_eq!(state.sm62_hold_ms, [125, 2_500]);
        assert_eq!(state.confirmed_sm62_hold_ms, [125, 2_500]);
        assert!(state.sm62_language_supported);
        assert_eq!(state.sm62_language_values, [0, 1]);
        assert_eq!(state.confirmed_sm62_language_values, [0, 1]);
        assert!(state.sm62_stars_supported && state.sm62_screens_off_supported);
        assert_eq!(state.sm62_stars_values,[0,1]); assert_eq!(state.confirmed_sm62_stars_values,[0,1]);
        assert_eq!(state.sm62_screens_off_values,[1,0]); assert_eq!(state.confirmed_sm62_screens_off_values,[1,0]);
    }

    #[test]
    fn first_transport_timeout_stops_the_display_batch() {
        let (hid, recorder) = crate::hid::HidDevice::test_device_with_fault_after_requests(Some((
            1,
            crate::hid::TestHidFault::Timeout,
        )));

        let result = load_display_settings(&hid, &DISPLAY_COLOR_QSIDS);

        assert!(result.is_err());
        assert_eq!(recorder.requests().len(), 2);
    }
}

impl RgbSettingsState {
    pub(crate) fn is_enabled(&self) -> bool {
        self.supported && self.effect != 0
    }

    pub(crate) fn fallback_effect(&self) -> u16 {
        match self.kind {
            RgbSupportKind::QmkRgblight => 1,
            RgbSupportKind::VialRgb => 2,
            RgbSupportKind::None => 0,
        }
    }

    pub(crate) fn effect_or_default(&self) -> u16 {
        let candidate = if self.last_enabled_effect != 0 {
            self.last_enabled_effect
        } else {
            self.fallback_effect()
        };
        match self.kind {
            RgbSupportKind::VialRgb => {
                if self.supported_effects.is_empty() || self.supported_effects.contains(&candidate)
                {
                    candidate
                } else {
                    self.supported_effects.first().copied().unwrap_or(candidate)
                }
            }
            _ => candidate,
        }
    }
}

pub(crate) const QMK_RGBLIGHT_EFFECTS: &[(u16, &str)] = &[
    (0, "All Off"),
    (1, "Solid Color"),
    (2, "Breathing 1"),
    (3, "Breathing 2"),
    (4, "Breathing 3"),
    (5, "Breathing 4"),
    (6, "Rainbow Mood 1"),
    (7, "Rainbow Mood 2"),
    (8, "Rainbow Mood 3"),
    (9, "Rainbow Swirl 1"),
    (10, "Rainbow Swirl 2"),
    (11, "Rainbow Swirl 3"),
    (12, "Rainbow Swirl 4"),
    (13, "Rainbow Swirl 5"),
    (14, "Rainbow Swirl 6"),
    (15, "Snake 1"),
    (16, "Snake 2"),
    (17, "Snake 3"),
    (18, "Snake 4"),
    (19, "Snake 5"),
    (20, "Snake 6"),
    (21, "Knight 1"),
    (22, "Knight 2"),
    (23, "Knight 3"),
    (24, "Christmas"),
    (25, "Gradient 1"),
    (26, "Gradient 2"),
    (27, "Gradient 3"),
    (28, "Gradient 4"),
    (29, "Gradient 5"),
    (30, "Gradient 6"),
    (31, "Gradient 7"),
    (32, "Gradient 8"),
    (33, "Gradient 9"),
    (34, "Gradient 10"),
    (35, "RGB Test"),
    (36, "Alternating"),
];

pub(crate) const VIALRGB_EFFECTS: &[(u16, &str)] = &[
    (0, "Disable"),
    (1, "Direct Control"),
    (2, "Solid Color"),
    (3, "Alphas Mods"),
    (4, "Gradient Up Down"),
    (5, "Gradient Left Right"),
    (6, "Breathing"),
    (7, "Band Sat"),
    (8, "Band Val"),
    (9, "Band Pinwheel Sat"),
    (10, "Band Pinwheel Val"),
    (11, "Band Spiral Sat"),
    (12, "Band Spiral Val"),
    (13, "Cycle All"),
    (14, "Cycle Left Right"),
    (15, "Cycle Up Down"),
    (16, "Rainbow Moving Chevron"),
    (17, "Cycle Out In"),
    (18, "Cycle Out In Dual"),
    (19, "Cycle Pinwheel"),
    (20, "Cycle Spiral"),
    (21, "Dual Beacon"),
    (22, "Rainbow Beacon"),
    (23, "Rainbow Pinwheels"),
    (24, "Raindrops"),
    (25, "Jellybean Raindrops"),
    (26, "Hue Breathing"),
    (27, "Hue Pendulum"),
    (28, "Hue Wave"),
    (29, "Typing Heatmap"),
    (30, "Digital Rain"),
    (31, "Solid Reactive Simple"),
    (32, "Solid Reactive"),
    (33, "Solid Reactive Wide"),
    (34, "Solid Reactive Multiwide"),
    (35, "Solid Reactive Cross"),
    (36, "Solid Reactive Multicross"),
    (37, "Solid Reactive Nexus"),
    (38, "Solid Reactive Multinexus"),
    (39, "Splash"),
    (40, "Multisplash"),
    (41, "Solid Splash"),
    (42, "Solid Multisplash"),
    (43, "Pixel Rain"),
    (44, "Pixel Fractal"),
];

pub(crate) fn load_rgb_settings(
    dev_conn: &crate::hid::HidDevice,
    layout: &KeyboardLayout,
) -> RgbSettingsState {
    load_rgb_settings_for_mode(dev_conn, layout.lighting_mode.as_deref())
}

pub(crate) fn load_rgb_settings_for_mode(
    dev_conn: &crate::hid::HidDevice,
    lighting_mode: Option<&str>,
) -> RgbSettingsState {
    let mut candidates = Vec::new();
    match lighting_mode {
        Some("vialrgb") => {
            candidates.extend([RgbSupportKind::VialRgb, RgbSupportKind::QmkRgblight])
        }
        Some("qmk_rgblight") | Some("qmk_backlight_rgblight") => {
            candidates.extend([RgbSupportKind::QmkRgblight, RgbSupportKind::VialRgb]);
        }
        _ => return RgbSettingsState::default(),
    }

    // A failed preferred-protocol read must not turn echoed fallback packets
    // into confirmed backup values.
    let mut probe_failed = false;
    for kind in candidates {
        match kind {
            RgbSupportKind::VialRgb => {
                let Ok((version, max_brightness)) = dev_conn.get_vialrgb_info() else {
                    probe_failed = true;
                    continue;
                };
                if version != 1 {
                    continue;
                }
                let Ok((effect, speed, hue, saturation, brightness)) = dev_conn.get_vialrgb_mode()
                else {
                    probe_failed = true;
                    continue;
                };
                let effects_result = dev_conn.get_vialrgb_supported_effects();
                let loaded = effects_result.is_ok();
                let mut supported_effects = effects_result.unwrap_or_default();
                if !supported_effects.contains(&0) {
                    supported_effects.insert(0, 0);
                }
                let mut state = RgbSettingsState {
                    loaded: loaded && !probe_failed,
                    supported: true,
                    kind,
                    effect,
                    brightness,
                    speed,
                    hue,
                    saturation,
                    max_brightness,
                    supported_effects,
                    last_enabled_effect: effect,
                };
                if state.last_enabled_effect == 0 {
                    state.last_enabled_effect = state.fallback_effect();
                }
                return state;
            }
            RgbSupportKind::QmkRgblight => {
                let Ok(brightness) = dev_conn.get_qmk_rgblight_brightness() else {
                    probe_failed = true;
                    continue;
                };
                let Ok(effect) = dev_conn.get_qmk_rgblight_effect() else {
                    probe_failed = true;
                    continue;
                };
                let speed_result = dev_conn.get_qmk_rgblight_effect_speed();
                let color_result = dev_conn.get_qmk_rgblight_color();
                let loaded = speed_result.is_ok() && color_result.is_ok();
                let speed = speed_result.unwrap_or(0);
                let (hue, saturation) = color_result.unwrap_or((0, 0));
                let mut state = RgbSettingsState {
                    loaded: loaded && !probe_failed,
                    supported: true,
                    kind,
                    effect: effect as u16,
                    brightness,
                    speed,
                    hue,
                    saturation,
                    max_brightness: u8::MAX,
                    supported_effects: vec![],
                    last_enabled_effect: effect as u16,
                };
                if state.last_enabled_effect == 0 {
                    state.last_enabled_effect = state.fallback_effect();
                }
                return state;
            }
            RgbSupportKind::None => {}
        }
    }

    RgbSettingsState::default()
}

/// Returns true if the given Vial keycode is a QMK mouse key (0x00CD..=0x00DF).
pub(crate) fn is_mouse_keycode(kc: u16) -> bool {
    (0x00CD..=0x00DF).contains(&kc)
}

pub(crate) fn is_alt_repeat_keycode(kc: u16) -> bool {
    kc == 0x7C7A
}

#[derive(Clone, Debug)]
pub(super) enum UndoAction {
    ApplicationLayoutLayer {
        device_key: String,
        layout_id: String,
        layer: usize,
        old_keycodes: Vec<crate::keyboard::KeyBinding>,
    },
    ApplicationLayoutControl {
        device_key: String,
        layout_id: String,
        layer: usize,
        control: usize,
        old_keycode: crate::keyboard::KeyBinding,
    },
    Key {
        layer: usize,
        key_idx: usize,
        old_binding: crate::keyboard::KeyBinding,
    },
    Encoder {
        layer: usize,
        encoder_visual_idx: usize,
        old_kc: u16,
    },
    Layer {
        layer: usize,
        old: LayerSnapshot,
        requires_firmware: bool,
    },
}

/// Middle-click assignment queued while another HID write is in flight, so
/// rapid clicks are applied in order instead of being lost. `generation` pins
/// the assignment to the connection it was requested on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingMiddleClickAssignment {
    Key {
        layer: usize,
        key_idx: usize,
        binding: crate::keyboard::KeyBinding,
        generation: u64,
    },
    Encoder {
        layer: usize,
        encoder_visual_idx: usize,
        keycode: u16,
        generation: u64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyOverridePickField {
    Trigger,
    Replacement,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AltRepeatPickField {
    LastKey,
    AltKey,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainMenuTab {
    Keyboard,
    Advanced,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComboPickField {
    Trigger(usize),
    Output,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TextExpanderRuleField {
    Trigger,
    Replacement,
}

/// The Text Expander dialog about getting IBus to use the Entropy engine.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TextExpanderIbusModal {
    /// What to do on this desktop, step by step.
    Steps,
    /// Asks before GNOME's English and Russian become the Entropy sources.
    UseGnomeSources,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    AppSettings,
    ApplicationLayouts,
    MatrixTester,
    TextExpanderSetup,
    TextExpander,
    TypingTrainer,
    Macros,
    TapDance,
    AutoShift,
    Rgb,
    Display,
    LayerLeds,
    Encoders,
    Magic,
    TapHold,
    GraveEscape,
    LayoutOptions,
    Modules,
    Touchpad,
    Bluetooth,
    LiveFeatures,
    AboutDevice,
    AboutEntropy,
    Combo,
    KeyOverrides,
    AltRepeat,
    MouseKeys,
    LayoutImageExport,
}

pub(crate) const TYPING_TRAINER_DURATIONS: [u32; 4] = [15, 30, 60, 120];
pub(crate) const TYPING_TRAINER_WORD_COUNTS: [usize; 4] = [10, 25, 50, 100];
pub(crate) const TYPING_TRAINER_HISTORY_LIMIT: usize = 20;
const TYPING_TRAINER_DEFAULT_TEXT_WORDS: usize = 72;
pub(crate) use super::typing_trainer_words::{TypingTrainerLanguage, TYPING_TRAINER_LANGUAGES};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TypingTrainerMode {
    Time,
    Words,
    Symbols,
}

impl Default for TypingTrainerMode {
    fn default() -> Self {
        Self::Time
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TypingTrainerSettings {
    #[serde(default)]
    pub(crate) language: TypingTrainerLanguage,
    #[serde(default)]
    pub(crate) mode: TypingTrainerMode,
    #[serde(default)]
    pub(crate) punctuation_enabled: bool,
    #[serde(default)]
    pub(crate) numbers_enabled: bool,
    #[serde(default = "default_typing_trainer_duration_secs")]
    pub(crate) duration_secs: u32,
    #[serde(default = "default_typing_trainer_word_count")]
    pub(crate) word_count: usize,
    #[serde(default)]
    pub(crate) symbols_enabled: bool,
}

impl Default for TypingTrainerSettings {
    fn default() -> Self {
        Self {
            language: TypingTrainerLanguage::English,
            mode: TypingTrainerMode::Time,
            punctuation_enabled: false,
            numbers_enabled: false,
            duration_secs: default_typing_trainer_duration_secs(),
            word_count: default_typing_trainer_word_count(),
            symbols_enabled: false,
        }
    }
}

impl TypingTrainerSettings {
    pub(crate) fn normalized(mut self) -> Self {
        if self.mode == TypingTrainerMode::Symbols {
            self.mode = TypingTrainerMode::Words;
            self.symbols_enabled = true;
        }
        Self {
            duration_secs: if TYPING_TRAINER_DURATIONS.contains(&self.duration_secs) {
                self.duration_secs
            } else {
                default_typing_trainer_duration_secs()
            },
            word_count: if TYPING_TRAINER_WORD_COUNTS.contains(&self.word_count)
                || TYPING_TRAINER_SYMBOL_COUNTS.contains(&self.word_count)
            {
                self.word_count
            } else {
                default_typing_trainer_word_count()
            },
            ..self
        }
    }
}

pub(crate) fn default_typing_trainer_duration_secs() -> u32 {
    30
}

pub(crate) fn default_typing_trainer_word_count() -> usize {
    25
}

/// Nearest pacing count offered by the given material, so switching between
/// words and symbols keeps the user's intent instead of silently running a
/// count the dropdown cannot show.
pub(crate) fn pacing_count_for_material(count: usize, symbols_enabled: bool) -> usize {
    let presets: &[usize] = if symbols_enabled {
        &TYPING_TRAINER_SYMBOL_COUNTS
    } else {
        &TYPING_TRAINER_WORD_COUNTS
    };
    if presets.contains(&count) {
        return count;
    }
    presets
        .iter()
        .copied()
        .min_by_key(|preset| preset.abs_diff(count))
        .unwrap_or_else(default_typing_trainer_word_count)
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TypingTrainerRunRecord {
    pub(crate) finished_at_unix_secs: i64,
    pub(crate) language: TypingTrainerLanguage,
    pub(crate) mode: TypingTrainerMode,
    pub(crate) duration_secs: u32,
    pub(crate) word_count: usize,
    #[serde(default)]
    pub(crate) symbols_enabled: bool,
    pub(crate) punctuation_enabled: bool,
    pub(crate) numbers_enabled: bool,
    pub(crate) wpm: u32,
    pub(crate) accuracy_percent: u32,
    pub(crate) errors: usize,
    pub(crate) typed_chars: usize,
    pub(crate) elapsed_secs: u32,
}

impl TypingTrainerRunRecord {
    pub(crate) fn from_state(
        state: &TypingTrainerState,
        now: std::time::Instant,
        finished_at_unix_secs: i64,
    ) -> Option<Self> {
        if !state.is_finished() {
            return None;
        }

        let stats = state.stats_at(now);
        if stats.typed_chars == 0 {
            return None;
        }

        Some(Self {
            finished_at_unix_secs,
            language: state.language,
            mode: state.mode,
            duration_secs: state.duration_secs,
            word_count: state.word_count,
            symbols_enabled: state.symbols_enabled,
            punctuation_enabled: !state.symbols_enabled && state.punctuation_enabled,
            numbers_enabled: !state.symbols_enabled && state.numbers_enabled,
            wpm: stats.wpm,
            accuracy_percent: stats.accuracy.round().clamp(0.0, 100.0) as u32,
            errors: stats.errors,
            typed_chars: stats.typed_chars,
            elapsed_secs: state.elapsed_secs_at(now).ceil().max(0.0) as u32,
        })
    }

    fn matches_settings(&self, settings: TypingTrainerSettings) -> bool {
        self.language == settings.language
            && self.mode == settings.mode
            && self.symbols_enabled == settings.symbols_enabled
            && (self.symbols_enabled
                || (self.punctuation_enabled == settings.punctuation_enabled
                    && self.numbers_enabled == settings.numbers_enabled))
            && match self.mode {
                TypingTrainerMode::Time => self.duration_secs == settings.duration_secs,
                TypingTrainerMode::Words | TypingTrainerMode::Symbols => {
                    self.word_count == settings.word_count
                }
            }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TypingTrainerHistorySummary {
    pub(crate) run_count: usize,
    pub(crate) best_wpm: Option<u32>,
    pub(crate) average_wpm: Option<u32>,
    pub(crate) average_accuracy_percent: Option<u32>,
}

pub(crate) fn typing_trainer_history_summary_for_settings(
    history: &[TypingTrainerRunRecord],
    settings: TypingTrainerSettings,
) -> TypingTrainerHistorySummary {
    let settings = settings.normalized();
    let mut run_count = 0usize;
    let mut best_wpm = 0u32;
    let mut wpm_sum = 0u64;
    let mut accuracy_sum = 0u64;

    for record in history
        .iter()
        .filter(|record| record.matches_settings(settings))
    {
        run_count += 1;
        best_wpm = best_wpm.max(record.wpm);
        wpm_sum += u64::from(record.wpm);
        accuracy_sum += u64::from(record.accuracy_percent);
    }

    if run_count == 0 {
        return TypingTrainerHistorySummary::default();
    }

    let run_count_u64 = run_count as u64;
    TypingTrainerHistorySummary {
        run_count,
        best_wpm: Some(best_wpm),
        average_wpm: Some(((wpm_sum + run_count_u64 / 2) / run_count_u64) as u32),
        average_accuracy_percent: Some(((accuracy_sum + run_count_u64 / 2) / run_count_u64) as u32),
    }
}

pub(crate) fn push_typing_trainer_history(
    history: &mut Vec<TypingTrainerRunRecord>,
    record: TypingTrainerRunRecord,
) {
    history.insert(0, record);
    normalize_typing_trainer_history(history);
}

pub(crate) fn normalize_typing_trainer_history(history: &mut Vec<TypingTrainerRunRecord>) {
    for record in history.iter_mut() {
        if record.mode == TypingTrainerMode::Symbols {
            record.mode = TypingTrainerMode::Words;
            record.symbols_enabled = true;
        }
    }
    history.truncate(TYPING_TRAINER_HISTORY_LIMIT);
}

#[derive(Clone)]
pub(crate) struct TypingTrainerState {
    pub(crate) target_text: String,
    pub(crate) typed_chars: Vec<char>,
    pub(crate) language: TypingTrainerLanguage,
    pub(crate) mode: TypingTrainerMode,
    pub(crate) punctuation_enabled: bool,
    pub(crate) numbers_enabled: bool,
    pub(crate) duration_secs: u32,
    pub(crate) word_count: usize,
    pub(crate) symbols_enabled: bool,
    pub(crate) symbol_pool: Vec<char>,
    pub(crate) symbol_stats: TypingTrainerCharacterStatsMap,
    run_symbol_pool: Vec<char>,
    run_symbol_stats: TypingTrainerCharacterStatsMap,
    symbol_stats_dirty: bool,
    pub(crate) started_at: Option<std::time::Instant>,
    pub(crate) paused_at: Option<std::time::Instant>,
    pub(crate) finished_at: Option<std::time::Instant>,
    pub(crate) completed_correct_chars: usize,
    pub(crate) completed_errors: usize,
    pub(crate) completed_typed_chars: usize,
    pub(crate) run_seed: usize,
    pub(crate) text_seed: usize,
    pub(crate) history_recorded: bool,
    pub(crate) ui_hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TypingTrainerStats {
    pub(crate) wpm: u32,
    pub(crate) accuracy: f32,
    pub(crate) errors: usize,
    pub(crate) correct_chars: usize,
    pub(crate) typed_chars: usize,
}

impl Default for TypingTrainerState {
    fn default() -> Self {
        Self::from_settings(TypingTrainerSettings::default())
    }
}

impl TypingTrainerState {
    pub(crate) fn from_settings(settings: TypingTrainerSettings) -> Self {
        let settings = settings.normalized();
        let text_seed = 0;
        let target_text = if settings.symbols_enabled {
            String::new()
        } else {
            match settings.mode {
                TypingTrainerMode::Time => typing_trainer_text_for_language(
                    text_seed,
                    settings.language,
                    settings.punctuation_enabled,
                    settings.numbers_enabled,
                ),
                TypingTrainerMode::Words => typing_trainer_text_for_word_count(
                    text_seed,
                    settings.word_count,
                    settings.language,
                    settings.punctuation_enabled,
                    settings.numbers_enabled,
                ),
                TypingTrainerMode::Symbols => String::new(),
            }
        };
        Self {
            target_text,
            typed_chars: Vec::new(),
            language: settings.language,
            mode: settings.mode,
            punctuation_enabled: settings.punctuation_enabled,
            numbers_enabled: settings.numbers_enabled,
            duration_secs: settings.duration_secs,
            word_count: settings.word_count,
            symbols_enabled: settings.symbols_enabled,
            symbol_pool: Vec::new(),
            symbol_stats: TypingTrainerCharacterStatsMap::new(),
            run_symbol_pool: Vec::new(),
            run_symbol_stats: TypingTrainerCharacterStatsMap::new(),
            symbol_stats_dirty: false,
            started_at: None,
            paused_at: None,
            finished_at: None,
            completed_correct_chars: 0,
            completed_errors: 0,
            completed_typed_chars: 0,
            run_seed: text_seed,
            text_seed,
            history_recorded: false,
            ui_hidden: false,
        }
    }

    pub(crate) fn settings(&self) -> TypingTrainerSettings {
        TypingTrainerSettings {
            language: self.language,
            mode: self.mode,
            punctuation_enabled: self.punctuation_enabled,
            numbers_enabled: self.numbers_enabled,
            duration_secs: self.duration_secs,
            word_count: self.word_count,
            symbols_enabled: self.symbols_enabled,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.start_run(self.text_seed.wrapping_add(17));
    }

    fn start_run(&mut self, text_seed: usize) {
        self.run_seed = text_seed;
        self.text_seed = text_seed;
        self.run_symbol_pool.clone_from(&self.symbol_pool);
        self.run_symbol_stats.clone_from(&self.symbol_stats);
        self.target_text = self.new_target_text();
        self.clear_progress();
    }

    pub(crate) fn retry(&mut self) {
        let run_source_invalid = self.is_symbol_training()
            && self
                .run_symbol_pool
                .iter()
                .any(|symbol| self.symbol_pool.binary_search(symbol).is_err());
        if run_source_invalid {
            self.start_run(self.run_seed);
            return;
        }
        self.text_seed = self.run_seed;
        self.target_text = self.new_target_text();
        self.clear_progress();
    }

    fn clear_progress(&mut self) {
        self.typed_chars.clear();
        self.started_at = None;
        self.paused_at = None;
        self.finished_at = None;
        self.completed_correct_chars = 0;
        self.completed_errors = 0;
        self.completed_typed_chars = 0;
        self.history_recorded = false;
        self.ui_hidden = false;
    }

    pub(crate) fn set_mode(&mut self, mode: TypingTrainerMode) {
        if self.mode != mode {
            self.mode = mode;
            self.reset();
        }
    }

    pub(crate) fn set_language(&mut self, language: TypingTrainerLanguage) {
        if self.language != language {
            self.language = language;
            self.reset();
        }
    }

    pub(crate) fn set_punctuation_enabled(&mut self, enabled: bool) {
        if self.punctuation_enabled != enabled {
            self.punctuation_enabled = enabled;
            self.reset();
        }
    }

    pub(crate) fn set_numbers_enabled(&mut self, enabled: bool) {
        if self.numbers_enabled != enabled {
            self.numbers_enabled = enabled;
            self.reset();
        }
    }

    pub(crate) fn set_duration(&mut self, duration_secs: u32) {
        if self.duration_secs != duration_secs {
            self.duration_secs = duration_secs;
            self.reset();
        }
    }

    pub(crate) fn set_word_count(&mut self, word_count: usize) {
        let word_count = word_count.max(1);
        if self.word_count != word_count {
            self.word_count = word_count;
            self.reset();
        }
    }

    pub(crate) fn is_symbol_training(&self) -> bool {
        self.symbols_enabled
    }

    pub(crate) fn set_symbols_enabled(&mut self, enabled: bool) {
        if self.symbols_enabled != enabled {
            self.symbols_enabled = enabled;
            // Words and symbols are paced by different count presets, so a count
            // carried over from the other material would leave the dropdown
            // showing a value the run does not use.
            self.word_count = pacing_count_for_material(self.word_count, enabled);
            self.reset();
        }
    }

    /// Replaces the pool of characters the loaded layout can type.
    ///
    /// Removing a character used by the frozen run source restarts the exercise
    /// so it never keeps asking for output the keyboard no longer types. Other
    /// live-pool changes leave a run in progress alone, because layers keep
    /// arriving in the background right after a device connects and would
    /// otherwise wipe the session.
    pub(crate) fn set_symbol_pool(&mut self, mut symbols: Vec<char>) {
        symbols.sort_unstable();
        symbols.dedup();
        if self.symbol_pool == symbols {
            return;
        }
        let run_source_invalid = self
            .run_symbol_pool
            .iter()
            .any(|symbol| symbols.binary_search(symbol).is_err());
        self.symbol_pool = symbols;
        if self.is_symbol_training()
            && self.finished_at.is_none()
            && (self.started_at.is_none() || run_source_invalid)
        {
            self.start_run(self.text_seed);
        }
    }

    /// Restores adaptive statistics persisted from earlier sessions.
    pub(crate) fn set_symbol_stats(&mut self, stats: TypingTrainerCharacterStatsMap) {
        self.symbol_stats = stats;
        self.run_symbol_stats.clone_from(&self.symbol_stats);
        self.symbol_stats_dirty = false;
    }

    pub(crate) fn record_symbol_attempt(&mut self, expected: char, was_error: bool) {
        record_symbol_attempt(&mut self.symbol_stats, expected, was_error);
        self.symbol_stats_dirty = true;
    }

    /// Whether attempts were recorded since the statistics were last persisted.
    /// Sessions are abandoned far more often than they are finished, so the
    /// adaptive weights have to survive without a completed run.
    #[cfg(test)]
    pub(crate) fn symbol_stats_unsaved(&self) -> bool {
        self.symbol_stats_dirty
    }

    pub(crate) fn persist_symbol_stats(
        &mut self,
        save: impl FnOnce(&TypingTrainerCharacterStatsMap) -> Result<(), String>,
    ) -> Result<(), String> {
        if !self.symbol_stats_dirty {
            return Ok(());
        }
        save(&self.symbol_stats)?;
        self.symbol_stats_dirty = false;
        Ok(())
    }

    pub(crate) fn expected_char(&self) -> Option<char> {
        self.target_text.chars().nth(self.typed_chars.len())
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }

    pub(crate) fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub(crate) fn pause_if_running(&mut self, now: std::time::Instant) -> bool {
        if self.started_at.is_none() || self.finished_at.is_some() || self.paused_at.is_some() {
            return false;
        }
        if self.mode == TypingTrainerMode::Time
            && self.elapsed_secs_at(now) >= self.duration_secs as f32
        {
            self.finished_at = Some(now);
        } else {
            self.paused_at = Some(now);
        }
        true
    }

    pub(crate) fn resume_if_paused(&mut self, now: std::time::Instant) {
        let Some(paused_at) = self.paused_at.take() else {
            return;
        };
        if let Some(started_at) = self.started_at {
            self.started_at = Some(started_at + now.saturating_duration_since(paused_at));
        }
    }

    pub(crate) fn type_char(&mut self, ch: char, now: std::time::Instant) {
        if self.is_finished()
            || !typing_trainer_accepts_char(ch)
            || (self.is_symbol_training() && self.symbol_pool.is_empty())
        {
            return;
        }
        self.resume_if_paused(now);
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
        if self.typed_chars.len() < self.target_text.chars().count() {
            // Adaptive weights may only count keystrokes the run actually
            // consumes: recording ahead of the guards above would let rejected
            // characters and post-timer input inflate one symbol's error rate
            // and permanently over-sample it.
            if self.is_symbol_training() {
                if let Some(expected) = self.expected_char() {
                    self.record_symbol_attempt(expected, expected != ch);
                }
            }
            self.typed_chars.push(ch);
        }
        if self.typed_chars.len() >= self.target_text.chars().count() {
            if self.mode == TypingTrainerMode::Time {
                self.advance_to_next_text();
            } else {
                self.finish(now);
            }
        }
    }

    pub(crate) fn finish(&mut self, now: std::time::Instant) {
        if self.finished_at.is_some() {
            return;
        }
        self.resume_if_paused(now);
        self.started_at.get_or_insert(now);
        self.finished_at = Some(now);
        self.ui_hidden = false;
    }

    pub(crate) fn history_record_pending(&self) -> bool {
        self.finished_at.is_some() && !self.history_recorded
    }

    pub(crate) fn mark_history_recorded(&mut self) {
        self.history_recorded = true;
    }

    pub(crate) fn extend_target_text(&mut self) {
        if self.mode == TypingTrainerMode::Words {
            return;
        }
        self.text_seed = self.text_seed.wrapping_add(17);
        if self.is_symbol_training() {
            self.target_text.push_str(&weighted_symbol_text(
                &self.run_symbol_pool,
                self.word_count,
                &self.run_symbol_stats,
                self.text_seed,
            ));
            return;
        }
        if !self.target_text.is_empty() {
            self.target_text.push(' ');
        }
        self.target_text.push_str(&typing_trainer_text_for_language(
            self.text_seed,
            self.language,
            self.punctuation_enabled,
            self.numbers_enabled,
        ));
    }

    pub(crate) fn backspace(&mut self) {
        if self.is_finished() {
            return;
        }
        self.typed_chars.pop();
    }

    pub(crate) fn elapsed_secs_at(&self, now: std::time::Instant) -> f32 {
        let Some(started_at) = self.started_at else {
            return 0.0;
        };
        let end = self.finished_at.or(self.paused_at).unwrap_or(now);
        end.saturating_duration_since(started_at).as_secs_f32()
    }

    pub(crate) fn remaining_secs_at(&mut self, now: std::time::Instant) -> u32 {
        if self.mode == TypingTrainerMode::Words {
            return self.duration_secs;
        }
        let elapsed = self.elapsed_secs_at(now);
        if self.started_at.is_some() && elapsed >= self.duration_secs as f32 {
            self.finished_at.get_or_insert(now);
            return 0;
        }
        (self.duration_secs as f32 - elapsed).ceil().max(0.0) as u32
    }

    pub(crate) fn stats_at(&self, now: std::time::Instant) -> TypingTrainerStats {
        let current_stats = typing_trainer_stats(
            &self.target_text,
            &self.typed_chars,
            self.elapsed_secs_at(now),
        );
        let typed_chars = self.completed_typed_chars + current_stats.typed_chars;
        let correct_chars = self.completed_correct_chars + current_stats.correct_chars;
        let errors = self.completed_errors + current_stats.errors;
        let accuracy = if typed_chars == 0 {
            100.0
        } else {
            correct_chars as f32 / typed_chars as f32 * 100.0
        };
        let minutes = (self.elapsed_secs_at(now) / 60.0).max(1.0 / 60.0);
        let wpm = ((correct_chars as f32 / 5.0) / minutes).round() as u32;

        TypingTrainerStats {
            wpm,
            accuracy,
            errors,
            correct_chars,
            typed_chars,
        }
    }

    pub(crate) fn word_progress(&self) -> (usize, usize) {
        (
            typing_trainer_completed_words(&self.target_text, self.typed_chars.len())
                .min(self.word_count),
            self.word_count,
        )
    }

    fn new_target_text(&self) -> String {
        if self.is_symbol_training() {
            return weighted_symbol_text(
                &self.run_symbol_pool,
                self.word_count,
                &self.run_symbol_stats,
                self.text_seed,
            );
        }
        match self.mode {
            TypingTrainerMode::Time => typing_trainer_text_for_language(
                self.text_seed,
                self.language,
                self.punctuation_enabled,
                self.numbers_enabled,
            ),
            TypingTrainerMode::Words => typing_trainer_text_for_word_count(
                self.text_seed,
                self.word_count,
                self.language,
                self.punctuation_enabled,
                self.numbers_enabled,
            ),
            TypingTrainerMode::Symbols => String::new(),
        }
    }

    fn advance_to_next_text(&mut self) {
        let stats = typing_trainer_stats(&self.target_text, &self.typed_chars, 0.0);
        self.completed_correct_chars += stats.correct_chars;
        self.completed_errors += stats.errors;
        self.completed_typed_chars += stats.typed_chars;
        self.text_seed = self.text_seed.wrapping_add(17);
        self.target_text = self.new_target_text();
        self.typed_chars.clear();
    }
}

fn typing_trainer_text_for_language(
    seed: usize,
    language: TypingTrainerLanguage,
    punctuation_enabled: bool,
    numbers_enabled: bool,
) -> String {
    typing_trainer_text_for_word_count(
        seed,
        TYPING_TRAINER_DEFAULT_TEXT_WORDS,
        language,
        punctuation_enabled,
        numbers_enabled,
    )
}

fn typing_trainer_text_for_word_count(
    seed: usize,
    word_count: usize,
    language: TypingTrainerLanguage,
    punctuation_enabled: bool,
    numbers_enabled: bool,
) -> String {
    let mut words = Vec::with_capacity(word_count);
    let len = super::typing_trainer_words::word_count(language);
    for i in 0..word_count {
        let mut word = if numbers_enabled && typing_trainer_should_insert_number(seed, i) {
            typing_trainer_number_token(seed, i)
        } else {
            let idx = seed.wrapping_add(i * 29).wrapping_add((i / 7) * 11) % len;
            super::typing_trainer_words::word_at(language, idx).to_owned()
        };
        if punctuation_enabled && typing_trainer_should_append_punctuation(seed, i, word_count) {
            word.push(typing_trainer_punctuation_mark(seed, i));
        }
        words.push(word);
    }
    words.join(" ")
}

fn typing_trainer_should_insert_number(seed: usize, idx: usize) -> bool {
    idx > 0 && idx % 8 == seed % 8
}

fn typing_trainer_number_token(seed: usize, idx: usize) -> String {
    let value = seed
        .wrapping_mul(37)
        .wrapping_add(idx.wrapping_mul(97))
        .wrapping_add((idx / 5).wrapping_mul(19));
    match seed.wrapping_add(idx) % 4 {
        0 => (value % 10).to_string(),
        1 => (10 + value % 90).to_string(),
        2 => (100 + value % 900).to_string(),
        _ => (1000 + value % 9000).to_string(),
    }
}

fn typing_trainer_should_append_punctuation(seed: usize, idx: usize, word_count: usize) -> bool {
    idx + 1 < word_count && seed.wrapping_add(idx * 17).wrapping_add(idx / 4) % 5 == 0
}

fn typing_trainer_punctuation_mark(seed: usize, idx: usize) -> char {
    const MARKS: [char; 8] = [',', '.', '.', '?', '!', ';', ':', ','];
    MARKS[seed.wrapping_add(idx * 7).wrapping_add(idx / 2) % MARKS.len()]
}

fn typing_trainer_completed_words(target_text: &str, typed_len: usize) -> usize {
    if typed_len == 0 {
        return 0;
    }
    let mut completed_words = 0;
    let mut in_word = false;
    let mut word_end = 0;
    for (idx, ch) in target_text.chars().enumerate() {
        if ch.is_whitespace() {
            if in_word && typed_len >= word_end {
                completed_words += 1;
            }
            in_word = false;
        } else {
            in_word = true;
            word_end = idx + 1;
        }
    }
    if in_word && typed_len >= word_end {
        completed_words += 1;
    }
    completed_words
}

pub(crate) fn typing_trainer_accepts_char(ch: char) -> bool {
    ch == ' '
        || ch.is_alphanumeric()
        || ch.is_ascii_punctuation()
        // Typographic characters of the word lists plus the non-ASCII symbols a
        // layout can put into the symbol pool. Anything the pool may contain has
        // to be accepted here, otherwise the exercise stalls on that character.
        || matches!(ch, '«' | '»' | '—' | '–' | '…' | '№')
}

pub(crate) fn typing_trainer_stats(
    target_text: &str,
    typed_chars: &[char],
    elapsed_secs: f32,
) -> TypingTrainerStats {
    let mut correct_chars = 0;
    let mut errors = 0;
    for (typed, target) in typed_chars.iter().zip(target_text.chars()) {
        if *typed == target {
            correct_chars += 1;
        } else {
            errors += 1;
        }
    }
    errors += typed_chars
        .len()
        .saturating_sub(target_text.chars().count());

    let typed_count = typed_chars.len();
    let accuracy = if typed_count == 0 {
        100.0
    } else {
        correct_chars as f32 / typed_count as f32 * 100.0
    };
    let minutes = (elapsed_secs / 60.0).max(1.0 / 60.0);
    let wpm = ((correct_chars as f32 / 5.0) / minutes).round() as u32;

    TypingTrainerStats {
        wpm,
        accuracy,
        errors,
        correct_chars,
        typed_chars: typed_count,
    }
}

#[cfg(test)]
mod typing_trainer_tests {
    use super::*;

    #[test]
    fn typing_trainer_stats_count_wpm_accuracy_and_errors() {
        let typed: Vec<char> = "hello worx".chars().collect();
        let stats = typing_trainer_stats("hello world", &typed, 30.0);

        assert_eq!(stats.correct_chars, 9);
        assert_eq!(stats.typed_chars, 10);
        assert_eq!(stats.errors, 1);
        assert_eq!(stats.wpm, 4);
        assert!((stats.accuracy - 90.0).abs() < f32::EPSILON);
    }

    #[test]
    fn typing_trainer_reset_generates_new_text_and_clears_progress() {
        let mut state = TypingTrainerState::default();
        let first_text = state.target_text.clone();
        state.typed_chars = "about".chars().collect();
        state.started_at = Some(std::time::Instant::now());
        state.paused_at = Some(std::time::Instant::now());
        state.completed_correct_chars = 20;
        state.completed_errors = 1;
        state.completed_typed_chars = 21;
        state.history_recorded = true;
        state.ui_hidden = true;

        state.reset();

        assert_ne!(state.target_text, first_text);
        assert!(state.typed_chars.is_empty());
        assert!(state.started_at.is_none());
        assert!(state.paused_at.is_none());
        assert!(state.finished_at.is_none());
        assert_eq!(state.completed_correct_chars, 0);
        assert_eq!(state.completed_errors, 0);
        assert_eq!(state.completed_typed_chars, 0);
        assert!(!state.history_recorded);
        assert!(!state.punctuation_enabled);
        assert!(!state.numbers_enabled);
        assert_eq!(state.language, TypingTrainerLanguage::English);
        assert_eq!(state.mode, TypingTrainerMode::Time);
        assert_eq!(state.word_count, 25);
        assert!(!state.ui_hidden);
    }

    #[test]
    fn typing_trainer_from_settings_uses_persisted_choices() {
        let state = TypingTrainerState::from_settings(TypingTrainerSettings {
            language: TypingTrainerLanguage::Russian,
            mode: TypingTrainerMode::Words,
            punctuation_enabled: true,
            numbers_enabled: true,
            duration_secs: 60,
            word_count: 50,
            symbols_enabled: false,
        });

        assert_eq!(state.language, TypingTrainerLanguage::Russian);
        assert_eq!(state.mode, TypingTrainerMode::Words);
        assert!(state.punctuation_enabled);
        assert!(state.numbers_enabled);
        assert_eq!(state.duration_secs, 60);
        assert_eq!(state.word_count, 50);
        assert_eq!(state.target_text.split_whitespace().count(), 50);
    }

    #[test]
    fn symbol_mode_generates_text_from_the_current_layout_symbols() {
        let settings = TypingTrainerSettings {
            mode: TypingTrainerMode::Symbols,
            word_count: 25,
            ..TypingTrainerSettings::default()
        };
        let mut state = TypingTrainerState::from_settings(settings);

        state.set_symbol_pool(vec!['a', '!']);

        assert_eq!(state.target_text.chars().count(), 25);
        assert!(state.target_text.chars().all(|ch| matches!(ch, 'a' | '!')));
    }

    #[test]
    fn empty_symbol_pool_does_not_start_or_finish_a_run() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            mode: TypingTrainerMode::Words,
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(Vec::new());

        state.type_char('a', std::time::Instant::now());

        assert!(state.target_text.is_empty());
        assert!(state.started_at.is_none());
        assert!(!state.is_finished());
    }

    #[test]
    fn switching_material_moves_the_count_to_a_preset_the_material_offers() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            mode: TypingTrainerMode::Words,
            word_count: 10,
            ..TypingTrainerSettings::default()
        });

        state.set_symbols_enabled(true);
        assert_eq!(state.word_count, 25);

        state.set_word_count(100);
        state.set_symbols_enabled(false);
        assert_eq!(state.word_count, 100);
    }

    #[test]
    fn a_late_arriving_layer_does_not_wipe_a_running_symbol_session() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', '!']);
        let started_at = std::time::Instant::now();
        state.type_char('a', started_at);
        let text = state.target_text.clone();

        state.set_symbol_pool(vec!['a', '!', '?']);

        assert_eq!(state.target_text, text);
        assert_eq!(state.typed_chars.len(), 1);
        assert_eq!(state.started_at, Some(started_at));

        state.set_symbol_pool(vec!['a', '!']);

        assert_eq!(state.target_text, text);
        assert_eq!(state.typed_chars.len(), 1);
        assert_eq!(state.started_at, Some(started_at));
    }

    #[test]
    fn removing_available_symbols_restarts_a_running_symbol_session() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', '!']);
        let started_at = std::time::Instant::now();
        state.type_char(
            state.expected_char().expect("symbol run has a target"),
            started_at,
        );

        state.set_symbol_pool(vec!['?']);

        assert!(state.target_text.chars().all(|symbol| symbol == '?'));
        assert!(state.typed_chars.is_empty());
        assert!(state.started_at.is_none());
        assert!(state.finished_at.is_none());
    }

    #[test]
    fn symbol_pool_shrink_preserves_a_finished_result_until_retry() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', '!']);
        let now = std::time::Instant::now();
        let expected = state.expected_char().expect("symbol run has a target");
        state.type_char(expected, now);
        state.finish(now + std::time::Duration::from_secs(1));
        let finished_text = state.target_text.clone();
        let finished_input = state.typed_chars.clone();

        state.set_symbol_pool(vec!['?']);

        assert_eq!(state.target_text, finished_text);
        assert_eq!(state.typed_chars, finished_input);
        assert!(state.is_finished());
        assert!(state.history_record_pending());

        state.retry();

        assert!(state.target_text.chars().all(|symbol| symbol == '?'));
        assert!(state.typed_chars.is_empty());
        assert!(state.started_at.is_none());
        assert!(!state.history_record_pending());
    }

    #[test]
    fn statistics_stay_dirty_until_persistence_succeeds() {
        let mut state = TypingTrainerState::default();
        assert!(!state.symbol_stats_unsaved());

        state.record_symbol_attempt('!', true);
        assert!(state.symbol_stats_unsaved());

        let error = state
            .persist_symbol_stats(|_| Err("storage unavailable".to_owned()))
            .expect_err("failed persistence must be reported");
        assert_eq!(error, "storage unavailable");
        assert!(state.symbol_stats_unsaved());

        state.persist_symbol_stats(|_| Ok(())).unwrap();
        assert!(!state.symbol_stats_unsaved());

        let mut clean_state_called_writer = false;
        state
            .persist_symbol_stats(|_| {
                clean_state_called_writer = true;
                Ok(())
            })
            .unwrap();
        assert!(!clean_state_called_writer);
    }

    #[test]
    fn discarded_keystrokes_stay_out_of_the_adaptive_statistics() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', '!']);
        let now = std::time::Instant::now();
        let expected = state.expected_char().expect("symbol run has a target text");

        // A character the trainer refuses never advances the run.
        state.type_char('€', now);
        assert!(!state.symbol_stats_unsaved());
        assert!(state.typed_chars.is_empty());

        state.type_char(expected, now);
        assert!(state.symbol_stats_unsaved());
        state.persist_symbol_stats(|_| Ok(())).unwrap();

        // Input landing after the run ended has no expected character left.
        state.finish(now);
        state.type_char('a', now);
        assert!(!state.symbol_stats_unsaved());
    }

    #[test]
    fn typing_trainer_accepts_the_number_sign_of_the_russian_layout() {
        assert!(typing_trainer_accepts_char('№'));
    }

    #[test]
    fn legacy_symbol_mode_normalizes_to_symbol_material_with_count_pacing() {
        let settings = TypingTrainerSettings {
            mode: TypingTrainerMode::Symbols,
            ..TypingTrainerSettings::default()
        }
        .normalized();

        assert_eq!(settings.mode, TypingTrainerMode::Words);
        assert!(settings.symbols_enabled);
    }

    #[test]
    fn disabling_symbols_restores_saved_text_options() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            punctuation_enabled: true,
            numbers_enabled: true,
            ..TypingTrainerSettings::default()
        });

        state.set_symbols_enabled(true);
        state.set_symbols_enabled(false);

        assert!(state.punctuation_enabled);
        assert!(state.numbers_enabled);
    }

    #[test]
    fn time_based_symbol_training_extends_with_symbols_only() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            mode: TypingTrainerMode::Time,
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', '!']);

        state.extend_target_text();

        assert!(state.target_text.chars().all(|ch| matches!(ch, 'a' | '!')));
    }

    #[test]
    fn typing_trainer_retry_keeps_same_text_and_clears_progress() {
        let mut state = TypingTrainerState::default();
        let text = state.target_text.clone();
        let start = std::time::Instant::now();
        state.type_char('a', start);
        state.finish(start + std::time::Duration::from_secs(5));

        state.retry();

        assert_eq!(state.target_text, text);
        assert!(state.typed_chars.is_empty());
        assert!(state.started_at.is_none());
        assert!(state.finished_at.is_none());
    }

    #[test]
    fn typing_trainer_retry_rewinds_time_mode_sequence() {
        let mut state = TypingTrainerState::default();
        let first_text = state.target_text.clone();
        let now = std::time::Instant::now();

        for ch in first_text.chars() {
            state.type_char(ch, now);
        }
        assert_ne!(state.target_text, first_text);

        state.finish(now + std::time::Duration::from_secs(10));
        state.retry();

        assert_eq!(state.target_text, first_text);
        assert!(state.typed_chars.is_empty());
    }

    #[test]
    fn symbol_retry_reuses_the_statistics_snapshot_from_the_original_run() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            word_count: 100,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', 'b']);
        let first_text = state.target_text.clone();

        for _ in 0..100 {
            state.record_symbol_attempt('b', true);
        }
        assert_ne!(
            weighted_symbol_text(
                &state.symbol_pool,
                state.word_count,
                &state.symbol_stats,
                state.run_seed,
            ),
            first_text,
            "test setup must make live adaptive statistics change the sequence"
        );

        state.retry();

        assert_eq!(state.target_text, first_text);
        assert!(state.typed_chars.is_empty());
        assert!(state.started_at.is_none());
    }

    #[test]
    fn time_based_symbol_retry_replays_the_same_sequence_of_chunks() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            mode: TypingTrainerMode::Time,
            symbols_enabled: true,
            word_count: 25,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', 'b']);
        let now = std::time::Instant::now();
        let first_chunk = state.target_text.clone();
        for symbol in first_chunk.chars() {
            state.type_char(symbol, now);
        }
        let second_chunk = state.target_text.clone();
        for _ in 0..100 {
            state.record_symbol_attempt('b', true);
        }
        state.finish(now + std::time::Duration::from_secs(1));

        state.retry();
        assert_eq!(state.target_text, first_chunk);
        for symbol in first_chunk.chars() {
            state.type_char(symbol, now);
        }

        assert_eq!(state.target_text, second_chunk);
    }

    #[test]
    fn a_new_symbol_run_uses_the_latest_adaptive_statistics() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            symbols_enabled: true,
            word_count: 100,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['a', 'b']);
        for _ in 0..100 {
            state.record_symbol_attempt('b', true);
        }
        let next_seed = state.text_seed.wrapping_add(17);
        let expected = weighted_symbol_text(
            &state.symbol_pool,
            state.word_count,
            &state.symbol_stats,
            next_seed,
        );

        state.reset();

        assert_eq!(state.target_text, expected);
    }

    #[test]
    fn typing_trainer_finished_stats_are_stable() {
        let mut state = TypingTrainerState::default();
        let start = std::time::Instant::now();
        state.type_char('a', start);
        state.finish(start + std::time::Duration::from_secs(10));

        let finished_stats = state.stats_at(start + std::time::Duration::from_secs(10));
        let later_stats = state.stats_at(start + std::time::Duration::from_secs(60));

        assert_eq!(later_stats, finished_stats);
    }

    #[test]
    fn typing_trainer_finished_record_contains_run_result() {
        let mut state = TypingTrainerState::default();
        let start = std::time::Instant::now();
        state.type_char('a', start);
        state.finish(start + std::time::Duration::from_secs(10));

        let record = TypingTrainerRunRecord::from_state(
            &state,
            start + std::time::Duration::from_secs(20),
            1_700_000_000,
        )
        .expect("finished run should produce a history record");

        assert_eq!(record.finished_at_unix_secs, 1_700_000_000);
        assert_eq!(record.language, TypingTrainerLanguage::English);
        assert_eq!(record.mode, TypingTrainerMode::Time);
        assert_eq!(record.wpm, state.stats_at(start).wpm);
        assert_eq!(record.errors, state.stats_at(start).errors);
        assert_eq!(record.typed_chars, 1);
        assert_eq!(record.elapsed_secs, 10);
    }

    #[test]
    fn symbol_history_record_omits_hidden_text_material_flags() {
        let mut state = TypingTrainerState::from_settings(TypingTrainerSettings {
            mode: TypingTrainerMode::Words,
            punctuation_enabled: true,
            numbers_enabled: true,
            symbols_enabled: true,
            ..TypingTrainerSettings::default()
        });
        state.set_symbol_pool(vec!['!']);
        let now = std::time::Instant::now();
        state.type_char('!', now);
        state.finish(now + std::time::Duration::from_secs(1));

        let record = TypingTrainerRunRecord::from_state(
            &state,
            now + std::time::Duration::from_secs(1),
            1_700_000_000,
        )
        .expect("finished symbol run should produce a history record");

        assert!(record.symbols_enabled);
        assert!(!record.punctuation_enabled);
        assert!(!record.numbers_enabled);
    }

    #[test]
    fn typing_trainer_empty_finished_run_has_no_history_record() {
        let mut state = TypingTrainerState::default();
        let now = std::time::Instant::now();

        state.finish(now);

        assert!(TypingTrainerRunRecord::from_state(&state, now, 1_700_000_000).is_none());
    }

    #[test]
    fn typing_trainer_history_keeps_newest_runs_under_limit() {
        let mut history = Vec::new();
        for idx in 0..(TYPING_TRAINER_HISTORY_LIMIT + 3) {
            push_typing_trainer_history(
                &mut history,
                TypingTrainerRunRecord {
                    finished_at_unix_secs: idx as i64,
                    language: TypingTrainerLanguage::English,
                    mode: TypingTrainerMode::Time,
                    duration_secs: 30,
                    word_count: 25,
                    symbols_enabled: false,
                    punctuation_enabled: false,
                    numbers_enabled: false,
                    wpm: idx as u32,
                    accuracy_percent: 100,
                    errors: 0,
                    typed_chars: 10,
                    elapsed_secs: 30,
                },
            );
        }

        assert_eq!(history.len(), TYPING_TRAINER_HISTORY_LIMIT);
        assert_eq!(
            history.first().map(|record| record.finished_at_unix_secs),
            Some((TYPING_TRAINER_HISTORY_LIMIT + 2) as i64)
        );
        assert_eq!(
            history.last().map(|record| record.finished_at_unix_secs),
            Some(3)
        );
    }

    #[test]
    fn typing_trainer_history_summary_filters_current_settings() {
        let settings = TypingTrainerSettings {
            language: TypingTrainerLanguage::English,
            mode: TypingTrainerMode::Time,
            punctuation_enabled: true,
            numbers_enabled: false,
            duration_secs: 30,
            word_count: 25,
            symbols_enabled: false,
        };
        let history = vec![
            TypingTrainerRunRecord {
                finished_at_unix_secs: 1,
                language: TypingTrainerLanguage::English,
                mode: TypingTrainerMode::Time,
                duration_secs: 30,
                word_count: 25,
                symbols_enabled: false,
                punctuation_enabled: true,
                numbers_enabled: false,
                wpm: 42,
                accuracy_percent: 96,
                errors: 2,
                typed_chars: 100,
                elapsed_secs: 30,
            },
            TypingTrainerRunRecord {
                finished_at_unix_secs: 2,
                language: TypingTrainerLanguage::English,
                mode: TypingTrainerMode::Time,
                duration_secs: 30,
                word_count: 25,
                symbols_enabled: false,
                punctuation_enabled: true,
                numbers_enabled: false,
                wpm: 50,
                accuracy_percent: 98,
                errors: 1,
                typed_chars: 120,
                elapsed_secs: 30,
            },
            TypingTrainerRunRecord {
                finished_at_unix_secs: 3,
                language: TypingTrainerLanguage::English,
                mode: TypingTrainerMode::Time,
                duration_secs: 60,
                word_count: 25,
                symbols_enabled: false,
                punctuation_enabled: true,
                numbers_enabled: false,
                wpm: 80,
                accuracy_percent: 100,
                errors: 0,
                typed_chars: 250,
                elapsed_secs: 60,
            },
        ];

        let summary = typing_trainer_history_summary_for_settings(&history, settings);

        assert_eq!(
            summary,
            TypingTrainerHistorySummary {
                run_count: 2,
                best_wpm: Some(50),
                average_wpm: Some(46),
                average_accuracy_percent: Some(97),
            }
        );
    }

    #[test]
    fn symbol_history_summary_ignores_hidden_text_material_flags() {
        let settings = TypingTrainerSettings {
            language: TypingTrainerLanguage::English,
            mode: TypingTrainerMode::Words,
            punctuation_enabled: false,
            numbers_enabled: false,
            duration_secs: 30,
            word_count: 25,
            symbols_enabled: true,
        };
        let legacy_record = TypingTrainerRunRecord {
            finished_at_unix_secs: 1,
            language: TypingTrainerLanguage::English,
            mode: TypingTrainerMode::Words,
            duration_secs: 30,
            word_count: 25,
            symbols_enabled: true,
            punctuation_enabled: true,
            numbers_enabled: true,
            wpm: 40,
            accuracy_percent: 90,
            errors: 2,
            typed_chars: 25,
            elapsed_secs: 10,
        };
        let mut current_record = legacy_record.clone();
        current_record.finished_at_unix_secs = 2;
        current_record.punctuation_enabled = false;
        current_record.numbers_enabled = false;
        current_record.wpm = 60;
        current_record.accuracy_percent = 100;
        let mut russian_record = current_record.clone();
        russian_record.language = TypingTrainerLanguage::Russian;
        russian_record.wpm = 100;
        let mut wrong_count_record = current_record.clone();
        wrong_count_record.word_count = 50;
        wrong_count_record.wpm = 100;

        let summary = typing_trainer_history_summary_for_settings(
            &[
                legacy_record,
                current_record,
                russian_record,
                wrong_count_record,
            ],
            settings,
        );

        assert_eq!(summary.run_count, 2);
        assert_eq!(summary.best_wpm, Some(60));
        assert_eq!(summary.average_wpm, Some(50));
        assert_eq!(summary.average_accuracy_percent, Some(95));
    }

    #[test]
    fn typing_trainer_generates_next_text_when_current_text_is_complete() {
        let mut state = TypingTrainerState::default();
        let first_text = state.target_text.clone();
        let now = std::time::Instant::now();

        for ch in first_text.chars() {
            state.type_char(ch, now);
        }

        assert_ne!(state.target_text, first_text);
        assert!(state.typed_chars.is_empty());
        assert!(state.finished_at.is_none());
        assert_eq!(state.completed_correct_chars, first_text.chars().count());
        assert_eq!(state.completed_errors, 0);
        assert_eq!(state.completed_typed_chars, first_text.chars().count());
    }

    #[test]
    fn typing_trainer_extends_target_text_without_clearing_progress() {
        let mut state = TypingTrainerState::default();
        let first_text = state.target_text.clone();
        state.typed_chars = "about".chars().collect();

        state.extend_target_text();

        assert!(state.target_text.starts_with(&format!("{first_text} ")));
        assert!(state.target_text.chars().count() > first_text.chars().count());
        assert_eq!(state.typed_chars, "about".chars().collect::<Vec<_>>());
        assert!(state.started_at.is_none());
        assert!(state.finished_at.is_none());
    }

    #[test]
    fn typing_trainer_pause_freezes_elapsed_until_typing_resumes() {
        let mut state = TypingTrainerState::default();
        let start = std::time::Instant::now();
        let pause_at = start + std::time::Duration::from_secs(5);
        let resume_at = start + std::time::Duration::from_secs(20);

        state.type_char('a', start);
        state.pause_if_running(pause_at);

        assert!(state.is_paused());
        assert_eq!(state.elapsed_secs_at(resume_at), 5.0);
        assert_eq!(state.remaining_secs_at(resume_at), state.duration_secs - 5);

        state.type_char('b', resume_at);

        assert!(!state.is_paused());
        assert_eq!(state.elapsed_secs_at(resume_at), 5.0);
        assert_eq!(
            state.elapsed_secs_at(resume_at + std::time::Duration::from_secs(1)),
            6.0
        );
    }

    #[test]
    fn typing_trainer_pause_can_finish_if_time_already_expired() {
        let mut state = TypingTrainerState::default();
        let start = std::time::Instant::now();

        state.type_char('a', start);
        state.pause_if_running(start + std::time::Duration::from_secs(31));

        assert!(state.is_finished());
        assert!(!state.is_paused());
    }

    #[test]
    fn typing_trainer_word_mode_finishes_after_selected_words() {
        let mut state = TypingTrainerState::default();
        state.set_mode(TypingTrainerMode::Words);
        state.set_word_count(10);
        let target_text = state.target_text.clone();
        let now = std::time::Instant::now();

        assert_eq!(target_text.split_whitespace().count(), 10);

        for ch in target_text.chars() {
            state.type_char(ch, now);
        }

        assert!(state.is_finished());
        assert_eq!(state.target_text, target_text);
        assert_eq!(state.typed_chars.len(), target_text.chars().count());
        assert_eq!(state.stats_at(now).typed_chars, target_text.chars().count());
        assert_eq!(state.word_progress(), (10, 10));
    }

    #[test]
    fn typing_trainer_language_changes_target_text() {
        let mut state = TypingTrainerState::default();

        state.set_language(TypingTrainerLanguage::Russian);

        assert_eq!(state.language, TypingTrainerLanguage::Russian);
        assert!(
            state
                .target_text
                .chars()
                .any(|ch| ('а'..='я').contains(&ch))
        );
        assert!(!state.target_text.chars().any(|ch| ch.is_ascii_alphabetic()));
    }

    #[test]
    fn typing_trainer_accepts_russian_letters() {
        assert!(typing_trainer_accepts_char('ф'));
        assert!(typing_trainer_accepts_char('Я'));
        assert!(typing_trainer_accepts_char(' '));
        assert!(typing_trainer_accepts_char('.'));
    }

    #[test]
    fn typing_trainer_punctuation_option_adds_punctuation() {
        let text =
            typing_trainer_text_for_word_count(0, 30, TypingTrainerLanguage::English, true, false);

        assert!(text.chars().any(|ch| ch.is_ascii_punctuation()));
        assert!(!text.chars().any(|ch| ch.is_ascii_digit()));
    }

    #[test]
    fn typing_trainer_numbers_option_adds_numbers() {
        let text =
            typing_trainer_text_for_word_count(0, 30, TypingTrainerLanguage::English, false, true);

        assert!(text.chars().any(|ch| ch.is_ascii_digit()));
        assert!(!text.chars().any(|ch| ch.is_ascii_punctuation()));
    }

    #[test]
    fn typing_trainer_modifier_toggles_regenerate_text() {
        let mut state = TypingTrainerState::default();

        state.set_punctuation_enabled(true);
        assert!(state.punctuation_enabled);
        assert!(
            state
                .target_text
                .chars()
                .any(|ch| ch.is_ascii_punctuation())
        );

        state.set_numbers_enabled(true);
        assert!(state.numbers_enabled);
        assert!(state.target_text.chars().any(|ch| ch.is_ascii_digit()));
    }

    #[test]
    fn typing_trainer_word_mode_does_not_finish_from_timer() {
        let mut state = TypingTrainerState::default();
        state.set_mode(TypingTrainerMode::Words);
        let start = std::time::Instant::now();

        state.type_char('a', start);
        assert_eq!(
            state.remaining_secs_at(start + std::time::Duration::from_secs(120)),
            state.duration_secs
        );

        assert!(!state.is_finished());
    }

    #[test]
    fn typing_trainer_finish_keeps_partial_result() {
        let mut state = TypingTrainerState::default();
        let start = std::time::Instant::now();

        state.type_char('a', start);
        state.ui_hidden = true;
        state.finish(start + std::time::Duration::from_secs(5));

        assert!(state.is_finished());
        assert!(!state.ui_hidden);
        assert_eq!(
            state.elapsed_secs_at(start + std::time::Duration::from_secs(30)),
            5.0
        );
        assert_eq!(
            state
                .stats_at(start + std::time::Duration::from_secs(30))
                .typed_chars,
            1
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub(crate) enum LayoutImageExportTheme {
    #[default]
    Current,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub(crate) enum LayoutImageExportFormat {
    #[default]
    Png,
    Svg,
    Pdf,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(
    into = "LayoutImageExportStatePersisted",
    from = "LayoutImageExportStatePersisted"
)]
pub(crate) struct LayoutImageExportState {
    pub(crate) format: LayoutImageExportFormat,
    pub(crate) theme: LayoutImageExportTheme,
    pub(crate) key_legend_layout: KeyLegendLayout,
    pub(crate) show_layer_names: bool,
    pub(crate) selected_layers: Vec<bool>,
}

/// The `png`/`svg` values a pre-PDF build (v0.2.0) can deserialize. PDF is
/// stored out-of-band so older builds never choke on an unknown `format` and
/// reset *all* app settings to defaults.
#[derive(Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum BaseImageFormat {
    #[default]
    Png,
    Svg,
}

/// On-disk shape of [`LayoutImageExportState`]. `format` stays within the values
/// old builds understand; `export_pdf` is an extra field they silently ignore.
#[derive(serde::Serialize, serde::Deserialize)]
struct LayoutImageExportStatePersisted {
    #[serde(default)]
    format: BaseImageFormat,
    #[serde(default)]
    export_pdf: bool,
    #[serde(default)]
    theme: LayoutImageExportTheme,
    #[serde(default)]
    key_legend_layout: KeyLegendLayout,
    #[serde(default = "default_layout_image_export_show_layer_names")]
    show_layer_names: bool,
    #[serde(default)]
    selected_layers: Vec<bool>,
}

impl From<LayoutImageExportState> for LayoutImageExportStatePersisted {
    fn from(state: LayoutImageExportState) -> Self {
        let (format, export_pdf) = match state.format {
            LayoutImageExportFormat::Png => (BaseImageFormat::Png, false),
            LayoutImageExportFormat::Svg => (BaseImageFormat::Svg, false),
            // Persist a safe base for old builds; the sidecar restores PDF here.
            LayoutImageExportFormat::Pdf => (BaseImageFormat::Png, true),
        };
        Self {
            format,
            export_pdf,
            theme: state.theme,
            key_legend_layout: state.key_legend_layout,
            show_layer_names: state.show_layer_names,
            selected_layers: state.selected_layers,
        }
    }
}

impl From<LayoutImageExportStatePersisted> for LayoutImageExportState {
    fn from(p: LayoutImageExportStatePersisted) -> Self {
        let format = if p.export_pdf {
            LayoutImageExportFormat::Pdf
        } else {
            match p.format {
                BaseImageFormat::Png => LayoutImageExportFormat::Png,
                BaseImageFormat::Svg => LayoutImageExportFormat::Svg,
            }
        };
        Self {
            format,
            theme: p.theme,
            key_legend_layout: p.key_legend_layout,
            show_layer_names: p.show_layer_names,
            selected_layers: p.selected_layers,
        }
    }
}

fn default_layout_image_export_show_layer_names() -> bool {
    true
}

impl Default for LayoutImageExportState {
    fn default() -> Self {
        Self {
            format: LayoutImageExportFormat::Png,
            theme: LayoutImageExportTheme::Current,
            key_legend_layout: KeyLegendLayout::default(),
            show_layer_names: true,
            selected_layers: Vec::new(),
        }
    }
}

pub(crate) const LAYOUT_BASE_UNIT: f32 = 54.0_f32 * 1.15;
pub(crate) const LAYOUT_KEY_PADDING: f32 = 2.5_f32;
pub(crate) const LAYOUT_FIT_MARGIN: f32 = 40.0_f32;
pub(crate) const LAYOUT_ENCODER_RADIUS_FACTOR: f32 = 0.47_f32 * 1.10_f32;
pub(crate) const LAYOUT_ENCODER_FILL_EXTRA: f32 = 1.0_f32;
pub(crate) const LAYOUT_TOP_RESERVED_H: f32 = 32.0_f32 + 4.0_f32 + 68.0_f32;
pub(crate) const LAYOUT_BOTTOM_RESERVED_H: f32 = 76.0_f32;

pub struct EntropyApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) import_backup_namespace: Result<entlayout::backup_durability::BackupNamespace, String>,
    pub(crate) device_manager: DeviceManager,
    pub(crate) selected_device: Option<usize>,
    pub(crate) selected_layer: usize,
    pub(crate) selected_key: Option<(usize, usize)>,
    pub(crate) selected_encoder: Option<(usize, usize)>,
    pub(crate) layout: Option<KeyboardLayout>,
    pub(crate) layer_count: usize,
    pub(crate) keycode_picker: KeycodePicker,
    pub(crate) status_msg: String,
    pub(crate) import_report_open: bool,
    pub(crate) import_report_title: String,
    pub(crate) import_report_body: String,
    /// In-flight native file dialog running on a background thread so the UI
    /// thread never blocks on the (portal/D-Bus) picker. Only one at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_entlayout_dialog_target: Option<(crate::device::Device, Option<u64>)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) gui_entlayout_preparation: Option<crate::app::entlayout::GuiEntlayoutPreparation>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_file_dialog: Option<(
        super::file_dialog::FileDialogAction,
        // Connection generation captured when the dialog was opened, so a
        // device-scoped import/export can be rejected if the device changed
        // while the picker was up.
        u64,
        std::sync::mpsc::Receiver<Option<std::path::PathBuf>>,
    )>,
    /// Bumped on every connect and disconnect. Used to detect that the active
    /// device changed while a file dialog was open.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) connection_generation: u64,
    /// Raw handles of the main window, cached each frame so file dialogs can be
    /// parented to it — otherwise the native picker can open behind the window.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) parent_window_handle: Option<raw_window_handle::RawWindowHandle>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) parent_display_handle: Option<raw_window_handle::RawDisplayHandle>,
    #[cfg(not(target_arch = "wasm32"))]
    /// Deferred `.entlayout` import: the chosen path plus the connection
    /// generation when it was chosen. The generation is re-checked just before
    /// the firmware write so an import picked for device A is not applied to a
    /// device B that connected in the meantime.
    pub(crate) pending_entlayout_import_path: Option<(std::path::PathBuf, u64)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) cross_keyboard_import: Option<super::entlayout::CrossKeyboardImport>,
    #[cfg(not(target_arch = "wasm32"))]
    /// An `.entlayout` import a Rynk board would lose part of, waiting for the
    /// user: the path and connection generation as pending, and what goes.
    pub(crate) entlayout_losses_prompt: Option<(std::path::PathBuf, u64, String)>,
    #[cfg(not(target_arch = "wasm32"))]
    /// The file whose losses the user accepted: its next import goes on
    /// without them.
    pub(crate) entlayout_losses_accepted: Option<std::path::PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) pending_entsettings_import_path: Option<std::path::PathBuf>,
    /// Cached result of scanning the IBus component directories, which the Text
    /// Expander setup page would otherwise redo on every frame. Refreshes on
    /// its own so a registration changed from the outside is picked up, and is
    /// invalidated outright after any action of ours that can change it.
    #[cfg(target_os = "linux")]
    pub(crate) ibus_registration: crate::linux_setup::IbusRegistrationCache,
    /// In-flight `ibus write-cache` and restart of a running daemon, run off
    /// the UI thread so a slow or wedged daemon cannot freeze the window.
    #[cfg(target_os = "linux")]
    pub(crate) pending_ibus_reload:
        Option<std::sync::mpsc::Receiver<Result<crate::smart_input::IbusReload, String>>>,
    /// Last look at where Text Expander stands in this session, and when it
    /// was started; refreshed off the UI thread while the page is open.
    #[cfg(target_os = "linux")]
    pub(crate) text_expander_probe: Option<(
        std::time::Instant,
        crate::linux_text_expander::TextExpanderProbe,
    )>,
    /// The look under way, with when it was started. Dropped when an action
    /// of ours outdates it, so its answer is never taken for a newer one.
    #[cfg(target_os = "linux")]
    pub(crate) pending_text_expander_probe: Option<(
        std::time::Instant,
        std::sync::mpsc::Receiver<crate::linux_text_expander::TextExpanderProbe>,
    )>,
    #[cfg(target_os = "linux")]
    pub(crate) text_expander_ibus_modal: Option<TextExpanderIbusModal>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) import_progress_started_at: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) import_progress_title: String,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) import_progress_body: String,
    #[cfg(target_os = "linux")]
    pub(super) linux_setup_task: Option<LinuxSetupTask>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) connect_state: ConnectState,
    /// Running without a window (`--export-layout`): connect, snapshot, exit.
    /// Nothing may write to the keyboard or start background bridges.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) headless: bool,
    /// Cancelled workers no longer owning the UI. Keep their endpoint reservations
    /// until completion; at most MAX_CONNECT_WORKERS including Loading may exist.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) retiring_connects: Vec<RetiringConnect>,
    /// Deterministic worker-launch seam: tests supply completions without HID I/O.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_device_scan_requests: Option<mpsc::Sender<(bool, mpsc::Sender<Result<Vec<Device>, String>>)>>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) test_connect_requests:
        Option<mpsc::Sender<(Device, mpsc::Sender<ConnectTaskMessage>)>>,
    /// An open transport the next connect uses in place of opening the
    /// device: a scripted keyboard in tests, or the read-only view a running
    /// instance lends to a console export.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) connect_hid: Option<crate::hid::HidDevice>,
    #[cfg(all(test, target_os = "linux"))]
    pub(super) test_device_scan_udev_access: Option<super::app_settings_ui::UdevAccess>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) device_scan_state: DeviceScanState,
    /// Persistent open HID device for real-time writes (Vial)
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) hid_device: Option<crate::device_session::DeviceSession>,
    /// Non-owning output path into the persistent HID owner. Live host data
    /// uses it without opening a competing Windows Bluetooth handle.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shared_hid_output: Option<crate::hid::SharedHidOutput>,
    /// Background whole-layer HID write. Owns the device handle while active.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) layer_write_task: Option<LayerWriteTask>,
    /// Layer mutation waiting for a low-priority Bluetooth layer read to release
    /// the shared HID handle.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) pending_layer_write: Option<PendingLayerWrite>,
    /// Background combo HID write. Owns the device handle while active.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) combo_write_task: Option<ComboWriteTask>,
    /// Serialized background QMK settings write. Owns the HID handle while active.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) settings_write_task: Option<SettingsWriteTask>,
    /// Serialized live Vial read/control operation. Owns the HID handle while active.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) vial_hid_task: Option<VialHidTask>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) sm62_fps: Option<sm62_fps::Session>,
    /// Undo intent captured while a low-priority Bluetooth layer read owns the
    /// HID handle. It is started before another automatic layer read.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) pending_layout_undo: bool,
    /// Sole readiness owner for staged Bluetooth layers and settings pages.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) deferred_device_load: DeferredDeviceLoadState,
    /// User action waiting for every staged Bluetooth layer to become complete.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) deferred_full_layout_action: Option<DeferredFullLayoutAction>,
    /// Listens for `--export-layout` runs while this instance owns the keyboards.
    #[cfg(unix)]
    pub(super) console_export_server: Option<super::headless_export::ExportServer>,
    #[cfg(unix)]
    pub(super) pending_console_export: Option<super::headless_export::PendingConsoleExport>,
    pub(super) settings_write_queue: SettingsWriteQueueState,
    pub(super) settings_write_generation: u64,
    pub(super) qmk_settings_write_queue: QmkSettingsWriteQueue,
    pub(super) pending_device_connect: Option<DeviceIdentity>,
    /// The board the user picked last: it is connected again when it comes
    /// back, however many others are listed. Picking another replaces it.
    pub(super) remembered_device: Option<DeviceIdentity>,
    /// Pending startup selection. Consumed by the first connect or manual pick.
    pub(super) startup_device: Option<StartupDeviceTarget>,
    /// The remembered board's takeover while it waits in
    /// `pending_device_connect`: it lapses with the memory.
    pub(super) pending_takeover: Option<DeviceIdentity>,
    /// Built-in qmk-hid-host bridges for displays/presets that need host data
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) qmk_hid_hosts:
        std::collections::HashMap<String, crate::qmk_hid_host::QmkHidHostBridge>,
    /// Host-data bridges of Rynk boards, posting on their links.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) rynk_hosts: std::collections::HashMap<String, crate::qmk_hid_host::RynkHostBridge>,
    /// Links being opened for remembered Rynk boards that have no bridge yet.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) rynk_host_opens:
        std::collections::HashMap<String, crate::qmk_hid_host::RynkHostOpen>,
    /// True while the normal keyboard canvas edits the selected application
    /// layout instead of writing the permanent Vial keymap.
    pub(crate) application_layout_editor_active: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_discovery: crate::app_discovery::ApplicationDiscoverySnapshot,
    #[cfg(target_os = "linux")]
    pub(crate) gnome_integration_install_task:
        Option<crate::app_discovery::GnomeIntegrationInstallTask>,
    #[cfg(target_os = "linux")]
    pub(crate) gnome_integration_install_result:
        Option<Result<crate::app_discovery::GnomeIntegrationInstallReport, String>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) foreground_repaint_subscription:
        Option<crate::app_discovery::ForegroundRepaintSubscription>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_layout_foreground:
        Option<crate::application_layouts::DetectedApplication>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) persisted_application_libraries: std::collections::HashMap<String,
        application_layout_runtime::PersistedApplicationLibrary>,
    /// Last observed authorship counters; restored disk counters are baselines,
    /// never publication grants. Grants are ephemeral and owner-generation scoped.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_layout_observed_edits: std::collections::BTreeMap<(String, String), u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_layout_edit_owners: std::collections::BTreeMap<String, std::collections::BTreeSet<(String, u64, u64)>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_layout_owner_intents: std::collections::BTreeMap<(String, u64, u64), std::collections::BTreeSet<String>>,
    /// A layout selected from the main Layout page stays active until focus
    /// moves to a different application. Store both the device and foreground
    /// application captured at selection time so polling the same window
    /// cannot immediately undo the user's choice.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) application_layout_manual_override: Option<(
        String,
        Option<crate::application_layouts::DetectedApplication>,
    )>,
    /// Avoid retrying a failed, explicitly requested Default keymap write every UI tick.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) default_layout_sync_retry_after: Option<std::time::Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) default_layout_device_reconciled: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) default_layout_pending_layers: u16,
    pub(crate) application_picker_open: bool,
    pub(crate) application_picker_assign_existing: bool,
    /// Stable profile selected when the edit dialog opens. Foreground changes
    /// must not redirect the dialog to another profile before Save is clicked.
    pub(crate) application_picker_target_layout_id: Option<String>,
    pub(crate) application_picker_search: String,
    pub(crate) application_picker_selected: Option<crate::application_layouts::DetectedApplication>,
    pub(crate) application_picker_name: String,
    pub(crate) application_picker_category: crate::application_layouts::ApplicationLayoutCategory,
    pub(crate) application_picker_category_changed: bool,
    pub(crate) application_picker_custom_category_id: Option<String>,
    pub(crate) application_categories_open: bool,
    pub(crate) application_categories_selected_id: Option<String>,
    pub(crate) application_categories_name: String,
    /// Current firmware type (mirrors layout.firmware)
    pub(crate) firmware: FirmwareProtocol,
    /// QMK setting ids the connected firmware exposes (from the connect probe).
    /// Used to tell "storage genuinely unsupported" apart from a transport error
    /// when persisting layer names, so imports never report a false success.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) supported_qmk_settings: Vec<u16>,
    /// Undo stack for key, encoder, and whole-layer assignments
    pub(super) undo_stack: Vec<UndoAction>,
    /// In-memory whole-layer clipboard. Kept across device reconnects so keyboards
    /// with compatible geometry can exchange layers during one Entropy session.
    pub(super) layer_clipboard: Option<LayerClipboard>,
    /// Frame counter for periodic device scan
    pub(crate) scan_frame: u32,
    /// Last device scan timestamp in egui seconds
    pub(crate) last_device_scan_at: f64,
    /// Full HID discovery stays low-frequency; USB metadata has its own fast cadence on all supported OSes.
    pub(crate) last_full_device_scan_at: f64,
    /// Next low-frequency battery refresh for supported devices.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) next_battery_refresh_at: Option<std::time::Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) battery_view_visible: bool,
    /// Layer to preview on hover (None = show selected_layer)
    pub(crate) hover_layer: Option<usize>,
    /// Last main keyboard layout geometry: offset_x, offset_y, unit, padding
    pub(crate) last_layout_geometry: Option<(f32, f32, f32, f32)>,
    /// Key index hovered in previous frame (for hint display)
    pub(crate) prev_hovered_key: Option<usize>,
    pub(crate) prev_hovered_encoder: bool,
    pub(crate) prev_hovered_encoder_keycode: Option<u16>,
    /// Set when secondary click was handled by a key (prevents global jump-back)
    pub(crate) secondary_click_handled: bool,
    /// Deferred left/right modifier swap, applied after Ctrl is released
    pub(crate) pending_handed_swap: Option<(usize, usize, crate::keyboard::KeyBinding)>,
    /// Middle-click assignments waiting for the HID handle to become free.
    pub(super) pending_middle_click_assignments: Vec<PendingMiddleClickAssignment>,
    /// Animation progress for hover layer preview (0.0 = hidden, 1.0 = fully shown)
    pub(crate) hover_layer_progress: f32,
    /// Stack of layers to return to on right-click (last = most recent)
    pub(crate) jump_back_stack: Vec<usize>,
    pub(crate) dark_mode: bool,
    pub(crate) last_applied_theme: Option<(bool, AppAccentColor)>,
    pub(crate) native_time_offset: f64,
    pub(crate) app_settings: AppSettings,
    /// Monotonic app clock, independent of painted egui input time. The
    /// text-expander save debounce and external rules-file reload schedule on
    /// this clock so they keep advancing while the window is hidden and only
    /// `run_logic` runs (the painted `ctx.input()` time is frozen then).
    pub(crate) app_clock: std::time::Instant,
    /// Scripted test time stays fixed until the test advances it explicitly.
    #[cfg(test)]
    pub(crate) test_app_clock: Option<f64>,
    pub(crate) text_expander_rules_signature: Vec<(String, Option<std::time::SystemTime>)>,
    pub(crate) text_expander_rules_last_check_at: f64,
    pub(crate) text_expander_settings_save_pending: bool,
    pub(crate) text_expander_settings_last_edit_at: f64,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub(crate) tray_icon: Option<tray_icon::TrayIcon>,
    #[cfg(target_os = "windows")]
    pub(crate) windows_hwnd: Option<isize>,
    #[cfg(target_os = "windows")]
    pub(crate) windows_window_hidden_to_tray: bool,
    #[cfg(target_os = "windows")]
    pub(crate) windows_start_hidden_to_tray_pending: bool,
    #[cfg(target_os = "macos")]
    pub(crate) macos_ns_window: Option<usize>,
    #[cfg(target_os = "macos")]
    pub(crate) macos_window_hidden_to_menu_bar: bool,
    #[cfg(target_os = "macos")]
    pub(crate) macos_app_was_hidden: bool,
    #[cfg(target_os = "macos")]
    pub(crate) macos_hidden_to_menu_bar_at: Option<std::time::Instant>,
    #[cfg(target_os = "linux")]
    pub(crate) linux_background_since: Option<f64>,
    #[cfg(target_os = "linux")]
    pub(crate) linux_background_focus_left: bool,
    #[cfg(target_os = "linux")]
    pub(crate) linux_tray: Option<crate::linux_tray::LinuxTray>,
    #[cfg(target_os = "linux")]
    pub(crate) linux_hidden_to_tray: bool,
    #[cfg(target_os = "linux")]
    pub(crate) linux_start_hidden_to_tray_pending: bool,
    pub(crate) close_to_tray_prompt_open: bool,
    pub(crate) close_to_tray_prompt_remember: bool,
    pub(crate) force_close_requested: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) exit_after_hid_write: bool,
    pub(crate) main_menu_tab: MainMenuTab,
    pub(crate) combo_entries: Vec<ComboEntry>,
    pub(crate) combo_synced_entries: Vec<ComboEntry>,
    pub(crate) supports_rmk_combo_layers: bool,
    pub(crate) combo_names: Vec<String>,
    pub(crate) combo_descriptions: Vec<String>,
    pub(crate) combo_colors: Vec<u32>,
    pub(crate) selected_combo: usize,
    pub(crate) combo_dirty: bool,
    pub(crate) combo_edit_revision: u64,
    /// Exact fields restored by explicit Undo, valid only for this queued revision.
    pub(crate) combo_undo_recovery: Option<(u64, Vec<(usize, ComboPickField, crate::keyboard::KeyBinding)>)>,
    pub(crate) combo_attempted_revision: Option<u64>,
    pub(crate) combo_names_dirty: bool,
    pub(crate) combo_colors_dirty: bool,
    pub(crate) combo_term: Option<u16>,
    pub(crate) auto_shift_options: AutoShiftOptionsState,
    pub(crate) auto_shift_timeout: Option<u16>,
    pub(crate) auto_shift_timeout_text: String,
    pub(crate) mouse_keys_settings: MouseKeysSettingsState,
    pub(crate) touchpad_settings: TouchpadSettingsState,
    pub(crate) bluetooth_settings: BluetoothSettingsState,
    pub(crate) module_settings: ModuleSettingsState,
    pub(crate) tap_hold_settings: TapHoldSettingsState,
    pub(crate) pending_tap_hold_numeric_writes: std::collections::BTreeMap<u16, u16>,
    pub(crate) tap_hold_numeric_write_due: Option<std::time::Instant>,
    pub(crate) magic_settings: MagicSettingsState,
    pub(crate) one_shot_settings: OneShotSettingsState,
    pub(crate) grave_escape_settings: GraveEscapeSettingsState,
    pub(crate) layer_led_settings: LayerLedSettingsState,
    pub(crate) alt_repeat_entries: Vec<AltRepeatKeyEntry>,
    pub(crate) alt_repeat_names: Vec<String>,
    pub(crate) alt_repeat_descriptions: Vec<String>,
    pub(crate) alt_repeat_undo_stack: Vec<(Vec<AltRepeatKeyEntry>, Option<RuleMetadataUndo>, usize)>,
    pub(crate) selected_alt_repeat: usize,
    pub(crate) alt_repeat_visible_count: usize,
    pub(crate) alt_repeat_pick_target: Option<AltRepeatPickField>,
    pub(crate) last_single_instance_signal: String,
    pub(crate) rgb_settings: RgbSettingsState,
    pub(crate) display_settings: DisplaySettingsState,
    pub(crate) layout_options_value: Option<u32>,
    pub(crate) encoder_visibility: Vec<bool>,
    pub(crate) combo_term_dirty: bool,
    pub(crate) combo_visible_count: usize,
    pub(crate) combo_undo_stack: Vec<ComboUndoSnapshot>,
    pub(crate) combo_pick_target: Option<(usize, ComboPickField)>,
    pub(crate) key_override_entries: Vec<KeyOverrideEntry>,
    pub(crate) key_override_names: Vec<String>,
    pub(crate) key_override_descriptions: Vec<String>,
    pub(crate) key_override_dirty: bool,
    /// Recovery intent belongs to this queued draft, not to action capability.
    /// Pending Override slots and whether each is an exact Undo recovery.
    pub(crate) key_override_pending_slots: std::collections::BTreeMap<usize, bool>,
    pub(crate) key_override_visible_count: usize,
    pub(crate) key_override_undo_stack: Vec<(Vec<KeyOverrideEntry>, Option<RuleMetadataUndo>, usize, usize)>,
    pub(crate) text_expander_deleted_rules: Vec<(usize, crate::text_expander::TextExpansionRule)>,
    pub(crate) text_expander_rule_editor: Option<(usize, TextExpanderRuleField)>,
    pub(crate) text_expander_rule_editor_focus_pending: bool,
    pub(crate) text_expander_emoji_search: String,
    pub(crate) text_expander_emoji_group: usize,
    pub(crate) text_expander_emoji_target: Option<(usize, usize, usize)>,
    pub(crate) typing_trainer: TypingTrainerState,
    /// Layers and input layout the current symbol pool was derived from, so the
    /// pool is rebuilt only when the keymap or the selected language changes.
    pub(crate) typing_trainer_symbol_pool_source:
        Option<(Vec<Vec<crate::keyboard::KeyBinding>>, KeyOutputLayout)>,
    pub(crate) typing_trainer_history_open: bool,
    pub(crate) selected_key_override: usize,
    pub(crate) key_override_pick_target: Option<KeyOverridePickField>,
    pub(crate) matrix_tester_pressed: Vec<bool>,
    pub(crate) matrix_tester_ever_pressed: Vec<bool>,
    pub(crate) sticky_layout_prev_pressed: Vec<bool>,
    pub(crate) sticky_layout_pressed_key_layers: Vec<Option<usize>>,
    pub(crate) sticky_layout_toggled_layers: Vec<bool>,
    pub(crate) sticky_layout_active_combos: Vec<bool>,
    pub(crate) sticky_layout_tap_dance_states: Vec<StickyLayoutTapDanceState>,
    pub(crate) sticky_layout_base_layer: usize,
    pub(crate) sticky_layout_active_layer: usize,
    pub(crate) sticky_layout_last_size: Option<Vec2>,
    pub(crate) sticky_layout_resize_opacity_hold_frames: u8,
    pub(crate) sticky_layout_viewport_events: StickyLayoutViewportEventQueue,
    pub(crate) pending_layout_indicator_open_after_unlock: bool,
    pub(crate) matrix_tester_last_poll: std::time::Instant,
    pub(crate) matrix_tester_last_lock_check: std::time::Instant,
    pub(crate) matrix_tester_unlock_prompted: bool,
    pub(crate) matrix_tester_lock_checked: bool,
    pub(crate) macro_auto_unlock_cancelled: bool,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) layer_names: Vec<String>,
    // Connection-local authority: names actually read from persistent firmware.
    pub(crate) confirmed_firmware_layer_names: u16,
    pub(crate) layer_names_from_firmware: Vec<bool>,
    pub(crate) editing_layer: Option<usize>, // layer being renamed
    pub(crate) editing_layer_text: String,
    pub(crate) editing_layer_focus_requested: bool,
    /// Stable application-layout id captured when layer-name editing starts.
    /// Foreground application changes must never redirect the draft to the
    /// newly selected profile.
    pub(crate) editing_layer_layout_id: Option<String>,
    pub(crate) editing_layer_device_key: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) editing_layer_generation: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) pending_layer_name_writes: std::collections::VecDeque<vial_hid_task::LayerNameWrite>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) pending_universal_geometry: Option<vial_hid_task::UniversalGeometryWrite>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) uncertain_layer_names: Vec<vial_hid_task::LayerNameWrite>,
    /// Current connected device name (for per-device layer names)
    pub(crate) current_device_name: String,
    /// Stable Vial keyboard id for the current firmware definition, when available.
    pub(crate) current_keyboard_id: Option<u64>,
    /// Stable local settings key for encoder visibility. Uses Vial keyboard id when available
    /// so keyboards with the same display name do not share hidden/shown encoder settings.
    pub(crate) current_encoder_visibility_id: String,
    /// Temporary interaction mode; only the per-device choices above are persisted.
    pub(crate) editing_layout_visibility: bool,
    /// Friendly names learned from firmware/device info, keyed by device path.
    pub(crate) device_display_names: std::collections::HashMap<String, String>,
    pub(crate) device_about_info: Option<DeviceAboutInfo>,
    pub(crate) update_check: UpdateCheckState,
    pub(crate) firmware_update_check: FirmwareUpdateCheckState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) update_notifications: super::update_notifications::UpdateNotifications,
    pub(crate) tour_state: TourState,
    pub(crate) tour_target_rects: Vec<(TourTarget, egui::Rect)>,
    /// Vial unlock dialog open
    pub(crate) unlock_open: bool,
    /// Cached Vial lock state. `None` means the device has not answered yet.
    pub(crate) vial_unlocked: Option<bool>,
    pub(crate) vial_unlock_keys: Vec<(u8, u8)>,
    /// An unlock-start task has been submitted; the HID command may already be in flight.
    pub(crate) vial_unlock_session_started: bool,
    /// Owner-scoped pause covering the entire physical unlock, including gaps
    /// between asynchronous START/POLL workers. QMK gates E6 until completion.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) vial_unlock_event_pause: Option<crate::qmk_hid_host::ApplicationEventPollPause>,
    pub(crate) vial_unlock_polling: bool,
    pub(crate) vial_unlock_counter: u8,
    pub(crate) vial_unlock_best: u8,
    pub(crate) vial_unlock_total: u8,
    pub(crate) vial_unlock_last_poll: Option<std::time::Instant>,
    pub(crate) vial_unlock_animation_nonce: u64,
}

#[cfg(test)]
mod module_settings_state_tests {
    use super::*;

    #[test]
    fn verified_module_setting_write_commits_read_back_value() {
        let mut settings = ModuleSettingsState::default();
        settings.set_value(42, 7);

        let result = settings.write_verified_value(42, 9, || Ok(()), || Ok(9));

        assert_eq!(result, Ok(9));
        assert_eq!(settings.value(42), 9);
    }

    #[test]
    fn verified_module_setting_write_retries_stale_readback() {
        let mut settings = ModuleSettingsState::default();
        settings.set_value(42, 7);
        let mut attempts = 0;

        let result = settings.write_verified_value(
            42,
            9,
            || Ok(()),
            || {
                attempts += 1;
                Ok(if attempts == 1 { 7 } else { 9 })
            },
        );

        assert_eq!(result, Ok(9));
        assert_eq!(attempts, 2);
        assert_eq!(settings.value(42), 9);
    }

    #[test]
    fn verified_module_setting_write_keeps_old_value_when_set_fails() {
        let mut settings = ModuleSettingsState::default();
        settings.set_value(42, 7);

        let result =
            settings.write_verified_value(42, 9, || Err("device offline".to_owned()), || Ok(9));

        assert_eq!(
            result,
            Err(ModuleSettingWritebackError::SetFailed(
                "device offline".to_owned()
            ))
        );
        assert_eq!(settings.value(42), 7);
    }

    #[test]
    fn verified_module_setting_write_keeps_old_value_when_readback_fails() {
        let mut settings = ModuleSettingsState::default();
        settings.set_value(42, 7);
        let mut attempts = 0;

        let result = settings.write_verified_value(
            42,
            9,
            || Ok(()),
            || {
                attempts += 1;
                Err("read failed".to_owned())
            },
        );

        assert_eq!(
            result,
            Err(ModuleSettingWritebackError::ReadbackFailed(
                "read failed".to_owned()
            ))
        );
        assert_eq!(attempts, 1);
        assert_eq!(settings.value(42), 7);
    }

    #[test]
    fn verified_module_setting_write_keeps_old_value_when_readback_mismatches() {
        let mut settings = ModuleSettingsState::default();
        settings.set_value(42, 7);
        let mut attempts = 0;

        let result = settings.write_verified_value(
            42,
            9,
            || Ok(()),
            || {
                attempts += 1;
                Ok(8)
            },
        );

        assert_eq!(
            result,
            Err(ModuleSettingWritebackError::ReadbackMismatch {
                expected: 9,
                actual: 8
            })
        );
        assert_eq!(attempts, MODULE_SETTING_READBACK_ATTEMPTS);
        assert_eq!(settings.value(42), 7);
    }
}

#[cfg(test)]
mod layout_image_export_persist_tests {
    use super::{LayoutImageExportFormat, LayoutImageExportState};

    #[test]
    fn pdf_persists_backward_compatibly() {
        let mut state = LayoutImageExportState::default();
        state.format = LayoutImageExportFormat::Pdf;
        let json = serde_json::to_value(&state).unwrap();
        // A pre-PDF build only understands png/svg for `format`; PDF is stored
        // in the ignored `export_pdf` sidecar so it can't break their parsing.
        assert_eq!(json["format"], "png");
        assert_eq!(json["export_pdf"], true);
    }

    #[test]
    fn png_and_svg_have_no_pdf_sidecar_set() {
        for (fmt, expected) in [
            (LayoutImageExportFormat::Png, "png"),
            (LayoutImageExportFormat::Svg, "svg"),
        ] {
            let mut state = LayoutImageExportState::default();
            state.format = fmt;
            let json = serde_json::to_value(&state).unwrap();
            assert_eq!(json["format"], expected);
            assert_eq!(json["export_pdf"], false);
        }
    }

    #[test]
    fn round_trips_every_format() {
        for fmt in [
            LayoutImageExportFormat::Png,
            LayoutImageExportFormat::Svg,
            LayoutImageExportFormat::Pdf,
        ] {
            let mut state = LayoutImageExportState::default();
            state.format = fmt;
            let json = serde_json::to_string(&state).unwrap();
            let back: LayoutImageExportState = serde_json::from_str(&json).unwrap();
            assert_eq!(back.format, fmt);
        }
    }

    #[test]
    fn reads_legacy_json_without_sidecar() {
        // A v0.2.0 file: only png/svg, no export_pdf field.
        let legacy = r#"{"format":"svg","theme":"dark","show_layer_names":false}"#;
        let state: LayoutImageExportState = serde_json::from_str(legacy).unwrap();
        assert_eq!(state.format, LayoutImageExportFormat::Svg);
    }

    #[test]
    fn export_pdf_sidecar_wins_over_base_format() {
        // Mirrors what a newer build writes; older base kept as png.
        let json = r#"{"format":"png","export_pdf":true}"#;
        let state: LayoutImageExportState = serde_json::from_str(json).unwrap();
        assert_eq!(state.format, LayoutImageExportFormat::Pdf);
    }
}
