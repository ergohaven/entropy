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

fn about_title(lang: crate::i18n::Language, product: &str) -> String {
    let product = text_or_unknown(product);
    match lang {
        crate::i18n::Language::Russian => format!("Об устройстве {product}"),
        crate::i18n::Language::English => format!("About {product}"),
    }
}

fn about_empty_title(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Нет данных об устройстве",
        crate::i18n::Language::English => "No device information",
    }
}

fn about_empty_detail(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Подключите клавиатуру, чтобы открыть About Device",
        crate::i18n::Language::English => "Connect a keyboard to open About Device",
    }
}

fn about_entropy_title(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Об Entropy",
        crate::i18n::Language::English => "About Entropy",
    }
}

fn about_entropy_description(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Версия приложения и обновления для вашей ОС",
        crate::i18n::Language::English => "Application version and updates for your OS",
    }
}

fn device_about_description(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Информация от выбранной подключенной клавиатуры",
        crate::i18n::Language::English => "Information reported by the selected connected keyboard",
    }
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

fn firmware_update_rows(
    lang: crate::i18n::Language,
    target: &FirmwareReleaseTarget,
    state: &FirmwareUpdateCheckState,
) -> Vec<AboutRow> {
    let state_matches = crate::app::firmware_update_target(state) == Some(target);
    let latest = if state_matches {
        match state {
            FirmwareUpdateCheckState::Ready { result, .. } => result.latest_version.clone(),
            FirmwareUpdateCheckState::Checking { .. } => match lang {
                crate::i18n::Language::Russian => "проверяется".to_owned(),
                crate::i18n::Language::English => "checking".to_owned(),
            },
            _ => not_reported(lang).to_owned(),
        }
    } else {
        not_reported(lang).to_owned()
    };
    let status = if !state_matches {
        match lang {
            crate::i18n::Language::Russian => "не проверялось".to_owned(),
            crate::i18n::Language::English => "not checked".to_owned(),
        }
    } else {
        match state {
            FirmwareUpdateCheckState::Unsupported => match lang {
                crate::i18n::Language::Russian => "не поддерживается".to_owned(),
                crate::i18n::Language::English => "not supported".to_owned(),
            },
            FirmwareUpdateCheckState::Checking { .. } => match lang {
                crate::i18n::Language::Russian => "проверяем GitHub Releases".to_owned(),
                crate::i18n::Language::English => "checking GitHub Releases".to_owned(),
            },
            FirmwareUpdateCheckState::Ready { result, .. } => match result.relation {
                VersionRelation::UpdateAvailable
                    if target.family == crate::app::FirmwareReleaseFamily::QmkMigration =>
                {
                    let migration = match lang {
                        crate::i18n::Language::Russian => "доступен переход на QMK/Vial",
                        crate::i18n::Language::English => "QMK/Vial migration available",
                    };
                    format!("{migration}. {}", backup_before_update(lang))
                }
                VersionRelation::UpdateAvailable => format!(
                    "{}. {}",
                    match lang {
                        crate::i18n::Language::Russian => "доступно обновление",
                        crate::i18n::Language::English => "update available",
                    },
                    backup_before_update(lang)
                ),
                VersionRelation::UpToDate => match lang {
                    crate::i18n::Language::Russian => "актуальная версия".to_owned(),
                    crate::i18n::Language::English => "up to date".to_owned(),
                },
                VersionRelation::Unknown => match lang {
                    crate::i18n::Language::Russian => "не удалось сравнить сборки".to_owned(),
                    crate::i18n::Language::English => "could not compare builds".to_owned(),
                },
                VersionRelation::DevelopmentBuild => match lang {
                    crate::i18n::Language::Russian => {
                        "установленная прошивка новее опубликованной".to_owned()
                    }
                    crate::i18n::Language::English => {
                        "installed firmware is newer than published".to_owned()
                    }
                },
            },
            FirmwareUpdateCheckState::Unavailable { .. } => match lang {
                crate::i18n::Language::Russian => "опубликованный пакет не найден".to_owned(),
                crate::i18n::Language::English => "published package not found".to_owned(),
            },
            FirmwareUpdateCheckState::Failed { error, .. } => match lang {
                crate::i18n::Language::Russian => format!("ошибка: {error}"),
                crate::i18n::Language::English => format!("error: {error}"),
            },
        }
    };
    let asset = if state_matches {
        match state {
            FirmwareUpdateCheckState::Ready { result, .. } => result.asset.name.clone(),
            FirmwareUpdateCheckState::Unavailable { .. } => match lang {
                crate::i18n::Language::Russian => "не опубликован".to_owned(),
                crate::i18n::Language::English => "not published".to_owned(),
            },
            _ => not_reported(lang).to_owned(),
        }
    } else {
        not_reported(lang).to_owned()
    };

    vec![
        localized_monospace_row(
            lang,
            "Последняя прошивка",
            "Latest firmware",
            "Новая стабильная версия прошивки с пакетом именно для этого устройства",
            "Newest stable firmware release containing a package for this exact device",
            latest,
        ),
        localized_row(
            lang,
            "Статус прошивки",
            "Firmware status",
            "Результат автоматической проверки обновления прошивки",
            "Automatic firmware update check result",
            status,
        ),
        localized_row(
            lang,
            "Пакет прошивки",
            "Firmware package",
            "Архив GitHub Release для модели и топологии устройства",
            "GitHub Release archive for this device model and topology",
            asset,
        ),
    ]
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

fn device_about_rows(
    lang: crate::i18n::Language,
    info: &DeviceAboutInfo,
    firmware_update_check: &FirmwareUpdateCheckState,
) -> Vec<AboutRow> {
    let firmware_version = info
        .firmware_version
        .as_deref()
        .map(text_or_unknown)
        .unwrap_or_else(|| not_reported(lang));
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
            "Устройство",
            "Product",
            if info.definition_product_name.is_some() {
                "Модель из дескриптора прошивки"
            } else {
                "USB product string"
            },
            if info.definition_product_name.is_some() {
                "Model from the firmware board definition"
            } else {
                "USB product string"
            },
            text_or_unknown(crate::device::product_display_name(
                info.vendor_id,
                info.product_id,
                info.definition_product_name.unwrap_or(&info.product),
            )),
        ),
        match info.rynk {
            Some(_) => localized_row(
                lang,
                "Версия прошивки",
                "Firmware version",
                "Версия, которую плата сообщает в GetErgohavenInfo",
                "The version the board reports in GetErgohavenInfo",
                firmware_version,
            ),
            None => localized_row(
                lang,
                "Версия прошивки",
                "Firmware version",
                "Runtime VIA id_firmware_version, fallback на Vial JSON metadata",
                "Runtime VIA id_firmware_version, fallback from Vial JSON metadata",
                firmware_version,
            ),
        },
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

    let firmware_update_row_count = if let Some(target) = &info.firmware_update_target {
        let update_rows = firmware_update_rows(lang, target, firmware_update_check);
        let count = update_rows.len();
        rows.splice(3..3, update_rows);
        count
    } else {
        0
    };

    if let Some(battery) = info.battery_halves {
        let battery_row_index = 3 + firmware_update_row_count;
        let (left, right) = if info.rynk.is_some() {
            (
                "Rynk GetBatteryHalves, left half",
                "Rynk GetBatteryHalves, right half",
            )
        } else {
            (
                "VIA CustomGetValue 0xE8/0x01, left half",
                "VIA CustomGetValue 0xE8/0x01, right half",
            )
        };
        rows.insert(
            battery_row_index,
            localized_row(
                lang,
                "Заряд левой половинки",
                "Left half battery",
                left,
                left,
                battery_percent_text(lang, battery.left),
            ),
        );
        rows.insert(
            battery_row_index + 1,
            localized_row(
                lang,
                "Заряд правой половинки",
                "Right half battery",
                right,
                right,
                battery_percent_text(lang, battery.right),
            ),
        );
    }

    rows
}

fn about_entropy_update_rows(
    lang: crate::i18n::Language,
    update_check: &UpdateCheckState,
) -> Vec<AboutRow> {
    vec![
        localized_row(
            lang,
            "Приложение",
            "Application",
            "Название программы",
            "Application name",
            "Entropy",
        ),
        localized_monospace_row(
            lang,
            "Версия",
            "Version",
            "Версия из Cargo package metadata",
            "Version from Cargo package metadata",
            crate::app::current_build_label(),
        ),
        localized_row(
            lang,
            "Платформа",
            "Platform",
            "ОС и архитектура текущей сборки",
            "OS and architecture of this build",
            update_platform_text(update_check),
        ),
        localized_monospace_row(
            lang,
            "Последняя версия",
            "Latest version",
            "Последняя доступная версия для выбранного канала обновлений",
            "Latest available version on the selected update track",
            latest_release_text(lang, update_check),
        ),
        localized_row(
            lang,
            "Статус обновления",
            "Update status",
            "Результат проверки обновлений",
            "Update check result",
            update_status_text(lang, update_check),
        ),
        localized_row(
            lang,
            "Файл обновления",
            "Update file",
            "Подходящий файл обновления для этой ОС",
            "Update download selected for this OS",
            update_asset_text(lang, update_check),
        ),
    ]
}

fn update_platform_text(update_check: &UpdateCheckState) -> String {
    match update_check {
        UpdateCheckState::Ready(result) => result.platform_label.clone(),
        _ => crate::app::current_platform_label(),
    }
}

fn latest_release_text(lang: crate::i18n::Language, update_check: &UpdateCheckState) -> String {
    match update_check {
        UpdateCheckState::Ready(result) => result.latest_version.clone(),
        UpdateCheckState::Checking { .. } => match lang {
            crate::i18n::Language::Russian => "проверяется".to_owned(),
            crate::i18n::Language::English => "checking".to_owned(),
        },
        _ => not_reported(lang).to_owned(),
    }
}

fn update_status_text(lang: crate::i18n::Language, update_check: &UpdateCheckState) -> String {
    match update_check {
        UpdateCheckState::Idle => match lang {
            crate::i18n::Language::Russian => "не проверялось".to_owned(),
            crate::i18n::Language::English => "not checked".to_owned(),
        },
        UpdateCheckState::Checking { .. } => match lang {
            crate::i18n::Language::Russian => "проверяем GitHub".to_owned(),
            crate::i18n::Language::English => "checking GitHub".to_owned(),
        },
        UpdateCheckState::Ready(result) => match result.relation {
            VersionRelation::UpdateAvailable => match lang {
                crate::i18n::Language::Russian => "доступно обновление".to_owned(),
                crate::i18n::Language::English => "update available".to_owned(),
            },
            VersionRelation::UpToDate => match lang {
                crate::i18n::Language::Russian => "актуальная версия".to_owned(),
                crate::i18n::Language::English => "up to date".to_owned(),
            },
            VersionRelation::Unknown => match lang {
                crate::i18n::Language::Russian => "не удалось сравнить сборки".to_owned(),
                crate::i18n::Language::English => "could not compare builds".to_owned(),
            },
            VersionRelation::DevelopmentBuild => match lang {
                crate::i18n::Language::Russian => "сборка для разработки".to_owned(),
                crate::i18n::Language::English => "development build".to_owned(),
            },
        },
        UpdateCheckState::Failed(error) => match lang {
            crate::i18n::Language::Russian => format!("ошибка: {error}"),
            crate::i18n::Language::English => format!("error: {error}"),
        },
    }
}

fn update_asset_text(lang: crate::i18n::Language, update_check: &UpdateCheckState) -> String {
    match update_check {
        UpdateCheckState::Ready(result) => match &result.asset {
            UpdateAssetState::Available(asset) => asset.name.clone(),
            UpdateAssetState::MetadataUnavailable => match lang {
                crate::i18n::Language::Russian => "данные о файле недоступны".to_owned(),
                crate::i18n::Language::English => "file metadata unavailable".to_owned(),
            },
            UpdateAssetState::MissingForPlatform => match lang {
                crate::i18n::Language::Russian => "нет файла для этой ОС".to_owned(),
                crate::i18n::Language::English => "no file for this OS".to_owned(),
            },
        },
        _ => not_reported(lang).to_owned(),
    }
}

fn check_updates_label(lang: crate::i18n::Language, checking: bool) -> &'static str {
    match (lang, checking) {
        (crate::i18n::Language::Russian, true) => "Проверяем...",
        (crate::i18n::Language::Russian, false) => "Проверить",
        (crate::i18n::Language::English, true) => "Checking...",
        (crate::i18n::Language::English, false) => "Check",
    }
}

fn download_update_label(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Скачать",
        crate::i18n::Language::English => "Download",
    }
}

/// The new firmware can wipe the keyboard's storage (moving to Rynk does),
/// so the layout comes back only from a file.
fn backup_before_update(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => {
            "Перед прошивкой экспортируйте раскладку (.entlayout): новая прошивка может очистить память клавиатуры"
        }
        crate::i18n::Language::English => {
            "Export your layout (.entlayout) before flashing: the new firmware may clear the keyboard's storage"
        }
    }
}

fn changelog_label(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Changelog",
        crate::i18n::Language::English => "Changelog",
    }
}

fn changelog_tooltip(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Открывает changelog релиза на GitHub",
        crate::i18n::Language::English => "Opens the GitHub release changelog",
    }
}

fn browser_open_failed(lang: crate::i18n::Language) -> &'static str {
    match lang {
        crate::i18n::Language::Russian => "Не удалось открыть ссылку в браузере",
        crate::i18n::Language::English => "Failed to open link in the browser",
    }
}

fn draw_about_rows(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    metrics: crate::ui_style::ResponsiveMetrics,
    rows: &[AboutRow],
    bottom_reserve: f32,
) -> egui::Rect {
    let list =
        allocate_adaptive_settings_list_viewport(ui, id_salt, metrics, rows.len(), bottom_reserve);

    crate::ui_style::allocate_ui_at_rect(ui, list.content_rect, |ui| {
        ui.set_clip_rect(list.viewport);
        ui.set_min_size(list.content_rect.size());
        ui.spacing_mut().item_spacing.y = 0.0;
        let tooltip_enabled = !list.suppress_tooltips;
        let control_width = metrics.value(248.0);
        for row in &rows[list.first_visible_row..list.last_visible_row] {
            crate::ui_style::settings_list_row_with_tooltip(
                ui,
                list.row_content_width,
                list.row_height,
                row.label,
                true,
                tooltip_enabled.then_some(row.tooltip),
                control_width,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut text = RichText::new(row.value.as_str())
                            .size(metrics.value(12.0))
                            .color(ui.visuals().text_color());
                        if row.monospace {
                            text = text.monospace();
                        }
                        ui.add(
                            egui::Label::new(text)
                                .truncate()
                                .show_tooltip_when_elided(tooltip_enabled),
                        );
                    });
                },
            );
        }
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

    list.viewport
}

impl EntropyApp {
    pub(super) fn draw_about_device_page(&mut self, ui: &mut egui::Ui, content_rect: egui::Rect) {
        let lang = self.app_settings.language;
        let dark = ui.visuals().dark_mode;
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());
        let Some(info) = self.device_about_info.clone() else {
            crate::ui_style::allocate_ui_at_rect(ui, content_rect, |ui| {
                crate::ui_style::modal_empty_state(
                    ui,
                    about_empty_title(lang),
                    Some(about_empty_detail(lang)),
                );

            });
            return;
        };

        let title = about_title(
            lang,
            crate::device::product_display_name(info.vendor_id, info.product_id,
                info.definition_product_name.unwrap_or(&info.product)),
        );
        let rows = device_about_rows(lang, &info, &self.firmware_update_check);
        let firmware_update_supported = info.firmware_update_target.is_some();
        crate::ui_style::allocate_ui_at_rect(ui, content_rect, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(metrics.value(18.0));
                ui.label(RichText::new(title).size(metrics.value(18.0)).strong());
                ui.add_space(metrics.value(6.0));
                ui.label(
                    RichText::new(device_about_description(lang))
                        .size(metrics.value(13.0))
                        .color(app_muted_text(dark)),
                );

                #[cfg(not(target_arch = "wasm32"))]
                if self.selected_device.and_then(|i| self.device_manager.devices().get(i))
                    .is_some_and(|d| d.vendor_id == 0xe126 && crate::firmware_flash::runtime_product(d.product_id))
                {
                    ui.label(match lang {
                        crate::i18n::Language::English => "Entropy can flash compatible QMK or RMK updates over USB. To switch firmware families, export your layout and follow the manual guide.",
                        crate::i18n::Language::Russian => "Entropy может устанавливать совместимые обновления QMK и RMK по USB. Для перехода между QMK и RMK экспортируйте раскладку и следуйте инструкции по ручной прошивке.",
                    });
                    ui.hyperlink_to(match lang {
                        crate::i18n::Language::English => "Manual firmware guide",
                        crate::i18n::Language::Russian => "Инструкция по ручной прошивке",
                    }, "https://docs.eh.works/firmware/");
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let FirmwareUpdateCheckState::Ready { target, result } = &self.firmware_update_check {
                    if info.firmware_update_target.as_ref() == Some(target)
                        && self.selected_device.and_then(|i| self.device_manager.devices().get(i))
                            .is_some_and(|device| super::firmware_flash_ui::update_profile(device, target, result).is_some()) {
                        let result = result.clone();
                        let label = match lang {
                            crate::i18n::Language::English => "Update firmware…",
                            crate::i18n::Language::Russian => "Обновить прошивку…",
                        };
                        ui.add_space(metrics.value(12.0));
                        let response = crate::ui_style::modern_button(ui, label,
                            egui::vec2(metrics.value(220.0), metrics.value(32.0)), true);
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                        if response.clicked() {
                            self.open_firmware_flash(result);
                        }
                    }
                }
                ui.add_space(metrics.value(24.0));
                let bottom_reserve = if firmware_update_supported {
                    metrics.value(54.0)
                } else {
                    0.0
                };
                let list_viewport =
                    draw_about_rows(ui, "about_device", metrics, &rows, bottom_reserve);
                if !firmware_update_supported {
                    return;
                }
                let firmware_checking = matches!(
                    self.firmware_update_check,
                    FirmwareUpdateCheckState::Checking { .. }
                );
                let firmware_ready = match &self.firmware_update_check {
                    FirmwareUpdateCheckState::Ready { target, result }
                        if info.firmware_update_target.as_ref() == Some(target) =>
                    {
                        Some(result.clone())
                    }
                    _ => None,
                };
                let button_size = egui::vec2(metrics.value(132.0), metrics.value(32.0));
                let button_gap = metrics.value(8.0);
                let button_count = 1 + 2 * usize::from(firmware_ready.is_some());
                let actions_width = button_size.x * button_count as f32
                    + button_gap * button_count.saturating_sub(1) as f32;
                let actions_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        list_viewport.center().x,
                        list_viewport.bottom() + metrics.value(34.0),
                    ),
                    egui::vec2(actions_width, button_size.y),
                );
                crate::ui_style::allocate_ui_at_rect(ui, actions_rect, |ui| {
                    ui.set_min_size(actions_rect.size());
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = button_gap;
                        if crate::ui_style::modern_button(
                            ui,
                            check_updates_label(lang, firmware_checking),
                            button_size,
                            !firmware_checking,
                        )
                        .clicked()
                        {
                            self.firmware_update_check = crate::app::retry_firmware_update_check(
                                &self.firmware_update_check,
                            );
                        }

                        if let Some(result) = firmware_ready {
                            if crate::ui_style::modern_button(
                                ui,
                                download_update_label(lang),
                                button_size,
                                true,
                            )
                            .on_hover_text(backup_before_update(lang))
                            .clicked()
                                && !crate::app::open_url_in_browser(&result.asset.url)
                            {
                                self.status_msg = browser_open_failed(lang).to_owned();
                            }

                            if crate::ui_style::modern_button(
                                ui,
                                changelog_label(lang),
                                button_size,
                                true,
                            )
                            .on_hover_text(changelog_tooltip(lang))
                            .clicked()
                                && !crate::app::open_url_in_browser(&result.release_url)
                            {
                                self.status_msg = browser_open_failed(lang).to_owned();
                            }
                        }
                    });
                });
            });
        });
    }

    pub(super) fn draw_about_entropy_page(&mut self, ui: &mut egui::Ui, content_rect: egui::Rect) {
        let lang = self.app_settings.language;
        let dark = ui.visuals().dark_mode;
        let metrics = crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx());

        crate::ui_style::allocate_ui_at_rect(ui, content_rect, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(metrics.value(18.0));
                ui.label(
                    RichText::new(about_entropy_title(lang))
                        .size(metrics.value(18.0))
                        .strong(),
                );
                ui.add_space(metrics.value(6.0));
                ui.label(
                    RichText::new(about_entropy_description(lang))
                        .size(metrics.value(13.0))
                        .color(app_muted_text(dark)),
                );
                ui.add_space(metrics.value(12.0));
                let development_label = match lang {
                    crate::i18n::Language::Russian => "Обновления для разработчиков (rynk)",
                    crate::i18n::Language::English => "Development updates (rynk)",
                };
                let development_help = match lang {
                    crate::i18n::Language::Russian => "Выключено: официальные релизы. Включено: последние опубликованные успешные сборки rynk, которые могут быть нестабильны. Публикуются вручную, не после каждого коммита. Для скачивания нужен вход в GitHub. Проверки кешируются на минуту.",
                    crate::i18n::Language::English => "Off: official releases. On: latest published successful rynk builds, which may be unstable. Published manually, not after every commit. Downloads require signing in to GitHub. Checks are cached for one minute.",
                };
                if ui.checkbox(&mut self.app_settings.development_updates, development_label)
                    .on_hover_text(development_help).changed()
                {
                    // Dropping the old receiver prevents a previous track's
                    // in-flight check or notification from becoming current.
                    self.update_check = crate::app::start_update_check(self.app_settings.development_updates);
                    save_app_settings(&self.app_settings);
                }
                ui.add_space(metrics.value(12.0));
                let rows = about_entropy_update_rows(lang, &self.update_check);
                let list_viewport =
                    draw_about_rows(ui, "about_entropy", metrics, &rows, metrics.value(54.0));

                let licenses_id = ui.make_persistent_id("font_licenses");
                let mut show_licenses = ui
                    .ctx()
                    .data(|d| d.get_temp::<bool>(licenses_id))
                    .unwrap_or(false);
                if show_licenses {
                    egui::Window::new(crate::i18n::tr_catalog(
                        lang,
                        "display_settings.font_licenses",
                    ))
                    .open(&mut show_licenses)
                    .default_size(egui::vec2(650.0, 450.0))
                    .show(ui.ctx(), |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.label(include_str!("../../assets/FONT-LICENSES.txt"));
                        });
                    });
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(licenses_id, show_licenses));
                }
                let checking = matches!(self.update_check, UpdateCheckState::Checking { .. });
                let ready = match &self.update_check {
                    UpdateCheckState::Ready(result) => Some(result.clone()),
                    _ => None,
                };
                let has_asset = ready
                    .as_ref()
                    .is_some_and(|result| result.downloadable_asset().is_some());
                let button_size = egui::vec2(metrics.value(132.0), metrics.value(32.0));
                let button_gap = metrics.value(8.0);
                let button_count = 2 + usize::from(has_asset) + usize::from(ready.is_some());
                let actions_width = button_size.x * button_count as f32
                    + button_gap * button_count.saturating_sub(1) as f32;
                let actions_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        list_viewport.center().x,
                        list_viewport.bottom() + metrics.value(34.0),
                    ),
                    egui::vec2(actions_width, button_size.y),
                );
                crate::ui_style::allocate_ui_at_rect(ui, actions_rect, |ui| {
                    ui.set_min_size(actions_rect.size());
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = button_gap;
                        if crate::ui_style::modern_button(
                            ui,
                            crate::i18n::tr_catalog(lang, "display_settings.font_licenses"),
                            button_size,
                            true,
                        )
                        .clicked()
                        {
                            ui.ctx().data_mut(|d| d.insert_temp(licenses_id, true));
                        }
                        if crate::ui_style::modern_button(
                            ui,
                            check_updates_label(lang, checking),
                            button_size,
                            !checking,
                        )
                        .clicked()
                        {
                            self.update_check = crate::app::start_update_check(self.app_settings.development_updates);
                        }

                        if let Some(result) = ready {
                            if let Some(asset) = result.downloadable_asset() {
                                if crate::ui_style::modern_button(
                                    ui,
                                    download_update_label(lang),
                                    button_size,
                                    true,
                                )
                                .clicked()
                                    && !crate::app::open_url_in_browser(&asset.url)
                                {
                                    self.status_msg = browser_open_failed(lang).to_owned();
                                }
                            }

                            if crate::ui_style::modern_button(
                                ui,
                                if self.app_settings.development_updates {
                                    match lang {
                                        crate::i18n::Language::Russian => "О сборке",
                                        crate::i18n::Language::English => "Build details",
                                    }
                                } else {
                                    changelog_label(lang)
                                },
                                button_size,
                                true,
                            )
                            .on_hover_text(if self.app_settings.development_updates {
                                development_help
                            } else {
                                changelog_tooltip(lang)
                            })
                            .clicked()
                                && !crate::app::open_url_in_browser(&result.release_url)
                            {
                                self.status_msg = browser_open_failed(lang).to_owned();
                            }
                        }
                    });
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_entropy_renders_the_update_track_in_both_languages() {
        for (lang, label) in [
            (crate::i18n::Language::English, "Development updates (rynk)"),
            (
                crate::i18n::Language::Russian,
                "Обновления для разработчиков (rynk)",
            ),
        ] {
            for development in [false, true] {
                let mut app = EntropyApp::new_inert_for_test();
                app.app_settings.language = lang;
                app.app_settings.development_updates = development;
                let ctx = egui::Context::default();
                let output = crate::app::discard_texture_deltas(ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(600.0, 490.0),
                        )),
                        ..Default::default()
                    },
                    |ui| app.draw_about_entropy_page(ui, ui.max_rect()),
                ));
                let texts: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) => Some(text.galley.text()),
                        _ => None,
                    })
                    .collect();
                assert!(texts.contains(&label), "{texts:?}");
                assert_eq!(app.app_settings.development_updates, development);
            }
        }
    }

    fn update_state(asset: UpdateAssetState) -> UpdateCheckState {
        UpdateCheckState::Ready(UpdateCheckResult {
            latest_version: "v0.3.21".to_owned(),
            release_url: "https://github.com/ergohaven/entropy/releases/tag/v0.3.21".to_owned(),
            platform_label: "Linux x86_64".to_owned(),
            asset,
            relation: VersionRelation::UpdateAvailable,
        })
    }

    #[test]
    fn k03_qube_presentation_about_distinguishes_model_from_usb_metadata() {
        let info = DeviceAboutInfo {
            vendor_id: 0xE126, product_id: 0x0070,
            product: "K:03".into(), definition_product_name: Some("K03 (Qube)"),
            ..Default::default()
        };
        let rows = device_about_rows(crate::i18n::Language::English, &info, &FirmwareUpdateCheckState::Unsupported);
        assert_eq!(rows[1].value, "K03 (Qube)");
        assert_eq!(rows[1].tooltip, "Model from the firmware board definition");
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
                let rows = device_about_rows(lang, &info, &FirmwareUpdateCheckState::Unsupported);
                assert_eq!(rows[1].value, "Macropad", "reported {product}");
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
                assert!(
                    app.device_about_info
                        .as_ref()
                        .unwrap()
                        .firmware_update_target
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn an_available_firmware_update_asks_for_a_layout_backup() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "1.2.0".to_owned(),
            asset_prefix: "k04".to_owned(),
        };
        let state = |relation| FirmwareUpdateCheckState::Ready {
            target: target.clone(),
            result: crate::app::FirmwareUpdateCheckResult {
                latest_version: "1.3.0".to_owned(),
                qmk_release_order: None,
                release_url: "https://github.com/ergohaven/rmk/releases/tag/1.3.0".to_owned(),
                asset: crate::app::UpdateAsset {
                    name: "k04.zip".to_owned(),
                    url: "https://github.com/ergohaven/rmk/releases/download/1.3.0/k04.zip"
                        .to_owned(),
                },
                relation,
            },
        };
        for lang in [
            crate::i18n::Language::English,
            crate::i18n::Language::Russian,
        ] {
            let status = |relation| {
                firmware_update_rows(lang, &target, &state(relation))[1]
                    .value
                    .clone()
            };
            assert!(status(VersionRelation::UpdateAvailable).ends_with(backup_before_update(lang)));
            assert!(!status(VersionRelation::UpToDate).contains(".entlayout"));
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

        let rows = device_about_rows(
            crate::i18n::Language::English,
            &info,
            &FirmwareUpdateCheckState::Unsupported,
        );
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

        let rows = device_about_rows(
            crate::i18n::Language::Russian,
            &info,
            &FirmwareUpdateCheckState::Unsupported,
        );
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
        let rows = device_about_rows(
            crate::i18n::Language::English,
            &info,
            &FirmwareUpdateCheckState::Unsupported,
        );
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
    fn update_asset_text_distinguishes_missing_metadata_from_missing_asset() {
        assert_eq!(
            update_asset_text(
                crate::i18n::Language::English,
                &update_state(UpdateAssetState::MetadataUnavailable)
            ),
            "file metadata unavailable"
        );
        assert_eq!(
            update_asset_text(
                crate::i18n::Language::English,
                &update_state(UpdateAssetState::MissingForPlatform)
            ),
            "no file for this OS"
        );
        assert_eq!(
            update_asset_text(
                crate::i18n::Language::Russian,
                &update_state(UpdateAssetState::MetadataUnavailable)
            ),
            "данные о файле недоступны"
        );
    }

    #[test]
    fn firmware_rows_are_hidden_for_unsupported_devices() {
        let info = DeviceAboutInfo::default();
        let rows = device_about_rows(
            crate::i18n::Language::English,
            &info,
            &FirmwareUpdateCheckState::Unsupported,
        );

        assert!(!rows.iter().any(|row| row.label == "Latest firmware"));
        assert!(!rows.iter().any(|row| row.label == "Firmware package"));
    }

    #[test]
    fn firmware_rows_show_matching_release_package() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.5".to_owned(),
            asset_prefix: "k04".to_owned(),
        };
        let info = DeviceAboutInfo {
            firmware_update_target: Some(target.clone()),
            ..Default::default()
        };
        let state = FirmwareUpdateCheckState::Ready {
            target,
            result: FirmwareUpdateCheckResult {
                latest_version: "v0.1.6".to_owned(),
                qmk_release_order: None,
                release_url: "https://github.com/ergohaven/rmk/releases/tag/v0.1.6".to_owned(),
                asset: UpdateAsset {
                    name: "k04-v0.1.6.zip".to_owned(),
                    url: "https://github.com/ergohaven/rmk/releases/download/v0.1.6/k04-v0.1.6.zip"
                        .to_owned(),
                },
                relation: VersionRelation::UpdateAvailable,
            },
        };

        let rows = device_about_rows(crate::i18n::Language::English, &info, &state);

        assert_eq!(
            rows.iter()
                .find(|row| row.label == "Latest firmware")
                .map(|row| row.value.as_str()),
            Some("v0.1.6")
        );
        assert_eq!(
            rows.iter()
                .find(|row| row.label == "Firmware package")
                .map(|row| row.value.as_str()),
            Some("k04-v0.1.6.zip")
        );
    }
}
