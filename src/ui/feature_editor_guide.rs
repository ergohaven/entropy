use super::*;

pub(crate) struct FeatureEditorGuideStep {
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) layout: GuidedStepLayout,
}

pub(super) fn feature_editor_guide_id(feature: TutorialFeature) -> egui::Id {
    egui::Id::unique(("feature_editor_guide", feature as u8))
}

impl EntropyApp {
    /// A page change resets presentation only. The same page's lesson or full
    /// view is not a page change, so the existing cursor and selection survive.
    pub(super) fn observe_feature_editor(&self, ctx: &egui::Context) {
        let current = self.current_tutorial_feature();
        let route = egui::Id::unique("active_feature_editor_route");
        ctx.data_mut(|data| {
            let previous = data.get_temp::<TutorialFeature>(route);
            if previous != current {
                if let Some(feature) = current {
                    data.remove_temp::<GuidedSettingsView>(feature_editor_guide_id(feature));
                    data.insert_temp(route, feature);
                } else {
                    data.remove::<TutorialFeature>(route);
                }
            }
        });
    }

    pub(super) fn feature_editor_navigation_blocked(&self, ctx: &egui::Context) -> bool {
        #[cfg(target_os = "linux")]
        if self.text_expander_ibus_modal.is_some() {
            return true;
        }
        self.modal_or_popup_open(ctx)
    }

    pub(super) fn draw_full_feature_editor_links(
        &mut self,
        ui: &mut egui::Ui,
        links: egui::Rect,
        view: &mut GuidedSettingsView,
    ) {
        let language = self.app_settings.language;
        let tr = |key| crate::i18n::tr_catalog(language, key);
        let navigation_enabled = !self.feature_editor_navigation_blocked(ui.ctx());
        match draw_step_links(
            ui,
            links,
            navigation_enabled,
            [
                Some((tr("guided_settings.resume"), true)),
                Some((tr("guided_settings.show_tutorial"), true)),
            ],
        ) {
            Some(0) => {
                view.show_all = false;
                ui.ctx().request_repaint();
            }
            Some(1) => self.replay_feature_tutorial(ui.ctx()),
            _ => {}
        }
    }

    pub(super) fn draw_guided_feature_editor(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
        title: &str,
        description: &str,
        steps: &[FeatureEditorGuideStep],
        body: impl FnOnce(&mut Self, &mut egui::Ui, Option<usize>) -> bool,
    ) -> bool {
        let feature = self
            .current_tutorial_feature()
            .filter(|_| self.app_settings.guided_settings_enabled && !steps.is_empty());
        let lang = self.app_settings.language;
        let tr = |key| crate::i18n::tr_catalog(lang, key);
        let Some(feature) = feature else {
            return settings_page(ui, content_rect, title, description, |ui| {
                body(self, ui, None)
            })
            .inner;
        };
        let id = feature_editor_guide_id(feature);
        let mut view = ui
            .ctx()
            .data_mut(|data| data.get_temp::<GuidedSettingsView>(id).unwrap_or_default());
        view.step = view.step.min(steps.len() - 1);
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let previously_blocked = self.feature_editor_navigation_blocked(ui.ctx());
        let mut hovered = false;
        if view.show_all {
            let (full_hovered, links) =
                full_feature_editor_page(ui, content_rect, title, description, |ui| {
                    body(self, ui, None)
                });
            hovered = full_hovered;
            self.draw_full_feature_editor_links(ui, links, &mut view);
        } else {
            let step = &steps[view.step];
            let (body_rect, footer) = step.layout.page_rects(content_rect, metrics);
            let stage = step_page_stage(body_rect, metrics);
            let reduced =
                self.app_settings.reduce_guided_motion || ui.style().animation_time <= 0.0;
            let motion = view.motion(ui.ctx(), reduced);
            let outgoing = motion
                .outgoing_step()
                .and_then(|index| steps.get(index))
                .map(|step| (tr(step.title), tr(step.description)));
            settings_guided_header(
                ui,
                stage.intro,
                lang,
                title,
                view.step,
                steps.len(),
                tr(step.title),
                tr(step.description),
                motion,
                outgoing,
            );
            settings_guided_page(ui, body_rect, stage, |ui| {
                if step.layout.is_single_row() {
                    align_guided_control_row(
                        ui,
                        stage.control_center_y,
                        metrics.settings_keycap_row_height(),
                    );
                }
                if matches!(step.layout, GuidedStepLayout::Scrollable) {
                    // Editor-managed lists need finite height for their fixed inner actions.
                    hovered = body(self, ui, Some(view.step));
                    return;
                }
                let height = ui.available_height().max(0.0);
                let width = ui.available_width();
                let (viewport, _) =
                    ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
                crate::ui_style::allocate_ui_at_rect(ui, viewport, |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(viewport));
                    egui::ScrollArea::vertical()
                        .id_salt((id, view.step))
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            hovered = body(self, ui, Some(view.step));
                        });
                });
            });
            let caption = if view.step + 1 == steps.len() {
                "guided_settings.done"
            } else {
                "guided_settings.next"
            };
            let navigation_enabled =
                !previously_blocked && !self.feature_editor_navigation_blocked(ui.ctx());
            if let Some(action) = settings_guided_actions(
                ui,
                lang,
                tr(caption),
                view.step > 0,
                true,
                navigation_enabled,
                footer,
            ) {
                if matches!(action, GuidedSettingsAction::ShowTutorial) {
                    self.replay_feature_tutorial(ui.ctx());
                } else {
                    view.apply(action, steps.len(), true, ui.input(|input| input.time));
                    ui.ctx().request_repaint();
                }
            }
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, view));
        hovered
    }
}
