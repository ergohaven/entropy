// Phenom uses the split-display editor with descriptor-backed Module fields.
// This adapter owns only wire identities, never a second settings cache.
const PHENOM_DISPLAY_SCHEME_QSID: u16 = 472;
const PHENOM_DISPLAY_SCENES: [[u16; 5]; 2] = [[450, 451, 452, 453, 454], [455, 456, 457, 458, 459]];
const PHENOM_DISPLAY_PAIRS: [[u16; 2]; 5] =
    [[460, 461], [462, 463], [464, 465], [466, 467], [468, 469]];
const PHENOM_DISPLAY_HARDWARE: [[u16; 3]; 2] = [[442, 444, 446], [443, 445, 447]];

pub(super) fn phenom_display_tab_side(title: &str) -> Option<usize> {
    ["Phenom left display", "Phenom right display"]
        .iter()
        .position(|name| title.eq_ignore_ascii_case(name))
}

pub(super) fn phenom_display_module_field(
    group: &ModuleSettingsGroup,
    field: &ModuleSettingField,
) -> bool {
    use ModuleSettingKind::{Boolean, Integer, Select};
    if field.qsid == PHENOM_DISPLAY_SCHEME_QSID {
        return phenom_display_tab_side(&group.title) == Some(0)
            && field.title.eq_ignore_ascii_case("Color scheme")
            && field.kind == Select && field.width == 1
            && field.variants == ["Default", "Amber", "Steel blue", "Graphite"];
    }
    let (side, scene) = if let Some(side) = phenom_display_tab_side(&group.title) {
        (side, true)
    } else {
        let side = match group.kind {
            ModuleSettingsGroupKind::Left => 0,
            ModuleSettingsGroupKind::Right => 1,
            _ => return false,
        };
        (side, false)
    };
    let (title, kind, width) = if scene {
        if let Some(index) = PHENOM_DISPLAY_SCENES[side]
            .iter()
            .position(|&id| id == field.qsid)
        {
            if index == 0 && !phenom_mode_variants(field) {
                return false;
            }
            [
                ("Default mode", Select, 1),
                ("Idle spaceship", Boolean, 1),
                ("Spaceship idle delay (seconds)", Integer, 1),
                ("Show layout on key press", Boolean, 1),
                ("Cyrillic legends", Boolean, 1),
            ][index]
        } else if let Some(index) = PHENOM_DISPLAY_PAIRS
            .iter()
            .position(|pair| pair[side] == field.qsid)
        {
            [
                ("Show date", Boolean, 1),
                ("Layout display after key press (ms)", Integer, 2),
                ("Show language", Boolean, 1),
                ("Clock stars", Boolean, 1),
                ("Screen off", Boolean, 1),
            ][index]
        } else {
            return false;
        }
    } else if let Some(index) = PHENOM_DISPLAY_HARDWARE[side]
        .iter()
        .position(|&id| id == field.qsid)
    {
        [
            ("Display brightness", Integer, 1),
            ("Display timeout (min)", Integer, 1),
            ("Display rotation", Select, 1),
        ][index]
    } else {
        return false;
    };
    field.title.eq_ignore_ascii_case(title)
        && field.kind == kind
        && field.width == width
        && (kind != Boolean || (field.bit == 0 && field.layout_option.is_none()))
}

fn phenom_mode_variants(field: &ModuleSettingField) -> bool {
    field.variants == ["Clock", "Player", "Layout"]
        || field.variants == ["Clock", "Player", "Spaceship", "Layout"]
}

impl EntropyApp {
    // New descriptors give Layout index 2; legacy firmware reserves 2 for Ship.
    fn phenom_mode(&self, side: usize) -> Option<u8> {
        let qsid = PHENOM_DISPLAY_SCENES[side][0];
        let (group, field) = self.phenom_display_field(qsid)?;
        let variants = &self.module_settings.groups[group].fields[field].variants;
        Some(match variants.get(self.phenom_display_value(qsid)? as usize)?.as_str() {
            "Clock" => 0,
            "Player" => 1,
            "Layout" => 3,
            "Spaceship" => 0,
            _ => return None,
        })
    }

    fn phenom_display_field(&self, qsid: u16) -> Option<(usize, usize)> {
        self.module_settings
            .groups
            .iter()
            .enumerate()
            .find_map(|(group_idx, group)| {
                group
                    .fields
                    .iter()
                    .position(|field| {
                        field.qsid == qsid && phenom_display_module_field(group, field)
                    })
                    .map(|field_idx| (group_idx, field_idx))
            })
    }

    pub(super) fn phenom_display_advertised(&self, side: usize) -> bool {
        PHENOM_DISPLAY_HARDWARE[side]
            .into_iter()
            .chain(PHENOM_DISPLAY_SCENES[side])
            .any(|qsid| self.phenom_display_field(qsid).is_some())
    }

    fn phenom_display_value(&self, qsid: u16) -> Option<u16> {
        self.phenom_display_field(qsid)?;
        self.pending_settings_write_value(qsid)
            .or_else(|| self.module_settings.values.get(&qsid).copied())
    }

    fn draw_phenom_display_timeout(&mut self, ui: &mut egui::Ui, qsid: u16, value: u16) {
        let Some((group, field)) = self.phenom_display_field(qsid) else { return; };
        let field = self.module_settings.groups[group].fields[field].clone();
        let minutes: Vec<_> = (field.min..=field.max.min(60)).collect();
        let Some(index) = minutes.iter().position(|minute| *minute == value) else { return; };
        if let Some(picked) = self.draw_split_display_timeout(ui, qsid, &minutes, Some(index)) {
            if self.explicit_display_setting_needs_write(qsid, value, minutes[picked]) {
                self.write_module_setting_value(group, &field, minutes[picked]);
            }
        }
    }

    pub(super) fn phenom_display_preview(&self, side: usize) -> impl FnOnce(&mut egui::Ui, f32) + use<> {
        let mode = self.phenom_mode(side);
        let cyrillic = self.phenom_display_value(PHENOM_DISPLAY_SCENES[side][4]) == Some(1);
        let values = [mode.unwrap_or_default(), 0, 0, 0, u8::from(cyrillic)];
        let flag = |index: usize| self.phenom_display_value(PHENOM_DISPLAY_PAIRS[index][side]) == Some(1);
        let date = flag(0);
        let off = mode.is_none() || flag(4);
        let language = match (flag(2), self.standby_preview_language()) {
            (true, "EN") => Some("EN"),
            (true, "RU") => Some("RU"),
            _ => None,
        };
        let clock_live = self.shared_hid_output.is_some();
        let scheme = self.phenom_display_value(PHENOM_DISPLAY_SCHEME_QSID).unwrap_or(1);
        let profile = self.split_display_preview_profile();
        move |ui, height| {
            let appearance = super::display_preview::SplitPreviewAppearance::new(scheme, true, &profile);
            super::display_preview::draw_sm62_preview(appearance, ui, &values, 0, date, height,
                side, language, false, off, clock_live);
        }
    }

    pub(super) fn draw_phenom_display_controls(&mut self, ui: &mut egui::Ui, side: usize) {
        let lang = self.app_settings.language;
        let russian = lang == crate::i18n::Language::Russian;
        let ready = self.qmk_setting_transport_available();
        let mut values = [0; 10];
        let mode = self.phenom_mode(side);
        let keypress = self.phenom_display_value(PHENOM_DISPLAY_SCENES[side][3]);
        values[side * 5] = mode.unwrap_or_default();
        values[side * 5 + 3] = keypress.unwrap_or_default() as u8;
        for (half, ids) in PHENOM_DISPLAY_SCENES.iter().enumerate() {
            values[half * 5 + 4] = self.phenom_display_value(ids[4]).unwrap_or_default() as u8;
        }
        let mode_ready = mode.is_some() && keypress.is_some();
        let layout_available = [454, 459]
            .into_iter()
            .all(|qsid| self.phenom_display_value(qsid).is_some());
        let [date, mut hold, language, _, _] = PHENOM_DISPLAY_PAIRS.map(|pair| {
            Some([
                self.phenom_display_value(pair[0])?,
                self.phenom_display_value(pair[1])?,
            ])
        });
        let mut date = date.map(|pair| pair.map(|v| v as u8));
        let mut language = language.map(|pair| pair.map(|v| v as u8));
        // Unlike shared fields, Off depends on support on the selected half only.
        let mut power = [0; 2];
        let off_available = self
            .phenom_display_value(PHENOM_DISPLAY_PAIRS[4][side])
            .is_some_and(|value| {
                power[side] = value as u8;
                true
            });
        let old_power = power[side];
        let before = (date, hold, language);
        let mut changed = Vec::new();
        ui.add_enabled_ui(ready, |ui| {
            if mode_ready {
                split_display_group(ui, russian, "Режим экрана", "Screen mode");
                split_display_scene_controls(
                    ui,
                    side,
                    &mut values,
                    &mut changed,
                    russian,
                    off_available.then_some(&mut power),
                    false,
                );
            }
            let [brightness, timeout, _rotation] = PHENOM_DISPLAY_HARDWARE[side];
            let brightness_value = self.phenom_display_value(brightness);
            let timeout_value = self.phenom_display_value(timeout);
            if brightness_value.is_some() || timeout_value.is_some() {
                split_display_group(ui, russian, "Подсветка и питание", "Backlight and power");
            }
            if let Some(value) = brightness_value.filter(|value| *value <= 100) {
                if let Some(new_value) = self.draw_split_brightness_control(ui, brightness, value as u8) {
                    if let Some((group, field)) = self.phenom_display_field(brightness) {
                        let field = self.module_settings.groups[group].fields[field].clone();
                        self.write_module_setting_value(group, &field, u16::from(new_value));
                    }
                }
            }
            if let Some(value) = timeout_value {
                self.draw_phenom_display_timeout(ui, timeout, value);
            }
            ui.add_space(crate::ui_style::ResponsiveMetrics::from_ctx(ui.ctx()).value(24.0));
            let scheme_qsid = PHENOM_DISPLAY_SCHEME_QSID;
            let scheme = self.phenom_display_field(scheme_qsid).zip(self.phenom_display_value(scheme_qsid));
            let mut draw_scheme = |ui: &mut egui::Ui| {
                if let Some(((group, field), current)) = scheme {
                    if let Some(value) = self.draw_split_color_scheme(ui, scheme_qsid, current) {
                        let field = self.module_settings.groups[group].fields[field].clone();
                        self.write_module_setting_value(group, &field, value);
                    }
                }
            };
            split_display_shared_controls(
                ui,
                side,
                &mut values,
                &mut changed,
                russian,
                date.as_mut(),
                hold.as_mut(),
                language.as_mut(),
                None,
                layout_available,
                false,
                scheme.is_some().then_some(&mut draw_scheme),
            );
        });
        if !ready {
            return;
        }
        let mut edits = Vec::new();
        if old_power != power[side] {
            edits.push((PHENOM_DISPLAY_PAIRS[4][side], power[side].into()));
        }
        for index in changed {
            edits.push((
                PHENOM_DISPLAY_SCENES[index / 5][index % 5],
                values[index].into(),
            ));
        }
        for (ids, original, current) in [
            (
                PHENOM_DISPLAY_PAIRS[0],
                before.0.map(|p| p.map(u16::from)),
                date.map(|p| p.map(u16::from)),
            ),
            (PHENOM_DISPLAY_PAIRS[1], before.1, hold),
            (
                PHENOM_DISPLAY_PAIRS[2],
                before.2.map(|p| p.map(u16::from)),
                language.map(|p| p.map(u16::from)),
            ),
        ] {
            if let (Some(original), Some(current)) = (original, current) {
                edits.extend(
                    (0..2)
                        .filter(|&i| original[i] != current[i])
                        .map(|i| (ids[i], current[i])),
                );
            }
        }
        for (qsid, value) in edits {
            if let Some((group, field)) = self.phenom_display_field(qsid) {
                let field = self.module_settings.groups[group].fields[field].clone();
                let value = if PHENOM_DISPLAY_SCENES.iter().any(|ids| ids[0] == qsid) {
                    let label = match value { 0 => "Clock", 1 => "Player", 3 => "Layout", _ => continue };
                    let Some(index) = field.variants.iter().position(|v| v == label) else { continue; };
                    index as u16
                } else {
                    value
                };
                self.write_module_setting_value(group, &field, value);
            }
        }
    }
}
