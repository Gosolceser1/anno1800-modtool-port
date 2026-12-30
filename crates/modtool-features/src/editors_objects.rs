//! AutoIt Item, Ship/Vehicle and Public editor load/save backend port.
//!
//! Authoritative source: `_research/autoit/AssetEditor.decoded.au3`
//! (SHA-256 `0D2723C6…EF22F716`); the 5.55 delta does not change any function
//! in these three editor areas except the Docklands trade-route code
//! (`SAVETRADEROUTE`/`LOADTRADEROUTE`, owned by the Docklands backend).  Line
//! numbers below refer to the recovered 5.5 source.
//!
//! This module ports the *data* backend of the three object editors:
//! parsing an `<Asset>` subtree into a typed editor model (with a frozen
//! baseline for changed-field detection), zeroing/reset templates, helper
//! data structures and surgical DOM patching for saving.  Native Win32
//! controls, modal dialogs, icon painting, the main event loops and the
//! mod-packaging pipeline are out of scope here and are listed at the end of
//! this header.
//!
//! # Function map
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `ZEROITEM` | 52718–52880 | [`zero_item`], [`ItemEditor::new`] |
//! | `LOADITEMXML` | 49395–49436 | [`ItemEditor::load`], [`ItemEditor::load_with_pools`] |
//! | `LOADITEMXML_INTERNAL` | 49437–50082 | [`ItemEditor::load_with_pools`] (field parser), [`ItemEditor::nate_controls_enabled`], [`ItemEditor::expedition_display`] |
//! | `SAVEITEM` | 56331–57265 | [`ItemEditor::save`], [`ItemEditor::render_new_asset`], [`item_origin_modops`], [`reward_pool_asset`] |
//! | `GETOBJECTPERCENT` | 55646–55711 | [`ObjectPercent`] (dialog state/confirmation, no widgets) |
//! | `GETOBJECTREPLACE` | 55712–55785 | [`ObjectReplace`] (dialog state/confirmation, no widgets) |
//! | `ITEMHANDLECALC` | 66764–66790 | [`item_handle_calc`] |
//! | `EFFECTLISTTOARRAY` | 68054–68122 | [`effect_list_asset`] (Asset XML + GUID builder), [`effect_list_modop`] |
//! | `ITEMFILLDICT` | 72670–72689 | [`parse_item_dict`] |
//! | `SCOLONSTRINGTOLISTVIEW` | 49348–49370 | [`SemicolonRows`], [`parse_semicolon_rows`], [`parse_target_rows`], [`parse_origin_rows`] |
//! | `PASSIVETRADESTRINGTOLISTVIEW` | 49371–49378 | [`passive_trade_rows`] |
//! | `HANDLENATECONTROL` | 72697–72711 | [`nate_controls_enabled`], [`ItemEditor::nate_controls_enabled`] |
//! | `SETEXPEDITION` | 49320–49334 | [`resolve_expedition_selection`] |
//! | `ZEROVEHICLE` | 58863–58912 | [`zero_vehicle`], [`VehicleEditor::new`] |
//! | `UPDATEAUTOCARGO` | 58913–58926 | [`VehicleEditor::update_auto_cargo`] |
//! | `LOADVEHICLEXML` | 58927–58959 | [`VehicleEditor::load`] |
//! | `__LOADVEHICLEXML` | 58960–59118 | [`VehicleEditor::load`] (field parser) |
//! | `SAVEVEHICLE` | 59389–59602 | [`VehicleEditor::save`], [`VehicleEditor::render_new_asset`] |
//! | `LOADSHIPYARDS` | 59157–59172 | [`ShipyardState::load`], [`ShipyardState::from_asset`] |
//! | `XMLSAVESHIPYARDS` | 59173–59214 | [`ShipyardState::reposition_modops`] |
//! | `SAVESHIPYARDS` | 59215–59238 | [`ShipyardState::replace_modops`] |
//! | `GETDLCDEPENDENCY` | 59613–59634 | [`dlc_dependency_from_paths`], [`dlc_dependency_of_asset`], [`VehicleEditor::dlc_dependencies`] |
//! | `SAVESKINS` | 59635–59689 | [`SkinAssetInfo::from_document`], [`merge_skin_assets`], [`sanitize_skin_assets`] |
//! | `SETVEHICLEWALKING` | 59793–59835 | [`VehicleEditor::save`] (walking/attacker/attackable patch) |
//! | `XMLREADEXPEDITION` | 61446–61470 | [`ExpeditionFields::from_values`], [`ExpeditionFields::display_attributes`] |
//! | `SHIPYARDSELECT` | 61471–61485 | [`ShipyardState::load`] |
//! | `SHIPYARDDRAW` | 61486–61509 | [`ShipyardState::grid`] |
//! | `LISTSHIPYARDMODS` | 73503–73532 | [`list_shipyard_mods`] |
//! | `RESETGLOBALSETTINGS` | 73540–73551 | [`GlobalTradeSettings::defaults`] |
//! | `RESETPUBLICSETTINGS` | 59119–59156 | [`PublicSettingsReset::defaults`] |
//! | `ZEROPUBLIC` | 59959–59996 | [`zero_public`], [`PublicEditor::new`] |
//! | `UPDATEPUBLICGUI` | 59997–60208 | [`PublicUiProfile::for_template`], [`PublicFamily::of`] |
//! | `LOADPUBLICXML` | 60261–60304 | [`PublicEditor::load`], [`PublicEditor::load_with_lookup`] |
//! | `__LOADPUBLICXML` | 60305–60571 | [`PublicEditor::load_with_lookup`] (field parser) |
//! | `ENABLEPUBLICRANGE` | 60576–60594 | [`range_enabled_for_scope`] |
//! | `SETBUILDMENUENTRIES` | 60595–60618 | [`apply_build_menu_mode`], [`build_menu_entries_enabled`] |
//! | `SETBUILDMENUPOS` | 60619–60638 | [`build_menu_position_ui`] |
//! | `SAVEPUBLIC` | 60688–61082 | [`PublicEditor::save`], [`PublicEditor::render_new_asset`] |
//!
//! Shared helpers ported alongside: `CLEANSTRING` (44131–44182,
//! [`clean_string`]), `TEXTFORID` display fallback ([`display_name`]),
//! `MINTOSEC`/`SECTOMIN` (69376–69390, [`minutes_seconds_to_ms`],
//! [`ms_to_minutes_seconds`]), `MODGETTEMPLATE`'s use in the save plans
//! (template lookups are supplied by the caller/catalog), `XMLGETCOSTS...`
//! cost/maintenance loading (51196–51256, [`CostItem`], [`MaintenanceItem`]),
//! `XMLSETCOSTS` (59836–59914, cost/maintenance/influence patch),
//! `XMLOUTPUTTERRAINTYPE` (59358–59388, [`TerrainType`]/decal patch),
//! `GETREGIONSTRING`/`SETREGIONSTRING` (47650–47671, 48226–48244,
//! [`RegionFlags`]), `GETOBJECTREGION` (63106–63123, region fallback),
//! `GETDLCDEPENDENCY` path parsing, `XGETMODELSTRING`/`OUTPUTMODEL`'s data
//! part (model filename patch), and the `WorkforceConnector` / `EffectForward`
//! companion ModOps of `SAVEPUBLIC`.
//!
//! # Design: surgical, baseline-diffed saves
//!
//! The AutoIt editors did not patch the loaded asset: `SAVEITEM`,
//! `SAVEVEHICLE` and `SAVEPUBLIC` copied the asset into a `tmp*.xml`, then
//! **deleted and recreated** dozens of sections (for example `DivingBellUpgrade`,
//! `DivingBellUpgrade`'s parent `Values` children, `Object/Skins`,
//! `ExpeditionAttribute`, `IncidentResolver`, `CraftableItem`, `ShipyardUpgrade`),
//! and unconditionally wrote defaults for absent fields.  The Rust port keeps a
//! typed [`ItemEditor`]/[`VehicleEditor`]/[`PublicEditor`] with a frozen
//! `baseline` snapshot; `save` only touches fields whose value actually
//! changed relative to that baseline.  Consequences:
//!
//! * Loading and saving without edits is a **byte-for-byte no-op** on the
//!   target asset (no node is dirtied, no comments/unknown children/ordering
//!   change).  This is verified on the real 289 MB retail `assets.xml` across
//!   every handled template.
//! * Editing one field leaves every unrelated element, attribute, comment and
//!   unknown sibling exactly as it was, instead of deleting/recreating whole
//!   sections.  Unsupported/unknown fields in `Values` survive.
//! * Clearing a field removes its leaf (and prunes the now-empty upgrade
//!   wrapper) instead of writing empty elements; a few legacy boolean fields
//!   that intentionally store `0` still write `0`.
//! * Fields the legacy GUI defaulted when absent (ship `SocketCount=2`,
//!   `StackLimit=50`, warehouse `StorageMax`, guildhouse socket radius/count,
//!   city resolver count `1`, …) are kept as *effective* baseline values, so
//!   an unchanged save does not inject them into assets where they were
//!   inherited from the template.  When a related field is edited the legacy
//!   defaults are written as the original save code did.
//!
//! Companion cross-asset operations (item origin pools, passive-trade
//! `RewardPool`, shipyard add/remove/move, public build-menu entries,
//! `WorkforceConnector` and `EffectForward` fixes, DLC/skin packaging) are
//! returned as [`ModOpRequest`] plans and XML builders rather than written to
//! disk, so the export/mod compiler can combine them with triggers, language
//! files and `CREATEMOD`.
//!
//! # Deliberate deviations (defects fixed)
//!
//! Item editor:
//!
//! 1. `SAVEITEM` wrote `ItemAction/ItemTarget` and `ItemAction/ItemScope`
//!    (56462, 56470); no retail asset has those elements.  The load code and
//!    all real data use `ActionTarget` and `ActionScope` (49518, 49523).  The
//!    port writes the correct names.
//! 2. `SAVEITEM` wrote `AttackerUpgrade/DamageFactor/DamageSteamShip`
//!    (56891, 56896–56897); real data uses `DamageFactor/SteamShip` (e.g.
//!    VehicleBuff 191943).  The port writes `SteamShip`.
//! 3. `ActionDuration` was saved from `$IACTIONCHARGES` instead of
//!    `$IACTIONACTIONDURATION` (56480) and only when `Int(...) > 0`; the port
//!    saves the duration field through `MINTOSEC` and allows clearing it.
//! 4. `LineOfSightRangeUpgrade` was written from `$IATTACKRANGE` (56852–56857),
//!    so it could never differ from `AttackRangeUpgrade`.  The port has a
//!    separate field loaded from `AttackerUpgrade/LineOfSightRangeUpgrade`.
//! 5. `TradeShipUpgrade/ActiveTradePriceInPercent` was written as a nested
//!    `<ActiveTradePriceInPercent><ActiveTradePriceInPercent>…` element
//!    (56830–56833) although the real leaf is scalar (e.g. VehicleBuff
//!    191994).  The port writes the scalar leaf and treats a cleared value as
//!    "remove" instead of silently dropping the zero-offset value.
//! 6. `PopulationUpgrade/ResidentsUpgrade` was saved double-nested
//!    (`.../ResidentsUpgrade/ResidentsUpgrade/Value`, 56721–56724); the real
//!    shape is `<ResidentsUpgrade><Value>…</Value><Percental>1</Percental>`
//!    (TownhallItem 190193).  The port writes the real shape.
//! 7. `ResidenceUpgrade/NeedProvideNeedUpgrade` and `GoodConsumptionUpgrade`
//!    loops ran `For … To $COUNT` (56696, 56699) one past the list end, and
//!    the load code overwrote a single pair for multi-item data (49818–49831;
//!    e.g. GuildhouseItem 190717 has three pairs).  The port stores lists and
//!    loops exactly over the rows.
//! 8. `PopulationUpgrade/InputBenefitModifier` was loaded by overwriting four
//!    GUI scalars per item (49862–49890) and saved by copying those last
//!    values into every product (56731–56740).  Products with different
//!    bonuses (TownhallItem 190672 etc.) were corrupted by any edit.  The port
//!    models each entry with its own `Product`, `AdditionalSupply`,
//!    `AdditionalHappiness`, `AdditionalMoney` and `AdditionalResearch`.
//! 9. `ExpeditionAttribute` was loaded by collecting all `Attribute` and
//!    `Amount` nodes separately (61456–61462); an attribute without an
//!    `<Amount>` (TradeShip 100438 `Might`, several item samples) shifted every
//!    later pair.  The port pairs `Attribute`/`Amount` per `Item` and keeps a
//!    missing amount as missing.
//! 10. `SAVEITEM` unconditionally replaced `ItemDifficulties` with `Hard` and
//!     `FluffText` with the description GUID (56658–56659), destroying values
//!     such as `Easy;Average` and existing fluff text.  Both are loaded and
//!     only written when changed (or on new assets, where the legacy defaults
//!     are still produced).
//! 11. `ExpeditionAttribute` and `ItemEffect`/`EffectTargets` rewrites dropped
//!     empty trailing items and sibling elements such as
//!     `ItemEffect/BuildingDecoration`; the port patches only the changed part.
//! 12. `DivingBellUpgrade` and many other upgrade containers were always
//!     deleted/recreated (56508–56586), losing unknown children and writing
//!     empty elements for absent values.  The port patches only changed
//!     leaves; only the changed list containers are rebuilt.
//! 13. `SAVEITEM` always rewrote `Standard/Name` to the cleaned, lower-cased
//!     display name and `IconFilename` to `data/modgraphics/icons/icon_<name>.png`
//!     (56399–56401), even when only another field was edited, changing every
//!     real asset's icon/name.  The port writes `Name` only when the display
//!     name changed and `IconFilename` only when the icon changed or (for an
//!     item) the name changed without an explicit new icon; unchanged assets
//!     keep their original `Name`/`IconFilename`.
//! 14. `SAVEITEM` always rewrote `ItemAction` checkboxes to `1`/`0`, even for
//!     non-`ItemSpecialAction` templates, and could not clear `ActiveBuff`,
//!     `Charges` or `ActionDistance` because writes were guarded by
//!     `Int(...) > 0` without deleting the old node.  The port only patches
//!     `ItemAction` for `ItemSpecialAction` and deletes cleared fields.
//! 15. `ResidentsUpgrade`/`StressUpgrade`/percent fields originally wrote a
//!     `Percental=1` normalisation; the port keeps it for edited values.
//! 16. `SET` of `RepairCraneUpgrade` `HealPerMinute` also overwrote
//!     `HealBuildingsPerMinuteUpgrade` from `$RSPEED` (57019–57021) and the
//!     loader never read the latter.  The port loads it separately and only
//!     mirrors a changed `HealPerMinute` into it (legacy semantics for the
//!     single GUI field); editing only radius keeps both speed fields.
//! 17. `BuildingUpgrade/PublicServiceNoSatisfactionDistance` was written from
//!     the *full* satisfaction control without being loaded (56993–56995).
//!     The port loads both distances; a changed full distance mirrors into
//!     the no-satisfaction field (legacy single-control behaviour) unless
//!     that field is edited explicitly.
//! 18. `SAVEITEM` dropped the target item's existing `IconFilename` on any
//!     save, and always wrote `Item/Rarity`, `Allocation`, `ItemType`,
//!     `TradePrice`, `MaxStackSize` even when the GUI had no loaded value
//!     (stale-control bugs, e.g. `IMAXSTACK` was not reset by `ZEROITEM`).
//!     Loaded absent fields are absent in the port's baseline.
//! 19. `SAVEITEM` did not delete `ItemEffect`/other removed fields when empty
//!     in several branches; the port removes empty containers consistently.
//! 20. `HeaterUpgrade` was written twice, once through the DOM and once via
//!     raw `FileWriteLine($OUTFILE, …)` calls on an already closed handle
//!     (56776–56780); the dead raw writes are omitted.
//!
//! Ship/vehicle editor:
//!
//! 21. `SAVEVEHICLE` wrote `Selection/MultiSelectable` from
//!     `$CSHIPSELECTABLE` instead of `$CSHIPMULTISELECTABLE` (59491–59495),
//!     so saving a ship changed its multi-select flag.  The port uses the
//!     separate loaded value and only patches changed flags.  Absent
//!     `Selectable` (inherited by most TradeShip/WarShip assets) is no longer
//!     materialised as `0` on every save (in the old code that broke
//!     selection of otherwise untouched ships).
//! 22. `SAVEVEHICLE` deleted `Mesh/ObjectPosition` whenever "Airship type"
//!     was unchecked (59500), even though load only reads
//!     `Walking/SpecialMovementType`; `WorldMapShip` 100755/101211 carry
//!     `ObjectPosition=Dynamic` and would lose it.  The port preserves
//!     `ObjectPosition` unless the airship toggle changes.
//! 23. `SAVEVEHICLE` deleted the whole `Object/Skins` element and rebuilt
//!     only `SkinList` (59514–59524), destroying `DefaultSkinName`,
//!     `DefaultSkinDescription`, `DefaultSkinCategoryName` and
//!     `OverrideDefaultIcon` (present on every real ship).  The port patches
//!     only `SkinList/Item/SkinAssetGuid`.
//! 24. `SAVEVEHICLE` unconditionally deleted `Values/BuildPermit` for
//!     non-Permit templates (59511–59513) and `Selection/GUIType` whenever
//!     the selectable box was ticked (59558–59560).  Both are preserved
//!     unless the user changes them (new assets do not get a BuildPermit).
//! 25. `SETVEHICLEWALKING` wrote every walking/attacker/attackable property
//!     as an empty element when it was absent (59798–59822), adding e.g.
//!     `<ForwardSpeed/>` to WarShips and `<ProjectileCount/>` to unarmed
//!     ships; the port writes only changed non-empty properties.
//! 26. `SETVEHICLEWALKING` could not clear `Attacker/ProjectileAsset`
//!     (59825–59828, `> 0` guard) and set `PathPlannerLayer` from a stale
//!     combo box.  The port supports clearing and only writes changed
//!     values.
//! 27. `SAVEVEHICLE` always rewrote `Craftable/CraftingTime` (even empty →
//!     `0`), `ShipMaintenance/Maintenance`, `Cost/InfluenceCostPoints`,
//!     `ItemContainer/SocketCount`/`SlotCount`/`StackLimit` and
//!     `ExpeditionAttribute` from defaulted controls, changing untouched
//!     ships (all TradeShips lack `StackLimit`, e.g. 100438).  Baseline
//!     diffing preserves them; edits write the legacy defaults.
//! 28. `SAVEVEHICLE` called `XMLSETCOSTS` with `ALL=0` (59836–59914): it
//!     wrote only the first four cost ingredients, then deleted
//!     `Cost/InfluenceCostType` and overwrote/deleted
//!     `Cost/InfluenceCostPoints` from controls the vehicle loader never
//!     populated (59447–59448, 59901–59912), corrupting every ship's cost and
//!     influence data on save.  The port loads `InfluenceCostType` and
//!     `InfluenceCostPoints` into the model, writes all loaded cost entries
//!     (real ships use at most 4, AirShip 114166 uses `VectorElement`
//!     inheritance inside cost items which is preserved in place) and never
//!     drops the influence fields.
//! 29. Ship `Cost` items with a `VectorElement`/`InheritanceMapV2` instead of
//!     `Ingredient` (AirShip 114166) were ignored by the loader and lost on
//!     save; the port keeps the raw item (and its extra children) and only
//!     patches `Ingredient`/`Amount`.  Missing ingredients are not
//!     materialised from the default material table (the GUI's
//!     `XMLGETCOSTSFARMSFACTORIES` fallback is exposed separately through
//!     [`effective_cost_ingredient`]).
//! 30. `XMLSAVESHIPYARDS` treated the shipyard source path as the yard GUID
//!     (`SHIPYARDSELECT` stored `$IYARD = $ID`, 61483), returned silently
//!     when the vehicle was not in the yard and indexed past the array end
//!     for a one-vehicle yard.  The port always uses the yard asset GUID
//!     (`ModOp/@GUID` when present, else `Values/Standard/GUID`), reports
//!     `NotInYard`, and a one-vehicle yard is a no-op.
//! 31. `GETDLCDEPENDENCY` checked only the model variation filename and
//!     `//Skin/SkinVariations/Item/FileName`; the port keeps that behaviour
//!     and additionally exposes the same path parser for arbitrary paths
//!     (`dlc_dependency_from_paths`), used for model and skin files.  Case of
//!     `data/DLC` is matched as in the original (`data/dlc` or `data/cdlc`).
//! 32. `SAVESKINS`'s post-processing only ran when skin assets existed and
//!     used line filtering; the port exposes typed [`SkinAssetInfo`],
//!     [`merge_skin_assets`] and [`sanitize_skin_assets`] (removes
//!     `Standard/ID` and sets `Locked/DefaultLockedState=0` for every
//!     `Template=Skin` asset in the combined ModOps document).
//! 33. `SAVEVEHICLE` did not load `Attackable`'s extra fields; all unknown
//!     `Walking`/`Attacker`/`Attackable` children (e.g. `CargoFullFactor`,
//!     `FullVolleyTimeMin`, `Turrets`) are preserved by the port because it
//!     only touches the known leaves.
//! 34. `ShipyardState::grid` (`SHIPYARDDRAW`) uses a real 3×3 grid of tiles;
//!     the old loop stopped incrementing `$COUNT` for empty tiles and wrote
//!     the same index repeatedly (61498–61506).  The port returns nine slots
//!     in row-major order with empty tiles marked `None`.
//! 35. `RESETGLOBALSETTINGS` wrote `IHARBOURRANGE` twice (73546, 73548); the
//!     duplicate is harmless and kept as the same default value.  The
//!     trade-route settings model is [`GlobalTradeSettings`].
//! 36. `UPDATEAUTOCARGO` reads global trade settings; the port performs the
//!     selection on the model (`Oil` when a fixed cargo GUID is set, otherwise
//!     `Normal`) instead of reaching into GUI controls.
//!
//! Public editor:
//!
//! 37. `SAVEPUBLIC`'s warehouse branch omitted `HarborWarehouseStrategic`
//!     (60786) even though the loader includes it (60359), so saving one
//!     erased its `Upgradable`/`PickingAsset` handling; the port includes it.
//! 38. `SAVEPUBLIC` rewrote `Building/TerrainType`, all `Blocking` decal
//!     fields and `Building/AssociatedRegions` on every save, injecting
//!     `Terrain`/`0`/empty region into the ~2000 real assets where those
//!     elements are absent/inherited (59358–59388, 60982–60984).  The port
//!     stores `terrain: Option<TerrainType>` + `add_decal` and the region
//!     flags, and patches them only when changed.
//! 39. The non-warehouse `LogisticNode` branch ran for *every* non-warehouse
//!     template (60774–60785), including Guildhouse, Market, CityInstitution
//!     and Culture buildings whose real `LogisticNode` is empty, adding
//!     `PathLayers=Street;Railway`/`TransporterCountMax` on any save.  The
//!     port applies this legacy derivation only when the building actually
//!     has a `FactoryBase/FactoryInputs` product (Powerplant/Heater) or the
//!     asset already carries logistic transport fields.
//! 40. `SAVEPUBLIC` rewrote `PublicService/FullSatisfactionDistance`,
//!     `NoSatisfactionDistance`, `PublicServiceOutputs`, `IncidentInfluencer`,
//!     `IncidentResolver`, `ItemContainer/*`, `Culture` module fields,
//!     `Upgradable` fields and `Warehouse`/`LoadingPier` fields unconditionally
//!     from defaulted controls.  Baseline diffing preserves all of these for
//!     untouched assets and for unrelated edits.
//! 41. `PowerplantBuilding` load never read
//!     `Powerplant/IndustrializationDistance`/`ElectricityDistance` (only
//!     `PublicService/*`), while save overwrote both from the
//!     `INOSATISFACTIONDISTANCE` control (60869–60874), resetting a
//!     real 35 to 100 on every save.  The port loads the powerplant distances
//!     as the effective no-satisfaction value, keeps `ElectricityDistance`
//!     separately, and only writes them when the range field is edited.
//! 42. The `PowerplantBuilding` loader read `//PublicServiceOutputs/Item/Product`
//!     with a wrong root path and the saver wrote the *fuel input* product
//!     into `PublicService/PublicServiceOutputs` (60862–60868, 60888–60893).
//!     The port reads `Values/PublicService/PublicServiceOutputs`, keeps
//!     `factory_input_product` and `public_service_output_product` separate,
//!     and writes each to its own section.
//! 43. CityInstitution `IncidentResolver` was always deleted and rebuilt
//!     (60929–60964), losing unknown text fields and rewriting identity text
//!     IDs even when only the resolver count was edited; the resolver count
//!     default differed between load (`0 → 1`, 60452) and save (`0 → 2`,
//!     60932).  The port patches `ResolverUnitCount` alone unless the resolver
//!     type changes, keeps the legacy identity block when the type does
//!     change, and uses `0 → 2` only for a changed empty count.
//! 44. CityInstitution `IncidentInfluencer` was deleted/rebuilt, dropping any
//!     influence tags outside the five known ones and excluding `Explosion`
//!     from `ResolvableIncidents` (60923).  The port patches the five known
//!     services individually and only recomputes `ResolvableIncidents` when
//!     the resolver type or services change; unknown tags are preserved.
//! 45. Guildhouse-likes overwrote `ItemContainer/SocketScopeRadius` and
//!     `SocketCount` from defaulted controls (60971–60978); the port loads the
//!     effective defaults (20/3) and patches only changed values.  The
//!     `SocketScopeRadiusOverlapCategory=none` checkbox can now be *unchecked*
//!     again: the port removes the element, which the old code never did.
//! 46. `SAVEPUBLIC`'s `XMLSETCOSTS(..., 1)` always wrote six cost entries
//!     (including empty placeholders), always rewrote `Maintenance` from two
//!     controls and halved `InactiveAmount` for product `1010017` (59836–59914,
//!     59885–59888), changing e.g. Warehouse 1010371's `20/20` into `20/10`.
//!     The port loads `Ingredient`/`Amount`/`InactiveAmount` and the real
//!     regional material fallback separately; a changed cost list patches raw
//!     entries, and an existing `InactiveAmount` is preserved.
//! 47. `LOADPUBLICXML`'s template branches were exact matches
//!     (`CityInstitutionBuilding`, `CultureBuilding`) while `UPDATEPUBLICGUI`
//!     and `SAVEPUBLIC` used `StringInStr`; therefore
//!     `CityInstitutionBuildingAdvanced`/`_Heated`/`_Africa` and
//!     `CultureBuildingColony` loaded no fields but were saved by substring
//!     branches.  [`PublicFamily::of`] uses consistent substring rules for
//!     load, UI and save.
//! 48. `SAVEPUBLIC`'s `Model` reload (`XGETMODELSTRING`) used GUI control
//!     state and could write an empty filename; the port stores
//!     `model_filename` and patches it only when changed.
//! 49. `SAVEPUBLIC` hard-coded `WorkforceConnector`/`EffectForward` ModOps
//!     keyed on GUID lists and `Building/AssociatedRegions`; the port derives
//!     the workforce ModOps from the region flags and returns the
//!     GUID-specific `EffectForward` fixes as [`ModOpRequest`]s only for the
//!     exact GUIDs in the source.
//! 50. `LOADPUBLICXML` read a `Shipyard`'s assembly vehicles after patching
//!     ship mods into the temp copy; without the editor cache the port reads
//!     `Values/Shipyard/AssemblyOptions` directly from the shipyard asset.
//!
//! # GUI-only remainder
//!
//! `CREATEITEMGUI` (61809–62634), `ITEM_EDITOR` (72712–73502),
//! `CREATEVEHICLEGUI` (61510–61808), `VEHICLE_EDITOR` (73552–73861),
//! `CREATEPUBLICGUI` (61083–61275), `PUBLIC_EDITOR` (73862–74314),
//! `CREATEEFFECTLISTGUI` (68123–68267), `CREATEICONCHOOSERGUI`,
//! `SHOWITEMINFO`/`ITEMINFOGUI`, `PROPSPREVIEW`, `CREATEITEMGUI`'s icon
//! pickers and the modal dialogs (`GETOBJECTPERCENT`/`GETOBJECTREPLACE`/
//! `GETUSERVALUE`/`QUICKLOAD`/`SHOWINFOMSG`) are native Win32 widgets and
//! event loops. Their data/controller state is exposed here; the native
//! forms and dialogs live in `modtool-gui` (`item_app.rs`, `vehicle_app.rs`,
//! `public_app.rs`, `effectlist_ui.rs`, `itempreview_ui.rs`, `iteminfo_ui.rs`,
//! `dialogs.rs`, `quickload.rs`, `infomsg_ui.rs`, `html_ui.rs`). Dead 5.5
//! functions are documented at the bottom of this header.
//!
//! # Dead functions (documented, not ported)
//!
//! * `EDITLISTVIEWENTRY` (66754–66763, dead in 5.5): replaced inline list
//!   editing; the port's typed lists make it unnecessary.
//! * `SHOWITEMINFO` (60639–60677, dead): old read-only info dialog.
//! * `SCOLONSTRINGTOLISTBOX` (49335–49347, dead): list-box predecessor of
//!   [`SemicolonRows`]; only the live list-view parser is ported.
//! * `FIXXALLSHIPS` (59603–59612, dead): old stack-limit repair.
//! * `CACHEVEHICLES` (67690–67710, dead): old `_sShipsAll` cache builder.
//! * `SETFROMXML` (60572–60575, dead): old public-editor XML setter.
//! * `ISAS`/`ISASSET...`/`NOTEMPTY` helpers: tiny dead/trivial checks; not
//!   part of the editor data path.
//! * 5.55-only Docklands changes (`SORTTRADERS`, `SAVETRADEROUTE` etc.) are
//!   owned by the Docklands backend and only referenced here for
//!   `RESETGLOBALSETTINGS`/`UPDATEAUTOCARGO` defaults.
//!
//! # Explicit integration gaps
//!
//! The following parts of the original save routines are file-system/mod
//! packaging and translate/export work; this module returns the data needed
//! for them and documents the boundary:
//!
//! * `CREATEMOD`, `SAVELANGUAGES`, `ADDTHISTEXT`/`ADDTEXT`/`SAVEMODTOOLDATA`,
//!   `PICKUPMODS`, `AUTOINSTALL`, `SCANOBJECTIO`, language text allocation
//!   (`GETFREEGUID`), icon/mesh/skin file copying and `modtool.tag`: export /
//!   mod compiler / translation backends, wired for the GUI editors by
//!   `modtool-gui`'s F14 flow (`createmod_ui.rs` → `packaging::package_mod`,
//!   `ModStore` install). [`ItemEditor::save`] etc. take the allocated new
//!   GUIDs via their model / options and return [`ModOpRequest`] plans for
//!   companion assets.
//! * Trigger reset/output (`FINDTRIGGERS`, `XML_OUTPUTTRIGGERRESET`,
//!   `OUTPUTTRIGGERS`) and build-menu preview (`UPDATEMENUPREVIEW`) are
//!   provided by the trigger/build-menu backends and the GUI workflow layer
//!   (`trigger_output.rs`/`trigger_ui.rs`); the public editor emits the
//!   build-menu ModOps itself because they are part of `SAVEPUBLIC`'s data
//!   contract.
//! * `GETEFFECTLISTS`/`GETUSAGELISTS` scan the editor cache (`_lEffects`,
//!   `_lAllSources`, `_lNate`).  The port exposes the list-row parsers and
//!   accepts caller-supplied origin/effect rows; populating them from the
//!   cache/catalog is left to the GUI/cache layer.
//! * `GETMODELID` (`Filename → model asset GUID`), `MODGETTEMPLATE` and
//!   `FILENAMEWILD`/`FILENAMEFROMID` resolve files through the editor cache;
//!   the port takes resolved GUIDs/filenames through the model/options.
//! * `SAVETRADEROUTE`/`LOADTRADEROUTE` are Docklands functions; the shared
//!   defaults used by `RESETGLOBALSETTINGS`/`UPDATEAUTOCARGO` live in
//!   [`GlobalTradeSettings`].

use std::collections::BTreeMap;

use modtool_core::asset_xml::{Document, NodeId, NodeKind, XmlError};
use serde::Serialize;

// ---------------------------------------------------------------------------
// Constants from the AutoIt globals
// ---------------------------------------------------------------------------

/// `$G_BASEGUID` / `$G_BASEGUIDLOWEST` (38957–38958): first GUID the legacy
/// tool considers a mod GUID.
pub const BASE_GUID: u32 = 1_400_000_000;
/// Alias used in conditions (`$G_BASEGUIDLOWEST`).
pub const BASE_GUID_LOWEST: u32 = BASE_GUID;
/// Anchor used by `SAVEITEM` for a new (mod) item (`addNextSibling`).
pub const ITEM_ANCHOR_GUID: &str = "191388";
/// Anchor used by `SAVEVEHICLE` for a new (mod) vehicle.
pub const VEHICLE_ANCHOR_GUID: &str = "114341";
/// Anchor used by the public editor for a new (mod) building.
pub const PUBLIC_ANCHOR_GUID: &str = "114341";
/// Anchor used when creating a new passive-trade `RewardPool` asset
/// (`addnextSibling`, 57135).
pub const REWARD_POOL_ANCHOR_GUID: &str = "193483";
/// `$ARRRARITIES` (39319).
pub const RARITIES: [&str; 5] = ["Common", "Uncommon", "Rare", "Epic", "Legendary"];
/// `$G_ALLOCATIONS` (39103) without the trailing empty slot.
pub const ALLOCATIONS: [&str; 13] = [
    "GuildHouse",
    "TownHall",
    "Lodge",
    "HarborOffice",
    "Zoo",
    "Museum",
    "BotanicGarden",
    "Airship",
    "SailShip",
    "Ship",
    "SteamShip",
    "Warship",
    "DivingVessel",
];
/// `$VEHICLEPROPERTIESTAGS` (38825) — `Walking` properties edited by the ship
/// editor, in source order.
pub const WALKING_PROPERTY_TAGS: [&str; 9] = [
    "ForwardSpeed",
    "Acceleration",
    "Deceleration",
    "TurnRadius",
    "TurnSpeed",
    "TurnSpeedInPlace",
    "LeaningMaxAngle",
    "WindMinSlowdownFactor",
    "WindMaxSpeedupFactor",
];
/// `$ATTACKERPROPERTIESTAGS` (38833) — `Attacker` properties edited by the
/// ship editor, in source order.
pub const ATTACKER_PROPERTY_TAGS: [&str; 8] = [
    "AttackRange",
    "LineOfSightRange",
    "ReloadTime",
    "BaseDamage",
    "AccuracyBase",
    "AccuracyIncreaseOverDistance",
    "AccuracySpeedDecay",
    "ProjectileCount",
];
/// `$ATTACKABLEPROPERTIESTAGS` (38829) — `Attackable` properties edited by
/// the ship editor, in source order.
pub const ATTACKABLE_PROPERTY_TAGS: [&str; 6] = [
    "MaximumHitPoints",
    "SelfHealPerHealTick",
    "AccuracyWidth",
    "AlertRange",
    "SelfHealPausedTimeIfAttacked",
    "CanBeAttackedByPlayer",
];
/// `$SERVICETAGS` (60320, 60709): the five CityInstitution incident services.
pub const SERVICE_TAGS: [&str; 5] = ["Illness", "Fire", "Riot", "Explosion", "ArcticIllness"];
/// `$INFLUENCERNAMES` (39556) — order used by the item editor's list of
/// incident-influencer controls.
pub const INFLUENCER_NAMES: [&str; 4] = [
    "RiotInfluenceUpgrade",
    "FireInfluenceUpgrade",
    "IllnessInfluenceUpgrade",
    "SpecialUnitHappinessThresholdUpgrade",
];
/// `$INCREASERNAMES` (39557) — order used by the item editor's list of
/// incident-infectable controls.
pub const INCREASER_NAMES: [&str; 5] = [
    "IncidentRiotIncreaseUpgrade",
    "IncidentFireIncreaseUpgrade",
    "IncidentIllnessIncreaseUpgrade",
    "IncidentArcticIllnessIncreaseUpgrade",
    "IncidentExplosionIncreaseUpgrade",
];
/// `$INFLUENCER`/`$INCREASER` first three influencer fields are scaled ×10 on
/// load when `Percental != 1` (49989–50055, 57096–57113); the fourth
/// (`SpecialUnitHappinessThresholdUpgrade`) is not.
pub const INFLUENCER_SCALED: [bool; 4] = [true, true, true, false];
/// `$INCREASER` — all five are scaled ×10 on load when `Percental != 1`.
pub const INCREASER_SCALED: [bool; 5] = [true, true, true, true, true];
/// Item templates handled by the original item editor (`$__TEMPLATES_ITEMS`,
/// 38232).
pub const ITEM_TEMPLATES: [&str; 13] = [
    "GuildhouseItem",
    "HarborOfficeItem",
    "ShipSpecialist",
    "TownhallItem",
    "VehicleItem",
    "CultureItem",
    "QuestItem",
    "ItemSpecialAction",
    "CultureBuff",
    "GuildhouseBuff",
    "VehicleBuff",
    "TownhallBuff",
    "HarbourOfficeBuff",
];
/// Ship templates handled by the original vehicle editor (`$__TEMPLATES_VEHICLES`,
/// 38233).
pub const VEHICLE_TEMPLATES: [&str; 6] = [
    "AirShip",
    "DivingBellShip",
    "TradeShip",
    "TradeShipPermit",
    "WarShip",
    "EventTradeShip",
];
/// Public-building templates (`$__TEMPLATES_PUBLIC`, 38234).
pub const PUBLIC_TEMPLATES: [&str; 23] = [
    "PowerplantBuilding",
    "PublicServiceBuilding",
    "PublicServiceBuildingWithBus",
    "CityInstitutionBuilding",
    "CityInstitutionBuilding_Africa",
    "CultureBuilding",
    "HarborDepot",
    "HarborWarehouseStrategic",
    "HarborLandingStage7",
    "HarborLandingStage7_BuildPermit",
    "DocklandStorageModule",
    "HarborWarehouse7",
    "Warehouse",
    "HarborOffice",
    "Guildhouse",
    "Heater_Arctic",
    "Market",
    "Shipyard",
    "Monument_with_Shipyard",
    "ResearchCenter",
    "Docklands",
    "WorkforceConnector",
    "IrrigationPropagationSource",
];
/// Default material lists used by `XMLGETCOSTSFARMSFACTORIES` when a cost
/// item has an `Amount` but no `Ingredient` (51203–51206).
pub const MATERIAL_AFRICA: [&str; 6] = [
    "1010017", "114356", "114402", "1010207", "1010218", "1010196",
];
/// Default material list for every region except Africa.
pub const MATERIAL_MODERATE: [&str; 6] = [
    "1010017", "1010196", "1010205", "1010218", "1010207", "1010202",
];
/// Hard-coded shipyard IDs returned first by `LISTSHIPYARDMODS`
/// (73507–73511).
pub const SHIPYARD_MOD_IDS: [&str; 5] = ["1010520", "1010521", "101277", "635", "112689"];
/// `$WORKFORCE` lists of the `WorkforceConnector` special-case (60997–61015).
pub const WORKFORCE_COLONY01: [&str; 2] = ["1010366", "1010367"];
/// `$WORKFORCE` list of the Arctic region.
pub const WORKFORCE_ARCTIC: [&str; 2] = ["112653", "112654"];
/// `$WORKFORCE` list of Africa.
pub const WORKFORCE_AFRICA: [&str; 2] = ["114340", "114341"];

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors returned by the object-editor backend.
#[derive(Debug, thiserror::Error)]
pub enum EditorObjectError {
    /// Underlying asset XML DOM error.
    #[error("asset XML error: {0}")]
    Xml(#[from] XmlError),
    /// The requested GUID does not occur in the document.
    #[error("asset with GUID {0} was not found in the document")]
    AssetNotFound(String),
    /// The asset has no direct `<Template>` child.
    #[error("asset {0} has no <Template> element")]
    MissingTemplate(String),
    /// A GUID is required for an operation but was not supplied.
    #[error("missing GUID for {0}")]
    MissingGuid(&'static str),
    /// Invalid caller input / model state.
    #[error("invalid value: {0}")]
    InvalidValue(String),
    /// Shipyard operation error.
    #[error("shipyard error: {0}")]
    Shipyard(String),
    /// Build-menu operation error.
    #[error("build menu error: {0}")]
    BuildMenu(String),
}

/// Result alias for this module.
pub type EditorResult<T> = std::result::Result<T, EditorObjectError>;

// ---------------------------------------------------------------------------
// Small pure helpers
// ---------------------------------------------------------------------------

/// `CLEANSTRING($NAME, $LOW)` (44131–44182).
///
/// `low = 1` (the editor default) performs the fixed replacement table,
/// lower-cases, maps umlauts, and finally turns every ASCII character outside
/// `[0-9a-z]` into `_` (note that `/` becomes `-` and then `_`, and the
/// `.xml` removal in this branch is dead because `.` was already replaced by
/// `_` — the same quirk as the source).  `low = 2` performs the generic
/// replacements plus `.xml` removal and umlaut mapping without lower-casing
/// or sanitising.  `low = 0` performs only the generic replacements.
pub fn clean_string(name: &str, low: u8) -> String {
    if low == 2 {
        let mut out = name
            .replace(['|', '?', '\\'], "")
            .replace('/', "-")
            .replace(['„', '“', '"', '*', '\'', '<', '=', '>', ':'], "")
            .replace(['@', '.'], "_")
            .replace(',', "");
        out = out.replace(".xml", "");
        for (from, to) in [
            ("Ä", "Ae"),
            ("Ü", "Ue"),
            ("Ö", "Oe"),
            ("ä", "ae"),
            ("ü", "ue"),
            ("ö", "oe"),
            ("ß", "ss"),
            ("é", "e"),
        ] {
            out = out.replace(from, to);
        }
        return out;
    }
    let mut out = name
        .replace(['|', '?', '\\'], "")
        .replace('/', "-")
        .replace(['„', '“', '"', '*', '\'', '<', '=', '>', ':'], "")
        .replace(['@', '.'], "_")
        .replace(',', "");
    if low == 1 {
        out = out.replace(' ', "_");
        // The original replaces ".xml" after "." was mapped to "_"; kept for
        // completeness (it cannot match any more).
        out = out.replace(".xml", "");
        for (from, to) in [
            ("Ä", "Ae"),
            ("Ü", "Ue"),
            ("Ö", "Oe"),
            ("ä", "ae"),
            ("ü", "ue"),
            ("ö", "oe"),
            ("ß", "ss"),
            ("é", "e"),
        ] {
            out = out.replace(from, to);
        }
        out = out.to_lowercase();
        out = out
            .chars()
            .map(|ch| {
                let code = ch as u32;
                if (48..=57).contains(&code)
                    || (65..=90).contains(&code)
                    || (97..=122).contains(&code)
                {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
    }
    out
}

/// `TEXTFORID($ID)` fallback (44854–44868) without the editor's translation
/// dictionary: a known display name is returned, otherwise the ID itself
/// (and `"0"` becomes the empty string).
pub fn display_name<'a>(names: &'a BTreeMap<String, String>, id: &'a str) -> &'a str {
    if id.is_empty() {
        return "";
    }
    if let Some(name) = names.get(id) {
        return name;
    }
    if id == "0" { "" } else { id }
}

/// Build the legacy icon path `data/modgraphics/icons/icon_<clean>.png`
/// (56396–56401, 59438–59444, 60745–60751).
pub fn mod_icon_filename(display_name: &str) -> String {
    format!(
        "data/modgraphics/icons/icon_{}.png",
        clean_string(display_name, 1)
    )
}

/// `StringLower(CLEANSTRING($ONAME))` as used for item `Name` and icons.
pub fn cleaned_asset_name(display_name: &str) -> String {
    clean_string(display_name, 1)
}

/// AutoIt `Int()`-like conversion: leading optional sign and digits, 0 when
/// the text does not start with a number.
pub fn autoit_int(text: &str) -> i64 {
    let text = text.trim();
    let mut chars = text.chars().peekable();
    let mut sign = 1i64;
    if let Some(&ch) = chars.peek() {
        if ch == '-' {
            sign = -1;
            chars.next();
        } else if ch == '+' {
            chars.next();
        }
    }
    let mut value = 0i64;
    let mut seen = false;
    for ch in chars {
        if let Some(digit) = ch.to_digit(10) {
            value = value.saturating_mul(10).saturating_add(i64::from(digit));
            seen = true;
        } else {
            break;
        }
    }
    if seen { value * sign } else { 0 }
}

/// AutoIt numeric conversion for arithmetic (`$VAL * 10`, `$VAL / 1000`,
/// `$VAL + -100`).  Returns `None` when the text is not numeric.
fn autoit_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    if let Ok(value) = text.parse::<f64>() {
        return Some(value);
    }
    // AutoIt also accepts a numeric prefix.
    let mut end = 0usize;
    let bytes = text.as_bytes();
    let mut seen_digit = false;
    let mut seen_dot = false;
    while end < bytes.len() {
        let ch = bytes[end] as char;
        if ch.is_ascii_digit() {
            seen_digit = true;
            end += 1;
        } else if ch == '-' && end == 0 {
            end += 1;
        } else if ch == '.' && !seen_dot {
            seen_dot = true;
            end += 1;
        } else {
            break;
        }
    }
    if seen_digit {
        text[..end].parse::<f64>().ok()
    } else {
        None
    }
}

/// Format a number like AutoIt's implicit string conversion: integers without
/// a fractional part, otherwise the shortest decimal representation.
pub fn format_autoit_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    if value.fract() == 0.0 && value.abs() < 9e15 {
        return format!("{}", value as i64);
    }
    let text = format!("{value}");
    if text.contains('e') || text.contains('E') {
        format!("{value:.6}")
    } else {
        text
    }
}

/// `$VAL * 10` when `Percental != 1` (49989–50055, 57096–57113).
fn scale_if_not_percental(value: &str, percental: Option<&str>) -> Option<String> {
    let number = autoit_number(value)?;
    if percental.map(str::trim) == Some("1") {
        Some(format_autoit_number(number))
    } else {
        Some(format_autoit_number(number * 10.0))
    }
}

/// `$VAL / 1000` as displayed by the ship editor (59056–59059).
fn divide_by_1000(value: &str) -> Option<String> {
    let number = autoit_number(value)?;
    Some(format_autoit_number(number / 1000.0))
}

/// `$VAL * 1000` for saving `CraftingTime` (59509–59510).
fn multiply_by_1000(value: &str) -> Option<String> {
    let number = autoit_number(value)?;
    Some(format_autoit_number(number * 1000.0))
}

/// `SECTOMIN($INPUT)` (69385–69390): `ms` → `"m:ss"`, empty for `<= 0`.
pub fn ms_to_minutes_seconds(ms: &str) -> Option<String> {
    let milliseconds = autoit_number(ms)?;
    let seconds = autoit_int(&format_autoit_number((milliseconds / 1000.0).trunc()));
    if seconds <= 0 {
        return None;
    }
    let sec = seconds % 60;
    let min = (seconds - sec) / 60;
    Some(format!("{min}:{sec:02}"))
}

/// `MINTOSEC($INPUT)` (69376–69384): `"m:ss"` (or bare `"seconds"`) → seconds.
/// Returns `None` for a non-positive result (the original returned `""`).
pub fn minutes_seconds_to_secs(text: &str) -> Option<i64> {
    let tokens: Vec<&str> = text
        .split([':', '.', ' ', '-', ',', ';'])
        .filter(|token| !token.trim().is_empty())
        .collect();
    let first = tokens.first().map(|t| autoit_int(t)).unwrap_or(0);
    let second = tokens.get(1).map(|t| autoit_int(t)).unwrap_or(0);
    let total = first * 60 + second;
    if total > 0 { Some(total) } else { None }
}

/// `MINTOSEC(...) * 1000` for the item action duration/cooldown
/// (56480–56487).
pub fn minutes_seconds_to_ms(text: &str) -> Option<i64> {
    minutes_seconds_to_secs(text).map(|secs| secs * 1000)
}

/// `StringSplit($LINE, ";")` with the list-view clean-ups of
/// `SCOLONSTRINGTOLISTVIEW` (49348–49370): every `].xml` suffix is removed.
pub fn split_semicolon_rows(line: &str) -> Vec<String> {
    line.split(';')
        .map(|part| part.replace("].xml", ""))
        .filter(|part| !part.is_empty())
        .collect()
}

/// One parsed row of `SCOLONSTRINGTOLISTVIEW` in raw/`->` mode.
///
/// The legacy list-view columns are:
///
/// * target list: `display name | GUID` (and `| 50` for reward pools);
/// * origin list: `display name | list GUID [| weight]`;
/// * passive list: `display name | GUID`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SemicolonRow {
    /// Columns of the row.
    pub columns: Vec<String>,
    /// Raw token as returned by the legacy helper.
    pub raw: String,
}

/// Result of `SCOLONSTRINGTOLISTVIEW($LINE, $LISTVIEW, $RESET, $RAW)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SemicolonRows {
    /// Whether the original would have reset the list view first.
    pub reset: bool,
    /// Parsed rows.  Empty when the input contained no rows (the legacy
    /// function returned without resetting the list in that case).
    pub rows: Vec<SemicolonRow>,
}

/// Name resolver used by the list-view helpers.  `template_of(guid)` returns
/// the asset template if known (used to append `|50` for `RewardItemPool`
/// rows); `name_of(guid)` returns `TEXTFORID(guid)`.
pub type GuidLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Parse a semicolon-separated `QUICKLOAD` result the way
/// `SCOLONSTRINGTOLISTVIEW` does.
///
/// * `raw = true`: `name->guid` becomes columns `[name, guid]`; when the
///   second column resolves to template `RewardItemPool` (or when the row
///   already carries a `#weight`/third column) a `50` weight column is
///   appended.
/// * `raw = false`: produces `[TEXTFORID(guid), guid, ...]`; template-derived
///   `|50` is appended after the GUID for reward pools, matching the caller
///   convention used for target lists.
///
/// Unlike the original, this parser accepts both `name->guid` and
/// `name->guid#weight` (the shape `GETUSAGELISTS` produces), strips
/// whitespace and never panics on malformed tokens.
pub fn parse_semicolon_rows(
    line: &str,
    reset: bool,
    raw: bool,
    template_of: GuidLookup<'_>,
    name_of: GuidLookup<'_>,
) -> SemicolonRows {
    let mut rows = Vec::new();
    for token in split_semicolon_rows(line) {
        let token = token.trim().to_string();
        if token.is_empty() {
            continue;
        }
        let mut weight: Option<String> = None;
        let mut base = token.clone();
        // `GETUSAGELISTS` puts the ItemLink weight after `#`.
        if let Some((head, tail)) = base.split_once('#') {
            let tail = tail.trim();
            if !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_digit()) {
                weight = Some(tail.to_string());
                base = head.to_string();
            }
        }
        let (name, guid) = if let Some((name, guid)) = base.split_once("->") {
            (name.trim().to_string(), guid.trim().to_string())
        } else if let Some((name, guid)) = base.split_once('|') {
            (name.trim().to_string(), guid.trim().to_string())
        } else {
            // A bare GUID (QUICKLOAD can return just IDs).
            let name = name_of(&base).unwrap_or_else(|| base.clone());
            (name, base.clone())
        };
        let mut extra: Vec<String> = Vec::new();
        // A `name|guid|weight` style row (used for origin rows).
        if let Some((guid_part, weight_part)) = guid.split_once('|') {
            let guid_part = guid_part.trim().to_string();
            let weight_part = weight_part.trim().to_string();
            if raw {
                rows.push(SemicolonRow {
                    columns: vec![name, guid_part, weight_part],
                    raw: token,
                });
                continue;
            }
            let columns = vec![
                name_of(&guid).unwrap_or_else(|| guid.clone()),
                guid,
                weight_part,
            ];
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
            continue;
        }
        let is_reward_pool = template_of(&guid).as_deref() == Some("RewardItemPool");
        if raw {
            if let Some(w) = weight {
                extra.push(w);
            } else if is_reward_pool {
                extra.push("50".to_string());
            }
            let mut columns = vec![name, guid];
            columns.extend(extra);
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
        } else {
            let mut columns = vec![name_of(&guid).unwrap_or_else(|| guid.clone()), guid];
            if let Some(w) = weight {
                columns.push(w);
            } else if is_reward_pool {
                columns.push("50".to_string());
            }
            rows.push(SemicolonRow {
                columns,
                raw: token,
            });
        }
    }
    SemicolonRows { reset, rows }
}

/// Convenience wrapper for target-list rows (`SCOLONSTRINGTOLISTVIEW(...,
/// 0, 0)` callers at 73439, 73440): `[name, GUID, optional weight]`.
pub fn parse_target_rows(
    line: &str,
    template_of: GuidLookup<'_>,
    name_of: GuidLookup<'_>,
) -> SemicolonRows {
    parse_semicolon_rows(line, false, false, template_of, name_of)
}

/// Origin-list row: `[display name, list GUID, optional weight]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OriginRow {
    /// Display name (`TEXTFORID` fallback) of the list.
    pub name: Option<String>,
    /// GUID of the list/pool asset.
    pub list_type: String,
    /// Reward weight for `RewardItemPool` rows.
    pub weight: Option<String>,
}

/// Parse the `QUICKLOAD`/`GETUSAGELISTS` origin string used by the item
/// editor's `LORIGINSLIST` (498... / 73431; `GETUSAGELISTS` 47483–47528).
///
/// Supported token shapes: `name->guid`, `name->guid#weight`,
/// `name|guid|weight`, `name|guid`, bare `guid`.  `].xml` is stripped like
/// the original.  Rows with an empty GUID are dropped.
pub fn parse_origin_rows(line: &str) -> Vec<OriginRow> {
    let mut rows = Vec::new();
    for token in split_semicolon_rows(line) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let mut weight = None;
        let mut base = token.to_string();
        if let Some((head, tail)) = base.split_once('#') {
            let tail = tail.trim();
            if !tail.is_empty() && tail.chars().all(|ch| ch.is_ascii_digit()) {
                weight = Some(tail.to_string());
                base = head.to_string();
            }
        }
        let (name, guid) = if let Some((name, guid)) = base.split_once("->") {
            (Some(name.trim().to_string()), guid.trim().to_string())
        } else if let Some((name, rest)) = base.split_once('|') {
            let mut parts = rest.split('|');
            let guid = parts.next().unwrap_or("").trim().to_string();
            if weight.is_none() {
                weight = parts
                    .next()
                    .map(|w| w.trim().to_string())
                    .filter(|w| !w.is_empty());
            }
            (Some(name.trim().to_string()), guid)
        } else {
            (None, base.clone())
        };
        if let Some((guid, w)) = guid.split_once('|') {
            let guid = guid.trim().to_string();
            let w = w.trim().to_string();
            if !w.is_empty() {
                weight = Some(w);
            }
            rows.push(OriginRow {
                name,
                list_type: guid,
                weight,
            });
        } else if !guid.is_empty() {
            rows.push(OriginRow {
                name,
                list_type: guid,
                weight,
            });
        }
    }
    rows
}

/// `PASSIVETRADESTRINGTOLISTVIEW($LINE, $LISTVIEW)` (49371–49378): splits a
/// semicolon list of product GUIDs into `name | GUID` rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PassiveTradeRow {
    /// `TEXTFORID(guid)` (falls back to the GUID).
    pub name: String,
    /// Product GUID.
    pub guid: String,
}

/// Parse the passive-trade list string into rows.
pub fn passive_trade_rows(line: &str, names: GuidLookup<'_>) -> Vec<PassiveTradeRow> {
    line.split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|guid| PassiveTradeRow {
            name: names(guid).unwrap_or_else(|| guid.to_string()),
            guid: guid.to_string(),
        })
        .collect()
}

/// `ITEMFILLDICT` (72670–72689): parse `res/item_dict.txt`.
///
/// Only lines containing `->` are read.  `key#value` maps the whole key to
/// the value; a line without `#` maps the key to itself.  The real file uses
/// entries like `percent->//FactoryUpgrade/ProductivityUpgrade/Value#Productivity`.
pub fn parse_item_dict(text: &str) -> BTreeMap<String, String> {
    let mut dict = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if !line.contains("->") {
            continue;
        }
        let mut parts = line.splitn(2, '#');
        let key = parts.next().unwrap_or("").trim().to_string();
        let value = parts
            .next()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(&key)
            .to_string();
        if !key.is_empty() {
            dict.insert(key, value);
        }
    }
    dict
}

/// `HANDLENATECONTROL` (72697–72711): the NATE crafting controls are enabled
/// when either native-region checkbox is ticked.
pub fn nate_controls_enabled(trelawney: bool, arctic: bool) -> bool {
    trelawney || arctic
}

/// `ITEMHANDLECALC` (66764–66790): compute the residence `ResidentsUpgrade`
/// percentage.
///
/// * `stages` — number of ticked workforce stages (0–13 in the GUI).
/// * `supply` — `$ISUPPLYAMOUNT` (AdditionalSupply).
/// * `base` — `$IBASE` (workforce base input).
/// * `goods` — number of rows in `$LRESIDENTBONUS`.
///
/// If exactly one stage is ticked the formula is `Round(100 * goods * supply /
/// base)`; otherwise `Round(100 * supply / base)`.  A non-positive supply or
/// base yields `"0"` (the source guards the division, so no zero-division is
/// possible).
pub fn item_handle_calc(stages: usize, supply: &str, base: &str, goods: usize) -> String {
    let supply_value = autoit_int(supply);
    let base_value = autoit_int(base);
    if supply_value > 0 && base_value > 0 {
        let value = if stages == 1 {
            100.0 * goods as f64 * supply_value as f64 / base_value as f64
        } else {
            100.0 * supply_value as f64 / base_value as f64
        };
        // AutoIt `Round` rounds half away from zero.
        format!("{}", value.round() as i64)
    } else {
        "0".to_string()
    }
}

/// `GETOBJECTPERCENT`/`GETOBJECTREPLACE` dialog state.  The native dialogs are
/// GUI-only; this models their `ByRef` result variables.
///
/// `GETOBJECTPERCENT($XTEXT, $PARENT, ByRef $DEFOBJ, ByRef $DEFPERCENT,
/// $SHOW_PERCENT)` (55646–55711) returns the selected object GUID (empty on
/// cancel) and leaves the percent input in `DEFPERCENT`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ObjectPercent {
    /// Selected object GUID (`$DID`).
    pub object: String,
    /// Percent/value text (`$DPERCENT`).
    pub percent: String,
    /// Whether the dialog shows the `%` suffix (`$SHOW_PERCENT`).
    pub show_percent: bool,
}

impl ObjectPercent {
    /// Construct dialog state from the two `ByRef` values.
    pub fn new(object: impl Into<String>, percent: impl Into<String>, show_percent: bool) -> Self {
        Self {
            object: object.into(),
            percent: percent.into(),
            show_percent,
        }
    }

    /// `OK` button handler: updates both `ByRef` values and returns the
    /// selected object (`$RET`); an empty object is a cancelled result.
    pub fn confirm(&self) -> Option<Self> {
        if self.object.trim().is_empty() {
            None
        } else {
            Some(self.clone())
        }
    }

    /// Apply the `GETOBJECTPERCENT` result to a `craftable_item`-style row:
    /// the GUID column is replaced by `object` and the amount column by
    /// `percent`.
    pub fn apply_to_craft_row(&self, row: &mut CraftableCost) {
        row.product = Some(self.object.clone());
        row.amount = Some(self.percent.clone());
    }

    /// Apply the `GETOBJECTPERCENT` result to a `GoodConsumptionUpgrade` row
    /// (`LNEEDBONUS`): product GUID and percent.
    pub fn apply_to_good_consumption_row(&self, row: &mut GoodConsumption) {
        row.provided_need = Some(self.object.clone());
        row.amount_in_percent = Some(self.percent.clone());
    }
}

/// `GETOBJECTREPLACE($XTEXT, $PARENT, ByRef $DEFSRC, ByRef $DEFDST)`
/// (55712–55785) dialog state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ObjectReplace {
    /// `$DEFSRC` / `$DID1` — the object being replaced.
    pub source: String,
    /// `$DEFDST` / `$DID2` — the replacement object.
    pub target: String,
}

impl ObjectReplace {
    /// Construct dialog state.
    pub fn new(source: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
        }
    }

    /// `OK` button handler: returns `$DID1 & ";" & $DID2` when `$DID1` is
    /// non-empty, otherwise `None` (the original returned `""` on cancel and
    /// `$RET` was checked with `<> ""` by callers).
    pub fn confirm(&self) -> Option<Self> {
        if self.source.trim().is_empty() {
            None
        } else {
            Some(self.clone())
        }
    }

    /// `$RET = $DID1 & ";" & $DID2`.
    pub fn to_semicolon_string(&self) -> String {
        format!("{};{}", self.source, self.target)
    }

    /// Parse a `"src;dst"` return value produced by [`Self::to_semicolon_string`].
    pub fn parse(value: &str) -> Option<Self> {
        let (source, target) = value.split_once(';')?;
        if source.trim().is_empty() {
            return None;
        }
        Some(Self::new(source.trim(), target.trim()))
    }

    /// Apply the dialog result to a `FactoryUpgrade/ReplaceInputs` row.
    pub fn apply_to_replace_input(&self, row: &mut ReplaceInput) {
        row.old_input = Some(self.source.clone());
        row.new_input = Some(self.target.clone());
    }
}

/// One `ExpeditionAttributes/Item` entry (61446–61470).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionAttribute {
    /// `Attribute` text (e.g. `Might`, `PerkMale`); `None` for an incomplete
    /// trailing `<Item/>`.
    pub attribute: Option<String>,
    /// `Amount` text; `None` when the source item had no `<Amount>` (e.g.
    /// TradeShip 100438 `Might`).  Kept missing instead of being shifted.
    pub amount: Option<String>,
}

/// `ExpeditionAttribute` section shared by Item and Vehicle editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExpeditionFields {
    /// `BaseMorale`.
    pub base_morale: Option<String>,
    /// `ExpeditionAttributes/Item` list in document order.
    pub attributes: Vec<ExpeditionAttribute>,
    /// `ItemDifficulties` (e.g. `Easy;Average`).  Legacy save always wrote
    /// `Hard`; the port preserves and only writes when changed.
    pub item_difficulties: Option<String>,
    /// `FluffText` GUID.  Legacy save always wrote the description GUID.
    pub fluff_text: Option<String>,
}

impl ExpeditionFields {
    /// Read the standard `Values/ExpeditionAttribute` section.
    pub fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ExpeditionAttribute") else {
            return out;
        };
        out.base_morale = leaf_value(doc, section, "BaseMorale");
        out.item_difficulties = leaf_value(doc, section, "ItemDifficulties");
        out.fluff_text = leaf_value(doc, section, "FluffText");
        if let Some(list) = doc.child(section, "ExpeditionAttributes") {
            for item in doc.children_named(list, "Item") {
                let attribute = leaf_value(doc, item, "Attribute");
                let amount = leaf_value(doc, item, "Amount");
                if attribute.is_none() && amount.is_none() {
                    // Empty trailing `<Item/>` placeholders are not data.
                    continue;
                }
                out.attributes
                    .push(ExpeditionAttribute { attribute, amount });
            }
        }
        out
    }

    /// Display text for each attribute (`XMLREADEXPEDITION` 61463–61467):
    /// known attributes map to their display name, unknown ones render as
    /// `<<GUID>>`.
    pub fn display_attributes<F: Fn(&str) -> Option<String>>(
        &self,
        name_of: F,
    ) -> Vec<(String, String)> {
        self.attributes
            .iter()
            .filter_map(|entry| {
                let attribute = entry.attribute.as_deref()?;
                let display = match name_of(attribute) {
                    Some(name) if !name.is_empty() => name,
                    _ => format!("<<{attribute}>>"),
                };
                Some((display, entry.amount.clone().unwrap_or_default()))
            })
            .collect()
    }

    /// Return the first six attribute slots in the GUI's fixed six-row form
    /// (values beyond six are preserved in the model but are not editable).
    pub fn six_slots(&self) -> Vec<Option<ExpeditionAttribute>> {
        (0..6)
            .map(|idx| self.attributes.get(idx).cloned())
            .collect()
    }

    fn is_empty(&self) -> bool {
        self.base_morale.is_none()
            && self.attributes.is_empty()
            && self.item_difficulties.is_none()
            && self.fluff_text.is_none()
    }

    fn patch(
        &self,
        baseline: &Self,
        doc: &mut Document,
        values: NodeId,
        is_new: bool,
    ) -> EditorResult<bool> {
        let mut changed = false;
        if self == baseline {
            return Ok(false);
        }
        // BaseMorale
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "BaseMorale",
            &self.base_morale,
            &baseline.base_morale,
        )?;
        // Attribute list
        if self.attributes != baseline.attributes {
            // Slots without an amount are not written (56645, 59535).
            let list: Vec<(Option<&str>, Option<&str>)> = self
                .attributes
                .iter()
                .filter(|a| a.amount.as_deref().map_or(0, autoit_int) != 0)
                .map(|a| (a.attribute.as_deref(), a.amount.as_deref()))
                .collect();
            rebuild_item_list(
                doc,
                values,
                &["ExpeditionAttribute", "ExpeditionAttributes"],
                list.is_empty(),
                |doc, parent| {
                    for (attribute, amount) in &list {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(attribute) = attribute {
                            append_leaf(doc, item, "Attribute", attribute)?;
                        }
                        if let Some(amount) = amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
            changed = true;
        }
        // ItemDifficulties / FluffText: preserve existing values.  On new
        // assets the legacy defaults (Hard, description GUID) are written by
        // the caller setting them in the model or by `new()`; absent values
        // are not injected into existing assets.
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "ItemDifficulties",
            &self.item_difficulties,
            &baseline.item_difficulties,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ExpeditionAttribute"],
            "FluffText",
            &self.fluff_text,
            &baseline.fluff_text,
        )?;
        if is_new && self.is_empty() && baseline.is_empty() {
            return Ok(changed);
        }
        Ok(changed)
    }
}

/// `SETEXPEDITION` result: the chosen attribute key and its default amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExpeditionSelection {
    /// Attribute key stored in `ExpeditionAttributes/Item/Attribute`.
    pub attribute: String,
    /// `1` when the key contains `perk`, otherwise `15` (49328–49332).
    pub amount: String,
}

/// Resolve a `SETEXPEDITION` dialog choice (49320–49334).
///
/// `reverse` maps the dialog's display/GUID text to the XML attribute key
/// (the original `$ODICTEXP`).  The amount is `1` for keys containing `perk`
/// (case-insensitive, as AutoIt `StringInStr` defaults to case-insensitive)
/// and `15` otherwise.
pub fn resolve_expedition_selection(
    selected: &str,
    reverse: &BTreeMap<String, String>,
) -> Option<ExpeditionSelection> {
    let selected = selected.trim();
    if selected.is_empty() {
        return None;
    }
    let attribute = reverse
        .get(selected)
        .cloned()
        .unwrap_or_else(|| selected.to_string());
    let amount = if attribute.to_lowercase().contains("perk") {
        "1"
    } else {
        "15"
    };
    Some(ExpeditionSelection {
        attribute,
        amount: amount.to_string(),
    })
}

/// One entry of `Cost/Costs` or `Upgradable/UpgradeCost` (51196–51256).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CostItem {
    /// `Ingredient` GUID; may be absent in real data (e.g. AirShip 114166
    /// uses `VectorElement` inheritance instead).
    pub ingredient: Option<String>,
    /// `Amount`; may be absent for placeholder cost entries.
    pub amount: Option<String>,
}

impl CostItem {
    /// Whether the item carries no data at all.
    pub fn is_empty(&self) -> bool {
        self.ingredient.is_none() && self.amount.is_none()
    }
}

/// One entry of `Maintenance/Maintenances` (51245–51255, 59877–59900).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MaintenanceItem {
    /// `Product` GUID.
    pub product: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
    /// `InactiveAmount` (only for product `1010017` in the legacy saver).
    pub inactive_amount: Option<String>,
}

impl MaintenanceItem {
    /// Whether the item carries no data at all.
    pub fn is_empty(&self) -> bool {
        self.product.is_none() && self.amount.is_none()
    }
}

/// Regional default material used by `XMLGETCOSTSFARMSFACTORIES` when an
/// `Amount` exists without an `Ingredient` (51203–51236).
pub fn effective_cost_ingredient(
    region_africa: bool,
    index: usize,
    item: &CostItem,
) -> Option<String> {
    if let Some(ingredient) = &item.ingredient {
        return Some(ingredient.clone());
    }
    if item.amount.is_some() {
        let table = if region_africa {
            &MATERIAL_AFRICA
        } else {
            &MATERIAL_MODERATE
        };
        table.get(index).map(|s| (*s).to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

/// Build a new child element with optional text and append it.
fn append_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    let node = doc.new_element(name)?;
    doc.append_child(parent, node)?;
    Ok(node)
}

/// Build a new child element with text (if non-empty) and append it.
fn append_leaf(
    doc: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> EditorResult<NodeId> {
    let node = append_child(doc, parent, name)?;
    if !value.is_empty() {
        doc.set_text_content(node, value)?;
    }
    Ok(node)
}

/// Find or create the direct child `name`.
fn ensure_child(doc: &mut Document, parent: NodeId, name: &str) -> EditorResult<NodeId> {
    if let Some(node) = doc.child(parent, name) {
        return Ok(node);
    }
    append_child(doc, parent, name)
}

/// Walk direct children by name.
fn walk_path(doc: &Document, mut node: NodeId, path: &[&str]) -> Option<NodeId> {
    for segment in path {
        node = doc.child(node, segment)?;
    }
    Some(node)
}

/// Find or create a nested path below `root`.
fn ensure_path(doc: &mut Document, root: NodeId, path: &[&str]) -> EditorResult<NodeId> {
    let mut node = root;
    for segment in path {
        node = ensure_child(doc, node, segment)?;
    }
    Ok(node)
}

/// Trimmed text of the first direct child `name`, treating empty as absent.
fn leaf_value(doc: &Document, parent: NodeId, name: &str) -> Option<String> {
    let node = doc.child(parent, name)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Trimmed text at a nested path, treating empty as absent.
fn path_value(doc: &Document, root: NodeId, path: &[&str]) -> Option<String> {
    let node = walk_path(doc, root, path)?;
    let text = doc.text_content(node)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Find the `<Values>` child of an asset.
fn values_of(doc: &Document, asset: NodeId) -> Option<NodeId> {
    doc.child(asset, "Values")
}

/// Find an `<Asset>` by its `Values/Standard/GUID`.
fn find_asset_node(doc: &Document, guid: &str) -> Option<NodeId> {
    for root in doc.root_elements() {
        if doc.name(root) == Some("Asset") && asset_guid(doc, root).as_deref() == Some(guid) {
            return Some(root);
        }
        for node in doc.descendants_named(root, "Asset") {
            if asset_guid(doc, node).as_deref() == Some(guid) {
                return Some(node);
            }
        }
    }
    None
}

/// Public lookup of an `<Asset>` node by its `Values/Standard/GUID`.
pub fn find_asset(doc: &Document, guid: &str) -> Option<NodeId> {
    find_asset_node(doc, guid)
}

/// Template name of an `<Asset>` node.
pub fn asset_template_name(doc: &Document, asset: NodeId) -> Option<String> {
    asset_template(doc, asset)
}

/// `Values/Standard/GUID` of an `<Asset>` node.
pub fn asset_guid_value(doc: &Document, asset: NodeId) -> Option<String> {
    asset_guid(doc, asset)
}

/// `<Values>` child of an `<Asset>` node.
pub fn values_node(doc: &Document, asset: NodeId) -> Option<NodeId> {
    values_of(doc, asset)
}

/// GUID of an asset node.
fn asset_guid(doc: &Document, asset: NodeId) -> Option<String> {
    path_value(doc, asset, &["Values", "Standard", "GUID"])
}

/// Template of an asset node.
fn asset_template(doc: &Document, asset: NodeId) -> Option<String> {
    leaf_value(doc, asset, "Template")
}

/// Create a detached minimal `<Asset>` document shell.
fn asset_shell(guid: &str, template: &str, standard: &StandardFields) -> EditorResult<Document> {
    let mut xml = String::from("<Asset><Template>");
    xml.push_str(&escape_xml_text(template));
    xml.push_str("</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    if let Some(name) = &standard.name {
        xml.push_str(&format!("<Name>{}</Name>", escape_xml_text(name)));
    }
    if let Some(icon) = &standard.icon_filename {
        xml.push_str(&format!(
            "<IconFilename>{}</IconFilename>",
            escape_xml_text(icon)
        ));
    }
    if let Some(info) = &standard.info_description {
        xml.push_str(&format!(
            "<InfoDescription>{}</InfoDescription>",
            escape_xml_text(info)
        ));
    }
    xml.push_str("</Standard></Values></Asset>");
    Document::parse(&xml).map_err(EditorObjectError::from)
}

/// Escape XML text for the few places where we build small fragments.
fn escape_xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape an XML attribute value.
fn escape_xml_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Remove every direct child element named `name` from `parent`.
fn remove_children_named(doc: &mut Document, parent: NodeId, name: &str) {
    let ids: Vec<NodeId> = doc.children_named(parent, name).collect();
    for id in ids {
        let _ = doc.remove(id);
    }
}

/// Whether an element can be pruned: no attributes, no element/comment/PI/CDATA
/// children and only whitespace text.
fn is_prunable_wrapper(doc: &Document, node: NodeId) -> bool {
    if doc.node_kind(node) != Some(NodeKind::Element) {
        return false;
    }
    if !doc.attrs(node).is_empty() {
        return false;
    }
    for child in doc.children(node) {
        match doc.node_kind(child) {
            Some(NodeKind::Text) => {
                if !doc
                    .text_content(child)
                    .map(|t| t.trim().is_empty())
                    .unwrap_or(true)
                {
                    return false;
                }
            }
            Some(NodeKind::Comment) | Some(NodeKind::ProcessingInstruction) => return false,
            Some(NodeKind::Element) | Some(NodeKind::CData) => return false,
            _ => return false,
        }
    }
    true
}

/// Remove empty wrapper elements that became empty after a leaf was deleted.
/// Stops before the section root (a direct child of `Values`) so empty
/// top-level sections such as `<DivingBellUpgrade/>` stay in place like the
/// real data.
fn prune_empty_wrappers(doc: &mut Document, values: NodeId, start: Option<NodeId>) {
    let mut current = start;
    while let Some(node) = current {
        if node == values || doc.parent(node) == Some(values) {
            break;
        }
        if !is_prunable_wrapper(doc, node) {
            break;
        }
        let parent = doc.parent(node);
        if doc.remove(node).is_err() {
            break;
        }
        current = parent;
    }
}

/// Find the existing container at `path` below `values`.
fn existing_container(doc: &Document, values: NodeId, path: &[&str]) -> Option<NodeId> {
    walk_path(doc, values, path)
}

/// Remove the container at `path` if present and prune now-empty wrappers.
fn remove_container(doc: &mut Document, values: NodeId, path: &[&str]) {
    if let Some(node) = existing_container(doc, values, path) {
        let parent = doc.parent(node);
        let _ = doc.remove(node);
        prune_empty_wrappers(doc, values, parent);
    }
}

/// Set or clear a plain leaf field under `path` below `values` (relative to
/// `Values`).  Returns `true` when the DOM changed.
fn patch_text(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            let node = if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
                existing
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
                node
            };
            let _ = node;
            Ok(true)
        }
    }
}

/// Normalize an optional field: empty/whitespace-only becomes `None`.
fn normalize_opt(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Set or clear a `Value`/`Percental` pair under `path` below `values`.
///
/// `ensure_percental`: when the field is written, also ensure
/// `<Percental>1</Percental>` (the legacy save code for this field).  When the
/// field is cleared, the sibling `Percental` is removed as well and the empty
/// wrapper pruned.
fn patch_percental(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: &Option<String>,
    baseline: &Option<String>,
    ensure_percental: bool,
) -> EditorResult<bool> {
    let normalized_current = normalize_opt(current);
    let normalized_base = normalize_opt(baseline);
    if normalized_current == normalized_base {
        return Ok(false);
    }
    match normalized_current {
        None => {
            if let Some(parent) = existing_container(doc, values, path) {
                let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
                for target in targets {
                    doc.remove(target)?;
                }
                if ensure_percental {
                    let percentals: Vec<NodeId> = doc.children_named(parent, "Percental").collect();
                    for target in percentals {
                        doc.remove(target)?;
                    }
                }
                prune_empty_wrappers(doc, values, Some(parent));
            }
            Ok(true)
        }
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, &value)?;
            } else {
                let node = append_child(doc, parent, field)?;
                doc.set_text_content(node, &value)?;
            }
            if ensure_percental {
                if let Some(existing) = doc.child(parent, "Percental") {
                    doc.set_text_content(existing, "1")?;
                } else {
                    append_leaf(doc, parent, "Percental", "1")?;
                }
            }
            Ok(true)
        }
    }
}

/// Boolean leaf field written as `1`/`0` (or with a custom true value).
#[allow(clippy::too_many_arguments)]
fn patch_bool(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: bool,
    baseline: bool,
    true_value: &str,
    false_is_removal: bool,
) -> EditorResult<bool> {
    if current == baseline {
        return Ok(false);
    }
    if current {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, true_value)?;
        } else {
            append_leaf(doc, parent, field, true_value)?;
        }
    } else if false_is_removal {
        if let Some(parent) = existing_container(doc, values, path) {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            for target in targets {
                doc.remove(target)?;
            }
            prune_empty_wrappers(doc, values, Some(parent));
        }
    } else {
        let parent = ensure_path(doc, values, path)?;
        if let Some(existing) = doc.child(parent, field) {
            doc.set_text_content(existing, "0")?;
        } else {
            append_leaf(doc, parent, field, "0")?;
        }
    }
    Ok(true)
}

/// Rebuild the `<Item>` list under `path` when the typed list changed.
///
/// Existing `<Item>` children are removed and the closure appends new ones
/// into the (reused, if present) container.  Other children/comments of the
/// container are left alone.  When `list_is_empty` and the container existed,
/// the container itself is removed unless `keep_container` is set.
fn rebuild_item_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, "Item");
    build(doc, container)?;
    Ok(())
}

/// Rebuild a container with a custom child name (`CraftingCosts`/`AssemblyOptions`
/// both use `Item`, `PublicServiceOutputs` too).
fn rebuild_named_list<F>(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    child_name: &str,
    list_is_empty: bool,
    build: F,
) -> EditorResult<()>
where
    F: FnOnce(&mut Document, NodeId) -> EditorResult<()>,
{
    let existing = existing_container(doc, values, path);
    if list_is_empty {
        if existing.is_some() {
            remove_container(doc, values, path);
        }
        return Ok(());
    }
    let container = match existing {
        Some(node) => node,
        None => ensure_path(doc, values, path)?,
    };
    remove_children_named(doc, container, child_name);
    build(doc, container)?;
    Ok(())
}

/// Ensure a section container exists (used when writing a leaf into it).
fn ensure_section(doc: &mut Document, values: NodeId, name: &str) -> EditorResult<NodeId> {
    ensure_child(doc, values, name)
}

/// Read an item list (`<Item>` children) with a closure extracting its fields.
fn read_item_list<T, F>(doc: &Document, values: NodeId, path: &[&str], mut extract: F) -> Vec<T>
where
    F: FnMut(&Document, NodeId) -> Option<T>,
{
    let Some(container) = walk_path(doc, values, path) else {
        return Vec::new();
    };
    doc.children_named(container, "Item")
        .filter_map(|item| extract(doc, item))
        .collect()
}

/// Read a `Value` leaf inside `path`, optionally scaling when `Percental != 1`.
fn read_value_with_percental(
    doc: &Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    scale: bool,
) -> Option<String> {
    let node = walk_path(doc, values, path)?;
    let value = leaf_value(doc, node, field)?;
    if scale {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&value, percental.as_deref())
    } else {
        Some(value)
    }
}

// ---------------------------------------------------------------------------
// Standard fields
// ---------------------------------------------------------------------------

/// `Values/Standard` fields edited by all three editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StandardFields {
    /// `Name` / display name (`$ONAME`).  On load this is the XML `Name`; the
    /// GUI can replace it with `TEXTFORID(guid)` when a translation table is
    /// available.  On save it is written only when changed.
    pub name: Option<String>,
    /// `IconFilename`.
    pub icon_filename: Option<String>,
    /// `InfoDescription` text GUID (`$GUID_D`).
    pub info_description: Option<String>,
}

impl StandardFields {
    /// Read `Values/Standard`.
    pub fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(standard) = doc.child(values, "Standard") else {
            return Self::default();
        };
        Self {
            name: leaf_value(doc, standard, "Name"),
            icon_filename: leaf_value(doc, standard, "IconFilename"),
            info_description: leaf_value(doc, standard, "InfoDescription"),
        }
    }
}

/// Patch `Values/Standard` with the editor-specific name/icon policy.
///
/// * `clean_name`: item editor writes `CLEANSTRING($ONAME)` (lower-case,
///   sanitised), vehicle/public editors write `$ONAME` verbatim.  This mirrors
///   56396–56400, 59438–59444 and 60745–60751.
/// * The icon is written only when the caller changed it: a new name alone
///   does not bring a new PNG.
fn patch_standard(
    doc: &mut Document,
    values: NodeId,
    current: &StandardFields,
    baseline: &StandardFields,
    clean_name: bool,
) -> EditorResult<bool> {
    let mut changed = false;
    if normalize_opt(&current.name) != normalize_opt(&baseline.name) {
        let desired = normalize_opt(&current.name).map(|name| {
            if clean_name {
                clean_string(&name, 1)
            } else {
                name
            }
        });
        changed |= patch_text(doc, values, &["Standard"], "Name", &desired, &baseline.name)?;
    }
    changed |= patch_text(
        doc,
        values,
        &["Standard"],
        "IconFilename",
        &current.icon_filename,
        &baseline.icon_filename,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["Standard"],
        "InfoDescription",
        &current.info_description,
        &baseline.info_description,
    )?;
    Ok(changed)
}

// ---------------------------------------------------------------------------
// ModOp request plan
// ---------------------------------------------------------------------------

/// One companion `<ModOp>` emitted by a legacy save routine that could not be
/// expressed as a patch of the edited asset itself.
///
/// `op_type` keeps the exact legacy spelling/casing (`add`, `remove`,
/// `addnextSibling`, `addprevsibling`, `replace`, …) because mods in the
/// wild are written by that code.  `payload` is the already-serialized child
/// markup; `to_xml` wraps it exactly like the AutoIt line writers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModOpRequest {
    /// `Type` attribute (legacy spelling).
    pub op_type: String,
    /// `GUID` attribute (may be a comma-separated list for the legacy
    /// `EffectForward` fixes).
    pub guid: String,
    /// `Path` attribute.
    pub path: String,
    /// Child markup (empty for `remove`).
    pub payload: String,
}

impl ModOpRequest {
    /// Create a request.
    pub fn new(op_type: &str, guid: &str, path: &str, payload: impl Into<String>) -> Self {
        Self {
            op_type: op_type.to_string(),
            guid: guid.to_string(),
            path: path.to_string(),
            payload: payload.into(),
        }
    }

    /// Render the `<ModOp>` element (no XML declaration / `<ModOps>` wrapper).
    pub fn to_xml(&self) -> String {
        let mut xml = format!(
            "<ModOp Type=\"{}\" GUID=\"{}\" Path=\"{}\"",
            escape_xml_attr(&self.op_type),
            escape_xml_attr(&self.guid),
            escape_xml_attr(&self.path)
        );
        if self.payload.is_empty() && self.op_type.eq_ignore_ascii_case("remove") {
            xml.push_str(" />");
            return xml;
        }
        xml.push('>');
        xml.push_str(&self.payload);
        xml.push_str("</ModOp>");
        xml
    }
}

/// Render a `<ModOps>` document from requests.
pub fn modops_document(requests: &[ModOpRequest]) -> String {
    let mut out = String::from("<ModOps>\n");
    for request in requests {
        out.push_str(&request.to_xml());
        out.push('\n');
    }
    out.push_str("</ModOps>\n");
    out
}

// ---------------------------------------------------------------------------
// Item editor
// ---------------------------------------------------------------------------

/// `Values/Item` fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemFields {
    /// `MaxStackSize`.
    pub max_stack_size: Option<String>,
    /// `Rarity` (`Common`/`Uncommon`/`Rare`/`Epic`/`Legendary`).
    pub rarity: Option<String>,
    /// `ItemType` (e.g. `Specialist`, `Normal`).
    pub item_type: Option<String>,
    /// `Allocation` (e.g. `GuildHouse`, `Ship`, `TownHall`).
    pub allocation: Option<String>,
    /// `TradePrice`.
    pub trade_price: Option<String>,
}

/// Effective default allocation chosen by `LOADITEMXML_INTERNAL` (49477–49490)
/// before `Item/Allocation` overrides it.
pub fn default_allocation_for_template(template: &str) -> Option<&'static str> {
    match template {
        "ItemSpecialAction" | "ShipSpecialist" | "VehicleItem" => Some("Ship"),
        "GuildhouseItem" => Some("Guildhouse"),
        "HarborOfficeItem" => Some("HarborOffice"),
        "TownhallItem" => Some("Townhall"),
        _ => None,
    }
}

/// `Values/ItemAction` fields (only saved for `ItemSpecialAction`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemActionFields {
    /// `ActiveBuff` GUID.
    pub active_buff: Option<String>,
    /// `ItemAction` (e.g. `SHIELD`).
    pub item_action: Option<String>,
    /// `ActionTarget` GUID (legacy saver wrongly wrote `ItemTarget`).
    pub action_target: Option<String>,
    /// `ActionScope` (legacy saver wrongly wrote `ItemScope`).
    pub action_scope: Option<String>,
    /// `IsDestroyedAfterCooldown` (`1`/`0`).
    pub is_destroyed_after_cooldown: bool,
    /// `CanEndItemAction` (`1`/`0`).
    pub can_end_item_action: bool,
    /// `StopMovementOnInteraction` (`1`/`0`).
    pub stop_movement_on_interaction: bool,
    /// `Charges`.
    pub charges: Option<String>,
    /// `ActionDuration` in the GUI's `m:ss` form (`SECTOMIN(ms/1000)`).
    pub action_duration: Option<String>,
    /// `ActionCooldown` in the GUI's `m:ss` form.
    pub action_cooldown: Option<String>,
    /// `ActionDistance`.
    pub action_distance: Option<String>,
}

impl ItemActionFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "ItemAction") else {
            return Self::default();
        };
        let bool_of = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| autoit_int(&value) != 0)
                .unwrap_or(false)
        };
        Self {
            active_buff: leaf_value(doc, section, "ActiveBuff"),
            item_action: leaf_value(doc, section, "ItemAction"),
            action_target: leaf_value(doc, section, "ActionTarget"),
            action_scope: leaf_value(doc, section, "ActionScope"),
            is_destroyed_after_cooldown: bool_of("IsDestroyedAfterCooldown"),
            can_end_item_action: bool_of("CanEndItemAction"),
            stop_movement_on_interaction: bool_of("StopMovementOnInteraction"),
            charges: leaf_value(doc, section, "Charges"),
            action_duration: leaf_value(doc, section, "ActionDuration")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_cooldown: leaf_value(doc, section, "ActionCooldown")
                .and_then(|ms| ms_to_minutes_seconds(&ms)),
            action_distance: leaf_value(doc, section, "ActionDistance"),
        }
    }
}

/// `Values/FactoryUpgrade/AdditionalOutput/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AdditionalOutput {
    /// `Product` (empty for the boost entry that uses
    /// `ForceProductSameAsFactoryOutput`).
    pub product: Option<String>,
    /// `ForceProductSameAsFactoryOutput` presence (`"1"`).
    pub force_same_as_factory_output: bool,
    /// `AdditionalOutputCycle`.
    pub additional_output_cycle: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

impl AdditionalOutput {
    /// Whether this is the "boost output" entry bound to the GUI's
    /// amount/ratio fields (56435–56440).
    pub fn is_boost(&self) -> bool {
        self.force_same_as_factory_output
    }
}

/// `Values/FactoryUpgrade/ReplaceInputs/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReplaceInput {
    /// `OldInput`.
    pub old_input: Option<String>,
    /// `NewInput`.
    pub new_input: Option<String>,
}

/// `Values/FactoryUpgrade/InputAmountUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputAmount {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount` (negative means removal, 56588–56594 / 49696–49705).
    pub amount: Option<String>,
}

/// `Values/FactoryUpgrade` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FactoryUpgrade {
    /// `ProductivityUpgrade/Value` (percent).
    pub productivity: Option<String>,
    /// `ReplaceInputs/Item`.
    pub replace_inputs: Vec<ReplaceInput>,
    /// `InputAmountUpgrade/Item`.
    pub input_amounts: Vec<InputAmount>,
    /// `AdditionalOutput/Item`, in document order (boost + regular).
    pub additional_outputs: Vec<AdditionalOutput>,
    /// `NeededAreaPercentUpgrade/Value` (no `Percental` sibling).
    pub needed_area_percent: Option<String>,
    /// `AddedFertility` GUID.
    pub added_fertility: Option<String>,
}

impl FactoryUpgrade {
    /// First boost output entry (`ForceProductSameAsFactoryOutput`).
    pub fn boost_output(&self) -> Option<&AdditionalOutput> {
        self.additional_outputs
            .iter()
            .find(|entry| entry.is_boost())
    }

    /// Set or replace the boost output entry, keeping regular outputs.  This
    /// mirrors the GUI's amount/ratio pair (56431–56440).
    pub fn set_boost_output(&mut self, amount: Option<String>, cycle: Option<String>) {
        self.additional_outputs.retain(|entry| !entry.is_boost());
        if let (Some(amount), Some(cycle)) = (amount, cycle) {
            self.additional_outputs.insert(
                0,
                AdditionalOutput {
                    product: None,
                    force_same_as_factory_output: true,
                    additional_output_cycle: Some(cycle),
                    amount: Some(amount),
                },
            );
        }
    }

    /// Regular (product-bearing) additional outputs.
    pub fn regular_outputs(&self) -> impl Iterator<Item = &AdditionalOutput> {
        self.additional_outputs
            .iter()
            .filter(|entry| !entry.is_boost())
    }
}

/// `Values/DivingBellUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DivingBellUpgrade {
    /// `RarityWeightUpgrade/{Uncommon,Rare,Epic,Legendary}/AdditionalWeight`.
    pub rarity_uncommon: Option<String>,
    /// Rare rarity weight.
    pub rarity_rare: Option<String>,
    /// Epic rarity weight.
    pub rarity_epic: Option<String>,
    /// Legendary rarity weight.
    pub rarity_legendary: Option<String>,
    /// `AllocationWeightUpgrade/GuildHouse/AdditionalWeight`.
    pub allocation_guild_house: Option<String>,
    /// TownHall allocation weight.
    pub allocation_town_hall: Option<String>,
    /// HarborOffice allocation weight.
    pub allocation_harbor_office: Option<String>,
    /// Ship allocation weight.
    pub allocation_ship: Option<String>,
    /// SailShip allocation weight.
    pub allocation_sail_ship: Option<String>,
    /// SteamShip allocation weight.
    pub allocation_steam_ship: Option<String>,
    /// Warship allocation weight.
    pub allocation_warship: Option<String>,
    /// Tradeship allocation weight.
    pub allocation_tradeship: Option<String>,
    /// Museum allocation weight.
    pub allocation_museum: Option<String>,
    /// Zoo allocation weight.
    pub allocation_zoo: Option<String>,
    /// `ScrapAmountLevelUpgrade/Value`.
    pub scrap_amount_level: Option<String>,
}

impl DivingBellUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "DivingBellUpgrade") else {
            return out;
        };
        let read = |path: &[&str], field: &str| -> Option<String> {
            let node = walk_path(doc, section, path)?;
            leaf_value(doc, node, field)
        };
        out.rarity_uncommon = read(&["RarityWeightUpgrade", "Uncommon"], "AdditionalWeight");
        out.rarity_rare = read(&["RarityWeightUpgrade", "Rare"], "AdditionalWeight");
        out.rarity_epic = read(&["RarityWeightUpgrade", "Epic"], "AdditionalWeight");
        out.rarity_legendary = read(&["RarityWeightUpgrade", "Legendary"], "AdditionalWeight");
        out.allocation_guild_house = read(
            &["AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
        );
        out.allocation_town_hall =
            read(&["AllocationWeightUpgrade", "TownHall"], "AdditionalWeight");
        out.allocation_harbor_office = read(
            &["AllocationWeightUpgrade", "HarborOffice"],
            "AdditionalWeight",
        );
        out.allocation_ship = read(&["AllocationWeightUpgrade", "Ship"], "AdditionalWeight");
        out.allocation_sail_ship =
            read(&["AllocationWeightUpgrade", "SailShip"], "AdditionalWeight");
        out.allocation_steam_ship = read(
            &["AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
        );
        out.allocation_warship = read(&["AllocationWeightUpgrade", "Warship"], "AdditionalWeight");
        out.allocation_tradeship = read(
            &["AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
        );
        out.allocation_museum = read(&["AllocationWeightUpgrade", "Museum"], "AdditionalWeight");
        out.allocation_zoo = read(&["AllocationWeightUpgrade", "Zoo"], "AdditionalWeight");
        out.scrap_amount_level = read(&["ScrapAmountLevelUpgrade"], "Value");
        out
    }
}

/// `Values/ResidenceUpgrade/NeedProvideNeedUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NeedProvideNeed {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `SubstituteNeed` GUID.
    pub substitute_need: Option<String>,
}

/// `Values/ResidenceUpgrade/GoodConsumptionUpgrade/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GoodConsumption {
    /// `ProvidedNeed` GUID.
    pub provided_need: Option<String>,
    /// `AmountInPercent`.
    pub amount_in_percent: Option<String>,
}

/// `Values/ResidenceUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResidenceUpgrade {
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `WorkforceModifierInPercent`.
    pub workforce_modifier_in_percent: Option<String>,
    /// `TaxModifierInPercent`.
    pub tax_modifier_in_percent: Option<String>,
    /// `NeedProvideNeedUpgrade/Item` list (all pairs are preserved; the old
    /// loader kept only the last pair in two scalar controls).
    pub need_provides: Vec<NeedProvideNeed>,
    /// `GoodConsumptionUpgrade/Item`.
    pub good_consumptions: Vec<GoodConsumption>,
}

/// `Values/PopulationUpgrade/InputBenefitModifier/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InputBenefit {
    /// `Product`.
    pub product: Option<String>,
    /// `AdditionalSupply`.
    pub additional_supply: Option<String>,
    /// `AdditionalHappiness`.
    pub additional_happiness: Option<String>,
    /// `AdditionalMoney`.
    pub additional_money: Option<String>,
    /// `AdditionalResearch`.
    pub additional_research: Option<String>,
}

/// `Values/PopulationUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PopulationUpgrade {
    /// `ResidentsUpgrade/Value` (real shape is one level, `Percental=1`).
    pub residents_upgrade: Option<String>,
    /// `StressUpgrade/Value` (`Percental=1` on save).
    pub stress_upgrade: Option<String>,
    /// `InputBenefitModifier/Item`.
    pub input_benefits: Vec<InputBenefit>,
}

/// `Values/CraftableItem/CraftingCosts/Item`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CraftableCost {
    /// `Product`.
    pub product: Option<String>,
    /// `Amount`.
    pub amount: Option<String>,
}

/// `Values/TradeShipUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TradeShipUpgrade {
    /// `ActiveTradePriceInPercent` as displayed by the GUI: XML value minus
    /// 100 (`-15` for an XML value of `85`).  The legacy saver wrote this
    /// nested; the port writes the scalar leaf.
    pub active_trade_price_in_percent: Option<String>,
    /// `LoadingSpeedUpgrade/Value` (percent).
    pub loading_speed: Option<String>,
}

/// `Values/VehicleUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleUpgradeFields {
    /// `MaintainanceUpgrade/Value` (source spelling `Maintainance`).
    pub maintainance: Option<String>,
    /// `IgnoreDamageFactorUpgrade/Value`.
    pub ignore_damage_factor: Option<String>,
    /// `IgnoreWeightFactorUpgrade/Value`.
    pub ignore_weight_factor: Option<String>,
    /// `ForwardSpeedUpgrade/Value`.
    pub forward_speed: Option<String>,
}

/// `Values/AttackerUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackerUpgradeFields {
    /// `UseProjectile == "111134"` (the flame-thrower checkbox).  Other
    /// projectile values are preserved untouched.
    pub flamethrower: bool,
    /// `DamageFactor/Building/Factor`.
    pub damage_building: Option<String>,
    /// `DamageFactor/SailShip/Factor`.
    pub damage_sail_ship: Option<String>,
    /// `DamageFactor/SteamShip/Factor` (legacy saver wrote `DamageSteamShip`).
    pub damage_steam_ship: Option<String>,
    /// `AccuracyUpgrade/Value`.
    pub accuracy: Option<String>,
    /// `AttackRangeUpgrade/Value`.
    pub attack_range: Option<String>,
    /// `LineOfSightRangeUpgrade/Value`.
    pub line_of_sight_range: Option<String>,
    /// `BaseDamageUpgrade/Value`.
    pub base_damage: Option<String>,
}

/// `Values/AttackableUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AttackableUpgradeFields {
    /// `SelfHealPausedTimeIfAttackedUpgrade` present (the "Active Healing"
    /// checkbox; save writes `Value=-100`, `Percental=1`).
    pub active_healing: bool,
    /// `MaxHitpointsUpgrade/Value`.
    pub max_hitpoints: Option<String>,
    /// `SelfHealUpgrade/Value`.
    pub self_heal: Option<String>,
    /// `DamageReceiveFactor/Normal/Factor`.
    pub resist_ships: Option<String>,
    /// `DamageReceiveFactor/Torpedo/Factor`.
    pub resist_torpedo: Option<String>,
    /// `DamageReceiveFactor/Cannon/Factor`.
    pub resist_cannon: Option<String>,
    /// `DamageReceiveFactor/BigBertha/Factor`.
    pub resist_big_bertha: Option<String>,
}

/// `Values/BuildingUpgrade` item-side fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BuildingUpgradeFields {
    /// `MaintenanceUpgrade/Value`.
    pub maintenance: Option<String>,
    /// `ResolverUnitCountUpgrade/Value` (no `Percental`).
    pub resolver_unit_count: Option<String>,
    /// `ResolverUnitDecreaseUpgrade/Value`.
    pub resolver_unit_decrease: Option<String>,
    /// `ReplacingWorkforce` GUID.
    pub replacing_workforce: Option<String>,
    /// `WorkforceAmountUpgrade/Value`.
    pub workforce_amount: Option<String>,
    /// `PublicServiceFullSatisfactionDistance/Value`.
    pub public_service_full_satisfaction_distance: Option<String>,
    /// `PublicServiceNoSatisfactionDistance/Value` (loaded separately; the
    /// legacy saver wrote the full-satisfaction value here).
    pub public_service_no_satisfaction_distance: Option<String>,
}

/// `Values/RepairCraneUpgrade`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RepairCraneUpgrade {
    /// `HealRadiusUpgrade/Value`.
    pub heal_radius: Option<String>,
    /// `HealPerMinuteUpgrade/Value`.
    pub heal_per_minute: Option<String>,
    /// `HealBuildingsPerMinuteUpgrade/Value` (legacy save mirrored
    /// `heal_per_minute`; the port loads it separately and mirrors only a
    /// changed `heal_per_minute`).
    pub heal_buildings_per_minute: Option<String>,
}

/// `Values/IncidentInfluencerUpgrade` (item editor's `$INFLUENCER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfluencerUpgrade {
    /// `RiotInfluenceUpgrade/Value` (display value; legacy load scales ×10
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `FireInfluenceUpgrade/Value`.
    pub fire: Option<String>,
    /// `IllnessInfluenceUpgrade/Value`.
    pub illness: Option<String>,
    /// `SpecialUnitHappinessThresholdUpgrade/Value` (not scaled).
    pub special_unit_happiness_threshold: Option<String>,
}

/// `Values/IncidentInfectableUpgrade` (item editor's `$INCREASER` array).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IncidentInfectableUpgrade {
    /// `IncidentRiotIncreaseUpgrade/Value` (display value; scaled ×10 on load
    /// when `Percental != 1`).
    pub riot: Option<String>,
    /// `IncidentFireIncreaseUpgrade/Value`.
    pub fire: Option<String>,
    /// `IncidentIllnessIncreaseUpgrade/Value`.
    pub illness: Option<String>,
    /// `IncidentArcticIllnessIncreaseUpgrade/Value`.
    pub arctic_illness: Option<String>,
    /// `IncidentExplosionIncreaseUpgrade/Value`.
    pub explosion: Option<String>,
}

/// `Values/KontorUpgrade` booleans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct KontorUpgrade {
    /// `HappinessIgnoresMorale`.
    pub happiness_ignores_morale: bool,
    /// `BlockBuyShare`.
    pub block_buy_share: bool,
    /// `BlockHostileTakeover`.
    pub block_hostile_takeover: bool,
}

/// One entry of `RewardPool/ItemsPool` (the passive-trade pool asset).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RewardPoolItem {
    /// `ItemLink` GUID.
    pub item_link: Option<String>,
    /// `MinAmount`.
    pub min_amount: Option<String>,
    /// `MaxAmount`.
    pub max_amount: Option<String>,
    /// `Weight`.
    pub weight: Option<String>,
}

/// `Values/PassiveTradeGoodGenUpgrade` plus the referenced `RewardPool`
/// contents when loaded with [`ItemEditor::load_with_pools`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PassiveTradeGen {
    /// `GenProbability`.
    pub probability: Option<String>,
    /// `GenPool` GUID.
    pub gen_pool: Option<String>,
    /// `RewardPool/ItemsPool/Item` entries (empty unless loaded with a pool
    /// lookup or filled by the GUI).
    pub pool_items: Vec<RewardPoolItem>,
}

/// `Item`/`Vehicle` editor `ItemEffect` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemEffectFields {
    /// `EffectTargets/Item/GUID` values in document order.
    pub targets: Vec<String>,
}

/// Full typed item editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemModel {
    /// Assembly GUID (`Values/Standard/GUID`).
    pub guid: String,
    /// Template name (`Asset/Template`).
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// `Values/Item`.
    pub item: ItemFields,
    /// `Values/ItemAction` (saved only for `ItemSpecialAction`).
    pub item_action: ItemActionFields,
    /// `Values/DivingBellUpgrade`.
    pub diving_bell: DivingBellUpgrade,
    /// `Values/FactoryUpgrade`.
    pub factory: FactoryUpgrade,
    /// `Values/ItemEffect`.
    pub item_effect: ItemEffectFields,
    /// `Values/ExpeditionAttribute`.
    pub expedition: ExpeditionFields,
    /// `Values/ResidenceUpgrade`.
    pub residence: ResidenceUpgrade,
    /// `Values/PopulationUpgrade`.
    pub population: PopulationUpgrade,
    /// `Values/CraftableItem/CraftingCosts/Item`.
    pub crafting_costs: Vec<CraftableCost>,
    /// `Values/TradeShipUpgrade`.
    pub trade_ship: TradeShipUpgrade,
    /// `Values/VehicleUpgrade`.
    pub vehicle: VehicleUpgradeFields,
    /// `Values/AttackerUpgrade`.
    pub attacker: AttackerUpgradeFields,
    /// `Values/AttackableUpgrade`.
    pub attackable: AttackableUpgradeFields,
    /// `Values/BuildingUpgrade`.
    pub building: BuildingUpgradeFields,
    /// `Values/ModuleOwnerUpgrade/ModuleLimitPercent`.
    pub module_limit_percent: Option<String>,
    /// `Values/InfluenceSourceUpgrade/InfluenceAmounUpgrade/Value` (real
    /// schema spells it `InfluenceAmounUpgrade`).
    pub influence_amount: Option<String>,
    /// `Values/PowerplantUpgrade/IndustrializationRangeUpgrade/Value`.
    pub powerplant_industrialization_range: Option<String>,
    /// `Values/CultureUpgrade/AttractivenessUpgrade/Value` (no `Percental`).
    pub attractiveness: Option<String>,
    /// `Values/VisitorHarborUpgrade/SpawnProbabilityFactor/Value`.
    pub visitor_harbor_spawn_probability: Option<String>,
    /// `Values/KontorUpgrade`.
    pub kontor: KontorUpgrade,
    /// `Values/RepairCraneUpgrade`.
    pub repair_crane: RepairCraneUpgrade,
    /// `Values/IndustrializableUpgrade/ProvideIndustrialization` (`1`/`0`).
    pub provide_industrialization: bool,
    /// `Values/ItemContainerUpgrade/SocketCountUpgrade/Value == 1`.
    pub socket_count_upgrade: bool,
    /// `Values/HeaterUpgrade/HeatRangeUpgrade/Value`.
    pub heater_range: Option<String>,
    /// `Values/IrrigationUpgrade/PipeCapacityUpgrade/Value` (no `Percental`).
    pub irrigation_pipe_capacity: Option<String>,
    /// `Values/PierUpgrade/PierSpeedUpgrade/Value`.
    pub pier_speed: Option<String>,
    /// `Values/ShipyardUpgrade/AddAssemblyOptions/Item/NewOption` values in
    /// order (the GUI exposes the first four, 49785–49804/57115–57127).
    pub shipyard_assembly_options: Vec<String>,
    /// `Values/PassiveTradeGoodGenUpgrade`.
    pub passive_trade: Option<PassiveTradeGen>,
    /// `Values/IncidentInfluencerUpgrade`.
    pub incident_influencer: IncidentInfluencerUpgrade,
    /// `Values/IncidentInfectableUpgrade`.
    pub incident_infectable: IncidentInfectableUpgrade,
    /// Origin list rows (save-side companion ModOps; populated from the
    /// `_lAllSources` cache by the caller, not stored in the asset).
    pub origins: Vec<OriginRow>,
    /// `$CNATETRELAWNEY` — add this craftable item to the Trelawney crafter
    /// (list 77) on save.
    pub nate_trelawney: bool,
    /// `$CNATEARCTIC` — add this craftable item to the Arctic crafter
    /// (list 117422) on save.
    pub nate_arctic: bool,
    /// `$FLAGCRAFTABLE` override; when `None` it is derived from
    /// `crafting_costs.is_empty()` as the original does (57054–57055).
    pub craftable_flag: Option<bool>,
}

impl ItemModel {
    /// Empty model with AutoIt `ZEROITEM($ALL)` defaults for a brand new item
    /// (`all = true`): `Allocation=Guildhouse`, `ItemType=Specialist`,
    /// `MaxStackSize=1`, `Rarity=Common` (52718–52880).
    pub fn new_item(template: &str, guid: &str, all: bool) -> Self {
        let mut model = Self {
            guid: guid.to_string(),
            template: template.to_string(),
            ..Self::default()
        };
        if all {
            model.item.allocation = Some("Guildhouse".to_string());
            model.item.item_type = Some("Specialist".to_string());
            model.item.max_stack_size = Some("1".to_string());
            model.item.rarity = Some("Common".to_string());
        }
        model
    }

    /// Whether the model's crafting list makes the item craftable
    /// (`$FLAGCRAFTABLE`, 57053–57055).
    pub fn is_craftable(&self) -> bool {
        self.craftable_flag
            .unwrap_or(!self.crafting_costs.is_empty())
    }
}

/// `ZEROITEM($ALL = 0)` (52718–52880) as a fresh typed model.
///
/// The legacy GUI zeroing mostly clears controls; this returns the equivalent
/// empty field state plus the `$ALL` new-object defaults.  Fields the source
/// forgot to reset (`IMAXSTACK`, `INUMCARGOSLOTS`, the last two ingredient
/// controls, `IEXPBASEMORALE` in `ZEROITEM`) are deliberately always cleared
/// here so a new object can never inherit stale editor values.
pub fn zero_item(all: bool) -> ItemModel {
    ItemModel::new_item("", "", all)
}

/// Default template used when a brand-new item is created before a template
/// is chosen in the GUI (the legacy `BTTEMPLATE` must be non-empty to save;
/// 56333–56335).
pub const DEFAULT_ITEM_TEMPLATE: &str = "GuildhouseItem";

/// Editor wrapper holding the current model and its frozen load baseline.
#[derive(Debug, Clone)]
pub struct ItemEditor {
    /// Mutable editor state (exposed for the GUI).
    pub model: ItemModel,
    /// State captured at load time (or empty for a new object).
    pub baseline: ItemModel,
    /// Whether this editor was created for a new object rather than loaded.
    pub is_new: bool,
}

impl ItemEditor {
    /// Start a new item editor (`ZEROITEM($ALL=1)`); `guid` is the freshly
    /// allocated GUID and `template` the chosen template.
    pub fn new(template: &str, guid: &str) -> Self {
        let model = ItemModel::new_item(template, guid, true);
        Self {
            baseline: ItemModel::default(),
            model,
            is_new: true,
        }
    }

    /// Load an item asset by GUID (no `RewardPool` lookup; `pool_items` stays
    /// empty).
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load an item from an already-located `<Asset>` node.  This avoids the
    /// document-wide GUID search and is the entry point for bulk sweeps.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        Self::load_impl_node(doc, asset)
    }

    /// Load an item asset by GUID, resolving a `PassiveTradeGoodGenUpgrade`
    /// `GenPool` through `lookup` so the reward-pool contents can be edited.
    /// `lookup` receives the pool GUID and returns the pool's asset document.
    pub fn load_with_pools<F>(doc: &Document, guid: &str, mut lookup: F) -> EditorResult<Self>
    where
        F: FnMut(&str) -> Option<Document>,
    {
        let mut editor = Self::load(doc, guid)?;
        if let Some(passive) = &mut editor.model.passive_trade
            && let Some(pool_guid) = passive.gen_pool.clone()
            && let Some(pool_doc) = lookup(&pool_guid)
            && let Some(pool_node) = find_asset_node(&pool_doc, &pool_guid)
        {
            passive.pool_items = read_reward_pool_items(&pool_doc, pool_node);
        }
        editor.baseline = editor.model.clone();
        Ok(editor)
    }

    /// Attach the contents of the referenced `RewardPool` after
    /// [`ItemEditor::load`] (the catalog/cache layer resolves
    /// `GenPool -> RewardPool` asset; use [`read_reward_pool_items`] on that
    /// asset).  The items become part of the baseline, so an unchanged save
    /// does not rewrite the pool; editing them produces a companion
    /// `RewardPool` ModOp in [`ItemEditor::save`].
    pub fn attach_passive_pool_items(&mut self, items: Vec<RewardPoolItem>) {
        if let Some(passive) = &mut self.model.passive_trade {
            passive.pool_items = items.clone();
            if let Some(base_passive) = &mut self.baseline.passive_trade {
                base_passive.pool_items = items;
            }
        }
    }

    fn load_impl_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;
        let mut model = ItemModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            item: ItemFields {
                max_stack_size: path_value(doc, values, &["Item", "MaxStackSize"]),
                rarity: path_value(doc, values, &["Item", "Rarity"])
                    .or_else(|| Some("Common".to_string())),
                item_type: path_value(doc, values, &["Item", "ItemType"]),
                allocation: path_value(doc, values, &["Item", "Allocation"])
                    .or_else(|| default_allocation_for_template(&template).map(str::to_string)),
                trade_price: path_value(doc, values, &["Item", "TradePrice"]),
            },
            item_action: ItemActionFields::from_values(doc, values),
            diving_bell: DivingBellUpgrade::from_values(doc, values),
            factory: FactoryUpgrade::from_values(doc, values),
            item_effect: ItemEffectFields {
                targets: read_item_list(
                    doc,
                    values,
                    &["ItemEffect", "EffectTargets"],
                    |doc, item| leaf_value(doc, item, "GUID"),
                ),
            },
            expedition: ExpeditionFields::from_values(doc, values),
            residence: ResidenceUpgrade::from_values(doc, values),
            population: PopulationUpgrade::from_values(doc, values),
            crafting_costs: read_item_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    if product.is_none() && amount.is_none() {
                        None
                    } else {
                        Some(CraftableCost { product, amount })
                    }
                },
            ),
            trade_ship: TradeShipUpgrade::from_values(doc, values),
            vehicle: VehicleUpgradeFields::from_values(doc, values),
            attacker: AttackerUpgradeFields::from_values(doc, values),
            attackable: AttackableUpgradeFields::from_values(doc, values),
            building: BuildingUpgradeFields::from_values(doc, values),
            module_limit_percent: path_value(
                doc,
                values,
                &["ModuleOwnerUpgrade", "ModuleLimitPercent"],
            ),
            influence_amount: read_value_with_percental(
                doc,
                values,
                &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
                "Value",
                false,
            ),
            powerplant_industrialization_range: read_value_with_percental(
                doc,
                values,
                &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
                "Value",
                false,
            ),
            attractiveness: path_value(
                doc,
                values,
                &["CultureUpgrade", "AttractivenessUpgrade", "Value"],
            ),
            visitor_harbor_spawn_probability: read_value_with_percental(
                doc,
                values,
                &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
                "Value",
                false,
            ),
            kontor: KontorUpgrade::from_values(doc, values),
            repair_crane: RepairCraneUpgrade::from_values(doc, values),
            provide_industrialization: path_value(
                doc,
                values,
                &["IndustrializableUpgrade", "ProvideIndustrialization"],
            )
            .map(|v| autoit_int(&v) != 0)
            .unwrap_or(false),
            socket_count_upgrade: path_value(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade", "Value"],
            )
            .map(|v| autoit_int(&v) == 1)
            .unwrap_or(false),
            heater_range: read_value_with_percental(
                doc,
                values,
                &["HeaterUpgrade", "HeatRangeUpgrade"],
                "Value",
                false,
            ),
            irrigation_pipe_capacity: path_value(
                doc,
                values,
                &["IrrigationUpgrade", "PipeCapacityUpgrade", "Value"],
            ),
            pier_speed: read_value_with_percental(
                doc,
                values,
                &["PierUpgrade", "PierSpeedUpgrade"],
                "Value",
                false,
            ),
            shipyard_assembly_options: read_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                |doc, item| leaf_value(doc, item, "NewOption"),
            ),
            passive_trade: PassiveTradeGen::from_values(doc, values),
            incident_influencer: IncidentInfluencerUpgrade::from_values(doc, values),
            incident_infectable: IncidentInfectableUpgrade::from_values(doc, values),
            origins: Vec::new(),
            nate_trelawney: false,
            nate_arctic: false,
            craftable_flag: None,
        };
        // `XGETMODELSTRING`/`IconFilename` normalisation is not applied: the
        // model keeps the real XML icon/name so an unchanged save is a no-op.
        model.craftable_flag = None;
        Ok(Self {
            baseline: model.clone(),
            model,
            is_new: false,
        })
    }

    /// `HANDLENATECONTROL` state for this item (72697–72711).
    pub fn nate_controls_enabled(&self) -> bool {
        nate_controls_enabled(self.model.nate_trelawney, self.model.nate_arctic)
    }

    /// `XMLREADEXPEDITION` display list for this item (61463–61467): unknown
    /// attributes render as `<<GUID>>`.
    pub fn expedition_display<F: Fn(&str) -> Option<String>>(
        &self,
        name_of: F,
    ) -> Vec<(String, String)> {
        self.model.expedition.display_attributes(name_of)
    }

    /// Whether saving would change anything (asset or companion plan).
    pub fn is_dirty(&self) -> bool {
        self.model != self.baseline
    }

    /// Save to the asset identified by `model.guid` in `doc` and refresh the
    /// baseline.  A no-op when nothing changed.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node (bulk sweeps / already-located node).
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &ItemSaveOptions,
    ) -> EditorResult<ItemSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new item has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_item(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
        )?;
        self.model = working;
        self.baseline = self.model.clone();
        report.changed = dirty;
        Ok(report)
    }

    /// Build a complete standalone `<Asset>` document for a new item and
    /// apply every field of the model.  `standard.name` must be set; the
    /// caller allocates the assembly GUID, `InfoDescription` GUID and any
    /// passive-pool GUID (legacy `GETFREEGUID`).
    pub fn render_new_asset(&mut self, options: &ItemSaveOptions) -> EditorResult<Document> {
        if self.model.guid.trim().is_empty() {
            return Err(EditorObjectError::MissingGuid("item"));
        }
        if self.model.template.trim().is_empty() {
            return Err(EditorObjectError::InvalidValue(
                "item template is required (56333-56335)".to_string(),
            ));
        }
        let clean_name = self
            .model
            .standard
            .name
            .as_deref()
            .map(|name| clean_string(name, 1));
        let mut shell_standard = self.model.standard.clone();
        if let Some(name) = clean_name {
            shell_standard.name = Some(name);
        }
        if shell_standard.icon_filename.is_none()
            && let Some(display) = &self.model.standard.name
        {
            shell_standard.icon_filename = Some(mod_icon_filename(display));
        }
        let mut doc = asset_shell(&self.model.guid, &self.model.template, &shell_standard)?;
        let asset = doc
            .root_element()
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let values = values_of(&doc, asset)
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        // Baseline: empty except the values already materialised by the shell.
        let mut baseline = self.baseline.clone();
        baseline.guid = self.model.guid.clone();
        baseline.template = self.model.template.clone();
        baseline.standard = self.model.standard.clone();
        // New assets get the legacy `ItemDifficulties=Hard` / fluff default
        // only when the caller did not set them.
        let mut model = self.model.clone();
        if model.expedition.item_difficulties.is_none() {
            model.expedition.item_difficulties = Some("Hard".to_string());
        }
        if model.expedition.fluff_text.is_none()
            && let Some(info) = &model.standard.info_description
        {
            model.expedition.fluff_text = Some(info.clone());
        }
        // A new passive-trade pool is created through the plan when goods are
        // present; the model's GenPool is allocated inside apply.
        let snapshot = model.clone();
        let mut working = model.clone();
        let mut report = apply_item(
            &mut doc,
            asset,
            values,
            &snapshot,
            &baseline,
            options,
            &mut working,
        )?;
        report.changed = true;
        self.model = working;
        Ok(doc)
    }
}

impl PassiveTradeGen {
    fn from_values(doc: &Document, values: NodeId) -> Option<Self> {
        let section = doc.child(values, "PassiveTradeGoodGenUpgrade")?;
        Some(Self {
            probability: leaf_value(doc, section, "GenProbability"),
            gen_pool: leaf_value(doc, section, "GenPool"),
            pool_items: Vec::new(),
        })
    }
}

impl ResidenceUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "ResidenceUpgrade") else {
            return out;
        };
        out.additional_happiness = leaf_value(doc, section, "AdditionalHappiness");
        out.workforce_modifier_in_percent = leaf_value(doc, section, "WorkforceModifierInPercent");
        out.tax_modifier_in_percent = leaf_value(doc, section, "TaxModifierInPercent");
        out.need_provides = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            |doc, item| {
                let provided = leaf_value(doc, item, "ProvidedNeed");
                let substitute = leaf_value(doc, item, "SubstituteNeed");
                if provided.is_none() && substitute.is_none() {
                    None
                } else {
                    Some(NeedProvideNeed {
                        provided_need: provided,
                        substitute_need: substitute,
                    })
                }
            },
        );
        out.good_consumptions = read_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            |doc, item| {
                let need = leaf_value(doc, item, "ProvidedNeed");
                let percent = leaf_value(doc, item, "AmountInPercent");
                if need.is_none() && percent.is_none() {
                    None
                } else {
                    Some(GoodConsumption {
                        provided_need: need,
                        amount_in_percent: percent,
                    })
                }
            },
        );
        out
    }
}

impl PopulationUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "PopulationUpgrade") else {
            return out;
        };
        out.residents_upgrade = leaf_value(
            doc,
            doc.child(section, "ResidentsUpgrade").unwrap_or(section),
            "Value",
        );
        out.stress_upgrade = leaf_value(
            doc,
            doc.child(section, "StressUpgrade").unwrap_or(section),
            "Value",
        );
        out.input_benefits = read_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            |doc, item| {
                let entry = InputBenefit {
                    product: leaf_value(doc, item, "Product"),
                    additional_supply: leaf_value(doc, item, "AdditionalSupply"),
                    additional_happiness: leaf_value(doc, item, "AdditionalHappiness"),
                    additional_money: leaf_value(doc, item, "AdditionalMoney"),
                    additional_research: leaf_value(doc, item, "AdditionalResearch"),
                };
                if entry.product.is_none()
                    && entry.additional_supply.is_none()
                    && entry.additional_happiness.is_none()
                    && entry.additional_money.is_none()
                    && entry.additional_research.is_none()
                {
                    None
                } else {
                    Some(entry)
                }
            },
        );
        out
    }
}

impl FactoryUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "FactoryUpgrade") else {
            return out;
        };
        out.productivity = read_value_with_percental(
            doc,
            values,
            &["FactoryUpgrade", "ProductivityUpgrade"],
            "Value",
            false,
        );
        out.needed_area_percent = path_value(
            doc,
            values,
            &["FactoryUpgrade", "NeededAreaPercentUpgrade", "Value"],
        );
        out.added_fertility = leaf_value(doc, section, "AddedFertility");
        out.replace_inputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            |doc, item| {
                let old_input = leaf_value(doc, item, "OldInput");
                let new_input = leaf_value(doc, item, "NewInput");
                if old_input.is_none() && new_input.is_none() {
                    None
                } else {
                    Some(ReplaceInput {
                        old_input,
                        new_input,
                    })
                }
            },
        );
        out.input_amounts = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let amount = leaf_value(doc, item, "Amount");
                if product.is_none() && amount.is_none() {
                    None
                } else {
                    Some(InputAmount { product, amount })
                }
            },
        );
        out.additional_outputs = read_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            |doc, item| {
                let product = leaf_value(doc, item, "Product");
                let cycle = leaf_value(doc, item, "AdditionalOutputCycle");
                let amount = leaf_value(doc, item, "Amount");
                let force = leaf_value(doc, item, "ForceProductSameAsFactoryOutput").is_some();
                if product.is_none() && cycle.is_none() && amount.is_none() && !force {
                    None
                } else {
                    Some(AdditionalOutput {
                        product,
                        force_same_as_factory_output: force,
                        additional_output_cycle: cycle,
                        amount,
                    })
                }
            },
        );
        out
    }
}

impl TradeShipUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "TradeShipUpgrade") else {
            return out;
        };
        out.active_trade_price_in_percent = leaf_value(doc, section, "ActiveTradePriceInPercent")
            .and_then(|raw| autoit_number(&raw).map(|number| format_autoit_number(number - 100.0)));
        out.loading_speed = read_value_with_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl VehicleUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintainance: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "MaintainanceUpgrade"],
                "Value",
                false,
            ),
            ignore_damage_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
                "Value",
                false,
            ),
            ignore_weight_factor: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
                "Value",
                false,
            ),
            forward_speed: read_value_with_percental(
                doc,
                values,
                &["VehicleUpgrade", "ForwardSpeedUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl AttackerUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackerUpgrade") else {
            return out;
        };
        out.flamethrower = leaf_value(doc, section, "UseProjectile")
            .map(|value| value == "111134")
            .unwrap_or(false);
        out.damage_building = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building", "Factor"],
        );
        out.damage_sail_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip", "Factor"],
        );
        out.damage_steam_ship = path_value(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip", "Factor"],
        );
        out.accuracy = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            false,
        );
        out.attack_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            false,
        );
        out.line_of_sight_range = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            false,
        );
        out.base_damage = read_value_with_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            false,
        );
        out
    }
}

impl AttackableUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let mut out = Self::default();
        let Some(section) = doc.child(values, "AttackableUpgrade") else {
            return out;
        };
        out.active_healing = walk_path(
            doc,
            section,
            &["SelfHealPausedTimeIfAttackedUpgrade", "Value"],
        )
        .and_then(|node| doc.text_content(node))
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
        out.max_hitpoints = path_value(
            doc,
            values,
            &["AttackableUpgrade", "MaxHitpointsUpgrade", "Value"],
        );
        out.self_heal = read_value_with_percental(
            doc,
            values,
            &["AttackableUpgrade", "SelfHealUpgrade"],
            "Value",
            false,
        );
        out.resist_ships = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Normal",
                "Factor",
            ],
        );
        out.resist_torpedo = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Torpedo",
                "Factor",
            ],
        );
        out.resist_cannon = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "Cannon",
                "Factor",
            ],
        );
        out.resist_big_bertha = path_value(
            doc,
            values,
            &[
                "AttackableUpgrade",
                "DamageReceiveFactor",
                "BigBertha",
                "Factor",
            ],
        );
        out
    }
}

impl BuildingUpgradeFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            maintenance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "MaintenanceUpgrade"],
                "Value",
                false,
            ),
            resolver_unit_count: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitCountUpgrade", "Value"],
            ),
            resolver_unit_decrease: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
                "Value",
                false,
            ),
            replacing_workforce: path_value(
                doc,
                values,
                &["BuildingUpgrade", "ReplacingWorkforce"],
            ),
            workforce_amount: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "WorkforceAmountUpgrade"],
                "Value",
                false,
            ),
            public_service_full_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
                "Value",
                false,
            ),
            public_service_no_satisfaction_distance: read_value_with_percental(
                doc,
                values,
                &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
                "Value",
                false,
            ),
        }
    }
}

impl RepairCraneUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            heal_radius: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealRadiusUpgrade"],
                "Value",
                false,
            ),
            heal_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
                "Value",
                false,
            ),
            heal_buildings_per_minute: read_value_with_percental(
                doc,
                values,
                &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
                "Value",
                false,
            ),
        }
    }
}

impl KontorUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let Some(section) = doc.child(values, "KontorUpgrade") else {
            return Self::default();
        };
        let checked = |name: &str| {
            leaf_value(doc, section, name)
                .map(|value| value == "1")
                .unwrap_or(false)
        };
        Self {
            happiness_ignores_morale: checked("HappinessIgnoresMorale"),
            block_buy_share: checked("BlockBuyShare"),
            block_hostile_takeover: checked("BlockHostileTakeover"),
        }
    }
}

fn read_incident_field(
    doc: &Document,
    values: NodeId,
    section: &str,
    field: &str,
    scaled: bool,
) -> Option<String> {
    let node = walk_path(doc, values, &[section, field])?;
    let raw = leaf_value(doc, node, "Value")?;
    if scaled {
        let percental = leaf_value(doc, node, "Percental");
        scale_if_not_percental(&raw, percental.as_deref())
    } else {
        Some(raw)
    }
}

impl IncidentInfluencerUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[0],
                INFLUENCER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[1],
                INFLUENCER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[2],
                INFLUENCER_SCALED[2],
            ),
            special_unit_happiness_threshold: read_incident_field(
                doc,
                values,
                "IncidentInfluencerUpgrade",
                INFLUENCER_NAMES[3],
                INFLUENCER_SCALED[3],
            ),
        }
    }
}

impl IncidentInfectableUpgrade {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        Self {
            riot: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[0],
                INCREASER_SCALED[0],
            ),
            fire: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[1],
                INCREASER_SCALED[1],
            ),
            illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[2],
                INCREASER_SCALED[2],
            ),
            arctic_illness: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[3],
                INCREASER_SCALED[3],
            ),
            explosion: read_incident_field(
                doc,
                values,
                "IncidentInfectableUpgrade",
                INCREASER_NAMES[4],
                INCREASER_SCALED[4],
            ),
        }
    }
}

/// Options for [`ItemEditor::save`]/[`ItemEditor::render_new_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemSaveOptions {
    /// Newly allocated GUID for a passive-trade `RewardPool` asset.  Required
    /// when passive-trade goods/probability create a pool that does not exist
    /// yet (`GETFREEGUID` in SAVEITEM 57069).  May be any unused mod GUID.
    pub new_pool_guid: Option<String>,
    /// Lists of the game that already contain the item.
    pub known: KnownOrigins,
}

/// Where the game itself already offers one of its own items. Those entries
/// are not added a second time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownOrigins {
    /// Reward pools (and the item's weight in them).
    pub rows: Vec<OriginRow>,
    /// Trelawney's crafting list (77).
    pub trelawney: bool,
    /// The Arctic crafting list (117422).
    pub arctic: bool,
}

/// Result of saving an item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemSaveReport {
    /// Whether the model differed from the baseline / assets were produced.
    pub changed: bool,
    /// Companion `<ModOp>` requests (origin pools, craftable regions, passive
    /// reward pool).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes (e.g. a pool could not be regenerated).
    pub warnings: Vec<String>,
}

/// Read `RewardPool/ItemsPool/Item` entries from a pool asset node.
pub fn read_reward_pool_items(doc: &Document, asset: NodeId) -> Vec<RewardPoolItem> {
    let mut out = Vec::new();
    let Some(values) = values_of(doc, asset) else {
        return out;
    };
    let Some(pool) = doc.child(values, "RewardPool") else {
        return out;
    };
    let Some(items) = doc.child(pool, "ItemsPool") else {
        return out;
    };
    for item in doc.children_named(items, "Item") {
        let entry = RewardPoolItem {
            item_link: leaf_value(doc, item, "ItemLink"),
            min_amount: leaf_value(doc, item, "MinAmount"),
            max_amount: leaf_value(doc, item, "MaxAmount"),
            weight: leaf_value(doc, item, "Weight"),
        };
        if entry.item_link.is_some()
            || entry.min_amount.is_some()
            || entry.max_amount.is_some()
            || entry.weight.is_some()
        {
            out.push(entry);
        }
    }
    out
}

/// Build a standalone `<Asset Template="RewardPool">` document for a passive
/// trade pool (57138–57156).
///
/// Weights: loaded/preserved values are kept; for entries without a weight the
/// legacy `Int(100 / count)` is used.  `MinAmount`/`MaxAmount` default to `5`.
/// `GenerateUniqueRewards` is `0` (57156).
pub fn reward_pool_asset(guid: &str, items: &[RewardPoolItem]) -> EditorResult<Document> {
    Document::parse(&reward_pool_xml(guid, items)).map_err(EditorObjectError::from)
}

/// The raw `<Asset Template="RewardPool">` markup for a passive-trade pool
/// (used both by [`reward_pool_asset`] and the companion ModOp plan).
pub fn reward_pool_xml(guid: &str, items: &[RewardPoolItem]) -> String {
    let mut xml = String::new();
    xml.push_str("<Asset><Template>RewardPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str("<Name>reward pool</Name></Standard><RewardPool><ItemsPool>");
    let default_weight = if items.is_empty() {
        0
    } else {
        100 / items.len() as i64
    };
    for item in items {
        let Some(link) = &item.item_link else {
            continue;
        };
        xml.push_str("<Item>");
        xml.push_str(&format!("<ItemLink>{}</ItemLink>", escape_xml_text(link)));
        xml.push_str(&format!(
            "<MinAmount>{}</MinAmount>",
            escape_xml_text(item.min_amount.as_deref().unwrap_or("5"))
        ));
        xml.push_str(&format!(
            "<MaxAmount>{}</MaxAmount>",
            escape_xml_text(item.max_amount.as_deref().unwrap_or("5"))
        ));
        let weight = item
            .weight
            .clone()
            .unwrap_or_else(|| default_weight.to_string());
        xml.push_str(&format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        xml.push_str("</Item>");
    }
    xml.push_str("</ItemsPool><GenerateUniqueRewards>0</GenerateUniqueRewards></RewardPool></Values></Asset>");
    xml
}

/// Apply the item model to an existing asset node.  Shared by
/// [`ItemEditor::save`] and [`ItemEditor::render_new_asset`]; `model` may be
/// updated (new pool GUID allocation).
fn apply_item(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
) -> EditorResult<ItemSaveReport> {
    let mut report = ItemSaveReport::default();
    let mut changed = false;
    let (model, baseline) = (&without_zeros(model), &without_zeros(baseline));

    // Template / GUID standard fields.  For an existing asset only patch when
    // the model changed; `render_new_asset` passes baseline values equal to
    // the shell.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        // `Template` is a direct child of `<Asset>`.
        let template = model.template.as_str();
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        let guid = Some(model.guid.clone());
        let old = Some(baseline.guid.clone());
        changed |= patch_text(doc, values, &["Standard"], "GUID", &guid, &old)?;
    }
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, true)?;

    // ---- Item section -----------------------------------------------------
    {
        let cur = &model.item;
        let base = &baseline.item;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "MaxStackSize",
            &cur.max_stack_size,
            &base.max_stack_size,
        )?;
        changed |= patch_text(doc, values, &["Item"], "Rarity", &cur.rarity, &base.rarity)?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "ItemType",
            &cur.item_type,
            &base.item_type,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "Allocation",
            &cur.allocation,
            &base.allocation,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["Item"],
            "TradePrice",
            &cur.trade_price,
            &base.trade_price,
        )?;
    }

    // ---- ItemAction (only for ItemSpecialAction) --------------------------
    if model.template == "ItemSpecialAction" {
        let cur = &model.item_action;
        let base = &baseline.item_action;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActiveBuff",
            &cur.active_buff,
            &base.active_buff,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ItemAction",
            &cur.item_action,
            &base.item_action,
        )?;
        // Fixed defect: load/schema use ActionTarget/ActionScope.
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionTarget",
            &cur.action_target,
            &base.action_target,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionScope",
            &cur.action_scope,
            &base.action_scope,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "IsDestroyedAfterCooldown",
            cur.is_destroyed_after_cooldown,
            base.is_destroyed_after_cooldown,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "CanEndItemAction",
            cur.can_end_item_action,
            base.can_end_item_action,
            "1",
            false,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["ItemAction"],
            "StopMovementOnInteraction",
            cur.stop_movement_on_interaction,
            base.stop_movement_on_interaction,
            "1",
            false,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "Charges",
            &cur.charges,
            &base.charges,
        )?;
        // Fixed defect: duration is its own field (legacy used charges).
        // GUI values are `m:ss`; save as milliseconds.
        let duration = cur
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_duration = base
            .action_duration
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_duration) != normalize_opt(&base.action_duration) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionDuration",
                &duration,
                &base_duration,
            )?;
        }
        let cooldown = cur
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        let base_cooldown = base
            .action_cooldown
            .as_deref()
            .and_then(minutes_seconds_to_ms)
            .map(|ms| ms.to_string());
        if normalize_opt(&cur.action_cooldown) != normalize_opt(&base.action_cooldown) {
            changed |= patch_text(
                doc,
                values,
                &["ItemAction"],
                "ActionCooldown",
                &cooldown,
                &base_cooldown,
            )?;
        }
        changed |= patch_text(
            doc,
            values,
            &["ItemAction"],
            "ActionDistance",
            &cur.action_distance,
            &base.action_distance,
        )?;
    }

    // ---- DivingBellUpgrade ------------------------------------------------
    changed |= patch_diving_bell(doc, values, &model.diving_bell, &baseline.diving_bell)?;

    // ---- FactoryUpgrade ---------------------------------------------------
    changed |= patch_factory_upgrade(doc, values, &model.factory, &baseline.factory)?;

    // ---- ItemEffect/EffectTargets ----------------------------------------
    if model.item_effect.targets != baseline.item_effect.targets {
        let targets = &model.item_effect.targets;
        rebuild_item_list(
            doc,
            values,
            &["ItemEffect", "EffectTargets"],
            targets.is_empty(),
            |doc, parent| {
                for target in targets {
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "GUID", target)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // ---- ExpeditionAttribute ---------------------------------------------
    changed |= model
        .expedition
        .patch(&baseline.expedition, doc, values, false)?;

    // ---- ResidenceUpgrade -------------------------------------------------
    changed |= patch_residence(doc, values, &model.residence, &baseline.residence)?;

    // ---- PopulationUpgrade ------------------------------------------------
    changed |= patch_population(doc, values, &model.population, &baseline.population)?;

    // ---- CraftableItem/CraftingCosts -------------------------------------
    if model.crafting_costs != baseline.crafting_costs {
        let costs = &model.crafting_costs;
        if costs.is_empty() {
            // Keep an empty `<CraftableItem/>` when it already existed; remove
            // only the costs list.
            if existing_container(doc, values, &["CraftableItem"]).is_some() {
                remove_container(doc, values, &["CraftableItem", "CraftingCosts"]);
            }
        } else {
            ensure_section(doc, values, "CraftableItem")?;
            rebuild_named_list(
                doc,
                values,
                &["CraftableItem", "CraftingCosts"],
                "Item",
                false,
                |doc, parent| {
                    for cost in costs {
                        let item = append_child(doc, parent, "Item")?;
                        if let Some(product) = &cost.product {
                            append_leaf(doc, item, "Product", product)?;
                        }
                        if let Some(amount) = &cost.amount {
                            append_leaf(doc, item, "Amount", amount)?;
                        }
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- TradeShipUpgrade -------------------------------------------------
    {
        let cur = &model.trade_ship;
        let base = &baseline.trade_ship;
        if normalize_opt(&cur.active_trade_price_in_percent)
            != normalize_opt(&base.active_trade_price_in_percent)
        {
            // Display value = XML - 100; write scalar leaf (fixed defect).
            let raw = normalize_opt(&cur.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            let base_raw = normalize_opt(&base.active_trade_price_in_percent)
                .and_then(|display| autoit_number(&display))
                .map(|number| format_autoit_number(number + 100.0));
            changed |= patch_text(
                doc,
                values,
                &["TradeShipUpgrade"],
                "ActiveTradePriceInPercent",
                &raw,
                &base_raw,
            )?;
        }
        changed |= patch_percental(
            doc,
            values,
            &["TradeShipUpgrade", "LoadingSpeedUpgrade"],
            "Value",
            &cur.loading_speed,
            &base.loading_speed,
            true,
        )?;
    }

    // ---- VehicleUpgrade ---------------------------------------------------
    {
        let cur = &model.vehicle;
        let base = &baseline.vehicle;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "MaintainanceUpgrade"],
            "Value",
            &cur.maintainance,
            &base.maintainance,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreDamageFactorUpgrade"],
            "Value",
            &cur.ignore_damage_factor,
            &base.ignore_damage_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "IgnoreWeightFactorUpgrade"],
            "Value",
            &cur.ignore_weight_factor,
            &base.ignore_weight_factor,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["VehicleUpgrade", "ForwardSpeedUpgrade"],
            "Value",
            &cur.forward_speed,
            &base.forward_speed,
            true,
        )?;
    }

    // ---- AttackerUpgrade --------------------------------------------------
    {
        let cur = &model.attacker;
        let base = &baseline.attacker;
        // Flame-thrower checkbox: `UseProjectile == 111134`; when unticked
        // the legacy code removed only that value.  We keep a non-111134 value
        // untouched because the checkbox stays false in both baseline/current.
        changed |= patch_bool(
            doc,
            values,
            &["AttackerUpgrade"],
            "UseProjectile",
            cur.flamethrower,
            base.flamethrower,
            "111134",
            true,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "Building"],
            "Factor",
            &cur.damage_building,
            &base.damage_building,
        )?;
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SailShip"],
            "Factor",
            &cur.damage_sail_ship,
            &base.damage_sail_ship,
        )?;
        // Fixed defect: SteamShip, not DamageSteamShip.
        changed |= patch_text(
            doc,
            values,
            &["AttackerUpgrade", "DamageFactor", "SteamShip"],
            "Factor",
            &cur.damage_steam_ship,
            &base.damage_steam_ship,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AccuracyUpgrade"],
            "Value",
            &cur.accuracy,
            &base.accuracy,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "AttackRangeUpgrade"],
            "Value",
            &cur.attack_range,
            &base.attack_range,
            true,
        )?;
        // 56852: a new attack range is also the line of sight.
        let line_of_sight = if cur.attack_range != base.attack_range
            && cur.line_of_sight_range == base.line_of_sight_range
        {
            &cur.attack_range
        } else {
            &cur.line_of_sight_range
        };
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "LineOfSightRangeUpgrade"],
            "Value",
            line_of_sight,
            &base.line_of_sight_range,
            true,
        )?;
        model_out.attacker.line_of_sight_range = line_of_sight.clone();
        changed |= patch_percental(
            doc,
            values,
            &["AttackerUpgrade", "BaseDamageUpgrade"],
            "Value",
            &cur.base_damage,
            &base.base_damage,
            true,
        )?;
    }

    // ---- AttackableUpgrade ------------------------------------------------
    changed |= patch_attackable_upgrade(doc, values, &model.attackable, &baseline.attackable)?;

    // ---- BuildingUpgrade --------------------------------------------------
    changed |= patch_building_upgrade(doc, values, &model.building, &baseline.building)?;

    // ---- ModuleOwnerUpgrade ----------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["ModuleOwnerUpgrade"],
        "ModuleLimitPercent",
        &model.module_limit_percent,
        &baseline.module_limit_percent,
    )?;

    // ---- InfluenceSourceUpgrade ------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["InfluenceSourceUpgrade", "InfluenceAmounUpgrade"],
        "Value",
        &model.influence_amount,
        &baseline.influence_amount,
        false,
    )?;

    // ---- PowerplantUpgrade ------------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["PowerplantUpgrade", "IndustrializationRangeUpgrade"],
        "Value",
        &model.powerplant_industrialization_range,
        &baseline.powerplant_industrialization_range,
        true,
    )?;

    // ---- CultureUpgrade ---------------------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["CultureUpgrade", "AttractivenessUpgrade"],
        "Value",
        &model.attractiveness,
        &baseline.attractiveness,
    )?;

    // ---- VisitorHarborUpgrade --------------------------------------------
    changed |= patch_percental(
        doc,
        values,
        &["VisitorHarborUpgrade", "SpawnProbabilityFactor"],
        "Value",
        &model.visitor_harbor_spawn_probability,
        &baseline.visitor_harbor_spawn_probability,
        true,
    )?;

    // ---- KontorUpgrade ----------------------------------------------------
    {
        let cur = &model.kontor;
        let base = &baseline.kontor;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "HappinessIgnoresMorale",
            cur.happiness_ignores_morale,
            base.happiness_ignores_morale,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockBuyShare",
            cur.block_buy_share,
            base.block_buy_share,
            "1",
            true,
        )?;
        changed |= patch_bool(
            doc,
            values,
            &["KontorUpgrade"],
            "BlockHostileTakeover",
            cur.block_hostile_takeover,
            base.block_hostile_takeover,
            "1",
            true,
        )?;
    }

    // ---- RepairCraneUpgrade ----------------------------------------------
    changed |= patch_repair_crane(doc, values, &model.repair_crane, &baseline.repair_crane)?;

    // ---- IndustrializableUpgrade / ItemContainerUpgrade -------------------
    changed |= patch_bool(
        doc,
        values,
        &["IndustrializableUpgrade"],
        "ProvideIndustrialization",
        model.provide_industrialization,
        baseline.provide_industrialization,
        "1",
        false,
    )?;
    if model.socket_count_upgrade != baseline.socket_count_upgrade {
        if model.socket_count_upgrade {
            changed |= patch_percental(
                doc,
                values,
                &["ItemContainerUpgrade", "SocketCountUpgrade"],
                "Value",
                &Some("1".to_string()),
                &None,
                false,
            )?;
        } else {
            remove_container(doc, values, &["ItemContainerUpgrade", "SocketCountUpgrade"]);
            changed = true;
        }
    }

    // ---- HeaterUpgrade / IrrigationUpgrade / PierUpgrade ------------------
    changed |= patch_percental(
        doc,
        values,
        &["HeaterUpgrade", "HeatRangeUpgrade"],
        "Value",
        &model.heater_range,
        &baseline.heater_range,
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["IrrigationUpgrade", "PipeCapacityUpgrade"],
        "Value",
        &model.irrigation_pipe_capacity,
        &baseline.irrigation_pipe_capacity,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PierUpgrade", "PierSpeedUpgrade"],
        "Value",
        &model.pier_speed,
        &baseline.pier_speed,
        true,
    )?;

    // ---- ShipyardUpgrade/AddAssemblyOptions ------------------------------
    if model.shipyard_assembly_options != baseline.shipyard_assembly_options {
        let options_list = &model.shipyard_assembly_options;
        if options_list.is_empty() {
            // Legacy recreates an empty ShipyardUpgrade/AddAssemblyOptions.
            ensure_section(doc, values, "ShipyardUpgrade")?;
            ensure_path(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])?;
            remove_children_named(
                doc,
                existing_container(doc, values, &["ShipyardUpgrade", "AddAssemblyOptions"])
                    .expect("just ensured"),
                "Item",
            );
        } else {
            rebuild_item_list(
                doc,
                values,
                &["ShipyardUpgrade", "AddAssemblyOptions"],
                false,
                |doc, parent| {
                    for option in options_list {
                        let item = append_child(doc, parent, "Item")?;
                        append_leaf(doc, item, "NewOption", option)?;
                    }
                    Ok(())
                },
            )?;
        }
        changed = true;
    }

    // ---- PassiveTradeGoodGenUpgrade --------------------------------------
    changed |= patch_passive_trade(
        doc,
        values,
        model,
        baseline,
        options,
        model_out,
        &mut report,
    )?;

    // ---- IncidentInfluencerUpgrade / IncidentInfectableUpgrade -----------
    changed |= patch_incident_influencer(
        doc,
        values,
        &model.incident_influencer,
        &baseline.incident_influencer,
    )?;
    changed |= patch_incident_infectable(
        doc,
        values,
        &model.incident_infectable,
        &baseline.incident_infectable,
    )?;

    // ---- Companion origin/craftable ModOps --------------------------------
    report
        .companion_modops
        .extend(item_origin_modops(model, &options.known));
    // The legacy saver also copies referenced ItemEffectTargetPool assets and
    // language text; those are export-module concerns (see module docs).
    report.changed = changed || report.changed;
    Ok(report)
}

/// The model without the zeros `SAVEITEM` leaves out (`If Int($READ) <> 0`,
/// 56452–57033).
fn without_zeros(model: &ItemModel) -> ItemModel {
    let mut model = model.clone();
    for field in [
        &mut model.item_action.charges,
        &mut model.item_action.action_distance,
        &mut model.item_action.active_buff,
        &mut model.trade_ship.active_trade_price_in_percent,
        &mut model.trade_ship.loading_speed,
        &mut model.vehicle.maintainance,
        &mut model.vehicle.ignore_damage_factor,
        &mut model.vehicle.ignore_weight_factor,
        &mut model.vehicle.forward_speed,
        &mut model.attacker.damage_building,
        &mut model.attacker.damage_sail_ship,
        &mut model.attacker.damage_steam_ship,
        &mut model.attacker.accuracy,
        &mut model.attacker.attack_range,
        &mut model.attacker.line_of_sight_range,
        &mut model.attacker.base_damage,
        &mut model.module_limit_percent,
        &mut model.influence_amount,
        &mut model.powerplant_industrialization_range,
        &mut model.attractiveness,
        &mut model.visitor_harbor_spawn_probability,
        &mut model.heater_range,
        &mut model.irrigation_pipe_capacity,
        &mut model.pier_speed,
    ] {
        *field = normalized_nonzero(field);
    }
    model
}

/// Normalize a value for fields written only when nonzero
/// (`Int($READ) <> 0`): zero becomes `None`.
fn normalized_nonzero(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) != 0 => Some(text),
        _ => None,
    }
}

/// Normalize a value for fields written only when positive
/// (`Int($READ) > 0`): zero/negative becomes `None`.
fn normalized_positive(value: &Option<String>) -> Option<String> {
    match normalize_opt(value) {
        Some(text) if autoit_int(&text) > 0 => Some(text),
        _ => None,
    }
}

/// `(path, field, current, baseline)` row of the `DivingBellUpgrade` patch table.
type DivingBellField<'a> = (
    &'a [&'a str],
    &'a str,
    &'a Option<String>,
    &'a Option<String>,
);

fn patch_diving_bell(
    doc: &mut Document,
    values: NodeId,
    cur: &DivingBellUpgrade,
    base: &DivingBellUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [DivingBellField; 15] = [
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Uncommon"],
            "AdditionalWeight",
            &cur.rarity_uncommon,
            &base.rarity_uncommon,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Rare"],
            "AdditionalWeight",
            &cur.rarity_rare,
            &base.rarity_rare,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Epic"],
            "AdditionalWeight",
            &cur.rarity_epic,
            &base.rarity_epic,
        ),
        (
            &["DivingBellUpgrade", "RarityWeightUpgrade", "Legendary"],
            "AdditionalWeight",
            &cur.rarity_legendary,
            &base.rarity_legendary,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "GuildHouse"],
            "AdditionalWeight",
            &cur.allocation_guild_house,
            &base.allocation_guild_house,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "TownHall"],
            "AdditionalWeight",
            &cur.allocation_town_hall,
            &base.allocation_town_hall,
        ),
        (
            &[
                "DivingBellUpgrade",
                "AllocationWeightUpgrade",
                "HarborOffice",
            ],
            "AdditionalWeight",
            &cur.allocation_harbor_office,
            &base.allocation_harbor_office,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Ship"],
            "AdditionalWeight",
            &cur.allocation_ship,
            &base.allocation_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SailShip"],
            "AdditionalWeight",
            &cur.allocation_sail_ship,
            &base.allocation_sail_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "SteamShip"],
            "AdditionalWeight",
            &cur.allocation_steam_ship,
            &base.allocation_steam_ship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Warship"],
            "AdditionalWeight",
            &cur.allocation_warship,
            &base.allocation_warship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Tradeship"],
            "AdditionalWeight",
            &cur.allocation_tradeship,
            &base.allocation_tradeship,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Museum"],
            "AdditionalWeight",
            &cur.allocation_museum,
            &base.allocation_museum,
        ),
        (
            &["DivingBellUpgrade", "AllocationWeightUpgrade", "Zoo"],
            "AdditionalWeight",
            &cur.allocation_zoo,
            &base.allocation_zoo,
        ),
        (
            &["DivingBellUpgrade", "ScrapAmountLevelUpgrade"],
            "Value",
            &cur.scrap_amount_level,
            &base.scrap_amount_level,
        ),
    ];
    for (path, field, current, baseline) in fields {
        // Legacy guards for DivingBellUpgrade are `Int($READ) > 0`.
        changed |= patch_text(
            doc,
            values,
            path,
            field,
            &normalized_positive(current),
            &normalized_positive(baseline),
        )?;
    }
    Ok(changed)
}

fn patch_factory_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &FactoryUpgrade,
    base: &FactoryUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "ProductivityUpgrade"],
        "Value",
        &normalized_nonzero(&cur.productivity),
        &normalized_nonzero(&base.productivity),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["FactoryUpgrade", "NeededAreaPercentUpgrade"],
        "Value",
        &normalized_nonzero(&cur.needed_area_percent),
        &normalized_nonzero(&base.needed_area_percent),
        false,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["FactoryUpgrade"],
        "AddedFertility",
        &normalized_nonzero(&cur.added_fertility),
        &normalized_nonzero(&base.added_fertility),
    )?;

    if cur.replace_inputs != base.replace_inputs {
        let list = &cur.replace_inputs;
        // Fixed defect: the AutoIt loop ran one past the end (`To $COUNT`).
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "ReplaceInputs"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(old) = normalized_nonzero(&entry.old_input) {
                        append_leaf(doc, item, "OldInput", &old)?;
                    }
                    if let Some(new) = normalized_nonzero(&entry.new_input) {
                        append_leaf(doc, item, "NewInput", &new)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.input_amounts != base.input_amounts {
        let list = &cur.input_amounts;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "InputAmountUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let item = append_child(doc, parent, "Item")?;
                    if let Some(product) = normalized_nonzero(&entry.product) {
                        append_leaf(doc, item, "Product", &product)?;
                    }
                    if let Some(amount) = normalize_opt(&entry.amount) {
                        append_leaf(doc, item, "Amount", &amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    if cur.additional_outputs != base.additional_outputs {
        let list = &cur.additional_outputs;
        rebuild_item_list(
            doc,
            values,
            &["FactoryUpgrade", "AdditionalOutput"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let is_boost = entry.is_boost();
                    let amount = normalize_opt(&entry.amount);
                    let cycle = normalize_opt(&entry.additional_output_cycle);
                    let product = normalize_opt(&entry.product);
                    // Legacy only wrote the boost item when both amount and
                    // ratio were positive (56435–56440); regular rows need a
                    // product (56443–56449).
                    let write = if is_boost {
                        amount
                            .as_deref()
                            .map(|v| autoit_int(v) > 0)
                            .unwrap_or(false)
                            && cycle.as_deref().map(|v| autoit_int(v) > 0).unwrap_or(false)
                    } else {
                        product.is_some()
                    };
                    if !write {
                        continue;
                    }
                    let item = append_child(doc, parent, "Item")?;
                    if is_boost {
                        append_leaf(doc, item, "ForceProductSameAsFactoryOutput", "1")?;
                    } else if let Some(product) = &product {
                        append_leaf(doc, item, "Product", product)?;
                    }
                    if let Some(cycle) = &cycle {
                        append_leaf(doc, item, "AdditionalOutputCycle", cycle)?;
                    }
                    if let Some(amount) = &amount {
                        append_leaf(doc, item, "Amount", amount)?;
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_residence(
    doc: &mut Document,
    values: NodeId,
    cur: &ResidenceUpgrade,
    base: &ResidenceUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "AdditionalHappiness",
        &normalized_nonzero(&cur.additional_happiness),
        &normalized_nonzero(&base.additional_happiness),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "WorkforceModifierInPercent",
        &normalized_nonzero(&cur.workforce_modifier_in_percent),
        &normalized_nonzero(&base.workforce_modifier_in_percent),
    )?;
    changed |= patch_text(
        doc,
        values,
        &["ResidenceUpgrade"],
        "TaxModifierInPercent",
        &normalized_nonzero(&cur.tax_modifier_in_percent),
        &normalized_nonzero(&base.tax_modifier_in_percent),
    )?;
    if cur.need_provides != base.need_provides {
        let list = &cur.need_provides;
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "NeedProvideNeedUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(provided) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(substitute) = normalized_nonzero(&entry.substitute_need) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &provided)?;
                    append_leaf(doc, item, "SubstituteNeed", &substitute)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    if cur.good_consumptions != base.good_consumptions {
        let list = &cur.good_consumptions;
        // Fixed defect: AutoIt loaded only the last pair and its save loop ran
        // one past the end (`To $NEEDCOUNT`).
        rebuild_item_list(
            doc,
            values,
            &["ResidenceUpgrade", "GoodConsumptionUpgrade"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(need) = normalized_nonzero(&entry.provided_need) else {
                        continue;
                    };
                    let Some(amount) = normalize_opt(&entry.amount_in_percent) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "ProvidedNeed", &need)?;
                    append_leaf(doc, item, "AmountInPercent", &amount)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_population(
    doc: &mut Document,
    values: NodeId,
    cur: &PopulationUpgrade,
    base: &PopulationUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "ResidentsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.residents_upgrade),
        &normalized_nonzero(&base.residents_upgrade),
        true,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["PopulationUpgrade", "StressUpgrade"],
        "Value",
        &normalized_nonzero(&cur.stress_upgrade),
        &normalized_nonzero(&base.stress_upgrade),
        true,
    )?;
    if cur.input_benefits != base.input_benefits {
        let list = &cur.input_benefits;
        rebuild_item_list(
            doc,
            values,
            &["PopulationUpgrade", "InputBenefitModifier"],
            list.is_empty(),
            |doc, parent| {
                for entry in list {
                    let Some(product) = normalized_nonzero(&entry.product) else {
                        continue;
                    };
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "Product", &product)?;
                    // Each entry keeps its own bonuses (fixed defect: the old
                    // code copied the last-loaded scalar values to every row).
                    for (field, value) in [
                        ("AdditionalMoney", &entry.additional_money),
                        ("AdditionalSupply", &entry.additional_supply),
                        ("AdditionalHappiness", &entry.additional_happiness),
                        ("AdditionalResearch", &entry.additional_research),
                    ] {
                        if let Some(value) = normalize_opt(value) {
                            append_leaf(doc, item, field, &value)?;
                        }
                    }
                }
                Ok(())
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

fn patch_attackable_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &AttackableUpgradeFields,
    base: &AttackableUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    // Active Healing: legacy load checked presence of the wrapper; save writes
    // Value=-100, Percental=1 when the box is ticked (56908–56913).
    if cur.active_healing != base.active_healing {
        if cur.active_healing {
            let value = Some("-100".to_string());
            let base_value = if base.active_healing {
                Some("-100".to_string())
            } else {
                None
            };
            changed |= patch_percental(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
                "Value",
                &value,
                &base_value,
                true,
            )?;
        } else {
            remove_container(
                doc,
                values,
                &["AttackableUpgrade", "SelfHealPausedTimeIfAttackedUpgrade"],
            );
            changed = true;
        }
    }
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "MaxHitpointsUpgrade"],
        "Value",
        &normalized_nonzero(&cur.max_hitpoints),
        &normalized_nonzero(&base.max_hitpoints),
        false,
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["AttackableUpgrade", "SelfHealUpgrade"],
        "Value",
        &normalized_nonzero(&cur.self_heal),
        &normalized_nonzero(&base.self_heal),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Normal"],
        "Factor",
        &cur.resist_ships,
        &base.resist_ships,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Torpedo"],
        "Factor",
        &cur.resist_torpedo,
        &base.resist_torpedo,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "Cannon"],
        "Factor",
        &cur.resist_cannon,
        &base.resist_cannon,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["AttackableUpgrade", "DamageReceiveFactor", "BigBertha"],
        "Factor",
        &cur.resist_big_bertha,
        &base.resist_big_bertha,
    )?;
    Ok(changed)
}

fn patch_building_upgrade(
    doc: &mut Document,
    values: NodeId,
    cur: &BuildingUpgradeFields,
    base: &BuildingUpgradeFields,
) -> EditorResult<bool> {
    let mut changed = false;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "MaintenanceUpgrade"],
        "Value",
        &normalized_nonzero(&cur.maintenance),
        &normalized_nonzero(&base.maintenance),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitCountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_count),
        &normalized_nonzero(&base.resolver_unit_count),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "ResolverUnitDecreaseUpgrade"],
        "Value",
        &normalized_nonzero(&cur.resolver_unit_decrease),
        &normalized_nonzero(&base.resolver_unit_decrease),
        true,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["BuildingUpgrade"],
        "ReplacingWorkforce",
        &normalized_nonzero(&cur.replacing_workforce),
        &normalized_nonzero(&base.replacing_workforce),
    )?;
    changed |= patch_percental(
        doc,
        values,
        &["BuildingUpgrade", "WorkforceAmountUpgrade"],
        "Value",
        &normalized_nonzero(&cur.workforce_amount),
        &normalized_nonzero(&base.workforce_amount),
        true,
    )?;

    // PublicService* distances: legacy only loaded the full distance and
    // wrote both from it (56988–56995).  We load both; a changed full distance
    // mirrors into the no-satisfaction field unless that field itself changed.
    let full_changed = normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        != normalized_nonzero(&base.public_service_full_satisfaction_distance);
    let no_changed = normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        != normalized_nonzero(&base.public_service_no_satisfaction_distance);
    if full_changed || no_changed {
        let new_full = normalized_nonzero(&cur.public_service_full_satisfaction_distance);
        let new_no = if no_changed {
            normalized_nonzero(&cur.public_service_no_satisfaction_distance)
        } else {
            normalized_nonzero(&cur.public_service_full_satisfaction_distance)
        };
        let base_full = normalized_nonzero(&base.public_service_full_satisfaction_distance);
        let base_no = if base.public_service_no_satisfaction_distance.is_some() {
            normalized_nonzero(&base.public_service_no_satisfaction_distance)
        } else {
            base_full.clone()
        };
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceFullSatisfactionDistance"],
            "Value",
            &new_full,
            &base_full,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["BuildingUpgrade", "PublicServiceNoSatisfactionDistance"],
            "Value",
            &new_no,
            &base_no,
            true,
        )?;
    }
    Ok(changed)
}

fn patch_repair_crane(
    doc: &mut Document,
    values: NodeId,
    cur: &RepairCraneUpgrade,
    base: &RepairCraneUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let radius_changed =
        normalized_nonzero(&cur.heal_radius) != normalized_nonzero(&base.heal_radius);
    let speed_changed =
        normalized_nonzero(&cur.heal_per_minute) != normalized_nonzero(&base.heal_per_minute);
    let buildings_changed = normalized_nonzero(&cur.heal_buildings_per_minute)
        != normalized_nonzero(&base.heal_buildings_per_minute);
    // Legacy replaces the whole RepairCraneUpgrade and only creates it when
    // radius or speed is nonzero (57005–57023).
    if radius_changed || speed_changed || buildings_changed {
        let new_radius = normalized_nonzero(&cur.heal_radius);
        let new_speed = normalized_nonzero(&cur.heal_per_minute);
        let new_buildings = if speed_changed {
            normalized_nonzero(&cur.heal_per_minute)
        } else {
            normalized_nonzero(&cur.heal_buildings_per_minute)
        };
        let base_radius = normalized_nonzero(&base.heal_radius);
        let base_speed = normalized_nonzero(&base.heal_per_minute);
        let base_buildings = normalized_nonzero(&base.heal_buildings_per_minute);
        if new_radius.is_none() && new_speed.is_none() && new_buildings.is_none() {
            remove_container(doc, values, &["RepairCraneUpgrade"]);
            return Ok(true);
        }
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealRadiusUpgrade"],
            "Value",
            &new_radius,
            &base_radius,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealPerMinuteUpgrade"],
            "Value",
            &new_speed,
            &base_speed,
            true,
        )?;
        changed |= patch_percental(
            doc,
            values,
            &["RepairCraneUpgrade", "HealBuildingsPerMinuteUpgrade"],
            "Value",
            &new_buildings,
            &base_buildings,
            true,
        )?;
    }
    Ok(changed)
}

fn patch_incident_influencer(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfluencerUpgrade,
    base: &IncidentInfluencerUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 4] = [
        (INFLUENCER_NAMES[0], &cur.riot, &base.riot),
        (INFLUENCER_NAMES[1], &cur.fire, &base.fire),
        (INFLUENCER_NAMES[2], &cur.illness, &base.illness),
        (
            INFLUENCER_NAMES[3],
            &cur.special_unit_happiness_threshold,
            &base.special_unit_happiness_threshold,
        ),
    ];
    for (field, current, baseline) in fields {
        // Save always writes Percental=1 for every existing value; cleared
        // values remove the field (legacy could not clear).
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfluencerUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

fn patch_incident_infectable(
    doc: &mut Document,
    values: NodeId,
    cur: &IncidentInfectableUpgrade,
    base: &IncidentInfectableUpgrade,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 5] = [
        (INCREASER_NAMES[0], &cur.riot, &base.riot),
        (INCREASER_NAMES[1], &cur.fire, &base.fire),
        (INCREASER_NAMES[2], &cur.illness, &base.illness),
        (
            INCREASER_NAMES[3],
            &cur.arctic_illness,
            &base.arctic_illness,
        ),
        (INCREASER_NAMES[4], &cur.explosion, &base.explosion),
    ];
    for (field, current, baseline) in fields {
        changed |= patch_percental(
            doc,
            values,
            &["IncidentInfectableUpgrade", field],
            "Value",
            &normalized_nonzero(current),
            &normalized_nonzero(baseline),
            true,
        )?;
    }
    Ok(changed)
}

/// `PassiveTradeGoodGenUpgrade` and its pool (57064–57079, 57130–57157).
///
/// The goods always go into a pool of the item's own, with a new GUID. Only an
/// unchanged list of a game pool keeps using that pool, with its amounts and
/// weights.
fn patch_passive_trade(
    doc: &mut Document,
    values: NodeId,
    model: &ItemModel,
    baseline: &ItemModel,
    options: &ItemSaveOptions,
    model_out: &mut ItemModel,
    report: &mut ItemSaveReport,
) -> EditorResult<bool> {
    const SECTION: &[&str] = &["PassiveTradeGoodGenUpgrade"];
    let cur = model.passive_trade.clone().unwrap_or_default();
    let base = baseline.passive_trade.clone().unwrap_or_default();
    let own_pool = !cur.pool_items.is_empty()
        && cur
            .gen_pool
            .as_deref()
            .is_some_and(|pool| autoit_int(pool) >= i64::from(crate::export::BASE_GUID_LOWEST));
    if cur == base && !own_pool {
        return Ok(false);
    }
    let same_pool = cur.gen_pool.is_some() && !own_pool && cur.pool_items == base.pool_items;
    let probability = normalized_positive(&cur.probability);
    if probability.is_none() || (!same_pool && cur.pool_items.is_empty()) {
        if probability.is_some() {
            report
                .warnings
                .push("passive trade without goods is not saved (57132)".to_owned());
        }
        let existed = existing_container(doc, values, SECTION).is_some();
        remove_container(doc, values, SECTION);
        return Ok(existed);
    }
    let mut changed = patch_text(
        doc,
        values,
        SECTION,
        "GenProbability",
        &probability,
        &base.probability,
    )?;
    if same_pool {
        return Ok(changed);
    }
    let pool = normalize_opt(&options.new_pool_guid)
        .ok_or(EditorObjectError::MissingGuid("passive trade RewardPool"))?;
    report.companion_modops.push(ModOpRequest::new(
        "addnextSibling",
        REWARD_POOL_ANCHOR_GUID,
        "",
        reward_pool_xml(&pool, &cur.pool_items),
    ));
    let pool = Some(pool);
    changed |= patch_text(doc, values, SECTION, "GenPool", &pool, &base.gen_pool)?;
    model_out.passive_trade.get_or_insert_default().gen_pool = pool;
    Ok(changed)
}

/// Build the item-origin companion ModOps (`SAVEITEM` 57159–57207).
///
/// * research list types (`123536..=123704` or `120303..=120305`) are grouped
///   into one `add` ModOp of `<Item><Asset>GUID</Asset></Item>` entries
///   appended to `/Values/AssetPool/AssetList` (57167–57189);
/// * list type `77` is skipped here (NATE crafting is handled separately);
/// * other list types become one `add` ModOp per origin, appending
///   `<Item><ItemLink>GUID</ItemLink>[<Weight>w</Weight>]</Item>` to
///   `/Values/RewardPool/ItemsPool` (57172–57180).  A `Weight` is written when
///   the origin row carries one (the list-view helper adds `|50` for
///   `RewardItemPool` rows, 49358–49360);
/// * when the item is craftable and NATE Trelawney/Arctic is ticked, the item
///   is added to item crafter 77 / 117422 (57192–57207);
/// * lists of the game that already contain a game item (`known`) are not
///   extended again, only a changed weight is written.
pub fn item_origin_modops(model: &ItemModel, known: &KnownOrigins) -> Vec<ModOpRequest> {
    let mut requests = Vec::new();
    let guid = model.guid.as_str();
    let mut research: Vec<String> = Vec::new();
    for row in &model.origins {
        let list_type = row.list_type.trim();
        if list_type.is_empty() {
            continue;
        }
        let number = autoit_int(list_type);
        let is_research =
            (123_536..=123_704).contains(&number) || (120_303..=120_305).contains(&number);
        if is_research {
            research.push(list_type.to_string());
            continue;
        }
        if list_type == "77" {
            continue;
        }
        let weight = normalize_opt(&row.weight)
            .map(|weight| format!("<Weight>{}</Weight>", escape_xml_text(&weight)));
        let same_list = |known: &&OriginRow| known.list_type.trim() == list_type;
        if let Some(known) = known.rows.iter().find(same_list) {
            if known.weight != row.weight
                && let Some(weight) = weight
            {
                requests.push(ModOpRequest::new(
                    "replace",
                    list_type,
                    &format!("/Values/RewardPool/ItemsPool/Item[ItemLink='{guid}']/Weight"),
                    weight,
                ));
            }
            continue;
        }
        let payload = format!(
            "<Item><ItemLink>{}</ItemLink>{}</Item>",
            escape_xml_text(guid),
            weight.unwrap_or_default()
        );
        requests.push(ModOpRequest::new(
            "add",
            list_type,
            "/Values/RewardPool/ItemsPool",
            payload,
        ));
    }
    if !research.is_empty() {
        let payload = format!("<Item><Asset>{}</Asset></Item>", escape_xml_text(guid));
        requests.push(ModOpRequest::new(
            "add",
            &research.join(","),
            "/Values/AssetPool/AssetList",
            payload,
        ));
    }
    if model.is_craftable() {
        for (enabled, list_guid, path) in [
            (
                model.nate_trelawney && !known.trelawney,
                "77",
                "/Values/ItemCrafter/CraftableItemsInRegion/Moderate/CraftableItems",
            ),
            (
                model.nate_arctic && !known.arctic,
                "117422",
                "/Values/ItemCrafter/CraftableItemsInRegion/Arctic/CraftableItems",
            ),
        ] {
            if enabled {
                requests.push(ModOpRequest::new(
                    "add",
                    list_guid,
                    path,
                    format!("<Item><Item>{}</Item></Item>", escape_xml_text(guid)),
                ));
            }
        }
    }
    requests
}

/// Build an `ItemEffectTargetPool` asset (used by `EFFECTLISTTOARRAY`,
/// 68054–68122).
///
/// The legacy function writes the asset into a new mod folder and two cache
/// folders; this builder produces the exact `<Asset>` content so the export
/// layer can write it.  `name` is the list name (the original cleaned it with
/// `CLEANSTRING` for `<Name>`/mod name).  The GUID must be freshly allocated
/// by the caller (legacy `GETFREEGUID`).
pub fn effect_list_asset(guid: &str, name: &str, guids: &[String]) -> EditorResult<Document> {
    let clean = clean_string(name, 1);
    let mut xml = String::new();
    xml.push_str("<Asset><Template>ItemEffectTargetPool</Template><Values><Standard>");
    xml.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    xml.push_str(&format!("<Name>{}</Name>", escape_xml_text(&clean)));
    xml.push_str(
        "<IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename>",
    );
    xml.push_str("</Standard><Text><LocaText><English><Text>Effect List</Text><Status>Exported</Status><ExportCount>1</ExportCount></English></LocaText><LineID>15231</LineID></Text>");
    xml.push_str("<ItemEffectTargetPool><EffectTargetGUIDs>");
    for target in guids {
        let target = target.trim();
        if target.is_empty() {
            continue;
        }
        xml.push_str(&format!(
            "<Item><GUID>{}</GUID></Item>",
            escape_xml_text(target)
        ));
    }
    xml.push_str("</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>");
    Document::parse(&xml).map_err(EditorObjectError::from)
}

/// The `/Values/ItemEffectTargetPool/EffectTargetGUIDs` inner `<Item>` markup
/// and the `addnextSibling`/`AddNextSibling` wrapper from
/// `EFFECTLISTTOARRAY` (68074–68106) as a [`ModOpRequest`].
///
/// The legacy function wrote `GUID="6000018" Type="AddNextSibling"` with no
/// `Path`; the request keeps the exact legacy casing.
pub fn effect_list_modop(guid: &str, guids: &[String]) -> ModOpRequest {
    let mut payload =
        String::from("<Asset><Template>ItemEffectTargetPool</Template><Values><Standard>");
    payload.push_str(&format!("<GUID>{}</GUID>", escape_xml_text(guid)));
    payload.push_str("<Name>effect_list</Name><IconFilename>data/ui/2kimages/main/icons/icon_arrowpoint_right.png</IconFilename></Standard>");
    payload.push_str("<ItemEffectTargetPool><EffectTargetGUIDs>");
    for target in guids {
        payload.push_str(&format!(
            "<Item><GUID>{}</GUID></Item>",
            escape_xml_text(target.trim())
        ));
    }
    payload.push_str("</EffectTargetGUIDs></ItemEffectTargetPool></Values></Asset>");
    ModOpRequest::new("AddNextSibling", "6000018", "", payload)
}

// The remaining Item helper implementations live below in the vehicle/public
// sections or in dedicated impl blocks further down this file.

/// Error raised by [`ShipyardState`] helpers (kept separate so callers can
/// treat "not in yard" as a normal case).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShipyardError {
    /// The shipyard has no resolvable asset GUID.
    #[error("shipyard has no yard GUID")]
    NoYardGuid,
    /// The vehicle is not listed in the yard's `AssemblyOptions`.
    #[error("vehicle {0} is not in the shipyard assembly list")]
    NotInYard(String),
}

impl From<ShipyardError> for EditorObjectError {
    fn from(value: ShipyardError) -> Self {
        EditorObjectError::Shipyard(value.to_string())
    }
}

/// No-op placeholder impl kept so the item section compiles independently.
impl ItemModel {
    /// Convenience accessor: the first boost output entry.
    pub fn boost_output(&self) -> Option<&AdditionalOutput> {
        self.factory.boost_output()
    }
}

// ---------------------------------------------------------------------------
// Ship / vehicle editor
// ---------------------------------------------------------------------------

/// `Walking` properties edited by the ship editor (`$VEHICLEPROPERTIESTAGS`,
/// 38825).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WalkingProperties {
    /// `ForwardSpeed`.
    pub forward_speed: Option<String>,
    /// `Acceleration`.
    pub acceleration: Option<String>,
    /// `Deceleration`.
    pub deceleration: Option<String>,
    /// `TurnRadius`.
    pub turn_radius: Option<String>,
    /// `TurnSpeed`.
    pub turn_speed: Option<String>,
    /// `TurnSpeedInPlace`.
    pub turn_speed_in_place: Option<String>,
    /// `LeaningMaxAngle`.
    pub leaning_max_angle: Option<String>,
    /// `WindMinSlowdownFactor`.
    pub wind_min_slowdown_factor: Option<String>,
    /// `WindMaxSpeedupFactor`.
    pub wind_max_speedup_factor: Option<String>,
}

impl WalkingProperties {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Walking", tag]);
        Self {
            forward_speed: read("ForwardSpeed"),
            acceleration: read("Acceleration"),
            deceleration: read("Deceleration"),
            turn_radius: read("TurnRadius"),
            turn_speed: read("TurnSpeed"),
            turn_speed_in_place: read("TurnSpeedInPlace"),
            leaning_max_angle: read("LeaningMaxAngle"),
            wind_min_slowdown_factor: read("WindMinSlowdownFactor"),
            wind_max_speedup_factor: read("WindMaxSpeedupFactor"),
        }
    }
}

/// `Attacker` properties edited by the ship editor (`$ATTACKERPROPERTIESTAGS`,
/// 38833).  `ProjectileAsset` is stored separately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipAttackerFields {
    /// `AttackRange`.
    pub attack_range: Option<String>,
    /// `LineOfSightRange`.
    pub line_of_sight_range: Option<String>,
    /// `ReloadTime`.
    pub reload_time: Option<String>,
    /// `BaseDamage`.
    pub base_damage: Option<String>,
    /// `AccuracyBase`.
    pub accuracy_base: Option<String>,
    /// `AccuracyIncreaseOverDistance`.
    pub accuracy_increase_over_distance: Option<String>,
    /// `AccuracySpeedDecay`.
    pub accuracy_speed_decay: Option<String>,
    /// `ProjectileCount`.
    pub projectile_count: Option<String>,
}

impl ShipAttackerFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Attacker", tag]);
        Self {
            attack_range: read("AttackRange"),
            line_of_sight_range: read("LineOfSightRange"),
            reload_time: read("ReloadTime"),
            base_damage: read("BaseDamage"),
            accuracy_base: read("AccuracyBase"),
            accuracy_increase_over_distance: read("AccuracyIncreaseOverDistance"),
            accuracy_speed_decay: read("AccuracySpeedDecay"),
            projectile_count: read("ProjectileCount"),
        }
    }
}

/// `Attackable` properties edited by the ship editor
/// (`$ATTACKABLEPROPERTIESTAGS`, 38829).
///
/// `SelfHealPausedTimeIfAttacked` is kept in the GUI's seconds (XML
/// milliseconds ÷ 1000; the legacy loader divided at 59092 and the saver
/// multiplied at 59820).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipAttackableFields {
    /// `MaximumHitPoints`.
    pub maximum_hit_points: Option<String>,
    /// `SelfHealPerHealTick`.
    pub self_heal_per_heal_tick: Option<String>,
    /// `AccuracyWidth`.
    pub accuracy_width: Option<String>,
    /// `AlertRange`.
    pub alert_range: Option<String>,
    /// `SelfHealPausedTimeIfAttacked` in seconds.
    pub self_heal_paused_time_if_attacked: Option<String>,
    /// `CanBeAttackedByPlayer`.
    pub can_be_attacked_by_player: Option<String>,
}

impl ShipAttackableFields {
    fn from_values(doc: &Document, values: NodeId) -> Self {
        let read = |tag: &str| path_value(doc, values, &["Attackable", tag]);
        Self {
            maximum_hit_points: read("MaximumHitPoints"),
            self_heal_per_heal_tick: read("SelfHealPerHealTick"),
            accuracy_width: read("AccuracyWidth"),
            alert_range: read("AlertRange"),
            self_heal_paused_time_if_attacked: read("SelfHealPausedTimeIfAttacked")
                .and_then(|raw| divide_by_1000(&raw)),
            can_be_attacked_by_player: read("CanBeAttackedByPlayer"),
        }
    }
}

/// `Values/Shipyard/AssemblyOptions` state (also used by the Public editor
/// when editing a `Shipyard` asset).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipyardState {
    /// Yard asset GUID.  In the editor cache the original read
    /// `//ModOp/@GUID`; for a plain asset the `Values/Standard/GUID` is used.
    pub yard_guid: Option<String>,
    /// `AssemblyOptions/Item/Vehicle` values in order.
    pub vehicles: Vec<String>,
}

/// One cell of the 3×3 shipyard tile grid (`SHIPYARDDRAW`, 61486–61509).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShipyardTile {
    /// `Vehicle` GUID.
    pub vehicle_guid: String,
    /// `$VAL >= $G_BASEGUIDLOWEST` — the original used a different
    /// background bitmap ("back_uncommon.bmp") for mod GUIDs.
    pub is_mod: bool,
}

/// Result of `XMLSAVESHIPYARDS` (59173–59214).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShipyardMove {
    /// Companion ModOps (add, remove, addprevsibling/addnextsibling).
    pub requests: Vec<ModOpRequest>,
    /// `$YARDSTRING`: `yard;vehicle;0;neighbour;` (stored in modtool.data).
    pub yard_data: String,
}

impl ShipyardState {
    /// Parse `//AssemblyOptions/Item/Vehicle` and `//ModOp/@GUID` from any
    /// document (a `ModOps` wrapper in the editor cache or a plain asset
    /// list).  Returns `None` when no `AssemblyOptions` element exists.
    pub fn load(doc: &Document) -> Option<Self> {
        let root = doc.root_element()?;
        let assembly = if doc.name(root) == Some("AssemblyOptions") {
            root
        } else {
            doc.descendants_named(root, "AssemblyOptions").next()?
        };
        let mut vehicles = Vec::new();
        for item in doc.children_named(assembly, "Item") {
            if let Some(vehicle) = leaf_value(doc, item, "Vehicle") {
                vehicles.push(vehicle);
            }
        }
        let mut yard_guid = None;
        for ancestor in doc.ancestors(assembly) {
            if doc.name(ancestor) == Some("ModOp") {
                yard_guid = doc.attr(ancestor, "GUID").map(|v| v.trim().to_string());
                break;
            }
        }
        if yard_guid.is_none() {
            // Plain asset: use the containing asset's Standard/GUID.
            for ancestor in doc.ancestors(assembly) {
                if doc.name(ancestor) == Some("Asset") {
                    yard_guid = asset_guid(doc, ancestor);
                    break;
                }
            }
        }
        Some(Self {
            yard_guid: yard_guid.filter(|g| !g.is_empty()),
            vehicles,
        })
    }

    /// Load the shipyard section of a specific asset node (used by
    /// `LOADPUBLICXML` for `Shipyard`/`Monument_with_Shipyard`, 60536–60544).
    pub fn from_asset(doc: &Document, asset: NodeId) -> Option<Self> {
        let vehicles = read_item_list(
            doc,
            values_of(doc, asset)?,
            &["Shipyard", "AssemblyOptions"],
            |doc, item| leaf_value(doc, item, "Vehicle"),
        );
        // Only treat the asset as a shipyard when the section exists.
        values_of(doc, asset)
            .and_then(|values| walk_path(doc, values, &["Shipyard", "AssemblyOptions"]))
            .map(|_| Self {
                yard_guid: asset_guid(doc, asset),
                vehicles,
            })
    }

    /// `SHIPYARDDRAW($START = 0, $SEL = -1)` data part (61486–61509):
    /// nine tiles in row-major order, starting at `start`; unused cells are
    /// `None`.
    pub fn grid(&self, start: usize, base_guid_lowest: u32) -> Vec<Option<ShipyardTile>> {
        let mut tiles = Vec::with_capacity(9);
        for offset in 0..9 {
            let index = start + offset;
            let Some(vehicle) = self.vehicles.get(index) else {
                tiles.push(None);
                continue;
            };
            let numeric = vehicle.trim().parse::<u128>().ok();
            let is_mod = numeric
                .map(|value| value >= u128::from(base_guid_lowest))
                .unwrap_or(false);
            tiles.push(Some(ShipyardTile {
                vehicle_guid: vehicle.clone(),
                is_mod,
            }));
        }
        tiles
    }

    /// `XMLSAVESHIPYARDS($ASSETFILE)` (59173–59214) as a plan.
    ///
    /// The original first appended the vehicle to the list and then returned
    /// without emitting anything when the GUID was not already present
    /// (59181–59187) — only an existing yard member can be repositioned.  The
    /// port returns [`ShipyardError::NotInYard`] explicitly.  A one-vehicle
    /// yard is a no-op (the original indexed `$YARDARRAY[2]` out of bounds),
    /// reported as an empty plan with the legacy `$YARDSTRING` prefix.
    pub fn reposition_modops(
        &self,
        vehicle_guid: &str,
        anchor_guid: &str,
    ) -> Result<ShipyardMove, ShipyardError> {
        let yard = self
            .yard_guid
            .clone()
            .filter(|g| !g.trim().is_empty())
            .ok_or(ShipyardError::NoYardGuid)?;
        let Some(position) = self.vehicles.iter().position(|v| v == vehicle_guid) else {
            return Err(ShipyardError::NotInYard(vehicle_guid.to_string()));
        };
        let mut yard_data = format!("{yard};{vehicle_guid};");
        if self.vehicles.len() <= 1 {
            return Ok(ShipyardMove {
                requests: Vec::new(),
                yard_data,
            });
        }
        let (mode, neighbour, path) = if position == 0 {
            let neighbour = self.vehicles[1].clone();
            (
                "addprevsibling",
                neighbour.clone(),
                format!("/Values/Shipyard/AssemblyOptions/Item[Vehicle='{neighbour}']"),
            )
        } else {
            let neighbour = self.vehicles[position - 1].clone();
            (
                "addnextsibling",
                neighbour.clone(),
                format!("/Values/Shipyard/AssemblyOptions/Item[Vehicle='{neighbour}']"),
            )
        };
        yard_data.push_str(&format!("0;{neighbour};"));
        let item = format!(
            "<Item><Vehicle>{}</Vehicle></Item>",
            escape_xml_text(vehicle_guid)
        );
        let requests = vec![
            ModOpRequest::new(
                "add",
                &yard,
                "/Values/Shipyard/AssemblyOptions",
                item.clone(),
            ),
            ModOpRequest::new(
                "remove",
                &yard,
                &format!(
                    "/Values/Shipyard/AssemblyOptions/Item[Vehicle='{}']",
                    escape_xml_attr(vehicle_guid)
                ),
                "",
            ),
            ModOpRequest::new(mode, &yard, &path, item),
        ];
        let _ = (anchor_guid, yard_data.as_str());
        Ok(ShipyardMove {
            requests,
            yard_data,
        })
    }

    /// `SAVESHIPYARDS($ASSETFILE)` (59215–59238): `replace` the whole
    /// `/Values/Shipyard/AssemblyOptions` from the current vehicle list.
    pub fn replace_modops(&self) -> Result<Vec<ModOpRequest>, ShipyardError> {
        let yard = self
            .yard_guid
            .clone()
            .filter(|g| !g.trim().is_empty())
            .ok_or(ShipyardError::NoYardGuid)?;
        let mut payload = String::from("<AssemblyOptions>");
        for vehicle in &self.vehicles {
            payload.push_str(&format!(
                "<Item><Vehicle>{}</Vehicle></Item>",
                escape_xml_text(vehicle)
            ));
        }
        payload.push_str("</AssemblyOptions>");
        Ok(vec![ModOpRequest::new(
            "replace",
            &yard,
            "/Values/Shipyard/AssemblyOptions",
            payload,
        )])
    }
}

/// `LOADSHIPYARDS($ASSETFILE)` (59157–59172): parse a document's yard list.
/// `None` when no `AssemblyOptions` exists (the function returned 0).
pub fn load_shipyards(doc: &Document) -> Option<ShipyardState> {
    ShipyardState::load(doc)
}

/// `SHIPYARDSELECT($ID)` (61471–61485): parse a selected file.  The legacy
/// function stored the file path in `$IYARD` (a path/GUID confusion fixed in
/// [`ShipyardState`]); the yard GUID is taken from the document instead.
pub fn shipyard_select(doc: &Document) -> Option<ShipyardState> {
    ShipyardState::load(doc)
}

/// `LISTSHIPYARDMODS` (73503–73532): hard-coded shipyard IDs followed by every
/// scanned asset whose template is `Shipyard` (the original scanned
/// `_tPublicMODs/*.xml`).
pub fn list_shipyard_mods(assets: &[(String, String)]) -> Vec<String> {
    let mut result: Vec<String> = SHIPYARD_MOD_IDS.iter().map(|s| (*s).to_string()).collect();
    for (guid, template) in assets {
        if template == "Shipyard" {
            result.push(guid.clone());
        }
    }
    result
}

/// `GlobalTradeSettings` — the trade-route/global values reset by
/// `RESETGLOBALSETTINGS` (73540–73551) and used by `UPDATEAUTOCARGO`
/// (58913–58926).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GlobalTradeSettings {
    /// `TRADEROUTEPROPERTIES[0]` — `MaxGoodTransferAmount` normal (default 50).
    pub max_good_transfer_amount_normal: String,
    /// `TRADEROUTEPROPERTIES[1]` — `MaxTradeActionsPerStation` normal (8).
    pub max_trade_actions_per_station_normal: String,
    /// `TRADEROUTEPROPERTIES[2]` — `MaxGoodTransferAmount` oil (400).
    pub max_good_transfer_amount_oil: String,
    /// `TRADEROUTEPROPERTIES[3]` — `MaxTradeActionsPerStation` oil (1).
    pub max_trade_actions_per_station_oil: String,
    /// `TRADEROUTEPROPERTIES[4]` — `MaxGoodTransferAmount` charter (40).
    pub max_good_transfer_amount_charter: String,
    /// `$IHARBOURRANGE` (28; the original assigned it twice at 73546/73548).
    pub harbour_range: String,
    /// `$TRADERREROLLINTERVALL` (300000).
    pub trader_reroll_interval: String,
    /// `$TRADERREROLLCOSTBASE` (5000).
    pub trader_reroll_cost_base: String,
    /// `$TRADERREROLLCOSTINCREASE` (5000).
    pub trader_reroll_cost_increase: String,
}

impl Default for GlobalTradeSettings {
    fn default() -> Self {
        Self::defaults()
    }
}

impl GlobalTradeSettings {
    /// `RESETGLOBALSETTINGS` defaults (73540–73551).
    pub fn defaults() -> Self {
        Self {
            max_good_transfer_amount_normal: "50".to_string(),
            max_trade_actions_per_station_normal: "8".to_string(),
            max_good_transfer_amount_oil: "400".to_string(),
            max_trade_actions_per_station_oil: "1".to_string(),
            max_good_transfer_amount_charter: "40".to_string(),
            harbour_range: "28".to_string(),
            trader_reroll_interval: "300000".to_string(),
            trader_reroll_cost_base: "5000".to_string(),
            trader_reroll_cost_increase: "5000".to_string(),
        }
    }

    /// The cargo stack value selected by `UPDATEAUTOCARGO`: oil transfer
    /// amount when a fixed cargo GUID is set, normal transfer amount otherwise.
    pub fn auto_cargo_stack_limit(&self, fixed_cargo_guid: Option<&str>) -> &str {
        if fixed_cargo_guid
            .map(|value| autoit_int(value) > 0)
            .unwrap_or(false)
        {
            &self.max_good_transfer_amount_oil
        } else {
            &self.max_good_transfer_amount_normal
        }
    }
}

/// Result of [`VehicleEditor::update_auto_cargo`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AutoCargoUpdate {
    /// Whether the cargo value was adjusted (`$G_AUTOSHIPCARGO = 1`).
    pub adjusted: bool,
    /// New `ItemContainer/StackLimit` value when adjusted.
    pub stack_limit: Option<String>,
}

/// Full typed vehicle/ship editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleModel {
    /// Assembly GUID.
    pub guid: String,
    /// Template name.
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// `Attacker/ProjectileAsset`.
    pub projectile_asset: Option<String>,
    /// `Object/Skins/SkinList/Item/SkinAssetGuid` in order.
    pub skins: Vec<String>,
    /// Model asset GUID ($IMODELGUID; caller-resolved; `None` until resolved).
    pub model_guid: Option<String>,
    /// `Object/Variations/Item[1]/Filename` (preserved; patched only when
    /// changed or resolved from a changed `model_guid`).
    pub model_filename: Option<String>,
    /// `Selection/Selectable`; `None` means absent/inherited (most real
    /// TradeShip/WarShip assets omit it).
    pub selectable: Option<bool>,
    /// `Selection/MultiSelectable`; `None` means absent.
    pub multi_selectable: Option<bool>,
    /// `$CSPECIALMOVEMENTTYPE`: `Walking/SpecialMovementType ==
    /// AirConstantHeight`.
    pub air_constant_height: bool,
    /// `Mesh/ObjectPosition` raw value (e.g. `Dynamic` on WorldMapShip).
    pub object_position: Option<String>,
    /// `Mesh/MeshPlacement`; `"---"`/`None` means absent.
    pub mesh_placement: Option<String>,
    /// `ItemContainer/SocketCount` (effective default `2`).
    pub socket_count: Option<String>,
    /// `ItemContainer/SlotCount`.
    pub slot_count: Option<String>,
    /// `ItemContainer/StackLimit` (effective default `50`).
    pub stack_limit: Option<String>,
    /// `ItemContainer/FixedSlotContent`.
    pub fixed_slot_content: Option<String>,
    /// `ShipMaintenance/Maintenance`.
    pub ship_maintenance: Option<String>,
    /// `Cost/InfluenceCostPoints`.
    pub influence_cost_points: Option<String>,
    /// `Cost/InfluenceCostType` (the legacy vehicle saver deleted this; the
    /// port loads and preserves it).
    pub influence_cost_type: Option<String>,
    /// `Craftable/CraftingTime` in seconds (XML ms ÷ 1000).
    pub crafting_time_seconds: Option<String>,
    /// `Walking` properties.
    pub walking: WalkingProperties,
    /// `Walking/PathPlannerLayer`.
    pub path_planner_layer: Option<String>,
    /// `Attacker` properties.
    pub attacker: ShipAttackerFields,
    /// `Attacker/ShootingTracking` (legacy added `Front` when `BaseDamage > 0`
    /// and the element was missing; the port loads it and only adds `Front`
    /// when `BaseDamage` is edited on an asset without it).
    pub shooting_tracking: Option<String>,
    /// `Attackable` properties.
    pub attackable: ShipAttackableFields,
    /// `ExpeditionAttribute`.
    pub expedition: ExpeditionFields,
    /// `Cost/Costs/Item` raw entries (extras such as `VectorElement` are
    /// preserved in place).
    pub costs: Vec<CostItem>,
    /// `Maintenance/Maintenances/Item` (loaded by
    /// `XMLGETCOSTSFARMSFACTORIES`; the legacy `SAVEVEHICLE` never wrote
    /// them, the port patches them only when changed).
    pub maintenances: Vec<MaintenanceItem>,
}

impl VehicleModel {
    /// Fresh ship model: `ZEROVEHICLE` (58863–58912) plus the loading
    /// defaults for a new ship (`SocketCount=2`, `StackLimit=50`).
    pub fn new_vehicle(template: &str, guid: &str) -> Self {
        Self {
            guid: guid.to_string(),
            template: template.to_string(),
            socket_count: Some("2".to_string()),
            stack_limit: Some("50".to_string()),
            ..Self::default()
        }
    }

    /// Effective `Selectable` for a GUI checkbox: absent is shown unchecked
    /// by the legacy form but remains `None` so an untouched save does not
    /// materialise a `0` (fix for TradeShip/WarShip selection loss).
    pub fn selectable_checkbox(&self) -> bool {
        self.selectable.unwrap_or(false)
    }

    /// Effective `MultiSelectable` for a GUI checkbox.
    pub fn multi_selectable_checkbox(&self) -> bool {
        self.multi_selectable.unwrap_or(false)
    }
}

/// `ZEROVEHICLE()` (58863–58912) as a fresh model.  The source only cleared
/// the first four of six ingredient controls and never reset `INUMCARGOSLOTS`,
/// `IFIXEDCARGOGUID`, `IMODELGUID` or the selection boxes; the typed model
/// starts from a fully empty state so no stale value can leak between loads.
pub fn zero_vehicle(template: &str, guid: &str) -> VehicleModel {
    VehicleModel::new_vehicle(template, guid)
}

/// `PASSIVETRADESTRINGTOLISTVIEW`-compatible list rows are also used for the
/// vehicle's ingredient controls (not part of the ship model).
///
/// Options for [`VehicleEditor::save`]/[`VehicleEditor::render_new_asset`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VehicleSaveOptions {
    /// Resolved `Object/Variations/Item[1]/Filename` for a changed
    /// `model_guid` (`XGETMODELSTRING`/`OUTPUTMODEL`, 59551–59554).  When
    /// `None`, `model.model_filename` is used as-is.
    pub model_filename_for_guid: Option<String>,
}

/// Result of saving a vehicle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VehicleSaveReport {
    /// Whether the model differed from the baseline / an asset was rendered.
    pub changed: bool,
    /// Companion `<ModOp>` requests (shipyard re-position; skin helpers are
    /// separate).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes (e.g. shipyard selection not containing this vehicle,
    /// or a missing model filename resolver).
    pub warnings: Vec<String>,
}

/// Vehicle editor wrapper with the frozen baseline and the currently selected
/// shipyard (editor state, not part of the vehicle asset).
#[derive(Debug, Clone)]
pub struct VehicleEditor {
    /// Mutable editor state.
    pub model: VehicleModel,
    /// Loaded baseline.
    pub baseline: VehicleModel,
    /// Currently selected shipyard (`$YARDARRAY`/`$IYARD`), when the user/UI
    /// loaded one for this save.
    pub shipyard: Option<ShipyardState>,
    /// Whether this is a new object.
    pub is_new: bool,
}

impl VehicleEditor {
    /// Start a new vehicle editor (`ZEROVEHICLE`, 58863–58912).
    pub fn new(template: &str, guid: &str) -> Self {
        Self {
            model: VehicleModel::new_vehicle(template, guid),
            baseline: VehicleModel::default(),
            shipyard: None,
            is_new: true,
        }
    }

    /// Load a vehicle asset by GUID.
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load a vehicle from an already-located `<Asset>` node.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;

        let selection = walk_path(doc, values, &["Selection"]);
        let flag = |name: &str| -> Option<bool> {
            let section = selection?;
            let raw = leaf_value(doc, section, name)?;
            match raw.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            }
        };
        let air_constant_height = path_value(doc, values, &["Walking", "SpecialMovementType"])
            .map(|value| value == "AirConstantHeight")
            .unwrap_or(false);
        let mut model = VehicleModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            projectile_asset: path_value(doc, values, &["Attacker", "ProjectileAsset"]),
            skins: read_item_list(
                doc,
                values,
                &["Object", "Skins", "SkinList"],
                |doc, item| leaf_value(doc, item, "SkinAssetGuid"),
            ),
            model_guid: None,
            model_filename: path_value(doc, values, &["Object", "Variations", "Item", "Filename"]),
            selectable: flag("Selectable"),
            multi_selectable: flag("MultiSelectable"),
            air_constant_height,
            object_position: path_value(doc, values, &["Mesh", "ObjectPosition"]),
            mesh_placement: path_value(doc, values, &["Mesh", "MeshPlacement"]),
            socket_count: path_value(doc, values, &["ItemContainer", "SocketCount"])
                .or_else(|| Some("2".to_string())),
            slot_count: path_value(doc, values, &["ItemContainer", "SlotCount"]),
            stack_limit: path_value(doc, values, &["ItemContainer", "StackLimit"])
                .or_else(|| Some("50".to_string())),
            fixed_slot_content: path_value(doc, values, &["ItemContainer", "FixedSlotContent"]),
            ship_maintenance: path_value(doc, values, &["ShipMaintenance", "Maintenance"]),
            influence_cost_points: path_value(doc, values, &["Cost", "InfluenceCostPoints"]),
            influence_cost_type: path_value(doc, values, &["Cost", "InfluenceCostType"]),
            crafting_time_seconds: path_value(doc, values, &["Craftable", "CraftingTime"])
                .and_then(|raw| divide_by_1000(&raw)),
            walking: WalkingProperties::from_values(doc, values),
            path_planner_layer: path_value(doc, values, &["Walking", "PathPlannerLayer"]),
            attacker: ShipAttackerFields::from_values(doc, values),
            shooting_tracking: path_value(doc, values, &["Attacker", "ShootingTracking"]),
            attackable: ShipAttackableFields::from_values(doc, values),
            expedition: ExpeditionFields::from_values(doc, values),
            costs: read_item_list(doc, values, &["Cost", "Costs"], |doc, item| {
                let ingredient = leaf_value(doc, item, "Ingredient");
                let amount = leaf_value(doc, item, "Amount");
                // Keep placeholder items that only carry inherited structures
                // such as `VectorElement`/`InheritanceMapV2` (AirShip 114166)
                // so positional patching preserves them.
                let has_extra = doc
                    .children(item)
                    .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
                if ingredient.is_none() && amount.is_none() && !has_extra {
                    None
                } else {
                    Some(CostItem { ingredient, amount })
                }
            }),
            maintenances: read_item_list(
                doc,
                values,
                &["Maintenance", "Maintenances"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    let inactive_amount = leaf_value(doc, item, "InactiveAmount");
                    if product.is_none() && amount.is_none() && inactive_amount.is_none() {
                        None
                    } else {
                        Some(MaintenanceItem {
                            product,
                            amount,
                            inactive_amount,
                        })
                    }
                },
            ),
        };
        // The ship editor's model-GUID fallback is the asset GUID when no
        // model variation exists (60554–60558 in the public editor is the
        // analogous behaviour; here the caller resolves GETMODELID).
        if model.model_filename.is_none() {
            model.model_guid = None;
        }
        Ok(Self {
            baseline: model.clone(),
            model,
            shipyard: None,
            is_new: false,
        })
    }

    /// Load a vehicle and a model filename→GUID map, resolving `model_guid`
    /// from `Object/Variations/Item[1]/Filename` (`GETMODELID`, 47529–47547).
    /// `lookup` returns the model asset GUID for a filename.
    pub fn load_with_model_lookup<F>(doc: &Document, guid: &str, lookup: F) -> EditorResult<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node_with_model_lookup(doc, asset, lookup)
    }

    /// [`Self::load_with_model_lookup`] for an already located asset.
    pub fn load_node_with_model_lookup<F>(
        doc: &Document,
        asset: NodeId,
        lookup: F,
    ) -> EditorResult<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut editor = Self::load_node(doc, asset)?;
        if let Some(filename) = editor.model.model_filename.clone() {
            editor.model.model_guid = lookup(&filename);
        }
        editor.baseline = editor.model.clone();
        Ok(editor)
    }

    /// Set the selected model GUID and its resolved filename
    /// (`OUTPUTMODEL`/`XGETMODELSTRING` data part).
    pub fn set_model(&mut self, model_guid: Option<String>, model_filename: Option<String>) {
        self.model.model_guid = model_guid;
        if let Some(filename) = model_filename {
            self.model.model_filename = Some(filename);
        }
    }

    /// Attach the selected shipyard (editor state used by the save plan).
    pub fn set_shipyard(&mut self, shipyard: Option<ShipyardState>) {
        self.shipyard = shipyard;
    }

    /// `UPDATEAUTOCARGO` (58913–58926): when auto cargo is on, set
    /// `ItemContainer/StackLimit` to the oil transfer amount for a fixed-cargo
    /// ship, otherwise the normal transfer amount.  The change is written by
    /// the next `save` because `stack_limit` differs from the baseline.
    pub fn update_auto_cargo(
        &mut self,
        auto_enabled: bool,
        settings: &GlobalTradeSettings,
    ) -> AutoCargoUpdate {
        if !auto_enabled {
            return AutoCargoUpdate::default();
        }
        let value = settings
            .auto_cargo_stack_limit(self.model.fixed_slot_content.as_deref())
            .to_string();
        self.model.stack_limit = Some(value.clone());
        AutoCargoUpdate {
            adjusted: true,
            stack_limit: Some(value),
        }
    }

    /// Whether saving would change anything.
    pub fn is_dirty(&self) -> bool {
        self.model != self.baseline
    }

    /// Save to the asset identified by `model.guid`.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &VehicleSaveOptions,
    ) -> EditorResult<VehicleSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new vehicle has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node.
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &VehicleSaveOptions,
    ) -> EditorResult<VehicleSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new vehicle has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_vehicle(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
        )?;
        // `SAVEVEHICLE` always calls `XMLSAVESHIPYARDS` for the selected yard
        // (59561); the helper emits nothing when the vehicle is not a member.
        if let Some(yard) = &self.shipyard {
            match yard.reposition_modops(&self.model.guid, "") {
                Ok(move_plan) => report.companion_modops.extend(move_plan.requests),
                Err(ShipyardError::NotInYard(_)) => {
                    // The original returned silently (59186–59187).
                }
                Err(ShipyardError::NoYardGuid) => {
                    report.warnings.push(
                        "shipyard selection has no yard GUID; no shipyard ModOp emitted"
                            .to_string(),
                    );
                }
            }
        }
        self.model = working;
        self.baseline = self.model.clone();
        report.changed = dirty;
        Ok(report)
    }

    /// Build a standalone `<Asset>` document for a new vehicle.
    pub fn render_new_asset(&mut self, options: &VehicleSaveOptions) -> EditorResult<Document> {
        if self.model.guid.trim().is_empty() {
            return Err(EditorObjectError::MissingGuid("vehicle"));
        }
        if self.model.template.trim().is_empty() {
            return Err(EditorObjectError::InvalidValue(
                "vehicle template is required".to_string(),
            ));
        }
        let mut shell_standard = self.model.standard.clone();
        // Legacy vehicle save writes `$ONAME` verbatim for Standard/Name.
        if let Some(name) = &self.model.standard.name {
            shell_standard.icon_filename = Some(mod_icon_filename(name));
        }
        let doc = asset_shell(&self.model.guid, &self.model.template, &shell_standard)?;
        let mut doc = doc;
        let asset = doc
            .root_element()
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let values = values_of(&doc, asset)
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let mut baseline = self.baseline.clone();
        baseline.guid = self.model.guid.clone();
        baseline.template = self.model.template.clone();
        baseline.standard = self.model.standard.clone();
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        // New vehicles get the legacy `ItemDifficulties=Hard` / fluff default
        // (59549–59550) when the caller did not set them.
        if working.expedition.item_difficulties.is_none() {
            working.expedition.item_difficulties = Some("Hard".to_string());
        }
        if working.expedition.fluff_text.is_none()
            && let Some(info) = &working.standard.info_description
        {
            working.expedition.fluff_text = Some(info.clone());
        }
        let snapshot = if snapshot.expedition == working.expedition {
            snapshot
        } else {
            let mut adjusted = snapshot;
            adjusted.expedition = working.expedition.clone();
            adjusted
        };
        let mut report = apply_vehicle(
            &mut doc,
            asset,
            values,
            &snapshot,
            &baseline,
            options,
            &mut working,
        )?;
        report.changed = true;
        self.model = working;
        Ok(doc)
    }

    /// DLC dependencies of this vehicle and its skins (`GETDLCDEPENDENCY`,
    /// 59613–59634; the skin loop in `SAVESKINS` 59646–59659 adds a DLC type
    /// per skin).  Requires the assets (vehicle and skins) to be present in
    /// `doc`.
    pub fn dlc_dependencies(&self, doc: &Document) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        if let Some(dlc) = dlc_dependency_of_asset(doc, &self.model.guid) {
            out.insert(dlc);
        }
        for skin in &self.model.skins {
            if let Some(dlc) = dlc_dependency_of_asset(doc, skin) {
                out.insert(dlc);
            }
        }
        out
    }
}

/// Build the ghost `VehicleModel` for a test/editor without touching a DOM.
fn patch_vehicle_walking(
    doc: &mut Document,
    values: NodeId,
    cur: &WalkingProperties,
    base: &WalkingProperties,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 9] = [
        (
            WALKING_PROPERTY_TAGS[0],
            &cur.forward_speed,
            &base.forward_speed,
        ),
        (
            WALKING_PROPERTY_TAGS[1],
            &cur.acceleration,
            &base.acceleration,
        ),
        (
            WALKING_PROPERTY_TAGS[2],
            &cur.deceleration,
            &base.deceleration,
        ),
        (
            WALKING_PROPERTY_TAGS[3],
            &cur.turn_radius,
            &base.turn_radius,
        ),
        (WALKING_PROPERTY_TAGS[4], &cur.turn_speed, &base.turn_speed),
        (
            WALKING_PROPERTY_TAGS[5],
            &cur.turn_speed_in_place,
            &base.turn_speed_in_place,
        ),
        (
            WALKING_PROPERTY_TAGS[6],
            &cur.leaning_max_angle,
            &base.leaning_max_angle,
        ),
        (
            WALKING_PROPERTY_TAGS[7],
            &cur.wind_min_slowdown_factor,
            &base.wind_min_slowdown_factor,
        ),
        (
            WALKING_PROPERTY_TAGS[8],
            &cur.wind_max_speedup_factor,
            &base.wind_max_speedup_factor,
        ),
    ];
    for (tag, current, baseline) in fields {
        changed |= patch_text(doc, values, &["Walking"], tag, current, baseline)?;
    }
    Ok(changed)
}

#[allow(clippy::too_many_arguments)]
fn patch_ship_attacker(
    doc: &mut Document,
    values: NodeId,
    cur: &ShipAttackerFields,
    base: &ShipAttackerFields,
    projectile_asset: &Option<String>,
    base_projectile: &Option<String>,
    shooting_tracking: &Option<String>,
    base_shooting_tracking: &Option<String>,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 8] = [
        (
            ATTACKER_PROPERTY_TAGS[0],
            &cur.attack_range,
            &base.attack_range,
        ),
        (
            ATTACKER_PROPERTY_TAGS[1],
            &cur.line_of_sight_range,
            &base.line_of_sight_range,
        ),
        (
            ATTACKER_PROPERTY_TAGS[2],
            &cur.reload_time,
            &base.reload_time,
        ),
        (
            ATTACKER_PROPERTY_TAGS[3],
            &cur.base_damage,
            &base.base_damage,
        ),
        (
            ATTACKER_PROPERTY_TAGS[4],
            &cur.accuracy_base,
            &base.accuracy_base,
        ),
        (
            ATTACKER_PROPERTY_TAGS[5],
            &cur.accuracy_increase_over_distance,
            &base.accuracy_increase_over_distance,
        ),
        (
            ATTACKER_PROPERTY_TAGS[6],
            &cur.accuracy_speed_decay,
            &base.accuracy_speed_decay,
        ),
        (
            ATTACKER_PROPERTY_TAGS[7],
            &cur.projectile_count,
            &base.projectile_count,
        ),
    ];
    for (tag, current, baseline) in fields {
        changed |= patch_text(doc, values, &["Attacker"], tag, current, baseline)?;
    }
    changed |= patch_text(
        doc,
        values,
        &["Attacker"],
        "ProjectileAsset",
        projectile_asset,
        base_projectile,
    )?;
    // Legacy: when BaseDamage > 0 and ShootingTracking is missing, add
    // `Front` (59806–59811).  Only trigger this on an edited BaseDamage so an
    // untouched ship keeps its inherited state.
    let base_damage_changed = normalize_opt(&cur.base_damage) != normalize_opt(&base.base_damage);
    let desired_tracking = if base_damage_changed
        && shooting_tracking.is_none()
        && base_shooting_tracking.is_none()
        && cur
            .base_damage
            .as_deref()
            .map(|value| autoit_int(value) > 0)
            .unwrap_or(false)
    {
        Some("Front".to_string())
    } else {
        shooting_tracking.clone()
    };
    changed |= patch_text(
        doc,
        values,
        &["Attacker"],
        "ShootingTracking",
        &desired_tracking,
        base_shooting_tracking,
    )?;
    Ok(changed)
}

fn patch_ship_attackable(
    doc: &mut Document,
    values: NodeId,
    cur: &ShipAttackableFields,
    base: &ShipAttackableFields,
) -> EditorResult<bool> {
    let mut changed = false;
    let fields: [(&str, &Option<String>, &Option<String>); 6] = [
        (
            ATTACKABLE_PROPERTY_TAGS[0],
            &cur.maximum_hit_points,
            &base.maximum_hit_points,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[1],
            &cur.self_heal_per_heal_tick,
            &base.self_heal_per_heal_tick,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[2],
            &cur.accuracy_width,
            &base.accuracy_width,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[3],
            &cur.alert_range,
            &base.alert_range,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[4],
            &cur.self_heal_paused_time_if_attacked,
            &base.self_heal_paused_time_if_attacked,
        ),
        (
            ATTACKABLE_PROPERTY_TAGS[5],
            &cur.can_be_attacked_by_player,
            &base.can_be_attacked_by_player,
        ),
    ];
    for (tag, current, baseline) in fields {
        if tag == "SelfHealPausedTimeIfAttacked" {
            // GUI seconds -> XML milliseconds (59820).
            let current_ms = normalize_opt(current).and_then(|value| multiply_by_1000(&value));
            let base_ms = normalize_opt(baseline).and_then(|value| multiply_by_1000(&value));
            changed |= patch_text(doc, values, &["Attackable"], tag, &current_ms, &base_ms)?;
        } else {
            changed |= patch_text(doc, values, &["Attackable"], tag, current, baseline)?;
        }
    }
    Ok(changed)
}

/// Patch a positional cost item list.  Existing `<Item>` nodes are reused so
/// unknown children such as `VectorElement`/`InheritanceMapV2` survive;
/// `Ingredient`/`Amount` are added, updated or removed in place.
fn patch_cost_items(
    doc: &mut Document,
    values: NodeId,
    container_path: &[&str],
    cur: &[CostItem],
    base: &[CostItem],
) -> EditorResult<bool> {
    if cur == base {
        return Ok(false);
    }
    let existing = existing_container(doc, values, container_path);
    let container = match existing {
        Some(node) => node,
        None => {
            if cur.is_empty() {
                return Ok(false);
            }
            ensure_path(doc, values, container_path)?
        }
    };
    let items: Vec<NodeId> = doc.children_named(container, "Item").collect();
    // Patch existing positions.
    for (index, current) in cur.iter().enumerate() {
        let item = if let Some(node) = items.get(index) {
            *node
        } else {
            append_child(doc, container, "Item")?
        };
        patch_child_text(doc, item, "Ingredient", &current.ingredient)?;
        patch_child_text(doc, item, "Amount", &current.amount)?;
        // Update `items` length for later indexes when appending.
        if index >= items.len() {
            // (items is only read for indexes already present)
        }
    }
    // Remove tail items that are no longer present.
    for node in items.iter().skip(cur.len()) {
        let _ = doc.remove(*node);
    }
    // If the list became empty, legacy keeps `<Costs/>` when it existed; we
    // keep the container but empty (no need to delete `Cost`).
    Ok(true)
}

/// Set or remove a direct leaf child inside an existing item node without
/// pruning the item itself.
fn patch_child_text(
    doc: &mut Document,
    parent: NodeId,
    field: &str,
    value: &Option<String>,
) -> EditorResult<bool> {
    let normalized = normalize_opt(value);
    match normalized {
        Some(text) => {
            if let Some(existing) = doc.child(parent, field) {
                if doc.text_content(existing).as_deref() != Some(text.as_str()) {
                    doc.set_text_content(existing, &text)?;
                    return Ok(true);
                }
                Ok(false)
            } else {
                append_leaf(doc, parent, field, &text)?;
                Ok(true)
            }
        }
        None => {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            let changed = !targets.is_empty();
            for node in targets {
                doc.remove(node)?;
            }
            Ok(changed)
        }
    }
}

/// Patch maintenance entries: existing `<Item>` nodes are reused and unknown
/// children preserved; `InactiveAmount` is only computed for new/absent
/// entries (legacy halved product `1010017` unconditionally, which changed
/// Warehouse 1010371's `20/20` to `20/10`).
fn patch_maintenance_items(
    doc: &mut Document,
    values: NodeId,
    cur: &[MaintenanceItem],
    base: &[MaintenanceItem],
) -> EditorResult<bool> {
    if cur == base {
        return Ok(false);
    }
    let container_path = ["Maintenance", "Maintenances"];
    let existing = existing_container(doc, values, &container_path);
    let container = match existing {
        Some(node) => node,
        None => {
            if cur.is_empty() {
                return Ok(false);
            }
            ensure_path(doc, values, &container_path)?
        }
    };
    let items: Vec<NodeId> = doc.children_named(container, "Item").collect();
    for (index, current) in cur.iter().enumerate() {
        let item = if let Some(node) = items.get(index) {
            *node
        } else {
            append_child(doc, container, "Item")?
        };
        patch_child_text(doc, item, "Product", &current.product)?;
        patch_child_text(doc, item, "Amount", &current.amount)?;
        let base_entry = base.get(index);
        let inactive = if let Some(existing_inactive) = &current.inactive_amount {
            Some(existing_inactive.clone())
        } else if base_entry
            .map(|entry| entry.inactive_amount.is_some())
            .unwrap_or(true)
            && current
                .product
                .as_deref()
                .map(|product| product.trim() == "1010017")
                .unwrap_or(false)
        {
            current
                .amount
                .as_deref()
                .and_then(autoit_number)
                .map(|amount| format_autoit_number((amount / 2.0).floor()))
        } else {
            None
        };
        if inactive.is_some() {
            patch_child_text(doc, item, "InactiveAmount", &inactive)?;
        }
    }
    for node in items.iter().skip(cur.len()) {
        let _ = doc.remove(*node);
    }
    Ok(true)
}

/// Apply the vehicle model to an asset node.
fn apply_vehicle(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &VehicleModel,
    baseline: &VehicleModel,
    options: &VehicleSaveOptions,
    model_out: &mut VehicleModel,
) -> EditorResult<VehicleSaveReport> {
    let mut report = VehicleSaveReport::default();
    let mut changed = false;

    // Template / GUID.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, &model.template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, &model.template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        changed |= patch_text(
            doc,
            values,
            &["Standard"],
            "GUID",
            &Some(model.guid.clone()),
            &Some(baseline.guid.clone()),
        )?;
    }
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, false)?;

    // ---- Model variation filename ----------------------------------------
    {
        let mut desired = model.model_filename.clone();
        if model.model_guid != baseline.model_guid && desired == baseline.model_filename {
            if let Some(resolved) = &options.model_filename_for_guid {
                desired = Some(resolved.clone());
                model_out.model_filename = Some(resolved.clone());
            } else {
                report.warnings.push(
                    "model GUID changed but no resolved model filename was supplied; the variation filename was not written"
                        .to_string(),
                );
            }
        }
        if normalize_opt(&desired) != normalize_opt(&baseline.model_filename) {
            changed |= patch_text(
                doc,
                values,
                &["Object", "Variations", "Item"],
                "Filename",
                &desired,
                &baseline.model_filename,
            )?;
        }
    }

    // ---- Object/Skins/SkinList -------------------------------------------
    if model.skins != baseline.skins {
        let skins = &model.skins;
        rebuild_item_list(
            doc,
            values,
            &["Object", "Skins", "SkinList"],
            skins.is_empty(),
            |doc, parent| {
                for skin in skins {
                    let item = append_child(doc, parent, "Item")?;
                    append_leaf(doc, item, "SkinAssetGuid", skin)?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // ---- Selection --------------------------------------------------------
    changed |= patch_optional_bool(
        doc,
        values,
        &["Selection"],
        "Selectable",
        model.selectable,
        baseline.selectable,
    )?;
    changed |= patch_optional_bool(
        doc,
        values,
        &["Selection"],
        "MultiSelectable",
        model.multi_selectable,
        baseline.multi_selectable,
    )?;

    // ---- Mesh / airship movement -----------------------------------------
    {
        let air_changed = model.air_constant_height != baseline.air_constant_height;
        if air_changed {
            if model.air_constant_height {
                let dynamic = Some("Dynamic".to_string());
                changed |= patch_text(
                    doc,
                    values,
                    &["Mesh"],
                    "ObjectPosition",
                    &dynamic,
                    &baseline.object_position,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["Walking"],
                    "SpecialMovementType",
                    &Some("AirConstantHeight".to_string()),
                    &None,
                )?;
            } else {
                // Only remove an ObjectPosition that belonged to the airship
                // configuration; never strip a preserved `Dynamic` on a ship
                // whose airship flag did not change (WorldMapShip fix).
                let base_position = baseline.object_position.clone();
                changed |= patch_text(
                    doc,
                    values,
                    &["Mesh"],
                    "ObjectPosition",
                    &None,
                    &base_position,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["Walking"],
                    "SpecialMovementType",
                    &None,
                    &Some("AirConstantHeight".to_string()),
                )?;
            }
        } else if model.object_position != baseline.object_position {
            changed |= patch_text(
                doc,
                values,
                &["Mesh"],
                "ObjectPosition",
                &model.object_position,
                &baseline.object_position,
            )?;
        }
        // MeshPlacement: legacy wrote the value, or removed it for "---".
        let current_mesh = normalize_opt(&model.mesh_placement).filter(|value| value != "---");
        let base_mesh = normalize_opt(&baseline.mesh_placement).filter(|value| value != "---");
        if current_mesh != base_mesh
            || normalize_opt(&model.mesh_placement) != normalize_opt(&baseline.mesh_placement)
        {
            changed |= patch_text(
                doc,
                values,
                &["Mesh"],
                "MeshPlacement",
                &current_mesh,
                &base_mesh,
            )?;
        }
    }

    // ---- ItemContainer ----------------------------------------------------
    {
        let cur = &model;
        let base = &baseline;
        let current_socket = normalized_positive(&cur.socket_count);
        let base_socket = normalized_positive(&base.socket_count);
        if current_socket != base_socket {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "SocketCount",
                &current_socket,
                &base_socket,
            )?;
        }
        if normalize_opt(&cur.slot_count) != normalize_opt(&base.slot_count) {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "SlotCount",
                &cur.slot_count,
                &base.slot_count,
            )?;
        }
        if normalize_opt(&cur.stack_limit) != normalize_opt(&base.stack_limit) {
            changed |= patch_text(
                doc,
                values,
                &["ItemContainer"],
                "StackLimit",
                &cur.stack_limit,
                &base.stack_limit,
            )?;
        }
        changed |= patch_text(
            doc,
            values,
            &["ItemContainer"],
            "FixedSlotContent",
            &cur.fixed_slot_content,
            &base.fixed_slot_content,
        )?;
    }

    // ---- ShipMaintenance / Craftable --------------------------------------
    changed |= patch_text(
        doc,
        values,
        &["ShipMaintenance"],
        "Maintenance",
        &model.ship_maintenance,
        &baseline.ship_maintenance,
    )?;
    {
        // Legacy always wrote CraftingTime (even 0).  Keep that for edited
        // values, but do not materialise it on untouched ships.
        if normalize_opt(&model.crafting_time_seconds)
            != normalize_opt(&baseline.crafting_time_seconds)
        {
            let current_ms = normalize_opt(&model.crafting_time_seconds)
                .and_then(|value| multiply_by_1000(&value))
                .or_else(|| {
                    baseline
                        .crafting_time_seconds
                        .as_ref()
                        .map(|_| "0".to_string())
                });
            let base_ms = normalize_opt(&baseline.crafting_time_seconds)
                .and_then(|value| multiply_by_1000(&value));
            changed |= patch_text(
                doc,
                values,
                &["Craftable"],
                "CraftingTime",
                &current_ms,
                &base_ms,
            )?;
        }
    }

    // ---- Walking / Attacker / Attackable ---------------------------------
    changed |= patch_vehicle_walking(doc, values, &model.walking, &baseline.walking)?;
    changed |= patch_text(
        doc,
        values,
        &["Walking"],
        "PathPlannerLayer",
        &model.path_planner_layer,
        &baseline.path_planner_layer,
    )?;
    changed |= patch_ship_attacker(
        doc,
        values,
        &model.attacker,
        &baseline.attacker,
        &model.projectile_asset,
        &baseline.projectile_asset,
        &model.shooting_tracking,
        &baseline.shooting_tracking,
    )?;
    changed |= patch_ship_attackable(doc, values, &model.attackable, &baseline.attackable)?;

    // ---- Cost / influence / maintenance ----------------------------------
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostPoints",
        &model.influence_cost_points,
        &baseline.influence_cost_points,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostType",
        &model.influence_cost_type,
        &baseline.influence_cost_type,
    )?;
    changed |= patch_cost_items(
        doc,
        values,
        &["Cost", "Costs"],
        &model.costs,
        &baseline.costs,
    )?;
    changed |= patch_maintenance_items(doc, values, &model.maintenances, &baseline.maintenances)?;

    // ---- ExpeditionAttribute ---------------------------------------------
    changed |= model
        .expedition
        .patch(&baseline.expedition, doc, values, false)?;

    report.changed = changed;
    Ok(report)
}

/// Set or remove a `Selection` boolean leaf.
fn patch_optional_bool(
    doc: &mut Document,
    values: NodeId,
    path: &[&str],
    field: &str,
    current: Option<bool>,
    baseline: Option<bool>,
) -> EditorResult<bool> {
    if current == baseline {
        return Ok(false);
    }
    let current_value = current.map(|value| if value { "1" } else { "0" });
    // `None` is a removal; `Some("0")` is written explicitly.
    let base_value: Option<String> =
        baseline.map(|value| if value { "1" } else { "0" }.to_string());
    match current_value {
        Some(value) => {
            let parent = ensure_path(doc, values, path)?;
            if let Some(existing) = doc.child(parent, field) {
                doc.set_text_content(existing, value)?;
            } else {
                append_leaf(doc, parent, field, value)?;
            }
            Ok(true)
        }
        None => patch_text(doc, values, path, field, &None, &base_value),
    }
}

// ---------------------------------------------------------------------------
// DLC dependency and skin helpers
// ---------------------------------------------------------------------------

/// Extract the DLC folder from one asset path (`GETDLCDEPENDENCY`,
/// 59613–59634): backslashes normalised to `/`; paths containing `data/dlc`
/// or `data/cdlc` yield the first path segment after `data/` (e.g. `dlc03`,
/// `cdlc04`).
pub fn dlc_dependency_from_path(path: &str) -> Option<String> {
    let normalised = path.replace('\\', "/");
    if !(normalised.contains("data/dlc") || normalised.contains("data/cdlc")) {
        return None;
    }
    let stripped = normalised.replacen("data/", "", 1);
    let segment = stripped.split('/').next()?.trim();
    if segment.is_empty() {
        None
    } else {
        Some(segment.to_string())
    }
}

/// Apply [`dlc_dependency_from_path`] to several paths, returning the first
/// match (legacy `GETDLCDEPENDENCY` overwrote `$RET` for each of its two
/// probes, so the last match won; models are checked first and skins second
/// in the original, see [`dlc_dependency_of_asset`] for that order).
pub fn dlc_dependency_from_paths<'a, I>(paths: I) -> Option<String>
where
    I: IntoIterator<Item = &'a str>,
{
    for path in paths {
        if let Some(dlc) = dlc_dependency_from_path(path) {
            return Some(dlc);
        }
    }
    None
}

/// All DLC folders referenced by a list of paths.
pub fn dlc_dependencies_from_paths<'a, I>(paths: I) -> std::collections::BTreeSet<String>
where
    I: IntoIterator<Item = &'a str>,
{
    paths
        .into_iter()
        .filter_map(dlc_dependency_from_path)
        .collect()
}

/// `GETDLCDEPENDENCY($ID)` (59613–59634) over the loaded document: look up
/// the asset by GUID, then read `Object/Variations/Item/Filename` and
/// `Skin/SkinVariations/Item/FileName` (the model probe first, then the skin
/// probe; the legacy code let the second probe overwrite the first).  Returns
/// the last matching DLC folder, matching the original's `$RET` semantics.
pub fn dlc_dependency_of_asset(doc: &Document, guid: &str) -> Option<String> {
    let asset = find_asset_node(doc, guid)?;
    let values = values_of(doc, asset)?;
    let mut result = None;
    if let Some(path) = path_value(doc, values, &["Object", "Variations", "Item", "Filename"])
        && let Some(dlc) = dlc_dependency_from_path(&path)
    {
        result = Some(dlc);
    }
    if let Some(list) = walk_path(doc, values, &["Skin", "SkinVariations"]) {
        for item in doc.children_named(list, "Item") {
            if let Some(path) = leaf_value(doc, item, "FileName")
                && let Some(dlc) = dlc_dependency_from_path(&path)
            {
                result = Some(dlc);
            }
        }
    }
    result
}

/// Information read from a `Template=Skin` asset (`SAVESKINS`,
/// 59635–59689).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SkinAssetInfo {
    /// Skin asset GUID.
    pub guid: String,
    /// `Asset/Template` (expected `Skin`).
    pub template: Option<String>,
    /// `Values/Standard/IconFilename` (copied to the mod under modgraphics).
    pub icon_filename: Option<String>,
    /// `Skin/SkinVariations/Item/FileName` values (whole folders are copied
    /// by the legacy exporter).
    pub variation_file_names: Vec<String>,
    /// DLC dependency derived from the variation filenames.
    pub dlc_dependency: Option<String>,
}

impl SkinAssetInfo {
    /// Read a skin asset from a document by GUID.
    pub fn from_document(doc: &Document, guid: &str) -> Option<Self> {
        let asset = find_asset_node(doc, guid)?;
        let values = values_of(doc, asset)?;
        let icon_filename = path_value(doc, values, &["Standard", "IconFilename"]);
        let mut variation_file_names = Vec::new();
        if let Some(list) = walk_path(doc, values, &["Skin", "SkinVariations"]) {
            for item in doc.children_named(list, "Item") {
                if let Some(name) = leaf_value(doc, item, "FileName") {
                    variation_file_names.push(name);
                }
            }
        }
        let dlc_dependency =
            dlc_dependencies_from_paths(variation_file_names.iter().map(|s| s.as_str()))
                .into_iter()
                .next();
        Some(Self {
            guid: guid.to_string(),
            template: asset_template(doc, asset),
            icon_filename,
            variation_file_names,
            dlc_dependency,
        })
    }

    /// Relative graphics path used by the legacy icon copy: `IconFilename`
    /// with `/` replaced by `\` (59654–59658), returned with forward slashes
    /// for the new engine.
    pub fn icon_relative_path(&self) -> Option<String> {
        self.icon_filename.clone()
    }
}

/// Serialize one subtree using the public DOM accessors (skin merging needs
/// to move markup between documents; `clone_subtree` is same-document only).
fn serialize_subtree(doc: &Document, node: NodeId) -> String {
    let mut out = String::new();
    match doc.node_kind(node) {
        Some(NodeKind::Element) => {
            let name = doc.name(node).unwrap_or("");
            out.push('<');
            out.push_str(name);
            for attr in doc.attrs(node) {
                out.push(' ');
                out.push_str(attr.name());
                out.push_str("=\"");
                out.push_str(&escape_xml_attr(&attr.value()));
                out.push('"');
            }
            out.push('>');
            for child in doc.children(node) {
                out.push_str(&serialize_subtree(doc, child));
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Some(NodeKind::Text) => {
            out.push_str(&escape_xml_text(
                &doc.text_content(node).unwrap_or_default(),
            ));
        }
        Some(NodeKind::CData) => {
            out.push_str("<![CDATA[");
            out.push_str(&doc.text_content(node).unwrap_or_default());
            out.push_str("]]>");
        }
        Some(NodeKind::Comment) => {
            out.push_str("<!--");
            out.push_str(doc.comment(node).unwrap_or(""));
            out.push_str("-->");
        }
        Some(NodeKind::ProcessingInstruction) => {
            if let Some((target, data)) = doc.processing_instruction(node) {
                out.push_str("<?");
                out.push_str(target);
                if !data.is_empty() {
                    out.push(' ');
                    out.push_str(data);
                }
                out.push_str("?>");
            }
        }
        _ => {}
    }
    out
}

/// Result of [`merge_skin_assets`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SkinMergeReport {
    /// Number of `<Asset>` subtrees appended from the skin documents.
    pub merged_assets: usize,
    /// Number of `Template=Skin` assets processed by
    /// [`sanitize_skin_assets`] (Standard/ID removed, DefaultLockedState=0).
    pub sanitized_skin_assets: usize,
}

/// `SAVESKINS` data part (59635–59689): append the skin assets to the vehicle
/// ModOps document, then sanitize `Template=Skin` assets.
///
/// The legacy code copied the text of each `_tAll/<skin guid> [..].xml`
/// wrapper (minus its `ModOps` lines) into the vehicle ModOps before
/// `</ModOps>`, then removed `Values/Standard/ID` and set
/// `Values/Locked/DefaultLockedState` to `0` on every `Template=Skin` asset.
/// This function returns a new combined document (the input documents are not
/// modified).  The original also copied skin icons/variation folders and
/// gathered DLC dependencies; those file operations stay in the export layer
/// and are fed by [`SkinAssetInfo`].
pub fn merge_skin_assets(
    target_modops: &Document,
    skin_docs: &[Document],
) -> EditorResult<(Document, SkinMergeReport)> {
    let root = target_modops.root_element().ok_or_else(|| {
        EditorObjectError::InvalidValue("target document has no root element".to_string())
    })?;
    if target_modops.name(root) != Some("ModOps") {
        return Err(EditorObjectError::InvalidValue(
            "SAVESKINS expects a <ModOps> target document".to_string(),
        ));
    }
    let mut appended = String::new();
    let mut merged_assets = 0usize;
    for skin_doc in skin_docs {
        let Some(skin_root) = skin_doc.root_element() else {
            continue;
        };
        let mut assets = Vec::new();
        if skin_doc.name(skin_root) == Some("Asset") {
            assets.push(skin_root);
        } else if skin_doc.name(skin_root) == Some("ModOps") {
            for node in skin_doc.children_named(skin_root, "Asset") {
                assets.push(node);
            }
            // Skin wrappers may contain `<ModOp><Asset>…`; accept that too.
            for modop in skin_doc.children_named(skin_root, "ModOp") {
                for node in skin_doc.descendants_named(modop, "Asset") {
                    assets.push(node);
                }
            }
        } else {
            for node in skin_doc.descendants_named(skin_root, "Asset") {
                assets.push(node);
            }
        }
        for asset in assets {
            appended.push_str(&serialize_subtree(skin_doc, asset));
            merged_assets += 1;
        }
    }
    let target_text = target_modops.to_string();
    let Some(close) = target_text.rfind("</ModOps>") else {
        return Err(EditorObjectError::InvalidValue(
            "target <ModOps> document has no closing tag".to_string(),
        ));
    };
    let mut combined = String::with_capacity(target_text.len() + appended.len());
    combined.push_str(&target_text[..close]);
    combined.push_str(&appended);
    combined.push_str("</ModOps>");
    let mut merged = Document::parse(&combined).map_err(EditorObjectError::from)?;
    let sanitized = sanitize_skin_assets(&mut merged)?;
    Ok((
        merged,
        SkinMergeReport {
            merged_assets,
            sanitized_skin_assets: sanitized,
        },
    ))
}

/// `SAVESKINS` post-processing (59685–59688): for every `Template=Skin` asset,
/// remove `Values/Standard/ID` and set `Values/Locked/DefaultLockedState` to
/// `0`.  Returns the number of skin assets targeted.  Untouched assets keep
/// their original bytes.
pub fn sanitize_skin_assets(doc: &mut Document) -> EditorResult<usize> {
    let mut assets: Vec<NodeId> = Vec::new();
    for root in doc.root_elements() {
        if doc.name(root) == Some("Asset") {
            assets.push(root);
        }
        assets.extend(doc.descendants_named(root, "Asset"));
    }
    let mut count = 0usize;
    for asset in assets {
        if asset_template(doc, asset).as_deref() != Some("Skin") {
            continue;
        }
        count += 1;
        let Some(values) = values_of(doc, asset) else {
            continue;
        };
        if let Some(standard) = doc.child(values, "Standard") {
            let ids: Vec<NodeId> = doc.children_named(standard, "ID").collect();
            for id in ids {
                let _ = doc.remove(id);
            }
        }
        let current_locked = path_value(doc, values, &["Locked", "DefaultLockedState"]);
        if current_locked.as_deref() != Some("0") {
            let locked = ensure_child(doc, values, "Locked")?;
            if let Some(existing) = doc.child(locked, "DefaultLockedState") {
                doc.set_text_content(existing, "0")?;
            } else {
                append_leaf(doc, locked, "DefaultLockedState", "0")?;
            }
        }
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// Public buildings editor
// ---------------------------------------------------------------------------

/// Family of a public building template, used consistently by load, UI
/// profile and save.  The original loader used exact matches for some
/// branches while UI/save used substring matches
/// (`CityInstitutionBuildingAdvanced`, `CultureBuildingColony`, … were
/// loaded as "other" but saved as their family); the port uses the same
/// substring classification everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PublicFamily {
    /// `Warehouse`, `HarborWarehouse7`, `HarborWarehouseStrategic`,
    /// `DocklandStorageModule`, `HarborDepot`.
    Warehouse,
    /// `HarborLandingStage7*` / `DocklandPierModule*` — warehouse branch that
    /// edits `LoadingPier` instead of `Warehouse`/`QueueConfiguration`.
    LandingPier,
    /// `CultureBuilding*`.
    Culture,
    /// `PowerplantBuilding*`.
    Powerplant,
    /// `Heater_Arctic*`.
    HeaterArctic,
    /// `CityInstitutionBuilding*`.
    CityInstitution,
    /// `PublicServiceBuilding*`.
    PublicService,
    /// Exact `Market`.
    Market,
    /// `Guildhouse*`, `HarborOffice*`, `DocklandMain*`.
    GuildhouseLike,
    /// `Shipyard` / `Monument_with_Shipyard`.
    Shipyard,
    /// Everything else (`WorkforceConnector`, `ResearchCenter`, `Docklands`,
    /// `IrrigationPropagationSource`, …).
    Other,
}

impl PublicFamily {
    /// Classify a template name with the order used by `SAVEPUBLIC` /
    /// `UPDATEPUBLICGUI`.
    pub fn of(template: &str) -> Self {
        let template = template.trim();
        if template.contains("CultureBuilding") {
            Self::Culture
        } else if template.contains("CityInstitutionBuilding") {
            Self::CityInstitution
        } else if template.contains("PowerplantBuilding") {
            Self::Powerplant
        } else if template.contains("Heater_Arctic") {
            Self::HeaterArctic
        } else if template.contains("PublicServiceBuilding") {
            Self::PublicService
        } else if template == "Market" {
            Self::Market
        } else if template.contains("Guildhouse")
            || template.contains("HarborOffice")
            || template.contains("DocklandMain")
        {
            Self::GuildhouseLike
        } else if template.contains("HarborLandingStage7")
            || template.contains("DocklandPierModule")
        {
            Self::LandingPier
        } else if template == "Warehouse"
            || template == "HarborWarehouse7"
            || template == "HarborWarehouseStrategic"
            || template == "DocklandStorageModule"
            || template == "HarborDepot"
        {
            Self::Warehouse
        } else if template.contains("Shipyard") {
            Self::Shipyard
        } else {
            Self::Other
        }
    }

    /// Whether the family is in the warehouse branch (including piers).
    pub fn is_warehouse_family(self) -> bool {
        matches!(self, Self::Warehouse | Self::LandingPier)
    }
}

/// `Building/TerrainType` values (60619–60638 / `XMLOUTPUTTERRAINTYPE`
/// 59358–59388).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum TerrainType {
    /// `Terrain` (combo index 0).
    #[default]
    Terrain,
    /// `Coast` (combobox index 1).
    Coast,
    /// `Water_Excluding_Coast` (index 2).
    WaterExcludingCoast,
    /// `Water_Including_Coast` (index 3).
    WaterIncludingCoast,
}

impl TerrainType {
    /// Map XML text to the enum (unknown values fall back to `Terrain`, as
    /// the legacy combobox selection did).
    pub fn from_xml(value: &str) -> Self {
        match value.trim() {
            "Coast" => Self::Coast,
            "Water_Excluding_Coast" => Self::WaterExcludingCoast,
            "Water_Including_Coast" => Self::WaterIncludingCoast,
            _ => Self::Terrain,
        }
    }

    /// XML text written by `XMLOUTPUTTERRAINTYPE`.
    pub fn as_xml(self) -> &'static str {
        match self {
            Self::Terrain => "Terrain",
            Self::Coast => "Coast",
            Self::WaterExcludingCoast => "Water_Excluding_Coast",
            Self::WaterIncludingCoast => "Water_Including_Coast",
        }
    }

    /// `$CBTERRAINTYPE` combobox index (`_GUICTRLCOMBOBOX_GETCURSEL`).
    pub fn combo_index(self) -> u8 {
        match self {
            Self::Terrain => 0,
            Self::Coast => 1,
            Self::WaterExcludingCoast => 2,
            Self::WaterIncludingCoast => 3,
        }
    }

    /// From a combobox index; unknown → `Terrain`.
    pub fn from_combo_index(index: i64) -> Self {
        match index {
            1 => Self::Coast,
            2 => Self::WaterExcludingCoast,
            3 => Self::WaterIncludingCoast,
            _ => Self::Terrain,
        }
    }

    /// Whether the terrain is a coast/water variant (the legacy form enables
    /// and ticks the decal checkbox for these, 60333–60349).
    pub fn is_water(self) -> bool {
        !matches!(self, Self::Terrain)
    }
}

/// Region checkboxes (`$CMODERATE`, `$CCOLONY01`, `$CARCTIC`, `$CAFRICA`;
/// `GETREGIONSTRING` 48226–48244, `SETREGIONSTRING` 47650–47671).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct RegionFlags {
    /// `Moderate` (Old World).
    pub moderate: bool,
    /// `Colony01` (New World).
    pub colony01: bool,
    /// `Arctic`.
    pub arctic: bool,
    /// `Africa`.
    pub africa: bool,
}

impl RegionFlags {
    /// `SETREGIONSTRING($LINE)` (47650–47671): substring checks.
    pub fn from_legacy(value: &str) -> Self {
        Self {
            moderate: value.contains("Moderate"),
            colony01: value.contains("Colony01"),
            arctic: value.contains("Arctic"),
            africa: value.contains("Africa"),
        }
    }

    /// `GETREGIONSTRING` (48226–48244): `Moderate;Colony01;Arctic;Africa`,
    /// omitting unchecked regions.
    pub fn to_legacy(self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.moderate {
            parts.push("Moderate");
        }
        if self.colony01 {
            parts.push("Colony01");
        }
        if self.arctic {
            parts.push("Arctic");
        }
        if self.africa {
            parts.push("Africa");
        }
        parts.join(";")
    }
}

/// `GETOBJECTREGION` (63106–63123) fallback: if `Building/AssociatedRegions`
/// is empty and the template contains `Arctic`, the region is `Arctic`.
pub fn object_region(template: &str, associated_regions: Option<&str>) -> RegionFlags {
    let raw = associated_regions.unwrap_or("").trim();
    if raw.is_empty() && template.contains("Arctic") {
        return RegionFlags {
            arctic: true,
            ..Default::default()
        };
    }
    RegionFlags::from_legacy(raw)
}

/// `CultureBuilding` construction module kind (`ModuleGUID` 100454 →
/// museum, 111104 → botanical garden, everything else → zoo; 60411–60418).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum CultureKind {
    /// `100454`.
    Museum,
    /// `111104`.
    BotanicGarden,
    /// Any other module (zoo).
    #[default]
    Zoo,
}

impl CultureKind {
    /// Map the first `ConstructionOptions/Item/ModuleGUID`.
    pub fn from_module_guid(guid: Option<&str>) -> Self {
        match guid.map(str::trim) {
            Some("100454") => Self::Museum,
            Some("111104") => Self::BotanicGarden,
            _ => Self::Zoo,
        }
    }
}

/// `IncidentResolver/ResolverUnit` mapping (60454–60479, 60934–60964).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum ResolverKind {
    /// No known resolver unit.
    #[default]
    None,
    /// `100583` — hospital (mapped from `100583`).
    Hospital,
    /// `100579`/`124856` — fire brigade.
    Fire,
    /// `100581` — police.
    Police,
    /// `114895` — Arctic unit.
    Arctic,
    /// Some other resolver unit value (preserved raw in `resolver_unit`).
    Other,
}

impl ResolverKind {
    /// Map a raw `ResolverUnit` GUID to the radio-button kind.
    pub fn from_unit(unit: Option<&str>) -> Self {
        match unit.map(str::trim) {
            Some("100583") => Self::Hospital,
            Some("100579") | Some("124856") => Self::Fire,
            Some("100581") => Self::Police,
            Some("114895") => Self::Arctic,
            Some("") | None => Self::None,
            Some(_) => Self::Other,
        }
    }

    /// The resolver unit written for a selected radio button.
    pub fn resolver_unit(self) -> Option<&'static str> {
        match self {
            Self::Hospital => Some("100583"),
            Self::Fire => Some("100579"),
            Self::Police => Some("100581"),
            Self::Arctic => Some("114895"),
            Self::None | Self::Other => None,
        }
    }
}

/// One CityInstitution service influence pair
/// (`IncidentInfluencer/Influence/<tag>/{Influence,Distance}`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ServiceInfluence {
    /// `Influence` value.
    pub value: Option<String>,
    /// `Distance` value.
    pub distance: Option<String>,
}

impl ServiceInfluence {
    /// Both fields present (the condition used when building
    /// `IncidentInfluencer` and `ResolvableIncidents`).
    pub fn is_pair(&self) -> bool {
        normalize_opt(&self.value).is_some() && normalize_opt(&self.distance).is_some()
    }
}

/// Build menu insertion mode (`$CMENUPOSITION` state: 0 before, 1 after,
/// 2 replace; 60595–60638).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub enum MenuMode {
    /// Insert before (`addPrevSibling`).
    Before,
    /// Insert after (`addNextSibling`).
    After,
    /// Replace the selected object.
    #[default]
    Replace,
}

impl MenuMode {
    /// From the row's flag column (0/1/2; anything else is replace).
    pub fn from_flag(flag: i64) -> Self {
        match flag {
            0 => Self::Before,
            1 => Self::After,
            _ => Self::Replace,
        }
    }

    /// Numeric flag stored in the build-menu row.
    pub fn flag(self) -> u8 {
        match self {
            Self::Before => 0,
            Self::After => 1,
            Self::Replace => 2,
        }
    }

    /// English label (`GUI_TRANSLATE("before"|"after"|"replace")`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
            Self::Replace => "replace",
        }
    }

    /// Caption icon file used by `SETBUILDMENUPOS` (60619–60638).
    pub fn icon(self) -> &'static str {
        match self {
            Self::Before => "bt_menu_prev.bmp",
            Self::After => "bt_menu_next.bmp",
            Self::Replace => "bt_menu_replace.bmp",
        }
    }

    /// Next mode when the caption is clicked (before → after → replace).
    pub fn next(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::After => Self::Replace,
            Self::Replace => Self::Before,
        }
    }
}

/// Checkbox display state used by `SETBUILDMENUENTRIES`/`SETBUILDMENUPOS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CheckState {
    /// `$GUI_UNCHECKED` / 0.
    Unchecked,
    /// `$GUI_CHECKED` / 1.
    Checked,
    /// `$GUI_INDETERMINATE` / 2.
    Indeterminate,
}

impl CheckState {
    /// Map a mode to the `CMENUPOSITION` checkbox state.
    pub fn for_mode(mode: MenuMode) -> Self {
        match mode {
            MenuMode::Before => Self::Unchecked,
            MenuMode::After => Self::Checked,
            MenuMode::Replace => Self::Indeterminate,
        }
    }
}

/// Application mode used by the build-menu helpers (`$APPMODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AppMode {
    /// Product editor.
    Product,
    /// Farm editor.
    Farm,
    /// Factory editor.
    Factory,
    /// Item editor.
    Item,
    /// Ship editor.
    Ship,
    /// Public editor.
    Public,
    /// Anything else / unknown.
    Other,
}

/// `SETBUILDMENUENTRIES`/`SETBUILDMENUPOS` are active only in Factory, Farm
/// and Public modes (60598, 60620).
pub fn build_menu_entries_enabled(app_mode: AppMode) -> bool {
    matches!(app_mode, AppMode::Farm | AppMode::Factory | AppMode::Public)
}

/// One row of the public build-menu list `LBUILDMENULIST` (columns: menu
/// name, position label, object name, menu GUID, position GUID, flag,
/// emergency position; 60327).
///
/// `menu_guid` is the host `ConstructionCategory` asset, `position_guid` the
/// building occupied/selected inside it, `mode` the insert flag and
/// `emergency_position` the 1-based fallback index.  The name columns are
/// display-only and derived from `TEXTFORID` by the GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicBuildMenuRow {
    /// Host menu GUID (column 4 / 1-based `$ARR[4]`).
    pub menu_guid: String,
    /// Selected building GUID (column 5 / `$ARR[5]`).
    pub position_guid: String,
    /// Insert mode (column 6 / `$ARR[6]`).
    pub mode: MenuMode,
    /// 1-based fallback position (column 7 / `$ARR[7]`).
    pub emergency_position: i64,
}

impl PublicBuildMenuRow {
    /// Default row used by `LOADPUBLICXML` for every `MENUSUSING` result:
    /// replace itself at position 1 (60327–60328).
    pub fn for_building(menu_guid: impl Into<String>, building_guid: impl Into<String>) -> Self {
        Self {
            menu_guid: menu_guid.into(),
            position_guid: building_guid.into(),
            mode: MenuMode::Replace,
            emergency_position: 1,
        }
    }
}

/// Build rows from `MENUSUSING(building_guid)` results (60321–60332).
pub fn build_menu_rows_from_menus(
    menus: &[String],
    building_guid: &str,
) -> Vec<PublicBuildMenuRow> {
    menus
        .iter()
        .map(|menu| PublicBuildMenuRow::for_building(menu.clone(), building_guid))
        .collect()
}

/// UI state produced by `SETBUILDMENUPOS` (60619–60638).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildMenuPositionUi {
    /// Current mode.
    pub mode: MenuMode,
    /// Caption text (`before`/`after`/`replace`).
    pub label: &'static str,
    /// Caption checkbox state.
    pub check_state: CheckState,
    /// Caption bitmap file name.
    pub icon: &'static str,
    /// `$PICMENUMODE` location (GUI-only; provided for the form).
    pub apply: bool,
}

/// `SETBUILDMENUPOS($MODE)` data result: `None` when the app mode is not
/// Factory/Farm/Public (the original returned 0 and changed nothing).
pub fn build_menu_position_ui(app_mode: AppMode, mode: MenuMode) -> Option<BuildMenuPositionUi> {
    if !build_menu_entries_enabled(app_mode) {
        return None;
    }
    Some(BuildMenuPositionUi {
        mode,
        label: mode.label(),
        check_state: CheckState::for_mode(mode),
        icon: mode.icon(),
        apply: true,
    })
}

/// `SETBUILDMENUENTRIES($MODE)` (60595–60618): set the mode of every row and
/// return the caption state; `None` when the app mode is not
/// Factory/Farm/Public.  (The original updated the label/check columns of all
/// rows; the mode flag is the same value stored in `PublicBuildMenuRow::mode`.)
pub fn apply_build_menu_mode(
    rows: &mut [PublicBuildMenuRow],
    mode: MenuMode,
    app_mode: AppMode,
) -> Option<BuildMenuPositionUi> {
    let ui = build_menu_position_ui(app_mode, mode)?;
    for row in rows {
        row.mode = mode;
    }
    Some(ui)
}

/// `ENABLEPUBLICRANGE` (60576–60594): the range control is enabled only for
/// the `Radius` scope.
pub fn range_enabled_for_scope(scope: &str) -> bool {
    scope.trim() == "Radius"
}

/// One public-range setting row from `RESETPUBLICSETTINGS` (59119–59156).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicRangeSetting {
    /// Range value (`IGUILDHOUSERANGE`, …).
    pub range: String,
    /// Scope selection (`IGUILDHOUSESCOPE`, …); `Radius` enables the range.
    pub scope: String,
    /// Overlap caption key (`Guildhouse`, `Townhall`, `HarborOffice`).
    pub overlap: String,
    /// Whether this row's controls are visible (only the Guildhouse row is
    /// shown by default; 59140–59151).
    pub visible: bool,
    /// Whether the range input is enabled (all four are enabled by reset).
    pub range_enabled: bool,
}

/// `RESETPUBLICSETTINGS` result (59119–59156).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicSettingsReset {
    /// Guildhouse range row (15 / Radius / Guildhouse / visible).
    pub guildhouse: PublicRangeSetting,
    /// Townhall range row (20 / Radius / Townhall / hidden until its button is pressed).
    pub townhall: PublicRangeSetting,
    /// HarborOffice range row (20 / Radius / HarborOffice / hidden).
    pub harbor_office: PublicRangeSetting,
    /// Dockland range row (30 / Radius / HarborOffice / hidden).
    pub dockland: PublicRangeSetting,
    /// Selected range tab (`$BTPUBGH`, `$BTPUBTH`, `$BTPUBHO`, `$BTPUBDO`):
    /// `"Guildhouse"` is highlighted after reset.
    pub selected_tab: &'static str,
}

impl Default for PublicSettingsReset {
    fn default() -> Self {
        Self::defaults()
    }
}

impl PublicSettingsReset {
    /// Defaults from 59119–59156.
    pub fn defaults() -> Self {
        let row = |range: &str, overlap: &str, visible: bool| PublicRangeSetting {
            range: range.to_string(),
            scope: "Radius".to_string(),
            overlap: overlap.to_string(),
            visible,
            range_enabled: true,
        };
        Self {
            guildhouse: row("15", "Guildhouse", true),
            townhall: row("20", "Townhall", false),
            harbor_office: row("20", "HarborOffice", false),
            dockland: row("30", "HarborOffice", false),
            selected_tab: "Guildhouse",
        }
    }

    /// `ENABLEPUBLICRANGE` applied to a row: returns whether its range input
    /// should be enabled.
    pub fn range_enabled(&self, row: &PublicRangeSetting) -> bool {
        range_enabled_for_scope(&row.scope)
    }
}

/// Data part of `UPDATEPUBLICGUI($TEMPLATE)` (59997–60208): which public
/// controls are shown for a template and their English caption keys.
/// Visibility/painting is GUI work; this profile lets the native form apply
/// the exact branch without re-implementing the template tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicUiProfile {
    /// Classified family.
    pub family: PublicFamily,
    /// `$LBLWAREHOUSE1`.
    pub label_warehouse1: &'static str,
    /// `$LBLWAREHOUSE2`.
    pub label_warehouse2: &'static str,
    /// `$LBLWAREHOUSE3`.
    pub label_warehouse3: &'static str,
    /// `$LBLFULLSATISFACTIONDISTANCE`.
    pub label_full_satisfaction: &'static str,
    /// `$LBLNOSATISFACTIONDISTANCE`.
    pub label_no_satisfaction: &'static str,
    /// `$LBLDISTANCE`.
    pub label_distance: &'static str,
    /// `$EFFLABEL`.
    pub effects_label: &'static str,
    /// `$LBLWAREHOUSE1`/`$IWAREHOUSE1` visible.
    pub show_warehouse1: bool,
    /// `$LBLWAREHOUSE2`/`$IWAREHOUSE2` visible.
    pub show_warehouse2: bool,
    /// `$IWAREHOUSE2` enabled (`HarborDepot`/`DocklandStorageModule` disable it).
    pub warehouse2_enabled: bool,
    /// `$LBLWAREHOUSE3`/`$IWAREHOUSE3` visible (current tier / overlap).
    pub show_warehouse3: bool,
    /// `$CWAREHOUSE3` visible (guildhouse overlap checkbox).
    pub show_warehouse3_checkbox: bool,
    /// `$LBLWAREHOUSEUPGRADE`/`$IWAREHOUSEUPGRADE` visible.
    pub show_warehouse_upgrade: bool,
    /// `$IWAREHOUSENEXT` visible.
    pub show_warehouse_next: bool,
    /// `$IPICKINGASSETLOAD` visible.
    pub show_picking_asset_load: bool,
    /// `$LBLPICKINGASSET`/`$IPICKINGASSET` visible.
    pub show_picking_asset: bool,
    /// `$PCULTURE` visible.
    pub show_culture: bool,
    /// `$EFFLABEL` visible.
    pub show_effects_label: bool,
    /// `$IFULLSATISFACTIONDISTANCE` visible.
    pub show_full_satisfaction: bool,
    /// `$LBLFULLSATISFACTIONDISTANCE` visible.
    pub show_full_satisfaction_label: bool,
    /// `$INOSATISFACTIONDISTANCE` visible.
    pub show_no_satisfaction: bool,
    /// `$LBLNOSATISFACTIONDISTANCE` visible.
    pub show_no_satisfaction_label: bool,
    /// `$LBLDISTANCE` visible.
    pub show_distance_label: bool,
    /// Resolver radio group visible (`$LBLRESOLVER`, `$CPOLICE`, `$CHOSPITAL`,
    /// `$CFIRE`, `$CPOLAR`).
    pub show_resolver: bool,
    /// Service value/distance buttons visible (`$LBLSERVICE1..5`, …).
    pub show_service_slots: bool,
    /// `$LBLOUTPUTPOWER*`/`$BTOUTPUTPOWER` visible.
    pub show_output_power: bool,
    /// `$BTINPUT1` visible.
    pub show_input1: bool,
    /// `$BTSTORAGE1` visible.
    pub show_storage1: bool,
    /// `$BTOUTPUT` visible.
    pub show_output: bool,
    /// `SHOWASSEMBLY()` (shipyard grid) is shown.
    pub show_assembly: bool,
    /// `FARMHIDEEFFECTSLIST()` (ResearchCenter hides the effect list).
    pub hide_effect_list: bool,
}

impl PublicUiProfile {
    fn base(family: PublicFamily) -> Self {
        Self {
            family,
            label_warehouse1: "",
            label_warehouse2: "",
            label_warehouse3: "",
            label_full_satisfaction: "Module build radius",
            label_no_satisfaction: "Connecting elements",
            label_distance: "Service distance",
            effects_label: "",
            show_warehouse1: false,
            show_warehouse2: false,
            warehouse2_enabled: true,
            show_warehouse3: false,
            show_warehouse3_checkbox: false,
            show_warehouse_upgrade: false,
            show_warehouse_next: false,
            show_picking_asset_load: false,
            show_picking_asset: false,
            show_culture: false,
            show_effects_label: false,
            show_full_satisfaction: false,
            show_full_satisfaction_label: false,
            show_no_satisfaction: false,
            show_no_satisfaction_label: false,
            show_distance_label: false,
            show_resolver: false,
            show_service_slots: false,
            show_output_power: false,
            show_input1: false,
            show_storage1: false,
            show_output: false,
            show_assembly: false,
            hide_effect_list: false,
        }
    }

    fn warehouse_common(&mut self) {
        self.show_warehouse1 = true;
        self.show_warehouse2 = true;
        self.show_warehouse3 = true;
        self.show_warehouse_next = true;
        self.show_picking_asset_load = true;
        self.show_warehouse_upgrade = true;
        self.show_picking_asset = true;
        self.show_culture = true;
        self.show_effects_label = true;
        self.effects_label = "Warehouse";
        self.label_warehouse3 = "";
    }

    /// Compute the profile exactly as `UPDATEPUBLICGUI` branches (59997–60208).
    pub fn for_template(template: &str) -> Self {
        let family = PublicFamily::of(template);
        let mut profile = Self::base(family);
        if template.contains("ResearchCenter") {
            profile.hide_effect_list = true;
            return profile;
        }
        if template.contains("Shipyard") {
            profile.show_assembly = true;
            return profile;
        }
        if family == PublicFamily::LandingPier {
            profile.warehouse_common();
            profile.label_warehouse1 = "Loading speed";
            profile.label_warehouse2 = "Piers";
            if template.contains("HarborDepot") {
                profile.warehouse2_enabled = false;
            }
            return profile;
        }
        match family {
            PublicFamily::Warehouse => {
                profile.warehouse_common();
                profile.label_warehouse1 = "Storage bonus";
                profile.label_warehouse2 = "Processing queue";
                if template.contains("HarborDepot") || template.contains("DocklandStorageModule") {
                    profile.warehouse2_enabled = false;
                }
            }
            PublicFamily::Culture => {
                profile.show_culture = true;
                profile.show_effects_label = true;
                profile.effects_label = "Modules";
                profile.label_full_satisfaction = "Module build radius";
                profile.label_no_satisfaction = "Connecting elements";
                profile.show_no_satisfaction = true;
                profile.show_full_satisfaction = true;
                profile.show_no_satisfaction_label = true;
                profile.show_full_satisfaction_label = true;
            }
            PublicFamily::CityInstitution => {
                profile.show_effects_label = true;
                profile.effects_label = "Effect";
                profile.show_resolver = true;
                profile.show_service_slots = true;
            }
            PublicFamily::PublicService | PublicFamily::Market => {
                profile.show_output = true;
                profile.show_effects_label = true;
                profile.effects_label = "Effect";
                profile.label_full_satisfaction = "Full satisfaction range";
                profile.label_no_satisfaction = "Satisfaction range";
                profile.show_no_satisfaction = true;
                profile.show_full_satisfaction = true;
                profile.show_no_satisfaction_label = true;
                profile.show_full_satisfaction_label = true;
                profile.show_distance_label = true;
            }
            PublicFamily::Powerplant => {
                profile.show_effects_label = true;
                profile.effects_label = "Inputs";
                profile.label_full_satisfaction = "Full satisfaction range";
                profile.label_no_satisfaction = "Satisfaction range";
                profile.show_no_satisfaction = true;
                profile.show_full_satisfaction = true;
                profile.show_no_satisfaction_label = true;
                profile.show_full_satisfaction_label = true;
                profile.show_output_power = true;
                profile.show_distance_label = true;
                profile.show_input1 = true;
                profile.show_storage1 = true;
                profile.show_output = true;
            }
            PublicFamily::GuildhouseLike => {
                profile.label_distance = "Properties";
                profile.show_culture = true;
                profile.show_distance_label = true;
                profile.label_full_satisfaction = "Item effect range";
                profile.show_full_satisfaction_label = true;
                profile.show_full_satisfaction = true;
                profile.label_no_satisfaction = "Socket count (max. 4)";
                profile.show_no_satisfaction_label = true;
                profile.show_no_satisfaction = true;
                profile.label_warehouse3 = "Allow overlapping";
                profile.show_warehouse3 = true;
                profile.show_warehouse3_checkbox = true;
            }
            PublicFamily::HeaterArctic => {
                profile.show_effects_label = true;
                profile.effects_label = "Inputs";
                profile.label_full_satisfaction = "Heat range";
                profile.show_full_satisfaction = true;
                profile.show_full_satisfaction_label = true;
                profile.show_distance_label = true;
                profile.show_input1 = true;
                profile.show_storage1 = true;
                profile.show_output = true;
            }
            PublicFamily::Shipyard => {
                profile.show_assembly = true;
            }
            PublicFamily::LandingPier => {
                // Handled by the early return above.
            }
            PublicFamily::Other => {}
        }
        profile
    }
}

/// Default `PublicModel` for a new object (`ZEROPUBLIC`, 59959–59996) plus the
/// GUI defaults from `RESETPUBLICSETTINGS`?  No range rows are stored in the
/// asset; `ZEROPUBLIC` sets full/no distances to 50/100 and clears everything
/// else.
pub fn zero_public(template: &str, guid: &str) -> PublicModel {
    let region = if template.contains("Arctic") {
        RegionFlags {
            arctic: true,
            ..Default::default()
        }
    } else {
        RegionFlags {
            moderate: true,
            ..Default::default()
        }
    };
    PublicModel {
        guid: guid.to_string(),
        template: template.to_string(),
        region,
        terrain: Some(TerrainType::Terrain),
        add_decal: false,
        full_satisfaction_distance: Some("50".to_string()),
        no_satisfaction_distance: Some("100".to_string()),
        culture_kind: CultureKind::Zoo,
        ..PublicModel::default()
    }
}

/// Full typed public building editor model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PublicModel {
    /// Assembly GUID.
    pub guid: String,
    /// Template name.
    pub template: String,
    /// `Standard`.
    pub standard: StandardFields,
    /// Region checkboxes (from `Building/AssociatedRegions`).
    pub region: RegionFlags,
    /// Build-menu rows (`LBUILDMENULIST`).
    pub build_menu: Vec<PublicBuildMenuRow>,
    /// `Building/TerrainType`; `None` when absent (kept absent on unchanged
    /// saves; `Some(Terrain)` is the legacy combo index 0 target).
    pub terrain: Option<TerrainType>,
    /// `$CADDDECAL` checkbox.
    pub add_decal: bool,
    /// `Cost/InfluenceCostType`.
    pub influence_cost_type: Option<String>,
    /// `Cost/InfluenceCostPoints`.
    pub influence_cost_points: Option<String>,
    /// `Cost/Costs/Item` raw entries (up to 6 in the GUI; preserves extras).
    pub costs: Vec<CostItem>,
    /// `Maintenance/Maintenances/Item` raw entries (2 controls).
    pub maintenances: Vec<MaintenanceItem>,
    /// Warehouse `Warehouse/WarehouseStorage/StorageMax` (`$IWAREHOUSE1`).
    pub storage_max: Option<String>,
    /// Warehouse `LogisticNode/QueueConfiguration/ProcessingQueueParallelCount`
    /// (`$IWAREHOUSE2`).
    pub processing_queue_parallel: Option<String>,
    /// Pier `LoadingPier/LoadingSpeed` (`$IWAREHOUSE1` on piers).
    pub loading_speed: Option<String>,
    /// Pier `LoadingPier/NumOfPiers` (`$IWAREHOUSE2` on piers).
    pub num_of_piers: Option<String>,
    /// `Upgradable/CurrentTier` (`$IWAREHOUSE3` / guildhouse overlap row).
    pub current_tier: Option<String>,
    /// `Building/PickingAsset`.
    pub picking_asset: Option<String>,
    /// `Upgradable/NextGUID`.
    pub upgrade_guid: Option<String>,
    /// Effective `$IFULLSATISFACTIONDISTANCE` (loaded from the family-specific
    /// element; see module docs).
    pub full_satisfaction_distance: Option<String>,
    /// Effective `$INOSATISFACTIONDISTANCE`.
    pub no_satisfaction_distance: Option<String>,
    /// `FactoryBase/FactoryInputs/Item/Product` (`$IOUTPUTGUID` for
    /// Powerplant/Heater).
    pub factory_input_product: Option<String>,
    /// `FactoryBase/FactoryInputs/Item/Amount`.
    pub factory_input_amount: Option<String>,
    /// `FactoryBase/FactoryInputs/Item/StorageAmount`.
    pub factory_input_storage: Option<String>,
    /// `PublicService/PublicServiceOutputs/Item/Product`
    /// (`$IOUTPUTPOWERGUID` on Powerplant, `$IOUTPUTGUID` on
    /// PublicService/Market).
    pub public_service_output_product: Option<String>,
    /// `Powerplant/IndustrializationDistance` raw value.
    pub industrialization_distance: Option<String>,
    /// `Powerplant/ElectricityDistance` raw value.
    pub electricity_distance: Option<String>,
    /// `HeatProvider/HeatRange` raw value (Heater_Arctic).
    pub heat_range: Option<String>,
    /// `IncidentResolver/ResolverUnitCount` (effective default `1`).
    pub resolver_unit_count: Option<String>,
    /// `IncidentResolver/ResolverUnit` raw GUID.
    pub resolver_unit: Option<String>,
    /// Resolver radio-button kind.
    pub resolver_kind: ResolverKind,
    /// `IncidentInfluencer/Influence` values in `SERVICE_TAGS` order:
    /// `[Illness, Fire, Riot, Explosion, ArcticIllness]`.
    pub services: [ServiceInfluence; 5],
    /// `IncidentResolver/ResolvableIncidents` raw value.
    pub resolvable_incidents: Option<String>,
    /// `CultureBuilding` module kind (picture selection only).
    pub culture_kind: CultureKind,
    /// `ItemContainer/SocketScopeRadiusOverlapCategory == "none"` (the
    /// guildhouse "Allow overlapping" checkbox; 60509–60515).
    pub overlap_none: bool,
    /// `Shipyard/AssemblyOptions` when the asset is a shipyard.
    pub shipyard: Option<ShipyardState>,
    /// `Industrializable/MandatoryIndustrialization`; `None` when absent.
    pub mandatory_industrialization: Option<bool>,
    /// Model asset GUID (`$IMODELGUID`); falls back to the building GUID for
    /// new objects like 60554–60558.
    pub model_guid: Option<String>,
    /// `Object/Variations/Item[1]/Filename`.
    pub model_filename: Option<String>,
    /// Target effect-list GUIDs supplied by `GETEFFECTLISTS` (read-only; the
    /// public save does not write `ItemEffectTargetPool`).
    pub effect_lists: Vec<String>,
}

impl PublicModel {
    /// Classify this model's template (see [`PublicFamily::of`]).
    pub fn family(&self) -> PublicFamily {
        PublicFamily::of(&self.template)
    }
}

/// Options for [`PublicEditor::save`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicSaveOptions {
    /// Cursor position stored in the build-menu `$MENUSTRING` (the legacy code
    /// used `$LASTBUTTONPRESSED + $G_MENUBUTTONSTART`; default 1).
    pub cursor_position: i64,
    /// `$G_BASEGUIDLOWEST` used to decide whether a host menu is a mod menu
    /// (no effect for public saves because `$CHAINGUID` is empty).
    pub base_guid_lowest: u32,
    /// Resolved `Object/Variations/Item[1]/Filename` for a changed
    /// `model_guid` (`XGETMODELSTRING`, 60757–60765).
    pub model_filename_for_guid: Option<String>,
}

impl Default for PublicSaveOptions {
    fn default() -> Self {
        Self {
            cursor_position: 1,
            base_guid_lowest: BASE_GUID_LOWEST,
            model_filename_for_guid: None,
        }
    }
}

/// Result of the public build-menu renderer (compatible with
/// `crate::buildmenu::output_build_menu` for the public save's inputs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PublicBuildMenuOutput {
    /// `<ModOp>` lines written into the ModOps document.
    pub xml: String,
    /// `$MENUSTRING` saved in modtool.data.
    pub menu_string: String,
    /// Number of rows that emitted at least one ModOp.
    pub rows_written: usize,
}

fn menu_insert_path(position_id: &str, emergency_position: i64) -> String {
    let emergency = if emergency_position <= 0 {
        1
    } else {
        emergency_position
    };
    format!(
        "/Values/ConstructionCategory/BuildingList/Item[Building='{position_id}' or (position()={emergency} and (not(../Item[Building='{position_id}']))))]"
    )
}

/// `OUTPUTBUILDMENU($OUTFILE, $GUID, "")` (54533–54612) as the public save
/// calls it.  `chain_guid` is always empty for `SAVEPUBLIC`, so the object GUID
/// is always inserted.  Fixed defect of the legacy function: it overwrote
/// `$GUID` with the chain GUID for later rows; not applicable here.
pub fn render_public_build_menu(
    rows: &[PublicBuildMenuRow],
    object_guid: &str,
    cursor_position: i64,
) -> PublicBuildMenuOutput {
    let mut output = PublicBuildMenuOutput::default();
    for row in rows {
        let menu_id = row.menu_guid.trim();
        let position_id = row.position_guid.trim();
        if menu_id.is_empty() || position_id.is_empty() {
            continue;
        }
        let emergency = if row.emergency_position <= 0 {
            1
        } else {
            row.emergency_position
        };
        let path = menu_insert_path(position_id, emergency);
        match row.mode {
            MenuMode::Before => {
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addPrevSibling\" GUID='{menu_id}' Path=\"{path}\">\n<!-- Build Menu -->\n<Item>\n<Building>{object_guid}</Building>\n</Item>\n</ModOp>\n"
                ));
                output
                    .menu_string
                    .push_str(&format!("prev;{menu_id};{position_id};{cursor_position};"));
                output.rows_written += 1;
            }
            MenuMode::After => {
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addNextSibling\" GUID='{menu_id}' Path=\"{path}\">\n<Item>\n<Building>{object_guid}</Building>\n</Item>\n</ModOp>\n"
                ));
                output
                    .menu_string
                    .push_str(&format!("next;{menu_id};{position_id};{cursor_position};"));
                output.rows_written += 1;
            }
            MenuMode::Replace => {
                if position_id == object_guid {
                    continue;
                }
                output.xml.push('\n');
                output.xml.push_str(
                    "<!-- replace building: first add object BEFORE building (if building does not exist, place it at the selected position) then add/remove target guid -->\n",
                );
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addPrevSibling\" GUID='{menu_id}' Path=\"{path}\">\n<Item>\n<Building>{object_guid}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"addPrevSibling\" GUID='{menu_id}' Path=\"/Values/ConstructionCategory/BuildingList/Item[1]\">\n<Item>\n<Building>{position_id}</Building>\n</Item>\n</ModOp>\n"
                ));
                output.xml.push_str(&format!(
                    "<ModOp Type=\"remove\" GUID='{menu_id}' Path=\"/Values/ConstructionCategory/BuildingList/Item[Building='{position_id}']\" />\n\n"
                ));
                output.menu_string.push_str(&format!(
                    "replace;{menu_id};{position_id};{cursor_position};"
                ));
                output.rows_written += 1;
            }
        }
    }
    if output.menu_string.ends_with(';') {
        output.menu_string.pop();
    }
    output
}

/// Result of saving a public building.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PublicSaveReport {
    /// Whether the model differed from the baseline / an asset was rendered.
    pub changed: bool,
    /// Rendered build-menu ModOps (`OUTPUTBUILDMENU`).
    pub build_menu_xml: String,
    /// `$MENUSTRING` stored in modtool.data.
    pub menu_string: String,
    /// Companion ModOps (`WorkforceConnector`, `EffectForward` fixes).
    pub companion_modops: Vec<ModOpRequest>,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Public editor wrapper with frozen baseline.
#[derive(Debug, Clone)]
pub struct PublicEditor {
    /// Mutable editor state.
    pub model: PublicModel,
    /// Loaded baseline.
    pub baseline: PublicModel,
    /// Whether this is a new object.
    pub is_new: bool,
}

impl PublicEditor {
    /// Start a new public-building editor (`ZEROPUBLIC`, 59959–59996).
    pub fn new(template: &str, guid: &str) -> Self {
        Self {
            model: zero_public(template, guid),
            baseline: PublicModel::default(),
            is_new: true,
        }
    }

    /// Load a public building by GUID without cache lookups: no build-menu
    /// rows, no model GUID resolution, no effect lists.
    pub fn load(doc: &Document, guid: &str) -> EditorResult<Self> {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        Self::load_node(doc, asset)
    }

    /// Load a public building from an already-located `<Asset>` node.
    pub fn load_node(doc: &Document, asset: NodeId) -> EditorResult<Self> {
        Self::load_impl_node(doc, asset, None)
    }

    /// Load a public building with cache-driven lookups:
    ///
    /// * `menus_using` — `MENUSUSING(guid)` (host menu GUIDs containing the
    ///   building);
    /// * `model_guid` — `GETMODELID(filename)` for
    ///   `Object/Variations/Item[1]/Filename`; when no filename exists the
    ///   legacy fallback is the building's own GUID (60554–60558);
    /// * `effect_lists` — `GETEFFECTLISTS(guid)` (read-only target list).
    pub fn load_with_lookup<M, N, E>(
        doc: &Document,
        guid: &str,
        menus_using: M,
        model_guid: N,
        effect_lists: E,
    ) -> EditorResult<Self>
    where
        M: FnOnce(&str) -> Vec<String>,
        N: FnOnce(&str) -> Option<String>,
        E: FnOnce(&str) -> Vec<String>,
    {
        let asset = find_asset_node(doc, guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(guid.to_string()))?;
        let menus = menus_using(guid);
        let mut editor = Self::load_impl_node(doc, asset, Some(&menus))?;
        if let Some(filename) = editor.model.model_filename.clone() {
            // 60547–60558: GETMODELID(filename) or fallback to the building's
            // own GUID when the model lookup yields nothing.
            editor.model.model_guid = model_guid(&filename).or_else(|| Some(guid.to_string()));
        } else {
            editor.model.model_guid = Some(guid.to_string());
        }
        editor.model.effect_lists = effect_lists(guid);
        editor.baseline = editor.model.clone();
        Ok(editor)
    }

    fn load_impl_node(
        doc: &Document,
        asset: NodeId,
        menus: Option<&[String]>,
    ) -> EditorResult<Self> {
        let guid = asset_guid(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue("asset has no Values/Standard/GUID".to_string())
        })?;
        let template = asset_template(doc, asset)
            .ok_or_else(|| EditorObjectError::MissingTemplate(guid.clone()))?;
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {guid} has no <Values>"))
        })?;
        let family = PublicFamily::of(&template);

        // Region / terrain / decal.
        let associated = path_value(doc, values, &["Building", "AssociatedRegions"]);
        let region = object_region(&template, associated.as_deref());
        let terrain = path_value(doc, values, &["Building", "TerrainType"])
            .map(|raw| TerrainType::from_xml(&raw));
        let add_decal = terrain.map(|t| t.is_water()).unwrap_or(false);

        let mut model = PublicModel {
            guid: guid.to_string(),
            template: template.clone(),
            standard: StandardFields::from_values(doc, values),
            region,
            build_menu: menus
                .map(|menus| build_menu_rows_from_menus(menus, &guid))
                .unwrap_or_default(),
            terrain,
            add_decal,
            influence_cost_type: path_value(doc, values, &["Cost", "InfluenceCostType"]),
            influence_cost_points: path_value(doc, values, &["Cost", "InfluenceCostPoints"]),
            costs: read_item_list(doc, values, &["Cost", "Costs"], |doc, item| {
                let ingredient = leaf_value(doc, item, "Ingredient");
                let amount = leaf_value(doc, item, "Amount");
                let has_extra = doc
                    .children(item)
                    .any(|child| doc.node_kind(child) == Some(NodeKind::Element));
                if ingredient.is_none() && amount.is_none() && !has_extra {
                    None
                } else {
                    Some(CostItem { ingredient, amount })
                }
            }),
            maintenances: read_item_list(
                doc,
                values,
                &["Maintenance", "Maintenances"],
                |doc, item| {
                    let product = leaf_value(doc, item, "Product");
                    let amount = leaf_value(doc, item, "Amount");
                    let inactive_amount = leaf_value(doc, item, "InactiveAmount");
                    if product.is_none() && amount.is_none() && inactive_amount.is_none() {
                        None
                    } else {
                        Some(MaintenanceItem {
                            product,
                            amount,
                            inactive_amount,
                        })
                    }
                },
            ),
            // ZEROPUBLIC sets 50/100; each family branch replaces what it
            // loads (59988–59989 and 60305–60571).
            full_satisfaction_distance: Some("50".to_string()),
            no_satisfaction_distance: Some("100".to_string()),
            ..PublicModel::default()
        };

        // ---- Family-specific loading -------------------------------------
        match family {
            PublicFamily::LandingPier => {
                model.loading_speed = path_value(doc, values, &["LoadingPier", "LoadingSpeed"]);
                model.num_of_piers = path_value(doc, values, &["LoadingPier", "NumOfPiers"]);
            }
            PublicFamily::Warehouse => {
                model.storage_max = path_value(
                    doc,
                    values,
                    &["Warehouse", "WarehouseStorage", "StorageMax"],
                );
                model.processing_queue_parallel = path_value(
                    doc,
                    values,
                    &[
                        "LogisticNode",
                        "QueueConfiguration",
                        "ProcessingQueueParallelCount",
                    ],
                );
            }
            _ => {}
        }
        if family.is_warehouse_family() {
            model.picking_asset = path_value(doc, values, &["Building", "PickingAsset"])
                .filter(|value| autoit_int(value) != 0);
            model.upgrade_guid = path_value(doc, values, &["Upgradable", "NextGUID"])
                .filter(|value| autoit_int(value) != 0);
            model.current_tier = path_value(doc, values, &["Upgradable", "CurrentTier"])
                .filter(|value| autoit_int(value) != 0);
        }
        match family {
            PublicFamily::Culture => {
                // Defaults "0" for both (60401–60410).
                model.full_satisfaction_distance = Some(
                    path_value(doc, values, &["ModuleOwner", "ModuleBuildRadius"])
                        .unwrap_or_else(|| "0".to_string()),
                );
                model.no_satisfaction_distance = Some(
                    path_value(
                        doc,
                        values,
                        &["ModuleOwner", "ModuleLimits", "Connector", "Limit"],
                    )
                    .unwrap_or_else(|| "0".to_string()),
                );
                let module_guid = read_item_list(
                    doc,
                    values,
                    &["ModuleOwner", "ConstructionOptions"],
                    |doc, item| leaf_value(doc, item, "ModuleGUID"),
                );
                model.culture_kind =
                    CultureKind::from_module_guid(module_guid.first().map(|s| s.as_str()));
            }
            PublicFamily::Powerplant => {
                model.factory_input_product = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "Product"),
                )
                .into_iter()
                .next();
                model.factory_input_amount = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "Amount"),
                )
                .into_iter()
                .next();
                model.factory_input_storage = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "StorageAmount"),
                )
                .into_iter()
                .next();
                model.public_service_output_product = read_item_list(
                    doc,
                    values,
                    &["PublicService", "PublicServiceOutputs"],
                    |doc, item| leaf_value(doc, item, "Product"),
                )
                .into_iter()
                .next();
                model.industrialization_distance =
                    path_value(doc, values, &["Powerplant", "IndustrializationDistance"]);
                model.electricity_distance =
                    path_value(doc, values, &["Powerplant", "ElectricityDistance"]);
                // Fixed defect: legacy never loaded the powerplant distances, so
                // any save reset `IndustrializationDistance` to the default 100.
                if model.industrialization_distance.is_some() {
                    model.no_satisfaction_distance = model.industrialization_distance.clone();
                }
            }
            PublicFamily::HeaterArctic => {
                model.factory_input_product = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "Product"),
                )
                .into_iter()
                .next();
                model.factory_input_amount = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "Amount"),
                )
                .into_iter()
                .next();
                model.factory_input_storage = read_item_list(
                    doc,
                    values,
                    &["FactoryBase", "FactoryInputs"],
                    |doc, item| leaf_value(doc, item, "StorageAmount"),
                )
                .into_iter()
                .next();
                model.heat_range = path_value(doc, values, &["HeatProvider", "HeatRange"]);
                if let Some(range) = &model.heat_range {
                    model.full_satisfaction_distance = Some(range.clone());
                }
            }
            PublicFamily::CityInstitution => {
                let raw_count = path_value(doc, values, &["IncidentResolver", "ResolverUnitCount"]);
                model.resolver_unit_count = Some(
                    raw_count
                        .filter(|value| autoit_int(value) != 0)
                        .unwrap_or_else(|| "1".to_string()),
                );
                model.resolver_unit =
                    path_value(doc, values, &["IncidentResolver", "ResolverUnit"]);
                model.resolver_kind = ResolverKind::from_unit(model.resolver_unit.as_deref());
                model.resolvable_incidents =
                    path_value(doc, values, &["IncidentResolver", "ResolvableIncidents"]);
                for (index, tag) in SERVICE_TAGS.iter().enumerate() {
                    if let Some(node) =
                        walk_path(doc, values, &["IncidentInfluencer", "Influence", tag])
                    {
                        model.services[index] = ServiceInfluence {
                            value: leaf_value(doc, node, "Influence"),
                            distance: leaf_value(doc, node, "Distance"),
                        };
                    }
                }
            }
            PublicFamily::PublicService | PublicFamily::Market => {
                model.public_service_output_product = read_item_list(
                    doc,
                    values,
                    &["PublicService", "PublicServiceOutputs"],
                    |doc, item| leaf_value(doc, item, "Product"),
                )
                .into_iter()
                .next();
            }
            PublicFamily::GuildhouseLike => {
                model.full_satisfaction_distance = Some(
                    path_value(doc, values, &["ItemContainer", "SocketScopeRadius"])
                        .unwrap_or_else(|| "20".to_string()),
                );
                model.no_satisfaction_distance = Some(
                    path_value(doc, values, &["ItemContainer", "SocketCount"])
                        .unwrap_or_else(|| "3".to_string()),
                );
                model.overlap_none = path_value(
                    doc,
                    values,
                    &["ItemContainer", "SocketScopeRadiusOverlapCategory"],
                )
                .map(|value| value == "none")
                .unwrap_or(false);
            }
            _ => {}
        }
        // General PublicService distance override (60560–60567) applies after
        // the family branch in the original.
        if let Some(full) = path_value(doc, values, &["PublicService", "FullSatisfactionDistance"])
        {
            model.full_satisfaction_distance = Some(full);
        }
        if let Some(no) = path_value(doc, values, &["PublicService", "NoSatisfactionDistance"]) {
            model.no_satisfaction_distance = Some(no);
        }
        // Powerplant: PublicService/NoSatisfactionDistance takes precedence
        // over the powerplant fallback when present.
        if family == PublicFamily::Powerplant {
            if path_value(doc, values, &["PublicService", "NoSatisfactionDistance"]).is_some() {
                // already applied above
            } else if let Some(raw) = &model.industrialization_distance {
                model.no_satisfaction_distance = Some(raw.clone());
            }
        }
        // Shipyard assembly list.
        if family == PublicFamily::Shipyard {
            model.shipyard = ShipyardState::from_asset(doc, asset);
            model.mandatory_industrialization = path_value(
                doc,
                values,
                &["Industrializable", "MandatoryIndustrialization"],
            )
            .map(|value| autoit_int(&value) != 0);
        }
        model.model_filename =
            path_value(doc, values, &["Object", "Variations", "Item", "Filename"]);
        Ok(Self {
            baseline: model.clone(),
            model,
            is_new: false,
        })
    }

    /// Whether saving would change anything.
    pub fn is_dirty(&self) -> bool {
        self.model != self.baseline
    }

    /// Save to the asset identified by `model.guid`.
    pub fn save(
        &mut self,
        doc: &mut Document,
        options: &PublicSaveOptions,
    ) -> EditorResult<PublicSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new public building has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let asset = find_asset_node(doc, &self.model.guid)
            .ok_or_else(|| EditorObjectError::AssetNotFound(self.model.guid.clone()))?;
        self.save_node(doc, asset, options)
    }

    /// Save to a specific `<Asset>` node.
    pub fn save_node(
        &mut self,
        doc: &mut Document,
        asset: NodeId,
        options: &PublicSaveOptions,
    ) -> EditorResult<PublicSaveReport> {
        if self.is_new {
            return Err(EditorObjectError::InvalidValue(
                "new public building has no asset in the target document; use render_new_asset() and insert it"
                    .to_string(),
            ));
        }
        let values = values_of(doc, asset).ok_or_else(|| {
            EditorObjectError::InvalidValue(format!("asset {} has no <Values>", self.model.guid))
        })?;
        let dirty = self.model != self.baseline;
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_public(
            doc,
            asset,
            values,
            &snapshot,
            &self.baseline,
            options,
            &mut working,
            dirty,
        )?;
        report.changed = dirty;
        self.model = working;
        self.baseline = self.model.clone();
        Ok(report)
    }

    /// Build a standalone `<Asset>` document for a new public building.
    pub fn render_new_asset(&mut self, options: &PublicSaveOptions) -> EditorResult<Document> {
        if self.model.guid.trim().is_empty() {
            return Err(EditorObjectError::MissingGuid("public building"));
        }
        if self.model.template.trim().is_empty() {
            return Err(EditorObjectError::InvalidValue(
                "public template is required".to_string(),
            ));
        }
        let mut shell_standard = self.model.standard.clone();
        if let Some(name) = &self.model.standard.name {
            shell_standard.icon_filename = Some(mod_icon_filename(name));
        }
        let mut doc = asset_shell(&self.model.guid, &self.model.template, &shell_standard)?;
        let asset = doc
            .root_element()
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let values = values_of(&doc, asset)
            .ok_or_else(|| EditorObjectError::InvalidValue("empty asset shell".to_string()))?;
        let mut baseline = self.baseline.clone();
        baseline.guid = self.model.guid.clone();
        baseline.template = self.model.template.clone();
        baseline.standard = self.model.standard.clone();
        let snapshot = self.model.clone();
        let mut working = self.model.clone();
        let mut report = apply_public(
            &mut doc,
            asset,
            values,
            &snapshot,
            &baseline,
            options,
            &mut working,
            true,
        )?;
        report.changed = true;
        self.model = working;
        Ok(doc)
    }
}

/// `compute_resolvable_incidents` — the `$INCIDENTS` string built by
/// `SAVEPUBLIC` (60917–60927): service tags with both value and distance,
/// in `SERVICE_TAGS` order, **excluding** `Explosion` (index 3).
pub fn resolvable_incidents(services: &[ServiceInfluence; 5]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for (index, tag) in SERVICE_TAGS.iter().enumerate() {
        if index == 3 {
            continue;
        }
        if services[index].is_pair() {
            parts.push(tag);
        }
    }
    parts.join(";")
}

/// Resolver identity block written by `SAVEPUBLIC` for the selected radio
/// button (60934–60964).  `Arctic` (the legacy `Else` branch) has no
/// `DuringIncidentHeadline` and no `ActionButtonText`.
fn resolver_identity(kind: ResolverKind) -> Option<ResolverIdentity> {
    Some(match kind {
        ResolverKind::Hospital => ResolverIdentity {
            resolver_unit: "100583",
            special_unit: "100584",
            during_construction_text: Some("15224"),
            during_incident_headline: Some("3781"),
            action_button_text: Some("3690"),
            during_incident_headline_icon: "501922",
        },
        ResolverKind::Fire => ResolverIdentity {
            resolver_unit: "100579",
            special_unit: "100580",
            during_construction_text: Some("17463"),
            during_incident_headline: Some("3779"),
            action_button_text: Some("3690"),
            during_incident_headline_icon: "500323",
        },
        ResolverKind::Police => ResolverIdentity {
            resolver_unit: "100581",
            special_unit: "100582",
            during_construction_text: Some("17464"),
            during_incident_headline: Some("3780"),
            action_button_text: Some("3690"),
            during_incident_headline_icon: "500322",
        },
        ResolverKind::Arctic => ResolverIdentity {
            resolver_unit: "114895",
            special_unit: "114896",
            during_construction_text: Some("116231"),
            during_incident_headline: None,
            action_button_text: None,
            during_incident_headline_icon: "116232",
        },
        ResolverKind::None | ResolverKind::Other => return None,
    })
}

struct ResolverIdentity {
    resolver_unit: &'static str,
    special_unit: &'static str,
    during_construction_text: Option<&'static str>,
    during_incident_headline: Option<&'static str>,
    action_button_text: Option<&'static str>,
    during_incident_headline_icon: &'static str,
}

fn set_or_remove_child(
    doc: &mut Document,
    parent: NodeId,
    field: &str,
    value: Option<&str>,
) -> EditorResult<bool> {
    match value {
        Some(value) => {
            if let Some(existing) = doc.child(parent, field) {
                if doc.text_content(existing).as_deref() != Some(value) {
                    doc.set_text_content(existing, value)?;
                    return Ok(true);
                }
                Ok(false)
            } else {
                append_leaf(doc, parent, field, value)?;
                Ok(true)
            }
        }
        None => {
            let targets: Vec<NodeId> = doc.children_named(parent, field).collect();
            let changed = !targets.is_empty();
            for node in targets {
                doc.remove(node)?;
            }
            Ok(changed)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_public(
    doc: &mut Document,
    asset: NodeId,
    values: NodeId,
    model: &PublicModel,
    baseline: &PublicModel,
    options: &PublicSaveOptions,
    model_out: &mut PublicModel,
    dirty: bool,
) -> EditorResult<PublicSaveReport> {
    let mut report = PublicSaveReport::default();
    let mut changed = false;
    let family = PublicFamily::of(&model.template);

    // Template / GUID / Standard.
    if normalize_opt(&Some(model.template.clone()))
        != normalize_opt(&Some(baseline.template.clone()))
    {
        if let Some(existing) = doc.child(asset, "Template") {
            doc.set_text_content(existing, &model.template)?;
        } else {
            let node = doc.new_element("Template")?;
            doc.set_text_content(node, &model.template)?;
            doc.prepend_child(asset, node)?;
        }
        changed = true;
    }
    if normalize_opt(&Some(model.guid.clone())) != normalize_opt(&Some(baseline.guid.clone())) {
        changed |= patch_text(
            doc,
            values,
            &["Standard"],
            "GUID",
            &Some(model.guid.clone()),
            &Some(baseline.guid.clone()),
        )?;
    }
    // Legacy public save writes `$ONAME` verbatim (60750).
    changed |= patch_standard(doc, values, &model.standard, &baseline.standard, false)?;

    // ---- Model variation filename ----------------------------------------
    {
        let mut desired = model.model_filename.clone();
        if model.model_guid != baseline.model_guid && desired == baseline.model_filename {
            if let Some(resolved) = &options.model_filename_for_guid {
                desired = Some(resolved.clone());
                model_out.model_filename = Some(resolved.clone());
            } else if model.model_guid.is_some() {
                report.warnings.push(
                    "model GUID changed but no resolved model filename was supplied; the variation filename was not written"
                        .to_string(),
                );
            }
        }
        if normalize_opt(&desired) != normalize_opt(&baseline.model_filename) {
            changed |= patch_text(
                doc,
                values,
                &["Object", "Variations", "Item"],
                "Filename",
                &desired,
                &baseline.model_filename,
            )?;
        }
    }

    // ---- Region -----------------------------------------------------------
    if model.region != baseline.region {
        let text = model.region.to_legacy();
        changed |= patch_text(
            doc,
            values,
            &["Building"],
            "AssociatedRegions",
            &Some(text),
            &Some(baseline.region.to_legacy()),
        )?;
    }

    // ---- Terrain / Blocking decals ---------------------------------------
    {
        let terrain_changed = model.terrain != baseline.terrain;
        let decal_changed = model.add_decal != baseline.add_decal;
        if terrain_changed || decal_changed {
            let current = model.terrain.unwrap_or(TerrainType::Terrain);
            let base = baseline.terrain.unwrap_or(TerrainType::Terrain);
            if terrain_changed
                || normalize_opt(&model.terrain.map(|t| t.as_xml().to_string()))
                    != normalize_opt(&baseline.terrain.map(|t| t.as_xml().to_string()))
            {
                changed |= patch_text(
                    doc,
                    values,
                    &["Building"],
                    "TerrainType",
                    &model.terrain.map(|t| t.as_xml().to_string()),
                    &baseline.terrain.map(|t| t.as_xml().to_string()),
                )?;
                let _ = (current, base);
            }
            let blocking = ensure_child(doc, values, "Blocking")?;
            if model.add_decal && current.is_water() {
                let (decal, invisible) = if model.region.arctic || model.template.contains("Arctic")
                {
                    ("114826", "113478")
                } else {
                    ("100446", "102459")
                };
                changed |= set_or_remove_child(doc, blocking, "GroundDecalAsset", Some(decal))?;
                changed |=
                    set_or_remove_child(doc, blocking, "GroundDecalInvisible", Some(invisible))?;
                changed |= set_or_remove_child(doc, blocking, "HasBuildingBaseTiles", Some("1"))?;
            } else {
                changed |= set_or_remove_child(doc, blocking, "GroundDecalAsset", Some("0"))?;
                changed |= set_or_remove_child(doc, blocking, "GroundDecalAssetExtra", Some("0"))?;
                changed |= set_or_remove_child(doc, blocking, "GroundDecalInvisible", Some("0"))?;
                changed |= set_or_remove_child(doc, blocking, "HasBuildingBaseTiles", Some("0"))?;
            }
        }
    }

    // ---- Costs / maintenance / influence ---------------------------------
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostType",
        &model.influence_cost_type,
        &baseline.influence_cost_type,
    )?;
    changed |= patch_text(
        doc,
        values,
        &["Cost"],
        "InfluenceCostPoints",
        &model.influence_cost_points,
        &baseline.influence_cost_points,
    )?;
    changed |= patch_cost_items(
        doc,
        values,
        &["Cost", "Costs"],
        &model.costs,
        &baseline.costs,
    )?;
    changed |= patch_maintenance_items(doc, values, &model.maintenances, &baseline.maintenances)?;

    // ---- GDP: shared full/no satisfaction handling per family ------------
    let full_changed = normalize_opt(&model.full_satisfaction_distance)
        != normalize_opt(&baseline.full_satisfaction_distance);
    let no_changed = normalize_opt(&model.no_satisfaction_distance)
        != normalize_opt(&baseline.no_satisfaction_distance);

    // ---- Family branches --------------------------------------------------
    match family {
        PublicFamily::Warehouse | PublicFamily::LandingPier => {
            // Upgradable / PickingAsset (60786–60836).
            let picking_changed = model.picking_asset != baseline.picking_asset;
            if picking_changed {
                if model
                    .picking_asset
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false)
                {
                    changed |= patch_text(
                        doc,
                        values,
                        &["Building"],
                        "PickingAsset",
                        &model.picking_asset,
                        &baseline.picking_asset,
                    )?;
                } else {
                    let targets: Vec<NodeId> = existing_container(doc, values, &["Building"])
                        .map(|building| doc.children_named(building, "PickingAsset").collect())
                        .unwrap_or_default();
                    for node in targets {
                        doc.remove(node)?;
                    }
                    prune_empty_wrappers(
                        doc,
                        values,
                        existing_container(doc, values, &["Building"]),
                    );
                    changed = true;
                }
            }
            let upgrade_changed = model.upgrade_guid != baseline.upgrade_guid;
            if upgrade_changed {
                let new_has = model
                    .upgrade_guid
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                let existing_was_empty = baseline
                    .upgrade_guid
                    .as_deref()
                    .map(|v| autoit_int(v) <= 0)
                    .unwrap_or(true);
                if new_has {
                    changed |= patch_text(
                        doc,
                        values,
                        &["Upgradable"],
                        "NextGUID",
                        &model.upgrade_guid,
                        &baseline.upgrade_guid,
                    )?;
                    // Legacy builds UpgradeCost only when the asset had no
                    // NextGUID before (60802–60812), from the ingredient
                    // controls (Amount * 2).
                    if existing_was_empty {
                        let costs: Vec<(String, String)> = model
                            .costs
                            .iter()
                            .enumerate()
                            .filter_map(|(index, item)| {
                                let ingredient =
                                    effective_cost_ingredient(model.region.africa, index, item)?;
                                let amount = normalize_opt(&item.amount)?;
                                let doubled = autoit_number(&amount)? * 2.0;
                                Some((ingredient, format_autoit_number(doubled)))
                            })
                            .collect();
                        if !costs.is_empty() {
                            rebuild_item_list(
                                doc,
                                values,
                                &["Upgradable", "UpgradeCost"],
                                false,
                                |doc, parent| {
                                    for (ingredient, amount) in &costs {
                                        let item = append_child(doc, parent, "Item")?;
                                        append_leaf(doc, item, "Amount", amount)?;
                                        append_leaf(doc, item, "Ingredient", ingredient)?;
                                    }
                                    Ok(())
                                },
                            )?;
                        }
                    }
                } else {
                    // Legacy deletes NextGUID unconditionally before deciding.
                    if let Some(upgradable) = existing_container(doc, values, &["Upgradable"]) {
                        let targets: Vec<NodeId> =
                            doc.children_named(upgradable, "NextGUID").collect();
                        for node in targets {
                            doc.remove(node)?;
                        }
                    }
                    changed = true;
                }
            }
            let tier_changed = model.current_tier != baseline.current_tier;
            if tier_changed {
                let new_has = model
                    .current_tier
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                if new_has {
                    changed |= patch_text(
                        doc,
                        values,
                        &["Upgradable"],
                        "CurrentTier",
                        &model.current_tier,
                        &baseline.current_tier,
                    )?;
                } else if let Some(upgradable) = existing_container(doc, values, &["Upgradable"]) {
                    let targets: Vec<NodeId> =
                        doc.children_named(upgradable, "CurrentTier").collect();
                    for node in targets {
                        doc.remove(node)?;
                    }
                    changed = true;
                }
            }
            if family == PublicFamily::LandingPier {
                changed |= patch_text(
                    doc,
                    values,
                    &["LoadingPier"],
                    "LoadingSpeed",
                    &model.loading_speed,
                    &baseline.loading_speed,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["LoadingPier"],
                    "NumOfPiers",
                    &model.num_of_piers,
                    &baseline.num_of_piers,
                )?;
            } else {
                changed |= patch_text(
                    doc,
                    values,
                    &["Warehouse", "WarehouseStorage"],
                    "StorageMax",
                    &model.storage_max,
                    &baseline.storage_max,
                )?;
                changed |= patch_text(
                    doc,
                    values,
                    &["LogisticNode", "QueueConfiguration"],
                    "ProcessingQueueParallelCount",
                    &model.processing_queue_parallel,
                    &baseline.processing_queue_parallel,
                )?;
            }
        }
        PublicFamily::Culture => {
            if full_changed {
                let positive = model
                    .full_satisfaction_distance
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                let value = if positive {
                    model.full_satisfaction_distance.clone()
                } else {
                    None
                };
                let base_positive = baseline
                    .full_satisfaction_distance
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                let base_value = if base_positive {
                    baseline.full_satisfaction_distance.clone()
                } else {
                    None
                };
                changed |= patch_text(
                    doc,
                    values,
                    &["ModuleOwner"],
                    "ModuleBuildRadius",
                    &value,
                    &base_value,
                )?;
            }
            if no_changed {
                let positive = model
                    .no_satisfaction_distance
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                let value = if positive {
                    model.no_satisfaction_distance.clone()
                } else {
                    None
                };
                let base_positive = baseline
                    .no_satisfaction_distance
                    .as_deref()
                    .map(|v| autoit_int(v) > 0)
                    .unwrap_or(false);
                let base_value = if base_positive {
                    baseline.no_satisfaction_distance.clone()
                } else {
                    None
                };
                changed |= patch_text(
                    doc,
                    values,
                    &["ModuleOwner", "ModuleLimits", "Connector"],
                    "Limit",
                    &value,
                    &base_value,
                )?;
            }
        }
        PublicFamily::PublicService | PublicFamily::Powerplant | PublicFamily::Market => {
            if full_changed {
                changed |= patch_text(
                    doc,
                    values,
                    &["PublicService"],
                    "FullSatisfactionDistance",
                    &model.full_satisfaction_distance,
                    &baseline.full_satisfaction_distance,
                )?;
            }
            if no_changed {
                changed |= patch_text(
                    doc,
                    values,
                    &["PublicService"],
                    "NoSatisfactionDistance",
                    &model.no_satisfaction_distance,
                    &baseline.no_satisfaction_distance,
                )?;
            }
            if model.public_service_output_product != baseline.public_service_output_product {
                let product = normalize_opt(&model.public_service_output_product);
                rebuild_item_list(
                    doc,
                    values,
                    &["PublicService", "PublicServiceOutputs"],
                    product.is_none(),
                    |doc, parent| {
                        if let Some(product) = &product {
                            let item = append_child(doc, parent, "Item")?;
                            append_leaf(doc, item, "Product", product)?;
                        }
                        Ok(())
                    },
                )?;
                changed = true;
            }
            if family == PublicFamily::Powerplant {
                let factory_changed = model.factory_input_product != baseline.factory_input_product
                    || model.factory_input_amount != baseline.factory_input_amount
                    || model.factory_input_storage != baseline.factory_input_storage;
                if factory_changed {
                    let product = normalize_opt(&model.factory_input_product);
                    if product.is_none() {
                        remove_container(doc, values, &["FactoryBase", "FactoryInputs"]);
                    } else {
                        let amount = normalize_opt(&model.factory_input_amount)
                            .unwrap_or_else(|| "1".to_string());
                        let storage = normalize_opt(&model.factory_input_storage)
                            .unwrap_or_else(|| "5".to_string());
                        rebuild_item_list(
                            doc,
                            values,
                            &["FactoryBase", "FactoryInputs"],
                            false,
                            |doc, parent| {
                                let item = append_child(doc, parent, "Item")?;
                                append_leaf(
                                    doc,
                                    item,
                                    "Product",
                                    product.as_deref().unwrap_or(""),
                                )?;
                                append_leaf(doc, item, "Amount", &amount)?;
                                append_leaf(doc, item, "StorageAmount", &storage)?;
                                Ok(())
                            },
                        )?;
                    }
                    changed = true;
                }
                // Powerplant distances: legacy always wrote both from the
                // no-satisfaction control (60869–60874).  Only patch on a
                // changed no-satisfaction/industrialization/electricity value.
                let ind_changed =
                    model.industrialization_distance != baseline.industrialization_distance;
                let elec_changed = model.electricity_distance != baseline.electricity_distance;
                if no_changed || ind_changed || elec_changed {
                    let target = if no_changed {
                        normalize_opt(&model.no_satisfaction_distance)
                    } else if ind_changed {
                        normalize_opt(&model.industrialization_distance)
                    } else {
                        normalize_opt(&model.electricity_distance)
                    };
                    if no_changed {
                        let base_no = normalize_opt(&baseline.no_satisfaction_distance);
                        changed |= patch_text(
                            doc,
                            values,
                            &["Powerplant"],
                            "IndustrializationDistance",
                            &target,
                            &normalize_opt(&baseline.industrialization_distance)
                                .or(base_no.clone()),
                        )?;
                        changed |= patch_text(
                            doc,
                            values,
                            &["Powerplant"],
                            "ElectricityDistance",
                            &target,
                            &normalize_opt(&baseline.electricity_distance).or(base_no),
                        )?;
                        model_out.electricity_distance = target.clone();
                    } else {
                        if ind_changed {
                            changed |= patch_text(
                                doc,
                                values,
                                &["Powerplant"],
                                "IndustrializationDistance",
                                &normalize_opt(&model.industrialization_distance),
                                &normalize_opt(&baseline.industrialization_distance),
                            )?;
                        }
                        if elec_changed {
                            changed |= patch_text(
                                doc,
                                values,
                                &["Powerplant"],
                                "ElectricityDistance",
                                &normalize_opt(&model.electricity_distance),
                                &normalize_opt(&baseline.electricity_distance),
                            )?;
                        }
                    }
                }
            }
        }
        PublicFamily::HeaterArctic => {
            if full_changed {
                changed |= patch_text(
                    doc,
                    values,
                    &["HeatProvider"],
                    "HeatRange",
                    &model.full_satisfaction_distance,
                    &baseline.full_satisfaction_distance,
                )?;
            }
            let factory_changed = model.factory_input_product != baseline.factory_input_product
                || model.factory_input_amount != baseline.factory_input_amount
                || model.factory_input_storage != baseline.factory_input_storage;
            if factory_changed {
                let product = normalize_opt(&model.factory_input_product);
                if product.is_none() {
                    remove_container(doc, values, &["FactoryBase", "FactoryInputs"]);
                } else {
                    let amount = normalize_opt(&model.factory_input_amount)
                        .unwrap_or_else(|| "1".to_string());
                    let storage = normalize_opt(&model.factory_input_storage)
                        .unwrap_or_else(|| "5".to_string());
                    rebuild_item_list(
                        doc,
                        values,
                        &["FactoryBase", "FactoryInputs"],
                        false,
                        |doc, parent| {
                            let item = append_child(doc, parent, "Item")?;
                            append_leaf(doc, item, "Product", product.as_deref().unwrap_or(""))?;
                            append_leaf(doc, item, "Amount", &amount)?;
                            append_leaf(doc, item, "StorageAmount", &storage)?;
                            Ok(())
                        },
                    )?;
                }
                changed = true;
            }
        }
        PublicFamily::CityInstitution => {
            changed |= patch_city_institution(doc, values, model, baseline, model_out)?;
        }
        PublicFamily::GuildhouseLike => {
            if model.overlap_none != baseline.overlap_none {
                if model.overlap_none {
                    let parent = ensure_path(doc, values, &["ItemContainer"])?;
                    changed |= set_or_remove_child(
                        doc,
                        parent,
                        "SocketScopeRadiusOverlapCategory",
                        Some("none"),
                    )?;
                } else if let Some(parent) = existing_container(doc, values, &["ItemContainer"]) {
                    let targets: Vec<NodeId> = doc
                        .children_named(parent, "SocketScopeRadiusOverlapCategory")
                        .collect();
                    for node in targets {
                        doc.remove(node)?;
                    }
                    changed = true;
                }
            }
            if full_changed {
                changed |= patch_text(
                    doc,
                    values,
                    &["ItemContainer"],
                    "SocketScopeRadius",
                    &model.full_satisfaction_distance,
                    &baseline.full_satisfaction_distance,
                )?;
            }
            if no_changed {
                let raw = model
                    .no_satisfaction_distance
                    .as_deref()
                    .map(autoit_int)
                    .unwrap_or(0)
                    .clamp(1, 4);
                let base_raw = baseline
                    .no_satisfaction_distance
                    .as_deref()
                    .map(autoit_int)
                    .unwrap_or(0)
                    .clamp(1, 4);
                changed |= patch_text(
                    doc,
                    values,
                    &["ItemContainer"],
                    "SocketCount",
                    &Some(raw.to_string()),
                    &Some(base_raw.to_string()),
                )?;
            }
        }
        PublicFamily::Shipyard => {
            if model.mandatory_industrialization != baseline.mandatory_industrialization {
                let value: Option<String> = model
                    .mandatory_industrialization
                    .map(|v| if v { "1" } else { "0" }.to_string());
                let base_value = baseline
                    .mandatory_industrialization
                    .map(|v| if v { "1" } else { "0" }.to_string());
                changed |= patch_text(
                    doc,
                    values,
                    &["Industrializable"],
                    "MandatoryIndustrialization",
                    &value,
                    &base_value,
                )?;
            }
            if model.shipyard != baseline.shipyard {
                match &model.shipyard {
                    Some(state) => {
                        ensure_child(doc, values, "Shipyard")?;
                        rebuild_item_list(
                            doc,
                            values,
                            &["Shipyard", "AssemblyOptions"],
                            false,
                            |doc, parent| {
                                for vehicle in &state.vehicles {
                                    let item = append_child(doc, parent, "Item")?;
                                    append_leaf(doc, item, "Vehicle", vehicle)?;
                                }
                                Ok(())
                            },
                        )?;
                        changed = true;
                    }
                    None => {
                        remove_container(doc, values, &["Shipyard", "AssemblyOptions"]);
                        changed = true;
                    }
                }
            }
        }
        PublicFamily::Other => {}
    }

    // ---- Legacy non-warehouse LogisticNode derivation --------------------
    // Only apply it to buildings that actually carry factory inputs or
    // already carry logistic transport fields; the original applied it to
    // every non-warehouse template, injecting `Street`/`TransporterCountMax=1`
    // into untouched Guildhouse/Market/CityInstitution assets.
    let logistic_relevant = !family.is_warehouse_family()
        && family != PublicFamily::Shipyard
        && (model.factory_input_product.is_some()
            || model.factory_input_product != baseline.factory_input_product
            || existing_container(doc, values, &["LogisticNode", "PathLayers"]).is_some()
            || existing_container(doc, values, &["LogisticNode", "TransporterCountMax"]).is_some());
    if logistic_relevant && dirty {
        let product = normalize_opt(&model.factory_input_product);
        let railway = product.as_deref() == Some("1010566");
        let layers = if railway { "Street;Railway" } else { "Street" };
        let transporters = if railway { "0" } else { "1" };
        let desired_layers = Some(layers.to_string());
        let desired_transporters = Some(transporters.to_string());
        changed |= patch_text(
            doc,
            values,
            &["LogisticNode"],
            "PathLayers",
            &desired_layers,
            &path_value(doc, values, &["LogisticNode", "PathLayers"]),
        )?;
        changed |= patch_text(
            doc,
            values,
            &["LogisticNode"],
            "TransporterCountMax",
            &desired_transporters,
            &path_value(doc, values, &["LogisticNode", "TransporterCountMax"]),
        )?;
    }

    // ---- Build menu output ------------------------------------------------
    let menu = render_public_build_menu(&model.build_menu, &model.guid, options.cursor_position);
    report.build_menu_xml = menu.xml;
    report.menu_string = menu.menu_string;
    let _ = options.base_guid_lowest;

    // ---- Companion ModOps (only on a dirty save, like a mod write) --------
    if dirty {
        if model.template.contains("WorkforceConnector") {
            report
                .companion_modops
                .push(workforce_connector_modop(model));
        }
        report.companion_modops.extend(effect_forward_modops(model));
    }

    report.changed = report.changed || changed;
    Ok(report)
}

fn patch_city_institution(
    doc: &mut Document,
    values: NodeId,
    model: &PublicModel,
    baseline: &PublicModel,
    model_out: &mut PublicModel,
) -> EditorResult<bool> {
    let mut changed = false;
    let services_changed = model.services != baseline.services;
    let kind_changed = model.resolver_kind != baseline.resolver_kind;
    let raw_unit_changed = model.resolver_unit != baseline.resolver_unit;
    let count_changed = model.resolver_unit_count != baseline.resolver_unit_count;

    // Services -> IncidentInfluencer/Influence.
    if services_changed {
        let entries: Vec<(&str, &ServiceInfluence)> = SERVICE_TAGS
            .iter()
            .copied()
            .zip(model.services.iter())
            .filter(|(_, service)| service.is_pair())
            .collect();
        rebuild_item_list(
            doc,
            values,
            &["IncidentInfluencer", "Influence"],
            entries.is_empty(),
            |doc, parent| {
                for (tag, service) in &entries {
                    let node = append_child(doc, parent, tag)?;
                    append_leaf(
                        doc,
                        node,
                        "Influence",
                        service.value.as_deref().unwrap_or(""),
                    )?;
                    append_leaf(
                        doc,
                        node,
                        "Distance",
                        service.distance.as_deref().unwrap_or(""),
                    )?;
                }
                Ok(())
            },
        )?;
        changed = true;
    }

    // Resolver identity block (60930–60964).
    let computed_incidents = if kind_changed || services_changed {
        Some(resolvable_incidents(&model.services))
    } else {
        None
    };
    if kind_changed || raw_unit_changed {
        match (model.resolver_kind, resolver_identity(model.resolver_kind)) {
            (ResolverKind::Other, _) => {
                changed |= patch_text(
                    doc,
                    values,
                    &["IncidentResolver"],
                    "ResolverUnit",
                    &model.resolver_unit,
                    &baseline.resolver_unit,
                )?;
            }
            (kind, Some(identity)) => {
                let resolver = ensure_child(doc, values, "IncidentResolver")?;
                changed |= set_or_remove_child(
                    doc,
                    resolver,
                    "ResolverUnit",
                    Some(identity.resolver_unit),
                )?;
                changed |=
                    set_or_remove_child(doc, resolver, "SpecialUnit", Some(identity.special_unit))?;
                let incidents = computed_incidents.clone().unwrap_or_else(|| {
                    model
                        .resolvable_incidents
                        .clone()
                        .unwrap_or_else(|| resolvable_incidents(&model.services))
                });
                changed |=
                    set_or_remove_child(doc, resolver, "ResolvableIncidents", Some(&incidents))?;
                changed |= set_or_remove_child(
                    doc,
                    resolver,
                    "DuringConstructionText",
                    identity.during_construction_text,
                )?;
                changed |= set_or_remove_child(
                    doc,
                    resolver,
                    "DuringIncidentHeadline",
                    identity.during_incident_headline,
                )?;
                changed |= set_or_remove_child(
                    doc,
                    resolver,
                    "ActionButtonText",
                    identity.action_button_text,
                )?;
                changed |= set_or_remove_child(
                    doc,
                    resolver,
                    "DuringIncidentHeadlineIcon",
                    Some(identity.during_incident_headline_icon),
                )?;
                if kind == ResolverKind::Arctic {
                    // The legacy Else branch does not write these; the old
                    // rebuild dropped them as well.
                    changed |= set_or_remove_child(doc, resolver, "DuringIncidentHeadline", None)?;
                    changed |= set_or_remove_child(doc, resolver, "ActionButtonText", None)?;
                }
                model_out.resolvable_incidents = Some(incidents);
            }
            (ResolverKind::None, _) => {
                if let Some(resolver) = existing_container(doc, values, &["IncidentResolver"]) {
                    for field in [
                        "ResolverUnit",
                        "SpecialUnit",
                        "ResolvableIncidents",
                        "DuringConstructionText",
                        "DuringIncidentHeadline",
                        "ActionButtonText",
                        "DuringIncidentHeadlineIcon",
                    ] {
                        let targets: Vec<NodeId> = doc.children_named(resolver, field).collect();
                        for node in targets {
                            doc.remove(node)?;
                        }
                    }
                    changed = true;
                }
            }
            (_, None) => {}
        }
    } else if let Some(incidents) = &computed_incidents
        && normalize_opt(&Some(incidents.clone())) != normalize_opt(&model.resolvable_incidents)
    {
        changed |= patch_text(
            doc,
            values,
            &["IncidentResolver"],
            "ResolvableIncidents",
            &Some(incidents.clone()),
            &model.resolvable_incidents,
        )?;
        model_out.resolvable_incidents = Some(incidents.clone());
    }

    // Resolver count: 0 → 2 on save (60931–60933); only when changed, so an
    // untouched asset with an absent/0 count is not rewritten.
    if count_changed {
        let value = model
            .resolver_unit_count
            .as_deref()
            .map(autoit_int)
            .filter(|value| *value != 0)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "2".to_string());
        let base_value = baseline
            .resolver_unit_count
            .as_deref()
            .map(autoit_int)
            .filter(|value| *value != 0)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "2".to_string());
        changed |= patch_text(
            doc,
            values,
            &["IncidentResolver"],
            "ResolverUnitCount",
            &Some(value),
            &Some(base_value),
        )?;
    }
    Ok(changed)
}

/// `WorkforceConnector` companion ModOp (60989–61016): `add` to GUID `501065`,
/// path `/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion`, with one
/// `<Region><WorkforceList>…` block per checked region.
pub fn workforce_connector_modop(model: &PublicModel) -> ModOpRequest {
    let mut payload = String::new();
    if model.region.colony01 {
        payload.push_str("<Colony01><WorkforceList>");
        for workforce in WORKFORCE_COLONY01 {
            payload.push_str(&format!("<Item><Workforce>{workforce}</Workforce></Item>"));
        }
        payload.push_str("</WorkforceList></Colony01>");
    }
    if model.region.arctic {
        payload.push_str("<Arctic><WorkforceList>");
        for workforce in WORKFORCE_ARCTIC {
            payload.push_str(&format!("<Item><Workforce>{workforce}</Workforce></Item>"));
        }
        payload.push_str("</WorkforceList></Arctic>");
    }
    if model.region.africa {
        payload.push_str("<Africa><WorkforceList>");
        for workforce in WORKFORCE_AFRICA {
            payload.push_str(&format!("<Item><Workforce>{workforce}</Workforce></Item>"));
        }
        payload.push_str("</WorkforceList></Africa>");
    }
    ModOpRequest::new(
        "add",
        "501065",
        "/Values/ObjectmenuCommuterHarbourScene/WorkforceToRegion",
        payload,
    )
}

/// The hard-coded `EffectForward` companion fixes from `SAVEPUBLIC`
/// (61017–61048).  Returns an empty list for all other GUIDs.
///
/// Each affected building gets two ModOps:
///
/// * `remove` the forward-effect objects from
///   `/Values/EffectForward/ForwardEffectRange`;
/// * `add` them to `/Values/EffectForward` with the new
///   `<ForwardEffectRange>` value (the full-satisfaction control).
///
/// The objects are identified by their comma-separated GUID lists because
/// these are inherited (shared) effect assets, not children of the building.
pub fn effect_forward_modops(model: &PublicModel) -> Vec<ModOpRequest> {
    let objects = match model.guid.as_str() {
        "112678" | "1010516" | "101284" | "117858" | "193990" => {
            "249965,269198,269203,269204,269205,269492,269493,269494,269495,269496,269497,269498,269499,269500,269501,269701,269702,269703,269704,269705,269706,269707,269708,269709,269710,269711,269712,269713,269714,269715,279502"
        }
        "100415" | "101285" | "117859" => "269127,269128,273695",
        "100586" | "101286" | "117860" => "269217,269218,269219,269220",
        "601470" => "279226,279227,279228,279229",
        _ => return Vec::new(),
    };
    let full = model.full_satisfaction_distance.clone().unwrap_or_default();
    vec![
        ModOpRequest::new(
            "remove",
            objects,
            "/Values/EffectForward/ForwardEffectRange",
            "",
        ),
        ModOpRequest::new(
            "add",
            objects,
            "/Values/EffectForward",
            format!(
                "<ForwardEffectRange>{}</ForwardEffectRange>",
                escape_xml_text(&full)
            ),
        ),
    ]
}
