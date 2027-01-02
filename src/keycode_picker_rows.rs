use super::*;
use std::sync::Arc;

/// What clicking a picker row does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PickerAction {
    /// Assign the binding and close the picker.
    Assign(crate::keyboard::KeyBinding),
    /// Open the layer chooser for a layer action (MO, TG, LT...).
    PickLayer(u16),
    /// Open the key chooser for a Mod+Key chord with this modifier base.
    PickModKey(u16),
    /// Open the tap-key chooser for a Mod-Tap with this modifier base.
    PickModTap(u16),
    /// Open the macro or Tap Dance slot chooser.
    ChooseSlot(AdvancedSlotKind),
}

/// One keycap on a picker tab. Tabs render from these rows and the search
/// index is built from the same rows, so every visible key is searchable by
/// the words the user sees on it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PickerRow {
    /// Keycap caption. "\n" splits a small top line from the main line.
    pub label: String,
    /// Search-only aliases: QMK names, slot ids, user-given names.
    pub aliases: String,
    /// Localized tooltip.
    pub tooltip: String,
    /// Home tab; groups search results.
    pub tab: KeycodeTab,
    /// Localized section heading inside the tab. Empty on single-section
    /// tabs, whose heading comes from `KeycodePicker::tab_heading`.
    pub section: &'static str,
    pub action: PickerAction,
    /// Right-click action, e.g. the right-hand modifier variant.
    pub secondary: Option<PickerAction>,
}

impl PickerRow {
    pub(super) fn new(
        tab: KeycodeTab,
        section: &'static str,
        label: impl Into<String>,
        tooltip: impl Into<String>,
        action: PickerAction,
    ) -> Self {
        Self {
            label: label.into(),
            aliases: String::new(),
            tooltip: tooltip.into(),
            tab,
            section,
            action,
            secondary: None,
        }
    }

    pub(super) fn with_aliases(mut self, aliases: impl AsRef<str>) -> Self {
        let aliases = aliases.as_ref().trim();
        if !aliases.is_empty() {
            if !self.aliases.is_empty() {
                self.aliases.push(' ');
            }
            self.aliases.push_str(aliases);
        }
        self
    }

    pub(super) fn with_secondary(mut self, action: PickerAction) -> Self {
        self.secondary = Some(action);
        self
    }

    /// Caption on one line: the accessible name of the keycap.
    pub(super) fn accessible_name(&self) -> String {
        self.label.replace('\n', " ")
    }

    /// Case-insensitive substring match over caption, aliases, tooltip and
    /// section heading. `needle_lower` must already be normalized.
    pub(super) fn matches(&self, needle_lower: &str, tab_heading: Option<&str>) -> bool {
        search_text_matches(
            needle_lower,
            &[
                &self.label,
                &self.aliases,
                &self.tooltip,
                self.section,
                tab_heading.unwrap_or(""),
            ],
        )
    }
}

/// Loading state of the deferred device data behind the Macro and Tap Dance
/// slot choosers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SlotDataStates {
    pub macro_state: DeferredPickerDataState,
    pub tap_dance_state: DeferredPickerDataState,
}

impl SlotDataStates {
    pub(super) const READY: Self = Self {
        macro_state: DeferredPickerDataState::Ready,
        tap_dance_state: DeferredPickerDataState::Ready,
    };

    fn for_kind(self, kind: AdvancedSlotKind) -> DeferredPickerDataState {
        match kind {
            AdvancedSlotKind::Macro => self.macro_state,
            AdvancedSlotKind::TapDance => self.tap_dance_state,
        }
    }
}

/// Rows per tab and the Keys grid, rebuilt when `KeycodePicker::row_fingerprint`
/// changes. Rendering and the search index share these rows.
#[derive(Default)]
pub(super) struct RowCache {
    fingerprint: Option<u64>,
    tabs: Vec<(KeycodeTab, Arc<Vec<PickerRow>>)>,
    basic_cells: Option<Arc<Vec<BasicGridCell>>>,
}

/// Section heading above a group of keycaps.
pub(super) fn picker_heading_color(dark: bool) -> Color32 {
    if dark {
        Color32::from_gray(150)
    } else {
        Color32::from_gray(110)
    }
}

pub(super) fn show_section_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .color(picker_heading_color(ui.visuals().dark_mode)),
    );
    ui.add_space(4.0);
}

/// Draw one keycap and report the action its click triggered, if any.
pub(super) fn row_button(ui: &mut egui::Ui, row: &PickerRow) -> Option<PickerAction> {
    let resp = picker_keycap_row_button(ui, KeycodePicker::picker_key_size(ui.ctx()), row);
    let triggered = if resp.clicked() {
        Some(row.action)
    } else if resp.secondary_clicked() {
        row.secondary
    } else {
        None
    };
    resp.on_hover_text(row.tooltip.clone());
    triggered
}

/// Draw rows as one wrapped keycap grid and report the triggered action.
pub(super) fn show_row_grid(ui: &mut egui::Ui, rows: &[PickerRow]) -> Option<PickerAction> {
    let mut triggered = None;
    ui.horizontal_wrapped(|ui| {
        for row in rows {
            if let Some(action) = row_button(ui, row) {
                triggered = Some(action);
            }
        }
    });
    triggered
}

/// Presentation overrides may cover a named action on either mouse button.
/// Captions are not identities: e.g. HID Undo and an OS Undo chord are distinct.
fn rows_contain_action(rows: &[PickerRow], action: PickerAction) -> bool {
    rows.iter()
        .any(|row| row.action == action || row.secondary == Some(action))
}

impl KeycodePicker {
    /// Rows the tab renders, in display order. Presentation owns the existing
    /// geometry/captions, while the canonical named catalog owns membership.
    pub(super) fn tab_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        let mut rows = self.presentation_rows(tab);
        if !KeycodeTab::VIAL_TABS.contains(&tab) || tab == KeycodeTab::Basic {
            // Basic is a fixed physical grid, not a wrapped catalog list.
            // Missing named Basic actions are rendered in Special instead.
            return rows;
        }
        let mut other_actions = None;
        for key in KEYCODES {
            let preferred = KeycodeTab::preferred_for_vial_keycode(key.value, false);
            let home = if preferred == KeycodeTab::Basic {
                KeycodeTab::Special
            } else {
                preferred
            };
            if home != tab {
                continue;
            }
            let section = self.named_catalog_section(tab, key);
            let Some(row) = self.picker_row_in_context(
                self.table_keycode_row(tab, section, key.value)
                    .with_aliases(key.name),
            ) else {
                continue;
            };
            if rows_contain_action(&rows, row.action) {
                continue;
            }
            // Some established presentations deliberately live outside their
            // default category (e.g. backlight in RGB). Preserve those overrides
            // and the Basic grid without adding duplicate supplemental actions.
            // Use presentation sources, never visible tabs/tab_rows: visibility
            // itself depends on this completed catalog.
            let covered = other_actions.get_or_insert_with(|| {
                KeycodeTab::VIAL_TABS
                    .iter()
                    .copied()
                    .filter(|other| *other != tab)
                    .flat_map(|other| self.presentation_rows(other))
                    .flat_map(|row| std::iter::once(row.action).chain(row.secondary))
                    .collect::<Vec<_>>()
            });
            if !covered.contains(&row.action) {
                rows.push(row);
            }
        }
        rows
    }

    /// Existing localized headings for supplemental catalog rows. This only
    /// describes placement; firmware/destination admission stays value-based.
    fn named_catalog_section(
        &self,
        tab: KeycodeTab,
        key: &crate::keycode::Keycode,
    ) -> &'static str {
        let heading = match tab {
            KeycodeTab::Symbols => return "",
            KeycodeTab::Rgb => return tr_picker(self.language, tab.i18n_key()),
            _ => match key.category {
                KeycodeCategory::Basic | KeycodeCategory::Navigation => {
                    return tr_picker(self.language, "key_picker.section_basic");
                }
                KeycodeCategory::Modifier => {
                    return tr_picker(self.language, "key_picker.section_plain_modifiers");
                }
                KeycodeCategory::Layer => {
                    return tr_picker(self.language, "key_picker.section_layers");
                }
                KeycodeCategory::Function => "key_picker_text.function_keys",
                KeycodeCategory::Numpad => "key_picker_text.numpad",
                KeycodeCategory::Media => "key_picker_text.media_apps_system",
                KeycodeCategory::Mouse => "key_picker_text.mouse",
                KeycodeCategory::Special => "key_picker_text.special_qmk_keys",
            },
        };
        crate::i18n::tr_catalog(self.language, heading)
    }

    /// Context-projected presentation overrides and dynamic resources. Kept
    /// independent of named-catalog completion and visible-tab enumeration.
    fn presentation_rows(&self, tab: KeycodeTab) -> Vec<PickerRow> {
        let rows = match tab {
            KeycodeTab::Basic => self
                .basic_grid_cells()
                .into_iter()
                .filter(|cell| cell.enabled)
                .map(|cell| cell.row)
                .collect(),
            KeycodeTab::Symbols | KeycodeTab::Media => self.keycode_table_rows(tab),
            KeycodeTab::UniversalSymbols => {
                let mut rows = if self.context_universal_symbols_available() {
                    universal_symbol_rows(self.language, self.supports_universal_numero)
                } else {
                    Vec::new()
                };
                rows.extend(self.device_keycode_rows(KeycodeTab::UniversalSymbols, ""));
                rows
            }
            KeycodeTab::Layers => self.layer_rows(KeycodeTab::Layers),
            KeycodeTab::Modifiers => self.modifier_rows(),
            KeycodeTab::Rgb => self.rgb_rows(),
            KeycodeTab::Special => self.special_rows(),
            KeycodeTab::Bluetooth => self.custom_keycode_rows(true),
            KeycodeTab::Custom => self.custom_keycode_rows(false),
            // Not populated by the action catalog.
            KeycodeTab::CurrentKeyboard | KeycodeTab::Macro | KeycodeTab::TapDance => Vec::new(),
        };
        let mut admitted = Vec::new();
        for row in rows {
            if self.contextual_key_pick() {
                if let PickerAction::ChooseSlot(kind) = row.action {
                    // Feature fields assign an existing slot; only the ordinary
                    // main picker opens the advanced resource editor.
                    admitted.extend(self.slot_rows_for_kind(kind));
                    continue;
                }
            }
            if let Some(row) = self.picker_row_in_context(row) {
                admitted.push(row);
            }
        }
        admitted
    }

    /// Keep the displayed payload identical to the binding admitted for this
    /// destination and phase, including right-click variants and codec aliases.
    pub(super) fn picker_row_in_context(&self, mut row: PickerRow) -> Option<PickerRow> {
        row.action = self.picker_action_in_context(row.action)?;
        row.secondary = row
            .secondary
            .and_then(|action| self.picker_action_in_context(action));
        Some(row)
    }

    /// Heading drawn above a single-section tab. Multi-section tabs carry
    /// their headings on the rows instead.
    pub(super) fn tab_heading(&self, tab: KeycodeTab) -> Option<&'static str> {
        let key = match tab {
            KeycodeTab::Basic => "key_picker.section_basic",
            KeycodeTab::Symbols => "key_picker.section_layout_symbols",
            KeycodeTab::UniversalSymbols => "key_picker.section_universal_symbols",
            KeycodeTab::Custom => "key_picker.section_custom_keycodes",
            KeycodeTab::Bluetooth => "key_picker.section_bluetooth_keycodes",
            _ => return None,
        };
        Some(tr_picker(self.language, key))
    }

    /// Hash of every picker field the rows derive from. Rows and the search
    /// index are rebuilt when it changes, e.g. when deferred device data
    /// arrives or a macro is renamed while the picker is open.
    pub(super) fn row_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.language.hash(&mut hasher);
        self.key_legend_layout.hash(&mut hasher);
        self.show_shifted_number_symbols.hash(&mut hasher);
        self.basic_layout.hash(&mut hasher);
        self.picker_context_fingerprint().hash(&mut hasher);
        self.layer_names.hash(&mut hasher);
        self.custom_keycodes.hash(&mut hasher);
        self.macro_count.hash(&mut hasher);
        self.macro_names.hash(&mut hasher);
        self.tap_dance_entries.len().hash(&mut hasher);
        self.tap_dance_names.hash(&mut hasher);
        [
            self.supports_rgb,
            self.supports_macro,
            self.supports_tap_dance,
            self.supports_mouse_keys,
            self.supports_combo,
            self.supports_auto_shift,
            self.supports_caps_word,
            self.supports_repeat_key,
            self.supports_alt_repeat_key,
            self.supports_layer_lock,
            self.supports_persistent_default_layer,
            self.supports_rmk_native_key_actions,
            self.supports_universal_symbols,
            self.supports_universal_numero,
            self.supports_universal_russian_letters,
            self.supports_extended_russian_letters,
            self.native_endpoint_permission(),
        ]
        .hash(&mut hasher);
        self.magic_keycodes.hash(&mut hasher);
        self.action_capabilities().hash(&mut hasher);
        self.supports_rmk_native_combo_output.hash(&mut hasher);
        self.supports_rmk_native_tap_dance_actions.hash(&mut hasher);
        self.supports_macro_ext_keycodes.hash(&mut hasher);
        self.supports_universal_macros.hash(&mut hasher);
        hasher.finish()
    }

    /// Drop cached rows when the state they were built from changed.
    fn refresh_row_cache(&mut self) {
        let fingerprint = self.row_fingerprint();
        if self.row_cache.fingerprint != Some(fingerprint) {
            self.row_cache = RowCache {
                fingerprint: Some(fingerprint),
                ..RowCache::default()
            };
        }
    }

    /// Rows of the tab, built once per picker state.
    pub(super) fn cached_tab_rows(&mut self, tab: KeycodeTab) -> Arc<Vec<PickerRow>> {
        self.refresh_row_cache();
        if let Some((_, rows)) = self
            .row_cache
            .tabs
            .iter()
            .find(|(cached_tab, _)| *cached_tab == tab)
        {
            return Arc::clone(rows);
        }
        let rows = Arc::new(self.tab_rows(tab));
        self.row_cache.tabs.push((tab, Arc::clone(&rows)));
        rows
    }

    /// The Keys grid cells, built once per picker state.
    pub(super) fn cached_basic_grid_cells(&mut self) -> Arc<Vec<BasicGridCell>> {
        self.refresh_row_cache();
        if let Some(cells) = &self.row_cache.basic_cells {
            return Arc::clone(cells);
        }
        let cells = Arc::new(self.basic_grid_cells());
        self.row_cache.basic_cells = Some(Arc::clone(&cells));
        cells
    }

    /// Everything the search index covers: the rows of every visible tab plus
    /// the macro and Tap Dance slots behind the Special tab choosers.
    pub(super) fn search_rows(&mut self) -> Vec<PickerRow> {
        let mut rows = Vec::new();
        for tab in self.visible_vial_tabs() {
            rows.extend(self.cached_tab_rows(tab).iter().cloned());
        }
        // Contextual tabs already expand their slot choosers from this source.
        if !self.contextual_key_pick() {
            rows.extend(self.slot_rows());
        }
        rows
    }

    /// Row for a plain Vial keycode, searchable by its QMK name as well.
    pub(super) fn vial_row(
        &self,
        tab: KeycodeTab,
        section: &'static str,
        value: u16,
        label: impl Into<String>,
        tooltip: impl Into<String>,
    ) -> PickerRow {
        let row = PickerRow::new(
            tab,
            section,
            label,
            tooltip,
            PickerAction::Assign(crate::keyboard::KeyBinding::Vial(value)),
        );
        match crate::keycode::find_keycode(value) {
            Some(kc) => row.with_aliases(kc.name),
            None => row,
        }
    }

    /// Row for a table keycode with its standard caption and tooltip.
    pub(super) fn table_keycode_row(
        &self,
        tab: KeycodeTab,
        section: &'static str,
        value: u16,
    ) -> PickerRow {
        self.vial_row(
            tab,
            section,
            value,
            keycode_label_with_names_and_layout(
                value,
                &[],
                &self.layer_names,
                self.key_legend_layout,
            ),
            crate::i18n::tr_text(self.language, &self.picker_keycode_tooltip(value, &[])),
        )
    }

    /// Macro and Tap Dance slots by id and user-given name. They live behind
    /// the Special tab choosers, so the search lists them under Special.
    pub(super) fn slot_rows(&self) -> Vec<PickerRow> {
        let mut rows = self.slot_rows_for_kind(AdvancedSlotKind::Macro);
        rows.extend(self.slot_rows_for_kind(AdvancedSlotKind::TapDance));
        rows
    }

    fn slot_rows_for_kind(&self, kind: AdvancedSlotKind) -> Vec<PickerRow> {
        let (supported, count, base, caption_key, prefix, names) = match kind {
            AdvancedSlotKind::Macro => (
                self.supports_macro,
                self.macro_count,
                0x7700,
                "macro_editor.picker_item",
                "M",
                &self.macro_names,
            ),
            AdvancedSlotKind::TapDance => (
                self.supports_tap_dance,
                self.tap_dance_entries.len(),
                0x5700,
                "tap_dance_editor.picker_item",
                "TD",
                &self.tap_dance_names,
            ),
        };
        if !supported {
            return Vec::new();
        }
        let caption = tr_picker(self.language, caption_key);
        (0..count)
            .filter_map(|idx| {
                let value = base + idx as u16;
                let name = names.get(idx).map(String::as_str).unwrap_or("");
                self.picker_row_in_context(
                    self.table_keycode_row(KeycodeTab::Special, caption, value)
                        .with_aliases(format!("{caption} {prefix}{idx} {name}")),
                )
            })
            .collect()
    }

    pub(super) fn perform_picker_action(&mut self, action: PickerAction) {
        // Re-evaluate cached clicks against the live destination and phase.
        let Some(action) = self.picker_action_in_context(action) else {
            return;
        };
        match action {
            PickerAction::Assign(binding) => {
                self.assign_picker_binding(binding);
            }
            PickerAction::PickLayer(base) => {
                self.begin_picker_phase(PickerPhase::Layer { base });
            }
            PickerAction::PickModKey(base) => {
                self.begin_picker_phase(PickerPhase::ModifierKey { base });
            }
            PickerAction::PickModTap(base) => {
                self.begin_picker_phase(PickerPhase::TapKey {
                    base,
                    original: None,
                });
            }
            PickerAction::ChooseSlot(kind) => {
                self.begin_picker_phase(PickerPhase::ResourceSlots(kind));
            }
        }
    }

    /// Render a whole tab: its heading when it has one, then its rows.
    pub(super) fn show_tab_rows(&mut self, ui: &mut egui::Ui, tab: KeycodeTab) {
        if let Some(heading) = self.tab_heading(tab) {
            show_section_heading(ui, heading);
        }
        let rows = self.cached_tab_rows(tab);
        self.show_picker_rows(ui, &rows, SlotDataStates::READY);
    }

    /// Render rows grouped by section, in order. Each section gets its
    /// heading once, above a wrapped keycap grid.
    pub(super) fn show_picker_rows(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[PickerRow],
        states: SlotDataStates,
    ) {
        let mut start = 0;
        while start < rows.len() {
            let section = rows[start].section;
            let end = rows[start..]
                .iter()
                .position(|row| row.section != section)
                .map_or(rows.len(), |offset| start + offset);
            if start > 0 {
                ui.add_space(10.0);
            }
            if !section.is_empty() {
                show_section_heading(ui, section);
            }
            ui.horizontal_wrapped(|ui| {
                for row in &rows[start..end] {
                    self.show_picker_row(ui, row, states);
                }
            });
            start = end;
        }
    }

    /// Render one row and act on its click.
    pub(super) fn show_picker_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &PickerRow,
        states: SlotDataStates,
    ) {
        let Some(row) = self.picker_row_in_context(row.clone()) else {
            return;
        };
        if let PickerAction::ChooseSlot(kind) = row.action {
            self.show_special_action_kind_button(
                ui,
                kind,
                &row.label,
                &row.tooltip,
                states.for_kind(kind),
            );
            return;
        }
        if let Some(action) = row_button(ui, &row) {
            self.perform_picker_action(action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::KeyBinding;
    include!("velvet_picker_tests.inc");

    #[test]
    fn picker_headings_meet_normal_text_contrast_in_both_themes() {
        let luminance = |color: Color32| {
            let channel = color.r() as f64 / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        for dark in [false, true] {
            let text = picker_heading_color(dark);
            let background = crate::ui_style::surface_fill(dark);
            assert_eq!(text.r(), text.g());
            assert_eq!(text.g(), text.b());
            let (a, b) = (luminance(text), luminance(background));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(
                contrast >= 4.5,
                "{dark:?} theme heading contrast {contrast:.2}:1"
            );
        }
    }

    fn full_picker() -> KeycodePicker {
        let mut picker = KeycodePicker {
            supports_rmk_native_key_actions: true,
            supports_universal_numero: false,
            supports_universal_symbols: true,
            supports_universal_russian_letters: true,
            supports_extended_russian_letters: false,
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
            tap_dance_entries: vec![TapDanceEntry::default(); 2],
            tap_dance_names: vec![String::new(), "Wave".into()],
            ..Default::default()
        };
        picker.open_full_key_picker(KeycodeTab::Basic);
        picker.set_native_endpoint_permission(true);
        picker
    }

    fn named_catalog_picker() -> KeycodePicker {
        let mut picker = KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Qmk,
            supports_layer_lock: true,
            supports_mouse_keys: true,
            supports_macro: true,
            macro_count: 1,
            supports_macro_ext_keycodes: true,
            macro_actions: vec![vec![MacroAction::Tap(4)]],
            ..Default::default()
        };
        picker.open_full_key_picker(KeycodeTab::Basic);
        picker
    }

    #[test]
    fn named_catalog_completion_keeps_presentation_and_basic_grid_unchanged() {
        for language in [
            crate::i18n::Language::Russian,
            crate::i18n::Language::English,
        ] {
            for layout in BasicPickerLayout::ALL {
                let mut picker = named_catalog_picker();
                picker.language = language;
                picker.basic_layout = layout;
                let presented: Vec<_> = KeycodeTab::VIAL_TABS
                    .iter()
                    .flat_map(|tab| picker.presentation_rows(*tab))
                    .collect();
                let mut supplemental = Vec::new();
                for tab in KeycodeTab::VIAL_TABS {
                    let original = picker.presentation_rows(*tab);
                    let completed = picker.tab_rows(*tab);
                    assert_eq!(&completed[..original.len()], &original);
                    if *tab == KeycodeTab::Basic {
                        assert_eq!(completed, original, "Basic stays a fixed physical grid");
                    }
                    for row in &completed[original.len()..] {
                        assert!(!rows_contain_action(&presented, row.action));
                        assert!(!rows_contain_action(&supplemental, row.action));
                        assert!(!row.section.is_empty() || *tab == KeycodeTab::Symbols);
                        assert_eq!(row.tab, *tab);
                        assert_eq!(picker.picker_action_in_context(row.action), Some(row.action));
                        supplemental.push(row.clone());
                    }
                }
                let missing_basic: Vec<_> = KEYCODES
                    .iter()
                    .filter(|key| {
                        KeycodeTab::preferred_for_vial_keycode(key.value, false) == KeycodeTab::Basic
                    })
                    .filter_map(|key| {
                        let action = picker.picker_action_in_context(PickerAction::Assign(
                            KeyBinding::Vial(key.value),
                        ))?;
                        (!rows_contain_action(&presented, action)).then_some((key, action))
                    })
                    .collect();
                assert!(!missing_basic.is_empty(), "fixture includes non-grid Basic actions");
                let search = picker.search_rows();
                for (key, action) in missing_basic {
                    let row = supplemental.iter().find(|row| row.action == action).unwrap();
                    assert_eq!(row.tab, KeycodeTab::Special);
                    assert_eq!(row.section, tr_picker(language, "key_picker.section_basic"));
                    assert!(row.matches(&key.name.to_lowercase(), None));
                    assert!(search.contains(row));
                }
            }
        }
    }

    #[test]
    fn named_catalog_completion_intersects_destination_and_composition_admission() {
        let openers: [fn(&mut KeycodePicker); 4] = [
            |picker| {
                picker.open_full_key_picker(KeycodeTab::Basic);
            },
            |picker| {
                picker.open_key_override_trigger_picker(0);
            },
            |picker| {
                picker.open_macro_step_picker(0, 0);
            },
            |picker| {
                picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0100 });
            },
        ];
        for open in openers {
            let mut picker = named_catalog_picker();
            open(&mut picker);
            let rows: Vec<_> = KeycodeTab::VIAL_TABS
                .iter()
                .flat_map(|tab| picker.tab_rows(*tab))
                .collect();
            for key in KEYCODES {
                let Some(action) = picker.picker_action_in_context(PickerAction::Assign(
                    KeyBinding::Vial(key.value),
                )) else {
                    continue;
                };
                assert!(rows_contain_action(&rows, action), "{} is absent", key.name);
            }
            for row in rows {
                assert_eq!(picker.picker_action_in_context(row.action), Some(row.action));
                if let Some(action) = row.secondary {
                    assert_eq!(picker.picker_action_in_context(action), Some(action));
                }
            }
        }
    }

    #[test]
    fn named_catalog_identity_uses_primary_and_secondary_actions_not_captions() {
        let primary = PickerAction::Assign(KeyBinding::Vial(0x0004));
        let secondary = PickerAction::Assign(KeyBinding::Vial(0x0005));
        let other = PickerAction::Assign(KeyBinding::Vial(0x0006));
        let rows = [PickerRow::new(KeycodeTab::Modifiers, "", "Same caption", "", primary)
            .with_secondary(secondary)];
        assert!(rows_contain_action(&rows, primary));
        assert!(rows_contain_action(&rows, secondary));
        assert!(!rows_contain_action(&rows, other));
        assert!(!rows_contain_action(&rows, PickerAction::PickModKey(0x0004)));
    }

    #[test]
    fn every_visible_tab_renders_rows() {
        let picker = full_picker();
        for tab in picker.visible_vial_tabs() {
            assert!(!picker.tab_rows(tab).is_empty(), "{tab:?} has no rows");
        }
    }

    #[test]
    fn rows_only_list_keys_the_user_can_pick() {
        let mut picker = KeycodePicker::default();
        picker.open_key_override_trigger_picker(0);
        for tab in picker.visible_vial_tabs() {
            for row in picker.tab_rows(tab) {
                if let PickerAction::Assign(KeyBinding::Vial(value)) = row.action {
                    assert!(
                        picker.picker_value_supported(value),
                        "{tab:?} lists {value:#06X}, which the trigger picker rejects"
                    );
                }
            }
        }
    }

    #[test]
    fn rows_keep_the_home_tab_they_are_rendered_on() {
        let picker = full_picker();
        for tab in picker.visible_vial_tabs() {
            for row in picker.tab_rows(tab) {
                assert_eq!(row.tab, tab, "row {:?} rendered on {tab:?}", row.label);
            }
        }
    }

    #[test]
    fn actions_drive_the_same_state_as_the_tab_buttons() {
        let mut picker = KeycodePicker {
            layer_count: 4,
            supports_tap_dance: true,
            tap_dance_entries: vec![TapDanceEntry::default()],
            ..Default::default()
        };
        picker.open_full_key_picker(KeycodeTab::Basic);
        for (action, phase) in [
            (PickerAction::PickLayer(0x5220), PickerPhase::Layer { base: 0x5220 }),
            (PickerAction::PickModKey(0x0100), PickerPhase::ModifierKey { base: 0x0100 }),
            (PickerAction::PickModTap(0x2100), PickerPhase::TapKey { base: 0x2100, original: None }),
            (PickerAction::ChooseSlot(AdvancedSlotKind::TapDance), PickerPhase::ResourceSlots(AdvancedSlotKind::TapDance)),
        ] {
            picker.search.query = "builder search".into();
            picker.perform_picker_action(action);
            assert_eq!(picker.picker_phase(), Some(phase));
            assert!(picker.search.query.is_empty(), "a composer starts without its builder query");
            assert!(picker.is_open(), "pending picks keep the picker open");
            picker.cancel_picker_selection(true);
            assert_eq!(picker.picker_phase(), Some(PickerPhase::Action));
        }
        picker.perform_picker_action(PickerAction::Assign(KeyBinding::Vial(0x0004)));
        assert_eq!(picker.result, Some(KeyBinding::Vial(0x0004)));
        assert!(!picker.is_open());
    }

    /// Accessible name and description of a keycap: the caption users see
    /// and the tooltip behind it. Together they tell apart same-caption keys
    /// such as the three lighting "Toggle" rows.
    fn accessible_pair(row: &PickerRow) -> (String, Option<String>) {
        let description = (!row.tooltip.is_empty()).then(|| row.tooltip.clone());
        (row.accessible_name(), description)
    }

    fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
        items.sort();
        items
    }

    /// Renders every visible tab and checks the accessibility tree: the
    /// keycaps on screen are exactly the tab's rows, and each of them has a
    /// search entry with the same name and description.
    #[test]
    fn every_rendered_keycap_is_searchable_and_every_row_is_rendered() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{NodeT, Queryable};
        use std::collections::HashSet;

        let configs: [fn() -> KeycodePicker; 2] = [
            || {
                let mut picker = KeycodePicker::default();
                picker.open_full_key_picker(KeycodeTab::Basic);
                picker
            },
            full_picker,
        ];
        for make_picker in configs {
            for tab in make_picker().visible_vial_tabs() {
                let mut picker = make_picker();
                picker.selected_tab = tab;
                picker.language = crate::i18n::Language::English;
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

                // Tabs carry a selected state and the window chrome has its
                // own buttons; everything else with a name is a keycap.
                let rendered: Vec<(String, Option<String>)> = harness
                    .get_all_by_role(Role::Button)
                    .filter(|node| node.accesskit_node().toggled().is_none())
                    .filter_map(|node| {
                        let node = node.accesskit_node();
                        node.label()
                            .filter(|label| label != "Close window")
                            .map(|label| (label, node.description()))
                    })
                    .collect();
                assert!(!rendered.is_empty(), "{tab:?} rendered no keycaps");

                let expected: Vec<(String, Option<String>)> = harness
                    .state()
                    .tab_rows(tab)
                    .iter()
                    .map(accessible_pair)
                    .collect();
                assert_eq!(
                    sorted(rendered.clone()),
                    sorted(expected),
                    "{tab:?}: keycaps on screen differ from the tab's rows"
                );

                let searchable: HashSet<(String, Option<String>)> = harness
                    .state_mut()
                    .search_rows()
                    .iter()
                    .map(accessible_pair)
                    .collect();
                let unsearchable: Vec<_> = rendered
                    .iter()
                    .filter(|pair| !searchable.contains(*pair))
                    .collect();
                assert!(
                    unsearchable.is_empty(),
                    "{tab:?}: rendered keycaps without a search entry: {unsearchable:?}"
                );
            }
        }
    }

    #[test]
    fn cached_rows_follow_picker_state() {
        let mut picker = KeycodePicker::default();
        picker.open_full_key_picker(KeycodeTab::Basic);
        assert!(picker.cached_tab_rows(KeycodeTab::Custom).is_empty());
        let q_cell = |cells: &[BasicGridCell]| {
            cells
                .iter()
                .find(|cell| cell.grid.label == "Q")
                .map(|cell| cell.row.label.clone())
                .expect("Q slot")
        };
        assert_eq!(q_cell(&picker.cached_basic_grid_cells()), "Q");

        picker.custom_keycodes.push((
            "EH_SCR".into(),
            "Scroll".into(),
            "Scroll mode".into(),
            0x7E01,
        ));
        picker.basic_layout = BasicPickerLayout::Dvorak;

        let custom = picker.cached_tab_rows(KeycodeTab::Custom);
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].label, "Scroll");
        // Dvorak puts the quote key in the Q slot; the caption shows both
        // the shifted and the plain symbol.
        assert_eq!(q_cell(&picker.cached_basic_grid_cells()), "\"\n'");
    }

    #[test]
    fn approved_clear_eeprom_catalog_picker_search_and_assigned_ru_en() {
        use crate::i18n::{tr_text, Language};
        for language in [Language::Russian, Language::English] {
            let mut picker = KeycodePicker {
                language,
                supports_alt_repeat_key: true,
                ..Default::default()
            };
            picker.open_full_key_picker(KeycodeTab::Special);
            let rows = picker.special_rows();
            let row = rows
                .iter()
                .find(|r| r.action == PickerAction::Assign(KeyBinding::Vial(0x7c03)))
                .expect("Clear EEPROM on Special tab");
            assert_eq!(row.label.replace('\n', " "), "Clear EEPROM");
            let group: Vec<_> = rows.iter().filter(|r| r.section == row.section).collect();
            assert_eq!(
                group[group.len() - 2].action,
                PickerAction::Assign(KeyBinding::Vial(0x7c7a))
            );
            assert_eq!(
                group.last().unwrap().action,
                PickerAction::Assign(KeyBinding::Vial(0x7c03))
            );
            for query in ["Clear EEPROM", "QK_CLEAR_EEPROM", "EE_CLR"] {
                assert!(row.matches(&query.to_lowercase(), None), "{query}");
            }
            assert_eq!(
                crate::keycode::find_keycode(0x7c03).unwrap().name,
                "QK_CLEAR_EEPROM"
            );
            let action = crate::rynk::keycode::binding_action(KeyBinding::Vial(0x7c03)).unwrap();
            assert!(matches!(
                action,
                rmk_types_rynk::action::KeyAction::Single(
                    rmk_types_rynk::action::Action::KeyboardControl(
                        rmk_types_rynk::action::KeyboardAction::ClearEeprom
                    )
                )
            ));
            assert_eq!(
                crate::rynk::keycode::key_binding(action),
                KeyBinding::Vial(0x7c03)
            );
            let serialized = serde_json::to_string(&KeyBinding::Vial(0x7c03)).unwrap();
            assert_eq!(
                serde_json::from_str::<KeyBinding>(&serialized).unwrap(),
                KeyBinding::Vial(0x7c03)
            );
            assert_eq!(
                crate::keycode::keycode_label_with_custom(0x7c03, &[]),
                "Clear\nEEPROM"
            );
            let tip = tr_text(language, &crate::keycode::keycode_tooltip(0x7c03, &[], &[]));
            assert_eq!(row.tooltip, tip);
            if language == Language::Russian {
                assert_eq!(tip,"Сброс сохранённых назначений клавиш и настроек к заводским с перезапуском клавиатуры");
                assert_eq!(row.section, "Специальные клавиши");
            } else {
                assert_eq!(tip,"Reset saved key assignments and settings to factory defaults and restart the keyboard");
            }
        }
    }

    #[test]
    fn velvet_final_descriptor_gated_normal_picker_native_assignment_and_legacy_absence() {
        use crate::rynk::session::testing::{board,link,Stored};
        use rmk_types_rynk::action::{Action,KeyAction};
        for path in [include_str!("ui/test_fixtures/velvet_final_qube_definition.json"), include_str!("ui/test_fixtures/velvet_named_qube_universal_definition.json")] {
            let d:serde_json::Value=serde_json::from_str(path).unwrap();
            let layout=crate::keyboard::KeyboardLayout::from_vial_json(&d).unwrap();
            let advertised=layout.custom_keycodes.len()==61;
            let mut picker=KeycodePicker::default();
            picker.open_full_key_picker(KeycodeTab::Basic);
            picker.custom_keycodes=layout.custom_keycodes.iter().enumerate().map(|(i,k)|(k.name.clone(),k.label.clone(),k.title.clone(),0x7e00+i as u16)).collect();
            for language in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
                picker.language=language;let rows=picker.custom_keycode_rows(false);
                assert_eq!(rows.iter().any(|r|r.action==PickerAction::Assign(KeyBinding::Vial(0x7e3c))),advertised);
                if advertised { let row=rows.iter().find(|r|r.action==PickerAction::Assign(KeyBinding::Vial(0x7e3c))).unwrap();assert!(row.matches("normal",None));
                    let (board,state)=board(Stored::new(1,1,1));let session=crate::rynk::session::RynkSession::new(link("velvet-normal",&board));
                    session.set_key_binding(0,0,0,KeyBinding::Vial(0x7e3c)).unwrap();assert_eq!(state.lock().unwrap().keymap[0],KeyAction::Single(Action::User(60)));
                    assert_eq!(crate::rynk::keycode::key_binding(KeyAction::Single(Action::User(60))),KeyBinding::Vial(0x7e3c));
                }
            }
        }
    }

    #[test]
    fn k04_followon_normal_picker_and_actual_rynk_assignment_roundtrip() {
        use crate::rynk::session::testing::{board, link, Stored};
        use rmk_types_rynk::action::{Action, KeyAction};
        let definitions: std::collections::BTreeMap<String, serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/k04-followon-settings.json"))
                .unwrap();
        let old: std::collections::BTreeMap<String, serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/k04-upstream-9e2aef92.json"))
                .unwrap();
        for (name, definition) in definitions {
            assert_eq!(
                &definition["customKeycodes"].as_array().unwrap()[..60],
                old[&name]["customKeycodes"].as_array().unwrap()
            );
            let layout = crate::keyboard::KeyboardLayout::from_vial_json(&definition).unwrap();
            let mut picker = KeycodePicker::default();
            picker.open_full_key_picker(KeycodeTab::Basic);
            picker.custom_keycodes = layout
                .custom_keycodes
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    (
                        k.name.clone(),
                        k.label.clone(),
                        k.title.clone(),
                        0x7e00 + i as u16,
                    )
                })
                .collect();
            let (board, state) = board(Stored::new(1, 1, 1));
            let session =
                crate::rynk::session::RynkSession::new(link("k04-normal-assignment", &board));
            for language in [
                crate::i18n::Language::Russian,
                crate::i18n::Language::English,
            ] {
                picker.language = language;
                let rows = picker.custom_keycode_rows(false);
                let names = [
                    "EH_NORMAL",
                    "EH_SNP",
                    "EH_SCR",
                    "EH_TXT",
                    "EH_L_NORMAL",
                    "EH_L_SNP",
                    "EH_L_SCR",
                    "EH_L_TXT",
                    "EH_R_NORMAL",
                    "EH_USR1",
                    "EH_USR2",
                    "EH_USR3",
                ];
                let expected: Vec<_> = names
                    .iter()
                    .map(|name| {
                        PickerAction::Assign(KeyBinding::Vial(
                            picker
                                .custom_keycodes
                                .iter()
                                .find(|(n, _, _, _)| n == name)
                                .unwrap()
                                .3,
                        ))
                    })
                    .collect();
                assert_eq!(
                    rows[..12].iter().map(|r| r.action).collect::<Vec<_>>(),
                    expected
                );
                for (id, name, anchor) in [
                    (60, "EH_L_NORMAL", "EH_TXT"),
                    (61, "EH_NORMAL", ""),
                    (62, "EH_R_NORMAL", "EH_L_TXT"),
                ] {
                    let code = 0x7e00 + id;
                    let pos = rows
                        .iter()
                        .position(|r| r.action == PickerAction::Assign(KeyBinding::Vial(code)))
                        .unwrap();
                    if anchor.is_empty() {
                        assert_eq!(pos, 0);
                    } else {
                        let anchor = picker
                            .custom_keycodes
                            .iter()
                            .find(|(n, _, _, _)| n == anchor)
                            .unwrap()
                            .3;
                        assert_eq!(
                            rows[pos - 1].action,
                            PickerAction::Assign(KeyBinding::Vial(anchor))
                        );
                    }
                    assert!(rows[pos].matches(&name.to_lowercase(), None));
                    session
                        .set_key_binding(0, 0, 0, KeyBinding::Vial(code))
                        .unwrap();
                    let action = state.lock().unwrap().keymap[0];
                    assert_eq!(action, KeyAction::Single(Action::User(id as u8)));
                    assert_eq!(
                        crate::rynk::keycode::key_binding(action),
                        KeyBinding::Vial(code)
                    );
                }
            }
            let legacy = crate::keyboard::KeyboardLayout::from_vial_json(&old[&name]).unwrap();
            assert!(!legacy.custom_keycodes.iter().any(|k| k.name == "EH_NORMAL"));
        }
    }

    #[test]
    fn approved_normal_descriptor_only_custom_picker_decode_search_and_old_gate() {
        let definition: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/phenom-approved-timeout20-normal.json"
        ))
        .unwrap();
        for advertised in [false, true] {
            let mut json = definition.clone();
            if !advertised {
                json["customKeycodes"].as_array_mut().unwrap().truncate(73);
            }
            let layout = crate::keyboard::KeyboardLayout::from_vial_json(&json).unwrap();
            let mut picker = KeycodePicker::default();
            picker.open_full_key_picker(KeycodeTab::Basic);
            picker.custom_keycodes = layout
                .custom_keycodes
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    (
                        k.name.clone(),
                        k.label.clone(),
                        k.title.clone(),
                        0x7e00 + i as u16,
                    )
                })
                .collect();
            let rows = picker.custom_keycode_rows(false);
            for (code, label, name) in [
                (0x7e49, "Left\nNormal", "EH_L_NORMAL"),
                (0x7e4a, "Normal\nmode", "EH_NORMAL"),
                (0x7e4b, "Right\nNormal", "EH_R_NORMAL"),
            ] {
                let row = rows
                    .iter()
                    .find(|r| r.action == PickerAction::Assign(KeyBinding::Vial(code)));
                assert_eq!(row.is_some(), advertised);
                if let Some(row) = row {
                    assert_eq!(row.tab, KeycodeTab::Custom);
                    assert_eq!(row.label, label);
                    assert!(row.matches(&name.to_lowercase(), None));
                    assert!(row.matches("normal", None));
                    assert_eq!(
                        crate::keycode::keycode_label_with_custom(code, &layout.custom_keycodes),
                        label
                    );
                    assert_eq!(
                        crate::keycode::keycode_tooltip(code, &layout.custom_keycodes, &[]),
                        row.tooltip
                    );
                }
            }
        }
    }

    #[test]
    fn approved_normal_picker_order_moves_only_display_rows_and_keeps_wire_slots() {
        let definition: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/phenom-approved-timeout20-normal.json"
        ))
        .unwrap();
        let layout = crate::keyboard::KeyboardLayout::from_vial_json(&definition).unwrap();
        let mut picker = KeycodePicker::default();
        picker.open_full_key_picker(KeycodeTab::Basic);
        picker.custom_keycodes = layout
            .custom_keycodes
            .iter()
            .enumerate()
            .map(|(i, k)| {
                (
                    k.name.clone(),
                    k.label.clone(),
                    k.title.clone(),
                    0x7e00 + i as u16,
                )
            })
            .collect();
        let original = picker.custom_keycodes.clone();
        let original_values: Vec<_> = original
            .iter()
            .filter(|(n, l, t, _)| {
                !l.trim().is_empty() && picker.custom_keycode_tab(n, l, t) == KeycodeTab::Custom
            })
            .map(|(_, _, _, v)| PickerAction::Assign(KeyBinding::Vial(*v)))
            .collect();
        let names = [
            "EH_NORMAL",
            "EH_SNP",
            "EH_SCR",
            "EH_TXT",
            "EH_L_NORMAL",
            "EH_L_SNP",
            "EH_L_SCR",
            "EH_L_TXT",
            "EH_R_NORMAL",
            "EH_USR1",
            "EH_USR2",
            "EH_USR3",
        ];
        let mut expected: Vec<_> = names
            .iter()
            .map(|name| {
                PickerAction::Assign(KeyBinding::Vial(
                    original.iter().find(|(n, _, _, _)| n == name).unwrap().3,
                ))
            })
            .collect();
        let mode_actions = expected.clone();
        expected.extend(
            original_values
                .iter()
                .filter(|a| !mode_actions.contains(a))
                .copied(),
        );
        for language in [
            crate::i18n::Language::Russian,
            crate::i18n::Language::English,
        ] {
            picker.language = language;
            let rows = picker.custom_keycode_rows(false);
            assert_eq!(
                rows.iter().map(|r| r.action.clone()).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                picker.custom_keycodes, original,
                "descriptor slot ownership must not move"
            );
        }
        // Legacy descriptors do not acquire phantom entries or change order.
        picker.custom_keycodes.truncate(73);
        let legacy: Vec<_> = original_values
            .into_iter()
            .filter(|a| !matches!(a, PickerAction::Assign(KeyBinding::Vial(0x7e49..=0x7e4b))))
            .collect();
        assert_eq!(
            picker
                .custom_keycode_rows(false)
                .iter()
                .map(|r| r.action.clone())
                .collect::<Vec<_>>(),
            legacy
        );
        // Same visible labels from an unrelated descriptor are not sufficient.
        picker.custom_keycodes = original
            .iter()
            .map(|(n, l, t, v)| (format!("OTHER_{n}"), l.clone(), t.clone(), *v))
            .collect();
        let unrelated: Vec<_> = picker
            .custom_keycode_rows(false)
            .into_iter()
            .map(|r| r.action)
            .collect();
        let original_order: Vec<_> = picker
            .custom_keycodes
            .iter()
            .filter(|(_, l, _, _)| !l.trim().is_empty())
            .filter(|(n, l, t, _)| picker.custom_keycode_tab(n, l, t) == KeycodeTab::Custom)
            .map(|(_, _, _, v)| PickerAction::Assign(KeyBinding::Vial(*v)))
            .collect();
        assert_eq!(unrelated, original_order);
    }

    #[test]
    fn contextual_slots_share_tab_and_search_rows_without_advanced_editors() {
        let mut picker = KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Qmk,
            supports_macro: true,
            macro_count: 2,
            macro_names: vec!["Signature".into(), "Address".into()],
            supports_tap_dance: true,
            tap_dance_entries: vec![TapDanceEntry::default(); 2],
            ..Default::default()
        };
        picker.open_full_key_picker(KeycodeTab::Basic);
        picker.set_assignment_target(BindingTarget::TapDance);
        let slots = picker.slot_rows();
        assert!(!slots.is_empty());
        let tab = picker.tab_rows(KeycodeTab::Special);
        assert!(
            !tab.iter()
                .any(|row| matches!(row.action, PickerAction::ChooseSlot(_)))
        );
        let search = picker.search_rows();
        for slot in slots {
            assert!(tab.contains(&slot));
            assert_eq!(
                search
                    .iter()
                    .filter(|row| row.action == slot.action)
                    .count(),
                1
            );
            assert_eq!(
                picker.picker_action_in_context(slot.action),
                Some(slot.action)
            );
        }
        picker.set_assignment_target(BindingTarget::Key);
        assert!(
            picker
                .tab_rows(KeycodeTab::Special)
                .iter()
                .any(|row| { row.action == PickerAction::ChooseSlot(AdvancedSlotKind::Macro) })
        );
    }

    #[test]
    fn cached_rows_project_shared_universal_catalog_for_macro_phase() {
        let mut picker = KeycodePicker {
            supports_macro: true,
            macro_count: 1,
            supports_macro_ext_keycodes: true,
            supports_universal_macros: true,
            supports_universal_symbols: true,
            macro_actions: vec![vec![MacroAction::Tap(0x0004)]],
            ..Default::default()
        };
        picker.open_macro_step_picker(0, 0);
        let native = crate::universal_symbols::binding(crate::universal_symbols::USER_SYNC);
        let expected = PickerAction::Assign(KeyBinding::Vial(
            0x7E00 + u16::from(crate::universal_symbols::USER_SYNC),
        ));
        let projected = picker
            .picker_row_in_context(
                PickerRow::new(
                    KeycodeTab::UniversalSymbols,
                    "",
                    "Sync",
                    "Universal",
                    PickerAction::Assign(native),
                )
                .with_secondary(PickerAction::Assign(
                    crate::universal_symbols::binding(0xB4),
                )),
            )
            .expect("macro Tap projects the shared native row");
        assert_eq!(projected.action, expected);
        assert!(
            projected.secondary.is_none(),
            "unsupported secondary must not survive projection"
        );
        let rows = picker.cached_tab_rows(KeycodeTab::UniversalSymbols);
        assert!(rows.iter().any(|row| row.action == expected));
        assert!(
            !rows
                .iter()
                .any(|row| row.action == PickerAction::Assign(native))
        );
        let fingerprint = picker.row_fingerprint();
        picker.macro_actions[0][0] = MacroAction::Down(0x0004);
        assert_ne!(fingerprint, picker.row_fingerprint());
        assert!(
            picker
                .cached_tab_rows(KeycodeTab::UniversalSymbols)
                .is_empty()
        );
    }

    #[test]
    fn aliases_accumulate_and_match_alongside_the_caption() {
        let row = PickerRow::new(
            KeycodeTab::Rgb,
            "",
            "Bright\n-",
            "Decrease brightness",
            PickerAction::Assign(KeyBinding::Vial(0x7A08)),
        )
        .with_aliases("Brightness -")
        .with_aliases("  ")
        .with_aliases("RGB_VAD");
        assert_eq!(row.aliases, "Brightness - RGB_VAD");
        assert!(row.matches("brightness -", None));
        assert!(row.matches("bright -", None));
        assert!(!row.matches("hue", None));
    }
}
