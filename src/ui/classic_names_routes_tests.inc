
#[test]
fn classic_qube_velvet_keeps_trackball_route_and_existing_encoder_contracts() {
    let _storage=crate::app::app_storage::ScopedTempConfig::new();
    for (data,pid,name) in [
        (include_str!("test_fixtures/velvet_qube_definition.json"),0x00BE,"Velvet (Qube)"),
    ] {
        let ctx=egui::Context::default();let mut app=imperial_route_fixture(&ctx,data);
        let mut dev=device(name,0xE126,pid);dev.firmware=FirmwareProtocol::Rynk;
        app.device_manager.replace_devices(vec![dev]);app.device_about_info=None;
        assert!(!app.encoder_qube_module_route_retired());
        assert!(app.global_encoder_settings_group().is_none());
        for lang in [crate::i18n::Language::Russian,crate::i18n::Language::English] {
            assert!(labels(&mut app,&ctx,lang).iter().any(|s|s==crate::i18n::tr_catalog(lang,"modules_settings.trackball_title")));
        }
        app.settings_tab=SettingsTab::Modules;imperial_route_screen(&mut app,&ctx);
        assert!(app.settings_tab==SettingsTab::Modules);
    }
}
