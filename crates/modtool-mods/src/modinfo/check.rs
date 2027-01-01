//! Checks and unknown fields

use super::*;

impl ModInfo {
    /// Validate the documented Anno 1800 `modinfo.json` rules.
    ///
    /// Returns the first problem found. `Anno`, when present, must be
    /// [`ANNO_1800`]; `Version` must be three numbers `MAJOR.Minor.patch`; two
    /// numbers are accepted as well, as many real mods have them;
    /// `Category`, `ModName` and `Description` must contain the `English`
    /// key (its value may be null; other languages are not required or
    /// checked for empty text), localized objects may only use the Anno 1800
    /// language keys (`KnownIssues` entries have no required or empty
    /// checks); lists and DLC names must not be empty; DLC names must not
    /// repeat; `Dependant` must be one of the three documented values;
    /// `Development` lists must not contain empty entries; `GuidRanges`
    /// declarations must have a non-empty reservation name and an ordered
    /// range. Unknown DLC identifiers are *not* rejected here: the 2026
    /// `annomod check` contract reports invalid DLC declarations as warnings
    /// (see [`Self::dlc_declaration_warnings`]).
    pub fn validate(&self) -> Result<(), ModInfoError> {
        self.validate_impl(true)
    }

    /// Validate everything except DLC declaration errors (used by
    /// `modtool mods check`, where invalid DLC declarations are warnings).
    pub(crate) fn validate_without_dlc_errors(&self) -> Result<(), ModInfoError> {
        self.validate_impl(false)
    }

    fn validate_impl(&self, include_dlc_errors: bool) -> Result<(), ModInfoError> {
        if let Some(anno) = self.anno
            && anno != ANNO_1800
        {
            return Err(ModInfoError::UnsupportedAnno(anno));
        }
        if self.mod_id.trim().is_empty() {
            return Err(ModInfoError::EmptyModId);
        }
        validate_version(&self.version)?;
        validate_localized("Category", &self.category, true)?;
        validate_localized("ModName", &self.mod_name, true)?;
        if let Some(description) = &self.description {
            validate_localized("Description", description, true)?;
        }
        for issue in &self.known_issues {
            validate_localized("KnownIssues", issue, false)?;
        }
        validate_id_list("ModDependencies", &self.mod_dependencies)?;
        validate_id_list("LoadAfterIds", &self.load_after_ids)?;
        validate_id_list("DeprecateIds", &self.deprecate_ids)?;
        validate_id_list("IncompatibleIds", &self.incompatible_ids)?;
        if include_dlc_errors {
            let mut seen_dlcs: Vec<&str> = Vec::new();
            for dependency in &self.dlc_dependencies {
                let dlc = dependency.dlc.trim();
                if dlc.is_empty() {
                    return Err(ModInfoError::EmptyDlc);
                }
                if seen_dlcs.contains(&dlc) {
                    return Err(ModInfoError::DuplicateDlc(dlc.to_owned()));
                }
                seen_dlcs.push(dlc);
                if dependency.dependant == DlcDependant::Invalid {
                    return Err(ModInfoError::InvalidDlcDependant {
                        dlc: dlc.to_owned(),
                        value: dependency.raw_dependant.clone().unwrap_or_default(),
                    });
                }
            }
        }
        if let Some(development) = &self.development {
            validate_id_list("Development.Dependencies", &development.dependencies)?;
            validate_id_list("Development.Bundle", &development.bundle)?;
            if let Some(path) = &development.deploy_path
                && path.trim().is_empty()
            {
                return Err(ModInfoError::EmptyEntry {
                    field: "Development.DeployPath",
                    key: "path".to_owned(),
                });
            }
        }
        for declaration in &self.guid_ranges {
            match declaration {
                GuidRangeDeclaration::Name(name) if name.trim().is_empty() => {
                    return Err(ModInfoError::InvalidGuidRange(
                        "reservation name must not be empty".to_owned(),
                    ));
                }
                GuidRangeDeclaration::Range { start, end, owner } => {
                    if owner.trim().is_empty() {
                        return Err(ModInfoError::InvalidGuidRange(
                            "reservation name must not be empty".to_owned(),
                        ));
                    }
                    if start > end {
                        return Err(ModInfoError::InvalidGuidRange(format!(
                            "range start {start} is greater than end {end}"
                        )));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A copy without unknown localized language keys. `mods check` reports
    /// those as warnings and validates the rest of the copy again, so a second
    /// fault is not hidden behind the warning.
    pub(crate) fn without_unknown_languages(&self) -> Self {
        fn retain_known(value: &mut LocalizedText) {
            value.0.retain(|language, _| {
                language == "English" || ANNO_1800_LANGUAGE_KEYS.contains(&language.as_str())
            });
        }
        let mut cleaned = self.clone();
        retain_known(&mut cleaned.category);
        retain_known(&mut cleaned.mod_name);
        if let Some(description) = &mut cleaned.description {
            retain_known(description);
        }
        for issue in &mut cleaned.known_issues {
            retain_known(issue);
        }
        cleaned
    }

    /// Top-level JSON keys not documented for Anno 1800 (the loader and the
    /// `annomod` CLI report unknown properties as warnings).
    pub fn unknown_top_level_fields(json: &str) -> Result<Vec<String>, ModInfoError> {
        Ok(Self::unknown_fields(json)?
            .into_iter()
            .filter(|path| !path.contains('.') && !path.contains('['))
            .collect())
    }

    /// Unknown properties anywhere the 2026 modinfo schema disallows them:
    /// top-level keys, `Development` fields and `DLCDependencies[]` entry
    /// fields. Returned paths use dotted/indexed notation
    /// (`FutureField`, `Development.Future`, `DLCDependencies[0].Extra`).
    /// Unknown localized-language keys are reported separately as metadata
    /// errors by [`Self::validate`].
    pub fn unknown_fields(json: &str) -> Result<Vec<String>, ModInfoError> {
        let json = without_jsonc_comments(strip_bom(json));
        let value: serde_json::Value =
            serde_json::from_str(&json).map_err(|error| ModInfoError::Json(error.to_string()))?;
        let Some(object) = value.as_object() else {
            return Ok(Vec::new());
        };
        let mut unknown = Vec::new();
        for (key, child) in object {
            if !KNOWN_TOP_LEVEL_FIELDS.contains(&key.as_str()) {
                unknown.push(key.clone());
                continue;
            }
            match key.as_str() {
                "Development" => {
                    if let Some(development) = child.as_object() {
                        for field in development.keys() {
                            if !DEVELOPMENT_FIELDS.contains(&field.as_str()) {
                                unknown.push(format!("Development.{field}"));
                            }
                        }
                    }
                }
                "DLCDependencies" => {
                    if let Some(items) = child.as_array() {
                        for (index, item) in items.iter().enumerate() {
                            if let Some(entry) = item.as_object() {
                                for field in entry.keys() {
                                    if !DLC_DEPENDENCY_FIELDS.contains(&field.as_str()) {
                                        unknown.push(format!("DLCDependencies[{index}].{field}"));
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(unknown)
    }

    /// Warnings for invalid DLC declarations in raw `modinfo.json` text
    /// (`annomod check`: "Invalid DLC declaration" → Warning): non-array
    /// `DLCDependencies`, non-object entries, missing/wrong-typed `DLC` or
    /// `Dependant`, unknown Anno 1800 DLC identifiers (including Anno 117-only
    /// DLCs), invalid `Dependant` values, empty DLC names and duplicate DLCs.
    pub fn dlc_declaration_warnings(json: &str) -> Result<Vec<String>, ModInfoError> {
        let json = without_jsonc_comments(strip_bom(json));
        let value: serde_json::Value =
            serde_json::from_str(&json).map_err(|error| ModInfoError::Json(error.to_string()))?;
        let Some(object) = value.as_object() else {
            return Ok(Vec::new());
        };
        let Some(raw) = object.get("DLCDependencies") else {
            return Ok(Vec::new());
        };
        let mut warnings = Vec::new();
        let items = match raw {
            serde_json::Value::Array(items) => items,
            serde_json::Value::Null => return Ok(warnings),
            _ => {
                warnings.push("DLCDependencies must be an array".to_owned());
                return Ok(warnings);
            }
        };
        let mut seen: Vec<String> = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let Some(entry) = item.as_object() else {
                warnings.push(format!(
                    "DLCDependencies[{index}] must be an object with DLC and Dependant"
                ));
                continue;
            };
            match entry.get("DLC") {
                Some(serde_json::Value::String(text)) => {
                    let dlc = text.trim();
                    if dlc.is_empty() {
                        warnings.push(format!("DLCDependencies[{index}].DLC must not be empty"));
                    } else {
                        if !is_anno_1800_dlc(dlc) {
                            warnings.push(format!(
                                "DLCDependencies[{index}].DLC {dlc:?} is not a documented Anno 1800 DLC identifier"
                            ));
                        }
                        if seen.iter().any(|known| known == dlc) {
                            warnings
                                .push(format!("DLCDependencies[{index}] duplicates DLC {dlc:?}"));
                        } else {
                            seen.push(dlc.to_owned());
                        }
                    }
                }
                Some(_) => warnings.push(format!("DLCDependencies[{index}].DLC must be a string")),
                None => warnings.push(format!("DLCDependencies[{index}] is missing DLC")),
            }
            match entry.get("Dependant") {
                Some(serde_json::Value::String(text))
                    if matches!(
                        text.as_str(),
                        "required" | "partly" | "atLeastOneRequired"
                    ) => {}
                Some(serde_json::Value::String(text)) => warnings.push(format!(
                    "DLCDependencies[{index}].Dependant {text:?} is invalid; expected required, partly or atLeastOneRequired"
                )),
                Some(_) => warnings.push(format!(
                    "DLCDependencies[{index}].Dependant must be a string"
                )),
                None => warnings.push(format!("DLCDependencies[{index}] is missing Dependant")),
            }
        }
        Ok(warnings)
    }
}

fn validate_version(version: &str) -> Result<(), ModInfoError> {
    let parts: Vec<&str> = version.split('.').collect();
    let valid = (parts.len() == 2 || parts.len() == 3)
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    if valid {
        Ok(())
    } else {
        Err(ModInfoError::InvalidVersion(version.to_owned()))
    }
}

fn validate_localized(
    field: &'static str,
    value: &LocalizedText,
    require_english: bool,
) -> Result<(), ModInfoError> {
    if require_english && !value.0.contains_key("English") {
        return Err(ModInfoError::MissingEnglish { field });
    }
    for language in value.0.keys() {
        if language != "English" && !ANNO_1800_LANGUAGE_KEYS.contains(&language.as_str()) {
            return Err(ModInfoError::UnknownLanguage {
                field,
                key: language.clone(),
            });
        }
    }
    Ok(())
}

fn validate_id_list(field: &'static str, ids: &[String]) -> Result<(), ModInfoError> {
    if ids.iter().any(|id| id.trim().is_empty()) {
        return Err(ModInfoError::EmptyEntry {
            field,
            key: "list".to_owned(),
        });
    }
    Ok(())
}
