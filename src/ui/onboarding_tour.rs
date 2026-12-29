use super::*;
use crate::keyboard::KeyBinding;

const PRACTICE_ACTION: u16 = 0x0029; // Esc
const PRACTICE_ORIGINAL: u16 = 0x0039; // Caps Lock

impl EntropyApp {
    pub(super) fn start_onboarding_tour(&mut self, ctx: &egui::Context) {
        self.close_top_dropdowns(ctx);
        if self.layout.is_some() {
            self.main_menu_tab = MainMenuTab::Keyboard;
        }
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        self.tour_state = TourState {
            active: true,
            ..Default::default()
        };
        ctx.request_repaint();
    }

    fn complete_onboarding_tour(&mut self, ctx: &egui::Context) {
        self.tour_state = TourState::default();
        if self.app_settings.onboarding_tour_seen_version < ONBOARDING_TOUR_VERSION {
            self.app_settings.onboarding_tour_seen_version = ONBOARDING_TOUR_AUTO_SHIFT_VERSION;
            save_app_settings(&self.app_settings);
        }
        ctx.request_repaint();
    }

    pub(super) fn maybe_start_onboarding_tour(&mut self, ctx: &egui::Context) {
        if self.tour_state.active
            || self.app_settings.onboarding_tour_seen_version >= ONBOARDING_TOUR_VERSION
            || self.layout.is_none()
            || self.editing_layer.is_some()
            || self.modal_or_popup_open(ctx)
        {
            return;
        }
        self.start_onboarding_tour(ctx);
    }

    pub(super) fn register_tour_target(&mut self, target: TourTarget, rect: egui::Rect) {
        if rect.is_positive() {
            self.tour_target_rects.retain(|(t, _)| *t != target);
            self.tour_target_rects.push((target, rect));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn tour_previews_layout_export(&self) -> bool {
        self.tour_state.active
            && !self.unlock_open
            && !self.vial_unlock_polling
            && ONBOARDING_TOUR_STEPS.get(self.tour_state.step) == Some(&TourStep::Backup)
    }

    fn tour_lesson_available(&self, feature: TutorialFeature) -> bool {
        self.selected_device.is_some()
            && self.tutorial_feature_supported(feature)
            // Use the ordinary Macro entry without triggering its unlock prompt.
            && (feature != TutorialFeature::Macro || !self.is_vial_locked())
    }

    fn open_tour_lesson(&mut self, ctx: &egui::Context, feature: TutorialFeature) {
        if !self.tour_lesson_available(feature) {
            return;
        }
        self.complete_onboarding_tour(ctx);
        match feature {
            TutorialFeature::Macro => self.open_macro_settings_page(),
            TutorialFeature::Autolayer => self.open_application_layouts_page(),
            TutorialFeature::TextExpander => self.open_text_expander_settings_page(),
            _ => return,
        }
        self.replay_feature_tutorial(ctx);
    }

    fn start_tour_practice(&mut self) {
        // This picker only owns a disposable demo. Its result never reaches
        // EntropyApp::apply_picker_results, even with a real device selected.
        let mut picker = KeycodePicker::default();
        picker.language = self.app_settings.language;
        picker.open_regular_key_picker_with_mod_key(false);
        self.tour_state.practice_picker = Some(Box::new(picker));
    }

    fn draw_tour_practice_picker(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.tour_state.practice_picker else {
            return;
        };
        tour_overlay(ctx, None, true, |_, backdrop| {
            if backdrop.clicked() {
                picker.close_from_backdrop();
            }
        });
        picker.show_with_keyboard(
            ctx,
            DeferredPickerDataState::Ready,
            DeferredPickerDataState::Ready,
            None,
        );
        if !picker.is_open() {
            self.tour_state.practice_assigned =
                picker.result.take() == Some(KeyBinding::Vial(PRACTICE_ACTION));
            self.tour_state.practice_picker = None;
            ctx.request_repaint();
        }
    }

    pub(super) fn draw_onboarding_tour(&mut self, ctx: &egui::Context) {
        if !self.tour_state.active
            || self.unlock_open
            || self.vial_unlock_polling
            || self.keycode_picker.has_open_modal()
        {
            return;
        }
        if self.tour_state.practice_picker.is_some() {
            self.draw_tour_practice_picker(ctx);
            return;
        }
        let Some(&step) = ONBOARDING_TOUR_STEPS.get(self.tour_state.step) else {
            self.complete_onboarding_tour(ctx);
            return;
        };
        let last = self.tour_state.step + 1 == ONBOARDING_TOUR_STEPS.len();
        let (target, title, body) = match step {
            TourStep::Device => (
                Some(TourTarget::DeviceSelector),
                "onboarding_tour.device_title",
                "onboarding_tour.device_body",
            ),
            TourStep::Practice => (
                Some(TourTarget::KeyboardArea),
                "onboarding_tour.practice_title",
                "onboarding_tour.practice_body",
            ),
            TourStep::Layers => (
                Some(TourTarget::LayerSwitcher),
                "onboarding_tour.layers_title",
                "onboarding_tour.layers_body",
            ),
            #[cfg(not(target_arch = "wasm32"))]
            TourStep::Backup => (
                Some(TourTarget::ExportLayout),
                "onboarding_tour.backup_title",
                "onboarding_tour.backup_body",
            ),
            TourStep::Explore => (
                None,
                "onboarding_tour.explore_title",
                "onboarding_tour.explore_body",
            ),
        };
        let target = target.and_then(|target| {
            self.tour_target_rects
                .iter()
                .find_map(|&(id, rect)| (id == target).then_some(rect))
        });
        let lang = self.app_settings.language;
        let tr = |key| crate::i18n::tr_catalog(lang, key);
        let fmt =
            |key, variables: &[(&str, &str)]| crate::i18n::tr_catalog_format(lang, key, variables);
        let progress = fmt(
            "onboarding_tour.progress",
            &[
                ("current", &(self.tour_state.step + 1).to_string()),
                ("total", &ONBOARDING_TOUR_STEPS.len().to_string()),
            ],
        );
        use super::layout_device_dropdown::about_device_label;
        let description = match step {
            TourStep::Device => fmt(body, &[("about_entry", about_device_label(lang))]),
            #[cfg(not(target_arch = "wasm32"))]
            TourStep::Backup => {
                use super::layout_device_dropdown::{
                    entlayout_export_label, entlayout_import_label,
                };
                fmt(
                    body,
                    &[
                        ("export_entry", entlayout_export_label(lang)),
                        ("import_entry", entlayout_import_label(lang)),
                    ],
                )
            }
            _ => tr(body).to_owned(),
        };
        let can_go_back = self.tour_state.step > 0;
        let mut action = if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            TourAction::Close
        } else if !ctx.egui_wants_keyboard_input()
            && ctx
                .input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Enter))
        {
            TourAction::Next
        } else if can_go_back
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft))
        {
            TourAction::Back
        } else {
            TourAction::None
        };

        tour_overlay(ctx, target, false, |ui, _| {
            let dark = ui.visuals().dark_mode;
            let desired_height = match step {
                TourStep::Practice => 270.0,
                TourStep::Explore => 296.0,
                _ => 200.0,
            };
            let rect = tour_card_rect(ctx.content_rect(), target, desired_height);
            ui.painter().rect(
                rect,
                18.0,
                app_window_fill(dark),
                Stroke::new(1.0, app_border_color(dark)),
                egui::StrokeKind::Inside,
            );
            let content = rect.shrink2(egui::vec2(18.0, 14.0));
            let footer = egui::Rect::from_min_max(
                egui::pos2(content.left(), content.bottom() - 34.0),
                content.max,
            );
            let body = egui::Rect::from_min_max(
                content.min,
                egui::pos2(content.right(), footer.top() - 8.0),
            );
            crate::ui_style::allocate_ui_at_rect(ui, body, |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                crate::ui_style::modal_scroll_content(ui, body, title, |ui| {
                    ui.label(
                        RichText::new(progress)
                            .size(12.0)
                            .color(app_muted_text(dark)),
                    );
                    ui.add_space(5.0);
                    ui.label(RichText::new(tr(title)).size(20.0).strong());
                    ui.label(RichText::new(&description).size(13.5));
                    match step {
                        TourStep::Practice => {
                            let assigned = self.tour_state.practice_assigned;
                            let note = if assigned {
                                "onboarding_tour.practice_success"
                            } else {
                                "onboarding_tour.practice_demo"
                            };
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                let label = crate::keycode::keycode_label(if assigned {
                                    PRACTICE_ACTION
                                } else {
                                    PRACTICE_ORIGINAL
                                });
                                let key = crate::ui_style::modern_keycap_button(ui, &label, true);
                                key.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, &label)
                                });
                                if key.clicked() {
                                    action = TourAction::Practice;
                                }
                                ui.label(
                                    RichText::new(tr(note))
                                        .size(12.0)
                                        .color(app_muted_text(dark)),
                                );
                            });
                        }
                        TourStep::Explore => {
                            ui.add_space(5.0);
                            let mut available = false;
                            for (feature, key) in [
                                (TutorialFeature::Macro, "onboarding_tour.explore_macro"),
                                (
                                    TutorialFeature::Autolayer,
                                    "onboarding_tour.explore_autolayer",
                                ),
                                (
                                    TutorialFeature::TextExpander,
                                    "onboarding_tour.explore_text_expander",
                                ),
                            ] {
                                if self.tour_lesson_available(feature) {
                                    available = true;
                                    let size = egui::vec2(ui.available_width(), 32.0);
                                    if crate::ui_style::modern_button(ui, tr(key), size, true)
                                        .clicked()
                                    {
                                        action = TourAction::Lesson(feature);
                                    }
                                }
                            }
                            if !available {
                                ui.label(
                                    RichText::new(tr("onboarding_tour.explore_unavailable"))
                                        .size(12.0)
                                        .color(app_muted_text(dark)),
                                );
                            }
                        }
                        _ => {}
                    }
                });
            });
            crate::ui_style::allocate_ui_at_rect(ui, footer, |ui| {
                ui.horizontal(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    let size = egui::vec2(
                        ((footer.width() - 2.0 * gap) / 3.0).min(106.0),
                        footer.height(),
                    );
                    if crate::ui_style::modern_button(ui, tr("onboarding_tour.skip"), size, true)
                        .clicked()
                    {
                        action = TourAction::Close;
                    }
                    ui.add_space((footer.width() - size.x * 3.0 - gap * 3.0).max(0.0));
                    if crate::ui_style::modern_button(
                        ui,
                        tr("onboarding_tour.previous"),
                        size,
                        can_go_back,
                    )
                    .clicked()
                    {
                        action = TourAction::Back;
                    }
                    let forward = tr(if last {
                        "onboarding_tour.done"
                    } else {
                        "onboarding_tour.next"
                    });
                    if crate::ui_style::modern_primary_button_with_font(
                        ui, forward, size, size.x, 12.5, true,
                    )
                    .clicked()
                    {
                        action = TourAction::Next;
                    }
                });
            });
        });
        match action {
            TourAction::Close => self.complete_onboarding_tour(ctx),
            TourAction::Next if last => self.complete_onboarding_tour(ctx),
            TourAction::Next => self.tour_state.step += 1,
            TourAction::Back => self.tour_state.step = self.tour_state.step.saturating_sub(1),
            TourAction::Practice => self.start_tour_practice(),
            TourAction::Lesson(feature) => self.open_tour_lesson(ctx, feature),
            TourAction::None => return,
        }
        ctx.request_repaint();
    }
}

enum TourAction {
    None,
    Back,
    Next,
    Close,
    Practice,
    Lesson(TutorialFeature),
}

fn tour_overlay(
    ctx: &egui::Context,
    target: Option<egui::Rect>,
    behind_picker: bool,
    body: impl FnOnce(&mut egui::Ui, egui::Response),
) {
    let screen = ctx.content_rect();
    let id = egui::Id::unique(("onboarding_tour_overlay", behind_picker));
    let order = if behind_picker {
        egui::Order::Middle
    } else {
        egui::Order::Tooltip
    };
    egui::Area::new(id)
        .order(order)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let backdrop = ui.interact(screen, id.with("input"), Sense::click_and_drag());
            ctx.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
            let dim = Color32::from_black_alpha(if ui.visuals().dark_mode { 176 } else { 128 });
            let p = ui.painter();
            if let Some(hole) = target
                .map(|rect| rect.expand(5.0).intersect(screen))
                .filter(|r| r.is_positive())
            {
                for region in [
                    egui::Rect::from_min_max(screen.min, egui::pos2(screen.right(), hole.top())),
                    egui::Rect::from_min_max(egui::pos2(screen.left(), hole.bottom()), screen.max),
                    egui::Rect::from_min_max(
                        egui::pos2(screen.left(), hole.top()),
                        egui::pos2(hole.left(), hole.bottom()),
                    ),
                    egui::Rect::from_min_max(
                        egui::pos2(hole.right(), hole.top()),
                        egui::pos2(screen.right(), hole.bottom()),
                    ),
                ] {
                    p.rect_filled(region, 0.0, dim);
                }
                p.rect_stroke(
                    hole,
                    3.0,
                    Stroke::new(2.0, app_accent()),
                    egui::StrokeKind::Inside,
                );
            } else {
                p.rect_filled(screen, 0.0, dim);
            }
            body(ui, backdrop);
        });
}

fn tour_card_rect(
    screen: egui::Rect,
    target: Option<egui::Rect>,
    desired_height: f32,
) -> egui::Rect {
    let bounds = screen.shrink(16.0);
    let size = egui::vec2(
        430.0_f32.min(bounds.width()),
        desired_height.min(bounds.height()),
    );
    let centered = bounds.center() - size / 2.0;
    let min = if let Some(t) = target {
        let x = (t.center().x - size.x / 2.0).clamp(bounds.left(), bounds.right() - size.x);
        let y = (t.center().y - size.y / 2.0).clamp(bounds.top(), bounds.bottom() - size.y);
        let gap = 16.0;
        if t.bottom() + gap + size.y <= bounds.bottom() {
            egui::pos2(x, t.bottom() + gap)
        } else if t.top() - gap - size.y >= bounds.top() {
            egui::pos2(x, t.top() - gap - size.y)
        } else if t.right() + gap + size.x <= bounds.right() {
            egui::pos2(t.right() + gap, y)
        } else if t.left() - gap - size.x >= bounds.left() {
            egui::pos2(t.left() - gap - size.x, y)
        } else {
            centered
        }
    } else {
        centered
    };
    egui::Rect::from_min_size(min, size)
}
