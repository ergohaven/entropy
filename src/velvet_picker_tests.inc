#[test]
fn velvet_normal_first_presentation_only_ru_en() {
    let definition: serde_json::Value = serde_json::from_str(include_str!("ui/test_fixtures/velvet_final_qube_definition.json")).unwrap();
    let layout = crate::keyboard::KeyboardLayout::from_vial_json(&definition).unwrap();
    let mut picker=KeycodePicker::default();
    picker.custom_keycodes=layout.custom_keycodes.iter().enumerate().map(|(i,k)|(k.name.clone(),k.label.clone(),k.title.clone(),0x7e00+i as u16)).collect();
    let original=picker.custom_keycodes.clone();
    for language in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
        picker.language=language;
        picker.open_full_key_picker(KeycodeTab::Basic);
        let rows=picker.custom_keycode_rows(false);
        assert_eq!(rows[..4].iter().map(|r|r.action).collect::<Vec<_>>(),[60,10,11,12].map(|i|PickerAction::Assign(KeyBinding::Vial(0x7e00+i))));
        let normal=rows[0].clone();
        assert_eq!(normal.label,"Normal\nmode");
        picker.perform_picker_action(normal.action);
        assert_eq!(picker.result,Some(KeyBinding::Vial(0x7e3c)));
        assert_eq!(picker.custom_keycodes,original,"no descriptor renumbering");
    }
    picker.open_full_key_picker(KeycodeTab::Basic);
    picker.custom_keycodes.pop();
    let legacy:Vec<_>=picker.custom_keycodes.iter().filter(|(n,l,t,_)|!l.trim().is_empty() && picker.custom_keycode_tab(n,l,t)==KeycodeTab::Custom).map(|(_,_,_,v)|PickerAction::Assign(KeyBinding::Vial(*v))).collect();
    assert_eq!(picker.custom_keycode_rows(false).iter().map(|r|r.action).collect::<Vec<_>>(),legacy);
}
