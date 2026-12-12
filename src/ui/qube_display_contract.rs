//! Exact descriptor contract shared by routing, widget choice and unsent coalescing.
//! Recognition does not mutate descriptor fields or change write ownership/policy.
use super::{ModuleSettingField, ModuleSettingKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisplayField {
    Brightness,
    Background,
    TextSize,
}

pub(super) fn recognize(group_title: &str, field: &ModuleSettingField) -> Option<DisplayField> {
    if !group_title.eq_ignore_ascii_case("Qube display")
        || field.width != 1
        || field.min != 0
        || field.layout_option.is_some()
    {
        return None;
    }
    match field.qsid {
        336 if field.kind == ModuleSettingKind::Integer
            && field.max == 100
            && field.title.eq_ignore_ascii_case("Display brightness") =>
        {
            Some(DisplayField::Brightness)
        }
        337 if field.kind == ModuleSettingKind::Select
            && field.max == 1
            && field.title.eq_ignore_ascii_case("Display background")
            && field.variants == ["Black", "Blue"] =>
        {
            Some(DisplayField::Background)
        }
        338 if field.kind == ModuleSettingKind::Select
            && field.max == 1
            && field.title.eq_ignore_ascii_case("Display text size")
            && field.variants == ["Compact", "Large"] =>
        {
            Some(DisplayField::TextSize)
        }
        _ => None,
    }
}
