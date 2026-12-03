//! Request-local automatic cross-keyboard import confirmation. The existing importer remains the only
//! firmware writer; this draft holds no independent persisted keyboard state.
use super::*;

pub(crate) struct CrossKeyboardImport {
    path: PathBuf,
    generation: u64,
    target: crate::device::Device,
    owner: Option<(u64, Option<u64>)>,
    source: EntLayoutFile,
    mapping: EntLayoutImportMapping,
    target_snapshot: Vec<u8>,
    prepared: Option<transfer::PreparedTransfer>,
    error: Option<String>,
    accepted: bool,
}

fn text(language: crate::i18n::Language, ru: &str, en: &str) -> String {
    match language {
        crate::i18n::Language::Russian => ru,
        _ => en,
    }
    .to_owned()
}

fn snapshot_bytes(mut bundle: EntLayoutFile) -> Result<Vec<u8>> {
    bundle.created_at.clear();
    bundle.created_by.clear();
    Ok(serde_json::to_vec(&bundle)?)
}

impl EntropyApp {
    fn transfer_target_snapshot(&self) -> Result<EntLayoutFile> {
        self.gui_entlayout_preparation
            .as_ref()
            .filter(|request| self.gui_entlayout_owner_matches(request))
            .and_then(|request| request.document.clone())
            .or_else(|| self.entlayout_snapshot())
            .context("Load the complete target keyboard before preparing a layout transfer")
    }

    fn transfer_owner_matches(&self, draft: &CrossKeyboardImport) -> bool {
        self.connection_generation == draft.generation
            && self
                .selected_device
                .and_then(|i| self.device_manager.devices().get(i))
                .is_some_and(|device| {
                    device.path == draft.target.path
                        && device.instance_token == draft.target.instance_token
                        && device.permits_hid_target(&draft.target)
                })
            && self.qmk_hid_hosts.get(&draft.target.path).map(|bridge| {
                (
                    bridge.application_layout_owner_incarnation(),
                    bridge.application_layout_publication_generation(),
                )
            }) == draft.owner
    }

    pub(super) fn cross_keyboard_import_accepted(&self, path: &Path) -> bool {
        self.cross_keyboard_import.as_ref().is_some_and(|draft| {
            draft.accepted && draft.path == path && self.transfer_owner_matches(draft)
        })
    }

    pub(super) fn portable_import_active(&self) -> bool {
        self.cross_keyboard_import
            .as_ref()
            .is_some_and(|draft| draft.accepted && self.transfer_owner_matches(draft))
    }

    pub(super) fn confirmed_cross_keyboard_source(&self, path: &Path) -> Option<EntLayoutFile> {
        self.cross_keyboard_import
            .as_ref()
            .filter(|draft| {
                draft.accepted && draft.path == path && self.transfer_owner_matches(draft)
            })
            .map(|draft| draft.source.clone())
    }

    pub(super) fn entlayout_requires_transfer(&self, source: &EntLayoutFile) -> Result<bool> {
        let layout = self
            .layout
            .as_ref()
            .context("Connect the target keyboard before importing")?;
        let exact = entlayout_geometry_matches(source, layout)
            && source.keyboard.layers == layout.layers.len();
        let native_profiles = source.version == RYNK_APPLICATION_ENTLAYOUT_VERSION;
        let different_device = source.keyboard.name != self.current_device_name_if_known(layout)
            || matches!((source.keyboard.keyboard_id, self.current_keyboard_id), (Some(a), Some(b)) if a != b);
        let different_native_library =
            source.application_layouts.as_ref().is_some_and(|profiles| {
                profiles.values().any(|profile| {
                    !profile.native_layers.is_empty()
                        && profile.native_library != self.application_layout_device_key()
                })
            });
        Ok(!exact
            || different_device
            || different_native_library
            || source.keyboard.firmware != self.firmware
            || (source.application_layouts.is_some()
                && native_profiles
                    != self
                        .application_layout_target_geometry()
                        .is_some_and(|g| g.native())))
    }

    /// Called after the existing read-only backup preparation, before dispatch.
    /// true means the modal now owns the request; the dispatcher must stop.
    pub(crate) fn maybe_open_cross_keyboard_import(&mut self, path: &Path) -> Result<bool> {
        if self.cross_keyboard_import_accepted(path) {
            return Ok(false);
        }
        let source = self.read_entlayout_import_source(path)?;
        if !self.entlayout_requires_transfer(&source)? {
            return Ok(false);
        }
        transfer::validate_transfer_source(&source)?;
        let mapping = self.entlayout_import_mapping(&source)?;
        let target_snapshot = snapshot_bytes(self.transfer_target_snapshot()?)?;
        let target = self
            .selected_device
            .and_then(|i| self.device_manager.devices().get(i))
            .cloned()
            .context("Keyboard disconnected before transfer preview")?;
        let prepared = self.prepare_cross_keyboard_import(&source, &mapping, false)?;
        self.cross_keyboard_import = Some(CrossKeyboardImport {
            path: path.to_path_buf(),
            generation: self.connection_generation,
            owner: self.qmk_hid_hosts.get(&target.path).map(|bridge| {
                (
                    bridge.application_layout_owner_incarnation(),
                    bridge.application_layout_publication_generation(),
                )
            }),
            target,
            source,
            mapping,
            target_snapshot,
            prepared: Some(prepared),
            error: None,
            accepted: false,
        });
        Ok(true)
    }

    /// Return the exact frozen source and mapping the user reviewed, never a
    /// replacement file read from disk after consent. Target changes invalidate it.
    pub(super) fn confirmed_cross_keyboard_document(&self, path: &Path) -> Result<EntLayoutFile> {
        let draft = self
            .cross_keyboard_import
            .as_ref()
            .context("No layout transfer preview")?;
        anyhow::ensure!(
            draft.path == path && draft.accepted && self.transfer_owner_matches(draft),
            "Layout transfer belongs to a different keyboard connection"
        );
        anyhow::ensure!(
            snapshot_bytes(self.transfer_target_snapshot()?)? == draft.target_snapshot,
            "Target keyboard data changed after the preview; open the file again"
        );
        let prepared = self.prepare_cross_keyboard_import(&draft.source, &draft.mapping, false)?;
        let frozen = draft
            .prepared
            .as_ref()
            .context("Transfer preview is incomplete")?;
        anyhow::ensure!(
            snapshot_bytes(prepared.bundle.clone())? == snapshot_bytes(frozen.bundle.clone())?,
            "Layout transfer changed after confirmation; open the file again"
        );
        Ok(prepared.bundle)
    }

    pub(super) fn cross_keyboard_import_notes(&self) -> Option<String> {
        let draft = self.cross_keyboard_import.as_ref()?;
        let prepared = draft.prepared.as_ref()?;
        let heading = text(
            self.app_settings.language,
            "Перенос между клавиатурами",
            "Cross-keyboard transfer",
        );
        Some(format!(
            "\n\n{heading}:\n• {} → {}\n{}",
            draft.source.keyboard.name,
            draft.target.name,
            prepared
                .notes
                .iter()
                .map(|line| format!("• {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    pub(crate) fn draw_cross_keyboard_import(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.cross_keyboard_import.take() else {
            return;
        };
        if !self.transfer_owner_matches(&draft) {
            self.report_import_failure(
                "status_messages.layout_import_failed_title",
                text(
                    self.app_settings.language,
                    "Клавиатура изменилась — перенос отменён",
                    "Keyboard changed — transfer cancelled",
                ),
            );
            return;
        }
        if draft.accepted {
            self.cross_keyboard_import = Some(draft);
            return;
        }
        let language = self.app_settings.language;
        let tr = |ru: &str, en: &str| text(language, ru, en);
        let dark = ctx.global_style().visuals.dark_mode;
        egui::Area::new(egui::Id::unique("entlayout_transfer_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(ctx.content_rect().min)
            .show(ctx, |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, ctx.content_rect().size());
                ui.interact(
                    rect,
                    egui::Id::unique("entlayout_transfer_blocker"),
                    Sense::click_and_drag(),
                );
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    Color32::from_black_alpha(crate::ui_style::modal_backdrop_alpha(dark)),
                );
            });
        let size = egui::vec2(
            (ctx.content_rect().width() - 70.0).clamp(340.0, 560.0),
            (ctx.content_rect().height() - 100.0).clamp(300.0, 460.0),
        );
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        crate::ui_style::centered_modal_window(ctx,
            &tr("Импорт раскладки", "Import layout"),
            egui::Id::unique("entlayout_transfer_window"), &mut open, size)
            .show(ctx, |ui| {
                ui.set_min_size(size);
                let rect = ui.max_rect();
                ui.label(RichText::new(format!("{} → {}",
                    draft.source.keyboard.name, draft.target.name)).strong());
                let mapped = draft.mapping.key_mapping.iter().flatten().count();
                let layers = draft.prepared.as_ref().map_or(0, |p|
                    draft.source.keyboard.layers.min(p.bundle.keyboard.layers));
                ui.label(tr(
                    &format!("Автоматически сопоставлено клавиш: {mapped} / {} · Слоёв: {layers}",
                        draft.mapping.key_mapping.len()),
                    &format!("Automatically mapped keys: {mapped} / {} · Layers: {layers}",
                        draft.mapping.key_mapping.len())));
                crate::ui_style::modal_hint(ui, &tr(
                    "Раскладка адаптирована автоматически. Несопоставленные целевые клавиши получат None; перед записью будет создана резервная копия",
                    "The layout is adapted automatically. Unmapped target keys become None; a backup is created before writing"));
                ui.add_space(6.0);
                let body = egui::Rect::from_min_max(ui.cursor().min,
                    egui::pos2(rect.right(), rect.bottom() - 54.0));
                crate::ui_style::allocate_ui_at_rect(ui, body, |ui| {
                    ui.set_clip_rect(body);
                    let mut lines = vec![tr(
                        "Настройки оборудования и глобальные настройки приложения сохраняются",
                        "Hardware settings and global application settings are preserved")];
                    if let Some(prepared) = &draft.prepared { lines.extend(prepared.notes.clone()); }
                    if let Some(error) = &draft.error { lines.push(error.clone()); }
                    if mapped == 0 { lines.insert(0, tr(
                        "Безопасных соответствий не найдено — импорт недоступен",
                        "No safe correspondences were found — import is unavailable")); }
                    // Read-only loss information, not another settings or mapping
                    // page. Give wrapped warnings their measured full row height.
                    let width = (body.width() - 24.0).max(1.0);
                    let color = ui.visuals().text_color();
                    let row_height = lines.iter().map(|line| ui.fonts_mut(|fonts|
                        fonts.layout(line.clone(), egui::FontId::proportional(13.0), color, width).size().y))
                        .fold(30.0_f32, f32::max) + 12.0;
                    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ctx);
                    let list = allocate_adaptive_settings_list_viewport_with_row_height(ui,
                        "transfer_notes", metrics, lines.len(), 0.0, row_height);
                    crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
                        ui.set_clip_rect(list.viewport);
                        for index in list.first_visible_row..list.last_visible_row {
                            let row = egui::Rect::from_min_size(
                                list.content_rect.min + egui::vec2(0.0,
                                    (index - list.first_visible_row) as f32 * row_height),
                                egui::vec2(list.content_rect.width(), row_height));
                            crate::ui_style::allocate_ui_at_rect(ui, row, |ui| {
                                ui.label(RichText::new(&lines[index]).size(13.0));
                            });
                        }
                    });
                    if list.has_scrollbar { crate::ui_style::paint_floating_scrollbar_handle(ui,
                        list.track_rect, list.handle_height, list.scroll_ratio, list.track_hovered); }
                });
                let actions = egui::Rect::from_min_size(
                    egui::pos2(rect.left(), rect.bottom() - 40.0), egui::vec2(rect.width(), 34.0));
                crate::ui_style::allocate_ui_at_rect(ui, actions, |ui| {
                    ui.horizontal(|ui| {
                        if crate::ui_style::modern_button(ui, &tr("Отмена", "Cancel"),
                            egui::vec2(110.0, 32.0), true).clicked() { cancel = true; }
                        if crate::ui_style::modern_button(ui, &tr("Импортировать", "Import"),
                            egui::vec2(150.0, 32.0), draft.prepared.is_some()
                                && draft.error.is_none() && mapped > 0).clicked() { confirm = true; }
                    });
                });
            });
        if cancel || !open {
            self.gui_entlayout_preparation = None;
            self.status_msg = tr(
                "Перенос отменён — данные не изменены",
                "Transfer cancelled — no data changed",
            );
            return;
        }
        if confirm {
            let checked = self.transfer_target_snapshot().and_then(snapshot_bytes);
            if !self.transfer_owner_matches(&draft)
                || checked.as_ref().ok() != Some(&draft.target_snapshot)
            {
                draft.error = Some(tr(
                    "Данные клавиатуры изменились — откройте файл заново",
                    "Keyboard data changed — open the file again",
                ));
                draft.prepared = None;
            } else {
                draft.accepted = true;
                let path = draft.path.clone();
                // Reacquire the normal target backup after explicit confirmation.
                self.gui_entlayout_preparation = None;
                self.cross_keyboard_import = Some(draft);
                self.begin_entlayout_import(path);
                return;
            }
        }
        self.cross_keyboard_import = Some(draft);
    }
}
