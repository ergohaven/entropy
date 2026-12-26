use super::*;

const SS_QMK_PREFIX: u8 = 1;
const SS_TAP_CODE: u8 = 1;
const SS_DOWN_CODE: u8 = 2;
const SS_UP_CODE: u8 = 3;
const SS_DELAY_CODE: u8 = 4;
const VIAL_MACRO_EXT_TAP: u8 = 5;
const VIAL_MACRO_EXT_DOWN: u8 = 6;
const VIAL_MACRO_EXT_UP: u8 = 7;

/// Storage used after the active backend converts the editor's bytecode.
pub(crate) fn macro_storage_used(macros: &[Vec<u8>], slots: usize, rynk_board: bool) -> usize {
    if rynk_board {
        crate::rynk::macros::vial_macros_space_used(macros, slots)
    } else {
        crate::hid::macro_buffer_len(macros)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MacroSnapshot {
    bytecode: Vec<u8>,
    actions: Vec<MacroAction>,
    name: String,
    description: String,
}

/// App-session clipboard; the editor reset revokes only same-editor paste.
pub(super) struct MacroClipboard {
    snapshot: MacroSnapshot,
    same_editor: bool,
    source_lossless: bool,
}

#[derive(Clone)]
enum MacroUndoScope {
    Actions,
    Slot,
    // Shared identity only: no second text draft or timer-based grouping.
    TextSession(std::sync::Arc<()>),
}

impl MacroUndoScope {
    fn preserves_metadata(&self) -> bool {
        matches!(self, Self::Actions | Self::TextSession(_))
    }
}

pub(super) struct MacroUndoEntry {
    slot: usize,
    snapshot: MacroSnapshot,
    scope: MacroUndoScope,
}

/// Keep the original checkpoint for a single opened Text editor. Content still
/// applies every frame; only the existing undo history is coalesced.
fn record_macro_undo(
    history: &mut Vec<MacroUndoEntry>,
    slot: usize,
    previous: MacroSnapshot,
    next: &MacroSnapshot,
    scope: MacroUndoScope,
) {
    let continues_text_session = match (history.last(), &scope) {
        (Some(entry), MacroUndoScope::TextSession(session)) if entry.slot == slot => {
            matches!(&entry.scope, MacroUndoScope::TextSession(previous_session)
                if std::sync::Arc::ptr_eq(previous_session, session))
        }
        _ => false,
    };
    if continues_text_session {
        let origin = &history.last().expect("matched text session").snapshot;
        if origin.bytecode == next.bytecode && origin.actions == next.actions {
            // Native text Undo can return to the opening value. Do not retain
            // a no-op transaction or merge later typing into an older session.
            history.pop();
        }
        return;
    }
    history.push(MacroUndoEntry {
        slot,
        snapshot: previous,
        scope,
    });
    if history.len() > 64 {
        history.remove(0);
    }
}

#[derive(Clone, Copy)]
enum MacroEditorCommand {
    Copy,
    Paste,
    Clear,
    Undo,
}

#[derive(Clone, Copy)]
enum MacroAddStep {
    Text,
    Key(MacroKeyPickKind),
    Delay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacroSettingsRow {
    Group(&'static str),
    Slot,
    Memory,
    Name,
    Description,
    Step(MacroActionRow),
}

/// One presentation inventory owns both viewport allocation and rendering.
/// Warning rows do not consume step numbers or change storage/action indices.
fn macro_settings_rows(
    actions: &[MacroAction],
    has_memory: bool,
    guided_step: Option<usize>,
) -> Vec<MacroSettingsRow> {
    use MacroSettingsRow::*;
    match guided_step {
        Some(0) => vec![Slot],
        Some(1) => macro_action_rows(actions).into_iter().map(Step).collect(),
        Some(2) => vec![Name, Description],
        Some(_) => unreachable!("unknown Macro guide step"),
        None => {
            let mut rows = vec![
                Slot,
                Group("action_sections.macro_metadata"),
                Name,
                Description,
                Group("macro_editor.group_sequence"),
            ];
            rows.extend(macro_action_rows(actions).into_iter().map(Step));
            if has_memory {
                rows.extend([Group("action_sections.macro_memory"), Memory]);
            }
            rows
        }
    }
}

fn macro_action_settings_row(rows: &[MacroSettingsRow], action: usize) -> Option<usize> {
    rows.iter().position(|row| {
        matches!(row, MacroSettingsRow::Step(MacroActionRow::Action(idx)) if *idx == action)
    })
}

fn append_macro_key_action(encoded: &mut Vec<u8>, basic_opcode: u8, ext_opcode: u8, keycode: u16) {
    encoded.push(SS_QMK_PREFIX);
    if keycode < 0x0100 {
        encoded.push(basic_opcode);
        encoded.push(keycode as u8);
        return;
    }

    encoded.push(ext_opcode);
    let wire_keycode = if keycode & 0x00FF == 0 {
        0xFF00 | (keycode >> 8)
    } else {
        keycode
    };
    encoded.extend_from_slice(&wire_keycode.to_le_bytes());
}

pub(crate) fn decode_macro_actions(bytes: &[u8]) -> Vec<MacroAction> {
    let mut actions = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == SS_QMK_PREFIX {
            if i + 1 >= bytes.len() {
                actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                break;
            }

            match bytes[i + 1] {
                SS_TAP_CODE => {
                    if i + 2 < bytes.len() {
                        let keycode = bytes[i + 2];
                        if is_send_string_keycode(keycode) {
                            actions.push(MacroAction::Tap(keycode as u16));
                        } else {
                            actions.push(MacroAction::Raw(bytes[i..i + 3].to_vec()));
                        }
                        i += 3;
                    } else {
                        actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                        break;
                    }
                }
                SS_DOWN_CODE => {
                    if i + 2 < bytes.len() {
                        let keycode = bytes[i + 2];
                        if is_send_string_keycode(keycode) {
                            actions.push(MacroAction::Down(keycode as u16));
                        } else {
                            actions.push(MacroAction::Raw(bytes[i..i + 3].to_vec()));
                        }
                        i += 3;
                    } else {
                        actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                        break;
                    }
                }
                SS_UP_CODE => {
                    if i + 2 < bytes.len() {
                        let keycode = bytes[i + 2];
                        if is_send_string_keycode(keycode) {
                            actions.push(MacroAction::Up(keycode as u16));
                        } else {
                            actions.push(MacroAction::Raw(bytes[i..i + 3].to_vec()));
                        }
                        i += 3;
                    } else {
                        actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                        break;
                    }
                }
                SS_DELAY_CODE => {
                    if i + 3 < bytes.len() && bytes[i + 2] != 0 && bytes[i + 3] != 0 {
                        let ms = (bytes[i + 2] as u16 - 1) + (bytes[i + 3] as u16 - 1) * 255;
                        actions.push(MacroAction::Delay(ms));
                        i += 4;
                    } else {
                        actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                        break;
                    }
                }
                VIAL_MACRO_EXT_TAP..=VIAL_MACRO_EXT_UP => {
                    if i + 3 < bytes.len() {
                        let mut keycode = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
                        // Matches Vial GUI's workaround for QMK decode_keycode():
                        // values whose low byte is zero are serialized as FFxx.
                        if keycode > 0xFF00 {
                            keycode = (keycode & 0xFF) << 8;
                        }
                        match bytes[i + 1] {
                            VIAL_MACRO_EXT_TAP => actions.push(MacroAction::Tap(keycode)),
                            VIAL_MACRO_EXT_DOWN => actions.push(MacroAction::Down(keycode)),
                            VIAL_MACRO_EXT_UP => actions.push(MacroAction::Up(keycode)),
                            _ => {}
                        }
                        i += 4;
                    } else {
                        actions.push(MacroAction::Raw(bytes[i..].to_vec()));
                        break;
                    }
                }
                _ => {
                    let end = (i + 2).min(bytes.len());
                    actions.push(MacroAction::Raw(bytes[i..end].to_vec()));
                    i = end;
                }
            }
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != SS_QMK_PREFIX {
                i += 1;
            }
            push_macro_text_or_raw(&mut actions, &bytes[start..i]);
        }
    }
    actions
}

fn is_send_string_keycode(keycode: u8) -> bool {
    matches!(keycode, 0x04..=0xC0 | 0xCD..=0xE7)
}

pub(crate) fn encode_macro_actions(actions: &[MacroAction]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for action in actions {
        match action {
            MacroAction::Text(s) => encoded.extend_from_slice(s.as_bytes()),
            MacroAction::Tap(kc) => {
                append_macro_key_action(&mut encoded, SS_TAP_CODE, VIAL_MACRO_EXT_TAP, *kc);
            }
            MacroAction::Down(kc) => {
                append_macro_key_action(&mut encoded, SS_DOWN_CODE, VIAL_MACRO_EXT_DOWN, *kc);
            }
            MacroAction::Up(kc) => {
                append_macro_key_action(&mut encoded, SS_UP_CODE, VIAL_MACRO_EXT_UP, *kc);
            }
            MacroAction::Delay(ms) => {
                let hi = (*ms / 255 + 1) as u8;
                let lo = (*ms % 255 + 1) as u8;
                encoded.push(SS_QMK_PREFIX);
                encoded.push(SS_DELAY_CODE);
                encoded.push(lo);
                encoded.push(hi);
            }
            MacroAction::Raw(bytes) => encoded.extend_from_slice(bytes),
        }
    }
    encoded
}

fn push_macro_text_or_raw(actions: &mut Vec<MacroAction>, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        actions.push(MacroAction::Text(s.to_string()));
    } else {
        actions.push(MacroAction::Raw(bytes.to_vec()));
    }
}

fn format_raw_macro_bytes(bytes: &[u8]) -> String {
    let mut label = bytes
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > 8 {
        label.push_str(" ...");
    }
    if label.is_empty() {
        "empty".to_string()
    } else {
        label
    }
}

fn limit_chars(value: &mut String, limit: usize) {
    let limited: String = value.chars().take(limit).collect();
    if limited.len() != value.len() {
        *value = limited;
    }
}

/// Distinct characters the Text warning names before it folds the rest into a
/// count, so a pasted paragraph of Cyrillic still fits under its step.
const MACRO_TEXT_UNTYPABLE_SHOWN: usize = 5;

/// Text steps are typed through the en-US ASCII table of QMK-Vial and RMK
/// alike: printable ASCII plus Tab, Enter, Backspace, Escape and Delete. Any
/// other character, UTF-8 bytes included, is typed as nothing.
fn macro_text_char_is_typable(c: char) -> bool {
    matches!(c, ' '..='~' | '\t' | '\n' | '\u{08}' | '\u{1B}' | '\u{7F}')
}

/// Plain-ASCII forms of the typography that editors and chat apps insert on
/// their own. The firmware cannot type the originals, while the ASCII form is
/// what the user meant; letters of other alphabets have no such form and stay.
fn ascii_typography_replacement(c: char) -> Option<&'static str> {
    Some(match c {
        // ‘ ’ ‚ ‛ ′ ‹ ›
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{2032}' | '\u{2039}'
        | '\u{203A}' => "'",
        // “ ” „ ‟ « » ″
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{00AB}' | '\u{00BB}'
        | '\u{2033}' => "\"",
        // ‐ ‑ ‒ – — ― −
        '\u{2010}'..='\u{2015}' | '\u{2212}' => "-",
        '\u{2026}' => "...",
        // No-break, fixed-width, thin, hair and ideographic spaces.
        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => " ",
        _ => return None,
    })
}

/// Returns the ASCII-normalized text and how many characters were replaced,
/// or `None` when there is nothing to replace.
fn normalize_macro_text_typography(text: &str) -> Option<(String, usize)> {
    let mut replaced = 0;
    let mut normalized = String::with_capacity(text.len());
    for c in text.chars() {
        match ascii_typography_replacement(c) {
            Some(ascii) => {
                normalized.push_str(ascii);
                replaced += 1;
            }
            None => normalized.push(c),
        }
    }
    (replaced > 0).then_some((normalized, replaced))
}

/// Where a character index of `original` lands after normalization: `…`
/// becomes three characters, and a cursor left at its old index would split
/// the replacement with the next keystroke.
fn typography_normalized_char_index(original: &str, index: usize) -> usize {
    original
        .chars()
        .take(index)
        .map(|c| ascii_typography_replacement(c).map_or(1, str::len))
        .sum()
}

fn move_text_cursor_past_typography(ctx: &egui::Context, id: egui::Id, original: &str) {
    let Some(mut state) = egui::TextEdit::load_state(ctx, id) else {
        return;
    };
    let Some(mut range) = state.cursor.char_range() else {
        return;
    };
    range.primary.index =
        typography_normalized_char_index(original, range.primary.index.into()).into();
    range.secondary.index =
        typography_normalized_char_index(original, range.secondary.index.into()).into();
    state.cursor.set_char_range(Some(range));
    egui::TextEdit::store_state(ctx, id, state);
}

/// Distinct untypable characters in order of first use, joined for display,
/// and how many more distinct ones did not fit.
fn macro_text_untypable_summary(text: &str) -> Option<(String, usize)> {
    let mut distinct = Vec::new();
    for c in text.chars().filter(|c| !macro_text_char_is_typable(*c)) {
        if !distinct.contains(&c) {
            distinct.push(c);
        }
    }
    if distinct.is_empty() {
        return None;
    }
    let shown = distinct
        .iter()
        .take(MACRO_TEXT_UNTYPABLE_SHOWN)
        .map(|c| {
            // An invisible character would leave a blank between the commas.
            if c.is_control()
                || c.is_whitespace()
                || matches!(
                    c,
                    '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}'
                )
            {
                format!("U+{:04X}", *c as u32)
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some((
        shown,
        distinct.len().saturating_sub(MACRO_TEXT_UNTYPABLE_SHOWN),
    ))
}

fn macro_text_untypable_warning(language: crate::i18n::Language, text: &str) -> Option<String> {
    let (chars, more) = macro_text_untypable_summary(text)?;
    Some(if more == 0 {
        crate::i18n::tr_catalog_format(
            language,
            "macro_editor.text_will_not_be_typed",
            &[("chars", &chars)],
        )
    } else {
        crate::i18n::tr_catalog_format(
            language,
            "macro_editor.text_will_not_be_typed_more",
            &[("chars", &chars), ("count", &more.to_string())],
        )
    })
}

/// A row in the action sequence. A Text step the firmware cannot fully type
/// gets a warning directly underneath without consuming a step number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacroActionRow {
    Action(usize),
    UntypableText(usize),
}

fn macro_action_rows(actions: &[MacroAction]) -> Vec<MacroActionRow> {
    let mut rows = Vec::with_capacity(actions.len());
    for (idx, action) in actions.iter().enumerate() {
        rows.push(MacroActionRow::Action(idx));
        if matches!(action, MacroAction::Text(text) if !text.chars().all(macro_text_char_is_typable))
        {
            rows.push(MacroActionRow::UntypableText(idx));
        }
    }
    rows
}

#[derive(Default)]
pub(super) struct MacroTextEditor {
    slot: usize,
    action: usize,
    focus_pending: bool,
    undo_session: std::sync::Arc<()>,
}

impl MacroTextEditor {
    fn new(slot: usize, action: usize) -> Self {
        Self {
            slot,
            action,
            focus_pending: true,
            undo_session: std::sync::Arc::new(()),
        }
    }

    fn undo_scope_for_text_change(&self, before: &str, after: &str) -> Option<MacroUndoScope> {
        (before != after).then(|| MacroUndoScope::TextSession(self.undo_session.clone()))
    }

    fn text_id(&self) -> egui::Id {
        egui::Id::unique(("macro_text_action", self.slot, self.action))
    }
}

impl KeycodePicker {
    pub(super) fn assign_macro_slot(&mut self, slot: u8) {
        if (slot as usize) >= self.macro_count {
            return;
        }
        if self.assign_picker_binding((0x7700 + slot as u16).into()) {
            self.macro_inline_selected = Some(slot);
        }
    }

    pub(super) fn show_macro_slot_grid(
        &mut self,
        ui: &mut egui::Ui,
        selected_macro: Option<u8>,
        grid_id: &'static str,
    ) -> Option<u8> {
        let slot_count = self.macro_count.min(u8::MAX as usize + 1);
        if slot_count == 0 {
            return None;
        }

        let columns = ((ui.available_width() + 4.0) / 52.0)
            .floor()
            .clamp(4.0, 16.0) as usize;
        let mut picked = None;
        egui::Frame::NONE.show(ui, |ui| {
            let rows = slot_count.div_ceil(columns);
            let slot_scroll_height =
                (rows.min(2) as f32 * 43.0 + 4.0) * responsive_picker_element_scale(ui.ctx());
            ui.set_max_height(slot_scroll_height);
            egui::ScrollArea::vertical()
                .max_height(slot_scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new(grid_id)
                        .num_columns(columns)
                        .spacing([4.0, 4.0])
                        .show(ui, |ui| {
                            for i in 0..slot_count {
                                let i = i as u8;
                                let is_active = Some(i) == selected_macro;
                                let has_content = self.macro_has_content(i as usize);
                                let display_name = self.macro_display_name(i as usize);
                                let description = self.macro_description(i as usize);
                                let id_text = format!("M{}", i);
                                let mut resp = picker_slot_button(
                                    ui,
                                    &id_text,
                                    &display_name,
                                    is_active,
                                    has_content,
                                );
                                if let Some(description) = description {
                                    resp = resp
                                        .on_hover_text(format!("{display_name}\n{description}"));
                                } else if display_name != id_text {
                                    resp = resp.on_hover_text(display_name.clone());
                                }
                                if resp.clicked() {
                                    self.ensure_macro_meta_len(i as usize);
                                    picked = Some(i);
                                }
                                if (i as usize + 1).is_multiple_of(columns) {
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
        picked
    }

    /// `memory_use` is `(used, capacity)` of the keyboard's macro memory, when
    /// the board reported it.
    pub(crate) fn show_macro_settings_editor(
        &mut self,
        ui: &mut egui::Ui,
        raw_n: u8,
        grid_id: &'static str,
        memory_use: Option<(usize, usize)>,
        native: Option<&crate::rynk::session::RynkSession>,
    ) -> u8 {
        self.show_macro_settings_view(ui, raw_n, grid_id, memory_use, native, None)
    }

    pub(crate) fn show_macro_settings_view(
        &mut self,
        ui: &mut egui::Ui,
        raw_n: u8,
        grid_id: &'static str,
        memory_use: Option<(usize, usize)>,
        native: Option<&crate::rynk::session::RynkSession>,
        guided_step: Option<usize>,
    ) -> u8 {
        let slot_count = self.macro_count.min(u8::MAX as usize + 1);
        if slot_count == 0 {
            crate::ui_style::modal_empty_state(
                ui,
                crate::i18n::tr_catalog(
                    self.language,
                    "macro_editor.no_macro_slots_available_on_this_keyboard",
                ),
                None,
            );
            return 254;
        }

        let mut selected_macro = if (raw_n as usize) < slot_count {
            raw_n
        } else {
            0
        };
        let n = selected_macro as usize;
        self.ensure_macro_meta_len(n);

        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let scale = metrics.scale;
        let content_width = crate::ui_style::settings_page_list_width(ui);
        let row_content_width = metrics.settings_row_content_width_for(content_width);
        let row_height = metrics.settings_keycap_row_height();
        let control_width = metrics.settings_control_width();
        let control_height = metrics.settings_control_height();
        let control_font_size = metrics.settings_control_font_size();
        let action_control_width =
            crate::ui_style::settings_sequence_control_width(metrics, row_content_width);
        let language = self.language;
        let custom_pairs = self.custom_keycode_pairs();
        let original = self.macro_snapshot(n);
        let original_actions = original.actions.clone();
        let mut edited_actions = original_actions.clone();
        let original_name = self.macro_names[n].clone();
        let original_description = self.macro_descriptions[n].clone();
        let mut edited_name = original_name.clone();
        let mut edited_description = original_description.clone();
        let mut picked_slot = None;
        let mut remove_idx = None;
        let mut move_up = None;
        let mut move_down = None;
        let mut command = None;
        let mut ascii_replaced = 0;

        if let Some(notice) = self.macro_ext_keycodes_notice(language).filter(|_| guided_step.is_none() || guided_step == Some(1)) {
            crate::ui_style::modal_hint(ui, notice);
            ui.add_space(metrics.value(4.0));
        }
        if self
            .macro_text_ascii_replaced
            .is_some_and(|(macro_idx, _)| macro_idx != n)
        {
            self.macro_text_ascii_replaced = None;
        }
        if let Some((_, replaced)) = self.macro_text_ascii_replaced.filter(|_| guided_step.is_none() || guided_step == Some(1)) {
            crate::ui_style::modal_hint(
                ui,
                &crate::i18n::tr_catalog_format(
                    language,
                    "macro_editor.text_replaced_with_ascii",
                    &[("count", &replaced.to_string())],
                ),
            );
            ui.add_space(metrics.value(4.0));
        }

        let add_actions = [
            (
                "macro_editor.plus_text",
                "macro_editor.type_characters",
                MacroAddStep::Text,
            ),
            (
                "macro_editor.plus_tap",
                "macro_editor.press_and_release_a_key",
                MacroAddStep::Key(MacroKeyPickKind::Tap),
            ),
            (
                "macro_editor.plus_down",
                "macro_editor.hold_a_key",
                MacroAddStep::Key(MacroKeyPickKind::Down),
            ),
            (
                "macro_editor.plus_up",
                "macro_editor.release_a_key",
                MacroAddStep::Key(MacroKeyPickKind::Up),
            ),
            (
                "macro_editor.plus_delay",
                "macro_editor.pause_in_milliseconds",
                MacroAddStep::Delay,
            ),
        ];
        let add_gap = metrics.size(4.0, 4.0);
        let add_control_width = action_control_width.min(row_content_width);
        let add_sizes = add_actions
            .iter()
            .map(|(key, _, _)| {
                crate::ui_style::modern_content_button_size(
                    ui,
                    crate::i18n::tr_catalog(language, key),
                    control_height,
                    metrics.value(10.5),
                    metrics.value(48.0),
                    add_control_width,
                )
            })
            .collect::<Vec<_>>();
        let add_group_width = (add_sizes.iter().map(|size| size.x).sum::<f32>()
            + add_gap.x * add_sizes.len().saturating_sub(1) as f32)
            .ceil()
            .min(add_control_width);
        let add_buttons_height =
            crate::ui_style::modern_button_row_height(&add_sizes, add_group_width, add_gap);
        let add_section_height = metrics
            .settings_row_height()
            .max(add_buttons_height + metrics.value(8.0));
        let rows = macro_settings_rows(&edited_actions, memory_use.is_some(), guided_step);
        let sequence_only = guided_step == Some(1);
        let compact_step = guided_step.is_some() && !sequence_only;
        let list_id = ("macro_settings", grid_id, n); // Keep the full list's established salt.
        let sequence_id = ("macro_guide_sequence", grid_id, n);
        let viewport_id = if sequence_only { sequence_id } else { list_id };
        let action_gap = metrics.value(8.0);
        let actions = crate::app::FeatureEditorActionBar::new(ui, metrics);
        let mut action_size = actions.size(crate::ui_style::modal_action_button_size() * scale);
        action_size.x = action_size
            .x
            .min((row_content_width - 3.0 * action_gap) / 4.0)
            .max(0.0);
        let draw_add_row = |ui: &mut egui::Ui| {
            let mut added_action = None;
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                row_content_width,
                add_section_height,
                crate::i18n::tr_catalog(language, "macro_editor.actions"),
                true,
                Some(crate::i18n::tr_catalog(
                    language,
                    "macro_editor.add_actions_below",
                )),
                add_control_width,
                |ui| {
                    crate::ui_style::settings_value_control(ui, add_group_width, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(add_group_width, add_buttons_height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = add_gap;
                                    for ((label_key, tooltip_key, action), size) in
                                        add_actions.iter().copied().zip(&add_sizes)
                                    {
                                        if crate::ui_style::modern_quiet_button_with_font(
                                            ui,
                                            crate::i18n::tr_catalog(language, label_key),
                                            *size,
                                            metrics.value(10.5),
                                            true,
                                        )
                                        .on_hover_text(crate::i18n::tr_catalog(
                                            language,
                                            tooltip_key,
                                        ))
                                        .clicked()
                                        {
                                            added_action = Some(action);
                                        }
                                    }
                                });
                            },
                        );
                    });
                },
            );
            added_action
        };
        crate::ui_style::modal_content(
            ui,
            crate::ui_style::ModalLayout::new(content_width).with_top_padding(
                if guided_step == Some(0) { 0.0 } else { metrics.value(4.0) },
            ),
            |ui| {
                if self.macro_text_editor.is_some() {
                    ui.disable();
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                if !compact_step {
                    let reveal = self.macro_append_reveal.take().and_then(|(slot, action)| {
                        if slot == n { macro_action_settings_row(&rows, action) } else { None }
                    });
                    if let Some(row) = reveal {
                        crate::app::request_settings_list_row_visible(ui, viewport_id, row);
                    }
                }
                let mut draw_rows = |ui: &mut egui::Ui, rows: &[MacroSettingsRow], suppress_tooltips: bool| {
                    for &row in rows {
                        match row {
                            MacroSettingsRow::Group(key) => {
                                let response = crate::ui_style::settings_list_group_heading(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(language, key),
                                );
                                if !suppress_tooltips {
                                    response.on_hover_text(crate::i18n::tr_catalog(
                                        language,
                                        match key {
                                            "action_sections.macro_metadata" => "action_sections.macro_metadata_help",
                                            "action_sections.macro_memory" => "macro_editor.memory_use_shared_by_all_macros",
                                            _ => "macro_editor.group_sequence_help",
                                        },
                                    ));
                                }
                            }
                            MacroSettingsRow::Slot => {
                                let labels = (0..slot_count)
                                    .map(|idx| {
                                        let name = self
                                            .macro_names
                                            .get(idx)
                                            .map(|name| name.trim())
                                            .filter(|name| !name.is_empty());
                                        match name {
                                            Some(name) => format!("M{idx}: {name}"),
                                            None => format!("M{idx}"),
                                        }
                                    })
                                    .collect::<Vec<_>>();
                                let draw_slot = |ui: &mut egui::Ui| {
                                    let dropdown_id = ui.make_persistent_id(("macro_settings_slot", grid_id));
                                    let (_, picked) = crate::ui_style::modern_dropdown_select_sized(
                                        ui, dropdown_id, &labels, n, control_width, control_height, control_font_size,
                                    );
                                    picked_slot = picked.map(|idx| idx as u8);
                                };
                                if guided_step == Some(0) {
                                    crate::app::settings_guided_value_row(
                                        ui, content_width, row_height,
                                        egui::vec2(control_width, control_height), draw_slot,
                                    );
                                } else {
                                    crate::ui_style::settings_list_row_with_tooltip(
                                        ui, row_content_width, row_height,
                                        crate::i18n::tr_catalog(language, "macro_editor.macro_to_edit"),
                                        true,
                                        (!suppress_tooltips).then_some(crate::i18n::tr_catalog(
                                            language, "macro_editor.select_macro_slot",
                                        )),
                                        control_width, draw_slot,
                                    );
                                }
                            }
                            MacroSettingsRow::Memory => {
                                if let Some((used, capacity)) = memory_use {
                                    crate::ui_style::settings_list_row_with_tooltip(
                                        ui,
                                        row_content_width,
                                        row_height,
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.memory_shared",
                                        ),
                                        false,
                                        (!suppress_tooltips).then_some(
                                            crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.memory_use_shared_by_all_macros",
                                            ),
                                        ),
                                        action_control_width,
                                        |ui| {
                                            let value = crate::i18n::tr_catalog_format(
                                                language,
                                                "macro_editor.memory_use_value",
                                                &[
                                                    ("used", &used.to_string()),
                                                    ("capacity", &capacity.to_string()),
                                                ],
                                            );
                                            let color = if used > capacity {
                                                Color32::from_rgb(220, 92, 76)
                                            } else {
                                                crate::ui_style::muted_text(ui.visuals().dark_mode)
                                            };
                                            crate::ui_style::settings_value_label(
                                                ui,
                                                RichText::new(value)
                                                    .size(metrics.value(11.0))
                                                    .color(color),
                                            );
                                        },
                                    );
                                }
                            }
                            MacroSettingsRow::Name => {
                                crate::ui_style::settings_list_row_with_tooltip(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    crate::i18n::tr_catalog(language, "macro_editor.macro_name"),
                                    true,
                                    (!suppress_tooltips).then_some(crate::i18n::tr_catalog(
                                        language,
                                        "macro_editor.local_name_for_this_macro",
                                    )),
                                    control_width,
                                    |ui| {
                                        let response = crate::ui_style::modern_text_field_sized(
                                            ui,
                                            ui.make_persistent_id(("macro_name", grid_id, n)),
                                            &mut edited_name,
                                            control_width,
                                            control_height,
                                            crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.macro_name",
                                            ),
                                            MACRO_NAME_CHAR_LIMIT,
                                            egui::Align::Min,
                                        );
                                        if response.changed() {
                                            limit_chars(&mut edited_name, MACRO_NAME_CHAR_LIMIT);
                                        }
                                    },
                                );
                            }
                            MacroSettingsRow::Description => {
                                let slot = crate::action_description::ActionSlot::Macro(n);
                                crate::ui_style::settings_list_row_with_tooltip(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    slot.description_label(language),
                                    true,
                                    (!suppress_tooltips).then(|| slot.description_help(language)),
                                    control_width,
                                    |ui| slot.description_field(
                                        ui, language, Vec2::new(control_width, control_height),
                                        &mut edited_description,
                                    ),
                                );
                            }
                            MacroSettingsRow::Step(MacroActionRow::UntypableText(idx)) => {
                                let warning = match edited_actions.get(idx) {
                                    Some(MacroAction::Text(text)) => {
                                        macro_text_untypable_warning(language, text)
                                    }
                                    _ => None,
                                };
                                crate::ui_style::settings_list_row(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    "",
                                    false,
                                    action_control_width,
                                    |ui| {
                                        if let Some(warning) = warning {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(warning)
                                                        .size(metrics.value(11.0))
                                                        .color(Color32::from_rgb(220, 92, 76)),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    },
                                );
                            }
                            MacroSettingsRow::Step(MacroActionRow::Action(action_idx)) => {
                                let action_count = edited_actions.len();
                                let action = &mut edited_actions[action_idx];
                                let (label, tooltip) = match action {
                                    MacroAction::Text(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.text"),
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.types_text_characters_one_by_one",
                                        ),
                                    ),
                                    MacroAction::Tap(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.tap"),
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.press_and_release_a_key",
                                        ),
                                    ),
                                    MacroAction::Down(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.down"),
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.press_a_key_hold_until_up",
                                        ),
                                    ),
                                    MacroAction::Up(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.up"),
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.release_a_previously_pressed_key",
                                        ),
                                    ),
                                    MacroAction::Delay(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.delay"),
                                        crate::i18n::tr_catalog(
                                            language,
                                            "macro_editor.wait_before_next_action",
                                        ),
                                    ),
                                    MacroAction::Raw(_) => (
                                        crate::i18n::tr_catalog(language, "macro_editor.raw"),
                                        crate::i18n::tr_catalog(language, "macro_editor.raw_help"),
                                    ),
                                };

                                crate::ui_style::settings_sequence_row_with_tooltip(
                                    ui,
                                    row_content_width,
                                    row_height,
                                    action_idx + 1,
                                    label,
                                    (!suppress_tooltips).then_some(tooltip),
                                    |ui, editor_width| match action {
                                        MacroAction::Text(text) => {
                                            let preview_width = control_width.min(editor_width);
                                            if crate::ui_style::settings_value_control(
                                                ui,
                                                preview_width,
                                                |ui| {
                                                    crate::ui_style::modern_text_preview_field_sized(
                                                        ui,
                                                        ui.make_persistent_id((
                                                            "macro_text_preview",
                                                            grid_id,
                                                            n,
                                                            action_idx,
                                                        )),
                                                        text,
                                                        preview_width,
                                                        control_height,
                                                        crate::i18n::tr_catalog(
                                                            language,
                                                            "macro_editor.type_text_here",
                                                        ),
                                                    )
                                                },
                                            )
                                            .on_hover_text(crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.edit_text_tooltip",
                                            ))
                                            .clicked()
                                            {
                                                self.macro_text_editor =
                                                    Some(MacroTextEditor::new(n, action_idx));
                                            }
                                        }
                                        MacroAction::Tap(keycode)
                                        | MacroAction::Down(keycode)
                                        | MacroAction::Up(keycode) => {
                                            let button_label = (self.supports_universal_macros
                                                && *keycode & 0xFF00 == 0x7E00)
                                                .then(|| {
                                                    crate::universal_symbols::label_for_user_id(
                                                        *keycode as u8,
                                                    )
                                                })
                                                .flatten()
                                                .unwrap_or_else(|| {
                                                    keycode_label_with_names_and_layout(
                                                        *keycode,
                                                        &custom_pairs,
                                                        &self.layer_names,
                                                        self.key_legend_layout,
                                                    )
                                                });
                                            let response = crate::ui_style::settings_value_control(
                                                ui,
                                                metrics.settings_keycap_size().x,
                                                |ui| {
                                                    crate::ui_style::modern_keycap_button(
                                                        ui,
                                                        &button_label,
                                                        true,
                                                    )
                                                },
                                            )
                                            .on_hover_text(tooltip);
                                            if response.clicked() {
                                                self.open_macro_step_picker(n, action_idx);
                                            }
                                        }
                                        MacroAction::Delay(ms) => {
                                            let suffix = crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.milliseconds_short",
                                            );
                                            let unit_width = ui
                                                .painter()
                                                .layout_no_wrap(
                                                    suffix.to_owned(),
                                                    egui::FontId::proportional(control_font_size),
                                                    ui.visuals().text_color(),
                                                )
                                                .size()
                                                .x;
                                            let gap = ui.spacing().item_spacing.x;
                                            let field_width = metrics
                                                .value(82.0)
                                                .min((editor_width - gap - unit_width).max(0.0));
                                            crate::ui_style::settings_value_control(
                                                ui,
                                                field_width + gap + unit_width,
                                                |ui| {
                                                    let mut value = ms.to_string();
                                                    if crate::ui_style::modern_text_field_sized(
                                                        ui,
                                                        ui.make_persistent_id((
                                                            "macro_delay",
                                                            grid_id,
                                                            n,
                                                            action_idx,
                                                        )),
                                                        &mut value,
                                                        field_width,
                                                        control_height,
                                                        "",
                                                        5,
                                                        egui::Align::Center,
                                                    )
                                                    .on_hover_text(crate::i18n::tr_catalog(
                                                        language,
                                                        "macro_editor.delay_is_in_milliseconds",
                                                    ))
                                                    .changed()
                                                    {
                                                        if let Ok(parsed) = value.parse::<u16>() {
                                                            *ms = parsed;
                                                        }
                                                    }
                                                    ui.label(
                                                        RichText::new(suffix)
                                                            .size(control_font_size)
                                                            .color(crate::ui_style::muted_text(
                                                                ui.visuals().dark_mode,
                                                            )),
                                                    );
                                                },
                                            );
                                        }
                                        MacroAction::Raw(bytes) => {
                                            ui.add_sized(
                                                egui::vec2(editor_width, control_height),
                                                egui::Label::new(
                                                    RichText::new(format_raw_macro_bytes(bytes))
                                                        .size(control_font_size)
                                                        .color(crate::ui_style::muted_text(
                                                            ui.visuals().dark_mode,
                                                        )),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.raw_help",
                                            ));
                                        }
                                    },
                                    |ui, small_size| {
                                        let up_response =
                                            crate::ui_style::modern_row_action_button(
                                                ui,
                                                "↑",
                                                small_size,
                                                action_idx > 0,
                                            )
                                            .on_hover_text(crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.move_up",
                                            ));
                                        if up_response.clicked() && action_idx > 0 {
                                            move_up = Some(action_idx);
                                        }
                                        let down_response =
                                            crate::ui_style::modern_row_action_button(
                                                ui,
                                                "↓",
                                                small_size,
                                                action_idx + 1 < action_count,
                                            )
                                            .on_hover_text(crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.move_down",
                                            ));
                                        if down_response.clicked() && action_idx + 1 < action_count
                                        {
                                            move_down = Some(action_idx);
                                        }

                                        let remove_response =
                                            crate::ui_style::modern_row_action_button(
                                                ui, "×", small_size, true,
                                            )
                                            .on_hover_text(crate::i18n::tr_catalog(
                                                language,
                                                "macro_editor.remove_this_action",
                                            ));
                                        if remove_response.clicked() {
                                            remove_idx = Some(action_idx);
                                        }
                                    },
                                );
                            }
                        }
                    }
                };
                if compact_step {
                    draw_rows(ui, &rows, false);
                    return;
                }
                let add_row_space = add_section_height + action_gap;
                let body_bottom = ui.max_rect().bottom().min(ui.clip_rect().bottom());
                let list_reserve = add_row_space
                    + if sequence_only { 0.0 } else { actions.reserve(action_size) };
                let list = crate::app::allocate_adaptive_settings_list_viewport_with_row_height(
                    ui,
                    viewport_id,
                    metrics,
                    rows.len(),
                    list_reserve,
                    row_height,
                );
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(list.viewport));
                    ui.set_min_size(list.content_rect.size());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    draw_rows(ui, &rows[list.first_visible_row..list.last_visible_row], list.suppress_tooltips);
                });

                if list.has_scrollbar {
                    crate::ui_style::paint_floating_scrollbar_handle(
                        ui,
                        list.track_rect,
                        list.handle_height,
                        list.scroll_ratio,
                        list.track_hovered,
                    );
                }

                let actions_rect = actions.rect(list.viewport, action_size, 4, action_gap, add_row_space);
                let add_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        list.viewport.left(),
                        if sequence_only {
                            body_bottom - add_section_height
                        } else {
                            actions_rect.top() - add_row_space
                        },
                    ),
                    egui::vec2(row_content_width, add_section_height),
                );
                let added_step = crate::ui_style::allocate_ui_at_rect(ui, add_rect, |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(add_rect));
                    draw_add_row(ui)
                }).inner;
                let added_action = match added_step {
                    Some(MacroAddStep::Key(kind)) => {
                        self.open_macro_append_picker(n, kind);
                        None
                    }
                    Some(MacroAddStep::Text) => {
                        self.macro_text_editor = Some(MacroTextEditor::new(n, edited_actions.len()));
                        Some(MacroAction::Text(String::new()))
                    }
                    Some(MacroAddStep::Delay) => Some(MacroAction::Delay(100)),
                    None => None,
                };
                if let Some(action) = added_action {
                    let action_idx = edited_actions.len();
                    edited_actions.push(action);
                    let rows = macro_settings_rows(&edited_actions, memory_use.is_some(), guided_step);
                    if let Some(row) = macro_action_settings_row(&rows, action_idx) {
                        crate::app::request_settings_list_row_visible(ui, viewport_id, row);
                    }
                }
                if sequence_only {
                    return;
                }
                let paste_blocked = self.macro_paste_blocked(n, memory_use, native);
                crate::ui_style::allocate_ui_at_rect(ui, actions_rect, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = action_gap;
                        let can_clear = !edited_actions.is_empty()
                            || !edited_name.trim().is_empty()
                            || !edited_description.trim().is_empty();
                        let can_undo = self.macro_undo_stack.iter().any(|entry| entry.slot == n);
                        for (label, tooltip, enabled, action) in [
                            (
                                "macro_editor.copy",
                                "macro_editor.copy_tooltip",
                                true,
                                MacroEditorCommand::Copy,
                            ),
                            (
                                "macro_editor.paste",
                                paste_blocked.unwrap_or("macro_editor.paste_tooltip"),
                                paste_blocked.is_none(),
                                MacroEditorCommand::Paste,
                            ),
                            (
                                "macro_editor.clear",
                                "macro_editor.clear_tooltip",
                                can_clear,
                                MacroEditorCommand::Clear,
                            ),
                            (
                                "macro_editor.undo",
                                "macro_editor.undo_tooltip",
                                can_undo,
                                MacroEditorCommand::Undo,
                            ),
                        ] {
                            let response = crate::ui_style::modern_button_with_font(
                                ui,
                                crate::i18n::tr_catalog(language, label),
                                action_size,
                                actions.font_size(),
                                enabled,
                            )
                            .on_disabled_hover_text(crate::i18n::tr_catalog(language, tooltip))
                            .on_hover_text(crate::i18n::tr_catalog(language, tooltip));
                            if response.clicked() && enabled {
                                command = Some(action);
                            }
                        }
                    });
                });
            },
        );
        let text_edit_undo =
            self.show_macro_text_editor(ui.ctx(), n, &mut edited_actions, &mut ascii_replaced);

        if let Some(idx) = remove_idx {
            if idx < edited_actions.len() {
                edited_actions.remove(idx);
                if self
                    .macro_step_destination()
                    .is_some_and(|(macro_idx, action_idx)| macro_idx == n && action_idx >= idx)
                {
                    self.cancel_picker_selection(false);
                }
            }
        }
        if let Some(idx) = move_up {
            if idx > 0 && idx < edited_actions.len() {
                edited_actions.swap(idx, idx - 1);
            }
        }
        if let Some(idx) = move_down {
            if idx + 1 < edited_actions.len() {
                edited_actions.swap(idx, idx + 1);
            }
        }

        if ascii_replaced > 0 {
            let previous = self.macro_text_ascii_replaced.map_or(0, |(_, count)| count);
            self.macro_text_ascii_replaced = Some((n, previous + ascii_replaced));
        }
        let actions_changed = edited_actions != original_actions;
        if actions_changed
            || edited_name != original_name
            || edited_description != original_description
        {
            let bytecode = if actions_changed {
                encode_macro_actions(&edited_actions)
            } else {
                original.bytecode
            };
            self.apply_macro_snapshot(
                n,
                MacroSnapshot {
                    bytecode,
                    actions: edited_actions,
                    name: edited_name,
                    description: edited_description,
                },
                actions_changed.then_some(text_edit_undo.unwrap_or(MacroUndoScope::Actions)),
            );
        }
        let replaced_slot = match command {
            Some(MacroEditorCommand::Copy) => {
                let mut snapshot = self.macro_snapshot(n);
                snapshot.actions = decode_macro_actions(&snapshot.bytecode);
                let source_lossless = self.portable_macro_supported(&snapshot)
                    && (!self.rynk_board
                        || native.is_some_and(|session| session.cached_macro_projects_losslessly(n)));
                self.macro_clipboard = Some(MacroClipboard {
                    snapshot,
                    same_editor: true,
                    source_lossless,
                });
                false
            }
            Some(MacroEditorCommand::Paste)
                if self.macro_paste_blocked(n, memory_use, native).is_none() =>
            {
                let snapshot = self
                    .macro_clipboard
                    .as_ref()
                    .expect("checked clipboard")
                    .snapshot
                    .clone();
                self.apply_macro_snapshot(n, snapshot, Some(MacroUndoScope::Slot));
                true
            }
            Some(MacroEditorCommand::Clear) => {
                self.apply_macro_snapshot(n, MacroSnapshot::default(), Some(MacroUndoScope::Slot));
                true
            }
            Some(MacroEditorCommand::Undo) => {
                if let Some(position) = self
                    .macro_undo_stack
                    .iter()
                    .rposition(|entry| entry.slot == n)
                {
                    let entry = self.macro_undo_stack.remove(position);
                    let mut snapshot = entry.snapshot;
                    if entry.scope.preserves_metadata() {
                        snapshot.name = self.macro_names[n].clone();
                        snapshot.description = self.macro_descriptions[n].clone();
                    }
                    self.apply_macro_snapshot(n, snapshot, None);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if replaced_slot {
            self.dismiss_macro_text_editor(ui.ctx());
            self.macro_text_ascii_replaced = None;
            if self.macro_step_destination().is_some() { self.cancel_picker_selection(false); }
        }
        if let Some(slot) = picked_slot {
            if self.macro_step_destination().is_some_and(|(slot, _)| slot == n) {
                self.cancel_picker_selection(false);
            }
            selected_macro = slot;
            self.macro_inline_selected = Some(slot);
        }

        selected_macro
    }

    pub(crate) fn dismiss_macro_text_editor(&mut self, ctx: &egui::Context) {
        if let Some(editor) = self.macro_text_editor.take() {
            ctx.memory_mut(|memory| memory.surrender_focus(editor.text_id()));
        }
    }

    fn show_macro_text_editor(
        &mut self,
        ctx: &egui::Context,
        slot: usize,
        actions: &mut [MacroAction],
        ascii_replaced: &mut usize,
    ) -> Option<MacroUndoScope> {
        let Some(mut editor) = self.macro_text_editor.take() else {
            return None;
        };
        let text_id = editor.text_id();
        if editor.slot != slot {
            ctx.memory_mut(|memory| memory.surrender_focus(text_id));
            return None;
        }
        let Some(MacroAction::Text(text)) = actions.get_mut(editor.action) else {
            ctx.memory_mut(|memory| memory.surrender_focus(text_id));
            return None;
        };
        let before_text = text.clone();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ctx);
        let size = metrics
            .size(520.0, 370.0)
            .min((ctx.content_rect().size() - metrics.size(32.0, 64.0)).max(egui::vec2(1.0, 1.0)));
        let width = (size.x - metrics.value(42.0)).max(1.0);
        let focus = std::mem::take(&mut editor.focus_pending);
        let language = self.language;
        let mut open = true;
        let mut done = false;
        crate::ui_style::centered_modal_window(
            ctx,
            crate::i18n::tr_catalog(language, "macro_editor.text_editor_title"),
            egui::Id::unique(("macro_text_editor", slot, editor.action)),
            &mut open,
            size,
        )
        .movable(false)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.label(
                RichText::new(crate::i18n::tr_catalog(language, "macro_editor.text"))
                    .size(metrics.value(13.0)),
            );
            ui.add_space(metrics.value(6.0));
            let response = crate::ui_style::modern_multiline_text_field_sized(
                ui,
                text_id,
                text,
                egui::vec2(width, (size.y - metrics.value(154.0)).max(1.0)),
                crate::i18n::tr_catalog(language, "macro_editor.type_text_here"),
                usize::MAX,
            );
            if focus {
                response.request_focus();
            }
            if response.changed() {
                if let Some((normalized, replaced)) = normalize_macro_text_typography(text) {
                    move_text_cursor_past_typography(ctx, response.id, text);
                    *text = normalized;
                    *ascii_replaced += replaced;
                }
                ctx.request_repaint();
            }
            ui.add_space(metrics.value(8.0));
            if let Some(warning) = macro_text_untypable_warning(language, text) {
                ui.add(
                    egui::Label::new(
                        RichText::new(warning)
                            .size(metrics.value(11.0))
                            .color(Color32::from_rgb(220, 92, 76)),
                    )
                    .wrap(),
                )
                .on_hover_text(crate::i18n::tr_catalog(
                    language,
                    "macro_editor.text_unicode_warning",
                ));
            }
            ui.add_space(metrics.value(14.0));
            ui.vertical_centered(|ui| {
                done = crate::ui_style::modern_button(
                    ui,
                    crate::i18n::tr_catalog(language, "text_expander.rule_editor_done"),
                    metrics.size(108.0, 32.0),
                    true,
                )
                .clicked();
            });
        });
        // Capture the session before Done/Escape/window-close drops the editor;
        // a last edit in that same frame belongs to the same undo transaction.
        let undo_scope = editor.undo_scope_for_text_change(&before_text, text);
        let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        if escape {
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        }
        if !open || done || escape {
            ctx.memory_mut(|memory| memory.surrender_focus(text_id));
        } else {
            self.macro_text_editor = Some(editor);
        }
        undo_scope
    }

    fn macro_snapshot(&self, n: usize) -> MacroSnapshot {
        MacroSnapshot {
            bytecode: self.macro_texts.get(n).cloned().unwrap_or_default(),
            actions: self.macro_actions.get(n).cloned().unwrap_or_default(),
            name: self.macro_names.get(n).cloned().unwrap_or_default(),
            description: self.macro_descriptions.get(n).cloned().unwrap_or_default(),
        }
    }

    /// Called only with the shared picker's admitted, codec-ready key.
    pub(super) fn append_macro_key_step(
        &mut self,
        slot: usize,
        at: usize,
        kind: MacroKeyPickKind,
        value: u16,
    ) {
        let mut next = self.macro_snapshot(slot);
        next.actions.push(match kind {
            MacroKeyPickKind::Tap => MacroAction::Tap(value),
            MacroKeyPickKind::Down => MacroAction::Down(value),
            MacroKeyPickKind::Up => MacroAction::Up(value),
        });
        next.bytecode = encode_macro_actions(&next.actions);
        self.apply_macro_snapshot(slot, next, Some(MacroUndoScope::Actions));
        self.macro_append_reveal = Some((slot, at));
    }

    fn apply_macro_snapshot(
        &mut self,
        n: usize,
        snapshot: MacroSnapshot,
        undo_scope: Option<MacroUndoScope>,
    ) {
        self.ensure_macro_meta_len(n);
        let previous = self.macro_snapshot(n);
        if previous == snapshot {
            return;
        }
        let bytecode_changed = previous.bytecode != snapshot.bytecode;
        let metadata_changed =
            previous.name != snapshot.name || previous.description != snapshot.description;
        if let Some(scope) = undo_scope {
            record_macro_undo(&mut self.macro_undo_stack, n, previous, &snapshot, scope);
        }
        self.macro_texts[n] = snapshot.bytecode;
        self.macro_actions[n] = snapshot.actions;
        self.macro_names[n] = snapshot.name;
        self.macro_descriptions[n] = snapshot.description;
        if bytecode_changed {
            self.mark_macros_dirty();
        }
        self.macro_metadata_dirty |= metadata_changed;
    }

    fn macro_paste_blocked(
        &self,
        n: usize,
        memory_use: Option<(usize, usize)>,
        native: Option<&crate::rynk::session::RynkSession>,
    ) -> Option<&'static str> {
        let Some(clipboard) = &self.macro_clipboard else {
            return Some("macro_editor.clipboard_empty");
        };
        let snapshot = &clipboard.snapshot;
        if n >= self.macro_count || n >= self.macro_texts.len() {
            return Some("macro_editor.paste_incompatible");
        }
        if !clipboard.same_editor {
            if !clipboard.source_lossless || !self.portable_macro_supported(snapshot) {
                return Some("macro_editor.paste_incompatible");
            }
            if self.rynk_board
                && !native
                    .is_some_and(|session| session.cached_macro_pool_is_portable(&self.macro_texts))
            {
                return Some("macro_editor.paste_native_pool_unavailable");
            }
            if memory_use.is_none() && self.macro_texts[n] != snapshot.bytecode {
                return Some("macro_editor.paste_memory_unknown");
            }
        }
        if let Some((_, capacity)) = memory_use {
            let mut projected = self.macro_texts.clone();
            projected[n] = snapshot.bytecode.clone();
            if macro_storage_used(&projected, self.macro_count, self.rynk_board) > capacity {
                return Some("macro_editor.paste_memory_full");
            }
        }
        None
    }

    fn portable_macro_supported(&self, snapshot: &MacroSnapshot) -> bool {
        // Do not reinterpret source-local layers or QMK descriptor slots on
        // another keyboard, or copy opaque bytes from the old editor.
        let qmk_slots = self.action_capabilities().uses_qmk_ruen_macro_slots();
        if snapshot.bytecode.contains(&0)
            || snapshot.actions.iter().any(|action| match action {
                MacroAction::Text(text) => !text
                    .bytes()
                    .all(|b| matches!(b, b' '..=b'~' | b'\n' | b'\t')),
                MacroAction::Tap(code) | MacroAction::Down(code) | MacroAction::Up(code) => {
                    crate::action_support::macro_keycode_has_layer_index(*code)
                        || (qmk_slots && (0x7E00..=0x7EFF).contains(code))
                }
                MacroAction::Raw(_) => true,
                MacroAction::Delay(_) => false,
            })
            || encode_macro_actions(&snapshot.actions) != snapshot.bytecode
        {
            return false;
        }
        crate::app::action_admission::check_macro_action_assignments(self, &snapshot.bytecode, None)
            .is_ok()
            && (!self.rynk_board || crate::rynk::macros::vial_macro_ops(&snapshot.bytecode).1.is_empty())
    }

    pub(crate) fn reset_macro_editor(&mut self) {
        self.macro_text_editor = None;
        self.macro_append_reveal = None;
        if let Some(clipboard) = &mut self.macro_clipboard {
            clipboard.same_editor = false;
        }
        self.macro_undo_stack.clear();
        if self.macro_step_destination().is_some() { self.cancel_picker_selection(false); }
    }

    fn macro_has_content(&self, n: usize) -> bool {
        self.macro_actions
            .get(n)
            .map(|a| !a.is_empty())
            .unwrap_or(false)
            || self
                .macro_texts
                .get(n)
                .map(|s| !s.is_empty())
                .unwrap_or(false)
    }

    fn ensure_macro_meta_len(&mut self, n: usize) {
        while self.macro_texts.len() <= n {
            self.macro_texts.push(Vec::new());
        }
        while self.macro_names.len() <= n {
            self.macro_names.push(String::new());
        }
        while self.macro_descriptions.len() <= n {
            self.macro_descriptions.push(String::new());
        }
        while self.macro_actions.len() <= n {
            self.macro_actions.push(vec![]);
        }
    }

    pub(super) fn macro_display_name(&self, n: usize) -> String {
        match self.macro_names.get(n) {
            Some(name) if !name.trim().is_empty() => name.clone(),
            _ => format!("M{}", n),
        }
    }

    pub(super) fn macro_description(&self, n: usize) -> Option<String> {
        crate::action_description::nonblank(self.macro_descriptions.get(n)?).map(str::to_owned)
    }

    pub(super) fn encode_macro(&mut self, n: usize) -> bool {
        while self.macro_texts.len() <= n {
            self.macro_texts.push(Vec::new());
        }
        while self.macro_actions.len() <= n {
            self.macro_actions.push(vec![]);
        }
        let encoded = encode_macro_actions(&self.macro_actions[n]);
        let changed = self.macro_texts[n] != encoded;
        if changed {
            self.macro_texts[n] = encoded;
        }
        changed
    }

    pub(super) fn show_vial_macros(&mut self, ui: &mut egui::Ui) {
        if self.macro_count == 0 {
            self.macro_inline_selected = None;
            ui.label(
                RichText::new(crate::i18n::tr_catalog(
                    self.language,
                    "macro_editor.no_macro_slots_available_on_this_keyboard",
                ))
                .size(16.0)
                .color(Color32::from_gray(140)),
            );
            return;
        }

        let Some(selected) = self.macro_inline_selected else {
            ui.label(
                RichText::new(crate::i18n::tr_catalog(
                    self.language,
                    "macro_editor.picker_intro",
                ))
                .size(11.0)
                .color(Color32::from_gray(150)),
            );
            ui.add_space(4.0);
            if picker_button(
                ui,
                crate::i18n::tr_catalog(self.language, "macro_editor.picker_item"),
                Self::picker_key_size(ui.ctx()),
                true,
                false,
            )
            .clicked()
            {
                self.macro_inline_selected = Some(0);
            }
            return;
        };

        ui.label(
            RichText::new(crate::i18n::tr_catalog(
                self.language,
                "macro_editor.choose_macro",
            ))
            .size(11.0)
            .color(Color32::from_gray(150)),
        );
        ui.add_space(4.0);
        if let Some(picked) = self.show_macro_slot_grid(ui, Some(selected), "macro_grid_picker") {
            self.assign_macro_slot(picked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_session_snapshot(text: &str) -> MacroSnapshot {
        let actions = vec![MacroAction::Text(text.to_owned())];
        MacroSnapshot {
            bytecode: encode_macro_actions(&actions),
            actions,
            name: "name".into(),
            description: "description".into(),
        }
    }

    #[test]
    fn text_session_undo_groups_typing_and_reopen_starts_a_new_step() {
        let editor = MacroTextEditor::new(0, 0);
        let mut history = Vec::new();
        let mut previous = text_session_snapshot("");
        for text in ["h", "he", "hel", "hell", "hello"] {
            let next = text_session_snapshot(text);
            let MacroAction::Text(before) = &previous.actions[0] else {
                panic!()
            };
            record_macro_undo(
                &mut history,
                0,
                previous.clone(),
                &next,
                editor.undo_scope_for_text_change(before, text).unwrap(),
            );
            previous = next;
        }
        assert_eq!(
            history.len(),
            1,
            "typing in one open editor is one undo step"
        );
        assert_eq!(
            history[0].snapshot.actions,
            text_session_snapshot("").actions
        );
        // A final edit and closing can happen in the same frame. The scope must
        // outlive the editor and remain part of that same history transaction.
        let final_scope = editor
            .undo_scope_for_text_change("hello", "hello!")
            .unwrap();
        drop(editor);
        let next = text_session_snapshot("hello!");
        record_macro_undo(&mut history, 0, previous, &next, final_scope);
        assert_eq!(history.len(), 1);
        let reopened = MacroTextEditor::new(0, 0);
        let edited = text_session_snapshot("second edit");
        record_macro_undo(
            &mut history,
            0,
            next.clone(),
            &edited,
            reopened
                .undo_scope_for_text_change("hello!", "second edit")
                .unwrap(),
        );
        assert_eq!(
            history.len(),
            2,
            "reopening the same Text starts a separate undo step"
        );
        assert_eq!(history.pop().unwrap().snapshot.actions, next.actions);
        assert_eq!(
            history.pop().unwrap().snapshot.actions,
            text_session_snapshot("").actions
        );
    }

    #[test]
    fn text_session_undo_ignores_noop_and_drops_a_reverted_session() {
        let older = MacroTextEditor::new(0, 0);
        let editor = MacroTextEditor::new(0, 0);
        let a = text_session_snapshot("A");
        let b = text_session_snapshot("B");
        let c = text_session_snapshot("C");
        let mut history = Vec::new();
        record_macro_undo(
            &mut history,
            0,
            text_session_snapshot("older"),
            &a,
            older.undo_scope_for_text_change("older", "A").unwrap(),
        );
        assert!(editor.undo_scope_for_text_change("A", "A").is_none());
        record_macro_undo(
            &mut history,
            0,
            a.clone(),
            &b,
            editor.undo_scope_for_text_change("A", "B").unwrap(),
        );
        record_macro_undo(
            &mut history,
            0,
            b,
            &a,
            editor.undo_scope_for_text_change("B", "A").unwrap(),
        );
        assert_eq!(
            history.len(),
            1,
            "returning to the session's original text is not an undo step"
        );
        record_macro_undo(
            &mut history,
            0,
            a.clone(),
            &c,
            editor.undo_scope_for_text_change("A", "C").unwrap(),
        );
        assert_eq!(
            history.len(),
            2,
            "further typing must not merge into an older session after a local undo"
        );
        assert_eq!(history[1].snapshot.actions, a.actions);
    }

    #[test]
    fn text_session_undo_keeps_add_remove_other_slots_and_history_limit_separate() {
        let mut history = Vec::new();
        let empty = MacroSnapshot::default();
        let created = text_session_snapshot("");
        record_macro_undo(
            &mut history,
            0,
            empty.clone(),
            &created,
            MacroUndoScope::Actions,
        );
        let editor = MacroTextEditor::new(0, 0);
        let mut previous = created.clone();
        for i in 1..=80 {
            let text = "a".repeat(i);
            let next = text_session_snapshot(&text);
            let MacroAction::Text(before) = &previous.actions[0] else {
                panic!()
            };
            record_macro_undo(
                &mut history,
                0,
                previous.clone(),
                &next,
                editor.undo_scope_for_text_change(before, &text).unwrap(),
            );
            previous = next;
        }
        assert_eq!(
            history.len(),
            2,
            "typing must retain the independent add step and not evict older undo history"
        );
        assert_eq!(history[0].snapshot.actions, empty.actions);
        assert_eq!(history[1].snapshot.actions, created.actions);
        record_macro_undo(
            &mut history,
            0,
            previous.clone(),
            &empty,
            MacroUndoScope::Actions,
        );
        assert_eq!(history.len(), 3, "removing the action is its own step");
        record_macro_undo(
            &mut history,
            1,
            empty.clone(),
            &created,
            MacroUndoScope::Slot,
        );
        assert_eq!(history.len(), 4);
        assert_eq!(history.last().unwrap().slot, 1);
        for _ in 0..80 {
            record_macro_undo(
                &mut history,
                1,
                empty.clone(),
                &created,
                MacroUndoScope::Actions,
            );
        }
        assert_eq!(
            history.len(),
            64,
            "the existing bounded history policy stays intact"
        );
    }

    #[test]
    fn text_session_undo_preserves_metadata_but_whole_slot_undo_does_not() {
        let editor = MacroTextEditor::new(0, 0);
        assert!(
            editor
                .undo_scope_for_text_change("before", "after")
                .unwrap()
                .preserves_metadata()
        );
        assert!(MacroUndoScope::Actions.preserves_metadata());
        assert!(!MacroUndoScope::Slot.preserves_metadata());
    }


    #[test]
    fn macro_tap_hold_slots_are_selectable_from_shared_search() {
        use rmk_types::action::{Action, KeyAction};
        use rmk_types::modifier::ModifierCombination;
        for (base, hold) in [
            (0x3100, Action::Modifier(ModifierCombination::RCTRL)),
            (0x4300, Action::LayerOn(3)),
        ] {
            let ctx = egui::Context::default();
            let mut picker = KeycodePicker {
                supports_rmk_native_key_actions: true,
                supports_macro: true,
                macro_count: 8,
                layer_count: 4,
                ..Default::default()
            };
            picker.open_full_key_picker(KeycodeTab::Basic);
            picker.set_native_endpoint_permission(true);
            assert!(picker.begin_picker_phase(PickerPhase::TapKey { base, original: None }));
            click_shared_picker_search_action(
                &mut picker, &ctx, "M5", PickerAction::Assign(0x7705u16.into()),
            );
            assert_eq!(picker.result, Some(
                KeyAction::TapHold(Action::TriggerMacro(5), hold, Default::default()).into()
            ));
            assert!(!picker.is_open());
            assert!(picker.tap_key_base().is_none());
            assert!(!picker.macros_dirty);
        }
    }

    #[test]
    fn tap_dance_hold_macros_are_selectable_from_shared_search() {
        for field in [1, 3] {
            let ctx = egui::Context::default();
            let original = TapDanceEntry::default();
            let mut picker = KeycodePicker {
                supports_rmk_native_key_actions: true,
                supports_rmk_native_tap_dance_actions: true,
                supports_tap_dance: true,
                tap_dance_entries: vec![original.clone()],
                supports_macro: true,
                macro_count: 1,
                ..Default::default()
            };
            picker.open_tap_dance_field_picker(0, field);
            click_shared_picker_search_action(
                &mut picker, &ctx, "M0", PickerAction::Assign(0x7700u16.into()),
            );
            let entry = &picker.tap_dance_entries[0];
            assert_eq!(if field == 1 { entry.on_hold } else { entry.on_tap_hold }, 0x7700u16.into());
            assert_eq!(entry.on_tap, original.on_tap);
            assert_eq!(entry.on_double_tap, original.on_double_tap);
            assert_eq!(if field == 1 { entry.on_tap_hold } else { entry.on_hold },
                if field == 1 { original.on_tap_hold } else { original.on_hold });
            assert!(picker.tap_dance_dirty);
            assert_eq!(picker.tap_dance_undo_stack.len(), 1);
            assert!(picker.tap_dance_destination().is_none());
            assert!(picker.result.is_none());
            assert!(!picker.macros_dirty);
        }
    }

    #[test]
    fn native_universal_macro_choices_select_and_round_trip_from_shared_search() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(4), true);
        picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
        picker.supports_universal_macros = true;
        picker.supports_universal_symbols = true;
        picker.supports_universal_russian_letters = true;
        picker.supports_extended_russian_letters = false;
        click_shared_picker_search_action(
            &mut picker, &ctx, "Universal EN", PickerAction::Assign(0x7E82u16.into()),
        );
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x7E82)]);
        assert_eq!(picker.macro_texts[0], [1, 5, 0x82, 0x7E]);
        assert_eq!(decode_macro_actions(&picker.macro_texts[0]), picker.macro_actions[0]);
        assert!(picker.macros_dirty);
        assert!(picker.macro_step_destination().is_none());
        assert!(picker.result.is_none());
    }

    #[test]
    fn universal_macro_actions_are_only_offered_as_taps() {
        for action in [MacroAction::Down(4), MacroAction::Up(4)] {
            let ctx = egui::Context::default();
            let mut picker = shared_macro_picker(action.clone(), true);
            picker.action_firmware = crate::action_support::FirmwareFamily::Rmk;
            picker.supports_universal_macros = true;
            picker.supports_universal_symbols = true;
            let before = picker.macro_snapshot(0);
            let alias = PickerAction::Assign(0x7E82u16.into());
            assert!(!shared_picker_search(&mut picker, "Universal EN").iter().any(|row| row.action == alias));
            assert!(picker.tab_rows(KeycodeTab::UniversalSymbols).is_empty());
            let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
            assert!(!picker.assign_picker_binding(crate::universal_symbols::binding(0x82)));
            assert!(!picker.assign_picker_binding(0x7E82u16.into()));
            assert_eq!(picker.macro_snapshot(0), before);
            assert_eq!(picker.macro_actions[0], [action]);
            assert_eq!(picker.macro_step_destination(), Some((0, 0)));
            assert!(!picker.macros_dirty);
            assert!(picker.macro_undo_stack.is_empty());
            assert!(picker.result.is_none());
        }
    }

    #[test]
    fn native_universal_macro_choices_require_firmware_capability() {
        let mut picker = KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Rmk,
            supports_universal_symbols: true,
            supports_macro: true,
            supports_macro_ext_keycodes: true,
            macro_count: 1,
            macro_actions: vec![vec![MacroAction::Tap(4)]],
            ..Default::default()
        };
        picker.open_macro_step_picker(0, 0);
        assert!(!picker.picker_value_supported(0x7E82));
        assert!(!picker.assign_picker_binding(0x7E82.into()));
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(4)]);
        picker.supports_universal_macros = true;
        assert!(picker.picker_value_supported(0x7E82));
        assert!(!picker.picker_value_supported(0x7EB0));
        assert!(!picker.assign_picker_binding(0x7EB0.into()));
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(4)]);
        picker.supports_macro_ext_keycodes = false;
        assert!(!picker.picker_value_supported(0x7E82));
    }

    #[test]
    fn numero_is_not_a_supported_macro_choice_even_with_keymap_capability() {
        for numero in [false, true] {
            let mut picker = KeycodePicker {
                action_firmware: crate::action_support::FirmwareFamily::Rmk,
                supports_universal_numero: numero,
                supports_universal_macros: true,
                supports_universal_symbols: true,
                supports_universal_russian_letters: true,
                supports_extended_russian_letters: false,
                supports_macro: true,
                supports_macro_ext_keycodes: true,
                macro_count: 1,
                macro_actions: vec![vec![MacroAction::Tap(4)]],
                ..Default::default()
            };
            picker.open_macro_step_picker(0, 0);
            assert!(!picker.picker_value_supported(0x7EB4));
            for supported in [0x7E82, 0x7E90, 0x7EB3] {
                assert!(picker.picker_value_supported(supported));
            }
        }
    }

    #[test]
    fn numero_macro_assignment_is_rejected_without_changing_existing_bytes() {
        for numero in [false, true] {
            for action in [
                MacroAction::Tap(4),
                MacroAction::Down(4),
                MacroAction::Up(4),
            ] {
                let mut picker = KeycodePicker {
            session: Some(PickerSession { destination: PickerDestination::MacroStep { slot: 0, action: 0 }, phase: PickerPhase::Action, suspended: None }),
                    supports_universal_numero: numero,
                    supports_universal_macros: true,
                    supports_universal_symbols: true,
                    supports_universal_russian_letters: true,
                    supports_extended_russian_letters: false,
                    macro_actions: vec![vec![action.clone()]],
                    ..Default::default()
                };
                picker.encode_macro(0);
                let bytes = picker.macro_texts.clone();
                picker.assign_picker_binding((0x7EB4).into());
                assert_eq!(picker.macro_actions[0], [action]);
                assert_eq!(picker.macro_texts, bytes);
                assert_eq!(picker.macro_step_destination(), Some((0, 0)));
                assert!(!picker.macros_dirty);
            }
        }
    }

    // Positive firmware/slot/codec evidence is explicit; production defaults stay conservative.
    fn shared_macro_picker(action: MacroAction, extended: bool) -> KeycodePicker {
        let mut picker = KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Qmk,
            language: crate::i18n::Language::English,
            supports_macro: true,
            macro_count: 1,
            supports_macro_ext_keycodes: extended,
            layer_count: 2,
            macro_texts: vec![encode_macro_actions(&[action.clone()])],
            macro_actions: vec![vec![action]],
            ..Default::default()
        };
        picker.open_macro_step_picker(0, 0);
        picker
    }

    fn shared_picker_search(picker: &mut KeycodePicker, query: &str) -> Vec<PickerRow> {
        picker.search.query = query.into();
        picker.refresh_vial_search_results();
        picker.search.results().to_vec()
    }

    fn click_shared_picker_label(picker: &mut KeycodePicker, ctx: &egui::Context, label: &str) {
        let _ = macro_picker_frame(picker, ctx, vec![]);
        let _ = macro_picker_frame(picker, ctx, vec![]);
        let output = macro_picker_frame(picker, ctx, vec![]);
        let pos = macro_picker_button_position(&output, label)
            .unwrap_or_else(|| panic!("missing shared picker button {label:?}"));
        macro_picker_click(picker, ctx, pos);
    }

    fn click_shared_picker_search_action(
        picker: &mut KeycodePicker,
        ctx: &egui::Context,
        query: &str,
        action: PickerAction,
    ) {
        let row = shared_picker_search(picker, query).into_iter()
            .find(|row| row.action == action)
            .unwrap_or_else(|| panic!("missing shared search action {action:?} for {query:?}"));
        assert_eq!(picker.picker_action_in_context(row.action), Some(row.action));
        // Locate the actual keycap, not the identical painted search query.
        click_shared_picker_label(picker, ctx, &row.accessible_name());
    }

    fn macro_picker_frame(
        picker: &mut KeycodePicker,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.enable_accesskit();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_100.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        crate::app::discard_texture_deltas(ctx.run_ui(input, |_ui| {
            picker.show(
                ctx,
                DeferredPickerDataState::Ready,
                DeferredPickerDataState::Ready,
            );
        }))
    }

    fn macro_picker_button_position(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        output.platform_output.accesskit_update.as_ref()?.nodes.iter().find_map(|(_, node)| {
            if !matches!(node.role(), egui::accesskit::Role::Button | egui::accesskit::Role::Tab)
                || node.label() != Some(label)
            {
                return None;
            }
            let bounds = node.bounds()?;
            Some(egui::pos2(((bounds.x0 + bounds.x1) * 0.5) as f32, ((bounds.y0 + bounds.y1) * 0.5) as f32))
        })
    }

    fn macro_picker_shape_text_position(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .find_map(|shape| macro_picker_shape_text_position(shape, label)),
            _ => None,
        }
    }

    fn macro_picker_text_position(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        output.shapes.iter().find_map(|shape| {
            macro_picker_shape_text_position(&shape.shape, label)
                .filter(|pos| shape.clip_rect.contains(*pos))
        })
    }

    fn macro_picker_click(picker: &mut KeycodePicker, ctx: &egui::Context, pos: egui::Pos2) {
        macro_picker_click_button(picker, ctx, pos, egui::PointerButton::Primary);
    }

    fn macro_picker_click_button(
        picker: &mut KeycodePicker,
        ctx: &egui::Context,
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) {
        for pressed in [true, false] {
            let _ = macro_picker_frame(
                picker,
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }

    #[test]
    fn macro_profile_switch_selects_layer_and_denies_bluetooth_in_shared_picker() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(4), true);
        picker.macro_actions[0] = vec![MacroAction::Tap(4); 3];
        picker.encode_macro(0);
        picker.custom_keycodes = vec![
            ("BT0".into(), "BT0".into(), "Bluetooth Profile 0".into(), 0x7E00),
            ("BT1".into(), "BT1".into(), "Bluetooth Profile 1".into(), 0x7E01),
        ];
        click_shared_picker_search_action(&mut picker, &ctx, "DF", PickerAction::PickLayer(0x5240));
        assert_eq!(picker.picker_phase(), Some(PickerPhase::Layer { base: 0x5240 }));
        click_shared_picker_label(&mut picker, &ctx, "Layer 1");
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x5241), MacroAction::Tap(4), MacroAction::Tap(4)]);
        assert_eq!(picker.macro_texts[0], [1, 5, 0x41, 0x52, 1, 1, 4, 1, 1, 4]);
        assert_eq!(decode_macro_actions(&picker.macro_texts[0]), picker.macro_actions[0]);
        assert!(picker.macros_dirty);
        assert!(picker.macro_step_destination().is_none());
        picker.macros_dirty = false;
        for (idx, query, value) in [(1, "BT0", 0x7E00u16), (2, "BT1", 0x7E01)] {
            picker.open_macro_step_picker(0, idx);
            let before = picker.macro_snapshot(0);
            assert!(picker.binding_support(value.into(), BindingTarget::Key).is_supported());
            assert!(!picker.binding_support(value.into(), BindingTarget::Macro).is_supported());
            assert!(shared_picker_search(&mut picker, query).is_empty());
            assert!(picker.tab_rows(KeycodeTab::Bluetooth).is_empty());
            assert!(!picker.assign_picker_binding(value.into()));
            assert_eq!(picker.macro_snapshot(0), before);
            assert_eq!(picker.macro_step_destination(), Some((0, idx)));
            assert!(!picker.macros_dirty);
            assert!(picker.result.is_none());
            picker.cancel_picker_selection(false);
        }
    }

    #[test]
    fn macro_shared_catalog_choices_follow_capabilities_and_action_kind() {
        for supported in [true, false] {
            for pending_mod in [None, Some(0x0F00)] {
                for action in [MacroAction::Tap(4), MacroAction::Down(4), MacroAction::Up(4)] {
                    let tap = matches!(action, MacroAction::Tap(_));
                    let mut picker = shared_macro_picker(action, supported);
                    picker.custom_keycodes = vec![
                        ("BT1".into(), "BT1".into(), "Bluetooth Profile 1".into(), 0x7E01),
                        ("Layout EN".into(), "Layout EN".into(), "Layout EN".into(), 0x7E02),
                    ];
                    if let Some(base) = pending_mod {
                        assert!(picker.begin_picker_phase(PickerPhase::ModifierKey { base }));
                    }
                    let before = picker.macro_snapshot(0);
                    let visible = supported && pending_mod.is_none();
                    let rows = picker.search_rows();
                    for (candidate, expected) in [
                        (PickerAction::PickLayer(0x5240), visible && tap),
                        (PickerAction::PickLayer(0x5220), visible && !tap),
                        (PickerAction::Assign(0x7E01u16.into()), false),
                        (PickerAction::Assign(0x7E02u16.into()), false),
                    ] {
                        assert_eq!(rows.iter().any(|row| row.action == candidate), expected,
                            "{candidate:?}, extended={supported}, pending={pending_mod:?}, tap={tap}");
                        assert_eq!(picker.picker_action_in_context(candidate).is_some(), expected);
                    }
                    for value in [0x7E01u16, 0x7E02] {
                        assert!(!picker.assign_picker_binding(value.into()));
                    }
                    assert_eq!(picker.macro_snapshot(0), before);
                    assert!(!picker.macros_dirty);
                    assert!(picker.macro_undo_stack.is_empty());
                    assert!(picker.result.is_none());
                }
            }
        }
    }

    #[test]
    fn shared_macro_lm_builder_writes_down_and_up_without_admitting_tap() {
        use crate::action_support::FirmwareFamily;

        for firmware in [FirmwareFamily::Qmk, FirmwareFamily::Rmk, FirmwareFamily::Rynk] {
            for (original, opcode) in [
                (MacroAction::Tap(4), 5),
                (MacroAction::Down(4), 6),
                (MacroAction::Up(4), 7),
            ] {
                let mut picker = shared_macro_picker(original, true);
                picker.action_firmware = firmware;
                picker.rynk_board = firmware == FirmwareFamily::Rynk;
                let before = picker.macro_snapshot(0);
                let base = 0x5003;
                let choice = PickerAction::PickLayer(base);
                let expected = opcode != 5;
                assert_eq!(picker.picker_action_in_context(choice).is_some(), expected);
                assert_eq!(
                    picker.tab_rows(KeycodeTab::Modifiers).iter().any(|row| row.action == choice),
                    expected,
                );
                assert_eq!(picker.macro_snapshot(0), before);
                if expected {
                    picker.perform_picker_action(choice);
                    assert_eq!(picker.picker_phase(), Some(PickerPhase::Layer { base }));
                    assert!(!picker.assign_picker_binding(0x5043u16.into())); // only layers 0 and 1
                    assert!(picker.assign_picker_binding(0x5023u16.into()));
                    assert_eq!(picker.macro_texts[0], [1, opcode, 0x23, 0x50]);
                    assert!(!picker.portable_macro_supported(&picker.macro_snapshot(0)));
                } else {
                    assert!(!picker.assign_picker_binding(0x5023u16.into()));
                    assert_eq!(picker.macro_snapshot(0), before);
                    assert!(!picker.macros_dirty);
                }
            }
        }
    }

    #[test]
    fn firmware_custom_macro_keys_are_denied_but_existing_bytes_round_trip() {
        for (action, opcode) in [
            (MacroAction::Tap(4), 5), (MacroAction::Down(4), 6), (MacroAction::Up(4), 7),
        ] {
            for (label, value) in [("Layout EN", 0x7E00u16), ("Universal !", 0x7E02)] {
                let mut picker = shared_macro_picker(action.clone(), true);
                picker.custom_keycodes = vec![(label.into(), label.into(), label.into(), value)];
                let before = picker.macro_snapshot(0);
                assert!(picker.binding_support(value.into(), BindingTarget::Key).is_supported());
                assert!(!picker.binding_support(value.into(), picker.picker_assignment_target()).is_supported());
                assert!(!picker.search_rows().iter().any(|row| row.action == PickerAction::Assign(value.into())));
                assert!(shared_picker_search(&mut picker, label).is_empty());
                assert!(!picker.assign_picker_binding(value.into()));
                assert_eq!(picker.macro_snapshot(0), before);
                assert_eq!(picker.macro_step_destination(), Some((0, 0)));
                assert!(!picker.macros_dirty);
                assert!(picker.macro_undo_stack.is_empty());
                assert!(picker.result.is_none());
                // Recognition/backup of historical bytes is not new-assignment permission.
                let historical = match action {
                    MacroAction::Tap(_) => MacroAction::Tap(value),
                    MacroAction::Down(_) => MacroAction::Down(value),
                    MacroAction::Up(_) => MacroAction::Up(value),
                    _ => unreachable!(),
                };
                let bytes = encode_macro_actions(&[historical.clone()]);
                assert_eq!(bytes, if value & 0xFF == 0 {
                    vec![1, opcode, (value >> 8) as u8, 0xFF]
                } else {
                    vec![1, opcode, value as u8, (value >> 8) as u8]
                });
                assert_eq!(decode_macro_actions(&bytes), [historical]);
            }
        }
    }

    #[test]
    fn firmware_macro_keys_remain_hidden_without_extended_macro_support() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(4), false);
        picker.custom_keycodes = vec![("Layout EN".into(), "Layout EN".into(), "Layout EN".into(), 0x7E00)];
        let before = picker.macro_snapshot(0);
        assert!(shared_picker_search(&mut picker, "Layout EN").is_empty());
        assert!(!picker.picker_value_supported(0x7E00));
        assert!(!picker.assign_picker_binding(0x7E00u16.into()));
        let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
        let output = macro_picker_frame(&mut picker, &ctx, vec![]);
        assert!(macro_picker_button_position(&output, "Layout EN").is_none());
        assert_eq!(picker.macro_snapshot(0), before);
        assert!(!picker.macros_dirty);
        assert!(picker.macro_undo_stack.is_empty());
        assert!(picker.result.is_none());
    }



    #[test]
    fn macro_shared_categories_and_search_are_read_only() {
        for language in [crate::i18n::Language::English, crate::i18n::Language::Russian] {
            let ctx = egui::Context::default();
            let mut picker = shared_macro_picker(MacroAction::Tap(4), true);
            picker.language = language;
            let before = picker.macro_snapshot(0);
            click_shared_picker_label(&mut picker, &ctx, picker_tab_label(language, KeycodeTab::Modifiers));
            assert_eq!(picker.selected_tab, KeycodeTab::Modifiers);
            assert_eq!(picker.picker_phase(), Some(PickerPhase::Action));
            let chord = PickerAction::PickModKey(0x0F00);
            assert!(picker.tab_rows(KeycodeTab::Modifiers).iter().any(|row| row.action == chord));
            assert!(shared_picker_search(&mut picker, &picker_mod_key_label(0x0F00)).iter().any(|row| row.action == chord));
            let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
            let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
            for value in [0u16, 1] {
                assert!(!picker.search_rows().iter().any(|row| row.action == PickerAction::Assign(value.into())));
                assert!(!picker.assign_picker_binding(value.into()));
            }
            assert_eq!(picker.macro_snapshot(0), before);
            assert_eq!(picker.macro_step_destination(), Some((0, 0)));
            assert!(picker.modifier_key_base().is_none());
            assert!(!picker.macros_dirty);
            assert!(picker.macro_undo_stack.is_empty());
            assert!(picker.result.is_none());
        }
    }

    #[test]
    fn macro_shared_builder_click_and_physical_f16_encode_each_action_kind() {
        for (action, expected, opcode) in [
            (MacroAction::Tap(4), MacroAction::Tap(0x0F6B), 5),
            (MacroAction::Down(4), MacroAction::Down(0x0F6B), 6),
            (MacroAction::Up(4), MacroAction::Up(0x0F6B), 7),
        ] {
            let ctx = egui::Context::default();
            let mut picker = shared_macro_picker(action, true);
            click_shared_picker_search_action(&mut picker, &ctx, &picker_mod_key_label(0x0F00), PickerAction::PickModKey(0x0F00));
            assert_eq!(picker.modifier_key_base(), Some(0x0F00));
            assert!(picker.search.query.is_empty());
            assert!(!picker.macros_dirty);
            // F13-F24 are intentionally absent from the shared visible catalog;
            // physical input still exercises the supported extended-key codec.
            assert!(picker.picker_value_supported(0x006B));
            let _ = macro_picker_frame(&mut picker, &ctx, vec![egui::Event::Key {
                key: Key::F16, physical_key: Some(Key::F16), pressed: true,
                repeat: false, modifiers: egui::Modifiers::NONE,
            }]);
            assert_eq!(picker.macro_actions[0], [expected.clone()]);
            assert_eq!(picker.macro_texts[0], [1, opcode, 0x6B, 0x0F]);
            assert_eq!(decode_macro_actions(&picker.macro_texts[0]), [expected]);
            assert!(picker.macros_dirty);
            assert!(picker.result.is_none());
            assert!(picker.macro_step_destination().is_none());
            assert!(picker.modifier_key_base().is_none());
        }
    }

    #[test]
    fn macro_modifier_picker_escape_cancels_modifier_then_picker_without_changes() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            session: Some(PickerSession { destination: PickerDestination::MacroStep { slot: 0, action: 0 }, phase: PickerPhase::ModifierKey { base: 0x0F00 }, suspended: None }),
            macro_actions: vec![vec![MacroAction::Tap(0x04)]],
            ..Default::default()
        };
        let escape = |pressed| egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(true)]);
        assert!(picker.modifier_key_base().is_none());
        assert_eq!(picker.macro_step_destination(), Some((0, 0)));
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(false)]);
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(true)]);
        assert!(picker.macro_step_destination().is_none());
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x04)]);
        assert!(!picker.macros_dirty);
        assert!(picker.result.is_none());
    }

    #[test]
    fn macro_modifier_picker_physical_key_rejects_nested_modifiers_and_accepts_first_base() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(0x04), true);
        assert!(picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0F00 }));
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let _ = macro_picker_frame(&mut picker, &ctx, vec![key(Key::A, egui::Modifiers::CTRL)]);
        assert_eq!(picker.modifier_key_base(), Some(0x0F00));
        assert_eq!(picker.macro_step_destination(), Some((0, 0)));
        assert_eq!(picker.macro_texts[0], [1, 1, 0x04]);
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x04)]);
        assert!(!picker.macros_dirty);

        let _ = macro_picker_frame(
            &mut picker,
            &ctx,
            vec![
                key(Key::F16, egui::Modifiers::NONE),
                key(Key::B, egui::Modifiers::NONE),
            ],
        );
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x0F6B)]);
        assert_eq!(picker.macro_texts[0], [1, 5, 0x6B, 0x0F]);
        assert!(picker.macro_step_destination().is_none());
        assert!(picker.modifier_key_base().is_none());
        assert!(picker.macros_dirty);
        assert!(picker.result.is_none());
    }

    #[test]
    fn macro_modifier_picker_secondary_click_selects_right_modifier() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(0x04), true);
        let row = shared_picker_search(&mut picker, &picker_mod_key_label(0x0100))
            .into_iter()
            .find(|row| row.action == PickerAction::PickModKey(0x0100))
            .expect("Ctrl+Key constructor in shared search");
        assert_eq!(row.secondary, Some(PickerAction::PickModKey(0x1100)));
        let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
        let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
        let output = macro_picker_frame(&mut picker, &ctx, vec![]);
        let pos = macro_picker_button_position(&output, &row.accessible_name())
            .expect("Ctrl+Key on screen");
        macro_picker_click_button(&mut picker, &ctx, pos, egui::PointerButton::Secondary);
        assert_eq!(picker.modifier_key_base(), Some(0x1100));
        let _ = macro_picker_frame(
            &mut picker,
            &ctx,
            vec![egui::Event::Key {
                key: Key::A,
                physical_key: Some(Key::A),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x1104)]);
        assert_eq!(picker.macro_texts[0], [1, 5, 0x04, 0x11]);
        assert!(picker.macros_dirty);
        assert!(picker.macro_step_destination().is_none());
        assert!(picker.modifier_key_base().is_none());
        assert!(picker.result.is_none());
    }

    #[test]
    fn macro_modifier_picker_escape_keeps_child_open_and_preserves_suspended_parent() {
        let ctx = egui::Context::default();
        let mut picker = shared_macro_picker(MacroAction::Tap(0x04), true);
        picker.open_full_key_picker(KeycodeTab::Macro);
        picker.open_macro_step_picker(0, 0);
        assert!(picker.begin_picker_phase(PickerPhase::ModifierKey { base: 0x0F00 }));
        let _ = macro_picker_frame(&mut picker, &ctx, vec![]);
        let escape = |pressed| egui::Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(true)]);
        assert!(picker.modifier_key_base().is_none());
        assert_eq!(picker.macro_step_destination(), Some((0, 0)));
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(false)]);
        let _ = macro_picker_frame(&mut picker, &ctx, vec![escape(true)]);
        assert!(picker.is_open());
        assert_eq!(picker.selected_tab, KeycodeTab::Macro);
        assert!(picker.macro_step_destination().is_none());
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x04)]);
        assert_eq!(picker.macro_texts[0], [1, 1, 0x04]);
        assert!(!picker.macros_dirty);
        assert!(picker.macro_undo_stack.is_empty());
        assert!(picker.result.is_none());
    }

    #[test]
    fn macro_modifier_picker_rejects_extended_values_without_firmware_support() {
        let mut picker = shared_macro_picker(MacroAction::Tap(0x04), false);
        assert!(!picker.assign_picker_binding(0x0F6B.into()));
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x04)]);
        assert_eq!(picker.macro_step_destination(), Some((0, 0)));
        assert!(!picker.macros_dirty);
        assert!(picker.assign_picker_binding(0x006B.into()));
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x006B)]);
        assert_eq!(picker.macro_texts[0], [1, 1, 0x6B]);
    }

    #[test]
    fn macro_shared_catalog_offers_chord_builders_only_with_extended_support() {
        for supported in [true, false] {
            let ctx = egui::Context::default();
            let mut picker = shared_macro_picker(MacroAction::Tap(4), supported);
            let before = picker.macro_snapshot(0);
            let chord = PickerAction::PickModKey(0x0F00);
            assert_eq!(picker.tab_rows(KeycodeTab::Modifiers).iter().any(|row| row.action == chord), supported);
            assert_eq!(shared_picker_search(&mut picker, &picker_mod_key_label(0x0F00)).iter().any(|row| row.action == chord), supported);
            assert_eq!(picker.picker_action_in_context(chord).is_some(), supported);
            if supported {
                click_shared_picker_search_action(&mut picker, &ctx, &picker_mod_key_label(0x0F00), chord);
                assert_eq!(picker.modifier_key_base(), Some(0x0F00));
            } else {
                picker.perform_picker_action(chord);
                assert_eq!(picker.picker_phase(), Some(PickerPhase::Action));
            }
            assert_eq!(picker.macro_snapshot(0), before);
            assert!(!picker.macros_dirty);
            assert!(picker.macro_undo_stack.is_empty());
            assert!(picker.result.is_none());
        }
    }

    #[test]
    fn macro_editor_inventory_separates_properties_status_and_numbered_steps() {
        use MacroSettingsRow::*;
        for has_memory in [false, true] {
            let actions = [MacroAction::Text("hi".into()), MacroAction::Tap(4), MacroAction::Delay(100)];
            let rows = macro_settings_rows(&actions, has_memory, None);
            assert_eq!(rows[..4], [Slot, Group("action_sections.macro_metadata"), Name, Description]);
            assert_eq!(rows.len(), 8 + 2 * usize::from(has_memory));
            assert_eq!(rows.iter().filter(|row| matches!(row, MacroSettingsRow::Memory)).count(), usize::from(has_memory));
            assert_eq!(rows.iter().filter_map(|row| match row {
                MacroSettingsRow::Step(MacroActionRow::Action(idx)) => Some(*idx), _ => None,
            }).collect::<Vec<_>>(), vec![0, 1, 2]);
        }
        // Adding a step is fixed outside the scrolling inventory.
        assert_eq!(macro_settings_rows(&[], false, None).len(), 5);
    }

    #[test]
    fn macro_guide_projects_the_real_fields_and_preserves_step_indices() {
        use MacroSettingsRow::*;
        let actions = [MacroAction::Text("🙂".into()), MacroAction::Tap(4)];
        assert_eq!(macro_settings_rows(&actions, true, Some(0)), [Slot]);
        assert_eq!(macro_settings_rows(&actions, true, Some(1)), [
            Step(MacroActionRow::Action(0)), Step(MacroActionRow::UntypableText(0)),
            Step(MacroActionRow::Action(1)),
        ]);
        assert_eq!(macro_settings_rows(&actions, true, Some(2)), [Name, Description]);
    }

    #[test]
    fn macro_guide_add_row_stays_at_the_bottom_of_the_bounded_body() {
        for width in [460.0, 620.0] {
            let ctx = egui::Context::default();
            let body = egui::Rect::from_min_size(egui::pos2(20.0, 30.0), egui::vec2(width, 350.0));
            let mut picker = KeycodePicker {
                language: crate::i18n::Language::English,
                macro_count: 1,
                ..Default::default()
            };
            let mut add_pos = None;
            for count in [0, 1, 24] {
                picker.macro_actions[0] = vec![MacroAction::Delay(100); count];
                picker.macro_texts[0] = encode_macro_actions(&picker.macro_actions[0]);
                let output = crate::app::discard_texture_deltas(ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO, egui::vec2(width + 40.0, 600.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        crate::ui_style::allocate_ui_at_rect(ui, body, |ui| {
                            ui.set_clip_rect(ui.clip_rect().intersect(body));
                            picker.show_macro_settings_view(
                                ui, 0, "macro_guide_body_test", None, None, Some(1),
                            );
                        });
                    },
                ));
                let pos = macro_picker_text_position(&output, "Add step").expect("fixed Add row");
                assert!(body.contains(pos));
                assert!(pos.y > body.center().y);
                if let Some(previous) = add_pos.replace(pos) {
                    assert_eq!(pos, previous, "Add row moved as the list grew");
                    let step = macro_picker_text_position(&output, "1. Delay").expect("first step");
                    assert!(step.y < pos.y);
                }
                assert!(!picker.macros_dirty);
            }
        }
    }

    #[test]
    fn add_macro_key_opens_shared_picker_before_changing_the_sequence() {
        for step in [None, Some(1)] {
            for (label, opcode, action) in [
                ("+ Tap key", 1, MacroAction::Tap(6)),
                ("+ Press", 2, MacroAction::Down(6)),
                ("+ Release", 3, MacroAction::Up(6)),
            ] {
                let ctx = egui::Context::default();
                let mut picker = KeycodePicker {
                    language: crate::i18n::Language::English,
                    action_firmware: crate::action_support::FirmwareFamily::Qmk,
                    supports_macro: true,
                    macro_count: 1,
                    macro_names: vec!["Example".into()],
                    macro_descriptions: vec!["A description".into()],
                    ..Default::default()
                };
                let before = picker.macro_snapshot(0);
                let click_add = |picker: &mut KeycodePicker| {
                    let mut frame = |events| {
                        crate::app::discard_texture_deltas(ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO, egui::vec2(1_100.0, 900.0),
                                )),
                                events,
                                ..Default::default()
                            },
                            |ui| {
                                picker.show_macro_settings_view(
                                    ui, 0, "macro_append_test", None, None, step,
                                );
                            },
                        ))
                    };
                    let _ = frame(vec![]);
                    let output = frame(vec![]);
                    let pos = macro_picker_text_position(&output, label).expect(label);
                    for pressed in [true, false] {
                        let _ = frame(vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ]);
                    }
                };

                for cancel in [true, false] {
                    click_add(&mut picker);
                    assert_eq!(picker.macro_step_destination(), Some((0, 0)), "{label}");
                    assert_eq!(picker.macro_snapshot(0), before);
                    assert_eq!(picker.macro_edit_revision, 0);
                    assert!(!picker.macros_dirty);
                    assert!(!picker.macro_metadata_dirty);
                    assert!(picker.macro_undo_stack.is_empty());
                    assert!(!picker.assign_picker_binding(0u16.into()));
                    if cancel {
                        let _ = macro_picker_frame(&mut picker, &ctx, vec![egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        }]);
                        assert!(!picker.is_open());
                        assert_eq!(picker.macro_snapshot(0), before);
                        assert_eq!(picker.macro_edit_revision, 0);
                    }
                }

                click_shared_picker_search_action(
                    &mut picker, &ctx, "KC_C", PickerAction::Assign(6u16.into()),
                );
                assert_eq!(picker.macro_actions[0], [action]);
                assert_eq!(picker.macro_texts[0], [1, opcode, 6]);
                assert_eq!(picker.macro_edit_revision, 1);
                assert!(picker.macros_dirty);
                assert!(!picker.macro_metadata_dirty);
                assert!(picker.result.is_none());
                assert!(!picker.is_open());
                assert_eq!(picker.macro_undo_stack.len(), 1);
                picker.macro_names[0] = "Changed".into();
                macro_clipboard_click(&mut picker, &ctx, 0, None, "Undo macro edit");
                assert!(picker.macro_actions[0].is_empty());
                assert!(picker.macro_texts[0].is_empty());
                assert_eq!(picker.macro_names[0], "Changed");
                assert_eq!(picker.macro_descriptions[0], before.description);
                assert_eq!(picker.macro_edit_revision, 2);
                assert!(picker.macro_undo_stack.is_empty());
            }
        }
    }

    #[test]
    fn macro_append_preserves_native_alias_and_restores_suspended_picker() {
        use rmk_types_rynk::action::Action;
        use rmk_types_rynk::keyboard_macros::MacroOp;
        let mut picker = KeycodePicker {
            action_firmware: crate::action_support::FirmwareFamily::Rynk,
            supports_macro: true,
            supports_macro_ext_keycodes: true,
            supports_universal_symbols: true,
            supports_universal_macros: true,
            rynk_board: true,
            macro_count: 1,
            macro_actions: vec![vec![MacroAction::Text("x".into())]],
            macro_texts: vec![b"x".to_vec()],
            ..Default::default()
        };
        picker.open_full_key_picker(KeycodeTab::Macro);
        let parent = picker.session.clone();
        let original = picker.macro_snapshot(0);
        let universal = crate::universal_symbols::binding(0x82);

        picker.open_macro_append_picker(0, MacroKeyPickKind::Down);
        assert!(!picker.assign_picker_binding(universal));
        picker.close_from_backdrop();
        assert_eq!(picker.session, parent);
        assert_eq!(picker.selected_tab, KeycodeTab::Macro);
        assert_eq!(picker.macro_snapshot(0), original);
        assert_eq!(picker.macro_edit_revision, 0);

        picker.open_macro_append_picker(0, MacroKeyPickKind::Tap);
        assert!(picker.assign_picker_binding(universal));
        assert_eq!(picker.session, parent);
        assert_eq!(picker.selected_tab, KeycodeTab::Macro);
        assert_eq!(picker.macro_texts[0], [b'x', 1, 5, 0x82, 0x7E]);
        let (ops, losses) = crate::rynk::macros::vial_macro_ops(&picker.macro_texts[0]);
        assert!(losses.is_empty());
        assert_eq!(ops, [MacroOp::Char(b'x'), MacroOp::Tap(Action::User(0x82))]);
        assert_eq!(picker.macro_edit_revision, 1);
        assert_eq!(picker.macro_undo_stack.len(), 1);
        assert!(picker.result.is_none());
    }

    fn macro_settings_frame(
        picker: &mut KeycodePicker,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_100.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        std::convert::identity(crate::app::discard_texture_deltas(ctx.run_ui(
            input,
            |ui| {
                picker.show_macro_settings_editor(
                    ui, 0, "macro_settings_test", Some((0, 2048)), None,
                );
            },
        )))
    }

    fn macro_clipboard_click(
        picker: &mut KeycodePicker,
        ctx: &egui::Context,
        slot: u8,
        memory: Option<(usize, usize)>,
        label: &str,
    ) {
        let mut frame = |events| {
            std::convert::identity(crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    picker.show_macro_settings_editor(ui, slot, "clipboard_test", memory, None);
                },
            )))
        };
        let _ = frame(vec![]);
        let output = frame(vec![]);
        let pos = macro_picker_text_position(&output, label).expect(label);
        for pressed in [true, false] {
            let _ = frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
    }

    #[test]
    fn macro_clipboard_copies_whole_slot_and_undo_restores_target() {
        let ctx = egui::Context::default();
        let source = vec![b'A', 1, 2, 0xE0, 1, 1, 4, 1, 3, 0xE0, 1, 4, 11, 1, 0xEF];
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 2,
            macro_texts: vec![source.clone(), b"old".to_vec()],
            macro_actions: vec![
                decode_macro_actions(&source),
                vec![MacroAction::Text("old".into())],
            ],
            macro_names: vec!["Source".into(), "Target".into()],
            macro_descriptions: vec!["All steps".into(), "Original".into()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_texts, [source.clone(), source]);
        assert_eq!(picker.macro_actions[1], picker.macro_actions[0]);
        assert_eq!(picker.macro_names[1], "Source");
        assert_eq!(picker.macro_descriptions[1], "All steps");
        assert!(picker.macros_dirty && picker.macro_metadata_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Undo macro edit");
        assert_eq!(picker.macro_texts[1], b"old");
        assert_eq!(picker.macro_names[1], "Target");
        assert_eq!(picker.macro_descriptions[1], "Original");
    }

    #[test]
    fn macro_clipboard_switch_uses_target_capabilities_capacity_and_undo() {
        use crate::action_support::FirmwareFamily;

        let ctx = egui::Context::default();
        let actions = vec![
            MacroAction::Text("Hi".into()),
            MacroAction::Down(0xe0),
            MacroAction::Tap(0x0204),
            MacroAction::Up(0xe0),
            MacroAction::Delay(25),
        ];
        let source = encode_macro_actions(&actions);
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            supports_macro: true,
            supports_macro_ext_keycodes: true,
            action_firmware: FirmwareFamily::Qmk,
            macro_count: 2,
            macro_texts: vec![source.clone(), Vec::new()],
            macro_actions: vec![actions.clone(), Vec::new()],
            macro_names: vec!["Source".into(), String::new()],
            macro_descriptions: vec!["Copied details".into(), String::new()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_undo_stack.len(), 1);

        // The connection owners revoke old capabilities, reset the editor,
        // then install the destination board's own slots and metadata.
        picker.reset_action_support();
        picker.reset_macro_editor();
        picker.mark_macros_clean();
        picker.macro_metadata_dirty = false;
        picker.action_firmware = FirmwareFamily::Qmk;
        picker.supports_macro = true;
        picker.macro_count = 2;
        picker.macro_texts = vec![b"keep".to_vec(), b"old".to_vec()];
        picker.macro_actions = picker.macro_texts.iter().map(|b| decode_macro_actions(b)).collect();
        picker.macro_names = vec!["Keep".into(), "Target".into()];
        picker.macro_descriptions = vec![String::new(), "Target details".into()];
        assert!(picker.macro_undo_stack.is_empty());
        let target = picker.macro_snapshot(1);

        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_snapshot(1), target);
        assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);
        assert!(picker.macro_undo_stack.is_empty());

        picker.supports_macro_ext_keycodes = true;
        assert_eq!(picker.macro_paste_blocked(1, None, None), Some("macro_editor.paste_memory_unknown"));
        let exact_fit = source.len() + b"keep".len() + 2;
        macro_clipboard_click(&mut picker, &ctx, 1, Some((9, exact_fit - 1)), "Paste macro");
        assert_eq!(picker.macro_snapshot(1), target);
        assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);

        macro_clipboard_click(&mut picker, &ctx, 1, Some((9, exact_fit)), "Paste macro");
        assert_eq!(picker.macro_texts[0], b"keep");
        assert_eq!(picker.macro_texts[1], source);
        assert_eq!(picker.macro_actions[1], actions);
        assert_eq!(picker.macro_names[1], "Source");
        assert_eq!(picker.macro_descriptions[1], "Copied details");
        assert!(picker.macros_dirty && picker.macro_metadata_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Undo macro edit");
        assert_eq!(picker.macro_snapshot(1), target);
    }

    #[test]
    fn macro_clipboard_refuses_nonportable_steps_after_editor_reset() {
        for action in [MacroAction::Raw(vec![1, 0x80]), MacroAction::Tap(0x5201), MacroAction::Text("é".into())] {
            let ctx = egui::Context::default();
            let source = encode_macro_actions(&[action.clone()]);
            let mut picker = KeycodePicker {
                language: crate::i18n::Language::English,
                supports_macro: true,
                supports_macro_ext_keycodes: true,
                macro_count: 2,
                layer_count: 4,
                macro_texts: vec![source, b"old".to_vec()],
                macro_actions: vec![vec![action], vec![MacroAction::Text("old".into())]],
                ..Default::default()
            };
            macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
            picker.reset_macro_editor();
            assert_eq!(picker.macro_paste_blocked(1, None, None), Some("macro_editor.paste_incompatible"));
            macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
            assert_eq!(picker.macro_texts[1], b"old");
            assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);
            assert!(picker.macro_undo_stack.is_empty());
        }
    }

    #[test]
    fn macro_clipboard_paste_checks_shared_memory_and_exact_fit() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 2,
            macro_texts: vec![b"abcd".to_vec(), b"x".to_vec()],
            macro_actions: vec![
                vec![MacroAction::Text("abcd".into())],
                vec![MacroAction::Text("x".into())],
            ],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_texts[1], b"x");
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        macro_clipboard_click(&mut picker, &ctx, 1, Some((7, 9)), "Paste macro");
        assert_eq!(picker.macro_texts[1], b"x");
        assert!(!picker.macros_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, Some((7, 10)), "Paste macro");
        assert_eq!(picker.macro_texts[1], b"abcd");
        assert!(picker.macros_dirty);
    }

    #[test]
    fn macro_clipboard_native_pool_rejects_overflow_and_accepts_exact_fit() {
        for (len, initial, projected) in [(4, 10, 18), (64, 131, 260)] {
            let ctx = egui::Context::default();
            let source = vec![b'a'; len];
            let mut picker = KeycodePicker {
                language: crate::i18n::Language::English,
                rynk_board: true,
                macro_count: 2,
                macro_texts: vec![source.clone(), Vec::new()],
                macro_actions: vec![decode_macro_actions(&source), Vec::new()],
                macro_names: vec!["Source".into(), "Target".into()],
                macro_descriptions: vec!["Copied".into(), "Keep".into()],
                ..Default::default()
            };
            assert_eq!(
                crate::rynk::macros::vial_macros_space_used(&picker.macro_texts, 2),
                initial
            );
            macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
            let target = picker.macro_snapshot(1);
            let revision = picker.macro_edit_revision;
            let capacity = if len == 4 { 10 } else { projected - 1 };
            macro_clipboard_click(&mut picker, &ctx, 1, Some((initial, capacity)), "Paste macro");
            assert_eq!(picker.macro_snapshot(1), target);
            assert!(!picker.macros_dirty && !picker.macro_metadata_dirty);
            assert_eq!(picker.macro_edit_revision, revision);
            assert!(picker.macro_undo_stack.is_empty());
            macro_clipboard_click(&mut picker, &ctx, 1, Some((initial, projected)), "Paste macro");
            assert_eq!(picker.macro_texts[1], source);
            assert_eq!(picker.macro_names[1], "Source");
            assert_eq!(
                crate::rynk::macros::vial_macros_space_used(&picker.macro_texts, 2),
                projected
            );
            assert!(picker.macros_dirty && picker.macro_metadata_dirty);
        }
    }

    #[test]
    fn macro_clipboard_metadata_only_paste_undo_and_reset_do_not_write_bytecode() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            supports_macro: true,
            macro_count: 2,
            macro_texts: vec![Vec::new(); 2],
            macro_actions: vec![Vec::new(); 2],
            macro_names: vec!["Source".into(), "Target".into()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        picker.macro_names[0] = "Changed".into();
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_names[1], "Source");
        assert!(picker.macro_metadata_dirty);
        assert!(!picker.macros_dirty);
        picker.macro_metadata_dirty = false;
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert!(!picker.macro_metadata_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Undo macro edit");
        assert_eq!(picker.macro_names[1], "Target");
        assert!(!picker.macros_dirty);
        picker.reset_macro_editor();
        assert!(picker.macro_undo_stack.is_empty());
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_names[1], "Source");
        assert!(!picker.macros_dirty);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Undo macro edit");
        assert_eq!(picker.macro_names[1], "Target");
    }

    #[test]
    fn macro_clipboard_paste_undo_survives_metadata_typing_in_another_slot() {
        fn metadata_frame(
            picker: &mut KeycodePicker,
            ctx: &egui::Context,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            std::convert::identity(crate::app::discard_texture_deltas(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    picker.show_macro_settings_editor(ui, 2, "metadata_test", None, None);
                },
            )))
        }
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 3,
            macro_texts: vec![b"a".to_vec(), b"b".to_vec(), Vec::new()],
            macro_actions: vec![
                vec![MacroAction::Text("a".into())],
                vec![MacroAction::Text("b".into())],
                Vec::new(),
            ],
            macro_descriptions: vec![String::new(), String::new(), "Edit".into()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        let _ = metadata_frame(&mut picker, &ctx, vec![]);
        let output = metadata_frame(&mut picker, &ctx, vec![]);
        let pos = macro_picker_text_position(&output, "Edit").expect("description field");
        for pressed in [true, false] {
            let _ = metadata_frame(
                &mut picker,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        for _ in 0..70 {
            let _ = metadata_frame(&mut picker, &ctx, vec![egui::Event::Text("x".into())]);
        }
        assert!(picker.macro_descriptions[2].len() >= 70);
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Undo macro edit");
        assert_eq!(picker.macro_texts[1], b"b");
    }

    #[test]
    fn macro_action_undo_keeps_later_metadata_edits() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 1,
            macro_names: vec!["A".into()],
            macro_descriptions: vec!["Before".into()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "+ Delay");
        assert_eq!(picker.macro_actions[0], [MacroAction::Delay(100)]);
        // Metadata edits do not enter the action undo history.
        picker.macro_names[0] = "B".into();
        picker.macro_descriptions[0] = "After".into();
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Undo macro edit");
        assert!(picker.macro_actions[0].is_empty());
        assert!(picker.macro_texts[0].is_empty());
        assert_eq!(picker.macro_names[0], "B");
        assert_eq!(picker.macro_descriptions[0], "After");
    }

    #[test]
    fn macro_clipboard_uses_stored_bytecode_when_import_left_stale_editor_actions() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 2,
            macro_texts: vec![b"new".to_vec(), Vec::new()],
            macro_actions: vec![vec![MacroAction::Text("old".into())], Vec::new()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Copy macro");
        macro_clipboard_click(&mut picker, &ctx, 1, None, "Paste macro");
        assert_eq!(picker.macro_texts[1], b"new");
        assert_eq!(picker.macro_actions[1], [MacroAction::Text("new".into())]);
    }

    #[test]
    fn macro_clear_undo_restores_opaque_bytes_and_metadata() {
        let ctx = egui::Context::default();
        let bytes = vec![0xEF, 1, 0x99, 0xAA, 1];
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 1,
            macro_texts: vec![bytes.clone()],
            macro_actions: vec![decode_macro_actions(&bytes)],
            macro_names: vec!["Raw".into()],
            macro_descriptions: vec!["Preserve".into()],
            ..Default::default()
        };
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Clear macro");
        assert!(picker.macro_texts[0].is_empty());
        assert!(picker.macro_names[0].is_empty());
        assert!(picker.macro_descriptions[0].is_empty());
        macro_clipboard_click(&mut picker, &ctx, 0, None, "Undo macro edit");
        assert_eq!(picker.macro_texts[0], bytes);
        assert_eq!(picker.macro_names[0], "Raw");
        assert_eq!(picker.macro_descriptions[0], "Preserve");
    }

    #[test]
    fn macro_clipboard_buttons_fit_in_both_languages_and_window_widths() {
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Russian,
        ] {
            for width in [600.0, 1100.0] {
                let ctx = egui::Context::default();
                setup_picker_test_fonts(&ctx);
                let mut picker = KeycodePicker {
                    language,
                    macro_count: 1,
                    ..Default::default()
                };
                let mut render = || {
                    std::convert::identity(crate::app::discard_texture_deltas(ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 600.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            picker.show_macro_settings_editor(ui, 0, "button_layout_test", None, None);
                        },
                    )))
                };
                let _ = render();
                let output = render();
                for key in [
                    "macro_editor.copy",
                    "macro_editor.paste",
                    "macro_editor.clear",
                    "macro_editor.undo",
                ] {
                    let label = crate::i18n::tr_catalog(language, key);
                    let shape = output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(text) if text.galley.job.text == label => {
                                Some((s.clip_rect, text))
                            }
                            _ => None,
                        })
                        .expect(label);
                    assert!(
                        shape
                            .0
                            .contains_rect(shape.1.galley.rect.translate(shape.1.pos.to_vec2())),
                        "clipped {label}, width {width}"
                    );
                }
            }
        }
    }

    #[test]
    fn explicit_slot_pick_assigns_macro_without_marking_contents_dirty() {
        let mut picker = KeycodePicker {
            session: Some(PickerSession { destination: PickerDestination::External { target: BindingTarget::Key, grammar: PickerGrammar::Full, native_endpoint: false }, phase: PickerPhase::Action, suspended: None }),
            supports_macro: true,
            macro_count: 8,
            ..Default::default()
        };

        picker.assign_macro_slot(4);

        assert_eq!(
            picker.result.map(|binding| binding.vial_keycode()),
            Some(0x7704)
        );
        assert_eq!(picker.macro_inline_selected, Some(4));
        assert!(!picker.is_open());
        assert!(!picker.macros_dirty);
    }

    #[test]
    fn encodes_basic_macro_tap_as_vial_short_action() {
        let mut picker = KeycodePicker {
            macro_actions: vec![vec![MacroAction::Tap(0x0006)]],
            ..Default::default()
        };

        picker.encode_macro(0);

        assert_eq!(picker.macro_texts[0].as_slice(), &[0x01, 0x01, 0x06]);
    }

    #[test]
    fn encodes_modified_macro_tap_as_vial_extended_action() {
        let mut picker = KeycodePicker {
            macro_actions: vec![vec![MacroAction::Tap(0x0106)]],
            ..Default::default()
        };

        picker.encode_macro(0);

        assert_eq!(picker.macro_texts[0].as_slice(), &[0x01, 0x05, 0x06, 0x01]);
    }

    #[test]
    fn encodes_zero_low_byte_extended_keycode_with_vial_escape() {
        let mut encoded = Vec::new();

        append_macro_key_action(&mut encoded, SS_TAP_CODE, VIAL_MACRO_EXT_TAP, 0xA000);

        assert_eq!(encoded, [0x01, 0x05, 0xA0, 0xFF]);
    }

    #[test]
    fn preserves_raw_macro_bytes_that_cannot_be_decoded() {
        let raw_macro = [
            0xEF,
            SS_QMK_PREFIX,
            0x99,
            0xAA,
            SS_QMK_PREFIX,
            SS_DELAY_CODE,
            0x10,
        ];

        let actions = decode_macro_actions(&raw_macro);

        assert!(matches!(actions[0], MacroAction::Raw(_)));
        assert_eq!(encode_macro_actions(&actions), raw_macro);
    }

    #[test]
    fn preserves_unsupported_send_string_keycodes_as_raw() {
        let raw_macro = [
            SS_QMK_PREFIX,
            SS_DOWN_CODE,
            0xEF,
            SS_QMK_PREFIX,
            SS_UP_CODE,
            0xEF,
        ];

        let actions = decode_macro_actions(&raw_macro);

        assert_eq!(
            actions,
            vec![
                MacroAction::Raw(vec![SS_QMK_PREFIX, SS_DOWN_CODE, 0xEF]),
                MacroAction::Raw(vec![SS_QMK_PREFIX, SS_UP_CODE, 0xEF]),
            ]
        );
        assert_eq!(encode_macro_actions(&actions), raw_macro);
    }

    #[test]
    fn decodes_supported_send_string_modifiers() {
        let raw_macro = [
            SS_QMK_PREFIX,
            SS_DOWN_CODE,
            0xE0,
            SS_QMK_PREFIX,
            SS_UP_CODE,
            0xE0,
        ];

        let actions = decode_macro_actions(&raw_macro);

        assert_eq!(
            actions,
            vec![MacroAction::Down(0xE0), MacroAction::Up(0xE0)]
        );
        assert_eq!(encode_macro_actions(&actions), raw_macro);
    }
    #[test]
    fn macro_text_typable_matches_firmware_ascii_table() {
        for c in [' ', 'a', '~', '\t', '\n', '\u{08}', '\u{1B}', '\u{7F}'] {
            assert!(macro_text_char_is_typable(c), "{c:?}");
        }
        for c in [
            '\u{00}', '\u{1F}', '\r', '\u{80}', '\u{A0}', 'ж', 'Ё', '—', '😀',
        ] {
            assert!(!macro_text_char_is_typable(c), "{c:?}");
        }
    }

    #[test]
    fn macro_text_untypable_summary_lists_distinct_characters_then_count() {
        assert_eq!(macro_text_untypable_summary("plain ASCII ~\t\n"), None);
        assert_eq!(
            macro_text_untypable_summary("ж-ж ё № ж"),
            Some(("ж, ё, №".to_owned(), 0))
        );
        assert_eq!(
            macro_text_untypable_summary("абвгдеёаб"),
            Some(("а, б, в, г, д".to_owned(), 2))
        );
        assert_eq!(
            macro_text_untypable_summary("a\u{00A0}b\u{200B}c\r"),
            Some(("U+00A0, U+200B, U+000D".to_owned(), 0))
        );
    }

    #[test]
    fn macro_text_untypable_warning_names_characters_in_both_languages() {
        use crate::i18n::Language;

        assert_eq!(macro_text_untypable_warning(Language::English, "ok"), None);
        assert_eq!(
            macro_text_untypable_warning(Language::English, "№ 5 😀").as_deref(),
            Some("These characters will not be typed: №, 😀")
        );
        assert_eq!(
            macro_text_untypable_warning(Language::English, "привет").as_deref(),
            Some("These characters will not be typed: п, р, и, в, е and 1 more")
        );
        assert_eq!(
            macro_text_untypable_warning(Language::Russian, "привет").as_deref(),
            Some("Эти символы макрос не введёт: п, р, и, в, е и ещё 1")
        );
    }

    #[test]
    fn macro_text_typography_has_an_ascii_form_for_each_listed_character() {
        for (from, to) in [
            ('‘', "'"),
            ('’', "'"),
            ('‚', "'"),
            ('‛', "'"),
            ('′', "'"),
            ('‹', "'"),
            ('›', "'"),
            ('“', "\""),
            ('”', "\""),
            ('„', "\""),
            ('‟', "\""),
            ('«', "\""),
            ('»', "\""),
            ('″', "\""),
            ('‐', "-"),
            ('‑', "-"),
            ('‒', "-"),
            ('–', "-"),
            ('—', "-"),
            ('―', "-"),
            ('−', "-"),
            ('…', "..."),
            ('\u{00A0}', " "),
            ('\u{2007}', " "),
            ('\u{2009}', " "),
            ('\u{202F}', " "),
            ('\u{3000}', " "),
        ] {
            assert_eq!(ascii_typography_replacement(from), Some(to), "{from:?}");
            assert!(to.chars().all(macro_text_char_is_typable), "{from:?}");
        }
        for c in ['a', '"', 'ж', '№', '\u{200B}', '\u{00AD}', '😀'] {
            assert_eq!(ascii_typography_replacement(c), None, "{c:?}");
        }
    }

    #[test]
    fn macro_text_typography_normalization_counts_replacements_and_skips_the_rest() {
        assert_eq!(
            normalize_macro_text_typography("«Hi» — it’s\u{00A0}done…"),
            Some(("\"Hi\" - it's done...".to_owned(), 6))
        );
        assert_eq!(
            normalize_macro_text_typography("привет — мир"),
            Some(("привет - мир".to_owned(), 1))
        );
        assert_eq!(
            normalize_macro_text_typography("plain \"ASCII\" - it's ..."),
            None
        );
        assert_eq!(normalize_macro_text_typography("привет, мир"), None);
        assert_eq!(normalize_macro_text_typography(""), None);
    }

    #[test]
    fn macro_text_typography_moves_char_index_past_an_expanded_ellipsis() {
        let original = "a…b—c";
        let normalized = normalize_macro_text_typography(original).unwrap().0;
        assert_eq!(normalized, "a...b-c");
        for (index, expected) in [(0, 0), (1, 1), (2, 4), (3, 5), (5, 7)] {
            assert_eq!(typography_normalized_char_index(original, index), expected);
        }
    }

    #[test]
    fn macro_editor_puts_a_warning_row_under_untypable_text_steps() {
        let actions = [
            MacroAction::Text("ok".into()),
            MacroAction::Text("ок".into()),
            MacroAction::Tap(0x04),
            MacroAction::Text("tab\there".into()),
        ];

        assert_eq!(
            macro_action_rows(&actions),
            [
                MacroActionRow::Action(0),
                MacroActionRow::Action(1),
                MacroActionRow::UntypableText(1),
                MacroActionRow::Action(2),
                MacroActionRow::Action(3),
            ]
        );
    }

    #[test]
    fn macro_editor_warns_about_text_read_from_keyboard_without_rewriting_it() {
        let ctx = egui::Context::default();
        setup_picker_test_fonts(&ctx);
        let text = "Привет — мир".to_owned();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 1,
            macro_actions: vec![vec![MacroAction::Text(text.clone())]],
            macro_texts: vec![text.as_bytes().to_vec()],
            ..Default::default()
        };

        let _ = macro_settings_frame(&mut picker, &ctx, vec![]);
        let output = macro_settings_frame(&mut picker, &ctx, vec![]);

        assert!(macro_picker_text_position(
            &output,
            "These characters will not be typed: П, р, и, в, е and 3 more"
        )
        .is_some());
        assert_eq!(picker.macro_actions[0], [MacroAction::Text(text.clone())]);
        assert_eq!(picker.macro_texts[0], text.as_bytes());
        assert!(picker.macro_text_ascii_replaced.is_none());
        assert!(!picker.macros_dirty);
    }

    fn open_empty_macro_text_preview(picker: &mut KeycodePicker, ctx: &egui::Context) {
        let _ = macro_settings_frame(picker, ctx, vec![]);
        let output = macro_settings_frame(picker, ctx, vec![]);
        let hint = crate::i18n::tr_catalog(picker.language, "macro_editor.type_text_here");
        let field = macro_picker_text_position(&output, hint).expect("empty Text preview");
        for pressed in [true, false] {
            let _ = macro_settings_frame(
                picker,
                ctx,
                vec![
                    egui::Event::PointerMoved(field),
                    egui::Event::PointerButton {
                        pos: field,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let _ = macro_settings_frame(picker, ctx, vec![]);
        let editor = picker.macro_text_editor.as_ref().expect("Text editor modal");
        assert_eq!((editor.slot, editor.action), (0, 0));
        assert!(ctx.memory(|memory| memory.has_focus(editor.text_id())));
        assert!(!picker.macros_dirty);
    }

    #[test]
    fn macro_text_paste_replaces_typography_and_says_how_many_characters() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 1,
            macro_actions: vec![vec![MacroAction::Text(String::new())]],
            ..Default::default()
        };
        open_empty_macro_text_preview(&mut picker, &ctx);

        let _ = macro_settings_frame(&mut picker, &ctx, vec![egui::Event::Paste("«Go»…".into())]);
        assert_eq!(
            picker.macro_actions[0],
            [MacroAction::Text("\"Go\"...".into())]
        );
        assert_eq!(picker.macro_texts[0], b"\"Go\"...");
        assert_eq!(picker.macro_text_ascii_replaced, Some((0, 3)));
        assert!(picker.macros_dirty);

        // The cursor follows the expanded ellipsis instead of landing in it.
        let _ = macro_settings_frame(&mut picker, &ctx, vec![egui::Event::Text("!".into())]);
        assert_eq!(
            picker.macro_actions[0],
            [MacroAction::Text("\"Go\"...!".into())]
        );
        assert_eq!(picker.macro_text_ascii_replaced, Some((0, 3)));
        let output = macro_settings_frame(&mut picker, &ctx, vec![]);
        assert!(macro_picker_text_position(
            &output,
            "Typographic characters replaced with ASCII: 3"
        )
        .is_some());
    }

    #[test]
    fn long_macro_text_paste_keeps_ascii_tail_and_normalized_cursor() {
        let ctx = egui::Context::default();
        let mut picker = KeycodePicker {
            language: crate::i18n::Language::English,
            macro_count: 1,
            macro_actions: vec![vec![MacroAction::Text(String::new())]],
            ..Default::default()
        };
        open_empty_macro_text_preview(&mut picker, &ctx);

        let text = format!("{}«Go»…", "a".repeat(512));
        let _ = macro_settings_frame(&mut picker, &ctx, vec![egui::Event::Paste(text)]);
        assert_eq!(
            picker.macro_actions[0],
            [MacroAction::Text(format!("{}\"Go\"...", "a".repeat(512)))]
        );
        assert_eq!(
            picker.macro_texts[0],
            format!("{}\"Go\"...", "a".repeat(512)).as_bytes()
        );
        assert_eq!(picker.macro_text_ascii_replaced, Some((0, 3)));
        assert!(picker.macros_dirty);

        // The cursor follows the expanded ellipsis instead of landing in it.
        let _ = macro_settings_frame(&mut picker, &ctx, vec![egui::Event::Text("!".into())]);
        assert_eq!(
            picker.macro_actions[0],
            [MacroAction::Text(format!("{}\"Go\"...!", "a".repeat(512)))]
        );
        assert_eq!(picker.macro_text_ascii_replaced, Some((0, 3)));
        let output = macro_settings_frame(&mut picker, &ctx, vec![]);
        assert!(macro_picker_text_position(
            &output,
            "Typographic characters replaced with ASCII: 3"
        )
        .is_some());
    }
    #[test]
    fn qmk_vial_macro_uses_the_advertised_universal_symbol_slot() {
        use crate::action_support::FirmwareFamily;
        let mut picker = KeycodePicker {
            action_firmware: FirmwareFamily::Qmk,
            supports_macro: true,
            supports_macro_ext_keycodes: true,
            macro_count: 1,
            macro_actions: vec![Vec::new()],
            custom_keycodes: vec![
                ("LG_COMMA".into(), "Universal\n,".into(), "Send comma".into(), 0x7E21),
                ("LG_UNDS".into(), "Universal\n_".into(), "Send underscore".into(), 0x7E7A),
                ("LG_OTHER".into(), "Universal\n,".into(), "Unverified action".into(), 0x7E22),
                ("LG_RU_YO".into(), "Universal\nё".into(), "Type ё".into(), 0x7E82),
            ],
            ..Default::default()
        };
        picker.open_macro_append_picker(0, MacroKeyPickKind::Tap);
        let wanted = PickerAction::Assign(0x7E21.into());
        assert!(picker.tab_rows(KeycodeTab::UniversalSymbols).iter().any(|row| row.action == wanted),
            "QMK's advertised direct comma must appear under Universal Symbols");
        assert!(shared_picker_search(&mut picker, "LG_COMMA").iter().any(|row| row.action == wanted));
        assert!(picker.picker_value_supported(0x7E82)); // QMK's slot, not the RMK alias for Set English.
        assert!(picker.picker_binding_in_context(crate::universal_symbols::binding(0x82)).is_none());
        assert!(!picker.picker_value_supported(0x7E22));
        assert!(!picker.picker_value_supported(0x7E7A));
        picker.supports_macro_ext_keycodes = false;
        assert!(!picker.picker_value_supported(0x7E21));
        picker.supports_macro_ext_keycodes = true;
        assert!(picker.assign_picker_binding(0x7E21.into()));
        assert_eq!(picker.macro_actions[0], [MacroAction::Tap(0x7E21)]);
        let wire = [SS_QMK_PREFIX, VIAL_MACRO_EXT_TAP, 0x21, 0x7E];
        assert_eq!(picker.macro_texts[0], wire);
        assert_eq!(decode_macro_actions(&wire), picker.macro_actions[0]);
        assert!(crate::app::action_admission::check_macro_action_assignments(&picker, &wire, None).is_ok());
        assert!(!picker.portable_macro_supported(&picker.macro_snapshot(0)));
        picker.open_macro_append_picker(0, MacroKeyPickKind::Down);
        assert!(!picker.picker_value_supported(0x7E21));
    }

    #[test]
    fn legacy_qmk_ruen_macro_choices_use_confirmed_vial_contract_without_qmaf() {
        use crate::action_support::FirmwareFamily;
        use crate::firmware_action_evidence::FirmwareActionEvidence;

        // Reduced projection of the shipped 4.2.0 K:03 v3/v4 definition.
        let definition = serde_json::json!({
            "settings": [{"name": "RuEn", "fields": [{"qsid": 100, "type": "select",
                "title": "RuEn Toggle Mode", "variants": ["Default", "M0", "M1M2"]}]}],
            "customKeycodes": [
                {"name": "LG_SET_M0"}, {"name": "LG_SET_M1M2"}, {"name": "LG_SET_DFLT"},
                {"name": "LG_COMMA"}, {"name": "LG_LBR"}
            ]
        });
        let mut picker = KeycodePicker {
            action_firmware: FirmwareFamily::Unknown,
            supports_macro: true,
            supports_macro_ext_keycodes: true,
            macro_count: 1,
            macro_actions: vec![Vec::new()],
            custom_keycodes: vec![
                ("LG_COMMA".into(), "Universal\n,".into(), "Send ,".into(), 0x7E10),
                ("LG_LBR".into(), "Universal\n[".into(), "Send [".into(), 0x7E16),
            ],
            ..Default::default()
        };
        let legacy = FirmwareActionEvidence::from_vial_dynamic_entries(&[0; 32]);
        let live_qsids = [100, 101, 102];
        picker.open_macro_append_picker(0, MacroKeyPickKind::Tap);
        let comma = PickerAction::Assign(0x7E10.into());
        assert!(shared_picker_search(&mut picker, "LG_COMMA").iter().all(|row| row.action != comma));
        picker.action_evidence = legacy.with_legacy_ruen_macro_slots(6, &definition, &[100, 101]);
        assert!(!picker.picker_value_supported(0x7E10));
        let mut wrong = definition.clone();
        wrong["settings"][0]["fields"][0]["variants"][1] = "Other".into();
        assert!(!legacy.with_legacy_ruen_macro_slots(6, &wrong, &live_qsids).reports_legacy_ruen_macro_slots());
        assert!(!legacy.with_legacy_ruen_macro_slots(5, &definition, &live_qsids).reports_legacy_ruen_macro_slots());

        picker.action_evidence = legacy.with_legacy_ruen_macro_slots(6, &definition, &live_qsids);
        assert!(!picker.action_evidence.reports_qmk());
        assert_eq!(picker.action_evidence.optional_action(crate::firmware_action_evidence::QmkOptionalAction::GraveEscape), None);
        assert_eq!(picker.action_capabilities().firmware, FirmwareFamily::Unknown);
        assert!(picker.tab_rows(KeycodeTab::UniversalSymbols).iter().any(|row| row.action == comma));
        assert!(shared_picker_search(&mut picker, "LG_COMMA").iter().any(|row| row.action == comma));
        assert!(!picker.picker_value_supported(0x7E16)); // Can switch layout via another macro.
        assert!(picker.assign_picker_binding(0x7E10.into()));
        let wire = [SS_QMK_PREFIX, VIAL_MACRO_EXT_TAP, 0x10, 0x7E];
        assert_eq!(picker.macro_texts[0], wire);
        assert_eq!(decode_macro_actions(&wire), [MacroAction::Tap(0x7E10)]);
        assert!(crate::app::action_admission::check_macro_action_assignments(&picker, &wire, None).is_ok());
        assert!(!picker.portable_macro_supported(&picker.macro_snapshot(0)));
        picker.open_macro_append_picker(0, MacroKeyPickKind::Down);
        assert!(!picker.picker_value_supported(0x7E10));
        picker.open_macro_append_picker(0, MacroKeyPickKind::Tap);
        picker.action_firmware = FirmwareFamily::Rmk;
        assert!(!picker.picker_value_supported(0x7E10));
        picker.action_firmware = FirmwareFamily::Unknown;
        picker.action_evidence = legacy;
        assert!(shared_picker_search(&mut picker, "LG_COMMA").iter().all(|row| row.action != comma));
    }
}
