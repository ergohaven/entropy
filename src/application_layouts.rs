use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[path = "application_layout_geometry.rs"]
mod geometry;
pub(crate) use geometry::ApplicationLayoutGeometry;

#[cfg(test)]
mod sm62_geometry_tests {
    use super::*;

    #[test]
    fn resident100_deleted_slot_is_reserved_until_tombstone_confirmation() {
        let mut s=DeviceApplicationLayouts::default();s.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];
        let a=s.create_for_application(&DetectedApplication{executable:"deleted-app".into(),..Default::default()});
        let slot=s.snapshot_for_layout(&s.layouts[&a]).resident_slot.unwrap();
        assert!(s.remove(&a));
        let b=s.create_for_application(&DetectedApplication{executable:"replacement-app".into(),..Default::default()});
        assert_ne!(s.snapshot_for_layout(&s.layouts[&b]).resident_slot,Some(slot),"deletion intent must reserve old record until confirmed tombstone");
        let reload:DeviceApplicationLayouts=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();assert_eq!(reload,s);
    }

    #[test]
    fn resident100_allocates_all_apps_not_default_and_preserves_overflow_reload() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.layouts.get_mut("default").unwrap().layers = vec![vec![42;62];16];
        for index in 0..101 {
            settings.create_for_application(&DetectedApplication { executable:format!("custom-{index:03}"), ..Default::default() });
        }
        let before = settings.layouts.clone();
        settings.normalize();
        assert_eq!(settings.snapshot_for_layout(&settings.layouts["default"]).resident_slot,None,"native Default is outside resident store");
        let slots: BTreeSet<_> = settings.layouts.values().filter(|p| p.id!="default").filter_map(|p| settings.snapshot_for_layout(p).resident_slot).collect();
        assert_eq!(slots,(0..100).collect(),"100 complete application slots including 0 and 99");
        assert_eq!(settings.layouts,before,"overflow must never truncate profiles");
        let dir=tempfile::tempdir().unwrap(); let file=dir.path().join("settings.json");
        std::fs::write(&file,serde_json::to_vec(&settings).unwrap()).unwrap();
        let mut reload: DeviceApplicationLayouts=serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        reload.normalize(); assert_eq!(reload,settings);
    }

    #[test]
    fn resident_three_retargeting_user_to_vacant_firefox_role_frees_user_slot() {
        let mut settings=DeviceApplicationLayouts::default();settings.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];settings.provision_builtin_presets(None);
        let user=settings.create_for_application(&DetectedApplication{executable:"my-editor".into(),..Default::default()});
        let slot=settings.snapshot_for_layout(&settings.layouts[&user]).resident_slot;
        assert!(settings.update_application_rule(&user,&DetectedApplication{executable:"firefox".into(),..Default::default()},"Browser",""));
        assert_eq!(settings.snapshot_for_layout(&settings.layouts[&user]).resident_slot,slot,"retarget never changes stable application slot");
        let replacement=settings.create_for_application(&DetectedApplication{executable:"other-editor".into(),..Default::default()});assert_ne!(settings.snapshot_for_layout(&settings.layouts[&replacement]).resident_slot,slot);
        let reload:DeviceApplicationLayouts=serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();assert_eq!(reload,settings);
    }

    #[test]
    fn resident_three_firefox_retarget_releases_role_without_eviction_and_survives_reload() {
        let mut s=DeviceApplicationLayouts::default();s.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];s.provision_builtin_presets(None);
        let preset = builtin_application_layout_presets().into_iter().find(|p| p.id == "firefox").unwrap();
        s.create_from_preset(&preset);
        let firefox=s.layouts.values().find(|p|DeviceApplicationLayouts::is_firefox(p)).map(|p|p.id.clone());
        let firefox=firefox.unwrap();s.normalize();let before=s.resident_slots.clone();
        assert!(s.update_application_rule(&firefox,&DetectedApplication{executable:"new-editor".into(),..Default::default()},"Editor",""));
        assert_eq!(s.resident_slots,before,"no Firefox role eviction remains");
        let replacement=s.create_for_application(&DetectedApplication{executable:"firefox.exe".into(),..Default::default()});
        assert_ne!(s.resident_slots[&firefox],s.resident_slots[&replacement]);
        let mut reload:DeviceApplicationLayouts=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();reload.normalize();assert_eq!(reload.resident_slots,s.resident_slots);assert_eq!(reload.layouts,s.layouts);
    }

    #[test]
    fn resident_three_ordinary_assignment_reload_and_no_eviction() {
        let mut s=DeviceApplicationLayouts::default();s.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];s.provision_builtin_presets(None);
        let app=s.create_for_application(&DetectedApplication{executable:"editor".into(),identities:vec!["alias".into()],..Default::default()});s.layouts.get_mut(&app).unwrap().set_keycode(15,61,0x1234);
        let before=s.resident_slots.clone();let extra=s.create_for_application(&DetectedApplication{executable:"other".into(),..Default::default()});
        for (id,slot) in before{assert_eq!(s.resident_slots[&id],slot);}assert_ne!(s.resident_slots[&app],s.resident_slots[&extra]);
        let reload:DeviceApplicationLayouts=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();assert_eq!(reload,s);assert_eq!(reload.layouts[&app].layers[15][61],0x1234);
    }

    #[test]
    fn resident_three_firefox_all_os_and_existing_data_preserved() {
        let mut s=DeviceApplicationLayouts::default();s.geometry=ApplicationLayoutGeometry::legacy(8);s.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];s.provision_builtin_presets(Some(&BTreeSet::from(["firefox".into()])));
        let preset = builtin_application_layout_presets().into_iter().find(|p| p.id == "firefox").unwrap();
        s.create_from_preset(&preset);
        let firefox=s.layouts.values().find(|p|DeviceApplicationLayouts::is_firefox(p)).unwrap().id.clone();
        let user=s.create_for_application(&DetectedApplication{executable:"user-app".into(),..Default::default()});
        for executable in ["firefox.exe","org.mozilla.firefox","Firefox","/usr/bin/firefox"]{assert_eq!(s.resolve(Some(&DetectedApplication{executable:executable.into(),..Default::default()})),firefox);}
        let before=s.layouts.clone();s.resident_mapping_version=0;s.resident_slots.clear();s.sm62_resident_firefox_id=Some(firefox.clone());s.sm62_resident_application_id=Some(user.clone());s.normalize();
        assert_eq!(s.resident_slots[&firefox],1);assert_eq!(s.resident_slots[&user],2);assert_eq!(s.snapshot_for_layout(&s.layouts["default"]).resident_slot,None);assert_eq!(s.layouts,before);
        let mut macropad=DeviceApplicationLayouts::default();macropad.geometry=ApplicationLayoutGeometry::legacy(7);macropad.provision_builtin_presets(None);assert!(macropad.layouts.len()>2);assert!(macropad.resident_slots.is_empty());
    }

    #[test]
    fn resident_three_missing_slot_identity_is_cleared_without_arbitrary_reassignment() {
        let mut s=DeviceApplicationLayouts::default();s.layouts.get_mut("default").unwrap().layers=vec![vec![42;62];16];
        let app=s.create_for_application(&DetectedApplication{executable:"old-app".into(),..Default::default()});let slot=s.resident_slots[&app];
        s.resident_slots.insert("missing-layout".into(),99);s.sm62_resident_application_id=Some("missing-layout".into());let before=s.layouts.clone();s.normalize();
        assert!(!s.resident_slots.contains_key("missing-layout"));assert_eq!(s.resident_slots[&app],slot);assert_eq!(s.layouts,before);
        let mut reload:DeviceApplicationLayouts=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();reload.normalize();assert_eq!(reload,s);
    }

    #[test]
    fn profiles_accept_bounded_uniform_widths_but_reject_invalid_shape_and_target_mismatch() {
        for width in 1..=255 {
            let mut value = serde_json::to_value(ApplicationLayout::default_layout()).unwrap();
            value["layers"] = serde_json::json!(vec![vec![4u16; width]; 16]);
            let parsed=serde_json::from_value::<ApplicationLayout>(value).unwrap_or_else(|e|panic!("uniform width {width}: {e}"));
            assert_eq!(parsed.layers,vec![vec![4u16;width];16]);
            // Parsing a portable profile never grants target compatibility.
            for version in [7,8] {
                let geometry=ApplicationLayoutGeometry::legacy(version).unwrap();
                assert_eq!(geometry.complete(&parsed.layers),width==geometry.controls(),"target v{version}, width {width}");
            }
        }
        for width in [0,256] {
            let mut value = serde_json::to_value(ApplicationLayout::default_layout()).unwrap();
            value["layers"] = serde_json::json!(vec![vec![4u16; width]; 16]);
            assert!(serde_json::from_value::<ApplicationLayout>(value).is_err(),"width {width}");
        }
        for width in [1,14,16,61,62,63,255] {
            let mut value = serde_json::to_value(ApplicationLayout::default_layout()).unwrap();
            value["layers"][15] = serde_json::json!(vec![4u16; width]);
            assert!(serde_json::from_value::<ApplicationLayout>(value).is_err(),"mixed width {width}");
        }
    }

    #[test]
    fn sm62_does_not_provision_macropad_presets() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.geometry = ApplicationLayoutGeometry::legacy(8);
        let seed = vec![vec![42; 62]; APPLICATION_LAYOUT_LAYER_COUNT];
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layers = seed.clone();
        let installed = builtin_application_layout_presets()
            .iter()
            .map(|preset| preset.id.to_owned())
            .collect();
        settings.provision_builtin_presets(Some(&installed));
        assert_eq!(
            settings.layouts.len(),
            1,
            "SM62 must not receive Macropad presets"
        );
        assert_eq!(settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layers, seed);
        assert!(settings.resident_slots.is_empty());
        assert!(settings.pending_builtin_auto_bind.is_empty());
        assert!(!settings.provision_builtin_presets(None));
        let mut macropad = DeviceApplicationLayouts::default();
        macropad.geometry = ApplicationLayoutGeometry::legacy(7);
        macropad.provision_builtin_presets(None);
        assert_eq!(
            macropad.layouts.len(),
            1 + builtin_application_layout_presets().len()
        );
    }

    // Legacy host placeholders produced by the retired SM62 provisioning path.
    fn legacy_sm62_catalog() -> DeviceApplicationLayouts {
        let mut settings = DeviceApplicationLayouts::default();
        settings.geometry = ApplicationLayoutGeometry::legacy(8);
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layers = vec![vec![42; 62]; APPLICATION_LAYOUT_LAYER_COUNT];
        for preset in builtin_application_layout_presets() {
            let id = settings.create_from_preset(&preset);
            let profile = settings.layouts.get_mut(&id).unwrap();
            profile.user_edit_revision = 0;
            profile.automatic_switching = false;
            settings
                .pending_builtin_auto_bind
                .insert(id, preset.id.into());
            settings.sm62_seen_builtin_presets.insert(preset.id.into());
        }
        settings.builtin_presets_provisioned = true;
        settings.editor_layout_id = DEFAULT_APPLICATION_LAYOUT_ID.into();
        settings.active_layout_id = DEFAULT_APPLICATION_LAYOUT_ID.into();
        settings
    }

    #[test]
    fn sm62_retires_only_untouched_automatic_host_presets() {
        let mut unverified = legacy_sm62_catalog();
        unverified.geometry = None;
        let unverified_before = unverified.clone();
        assert!(!unverified.provision_builtin_presets(None));
        assert_eq!(unverified, unverified_before, "unknown geometry must not retire profiles");
        let mut settings = legacy_sm62_catalog();
        let ids: Vec<_> = settings
            .layouts
            .keys()
            .filter(|id| id.as_str() != "default")
            .cloned()
            .collect();
        settings
            .layouts
            .get_mut(&ids[0])
            .unwrap()
            .set_keycode(15, 61, 0x1234);
        settings.layouts.get_mut(&ids[1]).unwrap().layers[15][61] = 0x1235;
        settings
            .device_raw_profiles
            .insert(ids[2].clone(), b"device-owned record".to_vec());
        settings.layouts.get_mut(&ids[3]).unwrap().name = "My application".into();
        settings.layouts.get_mut(&ids[4]).unwrap().layer_names[15] = "My layer".into();
        settings.active_layout_id = ids[5].clone();
        settings.editor_layout_id = ids[6].clone();
        settings.layouts.get_mut(&ids[7]).unwrap().title_contains = "My document".into();
        settings
            .layouts
            .get_mut(&ids[8])
            .unwrap()
            .application_identities
            .push("my-alias".into());
        let before = settings.clone();
        let changed = settings.provision_builtin_presets(Some(&BTreeSet::new()));
        assert_eq!(
            settings.layouts.len(),
            10,
            "only Default and protected profiles remain"
        );
        assert!(changed);
        for id in std::iter::once(&DEFAULT_APPLICATION_LAYOUT_ID.to_owned()).chain(ids[..9].iter())
        {
            assert_eq!(settings.layouts[id], before.layouts[id]);
            assert_eq!(
                settings.resident_slots.get(id),
                before.resident_slots.get(id)
            );
        }
        assert_eq!(settings.device_raw_profiles, before.device_raw_profiles);
        assert_eq!(
            settings.resident_deleted, before.resident_deleted,
            "no firmware tombstones"
        );
        assert_eq!(settings.active_layout_id, before.active_layout_id);
        assert_eq!(settings.editor_layout_id, before.editor_layout_id);
        for id in &ids[9..] {
            assert!(!settings.layouts.contains_key(id));
            assert!(!settings.resident_slots.contains_key(id));
            assert!(!settings.pending_builtin_auto_bind.contains_key(id));
        }
        let mut reload: DeviceApplicationLayouts =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(!reload.provision_builtin_presets(None));
        assert_eq!(reload, settings);
    }

    #[test]
    fn sm62_saved_catalog_retires_stock_names_after_native_default_names_change() {
        // Minimized legacy serialization consistent with the user's diagnostic:
        // 62 controls, zero profile authorship, Default updated independently.
        for names in [default_layer_names(), legacy_default_layer_names()] {
            let mut settings = legacy_sm62_catalog();
            for profile in settings.layouts.values_mut() {
                profile.layer_names = names.clone();
                profile.revision = 16;
            }
            let default = settings.layouts.get_mut("default").unwrap();
            default.layer_names = (0..16).map(|index| format!("Native {index}")).collect();
            default.revision = 32;
            default.user_edit_revision = 16;
            let default_before = default.clone();
            let mut settings: DeviceApplicationLayouts =
                serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
            settings.normalize();
            assert!(settings.layouts.values().filter(|p| p.id != "default")
                .all(|p| p.user_edit_revision == 0 && p.layers == default_before.layers
                    && p.layer_names != default_before.layer_names));
            assert!(settings.provision_builtin_presets(None), "old host placeholders must retire");
            assert_eq!(settings.layouts.len(), 1, "stock names must not depend on current Default names");
            assert_eq!(settings.layouts["default"], default_before);
            assert!(settings.resident_deleted.is_empty(), "no firmware tombstones");
            assert!(!settings.provision_builtin_presets(None));
        }
    }

    #[test]
    fn sm62_saved_catalog_guards_keep_custom_native_and_ambiguous_profiles_selectable() {
        for case in 0..12 {
            let mut settings = legacy_sm62_catalog();
            settings.layouts.get_mut("default").unwrap().layer_names =
                (0..16).map(|index| format!("Native {index}")).collect();
            let id = settings.layouts.keys().find(|id| id.as_str() != "default").unwrap().clone();
            settings.device_raw_profiles.insert(id.clone(), b"unchanged native record".to_vec());
            match case {
                0 => settings.layouts.get_mut(&id).unwrap().user_edit_revision = 1,
                1 => settings.layouts.get_mut(&id).unwrap().layers[15][61] = 43,
                2 => settings.layouts.get_mut(&id).unwrap().layer_names[15] = "My layer".into(),
                3 => settings.layouts.get_mut(&id).unwrap().category = Some(ApplicationLayoutCategory::ALL[0]),
                4 => {
                    settings.category_names.insert("custom:1".into(), "My category".into());
                    settings.layouts.get_mut(&id).unwrap().custom_category_id = Some("custom:1".into());
                }
                5 => settings.layouts.get_mut(&id).unwrap().title_contains = "My document".into(),
                6 => settings.layouts.get_mut(&id).unwrap().application_identities.push("my-alias".into()),
                7 => settings.layouts.get_mut(&id).unwrap().name = "My profile".into(),
                8 => settings.layouts.get_mut(&id).unwrap().executable = "my-executable".into(),
                9 => settings.active_layout_id = id.clone(),
                10 => settings.editor_layout_id = id.clone(),
                11 => {
                    settings.pending_builtin_auto_bind.remove(&id);
                    settings.sm62_seen_builtin_presets.clear();
                }
                _ => unreachable!(),
            }
            let before = settings.clone();
            assert!(settings.selectable_layouts().any(|p| p.id == id), "guard {case}: visible before cleanup");
            settings.provision_builtin_presets(None);
            assert!(settings.selectable_layouts().any(|p| p.id == id), "guard {case}: visible after cleanup");
            assert_eq!(settings.layouts[&id], before.layouts[&id], "guard {case}");
            assert_eq!(settings.device_raw_profiles, before.device_raw_profiles);
            assert_eq!(settings.resident_slots[&id], before.resident_slots[&id]);
            assert_eq!(settings.resident_deleted, before.resident_deleted);
        }
    }

    #[test]
    fn sm62_keeps_ambiguous_legacy_profiles_without_auto_origin() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.layouts.get_mut("default").unwrap().layers = vec![vec![42; 62]; 16];
        let preset = builtin_application_layout_presets().remove(0);
        let id = settings.create_from_preset(&preset);
        settings.layouts.get_mut(&id).unwrap().user_edit_revision = 0;
        settings.editor_layout_id = "default".into();
        let original = settings.layouts[&id].clone();
        settings.provision_builtin_presets(None);
        assert_eq!(
            settings.layouts[&id], original,
            "missing provenance is not deletion permission"
        );
    }

    #[test]
    fn sm62_keepalive_uses_the_snapshot_protocol() {
        let mut layout = ApplicationLayout::default_layout();
        layout.layers = vec![vec![4; 62]; 16];
        assert_eq!(ApplicationLayoutSnapshot::from_layout(&layout).keepalive_packet()[1], 8);
        assert_eq!(ApplicationLayoutSnapshot::from_layout(&ApplicationLayout::default_layout()).keepalive_packet()[1], 7);
    }

    #[test]
    fn sm62_partial_layer_migration_and_presets_keep_non_macropad_controls() {
        let mut layout = ApplicationLayout::default_layout();
        layout.layers = vec![vec![42; 62]];
        layout.normalize();
        assert!(layout.layers.iter().all(|layer| layer.len() == 62));
        let preset = all_application_layout_presets_for(ShortcutPlatform::WindowsLinux).remove(0);
        layout.layers = vec![vec![42; 62]; 16];
        assert!(!layout.apply_preset(&preset));
        assert!(layout.layers.iter().all(|layer| layer.len() == 62));
        for layer in &layout.layers { assert!(layer.iter().all(|&key| key == 42)); }
        let mut settings = DeviceApplicationLayouts::default();
        settings.layouts.insert(DEFAULT_APPLICATION_LAYOUT_ID.into(), layout);
        let app = settings.create_for_application(&DetectedApplication { executable: "editor".into(), ..Default::default() });
        assert!(settings.layouts[&app].layers.iter().all(|layer| layer.len() == 62));
        let saved = serde_json::to_string(&settings).unwrap();
        let mut reloaded: DeviceApplicationLayouts = serde_json::from_str(&saved).unwrap();
        reloaded.normalize();
        assert_eq!(reloaded.layouts[&app], settings.layouts[&app]);
    }

    #[test]
    fn sm62_provision_preserves_explicit_profiles_without_catalog_enrichment() {
        let mut settings = DeviceApplicationLayouts::default();
        let seed: Vec<Vec<u16>> = (0..16)
            .map(|l| (0..62).map(|k| 4 + l * 62 + k).collect())
            .collect();
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layers = seed.clone();
        let id = settings.create_for_application(&DetectedApplication {
            executable: "my-editor".into(),
            ..Default::default()
        });
        settings.provision_builtin_presets(None);
        assert_eq!(
            settings.layouts.len(),
            2,
            "Default and the explicit user profile only"
        );
        for profile in settings.layouts.values() {
            assert_eq!(profile.layers, seed);
            assert!(profile.encoder_stacks.iter().all(Vec::is_empty));
        }
        settings
            .layouts
            .get_mut(&id)
            .unwrap()
            .set_keycode(15, 61, 0x1234);
        settings.builtin_presets_catalog_revision = 1;
        settings.provision_builtin_presets(None);
        assert_eq!(settings.layouts.len(), 2);
        assert_eq!(settings.layouts[&id].layers[15][61], 0x1234);
        assert!(settings
            .layouts
            .values()
            .all(|p| p.layers.iter().all(|l| l.len() == 62)));
    }

    #[test]
    fn sm62_catalog_migration_preserves_legacy_edits_aliases_deletions_and_selection() {
        let mut s = DeviceApplicationLayouts::default();
        s.layouts.get_mut("default").unwrap().layers = vec![vec![4;62];16];
        // A serialized Firefox-only installation has no SM62 seen-ID marker.
        s.builtin_presets_provisioned = true;
        let custom = s.create_category("Мои проекты").unwrap();
        let id = s.create_for_application(&DetectedApplication {
            executable:"/custom/browser".into(), identities:vec!["google-chrome".into()],
            display_name:"Мой браузер".into(), ..Default::default()
        });
        s.layouts.get_mut(&id).unwrap().set_keycode(15,61,0x1234);
        s.layouts.get_mut(&id).unwrap().layer_names[15] = "Последний слой".into();
        s.set_layout_category_id(&id,&custom);
        s.active_layout_id = id.clone();
        let before = s.layouts[&id].clone();
        assert!(!s.provision_builtin_presets(None));
        assert_eq!(s.layouts[&id], before);
        assert_eq!(s.editor_layout_id,id);
        assert_eq!(s.active_layout_id,id);
        assert!(!s.layouts.values().any(DeviceApplicationLayouts::is_firefox), "deleted legacy Firefox must stay deleted");
        assert_eq!(s.layouts.values().filter(|p| application_identities_match(
            std::iter::once(p.executable.as_str()).chain(p.application_identities.iter().map(String::as_str)),
            ["google-chrome"])).count(),1,"alias must not duplicate custom profile");
        let discord = builtin_application_layout_presets().into_iter().find(|p|p.id == "discord").unwrap();
        let delete = s.create_from_preset(&discord);
        s.remove(&delete);
        let installed = builtin_application_layout_presets().iter().map(|p|p.id.to_owned()).collect();
        s.provision_builtin_presets(Some(&installed));
        assert!(!s.layouts.contains_key(&delete));
        assert!(s.pending_builtin_auto_bind.is_empty());
        assert_eq!(s.layouts[&id],before,"automatic discovery must not overwrite a manual rule");
        let mut reload: DeviceApplicationLayouts = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert!(!reload.provision_builtin_presets(Some(&installed)));
        assert_eq!(reload,s);
    }

    #[test]
    fn sm62_existing_firefox_only_json_does_not_expand_or_overwrite_edits() {
        let mut s=DeviceApplicationLayouts::default();
        s.layouts.get_mut("default").unwrap().layers=vec![vec![4;62];16];
        let firefox=builtin_application_layout_presets().into_iter().find(|p|p.id=="firefox").unwrap();
        let id=s.create_from_preset(&firefox);
        s.layouts.get_mut(&id).unwrap().name="Мой Firefox".into();
        s.layouts.get_mut(&id).unwrap().layer_names[15]="Последний".into();
        s.layouts.get_mut(&id).unwrap().set_keycode(15,61,0x1234);
        s.builtin_presets_provisioned=true;
        s.active_layout_id=id.clone();
        let original=s.layouts[&id].clone();
        let mut json=serde_json::to_value(&s).unwrap();
        json.as_object_mut().unwrap().remove("sm62_seen_builtin_presets");
        let mut reload:DeviceApplicationLayouts=serde_json::from_value(json).unwrap();
        assert!(!reload.provision_builtin_presets(None));
        assert_eq!(reload.layouts.len(),2);
        assert_eq!(reload.layouts[&id],original);
        assert_eq!(reload.editor_layout_id,id); assert_eq!(reload.active_layout_id,id);
        assert!(!reload.provision_builtin_presets(None));
    }

    #[test]
    fn sm62_catalog_display_name_collision_does_not_hide_an_unrelated_application() {
        let mut s=DeviceApplicationLayouts::default();
        s.layouts.get_mut("default").unwrap().layers=vec![vec![4;62];16];
        let discord=builtin_application_layout_presets().into_iter().find(|p|p.id=="discord").unwrap();
        let unrelated=s.create_for_application(&DetectedApplication { executable:"unrelated-custom-program".into(),display_name:discord.name.into(),..Default::default() });
        let before=s.layouts[&unrelated].clone();
        s.provision_builtin_presets(None);
        assert_eq!(s.layouts[&unrelated],before);
        assert!(!s.layouts.values().any(|p|p.executable==discord.executable),"no automatic preset may appear alongside a manually named profile");
        assert_eq!(s.layouts.len(),2);
        assert!(!s.provision_builtin_presets(None));
    }

    #[test]
    fn sm62_profile_roundtrip_keeps_every_control_and_layer() {
        let mut value = serde_json::to_value(ApplicationLayout::default_layout()).unwrap();
        value["layers"] = serde_json::json!((0..16)
            .map(|layer| (0..62).map(|key| 4 + layer * 62 + key).collect::<Vec<u16>>())
            .collect::<Vec<_>>());
        let parsed = serde_json::from_value::<ApplicationLayout>(value.clone());
        assert!(parsed.is_ok(), "62-control profiles must load, not truncate: {parsed:?}");
        let mut profile = parsed.unwrap();
        profile.normalize();
        assert_eq!(serde_json::to_value(&profile).unwrap()["layers"], value["layers"]);
        assert!(profile.set_keycode(15, 61, 0x1234));
        let snapshot = ApplicationLayoutSnapshot::from_layout(&profile);
        let packets = snapshot.packets();
        assert_eq!(packets[0][7], 62);
        assert!(packets.iter().any(|p| p[0] == HID_APPLICATION_LAYOUT_KEYCODES
            && p[2] == 15 && p[3] <= 61 && usize::from(p[3] + p[4]) > 61));
    }
}

pub(crate) const APPLICATION_LAYOUT_CONTROL_COUNT: usize = 15;
pub(crate) const APPLICATION_LAYOUT_KEY_COUNT: usize = 13;
// Logical order from the committed SM62 prototype keyboard.json LAYOUT.
// Deliberately independent of matrix GPIO assignments and UI visual ordering.
pub(crate) const SM62_APPLICATION_POSITIONS: [(u8, u8); 62] = [
    (0,5),(0,4),(0,3),(0,2),(0,1),(0,0),(5,0),(5,1),(5,2),(5,3),(5,4),(5,5),
    (0,6),(1,5),(1,4),(1,3),(1,2),(1,1),(1,0),(6,0),(6,1),(6,2),(6,3),(6,4),(6,5),
    (5,6),(1,6),(2,5),(2,4),(2,3),(2,2),(2,1),(2,0),(7,0),(7,1),(7,2),(7,3),(7,4),(7,5),
    (6,6),(2,6),(3,5),(3,4),(3,3),(3,2),(3,1),(3,0),(8,0),(8,1),(8,2),(8,3),(8,4),(8,5),
    (7,6),(4,3),(4,2),(4,1),(4,0),(9,0),(9,1),(9,2),(9,3),
];
pub(crate) const APPLICATION_LAYOUT_LAYER_COUNT: usize = 16;
pub(crate) const APPLICATION_LAYOUT_UNSET_KEYCODE: u16 = u16::MAX;
pub(crate) const DEFAULT_APPLICATION_LAYOUT_ID: &str = "default";
pub(crate) const APPLICATION_LAYOUT_PROTOCOL_VERSION: u8 = 7;
pub(crate) const APPLICATION_LAYOUT_STACK_SLOTS: usize = 4;
pub(crate) const APPLICATION_LAYOUT_STACK_NAME_BYTES: usize = 12;
pub(crate) const APPLICATION_LAYOUT_NAME_BYTES: usize = 22;
// Existing SM62 persisted mapping format. Negotiate the actual device capacity
// separately; never accept slots that normalization would discard or reassign.
pub(crate) const SM62_RESIDENT_SLOT_LIMIT: u8 = 100;

/// UI grouping for application layouts; never sent to firmware.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ApplicationLayoutCategory {
    Browsers,
    Development,
    Graphics,
    Video,
    Audio,
    Communication,
    Other,
    Games,
}

impl ApplicationLayoutCategory {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Browsers => "browsers",
            Self::Development => "development",
            Self::Graphics => "graphics",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Communication => "communication",
            Self::Other => "other",
            Self::Games => "games",
        }
    }

    pub(crate) const ALL: [Self; 8] = [
        Self::Browsers,
        Self::Development,
        Self::Graphics,
        Self::Video,
        Self::Audio,
        Self::Communication,
        Self::Other,
        Self::Games,
    ];

    pub(crate) fn for_preset_id(id: &str) -> Self {
        match id {
            "google_chrome" | "firefox" => Self::Browsers,
            "visual_studio_code" | "visual_studio" | "intellij_idea" | "pycharm" => {
                Self::Development
            }
            "blender" | "figma" | "krita" | "adobe_photoshop" | "adobe_illustrator" => {
                Self::Graphics
            }
            "obs_studio" | "streamlabs_desktop" | "davinci_resolve" | "adobe_premiere_pro"
            | "capcut" => Self::Video,
            "audacity" | "vlc" => Self::Audio,
            "discord" => Self::Communication,
            _ => Self::Other,
        }
    }
}

pub(crate) fn application_layout_category_for_executable(
    executable: &str,
) -> ApplicationLayoutCategory {
    static PRESET_CATEGORIES: std::sync::OnceLock<Vec<(&'static str, ApplicationLayoutCategory)>> =
        std::sync::OnceLock::new();
    PRESET_CATEGORIES
        .get_or_init(|| {
            builtin_application_layout_presets()
                .iter()
                .map(|preset| {
                    (
                        preset.executable,
                        ApplicationLayoutCategory::for_preset_id(preset.id),
                    )
                })
                .collect()
        })
        .iter()
        .find(|(known, _)| executables_match(executable, known))
        .map(|(_, category)| *category)
        .unwrap_or(ApplicationLayoutCategory::Other)
}

const MOD_CTRL: u16 = 0x0100;
const MOD_SHIFT: u16 = 0x0200;
const MOD_ALT: u16 = 0x0400;
const MOD_GUI: u16 = 0x0800;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ApplicationLayoutPreset {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) executable: &'static str,
    pub(crate) identities: &'static [&'static str],
    pub(crate) summary: &'static str,
    pub(crate) summary_ru: &'static str,
    layers: Vec<ApplicationLayoutPresetLayer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ApplicationLayoutPresetLayer {
    name: &'static str,
    keycodes: [u16; APPLICATION_LAYOUT_CONTROL_COUNT],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShortcutPlatform {
    MacOs,
    WindowsLinux,
}

// Display transfers already occupy 0xC0..=0xD6 in the upstream firmware.
// Keep application-layout traffic in its own non-overlapping command range.
pub(crate) const HID_APPLICATION_LAYOUT_BEGIN: u8 = 0xE1;
pub(crate) const HID_APPLICATION_LAYOUT_KEYCODES: u8 = 0xE2;
pub(crate) const HID_APPLICATION_LAYOUT_COMMIT: u8 = 0xE3;
pub(crate) const HID_APPLICATION_LAYOUT_LAYER_NAME: u8 = 0xE4;
pub(crate) const HID_APPLICATION_LAYOUT_KEEPALIVE: u8 = 0xE5;
pub(crate) const HID_APPLICATION_LAYOUT_VISUALS: u8 = 0xE7;
pub(crate) const HID_APPLICATION_LAYOUT_ENCODER_STACK: u8 = 0xE9;
pub(crate) const HID_APPLICATION_LAYOUT_DEACTIVATE: u8 = 0xEA;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DetectedApplication {
    pub(crate) executable: String,
    /// Stable identities reported by launchers and window systems for the
    /// same application (desktop id, Exec, StartupWMClass, process, app_id).
    #[serde(default)]
    pub(crate) identities: Vec<String>,
    #[serde(default)]
    pub(crate) display_name: String,
    #[serde(default)]
    pub(crate) window_title: String,
}

impl DetectedApplication {
    pub(crate) fn name(&self) -> &str {
        // Window-system labels can retain the old launch name even when the
        // executable or bundle identity identifies Entropy unambiguously.
        if is_entropy_executable(&self.executable) {
            crate::APP_TITLE
        } else if self.display_name.trim().is_empty() {
            self.executable.trim()
        } else {
            self.display_name.trim()
        }
    }

    pub(crate) fn label(&self) -> String {
        let name = self.name();
        if self.window_title.trim().is_empty() || self.window_title.trim() == name {
            name.to_owned()
        } else {
            format!("{name} — {}", self.window_title.trim())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EncoderStackAction {
    pub(crate) name: String,
    pub(crate) counter_clockwise: u16,
    pub(crate) clockwise: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ApplicationLayout {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) executable: String,
    /// All known launcher/window identities captured when the application is
    /// selected. This keeps matching data-driven instead of app-specific.
    #[serde(default)]
    pub(crate) application_identities: Vec<String>,
    #[serde(default)]
    pub(crate) title_contains: String,
    /// Explicit UI category; absent for legacy layouts and auto-categorized presets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) category: Option<ApplicationLayoutCategory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) custom_category_id: Option<String>,
    #[serde(default = "default_true")]
    pub(crate) automatic_switching: bool,
    /// Compatibility seed for application-layouts v1. New builds persist
    /// `layers`; the old single-layer keycodes are read once during normalize.
    #[serde(rename = "keycodes", default = "default_keycodes")]
    #[serde(skip_serializing)]
    legacy_keycodes: [u16; APPLICATION_LAYOUT_CONTROL_COUNT],
    #[serde(default, deserialize_with = "deserialize_application_layers")]
    pub(crate) layers: Vec<Vec<u16>>,
    /// Lossless native profile content, in the same geometry/control order as
    /// `layers`. Empty for historical QMK libraries. Never project this through
    /// u16 when editing, copying, exporting or publishing a Rynk profile.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "deserialize_native_application_layers")]
    pub(crate) native_layers: Vec<Vec<crate::keyboard::KeyBinding>>,
    /// Shared resource namespace for lossless single-profile backups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) native_library: Option<String>,
    #[serde(default = "default_layer_names")]
    pub(crate) layer_names: Vec<String>,
    /// Empty = legacy encoder behavior; otherwise exactly 2–4 actions per layer.
    #[serde(default)]
    pub(crate) encoder_stacks: Vec<Vec<EncoderStackAction>>,
    #[serde(default = "default_revision")]
    pub(crate) revision: u32,
    /// Authorship evidence, not a persistent permission to write a device.
    /// Runtime consumes changes only for the currently connected owner generation.
    #[serde(default)]
    pub(crate) user_edit_revision: u64,
}

/// Durable matching metadata only. Device readback remains the source of keys,
/// layer names, visuals, encoder stacks, slots and profile display names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sm62HostRule {
    pub(crate) identity: [u8; 20],
    pub(crate) host_id: String,
    pub(crate) executable: String,
    pub(crate) application_identities: Vec<String>,
    pub(crate) title_contains: String,
    pub(crate) category: Option<ApplicationLayoutCategory>,
    pub(crate) custom_category_id: Option<String>,
    pub(crate) custom_category_name: Option<String>,
    pub(crate) automatic_switching: bool,
}

impl Sm62HostRule {
    pub(crate) fn capture(settings: &DeviceApplicationLayouts, layout: &ApplicationLayout, identity: [u8; 20]) -> Self {
        Self {
            identity, host_id: layout.id.clone(), executable: layout.executable.clone(),
            application_identities: layout.application_identities.clone(), title_contains: layout.title_contains.clone(),
            category: layout.category, custom_category_id: layout.custom_category_id.clone(),
            custom_category_name: layout.custom_category_id.as_ref().and_then(|id| settings.category_names.get(id)).cloned(),
            automatic_switching: layout.automatic_switching,
        }
    }

    pub(crate) fn restore(&self, settings: &mut DeviceApplicationLayouts, layout: &mut ApplicationLayout) {
        layout.id = self.host_id.clone();
        layout.executable = self.executable.clone();
        layout.application_identities = self.application_identities.clone();
        layout.title_contains = self.title_contains.clone();
        layout.category = self.category;
        layout.automatic_switching = self.automatic_switching;
        layout.custom_category_id = match (&self.custom_category_id, &self.custom_category_name) {
            (Some(id), Some(name)) if settings.category_names.get(id).is_none_or(|old| old == name) => {
                settings.category_names.insert(id.clone(), name.clone()); Some(id.clone())
            }
            (_, Some(name)) => settings.category_names.iter().find(|(_, old)| old.eq_ignore_ascii_case(name))
                .map(|(id, _)| id.clone()).or_else(|| settings.create_category(name)),
            _ => None,
        };
    }
}

fn deserialize_native_application_layers<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<Vec<crate::keyboard::KeyBinding>>, D::Error> {
    let layers = Vec::<Vec<crate::keyboard::KeyBinding>>::deserialize(deserializer)?;
    if !layers.is_empty() && (layers.len() != 16 || layers[0].is_empty() || layers[0].len() > 255
        || layers.iter().any(|l| l.len() != layers[0].len())) {
        return Err(serde::de::Error::custom("Native application layers require complete uniform 16-layer coverage"));
    }
    Ok(layers)
}

impl ApplicationLayout {
    fn default_layout() -> Self {
        Self {
            id: DEFAULT_APPLICATION_LAYOUT_ID.to_owned(),
            name: "Default".to_owned(),
            executable: String::new(),
            application_identities: Vec::new(),
            title_contains: String::new(),
            category: None,
            custom_category_id: None,
            automatic_switching: false,
            legacy_keycodes: default_keycodes(),
            layers: default_layer_keycodes(),
            native_layers: Vec::new(),
            native_library: None,
            layer_names: default_layer_names(),
            encoder_stacks: vec![Vec::new(); APPLICATION_LAYOUT_LAYER_COUNT],
            revision: 1,
            user_edit_revision: 0,
        }
    }

    fn normalize(&mut self) -> bool {
        let mut changed = false;
        let identities = normalized_identity_values(
            std::iter::once(self.executable.as_str())
                .chain(self.application_identities.iter().map(String::as_str)),
        );
        if self.application_identities != identities {
            self.application_identities = identities;
            changed = true;
        }
        if self.layers.is_empty() {
            self.layers = default_layer_keycodes();
            self.layers[0] = self.legacy_keycodes.to_vec();
            changed = true;
        }
        if self.layers.len() < APPLICATION_LAYOUT_LAYER_COUNT {
            let controls = self.layers[0].len();
            self.layers.extend(
                (self.layers.len()..APPLICATION_LAYOUT_LAYER_COUNT)
                    .map(|_| vec![APPLICATION_LAYOUT_UNSET_KEYCODE; controls]),
            );
            changed = true;
        } else if self.layers.len() > APPLICATION_LAYOUT_LAYER_COUNT {
            self.layers.truncate(APPLICATION_LAYOUT_LAYER_COUNT);
            changed = true;
        }
        if self.layer_names.len() < APPLICATION_LAYOUT_LAYER_COUNT {
            let defaults = default_layer_names();
            self.layer_names.extend(
                (self.layer_names.len()..APPLICATION_LAYOUT_LAYER_COUNT)
                    .map(|index| defaults[index].clone()),
            );
            changed = true;
        } else if self.layer_names.len() > APPLICATION_LAYOUT_LAYER_COUNT {
            self.layer_names.truncate(APPLICATION_LAYOUT_LAYER_COUNT);
            changed = true;
        }
        if self.encoder_stacks.len() < APPLICATION_LAYOUT_LAYER_COUNT {
            self.encoder_stacks
                .resize_with(APPLICATION_LAYOUT_LAYER_COUNT, Vec::new);
            changed = true;
        } else if self.encoder_stacks.len() > APPLICATION_LAYOUT_LAYER_COUNT {
            self.encoder_stacks.truncate(APPLICATION_LAYOUT_LAYER_COUNT);
            changed = true;
        }
        for stack in &mut self.encoder_stacks {
            if stack.len() == 1 || stack.len() > APPLICATION_LAYOUT_STACK_SLOTS {
                stack.clear();
                changed = true;
            }
            for (index, action) in stack.iter_mut().enumerate() {
                let name = if action.name.trim().is_empty() {
                    format!("Action {}", index + 1)
                } else {
                    action.name.trim().to_owned()
                };
                let canonical = std::str::from_utf8(application_layout_stack_name_bytes(&name))
                    .unwrap_or("")
                    .to_owned();
                if action.name != canonical {
                    action.name = canonical;
                    changed = true;
                }
                for keycode in [&mut action.counter_clockwise, &mut action.clockwise] {
                    if *keycode == APPLICATION_LAYOUT_UNSET_KEYCODE || *keycode == 1 {
                        *keycode = 0;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub(crate) fn matches(&self, application: &DetectedApplication) -> bool {
        if self.id == DEFAULT_APPLICATION_LAYOUT_ID || self.executable.trim().is_empty() {
            return false;
        }
        application_identities_match(
            std::iter::once(self.executable.as_str())
                .chain(self.application_identities.iter().map(String::as_str)),
            std::iter::once(application.executable.as_str())
                .chain(application.identities.iter().map(String::as_str)),
        ) && (self.title_contains.trim().is_empty()
            || application
                .window_title
                .to_lowercase()
                .contains(&self.title_contains.trim().to_lowercase()))
    }

    pub(crate) fn set_keycode(&mut self, layer: usize, control: usize, keycode: u16) -> bool {
        self.set_binding(layer, control, crate::keyboard::KeyBinding::Vial(keycode))
    }

    pub(crate) fn seed_native_layers(&mut self, baseline: &[Vec<crate::keyboard::KeyBinding>]) -> bool {
        if !self.native_layers.is_empty() || baseline.len() != 16 || self.layers.len() != 16 { return false; }
        let mut native = Vec::new();
        for (layer, inherited) in baseline.iter().enumerate() {
            if self.layers[layer].len() != inherited.len() { return false; }
            let mut values = Vec::new();
            for (control, &code) in self.layers[layer].iter().enumerate() {
                let binding = if code == APPLICATION_LAYOUT_UNSET_KEYCODE { inherited[control] } else { crate::keyboard::KeyBinding::Vial(code) };
                if crate::rynk::keycode::binding_action(binding).is_err() { return false; }
                values.push(binding);
            }
            native.push(values);
        }
        self.native_layers = native;
        true
    }

    pub(crate) fn binding(&self, layer: usize, control: usize) -> Option<crate::keyboard::KeyBinding> {
        if !self.native_layers.is_empty() {
            return self.native_layers.get(layer)?.get(control).copied();
        }
        self.layers.get(layer)?.get(control).copied().map(crate::keyboard::KeyBinding::Vial)
    }

    pub(crate) fn set_binding(&mut self, layer: usize, control: usize, binding: crate::keyboard::KeyBinding) -> bool {
        if !self.native_layers.is_empty() {
            let Some(slot) = self.native_layers.get_mut(layer).and_then(|l| l.get_mut(control)) else { return false; };
            if *slot == binding { return false; }
            let Some(compat) = self.layers.get_mut(layer).and_then(|l| l.get_mut(control)) else { return false; };
            *slot = binding;
            *compat = binding.vial_keycode();
            self.bump_revision();
            return true;
        }
        // Non-native profiles cannot silently turn an unrepresentable action
        // into KC_NO. The caller must seed a native profile first.
        let crate::keyboard::KeyBinding::Vial(keycode) = binding else { return false; };
        let Some(slot) = self
            .layers
            .get_mut(layer)
            .and_then(|keycodes| keycodes.get_mut(control))
        else {
            return false;
        };
        if *slot == keycode {
            return false;
        }
        *slot = keycode;
        self.bump_revision();
        true
    }

    pub(crate) fn set_encoder_stack(
        &mut self,
        layer: usize,
        actions: Vec<EncoderStackAction>,
    ) -> bool {
        if layer >= APPLICATION_LAYOUT_LAYER_COUNT
            || !(actions.is_empty()
                || (2..=APPLICATION_LAYOUT_STACK_SLOTS).contains(&actions.len()))
        {
            return false;
        }
        if self.encoder_stacks.len() != APPLICATION_LAYOUT_LAYER_COUNT {
            self.normalize();
        }
        let actions = actions
            .into_iter()
            .enumerate()
            .map(|(index, mut action)| {
                if action.name.trim().is_empty() {
                    action.name = format!("Action {}", index + 1);
                }
                action.name =
                    std::str::from_utf8(application_layout_stack_name_bytes(action.name.trim()))
                        .unwrap_or("")
                        .to_owned();
                if action.counter_clockwise == APPLICATION_LAYOUT_UNSET_KEYCODE
                    || action.counter_clockwise == 1
                {
                    action.counter_clockwise = 0;
                }
                if action.clockwise == APPLICATION_LAYOUT_UNSET_KEYCODE || action.clockwise == 1 {
                    action.clockwise = 0;
                }
                action
            })
            .collect::<Vec<_>>();
        if self.encoder_stacks[layer] == actions {
            return false;
        }
        self.encoder_stacks[layer] = actions;
        self.bump_revision();
        true
    }

    pub(crate) fn set_layer_name(&mut self, layer: usize, name: String) -> bool {
        let Some(slot) = self.layer_names.get_mut(layer) else {
            return false;
        };
        let name = name.trim().to_owned();
        if *slot == name {
            return false;
        }
        *slot = name;
        self.bump_revision();
        true
    }

    pub(crate) fn seed_unset_keycodes<T: IntoIterator<Item = u16>>(
        &mut self,
        layers: [T; APPLICATION_LAYOUT_LAYER_COUNT],
    ) -> bool {
        let mut changed = false;
        self.normalize();
        for (target_layer, source_layer) in self.layers.iter_mut().zip(layers) {
            for (slot, source) in target_layer.iter_mut().zip(source_layer) {
                if *slot == APPLICATION_LAYOUT_UNSET_KEYCODE && source != APPLICATION_LAYOUT_UNSET_KEYCODE {
                    *slot = source;
                    changed = true;
                }
            }
        }
        if changed {
            self.bump_derived_revision();
        }
        changed
    }

    pub(crate) fn apply_preset(&mut self, preset: &ApplicationLayoutPreset) -> bool {
        // Catalog shortcuts describe Macropad physical/encoder controls, not a
        // full keyboard. Until an SM62 placement is specified, retain the
        // Default-derived bindings and names instead of remapping its top row.
        if self.layers.iter().any(|layer| layer.len() != APPLICATION_LAYOUT_CONTROL_COUNT) { return false; }
        self.normalize();
        let mut changed = false;
        for (index, preset_layer) in preset.layers.iter().enumerate() {
            let Some(layer) = self.layers.get_mut(index) else {
                break;
            };
            // Macropad presets contain 13 matrix keys and two encoder turns.
            // A keyboard without that encoder must never receive its turns as
            // physical bindings, nor lose its remaining keyboard controls.
            let count = if layer.len() == 62 { APPLICATION_LAYOUT_KEY_COUNT } else { APPLICATION_LAYOUT_CONTROL_COUNT };
            for (target, source) in layer.iter_mut().take(count).zip(preset_layer.keycodes) {
                if *target != source { *target = source; changed = true; }
            }
            if self.layer_names[index] != preset_layer.name {
                self.layer_names[index] = preset_layer.name.to_owned();
                changed = true;
            }
        }
        if changed {
            self.bump_revision();
        }
        changed
    }

    pub(crate) fn bump_revision(&mut self) {
        self.user_edit_revision = self.user_edit_revision.wrapping_add(1).max(1);
        self.bump_derived_revision();
    }

    fn bump_derived_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DeviceApplicationLayouts {
    /// Confirmed descriptor geometry scoped by the owning device storage key.
    /// Offline description only; a live owner independently negotiates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) geometry: Option<ApplicationLayoutGeometry>,
    #[serde(default)]
    pub(crate) resident_mapping_version: u8,
    #[serde(default)]
    pub(crate) resident_slots: BTreeMap<String, u8>,
    /// Archive/catalog-specific receipts; never a global model migration flag.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) host_archive_migrations: BTreeMap<String, String>,
    /// Byte-exact legacy FULL records retained while the active runtime is RAM-only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) device_raw_profiles: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    pub(crate) resident_deleted: BTreeMap<String, (u8, ApplicationLayout)>,
    /// Read-only migration hints from fixed-three releases. Native Default is external.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sm62_resident_firefox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sm62_resident_application_id: Option<String>,
    #[serde(default = "default_layouts")]
    pub(crate) layouts: BTreeMap<String, ApplicationLayout>,
    /// Compatibility bridge for application-layouts v1/v2, where one global
    /// switch controlled every application. It is consumed once by normalize.
    #[serde(default, rename = "automatic_switching", skip_serializing)]
    legacy_automatic_switching: Option<bool>,
    #[serde(default = "default_layout_id")]
    pub(crate) editor_layout_id: String,
    #[serde(default = "default_layout_id")]
    pub(crate) active_layout_id: String,
    /// Automatically return to Default when the focused window does not match
    /// a configured application. A known application with automatic switching
    /// disabled preserves the current manually selected layout.
    #[serde(
        default = "default_true",
        rename = "automatically_return_to_default",
        alias = "unknown_window_uses_default"
    )]
    pub(crate) automatically_return_to_default: bool,
    /// Master gate: manual layout selection and editing remain available when off.
    #[serde(default = "default_true")]
    pub(crate) automatic_switching_enabled: bool,
    /// One-time import marker; user deletion and edits are never undone.
    #[serde(default)]
    pub(crate) builtin_presets_provisioned: bool,
    /// One-time catalog migration; never re-create a profile a user deleted.
    #[serde(default)]
    builtin_presets_catalog_revision: u8,
    /// SM62 catalog identities already considered, including later deletions.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    sm62_seen_builtin_presets: BTreeSet<String>,
    /// Auto-created but not yet linked: detector unavailable or app not installed.
    #[serde(default)]
    pub(crate) pending_builtin_auto_bind: BTreeMap<String, String>,
    /// Stable category IDs and user-visible names, per device. Built-in names
    /// here override translations; custom IDs are allocated by create_category.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) category_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) removed_categories: BTreeSet<String>,
    #[serde(default = "default_next_id")]
    next_category_id: u32,
    #[serde(default = "default_next_id")]
    next_id: u32,
}

impl Default for DeviceApplicationLayouts {
    fn default() -> Self {
        Self {
            layouts: default_layouts(),
            geometry: None,
            resident_mapping_version: 0,
            resident_slots: BTreeMap::new(),
            device_raw_profiles: BTreeMap::new(),
            host_archive_migrations: BTreeMap::new(),
            resident_deleted: BTreeMap::new(),
            sm62_resident_firefox_id: None,
            sm62_resident_application_id: None,
            legacy_automatic_switching: None,
            editor_layout_id: default_layout_id(),
            active_layout_id: default_layout_id(),
            automatically_return_to_default: true,
            automatic_switching_enabled: true,
            builtin_presets_provisioned: false,
            builtin_presets_catalog_revision: 0,
            sm62_seen_builtin_presets: BTreeSet::new(),
            pending_builtin_auto_bind: BTreeMap::new(),
            category_names: BTreeMap::new(),
            removed_categories: BTreeSet::new(),
            next_category_id: default_next_id(),
            next_id: default_next_id(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl DeviceApplicationLayouts {
    /// A physical endpoint plus the complete, byte-exact catalog identifies an
    /// archive. Another USB half, changed record or occupied slot needs its own
    /// backup/adoption even when both halves share one host library.
    pub(crate) fn legacy_archive_key(device: &crate::device::Device, records: &[crate::qmk_hid_host::RecoveredRecord]) -> anyhow::Result<String> {
        let mut records = records.to_vec(); records.sort_by_key(|r| r.slot);
        let mut slots = BTreeSet::new();
        for r in &records {
            anyhow::ensure!(slots.insert(r.slot) && r.slot < SM62_RESIDENT_SLOT_LIMIT, "Duplicate/invalid archive slot");
            crate::qmk_hid_host::decode_device_profile(r)?;
        }
        let identity = serde_json::to_string(&(device.vendor_id, device.product_id,
            &device.serial_number, &device.path, records))?;
        Ok(crate::qmk_hid_host::application_layout_identity_digest(&identity).iter().map(|b|format!("{b:02x}")).collect())
    }

    /// Host authoring always wins. Conflicting device content becomes an
    /// additional disabled archival profile, never a replacement host draft.
    pub(crate) fn merge_legacy_archive(&mut self, records: &[crate::qmk_hid_host::RecoveredRecord], rules: Option<&BTreeMap<String, Sm62HostRule>>) -> anyhow::Result<()> {
        for r in records {
            let mut recovered = crate::qmk_hid_host::decode_device_profile(r)?;
            let identity = &r.identity_crc[..20];
            if self.resident_deleted.iter().any(|(id, (_, p))|
                crate::qmk_hid_host::application_layout_identity_matches(id, identity)
                    || self.snapshot_for_layout(p).device_identity.as_ref().is_some_and(|key| key.as_slice() == identity)) { continue; }
            if self.device_raw_profiles.iter().any(|(id, raw)| self.layouts.contains_key(id) && raw == &r.raw) { continue; }
            let matching: Vec<_> = self.layouts.values().filter(|p| p.id != "default" &&
                (crate::qmk_hid_host::application_layout_identity_matches(&p.id, identity)
                    || self.device_raw_profiles.get(&p.id).is_some_and(|raw| raw.get(43..63) == Some(identity)))).cloned().collect();
            if matching.len() == 1 {
                let previous = &matching[0];
                // Matching rules are host-only; keys, names and all other FULL
                // data may not overwrite newer authoring or its raw baseline.
                if previous.name == recovered.name && previous.layers == recovered.layers
                    && previous.layer_names == recovered.layer_names && previous.encoder_stacks == recovered.encoder_stacks
                    && previous.revision == recovered.revision {
                    if !self.device_raw_profiles.contains_key(&previous.id) {
                        self.device_raw_profiles.insert(previous.id.clone(), r.raw.clone());
                        self.resident_slots.entry(previous.id.clone()).or_insert(r.slot);
                        continue;
                    }
                }
            } else if matching.is_empty() {
                let candidates: Vec<_> = rules.into_iter().flat_map(|r| r.values()).filter(|rule|
                    rule.identity.as_slice() == identity && rule.host_id != "default").collect();
                if candidates.len() == 1 && !self.layouts.contains_key(&candidates[0].host_id)
                    && !self.resident_deleted.contains_key(&candidates[0].host_id) { candidates[0].restore(self, &mut recovered); }
            }
            if self.layouts.contains_key(&recovered.id) || self.resident_deleted.contains_key(&recovered.id) {
                let text = serde_json::to_string(&(r.slot, &r.raw))?;
                recovered.id = format!("legacy-{}", crate::qmk_hid_host::application_layout_identity_digest(&text).iter().map(|b|format!("{b:02x}")).collect::<String>());
                anyhow::ensure!(!self.layouts.contains_key(&recovered.id) && !self.resident_deleted.contains_key(&recovered.id), "Archive profile collision; source preserved");
            }
            // Conflicts cannot inherit an automatic routing rule by accident.
            if !matching.is_empty() { recovered.automatic_switching = false; }
            self.resident_slots.entry(recovered.id.clone()).or_insert(r.slot);
            self.device_raw_profiles.insert(recovered.id.clone(), r.raw.clone());
            self.layouts.insert(recovered.id.clone(), recovered);
        }
        Ok(())
    }
}

impl DeviceApplicationLayouts {
    pub(crate) fn snapshot_for_layout(&self, layout: &ApplicationLayout) -> ApplicationLayoutSnapshot {
        let mut snapshot = ApplicationLayoutSnapshot::from_layout(layout);
        if let Some(geometry) = self.geometry.filter(|g| g.valid()) { snapshot.geometry = geometry; }
        if !snapshot.geometry.presets() { snapshot.visuals.iter_mut().for_each(|v| v.fill(0)); }
        if self.is_sm62() {
            snapshot.resident_slot = self.resident_slots.get(&layout.id).copied()
                .filter(|_| layout.id != DEFAULT_APPLICATION_LAYOUT_ID);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(raw)=self.device_raw_profiles.get(&layout.id) {
            crate::qmk_hid_host::attach_device_profile(&mut snapshot, layout, raw);
        }
        snapshot
    }

    fn is_sm62(&self) -> bool {
        if self.geometry.is_some_and(|g| g.native()) { return false; }
        self.layouts.get(DEFAULT_APPLICATION_LAYOUT_ID)
            .is_some_and(|layout| layout.layers.first().is_some_and(|layer| layer.len() == 62))
    }

    fn is_firefox(layout: &ApplicationLayout) -> bool {
        static MATCHING: std::sync::OnceLock<(&'static str, &'static [&'static str])> = std::sync::OnceLock::new();
        let (executable, identities) = MATCHING.get_or_init(|| {
            let preset = builtin_application_layout_presets().into_iter()
                .find(|preset| preset.id == "firefox").expect("Firefox preset");
            (preset.executable, preset.identities)
        });
        application_identities_match(
            std::iter::once(layout.executable.as_str()).chain(layout.application_identities.iter().map(String::as_str)),
            std::iter::once(*executable).chain(identities.iter().copied()))
    }

    fn assign_sm62_slot(&mut self, _id: &str) {
        self.reconcile_resident_slots();
    }

    fn reconcile_resident_slots(&mut self) -> bool {
        if !self.is_sm62() { return false; }
        let before = (self.resident_mapping_version, self.resident_slots.clone());
        let mut used:BTreeSet<u8> = self.resident_deleted.values().filter_map(|(s,_)|(*s<SM62_RESIDENT_SLOT_LIMIT).then_some(*s)).collect();
        self.resident_slots.retain(|id, slot| id != DEFAULT_APPLICATION_LAYOUT_ID
            && self.layouts.contains_key(id) && *slot < SM62_RESIDENT_SLOT_LIMIT && used.insert(*slot));
        if self.resident_mapping_version == 0 {
            for (id, slot) in [(&self.sm62_resident_firefox_id,1), (&self.sm62_resident_application_id,2)] {
                if let Some(id) = id.as_ref().filter(|id| id.as_str() != DEFAULT_APPLICATION_LAYOUT_ID && self.layouts.contains_key(*id)) {
                    if !self.resident_slots.contains_key(id) && used.insert(slot) {
                        self.resident_slots.insert(id.clone(),slot);
                    }
                }
            }
        }
        for id in self.layouts.keys().filter(|id| id.as_str()!=DEFAULT_APPLICATION_LAYOUT_ID) {
            if self.resident_slots.contains_key(id) { continue; }
            if let Some(slot) = (0..SM62_RESIDENT_SLOT_LIMIT).find(|slot| !used.contains(slot)) {
                self.resident_slots.insert(id.clone(),slot); used.insert(slot);
            }
        }
        self.resident_mapping_version = 1;
        before != (self.resident_mapping_version,self.resident_slots.clone())
    }

    pub(crate) fn category_exists(&self, id: &str) -> bool {
        !self.removed_categories.contains(id)
            && (ApplicationLayoutCategory::ALL
                .iter()
                .any(|category| category.id() == id)
                || self.category_names.contains_key(id))
    }

    pub(crate) fn category_id_for_layout(&self, layout: &ApplicationLayout) -> String {
        let id = layout.custom_category_id.as_deref().unwrap_or_else(|| {
            layout
                .category
                .unwrap_or_else(|| application_layout_category_for_executable(&layout.executable))
                .id()
        });
        if self.category_exists(id) {
            id.to_owned()
        } else {
            "other".to_owned()
        }
    }

    pub(crate) fn create_category(&mut self, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 48
            || self
                .category_names
                .values()
                .any(|other| other.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let id = loop {
            let id = format!("custom:{}", self.next_category_id);
            self.next_category_id = self.next_category_id.checked_add(1)?;
            if !self.category_names.contains_key(&id) && !self.removed_categories.contains(&id) {
                break id;
            }
        };
        self.category_names.insert(id.clone(), name.to_owned());
        Some(id)
    }

    pub(crate) fn rename_category(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if !self.category_exists(id)
            || name.is_empty()
            || name.chars().count() > 48
            || self
                .category_names
                .iter()
                .any(|(other_id, other)| other_id != id && other.eq_ignore_ascii_case(name))
        {
            return false;
        }
        if self.category_names.get(id).is_some_and(|old| old == name) {
            return false;
        }
        self.category_names.insert(id.to_owned(), name.to_owned());
        true
    }

    pub(crate) fn remove_category(&mut self, id: &str) -> bool {
        if id == "other" || !self.category_exists(id) {
            return false;
        }
        let affected = self
            .layouts
            .iter()
            .filter(|(key, _)| key.as_str() != DEFAULT_APPLICATION_LAYOUT_ID)
            .filter(|(_, layout)| self.category_id_for_layout(layout) == id)
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        for key in affected {
            self.set_layout_category_id(&key, "other");
        }
        self.category_names.remove(id);
        if ApplicationLayoutCategory::ALL
            .iter()
            .any(|category| category.id() == id)
        {
            self.removed_categories.insert(id.to_owned());
        }
        true
    }

    pub(crate) fn set_layout_category_id(&mut self, layout_id: &str, category_id: &str) -> bool {
        if layout_id == DEFAULT_APPLICATION_LAYOUT_ID || !self.category_exists(category_id) {
            return false;
        }
        let Some(layout) = self.layouts.get_mut(layout_id) else {
            return false;
        };
        if layout.custom_category_id.as_deref() == Some(category_id) {
            return false;
        }
        layout.custom_category_id = Some(category_id.to_owned());
        layout.bump_revision();
        true
    }

    pub(crate) fn normalize(&mut self) -> bool {
        let mut changed = false;
        // Old importers may replace the profile map without these newer slot
        // fields. Release only dangling reservations, never pick another app.
        for id in [&mut self.sm62_resident_firefox_id, &mut self.sm62_resident_application_id] {
            if id.as_ref().is_some_and(|id| id == DEFAULT_APPLICATION_LAYOUT_ID || !self.layouts.contains_key(id)) {
                *id = None;
                changed = true;
            }
        }
        // Old imports/versions can retain an existing profile ID after its
        // executable was retargeted; that is no longer the Firefox role.
        if self.sm62_resident_firefox_id.as_ref().is_some_and(|id|
            self.layouts.get(id).is_some_and(|layout| !Self::is_firefox(layout))) {
            self.sm62_resident_firefox_id = None;
            changed = true;
        }
        if let Some(automatic_switching) = self.legacy_automatic_switching.take() {
            for layout in self.layouts.values_mut() {
                if layout.id != DEFAULT_APPLICATION_LAYOUT_ID {
                    layout.automatic_switching = automatic_switching;
                }
            }
            changed = true;
        }
        if !self.layouts.contains_key(DEFAULT_APPLICATION_LAYOUT_ID) {
            self.layouts.insert(
                DEFAULT_APPLICATION_LAYOUT_ID.to_owned(),
                ApplicationLayout::default_layout(),
            );
            changed = true;
        }
        if let Some(default) = self.layouts.get_mut(DEFAULT_APPLICATION_LAYOUT_ID) {
            if default.category.take().is_some() {
                default.bump_revision();
                changed = true;
            }
            if default.custom_category_id.take().is_some() {
                default.bump_revision();
                changed = true;
            }
            let stock_names = default_layer_names();
            let legacy_names = legacy_default_layer_names();
            // This is a migration of the complete generated v4 Macropad table,
            // not a reserved-name rule. In particular an authored/imported Base
            // on a keyboard must never become Numbers during each runtime tick.
            if self.geometry.is_none_or(|geometry| geometry.presets())
                && default.user_edit_revision == 0
                && default.layers.len() == APPLICATION_LAYOUT_LAYER_COUNT
                && default.layers.iter().all(|layer| layer.len() == APPLICATION_LAYOUT_CONTROL_COUNT)
                && default.layer_names == legacy_names
            {
                default.layer_names = stock_names;
                default.bump_revision();
                changed = true;
            }
            if default.name != "Default"
                || !default.executable.is_empty()
                || !default.application_identities.is_empty()
                || !default.title_contains.is_empty()
                || default.automatic_switching
            {
                default.name = "Default".to_owned();
                default.executable.clear();
                default.application_identities.clear();
                default.title_contains.clear();
                default.automatic_switching = false;
                default.bump_revision();
                changed = true;
            }
        }
        // The map key is the stable profile identity. Older or partially
        // written settings could contain a stale `layout.id`; UI actions used
        // that inner value and could therefore edit/delete a neighbouring
        // profile. Repair the invariant before any profile is exposed.
        for (stable_id, layout) in &mut self.layouts {
            if layout.id != *stable_id {
                layout.id = stable_id.clone();
                changed = true;
            }
            changed |= layout.normalize();
        }
        // Older X11 builds could expose their launch name as WM_CLASS, so a
        // profile for Entropy may have been saved with the misleading name Vial.
        // Keep the real Vial application and any other user-named profile intact.
        if !self.layout_name_exists("Entropy", None) {
            let legacy_entropy = self
                .layouts
                .values()
                .find(|layout| {
                    layout.name.trim().eq_ignore_ascii_case("vial")
                        && is_entropy_executable(&layout.executable)
                })
                .map(|layout| layout.id.clone());
            if let Some(id) = legacy_entropy {
                changed |= self.rename_layout(&id, "Entropy");
            }
        }
        let next_unused_id = self
            .layouts
            .keys()
            .filter_map(|id| id.rsplit_once('_')?.1.parse::<u32>().ok())
            .max()
            .map(|value| value.saturating_add(1))
            .unwrap_or(1);
        if self.next_id < next_unused_id {
            self.next_id = next_unused_id;
            changed = true;
        }
        if !self.layouts.contains_key(&self.editor_layout_id) {
            self.editor_layout_id = default_layout_id();
            changed = true;
        }
        if !self.layouts.contains_key(&self.active_layout_id) {
            self.active_layout_id = default_layout_id();
            changed = true;
        }
        changed | self.reconcile_resident_slots()
    }

    pub(crate) fn editor_layout(&self) -> Option<&ApplicationLayout> {
        self.layouts.get(&self.editor_layout_id)
    }

    pub(crate) fn active_layout(&self) -> Option<&ApplicationLayout> {
        self.layouts
            .get(&self.active_layout_id)
            .or_else(|| self.layouts.get(DEFAULT_APPLICATION_LAYOUT_ID))
    }

    pub(crate) fn create_for_application(&mut self, application: &DetectedApplication) -> String {
        self.create_for_application_named(application, None, "")
    }

    pub(crate) fn create_for_application_named(
        &mut self,
        application: &DetectedApplication,
        requested_name: Option<&str>,
        title_contains: &str,
    ) -> String {
        let id = self.unique_id(&application.executable);
        let default_name = application.name();
        let name = requested_name
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(default_name);
        let seed_layers = self
            .layouts
            .get(DEFAULT_APPLICATION_LAYOUT_ID)
            .map(|layout| layout.layers.clone())
            .unwrap_or_else(default_layer_keycodes);
        let seed_names = self
            .layouts
            .get(DEFAULT_APPLICATION_LAYOUT_ID)
            .map(|layout| layout.layer_names.clone())
            .unwrap_or_else(default_layer_names);
        self.layouts.insert(
            id.clone(),
            ApplicationLayout {
                id: id.clone(),
                name: if name.is_empty() {
                    "Application".to_owned()
                } else {
                    name.to_owned()
                },
                executable: application.executable.trim().to_owned(),
                application_identities: normalized_identity_values(
                    std::iter::once(application.executable.as_str())
                        .chain(application.identities.iter().map(String::as_str)),
                ),
                title_contains: title_contains.trim().to_owned(),
                category: None,
                custom_category_id: None,
                automatic_switching: true,
                legacy_keycodes: default_keycodes(),
                layers: seed_layers,
                native_layers: self.layouts.get(DEFAULT_APPLICATION_LAYOUT_ID)
                    .map(|p| p.native_layers.clone()).unwrap_or_default(),
                native_library: self.layouts.get(DEFAULT_APPLICATION_LAYOUT_ID).and_then(|p| p.native_library.clone()),
                layer_names: seed_names,
                encoder_stacks: vec![Vec::new(); APPLICATION_LAYOUT_LAYER_COUNT],
                revision: 1,
                user_edit_revision: 1,
            },
        );
        self.editor_layout_id = id.clone();
        self.assign_sm62_slot(&id);
        id
    }

    // Applicability is separate from deletion permission: a legacy template
    // may have a device-owned record that must remain byte-exact in backups.
    fn is_retired_sm62_builtin(&self, layout: &ApplicationLayout) -> bool {
        let Some(default) = self.layouts.get(DEFAULT_APPLICATION_LAYOUT_ID) else {
            return false;
        };
        self.is_sm62()
            && layout.id != DEFAULT_APPLICATION_LAYOUT_ID
            && layout.id != self.editor_layout_id
            && layout.id != self.active_layout_id
            && layout.user_edit_revision == 0
            && layout.layers == default.layers
            && (layout.layer_names == default.layer_names
                || layout.layer_names == default_layer_names()
                || layout.layer_names == legacy_default_layer_names())
            && layout.encoder_stacks.iter().all(Vec::is_empty)
            && layout.category.is_none()
            && layout.custom_category_id.is_none()
            && layout.title_contains.is_empty()
            && builtin_application_layout_presets().iter().any(|preset| {
                (self.sm62_seen_builtin_presets.contains(preset.id)
                    || self.pending_builtin_auto_bind.get(&layout.id)
                        .is_some_and(|origin| origin == preset.id))
                    && layout.name == preset.name
                    && executables_match(&layout.executable, preset.executable)
                    && layout.application_identities == normalized_identity_values(
                        std::iter::once(preset.executable).chain(preset.identities.iter().copied()),
                    )
            })
    }

    pub(crate) fn selectable_layouts(&self) -> impl Iterator<Item = &ApplicationLayout> {
        self.layouts.values().filter(|layout| !self.is_retired_sm62_builtin(layout))
    }

    pub(crate) fn provision_builtin_presets(
        &mut self,
        installed: Option<&std::collections::BTreeSet<String>>,
    ) -> bool {
        // Legacy cleanup requires known geometry, not Macropad preset support.
        if !self.geometry.is_some_and(|g| g.valid()) { return false; }
        if self.is_sm62() {
            // These built-ins describe Macropad shortcuts, not SM62 profiles.
            let mut changed = !self.builtin_presets_provisioned;
            self.builtin_presets_provisioned = true;
            let retired = self
                .layouts
                .iter()
                .filter(|(id, layout)| {
                    !self.device_raw_profiles.contains_key(*id)
                        && self.is_retired_sm62_builtin(layout)
                })
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            for id in retired {
                // Host-only placeholders must not enqueue firmware tombstones.
                self.layouts.remove(&id);
                self.resident_slots.remove(&id);
                self.pending_builtin_auto_bind.remove(&id);
                if self.sm62_resident_firefox_id.as_ref() == Some(&id) {
                    self.sm62_resident_firefox_id = None;
                }
                if self.sm62_resident_application_id.as_ref() == Some(&id) {
                    self.sm62_resident_application_id = None;
                }
                changed = true;
            }
            return changed;
        }
        // Only the explicit Macropad capability grants preset provisioning.
        if !self.geometry.is_some_and(|g| g.presets()) { return false; }
        let mut changed = false;
        const CATALOG_REVISION: u8 = 6;
        if !self.builtin_presets_provisioned
            || self.builtin_presets_catalog_revision < CATALOG_REVISION
        {
            let initial_provision = !self.builtin_presets_provisioned;
            let default_layers = self
                .layouts
                .get(DEFAULT_APPLICATION_LAYOUT_ID)
                .map(|layout| layout.layers.clone())
                .unwrap_or_else(default_layer_keycodes);
            let default_names = self
                .layouts
                .get(DEFAULT_APPLICATION_LAYOUT_ID)
                .map(|layout| layout.layer_names.clone())
                .unwrap_or_else(default_layer_names);
            // Retire only the untouched, automatically provisioned Writer
            // profile. A customized Writer layout belongs to the user.
            if let Some(writer_id) = self
                .layouts
                .values()
                .find(|layout| {
                    layout.name == "LibreOffice Writer"
                        && executables_match(&layout.executable, "libreoffice-writer")
                        && legacy_writer_is_stock(layout, &default_layers, &default_names)
                })
                .map(|layout| layout.id.clone())
            {
                self.remove(&writer_id);
                self.pending_builtin_auto_bind.remove(&writer_id);
            }
            let platform = if cfg!(target_os = "macos") {
                ShortcutPlatform::MacOs
            } else {
                ShortcutPlatform::WindowsLinux
            };
            for preset in all_application_layout_presets_for(platform)
                .into_iter()
                .filter(|preset| retired_builtin_preset(preset.id))
            {
                let ids = self
                    .layouts
                    .values()
                    .filter(|layout| {
                        retired_preset_is_stock(layout, &preset, &default_layers, &default_names)
                    })
                    .map(|layout| layout.id.clone())
                    .collect::<Vec<_>>();
                for id in ids {
                    self.remove(&id);
                }
            }
            let editor = self.editor_layout_id.clone();
            let active = self.active_layout_id.clone();
            for preset in builtin_application_layout_presets() {
                // Existing built-ins may gain untouched layers, but deleted
                // profiles are not silently recreated. Only genuinely new
                // presets are provisioned by this catalog revision.
                if !initial_provision {
                    if let Some(layout) = self.layouts.values_mut().find(|layout| {
                        layout.name == preset.name
                            && executables_match(&layout.executable, preset.executable)
                    }) {
                        if default_layers.first().is_some_and(|l| l.len() == 62) { continue; }
                        // Firmware seeding fills the three reserved layer
                        // controls and untouched layers with the current QMK
                        // keymap. Compare those slots against Default, not
                        // against the all-UNSET serialization seed.
                        let first_is_stock =
                            preset_layer_is_stock(layout, 0, &preset.layers[0], &default_layers);
                        let configured_layers_are_stock = preset
                            .layers
                            .iter()
                            .enumerate()
                            .skip(1)
                            .all(|(index, layer)| {
                                preset_layer_is_stock(layout, index, layer, &default_layers)
                                    || (layout.layers[index] == default_layers[index]
                                        && layout.layer_names[index] == default_names[index]
                                        && layout.encoder_stacks[index].is_empty())
                            });
                        if first_is_stock && configured_layers_are_stock {
                            let mut enriched = false;
                            for (index, layer) in preset.layers.iter().enumerate().skip(1) {
                                if layout.layers[index] == default_layers[index]
                                    && layout.layer_names[index] == default_names[index]
                                {
                                    layout.layers[index] = layer.keycodes.to_vec();
                                    layout.layer_names[index] = layer.name.to_owned();
                                    enriched = true;
                                }
                            }
                            if enriched {
                                layout.bump_revision();
                            }
                        }
                        continue;
                    }
                    let is_new = matches!(
                        preset.id,
                        "google_chrome"
                            | "adobe_premiere_pro"
                            | "adobe_illustrator"
                            | "visual_studio"
                            | "intellij_idea"
                            | "pycharm"
                            | "discord"
                    );
                    if !is_new
                        && !(preset.id == "adobe_photoshop"
                            && self.builtin_presets_catalog_revision < 2)
                    {
                        continue;
                    }
                }
                let application = DetectedApplication {
                    executable: preset.executable.to_owned(),
                    identities: preset
                        .identities
                        .iter()
                        .map(|value| (*value).to_owned())
                        .collect(),
                    display_name: preset.name.to_owned(),
                    window_title: String::new(),
                };
                let already_linked = self.layouts.values().any(|layout| {
                    layout.id != DEFAULT_APPLICATION_LAYOUT_ID
                        && (executables_match(&layout.executable, &application.executable)
                            || application_identities_match(
                                std::iter::once(layout.executable.as_str()).chain(
                                    layout.application_identities.iter().map(String::as_str),
                                ),
                                std::iter::once(application.executable.as_str())
                                    .chain(application.identities.iter().map(String::as_str)),
                            ))
                });
                if already_linked {
                    continue;
                }
                let id = self.create_from_preset(&preset);
                if let Some(layout) = self.layouts.get_mut(&id) {
                    layout.automatic_switching =
                        installed.is_some_and(|found| found.contains(preset.id));
                }
                if !installed.is_some_and(|found| found.contains(preset.id)) {
                    self.pending_builtin_auto_bind
                        .insert(id, preset.id.to_owned());
                }
            }
            self.editor_layout_id = if self.layouts.contains_key(&editor) {
                editor
            } else {
                default_layout_id()
            };
            self.active_layout_id = if self.layouts.contains_key(&active) {
                active
            } else {
                default_layout_id()
            };
            self.builtin_presets_provisioned = true;
            self.builtin_presets_catalog_revision = CATALOG_REVISION;
            changed = true;
        }
        if let Some(installed) = installed {
            let pending = std::mem::take(&mut self.pending_builtin_auto_bind);
            for (id, preset_id) in pending {
                if !installed.contains(&preset_id) {
                    self.pending_builtin_auto_bind.insert(id, preset_id);
                    continue;
                }
                if let Some(layout) = self.layouts.get_mut(&id) {
                    if !layout.automatic_switching {
                        layout.automatic_switching = true;
                        layout.bump_derived_revision();
                    }
                }
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn create_from_preset(&mut self, preset: &ApplicationLayoutPreset) -> String {
        if !self.geometry.is_some_and(|g| g.valid() && g.presets()) { return self.create_for_application(&DetectedApplication {
            executable: preset.executable.into(), identities: preset.identities.iter().map(|s| (*s).into()).collect(),
            display_name: preset.name.into(), window_title: String::new(),
        }); }
        let name = (1..)
            .map(|suffix| {
                if suffix == 1 {
                    preset.name.to_owned()
                } else {
                    format!("{} ({suffix})", preset.name)
                }
            })
            .find(|name| !self.layout_name_exists(name, None))
            .unwrap_or_else(|| preset.name.to_owned());
        let application = DetectedApplication {
            executable: preset.executable.to_owned(),
            identities: preset
                .identities
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            display_name: preset.name.to_owned(),
            window_title: String::new(),
        };
        let id = self.create_for_application_named(&application, Some(&name), "");
        if let Some(layout) = self.layouts.get_mut(&id) {
            layout.apply_preset(preset);
        }
        id
    }

    pub(crate) fn layout_name_exists(&self, name: &str, excluding_id: Option<&str>) -> bool {
        let name = name.trim();
        !name.is_empty()
            && self.layouts.values().any(|layout| {
                Some(layout.id.as_str()) != excluding_id
                    && layout.name.trim().eq_ignore_ascii_case(name)
            })
    }

    pub(crate) fn rename_layout(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if id == DEFAULT_APPLICATION_LAYOUT_ID
            || name.is_empty()
            || self.layout_name_exists(name, Some(id))
        {
            return false;
        }
        let Some(layout) = self.layouts.get_mut(id) else {
            return false;
        };
        if layout.name == name {
            return false;
        }
        layout.name = name.to_owned();
        layout.bump_revision();
        true
    }

    pub(crate) fn set_layout_category(
        &mut self,
        id: &str,
        category: ApplicationLayoutCategory,
    ) -> bool {
        if id == DEFAULT_APPLICATION_LAYOUT_ID || !self.category_exists(category.id()) {
            return false;
        }
        let Some(layout) = self.layouts.get_mut(id) else {
            return false;
        };
        if layout.category == Some(category) && layout.custom_category_id.is_none() {
            return false;
        }
        layout.category = Some(category);
        layout.custom_category_id = None;
        layout.bump_revision();
        true
    }

    pub(crate) fn application_rule_exists(
        &self,
        application: &DetectedApplication,
        title_contains: &str,
        excluding_id: Option<&str>,
    ) -> bool {
        let title_contains = title_contains.trim();
        self.selectable_layouts().any(|layout| {
            layout.id != DEFAULT_APPLICATION_LAYOUT_ID
                && Some(layout.id.as_str()) != excluding_id
                && layout
                    .title_contains
                    .trim()
                    .eq_ignore_ascii_case(title_contains)
                && application_identities_match(
                    std::iter::once(layout.executable.as_str())
                        .chain(layout.application_identities.iter().map(String::as_str)),
                    std::iter::once(application.executable.as_str())
                        .chain(application.identities.iter().map(String::as_str)),
                )
        })
    }

    pub(crate) fn update_application_rule(
        &mut self,
        id: &str,
        application: &DetectedApplication,
        name: &str,
        title_contains: &str,
    ) -> bool {
        if id == DEFAULT_APPLICATION_LAYOUT_ID {
            return false;
        }
        let Some(layout) = self.layouts.get_mut(id) else {
            return false;
        };
        let identities = normalized_identity_values(
            std::iter::once(application.executable.as_str())
                .chain(application.identities.iter().map(String::as_str)),
        );
        let name = name.trim();
        let name = if name.is_empty() {
            application.name()
        } else {
            name
        };
        let name = if name.is_empty() { "Application" } else { name };
        let executable = application.executable.trim();
        let title_contains = title_contains.trim();
        let rule_changed = layout.executable != executable
            || layout.application_identities != identities
            || layout.title_contains != title_contains;
        if layout.name == name && !rule_changed {
            return false;
        }
        layout.name = name.to_owned();
        layout.executable = executable.to_owned();
        layout.application_identities = identities;
        layout.title_contains = title_contains.to_owned();
        layout.bump_revision();
        if rule_changed {
            self.pending_builtin_auto_bind.remove(id);
        }
        self.assign_sm62_slot(id);
        true
    }

    pub(crate) fn remove(&mut self, id: &str) -> bool {
        if id == DEFAULT_APPLICATION_LAYOUT_ID || !self.layouts.contains_key(id) {
            return false;
        }
        let layout=self.layouts.remove(id).unwrap();
        if let Some(slot)=self.resident_slots.remove(id) {self.resident_deleted.insert(id.into(),(slot,layout));}
        if self.editor_layout_id == id {
            self.editor_layout_id = default_layout_id();
        }
        if self.active_layout_id == id {
            self.active_layout_id = default_layout_id();
        }
        self.pending_builtin_auto_bind.remove(id);
        if self.sm62_resident_application_id.as_deref() == Some(id) {
            self.sm62_resident_application_id = None;
        }
        if self.sm62_resident_firefox_id.as_deref() == Some(id) {
            self.sm62_resident_firefox_id = None;
        }
        true
    }

    pub(crate) fn resolve(&self, application: Option<&DetectedApplication>) -> String {
        self.resolve_authorized(application, None)
    }

    pub(crate) fn resolve_authorized(
        &self,
        application: Option<&DetectedApplication>,
        allowed: Option<&BTreeSet<String>>,
    ) -> String {
        let permitted = |id: &str| allowed.is_none_or(|ids| ids.contains(id));
        if !self.automatic_switching_enabled {
            return if self.layouts.contains_key(&self.active_layout_id) && permitted(&self.active_layout_id) {
                self.active_layout_id.clone()
            } else {
                default_layout_id()
            };
        }
        let active_or_default = || {
            if self.layouts.contains_key(&self.active_layout_id) && permitted(&self.active_layout_id) {
                self.active_layout_id.clone()
            } else {
                default_layout_id()
            }
        };
        let matched = application.and_then(|application| {
            self.selectable_layouts()
                .filter(|layout| permitted(&layout.id))
                .filter(|layout| layout.matches(application))
                .max_by(|left, right| {
                    let rank = |layout: &&ApplicationLayout| {
                        (
                            !layout.title_contains.trim().is_empty(),
                            layout.title_contains.len(),
                            application_identity_match_score(
                                std::iter::once(layout.executable.as_str()).chain(
                                    layout.application_identities.iter().map(String::as_str),
                                ),
                                std::iter::once(application.executable.as_str())
                                    .chain(application.identities.iter().map(String::as_str)),
                            ),
                        )
                    };
                    rank(&left)
                        .cmp(&rank(&right))
                        // Stable fallback for legacy configurations that already contain
                        // ambiguous duplicate rules. Lower ids win deterministically.
                        .then_with(|| right.id.cmp(&left.id))
                })
                .map(|layout| {
                    if layout.automatic_switching {
                        layout.id.clone()
                    } else {
                        active_or_default()
                    }
                })
        });
        matched.unwrap_or_else(|| {
            if self.automatically_return_to_default {
                default_layout_id()
            } else {
                active_or_default()
            }
        })
    }

    /// Enrich layouts created by older builds with identities from the
    /// current launcher/window catalog. Upgrades then work without forcing
    /// users to delete and re-add every application.
    pub(crate) fn enrich_application_identities(
        &mut self,
        applications: &[DetectedApplication],
    ) -> bool {
        let mut changed = false;
        for layout in self.layouts.values_mut().filter(|layout| {
            layout.id != DEFAULT_APPLICATION_LAYOUT_ID && !layout.executable.trim().is_empty()
        }) {
            let Some(application) = applications.iter().max_by_key(|application| {
                application_identity_match_score(
                    std::iter::once(layout.executable.as_str())
                        .chain(layout.application_identities.iter().map(String::as_str)),
                    std::iter::once(application.executable.as_str())
                        .chain(application.identities.iter().map(String::as_str)),
                )
            }) else {
                continue;
            };
            if !application_identities_match(
                std::iter::once(layout.executable.as_str())
                    .chain(layout.application_identities.iter().map(String::as_str)),
                std::iter::once(application.executable.as_str())
                    .chain(application.identities.iter().map(String::as_str)),
            ) {
                continue;
            }
            let identities = normalized_identity_values(
                std::iter::once(layout.executable.as_str())
                    .chain(layout.application_identities.iter().map(String::as_str))
                    .chain(std::iter::once(application.executable.as_str()))
                    .chain(application.identities.iter().map(String::as_str)),
            );
            if layout.application_identities != identities {
                layout.application_identities = identities;
                layout.bump_derived_revision();
                changed = true;
            }
        }
        changed
    }

    fn unique_id(&mut self, executable: &str) -> String {
        let base = executable
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .trim_matches('_')
            .to_owned();
        let base = if base.is_empty() {
            "application"
        } else {
            &base
        };
        loop {
            let suffix = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            let candidate = format!("{base}_{suffix}");
            if !self.layouts.contains_key(&candidate) {
                return candidate;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ApplicationLayoutSnapshot {
    pub(crate) geometry: ApplicationLayoutGeometry,
    pub(crate) native_layers: Vec<Vec<crate::keyboard::KeyBinding>>,
    pub(crate) resident_slot: Option<u8>,
    pub(crate) device_identity: Option<[u8; 20]>,
    pub(crate) device_baseline_crc: Option<[u8;4]>,
    pub(crate) device_raw: Option<Vec<u8>>,
    // Semantic routing identity, not the editable name/revision or rendered content.
    pub(crate) profile_id: Option<String>,
    pub(crate) active: bool,
    pub(crate) revision: u32,
    pub(crate) name: String,
    pub(crate) layer_names: [String; APPLICATION_LAYOUT_LAYER_COUNT],
    pub(crate) layers: [Vec<u16>; APPLICATION_LAYOUT_LAYER_COUNT],
    pub(crate) visuals: [Vec<u8>; APPLICATION_LAYOUT_LAYER_COUNT],
    pub(crate) encoder_stacks: [Vec<EncoderStackAction>; APPLICATION_LAYOUT_LAYER_COUNT],
}

impl ApplicationLayoutSnapshot {
    pub(crate) fn from_layout(layout: &ApplicationLayout) -> Self {
        let preset = builtin_application_layout_presets()
            .into_iter()
            .find(|preset| {
                !layout.executable.trim().is_empty()
                    && executables_match(&layout.executable, preset.executable)
            });
        let visuals = std::array::from_fn(|layer| {
            (0..layout.layers.first().map_or(APPLICATION_LAYOUT_CONTROL_COUNT, Vec::len)).map(|control| {
                let Some(preset) = &preset else { return 0 };
                let Some(preset_layer) = preset.layers.get(layer) else {
                    return 0;
                };
                let Some(configured) = layout.layers.get(layer) else {
                    return 0;
                };
                let Some(&keycode) = preset_layer.keycodes.get(control) else { return 0 };
                if keycode == 0 || configured.get(control) != Some(&keycode) {
                    return 0;
                }
                crate::action_icons::preset_visual(preset.id, layer, control)
            }).collect()
        });
        Self {
            profile_id: Some(layout.id.clone()),
            native_layers: layout.native_layers.clone(),
            geometry: ApplicationLayoutGeometry::legacy(if layout.layers.first().is_some_and(|l| l.len() == 62) { 8 } else { 7 }).unwrap(),
            resident_slot: None,
            device_identity: None,
            device_baseline_crc: None,
            device_raw: None,
            active: true,
            revision: layout.revision,
            visuals,
            name: layout.name.trim().to_owned(),
            layer_names: std::array::from_fn(|layer| {
                layout
                    .layer_names
                    .get(layer)
                    .cloned()
                    .unwrap_or_else(|| format!("Layer {layer}"))
            }),
            encoder_stacks: std::array::from_fn(|layer| {
                layout
                    .encoder_stacks
                    .get(layer)
                    .cloned()
                    .unwrap_or_default()
            }),
            layers: std::array::from_fn(|layer| {
                layout
                    .layers
                    .get(layer)
                    .cloned()
                    .unwrap_or_else(|| default_keycodes().to_vec())
            }),
        }
    }

    // Known semantic Default without permission to replay any cached map.
    // Unlike inactive(), this is a foreground routing result, not revocation.
    pub(crate) fn firmware_default() -> Self {
        Self { profile_id: Some(DEFAULT_APPLICATION_LAYOUT_ID.into()), ..Self::inactive() }
    }

    pub(crate) fn inactive() -> Self {
        Self {
            profile_id: None,
            native_layers: Vec::new(),
            geometry: ApplicationLayoutGeometry::legacy(7).unwrap(),
            resident_slot: None,
            device_identity: None,
            device_baseline_crc: None,
            device_raw: None,
            active: false,
            revision: 0,
            name: String::new(),
            layer_names: std::array::from_fn(|_| String::new()),
            layers: std::array::from_fn(|_| default_keycodes().to_vec()),
            visuals: std::array::from_fn(|_| vec![0; APPLICATION_LAYOUT_CONTROL_COUNT]),
            encoder_stacks: std::array::from_fn(|_| Vec::new()),
        }
    }

    pub(crate) fn packets(&self) -> Vec<[u8; 32]> {
        let mut begin = [0u8; 32];
        begin[0] = HID_APPLICATION_LAYOUT_BEGIN;
        begin[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
        begin[2] = u8::from(self.active);
        begin[3..7].copy_from_slice(&self.revision.to_le_bytes());
        let controls = self.layers[0].len();
        let version = self.geometry.version();
        begin[1] = version;
        begin[7] = controls as u8;
        begin[8] = APPLICATION_LAYOUT_LAYER_COUNT as u8;
        let name = application_layout_name_bytes(&self.name);
        begin[9] = name.len() as u8;
        begin[10..10 + name.len()].copy_from_slice(name);

        let mut packets = vec![begin];
        for (layer, keycodes) in self.layers.iter().enumerate() {
            for start in (0..controls).step_by(13) {
                let count = (controls - start).min(13);
                let mut packet = [0u8; 32];
                packet[0] = HID_APPLICATION_LAYOUT_KEYCODES;
                packet[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
                packet[2] = layer as u8;
                packet[3] = start as u8;
                packet[4] = count as u8;
                for (index, keycode) in keycodes[start..start + count].iter().enumerate() {
                    let offset = 5 + index * 2;
                    packet[offset..offset + 2].copy_from_slice(&keycode.to_le_bytes());
                }
                packets.push(packet);
            }
        }

        for layer in 0..APPLICATION_LAYOUT_LAYER_COUNT {
            let mut packet = [0u8; 32];
            packet[0] = HID_APPLICATION_LAYOUT_VISUALS;
            packet[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
            packet[2] = layer as u8;
            if version == 7 {
                packet[3] = controls as u8;
                packet[4..4 + controls].copy_from_slice(&self.visuals[layer]);
                packets.push(packet);
            } else {
                for start in (0..controls).step_by(27) {
                    let count = (controls - start).min(27);
                    packet[3] = start as u8;
                    packet[4] = count as u8;
                    packet[5..].fill(0);
                    packet[5..5 + count].copy_from_slice(&self.visuals[layer][start..start + count]);
                    packets.push(packet);
                }
            }
        }

        for (layer, actions) in self.encoder_stacks.iter().enumerate() {
            let count = if (2..=APPLICATION_LAYOUT_STACK_SLOTS).contains(&actions.len()) {
                actions.len()
            } else {
                0
            };
            for slot in 0..APPLICATION_LAYOUT_STACK_SLOTS {
                let mut packet = [0u8; 32];
                packet[0] = HID_APPLICATION_LAYOUT_ENCODER_STACK;
                packet[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
                packet[2] = layer as u8;
                packet[3] = slot as u8;
                packet[4] = count as u8;
                if slot < count {
                    let action = &actions[slot];
                    let name = application_layout_stack_name_bytes(&action.name);
                    packet[5] = name.len() as u8;
                    packet[6..8].copy_from_slice(&action.counter_clockwise.to_le_bytes());
                    packet[8..10].copy_from_slice(&action.clockwise.to_le_bytes());
                    packet[10..10 + name.len()].copy_from_slice(name);
                }
                packets.push(packet);
            }
        }

        for (layer, layer_name) in self.layer_names.iter().enumerate() {
            let mut packet = [0u8; 32];
            let encoded = application_layout_name_bytes(layer_name);
            packet[0] = HID_APPLICATION_LAYOUT_LAYER_NAME;
            packet[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
            packet[2] = layer as u8;
            packet[3] = encoded.len() as u8;
            packet[4..4 + encoded.len()].copy_from_slice(encoded);
            packets.push(packet);
        }

        let mut commit = [0u8; 32];
        commit[0] = HID_APPLICATION_LAYOUT_COMMIT;
        commit[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
        commit[2] = u8::from(self.active);
        commit[3..7].copy_from_slice(&self.revision.to_le_bytes());
        commit[7..9].copy_from_slice(
            &crc16_snapshot(
                &self.layers,
                &self.visuals,
                &self.encoder_stacks,
                name,
                &self.layer_names,
            )
            .to_le_bytes(),
        );
        packets.push(commit);
        for packet in &mut packets { packet[1] = version; }
        packets
    }

    pub(crate) fn deactivate_packet() -> [u8; 32] {
        let mut packet = [0u8; 32];
        packet[0] = HID_APPLICATION_LAYOUT_DEACTIVATE;
        packet[1] = APPLICATION_LAYOUT_PROTOCOL_VERSION;
        packet
    }

    pub(crate) fn keepalive_packet(&self) -> [u8; 32] {
        let mut packet = [0u8; 32];
        packet[0] = HID_APPLICATION_LAYOUT_KEEPALIVE;
        packet[1] = self.geometry.version();
        packet[2] = u8::from(self.active);
        packet[3..7].copy_from_slice(&self.revision.to_le_bytes());
        packet
    }
}

fn application_layout_stack_name_bytes(name: &str) -> &[u8] {
    let mut end = name.len().min(APPLICATION_LAYOUT_STACK_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name.as_bytes()[..end]
}

pub(crate) fn application_layout_name_bytes(name: &str) -> &[u8] {
    let mut end = name.len().min(APPLICATION_LAYOUT_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name.as_bytes()[..end]
}

fn is_entropy_executable(value: &str) -> bool {
    matches!(
        normalize_executable(value).as_str(),
        "entropy" | "entropyeh" | "comergohavenentropy"
    )
}

pub(crate) fn normalize_executable(value: &str) -> String {
    let value = value.trim().replace('\\', "/");
    let file = value
        .rsplit('/')
        .next()
        .unwrap_or(&value)
        .to_ascii_lowercase();
    let normalized = file
        .strip_suffix(".exe")
        .unwrap_or(&file)
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>();
    normalized
}

pub(crate) fn executables_match(left: &str, right: &str) -> bool {
    application_identities_match([left], [right])
}

pub(crate) fn application_identities_match<'a>(
    left: impl IntoIterator<Item = &'a str>,
    right: impl IntoIterator<Item = &'a str>,
) -> bool {
    application_identity_match_score(left, right) > 0
}

pub(crate) fn application_identity_match_score<'a>(
    left: impl IntoIterator<Item = &'a str>,
    right: impl IntoIterator<Item = &'a str>,
) -> usize {
    let left = left.into_iter().collect::<Vec<_>>();
    let right = right.into_iter().collect::<Vec<_>>();
    let left_bundle_ids = authoritative_bundle_ids(left.iter().copied());
    let right_bundle_ids = authoritative_bundle_ids(right.iter().copied());

    // NSWorkspace gives us a stable bundle identifier. When both records have
    // one, paths, localized names and helper-process aliases must never make
    // two different applications equal (for example Finder and another
    // process containing the word `finder`). Fall back to aliases only when a
    // stable identifier is absent on at least one side.
    if !left_bundle_ids.is_empty() && !right_bundle_ids.is_empty() {
        return left_bundle_ids
            .iter()
            .filter(|bundle_id| right_bundle_ids.contains(bundle_id))
            .map(String::len)
            .max()
            .unwrap_or(0);
    }

    let left = normalized_identity_values(left);
    let right = normalized_identity_values(right);
    left.iter()
        .filter(|identity| right.contains(identity))
        .map(String::len)
        .max()
        .unwrap_or(0)
}

fn authoritative_bundle_ids<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut bundle_ids = values
        .into_iter()
        .filter_map(|value| {
            let value = value.trim();
            if value.is_empty()
                || value
                    .chars()
                    .any(|character| matches!(character, '/' | '\\' | ' '))
                || value.ends_with(".exe")
            {
                return None;
            }
            let parts = value.split('.').collect::<Vec<_>>();
            if parts.len() < 3
                || !matches!(
                    parts[0].to_ascii_lowercase().as_str(),
                    "com" | "org" | "net" | "io" | "app" | "ru"
                )
                || parts.iter().any(|part| {
                    part.is_empty()
                        || !part
                            .chars()
                            .all(|character| character.is_ascii_alphanumeric() || character == '-')
                })
            {
                return None;
            }
            Some(value.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    bundle_ids.sort();
    bundle_ids.dedup();
    bundle_ids
}

pub(crate) fn normalized_identity_values<'a>(
    values: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut identities = values
        .into_iter()
        .flat_map(application_identity_aliases)
        .collect::<Vec<_>>();
    identities.sort();
    identities.dedup();
    identities
}

fn application_identity_aliases(value: &str) -> Vec<String> {
    let value = value.trim().replace('\\', "/");
    let file = value.rsplit('/').next().unwrap_or(&value);
    let file = file
        .strip_suffix(".desktop")
        .or_else(|| file.strip_suffix(".exe"))
        .unwrap_or(file);
    let parts = file
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    if parts.is_empty() {
        return Vec::new();
    }

    let mut aliases = vec![parts.concat()];
    let mut semantic = parts.as_slice();
    if semantic
        .first()
        .is_some_and(|part| matches!(part.as_str(), "com" | "org" | "net" | "io" | "app"))
    {
        semantic = &semantic[1..];
        if !semantic.is_empty() {
            aliases.push(semantic.concat());
        }
    }
    while semantic.last().is_some_and(|part| {
        matches!(
            part.as_str(),
            "desktop"
                | "application"
                | "app"
                | "launcher"
                | "server"
                | "client"
                | "bin"
                | "binary"
                | "wrapper"
                | "process"
        )
    }) {
        semantic = &semantic[..semantic.len() - 1];
        if !semantic.is_empty() {
            aliases.push(semantic.concat());
        }
    }
    if semantic.len() >= 2
        && semantic[semantic.len() - 2] == "url"
        && semantic[semantic.len() - 1] == "handler"
    {
        let base = &semantic[..semantic.len() - 2];
        if !base.is_empty() {
            aliases.push(base.concat());
            semantic = base;
        }
    }
    if semantic.len() > 1
        && semantic.last().is_some_and(|part| {
            !matches!(
                part.as_str(),
                "handler"
                    | "helper"
                    | "desktop"
                    | "application"
                    | "app"
                    | "launcher"
                    | "mac"
                    | "macos"
                    | "windows"
                    | "linux"
            )
        })
    {
        aliases.push(semantic.last().cloned().unwrap_or_default());
    }
    // Older builds could persist launcher/runtime implementation names as
    // identities. Values such as `desktop`, `electron`, or `snap` are shared
    // by unrelated applications and turn one rule (notably Telegram) into a
    // catch-all. Filter them both for new records and while normalizing old
    // settings so a poisoned profile repairs itself on the next load.
    aliases.retain(|alias| alias.len() >= 2 && !generic_application_identity(alias));
    aliases.sort();
    aliases.dedup();
    aliases
}

fn generic_application_identity(value: &str) -> bool {
    matches!(
        value,
        "app"
            | "application"
            | "bin"
            | "binary"
            | "chromium"
            | "client"
            | "desktop"
            | "electron"
            | "flatpak"
            | "handler"
            | "helper"
            | "launcher"
            | "linux"
            | "mac"
            | "macos"
            | "process"
            | "server"
            | "snap"
            | "wayland"
            | "windows"
            | "wrapper"
            | "x11"
    )
}

pub(crate) fn builtin_application_layout_presets() -> Vec<ApplicationLayoutPreset> {
    let platform = if cfg!(target_os = "macos") {
        ShortcutPlatform::MacOs
    } else {
        ShortcutPlatform::WindowsLinux
    };
    builtin_application_layout_presets_for(platform)
}

fn builtin_application_layout_presets_for(
    platform: ShortcutPlatform,
) -> Vec<ApplicationLayoutPreset> {
    all_application_layout_presets_for(platform)
        .into_iter()
        .filter(|preset| !retired_builtin_preset(preset.id))
        .collect()
}

fn retired_builtin_preset(id: &str) -> bool {
    matches!(
        id,
        "vlc" | "capcut" | "krita" | "davinci_resolve" | "streamlabs_desktop"
    )
}

fn all_application_layout_presets_for(platform: ShortcutPlatform) -> Vec<ApplicationLayoutPreset> {
    let primary = match platform {
        ShortcutPlatform::MacOs => MOD_GUI,
        ShortcutPlatform::WindowsLinux => MOD_CTRL,
    };
    let browser_back = match platform {
        ShortcutPlatform::MacOs => chord(primary, 0x002F),
        ShortcutPlatform::WindowsLinux => chord(MOD_ALT, 0x0050),
    };
    let browser_forward = match platform {
        ShortcutPlatform::MacOs => chord(primary, 0x0030),
        ShortcutPlatform::WindowsLinux => chord(MOD_ALT, 0x004F),
    };

    let mut presets = vec![
        preset(
            "obs_studio",
            "OBS Studio",
            "obs",
            &["obs64.exe", "obs32.exe", "com.obsproject.Studio"],
            "Safe source transform, layout and undo controls; streaming and recording are intentionally omitted.",
            "Безопасное управление трансформацией источников и отменой; запуск трансляции и записи намеренно исключён.",
            "Sources",
            [
                chord(primary, 0x001D),
                chord(primary | MOD_SHIFT, 0x001D),
                chord(primary, 0x0009),
                chord(primary, 0x0007),
                chord(primary, 0x0015),
                chord(primary, 0x0008),
                0x0050,
                0x0052,
                0x004F,
            ],
            chord(primary, 0x0008),
            0x0051,
            0x0052,
        ),
        preset(
            "visual_studio_code",
            "Visual Studio Code",
            "code",
            &["Code.exe", "Visual Studio Code", "com.microsoft.VSCode"],
            "Navigation, command palette, panels, rename, comments and debugging.",
            "Навигация, палитра команд, панели, переименование, комментарии и отладка.",
            "Coding",
            [
                chord(primary, 0x0013),
                chord(primary | MOD_SHIFT, 0x0013),
                chord(MOD_CTRL, 0x0035),
                chord(primary, 0x0005),
                chord(primary, 0x000D),
                chord(primary, 0x0038),
                0x003E,
                chord(MOD_SHIFT, 0x003E),
                0x003B,
            ],
            chord(primary | MOD_SHIFT, 0x0013),
            chord(MOD_CTRL | MOD_SHIFT, 0x002B),
            chord(MOD_CTRL, 0x002B),
        ),
        preset(
            "blender",
            "Blender",
            "blender",
            &["blender.exe", "org.blender.Blender"],
            "Core transform, mode, add, search, shading and undo controls.",
            "Основные команды трансформации, режима, добавления, поиска, отображения и отмены.",
            "Modeling",
            [
                0x000A,
                0x0015,
                0x0016,
                0x002B,
                chord(MOD_SHIFT, 0x0004),
                0x003C,
                0x001D,
                chord(primary, 0x001D),
                chord(primary | MOD_SHIFT, 0x001D),
            ],
            0x004A,
            0x0056,
            0x0057,
        ),
        preset(
            "davinci_resolve",
            "DaVinci Resolve",
            "resolve",
            &["Resolve.exe", "DaVinci Resolve", "com.blackmagic-design.DaVinciResolve"],
            "Stable edit-page transport, mark, selection, blade and undo controls.",
            "Стабильные команды монтажа: транспорт, метки, выбор, лезвие и отмена.",
            "Editing",
            [
                0x000D,
                0x000E,
                0x000F,
                0x000C,
                0x0012,
                0x0004,
                0x0005,
                0x002C,
                chord(primary, 0x001D),
            ],
            0x002C,
            0x0050,
            0x004F,
        ),
        preset(
            "figma",
            "Figma",
            "figma",
            &["Figma.exe", "com.figma.Desktop", "figma-linux"],
            "Tool selection, zoom-to-fit, zoom-to-selection, quick actions and undo.",
            "Инструменты, масштаб по экрану и выделению, быстрые действия и отмена.",
            "Design",
            [
                0x0019,
                0x0009,
                0x0015,
                0x0013,
                0x0017,
                chord(MOD_SHIFT, 0x001E),
                chord(MOD_SHIFT, 0x001F),
                chord(primary, 0x0038),
                chord(primary, 0x001D),
            ],
            chord(primary, 0x0038),
            chord(primary, 0x002D),
            chord(primary | MOD_SHIFT, 0x002E),
        ),
        preset(
            "krita",
            "Krita",
            "krita",
            &["krita.exe", "org.kde.krita"],
            "Painting, canvas view, save, undo/redo and encoder zoom.",
            "Рисование, управление холстом, сохранение, отмена/повтор и масштаб на энкодере.",
            "Painting",
            [
                0x0005,
                0x0008,
                0x0010,
                0x002B,
                0x0022,
                0x0019,
                chord(primary, 0x001D),
                chord(primary | MOD_SHIFT, 0x001D),
                chord(primary, 0x0016),
            ],
            0x0005,
            0x002D,
            chord(MOD_SHIFT, 0x002E),
        ),
        preset(
            "audacity",
            "Audacity",
            "audacity",
            &["Audacity.exe", "org.audacityteam.Audacity"],
            "Safe playback, navigation, looping, undo/redo and zoom; record is intentionally omitted.",
            "Безопасное воспроизведение, навигация, цикл, отмена и масштаб; запись намеренно исключена.",
            "Audio",
            [
                0x002C,
                0x0013,
                0x000D,
                0x000E,
                0x000F,
                0x004A,
                0x004D,
                chord(primary, 0x001D),
                chord(primary, 0x001C),
            ],
            chord(primary, 0x0009),
            chord(primary, 0x0020),
            chord(primary, 0x001E),
        ),
        preset(
            "vlc",
            "VLC media player",
            "vlc",
            &["vlc.exe", "org.videolan.VLC"],
            "Playback, fullscreen, mute, navigation, timing and speed controls.",
            "Воспроизведение, полный экран, звук, навигация, время и скорость.",
            "Playback",
            [
                0x002C,
                0x0009,
                0x0010,
                0x0016,
                0x0011,
                0x0013,
                0x0017,
                0x002F,
                0x0030,
            ],
            0x00A8,
            0x00AA,
            0x00A9,
        ),
        preset(
            "firefox",
            "Mozilla Firefox",
            "firefox",
            &["firefox.exe", "org.mozilla.firefox", "Firefox"],
            "Address/search, tabs, history, restore-tab and fullscreen without close/reload actions.",
            "Адрес и поиск, вкладки, история, восстановление вкладки и полный экран без закрытия и перезагрузки.",
            "Browsing",
            [
                chord(primary, 0x000F),
                chord(primary, 0x0017),
                chord(primary, 0x0009),
                browser_back,
                browser_forward,
                chord(primary | MOD_SHIFT, 0x0017),
                0x0044,
                chord(MOD_CTRL | MOD_SHIFT, 0x002B),
                chord(MOD_CTRL, 0x002B),
            ],
            chord(primary, 0x000F),
            0x004E,
            0x004B,
        ),
        preset(
            "adobe_photoshop",
            "Adobe Photoshop",
            "Photoshop",
            &["Photoshop.exe", "com.adobe.Photoshop", "Adobe Photoshop"],
            "Retouching tools, transform, brush size and common editing shortcuts.",
            "Ретушь: инструменты, трансформация, размер кисти и основные команды редактирования.",
            "Tools",
            [
                0x0019, // V: Move
                0x0005, // B: Brush
                0x0008, // E: Eraser
                0x0006, // C: Crop
                0x000F, // L: Lasso
                0x0010, // M: Marquee
                0x000C, // I: Eyedropper
                0x000D, // J: Healing
                0x0017, // T: Type
            ],
            chord(primary, 0x0017), // Free Transform
            0x002F, // Smaller brush
            0x0030, // Larger brush
        ),
    ];

    // Keep the established first two layers. The lower hardware row remains
    // available for layer switching on every preset layer.
    for preset in &mut presets {
        let layer = match preset.id {
            "obs_studio" => preset_layer(
                "Source order",
                [
                    chord(primary, 0x0006), // Copy source
                    chord(primary, 0x0019), // Paste source
                    chord(primary, 0x0052), // Raise source
                    chord(primary, 0x0051), // Lower source
                    chord(primary, 0x004A), // To top
                    chord(primary, 0x004D), // To bottom
                    chord(primary, 0x0016), // Stretch to screen
                    0x0051,                 // Nudge down
                    chord(primary, 0x0007), // Center to screen
                ],
                chord(primary, 0x0016),
                chord(primary, 0x0051),
                chord(primary, 0x0052),
            ),
            "visual_studio_code" => preset_layer(
                "Search",
                [
                    chord(primary, 0x0009),             // Find
                    chord(primary, 0x000B),             // Replace
                    chord(primary | MOD_SHIFT, 0x0009), // Find in files
                    chord(primary | MOD_SHIFT, 0x000B), // Replace in files
                    chord(primary, 0x000A),             // Go to line
                    chord(primary | MOD_SHIFT, 0x000A), // Source control
                    chord(primary, 0x0007),             // Add next occurrence
                    chord(MOD_ALT, 0x0052),             // Move line up
                    chord(MOD_ALT, 0x0051),             // Move line down
                ],
                chord(primary, 0x0009),
                chord(MOD_SHIFT, 0x003C),
                0x003C,
            ),
            "blender" => preset_layer(
                "Selection",
                [
                    0x0004,                   // Select all
                    chord(MOD_ALT, 0x0004),   // Select none
                    chord(MOD_CTRL, 0x000C),  // Invert selection
                    0x000B,                   // Hide selected
                    chord(MOD_SHIFT, 0x000B), // Hide unselected
                    chord(MOD_ALT, 0x000B),   // Reveal hidden
                    0x0017,                   // Toolbar
                    0x0011,                   // Sidebar
                    0x003B,                   // Rename (F2)
                ],
                0x0063,
                chord(MOD_CTRL, 0x004E),
                chord(MOD_CTRL, 0x004B),
            ),
            "davinci_resolve" => preset_layer(
                "Project",
                [
                    chord(primary, 0x0016),             // Save
                    chord(primary, 0x0006),             // Copy
                    chord(primary, 0x0019),             // Paste
                    chord(primary, 0x001D),             // Undo
                    chord(primary | MOD_SHIFT, 0x001D), // Redo
                    chord(primary, 0x0004),             // Select all
                    0x004A,                             // Start
                    0x004D,                             // End
                    0x0000,                             // Intentionally unassigned
                ],
                0x002C,
                0x0050,
                0x004F,
            ),
            "figma" => preset_layer(
                "Arrange",
                [
                    0x0012,                 // Ellipse
                    0x000F,                 // Line
                    0x000B,                 // Hand
                    0x000E,                 // Scale
                    chord(primary, 0x0004), // Select all
                    chord(primary, 0x0006), // Copy
                    chord(primary, 0x0019), // Paste
                    chord(primary, 0x0007), // Duplicate
                    chord(primary, 0x000A), // Group
                ],
                chord(primary | MOD_SHIFT, 0x000A),
                chord(primary, 0x002D),
                chord(primary | MOD_SHIFT, 0x002E),
            ),
            "krita" => preset_layer(
                "Files & colors",
                [
                    chord(primary, 0x0011),             // New
                    chord(primary, 0x0012),             // Open
                    chord(primary | MOD_SHIFT, 0x0016), // Save as
                    chord(primary, 0x0006),             // Copy
                    chord(primary, 0x0019),             // Paste
                    chord(primary, 0x0004),             // Select all
                    0x0007,                             // Reset colors
                    0x001B,                             // Swap colors
                    chord(primary, 0x001D),             // Undo
                ],
                chord(primary, 0x0016),
                0x002D,
                chord(MOD_SHIFT, 0x002E),
            ),
            "audacity" => preset_layer(
                "Clip editing",
                [
                    chord(primary, 0x001B),             // Cut
                    chord(primary, 0x0006),             // Copy
                    chord(primary, 0x0019),             // Paste
                    chord(primary, 0x0007),             // Duplicate selection
                    chord(primary, 0x0004),             // Select all
                    chord(primary, 0x0016),             // Save project
                    chord(primary, 0x0011),             // New project
                    chord(primary, 0x0012),             // Open
                    chord(primary | MOD_SHIFT, 0x0008), // Export audio
                ],
                chord(primary | MOD_SHIFT, 0x000C),
                0x004E,
                0x004B,
            ),
            "vlc" => preset_layer(
                "Seeking",
                [
                    chord(MOD_SHIFT, 0x0050), // Short jump back
                    chord(MOD_SHIFT, 0x004F), // Short jump forward
                    chord(MOD_ALT, 0x0050),   // Medium jump back
                    chord(MOD_ALT, 0x004F),   // Medium jump forward
                    chord(MOD_CTRL, 0x0050),  // Long jump back
                    chord(MOD_CTRL, 0x004F),  // Long jump forward
                    0x0008,                   // Next frame
                    0x0019,                   // Cycle subtitle track
                    0x0005,                   // Cycle audio track
                ],
                0x0008,
                chord(MOD_ALT, 0x0050),
                chord(MOD_ALT, 0x004F),
            ),
            "firefox" => preset_layer(
                "Reading",
                [
                    chord(primary, 0x0007),             // Bookmark page
                    chord(primary, 0x000D),             // Downloads
                    chord(primary, 0x000B),             // History
                    chord(primary | MOD_SHIFT, 0x0013), // Private window
                    chord(primary, 0x0016),             // Save page
                    chord(primary, 0x0018),             // View source
                    chord(primary | MOD_SHIFT, 0x0005), // Bookmarks toolbar
                    chord(primary, 0x0027),             // Reset zoom
                    chord(primary | MOD_SHIFT, 0x0012), // Bookmark manager
                ],
                chord(primary, 0x0027),
                chord(primary, 0x002D),
                chord(primary | MOD_SHIFT, 0x002E),
            ),
            "adobe_photoshop" => preset_layer(
                "Editing",
                [
                    chord(primary, 0x001D),             // Undo
                    chord(primary | MOD_SHIFT, 0x001D), // Redo
                    chord(primary, 0x000D),             // Duplicate layer
                    chord(primary, 0x0016),             // Save
                    chord(primary, 0x0007),             // Deselect
                    chord(primary, 0x0004),             // Select all
                    chord(primary, 0x0006),             // Copy
                    chord(primary, 0x0019),             // Paste
                    chord(primary, 0x0027),             // Fit on screen
                ],
                chord(primary, 0x0017),
                chord(primary, 0x002D),
                chord(primary | MOD_SHIFT, 0x002E),
            ),
            _ => unreachable!("all built-in presets have an extra layer"),
        };
        preset.layers.push(layer);
        let additional = match preset.id {
            "visual_studio_code" => Some(preset_layer(
                "Files & terminal",
                [
                    chord(primary, 0x0011),              // New file
                    chord(primary, 0x0012),              // Open file
                    chord(primary, 0x0016),              // Save
                    chord(primary | MOD_SHIFT, 0x0016),  // Save as
                    chord(MOD_CTRL, 0x0035),             // Terminal
                    chord(MOD_CTRL | MOD_SHIFT, 0x0035), // New terminal
                    chord(primary | MOD_SHIFT, 0x0008),  // Explorer
                    chord(primary | MOD_SHIFT, 0x0009),  // Search
                    chord(primary | MOD_SHIFT, 0x001B),  // Extensions
                ],
                chord(primary, 0x0016),
                chord(primary, 0x004B),
                chord(primary, 0x004E),
            )),
            "blender" => Some(preset_layer(
                "Views",
                [
                    0x0059, // Front (numpad 1)
                    0x005B, // Right (numpad 3)
                    0x005F, // Top (numpad 7)
                    0x005D, // Perspective/ortho (numpad 5)
                    0x0062, // Camera (numpad 0)
                    0x0063, // Frame selected (numpad decimal)
                    0x004A, // Frame all (Home)
                    0x003C, // Search (F3)
                    0x0011, // Sidebar
                ],
                0x0063,
                0x005A, // Numpad 2: orbit down
                0x0060, // Numpad 8: orbit up
            )),
            "davinci_resolve" => Some(preset_layer(
                "Timeline",
                [
                    0x0042,                   // Insert edit (F9)
                    0x0043,                   // Overwrite edit (F10)
                    0x0044,                   // Replace edit (F11)
                    0x0045,                   // Place on top (F12)
                    chord(primary, 0x0005),   // Blade at playhead
                    chord(MOD_SHIFT, 0x001D), // Fit timeline
                    chord(primary, 0x0015),   // Retime controls
                    0x004A,                   // Start of timeline
                    0x004D,                   // End of timeline
                ],
                0x002C,
                0x0050,
                0x004F,
            )),
            "figma" => Some(preset_layer(
                "Layers",
                [
                    chord(primary | MOD_SHIFT, 0x000A), // Ungroup
                    chord(primary | MOD_ALT, 0x000E),   // Create component
                    chord(primary | MOD_SHIFT, 0x000E), // Place image
                    chord(primary, 0x002F),             // Send backward
                    chord(primary, 0x0030),             // Bring forward
                    chord(primary | MOD_SHIFT, 0x002F), // Send to back
                    chord(primary | MOD_SHIFT, 0x0030), // Bring to front
                    chord(primary | MOD_SHIFT, 0x0012), // Outline stroke
                    chord(primary, 0x0015),             // Rename layer
                ],
                chord(primary, 0x000A),
                chord(primary, 0x002F),
                chord(primary, 0x0030),
            )),
            "adobe_photoshop" => Some(preset_layer(
                "Layers",
                [
                    chord(primary | MOD_SHIFT, 0x0011), // New layer
                    chord(primary, 0x000D),             // Duplicate layer
                    chord(primary, 0x000A),             // Group layers
                    chord(primary, 0x0008),             // Merge layers
                    chord(primary | MOD_SHIFT, 0x0008), // Merge visible
                    chord(primary | MOD_ALT, 0x000A),   // Create clipping mask
                    chord(primary | MOD_SHIFT, 0x000C), // Inverse selection
                    0x0040,                             // Layers panel (F7)
                    chord(primary | MOD_SHIFT, 0x0016), // Save as
                ],
                chord(primary, 0x000D),
                0x004B,
                0x004E,
            )),
            _ => None,
        };
        if let Some(layer) = additional {
            preset.layers.push(layer);
        }
    }
    presets.extend(popular_application_layout_presets(
        platform,
        primary,
        browser_back,
        browser_forward,
    ));
    // Product priority across audiences, not a claim of measured market share.
    presets.sort_by_key(|preset| match preset.id {
        "google_chrome" => 0,
        "visual_studio_code" => 1,
        "adobe_photoshop" => 2,
        "adobe_premiere_pro" => 3,
        "figma" => 6,
        "adobe_illustrator" => 7,
        "blender" => 8,
        "visual_studio" => 9,
        "intellij_idea" => 10,
        "pycharm" => 11,
        "obs_studio" => 12,
        "discord" => 14,
        "firefox" => 15,
        "audacity" => 17,
        _ => 19,
    });
    presets
}

// Additional audience-focused profiles. Keycodes are USB HID usage IDs; 0 is
// intentionally unassigned when an app has no portable default shortcut.
fn popular_application_layout_presets(
    platform: ShortcutPlatform,
    primary: u16,
    browser_back: u16,
    browser_forward: u16,
) -> Vec<ApplicationLayoutPreset> {
    let mac = platform == ShortcutPlatform::MacOs;
    let mut result = Vec::new();
    let mut add = |id,
                   name,
                   executable,
                   identities,
                   summary,
                   summary_ru,
                   layers: Vec<ApplicationLayoutPresetLayer>| {
        result.push(ApplicationLayoutPreset {
            id,
            name,
            executable,
            identities,
            summary,
            summary_ru,
            layers,
        });
    };
    add(
        "google_chrome",
        "Google Chrome",
        "chrome",
        &[
            "chrome.exe",
            "google-chrome",
            "google-chrome-stable",
            "Google Chrome",
            "com.google.Chrome",
        ],
        "Tabs, navigation, bookmarks and page search.",
        "Вкладки, навигация, закладки и поиск на странице.",
        vec![
            preset_layer(
                "Browsing",
                [
                    chord(primary, 0x000F),
                    chord(primary, 0x0017),
                    chord(primary, 0x0009),
                    browser_back,
                    browser_forward,
                    chord(primary | MOD_SHIFT, 0x0017),
                    chord(MOD_CTRL, 0x002B),
                    chord(MOD_CTRL | MOD_SHIFT, 0x002B),
                    0x0044,
                ],
                chord(primary, 0x000F),
                0x004E,
                0x004B,
            ),
            preset_layer(
                "Pages",
                [
                    chord(primary, 0x0007),
                    chord(primary, 0x000D),
                    chord(primary, 0x000B),
                    chord(primary | MOD_SHIFT, 0x0011),
                    chord(primary, 0x0016),
                    chord(primary, 0x0013),
                    chord(primary, 0x0027),
                    chord(primary, 0x002D),
                    chord(primary | MOD_SHIFT, 0x002E),
                ],
                chord(primary, 0x0009),
                chord(primary, 0x002D),
                chord(primary | MOD_SHIFT, 0x002E),
            ),
        ],
    );
    add(
        "adobe_premiere_pro",
        "Adobe Premiere Pro",
        "Adobe Premiere Pro",
        &[
            "Adobe Premiere Pro.exe",
            "Premiere Pro",
            "com.adobe.PremierePro",
        ],
        "Editing tools, transport and timeline; default keyboard map assumed.",
        "Инструменты монтажа, транспорт и таймлайн; предполагается стандартная раскладка.",
        vec![
            preset_layer(
                "Editing",
                [
                    0x0019, 0x0006, 0x0005, 0x0011, 0x001C, 0x0018, 0x000B, 0x001D, 0x002C,
                ],
                0x002C,
                0x000D,
                0x000F,
            ),
            preset_layer(
                "Timeline",
                [
                    0x000C,
                    0x0012,
                    0x000D,
                    0x000E,
                    0x000F,
                    0x0010,
                    chord(primary, 0x000E),
                    chord(primary, 0x001D),
                    chord(primary | MOD_SHIFT, 0x001D),
                ],
                0x0010,
                0x0050,
                0x004F,
            ),
            preset_layer(
                "Project",
                [
                    chord(primary, 0x0016),
                    chord(primary, 0x0012),
                    chord(primary, 0x0011),
                    chord(primary, 0x0006),
                    chord(primary, 0x0019),
                    chord(primary, 0x0004),
                    0x004A,
                    0x004D,
                    0,
                ],
                chord(primary, 0x0016),
                0x004E,
                0x004B,
            ),
        ],
    );
    add(
        "capcut",
        "CapCut",
        "CapCut",
        &["CapCut.exe", "CapCut.app", "com.lemon.lvoverseas"],
        "Portable editing keys; shortcut availability varies by CapCut release.",
        "Общие клавиши монтажа; доступность сочетаний зависит от версии CapCut.",
        vec![
            preset_layer(
                "Editing",
                [
                    0x002C,
                    chord(primary, 0x0005),
                    chord(primary, 0x001D),
                    chord(primary | MOD_SHIFT, 0x001D),
                    chord(primary, 0x0006),
                    chord(primary, 0x0019),
                    0x004C,
                    0x0050,
                    0x004F,
                ],
                0x002C,
                0x0050,
                0x004F,
            ),
            preset_layer(
                "Project",
                [
                    chord(primary, 0x0016),
                    chord(primary, 0x0012),
                    chord(primary, 0x0004),
                    0x004A,
                    0x004D,
                    0,
                    0,
                    0,
                    0,
                ],
                chord(primary, 0x0016),
                0x004E,
                0x004B,
            ),
        ],
    );
    add(
        "adobe_illustrator",
        "Adobe Illustrator",
        "Illustrator",
        &[
            "Illustrator.exe",
            "Adobe Illustrator",
            "com.adobe.illustrator",
        ],
        "Drawing tools, arranging objects and document actions.",
        "Рисование, расположение объектов и действия с документом.",
        vec![
            preset_layer(
                "Tools",
                [
                    0x0019, 0x0004, 0x0013, 0x0017, 0x0010, 0x000F, 0x0005, 0x0008, 0x0006,
                ],
                chord(primary, 0x000A),
                0x002D,
                0x002E,
            ),
            preset_layer(
                "Objects",
                [
                    chord(primary, 0x000A),
                    chord(primary | MOD_SHIFT, 0x000A),
                    chord(primary, 0x0006),
                    chord(primary, 0x0019),
                    chord(primary, 0x001D),
                    chord(primary | MOD_SHIFT, 0x001D),
                    chord(primary, 0x0004),
                    chord(primary, 0x0007),
                    chord(primary | MOD_SHIFT, 0x0007),
                ],
                chord(primary, 0x000A),
                0x004E,
                0x004B,
            ),
            preset_layer(
                "Documents",
                [
                    chord(primary, 0x0011),
                    chord(primary, 0x0012),
                    chord(primary, 0x0016),
                    chord(primary | MOD_SHIFT, 0x0016),
                    chord(primary, 0x0013),
                    chord(primary, 0x0009),
                    0x004A,
                    0x004D,
                    0,
                ],
                chord(primary, 0x0016),
                0x002D,
                0x002E,
            ),
        ],
    );
    add(
        "visual_studio",
        "Visual Studio",
        "devenv",
        &["devenv.exe"],
        "Windows IDE navigation, editing and debugging; manual on other systems.",
        "Навигация, редактирование и отладка в Windows IDE; на других ОС — вручную.",
        vec![
            preset_layer(
                "Editing",
                [
                    chord(primary, 0x0016),
                    chord(primary, 0x0009),
                    chord(primary, 0x000B),
                    chord(primary, 0x001D),
                    chord(primary | MOD_SHIFT, 0x001D),
                    chord(primary, 0x0006),
                    chord(primary, 0x0019),
                    chord(primary, 0x0004),
                    0x003C,
                ],
                chord(primary, 0x0016),
                0x004E,
                0x004B,
            ),
            preset_layer(
                "Debugging",
                [
                    0x003E,
                    chord(MOD_SHIFT, 0x003E),
                    0x0042,
                    0x0043,
                    0x0044,
                    0,
                    0,
                    0,
                    0,
                ],
                0x003E,
                0x0050,
                0x004F,
            ),
            preset_layer(
                "Files",
                [
                    chord(primary, 0x0011),
                    chord(primary, 0x0012),
                    chord(primary | MOD_SHIFT, 0x0016),
                    chord(primary, 0x000A),
                    chord(primary, 0x0013),
                    0,
                    0,
                    0,
                    0,
                ],
                chord(primary, 0x0013),
                0x004E,
                0x004B,
            ),
        ],
    );
    for (id, name, executable, identities) in [
        (
            "intellij_idea",
            "IntelliJ IDEA",
            "idea",
            &[
                "idea64.exe",
                "IntelliJ IDEA",
                "jetbrains-idea",
                "com.jetbrains.intellij",
            ] as &[&str],
        ),
        (
            "pycharm",
            "PyCharm",
            "pycharm",
            &[
                "pycharm64.exe",
                "PyCharm",
                "jetbrains-pycharm",
                "com.jetbrains.pycharm",
            ] as &[&str],
        ),
    ] {
        add(
            id,
            name,
            executable,
            identities,
            "JetBrains editing, navigation and run/debug actions; default keymap assumed.",
            "Редактирование, навигация и запуск/отладка JetBrains; стандартная раскладка.",
            vec![
                preset_layer(
                    "Coding",
                    [
                        chord(primary, 0x0016),
                        chord(primary, 0x0009),
                        chord(primary, 0x001D),
                        chord(primary | MOD_SHIFT, 0x001D),
                        chord(primary, 0x0006),
                        chord(primary, 0x0019),
                        chord(primary, 0x0004),
                        chord(MOD_ALT, 0x0028),
                        0,
                    ],
                    chord(primary, 0x0016),
                    0x004E,
                    0x004B,
                ),
                preset_layer(
                    "Navigation",
                    [
                        chord(primary | MOD_SHIFT, 0x0004),
                        if mac {
                            chord(primary, 0x0012)
                        } else {
                            chord(MOD_CTRL, 0x0011)
                        },
                        if mac {
                            chord(primary, 0x0008)
                        } else {
                            chord(MOD_CTRL, 0x0008)
                        },
                        chord(primary, 0x000A),
                        chord(primary, 0x0013),
                        0,
                        0,
                        0,
                        0,
                    ],
                    chord(primary | MOD_SHIFT, 0x0004),
                    0x004E,
                    0x004B,
                ),
                preset_layer(
                    "Run & files",
                    [
                        if mac { 0 } else { chord(MOD_SHIFT, 0x0043) },
                        if mac { 0 } else { chord(MOD_SHIFT, 0x0042) },
                        chord(primary, 0x0011),
                        chord(primary, 0x0012),
                        chord(primary | MOD_SHIFT, 0x0016),
                        0,
                        0,
                        0,
                        0,
                    ],
                    chord(primary, 0x0016),
                    0x004E,
                    0x004B,
                ),
            ],
        );
    }
    add(
        "discord",
        "Discord",
        "Discord",
        &["Discord.exe", "discord", "com.hnc.Discord"],
        "Quick switch, search and voice controls; verify account shortcuts.",
        "Быстрый переход, поиск и голос; проверьте горячие клавиши аккаунта.",
        vec![
            preset_layer(
                "Navigation",
                [
                    chord(primary, 0x000E),
                    chord(primary, 0x0009),
                    chord(MOD_ALT, 0x0052),
                    chord(MOD_ALT, 0x0051),
                    0x004E,
                    0x004B,
                    0,
                    0,
                    0,
                ],
                chord(primary, 0x000E),
                0x0052,
                0x0051,
            ),
            preset_layer(
                "Voice",
                [
                    chord(primary | MOD_SHIFT, 0x0010),
                    chord(primary | MOD_SHIFT, 0x0007),
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ],
                0,
                0x00AA,
                0x00A9,
            ),
        ],
    );
    add(
        "streamlabs_desktop",
        "Streamlabs Desktop",
        "Streamlabs Desktop",
        &["Streamlabs Desktop.exe", "slobs", "com.streamlabs.slobs"],
        "Assignable hotkeys only; stream/record actions are not prebound.",
        "Назначаемые горячие клавиши; эфир и запись заранее не привязаны.",
        vec![preset_layer("Hotkeys", [0; 9], 0, 0, 0)],
    );
    result
}

fn preset_layer(
    name: &'static str,
    keys: [u16; 9],
    encoder_press: u16,
    encoder_ccw: u16,
    encoder_cw: u16,
) -> ApplicationLayoutPresetLayer {
    let mut keycodes = default_keycodes();
    keycodes[..keys.len()].copy_from_slice(&keys);
    keycodes[12] = encoder_press;
    keycodes[13] = encoder_ccw;
    keycodes[14] = encoder_cw;
    ApplicationLayoutPresetLayer { name, keycodes }
}

fn preset_layer_is_stock(
    layout: &ApplicationLayout,
    index: usize,
    preset_layer: &ApplicationLayoutPresetLayer,
    default_layers: &[Vec<u16>],
) -> bool {
    layout.layer_names[index] == preset_layer.name
        && layout.layers[index][..9] == preset_layer.keycodes[..9]
        && (layout.layers[index][9..12] == preset_layer.keycodes[9..12]
            || layout.layers[index][9..12] == default_layers[index][9..12])
        && layout.layers[index][12..] == preset_layer.keycodes[12..]
        && layout.encoder_stacks[index].is_empty()
}

fn retired_preset_is_stock(
    layout: &ApplicationLayout,
    preset: &ApplicationLayoutPreset,
    default_layers: &[Vec<u16>],
    default_names: &[String],
) -> bool {
    if layout.name != preset.name
        || !executables_match(&layout.executable, preset.executable)
        || !layout.title_contains.is_empty()
        || layout.application_identities
            != normalized_identity_values(
                std::iter::once(preset.executable).chain(preset.identities.iter().copied()),
            )
    {
        return false;
    }
    (0..APPLICATION_LAYOUT_LAYER_COUNT).all(|index| {
        let default_is_stock = || {
            layout.layers[index] == default_layers[index]
                && layout.layer_names[index] == default_names[index]
                && layout.encoder_stacks[index].is_empty()
        };
        match preset.layers.get(index) {
            Some(layer) if index == 0 => {
                preset_layer_is_stock(layout, index, layer, default_layers)
            }
            Some(layer) => {
                preset_layer_is_stock(layout, index, layer, default_layers) || default_is_stock()
            }
            None => default_is_stock(),
        }
    })
}

fn legacy_writer_is_stock(
    layout: &ApplicationLayout,
    default_layers: &[Vec<u16>],
    default_names: &[String],
) -> bool {
    let primary = if cfg!(target_os = "macos") {
        MOD_GUI
    } else {
        MOD_CTRL
    };
    let redo = if cfg!(target_os = "macos") {
        chord(primary | MOD_SHIFT, 0x001D)
    } else {
        chord(primary, 0x001C)
    };
    let first = preset_layer(
        "Writing",
        [
            chord(primary, 0x0005),
            chord(primary, 0x000C),
            chord(primary, 0x0018),
            chord(primary, 0x001D),
            redo,
            chord(primary, 0x0009),
            chord(primary, 0x000B),
            chord(primary, 0x0016),
            0x0040,
        ],
        chord(primary, 0x0016),
        0x004E,
        0x004B,
    );
    let second = preset_layer(
        "Layout",
        [
            chord(primary, 0x000F),
            chord(primary, 0x0008),
            chord(primary, 0x0015),
            chord(primary, 0x0004),
            chord(primary, 0x0006),
            chord(primary, 0x0019),
            chord(primary, 0x0010),
            chord(primary | MOD_SHIFT, 0x0019),
            chord(primary, 0x0013),
        ],
        chord(primary, 0x0010),
        0x004E,
        0x004B,
    );
    preset_layer_is_stock(layout, 0, &first, default_layers)
        && (preset_layer_is_stock(layout, 1, &second, default_layers)
            || (layout.layers[1] == default_layers[1] && layout.layer_names[1] == default_names[1]))
        && (2..APPLICATION_LAYOUT_LAYER_COUNT).all(|index| {
            layout.layers[index] == default_layers[index]
                && layout.layer_names[index] == default_names[index]
                && layout.encoder_stacks[index].is_empty()
        })
}

#[allow(clippy::too_many_arguments)]
fn preset(
    id: &'static str,
    name: &'static str,
    executable: &'static str,
    identities: &'static [&'static str],
    summary: &'static str,
    summary_ru: &'static str,
    layer_name: &'static str,
    keys: [u16; 9],
    encoder_press: u16,
    encoder_ccw: u16,
    encoder_cw: u16,
) -> ApplicationLayoutPreset {
    let mut keycodes = default_keycodes();
    keycodes[..keys.len()].copy_from_slice(&keys);
    keycodes[12] = encoder_press;
    keycodes[13] = encoder_ccw;
    keycodes[14] = encoder_cw;
    ApplicationLayoutPreset {
        id,
        name,
        executable,
        identities,
        summary,
        summary_ru,
        layers: vec![ApplicationLayoutPresetLayer {
            name: layer_name,
            keycodes,
        }],
    }
}

const fn chord(modifiers: u16, keycode: u16) -> u16 {
    modifiers | keycode
}

fn crc16_snapshot(
    layers: &[Vec<u16>; APPLICATION_LAYOUT_LAYER_COUNT],
    visuals: &[Vec<u8>; APPLICATION_LAYOUT_LAYER_COUNT],
    encoder_stacks: &[Vec<EncoderStackAction>; APPLICATION_LAYOUT_LAYER_COUNT],
    name: &[u8],
    layer_names: &[String; APPLICATION_LAYOUT_LAYER_COUNT],
) -> u16 {
    let mut crc = 0xFFFFu16;
    let bytes = layers
        .iter()
        .flatten()
        .flat_map(|value| value.to_le_bytes())
        .chain(visuals.iter().flatten().copied())
        .chain(encoder_stacks.iter().flat_map(|actions| {
            let count = if (2..=APPLICATION_LAYOUT_STACK_SLOTS).contains(&actions.len()) {
                actions.len()
            } else {
                0
            };
            std::iter::once(count as u8).chain((0..APPLICATION_LAYOUT_STACK_SLOTS).flat_map(
                move |slot| {
                    let action = (slot < count).then(|| &actions[slot]);
                    let ccw = action.map_or(0, |a| a.counter_clockwise);
                    let cw = action.map_or(0, |a| a.clockwise);
                    let name =
                        action.map_or(&[][..], |a| application_layout_stack_name_bytes(&a.name));
                    ccw.to_le_bytes()
                        .into_iter()
                        .chain(cw.to_le_bytes())
                        .chain(std::iter::once(name.len() as u8))
                        .chain(name.iter().copied())
                },
            ))
        }))
        .chain(std::iter::once(name.len() as u8))
        .chain(name.iter().copied())
        .chain(layer_names.iter().flat_map(|layer_name| {
            let encoded = application_layout_name_bytes(layer_name);
            std::iter::once(encoded.len() as u8).chain(encoded.iter().copied())
        }));
    for byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn default_keycodes() -> [u16; APPLICATION_LAYOUT_CONTROL_COUNT] {
    [APPLICATION_LAYOUT_UNSET_KEYCODE; APPLICATION_LAYOUT_CONTROL_COUNT]
}

fn deserialize_application_layers<'de, D>(deserializer: D) -> Result<Vec<Vec<u16>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let layers = Vec::<Vec<u16>>::deserialize(deserializer)?;
    if let Some(first) = layers.first() {
        // Parsing preserves a bounded uniform profile; only the verified target
        // geometry authorizes import/publication, never this width.
        if !(1..=255).contains(&first.len())
            || layers.iter().any(|layer| layer.len() != first.len())
        {
            return Err(serde::de::Error::custom("application layers require a uniform bounded control geometry"));
        }
    }
    Ok(layers)
}

fn default_layer_keycodes() -> Vec<Vec<u16>> {
    vec![default_keycodes().to_vec(); APPLICATION_LAYOUT_LAYER_COUNT]
}

pub(crate) fn default_layer_names() -> Vec<String> {
    [
        "Numbers",
        "Navigation",
        "Mouse",
        "Media",
        "Four",
        "Five",
        "Six",
        "Seven",
        "Eight",
        "Nine",
        "Ten",
        "Eleven",
        "Twelve",
        "Thirteen",
        "Fourteen",
        "Fifteen",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn legacy_default_layer_names() -> Vec<String> {
    (0..APPLICATION_LAYOUT_LAYER_COUNT)
        .map(|layer| {
            if layer == 0 {
                "Base".to_owned()
            } else {
                format!("Layer {layer}")
            }
        })
        .collect()
}

fn default_layouts() -> BTreeMap<String, ApplicationLayout> {
    let layout = ApplicationLayout::default_layout();
    [(layout.id.clone(), layout)].into_iter().collect()
}

fn default_layout_id() -> String {
    DEFAULT_APPLICATION_LAYOUT_ID.to_owned()
}

const fn default_revision() -> u32 {
    1
}

const fn default_next_id() -> u32 {
    1
}

const fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn macropad_settings() -> DeviceApplicationLayouts {
        let mut settings = DeviceApplicationLayouts::default();
        settings.geometry = ApplicationLayoutGeometry::legacy(7);
        settings
    }

    fn app(executable: &str, title: &str) -> DetectedApplication {
        DetectedApplication {
            executable: executable.to_owned(),
            identities: Vec::new(),
            display_name: executable.to_owned(),
            window_title: title.to_owned(),
        }
    }

    #[test]
    fn default_is_always_present_and_cannot_be_removed() {
        let mut settings = DeviceApplicationLayouts::default();
        assert!(settings.layouts.contains_key(DEFAULT_APPLICATION_LAYOUT_ID));
        assert!(!settings.remove(DEFAULT_APPLICATION_LAYOUT_ID));
        assert_eq!(
            settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names,
            [
                "Numbers",
                "Navigation",
                "Mouse",
                "Media",
                "Four",
                "Five",
                "Six",
                "Seven",
                "Eight",
                "Nine",
                "Ten",
                "Eleven",
                "Twelve",
                "Thirteen",
                "Fourteen",
                "Fifteen",
            ]
        );
    }

    #[test]
    fn generated_v4_default_names_migrate_to_stock_firmware_names() {
        let mut settings = DeviceApplicationLayouts::default();
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layer_names = legacy_default_layer_names();

        assert!(settings.normalize());
        assert_eq!(
            settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names,
            default_layer_names()
        );
    }

    #[test]
    fn authored_base_name_is_not_a_legacy_migration_trigger() {
        for (version, controls) in [(7, 15), (8, 62)] {
            let mut settings = DeviceApplicationLayouts::default();
            settings.geometry = ApplicationLayoutGeometry::legacy(version);
            let default = settings.layouts.get_mut(DEFAULT_APPLICATION_LAYOUT_ID).unwrap();
            default.layers = vec![vec![4; controls]; 16];
            default.set_layer_name(0, "Base".into());
            for _ in 0..3 {
                settings.normalize();
                assert_eq!(settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names[0], "Base");
            }
        }
    }

    #[test]
    fn keyboard_imported_base_name_survives_without_authorship_counter() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.geometry = ApplicationLayoutGeometry::legacy(8);
        let default = settings.layouts.get_mut(DEFAULT_APPLICATION_LAYOUT_ID).unwrap();
        default.layers = vec![vec![4; 62]; 16];
        default.layer_names[0] = "Base".into();
        default.layer_names[1] = "Nav".into();
        let expected = default.layer_names.clone();
        settings.normalize();
        assert_eq!(settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names, expected);
    }

    #[test]
    fn executable_matching_is_case_and_extension_independent() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.create_for_application(&app("Figma.exe", "Draft"));
        assert_ne!(
            settings.resolve(Some(&app("figma", "Other"))),
            DEFAULT_APPLICATION_LAYOUT_ID
        );
    }

    #[test]
    fn generic_identity_aliases_match_desktop_ids_processes_and_window_classes() {
        assert!(executables_match(
            "org.telegram.desktop",
            "telegram-desktop"
        ));
        assert!(executables_match("telegram-desktop", "Telegram"));
        assert!(executables_match("org.telegram.desktop", "Telegram"));
        assert!(!executables_match("telegram-desktop", "kotatogram-desktop"));
        assert!(executables_match("Arduino IDE", "arduino-ide"));
        assert!(!executables_match("code", "codeblocks"));
        assert!(executables_match(
            "org.gnome.Terminal.desktop",
            "gnome-terminal-server"
        ));
        assert!(executables_match("org.kde.konsole", "konsole"));
        assert!(executables_match("ticktick", "TickTick"));
        assert!(executables_match("ticktick", "ticktick_ticktick.desktop"));
    }

    #[test]
    fn generic_runtime_aliases_cannot_turn_telegram_into_a_catch_all() {
        let mut settings = DeviceApplicationLayouts::default();
        let telegram = settings.create_for_application(&DetectedApplication {
            executable: "telegram-desktop".to_owned(),
            identities: vec!["org.telegram.desktop".to_owned()],
            display_name: "Telegram".to_owned(),
            window_title: String::new(),
        });
        settings
            .layouts
            .get_mut(&telegram)
            .unwrap()
            .application_identities
            .extend([
                "desktop".to_owned(),
                "electron".to_owned(),
                "snap".to_owned(),
            ]);
        let vscode = settings.create_for_application(&DetectedApplication {
            executable: "code".to_owned(),
            identities: vec!["electron".to_owned(), "desktop".to_owned()],
            display_name: "Visual Studio Code".to_owned(),
            window_title: String::new(),
        });

        assert!(settings.normalize());
        assert!(!settings.layouts[&telegram]
            .application_identities
            .iter()
            .any(|identity| matches!(identity.as_str(), "desktop" | "electron" | "snap")));
        assert_eq!(
            settings.resolve(Some(&DetectedApplication {
                executable: "code".to_owned(),
                identities: vec!["electron".to_owned(), "desktop".to_owned()],
                display_name: "Visual Studio Code".to_owned(),
                window_title: "main.rs".to_owned(),
            })),
            vscode
        );
    }

    #[test]
    fn official_snap_ticktick_rule_matches_gnome_runtime_identity() {
        let mut settings = DeviceApplicationLayouts::default();
        let layout_id = settings.create_for_application(&DetectedApplication {
            executable: "ticktick".to_owned(),
            identities: normalized_identity_values([
                "ticktick",
                "TickTick",
                "ticktick_ticktick.desktop",
            ]),
            display_name: "TickTick".to_owned(),
            window_title: String::new(),
        });
        let focused = DetectedApplication {
            executable: "ticktick".to_owned(),
            identities: normalized_identity_values(["ticktick_ticktick.desktop", "TickTick"]),
            display_name: "TickTick".to_owned(),
            window_title: "TickTick".to_owned(),
        };

        assert_eq!(settings.resolve(Some(&focused)), layout_id);
    }

    #[test]
    fn official_macos_ticktick_bundle_rule_matches_nsworkspace_identity() {
        let mut settings = DeviceApplicationLayouts::default();
        let layout_id = settings.create_for_application(&DetectedApplication {
            executable: "com.TickTick.task.mac".to_owned(),
            identities: normalized_identity_values([
                "com.TickTick.task.mac",
                "/Applications/TickTick.app/Contents/MacOS/TickTick",
                "TickTick",
            ]),
            display_name: "TickTick".to_owned(),
            window_title: String::new(),
        });
        let focused = DetectedApplication {
            executable: "com.TickTick.task.mac".to_owned(),
            identities: normalized_identity_values([
                "com.TickTick.task.mac",
                "/Applications/TickTick.app/Contents/MacOS/TickTick",
                "TickTick",
            ]),
            display_name: "TickTick".to_owned(),
            window_title: String::new(),
        };

        assert_eq!(settings.resolve(Some(&focused)), layout_id);
    }

    #[test]
    fn macos_bundle_suffix_does_not_match_an_unrelated_application() {
        assert!(!executables_match(
            "com.TickTick.task.mac",
            "com.Other.product.mac"
        ));
    }

    #[test]
    fn distinct_macos_bundle_ids_do_not_conflict_through_shared_aliases() {
        let mut settings = DeviceApplicationLayouts::default();
        settings.create_for_application(&DetectedApplication {
            executable: "com.example.FirstApp".to_owned(),
            identities: vec!["Shared Helper".to_owned(), "finder".to_owned()],
            display_name: "First".to_owned(),
            window_title: String::new(),
        });
        let second = DetectedApplication {
            executable: "com.example.SecondApp".to_owned(),
            identities: vec!["Shared Helper".to_owned(), "finder".to_owned()],
            display_name: "Second".to_owned(),
            window_title: String::new(),
        };

        assert!(!settings.application_rule_exists(&second, "", None));
        assert_eq!(
            settings.resolve(Some(&second)),
            DEFAULT_APPLICATION_LAYOUT_ID
        );
    }

    #[test]
    fn exact_macos_bundle_id_is_a_duplicate_with_an_empty_optional_filter() {
        let mut settings = DeviceApplicationLayouts::default();
        let finder = DetectedApplication {
            executable: "com.apple.finder".to_owned(),
            identities: vec![
                "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder".to_owned(),
                "Finder".to_owned(),
            ],
            display_name: "Finder".to_owned(),
            window_title: String::new(),
        };
        settings.create_for_application(&finder);

        assert!(settings.application_rule_exists(&finder, "", None));
    }

    #[test]
    fn poisoned_macos_telegram_rule_does_not_capture_ticktick() {
        let mut settings = DeviceApplicationLayouts::default();
        let telegram = settings.create_for_application(&DetectedApplication {
            executable: "ru.keepcoder.Telegram".to_owned(),
            identities: normalized_identity_values([
                "ru.keepcoder.Telegram",
                "/Applications/Telegram.app/Contents/MacOS/Telegram",
            ]),
            display_name: "Telegram".to_owned(),
            window_title: String::new(),
        });
        settings
            .layouts
            .get_mut(&telegram)
            .unwrap()
            .application_identities
            .extend([
                "desktop".to_owned(),
                "electron".to_owned(),
                "mac".to_owned(),
            ]);
        let ticktick = settings.create_for_application(&DetectedApplication {
            executable: "com.TickTick.task.mac".to_owned(),
            identities: normalized_identity_values([
                "com.TickTick.task.mac",
                "/Applications/TickTick.app/Contents/MacOS/TickTick",
            ]),
            display_name: "TickTick".to_owned(),
            window_title: String::new(),
        });

        assert!(settings.normalize());
        assert!(!settings.layouts[&telegram]
            .application_identities
            .iter()
            .any(|identity| matches!(identity.as_str(), "desktop" | "electron" | "mac")));
        assert_eq!(
            settings.resolve(Some(&DetectedApplication {
                executable: "com.TickTick.task.mac".to_owned(),
                identities: normalized_identity_values([
                    "com.TickTick.task.mac",
                    "/Applications/TickTick.app/Contents/MacOS/TickTick",
                ]),
                display_name: "TickTick".to_owned(),
                window_title: String::new(),
            })),
            ticktick
        );
    }

    #[test]
    fn older_layouts_are_enriched_from_the_current_application_catalog() {
        let mut settings = DeviceApplicationLayouts::default();
        let layout_id = settings.create_for_application(&app("gnome-terminal", ""));
        settings
            .layouts
            .get_mut(&layout_id)
            .unwrap()
            .application_identities = Vec::new();

        let catalog = [DetectedApplication {
            executable: "org.gnome.Terminal".to_owned(),
            identities: vec![
                "org.gnome.Terminal.desktop".to_owned(),
                "Gnome-terminal".to_owned(),
            ],
            display_name: "Terminal".to_owned(),
            window_title: String::new(),
        }];

        assert!(settings.enrich_application_identities(&catalog));
        assert_eq!(
            settings.resolve(Some(&app("gnome-terminal-server", "Terminal"))),
            layout_id
        );
    }

    #[test]
    fn vscode_to_telegram_switches_to_each_configured_layout() {
        let mut settings = DeviceApplicationLayouts::default();
        let vscode = settings.create_for_application(&app("com.visualstudio.code", "main.rs"));
        let telegram = settings.create_for_application(&app("org.telegram.desktop", "Telegram"));

        assert_eq!(settings.resolve(Some(&app("code", "main.rs"))), vscode);
        settings.active_layout_id = vscode;
        assert_eq!(
            settings.resolve(Some(&app("Telegram", "Ergohaven — Telegram"))),
            telegram
        );
    }

    #[test]
    fn selected_app_matches_any_captured_identity_without_app_specific_code() {
        let mut selected = app("com.vendor.product.desktop", "");
        selected.identities = vec![
            "product-launcher".to_owned(),
            "VendorProductWindow".to_owned(),
        ];
        let mut settings = DeviceApplicationLayouts::default();
        let layout = settings.create_for_application(&selected);

        let mut foreground = app("product-bin", "Project");
        foreground.identities = vec!["VendorProductWindow".to_owned()];
        assert_eq!(settings.resolve(Some(&foreground)), layout);
    }

    #[test]
    fn vscode_desktop_and_url_handler_ids_match_runtime_process() {
        assert!(executables_match("com.visualstudio.code", "code"));
        assert!(executables_match("code-url-handler", "code"));
        assert!(!executables_match("codeblocks", "code"));
        assert!(executables_match("com.acme.paint.desktop", "paint"));
        assert!(executables_match("io.github.zen_browser.Zen", "zen"));
        assert!(!executables_match("com.acme.paint.desktop", "painter"));
    }

    #[test]
    fn cleared_layer_name_survives_serialization_and_normalization() {
        let mut settings = DeviceApplicationLayouts::default();
        let layout = settings.layouts.get_mut(DEFAULT_APPLICATION_LAYOUT_ID).unwrap();
        assert!(layout.set_layer_name(0, "Custom".into()));
        assert!(layout.set_layer_name(0, "   ".into()));
        assert_eq!(layout.layer_names[0], "");
        assert!(!layout.set_layer_name(0, String::new()));

        let json = serde_json::to_string(&settings).unwrap();
        let mut restored: DeviceApplicationLayouts = serde_json::from_str(&json).unwrap();
        restored.normalize();
        assert_eq!(restored.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names[0], "");
        assert_eq!(restored.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names[1], default_layer_names()[1]);
    }

    #[test]
    fn partial_legacy_names_are_preserved_with_custom_names() {
        let mut settings = DeviceApplicationLayouts::default();
        let default = settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .expect("default layout");
        default.layer_names[0] = "Base".to_owned();
        default.layer_names[1] = "My Navigation".to_owned();
        default.layer_names[2] = "Layer 2".to_owned();
        let expected = default.layer_names.clone();

        settings.normalize();
        assert_eq!(
            settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layer_names,
            expected
        );
    }

    #[test]
    fn title_specific_layout_wins() {
        let mut settings = DeviceApplicationLayouts::default();
        let generic = settings.create_for_application(&app("code", "main.rs"));
        let specific = settings.create_for_application(&app("code", "README"));
        settings.layouts.get_mut(&specific).unwrap().title_contains = "README".to_owned();
        assert_eq!(
            settings.resolve(Some(&app("code", "README — Visual Studio Code"))),
            specific
        );
        assert_eq!(
            settings.resolve(Some(&app("code", "main.rs — Visual Studio Code"))),
            generic
        );
    }

    #[test]
    fn layout_names_are_unique_case_insensitively() {
        let mut settings = DeviceApplicationLayouts::default();
        let telegram = settings.create_for_application_named(
            &app("telegram-desktop", "Telegram"),
            Some("Telegram"),
            "",
        );

        assert!(settings.layout_name_exists(" telegram ", None));
        assert!(settings.layout_name_exists("TELEGRAM", None));
        assert!(!settings.layout_name_exists("Telegram", Some(&telegram)));
        assert!(!settings.layout_name_exists("Messenger", None));
    }

    #[test]
    fn editing_name_only_keeps_pending_builtin_binding() {
        let mut settings = DeviceApplicationLayouts::default();
        let application = app("firefox", "Firefox");
        let id = settings.create_for_application(&application);
        settings
            .pending_builtin_auto_bind
            .insert(id.clone(), "firefox".to_owned());
        assert!(settings.update_application_rule(&id, &application, "Web", ""));
        assert_eq!(settings.layouts[&id].name, "Web");
        assert_eq!(settings.pending_builtin_auto_bind[&id], "firefox");
        let replacement = app("chromium", "Chromium");
        assert!(settings.update_application_rule(&id, &replacement, "Web", ""));
        assert!(!settings.pending_builtin_auto_bind.contains_key(&id));
    }

    #[test]
    fn normalize_renames_legacy_vial_label_only_for_entropy_executable() {
        let mut settings = DeviceApplicationLayouts::default();
        let entropy =
            settings.create_for_application_named(&app("entropy", "Vial"), Some("Vial"), "");
        let vial =
            settings.create_for_application_named(&app("vial", "Vial GUI"), Some("Vial GUI"), "");
        settings.active_layout_id = entropy.clone();
        let before = settings.layouts[&entropy].clone();

        assert!(settings.normalize());
        let renamed = &settings.layouts[&entropy];
        assert_eq!(renamed.name, "Entropy");
        assert_eq!(renamed.executable, before.executable);
        assert_eq!(renamed.layers, before.layers);
        assert_eq!(renamed.layer_names, before.layer_names);
        assert!(renamed.revision > before.revision);
        assert_eq!(settings.active_layout_id, entropy);
        assert_eq!(settings.layouts[&vial].name, "Vial GUI");

        assert!(!settings.normalize());

        let mut unrelated = DeviceApplicationLayouts::default();
        let vial_id =
            unrelated.create_for_application_named(&app("vial", "Vial"), Some("Vial"), "");
        unrelated.normalize();
        assert_eq!(unrelated.layouts[&vial_id].name, "Vial");
    }

    #[test]
    fn rename_layout_changes_only_the_display_name_and_revision() {
        let mut settings = DeviceApplicationLayouts::default();
        let telegram = settings.create_for_application_named(
            &app("telegram-desktop", "Telegram"),
            Some("Telegram"),
            "",
        );
        let before = settings.layouts.get(&telegram).unwrap().clone();

        assert!(settings.rename_layout(&telegram, " Telegram — работа "));
        let renamed = settings.layouts.get(&telegram).unwrap();
        assert_eq!(renamed.name, "Telegram — работа");
        assert_eq!(renamed.executable, before.executable);
        assert_eq!(
            renamed.application_identities,
            before.application_identities
        );
        assert_eq!(renamed.layers, before.layers);
        assert_eq!(renamed.layer_names, before.layer_names);
        assert_eq!(renamed.automatic_switching, before.automatic_switching);
        assert_ne!(renamed.revision, before.revision);
    }

    #[test]
    fn rename_layout_rejects_default_empty_and_duplicate_names() {
        let mut settings = DeviceApplicationLayouts::default();
        let telegram = settings.create_for_application_named(
            &app("telegram-desktop", "Telegram"),
            Some("Telegram"),
            "",
        );
        let blender =
            settings.create_for_application_named(&app("blender", "Blender"), Some("Blender"), "");

        assert!(!settings.rename_layout(DEFAULT_APPLICATION_LAYOUT_ID, "Primary"));
        assert!(!settings.rename_layout(&telegram, "  "));
        assert!(!settings.rename_layout(&telegram, " blender "));
        assert_eq!(settings.layouts[&telegram].name, "Telegram");
        assert_eq!(settings.layouts[&blender].name, "Blender");
        assert_eq!(
            settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].name,
            "Default"
        );
    }

    #[test]
    fn duplicate_application_rules_require_distinct_title_filters() {
        let mut settings = DeviceApplicationLayouts::default();
        let vscode = app("com.visualstudio.code", "Entropy");
        let generic = settings.create_for_application_named(&vscode, Some("VS Code"), "");

        assert!(settings.application_rule_exists(&vscode, "", None));
        assert!(!settings.application_rule_exists(&vscode, "Firmware", None));

        let firmware =
            settings.create_for_application_named(&vscode, Some("VS Code Firmware"), "Firmware");
        assert!(settings.application_rule_exists(&vscode, "firmware", None));
        assert!(!settings.application_rule_exists(&vscode, "Entropy", None));
        assert!(!settings.application_rule_exists(&vscode, "", Some(&generic)));
        assert!(!settings.application_rule_exists(&vscode, "Firmware", Some(&firmware),));
    }

    #[test]
    fn legacy_ambiguous_rules_resolve_deterministically() {
        let mut settings = DeviceApplicationLayouts::default();
        let first = settings.create_for_application(&app("telegram-desktop", "Telegram"));
        let second = settings.create_for_application(&app("telegram-desktop", "Telegram"));
        assert!(first < second);

        assert_eq!(settings.resolve(Some(&app("Telegram", "Telegram"))), first);
    }

    #[test]
    fn normalization_repairs_stale_inner_ids_before_deletion() {
        let mut settings = DeviceApplicationLayouts::default();
        let finder = settings.create_for_application(&app("com.apple.finder", "Finder"));
        let telegram = settings.create_for_application(&app("ru.keepcoder.Telegram", "Telegram"));
        settings.layouts.get_mut(&finder).unwrap().layers[0][0] = 0x1111;
        settings.layouts.get_mut(&telegram).unwrap().layers[0][0] = 0x2222;

        settings.layouts.get_mut(&finder).unwrap().id = telegram.clone();
        settings.layouts.get_mut(&telegram).unwrap().id = finder.clone();
        settings.active_layout_id = finder.clone();
        settings.editor_layout_id = telegram.clone();
        assert!(settings.normalize());
        assert_eq!(settings.layouts[&finder].id, finder);
        assert_eq!(settings.layouts[&telegram].id, telegram);

        assert!(settings.remove(&telegram));
        assert_eq!(settings.active_layout_id, finder);
        assert_eq!(settings.editor_layout_id, DEFAULT_APPLICATION_LAYOUT_ID);
        assert_eq!(settings.layouts[&finder].layers[0][0], 0x1111);
        assert_eq!(
            settings.resolve(Some(&app("com.apple.finder", "Finder"))),
            finder
        );
    }

    #[test]
    fn edit_targets_stable_id_even_when_editor_selection_changes() {
        let mut settings = DeviceApplicationLayouts::default();
        let finder = settings.create_for_application(&app("com.apple.finder", "Finder"));
        let telegram = settings.create_for_application(&app("ru.keepcoder.Telegram", "Telegram"));
        let telegram_before = settings.layouts[&telegram].clone();
        settings.editor_layout_id = telegram.clone();

        assert!(settings.update_application_rule(
            &finder,
            &app("com.apple.Safari", "Safari"),
            "Browser",
            "Private"
        ));
        assert_eq!(settings.layouts[&finder].executable, "com.apple.Safari");
        assert_eq!(settings.layouts[&finder].name, "Browser");
        assert_eq!(settings.layouts[&finder].title_contains, "Private");
        assert_eq!(settings.layouts[&telegram], telegram_before);
    }

    #[test]
    fn deleted_profile_id_is_not_reused_after_legacy_settings_normalize() {
        let mut settings = DeviceApplicationLayouts::default();
        let finder = settings.create_for_application(&app("com.apple.finder", "Finder"));
        settings.next_id = 1;
        assert!(settings.normalize());
        assert!(settings.remove(&finder));

        let replacement = settings.create_for_application(&app("com.apple.finder", "Finder"));
        assert_ne!(replacement, finder);
    }

    #[test]
    fn automatic_switching_is_independent_per_layout() {
        let mut settings = DeviceApplicationLayouts::default();
        let manual = settings.create_for_application(&app("calculator", "Calculator"));
        let figma = settings.create_for_application(&app("figma", "Draft"));
        settings.active_layout_id = manual.clone();
        settings
            .layouts
            .get_mut(&figma)
            .unwrap()
            .automatic_switching = false;
        assert_eq!(settings.resolve(Some(&app("figma", "Draft"))), manual);
        settings
            .layouts
            .get_mut(&figma)
            .unwrap()
            .automatic_switching = true;
        assert_eq!(settings.resolve(Some(&app("figma", "Draft"))), figma);
    }

    #[test]
    fn known_applications_always_switch_and_unknown_windows_follow_fallback_setting() {
        let mut settings = DeviceApplicationLayouts::default();
        let vscode = settings.create_for_application(&app("code", "Entropy"));
        let browser = settings.create_for_application(&app("firefox", "Docs"));
        settings.active_layout_id = vscode.clone();

        let resolved_browser = settings.resolve(Some(&app("firefox", "Docs")));
        assert_eq!(resolved_browser, browser);
        settings.active_layout_id = resolved_browser;

        assert_eq!(
            settings.resolve(Some(&app("entropy", "Entropy"))),
            DEFAULT_APPLICATION_LAYOUT_ID
        );

        settings.automatically_return_to_default = false;
        assert_eq!(settings.resolve(Some(&app("code", "Entropy"))), vscode);
        settings.active_layout_id = vscode.clone();
        assert_eq!(settings.resolve(Some(&app("firefox", "Docs"))), browser);
        settings.active_layout_id = browser.clone();
        assert_eq!(settings.resolve(Some(&app("entropy", "Entropy"))), browser);
        assert_eq!(
            settings.resolve(Some(&app("terminal", "Terminal"))),
            browser
        );
        assert_eq!(settings.resolve(None), browser);
    }

    #[test]
    fn legacy_unknown_window_setting_migrates_to_automatic_return_setting() {
        let settings: DeviceApplicationLayouts = serde_json::from_str(
            r#"{
                "unknown_window_uses_default": false
            }"#,
        )
        .unwrap();

        assert!(!settings.automatically_return_to_default);

        let serialized = serde_json::to_value(settings).unwrap();
        assert_eq!(
            serialized["automatically_return_to_default"],
            serde_json::Value::Bool(false)
        );
        assert!(serialized.get("unknown_window_uses_default").is_none());
    }

    #[test]
    fn legacy_global_automatic_switching_is_migrated_once() {
        let mut settings = DeviceApplicationLayouts::default();
        let figma = settings.create_for_application(&app("figma", "Draft"));
        let blender = settings.create_for_application(&app("blender", "Scene"));
        settings.legacy_automatic_switching = Some(false);

        assert!(settings.normalize());
        assert!(!settings.layouts[&figma].automatic_switching);
        assert!(!settings.layouts[&blender].automatic_switching);

        settings
            .layouts
            .get_mut(&figma)
            .unwrap()
            .automatic_switching = true;
        assert!(!settings.normalize());
        assert!(settings.layouts[&figma].automatic_switching);
    }

    #[test]
    fn legacy_single_layer_migrates_without_losing_keycodes() {
        let json = r#"{
            "id":"figma_1",
            "name":"Figma",
            "executable":"figma",
            "keycodes":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15],
            "revision":1
        }"#;
        let mut layout: ApplicationLayout = serde_json::from_str(json).unwrap();
        assert!(layout.normalize());
        assert_eq!(layout.layers.len(), APPLICATION_LAYOUT_LAYER_COUNT);
        assert_eq!(layout.layers[0][0], 1);
        assert_eq!(layout.layers[0][14], 15);
        assert!(layout.encoder_stacks.iter().all(Vec::is_empty));
    }

    #[test]
    fn each_application_layout_keeps_independent_layers_and_names() {
        let mut settings = DeviceApplicationLayouts::default();
        let figma = settings.create_for_application(&app("figma", "Draft"));
        let blender = settings.create_for_application(&app("blender", "Scene"));

        let layout = settings.layouts.get_mut(&figma).unwrap();
        assert!(layout.set_keycode(15, 4, 0x4321));
        assert!(layout.set_layer_name(15, "Components".to_owned()));

        assert_eq!(settings.layouts[&figma].layers[15][4], 0x4321);
        assert_eq!(settings.layouts[&figma].layer_names[15], "Components");
        assert_ne!(settings.layouts[&blender].layers[15][4], 0x4321);
        assert_ne!(settings.layouts[&blender].layer_names[15], "Components");
    }

    #[test]
    fn packet_family_carries_all_controls_and_crc() {
        let mut layout = ApplicationLayout::default_layout();
        layout.name = "Telegram".to_owned();
        for (layer, keycodes) in layout.layers.iter_mut().enumerate() {
            for (index, keycode) in keycodes.iter_mut().enumerate() {
                *keycode = 0x1000 + layer as u16 * 0x100 + index as u16;
            }
        }
        let packets = ApplicationLayoutSnapshot::from_layout(&layout).packets();
        assert_eq!(packets.len(), 130);
        assert_eq!(
            packets.iter().map(|packet| packet[0]).collect::<Vec<_>>(),
            std::iter::once(HID_APPLICATION_LAYOUT_BEGIN)
                .chain(
                    std::iter::repeat(HID_APPLICATION_LAYOUT_KEYCODES)
                        .take(APPLICATION_LAYOUT_LAYER_COUNT * 2),
                )
                .chain(
                    std::iter::repeat(HID_APPLICATION_LAYOUT_VISUALS)
                        .take(APPLICATION_LAYOUT_LAYER_COUNT)
                )
                .chain(
                    std::iter::repeat(HID_APPLICATION_LAYOUT_ENCODER_STACK)
                        .take(APPLICATION_LAYOUT_LAYER_COUNT * APPLICATION_LAYOUT_STACK_SLOTS)
                )
                .chain(
                    std::iter::repeat(HID_APPLICATION_LAYOUT_LAYER_NAME)
                        .take(APPLICATION_LAYOUT_LAYER_COUNT),
                )
                .chain(std::iter::once(HID_APPLICATION_LAYOUT_COMMIT))
                .collect::<Vec<_>>()
        );
        assert_eq!(packets[0][0], HID_APPLICATION_LAYOUT_BEGIN);
        assert_eq!(packets[0][8], APPLICATION_LAYOUT_LAYER_COUNT as u8);
        assert_eq!(packets[0][9], 8);
        assert_eq!(&packets[0][10..18], b"Telegram");
        assert_eq!(packets[1][2], 0);
        assert_eq!(packets[1][3], 0);
        assert_eq!(packets[1][4], 13);
        assert_eq!(packets[2][3], 13);
        assert_eq!(packets[2][4], 2);
        assert_eq!(packets[31][2], 15);
        assert_eq!(packets[31][3], 0);
        assert_eq!(packets[32][2], 15);
        assert_eq!(packets[32][3], 13);
        assert_eq!(packets[113][0], HID_APPLICATION_LAYOUT_LAYER_NAME);
        assert_eq!(packets[113][2], 0);
        assert_eq!(packets[113][3], 7);
        assert_eq!(&packets[113][4..11], b"Numbers");
        assert_eq!(packets[128][2], 15);
        let commit = packets.last().unwrap();
        assert_eq!(commit[0], HID_APPLICATION_LAYOUT_COMMIT);
        assert_ne!(u16::from_le_bytes([commit[7], commit[8]]), 0);
    }

    #[test]
    fn runtime_layout_name_is_utf8_safe_and_fits_one_packet() {
        let mut layout = ApplicationLayout::default_layout();
        layout.name = "Очень длинная раскладка Telegram".to_owned();

        let packets = ApplicationLayoutSnapshot::from_layout(&layout).packets();
        let length = usize::from(packets[0][9]);
        let encoded = &packets[0][10..10 + length];

        assert!(length <= APPLICATION_LAYOUT_NAME_BYTES);
        assert!(std::str::from_utf8(encoded).is_ok());
        assert!(layout
            .name
            .starts_with(std::str::from_utf8(encoded).unwrap()));
    }

    #[test]
    fn runtime_layer_names_are_utf8_safe_and_keepalive_is_one_packet() {
        let mut layout = ApplicationLayout::default_layout();
        layout.layer_names[3] = "Очень длинное имя слоя Медиа".to_owned();

        let snapshot = ApplicationLayoutSnapshot::from_layout(&layout);
        let packets = snapshot.packets();
        let packet = &packets[113 + 3];
        let length = usize::from(packet[3]);
        let encoded = &packet[4..4 + length];

        assert_eq!(packet[0], HID_APPLICATION_LAYOUT_LAYER_NAME);
        assert!(length <= APPLICATION_LAYOUT_NAME_BYTES);
        assert!(std::str::from_utf8(encoded).is_ok());
        assert!(layout.layer_names[3].starts_with(std::str::from_utf8(encoded).unwrap()));

        let keepalive = snapshot.keepalive_packet();
        assert_eq!(keepalive[0], HID_APPLICATION_LAYOUT_KEEPALIVE);
        assert_eq!(keepalive[1], APPLICATION_LAYOUT_PROTOCOL_VERSION);
        assert_eq!(keepalive[2], 1);
        assert_eq!(&keepalive[3..7], &layout.revision.to_le_bytes());
    }

    #[test]
    fn existing_four_layer_layout_expands_to_sixteen_without_data_loss() {
        let json = r#"{
            "id":"figma_1",
            "name":"Figma",
            "executable":"figma",
            "layers":[
                [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15],
                [16,17,18,19,20,21,22,23,24,25,26,27,28,29,30],
                [31,32,33,34,35,36,37,38,39,40,41,42,43,44,45],
                [46,47,48,49,50,51,52,53,54,55,56,57,58,59,60]
            ],
            "layer_names":["Base","Tools","Components","Review"],
            "revision":1
        }"#;
        let mut layout: ApplicationLayout = serde_json::from_str(json).unwrap();

        assert!(layout.normalize());
        assert_eq!(layout.layers.len(), 16);
        assert_eq!(layout.layer_names.len(), 16);
        assert_eq!(layout.layers[3][14], 60);
        assert_eq!(layout.layer_names[3], "Review");
        assert_eq!(layout.layers[15], default_keycodes());
        assert_eq!(layout.layer_names[15], "Fifteen");
    }

    #[test]
    fn master_gate_preserves_manual_choice_and_settings() {
        let mut settings = DeviceApplicationLayouts::default();
        let manual = settings.create_for_application(&app("figma", "Design"));
        settings.active_layout_id = manual.clone();
        settings.automatic_switching_enabled = false;
        assert_eq!(settings.resolve(Some(&app("code", "Editor"))), manual);
        assert_eq!(settings.resolve(None), manual);
        let restored: DeviceApplicationLayouts =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!restored.automatic_switching_enabled);
        assert_eq!(restored.active_layout_id, manual);
        settings.automatic_switching_enabled = true;
        assert_eq!(settings.resolve(None), DEFAULT_APPLICATION_LAYOUT_ID);
    }

    #[test]
    fn preset_provisioning_is_idempotent_and_preserves_user_edits() {
        let mut settings = macropad_settings();
        let existing = settings.create_for_application(&app("code", "Work"));
        settings
            .layouts
            .get_mut(&existing)
            .unwrap()
            .set_keycode(0, 0, 0x1234);
        let installed = ["audacity".to_owned(), "visual_studio_code".to_owned()]
            .into_iter()
            .collect();
        assert!(settings.provision_builtin_presets(Some(&installed)));
        assert_eq!(settings.layouts.len(), 15); // Default + existing VS Code + 13 other presets.
        assert_eq!(settings.layouts[&existing].layers[0][0], 0x1234);
        assert!(settings
            .layouts
            .values()
            .any(|layout| layout.name == "Audacity" && layout.automatic_switching));
        assert!(settings
            .layouts
            .values()
            .any(|layout| layout.name == "Blender" && !layout.automatic_switching));
        assert!(!settings.provision_builtin_presets(Some(&installed)));
        assert_eq!(settings.layouts.len(), 15);
    }

    #[test]
    fn catalog_failure_still_provisions_profiles_and_recovers_autobinding() {
        let mut unsupported = DeviceApplicationLayouts::default();
        let unchanged = unsupported.clone();
        assert!(!unsupported.provision_builtin_presets(None));
        assert_eq!(unsupported, unchanged, "missing geometry must not grant presets");
        let mut settings = macropad_settings();
        assert!(settings.provision_builtin_presets(None));
        assert_eq!(settings.layouts.len(), 15);
        assert_eq!(settings.pending_builtin_auto_bind.len(), 14);
        let audacity_id = settings
            .layouts
            .values()
            .find(|layout| layout.name == "Audacity")
            .unwrap()
            .id
            .clone();
        settings
            .layouts
            .get_mut(&audacity_id)
            .unwrap()
            .set_keycode(0, 0, 0x1234);
        let restored: DeviceApplicationLayouts =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        settings = restored;
        let found = ["audacity".to_owned()].into_iter().collect();
        assert!(settings.provision_builtin_presets(Some(&found)));
        assert_eq!(settings.pending_builtin_auto_bind.len(), 13);
        assert!(settings.layouts[&audacity_id].automatic_switching);
        assert_eq!(settings.layouts[&audacity_id].layers[0][0], 0x1234);
        assert!(!settings.provision_builtin_presets(Some(&found)));
        let later = ["audacity".to_owned(), "blender".to_owned()]
            .into_iter()
            .collect();
        assert!(settings.provision_builtin_presets(Some(&later)));
        assert_eq!(settings.pending_builtin_auto_bind.len(), 12);
        assert!(settings
            .layouts
            .values()
            .any(|layout| layout.name == "Blender" && layout.automatic_switching));
    }

    #[test]
    fn catalog_upgrade_adds_photoshop_and_only_fills_untouched_second_layers() {
        let presets = builtin_application_layout_presets();
        let obs = presets
            .iter()
            .find(|preset| preset.id == "obs_studio")
            .unwrap();
        let blender = presets
            .iter()
            .find(|preset| preset.id == "blender")
            .unwrap();
        let mut settings = macropad_settings();
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layers[0][9] = 0x1234;
        settings
            .layouts
            .get_mut(DEFAULT_APPLICATION_LAYOUT_ID)
            .unwrap()
            .layers[1][0] = 0x5678;
        let obs_id = settings.create_from_preset(obs);
        let blender_id = settings.create_from_preset(blender);
        settings.layouts.get_mut(&obs_id).unwrap().layers[0][9] = 0x1234;
        settings.layouts.get_mut(&obs_id).unwrap().layers[1] =
            settings.layouts[DEFAULT_APPLICATION_LAYOUT_ID].layers[1].clone();
        settings.layouts.get_mut(&obs_id).unwrap().layer_names[1] =
            default_layer_names()[1].clone();
        settings.layouts.get_mut(&blender_id).unwrap().layers[1][0] = 0x1234;
        settings.builtin_presets_provisioned = true; // Saved by the previous catalog.
        let installed = ["adobe_photoshop".to_owned()].into_iter().collect();

        assert!(settings.provision_builtin_presets(Some(&installed)));
        assert_eq!(settings.layouts[&obs_id].layers[1], obs.layers[1].keycodes);
        assert_eq!(settings.layouts[&blender_id].layers[1][0], 0x1234);
        let photoshop_id = settings
            .layouts
            .values()
            .find(|layout| layout.name == "Adobe Photoshop")
            .unwrap()
            .id
            .clone();
        assert!(settings.layouts[&photoshop_id].automatic_switching);
        assert_eq!(settings.layouts.len(), 11); // Only new catalog entries are provisioned.
        assert!(!settings.provision_builtin_presets(Some(&installed)));
        assert!(settings.remove(&photoshop_id));
        assert!(!settings.provision_builtin_presets(Some(&installed)));
        assert_eq!(settings.layouts.len(), 10);
    }

    #[test]
    fn catalog_revision_four_adds_new_profiles_without_restoring_deleted_ones() {
        let presets = builtin_application_layout_presets_for(ShortcutPlatform::WindowsLinux);
        let code = presets
            .iter()
            .find(|preset| preset.id == "visual_studio_code")
            .unwrap();
        let mut settings = macropad_settings();
        let code_id = settings.create_from_preset(code);
        settings.layouts.get_mut(&code_id).unwrap().layers[0][0] = 0x1234;
        settings.builtin_presets_provisioned = true;
        settings.builtin_presets_catalog_revision = 3;

        assert!(settings.provision_builtin_presets(Some(&Default::default())));
        assert_eq!(settings.layouts.len(), 9); // Default, existing Code, seven new profiles.
        assert_eq!(settings.layouts[&code_id].layers[0][0], 0x1234);
        assert!(!settings
            .layouts
            .values()
            .any(|layout| layout.name == "Adobe Photoshop"));
        assert!(settings
            .layouts
            .values()
            .any(|layout| layout.name == "Google Chrome"));
        assert!(!settings.provision_builtin_presets(Some(&Default::default())));
    }

    #[test]
    fn catalog_revision_five_removes_only_untouched_retired_layouts() {
        let platform = if cfg!(target_os = "macos") {
            ShortcutPlatform::MacOs
        } else {
            ShortcutPlatform::WindowsLinux
        };
        let presets = all_application_layout_presets_for(platform);
        let mut settings = macropad_settings();
        let mut retired_ids = Vec::new();
        for preset in presets
            .iter()
            .filter(|preset| retired_builtin_preset(preset.id))
        {
            retired_ids.push(settings.create_from_preset(preset));
        }
        let edited_id = retired_ids[1].clone();
        settings
            .layouts
            .get_mut(&edited_id)
            .unwrap()
            .set_keycode(0, 0, 0x1234);
        settings.active_layout_id = retired_ids[0].clone();
        settings.editor_layout_id = retired_ids[2].clone();
        settings.builtin_presets_provisioned = true;
        settings.builtin_presets_catalog_revision = 4;

        assert!(settings.provision_builtin_presets(Some(&Default::default())));
        for id in &retired_ids {
            assert_eq!(settings.layouts.contains_key(id), id == &edited_id);
        }
        assert_eq!(settings.active_layout_id, DEFAULT_APPLICATION_LAYOUT_ID);
        assert_eq!(settings.editor_layout_id, DEFAULT_APPLICATION_LAYOUT_ID);
        assert_eq!(settings.layouts[&edited_id].layers[0][0], 0x1234);
        assert!(!settings.provision_builtin_presets(Some(&Default::default())));
    }

    #[test]
    fn catalog_revision_six_removes_blank_streamlabs_but_keeps_customized_layout() {
        let streamlabs = all_application_layout_presets_for(ShortcutPlatform::WindowsLinux)
            .into_iter()
            .find(|preset| preset.id == "streamlabs_desktop")
            .unwrap();
        let mut settings = macropad_settings();
        let blank_id = settings.create_from_preset(&streamlabs);
        let mut customized = settings.clone();
        customized
            .layouts
            .get_mut(&blank_id)
            .unwrap()
            .set_keycode(0, 0, 0x1234);
        customized.builtin_presets_provisioned = true;
        customized.builtin_presets_catalog_revision = 5;
        settings.active_layout_id = blank_id.clone();
        settings.editor_layout_id = blank_id.clone();
        settings.builtin_presets_provisioned = true;
        settings.builtin_presets_catalog_revision = 5;

        assert!(settings.provision_builtin_presets(Some(&Default::default())));
        assert!(!settings.layouts.contains_key(&blank_id));
        assert_eq!(settings.active_layout_id, DEFAULT_APPLICATION_LAYOUT_ID);
        assert_eq!(settings.editor_layout_id, DEFAULT_APPLICATION_LAYOUT_ID);
        assert!(!settings.provision_builtin_presets(Some(&Default::default())));
        assert!(customized.provision_builtin_presets(Some(&Default::default())));
        assert_eq!(customized.layouts[&blank_id].layers[0][0], 0x1234);
        assert!(
            !builtin_application_layout_presets_for(ShortcutPlatform::WindowsLinux)
                .iter()
                .any(|preset| preset.id == "streamlabs_desktop")
        );
    }

    #[test]
    fn catalog_revision_three_adds_third_layer_only_to_stock_profiles() {
        let presets = builtin_application_layout_presets();
        let code = presets
            .iter()
            .find(|preset| preset.id == "visual_studio_code")
            .unwrap();
        let mut settings = macropad_settings();
        let stock_id = settings.create_from_preset(code);
        settings.layouts.get_mut(&stock_id).unwrap().layers[2] = default_keycodes().to_vec();
        settings.layouts.get_mut(&stock_id).unwrap().layer_names[2] =
            default_layer_names()[2].clone();
        settings.builtin_presets_provisioned = true;
        settings.builtin_presets_catalog_revision = 2;
        assert!(settings.provision_builtin_presets(None));
        assert_eq!(
            settings.layouts[&stock_id].layers[2],
            code.layers[2].keycodes
        );

        let mut edited_settings = macropad_settings();
        let edited_id = edited_settings.create_from_preset(code);
        edited_settings.layouts.get_mut(&edited_id).unwrap().layers[2] = default_keycodes().to_vec();
        edited_settings
            .layouts
            .get_mut(&edited_id)
            .unwrap()
            .layer_names[2] = default_layer_names()[2].clone();
        edited_settings.layouts.get_mut(&edited_id).unwrap().layers[1][0] = 0x1234;
        edited_settings.builtin_presets_provisioned = true;
        edited_settings.builtin_presets_catalog_revision = 2;
        assert!(edited_settings.provision_builtin_presets(None));
        assert_eq!(edited_settings.layouts[&edited_id].layers[1][0], 0x1234);
        assert_eq!(
            edited_settings.layouts[&edited_id].layers[2],
            default_keycodes()
        );
    }

    #[test]
    fn encoder_stack_roundtrip_and_wire_packets_keep_selected_actions() {
        let mut layout = ApplicationLayout::default_layout();
        let actions = vec![
            EncoderStackAction {
                name: "Volume".into(),
                counter_clockwise: 0x00AA,
                clockwise: 0x00A9,
            },
            EncoderStackAction {
                name: "Zoom".into(),
                counter_clockwise: 0x0120,
                clockwise: 0x011E,
            },
        ];
        assert!(layout.set_encoder_stack(3, actions.clone()));
        assert!(layout.set_encoder_stack(
            15,
            vec![
                EncoderStackAction {
                    name: "A".into(),
                    counter_clockwise: 4,
                    clockwise: 5
                },
                EncoderStackAction {
                    name: "B".into(),
                    counter_clockwise: 6,
                    clockwise: 7
                },
                EncoderStackAction {
                    name: "C".into(),
                    counter_clockwise: 8,
                    clockwise: 9
                },
                EncoderStackAction {
                    name: "D".into(),
                    counter_clockwise: 10,
                    clockwise: 11
                },
            ]
        ));
        let restored: ApplicationLayout =
            serde_json::from_str(&serde_json::to_string(&layout).unwrap()).unwrap();
        assert_eq!(restored.encoder_stacks[3], actions);
        let packets = ApplicationLayoutSnapshot::from_layout(&restored).packets();
        let base = 1 + APPLICATION_LAYOUT_LAYER_COUNT * 2 + APPLICATION_LAYOUT_LAYER_COUNT;
        let slot0 = &packets[base + 3 * APPLICATION_LAYOUT_STACK_SLOTS];
        let slot1 = &packets[base + 3 * APPLICATION_LAYOUT_STACK_SLOTS + 1];
        assert_eq!(slot0[0], HID_APPLICATION_LAYOUT_ENCODER_STACK);
        assert_eq!((slot0[2], slot0[3], slot0[4]), (3, 0, 2));
        assert_eq!(&slot0[6..10], &[0xAA, 0, 0xA9, 0]);
        assert_eq!(&slot1[10..14], b"Zoom");
        assert_eq!(packets[base + 15 * APPLICATION_LAYOUT_STACK_SLOTS][4], 4);
        assert_eq!(
            ApplicationLayoutSnapshot::deactivate_packet()[0],
            HID_APPLICATION_LAYOUT_DEACTIVATE
        );
    }

    #[test]
    fn stack_actions_never_use_transparent_or_unset_fallback_codes() {
        let mut layout = ApplicationLayout::default_layout();
        assert!(layout.set_encoder_stack(
            0,
            vec![
                EncoderStackAction {
                    name: "Mute".into(),
                    counter_clockwise: 1,
                    clockwise: u16::MAX
                },
                EncoderStackAction {
                    name: "Volume".into(),
                    counter_clockwise: 0xAA,
                    clockwise: 0xA9
                },
            ]
        ));
        assert_eq!(layout.encoder_stacks[0][0].counter_clockwise, 0);
        assert_eq!(layout.encoder_stacks[0][0].clockwise, 0);
    }

    #[test]
    fn protocol_v7_crc_matches_firmware_field_order() {
        let mut layout = ApplicationLayout::default_layout();
        layout.set_encoder_stack(
            2,
            vec![
                EncoderStackAction {
                    name: "Volume".into(),
                    counter_clockwise: 0xA8,
                    clockwise: 0xA9,
                },
                EncoderStackAction {
                    name: "Zoom".into(),
                    counter_clockwise: 0x120,
                    clockwise: 0x11E,
                },
            ],
        );
        let packets = ApplicationLayoutSnapshot::from_layout(&layout).packets();
        let mut bytes = Vec::new();
        for packet in &packets[1..33] {
            bytes.extend_from_slice(&packet[5..5 + usize::from(packet[4]) * 2]);
        }
        for packet in &packets[33..49] {
            bytes.extend_from_slice(&packet[4..19]);
        }
        for layer in 0..APPLICATION_LAYOUT_LAYER_COUNT {
            let first = 49 + layer * APPLICATION_LAYOUT_STACK_SLOTS;
            bytes.push(packets[first][4]);
            for packet in &packets[first..first + APPLICATION_LAYOUT_STACK_SLOTS] {
                bytes.extend_from_slice(&packet[6..10]);
                bytes.push(packet[5]);
                bytes.extend_from_slice(&packet[10..10 + usize::from(packet[5])]);
            }
        }
        bytes.push(packets[0][9]);
        bytes.extend_from_slice(&packets[0][10..10 + usize::from(packets[0][9])]);
        for packet in &packets[113..129] {
            bytes.push(packet[3]);
            bytes.extend_from_slice(&packet[4..4 + usize::from(packet[3])]);
        }
        let mut crc = 0xffffu16;
        for byte in bytes {
            crc ^= u16::from(byte) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x1021
                } else {
                    crc << 1
                };
            }
        }
        assert_eq!(crc.to_le_bytes(), [packets[129][7], packets[129][8]]);
    }

    #[test]
    fn every_bound_builtin_preset_command_has_a_semantic_icon() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::WindowsLinux] {
            for preset in builtin_application_layout_presets_for(platform) {
                for (layer, definition) in preset.layers.iter().enumerate() {
                    for control in (0..9).chain(12..15) {
                        let visual = crate::action_icons::preset_visual(preset.id, layer, control);
                        if definition.keycodes[control] != 0 {
                            assert!(
                                visual >= 12,
                                "{} layer {} control {} is missing an icon",
                                preset.id,
                                layer,
                                control
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn changed_preset_command_loses_its_old_icon_and_visuals_are_transmitted() {
        let preset = builtin_application_layout_presets()
            .into_iter()
            .find(|preset| preset.id == "google_chrome")
            .unwrap();
        let mut settings = macropad_settings();
        let id = settings.create_from_preset(&preset);
        let layout = settings.layouts.get(&id).unwrap();
        let snapshot = ApplicationLayoutSnapshot::from_layout(layout);
        assert_ne!(snapshot.visuals[0][0], 0);
        let packets = snapshot.packets();
        assert_eq!(packets[33][0], HID_APPLICATION_LAYOUT_VISUALS);
        assert_eq!(packets[33][4], snapshot.visuals[0][0]);
        assert_eq!(packets[34][4], snapshot.visuals[1][0]);
        let layout = settings.layouts.get_mut(&id).unwrap();
        layout.set_keycode(0, 0, 0x1234);
        let updated = ApplicationLayoutSnapshot::from_layout(layout);
        assert_eq!(updated.visuals[0][0], 0);
        assert_ne!(updated.visuals[0][1], 0);
        assert_ne!(
            updated.packets().last().unwrap()[7..9],
            packets.last().unwrap()[7..9]
        );
    }

    #[test]
    fn audacity_zoom_direction_is_out_then_in_on_both_platforms() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::WindowsLinux] {
            let preset = builtin_application_layout_presets_for(platform)
                .into_iter()
                .find(|preset| preset.id == "audacity")
                .unwrap();
            let primary = if platform == ShortcutPlatform::MacOs {
                MOD_GUI
            } else {
                MOD_CTRL
            };
            assert_eq!(preset.layers[0].keycodes[13], chord(primary, 0x0020)); // Ctrl/Cmd+3 zoom out
            assert_eq!(preset.layers[0].keycodes[14], chord(primary, 0x001E)); // Ctrl/Cmd+1 zoom in
        }
    }

    #[test]
    fn built_in_presets_do_not_match_each_other() {
        let presets = builtin_application_layout_presets_for(ShortcutPlatform::WindowsLinux);
        for (index, left) in presets.iter().enumerate() {
            for right in presets.iter().skip(index + 1) {
                assert!(
                    !application_identities_match(
                        std::iter::once(left.executable).chain(left.identities.iter().copied()),
                        std::iter::once(right.executable).chain(right.identities.iter().copied()),
                    ),
                    "{} incorrectly matches {}",
                    left.id,
                    right.id,
                );
            }
        }
    }

    #[test]
    fn built_in_presets_use_only_the_layers_their_commands_need() {
        let presets = builtin_application_layout_presets_for(ShortcutPlatform::WindowsLinux);
        assert_eq!(presets.len(), 14);
        assert!(presets.iter().any(|preset| preset.id == "obs_studio"));

        let ids = presets
            .iter()
            .map(|preset| preset.id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids.len(), presets.len());
        for preset in &presets {
            let expected = if matches!(
                preset.id,
                "visual_studio_code"
                    | "blender"
                    | "figma"
                    | "adobe_photoshop"
                    | "adobe_premiere_pro"
                    | "adobe_illustrator"
                    | "visual_studio"
                    | "intellij_idea"
                    | "pycharm"
            ) {
                3
            } else {
                2
            };
            assert_eq!(preset.layers.len(), expected, "{}", preset.id);
            for layer in &preset.layers {
                assert!(layer.keycodes[..9]
                    .iter()
                    .all(|keycode| *keycode != APPLICATION_LAYOUT_UNSET_KEYCODE));
                assert_eq!(
                    &layer.keycodes[9..12],
                    &[APPLICATION_LAYOUT_UNSET_KEYCODE; 3],
                    "{} must leave the stock bottom row available",
                    preset.id
                );
                assert!(layer.keycodes[12..]
                    .iter()
                    .all(|keycode| *keycode != APPLICATION_LAYOUT_UNSET_KEYCODE));
            }
        }
    }

    #[test]
    fn presets_use_command_on_macos_and_ctrl_elsewhere() {
        let mac = builtin_application_layout_presets_for(ShortcutPlatform::MacOs);
        let other = builtin_application_layout_presets_for(ShortcutPlatform::WindowsLinux);
        let mac_code = mac
            .iter()
            .find(|preset| preset.id == "visual_studio_code")
            .unwrap();
        let other_code = other
            .iter()
            .find(|preset| preset.id == "visual_studio_code")
            .unwrap();
        for code in [mac_code, other_code] {
            assert_eq!(code.layers[0].keycodes[2], MOD_CTRL | 0x0035);
            assert_eq!(code.layers[0].keycodes[13], MOD_CTRL | MOD_SHIFT | 0x002B);
            assert_eq!(code.layers[0].keycodes[14], MOD_CTRL | 0x002B);
        }

        for (presets, modifier) in [(&mac, MOD_GUI), (&other, MOD_CTRL)] {
            let figma = presets.iter().find(|preset| preset.id == "figma").unwrap();
            assert_eq!(figma.layers[0].keycodes[13], modifier | 0x002D);
            assert_eq!(figma.layers[0].keycodes[14], modifier | MOD_SHIFT | 0x002E);
            let firefox = presets
                .iter()
                .find(|preset| preset.id == "firefox")
                .unwrap();
            assert_eq!(firefox.layers[0].keycodes[7], MOD_CTRL | MOD_SHIFT | 0x002B);
            assert_eq!(firefox.layers[0].keycodes[8], MOD_CTRL | 0x002B);
        }

        let other_obs = other
            .iter()
            .find(|preset| preset.id == "obs_studio")
            .unwrap();
        assert_eq!(
            other_obs.layers[0].keycodes[1],
            MOD_CTRL | MOD_SHIFT | 0x001D
        );

        let mac_audacity = mac.iter().find(|preset| preset.id == "audacity").unwrap();
        let other_audacity = other.iter().find(|preset| preset.id == "audacity").unwrap();
        assert_eq!(mac_audacity.layers[0].keycodes[8], MOD_GUI | 0x001C);
        assert_eq!(other_audacity.layers[0].keycodes[8], MOD_CTRL | 0x001C);
        assert!(!other_audacity.layers[0].keycodes[..9].contains(&0x0015));

        let mac_firefox = mac.iter().find(|preset| preset.id == "firefox").unwrap();
        let other_firefox = other.iter().find(|preset| preset.id == "firefox").unwrap();
        assert_eq!(mac_firefox.layers[0].keycodes[3], MOD_GUI | 0x002F);
        assert_eq!(mac_firefox.layers[0].keycodes[4], MOD_GUI | 0x0030);
        assert_eq!(other_firefox.layers[0].keycodes[3], MOD_ALT | 0x0050);
        assert_eq!(other_firefox.layers[0].keycodes[4], MOD_ALT | 0x004F);
    }

    #[test]
    fn all_builtin_application_presets_have_a_category() {
        for preset in builtin_application_layout_presets() {
            assert_ne!(
                ApplicationLayoutCategory::for_preset_id(preset.id),
                ApplicationLayoutCategory::Other,
                "builtin preset {} must have a category",
                preset.id
            );
        }
        assert_eq!(
            ApplicationLayoutCategory::for_preset_id("unknown_app"),
            ApplicationLayoutCategory::Other
        );
    }

    #[test]
    fn category_override_is_optional_for_legacy_layouts_and_persists() {
        let mut settings = DeviceApplicationLayouts::default();
        let id = settings.create_for_application(&app("firefox", "Firefox"));
        let legacy = serde_json::to_value(&settings).unwrap();
        assert!(legacy["layouts"][&id].get("category").is_none());
        let mut restored: DeviceApplicationLayouts = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.layouts[&id].category, None);
        assert_eq!(
            restored.layouts[DEFAULT_APPLICATION_LAYOUT_ID].category,
            None
        );

        let revision = restored.layouts[&id].revision;
        assert!(!restored.set_layout_category(
            DEFAULT_APPLICATION_LAYOUT_ID,
            ApplicationLayoutCategory::Audio
        ));
        assert!(!restored.set_layout_category("missing", ApplicationLayoutCategory::Audio));
        assert!(restored.set_layout_category(&id, ApplicationLayoutCategory::Audio));
        assert_eq!(restored.layouts[&id].revision, revision + 1);
        assert!(!restored.set_layout_category(&id, ApplicationLayoutCategory::Audio));
        assert_eq!(restored.layouts[&id].revision, revision + 1);
        let json = serde_json::to_value(&restored).unwrap();
        assert_eq!(json["layouts"][&id]["category"], "audio");
        assert!(json["layouts"][DEFAULT_APPLICATION_LAYOUT_ID]
            .get("category")
            .is_none());
        let round_trip: DeviceApplicationLayouts = serde_json::from_value(json).unwrap();
        assert_eq!(
            round_trip.layouts[&id].category,
            Some(ApplicationLayoutCategory::Audio)
        );
        assert_eq!(round_trip.layouts[&id].revision, revision + 1);
    }

    #[test]
    fn editable_categories_keep_stable_ids_and_reassign_on_delete() {
        let mut settings = DeviceApplicationLayouts::default();
        let firefox = settings.create_for_application(&app("firefox", "Firefox"));
        let editor = settings.create_for_application(&app("code", "Code"));
        assert_eq!(
            settings.category_id_for_layout(&settings.layouts[&firefox]),
            "browsers"
        );
        assert!(!settings.remove_category("other"));
        let id = settings.create_category("Work").expect("new category");
        assert!(!settings.create_category("  work ").is_some());
        assert!(settings.set_layout_category_id(&firefox, &id));
        assert!(settings.rename_category(&id, "Projects"));
        let json = serde_json::to_string(&settings).unwrap();
        let mut restored: DeviceApplicationLayouts = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.category_names[&id], "Projects");
        assert_eq!(
            restored.category_id_for_layout(&restored.layouts[&firefox]),
            id
        );
        assert!(restored.remove_category(&id));
        assert_eq!(
            restored.category_id_for_layout(&restored.layouts[&firefox]),
            "other"
        );
        assert!(!restored.category_exists(&id));
        let next = restored.create_category("New").unwrap();
        assert_ne!(next, id);
        assert!(restored.remove_category("development"));
        assert_eq!(
            restored.category_id_for_layout(&restored.layouts[&editor]),
            "other"
        );
        assert!(restored.removed_categories.contains("development"));
        let json = serde_json::to_string(&restored).unwrap();
        let round_trip: DeviceApplicationLayouts = serde_json::from_str(&json).unwrap();
        assert!(!round_trip.category_exists("development"));
        assert_eq!(
            round_trip.category_id_for_layout(&round_trip.layouts[&editor]),
            "other"
        );
    }
}
