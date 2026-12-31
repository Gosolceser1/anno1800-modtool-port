//! Validation diagnostics for typed assets.
//!
//! The checks are deliberately conservative and evidence-based:
//!
//! * identity: non-empty decimal `GUID` (`Values/Standard/GUID`), non-empty
//!   `Name`, and a resolvable template (`<Template>` or `BaseAssetGUID`);
//! * duplicate GUIDs are only reported when an [`AssetCatalog`] is supplied,
//!   because the catalog is the index that knows about collisions;
//! * unknown templates/families are warnings: a `Text` or `Audio` asset is
//!   valid, it simply has no typed editor;
//! * numeric checks only cover fields that are numeric throughout the retail
//!   corpus (and only when the element is present). `Walking/CurveSegmentDensity`
//!   is intentionally *not* checked: it is the string enum `Low`/`High` in the
//!   retail sample even though its name looks numeric, and `Attackable/HPBarOffset`
//!   is fractional (e.g. `4.5`) and therefore checked as a number, not an integer;
//! * region/workforce mismatch reproduces `CHECKCONSISTENCY` (AssetEditor 5.55
//!   lines 53959-54003): only farms and factories (`$APPMODE_FARM` /
//!   `$APPMODE_FACTORY`) are checked, only known workforce maintenance product
//!   GUIDs trigger it, and only when `Building/AssociatedRegions` is present
//!   and non-empty. All 79 retail buildings with a recognised workforce
//!   maintenance satisfy the rule, which is why it stays a warning.

use std::collections::BTreeSet;

use modtool_core::asset_xml::{Document, NodeId};
use serde::{Deserialize, Serialize};

use crate::catalog::{AssetCatalog, AssetFamily};

use super::path::{AssetPath, matching_nodes, path_of};
use super::util::{
    child_text_trimmed, parse_f64, parse_i64, scalar_text, split_semicolon_list, text_at,
};

/// Severity of a validation diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Blocks a clean save (missing identity, bad GUID, non-numeric value, ...).
    Error,
    /// Worth surfacing, but the original editors allowed continuing or simply
    /// had no typed editor for the asset.
    Warning,
}

/// Structured diagnostic codes, stable for CLI/JSON consumers and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    MissingGuid,
    EmptyGuid,
    InvalidGuid,
    DuplicateGuid,
    MissingName,
    EmptyName,
    MissingTemplate,
    EmptyTemplate,
    UnresolvedBaseAsset,
    /// The asset's effective template is valid but has no typed editor family
    /// (`family_for_template` returned `Other`).
    UnknownTemplate,
    /// An element known to hold a number contains something else.
    NonNumericValue,
    /// Recognised workforce maintenance does not belong to the building's region.
    RegionWorkforceMismatch,
}

/// One structured validation finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedDiagnostic {
    pub severity: Severity,
    pub code: DiagnosticCode,
    /// Asset-relative path of the offending field, when applicable.
    pub path: Option<AssetPath>,
    pub message: String,
}

/// Result of validating one asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub guid: String,
    pub name: String,
    pub declared_template: String,
    pub base_asset_guid: Option<String>,
    pub effective_template: String,
    pub family: AssetFamily,
    pub inherited: bool,
    pub diagnostics: Vec<TypedDiagnostic>,
}

impl ValidationReport {
    /// True when no [`Severity::Error`] was reported (warnings are allowed).
    pub fn is_valid(&self) -> bool {
        !self.has_errors()
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    pub fn has_warnings(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Warning)
    }

    pub fn errors(&self) -> impl Iterator<Item = &TypedDiagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &TypedDiagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Warning)
    }

    pub fn find(&self, code: DiagnosticCode) -> Option<&TypedDiagnostic> {
        self.diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == code)
    }

    pub fn count(&self, code: DiagnosticCode) -> usize {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == code)
            .count()
    }
}

/// Recovered `CHECKCONSISTENCY` mapping from a workforce maintenance product
/// GUID to the region whose workforce it represents.
///
/// Evidence: AssetEditor 5.55 lines 53959-54003 (the `CHECKCONSISTENCY`
/// function), where maintenance GUIDs are grouped as Moderate
/// (`1010052`, `1010115`, `1010116`, `1010117`, `1010128`, `124478`),
/// Colony01 (`1010366`, `1010367`), Arctic (`112653`, `112654`) and Africa
/// (`114340`, `114341`). Retail sample names confirm `1010052` = "moderate
/// workforce 1", `1010115` = "moderate workforce 2", `1010366` = "colony
/// workforce 1", etc.; Arctic/Africa entries are not present in the bundled
/// sample but are kept from the recovered code.
pub fn workforce_region_for_product(product_guid: &str) -> Option<&'static str> {
    match product_guid.trim() {
        "1010052" | "1010115" | "1010116" | "1010117" | "1010128" | "124478" => Some("Moderate"),
        "1010366" | "1010367" | "5406" => Some("Colony01"),
        "112653" | "112654" => Some("Arctic"),
        "114340" | "114341" => Some("Africa"),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumericKind {
    Integer,
    Number,
}

impl NumericKind {
    fn label(self) -> &'static str {
        match self {
            NumericKind::Integer => "an integer",
            NumericKind::Number => "a number",
        }
    }

    fn accepts(self, text: &str) -> bool {
        match self {
            NumericKind::Integer => parse_i64(text).is_some(),
            NumericKind::Number => parse_f64(text).is_some(),
        }
    }
}

type NumericRule = (&'static [&'static str], NumericKind);

const COMMON_NUMERIC: &[NumericRule] = &[
    (
        &["Values", "ExpeditionAttribute", "BaseMorale"],
        NumericKind::Integer,
    ),
    (
        &[
            "Values",
            "ExpeditionAttribute",
            "ExpeditionAttributes",
            "Item",
            "Amount",
        ],
        NumericKind::Integer,
    ),
    (
        &["Values", "Cost", "Costs", "Item", "Amount"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Cost", "Costs", "Item", "Ingredient"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Cost", "InfluenceCostPoints"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Maintenance", "Maintenances", "Item", "Amount"],
        NumericKind::Integer,
    ),
    (
        &[
            "Values",
            "Maintenance",
            "Maintenances",
            "Item",
            "InactiveAmount",
        ],
        NumericKind::Integer,
    ),
    (
        &["Values", "Maintenance", "Maintenances", "Item", "Product"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Attackable", "MaximumHitPoints"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Attackable", "SelfHealPerHealTick"],
        NumericKind::Number,
    ),
    (
        &["Values", "Attackable", "SelfHealPausedTimeIfAttacked"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Attackable", "HPBarOffset"],
        NumericKind::Number,
    ),
    (&["Values", "Attackable", "AlertRange"], NumericKind::Number),
];

const PRODUCT_NUMERIC: &[NumericRule] = &[
    (&["Values", "Product", "BasePrice"], NumericKind::Integer),
    (&["Values", "Product", "CivLevel"], NumericKind::Integer),
    (
        &["Values", "Product", "ProductCategory"],
        NumericKind::Integer,
    ),
    (&["Values", "Product", "IsAbstract"], NumericKind::Integer),
    (
        &["Values", "Product", "IsStrategicResource"],
        NumericKind::Integer,
    ),
    (&["Values", "Product", "IsWorkforce"], NumericKind::Integer),
    (
        &["Values", "Product", "CanBeNegative"],
        NumericKind::Integer,
    ),
    (&["Values", "Product", "DeltaOnly"], NumericKind::Integer),
];

const FARM_FACTORY_NUMERIC: &[NumericRule] = &[
    (
        &["Values", "Building", "BuildModeRandomRotation"],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "CycleTime"],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "IsMainFactory"],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "FactoryInputs", "Item", "Product"],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "FactoryInputs", "Item", "Amount"],
        NumericKind::Integer,
    ),
    (
        &[
            "Values",
            "FactoryBase",
            "FactoryInputs",
            "Item",
            "StorageAmount",
        ],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "FactoryOutputs", "Item", "Product"],
        NumericKind::Integer,
    ),
    (
        &["Values", "FactoryBase", "FactoryOutputs", "Item", "Amount"],
        NumericKind::Integer,
    ),
    (
        &[
            "Values",
            "FactoryBase",
            "FactoryOutputs",
            "Item",
            "StorageAmount",
        ],
        NumericKind::Integer,
    ),
    (
        &["Values", "Factory7", "NeededFertility"],
        NumericKind::Integer,
    ),
    (&["Values", "Slot", "WorkArea"], NumericKind::Integer),
];

const PUBLIC_NUMERIC: &[NumericRule] = &[
    (
        &["Values", "Building", "BuildModeRandomRotation"],
        NumericKind::Integer,
    ),
    (
        &["Values", "PublicService", "FullSatisfactionDistance"],
        NumericKind::Integer,
    ),
    (
        &["Values", "PublicService", "NoSatisfactionDistance"],
        NumericKind::Integer,
    ),
    (
        &[
            "Values",
            "PublicService",
            "PublicServiceOutputs",
            "Item",
            "Product",
        ],
        NumericKind::Integer,
    ),
];

const ITEM_NUMERIC: &[NumericRule] = &[
    (&["Values", "Item", "MaxStackSize"], NumericKind::Integer),
    (&["Values", "Item", "TradePrice"], NumericKind::Integer),
    (&["Values", "Item", "HasAction"], NumericKind::Integer),
    (
        &["Values", "ItemEffect", "EffectTargets", "Item", "GUID"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "ActionDistance"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "ActionCooldown"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "ActionDuration"],
        NumericKind::Integer,
    ),
    (&["Values", "ItemAction", "Charges"], NumericKind::Integer),
    (
        &["Values", "ItemAction", "IsDestroyedAfterCooldown"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "CanEndItemAction"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "StopMovementOnInteraction"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemAction", "RepairSpeed"],
        NumericKind::Number,
    ),
];

const SHIP_NUMERIC: &[NumericRule] = &[
    (&["Values", "Walking", "ForwardSpeed"], NumericKind::Number),
    (&["Values", "Walking", "Acceleration"], NumericKind::Number),
    (&["Values", "Walking", "Deceleration"], NumericKind::Number),
    (&["Values", "Walking", "TurnRadius"], NumericKind::Number),
    (&["Values", "Walking", "TurnSpeed"], NumericKind::Number),
    (
        &["Values", "Walking", "TurnAroundRadius"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "TurnSpeedInPlace"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "ReservationLength"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "ReservationWidth"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "LeaningMaxAngle"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "WindMinSlowdownFactor"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "WindMaxSpeedupFactor"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "CargoFullFactor"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "ExpensiveDirSmoothing"],
        NumericKind::Number,
    ),
    (&["Values", "Walking", "TurnMovement"], NumericKind::Number),
    (
        &["Values", "Walking", "TurnDeceleration"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "ShortenSailsAfter"],
        NumericKind::Number,
    ),
    (
        &["Values", "Walking", "MinSlowdownFactor"],
        NumericKind::Number,
    ),
    (&["Values", "Walking", "LeaningSpeed"], NumericKind::Number),
    (
        &["Values", "Walking", "DamageFullFactor"],
        NumericKind::Number,
    ),
    (&["Values", "Attacker", "AttackRange"], NumericKind::Number),
    (
        &["Values", "Attacker", "LineOfSightRange"],
        NumericKind::Number,
    ),
    (&["Values", "Attacker", "ReloadTime"], NumericKind::Number),
    (
        &["Values", "Attacker", "ProjectileAsset"],
        NumericKind::Integer,
    ),
    (
        &["Values", "Attacker", "ProjectileCount"],
        NumericKind::Integer,
    ),
    (&["Values", "Attacker", "BaseDamage"], NumericKind::Number),
    (&["Values", "Attacker", "AccuracyBase"], NumericKind::Number),
    (
        &["Values", "Attacker", "AccuracyIncreaseOverDistance"],
        NumericKind::Number,
    ),
    (
        &["Values", "Attacker", "AccuracySpeedDecay"],
        NumericKind::Number,
    ),
    (
        &["Values", "Attacker", "TargetAngleVariation"],
        NumericKind::Number,
    ),
    (
        &["Values", "Attacker", "FullVolleyTimeMin"],
        NumericKind::Number,
    ),
    (
        &["Values", "Attacker", "FullVolleyTimeMax"],
        NumericKind::Number,
    ),
    (
        &["Values", "ItemContainer", "SocketCount"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemContainer", "SlotCount"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemContainer", "StackLimit"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ItemContainer", "FixedSlotContent"],
        NumericKind::Integer,
    ),
    (
        &["Values", "ShipMaintenance", "Maintenance"],
        NumericKind::Integer,
    ),
];

fn is_valid_guid(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && text.parse::<u64>().is_ok_and(|value| value > 0)
}

/// Validate one asset. `declared_template`, `base_asset_guid`,
/// `effective_template` and `family` are supplied by [`super::AssetView`] so
/// catalog resolution already happened once.
pub(crate) fn validate_asset(
    document: &Document,
    asset: NodeId,
    declared_template: &str,
    base_asset_guid: Option<&str>,
    effective_template: &str,
    family: AssetFamily,
    catalog: Option<&AssetCatalog>,
) -> ValidationReport {
    let mut diagnostics = Vec::new();
    let guid_path = AssetPath::from_names(["Values", "Standard", "GUID"]);
    let name_path = AssetPath::from_names(["Values", "Standard", "Name"]);
    let template_path = AssetPath::from_names(["Template"]);
    let base_path = AssetPath::from_names(["BaseAssetGUID"]);

    // -- Identity: GUID ----------------------------------------------------
    let guid_present = document
        .find_path(asset, &["Values", "Standard", "GUID"])
        .is_some();
    let guid = text_at(document, asset, &["Values", "Standard", "GUID"]).unwrap_or_default();
    if !guid_present {
        push(
            &mut diagnostics,
            Severity::Error,
            DiagnosticCode::MissingGuid,
            Some(guid_path.clone()),
            "missing required <Values>/<Standard>/<GUID>".to_owned(),
        );
    } else if guid.is_empty() {
        push(
            &mut diagnostics,
            Severity::Error,
            DiagnosticCode::EmptyGuid,
            Some(guid_path.clone()),
            "required GUID is empty".to_owned(),
        );
    } else if !is_valid_guid(&guid) {
        push(
            &mut diagnostics,
            Severity::Error,
            DiagnosticCode::InvalidGuid,
            Some(guid_path.clone()),
            format!("GUID {guid:?} is not a positive decimal integer"),
        );
    } else if let Some(catalog) = catalog {
        let count = catalog.find_guids(&guid).count();
        let listed_duplicate = catalog.duplicate_guids.iter().any(|entry| entry == &guid);
        if count > 1 || listed_duplicate {
            let message = if count > 1 {
                format!("GUID {guid:?} occurs {count} times in the catalog")
            } else {
                format!("GUID {guid:?} is listed as a duplicate in the catalog")
            };
            push(
                &mut diagnostics,
                Severity::Error,
                DiagnosticCode::DuplicateGuid,
                Some(guid_path.clone()),
                message,
            );
        }
    }

    // -- Identity: Name ----------------------------------------------------
    let name_present = document
        .find_path(asset, &["Values", "Standard", "Name"])
        .is_some();
    let name = text_at(document, asset, &["Values", "Standard", "Name"]).unwrap_or_default();
    if !name_present {
        push(
            &mut diagnostics,
            Severity::Error,
            DiagnosticCode::MissingName,
            Some(name_path.clone()),
            "missing required <Values>/<Standard>/<Name>".to_owned(),
        );
    } else if name.is_empty() {
        push(
            &mut diagnostics,
            Severity::Error,
            DiagnosticCode::EmptyName,
            Some(name_path.clone()),
            "required Name is empty".to_owned(),
        );
    }

    // -- Identity: Template / inheritance ----------------------------------
    if effective_template.is_empty() {
        let template_present = document.child(asset, "Template").is_some();
        if template_present && declared_template.is_empty() {
            if let Some(base) = base_asset_guid {
                push(
                    &mut diagnostics,
                    Severity::Error,
                    DiagnosticCode::UnresolvedBaseAsset,
                    Some(base_path.clone()),
                    format!(
                        "BaseAssetGUID {base:?} does not resolve to a template and <Template> is empty"
                    ),
                );
            } else {
                push(
                    &mut diagnostics,
                    Severity::Error,
                    DiagnosticCode::EmptyTemplate,
                    Some(template_path.clone()),
                    "required <Template> is empty and no BaseAssetGUID is present".to_owned(),
                );
            }
        } else if let Some(base) = base_asset_guid {
            push(
                &mut diagnostics,
                Severity::Error,
                DiagnosticCode::UnresolvedBaseAsset,
                Some(base_path.clone()),
                format!("BaseAssetGUID {base:?} does not resolve to a template"),
            );
        } else {
            push(
                &mut diagnostics,
                Severity::Error,
                DiagnosticCode::MissingTemplate,
                Some(template_path.clone()),
                "missing required <Template> (and no BaseAssetGUID to inherit from)".to_owned(),
            );
        }
    } else if family == AssetFamily::Other {
        let (path, description) = if declared_template.is_empty() {
            match base_asset_guid {
                Some(base) => (
                    base_path.clone(),
                    format!(
                        "effective template {effective_template:?} (inherited via BaseAssetGUID {base:?})"
                    ),
                ),
                None => (
                    template_path.clone(),
                    format!("effective template {effective_template:?}"),
                ),
            }
        } else {
            (
                template_path.clone(),
                format!("template {effective_template:?}"),
            )
        };
        push(
            &mut diagnostics,
            Severity::Warning,
            DiagnosticCode::UnknownTemplate,
            Some(path),
            format!("{description} has no typed editor family (classified as other)"),
        );
    }

    // -- Numeric fields ----------------------------------------------------
    if family != AssetFamily::Other {
        let mut rules: Vec<NumericRule> = COMMON_NUMERIC.to_vec();
        let family_rules: &[NumericRule] = match family {
            AssetFamily::Product => PRODUCT_NUMERIC,
            AssetFamily::Farm | AssetFamily::Factory => {
                rules.extend_from_slice(FARM_FACTORY_NUMERIC);
                &[]
            }
            AssetFamily::PublicBuilding => PUBLIC_NUMERIC,
            AssetFamily::Item => ITEM_NUMERIC,
            AssetFamily::Ship => SHIP_NUMERIC,
            AssetFamily::Other => &[],
        };
        for rule in family_rules {
            rules.push(*rule);
        }
        for (pattern, kind) in rules {
            for node in matching_nodes(document, asset, pattern) {
                let node_path = path_of(document, asset, node);
                let raw = scalar_text(document, node);
                let valid = raw.as_deref().is_some_and(|text| kind.accepts(text));
                if valid {
                    continue;
                }
                let found = match raw.as_deref() {
                    None => "nested elements/markup".to_owned(),
                    Some(text) if text.trim().is_empty() => "an empty value".to_owned(),
                    Some(text) => format!("\"{}\"", text.trim()),
                };
                push(
                    &mut diagnostics,
                    Severity::Error,
                    DiagnosticCode::NonNumericValue,
                    node_path,
                    format!("expected {} but found {found}", kind.label()),
                );
            }
        }
    }

    // -- Region / workforce consistency ------------------------------------
    validate_region_workforce(document, asset, family, &mut diagnostics);

    ValidationReport {
        guid,
        name,
        declared_template: declared_template.to_owned(),
        base_asset_guid: base_asset_guid.map(str::to_owned),
        effective_template: effective_template.to_owned(),
        family,
        inherited: declared_template.is_empty() && !effective_template.is_empty(),
        diagnostics,
    }
}

fn validate_region_workforce(
    document: &Document,
    asset: NodeId,
    family: AssetFamily,
    diagnostics: &mut Vec<TypedDiagnostic>,
) {
    // CHECKCONSISTENCY only runs for $APPMODE_FARM / $APPMODE_FACTORY.
    if !matches!(family, AssetFamily::Farm | AssetFamily::Factory) {
        return;
    }
    let Some(container) = document.find_path(asset, &["Values", "Maintenance", "Maintenances"])
    else {
        return;
    };
    let mut required_regions: BTreeSet<&'static str> = BTreeSet::new();
    let mut products: Vec<String> = Vec::new();
    for item in document.children_named(container, "Item") {
        let Some(product) = child_text_trimmed(document, item, "Product") else {
            continue;
        };
        if let Some(region) = workforce_region_for_product(&product) {
            required_regions.insert(region);
            products.push(product);
        }
    }
    if required_regions.is_empty() {
        return;
    }
    let Some(regions_text) = text_at(
        document,
        asset,
        &["Values", "Building", "AssociatedRegions"],
    ) else {
        return;
    };
    let regions = split_semicolon_list(&regions_text);
    if regions.is_empty() {
        // Conservative: an asset that does not declare its regions is not flagged.
        return;
    }
    let path = AssetPath::from_names(["Values", "Building", "AssociatedRegions"]);
    for region in required_regions {
        if regions.iter().any(|declared| declared == region) {
            continue;
        }
        let matching_products: Vec<&str> = products
            .iter()
            .filter(|product| workforce_region_for_product(product) == Some(region))
            .map(String::as_str)
            .collect();
        push(
            diagnostics,
            Severity::Warning,
            DiagnosticCode::RegionWorkforceMismatch,
            Some(path.clone()),
            format!(
                "maintenance uses {region} workforce product(s) {} but AssociatedRegions is {regions_text:?}; expect {region} to be included",
                matching_products.join(", ")
            ),
        );
    }
}

fn push(
    diagnostics: &mut Vec<TypedDiagnostic>,
    severity: Severity,
    code: DiagnosticCode,
    path: Option<AssetPath>,
    message: String,
) {
    diagnostics.push(TypedDiagnostic {
        severity,
        code,
        path,
        message,
    });
}
