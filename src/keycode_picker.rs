/// Keycode picker modal for Vial/QMK keycodes.
use crate::app::MacroExtKeycodesDisabledReason;
use crate::keycode::{
    gui_label, gui_mod_name, is_extended_function_key, key_label_font_sizes,
    keycode_label_with_names_and_layout, keycode_tooltip, modifier_label_from_bits,
    KeyLegendLayout, KeycodeCategory, KEYCODES,
};
use crate::popup_state::{PopupKey, PopupState};
use egui::{Color32, Key, RichText, Vec2};

#[path = "keycode_picker_keyboard.rs"]
mod keycode_picker_keyboard;
pub use keycode_picker_keyboard::egui_key_to_qmk;
#[path = "keycode_picker_model.rs"]
mod keycode_picker_model;
pub use keycode_picker_model::{BasicPickerLayout, KeycodeTab, PickerViewMode};
#[path = "keycode_picker_catalog.rs"]
mod keycode_picker_catalog;
use keycode_picker_catalog::*;
#[path = "keycode_picker_support.rs"]
mod keycode_picker_support;
pub(crate) use keycode_picker_support::BindingTarget;
#[path = "keycode_picker_search.rs"]
mod keycode_picker_search;
use keycode_picker_search::*;
#[path = "keycode_picker_rows.rs"]
mod keycode_picker_rows;
use keycode_picker_rows::*;
#[path = "keycode_picker_ui.rs"]
mod keycode_picker_ui;
use keycode_picker_ui::*;
#[path = "keycode_picker_popups.rs"]
mod keycode_picker_popups;
use keycode_picker_popups::*;
#[path = "keycode_picker_advanced.rs"]
mod keycode_picker_advanced;
#[path = "keycode_picker_basic.rs"]
mod keycode_picker_basic;
use keycode_picker_basic::*;
#[path = "keycode_picker_lighting_quantum.rs"]
mod keycode_picker_lighting_quantum;
#[path = "keycode_picker_macro.rs"]
mod keycode_picker_macro;
pub(crate) use keycode_picker_macro::{decode_macro_actions, macro_storage_used};
use keycode_picker_macro::{MacroSnapshot, MacroUndoEntry};
#[path = "keycode_picker_special.rs"]
mod keycode_picker_special;
#[path = "keycode_picker_tabs.rs"]
mod keycode_picker_tabs;
use keycode_picker_tabs::*;
#[path = "keycode_picker_tap_dance.rs"]
mod keycode_picker_tap_dance;
#[path = "keycode_picker_tap_dance_picker.rs"]
mod keycode_picker_tap_dance_picker;

fn plain_modifier_tooltip(mod_name: &str) -> String {
    format!(
        "Use {mod_name} by itself as a held modifier\nLeft click assigns Left {mod_name}\nRight click assigns Right {mod_name}"
    )
}

fn mod_combo_tooltip(mod_name: &str, has_right_side: bool) -> String {
    if has_right_side {
        format!(
            "Hold {mod_name} together with another key\nLeft click starts a Left {mod_name}+key binding\nRight click starts a Right {mod_name}+key binding\nThen choose the key part"
        )
    } else {
        format!("Hold {mod_name} together with another key\nClick to choose the key part")
    }
}

fn mod_tap_tooltip(mod_name: &str, has_right_side: bool) -> String {
    if has_right_side {
        format!(
            "Dual-role key: hold for {mod_name}, tap for another key\nLeft click uses Left {mod_name}\nRight click uses Right {mod_name}\nThen choose the tap key"
        )
    } else {
        format!(
            "Dual-role key: hold for {mod_name}, tap for another key\nClick to choose the tap key"
        )
    }
}

fn one_shot_modifier_tooltip(mod_name: &str, has_right_side: bool) -> String {
    if has_right_side {
        format!(
            "Applies {mod_name} to the next keypress only\nHold to use {mod_name} as a normal modifier\nLeft click assigns One-Shot Left {mod_name}\nRight click assigns One-Shot Right {mod_name}"
        )
    } else {
        format!(
            "Applies {mod_name} to the next keypress only\nHold to use {mod_name} as a normal modifier"
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TapDanceEntry {
    pub on_tap: crate::keyboard::KeyBinding,
    pub on_hold: crate::keyboard::KeyBinding,
    pub on_double_tap: crate::keyboard::KeyBinding,
    pub on_tap_hold: crate::keyboard::KeyBinding,
    pub tapping_term: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeferredPickerDataState {
    Ready,
    Loading,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MacroAction {
    Text(String),
    Tap(u16),   // QMK/Vial keycode
    Down(u16),  // key press
    Up(u16),    // key release
    Delay(u16), // milliseconds
    Raw(Vec<u8>),
}

pub(crate) const MACRO_NAME_CHAR_LIMIT: usize = 7;
pub(crate) const MACRO_DESCRIPTION_CHAR_LIMIT: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacroKeyPickKind {
    Tap,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdvancedSlotKind {
    Macro,
    TapDance,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum PickerValuePolicy {
    #[default]
    Any,
    KeyOverrideTrigger,
    RmkKeyOverrideReplacement,
}

pub struct KeycodePicker {
    pub open: bool,
    /// Firmware identity established by the current connection's protocol reply,
    /// not by the Vial transport or the keyboard's display name.
    pub(crate) action_firmware: crate::action_support::FirmwareFamily,
    pub(crate) lighting_backend: crate::action_support::LightingBackend,
    pub selected_tab: KeycodeTab,
    pub basic_layout: BasicPickerLayout,
    pub popup_view_mode: PickerViewMode,
    /// Search field state and cached results (keycode_picker_search.rs).
    search: PickerSearch,
    /// Rows of every tab, rebuilt when the picker state changes
    /// (keycode_picker_rows.rs).
    row_cache: RowCache,
    pub result: Option<crate::keyboard::KeyBinding>,
    pub custom_keycodes: Vec<(String, String, String, u16)>,
    pub supports_rgb: bool,
    pub supports_macro: bool,
    pub supports_tap_dance: bool,
    pub supports_mouse_keys: bool,
    pub supports_combo: bool,
    pub supports_auto_shift: bool,
    pub supports_caps_word: bool,
    pub supports_repeat_key: bool,
    pub supports_alt_repeat_key: bool,
    pub supports_layer_lock: bool,
    pub supports_persistent_default_layer: bool,
    pub supports_macro_ext_keycodes: bool,
    pub supports_universal_macros: bool,
    pub supports_rmk_native_key_actions: bool,
    pub supports_universal_numero: bool,
    pub supports_universal_symbols: bool,
    pub supports_universal_russian_letters: bool,
    pub(crate) supports_extended_russian_letters: bool,
    pub supports_rmk_native_combo_output: bool,
    pub supports_rmk_native_tap_dance_actions: bool,
    /// QMK Magic actions the connected target accepts. The bit index is the
    /// keycode minus 0x7000; QMK targets use all 35 bits.
    pub magic_keycodes: u64,
    /// The connected board speaks Rynk: tap dance fields take the native v1
    /// actions the picker builds as their Rynk upgrade.
    pub rynk_board: bool,
    pub rmk_native_key_actions_allowed_for_target: bool,
    value_policy: PickerValuePolicy,
    pub macro_ext_keycodes_disabled_reason: Option<MacroExtKeycodesDisabledReason>,
    pub layer_names: Vec<String>,
    pub layer_count: usize,
    pub layer_has_content: Vec<bool>,
    // Pending key selection for Mod+Key and Mod-Tap actions
    pub vial_quantum_pending_mod: Option<u16>,
    pub vial_quantum_pending_mt: Option<u16>,
    /// Original native hold and timing while retargeting only its tap action.
    pub(crate) native_tap_hold_retarget: Option<crate::keyboard::KeyBinding>,
    pub vial_layer_pending: Option<u16>,
    pub regular_key_pick: bool,
    pub regular_key_pick_allow_mod_key: bool,
    pub regular_mod_key_pick: Option<u16>,
    /// Open macro editor for this macro number (0..15), None = closed
    pub macro_count: usize,
    pub tap_dance_entries: Vec<TapDanceEntry>,
    pub tap_dance_names: Vec<String>,
    pub tap_dance_undo_stack: Vec<(usize, TapDanceEntry, String)>,
    pub tap_dance_editor_open: Option<u8>,
    pub tap_dance_dirty: bool,
    pub tap_dance_synced_entries: Vec<TapDanceEntry>,
    /// Which field is being edited: (td_idx, field: 0=tap,1=hold,2=dtap,3=taphold)
    pub td_key_pick: Option<(usize, u8)>,
    /// Pending tap dance Mod+Key selection: (td_idx, field, modifier base)
    pub td_mod_key_pick: Option<(usize, u8, u16)>,
    pub macro_inline_selected: Option<u8>,
    /// Macro editor bytecode buffers (one per macro)
    pub macro_texts: Vec<Vec<u8>>,
    /// User-visible names for macros (optional)
    pub macro_names: Vec<String>,
    /// User-visible descriptions for macros (optional, local metadata)
    pub macro_descriptions: Vec<String>,
    /// Local macro names or descriptions changed and need persistence
    pub macro_metadata_dirty: bool,
    /// Macro actions for editor UI
    pub macro_actions: Vec<Vec<MacroAction>>,
    /// Flag: macro texts changed, need to write to device
    pub macros_dirty: bool,
    /// Revision of the macro snapshot currently represented by `macro_texts`.
    pub macro_edit_revision: u64,
    /// Last revision attempted by the HID worker. A failed revision is not
    /// retried until another edit creates a new snapshot.
    pub macro_attempted_revision: Option<u64>,
    /// Action edits preserve metadata; Paste and Clear restore the whole slot.
    macro_undo_stack: Vec<MacroUndoEntry>,
    /// In-app clipboard, scoped to the connected keyboard.
    macro_clipboard: Option<MacroSnapshot>,
    /// Typographic characters replaced with ASCII while editing Text steps of
    /// this macro: (macro_idx, count). Shown so the rewrite is never silent.
    macro_text_ascii_replaced: Option<(usize, usize)>,
    /// Macro key picker: (macro_idx, action_idx) being edited
    macro_key_pick: Option<(usize, usize)>,
    macro_mod_key_pick: Option<u16>,
    advanced_slot_picker: Option<AdvancedSlotKind>,
    popup_state: PopupState,
    pub language: crate::i18n::Language,
    pub key_legend_layout: KeyLegendLayout,
    pub show_shifted_number_symbols: bool,
    pub deferred_retry_tab: Option<KeycodeTab>,
}

fn tr_picker(language: crate::i18n::Language, key: &'static str) -> &'static str {
    crate::i18n::tr_catalog(language, key)
}

// Native startup installs these UI fonts in main.rs; isolated kittest
// contexts do not pass through that startup closure. Keep glyph validation
// strict and provide the same embedded UI font chain instead of allowing tofu.
#[cfg(test)]
pub(crate) fn setup_picker_test_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("roboto", include_bytes!("../assets/Roboto-Regular.ttf").as_slice()),
        ("dejavu", include_bytes!("../assets/DejaVuSans.ttf").as_slice()),
        ("noto_symbols", include_bytes!("../assets/NotoSansSymbols2-Regular.ttf").as_slice()),
        ("noto_emoji", include_bytes!("../assets/NotoEmoji-Regular.ttf").as_slice()),
    ] {
        fonts.font_data.insert(name.to_owned(), egui::FontData::from_static(bytes).into());
    }
    let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    prop.insert(0, "roboto".to_owned());
    prop.extend(["dejavu", "noto_symbols", "noto_emoji"].map(str::to_owned));
    fonts.families.entry(egui::FontFamily::Monospace).or_default()
        .extend(["dejavu", "noto_symbols", "noto_emoji"].map(str::to_owned));
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_title_does_not_mislabel_a_layer_tap_as_a_modifier() {
        use egui_kittest::kittest::Queryable;

        let picker = KeycodePicker {
            open: true,
            language: crate::i18n::Language::English,
            vial_quantum_pending_mt: Some(0x4400),
            ..Default::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_context_setup(setup_picker_test_fonts)
            .build_ui_state(
            |ui, picker: &mut KeycodePicker| {
                picker.show(
                    ui.ctx(),
                    DeferredPickerDataState::Ready,
                    DeferredPickerDataState::Ready,
                );
            },
            picker,
        );
        harness.run();
        harness.get_by_label(tr_picker(
            crate::i18n::Language::English,
            "key_picker.pick_tap_key_title",
        ));
    }

    #[test]
    fn escape_mid_search_closes_the_picker_and_keeps_it_closed() {
        let mut picker = KeycodePicker {
            open: true,
            ..Default::default()
        };
        picker.search.query = "tap dan".into();
        let mut harness = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .build_ui_state(
                |ui, picker: &mut KeycodePicker| {
                    picker.show(
                        ui.ctx(),
                        DeferredPickerDataState::Ready,
                        DeferredPickerDataState::Ready,
                    );
                },
                picker,
            );
        harness.run();
        assert!(harness.state().open, "picker should be showing before Esc");

        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(
            !harness.state().open,
            "Esc during search must close the picker"
        );

        // A ghost reopen on the next frames is exactly the reported bug.
        harness.run_steps(3);
        assert!(!harness.state().open, "picker must stay closed");
    }

    #[test]
    fn escape_in_pending_modifier_pick_closes_the_whole_picker() {
        let picker = KeycodePicker {
            open: true,
            vial_quantum_pending_mod: Some(0x0100),
            ..Default::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .build_ui_state(
                |ui, picker: &mut KeycodePicker| {
                    picker.show(
                        ui.ctx(),
                        DeferredPickerDataState::Ready,
                        DeferredPickerDataState::Ready,
                    );
                },
                picker,
            );
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.state().vial_quantum_pending_mod.is_none());
        assert!(
            !harness.state().open,
            "Esc in the pending pick closes the whole picker, same as the layer pick"
        );
        harness.run_steps(3);
        assert!(!harness.state().open, "picker must stay closed");
    }

    fn english_picker() -> KeycodePicker {
        KeycodePicker {
            open: true,
            language: crate::i18n::Language::English,
            ..Default::default()
        }
    }

    fn open_picker_harness(picker: KeycodePicker) -> egui_kittest::Harness<'static, KeycodePicker> {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1_400.0, 1_000.0))
            .allow_missing_glyphs()
            .build_ui_state(
                |ui, picker: &mut KeycodePicker| {
                    picker.show(
                        ui.ctx(),
                        DeferredPickerDataState::Ready,
                        DeferredPickerDataState::Ready,
                    );
                },
                picker,
            );
        harness.run();
        harness
    }

    #[test]
    fn search_hint_is_fully_visible_in_each_language() {
        fn hint_shape<'a>(
            shape: &'a egui::Shape,
            hint: &str,
        ) -> Option<&'a egui::epaint::TextShape> {
            match shape {
                egui::Shape::Text(text) if text.galley.job.text == hint => Some(text),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| hint_shape(shape, hint)),
                _ => None,
            }
        }

        for language in crate::i18n::Language::ALL {
            for width in [900.0, 1_400.0] {
                for pixels_per_point in [1.0, 2.0] {
                    let ctx = egui::Context::default();
                    setup_picker_test_fonts(&ctx);
                    ctx.set_pixels_per_point(pixels_per_point);
                    let mut picker = KeycodePicker {
                        language,
                        ..english_picker()
                    };
                    let mut output = egui::FullOutput::default();
                    for _ in 0..3 {
                        output = crate::app::discard_texture_deltas(ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(width, 900.0),
                                )),
                                ..Default::default()
                            },
                            |ui| {
                                picker.show(
                                    ui.ctx(),
                                    DeferredPickerDataState::Ready,
                                    DeferredPickerDataState::Ready,
                                );
                            },
                        ));
                    }
                    let hint = tr_picker(language, "key_picker.search_hint");
                    let text = output
                        .shapes
                        .iter()
                        .find_map(|shape| hint_shape(&shape.shape, hint))
                        .expect("the empty picker search must paint its hint");
                    assert!(
                        !text.galley.elided,
                        "{language:?} search hint must fit without an ellipsis at width {width}, scale {pixels_per_point}: {hint}"
                    );
                    assert_eq!(
                        text.galley.rows.len(),
                        1,
                        "search hint must stay single-line"
                    );
                }
            }
        }
    }

    #[test]
    fn tabs_expose_names_and_selected_state_to_assistive_tech() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut harness = open_picker_harness(english_picker());
        let basic = harness.get_by_role_and_label(Role::Tab, "Basic");
        assert_eq!(basic.accesskit_node().is_selected(), Some(true));
        let special = harness.get_by_role_and_label(Role::Tab, "Special");
        assert_eq!(special.accesskit_node().is_selected(), Some(false));

        special.click();
        harness.run();
        assert_eq!(harness.state().selected_tab, KeycodeTab::Special);
        let special = harness.get_by_role_and_label(Role::Tab, "Special");
        assert_eq!(special.accesskit_node().is_selected(), Some(true));
    }

    #[test]
    fn tabs_are_grouped_and_control_the_labelled_panel() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut harness = open_picker_harness(english_picker());
        let list = harness.get_by_role(Role::TabList);
        assert!(list
            .children()
            .any(|node| node.accesskit_node().role() == Role::Tab));
        let panel = harness.get_by_role(Role::TabPanel);
        let basic = harness.get_by_role_and_label(Role::Tab, "Basic");
        assert_eq!(
            basic.accesskit_node().controls().next().unwrap().id(),
            panel.accesskit_node().id()
        );
        assert_eq!(
            panel.accesskit_node().labelled_by().next().unwrap().id(),
            basic.accesskit_node().id()
        );

        harness.get_by_role_and_label(Role::Tab, "Special").click();
        harness.run();
        let panel = harness.get_by_role(Role::TabPanel);
        let special = harness.get_by_role_and_label(Role::Tab, "Special");
        assert_eq!(
            special.accesskit_node().controls().next().unwrap().id(),
            panel.accesskit_node().id()
        );
        assert_eq!(
            panel.accesskit_node().labelled_by().next().unwrap().id(),
            special.accesskit_node().id()
        );
    }

    #[test]
    fn single_section_search_results_show_their_heading() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        let mut picker = english_picker();
        picker.search.query = "standard keyboard layout".into();
        let harness = open_picker_harness(picker);
        assert!(!harness.state().search.results().is_empty());
        harness.get_by_role_and_label(Role::Label, "Basic · Basic keys — standard keyboard layout");
    }

    #[test]
    fn search_results_and_clear_control_are_accessible() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut picker = english_picker();
        picker.search.query = "kc_volu".into();
        let mut harness = open_picker_harness(picker);
        let hit = harness.state().search.results()[0].clone();
        let name = hit.accessible_name();
        let node = harness.get_by_role_and_label(Role::Button, &name);
        assert_eq!(
            node.accesskit_node().description(),
            Some(hit.tooltip.clone())
        );

        harness
            .get_by_role_and_label(Role::Button, "Clear search")
            .click();
        harness.run();
        assert!(harness.state().search.query.is_empty());
        assert!(!harness.state().search.is_active());
    }

    #[test]
    fn focused_tab_is_selected_with_enter_and_arrows_move_between_tabs() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        let mut harness = open_picker_harness(english_picker());
        harness.get_by_role_and_label(Role::Tab, "Basic").focus();
        harness.run();
        harness.key_press(egui::Key::ArrowRight);
        harness.run();
        assert!(
            harness
                .get_by_role_and_label(Role::Tab, "Symbols")
                .is_focused(),
            "Right arrow should move focus to the next tab"
        );
        assert_eq!(harness.state().selected_tab, KeycodeTab::Basic);

        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().selected_tab, KeycodeTab::Symbols);
        assert!(harness.state().open);
    }

    #[test]
    fn focused_search_result_is_assigned_with_enter() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        let mut picker = english_picker();
        picker.search.query = "kc_volu".into();
        let mut harness = open_picker_harness(picker);
        let hit = harness.state().search.results()[0].clone();
        let name = hit.accessible_name();
        harness.get_by_role_and_label(Role::Button, &name).focus();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().result,
            Some(crate::keyboard::KeyBinding::Vial(0x00A9))
        );
        assert!(!harness.state().open);
    }

    #[test]
    fn clicking_a_tab_keeps_physical_key_capture_working() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        let mut harness = open_picker_harness(english_picker());
        harness.get_by_role_and_label(Role::Tab, "Special").click();
        harness.run();
        assert_eq!(harness.state().selected_tab, KeycodeTab::Special);

        harness.key_press(egui::Key::A);
        harness.run();
        assert_eq!(
            harness.state().result,
            Some(crate::keyboard::KeyBinding::Vial(0x0004)),
            "a physical key press must still assign after a mouse click on a tab"
        );
    }

    #[test]
    fn focused_keycap_is_activated_with_enter() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::Queryable;

        let mut harness = open_picker_harness(english_picker());
        harness.get_by_role_and_label(Role::Button, "Q").focus();
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            harness.state().result,
            Some(crate::keyboard::KeyBinding::Vial(0x0014))
        );
    }

    fn macro_picker(selected: u8) -> KeycodePicker {
        KeycodePicker {
            selected_tab: KeycodeTab::Macro,
            macro_count: 32,
            macro_inline_selected: Some(selected),
            macro_texts: vec![Vec::new(); 32],
            macro_actions: vec![Vec::new(); 32],
            ..Default::default()
        }
    }

    #[test]
    fn closing_macro_picker_does_not_assign_or_rewrite_macro_buffer() {
        let mut picker = macro_picker(4);
        picker.macro_texts[4] = vec![0xAA, 0xBB];
        picker.macro_actions[4] = vec![MacroAction::Text("different".to_owned())];

        picker.close_from_backdrop();

        assert!(picker.result.is_none());
        assert_eq!(picker.macro_texts[4], [0xAA, 0xBB]);
        assert!(!picker.macros_dirty);
    }

    fn collect_text(shape: &egui::Shape, text: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text_shape) => {
                text.push(text_shape.galley.job.text.clone());
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, text);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn universal_symbols_are_hidden_without_firmware_capability() {
        let picker = KeycodePicker::default();
        assert!(!picker.universal_symbols_available());

        let supported = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            supports_universal_russian_letters: true,
            supports_extended_russian_letters: false,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        assert!(supported.universal_symbols_available());

        for unsupported in [
            KeycodePicker {
                supports_rmk_native_key_actions: false,
                supports_universal_numero: false,
                supports_universal_symbols: true,
                supports_universal_russian_letters: true,
                supports_extended_russian_letters: false,
                rmk_native_key_actions_allowed_for_target: true,
                ..Default::default()
            },
            KeycodePicker {
                supports_rmk_native_key_actions: true,
                supports_universal_numero: false,
                supports_universal_symbols: false,
                supports_universal_russian_letters: true,
                supports_extended_russian_letters: false,
                rmk_native_key_actions_allowed_for_target: true,
                ..Default::default()
            },
            KeycodePicker {
                supports_rmk_native_key_actions: true,
                supports_universal_numero: false,
                supports_universal_symbols: true,
                supports_universal_russian_letters: true,
                supports_extended_russian_letters: false,
                rmk_native_key_actions_allowed_for_target: false,
                ..Default::default()
            },
        ] {
            assert!(!unsupported.universal_symbols_available());
        }

        assert!(supported.universal_russian_letters_available());
        assert!(!KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        }
        .universal_russian_letters_available());
    }

    #[test]
    fn russian_universal_letter_reopens_on_special_tab() {
        let mut picker = KeycodePicker::default();
        picker.select_tab_for_binding(crate::universal_symbols::binding(
            crate::universal_symbols::USER_RUSSIAN_LETTER_START,
        ));
        assert_eq!(picker.selected_tab, KeycodeTab::Special);
    }

    #[test]
    fn universal_numero_is_searchable_assignable_and_reopens_on_universal_tab() {
        let binding = crate::universal_symbols::binding(0xB4);
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Russian,
        ] {
            let rows = universal_symbol_rows(language, true);
            let matches = rows
                .iter()
                .filter(|row| row.matches("№", None))
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].label, "Universal\n№");
            assert_eq!(matches[0].action, PickerAction::Assign(binding));
            assert_eq!(matches[0].tab, KeycodeTab::UniversalSymbols);
        }
        let mut picker = KeycodePicker::default();
        picker.select_tab_for_binding(binding);
        assert_eq!(picker.selected_tab, KeycodeTab::UniversalSymbols);
    }

    #[test]
    fn universal_symbol_reopens_on_its_own_tab() {
        let mut picker = KeycodePicker::default();
        picker.select_tab_for_binding(crate::universal_symbols::binding(
            crate::universal_symbols::USER_SYMBOL_START,
        ));
        assert_eq!(picker.selected_tab, KeycodeTab::UniversalSymbols);
    }

    #[test]
    fn universal_symbols_tab_is_gated_and_follows_symbols() {
        let unsupported = KeycodePicker::default();
        assert!(!unsupported
            .visible_vial_tabs()
            .contains(&KeycodeTab::UniversalSymbols));

        let supported = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        let tabs = supported.visible_vial_tabs();
        let symbols_index = tabs
            .iter()
            .position(|tab| *tab == KeycodeTab::Symbols)
            .expect("Symbols tab should be visible");
        assert_eq!(
            tabs.get(symbols_index + 1),
            Some(&KeycodeTab::UniversalSymbols)
        );
    }

    #[test]
    fn repeat_and_alt_repeat_have_independent_capability_gates() {
        let repeat = crate::keycode::KEYCODES
            .iter()
            .find(|keycode| keycode.name == "QK_REPEAT_KEY")
            .unwrap();
        let alt_repeat = crate::keycode::KEYCODES
            .iter()
            .find(|keycode| keycode.name == "QK_ALT_REPEAT_KEY")
            .unwrap();
        let picker = KeycodePicker {
            supports_repeat_key: true,
            supports_alt_repeat_key: false,
            ..Default::default()
        };

        assert!(picker.vial_keycode_supported(repeat));
        assert!(!picker.vial_keycode_supported(alt_repeat));
    }

    #[test]
    fn bluetooth_classifier_matches_firmware_controls_without_catching_custom_actions() {
        for (name, label, title) in [
            ("BT0", "BT0", "Bluetooth Profile 0"),
            ("BT_NEXT", "BT Next", "Next BT Profile"),
            ("USB_OUT", "USB Out", "Use USB output"),
            ("SWITCH", "Switch Output", "Switch USB/BLE output"),
        ] {
            assert!(
                is_bluetooth_custom_keycode(name, label, title),
                "{name} should be a Bluetooth control"
            );
        }
        assert!(!is_bluetooth_custom_keycode(
            "EH_SCR",
            "Scroll mode",
            "Set pointing devices to scroll mode"
        ));
    }

    #[test]
    fn bluetooth_tab_is_capability_gated_by_device_definition() {
        let mut picker = KeycodePicker {
            custom_keycodes: vec![
                (
                    "BT0".into(),
                    "BT0".into(),
                    "Bluetooth Profile 0".into(),
                    0x7E00,
                ),
                (
                    "EH_SCR".into(),
                    "Scroll".into(),
                    "Scroll mode".into(),
                    0x7E01,
                ),
            ],
            ..Default::default()
        };

        let tabs = picker.visible_vial_tabs();
        assert!(tabs.contains(&KeycodeTab::Bluetooth));
        assert!(tabs.contains(&KeycodeTab::Custom));

        picker.select_tab_for_keycode(0x7E00);
        assert_eq!(picker.selected_tab, KeycodeTab::Bluetooth);
        picker.select_tab_for_keycode(0x7E01);
        assert_eq!(picker.selected_tab, KeycodeTab::Custom);

        picker.custom_keycodes.clear();
        assert!(!picker.visible_vial_tabs().contains(&KeycodeTab::Bluetooth));
    }

    #[test]
    fn rmk_macro_ext_guard_hides_layer_macro_choices_and_explains_why() {
        let picker = KeycodePicker {
            supports_macro_ext_keycodes: false,
            macro_ext_keycodes_disabled_reason: Some(
                MacroExtKeycodesDisabledReason::RmkVialMacroExtUnsupported,
            ),
            ..Default::default()
        };

        assert!(picker
            .macro_layer_key_choices(MacroKeyPickKind::Tap)
            .is_empty());
        assert!(picker
            .macro_ext_keycodes_notice(crate::i18n::Language::English)
            .expect("RMK notice should be present")
            .contains("RMK"));
    }

    #[test]
    fn pending_modifier_picker_renders_layout_and_list_tabs() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker::default();
        picker.open = true;
        picker.vial_quantum_pending_mod = Some(0x0100);

        let mut render = || {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_100.0, 800.0),
            ));
            crate::app::discard_texture_deltas(ctx.run_ui(input, |_ui| {
                picker.show(
                    &ctx,
                    DeferredPickerDataState::Ready,
                    DeferredPickerDataState::Ready,
                );
            }))
        };
        let _ = render();
        let output = render();
        let mut text = Vec::new();
        for clipped_shape in &output.shapes {
            collect_text(&clipped_shape.shape, &mut text);
        }

        assert!(text.iter().any(|value| value == "List"), "{text:?}");
        assert!(text.iter().any(|value| value == "Layout"), "{text:?}");
    }

    #[test]
    fn mod_key_choices_include_ctrl_gui_for_full_and_compact_pickers() {
        let expected_label = format!("Ctrl+{}/key", crate::keycode::gui_sym());
        for compact_only in [false, true] {
            let choice = mod_key_choices(compact_only)
                .into_iter()
                .find(|choice| choice.left_value == 0x0900)
                .expect("Ctrl+GUI Mod+Key choice should be available");

            assert_eq!(choice.right_value, None);
            assert_eq!(choice.label, expected_label);
        }
    }

    #[test]
    fn shifted_symbols_are_available_to_mod_key_pickers() {
        let picker = KeycodePicker {
            regular_key_pick_allow_mod_key: true,
            supports_rmk_native_key_actions: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };

        for value in [0x0222, 0x022E] {
            let keycode = KEYCODES
                .iter()
                .find(|keycode| keycode.value == value)
                .expect("shifted symbol should exist in the shared keycode catalog");
            assert!(is_mod_key_tap_key_choice(keycode));
            assert!(picker.pending_quantum_key_supported(keycode, false));
            assert!(picker.pending_quantum_key_supported(keycode, true));
            assert!(picker
                .regular_key_pick_choices()
                .iter()
                .any(|choice| choice.value == value));
        }
    }

    #[test]
    fn macros_can_be_tap_actions_without_truncating_the_slot() {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types::modifier::ModifierCombination;
        for (base, hold) in [
            (0x3100, Action::Modifier(ModifierCombination::RCTRL)),
            (0x4300, Action::LayerOn(3)),
        ] {
            let mut picker = KeycodePicker {
                supports_rmk_native_key_actions: true,
                rmk_native_key_actions_allowed_for_target: true,
                ..Default::default()
            };
            picker.finish_quantum_pending_key(base, 0x7705, true);
            let action = KeyAction::TapHold(Action::TriggerMacro(5), hold, Default::default());
            assert_eq!(picker.result, Some(action.into()));
            assert_eq!(
                crate::rmk_native::rmk_macro_tap_hold_parts(action),
                Some((0x7705, base))
            );
            picker.select_tab_for_binding(action.into());
            assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
        }
    }

    #[test]
    fn macro_tap_hold_requires_native_support_for_the_target() {
        for (supported, allowed) in [(false, false), (true, false), (false, true)] {
            let mut picker = KeycodePicker {
                open: true,
                vial_quantum_pending_mt: Some(0x2100),
                supports_rmk_native_key_actions: supported,
                rmk_native_key_actions_allowed_for_target: allowed,
                ..Default::default()
            };
            picker.finish_quantum_pending_key(0x2100, 0x7705, true);
            assert!(picker.result.is_none());
            assert!(picker.open);
            assert_eq!(picker.vial_quantum_pending_mt, Some(0x2100));
        }
    }

    #[test]
    fn retargeting_macro_layer_tap_to_a_shifted_key_keeps_the_layer() {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types::keycode::HidKeyCode;
        use rmk_types::modifier::ModifierCombination;
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        picker.finish_quantum_pending_key(0x4300, 0x0222, true);
        assert_eq!(
            picker.result,
            Some(
                KeyAction::TapHold(
                    Action::KeyWithModifier(HidKeyCode::from(0x22), ModifierCombination::LSHIFT),
                    Action::LayerOn(3),
                    Default::default(),
                )
                .into()
            )
        );
    }

    #[test]
    fn shifted_mod_tap_uses_lossless_rmk_action_when_supported() {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types::keycode::HidKeyCode;
        use rmk_types::modifier::ModifierCombination;

        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        picker.finish_quantum_pending_key(0x2100, 0x0227, true);

        assert_eq!(
            picker.result,
            Some(
                KeyAction::TapHold(
                    Action::KeyWithModifier(HidKeyCode::Kc0, ModifierCombination::LSHIFT),
                    Action::Modifier(ModifierCombination::LCTRL),
                    Default::default(),
                )
                .into()
            )
        );

        picker.finish_quantum_pending_key(0x3100, 0x022F, true);
        assert_eq!(
            picker.result,
            Some(
                KeyAction::TapHold(
                    Action::KeyWithModifier(HidKeyCode::LeftBracket, ModifierCombination::LSHIFT,),
                    Action::Modifier(ModifierCombination::RCTRL),
                    Default::default(),
                )
                .into()
            )
        );
    }

    #[test]
    fn native_mod_tap_reopens_on_the_modifiers_tab() {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types::keycode::HidKeyCode;
        use rmk_types::modifier::ModifierCombination;

        let mut picker = KeycodePicker::default();
        picker.select_tab_for_binding(
            KeyAction::TapHold(
                Action::KeyWithModifier(HidKeyCode::LeftBracket, ModifierCombination::LSHIFT),
                Action::Modifier(ModifierCombination::RCTRL),
                Default::default(),
            )
            .into(),
        );

        assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
    }

    #[test]
    fn native_tap_hold_retarget_preserves_profile_for_macro_and_shifted_taps() {
        use crate::keyboard::{KeyBinding, VialMorseProfile};
        use rmk_types::action::Action;
        use rmk_types::keycode::HidKeyCode;
        use rmk_types::modifier::ModifierCombination;
        let hold = Action::LayerOn(3);
        let profile = VialMorseProfile {
            raw: (1u64 << 45) | 180,
            index: 7,
        };
        for (value, tap) in [
            (0x7706, Action::TriggerMacro(6)),
            (
                0x0222,
                Action::KeyWithModifier(HidKeyCode::from(0x22), ModifierCombination::LSHIFT),
            ),
        ] {
            let mut picker = KeycodePicker {
                supports_rmk_native_key_actions: true,
                rmk_native_key_actions_allowed_for_target: true,
                vial_quantum_pending_mt: Some(0x4300),
                native_tap_hold_retarget: Some(KeyBinding::VialTapHold {
                    tap: Action::TriggerMacro(5),
                    hold,
                    profile,
                }),
                ..Default::default()
            };
            picker.finish_quantum_pending_key(0x4300, value, true);
            assert_eq!(
                picker.result,
                Some(KeyBinding::VialTapHold { tap, hold, profile })
            );
            assert!(picker.native_tap_hold_retarget.is_none());
        }
    }

    #[test]
    fn cancelled_native_tap_hold_retarget_does_not_leak_into_a_new_binding() {
        use crate::keyboard::{KeyBinding, VialMorseProfile};
        use rmk_types::action::{Action, KeyAction};
        for escape in [false, true] {
            let mut picker = KeycodePicker {
                open: true,
                vial_quantum_pending_mt: Some(0x4300),
                native_tap_hold_retarget: Some(KeyBinding::VialTapHold {
                    tap: Action::TriggerMacro(5),
                    hold: Action::LayerOn(3),
                    profile: VialMorseProfile {
                        raw: (1u64 << 45) | 180,
                        index: 7,
                    },
                }),
                ..Default::default()
            };
            if escape {
                let ctx = egui::Context::default();
                let _ = crate::app::discard_texture_deltas(ctx.run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::Key {
                            key: Key::Escape,
                            physical_key: Some(Key::Escape),
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                    |_ui| picker.show_pending_picker(&ctx),
                ));
            } else {
                picker.close_from_backdrop();
            }
            assert!(picker.native_tap_hold_retarget.is_none());
            assert!(picker.result.is_none());
            picker.open_full_key_picker(KeycodeTab::Modifiers);
            picker.supports_rmk_native_key_actions = true;
            picker.rmk_native_key_actions_allowed_for_target = true;
            picker.vial_quantum_pending_mt = Some(0x4200);
            picker.finish_quantum_pending_key(0x4200, 0x7706, true);
            assert_eq!(
                picker.result,
                Some(
                    KeyAction::TapHold(
                        Action::TriggerMacro(6),
                        Action::LayerOn(2),
                        Default::default(),
                    )
                    .into()
                )
            );
        }
    }

    #[test]
    fn gui_chord_mod_tap_retarget_preserves_held_modifiers() {
        for (base, tap_key, expected) in [(0x2900, 0x0005, 0x2905), (0x2A00, 0x0006, 0x2A06)] {
            let mut picker = KeycodePicker::default();
            picker.finish_quantum_pending_key(base, tap_key, true);

            assert_eq!(picker.result, Some(expected.into()));
        }
    }

    #[test]
    fn key_override_trigger_picker_accepts_qmk_and_rmk_fork_dual_role_values() {
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            ..Default::default()
        };

        picker.open_key_override_trigger_picker(0x4104);

        assert!(picker.open);
        assert!(!picker.regular_key_pick);
        assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
        assert!(!picker.rmk_native_key_actions_allowed_for_target);
        for value in [0x2204, 0x4104] {
            assert!(picker.picker_value_supported(value));
        }
        for value in [0x0000, 0x0001, 0x00E0, 0x00E7] {
            assert!(!picker.picker_value_supported(value));
        }

        picker.assign_keycode_value(0x00E1);
        assert!(picker.result.is_none());
        assert!(picker.open);

        // RMK Fork's Vial adapter converts this shared wire value to
        // KeyAction::TapHold on-device; Entropy must not collapse it to zero.
        picker.finish_quantum_pending_key(0x2200, 0x0004, true);
        assert_eq!(picker.result, Some(0x2204.into()));
    }

    #[test]
    fn ordinary_full_picker_resets_key_override_trigger_policy() {
        let mut picker = KeycodePicker::default();
        picker.open_key_override_trigger_picker(0);
        assert!(!picker.picker_value_supported(0x00E1));

        picker.open_full_key_picker(KeycodeTab::Basic);
        assert!(picker.picker_value_supported(0x00E1));
    }

    #[test]
    fn magic_picker_rows_and_assignment_follow_the_target_bitmap() {
        let mut picker = KeycodePicker::default();
        picker.magic_keycodes = 1;

        assert!(picker.picker_value_supported(0x7000));
        assert!(!picker.picker_value_supported(0x7001));
        assert!(picker
            .cached_tab_rows(KeycodeTab::Special)
            .iter()
            .any(|row| row.action == PickerAction::Assign(0x7000.into())));
        assert!(!picker
            .cached_tab_rows(KeycodeTab::Special)
            .iter()
            .any(|row| row.action == PickerAction::Assign(0x7001.into())));

        picker.assign_keycode_value(0x7001);
        assert!(picker.result.is_none());
    }
}

#[cfg(test)]
mod version_compat_numero_tests {
    use super::*;
    #[test]
    fn extended_russian_letter_authoring_and_cache_follow_device_capability() {
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_symbols: true,
            supports_universal_russian_letters: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        let old = picker.row_fingerprint();
        for id in 0xB5..=0xB7 {
            let binding = crate::universal_symbols::binding(id);
            assert!(!picker.cached_tab_rows(KeycodeTab::Special).iter().any(|r| r.action == PickerAction::Assign(binding)));
            picker.perform_picker_action(PickerAction::Assign(binding));
            assert!(picker.result.is_none());
        }
        picker.supports_extended_russian_letters = true;
        assert_ne!(old, picker.row_fingerprint());
        for id in 0xB5..=0xB7 {
            let binding = crate::universal_symbols::binding(id);
            assert!(picker.cached_tab_rows(KeycodeTab::Special).iter().any(|r| r.action == PickerAction::Assign(binding)));
            picker.perform_picker_action(PickerAction::Assign(binding));
            assert_eq!(picker.result.take(), Some(binding));
        }
        picker.supports_extended_russian_letters = false;
        assert!(!picker.cached_tab_rows(KeycodeTab::Special).iter().any(|r| r.action == PickerAction::Assign(crate::universal_symbols::binding(0xB5))));
    }

    #[test]
    fn version_compat_numero_authoring_and_cache_follow_device_changes() {
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_symbols: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        let numero = crate::universal_symbols::binding(180);
        picker.perform_picker_action(PickerAction::Assign(numero));
        assert!(picker.result.is_none());
        let old = picker.row_fingerprint();
        picker.supports_universal_numero = true;
        assert_ne!(old, picker.row_fingerprint());
        assert!(picker
            .cached_tab_rows(KeycodeTab::UniversalSymbols)
            .iter()
            .any(|r| r.action == PickerAction::Assign(numero)));
        picker.perform_picker_action(PickerAction::Assign(numero));
        assert_eq!(picker.result, Some(numero));
        picker.supports_universal_numero = false;
        assert!(!picker
            .cached_tab_rows(KeycodeTab::UniversalSymbols)
            .iter()
            .any(|r| r.action == PickerAction::Assign(numero)));
    }
    #[test]
    fn version_compat_old_broad_bit_does_not_offer_numero() {
        let picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            rmk_native_key_actions_allowed_for_target: true,
            ..Default::default()
        };
        assert!(!picker
            .tab_rows(KeycodeTab::UniversalSymbols)
            .iter()
            .any(|r| r.action == PickerAction::Assign(crate::universal_symbols::binding(180))));
        assert!(picker
            .tab_rows(KeycodeTab::UniversalSymbols)
            .iter()
            .any(|r| r.action == PickerAction::Assign(crate::universal_symbols::binding(144))));
    }
}

/// Universal Symbols as a section inside another chooser (e.g. the Tap Dance
/// key picker). Returns the picked binding.
fn show_universal_symbol_section(
    ui: &mut egui::Ui,
    language: crate::i18n::Language,
    supports_numero: bool,
) -> Option<crate::keyboard::KeyBinding> {
    show_section_heading(
        ui,
        tr_picker(language, "key_picker.section_universal_symbols"),
    );
    match show_row_grid(ui, &universal_symbol_rows(language, supports_numero)) {
        Some(PickerAction::Assign(binding)) => Some(binding),
        _ => None,
    }
}

/// Universal Russian letters as a section inside another chooser. Returns
/// the picked binding.
fn show_universal_russian_letter_section(
    ui: &mut egui::Ui,
    language: crate::i18n::Language,
    extended: bool,
) -> Option<crate::keyboard::KeyBinding> {
    ui.add_space(crate::ui_style::modal_space_sm());
    let section = crate::i18n::tr_catalog(language, "key_picker_text.international");
    show_section_heading(ui, section);
    let rows = universal_russian_letter_rows(language, KeycodeTab::Special, section, extended);
    match show_row_grid(ui, &rows) {
        Some(PickerAction::Assign(binding)) => Some(binding),
        _ => None,
    }
}

fn picker_tab_label(language: crate::i18n::Language, tab: KeycodeTab) -> &'static str {
    tr_picker(language, tab.i18n_key())
}

fn picker_mod_key_label(base: u16) -> String {
    format!("{}/key", picker_modifier_label_from_bits(base >> 8))
}

#[derive(Clone, Debug, PartialEq)]
struct ModKeyChoice {
    label: String,
    left_value: u16,
    right_value: Option<u16>,
    mod_name: String,
    compact: bool,
}

fn mod_key_choices(compact_only: bool) -> Vec<ModKeyChoice> {
    let gui = gui_label(false);
    let choices = vec![
        ModKeyChoice {
            label: picker_mod_key_label(0x0100),
            left_value: 0x0100,
            right_value: Some(0x1100),
            mod_name: "Ctrl".into(),
            compact: true,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0200),
            left_value: 0x0200,
            right_value: Some(0x1200),
            mod_name: "Shift".into(),
            compact: true,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0400),
            left_value: 0x0400,
            right_value: Some(0x1400),
            mod_name: "Alt".into(),
            compact: true,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0800),
            left_value: 0x0800,
            right_value: Some(0x1800),
            mod_name: gui.to_string(),
            compact: true,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0300),
            left_value: 0x0300,
            right_value: None,
            mod_name: "Ctrl+Shift".into(),
            compact: false,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0500),
            left_value: 0x0500,
            right_value: None,
            mod_name: "Ctrl+Alt".into(),
            compact: false,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0900),
            left_value: 0x0900,
            right_value: None,
            mod_name: format!("Ctrl+{gui}"),
            compact: true,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0600),
            left_value: 0x0600,
            right_value: None,
            mod_name: "Shift+Alt (LSA)".into(),
            compact: false,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0700),
            left_value: 0x0700,
            right_value: None,
            mod_name: "Ctrl+Shift+Alt".into(),
            compact: false,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0A00),
            left_value: 0x0A00,
            right_value: None,
            mod_name: format!("{gui}+Shift"),
            compact: false,
        },
        ModKeyChoice {
            label: picker_mod_key_label(0x0F00),
            left_value: 0x0F00,
            right_value: None,
            mod_name: format!("Ctrl+Shift+Alt+{}", gui_mod_name()),
            compact: false,
        },
    ];

    choices
        .into_iter()
        .filter(|choice| !compact_only || choice.compact)
        .collect()
}

fn picker_mod_tap_label(base: u16) -> String {
    format!(
        "Hold {}/key",
        picker_modifier_label_from_bits((base >> 8) & 0x1F)
    )
}

fn picker_modifier_label_from_bits(mods: u16) -> String {
    modifier_label_from_bits(mods)
        .replace("Ctl", "Ctrl")
        .replace("Sft", "Shift")
}

fn is_bluetooth_custom_keycode(name: &str, label: &str, title: &str) -> bool {
    let name = name.trim().to_ascii_uppercase();
    let description = format!("{label} {title}").to_ascii_lowercase();
    let numbered_profile = name
        .strip_prefix("BT")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit()));

    numbered_profile
        || name.starts_with("BT_")
        || name.ends_with("_BT")
        || matches!(name.as_str(), "USB_OUT" | "AUTO_OUT")
        || (name == "SWITCH"
            && description.contains("usb")
            && (description.contains("bluetooth") || description.contains("ble")))
}

fn picker_action_label(label: &str) -> String {
    match label {
        "Brightness -" => "Bright\n-".to_string(),
        "Brightness +" => "Bright\n+".to_string(),
        "Saturation -" => "Sat\n-".to_string(),
        "Saturation +" => "Sat\n+".to_string(),
        "Hue -" => "Hue\n-".to_string(),
        "Hue +" => "Hue\n+".to_string(),
        "Speed -" => "Speed\n-".to_string(),
        "Speed +" => "Speed\n+".to_string(),
        "Effect -" => "Effect\n-".to_string(),
        "Effect +" => "Effect\n+".to_string(),
        "Prev Mode" => "Mode\nPrev".to_string(),
        "Next Mode" => "Mode\nNext".to_string(),
        other => other.to_string(),
    }
}

impl Default for KeycodePicker {
    fn default() -> Self {
        Self {
            open: false,
            action_firmware: crate::action_support::FirmwareFamily::Unknown,
            lighting_backend: crate::action_support::LightingBackend::Unknown,
            selected_tab: KeycodeTab::Basic,
            basic_layout: BasicPickerLayout::Qwerty,
            popup_view_mode: PickerViewMode::default(),
            search: PickerSearch::default(),
            row_cache: RowCache::default(),
            result: None,
            custom_keycodes: vec![],
            supports_rgb: false,
            supports_macro: false,
            supports_tap_dance: false,
            supports_mouse_keys: false,
            supports_combo: false,
            supports_auto_shift: false,
            supports_caps_word: false,
            supports_repeat_key: false,
            supports_alt_repeat_key: false,
            supports_layer_lock: false,
            supports_persistent_default_layer: false,
            supports_macro_ext_keycodes: false,
            supports_universal_macros: false,
            supports_rmk_native_key_actions: false,
            supports_universal_numero: false,
            supports_universal_symbols: false,
            supports_universal_russian_letters: false,
            supports_extended_russian_letters: false,
            supports_rmk_native_combo_output: false,
            supports_rmk_native_tap_dance_actions: false,
            magic_keycodes: 0,
            rynk_board: false,
            rmk_native_key_actions_allowed_for_target: false,
            value_policy: PickerValuePolicy::default(),
            macro_ext_keycodes_disabled_reason: None,
            layer_names: (0..16).map(|i| i.to_string()).collect(),
            layer_count: 0,
            layer_has_content: vec![true; 16],
            vial_quantum_pending_mod: None,
            vial_quantum_pending_mt: None,
            native_tap_hold_retarget: None,
            vial_layer_pending: None,
            regular_key_pick: false,
            regular_key_pick_allow_mod_key: false,
            regular_mod_key_pick: None,
            macro_inline_selected: None,
            macro_count: 0,
            tap_dance_entries: vec![],
            tap_dance_names: vec![],
            tap_dance_undo_stack: vec![],
            tap_dance_editor_open: None,
            tap_dance_dirty: false,
            tap_dance_synced_entries: vec![],
            td_key_pick: None,
            td_mod_key_pick: None,
            macro_texts: vec![Vec::new(); 16],
            macro_names: vec![String::new(); 16],
            macro_descriptions: vec![String::new(); 16],
            macro_metadata_dirty: false,
            macro_actions: vec![vec![]; 16],
            macro_undo_stack: Vec::new(),
            macro_clipboard: None,
            macro_text_ascii_replaced: None,
            macro_key_pick: None,
            macro_mod_key_pick: None,
            advanced_slot_picker: None,
            macros_dirty: false,
            macro_edit_revision: 0,
            macro_attempted_revision: None,
            popup_state: PopupState::default(),
            language: crate::i18n::default_language(),
            key_legend_layout: KeyLegendLayout::default(),
            show_shifted_number_symbols: true,
            deferred_retry_tab: None,
        }
    }
}

impl KeycodePicker {
    pub(crate) fn has_open_modal(&self) -> bool {
        self.open
            || self.macro_key_pick.is_some()
            || self.td_key_pick.is_some()
            || self.td_mod_key_pick.is_some()
            || self.advanced_slot_picker.is_some()
    }

    pub(crate) fn mark_macros_dirty(&mut self) {
        self.macros_dirty = true;
        self.macro_edit_revision = self.macro_edit_revision.wrapping_add(1);
        self.macro_attempted_revision = None;
    }

    pub(crate) fn mark_macros_clean(&mut self) {
        self.macros_dirty = false;
        self.macro_attempted_revision = None;
    }

    fn universal_symbols_available(&self) -> bool {
        self.native_universal_symbols_available()
            || self.custom_keycodes.iter().any(|(name, label, title, value)| {
                self.picker_value_supported(*value)
                    && self.custom_keycode_tab(name, label, title) == KeycodeTab::UniversalSymbols
            })
    }

    fn native_universal_symbols_available(&self) -> bool {
        self.supports_universal_symbols
            && self.supports_rmk_native_key_actions
            && self.rmk_native_key_actions_allowed_for_target
    }

    fn universal_russian_letters_available(&self) -> bool {
        self.supports_universal_russian_letters
            && self.supports_rmk_native_key_actions
            && self.rmk_native_key_actions_allowed_for_target
    }

    fn picker_keycode_tooltip(
        &self,
        value: u16,
        custom_pairs: &[crate::keyboard::CustomKeycode],
    ) -> String {
        keycode_tooltip(value, custom_pairs, &self.layer_names)
    }

    pub(crate) fn picker_value_supported(&self, value: u16) -> bool {
        self.action_keycode_support(value).is_supported()
            && match self.value_policy {
                PickerValuePolicy::Any | PickerValuePolicy::RmkKeyOverrideReplacement => true,
                PickerValuePolicy::KeyOverrideTrigger => {
                    !matches!(value, 0x0000 | 0x0001 | 0x00E0..=0x00E7)
                }
            }
    }

    fn assign_keycode_value(&mut self, value: u16) {
        if !self.picker_value_supported(value) {
            return;
        }
        self.result = Some(crate::keyboard::KeyBinding::Vial(value));
        self.open = false;
    }

    fn macro_key_pick_kind(&self, macro_idx: usize, action_idx: usize) -> Option<MacroKeyPickKind> {
        self.macro_actions
            .get(macro_idx)
            .and_then(|actions| actions.get(action_idx))
            .and_then(|action| match action {
                MacroAction::Tap(_) => Some(MacroKeyPickKind::Tap),
                MacroAction::Down(_) => Some(MacroKeyPickKind::Down),
                MacroAction::Up(_) => Some(MacroKeyPickKind::Up),
                _ => None,
            })
    }

    fn set_macro_key_pick_value(&mut self, macro_idx: usize, action_idx: usize, value: u16) {
        let value = if let Some(base) = self.macro_mod_key_pick {
            if !KEYCODES
                .iter()
                .any(|kc| kc.value == value && is_mod_key_tap_key_choice(kc))
            {
                return;
            }
            base | value
        } else {
            value
        };
        let target = match self.macro_key_pick_kind(macro_idx, action_idx) {
            Some(MacroKeyPickKind::Tap) => BindingTarget::Macro,
            Some(MacroKeyPickKind::Down | MacroKeyPickKind::Up) => BindingTarget::MacroHold,
            None => return,
        };
        if !self.binding_support(value.into(), target).is_supported() { return; }
        let mut changed = false;
        if let Some(MacroAction::Tap(kc) | MacroAction::Down(kc) | MacroAction::Up(kc)) = self
            .macro_actions
            .get_mut(macro_idx)
            .and_then(|actions| actions.get_mut(action_idx))
        {
            changed = *kc != value;
            *kc = value;
        }
        if changed {
            self.encode_macro(macro_idx);
            self.mark_macros_dirty();
        }
        self.macro_key_pick = None;
        self.macro_mod_key_pick = None;
        self.advanced_slot_picker = None;
    }

    fn macro_universal_key_choices(&self, kind: MacroKeyPickKind) -> Vec<(u16, String, String)> {
        if kind != MacroKeyPickKind::Tap
            || !self.supports_universal_macros
            || !self.supports_universal_symbols
            || !self.supports_macro_ext_keycodes
        {
            return Vec::new();
        }
        crate::universal_symbols::CONTROLS
            .iter()
            .map(|item| item.user_id)
            .chain(
                crate::universal_symbols::SYMBOLS
                    .iter()
                    .map(|item| item.user_id),
            )
            .chain(
                crate::universal_symbols::RUSSIAN_LETTERS
                    .iter()
                    .filter(|_| self.supports_universal_russian_letters)
                    .map(|item| item.user_id),
            )
            // Match the firmware macro aliases, independently of keymap support.
            .filter(|id| matches!(id, 0x80..=0x84 | 0x90..=0xB3))
            .filter(|id| self.binding_support((0x7E00 | u16::from(*id)).into(), BindingTarget::Macro).is_supported())
            .map(|id| {
                let label = crate::universal_symbols::label_for_user_id(id).unwrap();
                let tooltip = crate::universal_symbols::tooltip(
                    crate::universal_symbols::binding(id).rmk_action().unwrap(),
                )
                .unwrap();
                (
                    0x7E00 | u16::from(id),
                    label,
                    crate::i18n::tr_text(self.language, &tooltip),
                )
            })
            .collect()
    }

    fn macro_layer_key_choices(&self, kind: MacroKeyPickKind) -> Vec<(u16, String, String)> {
        if !self.supports_macro_ext_keycodes {
            return Vec::new();
        }

        let target = if kind == MacroKeyPickKind::Tap { BindingTarget::Macro } else { BindingTarget::MacroHold };
        self.layer_action_key_choices(kind).into_iter()
            .filter(|(value, _, _)| self.binding_support((*value).into(), target).is_supported())
            .collect()
    }

    fn macro_ext_keycodes_notice(&self, language: crate::i18n::Language) -> Option<&'static str> {
        match self.macro_ext_keycodes_disabled_reason? {
            MacroExtKeycodesDisabledReason::RmkVialMacroExtUnsupported => match language {
                crate::i18n::Language::Russian => Some(
                    "RMK сейчас не выполняет Vial extended macro keycodes. Действия слоев в macro отключены, чтобы не сохранять macro, которые не сработают на клавиатуре.",
                ),
                crate::i18n::Language::English => Some(
                    "RMK currently does not execute Vial extended macro keycodes. Layer actions in macros are disabled to avoid saving macros that will not work on the keyboard.",
                ),
            },
        }
    }

    fn layer_action_key_choices(&self, kind: MacroKeyPickKind) -> Vec<(u16, String, String)> {
        let ops: Vec<(u16, &str)> = match kind {
            MacroKeyPickKind::Tap => {
                let mut ops = vec![
                    (0x5260, "TG"),
                    (0x5200, "TO"),
                    (0x5240, "DF"),
                    (0x5280, "OSL"),
                ];
                if self.supports_persistent_default_layer {
                    ops.push((0x52E0, "PDF"));
                }
                ops
            }
            MacroKeyPickKind::Down | MacroKeyPickKind::Up => vec![(0x5220, "MO")],
        };

        let count = self.layer_count.max(1);
        ops.into_iter()
            .flat_map(|(base, op)| {
                (0..count).map(move |layer| {
                    let value = base | layer as u16;
                    let label = self.layer_action_key_label(op, layer);
                    let tooltip = keycode_tooltip(value, &[], &self.layer_names);
                    (value, label, tooltip)
                })
            })
            .collect()
    }

    fn layer_action_key_label(&self, op: &str, layer: usize) -> String {
        match self.layer_names.get(layer) {
            Some(name) if !name.is_empty() && name != &layer.to_string() => {
                format!("{op}({layer})\n{name}")
            }
            _ => format!("{op}({layer})"),
        }
    }

    fn finish_quantum_pending_key(&mut self, base: u16, key_value: u16, is_mt: bool) {
        let is_macro = (0x7700..=0x77FF).contains(&key_value);
        let native_tap_hold = is_mt
            && self.supports_rmk_native_key_actions
            && self.rmk_native_key_actions_allowed_for_target;
        if is_mt && (is_macro || self.native_tap_hold_retarget.is_some()) && !native_tap_hold {
            return;
        }
        let binding = if native_tap_hold
            && (self.native_tap_hold_retarget.is_some()
                || is_macro
                || (0x0100..0x2000).contains(&key_value))
        {
            use crate::keyboard::KeyBinding;
            use rmk_types::action::{Action, KeyAction};
            use rmk_types::keycode::HidKeyCode;
            use rmk_types::modifier::ModifierCombination;
            let tap = if is_macro {
                Action::TriggerMacro((key_value - 0x7700) as u8)
            } else {
                Action::KeyWithModifier(
                    HidKeyCode::from((key_value & 0x00FF) as u8),
                    ModifierCombination::from_packed_bits((key_value >> 8) as u8),
                )
            };
            match self.native_tap_hold_retarget {
                Some(KeyBinding::VialTapHold { hold, profile, .. }) => {
                    KeyBinding::VialTapHold { tap, hold, profile }
                }
                Some(KeyBinding::Rmk(KeyAction::TapHold(_, hold, profile))) => {
                    KeyAction::TapHold(tap, hold, profile).into()
                }
                _ => {
                    let hold = if base & 0xF000 == 0x4000 {
                        Action::LayerOn(((base >> 8) & 0x0F) as u8)
                    } else {
                        Action::Modifier(ModifierCombination::from_packed_bits(
                            ((base >> 8) & 0x1F) as u8,
                        ))
                    };
                    KeyAction::TapHold(tap, hold, Default::default()).into()
                }
            }
        } else {
            crate::keyboard::KeyBinding::Vial(base | key_value)
        };
        let target = if self.rmk_native_key_actions_allowed_for_target {
            BindingTarget::Key
        } else {
            BindingTarget::OverrideReplacement
        };
        if !self.binding_support(binding, target).is_supported() {
            return;
        }
        self.result = Some(binding);
        self.vial_quantum_pending_mod = None;
        self.vial_quantum_pending_mt = None;
        self.native_tap_hold_retarget = None;
        self.open = false;
    }

    fn pending_quantum_key_supported(
        &self,
        keycode: &crate::keycode::Keycode,
        is_mt: bool,
    ) -> bool {
        (is_8bit_tap_key_choice(keycode) && !matches!(keycode.category, KeycodeCategory::Modifier))
            || (is_shifted_hid_key_choice(keycode)
                && (!is_mt
                    || (self.supports_rmk_native_key_actions
                        && self.rmk_native_key_actions_allowed_for_target)))
    }

    pub(crate) fn close_from_backdrop(&mut self) {
        self.open = false;
        self.regular_key_pick = false;
        self.regular_key_pick_allow_mod_key = false;
        self.regular_mod_key_pick = None;
        self.vial_quantum_pending_mod = None;
        self.vial_quantum_pending_mt = None;
        self.native_tap_hold_retarget = None;
        self.vial_layer_pending = None;
        self.advanced_slot_picker = None;
        self.macro_key_pick = None;
        self.macro_mod_key_pick = None;
        self.td_key_pick = None;
        self.td_mod_key_pick = None;
        self.rmk_native_key_actions_allowed_for_target = false;
        self.value_policy = PickerValuePolicy::Any;
    }

    pub(crate) fn open_regular_key_picker_with_mod_key(&mut self, allow_mod_key: bool) {
        self.result = None;
        self.open = true;
        self.regular_key_pick = true;
        self.regular_key_pick_allow_mod_key = allow_mod_key;
        self.regular_mod_key_pick = None;
        self.search.reset();
        self.vial_quantum_pending_mod = None;
        self.vial_quantum_pending_mt = None;
        self.native_tap_hold_retarget = None;
        self.vial_layer_pending = None;
        self.advanced_slot_picker = None;
        self.rmk_native_key_actions_allowed_for_target = false;
        self.value_policy = PickerValuePolicy::Any;
    }

    pub(crate) fn open_key_override_replacement_picker(&mut self, allow_momentary_layers: bool) {
        self.open_regular_key_picker_with_mod_key(true);
        if allow_momentary_layers {
            self.value_policy = PickerValuePolicy::RmkKeyOverrideReplacement;
        }
    }

    pub(crate) fn open_full_key_picker(&mut self, selected_tab: KeycodeTab) {
        self.result = None;
        self.open = true;
        self.regular_key_pick = false;
        self.regular_key_pick_allow_mod_key = false;
        self.regular_mod_key_pick = None;
        self.search.reset();
        self.vial_quantum_pending_mod = None;
        self.vial_quantum_pending_mt = None;
        self.native_tap_hold_retarget = None;
        self.vial_layer_pending = None;
        self.rmk_native_key_actions_allowed_for_target = false;
        self.value_policy = PickerValuePolicy::Any;
        self.macro_inline_selected = None;
        self.tap_dance_editor_open = None;
        self.td_key_pick = None;
        self.td_mod_key_pick = None;
        self.selected_tab = selected_tab;
    }

    pub(crate) fn open_key_override_trigger_picker(&mut self, current_value: u16) {
        self.open_full_key_picker(KeycodeTab::Basic);
        self.value_policy = PickerValuePolicy::KeyOverrideTrigger;

        // QMK Key Overrides and RMK Fork share Vial's u16 entry here. RMK's
        // firmware adapter converts representable LT/MT values to TapHold;
        // native RMK actions require a separate lossless Fork endpoint.
        self.rmk_native_key_actions_allowed_for_target = false;
        if self.picker_value_supported(current_value) {
            self.select_tab_for_keycode(current_value);
        }
    }

    pub(crate) fn select_tab_for_keycode(&mut self, value: u16) {
        let custom_keycode = self
            .custom_keycodes
            .iter()
            .find(|(_, _, _, custom_value)| *custom_value == value);
        let preferred_tab = match custom_keycode {
            Some((name, label, title, _)) => self.custom_keycode_tab(name, label, title),
            _ => KeycodeTab::preferred_for_vial_keycode(value, custom_keycode.is_some()),
        };
        self.selected_tab = if self.vial_tab_supported(preferred_tab) {
            preferred_tab
        } else {
            KeycodeTab::Basic
        };
    }

    pub(crate) fn select_tab_for_binding(&mut self, binding: crate::keyboard::KeyBinding) {
        match binding {
            crate::keyboard::KeyBinding::Vial(value) => self.select_tab_for_keycode(value),
            crate::keyboard::KeyBinding::Rmk(rmk_types::action::KeyAction::TapHold(_, _, _)) => {
                self.selected_tab = KeycodeTab::Modifiers
            }
            crate::keyboard::KeyBinding::Rmk(action)
                if crate::universal_symbols::russian_letter_user_id(action).is_some() =>
            {
                self.selected_tab = KeycodeTab::Special
            }
            crate::keyboard::KeyBinding::Rmk(action)
                if crate::universal_symbols::user_id(action).is_some() =>
            {
                self.selected_tab = KeycodeTab::UniversalSymbols
            }
            crate::keyboard::KeyBinding::Rmk(_)
            | crate::keyboard::KeyBinding::VialTapHold { .. } => {
                self.selected_tab = KeycodeTab::Basic
            }
            crate::keyboard::KeyBinding::Rynk(action) => {
                match crate::rynk::native_v1::v1_label_action(action) {
                    Some(action) => self.select_tab_for_binding(action.into()),
                    None => self.selected_tab = KeycodeTab::Basic,
                }
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        macro_data_state: DeferredPickerDataState,
        tap_dance_data_state: DeferredPickerDataState,
    ) {
        if self.macro_key_pick.is_none() {
            self.macro_mod_key_pick = None;
        }
        let macro_key_pick_open = self.macro_key_pick.is_some();
        let regular_key_pick_open = self.regular_key_pick || self.regular_mod_key_pick.is_some();
        let layer_pick_open = self.vial_layer_pending.is_some();
        let pending_key_pick_open =
            self.vial_quantum_pending_mod.is_some() || self.vial_quantum_pending_mt.is_some();
        let td_key_pick_open = self.td_key_pick.is_some() || self.td_mod_key_pick.is_some();
        let advanced_slot_open = self.advanced_slot_picker.is_some();

        self.popup_state
            .begin_frame(PopupKey::PickerWindow, self.open);
        self.popup_state
            .begin_frame(PopupKey::MacroKeyPickWindow, macro_key_pick_open);
        self.popup_state
            .begin_frame(PopupKey::RegularKeyPickWindow, regular_key_pick_open);
        self.popup_state
            .begin_frame(PopupKey::PickLayerWindow, layer_pick_open);
        self.popup_state
            .begin_frame(PopupKey::PendingKeyPickWindow, pending_key_pick_open);
        self.popup_state
            .begin_frame(PopupKey::TdKeyPickWindow, td_key_pick_open);
        self.popup_state
            .begin_frame(PopupKey::AdvancedSlotWindow, advanced_slot_open);

        if !self.open && !macro_key_pick_open && !td_key_pick_open && !advanced_slot_open {
            return;
        }

        // If pending mod/MT — show only the minimal second picker, not the full picker
        let has_pending = self.vial_quantum_pending_mod.is_some()
            || self.vial_quantum_pending_mt.is_some()
            || self.vial_layer_pending.is_some();
        if has_pending {
            self.show_pending_picker(ctx);
            return;
        }

        if self.regular_key_pick {
            self.show_regular_key_picker(ctx);
            return;
        }

        // Macro key picker (sub-window of macro editor)
        if let Some((macro_idx, action_idx)) = self.macro_key_pick {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.macro_mod_key_pick.take().is_none() {
                    self.macro_key_pick = None;
                }
                return;
            }
            let pending_mod_key = self.macro_mod_key_pick;
            let mut pick_open = true;
            let popup_size = key_picker_popup_size(ctx);
            let title = pending_mod_key.map_or_else(
                || tr_picker(self.language, "key_picker.pick_key_title").to_owned(),
                |base| {
                    format!(
                        "{}: {}",
                        tr_picker(self.language, "key_picker.pick_modifier_combo_title"),
                        picker_mod_key_label(base)
                    )
                },
            );
            crate::ui_style::centered_modal_window(
                ctx,
                &title,
                self.popup_state.id(PopupKey::MacroKeyPickWindow),
                &mut pick_open,
                popup_size,
            )
            .show(ctx, |ui| {
                apply_picker_button_visuals(ui);
                self.show_popup_view_mode_header(ui);
                crate::ui_style::modal_intro(
                    ui,
                    tr_picker(self.language, "key_picker.press_key_or_click"),
                );
                crate::ui_style::modal_hint(
                    ui,
                    tr_picker(
                        self.language,
                        if pending_mod_key.is_some() {
                            "key_picker.pending_mod_hint"
                        } else {
                            "key_picker.best_for_normal"
                        },
                    ),
                );
                ui.add_space(crate::ui_style::modal_space_xs());
                // Physical key capture
                ctx.input(|i| {
                    for event in &i.events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = event
                        {
                            if let Some(qmk) = egui_key_to_qmk(*key, *modifiers) {
                                if qmk > 0 && (qmk < 0x0100 || self.supports_macro_ext_keycodes) {
                                    self.set_macro_key_pick_value(macro_idx, action_idx, qmk);
                                    if self.macro_key_pick.is_none() {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                });
                if picker_button(
                    ui,
                    tr_picker(
                        self.language,
                        if pending_mod_key.is_some() {
                            "key_picker.cancel"
                        } else {
                            "key_picker.none_clear"
                        },
                    ),
                    crate::ui_style::modal_action_button_size(),
                    true,
                    false,
                )
                .clicked()
                {
                    if pending_mod_key.is_some() {
                        self.macro_mod_key_pick = None;
                    } else {
                        self.set_macro_key_pick_value(macro_idx, action_idx, 0);
                    }
                }
                ui.add_space(4.0);
                let layer_choices = self
                    .macro_key_pick_kind(macro_idx, action_idx)
                    .map(|kind| self.macro_layer_key_choices(kind))
                    .unwrap_or_default();
                let universal_choices = self
                    .macro_key_pick_kind(macro_idx, action_idx)
                    .map(|kind| self.macro_universal_key_choices(kind))
                    .unwrap_or_default();
                let supports_macro_ext_keycodes = self.supports_macro_ext_keycodes;
                let key_choices: Vec<&'static crate::keycode::Keycode> = KEYCODES
                    .iter()
                    .filter(|kc| {
                        (if pending_mod_key.is_some() {
                            is_mod_key_tap_key_choice(kc)
                        } else {
                            supports_macro_ext_keycodes || is_8bit_tap_key_choice(kc)
                        }) && !kc.name.starts_with("RGB_")
                    })
                    .collect();
                egui::ScrollArea::vertical()
                    .max_height(key_picker_popup_scroll_height(popup_size))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.macro_key_pick.is_some()
                            && pending_mod_key.is_none()
                            && self.supports_macro_ext_keycodes
                            && self.popup_view_mode == PickerViewMode::List
                        {
                            if let Some(base) = self.show_mod_key_section(ui, false) {
                                self.macro_mod_key_pick = Some(base);
                            }
                        }
                        if self.macro_key_pick.is_some()
                            && pending_mod_key.is_none()
                            && !universal_choices.is_empty()
                        {
                            if let Some(value) = show_grouped_popup_choice_buttons(
                                ui,
                                vec![(
                                    tr_picker(
                                        self.language,
                                        "key_picker.section_universal_symbols",
                                    ),
                                    universal_choices,
                                )],
                                self.language,
                            ) {
                                self.set_macro_key_pick_value(macro_idx, action_idx, value);
                            }
                        }
                        if self.macro_key_pick.is_some()
                            && pending_mod_key.is_none()
                            && supports_macro_ext_keycodes
                        {
                            if let Some(value) = self.show_device_keycode_choice_section(ui, true) {
                                self.set_macro_key_pick_value(macro_idx, action_idx, value);
                            }
                            if self.macro_key_pick.is_some() {
                                if let Some(value) = show_grouped_popup_choice_buttons(
                                    ui,
                                    vec![("Layers", layer_choices)],
                                    self.language,
                                ) {
                                    self.set_macro_key_pick_value(macro_idx, action_idx, value);
                                }
                            }
                            if self.macro_key_pick.is_some() {
                                if let Some(value) = self.show_custom_keycode_choice_section(ui) {
                                    self.set_macro_key_pick_value(macro_idx, action_idx, value);
                                }
                            }
                        }
                        if self.macro_key_pick.is_some() {
                            match self.popup_view_mode {
                                PickerViewMode::Layout => {
                                    if let Some(value) =
                                        self.show_popup_key_choice_view(ui, key_choices, true)
                                    {
                                        self.set_macro_key_pick_value(macro_idx, action_idx, value);
                                    }
                                }
                                PickerViewMode::List => {
                                    if let Some(value) = show_grouped_popup_key_buttons(
                                        ui,
                                        key_choices,
                                        &self.layer_names,
                                        true,
                                        self.language,
                                        self.key_legend_layout,
                                    ) {
                                        self.set_macro_key_pick_value(macro_idx, action_idx, value);
                                    }
                                }
                            }
                        }
                    });
            });
            if !pick_open {
                self.macro_key_pick = None;
                self.macro_mod_key_pick = None;
            }
            // Don't show macro editor while key picker is open
            return;
        }

        // Tap dance key picker
        if let Some((td_idx, field)) = self.td_key_pick {
            self.show_td_key_picker(ctx, td_idx, field);
            return;
        }
        if let Some((td_idx, field, _base)) = self.td_mod_key_pick {
            self.show_td_key_picker(ctx, td_idx, field);
            return;
        }

        let advanced_escape_consumed = self.close_advanced_slot_picker_on_escape(
            advanced_slot_open && ctx.input(|input| input.key_pressed(Key::Escape)),
        );
        self.show_vial(
            ctx,
            macro_data_state,
            tap_dance_data_state,
            !advanced_escape_consumed,
        );
        self.show_advanced_slot_picker(ctx);
    }

    // ─────────────────────────── VIAL PICKER ────────────────────────────────

    fn show_vial(
        &mut self,
        ctx: &egui::Context,
        macro_data_state: DeferredPickerDataState,
        tap_dance_data_state: DeferredPickerDataState,
        allow_escape_close: bool,
    ) {
        if self.selected_tab == KeycodeTab::Layers {
            self.selected_tab = KeycodeTab::Modifiers;
        }
        if self.selected_tab == KeycodeTab::Media {
            self.selected_tab = KeycodeTab::Special;
        }

        if allow_escape_close && ctx.input(|i| i.key_pressed(Key::Escape)) {
            // Esc always closes the picker, even mid-search; a reopened
            // picker starts with a cleared query anyway. Pending Mod+Key
            // picks never reach here: show() routes them to the dedicated
            // pending picker, which owns its own Esc handling.
            self.open = false;
            return;
        }

        // Physical key capture is disabled on inline macro editing tab and while text inputs are focused
        if !matches!(self.selected_tab, KeycodeTab::Macro) && !ctx.egui_wants_keyboard_input() {
            ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    {
                        // Physical key capture only when no pending mod (avoid accidental assignment)
                        if self.vial_quantum_pending_mod.is_none()
                            && self.vial_quantum_pending_mt.is_none()
                        {
                            if self.search.query.is_empty() || modifiers.any() {
                                if let Some(qmk) = egui_key_to_qmk(*key, *modifiers) {
                                    self.assign_keycode_value(qmk);
                                }
                            }
                        } else {
                            // Pending mod: only accept basic keys (no mods pressed)
                            if !modifiers.any() {
                                if let Some(qmk) = egui_key_to_qmk(*key, *modifiers) {
                                    if qmk > 0 && qmk < 0x0100 {
                                        let base = self
                                            .vial_quantum_pending_mod
                                            .or(self.vial_quantum_pending_mt)
                                            .unwrap_or(0);
                                        let is_mt = self.vial_quantum_pending_mod.is_none()
                                            && self.vial_quantum_pending_mt.is_some();
                                        self.finish_quantum_pending_key(base, qmk, is_mt);
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }

        let mut still_open = true;
        let picker_size = key_picker_main_size(ctx);
        let slot_states = SlotDataStates {
            macro_state: macro_data_state,
            tap_dance_state: tap_dance_data_state,
        };
        crate::ui_style::centered_modal_window(
            ctx,
            tr_picker(self.language, "key_picker.title"),
            self.popup_state.id(PopupKey::PickerWindow),
            &mut still_open,
            picker_size,
        )
        .show(ctx, |ui| {
            apply_picker_button_visuals(ui);
            ui.vertical_centered(|ui| {
                let search_width = 340.0_f32.min(ui.available_width() - 32.0);
                let search_resp = ui.add_sized(
                    Vec2::new(search_width, 26.0),
                    egui::TextEdit::singleline(&mut self.search.query)
                        .hint_text(tr_picker(self.language, "key_picker.search_hint"))
                        .font(egui::FontId::proportional(12.5))
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin {
                            left: 8,
                            right: 26,
                            top: 2,
                            bottom: 2,
                        }),
                );
                // Inline clear control, shown only while a query is present.
                if !self.search.query.is_empty() {
                    let clear_rect = egui::Rect::from_center_size(
                        egui::pos2(search_resp.rect.right() - 14.0, search_resp.rect.center().y),
                        Vec2::splat(18.0),
                    );
                    let clear_label = tr_picker(self.language, "key_picker.search_clear");
                    let clear_resp = ui
                        .allocate_rect(clear_rect, egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(clear_label);
                    clear_resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, clear_label)
                    });
                    paint_focus_ring(ui, &clear_resp, 4.0);
                    let color = if clear_resp.hovered() {
                        ui.visuals().text_color()
                    } else {
                        crate::ui_style::muted_text(ui.visuals().dark_mode)
                    };
                    ui.painter().text(
                        clear_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "✕",
                        egui::FontId::proportional(12.0),
                        color,
                    );
                    if clear_resp.clicked() {
                        self.search.reset();
                    }
                }
            });
            ui.add_space(12.0);

            if !self.vial_tab_supported(self.selected_tab) {
                self.selected_tab = KeycodeTab::Basic;
            }

            // Tab bar
            let visible_tabs = self.visible_vial_tabs();
            let panel_id = ui.scope_id().with("picker_tab_panel");
            let mut selected_tab_id = None;
            let tab_spacing = 6.0;
            let tab_bar_width: f32 = visible_tabs
                .iter()
                .map(|tab| picker_tab_width(picker_tab_label(self.language, *tab)))
                .sum::<f32>()
                + tab_spacing * visible_tabs.len().saturating_sub(1) as f32;
            ui.horizontal(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(egui::accesskit::Role::TabList);
                });
                ui.spacing_mut().item_spacing = egui::vec2(tab_spacing, 6.0);
                let x_offset = ((ui.available_width() - tab_bar_width).max(0.0) * 0.5).floor();
                if x_offset > 0.0 {
                    ui.add_space(x_offset);
                }
                for tab in &visible_tabs {
                    let active = self.selected_tab == *tab;
                    let tab_label = picker_tab_label(self.language, *tab);
                    let tab_resp = picker_tab_button(ui, tab.style(), tab_label, active, panel_id);
                    if active {
                        selected_tab_id = Some(tab_resp.id);
                    }
                    if tab_resp.clicked() {
                        selected_tab_id = Some(tab_resp.id);
                        if self.selected_tab != *tab {
                            if *tab == KeycodeTab::Macro {
                                self.macro_inline_selected = None;
                            }
                            if *tab == KeycodeTab::TapDance {
                                self.tap_dance_editor_open = None;
                            }
                        }
                        self.selected_tab = *tab;
                        self.search.reset();
                        self.vial_quantum_pending_mod = None;
                        self.vial_quantum_pending_mt = None;
                        self.native_tap_hold_retarget = None;
                        self.vial_layer_pending = None;
                    }
                }
            });
            ui.add_space(crate::ui_style::modal_space_sm());

            self.refresh_vial_search_results();
            let searching = self.search.is_active();

            let content_height = key_picker_main_content_height(picker_size);
            ui.scope_builder(egui::UiBuilder::new().scope_id(panel_id), |ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(egui::accesskit::Role::TabPanel);
                    if let Some(tab_id) = selected_tab_id {
                        node.set_labelled_by(vec![tab_id.accesskit_id()]);
                    }
                });
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), content_height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_min_height(content_height);
                        egui::ScrollArea::vertical()
                            .max_height(content_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.scope(|ui| {
                                    apply_picker_button_visuals(ui);

                                    if searching {
                                        let centered_width = self.tab_content_width(ui);
                                        let x_offset = ((ui.available_width() - centered_width)
                                            .max(0.0)
                                            * 0.5)
                                            .floor();
                                        ui.horizontal(|ui| {
                                            if x_offset > 0.0 {
                                                ui.add_space(x_offset);
                                            }
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(centered_width, 0.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| self.show_vial_search_results(ui, slot_states),
                                            );
                                        });
                                    } else if self.selected_tab == KeycodeTab::Basic {
                                        ui.add_space(28.0);
                                        self.show_vial_tab_content(
                                            ui,
                                            macro_data_state,
                                            tap_dance_data_state,
                                        );
                                    } else {
                                        let centered_width = self.tab_content_width(ui);
                                        let x_offset = ((ui.available_width() - centered_width)
                                            .max(0.0)
                                            * 0.5)
                                            .floor();
                                        ui.horizontal(|ui| {
                                            if x_offset > 0.0 {
                                                ui.add_space(x_offset);
                                            }
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(centered_width, 0.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    self.show_vial_tab_content(
                                                        ui,
                                                        macro_data_state,
                                                        tap_dance_data_state,
                                                    )
                                                },
                                            );
                                        });
                                    }
                                });
                            });
                    },
                );
            });
        });

        if !still_open {
            self.open = false;
        }
    }

    fn show_regular_key_picker(&mut self, ctx: &egui::Context) {
        let pending_mod_key = self.regular_mod_key_pick;
        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if *key == egui::Key::Escape {
                        if self.regular_mod_key_pick.is_some() {
                            self.regular_mod_key_pick = None;
                        } else {
                            self.regular_key_pick = false;
                            self.regular_key_pick_allow_mod_key = false;
                            self.open = false;
                        }
                        return;
                    }
                    if let Some(qmk) = egui_key_to_qmk(*key, *modifiers) {
                        if let Some(base) = self.regular_mod_key_pick {
                            if self.is_regular_key_pick_value(qmk) {
                                self.finish_regular_key_pick(base | qmk);
                            }
                        } else if qmk > 0 && qmk < 0x0100 {
                            if (self.regular_key_pick_allow_mod_key || !modifiers.any())
                                && self.is_regular_key_pick_value(qmk)
                            {
                                self.finish_regular_key_pick(qmk);
                            }
                        } else if self.regular_key_pick_allow_mod_key
                            && (0x0100..0x2000).contains(&qmk)
                            && self.is_regular_key_pick_value(qmk & 0x00FF)
                        {
                            self.finish_regular_key_pick(qmk);
                        }
                    }
                }
            }
        });

        let mut still_open = true;
        let popup_size = key_picker_popup_size(ctx);
        let window_title = if let Some(base) = pending_mod_key {
            format!(
                "{}: {}",
                tr_picker(self.language, "key_picker.pick_modifier_combo_title"),
                picker_mod_key_label(base)
            )
        } else {
            tr_picker(self.language, "key_picker.pick_key_title").to_string()
        };
        crate::ui_style::centered_modal_window(
            ctx,
            window_title.as_str(),
            self.popup_state.id(PopupKey::RegularKeyPickWindow),
            &mut still_open,
            popup_size,
        )
        .show(ctx, |ui| {
            apply_picker_button_visuals(ui);
            self.show_popup_view_mode_header(ui);
            crate::ui_style::modal_intro(
                ui,
                tr_picker(self.language, "key_picker.press_key_or_click_cancel"),
            );
            if pending_mod_key.is_some() {
                crate::ui_style::modal_hint(
                    ui,
                    tr_picker(self.language, "key_picker.pending_mod_hint"),
                );
            }
            ui.add_space(crate::ui_style::modal_space_sm());

            let key_choices = self.regular_key_pick_choices();
            egui::ScrollArea::vertical()
                .max_height(key_picker_popup_scroll_height(popup_size))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(base) = pending_mod_key {
                        if let Some(value) = self.show_popup_key_choice_view(ui, key_choices, false)
                        {
                            self.finish_regular_key_pick(base | value);
                        }
                    } else {
                        if self.value_policy == PickerValuePolicy::RmkKeyOverrideReplacement {
                            let layers = self.layer_action_key_choices(MacroKeyPickKind::Down);
                            if let Some(value) = show_grouped_popup_choice_buttons(
                                ui,
                                vec![("Layers", layers)],
                                self.language,
                            ) {
                                self.finish_regular_key_pick(value);
                                return;
                            }
                        }
                        match self.popup_view_mode {
                            PickerViewMode::Layout => {
                                if let Some(value) =
                                    self.show_popup_key_choice_view(ui, key_choices, false)
                                {
                                    self.finish_regular_key_pick(value);
                                }
                            }
                            PickerViewMode::List => {
                                if self.regular_key_pick_allow_mod_key {
                                    self.show_regular_plain_modifier_section(ui);
                                    if let Some(base) = self.show_mod_key_section(ui, true) {
                                        self.regular_mod_key_pick = Some(base);
                                    }
                                }

                                if let Some(value) = show_grouped_popup_key_buttons(
                                    ui,
                                    key_choices,
                                    &self.layer_names,
                                    false,
                                    self.language,
                                    self.key_legend_layout,
                                ) {
                                    self.finish_regular_key_pick(value);
                                }
                            }
                        }
                    }
                });
        });
        if !still_open {
            self.regular_mod_key_pick = None;
            self.regular_key_pick = false;
            self.regular_key_pick_allow_mod_key = false;
            self.open = false;
        }
    }

    fn finish_regular_key_pick(&mut self, value: u16) {
        self.result = Some(value.into());
        self.regular_mod_key_pick = None;
        self.regular_key_pick = false;
        self.regular_key_pick_allow_mod_key = false;
        self.open = false;
    }

    fn regular_key_pick_choices(&self) -> Vec<&'static crate::keycode::Keycode> {
        KEYCODES
            .iter()
            .filter(|kc| {
                (is_8bit_tap_key_choice(kc)
                    && !matches!(kc.category, KeycodeCategory::Modifier)
                    && !kc.name.starts_with("RGB_"))
                    || (self.regular_key_pick_allow_mod_key && is_shifted_hid_key_choice(kc))
            })
            .collect()
    }

    fn is_regular_key_pick_value(&self, value: u16) -> bool {
        self.regular_key_pick_choices()
            .iter()
            .any(|kc| kc.value == value)
    }

    fn show_regular_plain_modifier_section(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(tr_picker(
                self.language,
                "key_picker.section_plain_modifiers",
            ))
            .size(11.0)
            .color(Color32::from_gray(150)),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let plain_modifiers = [
                ("Ctrl".to_owned(), 0x00E0u16, 0x00E4u16, "Ctrl".to_owned()),
                ("Shift".to_owned(), 0x00E1u16, 0x00E5u16, "Shift".to_owned()),
                ("Alt".to_owned(), 0x00E2u16, 0x00E6u16, "Alt".to_owned()),
                (
                    gui_label(false).to_string(),
                    0x00E3u16,
                    0x00E7u16,
                    gui_mod_name().to_string(),
                ),
            ];
            for (label, left_value, right_value, mod_name) in plain_modifiers {
                let resp =
                    picker_keycap_button(ui, &label, Self::picker_key_size(ui.ctx()), true, false)
                        .on_hover_text(crate::i18n::tr_text(
                            self.language,
                            &plain_modifier_tooltip(&mod_name),
                        ));
                if resp.clicked_by(egui::PointerButton::Primary) {
                    self.finish_regular_key_pick(left_value);
                }
                if resp.clicked_by(egui::PointerButton::Secondary) {
                    self.finish_regular_key_pick(right_value);
                }
            }
        });
        ui.add_space(crate::ui_style::modal_space_sm());
    }

    fn show_mod_key_section(&self, ui: &mut egui::Ui, compact_only: bool) -> Option<u16> {
        ui.label(
            RichText::new(tr_picker(self.language, "key_picker.section_mod_key"))
                .size(11.0)
                .color(Color32::from_gray(150)),
        );
        ui.add_space(4.0);
        let shortcuts = mod_key_choices(compact_only);
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for choice in &shortcuts {
                let resp = ui
                    .add_sized(Self::picker_key_size(ui.ctx()), egui::Button::new(""))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                Self::paint_compact_picker_label(ui, &resp, &choice.label);
                if resp.clicked_by(egui::PointerButton::Primary) {
                    picked = Some(choice.left_value);
                }
                if let Some(right_value) = choice.right_value {
                    if resp.clicked_by(egui::PointerButton::Secondary) {
                        picked = Some(right_value);
                    }
                }
                resp.on_hover_text(crate::i18n::tr_text(
                    self.language,
                    &mod_combo_tooltip(&choice.mod_name, choice.right_value.is_some()),
                ));
            }
        });
        ui.add_space(crate::ui_style::modal_space_sm());
        picked
    }

    fn show_pending_picker(&mut self, ctx: &egui::Context) {
        // Layer picker
        if let Some(base) = self.vial_layer_pending {
            ctx.input(|i| {
                for event in &i.events {
                    if let egui::Event::Key {
                        key, pressed: true, ..
                    } = event
                    {
                        if *key == egui::Key::Escape {
                            self.vial_layer_pending = None;
                            self.open = false;
                            return;
                        }
                    }
                }
            });
            let mut still_open = true;
            let _resp_win = crate::ui_style::centered_modal_window(
                ctx,
                tr_picker(self.language, "key_picker.pick_layer_title"),
                self.popup_state.id(PopupKey::PickLayerWindow),
                &mut still_open,
                Vec2::new(300.0, 120.0),
            )
            .show(ctx, |ui| {
                apply_picker_button_visuals(ui);
                crate::ui_style::modal_intro(
                    ui,
                    tr_picker(self.language, "key_picker.pick_layer_intro"),
                );
                ui.add_space(crate::ui_style::modal_space_sm());
                ui.horizontal_wrapped(|ui| {
                    for n in 0u16..self.layer_count.max(1) as u16 {
                        let raw = self
                            .layer_names
                            .get(n as usize)
                            .cloned()
                            .unwrap_or(n.to_string());
                        let label = if !raw.is_empty() && raw != n.to_string() {
                            format!("{}: {}", n, raw)
                        } else {
                            format!("Layer {}", n)
                        };
                        let tooltip = crate::i18n::tr_text(self.language, &label);
                        let resp = picker_choice_button(ui, &label, &tooltip, false);
                        if resp.clicked() {
                            if base & 0xF000 == 0x4000 {
                                // LT: layer in bits 8..11, tap kc in bits 0..7.
                                let value = (base & 0xF0FF) | ((n & 0xF) << 8);
                                self.vial_layer_pending = None;
                                if value & 0xFF == 0 {
                                    self.vial_quantum_pending_mt = Some(value);
                                } else {
                                    self.result = Some(value.into());
                                    self.open = false;
                                }
                            } else {
                                self.result = Some((base + n).into());
                                self.vial_layer_pending = None;
                                self.open = false;
                            }
                        }
                    }
                });
            });
            if !still_open {
                self.vial_layer_pending = None;
                self.open = false;
            }
            return;
        }

        let pending = self
            .vial_quantum_pending_mod
            .or(self.vial_quantum_pending_mt);
        let is_mt =
            self.vial_quantum_pending_mod.is_none() && self.vial_quantum_pending_mt.is_some();
        // Physical key capture for pending
        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if *key == egui::Key::Escape {
                        self.vial_quantum_pending_mod = None;
                        self.vial_quantum_pending_mt = None;
                        self.native_tap_hold_retarget = None;
                        self.open = false;
                        return;
                    }
                    if let Some(qmk) = egui_key_to_qmk(*key, *modifiers) {
                        if let Some(keycode) = KEYCODES.iter().find(|keycode| keycode.value == qmk)
                        {
                            if self.pending_quantum_key_supported(keycode, is_mt) {
                                if let Some(base) = pending {
                                    self.finish_quantum_pending_key(base, qmk, is_mt);
                                    if self.vial_quantum_pending_mod.is_none()
                                        && self.vial_quantum_pending_mt.is_none()
                                    {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });

        if self.vial_quantum_pending_mod.is_none() && self.vial_quantum_pending_mt.is_none() {
            return;
        }

        if let Some(base) = pending {
            let title = if is_mt {
                tr_picker(self.language, "key_picker.pick_tap_key_title")
            } else {
                tr_picker(self.language, "key_picker.pick_modifier_combo_title")
            };
            let mut still_open = true;
            let popup_size = key_picker_popup_size(ctx);
            let _resp_win = crate::ui_style::centered_modal_window(
                ctx,
                title,
                self.popup_state.id(PopupKey::PendingKeyPickWindow),
                &mut still_open,
                popup_size,
            )
            .show(ctx, |ui| {
                apply_picker_button_visuals(ui);
                self.show_popup_view_mode_header(ui);
                crate::ui_style::modal_intro(
                    ui,
                    tr_picker(self.language, "key_picker.press_key_or_click_cancel"),
                );
                ui.add_space(crate::ui_style::modal_space_sm());

                let key_choices: Vec<&'static crate::keycode::Keycode> = KEYCODES
                    .iter()
                    .filter(|kc| self.pending_quantum_key_supported(kc, is_mt))
                    .collect();
                egui::ScrollArea::vertical()
                    .max_height(key_picker_popup_scroll_height(popup_size))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.popup_view_mode == PickerViewMode::List {
                            ui.label(
                                RichText::new(tr_picker(
                                    self.language,
                                    "key_picker.section_plain_modifiers",
                                ))
                                .size(11.0)
                                .color(Color32::from_gray(150)),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                let plain_modifiers = [
                                    ("Ctrl".to_owned(), 0x00E0u16, 0x00E4u16, "Ctrl".to_owned()),
                                    ("Shift".to_owned(), 0x00E1u16, 0x00E5u16, "Shift".to_owned()),
                                    ("Alt".to_owned(), 0x00E2u16, 0x00E6u16, "Alt".to_owned()),
                                    (
                                        gui_label(false).to_string(),
                                        0x00E3u16,
                                        0x00E7u16,
                                        gui_mod_name().to_string(),
                                    ),
                                ];
                                for (label, left_value, right_value, mod_name) in plain_modifiers {
                                    let resp = picker_keycap_button(
                                        ui,
                                        &label,
                                        Self::picker_key_size(ui.ctx()),
                                        true,
                                        false,
                                    )
                                    .on_hover_text(
                                        crate::i18n::tr_text(
                                            self.language,
                                            &plain_modifier_tooltip(&mod_name),
                                        ),
                                    );
                                    if resp.clicked_by(egui::PointerButton::Primary) {
                                        self.finish_quantum_pending_key(base, left_value, is_mt);
                                    }
                                    if resp.clicked_by(egui::PointerButton::Secondary) {
                                        self.finish_quantum_pending_key(base, right_value, is_mt);
                                    }
                                }
                            });
                            ui.add_space(crate::ui_style::modal_space_sm());
                        }

                        if let Some(value) = self.show_popup_key_choice_view(ui, key_choices, false)
                        {
                            self.finish_quantum_pending_key(base, value, is_mt);
                        }
                        if is_mt
                            && self.supports_macro
                            && self.supports_rmk_native_key_actions
                            && self.rmk_native_key_actions_allowed_for_target
                        {
                            ui.label(tr_picker(self.language, "macro_editor.title"));
                            if let Some(slot) =
                                self.show_macro_slot_grid(ui, None, "tap_hold_macros")
                            {
                                self.finish_quantum_pending_key(
                                    base,
                                    0x7700 + u16::from(slot),
                                    true,
                                );
                            }
                        }
                    });
            });
            if !still_open {
                self.vial_quantum_pending_mod = None;
                self.vial_quantum_pending_mt = None;
                self.native_tap_hold_retarget = None;
                self.open = false;
            }
        }
    }

    fn vial_tab_supported(&self, tab: KeycodeTab) -> bool {
        match tab {
            KeycodeTab::UniversalSymbols => self.universal_symbols_available(),
            KeycodeTab::Rgb => self.action_feature_support(crate::action_support::Requirement::Rgb).is_supported()
                && self.rgb_rows().iter().any(|row| self.picker_action_supported(row.action)),
            KeycodeTab::Macro => self.action_feature_support(crate::action_support::Requirement::Macro).is_supported(),
            KeycodeTab::TapDance => self.action_feature_support(crate::action_support::Requirement::TapDance).is_supported(),
            KeycodeTab::Bluetooth => self.has_visible_bluetooth_keycodes(),
            KeycodeTab::Custom => self.has_visible_custom_keycodes(),
            _ => true,
        }
    }

    fn visible_vial_tabs(&self) -> Vec<KeycodeTab> {
        KeycodeTab::VIAL_TABS
            .iter()
            .copied()
            .filter(|tab| self.vial_tab_supported(*tab))
            .collect()
    }

    fn vial_keycode_supported(&self, kc: &crate::keycode::Keycode) -> bool {
        self.picker_value_supported(kc.value)
    }

    fn show_vial_tab_content(
        &mut self,
        ui: &mut egui::Ui,
        macro_data_state: DeferredPickerDataState,
        tap_dance_data_state: DeferredPickerDataState,
    ) {
        let deferred_data_state = match self.selected_tab {
            KeycodeTab::Macro => macro_data_state,
            KeycodeTab::TapDance => tap_dance_data_state,
            _ => DeferredPickerDataState::Ready,
        };
        if deferred_data_state != DeferredPickerDataState::Ready {
            ui.vertical_centered(|ui| {
                ui.add_space(52.0);
                match deferred_data_state {
                    DeferredPickerDataState::Loading => {
                        ui.add(egui::Spinner::new().size(18.0));
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(tr_picker(
                                self.language,
                                "connection.loading_device_data",
                            ))
                            .size(13.0)
                            .color(ui.visuals().weak_text_color()),
                        );
                    }
                    DeferredPickerDataState::Failed => {
                        ui.label(
                            RichText::new(tr_picker(
                                self.language,
                                "connection.device_data_load_failed",
                            ))
                            .size(13.0)
                            .color(ui.visuals().weak_text_color()),
                        );
                        ui.add_space(10.0);
                        if crate::ui_style::modern_button(
                            ui,
                            tr_picker(self.language, "connection.retry_device_data"),
                            egui::vec2(120.0, 32.0),
                            true,
                        )
                        .clicked()
                        {
                            self.deferred_retry_tab = Some(self.selected_tab);
                        }
                    }
                    DeferredPickerDataState::Ready => {}
                }
            });
            return;
        }
        match self.selected_tab {
            KeycodeTab::Basic => self.show_vial_basic(ui),
            KeycodeTab::Macro => self.show_vial_macros(ui),
            KeycodeTab::TapDance => self.show_vial_tap_dance(ui),
            KeycodeTab::Special => {
                self.show_vial_special(ui, macro_data_state, tap_dance_data_state)
            }
            tab => self.show_tab_rows(ui, tab),
        }
    }
}
