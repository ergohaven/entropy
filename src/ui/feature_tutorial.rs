use super::*;

impl EntropyApp {
    pub(super) fn current_tutorial_feature(&self) -> Option<TutorialFeature> {
        let feature = match (self.main_menu_tab, self.settings_tab) {
            (MainMenuTab::Advanced, SettingsTab::KeyOverrides) => TutorialFeature::KeyOverride,
            (MainMenuTab::Advanced, SettingsTab::Combo) => TutorialFeature::Combo,
            (MainMenuTab::Advanced, SettingsTab::Macros) => TutorialFeature::Macro,
            (MainMenuTab::Advanced, SettingsTab::TapDance) => TutorialFeature::TapDance,
            (MainMenuTab::Advanced, SettingsTab::AutoShift) => TutorialFeature::AutoShift,
            (MainMenuTab::Settings, SettingsTab::AltRepeat) => TutorialFeature::AltRepeat,
            (MainMenuTab::Advanced, SettingsTab::ApplicationLayouts) => TutorialFeature::Autolayer,
            (MainMenuTab::Advanced, SettingsTab::TextExpander) => TutorialFeature::TextExpander,
            _ => return None,
        };
        self.tutorial_feature_supported(feature).then_some(feature)
    }

    pub(super) fn tutorial_feature_supported(&self, feature: TutorialFeature) -> bool {
        match feature {
            TutorialFeature::KeyOverride => !self.key_override_entries.is_empty(),
            TutorialFeature::Combo => !self.combo_entries.is_empty(),
            TutorialFeature::Macro => self.keycode_picker.supports_macro && self.keycode_picker.macro_count > 0,
            TutorialFeature::TapDance => self.keycode_picker.supports_tap_dance && !self.keycode_picker.tap_dance_entries.is_empty(),
            TutorialFeature::AltRepeat => !self.alt_repeat_entries.is_empty(),
            TutorialFeature::Autolayer => self.application_layouts_supported(),
            TutorialFeature::TextExpander => true,
            TutorialFeature::AutoShift => self.auto_shift_editor_available(),
        }
    }

    pub(super) fn retain_feature_tutorial_for_page(&mut self) {
        if let Some(tutorial) = self.tour_state.feature {
            if self.current_tutorial_feature() != Some(tutorial.feature) {
                self.tour_state.feature = None;
            }
        }
    }

    /// Explicit replay is independent of the automatic first-run bookkeeping.
    pub(super) fn replay_feature_tutorial(&mut self, ctx: &egui::Context) {
        if let Some(feature) = self.current_tutorial_feature() {
            self.tour_state.feature = Some(FeatureTutorial::new(feature, ctx.input(|i| i.time)));
            ctx.request_repaint();
        }
    }

    /// In-page, read-only introduction. Do not initialize any editor controls or
    /// borrow its write paths, and leave the normal shell/navigation in place.
    pub(super) fn draw_feature_tutorial(&mut self, ui: &mut egui::Ui, content: egui::Rect) -> bool {
        let Some(feature) = self.current_tutorial_feature() else {
            return false;
        };
        if self.tour_state.active
            || self.feature_editor_navigation_blocked(ui.ctx())
            || content.width() < 260.0
            || content.height() < 226.0
        {
            return false;
        }
        let required_tour_version = match feature {
            TutorialFeature::AutoShift => ONBOARDING_TOUR_AUTO_SHIFT_VERSION,
            _ => ONBOARDING_TOUR_VERSION,
        };
        if self.tour_state.feature.is_none()
            && (!self.app_settings.guided_settings_enabled
                || self.app_settings.onboarding_tour_seen_version < required_tour_version
                || self.app_settings.feature_tutorials_seen.is_none_or(|seen| seen & feature as u8 != 0))
        {
            return false;
        }
        let now = ui.input(|input| input.time);
        if self.tour_state.feature.is_none() {
            self.tour_state.feature =
                FeatureTutorial::begin(feature, &mut self.app_settings.feature_tutorials_seen, now);
            let Some(_) = self.tour_state.feature else {
                return false;
            };
            save_app_settings(&self.app_settings);
        }
        let tutorial = self.tour_state.feature.unwrap();
        let action = feature_tutorial_page(
            ui,
            content,
            tutorial,
            self.app_settings.language,
            self.app_settings.reduce_guided_motion,
        );
        match action {
            TutorialAction::Back => self
                .tour_state
                .feature
                .as_mut()
                .unwrap()
                .go_to(tutorial.step.saturating_sub(1), now),
            TutorialAction::Next => self.tour_state.feature.as_mut().unwrap().go_to(
                (tutorial.step + 1).min(tutorial.feature.scene_count() - 1),
                now,
            ),
            TutorialAction::Replay => self.tour_state.feature.as_mut().unwrap().replay(now),
            TutorialAction::Close => self.tour_state.feature = None,
            TutorialAction::Stay => return true,
        }
        ui.ctx().request_repaint();
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TutorialAction {
    Stay,
    Back,
    Next,
    Replay,
    Close,
}

const MACRO_RESULT_HEIGHT: f32 = 44.0;
const MACRO_INTRO_GAP: f32 = 4.0;

fn tutorial_ease(value: f32) -> f32 {
    let t = value.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn feature_tutorial_page(
    ui: &mut egui::Ui,
    content: egui::Rect,
    tutorial: FeatureTutorial,
    lang: crate::i18n::Language,
    reduced_motion: bool,
) -> TutorialAction {
    use super::settings_viewport::{
        draw_step_footer, draw_step_header, step_page_rects, step_page_stage, GuidedStepMotion,
        StepFooterAction,
    };
    use crate::i18n::{tr_catalog as tr, tr_catalog_format};
    use crate::ui_style::ResponsiveMetrics;

    let scene = tutorial.feature.scene(tutorial.step);
    let elapsed = tutorial.elapsed(ui.input(|input| input.time), reduced_motion);
    if elapsed < TUTORIAL_SECONDS {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let program = tutorial.program();
    let (body_bounds, footer) = step_page_rects(content, m, program.is_some());
    let mut stage = step_page_stage(body_bounds, m);
    if program.is_some() {
        // Give the fixed assignment and result room without shrinking the keycaps.
        let minimum_example =
            2.0 * m.settings_keycap_row_height() + m.value(MACRO_RESULT_HEIGHT + MACRO_INTRO_GAP);
        let height = (body_bounds.bottom() - content.top() - minimum_example)
            .clamp(m.value(65.0), m.value(96.0));
        let top = body_bounds
            .top()
            .min(body_bounds.bottom() - minimum_example - height)
            .max(content.top());
        stage.intro.min.y = top;
        stage.intro.max.y = top + height;
        stage.example.min.y = stage.intro.bottom() + m.value(MACRO_INTRO_GAP);
    }
    let total = tutorial.feature.scene_count();
    let number = (tutorial.step + 1).to_string();
    let total_caption = total.to_string();
    let progress = tr_catalog_format(
        lang,
        "feature_tutorial.progress",
        &[("step", &number), ("total", &total_caption)],
    );
    let context = format!("{progress} · {}", tr(lang, "feature_tutorial.demo_only"));
    draw_step_header(
        ui,
        stage.intro,
        &context,
        tr(lang, scene.title),
        tr(lang, scene.body),
        if program.is_some() {
            GuidedStepMotion::default()
        } else {
            GuidedStepMotion::reveal(
                tutorial_ease(elapsed / 0.26),
                tutorial_ease((elapsed - 0.11) / 0.30),
            )
        },
        None,
    );
    let is_macro = program.is_some();
    let mut replay = false;
    if let Some(flow) = tutorial.autolayer_flow() {
        draw_tutorial_flow(ui, stage.example, lang, flow, elapsed);
    } else if let Some(program) = program {
        replay = draw_tutorial_program(
            ui,
            stage.example,
            lang,
            &scene,
            &program,
            elapsed,
            reduced_motion,
        );
    } else {
        draw_tutorial_key_row(ui, stage, lang, &scene, elapsed, reduced_motion);
    }
    let finished = tutorial.step + 1 == total;
    let forward = tr(
        lang,
        if finished {
            "feature_tutorial.to_settings"
        } else {
            "guided_settings.next"
        },
    );
    let links = [
        (!is_macro).then(|| (tr(lang, "feature_tutorial.replay"), !reduced_motion)),
        (!finished).then(|| (tr(lang, "onboarding_tour.skip"), true)),
    ];
    match draw_step_footer(
        ui,
        footer,
        lang,
        forward,
        tutorial.step > 0,
        true,
        true,
        links,
    ) {
        Some(StepFooterAction::Back) => TutorialAction::Back,
        Some(StepFooterAction::Forward) if finished => TutorialAction::Close,
        Some(StepFooterAction::Forward) => TutorialAction::Next,
        Some(StepFooterAction::Link(0)) => TutorialAction::Replay,
        Some(StepFooterAction::Link(1)) => TutorialAction::Close,
        _ if replay => TutorialAction::Replay,
        _ => TutorialAction::Stay,
    }
}

/// Paint-only row for the compact key demonstrations.
fn draw_tutorial_key_row(
    ui: &mut egui::Ui,
    stage: super::settings_viewport::StepStage,
    lang: crate::i18n::Language,
    scene: &TutorialScene,
    elapsed: f32,
    reduced_motion: bool,
) {
    use super::layout_shared::draw_key_label;
    use crate::i18n::tr_catalog;
    use crate::keycode::keycode_label;
    use crate::ui_style::{
        accent, modal_outline_stroke, muted_text, paint_modern_keycap_frame, surface_fill,
        ResponsiveMetrics,
    };
    use egui::{pos2, vec2, FontId, Rect};

    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let center = egui::pos2(stage.example.center().x, stage.control_center_y);
    let stage = stage.example;
    let dark = ui.visuals().dark_mode;
    let muted = muted_text(dark);
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let key_size = m.settings_keycap_size();
    let pitch = key_size.x + m.value(10.0);
    let caption_gap = m.value(12.0);
    let caption_font =
        FontId::proportional(m.value(if scene.keys.is_empty() { 19.0 } else { 14.0 }));
    let caption_width = (stage.width() - m.value(16.0)).max(1.0);
    let layout_caption = |text| {
        painter.layout(
            tr_catalog(lang, text).to_owned(),
            caption_font.clone(),
            muted,
            caption_width,
        )
    };
    // Reserve the same row position whether the caption is hidden, changing or wrapped.
    let caption_height = scene
        .outcomes
        .iter()
        .map(|&(_, text)| layout_caption(text).size().y)
        .fold(0.0_f32, f32::max);
    let caption_offset = if scene.keys.is_empty() {
        -caption_height * 0.5
    } else {
        key_size.y * 0.5 + caption_gap
    };
    let show_caption = stage.bottom() - center.y >= caption_offset + caption_height;

    let paint_frame = |painter: &egui::Painter, rect: Rect, strength: f32| {
        paint_modern_keycap_frame(
            painter,
            rect,
            surface_fill(dark),
            modal_outline_stroke(dark),
        );
        if strength > 0.0 {
            let color = accent();
            paint_modern_keycap_frame(
                painter,
                rect,
                color.gamma_multiply(0.19 * strength),
                Stroke::new(m.value(1.6), color.gamma_multiply(strength)),
            );
        }
    };
    const FADE: f32 = 0.20;
    let replacement_progress = scene
        .outcomes
        .first()
        .map_or(0.0, |&(at, _)| tutorial_ease((elapsed - at) / FADE));
    for (index, key) in scene.keys.iter().enumerate() {
        let visibility = key
            .reveal_at
            .map_or(1.0, |at| tutorial_ease((elapsed - at) / 0.18));
        if visibility <= 0.0 {
            continue;
        }
        let rect = Rect::from_center_size(center + vec2(key.position * pitch, 0.0), key_size);
        let replacement = scene.replacement.filter(|&(target, _)| target == index);
        let morph = replacement.map_or(0.0, |_| replacement_progress);
        let strength = tutorial_press_strength(scene, index, elapsed, reduced_motion);
        let mut key_painter = painter.clone();
        key_painter.set_opacity(ui.opacity() * visibility);
        paint_frame(&key_painter, rect, strength.max(morph * 0.72));

        let travel = key_size.y * 0.09;
        let paint_legend = |usage, opacity, dy| {
            if opacity > 0.0 {
                let mut legend = painter.clone();
                legend.set_opacity(ui.opacity() * visibility * opacity);
                draw_key_label(
                    &legend,
                    rect.translate(vec2(0.0, dy)),
                    &keycode_label(usage),
                    dark,
                    0.0,
                );
            }
        };
        paint_legend(key.usage, 1.0 - morph, -travel * morph);
        if let Some((_, usage)) = replacement {
            paint_legend(usage, morph, travel * (1.0 - morph));
        }
    }

    let active_outcome = scene.outcomes.iter().rev().find(|&&(at, _)| elapsed >= at);
    if let Some(&(at, text)) = active_outcome.filter(|_| show_caption) {
        let mut result = painter.clone();
        result.set_opacity(ui.opacity() * tutorial_ease((elapsed - at) / FADE));
        let caption = layout_caption(text);
        result.galley(
            pos2(center.x - caption.size().x * 0.5, center.y + caption_offset),
            caption,
            muted,
        );
    }
    if let Some(&(_, text)) = scene.outcomes.last() {
        let mut accessible = tr_catalog(lang, scene.title).to_owned();
        accessible.push_str(" · ");
        accessible.push_str(tr_catalog(lang, text));
        ui.interact(
            stage,
            ui.scope_id().with("tutorial_example"),
            egui::Sense::hover(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &accessible));
    }
}

/// Read-only surfaces for an example. No keyboard events, focus, or backend writes.
fn paint_tutorial_surface(ui: &egui::Ui, painter: &egui::Painter, rect: egui::Rect, active: bool) {
    let dark = ui.visuals().dark_mode;
    crate::ui_style::paint_modern_keycap_frame(
        painter,
        rect,
        crate::ui_style::surface_fill(dark),
        if active {
            egui::Stroke::new(1.0, crate::ui_style::accent())
        } else {
            crate::ui_style::modal_outline_stroke(dark)
        },
    );
}

fn draw_tutorial_flow(
    ui: &mut egui::Ui,
    stage: egui::Rect,
    lang: crate::i18n::Language,
    flow: &[super::onboarding_tour_state::TutorialFlowCell],
    elapsed: f32,
) {
    use crate::i18n::tr_catalog;
    use crate::ui_style::{muted_text, ResponsiveMetrics};
    use egui::{pos2, vec2, Align2, FontId, Rect};
    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let clip = stage.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(clip);
    let count = flow.len() as f32;
    let width = stage.width().min(m.value(590.0)) - m.value(10.0);
    let gap = m.value(19.0);
    let cell_width = ((width - gap * (count - 1.0)) / count).max(1.0);
    let left = stage.center().x - width * 0.5;
    let height = stage.height().min(m.value(76.0));
    let muted = muted_text(ui.visuals().dark_mode);
    let mut accessible = String::new();
    for (i, cell) in flow.iter().enumerate() {
        let Some(&(at, text)) = cell.states.iter().rev().find(|&&(at, _)| elapsed >= at) else {
            continue;
        };
        let center = pos2(
            left + (cell_width + gap) * i as f32 + cell_width * 0.5,
            stage.center().y,
        );
        let rect = Rect::from_center_size(center, vec2(cell_width, height));
        let active = at > 0.0 && elapsed - at < 0.42;
        paint_tutorial_surface(ui, &painter, rect, active);
        let label = tr_catalog(lang, cell.label);
        let text = tr_catalog(lang, text);
        let mut y = rect.top() + m.value(10.0);
        for (caption, font, color, gap) in [
            (label, 11.0, muted, 4.0),
            (text, 15.0, ui.visuals().text_color(), 0.0),
        ] {
            let g = painter.layout(
                caption.to_owned(),
                FontId::proportional(m.value(font)),
                color,
                (cell_width - m.value(8.0)).max(1.0),
            );
            let size = g.size();
            painter.galley(pos2(center.x - size.x * 0.5, y), g, color);
            y += size.y + m.value(gap);
        }
        if i + 1 < flow.len() {
            painter.text(
                pos2(rect.right() + gap * 0.5, center.y),
                Align2::CENTER_CENTER,
                "→",
                FontId::proportional(m.value(13.0)),
                muted,
            );
        }
        if !accessible.is_empty() {
            accessible.push_str(" · ");
        }
        accessible.push_str(label);
        accessible.push_str(": ");
        accessible.push_str(text);
    }
    ui.interact(
        stage,
        ui.scope_id().with("tutorial_flow"),
        egui::Sense::hover(),
    )
    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &accessible));
}

fn draw_tutorial_program(
    ui: &mut egui::Ui,
    stage: egui::Rect,
    lang: crate::i18n::Language,
    scene: &TutorialScene,
    program: &super::onboarding_tour_state::TutorialProgram,
    elapsed: f32,
    reduced_motion: bool,
) -> bool {
    use super::onboarding_tour_state::TutorialMacroAction::{Press, Release, Tap, Text};
    use crate::i18n::{tr_catalog, tr_catalog_format};
    use crate::keycode::keycode_label;
    use crate::ui_style::{
        accent, allocate_ui_at_rect, modal_scroll_content_at_offset, modal_scroll_content_width,
        settings_keycap_preview, settings_list_group_heading, settings_list_row_with_tooltip,
        settings_page_list_width, settings_sequence_preview_row, settings_value_control,
        settings_value_label, ResponsiveMetrics,
    };
    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let tr = |key| tr_catalog(lang, key);
    let width = settings_page_list_width(ui).min(stage.width());
    let row_height = m.settings_keycap_row_height();
    let result_height = m.value(MACRO_RESULT_HEIGHT);
    let row_width = modal_scroll_content_width(width);
    if row_width <= 0.0 || stage.height() < row_height + result_height {
        return false;
    }
    let rect = egui::Rect::from_center_size(stage.center(), egui::vec2(width, stage.height()));

    let row_rect = |top, height| {
        egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(row_width, height))
    };
    let mapping = row_rect(rect.top(), row_height);
    let heading_height = m.value(22.0);
    let action_height = |action| match action {
        Text(_) => m.settings_row_height(),
        _ => row_height,
    };
    let natural_height = heading_height
        + program
            .steps
            .iter()
            .map(|step| action_height(step.action))
            .sum::<f32>();
    let result = row_rect(
        (mapping.bottom() + natural_height).min(rect.bottom() - result_height),
        result_height,
    );
    let sequence = egui::Rect::from_min_max(
        egui::pos2(rect.left(), mapping.bottom()),
        egui::pos2(rect.right(), result.top()),
    );
    let completed = program.steps.partition_point(|step| step.at <= elapsed);
    let playing = !reduced_motion && elapsed < TUTORIAL_SECONDS - 0.22;
    let active = if playing {
        completed.checked_sub(1)
    } else {
        None
    };
    let follow_offset = playing.then(|| {
        active.map_or(0.0, |index| {
            let top = heading_height
                + program.steps[..index]
                    .iter()
                    .map(|step| action_height(step.action))
                    .sum::<f32>();
            let center = top + action_height(program.steps[index].action) / 2.0;
            (center - sequence.height() / 2.0)
                .clamp(0.0, (natural_height - sequence.height()).max(0.0))
        })
    });
    let preview = program.steps[..completed]
        .iter()
        .rev()
        .find_map(|step| step.outcome)
        .unwrap_or(program.initial);
    let label = scene
        .keys
        .first()
        .map_or_else(String::new, |key| keycode_label(key.usage));
    let assignment = tr_catalog_format(
        lang,
        "feature_tutorial.macro_assignment",
        &[("macro", &label)],
    );
    ui.push_id(("tutorial_macro", program.slot), |ui| {
        allocate_ui_at_rect(ui, mapping, |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(mapping));
            settings_list_row_with_tooltip(
                ui,
                row_width,
                row_height,
                &assignment,
                true,
                Some(tr("feature_tutorial.macro_assigned_key_help")),
                m.settings_keycap_size().x,
                |ui| {
                    settings_keycap_preview(
                        ui,
                        &label,
                        tutorial_press_strength(scene, 0, elapsed, false) > 0.0,
                    );
                },
            );
        });
        if sequence.height() > 0.0 {
            modal_scroll_content_at_offset(ui, sequence, "macro_recipe", follow_offset, |ui| {
                let width = ui.available_width();
                ui.spacing_mut().item_spacing.y = 0.0;
                settings_list_group_heading(
                    ui,
                    width,
                    heading_height,
                    tr("macro_editor.group_sequence"),
                )
                .on_hover_text(tr("macro_editor.group_sequence_help"));
                for (index, step) in program.steps.iter().enumerate() {
                    let action = step.action;
                    let (name, tooltip, key) = match action {
                        Text(_) => (
                            "macro_editor.text",
                            "macro_editor.types_text_characters_one_by_one",
                            None,
                        ),
                        Tap(key) => (
                            "macro_editor.tap",
                            "macro_editor.press_and_release_a_key",
                            Some(key),
                        ),
                        Press(key) => (
                            "macro_editor.down",
                            "macro_editor.press_a_key_hold_until_up",
                            Some(key),
                        ),
                        Release(key) => (
                            "macro_editor.up",
                            "macro_editor.release_a_previously_pressed_key",
                            Some(key),
                        ),
                    };
                    let highlighted = active == Some(index);
                    let height = action_height(action);
                    settings_sequence_preview_row(
                        ui,
                        width,
                        height,
                        index + 1,
                        tr(name),
                        tr(tooltip),
                        |ui, value_width| {
                            if let Some(key) = key {
                                settings_value_control(ui, m.settings_keycap_size().x, |ui| {
                                    settings_keycap_preview(ui, &keycode_label(key), highlighted);
                                });
                            } else {
                                let value = match action {
                                    Text(value) => tr(value),
                                    _ => unreachable!(),
                                };
                                let color = if highlighted {
                                    accent()
                                } else {
                                    ui.visuals().text_color()
                                };
                                let rich = egui::RichText::new(value)
                                    .size(m.settings_control_font_size())
                                    .color(color);
                                settings_value_control(
                                    ui,
                                    m.settings_control_width().min(value_width),
                                    |ui| {
                                        settings_value_label(ui, rich).on_hover_text(value);
                                    },
                                );
                            }
                        },
                    );
                }
            });
        }
        let caption = tr_catalog_format(
            lang,
            "feature_tutorial.macro_result",
            &[("macro", &label)],
        );
        draw_tutorial_macro_result(
            ui,
            result,
            &caption,
            tr(preview.text),
            preview.cursor,
            (!reduced_motion).then(|| tr("feature_tutorial.macro_replay")),
        )
    })
    .inner
}

fn draw_tutorial_macro_result(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    caption: &str,
    value: &str,
    cursor: Option<super::onboarding_tour_state::TutorialMacroCursor>,
    run: Option<&str>,
) -> bool {
    use super::onboarding_tour_state::TutorialMacroCursor::{At, SelectSuffix};
    use crate::ui_style::{
        allocate_ui_at_rect, border_color, modern_content_button_size,
        modern_quiet_button_with_font, muted_text, ResponsiveMetrics,
    };
    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let separator = border_color(ui.visuals().dark_mode);
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, separator),
    );
    let font = m.settings_control_font_size();
    let button = run.map(|label| {
        let size = modern_content_button_size(
            ui,
            label,
            m.settings_control_height(),
            font,
            0.0,
            rect.width() * 0.53,
        );
        egui::Rect::from_center_size(
            egui::pos2(rect.right() - size.x * 0.5, rect.center().y),
            size,
        )
    });
    let right = button.map_or(rect.right(), |button| button.left() - m.value(4.0));
    let output = egui::Rect::from_min_max(
        rect.min + egui::vec2(m.value(2.0), m.value(4.0)),
        egui::pos2(right, rect.bottom()),
    );
    allocate_ui_at_rect(ui, output, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(output));
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = m.value(1.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(caption)
                        .size(m.value(12.0))
                        .strong()
                        .color(muted_text(ui.visuals().dark_mode)),
                )
                .truncate(),
            );
            let color = ui.visuals().text_color();
            let font = if cursor.is_some() {
                egui::FontId::monospace(m.value(14.0))
            } else {
                egui::FontId::proportional(m.value(14.0))
            };
            let mut galley = ui.painter().layout_no_wrap(value.to_owned(), font, color);
            let (line, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, value));
            if let Some(cursor) = cursor {
                use egui::text::{CCursor, CCursorRange};
                let range = match cursor {
                    At(index) => CCursorRange::one(CCursor::new(index)),
                    SelectSuffix(count) => {
                        let end = value.chars().count();
                        CCursorRange::two(
                            CCursor::new(end.saturating_sub(count)),
                            CCursor::new(end),
                        )
                    }
                };
                if let Some(cursor) = range.single() {
                    let caret = galley.pos_from_cursor(cursor).translate(line.min.to_vec2());
                    ui.painter().line_segment(
                        [caret.left_top(), caret.left_bottom()],
                        ui.visuals().text_cursor.stroke,
                    );
                } else {
                    egui::text_selection::visuals::paint_text_selection(
                        &mut galley,
                        ui.visuals(),
                        &range,
                        None,
                    );
                }
            }
            ui.painter().galley(line.min, galley, color);
        });
    });
    run.zip(button).is_some_and(|(label, button)| {
        allocate_ui_at_rect(ui, button, |ui| {
            let response = modern_quiet_button_with_font(ui, label, button.size(), font, true);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            response.clicked()
        })
        .inner
    })
}

fn tutorial_press_strength(scene: &TutorialScene, role: usize, elapsed: f32, reduced: bool) -> f32 {
    let strength = scene
        .presses
        .iter()
        .filter(|(index, _, _)| *index == role)
        .map(|(_, start, end)| {
            tutorial_ease((elapsed - start) / 0.08) * (1.0 - tutorial_ease((elapsed - end) / 0.19))
        })
        .fold(0.0_f32, f32::max);
    if reduced {
        strength.max(0.42)
    } else {
        strength
    }
}
