use super::*;

const MACRO_GUIDE_STEPS: &[FeatureEditorGuideStep] = &[
    FeatureEditorGuideStep {
        title: "action_guide.macro_slot_title",
        description: "action_guide.macro_slot_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.macro_sequence_title",
        description: "action_guide.macro_sequence_description",
        layout: GuidedStepLayout::Scrollable,
    },
    FeatureEditorGuideStep {
        title: "action_guide.macro_metadata_title",
        description: "action_guide.macro_metadata_description",
        layout: GuidedStepLayout::Rows(2),
    },
];

const TAP_DANCE_GUIDE_STEPS: &[FeatureEditorGuideStep] = &[
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_slot_title",
        description: "action_guide.tap_dance_slot_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_tap_title",
        description: "action_guide.tap_dance_tap_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_hold_title",
        description: "action_guide.tap_dance_hold_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_double_tap_title",
        description: "action_guide.tap_dance_double_tap_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_tap_hold_title",
        description: "action_guide.tap_dance_tap_hold_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_timing_title",
        description: "action_guide.tap_dance_timing_description",
        layout: GuidedStepLayout::Rows(1),
    },
    FeatureEditorGuideStep {
        title: "action_guide.tap_dance_metadata_title",
        description: "action_guide.tap_dance_metadata_description",
        layout: GuidedStepLayout::Rows(2),
    },
];

impl EntropyApp {
    /// `(used, capacity)` in bytes of the keyboard's macro memory, which all
    /// macros share; `None` when the board did not report its size. The editor
    /// counter and the write guard both read this, so they cannot disagree.
    pub(super) fn macro_memory_use(&self) -> Option<(usize, usize)> {
        let capacity = self.device_about_info.as_ref()?.macro_memory_bytes?;
        let used = crate::keycode_picker::macro_storage_used(
            &self.keycode_picker.macro_texts,
            self.keycode_picker.macro_count,
            self.rynk_board_connected(),
        );
        Some((used, usize::from(capacity)))
    }

    pub(super) fn draw_macro_settings_page(&mut self, ui: &mut egui::Ui, content_rect: egui::Rect) {
        let lang = self.app_settings.language;
        self.keycode_picker.language = lang;
        self.keycode_picker.key_legend_layout = self.app_settings.key_legend_layout;
        let steps = if self.keycode_picker.macro_count > 0 {
            MACRO_GUIDE_STEPS
        } else {
            &[]
        };
        self.draw_guided_feature_editor(
            ui,
            content_rect,
            crate::i18n::tr_catalog(lang, "macro_editor.title"),
            crate::i18n::tr_catalog(lang, "macro_editor.description"),
            steps,
            |app, ui, step| {
                let selected = app.keycode_picker.macro_inline_selected.unwrap_or(0);
                let memory_use = app.macro_memory_use();
                #[cfg(not(target_arch = "wasm32"))]
                let native = app
                    .hid_device
                    .as_ref()
                    .and_then(|session| session.as_rynk());
                #[cfg(target_arch = "wasm32")]
                let native = None;
                let selected = if step.is_some() {
                    app.keycode_picker.show_macro_settings_view(
                        ui,
                        selected,
                        "macro_grid_settings",
                        memory_use,
                        native,
                        step,
                    )
                } else {
                    app.keycode_picker.show_macro_settings_editor(
                        ui,
                        selected,
                        "macro_grid_settings",
                        memory_use,
                        native,
                    )
                };
                app.keycode_picker.macro_inline_selected = Some(selected);
                false
            },
        );
    }

    pub(super) fn draw_tap_dance_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
    ) {
        let lang = self.app_settings.language;
        self.keycode_picker.language = lang;
        self.keycode_picker.key_legend_layout = self.app_settings.key_legend_layout;
        let steps = if self.keycode_picker.tap_dance_entries.is_empty() {
            &[]
        } else {
            TAP_DANCE_GUIDE_STEPS
        };
        self.draw_guided_feature_editor(
            ui,
            content_rect,
            crate::i18n::tr_catalog(lang, "tap_dance_editor.title"),
            crate::i18n::tr_catalog(lang, "tap_dance_editor.description"),
            steps,
            |app, ui, step| {
                if step.is_some() {
                    app.keycode_picker.show_tap_dance_settings_view(ui, step);
                } else {
                    app.keycode_picker.show_tap_dance_settings_editor(ui);
                }
                false
            },
        );
    }
}
