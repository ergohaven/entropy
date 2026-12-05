fn r1_first_tick_direct_action_fixture() -> (EntropyApp,String,String) {
    let mut app=name_review_cached_sm62_app();
    app.update_application_layout_runtime_with(Default::default());
    let path=r1_attach_inert_owner(&mut app);
    r1_confirm_empty_archive(&mut app,&path);
    let key=app.application_layout_device_key().unwrap();
    let id=app.app_settings.application_layouts[&key].layouts.values()
        .find(|p|p.executable.to_lowercase().contains("firefox")).unwrap().id.clone();
    // Choose the fixture target without prewarming the mutable accessor.
    app.app_settings.application_layouts.get_mut(&key).unwrap().active_layout_id=id.clone();
    app.application_layout_editor_active=true;
    (app,path,id)
}
#[test]
fn r1_first_owner_control_undo_preserves_explicit_intent() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,path,id)=r1_first_tick_direct_action_fixture();
    let key=app.application_layout_device_key().unwrap();
    app.undo_application_layout_control(&key,&id,0,0,crate::keyboard::KeyBinding::Vial(37));
    app.update_application_layout_runtime_with(Default::default());
    let p=r1_assert_active_ram(&app,&path,&id);
    assert!(app.application_layout_owner_intents.values().any(|ids|ids.contains(&id)),"explicit first-owner undo intent was lost");
    assert_eq!(p.layers[0][0],37);
}
#[test]
fn r1_first_owner_layer_paste_preserves_explicit_intent() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    let (mut app,path,id)=r1_first_tick_direct_action_fixture();
    let layout=app.layout.as_ref().unwrap();
    let snapshot=super::super::layer_operations::LayerSnapshot {
        keycodes:vec![crate::keyboard::KeyBinding::Vial(37);layout.keys.len()],
        encoder_keycodes:vec![37;layout.encoders.len()],
        native_encoder_bindings:Vec::new(),
    };
    app.apply_layer_snapshot(0,snapshot,"layer_actions.paste");
    app.update_application_layout_runtime_with(Default::default());
    let p=r1_assert_active_ram(&app,&path,&id);
    assert!(app.application_layout_owner_intents.values().any(|ids|ids.contains(&id)),"explicit first-owner paste intent was lost");
    assert!(p.layers[0].iter().all(|k|*k==37));
}
