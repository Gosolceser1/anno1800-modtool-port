//! Loading a building and showing it in the controls (60261-60575).

use super::*;

/// `GETEFFECTLISTS` 47450-47471: scan `EditorFiles/_lEffects/*.xml` for
/// `<GUID>{object_guid}</GUID>` and return the effect-list GUIDs.
pub(super) fn get_effect_lists(editor_files: Option<&Path>, object_guid: &str) -> Vec<String> {
    let Some(editor_files) = editor_files else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(editor_files.join("_lEffects")) else {
        return Vec::new();
    };
    let needle = format!("<GUID>{object_guid}</GUID>");
    let mut lists = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = modtool_core::autoit::read_text(entry.path()) else {
            continue;
        };
        if contents.lines().any(|line| line.contains(&needle))
            && let Some((guid, _)) = parse_list_file_name(&name)
            && !lists.contains(&guid)
        {
            lists.push(guid);
        }
    }
    lists
}

impl PublicApp {
    /// `LOADPUBLICXML` (60261)
    pub(super) fn load_record(&mut self, record: usize) -> bool {
        let _wait = WaitCursor::new();
        let Some(loaded) = self.loaded.as_ref() else {
            return false;
        };
        let guid = loaded.catalog.assets[record].guid.clone();
        let read = || -> Result<(String, PublicModel), String> {
            let (document, node) = asset_copy(loaded, &guid)?;
            let mut xml =
                serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
            let mut model = PublicModel::load(&document, node);
            if model.template == "Shipyard"
                && crate::program::paths::uses_home()
                && let Some(patched) = add_installed_ships(
                    &xml,
                    &guid,
                    &crate::program::paths::game_dir(&self.resources),
                )
            {
                let document = Document::parse(&patched).map_err(|error| error.to_string())?;
                let node = document.root_element().ok_or("empty asset")?;
                model = PublicModel::load(&document, node);
                xml = patched;
            }
            Ok((xml, model))
        };
        let (asset_xml, model) = match read() {
            Ok(read) => read,
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                return false;
            }
        };
        write_current_asset(&self.resources, &guid, &asset_xml);
        self.show_building(model, asset_xml);
        true
    }

    /// `__LOADPUBLICXML` (60305) and the steps after it.
    pub(super) fn show_building(&mut self, mut model: PublicModel, asset_xml: String) {
        let guid = model.guid.clone();
        let editor_files = self.resources.editor_files.clone();
        let mut own_texts = Vec::new();
        if model.description_guid.is_empty()
            && let Some(loaded) = self.loaded.as_ref()
        {
            // 60521
            let used: Vec<u32> = guid.parse().into_iter().collect();
            model.description_guid = free_guid_with_extra(loaded, self.allocator.as_ref(), &used);
            self.texts.insert(&model.description_guid, "");
            own_texts.push(model.description_guid.clone());
        }
        let name = self.texts.text_for_id(&guid);
        if !name.is_empty() && name != guid {
            model.name = name;
        }
        self.trigger = crate::editors::trigger_panel::before_search(&self.form);
        if crate::program::paths::uses_home()
            && let Some(trigger) = save_tools::find_triggers(
                self.form.hwnd,
                self.lang,
                &self.resources,
                &self.texts,
                &guid,
                &self.trigger,
                AssetPoolScope::Default,
                false,
            )
        {
            self.trigger = trigger;
        }
        let mut menus = self
            .loaded
            .as_ref()
            .map(|loaded| {
                let files = editor_files.as_deref();
                menu_use(loaded, files, &guid, false, &self.texts, self.lang).rows
            })
            .unwrap_or_default();
        let mut effects = get_effect_lists(editor_files.as_deref(), &guid);
        // LOADMODTOOLDATA (48852)
        let block = save_tools::load_modtool_block(editor_files.as_deref(), &guid);
        if let Some(block) = &block {
            save_tools::show_modtool_block(&self.form, self.lang, block);
            if let Some(state) = &block.data.trigger_state {
                self.trigger = trigger_state_from_output(state, &self.texts);
                self.trigger.bind = crate::editors::trigger_panel::bound();
            }
            if let Some(regions) = &block.data.regions {
                model.regions = RegionSet::from_region_string(regions);
            }
            if block.data.menu_string.is_some() {
                menus = block
                    .menu
                    .iter()
                    .map(|entry| {
                        menu_panel::row(
                            &entry.menu,
                            &entry.entry,
                            InsertMode::from_flag(entry.mode),
                            entry.position.max(0) as usize,
                            &self.texts,
                            self.lang,
                        )
                    })
                    .collect();
            }
            if !block.data.effect_lists.is_empty() {
                effects = block.data.effect_lists.clone();
            }
        }
        // 60547-60559: the object itself when no model is known
        let model_guid = self
            .loaded
            .as_ref()
            .filter(|_| !model.model_file.is_empty())
            .and_then(|loaded| {
                model_guid_for_file(loaded, editor_files.as_deref(), &model.model_file)
            })
            .unwrap_or_else(|| guid.clone());

        self.current_icon = None;
        self.yard_start = 0;
        self.yard_selected = None;
        self.building = Some(Building {
            parked_workforce: Default::default(),
            asset_xml,
            source_guid: guid.clone(),
            template: model.template.clone(),
            module: model.module.clone(),
            icon: if !model.icon.is_empty() || model.output.is_empty() {
                model.icon.clone()
            } else {
                // 60435: power plants and heaters without a picture of their own
                self.icons().icon_name(&model.output).unwrap_or_default()
            },
            ships: model.ships.clone(),
            loaded_ships: model.ships.clone(),
            loaded_description: String::new(),
            own_texts,
        });
        self.show(&model);
        self.set_model_guid(&model_guid);
        self.set_sound(&guid);
        self.show_effects(&effects);
        let description = self.texts.text_for_id(&model.description_guid);
        self.form.set_text("$IDESC", &description);
        let shown = self.form.text("$IDESC");
        if let Some(building) = self.building.as_mut() {
            building.loaded_description = shown;
        }
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.check_resolver();
        self.show_family(&model.template);
        self.menu_panel = MenuPanel::default();
        self.with_panel(|panel, host| panel.public_loaded(host, &menus));
        self.bound_once = true;
        if crate::program::paths::uses_home() {
            let home = crate::program::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Public, &guid);
        }
        self.load_quick_state();
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        let _ = drain_events();
        crate::windows::model_viewer::show_object(&self.resources, &self.texts, &guid, 6);
        self.add_to_history(&guid);
    }

    /// Write `model` into the controls.
    pub(super) fn show(&mut self, model: &PublicModel) {
        let form = &self.form;
        let name_and_guid = |guid: &str| format!("{} ({guid})", self.texts.text_for_id(guid));
        show_guid(&self.form, &model.guid);
        form.set_text("$INAME", &model.name);
        form.set_text("$IGUID_D", &model.description_guid);
        form.set_text("$BTTEMPLATE", &model.template);
        form.set_text("$BTOBJID", "");
        let regions = model.regions;
        let checked = [
            regions.moderate,
            regions.colony01,
            regions.arctic,
            regions.africa,
        ];
        for (var, on) in REGIONS.into_iter().zip(checked) {
            form.set_checked(var, on);
        }
        form.combo_select("$CBTERRAINTYPE", model.terrain as usize);
        form.set_enabled_var("$CADDDECAL", model.terrain != TerrainType::Terrain);
        form.set_checked("$CADDDECAL", model.decals);
        for (index, cost) in model.costs.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IINGREDIENTGUID{number}"), &cost.guid);
            form.set_text(&format!("$IAMOUNT{number}"), &cost.amount);
        }
        for (index, cost) in model.maintenance.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$IMAINTENANCEGUID{number}"), &cost.guid);
            form.set_text(&format!("$IMAINTENANCEAMOUNT{number}"), &cost.amount);
        }
        form.set_text("$BTCHOOSEINFLUENCECOSTTYPE", &model.influence_type);
        form.set_text("$IINFLUENCECOSTPOINTS", &model.influence_points);
        for (index, text) in model.warehouse.iter().enumerate() {
            form.set_text(&format!("$IWAREHOUSE{}", index + 1), text);
        }
        for (button, hidden, guid) in [
            ("$IPICKINGASSET", "$IPICKINGASSETGUID", &model.picking_asset),
            (
                "$IWAREHOUSEUPGRADE",
                "$IWAREHOUSEUPGRADEGUID",
                &model.upgrade,
            ),
        ] {
            form.set_text(hidden, guid);
            if guid.is_empty() {
                form.set_text(button, "---");
                form.update_tip(button, "");
            } else {
                form.set_text(button, &self.texts.text_for_id(guid));
                form.update_tip(button, &name_and_guid(guid));
            }
        }
        form.set_text("$IFULLSATISFACTIONDISTANCE", &model.full_distance);
        form.set_text("$INOSATISFACTIONDISTANCE", &model.no_distance);
        form.set_checked("$CWAREHOUSE3", model.overlap);
        form.set_text("$IOUTPUTGUID", &model.output);
        form.set_text("$BTINPUT1", &model.input_amount);
        form.set_text("$BTSTORAGE1", &model.storage_amount);
        form.set_text("$IOUTPUTPOWERGUID", &model.output_power);
        form.set_text("$IRESOLVERCOUNT", &model.resolver_count);
        for (index, service) in model.services.iter().enumerate() {
            let number = index + 1;
            form.set_text(&format!("$BTSERVICEVALUE{number}"), &service.value);
            form.set_text(&format!("$BTSERVICEDISTANCE{number}"), &service.distance);
        }
        form.set_checked("$CNEEDSPOWER", model.needs_power);
        self.resolver = model.resolver;
        self.draw_pictures();
    }

    /// Draw every picture button from the GUID that belongs to it.
    pub(super) fn draw_pictures(&self) {
        let form = &self.form;
        let icons = self.icons();
        let pairs = (1..=6)
            .map(|n| (format!("$BTINGREDIENT{n}"), format!("$IINGREDIENTGUID{n}")))
            .chain((1..=2).map(|n| {
                (
                    format!("$BTMAINTENANCE{n}"),
                    format!("$IMAINTENANCEGUID{n}"),
                )
            }))
            .chain([
                ("$BTOUTPUT".to_owned(), "$IOUTPUTGUID".to_owned()),
                ("$BTOUTPUTPOWER".to_owned(), "$IOUTPUTPOWERGUID".to_owned()),
            ]);
        for (button, hidden) in pairs {
            let guid = form.text(&hidden);
            if guid.is_empty() {
                icons.set_res_png(form, &button, DEFAULT_BACKDROP);
                form.set_text(&button, "");
                form.update_tip(&button, "");
            } else {
                icons.set_png(form, &button, &guid, DEFAULT_BACKDROP);
            }
        }
        let power = form.text("$IOUTPUTPOWERGUID");
        let (title, name) = if power.is_empty() {
            Default::default()
        } else {
            let title = translate(self.lang, "PublicServiceOutputs");
            (title, self.texts.text_for_id(&power))
        };
        form.set_text("$LBLOUTPUTPOWER_TEXT1", &title);
        form.set_text("$LBLOUTPUTPOWER_TEXT2", &name);
        let icon = self.current_icon_path().unwrap_or_default();
        icons.update_icon(form, &icon, DEFAULT_BACKDROP);
        self.draw_shipyard();
    }

    /// Read the controls (`SAVEPUBLIC`, 60688-60985).
    pub(super) fn read_form(&self) -> Option<PublicModel> {
        let building = self.building.as_ref()?;
        let form = &self.form;
        let text = |var: &str| form.text(var).trim().to_owned();
        let numbered = |var: &str, index: usize| text(&format!("{var}{}", index + 1));
        Some(PublicModel {
            guid: text("$IGUID"),
            template: building.template.clone(),
            name: form.text("$INAME"),
            description_guid: text("$IGUID_D"),
            icon: building.icon.clone(),
            model_file: String::new(),
            regions: self.regions(),
            terrain: match form.combo_selected("$CBTERRAINTYPE") {
                Some(1) => TerrainType::Coast,
                Some(2) => TerrainType::WaterExcludingCoast,
                Some(3) => TerrainType::WaterIncludingCoast,
                _ => TerrainType::Terrain,
            },
            decals: form.is_checked("$CADDDECAL"),
            influence_type: text("$BTCHOOSEINFLUENCECOSTTYPE"),
            influence_points: text("$IINFLUENCECOSTPOINTS"),
            costs: std::array::from_fn(|index| Amount {
                guid: numbered("$IINGREDIENTGUID", index),
                amount: numbered("$IAMOUNT", index),
            }),
            maintenance: std::array::from_fn(|index| Amount {
                guid: numbered("$IMAINTENANCEGUID", index),
                amount: numbered("$IMAINTENANCEAMOUNT", index),
            }),
            warehouse: std::array::from_fn(|index| numbered("$IWAREHOUSE", index)),
            picking_asset: text("$IPICKINGASSETGUID"),
            upgrade: text("$IWAREHOUSEUPGRADEGUID"),
            full_distance: text("$IFULLSATISFACTIONDISTANCE"),
            no_distance: text("$INOSATISFACTIONDISTANCE"),
            overlap: form.is_checked("$CWAREHOUSE3"),
            output: text("$IOUTPUTGUID"),
            input_amount: text("$BTINPUT1"),
            storage_amount: text("$BTSTORAGE1"),
            output_power: text("$IOUTPUTPOWERGUID"),
            resolver: self.resolver,
            resolver_count: text("$IRESOLVERCOUNT"),
            services: std::array::from_fn(|index| Influence {
                value: numbered("$BTSERVICEVALUE", index),
                distance: numbered("$BTSERVICEDISTANCE", index),
            }),
            ships: building.ships.clone(),
            needs_power: form.is_checked("$CNEEDSPOWER"),
            module: building.module.clone(),
        })
    }

    pub(super) fn guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    pub(super) fn regions(&self) -> RegionSet {
        let [moderate, colony01, arctic, africa] = REGIONS.map(|var| self.form.is_checked(var));
        RegionSet {
            moderate,
            colony01,
            arctic,
            africa,
        }
    }

    pub(super) fn set_model_guid(&self, guid: &str) {
        self.form
            .set_text("$BTMODEL", &self.texts.text_for_id(guid));
        self.form.set_text("$IMODELGUID", guid);
        self.form.update_tip("$BTMODEL", guid);
    }

    pub(super) fn set_sound(&self, guid: &str) {
        self.form
            .set_text("$BTSOUND", &self.texts.text_for_id(guid));
        self.form.set_text("$ISOUNDGUID", guid);
    }

    pub(super) fn show_effects(&self, guids: &[String]) {
        self.form.listview_clear("$LTARGETLIST");
        self.add_effects(guids);
    }

    pub(super) fn add_effects(&self, guids: &[String]) {
        for guid in guids {
            let row = [self.texts.text_for_id(guid), guid.clone()];
            self.form.listview_add_row("$LTARGETLIST", &row);
        }
    }

    /// `UPDATEPUBLICGUI` (59997): show the controls of this kind of building.
    pub(super) fn show_family(&self, template: &str) {
        use PublicFamily::*;
        let form = &self.form;
        let family = PublicFamily::of(template);
        let show = |on: bool, vars: &[&str]| {
            for var in vars {
                form.set_visible_var(var, on);
            }
        };
        let label = |var: &str, text: &str| {
            let text = if text.is_empty() {
                String::new()
            } else {
                translate(self.lang, text)
            };
            form.set_text(var, &text);
        };
        let storage = matches!(family, Pier | Warehouse);
        let supplied = matches!(family, Powerplant | Heater);
        show(
            false,
            &[
                "$LBLWAREHOUSE4",
                "$IWAREHOUSE4",
                "$CWAREHOUSE4",
                "$LBLWAREHOUSE6",
                "$IWAREHOUSE6",
            ],
        );
        show(
            storage,
            &[
                "$LBLWAREHOUSE1",
                "$IWAREHOUSE1",
                "$LBLWAREHOUSE2",
                "$IWAREHOUSE2",
                "$IWAREHOUSE3",
                "$LBLWAREHOUSEUPGRADE",
                "$IWAREHOUSEUPGRADE",
                "$IWAREHOUSENEXT",
                "$LBLPICKINGASSET",
                "$IPICKINGASSET",
                "$IPICKINGASSETLOAD",
            ],
        );
        show(storage || family == Guildhouse, &["$LBLWAREHOUSE3"]);
        show(family == Guildhouse, &["$CWAREHOUSE3"]);
        show(
            storage || matches!(family, Culture | Guildhouse),
            &["$PCULTURE"],
        );
        show(
            matches!(family, Culture | Service | Powerplant | Guildhouse | Heater),
            &["$LBLFULLSATISFACTIONDISTANCE", "$IFULLSATISFACTIONDISTANCE"],
        );
        show(
            matches!(family, Culture | Service | Powerplant | Guildhouse),
            &["$LBLNOSATISFACTIONDISTANCE", "$INOSATISFACTIONDISTANCE"],
        );
        show(
            matches!(family, Service | Powerplant | Guildhouse | Heater),
            &["$LBLDISTANCE"],
        );
        show(
            family == Institution,
            &[
                "$LBLRESOLVER",
                "$CPOLICE",
                "$CHOSPITAL",
                "$CFIRE",
                "$CPOLAR",
                "$LBLRESOLVERCOUNT",
                "$IRESOLVERCOUNT",
                "$BTSERVICEDISTANCE0",
                "$BTSERVICEVALUE0",
            ],
        );
        for number in 1..=5 {
            for var in ["$LBLSERVICE", "$BTSERVICEDISTANCE", "$BTSERVICEVALUE"] {
                form.set_visible_var(&format!("{var}{number}"), family == Institution);
            }
        }
        show(supplied, &["$BTINPUT1", "$BTSTORAGE1"]);
        show(supplied || family == Service, &["$BTOUTPUT"]);
        show(
            family == Powerplant,
            &[
                "$LBLOUTPUTPOWER",
                "$LBLOUTPUTPOWER_TEXT1",
                "$LBLOUTPUTPOWER_TEXT2",
                "$BTOUTPUTPOWER",
            ],
        );
        // SHOWASSEMBLY (74772)
        let yard = family == Shipyard;
        show(
            yard,
            &[
                "$LBYARD",
                "$BTRESTOREYARD",
                "$BTSHIPYARDUP",
                "$BTSHIPYARDDOWN",
                "$CNEEDSPOWER",
            ],
        );
        for index in 0..CELLS {
            form.set_visible_var(&format!("$SHIPYARD[{index}]"), yard);
        }
        // FARMSHOWEFFECTSLIST (66140)
        show(
            family != Research,
            &[
                "$G_EFF_LABEL",
                "$BTTARGETCLEAR",
                "$BTTARGETDEL",
                "$BTTARGETDEF",
                "$BTPEEK",
                "$BTADDTARGETGROUP",
                "$BTHELPTARGETLIST",
                "$LTARGETLIST",
            ],
        );

        let effect = match family {
            Pier | Warehouse => "Warehouse",
            Culture => "Modules",
            Institution | Service => "Effect",
            Powerplant | Heater => "Inputs",
            _ => "",
        };
        show(!effect.is_empty(), &["$EFFLABEL"]);
        label("$EFFLABEL", effect);
        let (full, none) = match family {
            Service | Powerplant => ("Full satisfaction range", "Satisfaction range"),
            Guildhouse => ("Item effect range", "Socket count (max. 4)"),
            Heater => ("Heat range", "Connecting elements"),
            _ => ("Module build radius", "Connecting elements"),
        };
        label("$LBLFULLSATISFACTIONDISTANCE", full);
        label("$LBLNOSATISFACTIONDISTANCE", none);
        let (full, none) = if family == Culture {
            (
                "Values greater 0 mean unrestricted placement of modules within radius.",
                "Max. number of connecting elements.",
            )
        } else {
            ("", "")
        };
        for (var, tip) in [
            ("$IFULLSATISFACTIONDISTANCE", full),
            ("$INOSATISFACTIONDISTANCE", none),
        ] {
            let tip = if tip.is_empty() {
                String::new()
            } else {
                translate(self.lang, tip)
            };
            form.update_tip(var, &tip);
        }
        label(
            "$LBLDISTANCE",
            if family == Guildhouse {
                "Properties"
            } else {
                "Service distance"
            },
        );
        // The original keeps "Allow overlapping" for a warehouse loaded later.
        label(
            "$LBLWAREHOUSE3",
            if family == Guildhouse {
                "Allow overlapping"
            } else {
                "Current tier"
            },
        );
        if storage {
            let (first, second) = if family == Pier {
                ("Loading speed", "Piers")
            } else {
                ("Storage bonus", "Processing queue")
            };
            label("$LBLWAREHOUSE1", first);
            label("$LBLWAREHOUSE2", second);
        }
        let queue =
            !template.contains("HarborDepot") && !template.contains("DocklandStorageModule");
        form.set_enabled_var("$LBLWAREHOUSE2", queue);
        form.set_enabled_var("$IWAREHOUSE2", queue);
        let module = self
            .building
            .as_ref()
            .map_or("", |building| &building.module);
        let picture = match family {
            Warehouse if queue => "bk_pbl_warehouse.bmp",
            Pier | Warehouse => "bk_pbl_harbordepot.bmp",
            Culture if module == "100454" => "bk_cul_museum.bmp",
            Culture if module == "111104" => "bk_cul_botanic.bmp",
            Culture => "bk_cul_zoo.bmp",
            Guildhouse => "bk_guildhouse.bmp",
            _ => return,
        };
        form.set_image("$PCULTURE", &self.resources, picture);
    }

    pub(super) fn bind_default(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Public))
            .unwrap_or_else(|| DEFAULT_PUBLIC_GUID.to_owned());
        let record = loaded
            .find_object(&requested)
            .or_else(|| loaded.find_object(DEFAULT_PUBLIC_GUID))
            .or_else(|| {
                loaded
                    .catalog
                    .assets
                    .iter()
                    .position(|asset| PublicFamily::of(&asset.template) != PublicFamily::Other)
            });
        if let Some(record) = record {
            self.load_record(record);
        }
    }
}
