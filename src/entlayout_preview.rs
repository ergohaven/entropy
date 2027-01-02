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

fn transfer_summary(draft: &CrossKeyboardImport, language: crate::i18n::Language) -> String {
    let tr = |ru: &str, en: &str| text(language, ru, en);
    let mapped = draft.mapping.mapped_keys();
    let layers = draft.prepared.as_ref().map_or(0, |p|
        draft.source.keyboard.layers.min(p.bundle.keyboard.layers));
    let mut body = format!("{} → {}\n\n{}:\n{}\n",
        draft.source.keyboard.name, draft.target.name,
        tr("Раскладка", "Layout"),
        tr(&format!("Клавиши: {mapped} из {} · Слои: {layers}", draft.mapping.key_mapping.len()),
           &format!("Keys: {mapped} of {} · Layers: {layers}", draft.mapping.key_mapping.len())));
    if let Some(prepared) = &draft.prepared {
        let warnings = prepared.summary.warnings(language, &prepared.notes);
        if !warnings.is_empty() {
            body.push_str(&format!("\n{}:\n", tr("Не переносится", "Not transferred")));
            for warning in warnings {
                body.push_str(&warning.text);
                body.push('\n');
                // Indented paragraphs belong only to the preceding warning.
                // The shared renderer shows them in its own Details disclosure.
                if !warning.details.is_empty() {
                    body.push_str(&format!("\t{}:\n", tr("Подробнее", "Details")));
                    for detail in warning.details {
                        for line in detail.lines() {
                            body.push_str(&format!("\t{line}\n"));
                        }
                    }
                }
            }
        }
    }
    body.push_str(&format!("\n{}:\n{}", tr("Без изменений", "Unchanged"),
        tr("Настройки, подсветка и существующие профили приложений",
           "Settings, lighting and existing app profiles")));
    body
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

    pub(super) fn cross_keyboard_import_summary(&self) -> Option<String> {
        let draft = self.cross_keyboard_import.as_ref()?;
        Some(transfer_summary(draft, self.app_settings.language))
    }

    pub(crate) fn draw_cross_keyboard_import(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.cross_keyboard_import.take() else {
            return;
        };
        if !self.transfer_owner_matches(&draft) {
            self.report_layout_import_failure(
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
        crate::ui_style::centered_modal_window(
            ctx,
            &tr("Импорт раскладки", "Import layout"),
            egui::Id::unique("entlayout_transfer_window"),
            &mut open,
            size,
        )
        .show(ctx, |ui| {
            ui.set_min_size(size);
            let rect = ui.max_rect();
            let mapped = draft.mapping.key_mapping.iter().flatten().count();
            let button_size = crate::ui_style::modal_small_button_size(132.0);
            let gap = crate::ui_style::modal_space_sm();
            let mut summary = transfer_summary(&draft, language);
            if let Some(error) = &draft.error {
                summary.push_str(&format!("\n\n{}:\n{error}", tr("Импорт недоступен", "Import unavailable")));
            } else if mapped == 0 {
                summary.push_str(&format!("\n\n{}:\n{}",
                    tr("Импорт недоступен", "Import unavailable"),
                    tr("Не удалось сопоставить клавиши", "Could not match the keys")));
            }
            let body = egui::Rect::from_min_max(
                rect.min + egui::vec2(24.0, 20.0),
                rect.max - egui::vec2(24.0, 108.0),
            );
            crate::ui_style::import_summary_content(ui, body, &summary);
            let footer = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - 86.0),
                egui::pos2(rect.right(), rect.bottom() - 58.0),
            );
            crate::ui_style::allocate_ui_at_rect(ui, footer, |ui| {
                ui.vertical_centered(|ui| {
                    crate::ui_style::modal_hint(ui, &tr(
                        "Резервная копия — автоматически",
                        "Automatic backup before import"));
                });
            });
            let actions = egui::Rect::from_center_size(
                egui::pos2(rect.center().x, rect.bottom() - 32.0),
                egui::vec2(button_size.x * 2.0 + gap, button_size.y),
            );
            crate::ui_style::allocate_ui_at_rect(ui, actions, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    if crate::ui_style::modern_button(ui, &tr("Отмена", "Cancel"),
                        button_size, true).clicked() { cancel = true; }
                    if crate::ui_style::modern_button(ui, &tr("Импортировать", "Import"),
                        button_size, draft.prepared.is_some()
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
                self.resume_entlayout_import(path, self.connection_generation);
                return;
            }
        }
        self.cross_keyboard_import = Some(draft);
    }
}

#[cfg(test)]
#[test]
fn loss_retry_uses_the_confirmed_transfer_without_reopening_the_file() {
    exercise_transfer_retry(false);
}

#[cfg(test)]
#[test]
fn dismissing_unlock_discards_the_confirmed_transfer_and_loss_consent() {
    exercise_transfer_retry(true);
}

#[cfg(test)]
fn exercise_transfer_retry(cancel_unlock: bool) {
    let storage = crate::app::app_storage::ScopedTempConfig::new();
    let (mut app, _, id) = super::macropad_tests::fixture();
    let layout = app.layout.as_mut().unwrap();
    layout.layers.resize(16, layout.layers[0].clone());
    layout.encoder_layers.resize(16, layout.encoder_layers[0].clone());
    app.layer_count = 16;
    app.layer_names.resize(16, String::new());
    let path = storage.path().join("transfer.entlayout");
    let mut source = app.entlayout_snapshot().unwrap();
    app.application_layout_settings_mut().unwrap().layouts.remove(&id);
    source.keyboard.name = "Other Macropad".into();
    source.application_layouts.as_mut().unwrap().get_mut(&id).unwrap()
        .encoder_stacks[0][1].clockwise = 30759;
    std::fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
    assert!(app.maybe_open_cross_keyboard_import(&path).unwrap());
    app.cross_keyboard_import.as_mut().unwrap().accepted = true;
    app.resume_entlayout_import(path.clone(), app.connection_generation);
    let ctx = egui::Context::default();
    app.handle_pending_imports(&ctx, 1.0);
    app.handle_pending_imports(&ctx, 1.1);
    assert!(app.entlayout_losses_prompt.is_some(), "{}", app.import_report_body);
    let message = &app.entlayout_losses_prompt.as_ref().unwrap().2;
    assert!(message.contains("KC_NO"));
    assert!(!message.contains("Transparent"));
    assert!(app.cross_keyboard_import_accepted(&path));
    std::fs::write(&path, "replacement file").unwrap();
    if cancel_unlock {
        app.vial_unlocked = Some(false);
        app.accept_entlayout_losses();
        assert!(app.unlock_open);
        app.dismiss_vial_unlock_preflight();
        assert!(app.cross_keyboard_import.is_none());
        assert!(app.entlayout_losses_accepted.is_none());
        assert!(app.pending_entlayout_import_path.is_none());
        app.import_report_open = false;
        assert!(!app.modal_or_popup_open(&ctx));
        return;
    }
    app.accept_entlayout_losses();
    app.handle_pending_imports(&ctx, 2.0);
    app.handle_pending_imports(&ctx, 2.1);
    assert!(app.cross_keyboard_import.is_none());
    assert!(app.entlayout_losses_prompt.is_none());
    assert_eq!(app.application_layout_settings().unwrap().layouts[&id].encoder_stacks[0][1].clockwise,
        0, "{}", app.import_report_body);
}
