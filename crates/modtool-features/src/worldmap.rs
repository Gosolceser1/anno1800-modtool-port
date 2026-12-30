//! AutoIt world-map / Sessions editor backend, ported from the recovered 5.5
//! source (`_research/autoit/AssetEditor.decoded.au3`, SHA-256
//! `0D2723C6…EF22F716`).
//!
//! The module ports the **data, XML, file, model and controller logic** of the
//! world-map editor. Win32 painting, widget creation and the modal event loop
//! live in the GUI crate (`modtool-gui::worldmap_app`); the 7-Zip session-set
//! load/save (`BTSAVESET`/`BTLOADSET`) remains unported there (honest
//! notices), and the dead `CROPSESSIONSHOT` dialog is ported natively in
//! `modtool-gui::cropsession_ui`. See [GUI-only remainder](#gui-only-remainder).
//!
//! # What the original editor edits
//!
//! * `mods/[Sessions] ModTool/data/graphics/ui/3d_objects/world_map/world_map_01.fc`
//!   is an Anno *FC* text file: `<DummyRoot>` (session dummy groups with one
//!   `Dummies/i` per session), `<IdCounter>` and `<SplineData>` (interleaved
//!   `<k>`/`<v>` pairs; `<v>` holds `ControlPoints`, `ApproximationPoints`,
//!   `ApproximationMapping`). Raw `ApproximationMapping` blocks use the
//!   `CDATA[<int32 length><bytes>]` dialect, which is not well-formed XML.
//!   The original called `FileDBReader.exe fctohex` to wrap the file in
//!   `<Content>` and hex-encode the binary blocks, edited
//!   `world_map_01.xml`, and called `hextofc` to write the `.fc` back.
//!   [`fc_to_xml_bytes`] / [`xml_to_fc_bytes`] port that conversion in-process
//!   (FileDBReader `FcFileHelper.cs`), so no external tool is needed.
//! * `mods/[Sessions] ModTool/data/config/export/main/asset/assets.xml` is a
//!   `<ModOps>` file describing the custom session assets (session, map
//!   template, icons, texts, transfer data, key binding, session switch list).
//! * `mods/[Sessions] ModTool/data/config/gui/texts_*.xml` hold the session
//!   and key-binding labels; `data/modgraphics/*.png` the session icons;
//!   `data/sessions/maps/<clean>/<clean>.{a7t,a7te,a7tinfo}` the map files.
//! * `res/Sessions/<Region>/` supplies map layouts for new sessions and
//!   `res/Sessions/<Region>_ui/` the UI images.
//!
//! The C# `AssetFix.exe` world-map commands called by the AutoIt editor are
//! already ported in [`modtool_tools::worldmap`] (`fixWorldMap`,
//! `deleteWorldMap`, `readSplines`, `replaceSplines`, `CalcZ`). This module
//! calls those helpers in-process instead of spawning `AssetFix.exe`, and adds
//! the AutoIt-level model/controller around them.
//!
//! # Function map (AutoIt 5.5 line ranges)
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `REFRESHCONNECTS` | 76690–76739 | [`refresh_connects`], [`WorldMapEditor::connections`], [`WorldMapEditor::select_session`] |
//! | `WMDRAW` | 76740–76770 | [`build_draw_plan`], [`worldmap_route_points`], [`draw_worldmap_routes`], [`WorldMapEditor::route`], geometry helpers |
//! | `SESSIONMENUS` | 76771–76786 | [`session_menu_items`] |
//! | `GETSPLINESNUM` (dead in 5.5) | 76787–76807 | [`get_splines_num`] |
//! | `CHECKALIENSESSIONS` | 76808–76831 | [`find_alien_sessions`], [`disable_alien_sessions`] (prompt is GUI-only) |
//! | `GETSESSIONREGION` | 76832–76843 | [`get_session_region`], [`WorldMapEditor::session_region`] |
//! | `WORLDMAPPER` | 76844–77468 | [`WorldMapEditor`] (`open`, `select_session`, `select_connection`, `add_route_point`, `delete_route_points`, `reduce_route`, `clear_route`, `save_route`, `add_session`, `delete_session`, `rename_session`, `set_replace_trelawney`, `reset_all_custom_sessions`, `close`) |
//! | `GETDISTANCE` | 77469–77473 | [`get_distance`] |
//! | `GETDURATION` | 77474–77476 | [`get_duration`] |
//! | `GETDIRECTION` | 77477–77490 | [`get_direction`] |
//! | `REMOVESESSION` | 77491–77551 | [`remove_session`], [`WorldMapEditor::delete_session`] |
//! | `CREATESESSION` | 77552–77849 | [`create_session`], [`WorldMapEditor::add_session`] |
//! | `GUICTRLSETONTOP` (dead in 5.5) | 77850–77854 | GUI-only; documented below |
//! | `CALCX` | 77855–77857 | [`calc_x`] |
//! | `RECALCX` | 77858–77860 | [`recalc_x`] |
//! | `CALCZ` | 77861–77863 | [`calc_z`] |
//! | `RECALCZ` | 77864–77866 | [`recalc_z`] |
//! | `NEWSESSIONFILL` | 77867–77878 | [`new_session_fill`], [`NewSessionDialog`] |
//! | `CROPSESSIONSHOT` (dead in 5.5) | 77879–77986 | [`session_shot_crop`] geometry + native F61 dialog in `modtool-gui::cropsession_ui` (not yet hooked into `worldmap_app`) |
//! | `GETSESSIONNAME` | 77987–78155 | [`SessionNameCatalog`], [`NewSessionDialog`], [`layout_preview`] |
//!
//! # Route pixel renderer (`WMDRAW`, 76740–76770)
//!
//! [`draw_worldmap_routes`] paints the route polyline and the selected-node
//! marker into a top-down RGBA8 image buffer using the original pens:
//! [`WMDRAW_LINE_PEN_ARGB`] (`0x80FFFFFF`, width 2, semi-transparent white)
//! and [`WMDRAW_SELECT_PEN_ARGB`] (`0xFF80FF80`, width 2, opaque light green -
//! the signed AutoIt values `-2130706433` and `-8323200` cast with `as u32`).
//! Blending is straight-alpha SourceOver, so the line pen alpha-composites
//! over the decoded map picture. [`worldmap_route_points`] converts the
//! list-view rows (`x`/`z` text) through `RECALCX`/`RECALCZ` plus the
//! `(10, 50)` picture offset ([`MAP_PICTURE_OFFSET_X`],
//! [`MAP_PICTURE_OFFSET_Y`]); [`build_draw_plan`] remains the float-precision
//! geometry model.
//!
//! `WMDRAW`'s `$ERASE <> 0` branch (reset the picture to `res\WorldMap.jpg`
//! via `GUICtrlSetImage` and show the flag controls, 76744–76750) and the
//! GDI+ window drawing are implemented in `modtool-gui::worldmap_app`: it
//! decodes `res/WorldMap.jpg` once with `icon_ui::decode_image`, calls
//! [`draw_worldmap_routes`] on the RGBA base and uploads the result with
//! `NativeForm::set_image_rgba("$WMPIC", ...)`; [`build_draw_plan`] remains
//! the float-precision geometry model. The renderer here only draws the
//! overlay pixels and clips safely to the supplied image bounds.
//!
//! # Deliberate deviations (fixed AutoIt/C# defects)
//!
//! 1. **`AssetFix -w` / `-d` / `-l` / `-s` are in-process.** The C# port
//!    already fixes null/number crashes; `deleteWorldMap` now removes the whole
//!    `<v>` record instead of leaving an unnamed orphan (C# removed only its
//!    `<Name>` child), malformed `splines.txt` is validated, and
//!    `replaceSplines` uses direct DOM lookups instead of interpolating names
//!    into XPath. This module inherits those fixes.
//! 2. **Auto-reverse on an asymmetric route no longer crashes.** Most bundled
//!    splines are one-directional. With "Auto-reverse route" checked (the
//!    default), the C# `replaceSplines` dereferenced a missing
//!    `TO_FROM/ControlPoints` and crashed; AutoIt still reported "Success.".
//!    [`WorldMapEditor::save_route`] now creates the missing reverse `<v>/<k>`
//!    spline (clone of the forward record, reversed by the spline writer,
//!    fresh `Id`, `IdCounter` updated) and reports `reverse_created`. The
//!    binary `ApproximationMapping` is copied from the forward record because
//!    the legacy tools never regenerated it; see the gaps section.
//! 3. **Saving an empty route is rejected.** `BTSAVE` with no route points
//!    emptied a spline's `ControlPoints`/`ApproximationPoints`; the port
//!    requires at least one point and a valid spline name, and validates all
//!    coordinates before writing. (The legacy code also saved a route with no
//!    connection selected, which crashed `AssetFix`.)
//! 4. **Stale world-map keys are matched exactly.** `fixWorldMap` and
//!    `deleteWorldMap` use `String.Contains(guid)`, so GUID `180023` would also
//!    match `1800235`; the C# port and this module match the `FROM_TO` tokens /
//!    group name exactly.
//! 5. **`NEWSESSIONFILL` / `GETSESSIONNAME` no longer mutate `res/`.** The
//!    original copied the chosen layout over `res/Sessions/<Region>/<Region>.*`
//!    (`FileCopy(..., 1)`) and later `CREATESESSION` copied those files. The
//!    port keeps the chosen layout in [`NewSessionSelection::layout`] and
//!    copies the layout files directly; read-only resources are untouched.
//!    Region directory casing is normalised (`Moderate`, `Colony01`, `Arctic`,
//!    `Africa`).
//! 6. **Enbesa (Africa) template.** `CREATESESSION`'s `Else` branch emitted
//!    `SessionModerate` for `africa`; the real Enbesa session (`112132`) uses
//!    `SessionSouthAmerica`. [`SessionRegion::template_name`] maps Africa to
//!    `SessionSouthAmerica` and the map type to `Corners` as before.
//! 7. **Duplicate/empty session names.** `CLEANSTRING` maps disallowed
//!    characters to `_`, so names like `"???"` or duplicates could overwrite an
//!    existing session folder and its icons. Creating/renaming now requires a
//!    non-blank name with at least one ASCII alphanumeric character and rejects
//!    a clean-name collision with another session.
//! 8. **New session positions** are stored with six decimals (the precision
//!    used by the bundled dummies) instead of AutoIt's 15-digit numeric string
//!    conversion; durations/directions still use the full-precision
//!    `CALCX`/`CALCZ` values. The stored coordinates are parsed for later
//!    durations.
//! 9. **All known sessions are used for transfer data.** `CREATESESSION`
//!    iterated the currently visible `$WMFLAGS` list, so with "Show other"
//!    active it only used the hidden "other" list. The port uses every *known*
//!    session row from the model (excluding the new session), as intended.
//! 10. **Wrong comment target.** When adding the new session to each existing
//!    session's `TransferData`, `CREATESESSION` wrote the *existing* session's
//!    name as the comment on the new-session item (source 77746). The port
//!    comments it with the new session's name.
//! 11. **Texts are synchronised on create.** `CREATESESSION` copied
//!    `texts_german.xml` to the other languages without the overwrite flag, so
//!    after the first session the new labels never reached the other language
//!    files. Create/rename/remove now rewrite all 13 language files.
//! 12. **Rename updates the key-binding label too.** The original `BTRENAME`
//!    only updated the session label and left `""Old name"" betreten`
//!    untouched (and only in `texts_german.xml`). [`WorldMapEditor::rename_session`]
//!    updates both labels in every language. File/asset clean names stay as
//!    created, so icon/template paths remain valid.
//! 13. **Remove cleans renamed sessions and switch/keybind entries.** The
//!    original computed paths from the *current* display name (so a renamed
//!    session leaked its files), and after `//ModOp[@GUID="140011"]` was rebuilt
//!    by a later create it lacked a stale `LeavingSession` cleanup until then.
//!    [`remove_session`] resolves all clean names from the mod asset
//!    (`TemplateFilename`, `IconFilename`), removes the session/keymap/key
//!    binding ModOps and rebuilds the session-switch list from the remaining
//!    sessions. The key-binding ModOp is removed via `Item/Text='<keymap>'`
//!    as in the original (it also matches that item). The handler's obsolete
//!    `mods/[Session] <clean current display name>` cleanup is performed by
//!    [`WorldMapEditor::delete_session`] and reported in
//!    [`DeleteSessionReport::removed_legacy_mods`].
//! 14. **`BTRESET` clears the in-memory state too.** The controller reloads the
//!    base `.fc`/`.ok`, drops all custom names/text entries and clears the
//!    selection, so the next open does not see stale names.
//! 15. **Waypoint reduction fixed.** `BTREDUCE` and the `>64` reduction loop
//!    deleted items while iterating with shifting indexes, producing an
//!    irregular subset. [`halve_route`] keeps the first and last point and
//!    every second interior point, and reduces until at most 64 points
//!    (`G_REDUCE_SPLINES`). Endpoints are always kept.
//! 16. **Coordinate parsing is validated.** `WMDRAW`, transfer durations and
//!    spline reads validate numeric text; missing/non-numeric coordinates
//!    return a structured error instead of AutoIt's `""` arithmetic (`0`).
//! 17. **`GETDIRECTION` is intentionally preserved.** Retail `TransferData`
//!    confirms its convention: from Old World (`180023`, x −0.80/z −0.34) to
//!    New World (`180025`, x 16.13/z 10.54) is `SouthWest`; increasing x is
//!    named west and increasing z named south. Equality falls into
//!    `North`/`East`, exactly as the original.
//! 18. **`GETDURATION` formula preserved as legacy.** It is
//!    `100 * Int(100 * EuclideanDistance)` retuned to `%d` text; it does not
//!    reproduce the hand-authored base-game values (e.g. 202800 vs retail
//!    270000 for 180023→180025). No evidence-backed replacement formula exists,
//!    so it is preserved and documented as an approximation, not "fixed".
//! 19. **`CHECKALIENSESSIONS` is split.** [`find_alien_sessions`] only detects;
//!    the GUI asks the confirmation question, then [`disable_alien_sessions`]
//!    renames mods that actually contain session maps to `-<name>` (a free
//!    `-<name>.<NNNN>` suffix is used if that name exists, instead of an
//!    unchecked `DirMove`).
//! 20. **Session name randomness** uses a seeded SplitMix64 helper
//!    ([`random_session_name`]) with the same "pick an unused name" rule and a
//!    bounded retry budget instead of a 1-second timer and `Random()`.
//! 21. **Crop geometry (`CROPSESSIONSHOT`, dead).** This module exposes the
//!    crop rectangle as data ([`session_shot_crop`]); the dead screen-capture
//!    dialog is ported natively as F61 in `modtool-gui::cropsession_ui`
//!    (capture, 268×268 resize, region/layout selection, preview replace;
//!    not yet hooked into `worldmap_app.rs`). `GUICTRLSETONTOP` (dead) has no
//!    backend effect.
//! 22. **Session-set `.7z` save/load** (`BTSAVESET`/`BTLOADSET`) remains
//!    unported (`worldmap_app.rs` shows honest not-ported notices); this
//!    module does not invoke 7-Zip.
//! 23. **Discarding changes is now complete.** The legacy close handler only
//!    restored `.fc.last`/`assets.xml.last`; after a delete that left the
//!    restored asset pointing at deleted map/icon files, and after an add it
//!    left created files orphaned (and renamed labels in the text files).
//!    [`WorldMapEditor::close`] with `save_changes = false` now also restores
//!    the pre-open text files, removes files created by the session (or
//!    layout/Trelawney copy) and writes back files deleted by a session
//!    delete, and resets the in-memory names/model accordingly.
//! 24. **`WMDRAW` pixel rasterization is analytic.** The original GDI+
//!    `DrawLine`/`DrawEllipse` calls are replaced by pure pixel logic:
//!    width-2 flat-capped lines and a width-2 elliptical outline (the 4×4
//!    marker box has radius 2 around the selected point) with linear
//!    anti-aliased coverage and clipped to the image; edge pixels may differ
//!    slightly from GDI+'s subpixel rasterizer. The width-2 marker stroke is
//!    centred on the outline, so its anti-aliased ring extends up to 1.5 px
//!    from the radius-2 ellipse (slightly outside the nominal 4×4 box, as
//!    GDI+ pen width does). Zero-length segments draw nothing. Route rows are
//!    rounded to the nearest pixel by [`worldmap_route_points`].
//!
//! # Gaps / limitations
//!
//! * `ApproximationMapping` (binary CDATA) and `SegmentLength` are not
//!    regenerated by the legacy `replaceSplines`; the port preserves them
//!    verbatim. A newly created reverse spline copies the forward mapping.
//!    This matches the old tools' observable output (mapping remained stale on
//!    every route edit) but may not be what the game expects for a brand-new
//!    reverse route.
//! * Route points are written with the hard-coded `y = -0.181641` from
//!    `BTSAVE`; control points loaded from a spline with another `y` lose it if
//!    the route is saved (legacy behaviour).
//! * Spline writer uses `AssetFix`'s variant: reversed `ControlPoints` and
//!    `ApproximationPoints` both walk the input backwards.
//! * `GETSESSIONREGION` only knows regions of sessions defined in the mod
//!    asset. Base-game sessions have no `ModOp` there; the legacy fallback map
//!    (180023/110934 moderate, 180045 arctic, 180025 colony01, 112132 africa)
//!    is applied for flag icons by [`flag_icon_for_session`].
//! * `res/Sessions/Trelawney` is copied only for the "Shrink Crown Falls"
//!    option; its map files are not otherwise validated.
//!
//! # GUI-only remainder
//!
//! The native world-map editor shell lives in `modtool-gui::worldmap_app`;
//! these pieces remain outside this backend module (and the noted gaps remain
//! in the GUI):
//!
//! * `WORLDMAPPER` widget creation (43 controls), the `WM_PAINT`/`WMDRAW`
//!    drawing calls, flag buttons/labels, list-view clicks/columns, mouse drag
//!    handling (Ctrl+drag route drawing is not wired in `worldmap_app.rs`;
//!    right-click session menu), cursor changes, tooltips, layered-window
//!    attributes, the message loop, prompts and `SHOWINFOMSG` messages.
//! * [`build_draw_plan`] returns the polyline and selected-point marker in
//!    the same map-pixel space as `WMDRAW`, and [`draw_worldmap_routes`]
//!    rasterizes them into an RGBA8 buffer; `worldmap_app.rs` decodes
//!    `res/WorldMap.jpg`, calls the renderer and uploads the image with
//!    `NativeForm::set_image_rgba("$WMPIC", ...)`, resetting the base map and
//!    re-showing the flag slots for `$ERASE <> 0`.
//! * `SESSIONMENUS` menu creation and icons: [`session_menu_items`] supplies
//!    actions/labels/enabled state.
//! * `NEWSESSIONFILL` list-view population and image preview:
//!    [`new_session_fill`] / [`NewSessionDialog`] / [`layout_preview`] supply
//!    the names and file paths.
//! * `GETSESSIONNAME` dialog/painting/radio handling: [`NewSessionDialog`]
//!    models the name, region, layout, trader checkboxes and key shortcut;
//!    `worldmap_app.rs` currently uses a plain name/region prompt (the full
//!    layout-preview/trader/key dialog is not ported).
//! * `CROPSESSIONSHOT` screen capture, resize, BMP save and dialog: ported
//!    natively as F61 in `modtool-gui::cropsession_ui` using the
//!    [`session_shot_crop`] geometry (not yet hooked into `worldmap_app.rs`).
//! * `BTSAVESET`/`BTLOADSET` 7-Zip packaging remains unported (honest
//!    not-ported notices in `worldmap_app.rs`); `BTSAVE`'s external AssetFix
//!    call is now in-process.
//! * `GUICTRLSETONTOP` (dead Win32 z-order helper): no Rust backend.

#![allow(clippy::doc_lazy_continuation)]
#![allow(clippy::doc_overindented_list_items)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::{Document, NodeId};
use modtool_mods::{Guid, GuidError, GuidRegistry};
use modtool_tools::common::{
    copy_tree, csharp_inner_text, import_children, read_document, write_atomic,
};
use modtool_tools::pretty::save_pretty;
use modtool_tools::worldmap::{
    DeleteWorldMapReport, FixWorldMapReport, ReplaceSplinesReport, SplineVariant, delete_world_map,
    fix_world_map, read_splines, replace_splines_in_document,
};
use modtool_tools::xpath;

use crate::buildmenu::{NameTable, clean_string};
use crate::research::{
    ResearchError, autoit_int, xml_comment_text, xml_delete_nodes, xml_escape_text,
    xml_select_value,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Mod folder name (`[Sessions] ModTool`).
pub const SESSIONS_MOD_FOLDER: &str = "[Sessions] ModTool";
/// World-map directory relative to `[Sessions] ModTool`.
pub const WORLD_MAP_DIR_REL: &str = "data/graphics/ui/3d_objects/world_map";
/// FC text file name.
pub const WORLD_MAP_FC: &str = "world_map_01.fc";
/// Converted XML file name (created while the editor is open).
pub const WORLD_MAP_XML: &str = "world_map_01.xml";
/// Untouched copy used by "Delete ALL custom sessions".
pub const WORLD_MAP_OK: &str = "world_map_01.ok";
/// `$G_ASSETXML` relative to the session mod folder.
pub const ASSET_XML_REL: &str = "data/config/export/main/asset/assets.xml";
/// German text asset relative to the session mod folder.
pub const TEXTS_GERMAN_REL: &str = "data/config/gui/texts_german.xml";
/// Session maps relative to the session mod folder.
pub const SESSIONS_MAPS_REL: &str = "data/sessions/maps";
/// Mod graphics relative to the session mod folder.
pub const MODGRAPHICS_REL: &str = "data/modgraphics";
/// ModTool tag marker.
pub const MODTOOL_TAG: &str = "modtool.tag";
/// `$G_BASEGUIDLOWEST`: a session GUID is custom when `>=` this value.
pub const BASE_GUID_LOWEST: u32 = 1_400_000_000;
/// First GUID tried by `GETFREEGUID("1999807000")` for new sessions.
pub const SESSION_GUID_BASE: u32 = 1_999_807_000;
/// The four map-picture coordinates used by `WMDRAW` (source 76753/76754).
pub const MAP_PICTURE_WIDTH: i32 = 1024;
/// Map picture height.
pub const MAP_PICTURE_HEIGHT: i32 = 800;
/// Map picture left offset inside the world-map window.
pub const MAP_PICTURE_OFFSET_X: i32 = 10;
/// Map picture top offset inside the world-map window.
pub const MAP_PICTURE_OFFSET_Y: i32 = 50;
/// `WorldMap.jpg` (`$APPRES & "WorldMap.jpg"`).
pub const MAP_PICTURE_FILE: &str = "WorldMap.jpg";

/// The hard-coded spline `y` used when saving a route (source 77413).
pub const SPLINE_Y: &str = "-0.181641";

/// Anchor GUID of the session asset ModOp (`Type="addNextSibling"`).
pub const SESSION_ANCHOR_GUID: &str = "180014";
/// Anchor GUID of the map-template asset ModOp and the Crown Falls replacement.
pub const MAP_TEMPLATE_ANCHOR_GUID: &str = "110933";
/// GUID of the `SessionSwitch` add ModOps (`Type="add"`).
pub const SESSION_SWITCH_ANCHOR_GUID: &str = "140011";
/// First `SessionSwitch` loaded-good ID.
pub const SESSION_SWITCH_LOADED_GOOD: &str = "535";
/// First `SessionSwitch` upgraded-good ID.
pub const SESSION_SWITCH_UPGRADED_GOOD: &str = "2524";
/// Fixed `SecondPartyMotivation` population.
pub const SECOND_PARTY_POPULATION: &str = "15000002";
/// Fixed `SecondPartyMotivation` amount.
pub const SECOND_PARTY_AMOUNT: &str = "300";
/// Fixed `SecondPartyReferenceUnlock` GUID.
pub const SECOND_PARTY_REFERENCE_UNLOCK: &str = "1010464";
/// Fixed `WorldMapSound/UIClickEvent`.
pub const WORLD_MAP_SOUND_EVENT: &str = "9818389";
/// Fixed session camera loop sequences.
pub const CAMERA_LOOP_SEQUENCE_1: &str = "11";
/// Second camera loop sequence.
pub const CAMERA_LOOP_SEQUENCE_2: &str = "10";
/// Region asset GUID for Arctic sessions.
pub const ARCTIC_REGION_GUID: &str = "160001";
/// Region asset GUID for Enbesa (`africa`) sessions.
pub const AFRICA_REGION_GUID: &str = "114327";
/// The fixed `MapTemplate/Name` is the cleaned session name; the original also
/// wrote `Name=session_name` in the session asset.
pub const SESSION_STANDARD_NAME: &str = "session_name";
/// Key-binding command prefix (`JumpToSession(<guid>)`).
pub const KEY_BINDING_COMMAND_PREFIX: &str = "TextSources.TextSourceRoots.Interface.JumpToSession";
/// Default keyboard shortcut in `GETSESSIONNAME` (source 78041).
pub const DEFAULT_SESSION_KEY: &str = "Keypad 7";
/// The first random-name entry added by the startup code (source 43068).
pub const DEFAULT_SESSION_NAME: &str = "Pogobuckel's Paradise";
/// `res/Sessions` relative to the app root.
pub const RES_SESSIONS_REL: &str = "res/Sessions";
/// `names.txt` in `res/Sessions`.
pub const SESSION_NAMES_FILE: &str = "names.txt";
/// Languages that receive copies of `texts_german.xml` (source 70097 etc.).
pub const TEXT_LANGUAGES: [&str; 12] = [
    "english",
    "brazilian",
    "chinese",
    "french",
    "italian",
    "japanese",
    "korean",
    "polish",
    "portuguese",
    "spanish",
    "taiwanese",
    "russian",
];

/// The six third-party trader choices of `GETSESSIONNAME` (source 78015–78016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraderOption {
    /// `Third_party_*` participant ID written to `FixedPreplacedParticipants`.
    pub id: &'static str,
    /// Checkbox label.
    pub label: &'static str,
}

/// Trader checkboxes in the exact `GETSESSIONNAME` / `CREATESESSION` order.
pub const SESSION_TRADERS: [TraderOption; 6] = [
    TraderOption {
        id: "Third_party_02_Blake",
        label: "Blake",
    },
    TraderOption {
        id: "Third_party_07_Jailor_Bleakworth",
        label: "Eli",
    },
    TraderOption {
        id: "Third_party_08_Kahina",
        label: "Kahina",
    },
    TraderOption {
        id: "Third_party_06_Nate",
        label: "Nate",
    },
    TraderOption {
        id: "Third_party_03_Pirate_Harlow",
        label: "Harlow",
    },
    TraderOption {
        id: "Third_party_05_Sarmento",
        label: "Sarmento",
    },
];

/// Base-game session region fallback used for flag images
/// (`WORLDMAPPER` source 77009–77020).
pub const BASE_SESSION_REGIONS: [(&str, &str); 5] = [
    ("180023", "moderate"),
    ("110934", "moderate"),
    ("180045", "arctic"),
    ("180025", "colony01"),
    ("112132", "africa"),
];

/// `flag_*.bmp` for a lower-case region key (source 77000–77019).
pub fn flag_icon_for_region(region_key: &str) -> &'static str {
    match region_key.to_ascii_lowercase().as_str() {
        "moderate" => "flag_moderate.bmp",
        "arctic" => "flag_arctic.bmp",
        "colony01" => "flag_colony01.bmp",
        "africa" => "flag_africa.bmp",
        _ => "flag.bmp",
    }
}

/// Flag image for a session row: first `GETSESSIONREGION`, then the legacy
/// base-session fallback map, else `flag.bmp`.
pub fn flag_icon_for_session(session_guid: &str, region: Option<&str>) -> &'static str {
    if let Some(region) = region
        && !region.trim().is_empty()
    {
        let icon = flag_icon_for_region(region);
        if icon != "flag.bmp" {
            return icon;
        }
    }
    for (guid, key) in BASE_SESSION_REGIONS {
        if guid == session_guid {
            return flag_icon_for_region(key);
        }
    }
    "flag.bmp"
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from the world-map / Sessions backend.
#[derive(Debug, thiserror::Error)]
pub enum WorldMapError {
    /// A filesystem operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Offending path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: io::Error,
    },
    /// `modtool-tools` failed (XML/XPath/world-map helper).
    #[error(transparent)]
    Tools(#[from] modtool_tools::common::ToolsError),
    /// The tolerant DOM rejected an edit.
    #[error(transparent)]
    Xml(#[from] modtool_core::asset_xml::XmlError),
    /// GUID allocation failed.
    #[error(transparent)]
    Guid(#[from] GuidError),
    /// A shared research XML helper failed.
    #[error(transparent)]
    Research(#[from] ResearchError),
    /// A required file or directory is missing.
    #[error("missing file: {0}")]
    MissingFile(PathBuf),
    /// A session GUID is not a custom session.
    #[error("session {0} is not a custom session (GUID below the mod range)")]
    NotCustomSession(String),
    /// A session GUID was not found in the current world map.
    #[error("session not found: {0}")]
    SessionNotFound(String),
    /// A spline name was not found in the world map.
    #[error("spline not found: {0}")]
    SplineNotFound(String),
    /// A new/renamed session would collide with an existing one.
    #[error("session name collision: {0}")]
    DuplicateSessionName(String),
    /// A map-picture coordinate lies outside the picture bounds.
    #[error("map coordinate ({x}, {z}) is outside 0..{width} x 0..{height}")]
    OutsideMap {
        /// Picture-relative x.
        x: i32,
        /// Picture-relative z.
        z: i32,
        /// Picture width.
        width: i32,
        /// Picture height.
        height: i32,
    },
    /// A coordinate could not be parsed as a number.
    #[error("invalid coordinate in {context}: {value:?}")]
    InvalidCoordinate {
        /// Field/file context.
        context: String,
        /// Raw value.
        value: String,
    },
    /// The FC `<->` XML conversion found malformed data.
    #[error("malformed FC data: {0}")]
    MalformedFc(String),
    /// A session asset file could not be created/modified.
    #[error("{0}")]
    Invalid(String),
}

fn io_error(path: &Path, source: io::Error) -> WorldMapError {
    WorldMapError::Io {
        path: path.to_path_buf(),
        source,
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

/// Paths used by the world-map / Sessions editor.
///
/// `game_dir` is the Anno 1800 install (`$GGANNOPATH`; its `mods` directory is
/// edited). `app_dir` is the extracted ModTool directory (`@ScriptDir`; `res`
/// and the session-set folder live there). The sorter prefix is `"_"` unless
/// `$G_MODTOOL_FIRST` is disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMapLayout {
    /// Anno install directory (`$GGANNOPATH`).
    game_dir: PathBuf,
    /// Extracted ModTool directory (`@ScriptDir`).
    app_dir: PathBuf,
    sorter_prefix: String,
}

impl WorldMapLayout {
    /// Build the layout from explicit game and app roots.
    pub fn new(game_dir: impl Into<PathBuf>, app_dir: impl Into<PathBuf>) -> Self {
        Self {
            game_dir: game_dir.into(),
            app_dir: app_dir.into(),
            sorter_prefix: "_".to_owned(),
        }
    }

    /// Override `SORTER()` (`"_"` or `""`).
    pub fn with_sorter(mut self, sorter_prefix: impl Into<String>) -> Self {
        self.sorter_prefix = sorter_prefix.into();
        self
    }

    /// Anno install directory (`$GGANNOPATH`).
    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    /// Extracted ModTool directory (`@ScriptDir`).
    pub fn app_dir(&self) -> &Path {
        &self.app_dir
    }

    /// `$G_MODTOOL_FIRST` sorter prefix.
    pub fn sorter_prefix(&self) -> &str {
        &self.sorter_prefix
    }

    /// `<game>/mods`.
    pub fn mods_dir(&self) -> PathBuf {
        self.game_dir.join("mods")
    }

    /// `<game>/mods/[Sessions] ModTool`.
    pub fn session_mod_dir(&self) -> PathBuf {
        self.mods_dir().join(SESSIONS_MOD_FOLDER)
    }

    /// The session mod's `assets.xml`.
    pub fn asset_path(&self) -> PathBuf {
        self.session_mod_dir().join(ASSET_XML_REL)
    }

    /// World-map directory inside the session mod.
    pub fn world_map_dir(&self) -> PathBuf {
        self.session_mod_dir().join(WORLD_MAP_DIR_REL)
    }

    /// `world_map_01.fc` path.
    pub fn fc_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_FC)
    }

    /// `world_map_01.xml` path (created while editing).
    pub fn xml_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_XML)
    }

    /// `world_map_01.ok` path (pristine copy).
    pub fn ok_path(&self) -> PathBuf {
        self.world_map_dir().join(WORLD_MAP_OK)
    }

    /// `world_map_01.fc.last` backup path.
    pub fn fc_backup_path(&self) -> PathBuf {
        self.world_map_dir().join(format!("{WORLD_MAP_FC}.last"))
    }

    /// `assets.xml.last` backup path.
    pub fn asset_backup_path(&self) -> PathBuf {
        self.asset_path().with_extension("xml.last")
    }

    /// `res/Sessions`.
    pub fn res_sessions_dir(&self) -> PathBuf {
        self.app_dir.join(RES_SESSIONS_REL)
    }

    /// `res/Sessions/[Sessions] ModTool` (bundled session mod template).
    pub fn res_session_mod_dir(&self) -> PathBuf {
        self.res_sessions_dir().join(SESSIONS_MOD_FOLDER)
    }

    /// `res/Sessions/names.txt`.
    pub fn session_names_file(&self) -> PathBuf {
        self.res_sessions_dir().join(SESSION_NAMES_FILE)
    }

    /// `res` directory.
    pub fn res_dir(&self) -> PathBuf {
        self.app_dir.join("res")
    }

    /// Session set directory (`$APPSETS`).
    pub fn session_sets_dir(&self) -> PathBuf {
        self.app_dir.join("Sessions")
    }

    /// `data/config/gui/texts_<language>.xml` inside the session mod.
    pub fn texts_path(&self, language: &str) -> PathBuf {
        self.session_mod_dir()
            .join("data/config/gui")
            .join(format!("texts_{language}.xml"))
    }

    /// `data/sessions/maps/<clean>/<clean>.<extension>` inside the session mod.
    pub fn session_map_path(&self, clean: &str, extension: &str) -> PathBuf {
        self.session_mod_dir()
            .join(SESSIONS_MAPS_REL)
            .join(clean)
            .join(format!("{clean}.{extension}"))
    }
}

// ---------------------------------------------------------------------------
// Regions
// ---------------------------------------------------------------------------

/// The four session regions supported by the editor (radio buttons 0–3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionRegion {
    /// Old World / `Moderate`.
    Moderate,
    /// New World / `Colony01`.
    Colony01,
    /// Arctic.
    Arctic,
    /// Enbesa / `Africa`.
    Africa,
}

impl SessionRegion {
    /// Radio order (`GETSESSIONNAME` default-region switch, source 78047–78064).
    pub const ALL: [SessionRegion; 4] =
        [Self::Moderate, Self::Colony01, Self::Arctic, Self::Africa];

    /// Case-normalised folder name under `res/Sessions` and the
    /// `GETSESSIONNAME` return string (`"Moderate"`, `"Colony01"`, `"Arctic"`,
    /// `"Africa"`).
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Moderate => "Moderate",
            Self::Colony01 => "Colony01",
            Self::Arctic => "Arctic",
            Self::Africa => "Africa",
        }
    }

    /// Lower-case key used by `GETSESSIONREGION` callers.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Moderate => "moderate",
            Self::Colony01 => "colony01",
            Self::Arctic => "arctic",
            Self::Africa => "africa",
        }
    }

    /// Radio label (`GT("Moderate")`, `GT("Colony01")`, `GT("Arctic")`,
    /// `GT("Africa")`).
    pub const fn label(self) -> &'static str {
        self.dir_name()
    }

    /// Session asset template (`CREATESESSION` source 77623–77631 with the
    /// Enbesa fix: `SessionSouthAmerica`, matching retail session 112132).
    pub const fn template_name(self) -> &'static str {
        match self {
            Self::Moderate => "SessionModerate",
            Self::Colony01 => "SessionSouthAmerica",
            Self::Arctic => "SessionArctic",
            Self::Africa => "SessionSouthAmerica",
        }
    }

    /// `WorldMapAsset` CFG path (source 77664–77672).
    pub const fn world_map_asset(self) -> &'static str {
        match self {
            Self::Moderate => "data/graphics/ui/3d_objects/world_map/clickable_moderate_01.cfg",
            Self::Colony01 => {
                "data/graphics/ui/3d_objects/world_map/clickable_south_america_01.cfg"
            }
            Self::Arctic => "data/graphics/ui/3d_objects/world_map/clickable_colony_03.cfg",
            Self::Africa => "data/graphics/ui/3d_objects/world_map/clickable_africa_01.cfg",
        }
    }

    /// Explicit `Session/Region` asset GUID, when the session writes one
    /// (Arctic `160001`, Enbesa `114327`; source 77642–77646).
    pub const fn region_asset_guid(self) -> Option<&'static str> {
        match self {
            Self::Arctic => Some(ARCTIC_REGION_GUID),
            Self::Africa => Some(AFRICA_REGION_GUID),
            Self::Moderate | Self::Colony01 => None,
        }
    }

    /// Flag image for the region.
    pub const fn flag_icon(self) -> &'static str {
        match self {
            Self::Moderate => "flag_moderate.bmp",
            Self::Colony01 => "flag_colony01.bmp",
            Self::Arctic => "flag_arctic.bmp",
            Self::Africa => "flag_africa.bmp",
        }
    }

    /// Radio index `0..=3` (`GETSESSIONNAME($DEFREGION)`).
    pub const fn index(self) -> usize {
        match self {
            Self::Moderate => 0,
            Self::Colony01 => 1,
            Self::Arctic => 2,
            Self::Africa => 3,
        }
    }

    /// Parse the radio index (`$DEFREGION`).
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Moderate),
            1 => Some(Self::Colony01),
            2 => Some(Self::Arctic),
            3 => Some(Self::Africa),
            _ => None,
        }
    }

    /// Parse a region key or label case-insensitively.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "moderate" => Some(Self::Moderate),
            "colony01" => Some(Self::Colony01),
            "arctic" => Some(Self::Arctic),
            "africa" => Some(Self::Africa),
            _ => None,
        }
    }
}

/// The default region for `GETSESSIONNAME($DEFREGION = 0)`.
pub const DEFAULT_SESSION_REGION: SessionRegion = SessionRegion::Moderate;

// ---------------------------------------------------------------------------
// Pure geometry (CALCX / RECALCX / CALCZ / RECALCZ / GETDISTANCE / GETDURATION)
// ---------------------------------------------------------------------------

/// `CALCX($IN)` (source 77855–77857): world X → map-picture X.
///
/// `10 / 170 * (580 - input)`. The returned value is picture-relative; add
/// [`MAP_PICTURE_OFFSET_X`] for the window coordinate used by `WMDRAW`.
pub fn calc_x(input: f64) -> f64 {
    10.0 / 170.0 * (580.0 - input)
}

/// `RECALCX($IN)` (source 77858–77860): map-picture X → world X.
///
/// The original expression is `-(170 / 10 * $IN + -580)`.
pub fn recalc_x(input: f64) -> f64 {
    -(170.0 / 10.0 * input + -580.0)
}

/// `CALCZ($IN)` (source 77861–77863): world Z → map-picture Z.
pub fn calc_z(input: f64) -> f64 {
    10.0 / 170.0 * (input - 468.0)
}

/// `RECALCZ($IN)` (source 77864–77866): map-picture Z → world Z.
pub fn recalc_z(input: f64) -> f64 {
    170.0 / 10.0 * input + 468.0
}

/// `GETDISTANCE($X, $IX, $Y, $IY)` (source 77469–77473):
/// `Int(100 * sqrt((IX-X)^2 + (IY-Y)^2))`, truncated toward zero.
pub fn get_distance(x: f64, ix: f64, y: f64, iy: f64) -> i64 {
    let dx = (ix - x).abs();
    let dy = (iy - y).abs();
    (100.0 * (dx * dx + dy * dy).sqrt()).trunc() as i64
}

/// `GETDURATION($X, $IX, $Y, $IY)` (source 77474–77476):
/// `100 * GETDISTANCE(...)`.
///
/// This legacy approximation is kept; see the module gap note: it does not
/// match the hand-authored transfer durations of the base game.
pub fn get_duration(x: f64, ix: f64, y: f64, iy: f64) -> i64 {
    100 * get_distance(x, ix, y, iy)
}

/// `GETDIRECTION($FROMX, $TOX, $FROMY, $TOY)` (source 77477–77490).
///
/// `South`/`North` is chosen from the Z comparison (`FROMY < TOY` → South),
/// `West`/`East` from the X comparison (`FROMX < TOX` → West), concatenated in
/// that order. The unusual X convention is confirmed by retail `TransferData`
/// (see the module docs). Equal coordinates fall into `North`/`East`.
pub fn get_direction(from_x: f64, to_x: f64, from_y: f64, to_y: f64) -> &'static str {
    let north_south = if from_y < to_y { "South" } else { "North" };
    let east_west = if from_x < to_x { "West" } else { "East" };
    match (north_south, east_west) {
        ("South", "West") => "SouthWest",
        ("South", "East") => "SouthEast",
        ("North", "West") => "NorthWest",
        _ => "NorthEast",
    }
}

// ---------------------------------------------------------------------------
// Route model and WMDRAW geometry
// ---------------------------------------------------------------------------

/// A route waypoint as held by `$WMLIST`: world X and world Z text.
///
/// The legacy list view stores the XML `x`/`z` strings when a spline is loaded
/// and `StringFormat("%.6f", CALCX/CALCZ)` when a point is added. Saving writes
/// these strings with the fixed [`SPLINE_Y`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePoint {
    /// World X text.
    pub x: String,
    /// World Z text.
    pub z: String,
}

impl RoutePoint {
    /// Build a point from text.
    pub fn new(x: impl Into<String>, z: impl Into<String>) -> Self {
        Self {
            x: x.into(),
            z: z.into(),
        }
    }

    /// Parse both coordinates.
    pub fn values(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, "route x")?;
        let z = parse_coordinate(&self.z, "route z")?;
        Ok((x, z))
    }
}

fn parse_coordinate(raw: &str, context: &str) -> Result<f64, WorldMapError> {
    let value = raw.trim();
    let parsed = value
        .parse::<f64>()
        .map_err(|_| WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        })?;
    if !parsed.is_finite() {
        return Err(WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        });
    }
    Ok(parsed)
}

/// Validate a coordinate string and return it in a form safe for `splines.txt`
/// (`x;y;z` lines): trimmed, numeric, without separators/newlines.
fn spline_coordinate_text(raw: &str, context: &str) -> Result<String, WorldMapError> {
    let value = raw.trim();
    parse_coordinate(value, context)?;
    if value
        .chars()
        .any(|c| c == ';' || c == '\r' || c == '\n' || c.is_control())
    {
        return Err(WorldMapError::InvalidCoordinate {
            context: context.to_owned(),
            value: raw.to_owned(),
        });
    }
    Ok(value.to_owned())
}

/// Picture-relative map coordinates (the mouse position minus the `(10, 50)`
/// picture offset in `WORLDMAPPER`, source 77056–77057).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPixel {
    /// Picture-relative X.
    pub x: i32,
    /// Picture-relative Z.
    pub z: i32,
}

impl MapPixel {
    /// Build picture-relative coordinates.
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// `true` when the point lies inside the strict `0 < x < 1024`,
    /// `0 < z < 800` test at source 77059 / 77342.
    pub const fn is_inside_picture(self) -> bool {
        self.x > 0 && self.x < MAP_PICTURE_WIDTH && self.z > 0 && self.z < MAP_PICTURE_HEIGHT
    }
}

/// Create a world-coordinate route point from picture-relative pixel
/// coordinates, matching the drag handler's `StringFormat("%.6f", CALCX/CALCZ)`
/// (source 77106–77113).
pub fn route_point_from_pixel(pixel: MapPixel) -> Result<RoutePoint, WorldMapError> {
    if !pixel.is_inside_picture() {
        return Err(WorldMapError::OutsideMap {
            x: pixel.x,
            z: pixel.z,
            width: MAP_PICTURE_WIDTH,
            height: MAP_PICTURE_HEIGHT,
        });
    }
    let x = calc_x(f64::from(pixel.x));
    let z = calc_z(f64::from(pixel.z));
    Ok(RoutePoint::new(format!("{x:.6}"), format!("{z:.6}")))
}

/// A point in `WMDRAW`'s window coordinate system (picture offset included).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenPoint {
    /// Window X.
    pub x: f64,
    /// Window Y (world Z mapped through `RECALCZ`).
    pub y: f64,
}

/// One line segment `WMDRAW` draws (`_GDIPLUS_GRAPHICSDRAWLINE`).
#[derive(Debug, Clone, PartialEq)]
pub struct MapSegment {
    /// Segment start in window coordinates.
    pub from: ScreenPoint,
    /// Segment end in window coordinates.
    pub to: ScreenPoint,
}

/// The selected-route-point ellipse `WMDRAW` draws (`x-2, y-2, 4, 4`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapMarker {
    /// Top-left X of the 4×4 ellipse.
    pub x: f64,
    /// Top-left Y.
    pub y: f64,
    /// Ellipse width (4).
    pub width: f64,
    /// Ellipse height (4).
    pub height: f64,
}

/// The data `WMDRAW($LIST, $GUI, $PIC, $ERASE)` paints.
///
/// The legacy function first resets the picture to `WorldMap.jpg` and shows
/// all flags when `$ERASE <> 0`; that and the GDI+ calls are GUI-only. The
/// returned plan holds the polyline segments and the selected marker in the
/// exact same window coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawPlan {
    /// Polyline segments between consecutive waypoints.
    pub segments: Vec<MapSegment>,
    /// Selected-point marker, when a selected waypoint exists.
    pub marker: Option<MapMarker>,
    /// The unmodified route points (for the GUI's own hit testing).
    pub points: Vec<ScreenPoint>,
}

/// `WMDRAW` (source 76740–76770) geometry: map each route point through
/// `RECALCX(RECALCZ) + (10, 50)`, connect consecutive points, and mark the
/// selected point with a 4×4 ellipse.
///
/// Invalid coordinates return [`WorldMapError::InvalidCoordinate`] instead of
/// silently drawing at the `(10, 50)` offset (AutoIt treated empty text as 0).
/// An out-of-range `selected` index is ignored (no marker).
pub fn build_draw_plan(
    route: &[RoutePoint],
    selected: Option<usize>,
) -> Result<DrawPlan, WorldMapError> {
    let mut points = Vec::with_capacity(route.len());
    for point in route {
        let (x, z) = point.values()?;
        points.push(ScreenPoint {
            x: recalc_x(x) + f64::from(MAP_PICTURE_OFFSET_X),
            y: recalc_z(z) + f64::from(MAP_PICTURE_OFFSET_Y),
        });
    }
    let segments = points
        .windows(2)
        .map(|window| MapSegment {
            from: window[0],
            to: window[1],
        })
        .collect();
    let marker = selected
        .and_then(|index| points.get(index))
        .map(|point| MapMarker {
            x: point.x - 2.0,
            y: point.y - 2.0,
            width: 4.0,
            height: 4.0,
        });
    Ok(DrawPlan {
        segments,
        marker,
        points,
    })
}

// ---------------------------------------------------------------------------
// WMDRAW pixel renderer (76740–76770)
// ---------------------------------------------------------------------------

/// Signed AutoIt value of `$WMPEN = _GDIPLUS_PENCREATE(-2130706433, 2)`
/// (source 76742).
pub const WMDRAW_LINE_PEN_SIGNED: i32 = -2_130_706_433;
/// `$WMPEN` ARGB: `0x80FFFFFF` (50% white, alpha 128), width 2.
pub const WMDRAW_LINE_PEN_ARGB: u32 = WMDRAW_LINE_PEN_SIGNED as u32;
/// Signed AutoIt value of `$WMPEN2 = _GDIPLUS_PENCREATE(-8323200, 2)`
/// (source 76743).
pub const WMDRAW_SELECT_PEN_SIGNED: i32 = -8_323_200;
/// `$WMPEN2` ARGB: `0xFF80FF80` (opaque light green, RGB 128/255/128),
/// width 2.
pub const WMDRAW_SELECT_PEN_ARGB: u32 = WMDRAW_SELECT_PEN_SIGNED as u32;
/// Pen width passed to both `_GDIPLUS_PENCREATE` calls (source 76742/76743).
pub const WMDRAW_PEN_WIDTH: u32 = 2;
/// Selected-node ellipse bounding box (`DrawEllipse(SX-2, SY-2, 4, 4)`,
/// source 76765): 4×4 (radius 2 around the selected point).
pub const WMDRAW_MARKER_DIAMETER: f64 = 4.0;

/// Build the integer pixel points passed to [`draw_worldmap_routes`] from
/// route/list rows (`$WMLIST` column 0 = world X, column 1 = world Z).
///
/// Each row is mapped through `RECALCX`/`RECALCZ` plus the picture offset
/// (`+10`, `+50`, source 76753–76754) and rounded to the nearest pixel.
/// Invalid coordinate text returns [`WorldMapError::InvalidCoordinate`].
pub fn worldmap_route_points(rows: &[RoutePoint]) -> Result<Vec<(i32, i32)>, WorldMapError> {
    rows.iter()
        .map(|row| {
            let (x, z) = row.values()?;
            let screen_x = recalc_x(x) + f64::from(MAP_PICTURE_OFFSET_X);
            let screen_y = recalc_z(z) + f64::from(MAP_PICTURE_OFFSET_Y);
            Ok((round_map_pixel(screen_x), round_map_pixel(screen_y)))
        })
        .collect()
}

fn round_map_pixel(value: f64) -> i32 {
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// `WMDRAW` (source 76740–76770) pixel renderer: draws the width-2 route
/// polyline between consecutive `points` with [`WMDRAW_LINE_PEN_ARGB`]
/// (`0x80FFFFFF`, SourceOver-blended over the existing RGBA8 pixels) and,
/// when `selected` indexes a point, the width-2 selected-node ellipse at
/// `(sx - 2, sy - 2)` size 4×4 with [`WMDRAW_SELECT_PEN_ARGB`]
/// (`0xFF80FF80`).
///
/// `pixels` is top-down RGBA8 (`width * height * 4` bytes; pixels past a
/// shorter buffer are skipped). All geometry is clipped to the image bounds;
/// out-of-range points and selections are ignored without panicking.
/// Zero-length segments draw nothing. Lines use flat caps and linear
/// anti-aliased coverage; the opaque selected ring is centred on the radius-2
/// outline (pen width 2), so its anti-aliased footprint extends up to 1.5 px
/// from the ellipse, matching GDI+'s centered pen stroke.
///
/// `$ERASE <> 0` (reset the picture to `res\WorldMap.jpg` and show flags,
/// 76744–76750) is implemented in `modtool-gui::worldmap_app`: it decodes the
/// map with `icon_ui::decode_image(res/WorldMap.jpg)`, calls this function on
/// its RGBA buffer, and uploads it via `NativeForm::set_image_rgba("$WMPIC",
/// ...)`.
pub fn draw_worldmap_routes(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    points: &[(i32, i32)],
    selected: Option<usize>,
) {
    let Some(canvas) = PixelCanvas::new(pixels, width, height) else {
        return;
    };
    for pair in points.windows(2) {
        draw_route_line(pixels, canvas, pair[0], pair[1], WMDRAW_LINE_PEN_ARGB);
    }
    if let Some(&(sx, sy)) = selected.and_then(|index| points.get(index)) {
        draw_selection_ring(pixels, canvas, sx, sy, WMDRAW_SELECT_PEN_ARGB);
    }
}

#[derive(Debug, Clone, Copy)]
struct PixelCanvas {
    width: usize,
    stride: usize,
    rows: usize,
}

impl PixelCanvas {
    fn new(pixels: &[u8], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let width = width as usize;
        let height = height as usize;
        let stride = width.checked_mul(4)?;
        let rows = height.min(pixels.len() / stride);
        if rows == 0 {
            return None;
        }
        Some(Self {
            width,
            stride,
            rows,
        })
    }

    fn blend(self, pixels: &mut [u8], x: usize, y: usize, argb: u32, coverage: f64) {
        let offset = y * self.stride + x * 4;
        let Some(dst) = pixels.get_mut(offset..offset + 4) else {
            return;
        };
        source_over(dst, argb, coverage);
    }
}

/// Pixel-index range whose half-integer centers (`index + 0.5`) can fall in
/// the geometric interval `[min_coord, max_coord]`, clamped to `0..limit`.
fn pixel_index_range(min_coord: f64, max_coord: f64, limit: usize) -> Option<(usize, usize)> {
    if limit == 0 || !min_coord.is_finite() || !max_coord.is_finite() {
        return None;
    }
    let last = (limit - 1) as f64;
    let low = (min_coord - 0.5).floor().max(0.0);
    let high = (max_coord - 0.5).ceil().min(last);
    if high < low {
        return None;
    }
    Some((low as usize, high as usize))
}

/// Anti-aliased width-2 line with flat caps (`_GDIPLUS_GRAPHICSDRAWLINE`
/// 76758): `coverage` is the product of the perpendicular half-width edge
/// (`half_width + 0.5 - distance`) and the along-segment flat-cap edge.
fn draw_route_line(
    pixels: &mut [u8],
    canvas: PixelCanvas,
    from: (i32, i32),
    to: (i32, i32),
    argb: u32,
) {
    let x0 = f64::from(from.0);
    let y0 = f64::from(from.1);
    let x1 = f64::from(to.0);
    let y1 = f64::from(to.1);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let length = dx.hypot(dy);
    if length <= f64::EPSILON {
        return;
    }
    let half_width = f64::from(WMDRAW_PEN_WIDTH) * 0.5;
    let edge = half_width + 0.5;
    let Some((px_start, px_end)) =
        pixel_index_range(x0.min(x1) - edge, x0.max(x1) + edge, canvas.width)
    else {
        return;
    };
    let Some((py_start, py_end)) =
        pixel_index_range(y0.min(y1) - edge, y0.max(y1) + edge, canvas.rows)
    else {
        return;
    };
    let tx = dx / length;
    let ty = dy / length;
    for py in py_start..=py_end {
        let cy = py as f64 + 0.5;
        for px in px_start..=px_end {
            let cx = px as f64 + 0.5;
            let rx = cx - x0;
            let ry = cy - y0;
            let along = rx * tx + ry * ty;
            let along_coverage = (along + 0.5).min(length - along + 0.5).clamp(0.0, 1.0);
            if along_coverage <= 0.0 {
                continue;
            }
            let perpendicular = (rx * ty - ry * tx).abs();
            let perpendicular_coverage = (edge - perpendicular).clamp(0.0, 1.0);
            let coverage = along_coverage.min(perpendicular_coverage);
            if coverage > 0.0 {
                canvas.blend(pixels, px, py, argb, coverage);
            }
        }
    }
}

/// Anti-aliased width-2 circle outline for the selected-node marker
/// (`DrawEllipse(SX - 2, SY - 2, 4, 4)`, 76765): the 4×4 ellipse is a
/// radius-2 circle centered on `(sx, sy)`; the stroke distance is
/// `|distance - radius|` and the pen half-width is 1.
fn draw_selection_ring(pixels: &mut [u8], canvas: PixelCanvas, sx: i32, sy: i32, argb: u32) {
    let cx = f64::from(sx);
    let cy = f64::from(sy);
    let radius = WMDRAW_MARKER_DIAMETER * 0.5;
    let edge = f64::from(WMDRAW_PEN_WIDTH) * 0.5 + 0.5;
    let extent = radius + edge;
    let Some((px_start, px_end)) = pixel_index_range(cx - extent, cx + extent, canvas.width) else {
        return;
    };
    let Some((py_start, py_end)) = pixel_index_range(cy - extent, cy + extent, canvas.rows) else {
        return;
    };
    for py in py_start..=py_end {
        let py_center = py as f64 + 0.5;
        for px in px_start..=px_end {
            let px_center = px as f64 + 0.5;
            let distance = (px_center - cx).hypot(py_center - cy);
            let stroke_distance = (distance - radius).abs();
            let coverage = (edge - stroke_distance).clamp(0.0, 1.0);
            if coverage > 0.0 {
                canvas.blend(pixels, px, py, argb, coverage);
            }
        }
    }
}

/// Straight-alpha SourceOver of `argb` with effective alpha
/// `pen_alpha * coverage` over one RGBA8 pixel.
fn source_over(dst: &mut [u8], argb: u32, coverage: f64) {
    let coverage = coverage.clamp(0.0, 1.0);
    if coverage <= 0.0 {
        return;
    }
    let src_a = f64::from((argb >> 24) & 0xFF) / 255.0 * coverage;
    if src_a <= 0.0 {
        return;
    }
    let src = [
        f64::from((argb >> 16) & 0xFF),
        f64::from((argb >> 8) & 0xFF),
        f64::from(argb & 0xFF),
    ];
    let dst_a = f64::from(dst[3]) / 255.0;
    let inv = 1.0 - src_a;
    let out_a = src_a + dst_a * inv;
    if out_a <= 0.0 {
        dst.fill(0);
        return;
    }
    for channel in 0..3 {
        let value = (src[channel] * src_a + f64::from(dst[channel]) * dst_a * inv) / out_a;
        dst[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Reduce a waypoint list once (the fixed "Reduce waypoints" operation).
///
/// The original loop deleted indexes while iterating with a shifting list. The
/// port keeps the first and last waypoint and every second interior point, so
/// endpoints are never lost and the list is roughly halved. Lists of two or
/// fewer points are returned unchanged.
pub fn halve_route(points: &[RoutePoint]) -> Vec<RoutePoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() / 2 + 2);
    out.push(points[0].clone());
    let mut index = 2usize;
    while index + 1 < points.len() {
        out.push(points[index].clone());
        index += 2;
    }
    if out.last() != points.last()
        && let Some(last) = points.last()
    {
        out.push(last.clone());
    }
    out
}

/// Apply [`halve_route`] repeatedly until the route has at most `max_points`.
///
/// The legacy load path reduced a route while it had more than 64 points
/// (`$G_REDUCE_SPLINES`, source 77152–77162). `max_points` below 2 is clamped
/// to 2.
pub fn reduce_route_to_max(points: &[RoutePoint], max_points: usize) -> Vec<RoutePoint> {
    let limit = max_points.max(2);
    let mut current = points.to_vec();
    while current.len() > limit {
        let next = halve_route(&current);
        if next.len() >= current.len() {
            break;
        }
        current = next;
    }
    current
}

// ---------------------------------------------------------------------------
// FC <-> XML conversion (FileDBReader fctohex / hextofc)
// ---------------------------------------------------------------------------

fn hex_encode(bytes: &[u8], out: &mut Vec<u8>) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in bytes {
        out.push(HEX[usize::from(byte >> 4)]);
        out.push(HEX[usize::from(byte & 0x0F)]);
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Replace `</>` short closing tags with the corresponding closing tag.
///
/// FileDBReader's `CorrectEmptyClosingTag` pushes every open tag but only pops
/// on a short close, which mis-tags files that mix normal and short closes.
/// This port maintains a proper stack for both. FC files that only use normal
/// closing tags are copied unchanged.
fn fix_short_closing_tags(input: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let mut out = Vec::with_capacity(input.len());
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut index = 0usize;
    while index < input.len() {
        if input[index] != b'<' {
            out.push(input[index]);
            index += 1;
            continue;
        }
        if input[index..].starts_with(b"</>") {
            let name = stack
                .pop()
                .ok_or_else(|| WorldMapError::MalformedFc("unmatched </> tag".to_owned()))?;
            out.extend_from_slice(b"</");
            out.extend_from_slice(&name);
            out.push(b'>');
            index += 3;
            continue;
        }
        if input[index..].starts_with(b"<!--") {
            let end = input[index..]
                .windows(3)
                .position(|window| window == b"-->")
                .map(|position| index + position + 3)
                .ok_or_else(|| WorldMapError::MalformedFc("unterminated comment".to_owned()))?;
            out.extend_from_slice(&input[index..end]);
            index = end;
            continue;
        }
        if input[index..].starts_with(b"<![CDATA[") {
            let end = input[index..]
                .windows(3)
                .position(|window| window == b"]]>")
                .map(|position| index + position + 3)
                .ok_or_else(|| {
                    WorldMapError::MalformedFc("unterminated CDATA section".to_owned())
                })?;
            out.extend_from_slice(&input[index..end]);
            index = end;
            continue;
        }
        let Some(relative_end) = input[index..].iter().position(|&byte| byte == b'>') else {
            out.extend_from_slice(&input[index..]);
            break;
        };
        let end = index + relative_end + 1;
        out.extend_from_slice(&input[index..end]);
        let tag = &input[index + 1..end - 1];
        let is_closing = tag.first() == Some(&b'/');
        let is_special = matches!(tag.first(), Some(b'!') | Some(b'?'));
        let self_closing = tag.last() == Some(&b'/');
        if !is_special {
            if is_closing {
                stack.pop();
            } else if !self_closing {
                let name_end = tag
                    .iter()
                    .position(|byte| byte.is_ascii_whitespace())
                    .unwrap_or(tag.len());
                stack.push(tag[..name_end].to_vec());
            }
        }
        index = end;
    }
    Ok(out)
}

/// `FileDBReader fctohex` (in-process): convert an Anno FC text file into a
/// well-formed `<Content>` XML document.
///
/// The input is wrapped in `<Content>...</Content>` (as `CorrectMultiRoots`
/// does), every `CDATA[<int32 LE length><bytes>]` block is replaced with
/// `CDATA[<uppercase hex>]`, and `</>` short closing tags are expanded. The
/// reverse operation is [`xml_to_fc_bytes`].
pub fn fc_to_xml_bytes(fc: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let mut step = Vec::with_capacity(fc.len() + 64);
    let mut index = 0usize;
    while index < fc.len() {
        if fc[index..].starts_with(b"CDATA[") {
            let length_start = index + 6;
            if length_start + 4 > fc.len() {
                return Err(WorldMapError::MalformedFc(
                    "truncated CDATA block length".to_owned(),
                ));
            }
            let length = i32::from_le_bytes([
                fc[length_start],
                fc[length_start + 1],
                fc[length_start + 2],
                fc[length_start + 3],
            ]);
            if length < 0 {
                return Err(WorldMapError::MalformedFc(format!(
                    "negative CDATA block length {length} at offset {index}"
                )));
            }
            let data_start = length_start + 4;
            let data_end = data_start + length as usize;
            if data_end > fc.len() {
                return Err(WorldMapError::MalformedFc(format!(
                    "CDATA block at offset {index} exceeds the file"
                )));
            }
            step.extend_from_slice(b"CDATA[");
            hex_encode(&fc[data_start..data_end], &mut step);
            step.push(b']');
            index = data_end;
            if index < fc.len() && fc[index] == b']' {
                index += 1;
            } else {
                return Err(WorldMapError::MalformedFc(format!(
                    "CDATA block at offset {index} is not closed by ']'"
                )));
            }
        } else {
            step.push(fc[index]);
            index += 1;
        }
    }
    let fixed = fix_short_closing_tags(&step)?;
    let mut out = Vec::with_capacity(fixed.len() + 32);
    out.extend_from_slice(b"<Content>");
    out.extend_from_slice(&fixed);
    out.extend_from_slice(b"</Content>");
    Ok(out)
}

/// `FileDBReader hextofc` (in-process): turn the edited `<Content>` XML back
/// into the Anno FC text dialect.
///
/// The `<Content>` wrapper is removed, every `CDATA[<hex>]` block becomes
/// `CDATA[<int32 LE byte length><bytes>]`, and the result is returned as raw
/// FC bytes. The conversion works on the text so XML formatting (CRLF, two
/// spaces) is preserved.
pub fn xml_to_fc_bytes(xml: &[u8]) -> Result<Vec<u8>, WorldMapError> {
    let text = std::str::from_utf8(xml)
        .map_err(|error| WorldMapError::MalformedFc(format!("XML is not UTF-8: {error}")))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = text.trim_start();
    // Drop an XML declaration if a caller supplied one.
    let body = if let Some(rest) = trimmed.strip_prefix("<?xml") {
        match rest.find("?>") {
            Some(end) => rest[end + 2..].trim_start(),
            None => trimmed,
        }
    } else {
        trimmed
    };
    let inner = if let Some(rest) = body.strip_prefix("<Content>") {
        let end = rest
            .rfind("</Content>")
            .ok_or_else(|| WorldMapError::MalformedFc("missing </Content>".to_owned()))?;
        &rest[..end]
    } else if let Some(end) = body.rfind("</Content>") {
        // Tolerate insignificant whitespace or attributes after </Content>.
        let _ = end;
        body
    } else {
        body
    };
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"CDATA[")
            && !(index >= 3 && &bytes[index - 3..index] == b"<![")
        {
            let hex_start = index + 6;
            let Some(relative_end) = bytes[hex_start..].iter().position(|&b| b == b']') else {
                return Err(WorldMapError::MalformedFc(
                    "hex CDATA block is not closed by ']'".to_owned(),
                ));
            };
            let hex_end = hex_start + relative_end;
            let hex = &bytes[hex_start..hex_end];
            if hex.len() % 2 != 0 {
                return Err(WorldMapError::MalformedFc(format!(
                    "odd hex length in CDATA block at offset {index}"
                )));
            }
            let mut data = Vec::with_capacity(hex.len() / 2);
            let mut cursor = 0usize;
            while cursor < hex.len() {
                let high = hex_value(hex[cursor]).ok_or_else(|| {
                    WorldMapError::MalformedFc(format!(
                        "invalid hex digit in CDATA block at offset {index}"
                    ))
                })?;
                let low = hex_value(hex[cursor + 1]).ok_or_else(|| {
                    WorldMapError::MalformedFc(format!(
                        "invalid hex digit in CDATA block at offset {index}"
                    ))
                })?;
                data.push((high << 4) | low);
                cursor += 2;
            }
            let length = i32::try_from(data.len()).map_err(|_| {
                WorldMapError::MalformedFc("CDATA block is too large for int32".to_owned())
            })?;
            out.extend_from_slice(b"CDATA[");
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&data);
            out.push(b']');
            index = hex_end + 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

/// One session dummy row (`$WMFLAGS1` / `$WMFLAGS2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    /// Dummy `<Name>` as stored (for example `180023_0`).
    pub raw_name: String,
    /// Session GUID after removing the `_0` dummy suffix.
    pub guid: String,
    /// `TEXTFORID(guid)`; equal to `guid` when no name is known.
    pub display_name: String,
    /// Dummy `Position/x`.
    pub x: String,
    /// Dummy `Position/y` (read but unused by the map maths).
    pub y: String,
    /// Dummy `Position/z`.
    pub z: String,
    /// `true` when `TEXTFORID` resolved a name other than the GUID (the
    /// original `WMFLAGS1` list).
    pub known: bool,
    /// `true` when the GUID is in the mod range (`>= 1,400,000,000`).
    pub custom: bool,
}

impl SessionRow {
    /// X/Z coordinates as numbers with a structured error on malformed text.
    pub fn coordinates(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, &format!("session {} x", self.guid))?;
        let z = parse_coordinate(&self.z, &format!("session {} z", self.guid))?;
        Ok((x, z))
    }

    /// The flag button's picture-relative position (`RECALCX(x) + 10`,
    /// `RECALCZ(z) + 50`, source 77095–77096). Add
    /// [`MAP_PICTURE_OFFSET_X`]/[`MAP_PICTURE_OFFSET_Y`] for window
    /// coordinates.
    pub fn map_point(&self) -> Result<(f64, f64), WorldMapError> {
        let (x, z) = self.coordinates()?;
        Ok((recalc_x(x), recalc_z(z)))
    }
}

/// One `SplineData` key/value pair (`<k>` followed by `<v>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplineInfo {
    /// Spline name (`FROM_TO`).
    pub name: String,
    /// GUID before the underscore.
    pub from_guid: String,
    /// GUID after the underscore.
    pub to_guid: String,
    /// `TEXTFORID(from_guid)`.
    pub from_name: String,
    /// `TEXTFORID(to_guid)`.
    pub to_name: String,
    /// `true` when a matching `<v>` record exists.
    pub has_record: bool,
    /// `ApproximationPoints/i` in document order (the points `readSplines`
    /// reads and `WMDRAW` draws).
    pub approximation_points: Vec<RoutePoint>,
}

impl SplineInfo {
    /// Number of approximation points.
    pub fn approximation_count(&self) -> usize {
        self.approximation_points.len()
    }

    /// `DETECT` condition of `REFRESHCONNECTS`: missing when there is no
    /// `<v>` or fewer than two approximation points.
    pub fn is_missing_approximation(&self) -> bool {
        !self.has_record || self.approximation_points.len() < 2
    }
}

/// Parsed world-map model: session dummies, spline connections and warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldMapModel {
    /// All session dummy rows in XML order.
    pub sessions: Vec<SessionRow>,
    /// All spline keys in XML order.
    pub splines: Vec<SplineInfo>,
    /// Non-fatal parse notes (skipped incomplete dummies/splines).
    pub warnings: Vec<String>,
}

fn first_child_text(document: &Document, node: NodeId, name: &str) -> Option<String> {
    document
        .child(node, name)
        .map(|child| csharp_inner_text(document, child))
}

fn parse_route_points(document: &Document, container: NodeId) -> Vec<RoutePoint> {
    let mut points = Vec::new();
    for item in document.children_named(container, "i") {
        let Some(x) = first_child_text(document, item, "x") else {
            continue;
        };
        let Some(z) = first_child_text(document, item, "z") else {
            continue;
        };
        points.push(RoutePoint::new(x.trim(), z.trim()));
    }
    points
}

/// Parse the FC XML document into a [`WorldMapModel`].
///
/// Dummies without `Name` or `Position/x|y|z` are skipped with a warning (the
/// legacy loop skipped row creation). A spline `<k>` must split into exactly
/// two non-empty parts on `_` and is included even when its `<v>` is missing
/// (so `DETECT` can mark it red). A missing `<SplineData>` is an error, as the
/// editor cannot function without it.
pub fn build_world_map_model(
    document: &Document,
    names: &NameTable,
) -> Result<WorldMapModel, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root element".to_owned()))?;
    let mut model = WorldMapModel::default();

    for dummy in xpath::select_nodes(document, root, "//Dummies/i")? {
        let Some(raw_name) = first_child_text(document, dummy, "Name") else {
            model.warnings.push("skipped dummy without Name".to_owned());
            continue;
        };
        let raw_name = raw_name.trim().to_owned();
        if raw_name.is_empty() {
            model
                .warnings
                .push("skipped dummy with empty Name".to_owned());
            continue;
        }
        let position = document.child(dummy, "Position");
        let (x, y, z) = match position {
            Some(position) => (
                first_child_text(document, position, "x"),
                first_child_text(document, position, "y"),
                first_child_text(document, position, "z"),
            ),
            None => (None, None, None),
        };
        let (Some(x), Some(y), Some(z)) = (x, y, z) else {
            model
                .warnings
                .push(format!("skipped dummy {raw_name} with incomplete Position"));
            continue;
        };
        // Fix: only strip the dummy `_0` suffix instead of StringReplace over
        // the whole name (which could delete `_0` inside a custom GUID).
        let guid = raw_name
            .strip_suffix("_0")
            .unwrap_or(raw_name.as_str())
            .to_owned();
        let display_name = names.text_for_id(&guid);
        let known = display_name != guid;
        let custom = guid
            .parse::<u64>()
            .map(|value| value >= u64::from(BASE_GUID_LOWEST))
            .unwrap_or(false);
        model.sessions.push(SessionRow {
            raw_name,
            guid,
            display_name,
            x: x.trim().to_owned(),
            y: y.trim().to_owned(),
            z: z.trim().to_owned(),
            known,
            custom,
        });
    }

    let records: Vec<NodeId> = xpath::select_nodes(document, root, "//SplineData/v")?;
    let mut record_map: BTreeMap<String, (bool, Vec<RoutePoint>)> = BTreeMap::new();
    for record in records {
        let Some(name) = first_child_text(document, record, "Name") else {
            model
                .warnings
                .push("skipped spline <v> without Name".to_owned());
            continue;
        };
        let name = name.trim().to_owned();
        let approximation = document
            .child(record, "ApproximationPoints")
            .map(|container| parse_route_points(document, container))
            .unwrap_or_default();
        if record_map.contains_key(&name) {
            model
                .warnings
                .push(format!("duplicate spline record {name}; first one used"));
            continue;
        }
        record_map.insert(name, (true, approximation));
    }

    let keys: Vec<String> = xpath::select_nodes(document, root, "//SplineData/k")?
        .into_iter()
        .map(|node| csharp_inner_text(document, node).trim().to_owned())
        .collect();
    if !xpath::select_nodes(document, root, "//SplineData")?.is_empty() && keys.is_empty() {
        model
            .warnings
            .push("SplineData has no <k> entries".to_owned());
    }
    if xpath::select_nodes(document, root, "//SplineData")?.is_empty() {
        return Err(WorldMapError::Invalid(
            "world map XML has no SplineData element".to_owned(),
        ));
    }

    for key in keys {
        let parts: Vec<&str> = key.split('_').collect();
        if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
            model
                .warnings
                .push(format!("skipped malformed spline key {key:?}"));
            continue;
        }
        let (has_record, approximation_points) = record_map
            .get(&key)
            .cloned()
            .unwrap_or_else(|| (false, Vec::new()));
        let from_guid = parts[0].to_owned();
        let to_guid = parts[1].to_owned();
        let from_name = names.text_for_id(&from_guid);
        let to_name = names.text_for_id(&to_guid);
        model.splines.push(SplineInfo {
            name: key,
            from_guid,
            to_guid,
            from_name,
            to_name,
            has_record,
            approximation_points,
        });
    }
    Ok(model)
}

/// Options for [`refresh_connects`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectOptions {
    /// `DETECT` (`REFRESHCONNECTS($CONNECTS, $DETECT, ...)`): mark rows with
    /// fewer than two approximation points.
    pub detect_empty: bool,
    /// `$BTFLAGSTOGGLE` ("Show other"): include connections where at least one
    /// GUID has no name.
    pub show_other: bool,
    /// `$WMSHOWALL`: do not filter by the selected session.
    pub show_all: bool,
    /// `$WMAUTOBACK`: keep only routes whose origin is the selected session.
    pub auto_reverse: bool,
    /// Selected session GUID (`_LVGETSELTEXT($WMFLAGS, 1)`); `None`/empty
    /// filters every row unless `show_all` is set, exactly like the original.
    pub selected_session: Option<String>,
}

/// One row of the "Routes" list (`$CONNECTS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRow {
    /// Display name of the from-session.
    pub from_name: String,
    /// From GUID (column 1).
    pub from_guid: String,
    /// Display name of the to-session.
    pub to_name: String,
    /// To GUID (column 3).
    pub to_guid: String,
    /// Spline name (`FROM_TO`).
    pub spline_name: String,
    /// Number of approximation points.
    pub approximation_points: usize,
    /// `true` when `detect_empty` is on and the spline has fewer than two
    /// approximation points (the red row in the legacy list).
    pub missing_approximation: bool,
}

/// `REFRESHCONNECTS($CONNECTS, $DETECT = 0, $OTHER = 0)` (source 76690–76739):
/// derive the "Routes" rows from the spline keys.
///
/// * A key is included when both GUIDs resolve to names, or `show_other` is
///   set (the original `$OTHER = 1` branch).
/// * With `detect_empty`, [`ConnectionRow::missing_approximation`] marks rows
///   whose `ApproximationPoints` has fewer than two items (the red rows).
/// * Rows are then filtered by `selected_session` unless `show_all` is set:
///   with `auto_reverse` only routes starting at the selected session remain;
///   otherwise routes touching it in either direction remain.
pub fn refresh_connects(model: &WorldMapModel, options: &ConnectOptions) -> Vec<ConnectionRow> {
    let selected = options.selected_session.as_deref().unwrap_or("");
    let mut rows = Vec::new();
    for spline in &model.splines {
        let both_known = spline.from_name != spline.from_guid && spline.to_name != spline.to_guid;
        if !both_known && !options.show_other {
            continue;
        }
        let missing = options.detect_empty && spline.is_missing_approximation();
        if !options.show_all {
            let keep = if options.auto_reverse {
                spline.from_guid == selected
            } else {
                spline.from_guid == selected || spline.to_guid == selected
            };
            if !keep {
                continue;
            }
        }
        rows.push(ConnectionRow {
            from_name: spline.from_name.clone(),
            from_guid: spline.from_guid.clone(),
            to_name: spline.to_name.clone(),
            to_guid: spline.to_guid.clone(),
            spline_name: spline.name.clone(),
            approximation_points: spline.approximation_points.len(),
            missing_approximation: missing,
        });
    }
    rows
}

/// `GETSPLINESNUM` (dead in 5.5; source 76787–76807): count connections for
/// which both endpoints have resolved names.
pub fn get_splines_num(model: &WorldMapModel) -> usize {
    model
        .splines
        .iter()
        .filter(|spline| spline.from_name != spline.from_guid && spline.to_name != spline.to_guid)
        .count()
}

// ---------------------------------------------------------------------------
// Context menu / session names / layout helpers
// ---------------------------------------------------------------------------

/// Actions of the world-map context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMenuAction {
    /// Add an Old World (`Moderate`) session.
    AddModerate,
    /// Add a New World (`Colony01`) session.
    AddColony,
    /// Add an Arctic session.
    AddArctic,
    /// Add an Enbesa (`Africa`) session (disabled in the original).
    AddAfrica,
    /// Delete the selected custom session.
    Delete,
    /// Rename the selected custom session.
    Rename,
}

/// One context-menu item (`SESSIONMENUS`, source 76771–76786).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMenuItem {
    /// Action dispatched by the GUI.
    pub action: SessionMenuAction,
    /// English label (`GT(...)` in the original).
    pub label: &'static str,
    /// Bitmap used for the item (`$ICO_FLAG0..3`, source 43348–43351).
    pub icon: Option<&'static str>,
    /// `false` for the Enbesa entry, which the AutoIt code disabled.
    pub enabled: bool,
}

/// `SESSIONMENUS($TYPE)` (source 76771–76786): menu data for the session
/// context menu.
///
/// The original only created the items when `$TYPE` was 1 or 2 (it is called
/// with 2 from `WORLDMAPPER`). Other values return an empty vector.
pub fn session_menu_items(menu_type: u8) -> Vec<SessionMenuItem> {
    if menu_type != 1 && menu_type != 2 {
        return Vec::new();
    }
    vec![
        SessionMenuItem {
            action: SessionMenuAction::AddModerate,
            label: "Add Old World session here...",
            icon: Some("flag_moderate.bmp"),
            enabled: true,
        },
        SessionMenuItem {
            action: SessionMenuAction::AddColony,
            label: "Add New World session here...",
            icon: Some("flag_colony01.bmp"),
            enabled: true,
        },
        SessionMenuItem {
            action: SessionMenuAction::AddArctic,
            label: "Add Arctic session here...",
            icon: Some("flag_arctic.bmp"),
            enabled: true,
        },
        SessionMenuItem {
            action: SessionMenuAction::AddAfrica,
            label: "Add Enbesian session here...",
            icon: Some("flag_africa.bmp"),
            enabled: false,
        },
        SessionMenuItem {
            action: SessionMenuAction::Delete,
            label: "Delete",
            icon: None,
            enabled: true,
        },
        SessionMenuItem {
            action: SessionMenuAction::Rename,
            label: "Rename",
            icon: None,
            enabled: true,
        },
    ]
}

/// `CHECKALIENSESSIONS` (source 76808–76831), detection half: list mod folders
/// (other than `[Sessions] ModTool`) that ship a `world_map_01.fc`, ignoring
/// folders already disabled with `-`/`.` prefixes.
///
/// The GUI asks the "Mandatory step" question when this list is non-empty and
/// then calls [`disable_alien_sessions`]. A missing `mods` directory yields an
/// empty list instead of a hard error.
pub fn find_alien_sessions(layout: &WorldMapLayout) -> Result<Vec<String>, WorldMapError> {
    let mods_dir = layout.mods_dir();
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let fc_relative = Path::new(WORLD_MAP_DIR_REL).join(WORLD_MAP_FC);
    let mut sessions = Vec::new();
    for entry in fs::read_dir(&mods_dir).map_err(|source| io_error(&mods_dir, source))? {
        let entry = entry.map_err(|source| io_error(&mods_dir, source))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('-') || name.starts_with('.') || name == SESSIONS_MOD_FOLDER {
            continue;
        }
        if path.join(&fc_relative).is_file() {
            sessions.push(name);
        }
    }
    sessions.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(sessions)
}

/// Result of [`disable_alien_sessions`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisableAlienReport {
    /// `(old name, new name)` for every renamed mod folder.
    pub moved: Vec<(String, String)>,
    /// Mods that were listed but had no session maps (left untouched).
    pub skipped_without_session_maps: Vec<String>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

fn validate_mod_folder_name(name: &str) -> Result<(), WorldMapError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name == SESSIONS_MOD_FOLDER
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid mod folder name: {name:?}"
        )));
    }
    Ok(())
}

/// `CHECKALIENSESSIONS` (source 76808–76831), action half: disable other
/// session mods by renaming them to `-<name>` after the user confirmed.
///
/// A mod is only renamed when `data/sessions/maps/<subfolder>/*.a7t*` exists,
/// matching the original nested loops. The original called `DirMove` inside the
/// innermost file loop; the port moves once. If `-<name>` already exists, the
/// next free `-<name>.<NNNN>` suffix is used so no other mod is overwritten.
pub fn disable_alien_sessions(
    layout: &WorldMapLayout,
    sessions: &[String],
) -> Result<DisableAlienReport, WorldMapError> {
    let mods_dir = layout.mods_dir();
    let mut report = DisableAlienReport::default();
    for name in sessions {
        validate_mod_folder_name(name)?;
        let source = mods_dir.join(name);
        if !source.is_dir() {
            report
                .warnings
                .push(format!("listed mod folder no longer exists: {name}"));
            continue;
        }
        let maps_dir = source.join(SESSIONS_MAPS_REL);
        let mut has_session_maps = false;
        if maps_dir.is_dir() {
            'outer: for map_entry in
                fs::read_dir(&maps_dir).map_err(|source| io_error(&maps_dir, source))?
            {
                let map_entry = map_entry.map_err(|source| io_error(&maps_dir, source))?;
                let map_path = map_entry.path();
                if !map_path.is_dir() {
                    continue;
                }
                for file_entry in
                    fs::read_dir(&map_path).map_err(|source| io_error(&map_path, source))?
                {
                    let file_entry = file_entry.map_err(|source| io_error(&map_path, source))?;
                    let file_name = file_entry.file_name();
                    let file_name = file_name.to_string_lossy();
                    let lower = file_name.to_ascii_lowercase();
                    if file_entry.path().is_file() && lower.contains(".a7t") {
                        has_session_maps = true;
                        break 'outer;
                    }
                }
            }
        }
        if !has_session_maps {
            report.skipped_without_session_maps.push(name.clone());
            continue;
        }
        let mut destination_name = format!("-{name}");
        let mut counter = 1u32;
        while mods_dir.join(&destination_name).exists() {
            destination_name = format!("-{name}.{counter:04}");
            counter += 1;
            if counter > 9999 {
                return Err(WorldMapError::Invalid(format!(
                    "no free disabled-folder name for {name}"
                )));
            }
        }
        let destination = mods_dir.join(&destination_name);
        fs::rename(&source, &destination).map_err(|error| io_error(&source, error))?;
        report.moved.push((name.clone(), destination_name));
    }
    Ok(report)
}

/// `GETSESSIONREGION($GUID)` (source 76832–76843): resolve a session GUID to
/// its map template's `TemplateRegion`.
///
/// Follows `Session/MapTemplate` → `MapTemplate/TemplateRegion` in the
/// `[Sessions] ModTool` mod asset. Returns `Ok(None)` when the session or its
/// template asset is not represented there (base-game sessions need the
/// fallback map in [`flag_icon_for_session`]).
pub fn get_session_region(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<String>, WorldMapError> {
    validate_guid_token(session_guid)?;
    let session_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{session_guid}\"]/Session/MapTemplate");
    let Some(template) = xml_select_value(asset, &session_xpath)? else {
        return Ok(None);
    };
    let template = template.trim();
    if template.is_empty() {
        return Ok(None);
    }
    validate_guid_token(template)?;
    let template_xpath =
        format!("//ModOp/Asset/Values[Standard/GUID=\"{template}\"]/MapTemplate/TemplateRegion");
    Ok(xml_select_value(asset, &template_xpath)?
        .map(|region| region.trim().to_owned())
        .filter(|region| !region.is_empty()))
}

fn validate_guid_token(guid: &str) -> Result<(), WorldMapError> {
    if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WorldMapError::Invalid(format!(
            "expected a decimal GUID, got {guid:?}"
        )));
    }
    Ok(())
}

/// The map layout names offered by `NEWSESSIONFILL` (source 77867–77878):
/// every `*.a7tinfo` in `res/Sessions/<Region>` whose stem is not the region's
/// own `<Region>.a7tinfo`, sorted case-insensitively. A missing region folder
/// yields an empty list.
pub fn new_session_fill(
    layout: &WorldMapLayout,
    region: SessionRegion,
) -> Result<Vec<String>, WorldMapError> {
    let dir = layout.res_sessions_dir().join(region.dir_name());
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut layouts = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|source| io_error(&dir, source))? {
        let entry = entry.map_err(|source| io_error(&dir, source))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let Some(stem) = lower.strip_suffix(".a7tinfo") else {
            continue;
        };
        if stem == region.dir_name().to_ascii_lowercase() {
            continue;
        }
        // Preserve the original file stem's case for the list label.
        let original_stem = &name[..name.len() - ".a7tinfo".len()];
        layouts.push(original_stem.to_owned());
    }
    layouts.sort_by_key(|name| name.to_ascii_lowercase());
    Ok(layouts)
}

/// File paths of one selectable layout (`GETSESSIONNAME` preview + the files
/// `CREATESESSION` copies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPreview {
    /// Region of the layout.
    pub region: SessionRegion,
    /// Layout stem, or `None` for the region's default layout.
    pub layout: Option<String>,
    /// Preview PNG (`<layout>.png`; may not exist for some layouts).
    pub png: PathBuf,
    /// `a7t` map file.
    pub a7t: PathBuf,
    /// `a7te` editor header.
    pub a7te: PathBuf,
    /// `a7tinfo` template info.
    pub a7tinfo: PathBuf,
}

/// Build the source paths for a region layout. `layout = None` selects the
/// default `<Region>.*` files; `Some(stem)` selects `<stem>.*`.
pub fn layout_preview(
    layout: &WorldMapLayout,
    region: SessionRegion,
    layout_name: Option<&str>,
) -> Result<LayoutPreview, WorldMapError> {
    let stem = match layout_name {
        Some(name) => {
            validate_layout_name(name)?;
            name.to_owned()
        }
        None => region.dir_name().to_owned(),
    };
    let dir = layout.res_sessions_dir().join(region.dir_name());
    Ok(LayoutPreview {
        region,
        layout: layout_name.map(str::to_owned),
        png: dir.join(format!("{stem}.png")),
        a7t: dir.join(format!("{stem}.a7t")),
        a7te: dir.join(format!("{stem}.a7te")),
        a7tinfo: dir.join(format!("{stem}.a7tinfo")),
    })
}

fn validate_layout_name(name: &str) -> Result<(), WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err(WorldMapError::Invalid(format!(
            "invalid session layout name: {name:?}"
        )));
    }
    Ok(())
}

/// `names.txt` plus the default name, used by `GETSESSIONNAME`'s random-name
/// chooser (source 43066–43071).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionNameCatalog {
    /// Candidate names (`"Pogobuckel's Paradise"` first, then non-empty lines
    /// of `res/Sessions/names.txt`).
    pub names: Vec<String>,
}

impl SessionNameCatalog {
    /// Load the catalog from `res/Sessions/names.txt`; a missing file leaves
    /// only [`DEFAULT_SESSION_NAME`], mirroring the startup code.
    pub fn load(layout: &WorldMapLayout) -> Self {
        let mut names = vec![DEFAULT_SESSION_NAME.to_owned()];
        if let Ok(text) = fs::read_to_string(layout.session_names_file()) {
            for line in text.lines() {
                let name = line.trim_end_matches('\r');
                if !name.is_empty() {
                    names.push(name.to_owned());
                }
            }
        }
        Self { names }
    }

    /// Pick an unused name using [`random_session_name`].
    pub fn suggest(&self, existing: &[String], seed: u64) -> String {
        random_session_name(&self.names, existing, seed)
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Random unused session name, matching `GETSESSIONNAME`'s retry loop
/// (source 77995–78013): pick a random entry from `names`, retry while it is
/// already used by an existing session, give up after a bounded number of
/// attempts (the original gave up after one second).
///
/// `seed` makes the choice reproducible for tests; the GUI passes a changing
/// seed (for example the current time). An empty candidate list returns `""`.
pub fn random_session_name(names: &[String], existing: &[String], seed: u64) -> String {
    if names.is_empty() {
        return String::new();
    }
    let used: BTreeSet<&str> = existing.iter().map(String::as_str).collect();
    let mut state = if seed == 0 {
        0x5EED_1234_ABCD_9876
    } else {
        seed
    };
    let attempts = names.len().saturating_mul(3).max(16);
    for _ in 0..attempts {
        let index = (splitmix64(&mut state) % names.len() as u64) as usize;
        let candidate = &names[index];
        if !used.contains(candidate.as_str()) {
            return candidate.clone();
        }
    }
    String::new()
}

/// `GETSESSIONNAME` defaults and current dialog state (source 77987–78155).
///
/// The GUI dialog owns the input boxes and preview images; this struct holds
/// the name, region, layout list, trader checkboxes and key-binding shortcut.
/// It never copies layout files over `res/` (see deviation 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionDialog {
    /// Dialog caption/info text (`$INFO`).
    pub info: String,
    /// Current name input (`$INPUT`).
    pub name: String,
    /// Selected region radio (`$RETARR[1]`).
    pub region: SessionRegion,
    /// Six trader checkboxes (`$TRADER[0..6]`).
    pub traders: [bool; 6],
    /// Keyboard shortcut input (`$DEFAULTKEY`, default "Keypad 7").
    pub keyboard_shortcut: String,
    /// Layout rows from `NEWSESSIONFILL` for `region`.
    pub layouts: Vec<String>,
    /// Selected layout stem, when the user clicked one.
    pub selected_layout: Option<String>,
}

impl NewSessionDialog {
    /// Create the dialog model.
    ///
    /// When `name` is empty, a random unused name is chosen from `catalog`
    /// avoiding `existing_names`. `seed` feeds [`random_session_name`].
    /// `default_region` is the initial radio (`$DEFREGION` 0–3).
    pub fn new(
        layout: &WorldMapLayout,
        catalog: &SessionNameCatalog,
        info: impl Into<String>,
        name: &str,
        default_region: SessionRegion,
        existing_names: &[String],
        seed: u64,
    ) -> Result<Self, WorldMapError> {
        let name = if name.is_empty() {
            catalog.suggest(existing_names, seed)
        } else {
            name.to_owned()
        };
        let layouts = new_session_fill(layout, default_region)?;
        Ok(Self {
            info: info.into(),
            name,
            region: default_region,
            traders: [false; 6],
            keyboard_shortcut: DEFAULT_SESSION_KEY.to_owned(),
            layouts,
            selected_layout: None,
        })
    }

    /// Radio click: switch the region and refresh the layout list
    /// (`NEWSESSIONFILL`), without changing the name.
    pub fn set_region(
        &mut self,
        layout: &WorldMapLayout,
        region: SessionRegion,
    ) -> Result<(), WorldMapError> {
        self.region = region;
        self.layouts = new_session_fill(layout, region)?;
        self.selected_layout = None;
        Ok(())
    }

    /// Layout-list click: set the name input to the layout stem, remember the
    /// selection and return the preview/source paths.
    pub fn choose_layout(
        &mut self,
        layout: &WorldMapLayout,
        layout_name: &str,
    ) -> Result<LayoutPreview, WorldMapError> {
        validate_layout_name(layout_name)?;
        if !self
            .layouts
            .iter()
            .any(|candidate| candidate == layout_name)
        {
            return Err(WorldMapError::Invalid(format!(
                "layout {layout_name:?} is not offered for region {}",
                self.region.dir_name()
            )));
        }
        self.name = layout_name.to_owned();
        self.selected_layout = Some(layout_name.to_owned());
        layout_preview(layout, self.region, Some(layout_name))
    }

    /// Random-name button (`$RANDNAME`): choose another unused name and update
    /// the name input.
    pub fn randomize(&mut self, catalog: &SessionNameCatalog, existing: &[String], seed: u64) {
        let candidate = catalog.suggest(existing, seed);
        if !candidate.is_empty() {
            self.name = candidate;
        }
    }

    /// Convert the dialog values to the `GETSESSIONNAME` return array
    /// (`[name, region, trader flags..., key]`).
    pub fn selection(&self) -> NewSessionSelection {
        NewSessionSelection {
            name: self.name.trim().to_owned(),
            region: self.region,
            traders: self.traders,
            keyboard_shortcut: self.keyboard_shortcut.trim().to_owned(),
            layout: self.selected_layout.clone(),
        }
    }

    /// Validate the name before creating (non-blank, at least one alphanumeric
    /// character after `CLEANSTRING`).
    pub fn validate_name(&self) -> Result<String, WorldMapError> {
        validate_session_name(&self.name)
    }
}

/// The validated values returned by `GETSESSIONNAME` (`$RETARR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSessionSelection {
    /// `$RETARR[0]`: display name (must be non-empty to create).
    pub name: String,
    /// `$RETARR[1]`: region (`"Moderate"`, `"Colony01"`, `"Arctic"`,
    /// `"Africa"`).
    pub region: SessionRegion,
    /// `$RETARR[2..8]`: trader checkboxes.
    pub traders: [bool; 6],
    /// `$RETARR[8]`: key-binding default key.
    pub keyboard_shortcut: String,
    /// Chosen layout stem (fix: passed directly to `CREATESESSION` instead of
    /// copying over `res/Sessions/<Region>/<Region>.*`).
    pub layout: Option<String>,
}

/// Validate a session display name and return its `CLEANSTRING` clean name.
///
/// Rejects blank names and names whose clean form has no ASCII alphanumeric
/// character (the original allowed `"???"` or `"   "`, producing `_`/`___`
/// folders that collide).
pub fn validate_session_name(name: &str) -> Result<String, WorldMapError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(WorldMapError::Invalid(
            "session name must not be empty".to_owned(),
        ));
    }
    let clean = clean_string(trimmed);
    if clean.is_empty() || !clean.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
        return Err(WorldMapError::Invalid(format!(
            "session name {name:?} has no usable characters after CLEANSTRING"
        )));
    }
    Ok(clean)
}

/// `CROPSESSIONSHOT` crop geometry (dead in 5.5; source 77879–77986).
///
/// The original captured `(0, 1086/1440*H)` to `(310/2560*W, +300/1440*H)` of
/// the desktop and resized the result to 268×268. The capture, resize, BMP
/// save and replacement dialog (F61) are ported in
/// `modtool-gui::cropsession_ui`; this module only supplies the crop
/// rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropRect {
    /// Left desktop coordinate.
    pub left: f64,
    /// Top desktop coordinate.
    pub top: f64,
    /// Right desktop coordinate.
    pub right: f64,
    /// Bottom desktop coordinate.
    pub bottom: f64,
    /// Crop width.
    pub width: f64,
    /// Crop height.
    pub height: f64,
    /// Target thumbnail width after resize (268).
    pub target_width: u32,
    /// Target thumbnail height after resize (268).
    pub target_height: u32,
}

/// Compute the `CROPSESSIONSHOT` desktop crop rectangle (source 77887–77890).
pub fn session_shot_crop(desktop_width: f64, desktop_height: f64) -> CropRect {
    let left = 0.0;
    let top = 1086.0 / 1440.0 * desktop_height;
    let right = 310.0 / 2560.0 * desktop_width;
    let bottom = top + 300.0 / 1440.0 * desktop_height;
    CropRect {
        left,
        top,
        right,
        bottom,
        width: right - left,
        height: bottom - top,
        target_width: 268,
        target_height: 268,
    }
}

// ---------------------------------------------------------------------------
// Shared XML helpers for the session mod
// ---------------------------------------------------------------------------

fn require_modops(document: &Document, what: &str) -> Result<NodeId, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid(format!("{what} has no root element")))?;
    if document.name(root) != Some("ModOps") {
        return Err(WorldMapError::Invalid(format!(
            "{what} root is <{}>, expected <ModOps>",
            document.name(root).unwrap_or("?")
        )));
    }
    Ok(root)
}

fn parse_empty_modops() -> Result<Document, WorldMapError> {
    Document::parse("<ModOps></ModOps>").map_err(WorldMapError::from)
}

fn load_asset_document(layout: &WorldMapLayout) -> Result<(Document, bool), WorldMapError> {
    let path = layout.asset_path();
    if path.is_file() {
        let document = read_document(&path)?;
        require_modops(&document, "assets.xml")?;
        Ok((document, true))
    } else {
        Ok((parse_empty_modops()?, false))
    }
}

fn save_asset_document(layout: &WorldMapLayout, document: &Document) -> Result<(), WorldMapError> {
    save_pretty(document, &layout.asset_path())?;
    Ok(())
}

/// Append XML fragments (already escaped) as children of the `<ModOps>` root.
fn append_fragments(document: &mut Document, fragments: &str) -> Result<usize, WorldMapError> {
    let root = require_modops(document, "assets.xml")?;
    let wrapper = format!("<Fragment>{fragments}</Fragment>");
    let source = Document::parse(&wrapper)?;
    let source_root = source
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("fragment wrapper has no root".to_owned()))?;
    let before = document.child_elements(root).count();
    import_children(document, &source, source_root, root)?;
    Ok(document.child_elements(root).count().saturating_sub(before))
}

fn comment_text(raw: &str) -> String {
    xml_comment_text(raw)
}

// ---------------------------------------------------------------------------
// Text assets (create / rename / remove)
// ---------------------------------------------------------------------------

fn find_texts_document(layout: &WorldMapLayout) -> Result<(Document, String), WorldMapError> {
    let german = layout.texts_path("german");
    if german.is_file() {
        let document = read_document(&german)?;
        require_modops(&document, "texts_german.xml")?;
        return Ok((document, "german".to_owned()));
    }
    for language in TEXT_LANGUAGES {
        let path = layout.texts_path(language);
        if path.is_file() {
            let document = read_document(&path)?;
            require_modops(&document, &format!("texts_{language}.xml"))?;
            return Ok((document, language.to_owned()));
        }
    }
    Ok((parse_empty_modops()?, "german".to_owned()))
}

/// Read all custom `Text` entries from the session mod's text files (German
/// preferred, then the first available language).
pub fn load_session_texts(
    layout: &WorldMapLayout,
) -> Result<BTreeMap<String, String>, WorldMapError> {
    let (document, _) = find_texts_document(layout)?;
    let root = require_modops(&document, "texts")?;
    let mut texts = BTreeMap::new();
    for node in xpath::select_nodes(&document, root, "//ModOp/Text")? {
        let Some(guid) = first_child_text(&document, node, "GUID") else {
            continue;
        };
        let guid = guid.trim().to_owned();
        if guid.is_empty() {
            continue;
        }
        let text = first_child_text(&document, node, "Text").unwrap_or_default();
        texts.insert(guid, text);
    }
    Ok(texts)
}

fn ensure_text_anchor(document: &mut Document) -> Result<NodeId, WorldMapError> {
    let root = require_modops(document, "texts")?;
    for child in document.child_elements(root) {
        if document.name(child) != Some("ModOp") {
            continue;
        }
        let is_anchor = document
            .attr(child, "Type")
            .is_some_and(|value| value == "add")
            && document
                .attr(child, "Path")
                .is_some_and(|value| value == "/TextExport/Texts");
        if is_anchor {
            return Ok(child);
        }
    }
    let anchor = document.new_element("ModOp")?;
    document.set_attr(anchor, "Type", "add")?;
    document.set_attr(anchor, "Path", "/TextExport/Texts")?;
    document.append_child(root, anchor)?;
    Ok(anchor)
}

fn set_text_entry(document: &mut Document, guid: &str, text: &str) -> Result<(), WorldMapError> {
    let anchor = ensure_text_anchor(document)?;
    let existing: Vec<NodeId> = document
        .children_named(anchor, "Text")
        .filter(|&node| {
            document
                .child(node, "GUID")
                .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
                .unwrap_or(false)
        })
        .collect();
    for node in existing {
        if document.parent(node).is_some() {
            document.remove(node)?;
        }
    }
    let entry = document.new_element("Text")?;
    let guid_node = document.new_element("GUID")?;
    document.set_text_content(guid_node, guid)?;
    let text_node = document.new_element("Text")?;
    if !text.is_empty() {
        document.set_text_content(text_node, text)?;
    }
    document.append_child(entry, guid_node)?;
    document.append_child(entry, text_node)?;
    document.append_child(anchor, entry)?;
    Ok(())
}

fn remove_text_entry(document: &mut Document, guid: &str) -> Result<bool, WorldMapError> {
    let root = require_modops(document, "texts")?;
    let mut removed = false;
    for node in xpath::select_nodes(document, root, "//ModOp/Text")? {
        let matches = document
            .child(node, "GUID")
            .map(|guid_node| csharp_inner_text(document, guid_node).trim() == guid)
            .unwrap_or(false);
        if matches && document.parent(node).is_some() {
            document.remove(node)?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Save the German text asset and copy the same bytes to all eleven other
/// languages (all twelve [`TEXT_LANGUAGES`] plus German). Returns the written
/// paths with the German file first.
fn write_all_text_languages(
    layout: &WorldMapLayout,
    document: &Document,
) -> Result<Vec<PathBuf>, WorldMapError> {
    let german = layout.texts_path("german");
    save_pretty(document, &german)?;
    let bytes = fs::read(&german).map_err(|source| io_error(&german, source))?;
    let mut written = vec![german];
    for language in TEXT_LANGUAGES {
        let path = layout.texts_path(language);
        write_atomic(&path, &bytes)?;
        written.push(path);
    }
    Ok(written)
}

fn welcome_text(session_name: &str) -> String {
    format!("\"{session_name}\" betreten")
}

// ---------------------------------------------------------------------------
// Asset helpers for CREATESESSION / REMOVESESSION
// ---------------------------------------------------------------------------

/// A session reference used for the `SessionSwitch` list and comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name (`TEXTFORID`).
    pub name: String,
}

/// A known existing session used for `TransferData` durations/directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name.
    pub name: String,
    /// Dummy world X text.
    pub x: String,
    /// Dummy world Z text.
    pub z: String,
}

impl TransferPeer {
    /// Numeric X/Z coordinates.
    pub fn coordinates(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, &format!("session {} x", self.guid))?;
        let z = parse_coordinate(&self.z, &format!("session {} z", self.guid))?;
        Ok((x, z))
    }
}

fn modop_session_switch(peer: &SessionPeer) -> String {
    format!(
        "<ModOp Type=\"add\" GUID=\"{SESSION_SWITCH_ANCHOR_GUID}\" Path=\"//RouteAlchemy/SessionSwitch\">\n\
         <Item>\n\
         <!-- {} -->\n\
         <LeavingSession>{}</LeavingSession>\n\
         <LoadedGood>{SESSION_SWITCH_LOADED_GOOD}</LoadedGood>\n\
         <UpgradedGood>{SESSION_SWITCH_UPGRADED_GOOD}</UpgradedGood>\n\
         </Item>\n\
         </ModOp>\n",
        comment_text(&peer.name),
        xml_escape_text(&peer.guid)
    )
}

/// The "Shrink Crown Falls" replacement ModOp (`Trelawney`, source 77258–77282
/// and 77595–77615).
fn modop_trelawney() -> String {
    format!(
        "<ModOp Type=\"Replace\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\" Path=\"/\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{MAP_TEMPLATE_ANCHOR_GUID}</GUID>\n\
         <Name>moderate_c_01</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>Moderate</TemplateRegion>\n\
         <TemplateMapType>Archipelago</TemplateMapType>\n\
         <TemplateSubRegion>SecondaryRegion</TemplateSubRegion>\n\
         <FixedPreplacedParticipants>\n\
         <Item>\n\
         <ParticipantID>Third_party_06_Nate</ParticipantID>\n\
         </Item>\n\
         <Item>\n\
         <ParticipantID>Third_party_09_Vasco_Silva</ParticipantID>\n\
         </Item>\n\
         </FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n"
    )
}

fn transfer_item(peer_guid: &str, comment: &str, duration: i64, direction: &str) -> String {
    format!(
        "<Item>\n\
         <!-- {} -->\n\
         <Session>{}</Session>\n\
         <Duration>{duration}</Duration>\n\
         <Direction>{direction}</Direction>\n\
         </Item>\n",
        comment_text(comment),
        xml_escape_text(peer_guid)
    )
}

fn icon_asset_fragment(anchor: &str, guid: &str, name: &str, icon_filename: &str) -> String {
    format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{anchor}\">\n\
         <Asset>\n\
         <Template>Icon</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         <IconFilename>{}</IconFilename>\n\
         </Standard>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        xml_escape_text(guid),
        xml_escape_text(name),
        xml_escape_text(icon_filename)
    )
}

/// Build the asset ModOps appended by `CREATESESSION` (source 77552–77849).
#[allow(clippy::too_many_arguments)]
fn build_session_fragments(
    request: &CreateSessionRequest<'_>,
    session_guid: &str,
    clean_name: &str,
    guid_template: &str,
    guid_trading_background: &str,
    guid_trading_icon: &str,
    guid_worldmap_background: &str,
    guid_keymap: &str,
    transfer_items_new_session: &[(TransferPeer, i64)],
    peer_transfer_entries: &[(TransferPeer, i64)],
) -> String {
    let session_name = request.session_name;
    let region = request.region;
    let mut fragments = String::new();

    // 1. Session switch list: all custom sessions (including the new one).
    for peer in request.custom_sessions {
        fragments.push_str(&modop_session_switch(peer));
    }

    // 2. Optional Crown Falls replacement.
    if request.replace_trelawney {
        fragments.push_str(&modop_trelawney());
    }

    // 3. Session asset.
    let mut transfer_data = String::new();
    for (peer, duration) in transfer_items_new_session {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(request.world_x, peer_x, request.world_z, peer_z);
        transfer_data.push_str(&transfer_item(&peer.guid, &peer.name, *duration, direction));
    }
    let region_node = match region.region_asset_guid() {
        Some(guid) => format!("<Region>{guid}</Region>\n"),
        None => String::new(),
    };
    let session_asset = format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{SESSION_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>{}</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{SESSION_STANDARD_NAME}</Name>\n\
         <IconFilename>data/modgraphics/{}.png</IconFilename>\n\
         </Standard>\n\
         <Session>\n\
         <MapTemplate>{}</MapTemplate>\n\
         <CameraLoopSequence1>{CAMERA_LOOP_SEQUENCE_1}</CameraLoopSequence1>\n\
         <CameraLoopSequence2>{CAMERA_LOOP_SEQUENCE_2}</CameraLoopSequence2>\n\
         <AllowAdvancedCameraSettings>1</AllowAdvancedCameraSettings>\n\
         {region_node}<TransferData>\n\
         {transfer_data}</TransferData>\n\
         <SpawnStartShipAndKontor>0</SpawnStartShipAndKontor>\n\
         <SecondPartiesMaySettleHere>1</SecondPartiesMaySettleHere>\n\
         <WorldMapCardBackground>{guid_worldmap_background}</WorldMapCardBackground>\n\
         <WorldMapAsset>{}</WorldMapAsset>\n\
         <SecondPartyReferenceUnlock>{SECOND_PARTY_REFERENCE_UNLOCK}</SecondPartyReferenceUnlock>\n\
         <SecondPartyForceFollowPlayer>1</SecondPartyForceFollowPlayer>\n\
         <SecondPartyMotivation>\n\
         <TargetPopulation>{SECOND_PARTY_POPULATION}</TargetPopulation>\n\
         <TargetAmount>{SECOND_PARTY_AMOUNT}</TargetAmount>\n\
         </SecondPartyMotivation>\n\
         </Session>\n\
         <Text>\n\
         <LocaText>\n\
         <English>\n\
         <Text>{}</Text>\n\
         <Status>Exported</Status>\n\
         <ExportCount>2</ExportCount>\n\
         </English>\n\
         </LocaText>\n\
         </Text>\n\
         <Locked>\n\
         <DefaultLockedState>0</DefaultLockedState>\n\
         </Locked>\n\
         <WorldMapSound>\n\
         <UIClickEvent>{WORLD_MAP_SOUND_EVENT}</UIClickEvent>\n\
         </WorldMapSound>\n\
         </Values>\n\
         <ModTool>\n\
         <UsedGUIDs>{guid_template};{guid_trading_background};{guid_trading_icon};{guid_worldmap_background};{guid_keymap}</UsedGUIDs>\n\
         </ModTool>\n\
         </Asset>\n\
         </ModOp>\n",
        region.template_name(),
        xml_escape_text(session_guid),
        xml_escape_text(clean_name),
        xml_escape_text(guid_template),
        xml_escape_text(region.world_map_asset()),
        xml_escape_text(clean_name),
    );
    fragments.push_str(&session_asset);

    // 4. Coop session icon notification item.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"500927\" Path=\"/Values/SideNotificationsArchive/CoopSessionIcons\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>data/ui/2kimages/main/icons/icon_session_{}.png</Icon>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid),
        xml_escape_text(clean_name)
    ));

    // 5–7. The three icon assets.
    fragments.push_str(&icon_asset_fragment(
        "501683",
        guid_trading_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/session_btn_{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "501342",
        guid_trading_icon,
        &format!("{session_name} Icon"),
        &format!("data/modgraphics/{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "500875",
        guid_worldmap_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/bg_worldcard_{clean_name}.png"),
    ));

    // 8. Session list entry.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"501680\" Path=\"/Values/SessionScene/SessionList\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>{guid_trading_icon}</Icon>\n\
         <Text>{guid_keymap}</Text>\n\
         <Background>{guid_trading_background}</Background>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid)
    ));

    // 9. World-map release list.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"180036\" Path=\"/Values/WorldMap/ReleaseSessions\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(session_guid)
    ));

    // 10. TransferData item in every other known session (direction to the new
    //     session). The comment is the new session's name (fix, source 77746
    //     used the peer's name).
    for (peer, duration) in peer_transfer_entries {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(peer_x, request.world_x, peer_z, request.world_z);
        fragments.push_str(&format!(
            "<ModOp Type=\"add\" GUID=\"{}\" Path=\"/Values/Session/TransferData\">\n\
             {}</ModOp>\n",
            xml_escape_text(&peer.guid),
            transfer_item(session_guid, session_name, *duration, direction)
        ));
    }

    // 11. MapTemplate asset.
    let mut participants = String::new();
    for (index, trader) in SESSION_TRADERS.iter().enumerate() {
        if request.traders.get(index).copied().unwrap_or(false) {
            participants.push_str(&format!(
                "<Item>\n<ParticipantID>{}</ParticipantID>\n</Item>\n",
                trader.id
            ));
        }
    }
    fragments.push_str(&format!(
        "<ModOp Type=\"addNextSibling\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/sessions/maps/{}/{}.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>{}</TemplateRegion>\n\
         <TemplateMapType>Corners</TemplateMapType>\n\
         <FixedPreplacedParticipants>\n\
         {participants}</FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        xml_escape_text(guid_template),
        xml_escape_text(clean_name),
        xml_escape_text(clean_name),
        xml_escape_text(clean_name),
        xml_escape_text(region.dir_name()),
    ));

    // 12. Key binding.
    fragments.push_str(&format!(
        "<ModOp Type=\"add\" GUID=\"2001271\" Path=\"/Values/GUIConfig/KeyBindings\">\n\
         <Item>\n\
         <DefaultKey>{}</DefaultKey>\n\
         <Command>{KEY_BINDING_COMMAND_PREFIX}({})</Command>\n\
         <Text>{guid_keymap}</Text>\n\
         <Active>Session;WorldMap</Active>\n\
         <Identifier>{}</Identifier>\n\
         </Item>\n\
         </ModOp>\n",
        xml_escape_text(request.keyboard_shortcut),
        xml_escape_text(session_guid),
        xml_escape_text(session_guid)
    ));
    fragments
}

/// Request for [`create_session`] (`CREATESESSION`, source 77552–77849).
///
/// The five auxiliary GUIDs (map template, trading background, trading icon,
/// world-map background, key map) are allocated through the supplied
/// [`GuidRegistry`] by [`create_session`], exactly like the five
/// `GETFREEGUID("1999807000")` calls in the original.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateSessionRequest<'a> {
    /// New session GUID (`GETFREEGUID("1999807000")`).
    pub session_guid: &'a str,
    /// New session display name.
    pub session_name: &'a str,
    /// Selected region.
    pub region: SessionRegion,
    /// Chosen layout stem (`GETSESSIONNAME`); `None` copies `<Region>.*`.
    pub layout: Option<&'a str>,
    /// Six trader checkboxes.
    pub traders: [bool; 6],
    /// Key-binding default key.
    pub keyboard_shortcut: &'a str,
    /// Full-precision world X (`CALCX($ADDX)`).
    pub world_x: f64,
    /// Full-precision world Z (`CALCZ($ADDY)`).
    pub world_z: f64,
    /// Known existing sessions (excluding the new one) that receive
    /// `TransferData` entries and durations.
    pub transfer_peers: &'a [TransferPeer],
    /// Custom sessions including the new one, in list order, for the
    /// `SessionSwitch` ModOps.
    pub custom_sessions: &'a [SessionPeer],
    /// `$G_REPLACE_TRELAWNEY`.
    pub replace_trelawney: bool,
}

/// Result of [`create_session`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCreateReport {
    /// Session GUID.
    pub session_guid: String,
    /// `CLEANSTRING` folder/icon stem.
    pub clean_name: String,
    /// Region.
    pub region: Option<SessionRegion>,
    /// Session map folder.
    pub session_dir: PathBuf,
    /// Files copied into the mod.
    pub files_copied: Vec<PathBuf>,
    /// Asset file written.
    pub asset_path: PathBuf,
    /// Text files written (German first).
    pub text_files: Vec<PathBuf>,
    /// Image/text assets touched.
    pub modops_appended: usize,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

fn ensure_source_file(path: &Path) -> Result<(), WorldMapError> {
    if path.is_file() {
        Ok(())
    } else {
        Err(WorldMapError::MissingFile(path.to_path_buf()))
    }
}

/// `CREATESESSION($SESSION_GUID, $SESSION_NAME, $WMFLAGS, $REGION, $IX, $IY,
/// $NEWSESSION)` (source 77552–77849): copy the session map/UI files and add
/// the session, template, icon, text, transfer-data, release, key-binding and
/// session-switch ModOps.
///
/// The caller must already have added the dummy group/spline records (`
/// AssetFix -w` → [`assetfix::fix_world_map`] in [`WorldMapEditor::add_session`])
/// and allocated a free GUID. `custom_sessions` must include the new session
/// and every existing custom session in list order; `transfer_peers` holds
/// every existing *known* session (the original used `$WMFLAGS`, which was the
/// known-session list unless "Show other" changed it — see deviation 9).
///
/// All source files are validated before the first write. The chosen layout
/// is copied directly from `res/Sessions/<Region>/<layout>.*`; `res` is not
/// modified. The five auxiliary GUIDs are allocated through `registry` in the
/// same order as the original five `GETFREEGUID("1999807000")` calls. Duplicate
/// display/clean names are rejected by [`WorldMapEditor::add_session`], which
/// knows the current session list; a direct caller of `create_session` must
/// check the name itself.
pub fn create_session(
    layout: &WorldMapLayout,
    request: &CreateSessionRequest<'_>,
    registry: &mut GuidRegistry,
) -> Result<SessionCreateReport, WorldMapError> {
    let session_guid = request.session_guid.trim();
    validate_guid_token(session_guid)?;
    let guid_value = session_guid
        .parse::<u64>()
        .map_err(|_| WorldMapError::Invalid(format!("invalid session GUID {session_guid:?}")))?;
    if guid_value < u64::from(BASE_GUID_LOWEST) {
        return Err(WorldMapError::NotCustomSession(session_guid.to_owned()));
    }
    let session_name = request.session_name.trim();
    let clean_name = validate_session_name(session_name)?;
    if request.replace_trelawney {
        ensure_source_file(&layout.res_sessions_dir().join("Trelawney/trelawney.a7t"))?;
        ensure_source_file(&layout.res_sessions_dir().join("Trelawney/trelawney.a7te"))?;
        ensure_source_file(
            &layout
                .res_sessions_dir()
                .join("Trelawney/trelawney.a7tinfo"),
        )?;
    }
    for peer in request.transfer_peers {
        validate_guid_token(&peer.guid)?;
        // Validate coordinates before touching any file.
        peer.coordinates()?;
    }
    for peer in request.custom_sessions {
        validate_guid_token(&peer.guid)?;
    }
    if request
        .transfer_peers
        .iter()
        .any(|peer| peer.guid == session_guid)
    {
        return Err(WorldMapError::Invalid(
            "transfer_peers must not contain the new session".to_owned(),
        ));
    }
    if !request
        .custom_sessions
        .iter()
        .any(|peer| peer.guid == session_guid)
    {
        return Err(WorldMapError::Invalid(
            "custom_sessions must include the new session".to_owned(),
        ));
    }

    // Validate the layout source files and UI images before writing anything.
    let preview = layout_preview(layout, request.region, request.layout)?;
    ensure_source_file(&preview.a7t)?;
    ensure_source_file(&preview.a7te)?;
    ensure_source_file(&preview.a7tinfo)?;
    let ui_dir = layout
        .res_sessions_dir()
        .join(format!("{}_ui", request.region.dir_name()))
        .join("modgraphics");
    ensure_source_file(&ui_dir.join("bg_worldcard.png"))?;
    ensure_source_file(&ui_dir.join("icon.png"))?;
    ensure_source_file(&ui_dir.join("session_btn.png"))?;

    // Load the asset and text documents and construct the new content in
    // memory before writing.
    let (mut asset, _asset_existed) = load_asset_document(layout)?;
    xml_delete_nodes(&mut asset, "//ModOp[@GUID=\"140011\"]")?;
    xml_delete_nodes(
        &mut asset,
        &format!("//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]"),
    )?;

    let guid_template = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session map template")?
        .to_string();
    let guid_trading_background = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session trading background")?
        .to_string();
    let guid_trading_icon = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session trading icon")?
        .to_string();
    let guid_worldmap_background = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session world map background")?
        .to_string();
    let guid_keymap = registry
        .allocate_from(Guid::new(SESSION_GUID_BASE), "session key map")?
        .to_string();

    let mut transfer_items = Vec::with_capacity(request.transfer_peers.len());
    let mut peer_entries = Vec::with_capacity(request.transfer_peers.len());
    for peer in request.transfer_peers {
        let (peer_x, peer_z) = peer.coordinates()?;
        let duration = get_duration(peer_x, request.world_x, peer_z, request.world_z);
        transfer_items.push((peer.clone(), duration));
        peer_entries.push((peer.clone(), duration));
    }
    let fragments = build_session_fragments(
        request,
        session_guid,
        &clean_name,
        &guid_template,
        &guid_trading_background,
        &guid_trading_icon,
        &guid_worldmap_background,
        &guid_keymap,
        &transfer_items,
        &peer_entries,
    );
    let appended = append_fragments(&mut asset, &fragments)?;

    let (mut texts, _language) = find_texts_document(layout)?;
    set_text_entry(&mut texts, session_guid, session_name)?;
    set_text_entry(&mut texts, &guid_keymap, &welcome_text(session_name))?;

    // Everything is built; copy files and save.
    let mut report = SessionCreateReport {
        session_guid: session_guid.to_owned(),
        clean_name: clean_name.clone(),
        region: Some(request.region),
        session_dir: layout
            .session_mod_dir()
            .join(SESSIONS_MAPS_REL)
            .join(&clean_name),
        asset_path: layout.asset_path(),
        warnings: Vec::new(),
        ..SessionCreateReport::default()
    };

    let session_dir = report.session_dir.clone();
    fs::create_dir_all(&session_dir).map_err(|source| io_error(&session_dir, source))?;
    for (source, extension) in [
        (&preview.a7t, "a7t"),
        (&preview.a7te, "a7te"),
        (&preview.a7tinfo, "a7tinfo"),
    ] {
        let destination = layout.session_map_path(&clean_name, extension);
        fs::copy(source, &destination).map_err(|source| io_error(&destination, source))?;
        report.files_copied.push(destination);
    }
    let graphics_dir = layout.session_mod_dir().join(MODGRAPHICS_REL);
    fs::create_dir_all(&graphics_dir).map_err(|source| io_error(&graphics_dir, source))?;
    for (source_name, destination_name) in [
        ("bg_worldcard.png", format!("bg_worldcard_{clean_name}.png")),
        ("icon.png", format!("{clean_name}.png")),
        ("session_btn.png", format!("session_btn_{clean_name}.png")),
    ] {
        let source = ui_dir.join(source_name);
        let destination = graphics_dir.join(destination_name);
        fs::copy(&source, &destination).map_err(|source| io_error(&destination, source))?;
        report.files_copied.push(destination);
    }
    if request.replace_trelawney {
        let trelawney_dir = layout
            .session_mod_dir()
            .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
        fs::create_dir_all(&trelawney_dir).map_err(|source| io_error(&trelawney_dir, source))?;
        for (source_name, destination_name) in [
            ("trelawney.a7t", "moderate_c_01.a7t"),
            ("trelawney.a7te", "moderate_c_01.a7te"),
            ("trelawney.a7tinfo", "moderate_c_01.a7tinfo"),
        ] {
            let source = layout
                .res_sessions_dir()
                .join("Trelawney")
                .join(source_name);
            let destination = trelawney_dir.join(destination_name);
            fs::copy(&source, &destination).map_err(|source| io_error(&destination, source))?;
            report.files_copied.push(destination);
        }
    } else {
        let dlc01 = layout.session_mod_dir().join("data/dlc01");
        if dlc01.exists() {
            fs::remove_dir_all(&dlc01).map_err(|source| io_error(&dlc01, source))?;
        }
    }
    save_asset_document(layout, &asset)?;
    report.modops_appended = appended;
    report.text_files = write_all_text_languages(layout, &texts)?;
    Ok(report)
}

fn used_guids_for_session(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<Vec<String>>, WorldMapError> {
    let xpath = format!("//ModOp/Asset[Values/Standard/GUID=\"{session_guid}\"]/ModTool/UsedGUIDs");
    let Some(value) = xml_select_value(asset, &xpath)? else {
        return Ok(None);
    };
    let parts: Vec<String> = value
        .split(';')
        .map(|part| part.trim().to_owned())
        .collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Ok(None);
    }
    Ok(Some(parts))
}

fn session_keymap_guid(
    asset: &Document,
    session_guid: &str,
) -> Result<Option<String>, WorldMapError> {
    let xpath = format!("//ModOp[Item/Identifier=\"{session_guid}\"]/Item/Text");
    if let Some(value) = xml_select_value(asset, &xpath)? {
        let value = value.trim();
        if !value.is_empty() {
            return Ok(Some(value.to_owned()));
        }
    }
    Ok(used_guids_for_session(asset, session_guid)?.and_then(|parts| parts.get(4).cloned()))
}

fn clean_name_from_template_filename(value: &str) -> Option<String> {
    let normalized = value.replace('\\', "/");
    let segments: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let maps_index = segments.iter().position(|part| *part == "maps")?;
    let candidate = segments.get(maps_index + 1)?;
    let clean = clean_string(candidate);
    if clean.is_empty() { None } else { Some(clean) }
}

fn clean_name_from_icon_filename(value: &str) -> Option<String> {
    let normalized = value.replace('\\', "/");
    let file_name = normalized.rsplit('/').next()?;
    let stem = file_name.strip_suffix(".png").unwrap_or(file_name);
    let stripped = stem
        .strip_prefix("bg_worldcard_")
        .or_else(|| stem.strip_prefix("session_btn_"))
        .unwrap_or(stem);
    let clean = clean_string(stripped);
    if clean.is_empty() || clean == "icon" || clean == "bg_worldcard" || clean == "session_btn" {
        return None;
    }
    Some(clean)
}

/// Extract every clean name associated with a session from the mod asset
/// (template path, UIM icon paths, session icon) so removal also works after a
/// rename (deviation 13).
fn session_clean_name_candidates(
    asset: &Document,
    guid: &str,
    used: Option<&[String]>,
    fallback_display: &str,
) -> Result<BTreeSet<String>, WorldMapError> {
    let mut candidates = BTreeSet::new();
    let display_clean = clean_string(fallback_display);
    if !display_clean.is_empty() {
        candidates.insert(display_clean);
    }
    let guid_clean = clean_string(guid);
    if !guid_clean.is_empty() {
        candidates.insert(guid_clean);
    }
    if let Some(parts) = used {
        if let Some(template) = parts.first() {
            validate_guid_token(template)?;
            let xpath = format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{template}\"]/Asset/Values/MapTemplate/TemplateFilename"
            );
            if let Some(value) = xml_select_value(asset, &xpath)?
                && let Some(clean) = clean_name_from_template_filename(&value)
            {
                candidates.insert(clean);
            }
        }
        for part in parts.iter().take(4) {
            validate_guid_token(part)?;
            let xpath = format!(
                "//ModOp[Asset/Values/Standard/GUID=\"{part}\"]/Asset/Values/Standard/IconFilename"
            );
            if let Some(value) = xml_select_value(asset, &xpath)?
                && let Some(clean) = clean_name_from_icon_filename(&value)
            {
                candidates.insert(clean);
            }
        }
    }
    Ok(candidates)
}

/// Result of [`remove_session`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionRemoveReport {
    /// Guid removed.
    pub guid: String,
    /// Clean names whose files were checked.
    pub clean_names: Vec<String>,
    /// Files removed.
    pub removed_files: Vec<PathBuf>,
    /// ModOp elements removed.
    pub removed_modops: usize,
    /// Text GUIDs removed (session and key map).
    pub removed_texts: Vec<String>,
    /// Number of `SessionSwitch` ModOps rebuilt for remaining custom sessions.
    pub session_switch_items: usize,
    /// Non-fatal problems (for example a malformed `UsedGUIDs` value).
    pub warnings: Vec<String>,
}

/// `REMOVESESSION($SESSION_GUID, $FORCE = 0)` (source 77491–77551): remove the
/// session's files, ModOps and text labels.
///
/// The original `$FORCE` parameter is unused; a Rust `force` argument would
/// have no effect either, so it is omitted. This function does **not** touch
/// the world-map XML — the original handler first ran `AssetFix.exe -d`
/// ([`assetfix::delete_world_map`]); [`WorldMapEditor::delete_session`]
/// performs both in order.
///
/// Improvements over the original:
/// * clean names are resolved from the asset (`TemplateFilename`, icon paths)
///   as well as the current display name, so renamed sessions do not leak
///   files;
/// * the `SessionSwitch` list is rebuilt from `remaining_custom_sessions`
///   (pass `Some` after deleting the world-map entries; `None` only removes
///   the deleted session's own switch item);
/// * a malformed/missing `UsedGUIDs` is reported and the session asset is still
///   removed (related template/icon ModOps may then remain, as in the legacy
///   code).
pub fn remove_session(
    layout: &WorldMapLayout,
    session_guid: &str,
    names: &NameTable,
    remaining_custom_sessions: Option<&[SessionPeer]>,
) -> Result<SessionRemoveReport, WorldMapError> {
    let guid = session_guid.trim();
    validate_guid_token(guid)?;
    let guid_value = guid
        .parse::<u64>()
        .map_err(|_| WorldMapError::Invalid(format!("invalid session GUID {guid:?}")))?;
    if guid_value < u64::from(BASE_GUID_LOWEST) {
        return Err(WorldMapError::NotCustomSession(guid.to_owned()));
    }
    let asset_path = layout.asset_path();
    if !asset_path.is_file() {
        return Err(WorldMapError::MissingFile(asset_path));
    }
    let mut asset = read_document(&asset_path)?;
    require_modops(&asset, "assets.xml")?;

    let mut report = SessionRemoveReport {
        guid: guid.to_owned(),
        ..SessionRemoveReport::default()
    };
    let display_name = names.text_for_id(guid);
    let display_name = if display_name == guid {
        String::new()
    } else {
        display_name
    };
    let used = used_guids_for_session(&asset, guid)?;
    let keymap = session_keymap_guid(&asset, guid)?;
    if used.is_none() {
        report.warnings.push(format!(
            "UsedGUIDs missing or malformed for session {guid}; related template/icon ModOps may remain"
        ));
    }
    let candidates = session_clean_name_candidates(&asset, guid, used.as_deref(), &display_name)?;
    report.clean_names = candidates.iter().cloned().collect();

    let mut xpaths: Vec<String> = vec![
        format!("//ModOp[Item/Session='{guid}']"),
        format!("//ModOp[Asset/Values/Standard/GUID='{guid}']"),
        format!("//ModOp[Item/Identifier='{guid}']"),
    ];
    if let Some(keymap) = &keymap {
        validate_guid_token(keymap)?;
        xpaths.push(format!("//ModOp[Item/Text='{keymap}']"));
    }
    if let Some(parts) = &used {
        if parts.len() != 5 {
            report.warnings.push(format!(
                "UsedGUIDs has {} parts (expected 5); only the session asset is removed",
                parts.len()
            ));
        } else {
            for part in parts.iter().take(4) {
                validate_guid_token(part)?;
                xpaths.push(format!("//ModOp[Asset/Values/Standard/GUID='{part}']"));
            }
        }
    }
    for xpath_expression in &xpaths {
        report.removed_modops += xml_delete_nodes(&mut asset, xpath_expression)?;
    }

    // SessionSwitch list.
    match remaining_custom_sessions {
        Some(remaining) => {
            xml_delete_nodes(&mut asset, "//ModOp[@GUID=\"140011\"]")?;
            let mut fragments = String::new();
            for peer in remaining {
                let value = peer.guid.parse::<u64>().map_err(|_| {
                    WorldMapError::Invalid(format!("invalid peer GUID {:?}", peer.guid))
                })?;
                if value >= u64::from(BASE_GUID_LOWEST) {
                    fragments.push_str(&modop_session_switch(peer));
                }
            }
            if !fragments.is_empty() {
                report.session_switch_items = append_fragments(&mut asset, &fragments)?;
            }
        }
        None => {
            xml_delete_nodes(
                &mut asset,
                &format!("//ModOp[Item/LeavingSession='{guid}']"),
            )?;
        }
    }

    // Texts: remove the session and key-map labels, then synchronise all
    // languages.
    let (mut texts, _language) = find_texts_document(layout)?;
    if remove_text_entry(&mut texts, guid)? {
        report.removed_texts.push(guid.to_owned());
    }
    if let Some(keymap) = &keymap
        && remove_text_entry(&mut texts, keymap)?
    {
        report.removed_texts.push(keymap.clone());
    }
    save_asset_document(layout, &asset)?;
    write_all_text_languages(layout, &texts)?;

    // Files.
    for clean in &candidates {
        for extension in ["a7t", "a7te", "a7tinfo"] {
            let path = layout.session_map_path(clean, extension);
            if path.is_file() {
                fs::remove_file(&path).map_err(|source| io_error(&path, source))?;
                report.removed_files.push(path);
            }
        }
        let session_dir = layout.session_mod_dir().join(SESSIONS_MAPS_REL).join(clean);
        if session_dir.is_dir() {
            // Only remove the folder when empty (never recursive delete
            // unrelated files).
            let _ = fs::remove_dir(&session_dir);
        }
        let graphics_dir = layout.session_mod_dir().join(MODGRAPHICS_REL);
        for file_name in [
            format!("bg_worldcard_{clean}.png"),
            format!("{clean}.png"),
            format!("session_btn_{clean}.png"),
        ] {
            let path = graphics_dir.join(file_name);
            if path.is_file() {
                fs::remove_file(&path).map_err(|source| io_error(&path, source))?;
                report.removed_files.push(path);
            }
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// WorldMapEditor
// ---------------------------------------------------------------------------

/// Reference to the currently loaded route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRef {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
}

/// Result of [`WorldMapEditor::select_connection`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedRoute {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Spline name.
    pub spline_name: String,
    /// Waypoints loaded from `ApproximationPoints` (world coordinates).
    pub points: Vec<RoutePoint>,
    /// Number of points before the optional `>64` reduction.
    pub original_count: usize,
    /// `true` when [`reduce_route_to_max`] was applied.
    pub reduced: bool,
}

/// Result of [`WorldMapEditor::save_route`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteSaveReport {
    /// From GUID.
    pub from_guid: String,
    /// To GUID.
    pub to_guid: String,
    /// Forward spline name.
    pub forward_name: String,
    /// Reverse spline name.
    pub reverse_name: String,
    /// `$WMAUTOBACK`.
    pub auto_reverse: bool,
    /// `true` when a missing reverse spline was created (fix).
    pub reverse_created: bool,
    /// Forward spline was updated.
    pub forward_updated: bool,
    /// Reverse spline was updated.
    pub reverse_updated: bool,
    /// Waypoints written.
    pub points_written: usize,
    /// Control points appended by the spline writer.
    pub control_points_appended: usize,
    /// Approximation points appended by the spline writer.
    pub approximation_points_appended: usize,
    /// Non-fatal notes (for example a missing reverse spline that could not be
    /// created).
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::close`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloseReport {
    /// `true` when the edited XML was converted back to `world_map_01.fc`.
    pub saved: bool,
    /// `true` when `.last` backups were restored because changes were
    /// discarded.
    pub restored: bool,
    /// `world_map_01.xml` removed.
    pub xml_removed: bool,
    /// Non-fatal problems (missing backups).
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::add_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddSessionReport {
    /// Allocated session GUID.
    pub guid: String,
    /// Chosen display name.
    pub name: String,
    /// Clean folder/icon stem.
    pub clean_name: String,
    /// Picture position that was clicked.
    pub map_pixel: MapPixel,
    /// World coordinates stored in the dummy (`6` decimals).
    pub world_x: String,
    /// World Z stored in the dummy.
    pub world_z: String,
    /// `AssetFix -w` (`fixWorldMap`) report.
    pub world_map: FixWorldMapReport,
    /// `CREATESESSION` report.
    pub session: SessionCreateReport,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::delete_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteSessionReport {
    /// Deleted GUID.
    pub guid: String,
    /// `AssetFix -d` (`deleteWorldMap`) report.
    pub world_map: DeleteWorldMapReport,
    /// `REMOVESESSION` report.
    pub session: SessionRemoveReport,
    /// Obsolete per-session mod folders (`mods/[Session] <clean>`) removed by
    /// the `WORLDMAPPER` delete handler (source 77390–77395).
    pub removed_legacy_mods: Vec<PathBuf>,
}

/// Result of [`WorldMapEditor::rename_session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameSessionReport {
    /// Renamed GUID.
    pub guid: String,
    /// Previous display name.
    pub old_name: String,
    /// New display name.
    pub new_name: String,
    /// `CLEANSTRING` of the new name (file/asset paths stay at their original
    /// clean names).
    pub clean_name: String,
    /// Key-map text GUID updated alongside the session label.
    pub keymap_guid: Option<String>,
    /// Text files rewritten.
    pub text_files: Vec<PathBuf>,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::reset_all_custom_sessions`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResetSessionsReport {
    /// Custom GUIDs that were present before the reset.
    pub removed_custom_sessions: Vec<String>,
    /// Folders removed (`data/config`, `data/modgraphics`, `data/sessions`).
    pub removed_paths: Vec<PathBuf>,
    /// `world_map_01.ok` copied over `world_map_01.fc`.
    pub restored_fc: bool,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

/// Result of [`WorldMapEditor::set_replace_trelawney`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplaceTrelawneyReport {
    /// New `$G_REPLACE_TRELAWNEY` state.
    pub enabled: bool,
    /// Files copied to `data/dlc01/...` when enabling.
    pub copied_files: Vec<PathBuf>,
    /// ModOp appended in the asset.
    pub modop_appended: bool,
    /// Non-fatal notes.
    pub warnings: Vec<String>,
}

fn source_fc_path(layout: &WorldMapLayout) -> Result<PathBuf, WorldMapError> {
    let mod_fc = layout.fc_path();
    if mod_fc.is_file() {
        return Ok(mod_fc);
    }
    let bundled = layout.res_session_mod_dir();
    if !bundled.is_dir() {
        return Err(WorldMapError::MissingFile(bundled));
    }
    let target = layout.session_mod_dir();
    copy_tree(&bundled, &target, false, true)?;
    if layout.fc_path().is_file() {
        Ok(layout.fc_path())
    } else {
        Err(WorldMapError::MissingFile(layout.fc_path()))
    }
}

/// GUI-ready controller for the world-map / Sessions editor (`WORLDMAPPER`).
///
/// It owns the working files, the parsed model, the selected session/route and
/// implements every AutoIt button handler as a method. All edits are written
/// immediately (atomic asset/text writes; `AssetFix`-equivalent spline writes);
/// `world_map_01.fc` is only rewritten by [`WorldMapEditor::close`] with
/// `save_changes = true`, exactly like `BTSAVECLOSE`/`BTSAVE`.
///
/// Opening converts `world_map_01.fc` → `world_map_01.xml` and keeps
/// `.fc.last`/`assets.xml.last` backups for the discard path. Use
/// [`WorldMapEditor::open`], then drive the GUI with
/// [`WorldMapEditor::select_session`], [`WorldMapEditor::connections`], etc.
#[derive(Debug, Clone)]
pub struct WorldMapEditor {
    /// Layout/paths.
    pub layout: WorldMapLayout,
    base_names: NameTable,
    mod_texts: BTreeMap<String, String>,
    names: NameTable,
    /// Converted XML file currently being edited.
    pub xml_path: PathBuf,
    /// Effective name table (base names plus session-mod texts).
    pub asset: Document,
    /// Parsed world-map model (refreshed after every structural edit).
    pub model: WorldMapModel,
    /// `$CHANGED`: unsaved world-map/asset edits exist.
    pub changed: bool,
    /// `$G_REPLACE_TRELAWNEY`.
    pub replace_trelawney: bool,
    /// `$WMAUTOBACK` (checked by default).
    pub auto_reverse: bool,
    /// `$WMSHOWALL`.
    pub show_all: bool,
    /// `$BTFLAGSTOGGLE` ("Show other").
    pub show_other: bool,
    /// `$G_REDUCE_SPLINES` (default 1): reduce loaded routes to 64 points.
    pub reduce_splines: bool,
    /// `$AUTOSAVE` checkbox (checked by default): the GUI calls
    /// [`WorldMapEditor::save_route`] after a drag when this is set
    /// (`BTSAVEQUIET`).
    pub autosave: bool,
    /// Selected session GUID.
    pub selected_session: Option<String>,
    /// Selected route connection.
    pub selected_connection: Option<ConnectionRef>,
    /// Current route waypoints (`$WMLIST`).
    pub route: Vec<RoutePoint>,
    /// Selected waypoint index.
    pub selected_route_point: Option<usize>,
    /// Last right-click position (picture-relative), used by "add session
    /// here".
    pub add_anchor: Option<MapPixel>,
    /// Whether the session-mod asset file existed when the editor opened.
    asset_existed_at_open: bool,
    /// Last route-save report.
    pub last_save: Option<RouteSaveReport>,
    /// Files touched by create/delete/replace operations: the bytes they had
    /// when first touched, or `None` when they did not exist. Restored by
    /// [`WorldMapEditor::close`] with `save_changes = false` so discarding
    /// changes cannot lose deleted maps or leave orphaned created files.
    file_backups: BTreeMap<PathBuf, Option<Vec<u8>>>,
    /// Contents of every `texts_*.xml` file when the editor opened.
    text_backups: BTreeMap<PathBuf, Option<Vec<u8>>>,
    /// Session-mod text entries when the editor opened.
    mod_texts_at_open: BTreeMap<String, String>,
}

impl WorldMapEditor {
    /// Open the editor over `layout`, using `base_names` as the global
    /// `TEXTFORID` dictionary (base-game names) and overlaying the name entries
    /// from the session mod's text files.
    ///
    /// Steps mirror `WORLDMAPPER` up to the message loop:
    /// 1. copy `res/Sessions/[Sessions] ModTool` when the mod's `.fc` is
    ///    missing;
    /// 2. copy `world_map_01.fc` and `assets.xml` to `.last`;
    /// 3. convert `.fc` → `world_map_01.xml` (in-process `fctohex`);
    /// 4. write `modtool.tag` (`[ModTool]` / `Sessions`);
    /// 5. load the asset, the Crown Falls replacement flag, the texts and the
    ///    model.
    ///
    /// `CHECKALIENSESSIONS` is not called automatically because its
    /// confirmation prompt is GUI-owned; call [`find_alien_sessions`] /
    /// [`disable_alien_sessions`] before opening.
    pub fn open(layout: WorldMapLayout, base_names: NameTable) -> Result<Self, WorldMapError> {
        let fc_path = source_fc_path(&layout)?;
        let xml_path = layout.xml_path();
        fs::create_dir_all(layout.world_map_dir())
            .map_err(|source| io_error(&layout.world_map_dir(), source))?;
        // Backups used by the discard/close path.
        fs::copy(&fc_path, layout.fc_backup_path())
            .map_err(|source| io_error(&layout.fc_backup_path(), source))?;
        let asset_path = layout.asset_path();
        let asset_existed = asset_path.is_file();
        if asset_existed {
            fs::copy(&asset_path, layout.asset_backup_path())
                .map_err(|source| io_error(&layout.asset_backup_path(), source))?;
        }
        let fc_bytes = fs::read(&fc_path).map_err(|source| io_error(&fc_path, source))?;
        let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
        write_atomic(&xml_path, &xml_bytes)?;
        let tag_path = layout.session_mod_dir().join(MODTOOL_TAG);
        write_atomic(&tag_path, b"[ModTool]\r\nSessions\r\n")?;

        let (asset, _) = load_asset_document(&layout)?;
        let replace_xpath = format!(
            "//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]/Asset/Template"
        );
        let replace_trelawney = xml_select_value(&asset, &replace_xpath)?.is_some();

        let mod_texts = load_session_texts(&layout)?;
        let mod_texts_at_open = mod_texts.clone();
        let mut text_backups = BTreeMap::new();
        for language in std::iter::once("german").chain(TEXT_LANGUAGES) {
            let path = layout.texts_path(language);
            let bytes = fs::read(&path).ok();
            text_backups.insert(path, bytes);
        }
        let mut names = base_names.clone();
        for (guid, text) in &mod_texts {
            names.insert(guid.clone(), text.clone());
        }
        let document = read_document(&xml_path)?;
        let model = build_world_map_model(&document, &names)?;
        Ok(Self {
            layout,
            base_names,
            mod_texts,
            names,
            xml_path,
            asset,
            model,
            changed: false,
            replace_trelawney,
            auto_reverse: true,
            show_all: false,
            show_other: false,
            reduce_splines: true,
            autosave: true,
            selected_session: None,
            selected_connection: None,
            route: Vec::new(),
            selected_route_point: None,
            add_anchor: None,
            asset_existed_at_open: asset_existed,
            last_save: None,
            file_backups: BTreeMap::new(),
            text_backups,
            mod_texts_at_open,
        })
    }

    /// Effective `TEXTFORID` table (base names + session-mod texts).
    pub fn names(&self) -> &NameTable {
        &self.names
    }

    /// Replace the base name table (for example after the GUI reloads the
    /// cache), keeping the session-mod text overlay.
    pub fn set_base_names(&mut self, base_names: NameTable) {
        self.base_names = base_names;
        self.rebuild_names();
    }

    fn rebuild_names(&mut self) {
        let mut names = self.base_names.clone();
        for (guid, text) in &self.mod_texts {
            names.insert(guid.clone(), text.clone());
        }
        self.names = names;
    }

    /// Snapshot files that an operation may create, overwrite or delete.
    /// Entries already captured by an earlier operation are kept.
    fn snapshot_files(
        &self,
        paths: impl IntoIterator<Item = PathBuf>,
    ) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut backups = BTreeMap::new();
        for path in paths {
            if self.file_backups.contains_key(&path) || backups.contains_key(&path) {
                continue;
            }
            let bytes = fs::read(&path).ok();
            backups.insert(path, bytes);
        }
        backups
    }

    fn snapshot_dlc01_files(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut paths = Vec::new();
        collect_files_under(
            &self.layout.session_mod_dir().join("data/dlc01"),
            &mut paths,
        );
        // The three Crown Falls targets may not exist yet; record explicit
        // `None` entries so discarding removes files created by enabling.
        for name in [
            "moderate_c_01.a7t",
            "moderate_c_01.a7te",
            "moderate_c_01.a7tinfo",
        ] {
            paths.push(
                self.layout
                    .session_mod_dir()
                    .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01")
                    .join(name),
            );
        }
        paths.sort();
        paths.dedup();
        self.snapshot_files(paths)
    }

    /// Re-read `world_map_01.xml` and `assets.xml` and rebuild the model.
    ///
    /// The XML file must exist (i.e. the editor must not have been closed with
    /// [`WorldMapEditor::close`]).
    pub fn reload_model(&mut self) -> Result<(), WorldMapError> {
        let document = read_document(&self.xml_path)?;
        self.model = build_world_map_model(&document, &self.names)?;
        let (asset, _) = load_asset_document(&self.layout)?;
        self.asset = asset;
        let replace_xpath = format!(
            "//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]/Asset/Template"
        );
        self.replace_trelawney = xml_select_value(&self.asset, &replace_xpath)?.is_some();
        Ok(())
    }

    /// All session rows in XML order.
    pub fn sessions(&self) -> &[SessionRow] {
        &self.model.sessions
    }

    /// `REFRESHCONNECTS` with the editor's current filter state.
    ///
    /// `detect_empty` mirrors the `$DETECT` argument (the hidden "detect empty"
    /// button passed 1).
    pub fn connections(&self, detect_empty: bool) -> Vec<ConnectionRow> {
        refresh_connects(
            &self.model,
            &ConnectOptions {
                detect_empty,
                show_other: self.show_other,
                show_all: self.show_all,
                auto_reverse: self.auto_reverse,
                selected_session: self.selected_session.clone(),
            },
        )
    }

    /// Session-list click handler (the `$WMFLAGS` branch, source 77173–77209):
    /// select a session, clear the loaded route and return the filtered
    /// connections.
    pub fn select_session(&mut self, guid: Option<&str>) -> Vec<ConnectionRow> {
        self.selected_session = guid.map(str::to_owned);
        self.selected_connection = None;
        self.route.clear();
        self.selected_route_point = None;
        self.connections(false)
    }

    /// Select a connection row and load its `ApproximationPoints` into the
    /// route list (the `$CONNECTS` click handler + `AssetFix -l` + the
    /// `$G_REDUCE_SPLINES` reduction, source 77132–77166).
    pub fn select_connection(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<LoadedRoute, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        let spline_name = format!("{from_guid}_{to_guid}");
        if !self
            .model
            .splines
            .iter()
            .any(|spline| spline.name == spline_name)
        {
            return Err(WorldMapError::SplineNotFound(spline_name));
        }
        let xpath = format!("//SplineData/v[Name='{spline_name}']/ApproximationPoints/i");
        let read = read_splines(&self.xml_path, &xpath)?;
        let original_count = read.points.len();
        let points: Vec<RoutePoint> = read
            .points
            .into_iter()
            .map(|(x, z)| RoutePoint::new(x, z))
            .collect();
        let (points, reduced) = if self.reduce_splines && points.len() > 64 {
            (reduce_route_to_max(&points, 64), true)
        } else {
            (points, false)
        };
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name,
        });
        self.route = points.clone();
        self.selected_route_point = None;
        Ok(LoadedRoute {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: self
                .selected_connection
                .as_ref()
                .map(|connection| connection.spline_name.clone())
                .unwrap_or_default(),
            points,
            original_count,
            reduced,
        })
    }

    /// Add a waypoint from picture-relative coordinates (the Ctrl+drag handler,
    /// source 77106–77114). The new point becomes the selected waypoint.
    pub fn add_route_point(&mut self, pixel: MapPixel) -> Result<RoutePoint, WorldMapError> {
        let point = route_point_from_pixel(pixel)?;
        self.route.push(point.clone());
        self.selected_route_point = Some(self.route.len() - 1);
        self.changed = true;
        Ok(point)
    }

    /// Delete selected waypoints (`$BTDELETE`, source 77461–77465). Duplicate or
    /// out-of-range indices are ignored; if points remain, the last one is
    /// selected (as the original clicked `NUM - 1`).
    pub fn delete_route_points(&mut self, indices: &[usize]) -> usize {
        let mut sorted: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&index| index < self.route.len())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        let mut removed = 0usize;
        for index in sorted.into_iter().rev() {
            if index < self.route.len() {
                self.route.remove(index);
                removed += 1;
            }
        }
        if removed > 0 {
            self.changed = true;
        }
        self.selected_route_point = if self.route.is_empty() {
            None
        } else {
            Some(self.route.len() - 1)
        };
        removed
    }

    /// `$BTCLEAR`: clear the whole route.
    pub fn clear_route(&mut self) {
        self.route.clear();
        self.selected_route_point = None;
        self.changed = true;
    }

    /// `$BTREDUCE`: halve the route (fixed implementation, see
    /// [`halve_route`]).
    pub fn reduce_route(&mut self) -> usize {
        let before = self.route.len();
        self.route = halve_route(&self.route);
        self.selected_route_point = None;
        if self.route.len() != before {
            self.changed = true;
        }
        self.route.len()
    }

    /// `$BTSAVE` / `$BTSAVEQUIET` (source 77405–77423): write the current route
    /// to the selected connection's forward spline (and its reverse spline when
    /// `auto_reverse` is set).
    ///
    /// * At least one waypoint is required; all coordinates are validated.
    /// * The forward spline must exist.
    /// * When `auto_reverse` is on and the reverse spline is missing, a reverse
    ///   record is created (fix for the C# `NullReferenceException` crash).
    /// * The spline text uses the legacy `x;-0.181641;z` lines and the
    ///   `FROM;TO;<0|1>` header.
    /// * The XML is saved atomically; the in-memory model is refreshed.
    ///
    /// `ApproximationMapping`/`SegmentLength` are preserved verbatim like the
    /// legacy writer.
    pub fn save_route(
        &mut self,
        from_guid: &str,
        to_guid: &str,
    ) -> Result<RouteSaveReport, WorldMapError> {
        validate_guid_token(from_guid)?;
        validate_guid_token(to_guid)?;
        if from_guid == to_guid {
            return Err(WorldMapError::Invalid(
                "a route cannot connect a session to itself".to_owned(),
            ));
        }
        if self.route.is_empty() {
            return Err(WorldMapError::Invalid(
                "cannot save an empty route (the spline would lose all points)".to_owned(),
            ));
        }
        let forward_name = format!("{from_guid}_{to_guid}");
        let reverse_name = format!("{to_guid}_{from_guid}");
        let mut splines_text = format!(
            "{from_guid};{to_guid};{}\r\n",
            if self.auto_reverse { "1" } else { "0" }
        );
        for (index, point) in self.route.iter().enumerate() {
            let x = spline_coordinate_text(&point.x, &format!("route point {} x", index + 1))?;
            let z = spline_coordinate_text(&point.z, &format!("route point {} z", index + 1))?;
            splines_text.push_str(&format!("{x};{SPLINE_Y};{z}\r\n"));
        }

        let mut document = read_document(&self.xml_path)?;
        if find_spline_node(&document, &forward_name)?.is_none() {
            return Err(WorldMapError::SplineNotFound(forward_name));
        }
        let mut reverse_created = false;
        if self.auto_reverse && find_spline_node(&document, &reverse_name)?.is_none() {
            create_reverse_spline(&mut document, &forward_name, &reverse_name)?;
            reverse_created = true;
        }
        let replace_report: ReplaceSplinesReport = replace_splines_in_document(
            &mut document,
            &splines_text,
            SplineVariant::AssetFix,
            &self.xml_path,
        )?;
        save_pretty(&document, &self.xml_path)?;

        let mut warnings: Vec<String> = Vec::new();
        if !replace_report.forward_updated {
            warnings.push(format!("forward spline {forward_name} was not updated"));
        }
        if self.auto_reverse && !replace_report.reverse_updated {
            warnings.push(format!("reverse spline {reverse_name} was not updated"));
        }
        if reverse_created {
            warnings.push(format!(
                "reverse spline {reverse_name} was created by cloning the forward record; its ApproximationMapping was copied from the forward spline"
            ));
        }
        self.reload_model()?;
        self.selected_connection = Some(ConnectionRef {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            spline_name: forward_name.clone(),
        });
        self.changed = true;
        let report = RouteSaveReport {
            from_guid: from_guid.to_owned(),
            to_guid: to_guid.to_owned(),
            forward_name,
            reverse_name,
            auto_reverse: self.auto_reverse,
            reverse_created,
            forward_updated: replace_report.forward_updated,
            reverse_updated: replace_report.reverse_updated,
            points_written: self.route.len(),
            control_points_appended: replace_report.control_points_appended,
            approximation_points_appended: replace_report.approximation_points_appended,
            warnings,
        };
        self.last_save = Some(report.clone());
        Ok(report)
    }

    /// `$BTRENAME` / `$M_BM_RENAME` (source 77293–77307): rename a custom
    /// session's display text and key-binding label in every language.
    ///
    /// Asset/file clean names are deliberately left unchanged; the icon and
    /// template paths keep pointing at the creation-time files. Removal
    /// resolves those names from the asset.
    pub fn rename_session(
        &mut self,
        guid: &str,
        new_name: &str,
    ) -> Result<RenameSessionReport, WorldMapError> {
        validate_guid_token(guid)?;
        let row = self
            .model
            .sessions
            .iter()
            .find(|row| row.guid == guid)
            .ok_or_else(|| WorldMapError::SessionNotFound(guid.to_owned()))?;
        if !row.custom {
            return Err(WorldMapError::NotCustomSession(guid.to_owned()));
        }
        let old_name = row.display_name.clone();
        let clean_name = validate_session_name(new_name)?;
        for other in &self.model.sessions {
            if other.guid == guid {
                continue;
            }
            if other.display_name == new_name.trim() {
                return Err(WorldMapError::DuplicateSessionName(format!(
                    "{} is already used by session {}",
                    new_name.trim(),
                    other.guid
                )));
            }
            if clean_string(&other.display_name) == clean_name {
                return Err(WorldMapError::DuplicateSessionName(format!(
                    "clean name {clean_name} collides with session {}",
                    other.guid
                )));
            }
        }
        let keymap = session_keymap_guid(&self.asset, guid)?;
        self.mod_texts
            .insert(guid.to_owned(), new_name.trim().to_owned());
        if let Some(keymap) = &keymap {
            self.mod_texts
                .insert(keymap.clone(), welcome_text(new_name.trim()));
        }
        self.rebuild_names();
        let (mut texts, _language) = find_texts_document(&self.layout)?;
        set_text_entry(&mut texts, guid, new_name.trim())?;
        if let Some(keymap) = &keymap {
            set_text_entry(&mut texts, keymap, &welcome_text(new_name.trim()))?;
        }
        let text_files = write_all_text_languages(&self.layout, &texts)?;
        self.reload_model()?;
        let mut warnings = Vec::new();
        if keymap.is_none() {
            warnings.push(format!(
                "key-binding text GUID not found for session {guid}; only the session label was renamed"
            ));
        }
        Ok(RenameSessionReport {
            guid: guid.to_owned(),
            old_name,
            new_name: new_name.trim().to_owned(),
            clean_name,
            keymap_guid: keymap,
            text_files,
            warnings,
        })
    }

    /// `$BTDELSESSION` / `$M_BM_DELETE` (source 77377–77404): delete a custom
    /// session from the world map, asset, texts and files.
    ///
    /// The original only allowed custom sessions (GUID >= `$G_BASEGUIDLOWEST`);
    /// base-game sessions are refused here as well.
    pub fn delete_session(&mut self, guid: &str) -> Result<DeleteSessionReport, WorldMapError> {
        validate_guid_token(guid)?;
        let row = self
            .model
            .sessions
            .iter()
            .find(|row| row.guid == guid)
            .cloned()
            .ok_or_else(|| WorldMapError::SessionNotFound(guid.to_owned()))?;
        if !row.custom {
            return Err(WorldMapError::NotCustomSession(guid.to_owned()));
        }
        // Remaining custom sessions for the rebuilt SessionSwitch list.
        let remaining: Vec<SessionPeer> = self
            .model
            .sessions
            .iter()
            .filter(|session| session.custom && session.guid != guid)
            .map(|session| SessionPeer {
                guid: session.guid.clone(),
                name: session.display_name.clone(),
            })
            .collect();
        // Snapshots for atomicity if removing the asset entries fails.
        let xml_before =
            fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        let asset_before = fs::read(self.layout.asset_path()).ok();
        // Back up every file that belongs to the session, resolved from the
        // asset (so renamed sessions are covered too), for the discard path.
        let used = used_guids_for_session(&self.asset, guid)?;
        let candidates =
            session_clean_name_candidates(&self.asset, guid, used.as_deref(), &row.display_name)?;
        let mut paths = Vec::new();
        for clean in &candidates {
            for extension in ["a7t", "a7te", "a7tinfo"] {
                paths.push(self.layout.session_map_path(clean, extension));
            }
            for file_name in [
                format!("bg_worldcard_{clean}.png"),
                format!("{clean}.png"),
                format!("session_btn_{clean}.png"),
            ] {
                paths.push(
                    self.layout
                        .session_mod_dir()
                        .join(MODGRAPHICS_REL)
                        .join(file_name),
                );
            }
        }
        let file_backups = self.snapshot_files(paths);
        // The handler also deletes obsolete per-session mod folders named
        // `mods/[Session] <clean current display name>` (source 77390–77395).
        let legacy_dir = self
            .layout
            .mods_dir()
            .join(format!("[Session] {}", clean_string(&row.display_name)));
        let mut legacy_backups = BTreeMap::new();
        if legacy_dir.is_dir() {
            let mut legacy_files = Vec::new();
            collect_files_under(&legacy_dir, &mut legacy_files);
            legacy_backups = self.snapshot_files(legacy_files);
        }
        let world_map = match delete_world_map(&self.xml_path, guid) {
            Ok(report) => report,
            Err(error) => return Err(WorldMapError::Tools(error)),
        };
        let session = match remove_session(&self.layout, guid, &self.names, Some(&remaining)) {
            Ok(report) => report,
            Err(error) => {
                // Restore the world map so a failed deletion leaves no
                // half-deleted session.
                let _ = write_atomic(&self.xml_path, &xml_before);
                if let Some(bytes) = asset_before.as_ref() {
                    let _ = write_atomic(&self.layout.asset_path(), bytes);
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = restore_file_backups(&legacy_backups, &self.layout.mods_dir());
                let _ = self.reload_model();
                return Err(error);
            }
        };
        let mut removed_legacy_mods = Vec::new();
        if legacy_dir.is_dir() {
            if let Err(source) = fs::remove_dir_all(&legacy_dir) {
                // Roll the whole delete back if the legacy-folder cleanup fails.
                let _ = write_atomic(&self.xml_path, &xml_before);
                if let Some(bytes) = asset_before.as_ref() {
                    let _ = write_atomic(&self.layout.asset_path(), bytes);
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = restore_file_backups(&legacy_backups, &self.layout.mods_dir());
                let _ = self.reload_model();
                return Err(io_error(&legacy_dir, source));
            }
            removed_legacy_mods.push(legacy_dir);
        }
        self.mod_texts.remove(guid);
        for removed_text in &session.removed_texts {
            if removed_text != guid {
                self.mod_texts.remove(removed_text);
            }
        }
        self.rebuild_names();
        self.selected_session = None;
        self.selected_connection = None;
        self.route.clear();
        self.selected_route_point = None;
        self.reload_model()?;
        self.changed = true;
        self.file_backups.extend(file_backups);
        self.file_backups.extend(legacy_backups);
        Ok(DeleteSessionReport {
            guid: guid.to_owned(),
            world_map,
            session,
            removed_legacy_mods,
        })
    }

    /// `$BTRESET` (source 77308–77318): delete all custom sessions by restoring
    /// `world_map_01.ok`, removing `data/config`, `data/modgraphics` and
    /// `data/sessions`, and reloading the editor in the base state.
    pub fn reset_all_custom_sessions(&mut self) -> Result<ResetSessionsReport, WorldMapError> {
        let removed_custom: Vec<String> = self
            .model
            .sessions
            .iter()
            .filter(|row| row.custom)
            .map(|row| row.guid.clone())
            .collect();
        let ok_path = self.layout.ok_path();
        if !ok_path.is_file() {
            return Err(WorldMapError::MissingFile(ok_path));
        }
        let mut report = ResetSessionsReport {
            removed_custom_sessions: removed_custom,
            ..ResetSessionsReport::default()
        };
        fs::copy(&ok_path, self.layout.fc_path())
            .map_err(|source| io_error(&self.layout.fc_path(), source))?;
        report.restored_fc = true;
        for relative in ["data/config", "data/modgraphics", "data/sessions"] {
            let path = self.layout.session_mod_dir().join(relative);
            if path.exists() {
                fs::remove_dir_all(&path).map_err(|source| io_error(&path, source))?;
                report.removed_paths.push(path);
            }
        }
        let xml_path = self.layout.xml_path();
        if xml_path.exists() {
            fs::remove_file(&xml_path).map_err(|source| io_error(&xml_path, source))?;
        }
        let fc_bytes = fs::read(self.layout.fc_path())
            .map_err(|source| io_error(&self.layout.fc_path(), source))?;
        let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
        write_atomic(&xml_path, &xml_bytes)?;
        self.mod_texts.clear();
        self.mod_texts_at_open.clear();
        self.file_backups.clear();
        self.text_backups.clear();
        self.rebuild_names();
        self.asset = parse_empty_modops()?;
        self.replace_trelawney = false;
        self.selected_session = None;
        self.selected_connection = None;
        self.route.clear();
        self.selected_route_point = None;
        self.changed = false;
        self.reload_model()?;
        Ok(report)
    }

    /// `$WMREPLACETRELAWNEY` handler (source 77241–77286): enable/disable the
    /// Crown Falls replacement.
    ///
    /// Enabling copies `res/Sessions/Trelawney/trelawney.*` into
    /// `data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/` and
    /// appends the `Replace` ModOp; disabling removes `data/dlc01` and the
    /// ModOp. Source files are validated before any modification.
    pub fn set_replace_trelawney(
        &mut self,
        enabled: bool,
    ) -> Result<ReplaceTrelawneyReport, WorldMapError> {
        if enabled {
            for name in ["trelawney.a7t", "trelawney.a7te", "trelawney.a7tinfo"] {
                ensure_source_file(&self.layout.res_sessions_dir().join("Trelawney").join(name))?;
            }
        }
        let backups = self.snapshot_dlc01_files();
        let (mut asset, _) = load_asset_document(&self.layout)?;
        let replace_xpath =
            format!("//ModOp[Asset/Values/Standard/GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\"]");
        xml_delete_nodes(&mut asset, &replace_xpath)?;
        let mut report = ReplaceTrelawneyReport {
            enabled,
            ..ReplaceTrelawneyReport::default()
        };
        if enabled {
            let trelawney_dir = self
                .layout
                .session_mod_dir()
                .join("data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01");
            let copied = (|| -> Result<Vec<PathBuf>, WorldMapError> {
                fs::create_dir_all(&trelawney_dir)
                    .map_err(|source| io_error(&trelawney_dir, source))?;
                let mut copied = Vec::new();
                for (source_name, destination_name) in [
                    ("trelawney.a7t", "moderate_c_01.a7t"),
                    ("trelawney.a7te", "moderate_c_01.a7te"),
                    ("trelawney.a7tinfo", "moderate_c_01.a7tinfo"),
                ] {
                    let source = self
                        .layout
                        .res_sessions_dir()
                        .join("Trelawney")
                        .join(source_name);
                    let destination = trelawney_dir.join(destination_name);
                    fs::copy(&source, &destination)
                        .map_err(|source| io_error(&destination, source))?;
                    copied.push(destination);
                }
                Ok(copied)
            })();
            match copied {
                Ok(files) => report.copied_files = files,
                Err(error) => {
                    let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                    return Err(error);
                }
            }
            match append_fragments(&mut asset, &modop_trelawney()) {
                Ok(count) => report.modop_appended = count > 0,
                Err(error) => {
                    let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                    return Err(error);
                }
            }
        } else {
            let dlc01 = self.layout.session_mod_dir().join("data/dlc01");
            if dlc01.exists()
                && let Err(source) = fs::remove_dir_all(&dlc01)
            {
                let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
                return Err(io_error(&dlc01, source));
            }
        }
        if let Err(error) = save_asset_document(&self.layout, &asset) {
            let _ = restore_file_backups(&backups, &self.layout.session_mod_dir());
            return Err(error);
        }
        self.asset = asset;
        self.replace_trelawney = enabled;
        self.changed = true;
        self.file_backups.extend(backups);
        Ok(report)
    }

    /// Create a new custom session (`$M_BM_ADD*` handler, source 77327–77376):
    /// allocate a GUID, add the dummy group and spline clones (`AssetFix -w`),
    /// then run [`create_session`].
    ///
    /// `pixel` is the picture-relative position clicked when the context menu
    /// was opened (`$ADDX`/`$ADDY`). The new session's dummy coordinates are
    /// stored with six decimals; the transfer durations use the full-precision
    /// `CALCX`/`CALCZ` values. Name collisions, blank names, malformed source
    /// files and coordinates outside the picture are rejected before any write;
    /// on a failure after `fixWorldMap`, the world-map XML and asset are rolled
    /// back.
    pub fn add_session(
        &mut self,
        registry: &mut GuidRegistry,
        pixel: MapPixel,
        selection: &NewSessionSelection,
    ) -> Result<AddSessionReport, WorldMapError> {
        if !pixel.is_inside_picture() {
            return Err(WorldMapError::OutsideMap {
                x: pixel.x,
                z: pixel.z,
                width: MAP_PICTURE_WIDTH,
                height: MAP_PICTURE_HEIGHT,
            });
        }
        let name = selection.name.trim();
        let clean_name = validate_session_name(name)?;
        if self
            .model
            .sessions
            .iter()
            .any(|row| row.display_name == name || clean_string(&row.display_name) == clean_name)
        {
            return Err(WorldMapError::DuplicateSessionName(name.to_owned()));
        }
        if let Some(layout_name) = &selection.layout {
            validate_layout_name(layout_name)?;
            let preview = layout_preview(&self.layout, selection.region, Some(layout_name))?;
            ensure_source_file(&preview.a7tinfo)?;
        }
        let world_x = calc_x(f64::from(pixel.x));
        let world_z = calc_z(f64::from(pixel.z));
        let x_text = format!("{world_x:.6}");
        let z_text = format!("{world_z:.6}");
        let allocated = registry.allocate_from(Guid::new(SESSION_GUID_BASE), "session")?;
        let guid = allocated.to_string();

        // Existing known sessions drive TransferData; all custom sessions
        // (existing + the new one) drive the SessionSwitch list.
        let mut transfer_peers = Vec::new();
        for row in &self.model.sessions {
            if row.known && row.guid != guid {
                transfer_peers.push(TransferPeer {
                    guid: row.guid.clone(),
                    name: row.display_name.clone(),
                    x: row.x.clone(),
                    z: row.z.clone(),
                });
            }
        }
        let mut custom_sessions: Vec<SessionPeer> = self
            .model
            .sessions
            .iter()
            .filter(|row| row.custom)
            .map(|row| SessionPeer {
                guid: row.guid.clone(),
                name: row.display_name.clone(),
            })
            .collect();
        custom_sessions.push(SessionPeer {
            guid: guid.clone(),
            name: name.to_owned(),
        });

        // Snapshots for rollback.
        let xml_before =
            fs::read(&self.xml_path).map_err(|source| io_error(&self.xml_path, source))?;
        let asset_before = fs::read(self.layout.asset_path()).ok();
        // Files that the create may touch: the new session's map/icons and the
        // Crown Falls/dlc01 tree (which `create_session` may overwrite or
        // remove). Restored on failure and on a later discard.
        let mut backup_paths: Vec<PathBuf> = Vec::new();
        for extension in ["a7t", "a7te", "a7tinfo"] {
            backup_paths.push(self.layout.session_map_path(&clean_name, extension));
        }
        for file_name in [
            format!("bg_worldcard_{clean_name}.png"),
            format!("{clean_name}.png"),
            format!("session_btn_{clean_name}.png"),
        ] {
            backup_paths.push(
                self.layout
                    .session_mod_dir()
                    .join(MODGRAPHICS_REL)
                    .join(file_name),
            );
        }
        let mut file_backups = self.snapshot_files(backup_paths);
        file_backups.extend(self.snapshot_dlc01_files());
        let created = (|| -> Result<(FixWorldMapReport, SessionCreateReport), WorldMapError> {
            let fix = fix_world_map(&self.xml_path, &guid, &x_text, &z_text)?;
            if fix.groups_appended == 0 {
                return Err(WorldMapError::Invalid(format!(
                    "base session group 180023 not found; cannot create session {guid}"
                )));
            }
            let request = CreateSessionRequest {
                session_guid: &guid,
                session_name: name,
                region: selection.region,
                layout: selection.layout.as_deref(),
                traders: selection.traders,
                keyboard_shortcut: &selection.keyboard_shortcut,
                world_x,
                world_z,
                transfer_peers: &transfer_peers,
                custom_sessions: &custom_sessions,
                replace_trelawney: self.replace_trelawney,
            };
            let session = create_session(&self.layout, &request, registry)?;
            Ok((fix, session))
        })();
        let (world_map, session) = match created {
            Ok(value) => value,
            Err(error) => {
                let _ = write_atomic(&self.xml_path, &xml_before);
                match asset_before {
                    Some(bytes) => {
                        let _ = write_atomic(&self.layout.asset_path(), &bytes);
                    }
                    None => {
                        let asset = self.layout.asset_path();
                        if asset.exists() {
                            let _ = fs::remove_file(asset);
                        }
                    }
                }
                let _ = restore_file_backups(&file_backups, &self.layout.session_mod_dir());
                let _ = self.reload_model();
                return Err(error);
            }
        };
        self.mod_texts.insert(guid.clone(), name.to_owned());
        self.rebuild_names();
        self.reload_model()?;
        self.selected_session = Some(guid.clone());
        self.selected_connection = None;
        self.route.clear();
        self.selected_route_point = None;
        self.changed = true;
        self.file_backups.extend(file_backups);
        let mut warnings = Vec::new();
        if world_map.spline_clones_appended == 0 {
            warnings.push(
                "no 180023 spline was cloned; the new session has no prepopulated routes"
                    .to_owned(),
            );
        }
        warnings.extend(world_map.warnings.clone());
        warnings.extend(session.warnings.clone());
        Ok(AddSessionReport {
            guid,
            name: name.to_owned(),
            clean_name,
            map_pixel: pixel,
            world_x: x_text,
            world_z: z_text,
            world_map,
            session,
            warnings,
        })
    }

    /// `GETSESSIONREGION` for a session in the current asset.
    pub fn session_region(&self, session_guid: &str) -> Result<Option<String>, WorldMapError> {
        get_session_region(&self.asset, session_guid)
    }

    /// Flag image for a session row using its `GETSESSIONREGION` result and
    /// the legacy base-session fallback.
    pub fn flag_icon(&self, session_guid: &str) -> &'static str {
        let region = self.session_region(session_guid).ok().flatten();
        flag_icon_for_session(session_guid, region.as_deref())
    }

    /// Build a [`NewSessionDialog`] pre-populated with the existing session
    /// names (for the random-name chooser).
    pub fn new_session_dialog(
        &self,
        catalog: &SessionNameCatalog,
        info: impl Into<String>,
        name: &str,
        region: SessionRegion,
        seed: u64,
    ) -> Result<NewSessionDialog, WorldMapError> {
        let existing: Vec<String> = self
            .model
            .sessions
            .iter()
            .map(|row| row.display_name.clone())
            .collect();
        NewSessionDialog::new(&self.layout, catalog, info, name, region, &existing, seed)
    }

    /// `$BTCLOSE` / `$BTSAVECLOSE` / `$GUI_EVENT_CLOSE` (source 77424–77457):
    /// finish editing the world map.
    ///
    /// * With `save_changes = true` and pending edits, the XML is converted
    ///   back to `world_map_01.fc` (in-process `hextofc`) and saved
    ///   atomically; the working `.xml` is removed.
    /// * With `save_changes = false` and pending edits, the `.fc.last` and
    ///   `assets.xml.last` backups are restored (when they exist), the
    ///   pre-open contents of every `texts_*.xml` are restored, files created
    ///   by the session operations are removed, files deleted by them are
    ///   written back, and the `.xml` is removed.
    /// * With no pending edits the `.xml` is simply removed.
    ///
    /// The asset, texts and session files are written as each operation runs;
    /// the snapshots taken on open/at the first touch are what roll those
    /// writes back when the user discards. This fixes the legacy discard path,
    /// which only restored `.fc`/`assets.xml` and could leave a deleted
    /// session's files missing or a created session's files orphaned. If the
    /// asset did not exist when the editor opened, a newly created asset is
    /// deleted on discard.
    pub fn close(&mut self, save_changes: bool) -> Result<CloseReport, WorldMapError> {
        let mut report = CloseReport::default();
        let xml_path = self.xml_path.clone();
        if self.changed && save_changes {
            let xml = fs::read(&xml_path).map_err(|source| io_error(&xml_path, source))?;
            let fc = xml_to_fc_bytes(&xml)?;
            let fc_path = self.layout.fc_path();
            write_atomic(&fc_path, &fc)?;
            report.saved = true;
            self.file_backups.clear();
            self.text_backups.clear();
        } else if self.changed && !save_changes {
            let fc_backup = self.layout.fc_backup_path();
            let mut fc_restored = false;
            if fc_backup.is_file() {
                fs::copy(&fc_backup, self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                report.restored = true;
                fc_restored = true;
            } else {
                report.warnings.push(format!(
                    "backup {} not found; world_map_01.fc left unchanged",
                    fc_backup.display()
                ));
            }
            let asset_backup = self.layout.asset_backup_path();
            if asset_backup.is_file() {
                fs::copy(&asset_backup, self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                report.restored = true;
            } else if self.asset_existed_at_open {
                report.warnings.push(format!(
                    "backup {} not found; assets.xml left unchanged",
                    asset_backup.display()
                ));
            } else if self.layout.asset_path().exists() {
                fs::remove_file(self.layout.asset_path())
                    .map_err(|source| io_error(&self.layout.asset_path(), source))?;
                // The asset was created during this session; remove the empty
                // export/main/asset directories it introduced as well.
                let asset_path = self.layout.asset_path();
                if let Some(parent) = asset_path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), &self.layout.session_mod_dir());
                }
                report.restored = true;
            }
            // Restore created/overwritten/deleted session files and preview
            // images.
            if !self.file_backups.is_empty() {
                restore_file_backups(&self.file_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            if !self.text_backups.is_empty() {
                restore_file_backups(&self.text_backups, &self.layout.session_mod_dir())?;
                report.restored = true;
            }
            self.file_backups.clear();
            self.text_backups.clear();
            self.mod_texts = self.mod_texts_at_open.clone();
            self.rebuild_names();
            self.selected_session = None;
            self.selected_connection = None;
            self.route.clear();
            self.selected_route_point = None;
            if fc_restored {
                // Rebuild the working XML from the restored .fc so the model
                // reflects the discarded state before the XML is removed.
                let fc_bytes = fs::read(self.layout.fc_path())
                    .map_err(|source| io_error(&self.layout.fc_path(), source))?;
                let xml_bytes = fc_to_xml_bytes(&fc_bytes)?;
                write_atomic(&xml_path, &xml_bytes)?;
            }
            let _ = self.reload_model();
            self.changed = false;
        }
        self.file_backups.clear();
        self.text_backups.clear();
        if xml_path.exists() {
            fs::remove_file(&xml_path).map_err(|source| io_error(&xml_path, source))?;
            report.xml_removed = true;
        }
        self.changed = false;
        Ok(report)
    }
}

fn collect_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_under(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn prune_empty_dirs(mut dir: PathBuf, stop: &Path) {
    while dir != stop && dir.starts_with(stop) {
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
}

/// Restore a file-backup map: write back saved bytes, remove files that did
/// not exist before, and prune directories emptied by those removals.
fn restore_file_backups(
    backups: &BTreeMap<PathBuf, Option<Vec<u8>>>,
    stop_dir: &Path,
) -> Result<(), WorldMapError> {
    for (path, bytes) in backups {
        match bytes {
            Some(bytes) => write_atomic(path, bytes)?,
            None => {
                if path.exists() {
                    fs::remove_file(path).map_err(|source| io_error(path, source))?;
                }
                if let Some(parent) = path.parent() {
                    prune_empty_dirs(parent.to_path_buf(), stop_dir);
                }
            }
        }
    }
    Ok(())
}

fn find_spline_node(
    document: &Document,
    spline_name: &str,
) -> Result<Option<NodeId>, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        let matches = document
            .child(record, "Name")
            .map(|name| csharp_inner_text(document, name).trim() == spline_name)
            .unwrap_or(false);
        if matches {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

fn set_direct_child_text(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    value: &str,
) -> Result<(), WorldMapError> {
    if let Some(child) = document.child(parent, name) {
        document.set_text_content(child, value)?;
        return Ok(());
    }
    let child = document.new_element(name)?;
    document.set_text_content(child, value)?;
    document.append_child(parent, child)?;
    Ok(())
}

fn next_spline_id(document: &mut Document) -> Result<u64, WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    if let Some(counter) = xpath::select_single(document, root, "//IdCounter")? {
        let current = autoit_int(&csharp_inner_text(document, counter)).max(0) as u64;
        let next = current.saturating_add(1);
        document.set_text_content(counter, &next.to_string())?;
        return Ok(next);
    }
    // Fallback for a map without IdCounter: one past the highest existing
    // spline id.
    let mut maximum = 0u64;
    for record in xpath::select_nodes(document, root, "//SplineData/v")? {
        if let Some(id) = document.child(record, "Id") {
            let value = autoit_int(&csharp_inner_text(document, id));
            if value > 0 {
                maximum = maximum.max(value as u64);
            }
        }
    }
    Ok(maximum.saturating_add(1))
}

/// Create the reverse `<k>`/`<v>` spline record by cloning the forward `<v>`
/// (fix for the legacy `Auto-reverse route` crash on one-directional splines).
///
/// The clone keeps `SegmentLength` and `ApproximationMapping`; `Name` and `Id`
/// are replaced and `IdCounter` is advanced. The spline writer then clears and
/// refills both point containers in reverse order.
fn create_reverse_spline(
    document: &mut Document,
    forward_name: &str,
    reverse_name: &str,
) -> Result<(), WorldMapError> {
    let root = document
        .root_element()
        .ok_or_else(|| WorldMapError::Invalid("world map XML has no root".to_owned()))?;
    let forward = find_spline_node(document, forward_name)?
        .ok_or_else(|| WorldMapError::SplineNotFound(forward_name.to_owned()))?;
    let spline_data = xpath::select_single(document, root, "//SplineData")?
        .ok_or_else(|| WorldMapError::Invalid("SplineData element missing".to_owned()))?;
    let new_id = next_spline_id(document)?;
    let reverse = document.clone_subtree(forward)?;
    set_direct_child_text(document, reverse, "Name", reverse_name)?;
    set_direct_child_text(document, reverse, "Id", &new_id.to_string())?;
    let key = document.new_element("k")?;
    document.set_text_content(key, reverse_name)?;
    document.append_child(spline_data, key)?;
    document.append_child(spline_data, reverse)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests live in tests/worldmap.rs
// ---------------------------------------------------------------------------
