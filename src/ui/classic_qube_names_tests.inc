
#[test]
fn classic_qube_op36_velvet_names_are_definition_scoped_and_keep_standalone_metadata() {
    for (data,pid,base,caption,rows) in [
        (include_str!("test_fixtures/op36_qube_definition.json"),0x0036,"OP36","OP36 (Qube)",6),
        (include_str!("test_fixtures/velvet_qube_definition.json"),0x00BE,"Velvet","Velvet (Qube)",8),
    ] {
        let json:serde_json::Value=serde_json::from_str(data).unwrap();
        let named:serde_json::Value=serde_json::from_str(if pid==0x0036 {include_str!("test_fixtures/op36_named_qube_universal_definition.json")} else {include_str!("test_fixtures/velvet_named_qube_universal_definition.json")}).unwrap();
        assert_classic_qube_product_presentation(named,caption,pid,rows,0,caption,base);
        assert_classic_qube_product_presentation(json.clone(),base,pid,rows,0,caption,base);
        assert_classic_qube_product_presentation(json.clone(),caption,pid,rows,0,caption,base);
        let mut dev=rynk_device("names-guards");dev.product_id=pid;dev.name=base.into();
        let old=dev.clone();
        assert_eq!(dev.display_name_with_transport(base),format!("{base} (USB)"),"old cold product remains ambiguous");
        assert_eq!(dev.definition_product_name(&json),Some(caption));
        let mut half=json.clone();half["settings"].as_array_mut().unwrap().retain(|g|g["name"]!="Qube display");
        assert_eq!(dev.definition_product_name(&half),None);
        dev.name=caption.into();assert_eq!(dev.stable_identity(),old.stable_identity());assert_eq!(dev.display_name_cache_key(),old.display_name_cache_key());
        dev=old;dev.bus_type="Bluetooth".into();assert_eq!(dev.definition_product_name(&json),None);
        assert_eq!(dev.display_name_with_transport(base),format!("{base} (Bluetooth)"));
        dev.firmware=FirmwareProtocol::Vial;assert_eq!(dev.definition_product_name(&json),None);
    }
}
