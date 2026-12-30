//! The Development block

use super::*;

/// Default `Development.DeployPath` / `out` value documented by the loader.
pub const DEFAULT_DEVELOPMENT_DEPLOY_PATH: &str = "${annoMods}/${modName}";

/// `Development` authoring settings (Anno 117 & 1800; used by VS Code and
/// `annomod build`, not by the game loader).
///
/// Current form:
/// `{ "Dependencies": [], "DeployPath": "${annoMods}/${modName}", "Bundle": [] }`.
/// Deprecated aliases `OptionalDependencies`, `out` and `bundle` are merged
/// into this object on parse; serialization emits only the current names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Development {
    /// Mods used for patch analysis and GUID references.
    #[serde(
        rename = "Dependencies",
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub dependencies: Vec<String>,
    /// Deployment path; default `${annoMods}/${modName}`.
    #[serde(
        rename = "DeployPath",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub deploy_path: Option<String>,
    /// Mod folders or ZIP URLs included as sub-mods during builds.
    #[serde(
        rename = "Bundle",
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub bundle: Vec<String>,
}

impl Development {
    pub fn with_dependencies<I, S>(mut self, ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.dependencies = ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_deploy_path(mut self, path: impl Into<String>) -> Self {
        self.deploy_path = Some(path.into());
        self
    }

    pub fn with_bundle<I, S>(mut self, entries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.bundle = entries.into_iter().map(Into::into).collect();
        self
    }

    /// Effective deployment path (`${annoMods}/${modName}` when unset).
    pub fn deploy_path_or_default(&self) -> &str {
        self.deploy_path
            .as_deref()
            .unwrap_or(DEFAULT_DEVELOPMENT_DEPLOY_PATH)
    }

    /// Expand `DeployPath` for a build: `${annoMods}` becomes `anno_mods`
    /// (VS Code configured mods folder or `annomod --output`) and `${modName}`
    /// becomes `[Category] ModName` using the English metadata.
    pub fn expand_deploy_path(
        &self,
        anno_mods: &str,
        category_english: &str,
        mod_name_english: &str,
    ) -> String {
        let mod_name = format!("[{category_english}] {mod_name_english}");
        self.deploy_path_or_default()
            .replace("${annoMods}", anno_mods)
            .replace("${modName}", &mod_name)
    }
}
