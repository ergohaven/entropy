use super::*;

pub(crate) struct SettingsPageResponse<R> {
    pub(crate) inner: R,
    pub(crate) header_response: egui::Response,
}

/// Shared Config/Advanced page frame. Pages provide content, never their own
/// title offsets or a second available-height calculation. Specialized editors
/// retain their contents inside the same navigation/content bounds.
pub(crate) fn settings_page<R>(
    ui: &mut egui::Ui,
    content_rect: egui::Rect,
    title: &str,
    description: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> SettingsPageResponse<R> {
    settings_page_with_stack(
        ui,
        content_rect,
        title,
        description,
        Default::default(),
        add_contents,
    )
}

fn settings_page_with_stack<R>(
    ui: &mut egui::Ui,
    content_rect: egui::Rect,
    title: &str,
    description: &str,
    stack: egui::UiStackInfo,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> SettingsPageResponse<R> {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let builder = egui::UiBuilder::new()
        .max_rect(content_rect)
        .ui_stack_info(stack);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(content_rect));
        ui.vertical_centered(|ui| {
            ui.add_space(metrics.value(18.0));
            let header_response = crate::ui_style::settings_section_header(ui, title, description);
            ui.add_space(metrics.value(24.0));
            SettingsPageResponse {
                inner: add_contents(ui),
                header_response,
            }
        })
        .inner
    })
    .inner
}

/// Presentation-only cursor shared by settings pages with a guided view.
/// Leaving the guide does not reset the step or change an editor's values.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GuidedSettingsView {
    pub(crate) step: usize,
    pub(crate) show_all: bool,
    transition: Option<GuidedStepTransition>,
}

#[derive(Clone, Copy)]
pub(crate) enum GuidedSettingsAction {
    Back,
    Next,
    ShowAll,
    ShowTutorial,
}

impl GuidedSettingsView {
    pub(crate) fn apply(
        &mut self,
        action: GuidedSettingsAction,
        count: usize,
        can_advance: bool,
        now: f64,
    ) {
        let previous = self.step;
        match action {
            GuidedSettingsAction::Back => self.step = self.step.saturating_sub(1),
            GuidedSettingsAction::Next if can_advance => {
                if self.step + 1 < count {
                    self.step += 1;
                } else {
                    self.show_all = true;
                }
            }
            GuidedSettingsAction::ShowAll => self.show_all = true,
            GuidedSettingsAction::Next | GuidedSettingsAction::ShowTutorial => {}
        }
        if self.show_all {
            self.transition = None;
        } else if previous != self.step {
            let visible = GuidedStepMotion::sample(self.transition, now, false);
            self.transition = Some(GuidedStepTransition {
                started: now,
                previous,
                direction: if self.step > previous { 1.0 } else { -1.0 },
                from_title_alpha: visible.title_alpha,
                from_description_alpha: visible.description_alpha,
                from_title_offset: visible.title_offset,
                from_description_offset: visible.description_offset,
            });
        }
    }

    pub(crate) fn motion(&self, ctx: &egui::Context, reduced: bool) -> GuidedStepMotion {
        let now = ctx.input(|i| i.time);
        let motion = GuidedStepMotion::sample(self.transition, now, reduced);
        if motion.title_alpha < 1.0 || motion.description_alpha < 1.0 {
            ctx.request_repaint();
        }
        motion
    }
}

const GUIDE_STEP_SECONDS: f64 = 0.44;
const GUIDE_TEXT_EXIT_SECONDS: f64 = 0.13;
const GUIDE_TITLE_START: f64 = 0.09;
const GUIDE_TITLE_END: f64 = 0.34;
const GUIDE_DESCRIPTION_START: f64 = 0.19;
const GUIDE_SELECTION_SECONDS: f64 = 0.48;

#[derive(Clone, Copy, Debug)]
struct GuidedStepTransition {
    started: f64,
    previous: usize,
    direction: f32,
    from_title_alpha: f32,
    from_description_alpha: f32,
    from_title_offset: f32,
    from_description_offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GuidedStepMotion {
    title_alpha: f32,
    description_alpha: f32,
    title_offset: f32,
    description_offset: f32,
    previous: Option<usize>,
    outgoing_title_alpha: f32,
    outgoing_description_alpha: f32,
    outgoing_title_offset: f32,
    outgoing_description_offset: f32,
}

impl Default for GuidedStepMotion {
    fn default() -> Self {
        Self {
            title_alpha: 1.0,
            description_alpha: 1.0,
            title_offset: 0.0,
            description_offset: 0.0,
            previous: None,
            outgoing_title_alpha: 0.0,
            outgoing_description_alpha: 0.0,
            outgoing_title_offset: 0.0,
            outgoing_description_offset: 0.0,
        }
    }
}

impl GuidedStepMotion {
    pub(crate) fn outgoing_step(self) -> Option<usize> {
        self.previous
            .filter(|_| self.outgoing_title_alpha > 0.0 || self.outgoing_description_alpha > 0.0)
    }

    pub(crate) fn reveal(title_alpha: f32, description_alpha: f32) -> Self {
        Self {
            title_alpha,
            description_alpha,
            ..Self::default()
        }
    }

    fn sample(transition: Option<GuidedStepTransition>, now: f64, reduced: bool) -> Self {
        let Some(transition) = transition.filter(|_| !reduced) else {
            return Self::default();
        };
        let elapsed = now - transition.started;
        if elapsed >= GUIDE_STEP_SECONDS {
            return Self::default();
        }
        let ease = |start: f64, end: f64| {
            let t = ((elapsed - start) / (end - start)).clamp(0.0, 1.0) as f32;
            t * t * (3.0 - 2.0 * t)
        };
        let exit = ease(0.0, GUIDE_TEXT_EXIT_SECONDS);
        let title = ease(GUIDE_TITLE_START, GUIDE_TITLE_END);
        let description = ease(GUIDE_DESCRIPTION_START, GUIDE_STEP_SECONDS);
        Self {
            title_alpha: title,
            description_alpha: description,
            title_offset: transition.direction * 6.0 * (1.0 - title),
            description_offset: transition.direction * 3.0 * (1.0 - description),
            previous: Some(transition.previous),
            outgoing_title_alpha: transition.from_title_alpha * (1.0 - exit),
            outgoing_description_alpha: transition.from_description_alpha * (1.0 - exit),
            outgoing_title_offset: transition.from_title_offset - transition.direction * 4.0 * exit,
            outgoing_description_offset: transition.from_description_offset
                - transition.direction * 3.0 * exit,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct GuidedControlFeedback {
    strength: f32,
    reduced: bool,
}

/// The observation exists only for visual feedback, not as a second editor
/// state. A new step/slot starts with no pulse. Never compare label strings.
#[derive(Clone)]
pub(crate) struct GuidedSelection<T> {
    scope: (usize, usize),
    value: T,
    pulse: Option<f64>,
}

impl<T: PartialEq> GuidedSelection<T> {
    fn observe(previous: Option<Self>, scope: (usize, usize), value: T, now: f64) -> Self {
        let pulse = previous.filter(|old| old.scope == scope).and_then(|old| {
            if old.value != value {
                Some(now)
            } else {
                old.pulse
            }
        });
        Self {
            scope,
            value,
            pulse,
        }
    }

    fn feedback(&self, now: f64, reduced: bool) -> GuidedControlFeedback {
        let Some(started) = self.pulse else {
            return GuidedControlFeedback::default();
        };
        let progress = ((now - started) / GUIDE_SELECTION_SECONDS).clamp(0.0, 1.0) as f32;
        let strength = if progress >= 1.0 {
            0.0
        } else if reduced {
            0.78
        } else {
            1.0 - progress.powi(2)
        };
        GuidedControlFeedback { strength, reduced }
    }
}

pub(crate) fn settings_guided_selection_feedback<T: PartialEq + Clone + Send + Sync + 'static>(
    ctx: &egui::Context,
    id: egui::Id,
    scope: (usize, usize),
    value: T,
    reduced: bool,
) -> GuidedControlFeedback {
    let now = ctx.input(|i| i.time);
    let state = ctx.data_mut(|data| {
        let state =
            GuidedSelection::observe(data.get_temp::<GuidedSelection<T>>(id), scope, value, now);
        let feedback = state.feedback(now, reduced);
        data.insert_temp(id, state);
        feedback
    });
    if state.strength > 0.0 {
        if reduced {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(GUIDE_SELECTION_SECONDS));
        } else {
            ctx.request_repaint();
        }
    }
    state
}

pub(crate) fn settings_guided_feedback_outline(
    ui: &egui::Ui,
    rect: egui::Rect,
    feedback: GuidedControlFeedback,
) {
    if feedback.strength <= 0.0 {
        return;
    }
    let accent = crate::ui_style::accent();
    if feedback.reduced {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            9.0,
            egui::Stroke::new(2.0, accent.gamma_multiply(feedback.strength)),
            egui::StrokeKind::Inside,
        );
    } else {
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        ui.painter().add(
            egui::epaint::RectShape::stroke(
                rect.expand(metrics.value(1.0)),
                10.0,
                egui::Stroke::new(
                    metrics.value(2.6),
                    accent.gamma_multiply(0.85 * feedback.strength),
                ),
                egui::StrokeKind::Middle,
            )
            .with_blur_width(metrics.value(5.0)),
        );
    }
}

fn settings_guided_paint_copy(
    ui: &egui::Ui,
    pos: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
    alpha: f32,
    offset: f32,
) {
    let mut painter = ui.painter().clone();
    painter.set_opacity(ui.opacity() * alpha);
    painter.galley(
        pos + egui::vec2(0.0, offset),
        galley,
        ui.visuals().text_color(),
    );
}

/// Lay out the guided column inside the bounded step body, without painting
/// the full editor's title or stretching a single control across the list.
pub(crate) fn settings_guided_page(
    ui: &mut egui::Ui,
    content_rect: egui::Rect,
    stage: StepStage,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let rect = egui::Rect::from_min_max(
        stage.intro.left_bottom(),
        egui::pos2(stage.intro.right(), content_rect.bottom()),
    );
    crate::ui_style::allocate_ui_at_rect(ui, rect, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(content_rect));
        ui.set_width(rect.width());
        add_contents(ui);
    });
}

pub(crate) fn settings_guided_header(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    language: crate::i18n::Language,
    context: &str,
    index: usize,
    total: usize,
    title: &str,
    description: &str,
    motion: GuidedStepMotion,
    outgoing: Option<(&str, &str)>,
) {
    let index_text = (index + 1).to_string();
    let total_text = total.to_string();
    let progress = crate::i18n::tr_catalog_format(
        language,
        "guided_settings.progress",
        &[("step", &index_text), ("total", &total_text)],
    );
    let context = if context.is_empty() {
        progress
    } else {
        format!("{context} · {progress}")
    };
    draw_step_header(ui, rect, &context, title, description, motion, outgoing);
}

/// The same three text slots for setup steps and tutorial scenes. Row origins
/// depend on the shared bounds and font metrics, never on a particular copy.
pub(crate) fn draw_step_header(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    context: &str,
    title: &str,
    description: &str,
    motion: GuidedStepMotion,
    outgoing: Option<(&str, &str)>,
) {
    let m = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let short = rect.height() < m.value(86.0);
    let narrow = rect.width() < m.value(480.0);
    let title_size = if short {
        22.0
    } else if narrow {
        27.0
    } else {
        32.0
    };
    let sizes = [m.value(13.0), m.value(title_size), m.value(14.0)];
    let heights =
        ui.fonts_mut(|fonts| sizes.map(|size| fonts.row_height(&egui::FontId::proportional(size))));
    let gaps = [
        m.value(if short { 3.0 } else { 10.0 }),
        m.value(if short { 2.0 } else { 5.0 }),
    ];
    let mut remaining = rect.height() - heights.iter().sum::<f32>() - gaps.iter().sum::<f32>();
    let mut rows = [1, 1, 1];
    // Reserve room for a second description line first. On narrow windows
    // use any remaining room for a wrapped heading or the context text.
    for i in [2, 1, 0] {
        if (i == 2 || narrow) && remaining >= heights[i] {
            remaining -= heights[i];
            rows[i] = 2;
        }
    }
    let muted = crate::ui_style::muted_text(ui.visuals().dark_mode);
    let copy = [context, title, description];
    let fades = [
        (1.0, 0.0),
        (motion.title_alpha, motion.title_offset),
        (motion.description_alpha, motion.description_offset),
    ];
    let old = outgoing.map(|(title, description)| {
        [
            ("", 0.0, 0.0),
            (
                title,
                motion.outgoing_title_alpha,
                motion.outgoing_title_offset,
            ),
            (
                description,
                motion.outgoing_description_alpha,
                motion.outgoing_description_offset,
            ),
        ]
    });
    let mut top = rect.top();
    for i in 0..3 {
        let line_height = heights[i] * rows[i] as f32;
        let line = egui::Rect::from_min_size(
            egui::pos2(rect.left(), top),
            egui::vec2(rect.width(), line_height),
        );
        let mut line_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("step_header", i))
                .max_rect(line)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        line_ui.set_clip_rect(ui.clip_rect().intersect(rect));
        let layout = |ui: &egui::Ui, text: &str| {
            let rich = egui::RichText::new(text).size(sizes[i]);
            let rich = if i == 1 {
                rich.strong()
            } else {
                rich.color(muted)
            };
            let mut job =
                std::sync::Arc::unwrap_or_clone(egui::WidgetText::from(rich).into_layout_job(
                    ui.style(),
                    egui::FontSelection::Default,
                    ui.text_valign(),
                ));
            job.wrap.max_width = line.width();
            job.wrap.max_rows = rows[i];
            job.halign = egui::Align::Center;
            ui.painter().layout_job(job)
        };
        if let Some((text, alpha, offset)) =
            old.map(|old| old[i]).filter(|(_, alpha, _)| *alpha > 0.0)
        {
            // Outgoing words share the same position but have no widget or hit target.
            let galley = layout(&line_ui, text);
            settings_guided_paint_copy(&line_ui, line.center_top(), galley, alpha, m.value(offset));
        }
        let galley = layout(&line_ui, copy[i]);
        let (alpha, offset) = fades[i];
        let label = egui::Label::new(galley).selectable(false);
        if alpha == 1.0 && offset == 0.0 {
            line_ui.add(label);
        } else {
            let (pos, galley, response) = label.layout_in_ui(&mut line_ui);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, line_ui.is_enabled(), galley.text())
            });
            if alpha > 0.0 {
                settings_guided_paint_copy(&line_ui, pos, galley, alpha, m.value(offset));
            }
        }
        top += line_height + gaps.get(i).copied().unwrap_or_default();
    }
}

/// Move the first (focused) row to the shared stage anchor. When a wrapped
/// header leaves too little room, keep the row below it instead of overlapping.
pub(crate) fn align_guided_control_row(ui: &mut egui::Ui, center_y: f32, row_height: f32) {
    let gap = center_y - row_height * 0.5 - ui.next_widget_position().y;
    if gap > 0.0 {
        ui.add_space(gap);
    }
}

/// Place a single existing control on the center line, with no row label or
/// separator. Multi-control steps keep the standard labeled list instead.
pub(crate) fn settings_guided_value_row(
    ui: &mut egui::Ui,
    width: f32,
    row_height: f32,
    size: egui::Vec2,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    let (row, _) = ui.allocate_exact_size(egui::vec2(width, row_height), egui::Sense::hover());
    let rect = egui::Rect::from_center_size(row.center(), size);
    crate::ui_style::allocate_ui_at_rect(ui, rect, |ui| {
        ui.set_min_size(size);
        ui.with_layout(
            egui::Layout::left_to_right(egui::Align::Center),
            add_control,
        );
    });
}

const STEP_BODY_GAP: f32 = 15.0;
const STEP_BUTTON_HEIGHT: f32 = 38.0;
const STEP_LINK_GAP: f32 = 9.0;
const STEP_LINK_HEIGHT: f32 = 24.0;
const STEP_BOTTOM_INSET: f32 = 8.0;
const STEP_MAX_HEIGHT: f32 = 432.0;
const STEP_CONTROL_CENTER: f32 = 188.0;

/// Control alignment and footer height are separate layout decisions.
#[derive(Clone, Copy)]
pub(crate) enum GuidedStepLayout {
    Rows(usize),
    /// A fixed list with an exact rendered row stride, including spacing.
    MeasuredRows { count: usize, row_height: f32 },
    Scrollable,
}

impl GuidedStepLayout {
    pub(crate) fn is_single_row(self) -> bool {
        matches!(self, Self::Rows(1) | Self::MeasuredRows { count: 1, .. })
    }

    pub(crate) fn page_rects(
        self,
        content: egui::Rect,
        metrics: crate::ui_style::ResponsiveMetrics,
    ) -> (egui::Rect, egui::Rect) {
        let space = match self {
            Self::Rows(3..) | Self::Scrollable => StepBodySpace::Fill,
            Self::MeasuredRows { count, row_height } if count > 2 => {
                StepBodySpace::FitRows(count as f32 * row_height)
            }
            _ => StepBodySpace::Compact,
        };
        bounded_step_page_rects(content, metrics, space)
    }
}

enum StepBodySpace {
    Compact,
    FitRows(f32),
    Fill,
}

/// Center a bounded composition before measuring step content. Expanded
/// steps keep the header origin but gain room above the shell footer.
pub(crate) fn step_page_rects(
    content: egui::Rect,
    metrics: crate::ui_style::ResponsiveMetrics,
    expand_body: bool,
) -> (egui::Rect, egui::Rect) {
    let space = if expand_body {
        StepBodySpace::Fill
    } else {
        StepBodySpace::Compact
    };
    bounded_step_page_rects(content, metrics, space)
}

fn bounded_step_page_rects(
    content: egui::Rect,
    metrics: crate::ui_style::ResponsiveMetrics,
    space: StepBodySpace,
) -> (egui::Rect, egui::Rect) {
    let compact = egui::Rect::from_center_size(
        content.center(),
        egui::vec2(
            content.width(),
            content.height().min(metrics.value(STEP_MAX_HEIGHT)),
        ),
    );
    let inset = metrics.value(STEP_BOTTOM_INSET);
    let footer_height = metrics.value(STEP_BUTTON_HEIGHT + STEP_LINK_GAP + STEP_LINK_HEIGHT);
    let gap = metrics.value(STEP_BODY_GAP);
    let compact_bottom = compact.bottom() - inset;
    let lower_limit = content.bottom() - inset;
    let body_for_footer = |bottom: f32| {
        egui::Rect::from_min_max(
            compact.min,
            egui::pos2(
                content.right(),
                (bottom - footer_height - gap).max(compact.top()),
            ),
        )
    };
    let footer_bottom = match space {
        StepBodySpace::Compact => compact_bottom,
        StepBodySpace::Fill => lower_limit,
        StepBodySpace::FitRows(height) => {
            // Hold the intro in place and extend only enough for the measured list.
            let rows_top = step_page_stage(body_for_footer(compact_bottom), metrics)
                .intro
                .bottom();
            (rows_top + height + gap + footer_height)
                .max(compact_bottom)
                .min(lower_limit)
        }
    };
    let footer_top = footer_bottom - footer_height;
    let body = body_for_footer(footer_bottom);
    let footer = egui::Rect::from_min_max(
        egui::pos2(content.left(), footer_top),
        egui::pos2(content.right(), footer_bottom),
    );
    (body, footer)
}

#[derive(Clone, Copy)]
pub(crate) struct StepStage {
    pub(crate) intro: egui::Rect,
    pub(crate) example: egui::Rect,
    pub(crate) control_center_y: f32,
}

/// The tutorial intro and example area, plus the common key/control center.
/// Keep that anchor independent of the current caption and actual header ink.
pub(crate) fn step_page_stage(
    bounds: egui::Rect,
    m: crate::ui_style::ResponsiveMetrics,
) -> StepStage {
    let body = egui::Rect::from_center_size(
        bounds.center(),
        egui::vec2(bounds.width().min(m.value(900.0)), bounds.height()),
    );
    let row_half = m.settings_keycap_row_height() * 0.5;
    let center_y = (body.top() + m.value(STEP_CONTROL_CENTER))
        .min((body.bottom() - row_half).max(body.center().y));
    let intro_bottom =
        (center_y - m.settings_keycap_size().y * 0.5 - m.value(10.0)).max(body.top());
    let header_height = (intro_bottom - body.top()).min(m.value(122.0));
    let header_width = (bounds.width() * 0.61)
        .clamp(m.value(460.0), m.value(616.0))
        .min(bounds.width());
    let intro = egui::Rect::from_center_size(
        egui::pos2(body.center().x, intro_bottom - header_height / 2.0),
        egui::vec2(header_width, header_height),
    );
    let stage = egui::Rect::from_min_max(egui::pos2(body.left(), intro.bottom()), body.max);
    StepStage {
        intro,
        example: stage,
        control_center_y: center_y,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepFooterAction {
    Back,
    Forward,
    Link(usize),
}

/// The footer owns layout and hit targets, not the meaning of navigation.
pub(crate) fn draw_step_footer(
    ui: &mut egui::Ui,
    footer: egui::Rect,
    language: crate::i18n::Language,
    forward: &str,
    back_enabled: bool,
    next_enabled: bool,
    navigation_enabled: bool,
    links: [Option<(&str, bool)>; 2],
) -> Option<StepFooterAction> {
    use crate::ui_style::{
        allocate_ui_at_rect, modern_button_with_font, modern_content_button_size,
        modern_primary_button_with_font, ResponsiveMetrics,
    };
    let m = ResponsiveMetrics::from_ctx(ui.ctx());
    let tr = |key| crate::i18n::tr_catalog(language, key);
    let font = m.value(14.0);
    let height = m.value(STEP_BUTTON_HEIGHT);
    let gap = m.value(8.0);
    let back = tr("guided_settings.back");
    // Keep the entire pair centered, even when Back is unavailable.
    let max_width = ((footer.width() - gap) * 0.5).max(0.0);
    let button_width = [
        "guided_settings.back",
        "guided_settings.next",
        "guided_settings.done",
        "feature_tutorial.to_settings",
    ]
    .into_iter()
    .map(|key| modern_content_button_size(ui, tr(key), height, font, m.value(84.0), max_width).x)
    .fold(0.0_f32, f32::max);
    let next_left = footer.center().x + gap * 0.5;
    let next_rect = egui::Rect::from_min_size(
        egui::pos2(next_left, footer.top()),
        egui::vec2(button_width, height),
    );
    let back_rect = next_rect.translate(egui::vec2(-(button_width + gap), 0.0));
    let mut button = |rect: egui::Rect, caption: &str, enabled, primary| {
        allocate_ui_at_rect(ui, rect, |ui| {
            let response = if primary {
                modern_primary_button_with_font(
                    ui,
                    caption,
                    rect.size(),
                    rect.width(),
                    font,
                    enabled,
                )
            } else {
                modern_button_with_font(ui, caption, rect.size(), font, enabled)
            };
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled() && enabled, caption)
            });
            response.clicked()
        })
        .inner
    };
    let back_clicked = button(back_rect, back, navigation_enabled && back_enabled, false);
    let next_clicked = button(next_rect, forward, navigation_enabled && next_enabled, true);

    let links_row = step_footer_links_rect(footer, m);
    let link_clicked = draw_step_links(ui, links_row, navigation_enabled, links);
    if back_clicked {
        Some(StepFooterAction::Back)
    } else if next_clicked {
        Some(StepFooterAction::Forward)
    } else {
        link_clicked.map(StepFooterAction::Link)
    }
}

fn step_footer_links_rect(footer: egui::Rect, m: crate::ui_style::ResponsiveMetrics) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(
            footer.left(),
            footer.top() + m.value(STEP_BUTTON_HEIGHT + STEP_LINK_GAP),
        ),
        footer.max,
    )
}

const FEATURE_EDITOR_ACTIONS_BOTTOM: &str = "entropy.full_feature_editor.actions_bottom";

fn feature_editor_stack(editor: egui::Rect) -> egui::UiStackInfo {
    egui::UiStackInfo::default().with_tag_value(FEATURE_EDITOR_ACTIONS_BOTTOM, editor.bottom())
}

pub(crate) fn full_feature_editor_rects(
    content: egui::Rect,
    m: crate::ui_style::ResponsiveMetrics,
) -> (egui::Rect, egui::Rect) {
    let (_, footer) = step_page_rects(content, m, true);
    let editor_bottom = (footer.top() + m.value(STEP_BUTTON_HEIGHT)).max(content.top());
    let editor = egui::Rect::from_min_max(content.min, egui::pos2(content.right(), editor_bottom));
    (editor, step_footer_links_rect(footer, m))
}

/// The full editor's action and link rows share the expanded step footer.
/// Pass the fixed action anchor to the nested editors in this frame only.
pub(crate) fn full_feature_editor_page<R>(
    ui: &mut egui::Ui,
    content: egui::Rect,
    title: &str,
    description: &str,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, egui::Rect) {
    let m = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let (editor, links) = full_feature_editor_rects(content, m);
    let page = settings_page_with_stack(
        ui,
        editor,
        title,
        description,
        feature_editor_stack(editor),
        body,
    );
    (page.inner, links)
}

/// Same buttons and callbacks in page and picker contexts. Only a full editor
/// page with links pins their position; other contexts retain the list footer.
#[derive(Clone, Copy)]
pub(crate) struct FeatureEditorActionBar {
    metrics: crate::ui_style::ResponsiveMetrics,
    bottom: Option<f32>,
}

impl FeatureEditorActionBar {
    pub(crate) fn new(ui: &egui::Ui, metrics: crate::ui_style::ResponsiveMetrics) -> Self {
        let bottom = ui.stack().iter().find_map(|stack| {
            stack
                .tags()
                .get_downcast::<f32>(FEATURE_EDITOR_ACTIONS_BOTTOM)
                .copied()
        });
        Self { metrics, bottom }
    }

    pub(crate) fn size(self, mut size: egui::Vec2) -> egui::Vec2 {
        if self.bottom.is_some() {
            size.y = self.metrics.value(STEP_BUTTON_HEIGHT);
        }
        size
    }

    pub(crate) fn font_size(self) -> f32 {
        if self.bottom.is_some() {
            self.metrics.value(14.0)
        } else {
            self.metrics.settings_control_font_size()
        }
    }

    pub(crate) fn reserve(self, size: egui::Vec2) -> f32 {
        if self.bottom.is_some() {
            size.y + self.metrics.value(STEP_BODY_GAP)
        } else {
            settings_action_bar_reserve(self.metrics, size)
        }
    }

    pub(crate) fn rect(
        self,
        list: egui::Rect,
        size: egui::Vec2,
        count: usize,
        gap: f32,
        above: f32,
    ) -> egui::Rect {
        let rect = fixed_settings_action_bar_rect(list, self.metrics, size, count, gap);
        let offset = self.bottom.map_or(above, |bottom| bottom - rect.bottom());
        rect.translate(egui::vec2(0.0, offset))
    }
}

/// Shared quiet link row for the full editor, guided editor and tutorial.
pub(crate) fn draw_step_links(
    ui: &mut egui::Ui,
    row: egui::Rect,
    navigation_enabled: bool,
    links: [Option<(&str, bool)>; 2],
) -> Option<usize> {
    let m = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
    let link_font = m.value(12.0);
    let link_gap = m.value(18.0);
    let mut measured = [None; 2];
    for (index, link) in links.into_iter().enumerate() {
        if let Some((text, enabled)) = link {
            let size = ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        text.into(),
                        egui::FontId::proportional(link_font),
                        egui::Color32::WHITE,
                    )
                    .size()
            });
            measured[index] = Some((text, enabled, size));
        }
    }
    let total = measured
        .iter()
        .flatten()
        .map(|(_, _, size)| size.x)
        .sum::<f32>()
        + link_gap * measured.iter().flatten().count().saturating_sub(1) as f32;
    let mut left = row.center().x - total * 0.5;
    let center_y = row.center().y;
    let mut link_clicked = None;
    for (index, link) in measured.into_iter().enumerate() {
        let Some((text, enabled, size)) = link else {
            continue;
        };
        let rect = egui::Rect::from_min_size(egui::pos2(left, center_y - size.y * 0.5), size);
        left += size.x + link_gap;
        if crate::ui_style::allocate_ui_at_rect(ui, rect, |ui| {
            ui.visuals_mut().hyperlink_color = crate::ui_style::muted_text(ui.visuals().dark_mode);
            ui.add_enabled(
                navigation_enabled && enabled,
                egui::Link::new(RichText::new(text).size(link_font)),
            )
            .clicked()
        })
        .inner
        {
            link_clicked = Some(index);
        }
    }
    link_clicked
}

pub(crate) fn settings_guided_actions(
    ui: &mut egui::Ui,
    language: crate::i18n::Language,
    forward: &str,
    back_enabled: bool,
    next_enabled: bool,
    navigation_enabled: bool,
    footer: egui::Rect,
) -> Option<GuidedSettingsAction> {
    let tr = |key| crate::i18n::tr_catalog(language, key);
    match draw_step_footer(
        ui,
        footer,
        language,
        forward,
        back_enabled,
        next_enabled,
        navigation_enabled,
        [
            Some((tr("guided_settings.show_all"), true)),
            Some((tr("guided_settings.show_tutorial"), true)),
        ],
    )? {
        StepFooterAction::Back => Some(GuidedSettingsAction::Back),
        StepFooterAction::Forward => Some(GuidedSettingsAction::Next),
        StepFooterAction::Link(0) => Some(GuidedSettingsAction::ShowAll),
        StepFooterAction::Link(1) => Some(GuidedSettingsAction::ShowTutorial),
        StepFooterAction::Link(_) => None,
    }
}

#[cfg(test)]
mod guided_motion_tests {
    use super::*;

    #[test]
    fn guide_step_replaces_copy_in_stages_and_respects_reduced_motion() {
        let mut view = GuidedSettingsView::default();
        let sample = |view: &GuidedSettingsView, now, reduced| {
            GuidedStepMotion::sample(view.transition, now, reduced)
        };
        assert_eq!(sample(&view, 0.0, false), GuidedStepMotion::default());
        view.apply(GuidedSettingsAction::Next, 9, true, 1.0);
        let start = sample(&view, 1.0, false);
        assert_eq!(start.outgoing_step(), Some(0));
        assert_eq!(start.outgoing_title_alpha, 1.0);
        let exit = sample(&view, 1.06, false);
        assert!(exit.outgoing_title_alpha < 1.0 && exit.title_alpha == 0.0);
        let overlap = sample(&view, 1.112, false);
        assert!(overlap.outgoing_title_alpha > 0.0 && overlap.title_alpha > 0.0);
        assert_eq!(overlap.description_alpha, 0.0);
        let headline = sample(&view, 1.18, false);
        assert_eq!(headline.outgoing_step(), None);
        assert!(headline.title_alpha > 0.0 && headline.description_alpha == 0.0);
        assert!(headline.title_offset > 0.0);
        let explanation = sample(&view, 1.30, false);
        assert!(
            explanation.description_alpha > 0.0
                && explanation.description_alpha < explanation.title_alpha
        );
        assert_eq!(sample(&view, 1.45, false), GuidedStepMotion::default());
        assert_eq!(sample(&view, 1.06, true), GuidedStepMotion::default());

        // A rapid reversal must not flash the half-revealed title at full opacity.
        view.apply(GuidedSettingsAction::Back, 9, true, 1.18);
        let reversal = sample(&view, 1.18, false);
        assert_eq!(reversal.outgoing_step(), Some(1));
        assert_eq!(reversal.outgoing_title_alpha, headline.title_alpha);
        assert_eq!(reversal.outgoing_title_offset, headline.title_offset);
        assert_eq!(reversal.outgoing_description_alpha, 0.0);
        assert!(sample(&view, 1.36, false).title_offset < 0.0);
        view.apply(GuidedSettingsAction::ShowAll, 9, false, 1.37);
        assert!(view.transition.is_none());
    }

    #[test]
    fn guide_slot_feedback_is_local_and_reduced_motion_is_static() {
        let first = GuidedSelection::observe(None, (1, 0), 0, 1.0);
        assert_eq!(first.feedback(1.0, false).strength, 0.0);
        let selected = GuidedSelection::observe(Some(first), (1, 0), 42, 2.0);
        assert!(selected.feedback(2.0, false).strength > 0.0);
        assert!(selected.feedback(2.1, false).strength < selected.feedback(2.0, false).strength);
        assert_eq!(
            selected.feedback(2.1, true).strength,
            selected.feedback(2.2, true).strength
        );
        assert_eq!(selected.feedback(2.5, true).strength, 0.0);
        let unchanged = GuidedSelection::observe(Some(selected.clone()), (1, 0), 42, 2.15);
        assert_eq!(
            unchanged.feedback(2.15, false).strength,
            selected.feedback(2.15, false).strength
        );
        let elsewhere = GuidedSelection::observe(Some(selected), (1, 1), 81, 2.18);
        assert_eq!(elsewhere.feedback(2.18, false).strength, 0.0);
    }
}

/// Reserve the same footer geometry used by fixed_settings_action_bar_rect.
/// The final gap keeps the button ink inside the page's lower boundary.
pub(crate) fn settings_action_bar_reserve(
    metrics: crate::ui_style::ResponsiveMetrics,
    button_size: egui::Vec2,
) -> f32 {
    metrics.value(26.0) + button_size.y / 2.0 + metrics.value(8.0)
}

pub(crate) fn responsive_settings_editor_scale(ctx: &egui::Context) -> f32 {
    crate::ui_style::ResponsiveMetrics::from_ctx(ctx).scale
}

pub(crate) fn responsive_settings_visible_rows(
    ctx: &egui::Context,
    available_height: f32,
    total_rows: usize,
    bottom_reserve: f32,
) -> usize {
    let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(ctx).settings_row_height();
    visible_settings_rows_for_height(available_height, total_rows, bottom_reserve, row_height)
}

fn visible_settings_rows_for_height(
    available_height: f32,
    total_rows: usize,
    bottom_reserve: f32,
    row_height: f32,
) -> usize {
    if total_rows == 0 {
        return 1;
    }

    let usable_height = (available_height - bottom_reserve).max(row_height);
    let rows_that_fit = (usable_height / row_height).floor().max(1.0) as usize;
    rows_that_fit.min(total_rows)
}

pub(crate) struct AdaptiveSettingsListViewport {
    pub(crate) viewport: egui::Rect,
    pub(crate) content_rect: egui::Rect,
    pub(crate) track_rect: egui::Rect,
    pub(crate) handle_height: f32,
    pub(crate) scroll_ratio: f32,
    pub(crate) track_hovered: bool,
    pub(crate) suppress_tooltips: bool,
    pub(crate) first_visible_row: usize,
    pub(crate) last_visible_row: usize,
    pub(crate) row_content_width: f32,
    pub(crate) row_height: f32,
    pub(crate) has_scrollbar: bool,
    pub(crate) scroll_offset: f32,
    pub(crate) content_height: f32,
}

/// Returns a footer rectangle anchored to the settings viewport, not to its
/// scrolling content. Page-level actions rendered here therefore stay centered
/// while the list scrolls or its scrollbar appears.
pub(crate) fn fixed_settings_action_bar_rect(
    viewport: egui::Rect,
    metrics: crate::ui_style::ResponsiveMetrics,
    button_size: egui::Vec2,
    button_count: usize,
    gap: f32,
) -> egui::Rect {
    let width = button_size.x * button_count as f32 + gap * button_count.saturating_sub(1) as f32;
    egui::Rect::from_center_size(
        egui::pos2(viewport.center().x, viewport.bottom() + metrics.value(26.0)),
        egui::vec2(width, button_size.y),
    )
}

pub(crate) fn allocate_adaptive_settings_list_viewport(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
) -> AdaptiveSettingsListViewport {
    allocate_adaptive_settings_list_viewport_with_scroll_input(
        ui,
        id_salt,
        metrics,
        total_rows,
        bottom_reserve,
        true,
    )
}

/// A page covered by a dialog still lays out and paints its list, but must
/// leave pointer scrolling to the dialog. Explicit row reveals still apply.
pub(crate) fn allocate_adaptive_settings_list_viewport_with_scroll_input(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
    scroll_input_enabled: bool,
) -> AdaptiveSettingsListViewport {
    allocate_settings_list_viewport(
        ui,
        id_salt,
        metrics,
        total_rows,
        bottom_reserve,
        metrics.settings_row_height(),
        scroll_input_enabled,
    )
}

/// Queue one reveal intent on the existing viewport owner. Logical rows are
/// resolved after the next inventory/height update; no second scroll state.
pub(crate) fn request_settings_list_row_visible(
    ui: &egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    row: usize,
) {
    let id = ui.scope_id().with((id_salt, "reveal_row"));
    ui.ctx().data_mut(|data| data.insert_temp(id, row));
    ui.ctx().request_repaint();
}

pub(crate) fn allocate_adaptive_settings_list_viewport_with_row_height(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
    row_height: f32,
) -> AdaptiveSettingsListViewport {
    allocate_settings_list_viewport(
        ui,
        id_salt,
        metrics,
        total_rows,
        bottom_reserve,
        row_height,
        true,
    )
}

fn allocate_settings_list_viewport(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    metrics: crate::ui_style::ResponsiveMetrics,
    total_rows: usize,
    bottom_reserve: f32,
    row_height: f32,
    scroll_input_enabled: bool,
) -> AdaptiveSettingsListViewport {
    let viewport_width = crate::ui_style::settings_page_list_width(ui);
    let row_content_width = metrics.settings_row_content_width_for(viewport_width);
    let visible_rows = visible_settings_rows_for_height(
        ui.available_height(),
        total_rows,
        bottom_reserve,
        row_height,
    );
    let list_height = row_height * visible_rows as f32;
    let content_height = row_height * total_rows as f32;
    let max_offset = (content_height - list_height).max(0.0);
    let offset_id = ui.scope_id().with((id_salt, "smooth_offset"));
    let target_id = ui.scope_id().with((id_salt, "smooth_target"));
    let mut scroll_offset = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<f32>(offset_id).unwrap_or(0.0))
        .clamp(0.0, max_offset);
    let mut target_offset = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<f32>(target_id).unwrap_or(scroll_offset))
        .clamp(0.0, max_offset);
    if !scroll_input_enabled {
        // Stop an in-flight wheel animation at the current position. Do not
        // reset the list or clear the wheel delta the dialog still needs.
        target_offset = scroll_offset;
    }
    let (viewport, _) =
        ui.allocate_exact_size(egui::vec2(viewport_width, list_height), Sense::hover());

    let track_width = metrics.value(6.0);
    let track_rect = egui::Rect::from_min_max(
        egui::pos2(viewport.right() - track_width, viewport.top()),
        egui::pos2(viewport.right(), viewport.bottom()),
    );
    let scrollbar_resp = if scroll_input_enabled && max_offset > 0.0 {
        Some(ui.interact(
            track_rect.expand2(egui::vec2(metrics.value(5.0), 0.0)),
            ui.scope_id().with((id_salt, "scrollbar")),
            Sense::click_and_drag(),
        ))
    } else {
        None
    };

    let mut scroll_active = false;
    let popup_open = egui::Popup::is_any_open(ui.ctx());
    let viewport_hovered = scroll_input_enabled
        && !popup_open
        && ui.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|pos| viewport.contains(pos))
        });
    let scroll_delta = if viewport_hovered {
        ui.input(|i| i.smooth_scroll_delta.y)
    } else {
        0.0
    };
    if scroll_delta.abs() > 0.0 && max_offset > 0.0 {
        scroll_active = true;
        target_offset = (target_offset - scroll_delta * 0.72).clamp(0.0, max_offset);
    }

    let handle_height = if max_offset > 0.0 {
        (list_height / content_height * viewport.height())
            .clamp(metrics.value(42.0), viewport.height())
    } else {
        viewport.height()
    };
    if let Some(resp) = &scrollbar_resp {
        if (resp.dragged() || resp.clicked()) && max_offset > 0.0 {
            if let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) {
                scroll_active = true;
                let travel = (track_rect.height() - handle_height).max(1.0);
                let t = ((pointer_pos.y - track_rect.top() - handle_height / 2.0) / travel)
                    .clamp(0.0, 1.0);
                target_offset = t * max_offset;
                scroll_offset = target_offset;
            }
        }
    }

    let reveal_id = ui.scope_id().with((id_salt, "reveal_row"));
    if let Some(row) = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<usize>(reveal_id))
    {
        if total_rows > 0 {
            let top = row.min(total_rows - 1) as f32 * row_height;
            let bottom = top + row_height;
            if top < target_offset {
                target_offset = top;
            } else if bottom > target_offset + list_height {
                target_offset = bottom - list_height;
            }
            // Reveal immediately, even when adding also opens a child editor.
            // Later wheel/drag updates continue using the same smooth owner.
            target_offset = target_offset.clamp(0.0, max_offset);
            scroll_offset = target_offset;
        }
    }

    if (scroll_offset - target_offset).abs() > 0.35 {
        scroll_offset += (target_offset - scroll_offset) * 0.42;
        scroll_active = true;
        ui.ctx().request_repaint();
    } else {
        scroll_offset = target_offset;
    }
    scroll_offset = scroll_offset.clamp(0.0, max_offset);
    target_offset = target_offset.clamp(0.0, max_offset);
    ui.ctx().data_mut(|d| {
        d.insert_persisted(offset_id, scroll_offset);
        d.insert_persisted(target_id, target_offset);
    });

    let first_visible_row = (scroll_offset / row_height).floor() as usize;
    let row_y_offset = scroll_offset - first_visible_row as f32 * row_height;
    let last_visible_row = (first_visible_row + visible_rows + 1).min(total_rows);
    let visible_row_count = last_visible_row.saturating_sub(first_visible_row);
    let content_rect = egui::Rect::from_min_size(
        egui::pos2(viewport.left(), viewport.top() - row_y_offset),
        egui::vec2(row_content_width, row_height * visible_row_count as f32),
    );
    let track_hovered = scrollbar_resp
        .as_ref()
        .map(|resp| resp.hovered() || resp.dragged())
        .unwrap_or(false);

    AdaptiveSettingsListViewport {
        viewport,
        content_rect,
        track_rect,
        handle_height,
        scroll_ratio: if max_offset > 0.0 {
            scroll_offset / max_offset
        } else {
            0.0
        },
        track_hovered,
        suppress_tooltips: scroll_active || ui.input(|i| i.pointer.primary_down()),
        first_visible_row,
        last_visible_row,
        row_content_width,
        row_height,
        has_scrollbar: max_offset > 0.0,
        scroll_offset,
        content_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport_reveal_test_frame(
        ctx: &egui::Context,
        slot: usize,
        total_rows: usize,
        reveal_after_layout: Option<usize>,
    ) -> AdaptiveSettingsListViewport {
        let mut result = None;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 640.0),
                )),
                ..Default::default()
            },
            |ui| {
                let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
                result = Some(allocate_adaptive_settings_list_viewport_with_row_height(
                    ui,
                    ("macro_reveal_fixture", slot),
                    metrics,
                    total_rows,
                    metrics.value(140.0),
                    metrics.value(62.0),
                ));
                if let Some(row) = reveal_after_layout {
                    request_settings_list_row_visible(ui, ("macro_reveal_fixture", slot), row);
                }
            },
        );
        output.drop_without_applying_deltas();
        result.unwrap()
    }

    #[test]
    fn appended_row_reveal_uses_updated_inventory_and_is_one_shot() {
        let ctx = egui::Context::default();
        let initial = viewport_reveal_test_frame(&ctx, 0, 8, Some(25));
        assert_eq!(initial.scroll_offset, 0.0);
        let appended = viewport_reveal_test_frame(&ctx, 0, 26, None);
        assert!(25.0 * appended.row_height - appended.scroll_offset >= -0.1);
        assert!(
            26.0 * appended.row_height - appended.scroll_offset <= appended.viewport.height() + 0.1,
            "new row must be fully visible"
        );
        viewport_reveal_test_frame(&ctx, 0, 26, Some(0));
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 26, None).scroll_offset,
            0.0
        );
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 26, None).scroll_offset,
            0.0,
            "old append must not keep snapping the list back"
        );
    }

    #[test]
    fn row_reveal_is_scoped_to_the_owner_and_clamps_when_content_shrinks() {
        let ctx = egui::Context::default();
        viewport_reveal_test_frame(&ctx, 0, 8, Some(25));
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 1, 26, None).scroll_offset,
            0.0
        );
        let original = viewport_reveal_test_frame(&ctx, 0, 26, None);
        assert!(
            original.scroll_offset > 0.0,
            "the intent belongs to the original slot only"
        );
        assert_eq!(
            viewport_reveal_test_frame(&ctx, 0, 3, None).scroll_offset,
            0.0
        );
    }

    #[test]
    fn settings_list_uses_all_rows_that_fit_large_windows() {
        let ctx = egui::Context::default();
        let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx).settings_row_height();

        assert_eq!(
            responsive_settings_visible_rows(&ctx, row_height * 9.0, 8, row_height),
            8
        );
    }

    #[test]
    fn settings_list_still_scrolls_when_rows_do_not_fit() {
        let ctx = egui::Context::default();
        let row_height = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx).settings_row_height();

        assert_eq!(
            responsive_settings_visible_rows(&ctx, row_height * 5.0, 8, row_height),
            4
        );
    }

    #[test]
    fn taller_keycap_rows_scroll_by_their_actual_height() {
        let ctx = egui::Context::default();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx);
        let row_height = metrics.value(62.0);
        assert!(((row_height - metrics.value(54.0)) / 2.0 - metrics.value(4.0)).abs() < 0.001);
        assert_eq!(
            visible_settings_rows_for_height(row_height * 5.0 + 54.1, 7, 54.0, row_height),
            5
        );
        assert_eq!(
            visible_settings_rows_for_height(row_height * 7.0 + 54.1, 7, 54.0, row_height),
            7
        );
    }

    fn page_frame(
        ctx: &egui::Context,
        height: f32,
        description: &str,
        events: Vec<egui::Event>,
    ) -> (AdaptiveSettingsListViewport, egui::Rect, egui::FullOutput) {
        let mut result = None;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, height),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
                let page = ui.max_rect().shrink2(egui::vec2(20.0, 40.0));
                let page_response = settings_page(ui, page, "Autolayer", description, |ui| {
                    let buttons = metrics.size(126.0, 34.0);
                    let list = allocate_adaptive_settings_list_viewport(
                        ui,
                        "shared_page_geometry",
                        metrics,
                        8,
                        settings_action_bar_reserve(metrics, buttons),
                    );
                    let actions = fixed_settings_action_bar_rect(
                        list.viewport,
                        metrics,
                        buttons,
                        2,
                        metrics.value(10.0),
                    );
                    assert!(actions.bottom() <= page.bottom());
                    assert!((list.viewport.center().x - page.center().x).abs() < 0.01);
                    (list, actions)
                });
                assert!(
                    page_response.header_response.rect.bottom()
                        < page_response.inner.0.viewport.top()
                );
                result = Some(page_response.inner);
            },
        );
        let (list, actions) = result.unwrap();
        (list, actions, output)
    }

    #[test]
    fn settings_page_shows_every_row_that_fits_without_a_page_cap() {
        let ctx = egui::Context::default();
        let (list, _, output) = page_frame(&ctx, 900.0, "Automatic application layouts", vec![]);
        assert!(!list.has_scrollbar);
        assert_eq!(list.first_visible_row, 0);
        assert_eq!(list.last_visible_row, 8);
        assert!((list.viewport.height() - list.row_height * 8.0).abs() < 0.01);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn settings_page_compact_list_reaches_last_row_without_moving_actions() {
        let ctx = egui::Context::default();
        let (before, actions, output) =
            page_frame(&ctx, 480.0, "Automatic application layouts", vec![]);
        assert!(before.has_scrollbar);
        let pointer = egui::pos2(
            before.track_rect.center().x,
            before.track_rect.bottom() - 1.0,
        );
        output.drop_without_applying_deltas();
        let (_, _, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![egui::Event::PointerMoved(pointer)],
        );
        output.drop_without_applying_deltas();
        let (_, _, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        output.drop_without_applying_deltas();
        let (after, after_actions, output) = page_frame(
            &ctx,
            480.0,
            "Automatic application layouts",
            vec![egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(after.first_visible_row > 0);
        assert_eq!(after.last_visible_row, 8);
        assert!(
            (after.scroll_offset - (after.content_height - after.viewport.height())).abs() < 0.01
        );
        assert_eq!(actions, after_actions);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn settings_page_title_only_and_localized_headers_keep_footer_in_bounds() {
        for description in [
            "",
            "Настройте автоматическое переключение раскладок для приложений",
        ] {
            let ctx = egui::Context::default();
            let (list, _, output) = page_frame(&ctx, 480.0, description, vec![]);
            assert!(list.has_scrollbar);
            assert!(list.viewport.top() > 40.0);
            output.drop_without_applying_deltas();
        }
    }

    fn measured_settings_row(width: f32, native_scale: f32) -> (f32, f32, egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(native_scale);
        let mut geometry = None;
        let output = ctx.run_ui(input, |ui| {
            let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
            let page = ui.max_rect().shrink2(egui::vec2(20.0, 40.0));
            settings_page(ui, page, "Settings", "Responsive row geometry", |ui| {
                let list =
                    allocate_adaptive_settings_list_viewport(ui, "width_probe", metrics, 1, 0.0);
                let mut control = egui::Rect::NOTHING;
                crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                    ui.set_clip_rect(list.viewport);
                    crate::ui_style::settings_list_row_with_tooltip(
                        ui,
                        list.row_content_width,
                        list.row_height,
                        "Settings width probe",
                        true,
                        None,
                        metrics.settings_control_width(),
                        |ui| {
                            control = ui
                                .allocate_exact_size(
                                    metrics.size(168.0, 32.0),
                                    egui::Sense::hover(),
                                )
                                .0;
                        },
                    );
                });
                assert!(
                    list.viewport.left() >= page.left() && list.viewport.right() <= page.right()
                );
                geometry = Some((list.viewport, control));
            });
        });
        let font = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Settings width probe" => {
                    Some(text.galley.job.sections[0].format.font_id.size)
                }
                _ => None,
            })
            .expect("shared settings label must be painted");
        let (viewport, control) = geometry.unwrap();
        output.drop_without_applying_deltas();
        (viewport.width(), font, control, viewport)
    }

    #[test]
    fn settings_rows_expand_on_wide_windows_without_scaling_controls_or_labels() {
        for native_scale in [1.0, 2.0] {
            let compact = measured_settings_row(900.0, native_scale);
            let wide = measured_settings_row(1600.0, native_scale);
            assert!(
                wide.0 > compact.0 + 100.0,
                "wide window kept a narrow settings column: {} -> {}",
                compact.0,
                wide.0
            );
            assert!(
                (wide.1 - compact.1).abs() < 0.01,
                "width must not scale label fonts"
            );
            assert_eq!(
                wide.2.size(),
                compact.2.size(),
                "width must not scale controls"
            );
            assert!(
                (wide.2.right() - (wide.3.right() - 18.0 * (wide.2.width() / 168.0))).abs() < 0.1
            );
        }
        let narrow = measured_settings_row(480.0, 1.0);
        let very_wide = measured_settings_row(3200.0, 1.0);
        assert!(
            narrow.0 < 470.0,
            "compact list must shrink below the baseline to fit the page bounds"
        );
        assert!(
            very_wide.0 <= 720.0,
            "ultrawide lists retain a readable maximum width"
        );
    }

    #[test]
    fn standard_settings_pages_use_the_shared_frame() {
        let pages = [
            ("Autolayer", include_str!("application_layouts_settings.rs")),
            ("App", include_str!("app_settings.rs")),
            ("Alt Repeat", include_str!("alt_repeat_settings.rs")),
            ("Auto Shift", include_str!("auto_shift_settings.rs")),
            ("Bluetooth", include_str!("bluetooth_settings.rs")),
            ("Combo", include_str!("combo_settings.rs")),
            ("Display", include_str!("display_settings.rs")),
            ("Encoders", include_str!("encoder_visibility_settings.rs")),
            ("Grave Escape", include_str!("grave_escape_settings.rs")),
            ("Key Overrides", include_str!("key_override_settings.rs")),
            ("Layer LEDs", include_str!("layer_led_settings.rs")),
            ("Layout export", include_str!("layout_image_export.rs")),
            ("Layout options", include_str!("layout_options_settings.rs")),
            (
                "Macro and Tap Dance",
                include_str!("macro_tap_dance_settings.rs"),
            ),
            ("Magic", include_str!("magic_settings.rs")),
            ("Modules", include_str!("module_settings.rs")),
            ("Mouse Keys", include_str!("mouse_keys_settings.rs")),
            ("RGB", include_str!("rgb_settings.rs")),
            ("Tap Hold", include_str!("tap_hold_settings.rs")),
            ("Text Expander", include_str!("text_expander_settings.rs")),
            ("Touchpad", include_str!("touchpad_settings.rs")),
            (
                "Universal Symbols setup",
                include_str!("universal_symbols_setup.rs"),
            ),
            ("About", include_str!("about_device.rs")),
        ];
        for (name, source) in pages {
            assert!(
                source.contains("settings_page("),
                "{name} bypasses the common page frame"
            );
            assert!(
                !source.contains("allocate_adaptive_settings_list_viewport_capped"),
                "{name} imposes a page-specific row cap"
            );
        }
    }

    #[test]
    fn fixed_action_bar_stays_centered_on_the_viewport() {
        let ctx = egui::Context::default();
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(&ctx);
        let viewport = egui::Rect::from_min_size(egui::pos2(35.0, 80.0), egui::vec2(470.0, 216.0));
        let rect =
            fixed_settings_action_bar_rect(viewport, metrics, egui::vec2(110.0, 34.0), 2, 8.0);

        assert_eq!(rect.center().x, viewport.center().x);
        assert!(rect.top() > viewport.bottom());
    }
}
