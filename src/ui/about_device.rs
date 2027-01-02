use super::*;

fn yes_no(lang: crate::i18n::Language, value: bool) -> &'static str {
    match (lang, value) {
        (crate::i18n::Language::Russian, true) => "да",
        (crate::i18n::Language::Russian, false) => "нет",
        (crate::i18n::Language::English, true) => "yes",
        (crate::i18n::Language::English, false) => "no",
    }
}

fn text_or_unknown(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "Unknown"
    } else {
        trimmed
    }
}

use crate::i18n::{tr_catalog, tr_catalog_format, Language};

fn about_title(lang: Language, product: &str) -> String {
    if product.trim().is_empty() {
        return tr_catalog(lang, "about.device").to_owned();
    }
    tr_catalog_format(lang, "about.device_title", &[("model", product)])
}

fn device_model(info: &DeviceAboutInfo) -> &str {
    crate::device::product_display_name(
        info.vendor_id,
        info.product_id,
        info.definition_product_name.unwrap_or(&info.product),
    )
}

struct AboutRow {
    label: &'static str,
    tooltip: &'static str,
    value: String,
    monospace: bool,
}

fn localized_row(
    lang: crate::i18n::Language,
    ru_label: &'static str,
    en_label: &'static str,
    ru_tooltip: &'static str,
    en_tooltip: &'static str,
    value: impl Into<String>,
) -> AboutRow {
    match lang {
        crate::i18n::Language::Russian => AboutRow {
            label: ru_label,
            tooltip: ru_tooltip,
            value: value.into(),
            monospace: false,
        },
        crate::i18n::Language::English => AboutRow {
            label: en_label,
            tooltip: en_tooltip,
            value: value.into(),
            monospace: false,
        },
    }
}

fn localized_monospace_row(
    lang: crate::i18n::Language,
    ru_label: &'static str,
    en_label: &'static str,
    ru_tooltip: &'static str,
    en_tooltip: &'static str,
    value: impl Into<String>,
) -> AboutRow {
    let mut row = localized_row(lang, ru_label, en_label, ru_tooltip, en_tooltip, value);
    row.monospace = true;
    row
}

fn not_reported(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "не сообщается",
        crate::i18n::Language::English => "not reported",
    }
}

fn bytes_label(lang: crate::i18n::Language, bytes: u16) -> String {
    match lang {
        crate::i18n::Language::Russian => format!("{bytes} байт"),
        crate::i18n::Language::English => format!("{bytes} bytes"),
    }
}

fn macro_ext_keycodes_status(lang: crate::i18n::Language, info: &DeviceAboutInfo) -> String {
    if info.supports_macro_ext_keycodes {
        return yes_no(lang, true).to_owned();
    }

    match info.macro_ext_keycodes_disabled_reason {
        Some(MacroExtKeycodesDisabledReason::RmkVialMacroExtUnsupported) => match lang {
            crate::i18n::Language::Russian => {
                "нет, отключено для RMK macro compatibility".to_owned()
            }
            crate::i18n::Language::English => "no, disabled for RMK macro compatibility".to_owned(),
        },
        None => yes_no(lang, false).to_owned(),
    }
}

pub(super) fn battery_percent_text(lang: crate::i18n::Language, value: Option<u8>) -> String {
    value
        .map(|percent| format!("{percent}%"))
        .unwrap_or_else(|| not_reported(lang).to_owned())
}

/// The protocol the board speaks and its id: VIA and Vial over Vial, Rynk and
/// the Ergohaven revision on a Rynk board.
fn protocol_rows(lang: crate::i18n::Language, info: &DeviceAboutInfo) -> Vec<AboutRow> {
    let keyboard_id = format!("{:016X}", info.keyboard_id);
    let Some(rynk) = info.rynk else {
        return vec![
            localized_row(
                lang,
                "VIA protocol",
                "VIA protocol",
                "Версия VIA protocol",
                "VIA protocol version",
                info.via_protocol.to_string(),
            ),
            localized_row(
                lang,
                "Vial protocol",
                "Vial protocol",
                "Версия Vial protocol",
                "Vial protocol version",
                info.vial_protocol.to_string(),
            ),
            localized_monospace_row(
                lang,
                "Vial keyboard ID",
                "Vial keyboard ID",
                "Идентификатор клавиатуры Vial",
                "Vial keyboard identifier",
                keyboard_id,
            ),
        ];
    };
    // The connect refuses a board on any other version.
    let version = rmk_types_rynk::protocol::rynk::ProtocolVersion::CURRENT;
    vec![
        localized_row(
            lang,
            "Протокол",
            "Protocol",
            "Протокол RMK для настройки платы и его версия",
            "RMK's protocol for configuring the board, and its version",
            format!("Rynk {}.{}", version.major, version.minor),
        ),
        localized_row(
            lang,
            "Ревизия Ergohaven",
            "Ergohaven revision",
            "Ревизия команд Ergohaven в прошивке",
            "Revision of the Ergohaven commands in the firmware",
            rynk.revision.to_string(),
        ),
        localized_monospace_row(
            lang,
            "ID клавиатуры",
            "Keyboard ID",
            "keyboard_uid из GetErgohavenInfo: те же 8 байт, что Vial keyboard ID",
            "keyboard_uid from GetErgohavenInfo: the same 8 bytes as Vial's keyboard ID",
            keyboard_id,
        ),
    ]
}

/// What a Rynk board's firmware says it can do (`ErgohavenInfo::caps`).
fn rynk_capability_rows(lang: crate::i18n::Language, rynk: RynkAboutInfo) -> Vec<AboutRow> {
    use rmk_types_rynk::protocol::rynk::ergohaven::caps;
    let has = |cap: u32| rynk.caps & cap != 0;
    let russian = matches!(lang, crate::i18n::Language::Russian);
    let symbols = match (has(caps::UNIVERSAL_SYMBOLS), has(caps::RUSSIAN_LETTERS)) {
        (true, true) if russian => "да, с русскими буквами",
        (true, true) => "yes, with Russian letters",
        (symbols, _) => yes_no(lang, symbols),
    };
    let host: Vec<&str> = [
        (caps::HOST_TIME, "время", "time"),
        (caps::HOST_MEDIA, "медиа", "media"),
        (caps::HOST_KEYBOARD_LAYOUT, "раскладка", "layout"),
    ]
    .into_iter()
    .filter(|&(cap, ..)| has(cap))
    .map(|(_, ru, en)| if russian { ru } else { en })
    .collect();
    let host = if host.is_empty() {
        yes_no(lang, false).to_owned()
    } else {
        host.join(", ")
    };
    vec![
        localized_row(
            lang,
            "Universal Symbols",
            "Universal Symbols",
            "Прошивка понимает Universal Symbols и русские буквы среди них",
            "The firmware understands Universal Symbols, and the Russian letters among them",
            symbols,
        ),
        localized_row(
            lang,
            "Данные от компьютера",
            "Host data",
            "Что прошивка берёт от Entropy: время, медиа, раскладку",
            "What the firmware takes from Entropy: the time, media, the keyboard layout",
            host,
        ),
        localized_row(
            lang,
            "Заряд обеих половинок",
            "Battery of both halves",
            "Прошивка сообщает заряд каждой половинки",
            "The firmware reports the battery of each half",
            yes_no(lang, has(caps::BATTERY_HALVES)),
        ),
        localized_row(
            lang,
            "Layout options",
            "Layout options",
            "Прошивка читает и меняет layout options",
            "The firmware reads and changes layout options",
            yes_no(lang, has(caps::LAYOUT_OPTIONS)),
        ),
        localized_row(
            lang,
            "Отложенная запись",
            "Staged writes",
            "Раскладка и макросы доходят до flash после ответа, Entropy ждёт, пока запишутся",
            "Keymap and macro writes reach flash after the reply, and Entropy waits for them",
            yes_no(lang, has(caps::STAGED_WRITES)),
        ),
    ]
}

fn device_support_rows(lang: Language, info: &DeviceAboutInfo) -> Vec<AboutRow> {
    let macro_memory = info
        .macro_memory_bytes
        .map(|bytes| bytes_label(lang, bytes))
        .unwrap_or_else(|| not_reported(lang).to_owned());

    let mut rows = vec![
        localized_row(
            lang,
            "Производитель",
            "Manufacturer",
            "Производитель из HID или метаданных прошивки",
            "Manufacturer from HID or firmware metadata",
            text_or_unknown(&info.manufacturer),
        ),
        localized_row(
            lang,
            "Название в системе",
            "Name reported to the system",
            "Имя, под которым клавиатура видна системе",
            "The name this keyboard reports to the operating system",
            text_or_unknown(&info.product),
        ),
        localized_monospace_row(
            lang,
            "VID",
            "VID",
            "USB vendor ID",
            "USB vendor ID",
            format!("{:04X}", info.vendor_id),
        ),
        localized_monospace_row(
            lang,
            "PID",
            "PID",
            "USB product ID",
            "USB product ID",
            format!("{:04X}", info.product_id),
        ),
        localized_monospace_row(
            lang,
            "Путь устройства",
            "Device path",
            "Текущий HID path выбранной клавиатуры",
            "Current HID path of the selected keyboard",
            text_or_unknown(&info.path),
        ),
    ];
    rows.extend(protocol_rows(lang, info));
    rows.extend([
        localized_row(
            lang,
            "Macro entries",
            "Macro entries",
            "Количество macro слотов",
            "Number of macro slots",
            info.macro_entries.to_string(),
        ),
        localized_row(
            lang,
            "Macro memory",
            "Macro memory",
            "Память, доступная для macro",
            "Memory available for macros",
            macro_memory,
        ),
        localized_row(
            lang,
            "Macro delays",
            "Macro delays",
            "Поддержка задержек в macro",
            "Macro delay support",
            yes_no(lang, info.supports_macro_delays),
        ),
        localized_row(
            lang,
            "2-byte macro keycodes",
            "2-byte macro keycodes",
            "Поддержка complex macro keycodes",
            "Complex macro keycode support",
            macro_ext_keycodes_status(lang, info),
        ),
        localized_row(
            lang,
            "Tap Dance",
            "Tap Dance",
            "Количество Tap Dance слотов",
            "Number of Tap Dance slots",
            info.tap_dance_entries.to_string(),
        ),
        localized_row(
            lang,
            "Combos",
            "Combos",
            "Количество Combo слотов",
            "Number of Combo slots",
            info.combo_entries.to_string(),
        ),
        localized_row(
            lang,
            "Key Overrides",
            "Key Overrides",
            "Количество Key Override слотов",
            "Number of Key Override slots",
            info.key_override_entries.to_string(),
        ),
        localized_row(
            lang,
            "Alt Repeat",
            "Alt Repeat",
            "Количество Alt Repeat слотов",
            "Number of Alt Repeat slots",
            info.alt_repeat_entries.to_string(),
        ),
        localized_row(
            lang,
            "Caps Word",
            "Caps Word",
            "Поддержка Caps Word",
            "Caps Word support",
            yes_no(lang, info.caps_word),
        ),
        localized_row(
            lang,
            "Layer Lock",
            "Layer Lock",
            "Поддержка Layer Lock",
            "Layer Lock support",
            yes_no(lang, info.layer_lock),
        ),
        localized_row(
            lang,
            "QMK Settings",
            "QMK Settings",
            if info.rynk.is_some() {
                "Настройки по QSID через Rynk GetSetting"
            } else {
                "Поддержка Vial QMK Settings"
            },
            if info.rynk.is_some() {
                "Settings by QSID over Rynk GetSetting"
            } else {
                "Vial QMK Settings support"
            },
            yes_no(lang, info.qmk_settings),
        ),
    ]);
    if let Some(rynk) = info.rynk {
        rows.extend(rynk_capability_rows(lang, rynk));
    }

    rows
}

fn about_row(
    lang: Language,
    key: &'static str,
    tip: &'static str,
    value: impl Into<String>,
) -> AboutRow {
    AboutRow {
        label: tr_catalog(lang, key),
        tooltip: tr_catalog(lang, tip),
        value: value.into(),
        monospace: false,
    }
}

fn release_message(lang: Language, key: &'static str, version: &str) -> String {
    tr_catalog_format(lang, key, &[("version", version.trim_start_matches('v'))])
}

fn app_update_summary(lang: Language, state: &UpdateCheckState) -> String {
    let key = match state {
        UpdateCheckState::Idle => "about.not_checked",
        UpdateCheckState::Checking { .. } => "about.checking",
        UpdateCheckState::Failed(_) => "about.check_failed",
        UpdateCheckState::Ready(result) => {
            let key = match result.relation {
                VersionRelation::UpdateAvailable => match &result.asset {
                    UpdateAssetState::Available(_) => "about.update_available",
                    UpdateAssetState::MissingForPlatform => "about.no_download_for_platform",
                    UpdateAssetState::MetadataUnavailable => "about.release_available",
                },
                VersionRelation::UpToDate => "about.up_to_date",
                VersionRelation::DevelopmentBuild => "about.ahead_of_release",
                VersionRelation::Unknown => "about.cannot_compare",
            };
            return release_message(lang, key, &result.latest_version);
        }
    };
    tr_catalog(lang, key).to_owned()
}

fn firmware_update_summary(
    lang: Language,
    target: &FirmwareReleaseTarget,
    state: &FirmwareUpdateCheckState,
) -> String {
    let key = match state {
        FirmwareUpdateCheckState::Checking {
            target: checked, ..
        } if checked == target => "about.checking",
        FirmwareUpdateCheckState::Ready {
            target: checked,
            result,
        } if checked == target => {
            let key = match result.relation {
                VersionRelation::UpdateAvailable
                    if target.family == FirmwareReleaseFamily::QmkMigration =>
                {
                    "about.qmk_migration_available"
                }
                VersionRelation::UpdateAvailable => "about.update_available",
                VersionRelation::UpToDate => "about.up_to_date",
                VersionRelation::DevelopmentBuild => "about.ahead_of_release",
                VersionRelation::Unknown => "about.cannot_compare",
            };
            return release_message(lang, key, &result.latest_version);
        }
        FirmwareUpdateCheckState::Unavailable { target: checked } if checked == target => {
            "about.no_firmware_download"
        }
        FirmwareUpdateCheckState::Failed {
            target: checked, ..
        } if checked == target => "about.check_failed",
        _ => "about.not_checked",
    };
    tr_catalog(lang, key).to_owned()
}

fn firmware_result<'a>(
    target: Option<&FirmwareReleaseTarget>,
    state: &'a FirmwareUpdateCheckState,
) -> Option<&'a FirmwareUpdateCheckResult> {
    match state {
        FirmwareUpdateCheckState::Ready {
            target: checked,
            result,
        } if Some(checked) == target => Some(result),
        _ => None,
    }
}

fn device_overview_rows(
    lang: Language,
    info: &DeviceAboutInfo,
    state: &FirmwareUpdateCheckState,
) -> Vec<AboutRow> {
    let firmware = info
        .firmware_version
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let mut rows = vec![about_row(
        lang,
        "about.installed_firmware",
        "about.installed_firmware_tip",
        firmware.unwrap_or_else(|| tr_catalog(lang, "about.firmware_unknown")),
    )];
    if let Some(target) = &info.firmware_update_target {
        rows.push(about_row(
            lang,
            "about.firmware_updates",
            "about.firmware_updates_tip",
            firmware_update_summary(lang, target, state),
        ));
        if firmware_result(Some(target), state).is_some() {
            rows.push(about_row(
                lang,
                "about.before_flashing",
                "about.backup_tip",
                tr_catalog(lang, "about.backup_layout"),
            ));
        }
    }
    if let Some(battery) = info.battery_halves {
        for ((value, powered), (name, tip)) in battery.readings().into_iter().zip([
            ("about.left_charge", "about.left_charge_tip"),
            ("about.right_charge", "about.right_charge_tip"),
        ]) {
            let usb = tr_catalog(lang, "about.usb_power_connected");
            let summary = match (value, powered == Some(true)) {
                (Some(value), true) => {
                    format!("{} · {usb}", battery_percent_text(lang, Some(value)))
                }
                (None, true) => usb.to_owned(),
                (Some(value), false) => battery_percent_text(lang, Some(value)),
                (None, false) => continue,
            };
            rows.push(about_row(lang, name, tip, summary));
        }
    }
    rows
}

fn app_support_rows(lang: Language, state: &UpdateCheckState) -> Vec<AboutRow> {
    let mut rows = vec![
        about_row(
            lang,
            "about.platform",
            "about.platform_tip",
            crate::app::current_platform_label(),
        ),
        about_row(
            lang,
            "about.build",
            "about.build_tip",
            crate::app::current_build_label(),
        ),
    ];
    if let UpdateCheckState::Failed(error) = state {
        rows.push(about_row(
            lang,
            "about.error",
            "about.error_tip",
            error.as_str(),
        ));
    }
    rows
}

fn draw_about_rows(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    lang: Language,
    overview: Vec<AboutRow>,
    support: impl FnOnce() -> Vec<AboutRow>,
    bottom_reserve: f32,
) -> egui::Rect {
    use crate::ui_style::{
        allocate_ui_at_rect, modern_button, paint_floating_scrollbar_handle,
        settings_list_row_with_tooltip, ResponsiveMetrics,
    };
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let details_id = ui.make_persistent_id((id_salt, "show_support"));
    let expanded = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(details_id))
        .unwrap_or(false);
    let details_index = overview.len();
    let mut rows = overview.into_iter().map(Some).collect::<Vec<_>>();
    rows.push(None);
    if expanded {
        rows.extend(support().into_iter().map(Some));
    }
    let list =
        allocate_adaptive_settings_list_viewport(ui, id_salt, metrics, rows.len(), bottom_reserve);
    let mut toggle = false;
    allocate_ui_at_rect(ui, list.content_rect, |ui| {
        ui.set_clip_rect(list.viewport);
        ui.set_min_size(list.content_rect.size());
        ui.spacing_mut().item_spacing.y = 0.0;
        let tooltip_enabled = !list.suppress_tooltips;
        let control_width = (list.row_content_width * 0.57).min(metrics.value(385.0));
        for row in &rows[list.first_visible_row..list.last_visible_row] {
            let (label, tooltip) = match row {
                Some(row) => (row.label, row.tooltip),
                None => (
                    tr_catalog(lang, "about.support_details"),
                    tr_catalog(lang, "about.support_details_tip"),
                ),
            };
            settings_list_row_with_tooltip(
                ui,
                list.row_content_width,
                list.row_height,
                label,
                true,
                tooltip_enabled.then_some(tooltip),
                control_width,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(row) = row {
                            let mut text = RichText::new(row.value.as_str())
                                .size(metrics.settings_control_font_size());
                            if row.monospace {
                                text = text.monospace();
                            }
                            ui.add(
                                egui::Label::new(text)
                                    .truncate()
                                    .show_tooltip_when_elided(tooltip_enabled),
                            );
                        } else {
                            let caption = tr_catalog(
                                lang,
                                if expanded {
                                    "about.hide_details"
                                } else {
                                    "about.show_details"
                                },
                            );
                            let size = egui::vec2(
                                metrics.value(94.0).min(ui.available_width()),
                                metrics.settings_control_height(),
                            );
                            toggle = modern_button(ui, caption, size, true).clicked();
                        }
                    });
                },
            );
        }
    });
    if toggle {
        ui.ctx().data_mut(|d| d.insert_temp(details_id, !expanded));
        // If a short window has only room for the disclosure, opening it
        // should reveal the first actual support row instead of staying put.
        if !expanded && details_index + 1 >= list.last_visible_row {
            request_settings_list_row_visible(ui, id_salt, details_index + 1);
        }
        ui.ctx().request_repaint();
    }
    if list.has_scrollbar {
        paint_floating_scrollbar_handle(
            ui,
            list.track_rect,
            list.handle_height,
            list.scroll_ratio,
            list.track_hovered,
        );
    }
    list.viewport
}

fn about_actions(
    ui: &mut egui::Ui,
    viewport: egui::Rect,
    count: usize,
    draw: impl FnOnce(&mut egui::Ui, egui::Vec2),
) {
    use crate::ui_style::{allocate_ui_at_rect, ResponsiveMetrics};
    let metrics = ResponsiveMetrics::from_ctx(ui.ctx());
    let gap = metrics.value(8.0);
    let width = ((ui.available_width() - gap * (count - 1) as f32) / count as f32)
        .clamp(0.0, metrics.value(132.0));
    let size = egui::vec2(width, metrics.settings_control_height());
    let rect = fixed_settings_action_bar_rect(viewport, metrics, size, count, gap);
    allocate_ui_at_rect(ui, rect, |ui| {
        ui.set_min_size(rect.size());
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            draw(ui, size);
        });
    });
}

fn about_action_reserve(ctx: &egui::Context) -> f32 {
    let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ctx);
    settings_action_bar_reserve(metrics, egui::vec2(0.0, metrics.settings_control_height()))
}

fn update_button(ui: &mut egui::Ui, lang: Language, size: egui::Vec2, checking: bool) -> bool {
    let label = tr_catalog(
        lang,
        if checking {
            "about.checking_button"
        } else {
            "about.check_updates"
        },
    );
    crate::ui_style::modern_button(ui, label, size, !checking).clicked()
}

fn browser_button(
    ui: &mut egui::Ui,
    lang: Language,
    size: egui::Vec2,
    label: &'static str,
    tooltip: &'static str,
    url: &str,
    status: &mut String,
) {
    if crate::ui_style::modern_button(ui, tr_catalog(lang, label), size, true)
        .on_hover_text(tr_catalog(lang, tooltip))
        .clicked()
        && !crate::app::open_url_in_browser(url)
    {
        *status = tr_catalog(lang, "about.browser_failed").to_owned();
    }
}

impl EntropyApp {
    pub(super) fn draw_about_device_page(&mut self, ui: &mut egui::Ui, content_rect: egui::Rect) {
        let lang = self.app_settings.language;
        let Some(info) = self.device_about_info.as_ref() else {
            settings_page(
                ui,
                content_rect,
                tr_catalog(lang, "about.no_keyboard"),
                tr_catalog(lang, "about.connect_keyboard"),
                |_| {},
            );
            return;
        };
        let title = about_title(lang, device_model(info));
        let target = info.firmware_update_target.as_ref();
        let supported = target.is_some();
        let retry_target = target.cloned();
        let checking = supported
            && matches!(&self.firmware_update_check,
            FirmwareUpdateCheckState::Checking { target: checked, .. } if Some(checked) == target);
        let ready = firmware_result(target, &self.firmware_update_check).cloned();
        let overview = device_overview_rows(lang, info, &self.firmware_update_check);
        let support = || {
            let mut rows = device_support_rows(lang, info);
            if let FirmwareUpdateCheckState::Failed {
                target: checked,
                error,
            } = &self.firmware_update_check
            {
                if Some(checked) == target {
                    rows.insert(
                        0,
                        about_row(lang, "about.error", "about.error_tip", error.as_str()),
                    );
                }
            }
            rows
        };
        #[cfg(not(target_arch = "wasm32"))]
        let guided_update_available = target
            .zip(ready.as_ref())
            .and_then(|(target, result)| {
                let device = self
                    .selected_device
                    .and_then(|i| self.device_manager.devices().get(i))?;
                super::firmware_flash_ui::update_profile(device, target, result)
            })
            .is_some();
        #[cfg(target_arch = "wasm32")]
        let guided_update_available = false;
        #[cfg(not(target_arch = "wasm32"))]
        let mut open_guide = false;
        let mut retry = false;
        settings_page(
            ui,
            content_rect,
            &title,
            tr_catalog(lang, "about.device_description"),
            |ui| {
                let reserve = if supported {
                    about_action_reserve(ui.ctx())
                } else {
                    0.0
                };
                let viewport =
                    draw_about_rows(ui, "about_device", lang, overview, support, reserve);
                if supported {
                    about_actions(
                        ui,
                        viewport,
                        1 + 2 * usize::from(ready.is_some()) + usize::from(guided_update_available),
                        |ui, size| {
                            retry = update_button(ui, lang, size, checking);
                            if let Some(result) = &ready {
                                browser_button(
                                    ui,
                                    lang,
                                    size,
                                    "about.release_notes",
                                    "about.firmware_notes_tip",
                                    &result.release_url,
                                    &mut self.status_msg,
                                );
                                browser_button(
                                    ui,
                                    lang,
                                    size,
                                    "about.download",
                                    "about.backup_tip",
                                    &result.asset.url,
                                    &mut self.status_msg,
                                );
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            if guided_update_available {
                                let label = match lang {
                                    Language::English => "Update firmware…",
                                    Language::Russian => "Обновить прошивку…",
                                };
                                let response =
                                    crate::ui_style::modern_button(ui, label, size, true);
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, label)
                                });
                                open_guide = response.clicked();
                            }
                        },
                    );
                }
            },
        );
        if retry {
            self.firmware_update_check = crate::app::start_firmware_update_check(retry_target);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if open_guide {
            if let Some(result) = ready {
                self.open_firmware_flash(result);
            }
        }
    }

    pub(super) fn draw_about_entropy_page(&mut self, ui: &mut egui::Ui, content_rect: egui::Rect) {
        let lang = self.app_settings.language;
        let flatpak_updates = crate::app::app_updates_managed_by_flatpak();
        let subtitle = tr_catalog_format(
            lang,
            "about.app_version",
            &[("version", env!("ENTROPY_PUBLIC_VERSION"))],
        );
        let overview = vec![about_row(
            lang,
            "about.app_updates",
            "about.app_updates_tip",
            if flatpak_updates {
                tr_catalog(lang, "about.app_updates_flatpak").to_owned()
            } else {
                app_update_summary(lang, &self.update_check)
            },
        )];
        let checking = matches!(self.update_check, UpdateCheckState::Checking { .. });
        let ready = match &self.update_check {
            UpdateCheckState::Ready(result) if !flatpak_updates => Some(result),
            _ => None,
        };
        let download = ready
            .filter(|r| r.relation == VersionRelation::UpdateAvailable)
            .and_then(UpdateCheckResult::downloadable_asset);
        let licenses_id = ui.make_persistent_id("font_licenses");
        let mut show_licenses = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(licenses_id))
            .unwrap_or(false);
        let mut retry = false;
        settings_page(
            ui,
            content_rect,
            tr_catalog(lang, "about.entropy"),
            &subtitle,
            |ui| {
                let viewport = draw_about_rows(
                    ui,
                    "about_entropy",
                    lang,
                    overview,
                    || app_support_rows(lang, &self.update_check),
                    about_action_reserve(ui.ctx()),
                );
                about_actions(
                    ui,
                    viewport,
                    1 + usize::from(!flatpak_updates)
                        + usize::from(ready.is_some())
                        + usize::from(download.is_some()),
                    |ui, size| {
                        if crate::ui_style::modern_button(
                            ui,
                            tr_catalog(lang, "about.licenses"),
                            size,
                            true,
                        )
                        .on_hover_text(tr_catalog(lang, "display_settings.font_licenses"))
                        .clicked()
                        {
                            show_licenses = true;
                        }
                        if !flatpak_updates {
                            retry = update_button(ui, lang, size, checking);
                        }
                        if let Some(result) = ready {
                            browser_button(
                                ui,
                                lang,
                                size,
                                "about.release_notes",
                                "about.release_notes_tip",
                                &result.release_url,
                                &mut self.status_msg,
                            );
                        }
                        if let Some(asset) = download {
                            browser_button(
                                ui,
                                lang,
                                size,
                                "about.download",
                                "about.download_app_tip",
                                &asset.url,
                                &mut self.status_msg,
                            );
                        }
                    },
                );
            },
        );
        if retry {
            self.update_check = crate::app::start_update_check();
        }
        if show_licenses {
            egui::Window::new(tr_catalog(lang, "display_settings.font_licenses"))
                .open(&mut show_licenses)
                .default_size(egui::vec2(650.0, 450.0))
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(include_str!("../../assets/FONT-LICENSES.txt"));
                    });
                });
        }
        ui.ctx()
            .data_mut(|d| d.insert_temp(licenses_id, show_licenses));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update_state(asset: UpdateAssetState) -> UpdateCheckState {
        UpdateCheckState::Ready(UpdateCheckResult {
            latest_version: "v0.3.21".to_owned(),
            release_url: "https://github.com/ergohaven/entropy/releases/tag/v0.3.21".to_owned(),
            asset,
            relation: VersionRelation::UpdateAvailable,
        })
    }

    #[test]
    fn k03_qube_presentation_about_distinguishes_model_from_usb_metadata() {
        let info = DeviceAboutInfo {
            vendor_id: 0xE126,
            product_id: 0x0070,
            product: "K:03".into(),
            definition_product_name: Some("K03 (Qube)"),
            ..Default::default()
        };
        assert_eq!(device_model(&info), "K03 (Qube)");
        assert_eq!(info.product, "K:03");
    }

    #[test]
    fn macropad_v3_uses_short_name_in_about_rows_and_rendered_title() {
        for product in ["M4CR0Pad v3", "Macropad v3", "Ль"] {
            let info = DeviceAboutInfo {
                vendor_id: 0xE126,
                product_id: 0x0042,
                product: product.to_owned(),
                ..Default::default()
            };
            for lang in [
                crate::i18n::Language::English,
                crate::i18n::Language::Russian,
            ] {
                assert_eq!(device_model(&info), "Macropad", "reported {product}");
                let ctx = egui::Context::default();
                let cc = eframe::CreationContext::_new_kittest(ctx.clone());
                let mut app = EntropyApp::new(&cc);
                app.app_settings.language = lang;
                app.device_about_info = Some(info.clone());
                let output = crate::app::discard_texture_deltas(ctx.run_pass(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1200.0, 900.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|ui| {
                            egui::CentralPanel::default().show(ui, |ui| {
                                app.draw_about_device_page(ui, ui.max_rect());
                            })
                        });
                    },
                ));
                let texts = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) => Some(text.galley.text()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let expected_title = about_title(lang, "Macropad");
                assert!(texts.contains(&expected_title.as_str()), "{texts:?}");
                assert!(
                    !texts
                        .iter()
                        .any(|text| text.contains(product) && product != "Macropad"),
                    "{texts:?}"
                );
                // Rendering must not rename storage/identity metadata.
                assert_eq!(app.device_about_info.as_ref().unwrap().product, product);
                assert!(app
                    .device_about_info
                    .as_ref()
                    .unwrap()
                    .firmware_update_target
                    .is_none());
            }
        }
    }

    #[test]
    fn macro_ext_status_explains_rmk_guard() {
        let info = DeviceAboutInfo {
            supports_macro_ext_keycodes: false,
            macro_ext_keycodes_disabled_reason: Some(
                MacroExtKeycodesDisabledReason::RmkVialMacroExtUnsupported,
            ),
            ..Default::default()
        };

        assert!(macro_ext_keycodes_status(crate::i18n::Language::English, &info).contains("RMK"));
    }

    fn value_of<'a>(rows: &'a [AboutRow], label: &str) -> Option<&'a str> {
        rows.iter()
            .find(|row| row.label == label)
            .map(|row| row.value.as_str())
    }

    #[test]
    fn a_rynk_board_shows_its_protocol_revision_and_caps_instead_of_vial() {
        use rmk_types_rynk::protocol::rynk::ergohaven::caps;
        let info = DeviceAboutInfo {
            keyboard_id: 0x0123_4567_89AB_CDEF,
            qmk_settings: true,
            rynk: Some(RynkAboutInfo {
                revision: 2,
                caps: caps::UNIVERSAL_SYMBOLS
                    | caps::RUSSIAN_LETTERS
                    | caps::HOST_TIME
                    | caps::HOST_KEYBOARD_LAYOUT
                    | caps::STAGED_WRITES,
            }),
            ..Default::default()
        };
        let version = rmk_types_rynk::protocol::rynk::ProtocolVersion::CURRENT;
        let protocol = format!("Rynk {}.{}", version.major, version.minor);

        let rows = device_support_rows(crate::i18n::Language::English, &info);
        for vial in ["VIA protocol", "Vial protocol", "Vial keyboard ID"] {
            assert_eq!(value_of(&rows, vial), None, "{vial} is not a Rynk row");
        }
        assert_eq!(value_of(&rows, "Protocol"), Some(protocol.as_str()));
        assert_eq!(value_of(&rows, "Ergohaven revision"), Some("2"));
        assert_eq!(value_of(&rows, "Keyboard ID"), Some("0123456789ABCDEF"));
        assert_eq!(
            value_of(&rows, "Universal Symbols"),
            Some("yes, with Russian letters")
        );
        assert_eq!(value_of(&rows, "Host data"), Some("time, layout"));
        assert_eq!(value_of(&rows, "Battery of both halves"), Some("no"));
        assert_eq!(value_of(&rows, "Layout options"), Some("no"));
        assert_eq!(value_of(&rows, "Staged writes"), Some("yes"));
        let settings = rows.iter().find(|row| row.label == "QMK Settings").unwrap();
        assert!(settings.tooltip.contains("Rynk"), "{}", settings.tooltip);

        let rows = device_support_rows(crate::i18n::Language::Russian, &info);
        assert_eq!(value_of(&rows, "Протокол"), Some(protocol.as_str()));
        assert_eq!(value_of(&rows, "ID клавиатуры"), Some("0123456789ABCDEF"));
        assert_eq!(
            value_of(&rows, "Universal Symbols"),
            Some("да, с русскими буквами")
        );
        assert_eq!(
            value_of(&rows, "Данные от компьютера"),
            Some("время, раскладка")
        );
    }

    #[test]
    fn a_vial_board_keeps_its_protocol_rows() {
        let info = DeviceAboutInfo {
            via_protocol: 9,
            vial_protocol: 6,
            keyboard_id: 0x0123_4567_89AB_CDEF,
            ..Default::default()
        };
        let rows = device_support_rows(crate::i18n::Language::English, &info);
        assert_eq!(value_of(&rows, "VIA protocol"), Some("9"));
        assert_eq!(value_of(&rows, "Vial protocol"), Some("6"));
        assert_eq!(
            value_of(&rows, "Vial keyboard ID"),
            Some("0123456789ABCDEF")
        );
        for rynk in [
            "Protocol",
            "Ergohaven revision",
            "Host data",
            "Staged writes",
        ] {
            assert_eq!(value_of(&rows, rynk), None, "{rynk} is a Rynk row");
        }
        let settings = rows.iter().find(|row| row.label == "QMK Settings").unwrap();
        assert_eq!(settings.tooltip, "Vial QMK Settings support");
    }

    #[test]
    fn update_summary_distinguishes_missing_download_from_missing_metadata() {
        for lang in [Language::English, Language::Russian] {
            for (asset, key) in [
                (
                    UpdateAssetState::MissingForPlatform,
                    "about.no_download_for_platform",
                ),
                (
                    UpdateAssetState::MetadataUnavailable,
                    "about.release_available",
                ),
            ] {
                assert_eq!(
                    app_update_summary(lang, &update_state(asset)),
                    release_message(lang, key, "0.3.21")
                );
            }
        }
    }

    #[test]
    fn device_overview_keeps_diagnostics_private_until_disclosed() {
        let info = DeviceAboutInfo {
            product: "K04".into(),
            firmware_version: Some("0.4".into()),
            ..Default::default()
        };
        let lang = Language::English;
        let rows = device_overview_rows(lang, &info, &FirmwareUpdateCheckState::Unsupported);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].value, "0.4");
        assert!(value_of(&rows, "VID").is_none());
        assert!(value_of(&device_support_rows(lang, &info), "VID").is_some());
    }

    #[test]
    fn a_matching_firmware_download_keeps_the_backup_warning_visible() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.4".into(),
            asset_prefix: "k04".into(),
        };
        let info = DeviceAboutInfo {
            firmware_update_target: Some(target.clone()),
            ..Default::default()
        };
        let state = |target| FirmwareUpdateCheckState::Ready {
            target,
            result: FirmwareUpdateCheckResult {
                latest_version: "v0.5".into(),
                qmk_release_order: None,
                release_url: String::new(),
                asset: UpdateAsset {
                    name: "k04.zip".into(),
                    url: String::new(),
                },
                relation: VersionRelation::UpdateAvailable,
            },
        };
        for lang in [Language::English, Language::Russian] {
            let rows = device_overview_rows(lang, &info, &state(target.clone()));
            assert_eq!(
                rows[1].value,
                release_message(lang, "about.update_available", "0.5")
            );
            assert_eq!(rows[2].value, tr_catalog(lang, "about.backup_layout"));
            assert!(value_of(&rows, "Firmware package").is_none());
            let other = FirmwareReleaseTarget {
                asset_prefix: "different".into(),
                ..target.clone()
            };
            let stale = state(other);
            assert!(firmware_result(Some(&target), &stale).is_none());
            assert_eq!(device_overview_rows(lang, &info, &stale).len(), 2);
        }
    }
}
