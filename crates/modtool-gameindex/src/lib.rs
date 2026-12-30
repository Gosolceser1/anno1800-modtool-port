//! Engine semantics layer for Anno 1800 game data:
//!
//! * [`filedb_index`] — streaming parser for `maindata/file.db` (FileDB v3),
//!   the VFS resolution built on it (including `.a7m|member` virtual paths),
//!   and byte reading from archives / resident buffers.
//! * [`templates`] / [`properties`] — loaders for `templates.xml` and
//!   `properties.xml` (`DefaultValues`, `DefaultContainerValues`).
//! * [`values`] — effective value computation (inheritance, defaults,
//!   `VectorElement/InheritedIndex`, scenario overlays).
//! * [`scenario`] — scenario overlay merging (`ScenarioBaseAssetGUID`,
//!   `DeletedBaseAssetGUID`, layer precedence) and the merged asset catalog.
//! * [`text`] — `TextOverride` / localized-name resolution.
//! * [`database`] — [`database::AssetDatabase`], tying the pieces together.
//! * [`checksum`] — dependency-free MD5 used to validate the reference hash.
//!
//! The README in this crate documents confirmed vs inferred semantics,
//! deviations from the old C#/AutoIt tools, and open gaps.

pub mod checksum;
pub mod database;
pub mod filedb_index;
pub mod properties;
pub mod scenario;
pub mod templates;
pub mod text;
pub mod values;

pub use database::{AssetDatabase, DatabaseError};
pub use filedb_index::{
    ArchiveFile, FileDbFooter, FileDbIndex, FileEntry, IndexError, IndexStats, ReferenceCheck,
    ReferenceValidation, ResidentBuffer, VfsStatus,
};
pub use properties::{ContainerDefaults, PropertyDefaults};
pub use scenario::{
    LayerId, LayerStats, LayerSummary, MergeStats, MergedAsset, MergedCatalog, ScenarioLayer,
    StartRule, build_catalog, summarize_layer,
};
pub use templates::{TemplateCatalog, TemplateDef};
pub use text::{
    CategoryResolution, TextCatalog, TextIdSource, TextLoadError, TextResolution,
    resolve_asset_text, resolve_building_category, resolve_effective_text,
};
pub use values::{EffectiveAsset, Element, Value};
