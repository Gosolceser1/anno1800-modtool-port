# modtool-gameindex

New-Rust engine-semantics layer for Anno 1800 game data:

* **`maindata/file.db`** (FileDB v3, 589 MB) — streaming archive index parser, the
  VFS resolution built on it (including virtual `.a7m|member` paths), and the
  reader for stored / compressed / resident / XOR records.
* **Scenario overlays** — `ScenarioBaseAssetGUID`, `DeletedBaseAssetGUID`,
  `BaseAssetGUID` and `Template` start rules, `InheritedIndex`, layer precedence
  and a merged asset catalog.
* **`templates.xml` / `properties.xml`** — template definitions,
  `DefaultValues` and `DefaultContainerValues` defaults, `BuildingCategoryName`,
  and effective attribute values for an asset.
* **`TextOverride`** — the engine's text-id rule and localized-name resolution
  from `texts_<language>.xml`.

Everything is new Rust. No old binaries, AutoIt, .NET or old tool code is used at
runtime. The crate is read-only with respect to game data: nothing under the
install or `target/retail-live` is written.

## At a glance

| Public item | Purpose |
|---|---|
| `FileDbIndex::open` / `FileDbIndex::parse` | Stream/parse `file.db`; no 6.65M-node DOM. |
| `FileDbIndex::resolve` / `resolve_open` / `resolve_virtual` | VFS path → live / tombstone / absent; strict engine lookup; `.a7m\|member`. |
| `FileDbIndex::live_entries_with_prefix` / `glob_live` | Prefix / glob enumeration. |
| `FileDbIndex::archive_name` / `resident_entries` / `virtual_entries` | Archive name for a record, resident records, the 695 live `.a7m\|member` index records. |
| `FileDbIndex::read_entry` / `read_path` | Stored, zlib-compressed, resident, XOR bytes. |
| `FileDbIndex::validate_reference` / `verify_reference_md5` / `archive_order_matches` | Reference-count, MD5 and archive-order checks. |
| `TemplateCatalog` | 988 template definitions (only group children, not nested property references). |
| `PropertyDefaults` | `DefaultValues` (918 properties) and `DefaultContainerValues` (366 properties). |
| `AssetDatabase` | Loads assets/templates/properties, applies scenario layers, computes effective values and text resolutions. |
| `MergedCatalog` / `MergedAsset` | asset GUID → effective template, base/root, layer, start rule, name/text/category metadata. |
| `EffectiveAsset` | Effective `Values` tree + helpers (`value`, `items`, `text_override`, `text_id`, `building_category_name`). |
| `TextCatalog` / `TextResolution` | `texts_*.xml` loader and `TextOverride`/own-GUID name resolution. |
| `checksum::md5_file` | Dependency-free streaming MD5 for the reference hash. |

```rust,no_run
use std::path::Path;
use modtool_gameindex::{AssetDatabase, FileDbIndex, TextCatalog, VfsStatus};

fn demo() -> Result<(), Box<dyn std::error::Error>> {
let maindata = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Anno 1800\maindata");

// 1. Archive index + VFS.
let index = FileDbIndex::open(maindata.join("file.db"))?;
assert_eq!(index.stats().live_records, 442_067);
match index.resolve("data/config/export/main/asset/assets.xml") {
    VfsStatus::Live(entry) => {
        assert_eq!(entry.archive_index, 33);
        assert_eq!(entry.position, 306_648);
        let bytes = index.read_entry(maindata, entry)?;
        assert_eq!(bytes.len(), 289_292_488);
    }
    _ => unreachable!(),
}
// Virtual member: Position is absolute in the outer archive, the stream starts 78 01.
let island = index.read_path(maindata, "data/.../some_island.a7m|gamedata.data")?;

// 2. Assets + scenario layers.
let root = Path::new("target/retail-live");
let mut db = AssetDatabase::load_files(
    root.join("data/config/export/main/asset/assets.xml"),
    root.join("data/config/export/main/asset/templates.xml"),
    root.join("data/config/export/main/asset/properties.xml"),
)?;
assert_eq!(db.catalog().len(), 96_102); // main file only
db.add_scenario_file("scenario02", root.join(
    "data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml"))?;
let goat = db.effective_values("101269")?.unwrap();
assert_eq!(goat.value(&["Text", "TextOverride"]), Some("114456"));
let texts = TextCatalog::load_file(root.join("data/config/gui/texts_english.xml"))?;
assert_eq!(goat.localized_name(&texts).as_deref(), Some("Goat Farm"));
Ok(())
}
```

`cargo doc -p modtool-gameindex --no-deps` builds the full API documentation.

---

## 1. `maindata/file.db` — FileDB v3 archive index

### 1.1 Confirmed layout (installed 5.5 build)

The 589,185,296-byte file is a FileDB **v3** document:

* Node stream from offset 0 to the tag dictionary. Every chunk is
  `u32 payload_size, u32 id`; the payload is padded to an 8-byte boundary.
  `id 0` closes a level, `id 1` is the implicit `None` container, ids below
  `0x8000` are tags, ids `0x8000` and above are attributes.
* Footer, last 24 bytes: `reserved 0`, `node count 6,650,774`, `tag table
  589,185,016`, `attribute table 589,185,104`, `8`, sentinel `-3`
  (`0xFFFFFFFD`). The node count includes the implicit root: walked nodes are
  6,650,773. The `8` and `reserved` words are not decoded in the reference and
  are kept verbatim.
* Tag dictionary: `ArchiveMap`, `FileTree`, `ArchiveFiles`, `PathMap`,
  `FileMap`, `ResidentBuffers` (ids 2, 3, 6, 4, 5, 7).
* Attribute dictionary: `FileName`, `ArchiveFileIndex`, `ModificationTime`,
  `Flags`, `Position`, `UncompressedSize`, `ResidentBufferIndex`,
  `CompressedSize`, `LastArchiveFile`, `Size`, `Buffer`. **Ids are not in
  name order**, so the parser binds every id by name from the dictionary.
  `0x8000` (`KEY`) is implicit and not in a dictionary.
* 1800 is a real tree, unlike 117's flat `file_h.db`:

  ```text
  ArchiveMap
    FileTree
      PathMap
        (KEY dir-name, None { PathMap*, FileMap* })*
      FileMap
        (KEY file-name, None { attributes })*
      END
    ArchiveFiles
      (None { KEY "maindata/<archive>.rda", KEY 0x00 })*
    END
    LastArchiveFile (UTF-16LE attribute)
    ResidentBuffers
      (None { Size u32, Buffer bytes })*
    END
  END
  (root END)
  ```

  The `0x8000` key is the UTF-16LE file or directory name. **There is no
  FNV-1a64 hash key in 1800's file.db** (that is the 117 flat FileMap shape).
  A file record's `FileName` equals the tree path built from directory keys and
  the file key; the parser verifies this and refuses mismatches.
* 19,163 directory entries and 19,164 `FileMap` nodes (root plus one per
  directory). Entries inside a directory are lexicographically sorted; the
  global traversal is depth-first, not a global path sort. `FileDbIndex` keeps
  a separate sorted path index for lookups/enumeration.
* `ArchiveFiles` order is the load order: `data0.rda` … `data33.rda`, then
  `de_de0.rda`, `en_us0.rda`, `fr_fr0.rda`, `ru_ru0.rda` (38).
  `LastArchiveFile = maindata/ru_ru0.rda`. This equals
  `modtool_formats::game::archive_load_order` for the install.
* The second `0x8000` key of each `ArchiveFiles` entry is one byte, `0x00` in
  all 38; its meaning is not established in the reference.

### 1.2 Confirmed content

| Quantity | Value |
|---|---:|
| `FileName` records | 1,048,916 |
| live records | **442,067** |
| tombstones (`Flags & 8`) | **606,849** |
| live records without `Flags` attribute | 436,094 |
| compressed (`Flags & 1`) | **695** (all `.a7m|…` / `.a7t|…` members) |
| resident (`Flags & 4`) | **5,278** (in 4 buffers) |
| stored (`Flags & 1` clear, includes resident) | 441,372 |
| encrypted (`Flags & 2`) | 0 |
| duplicate paths | 0 |
| archives | 38 |
| resident buffers | 4: 41,817,526 + 52,332,121 + 18,036,182 + 17,535,987 = 129,721,816 B |
| resident families | `.ifo` 2,910 (buffer 2), `.cfg` 1,866 (buffer 0), `.fc` 497 (buffer 3), `.bfg` 5 (buffer 1) |
| sum of live `UncompressedSize` | 80,587,678,611 B |
| MD5 | `4e72cc883480ea26b719089537dd6981` |

Omission rules confirmed on the data and in the reference:

* `Flags` absent ⇒ 0; `ArchiveFileIndex` absent ⇒ archive **0** (5,384 live
  records, all within `data0.rda`'s size; 0 of them have an explicit index and
  every explicit index is 1…37).
* `ModificationTime` is absent on exactly the 695 compressed records; every
  other live record carries it.
* `Position` is absent on 35 live records: 32 location-less records (see
  below) and 3 resident records (Position 0). `CompressedSize` /
  `UncompressedSize` are absent on 32 live records.
* `ResidentBufferIndex` appears on 3,412 records; the 1,866 omitted ones are
  exactly the `.cfg` family in buffer 0, so **omitted ⇒ buffer 0** (the same
  convention as `ArchiveFileIndex`; the reference reader's default for
  `+0x2c` was not read, so this one point is inferred from the data — 1,866
  omitted = buffer 0's family count).
* 32 live records have no location at all: e.g. `data/blacklists/chinese.txt`,
  `data/script/lib/.../__init__.py`, one `.lua`, one `.pem`, one without
  extension. The engine's strict lookup (`FUN_140080f30`) requires
  `CompressedSize != 0 && UncompressedSize != 0`, so `resolve_open` rejects
  them; plain `resolve` still reports them live/not deleted.
* All 38 archive spans are inside their archive files:
  `max(Position + CompressedSize) <= file size`, 0 violations.

### 1.3 Virtual `.a7m|member` paths

The 695 compressed records are ordinary index records whose path contains `|`:
394 `gamedata.data` and 301 `rd3d.data`, under `.a7m` (islands) and `.a7t`
(map templates). They are **not** inside the `.a7m` RDA in file.db; the
container `.a7m`/`.a7t` is a separate stored record immediately before its
members in the outer archive. Confirmed on the shipped data:

* `data/dlc01/sessions/islands/pool/moderate_3rdparty06_01/moderate_3rdparty06_01.a7m`
  is a stored record in `data21.rda` at 1,291,509,660 (493,984 B);
* `.a7m|gamedata.data` is at **1,291,510,452 in the outer archive**, 140,062 B
  compressed → 685,240 B; the bytes begin `78 01` and inflate to exactly the
  stated size; `.a7m|rd3d.data` works the same way;
* the largest compressed member is
  `data/dlc12/sessions/islands/pool/colony01/colony01_c_01/colony01_c_01.a7m|rd3d.data`,
  19,622,197 B packed → 61,050,344 B, archive 27, position 1,296,774,898.

So `Position` is an absolute offset in the outer archive, `CompressedSize` is
the zlib stream length (including the 2-byte header and 4-byte Adler-32) and
`UncompressedSize` is the inflated length. `read_entry` reproduces this
without needing to parse the `.a7m` RDA.

### 1.4 Reading semantics

`read_entry(maindata_dir, entry)`:

* stored: `uncompressed_size` bytes at `position` in `archives[archive_index]`;
* compressed (`Flags & 1`): read `compressed_size` bytes, require the engine's
  strict `78 01` zlib header (the game rejects 78 9c/78 da/78 5e), inflate and
  require `uncompressed_size`;
* resident (`Flags & 4`): `uncompressed_size` bytes at `position` inside
  resident buffer `resident_buffer_index` (omitted ⇒ 0). Resident payloads are
  stored in `file.db` itself; the index remembers each buffer's file offset and
  seeks there for file-backed indexes (in-memory fixtures copy the payloads);
* `Flags & 2`: XOR with the recovered MSVC LCG stream (`seed 0x71c71c71`,
  `modtool_formats::rda::decrypt_lcg`) after read/inflate. No shipped 1800
  record uses it; applying it after inflate for compressed records is inferred
  (the reference left the in-inflater use of the bit untraced). Exercised by a
  synthetic stored record.

The archive file is opened per call (no handle cache); reading all 21 live
winners (402 MB) takes 0.24 s in release, so this is not a bottleneck for the
current use, but a bulk-random-read caller may want to group by archive.

### 1.5 Parser implementation and memory

`FileDbDocument` from `modtool-formats` was not used for `file.db`: it would
materialise 6.65M nodes and copy every name/payload (the default node limit is
also 3M). Instead `FileDbIndex::open` reads the footer/dictionaries with seeks
and streams the node stream through a 1 MiB `BufReader`, keeping only the
1,048,916 records (path strings, attributes, sorted index). `modtool-formats`
is still reused for `detect_version`, the RDA flag constants, `decrypt_lcg` and
`archive_load_order`. `Tree`/`FileTree` structure is validated strictly
(unknown ids, wrong lengths, path/FileName mismatch, bad node count, trailing
bytes are errors).

Measured (release, this machine):

| Operation | Time | Peak working set (sampled) |
|---|---:|---:|
| parse `file.db` (589 MB) | **4.0–4.4 s** | ~490 MB including reading the largest 61 MB member |
| MD5 of `file.db` (streaming, in-crate MD5) | 1.3–2.5 s | — |
| 21 manifest winners read + SHA-256 | 0.19–0.24 s | — |
| whole real file.db test | 9.6–10.8 s | 492 MB |

The earlier `FileDbIndex::open` was ~60 s in debug because the in-crate MD5 is
unoptimised in debug; parse itself is a few seconds. Heavy tests are `#[ignore]`
and are intended to run with `--release`.

---

## 2. VFS resolution and manifest agreement

```rust
pub enum VfsStatus<'a> { Live(&'a FileEntry), Deleted(&'a FileEntry), Absent }
```

* `resolve(path)` — ASCII case-insensitive, `\` accepted as `/`; tombstones
  resolve as `Deleted` (the engine tests `~(Flags>>3)&1`).
* `resolve_entry` (any), `resolve_live`, `resolve_open` (strict: live, sizes
  non-zero), `resolve_virtual(container, member)`.
* `live_entries_with_prefix` / `entries_with_prefix` (tombstones included) and
  `glob_live(pattern)` (`*` does not cross `/`, `**` does; case-insensitive).
* `FileEntry::split_virtual()` splits `container|member`; `is_virtual()`.

Real-data check (`tests/file_db_real.rs`): all **21/21** winners in
`target/retail-live.manifest.json` agree on archive, archive order, offset,
stored and uncompressed size, timestamp, flags and SHA-256 of the bytes read
through the index (402,788,958 bytes). The manifest was produced by the
archive-scan resolver in `modtool-formats::game`; `file.db` and the archive
scan agree for every winner, as expected.

---

## 3. Scenario overlay merging

### 3.1 Start rule (confirmed, `0x142034350`)

1. `<Template>` — new asset from the template's property container.
   `BaseAssetGUID` is read only when no template is present (a record with both
   uses the template; verified synthetically and present in shipped eoy21
   record 400).
2. `<BaseAssetGUID>` — new asset copied from that base; base stays.
3. `<ScenarioBaseAssetGUID>` — new asset copied from that base and the base
   removed from the layer. Without a new `Standard/GUID` the copy keeps the
   base's GUID (in-place override). With a new GUID the base GUID disappears
   and the new GUID is added (rename).
4. `<DeletedBaseAssetGUID>` — base removed, no new asset; the record's
   `<Values>` is ignored.
5. A base not present in the current state is not found; the record is
   dropped. This matches 117's proven rule ("not found → dropped") and the
   1800 reference's "A base must have been read before".

Layers are applied in order. The four shipped packs are **alternatives**
(they overlap on 116+ assets; the engine loads the selected scenario with
`LoadScenario` and unloads it with `RevertScenarios`), so stacking all four is
supported as a what-if with "later layer wins"; it is an inferred convenience,
not a claim about gameplay. A copy made by `BaseAssetGUID` snapshots the base
as it was when the copy was made; modifying the base in a later layer does not
change the copy (tested synthetically).

### 3.2 Shipped scenario counts (measured, `target/retail-live`)

| Layer | records | Template | BaseAsset | ScenarioBase in place | renamed | deleted | dropped (missing base) | assets added / removed | after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| main | 96,102 | 95,546 | 556 | 0 | 0 | 0 | 0 | 96,102 / 0 | **96,102** |
| eoy21 | 449 | 40 | 16 | 276 | 2 | 115 | 0 | 58 / 117 | **96,043** |
| scenario02 | 359 | 17 | 0 | 327 | 0 | 15 | 0 | 17 / 15 | **96,104** |
| scenario03 | 359 | 11 | 3 | 343 | 0 | 1 | 1 (`2281`) | 14 / 1 | **96,115** |
| scenario04 | 379 | 2 | 0 | 377 | 0 | 0 | 0 | 2 / 0 | **96,104** |

* eoy21 renames `24657 → 24189` (Forester → Forestation) and
  `24652 → 24304` (Water Purifier), removes 115 bases and adds 40 Template and
  16 BaseAssetGUID assets. `24189` inherits `FreeAreaBuilding_BuildPermit`,
  `BuildingCategoryName 100000`, `SkipUnlockMessage 1` and
  `BuildModeRandomRotation 90` from `24657`; its six cost items are kept by
  `InheritedIndex 0..5`, with item 0's Amount replaced by 1000 and a new
  forester `.cfg`. `TextOverride 995` resolves to "Forester's Hut".
* scenario02 turns `101269` (Cattle Farm) into the Goat Farm in the pack only:
  `TextOverride 114456` → "Goat Farm", `Object/Variations` replaced, Cost item 0
  keeps Ingredient 1010017 by `InheritedIndex 0` and takes Amount 200, item 1
  keeps Ingredient 1010196 / Amount 6. `1010331` gets
  `TextOverride 114448` → "Linseed Farm" and the coconut tree-planter `.cfg`.
  `2002450` (DifficultySettings) shows `InheritedIndex` through two nested
  lists: `Ships` item 0 inherits Ship/ShipLoad (Product 1010196, Amount 50),
  overrides Ship to 24817 and its ShipLoad to Product 1010196/Amount 100 and
  Product 1010205/Amount 50.
* scenario03's `ScenarioBaseAssetGUID 2281` has no base in main and no earlier
  record in the pack; it is dropped (reported in
  `LayerStats::dropped_missing_base_guids`). This is the only unreferenced
  base in the four packs.
* scenario02's `BaseAssetGUID 2006 → 2615/2965/2966`, eoy21's
  `24187 → 24305` etc. are new assets; `790` and `2654` use scenario templates
  that are present in `templates.xml` (`ScenarioInformationInternal`,
  `AirshipPlatformCliff`).

Scenario-only content (confirmed against the reference):

* 59 `.cfg` files are named by 27 scenario records but by no main asset (9
  files / 4 records in eoy21, 50 files / 23 records in scenario02; 0 in
  scenario03/04). Of those 27, **6 carry a `TextOverride` of their own**
  (2 in eoy21, 4 in scenario02) — including 114456 on the scenario02 overlay
  of 101269.
* Stacking all four in order (inferred precedence; later wins):
  `96,043 → 96,049 → 96,062 → 96,064`. Later layers find some earlier
  deletions: scenario02 drops bases 692, 693, 695, 635 (deleted by eoy21);
  scenario03 drops those plus 2281 and 25056; scenario04 drops 635 and 25060.
  `db.clear_scenarios()` returns exactly to the main-only 96,102 catalog.

### 3.3 Catalog model

`MergedAsset` (one per GUID):

* `template` (effective), `own_template` (direct tag of the last applied
  record), `base_guid` (direct base/target of the last record), `root_guid`
  (main-DB GUID at the root of the chain, if any), `start_rule`, `layer`;
* `name` (inherited-maker-name metadata), `text_override` and
  `building_category_name` (effective, non-zero), plus `raw_meta` internally
  to preserve explicit `0`/empty overrides;
* internal value recipe (`Template`/`MainAsset` root + `Overlay` steps per
  layer). Main-only assets carry no recipe and resolve directly from the main
  document.

`MergeStats` reports all counts per layer and the final catalog size.
`MergedCatalog::template_counts()` gives 645 effective templates for the main
file; `assets_by_template`, `assets_in_layer`, `assets_with_root` are query
helpers.

---

## 4. `templates.xml` and `properties.xml` semantics

### 4.1 Loaded data (measured)

* `templates.xml`: **988** definitions (all names distinct), 986 with
  `<Properties>`, 66 with `Properties/Building/BuildingCategoryName`;
  `Condition` (AutoCreateTemplates) and `Closed` (Balancing) have no
  Properties. Only direct `<Template>` children of the group tree are
  definitions; nested `<Template>` property values (notifications, etc.) are
  not definitions. This fixes the old C# `//Template[Name=…]` lookup, which
  could match a nested reference.
* `properties.xml`: 77 `DefaultValues` blocks → **918** distinct property
  names (no duplicates); 67 `DefaultContainerValues` blocks → **366** distinct
  properties and 825 first-level container entries (no duplicate names). All
  names are unique across groups, so both tables flatten by property name.
* `texts_english.xml`: **58,682** entries, 0 duplicate GUIDs (reference count
  matches). `TextCatalog` parses one language file; it does not implement the
  engine's 11-language selection (see gaps).

### 4.2 Merge rules (confirmed unless marked)

For a `Template` asset the base is the template's `Properties` merged over
`DefaultValues`; for `BaseAssetGUID` / `ScenarioBaseAssetGUID` the base is a
copy of the base asset's effective values. The asset's own `<Values>` is then
read over that copy. Properties absent from both the base and the overlay are
not materialised in `EffectiveAsset` (the engine's property readers supply
defaults lazily; we materialise defaults for every property present in the
chain, including empty tags such as `<Constructable />`). This is an API
choice, not an engine difference for readers of absent properties.

* **Structs inherit field by field.** An overlay tag with element children
  merges its fields over the base; unspecified fields stay. An empty struct
  tag overwrites nothing (`<Blocking />` keeps inherited `Blocking` fields).
* **Lists** are `<Item>` vectors. If the overlay contains the list tag, the
  inherited list is cleared first, even when the tag is empty (`<Variations />`
  clears; confirmed). For each overlay `<Item>`:
  * `VectorElement/InheritedIndex N` starts from the inherited item `N`;
  * no index, or an index past the end, starts from the
    `DefaultContainerValues` default item;
  * the item's own fields are then read over that copy.
  * The rest of `VectorElement` (`InheritanceMapV2`) is authoring metadata and
    is dropped from effective values (24,673 items carry `InheritedIndex`,
    621 carry only `InheritanceMapV2`; inferred that the engine does not read
    `InheritanceMapV2` — the reference only describes `InheritedIndex`).
* **Empty numbers keep the inherited value; empty text becomes empty.** The
  empty-text part is marked inferred by the reference itself; in our
  implementation an empty overlay leaf keeps the base when the inherited text
  parses as an integer or float, otherwise sets the empty string. Booleans and
  enums are handled by that same numeric/text test (a heuristic; shipped data
  exercises mostly numbers and strings).
* **Defaults**: a property that exists in the overlay but not in the base starts
  from `DefaultValues/<Property>` (e.g. `<Constructable />` becomes
  `ConstructionMode Default`, `DestructionCategory Other`, `DestructionType 0`).
* **`DefaultContainerValues`** (inferred interpretation; matches every shape
  checked): `DefaultContainerValues/P` maps each first-level container `C` of
  property `P` to `C`'s default content — a list's default item or a struct's
  field defaults. Deeper containers are reached through `<ContainerValues>`
  map nodes, e.g. `DifficultySettings/StartShips` → `ContainerValues/Ships` →
  `ContainerValues/ShipLoad` gives `Ship 0`, `ShipLoad` empty and `Product 0`.
  These defaults are applied when a list item is created from the default
  item, and fill missing fields of non-empty structs. They are deliberately
  **not** inlined into an empty nested tag, because an empty tag may be an
  empty list (e.g. `<SkinList />`); the shipped `<Skins>` structures would
  otherwise grow a bogus `<SkinList><SkinAssetGuid>0</SkinAssetGuid>`.
* **List detection** (inferred, exact on shipped 1800 `assets.xml`): a
  container is a list when all its element children are `Item`/`Item ` and it
  has at least two items, an item with element children, or an empty item.
  A lone text-only `<Item>` is the scalar field `Item` (206 occurrences as
  `<Item><Item>112548</Item></Item>`). Measured: 71,464 all-`Item` containers
  (70,948 with element items, 310 mixed, 206 lone text-only) and 2,284
  containers with an `Item` field beside other fields; the rule classifies all
  of them as expected.
* **Repeated non-list children** with the same name (`TriggerCondition/Values`
  occurs three times in the main file) are matched occurrence by occurrence
  and surplus occurrences are preserved.
* No XML attributes, comments or CDATA occur in the shipped
  assets/templates/properties documents; the value tree keeps elements and
  trimmed leaf text. `modtool-core`'s tolerant DOM handles parsing, including
  `</>` and real-world malformed input.

### 4.3 `BuildingCategoryName` and template names

`Building/BuildingCategoryName` is a text id: 100000 = "Production",
100004 = "Residence", 100005 = "Culture", 11151 = "Infrastructure",
5753 = "Old Town", 25989 = "National Park", … 66 templates define one.
Measured on the main file:

* 535 assets inherit `BuildingCategoryName` from their effective template
  (own value absent), e.g. 1010343 → 100004 "Residence";
* 1,464 assets have a non-zero own value; 183 differ from their template's;
* 2,067 assets have a non-zero effective BCN after also following
  `BaseAssetGUID` inheritance (e.g. 101290 inherits 11151 from 1010517).

`TemplateCatalog::group_path` exposes the editor group hierarchy
(`FactoryBuilding7` → `Economy/Factories`, `ResidenceBuilding` → `Economy`).
`AssetDatabase::template_values(template)` returns the template's effective
values, and `catalog.asset(guid).template` is the effective template editors
use to pick their schema.

### 4.4 `TextOverride` and names (confirmed)

```text
text_id = Text/TextOverride if non-zero else asset GUID
localized = texts_<language>[text_id]     (None if the file has no entry)
maker_name = Standard/Name                 (old-tool fallback)
display_name = localized or maker_name     (display helper; the game would
                                            show "TextID <id> Added" when missing)
```

The copy of `Text` copies `TextOverride`, so a base template/asset hands it on;
601 main assets carry their own non-zero `TextOverride`, 604 have one
effectively after base inheritance. Verified examples:

| GUID | own text id | override | localized | own-GUID text |
|---:|---:|---:|---|---|
| 5187 | 5187 (none) | 5188 | Square Tower | — |
| 105538 | 105538 | 7995 | Paddle Steamer | Clipper |
| 1388 | 1388 | 1010305 | Iron Mine | Mineral Mine |
| 25926 | 25926 | 26048 | Boardwalk | Tree-Top |
| 1010343 | 1010343 | — | Farmer Residence | Farmer Residence |
| 101269 (scenario02) | 101269 | 114456 | **Goat Farm** | Cattle Farm |
| 1010331 (scenario02) | 1010331 | 114448 | **Linseed Farm** | Cotton Plantation |

`Text/LocaText` and `Text/LineID` are the makers' source strings; they remain
in effective values (`Text/LocaText/English/Text`) but do not drive the runtime
name. 1,642 assets that name a `.cfg` (or inherit one) have no text under
either id; 37,798 of all 96,102 assets have no resolved text entry.

`TextOverride` on scenario overlays is part of the overlay's `Text` struct: the
overlay replaces `TextOverride` when it states one and otherwise inherits the
base's value (e.g. renamed asset 201 in the synthetic test inherits 77).

---

## 5. Validation results and timings

Tests: 2 heavy real-data tests are `#[ignore]`; all synthetic/unit tests run by
default. Run with:

```text
cargo test -p modtool-gameindex
cargo test -p modtool-gameindex --release --test file_db_real -- --ignored --nocapture
cargo test -p modtool-gameindex --release --test real_game_data -- --ignored --nocapture
```

### `tests/file_db_real.rs` (release) — PASS, 9.6–10.8 s total

| Check | Result |
|---|---|
| `file.db` parse | 4.0–4.4 s |
| counts | 1,048,916 records; 442,067 live; 606,849 tombstones; 5,278 resident; 695 compressed; 441,372 stored; 695 virtual; 38 archives; 4 buffers; 19,163 directories; 0 duplicate paths |
| node/footer | walked 6,650,773; footer 6,650,774; stream ends exactly at tag table |
| `ArchiveFiles` order / `LastArchiveFile` | 38/38 match reference and `archive_order_matches` |
| MD5 | `4e72cc883480ea26b719089537dd6981` (1.3–2.5 s) |
| manifest winners | 21/21 agree on archive, order, offset, sizes, timestamp, flags; SHA-256 of read bytes matches; 402,788,958 B in 0.19–0.24 s |
| VFS | case-insensitive hit, tombstone → `Deleted`/strict absent, 32 location-less records rejected, prefix/glob counts |
| virtual members | `.a7m\|gamedata.data` 685,240 B and `\|rd3d.data` 1,334,376 B inflate; 695 compressed; largest 19,622,197 → 61,050,344 B |
| resident | `.cfg` buffer 0 (index omitted), `.bfg` buffer 1 offset 49,928,327, `.fc` buffer 3; all read back with expected sizes, `.cfg` starts `<Config` |
| archive bounds | all live stored/compressed spans inside archive sizes (validated in exploratory analysis and by the reader; the test reads the above spans) |

Peak working set sampled: ~492 MB.

### `tests/real_game_data.rs` (release) — PASS, 7.1–8.4 s total

| Check | Result |
|---|---|
| load main + templates + properties | 1.8–2.7 s (debug ~19–21 s), peak WS ~1.0–1.26 GB (289 MB XML DOM + effective template trees) |
| texts_english | 58,682 entries, 0 duplicates, 0 malformed, 0.06 s |
| main catalog | 96,102 assets = 95,546 Template + 556 BaseAssetGUID; 0 dropped; 0 unresolved templates; 0 duplicate GUIDs |
| effective templates | 645; Text 26,843; Audio 22,600; AudioText 15,464 |
| templates / defaults | 988 (986 with Properties, 66 BCN); 77/918 DefaultValues; 67/366 DefaultContainerValues (825 first-level entries) |
| names / categories | 12 real TextOverride/own-GUID cases; categories 100004 Residence, 100000 Production, 11151 Infrastructure, 5753 Old Town, 25989 National Park; 2,067 effective BCN, 604 effective overrides |
| cfg / text counts | 5,130 cfg assets; 1,642 without text in game (matches reference); 37,798 all assets without text; 535 template-only BCN |
| scenario-only cfgs | 59 files, 27 records (eoy21 4 + scenario02 23), 6 with TextOverride |
| eoy21 | 96,043; 40 T / 16 Base / 276 in place / 2 renamed / 115 deleted; 24657→24189, 24652→24304; effective values checked (costs, cfg, BCN, text) |
| scenario02 | 96,104; 17 T / 327 in place / 15 deleted; 101269 Goat Farm, 1010331 Linseed Farm, 2002450 StartShips nested InheritedIndex |
| scenario03 | 96,115; 11 T / 3 Base / 343 in place / 1 deleted / dropped 2281; 2654, 2615, 140786 checked |
| scenario04 | 96,104; 2 T / 377 in place |
| stacked all four | 96,043 → 96,049 → 96,062 → 96,064; dropped base lists 692/693/695/635, +2281/25056, +25060 |
| clear layers | back to 96,102 main catalog and original 101269 text |

Additional exploratory measurements (not all asserted): main `Filename`/`FileName`
cfg references 5,493 in 4,982 assets; all-`Item` container classification
stats above; 601 own + 3 inherited overrides; top effective templates match the
reference catalogue.

### Synthetic tests (default run, fast)

* `tests/synthetic_index.rs` (4 tests) — builds a FileDB v3 tree with
  directories, root files, a tombstone, resident buffer, stored, zlib `78 01`
  compressed `.a7m|member`, XOR record; checks every count, VFS resolution,
  prefix/glob, all read kinds, archive order, MD5-source error and malformed
  inputs (bad sentinel, truncation, node-count mismatch, key/path mismatch).
* `tests/synthetic_scenario.rs` (4 tests) — start-rule precedence
  (Template over BaseAssetGUID), in-place vs renamed ScenarioBase, delete with
  ignored values, missing bases, BaseAssetGUID copy of a modified asset,
  InheritedIndex/clearing/default item, later-layer precedence, copy snapshot,
  `clear_scenarios`, `build_catalog` standalone, TextOverride/category
  resolution.
* `tests/synthetic_defaults.rs` (3 tests) — template/property catalogues,
  defaults + DCV nested containers, InheritedIndex, `InheritanceMapV2`
  stripping, empty list/text/number rules, text override vs own GUID, missing
  text fallback, duplicate/malformed text entries.
* Unit tests in `checksum`, `filedb_index`, `values`, `properties`,
  `templates`, `text` (10 tests) + one doc test.

---

## 6. Confirmed vs inferred vs gaps

### Confirmed (reference docs + measured on shipped data)

* FileDB v3 layout, footer, dictionaries, ids-by-name, node count including
  implicit root, 1800 tree shape, UTF-16 keys (no FNV key), archive order,
  `LastArchiveFile`, resident buffer layout, all counts and the MD5 above.
* Flags 1 compressed / 4 resident / 8 deleted; 0 encrypted; absent flags = 0;
  absent archive index = 0; strict lookup requires non-zero sizes; 32
  location-less records; `.a7m|member` positions are absolute in the outer
  archive with `78 01` zlib streams; resident records live in `file.db`'s
  `ResidentBuffers` (4 buffers, families).
* Start-rule precedence, base-must-exist-first, `ScenarioBaseAssetGUID` removes
  the old asset GUID, `DeletedBaseAssetGUID` removes without creating,
  scenario files as layers with load/unload, per-pack counts, 59/27/6
  scenario-only cfg figures, 96,102 main assets, 556 bases, 645 effective
  templates, 988/986/66 templates, 77/918 + 67/366 properties, text counts.
* Inheritance copy semantics, struct field-by-field inheritance, list
  replacement and `InheritedIndex`, default item for no/past-end index,
  `DefaultValues`/`DefaultContainerValues` as the two default sources,
  `TextOverride` before own-GUID text and its copy through base/template,
  `BuildingCategoryName` as a text id.
* The examples in §3.2/§4.4 (24189, 24304, 24305, 101269, 1010331, 2002450,
  1388, 105538, 25926, 5187, 1010343, 101290 …).

### Inferred (documented choices, not proven in the exe)

1. **`DefaultContainerValues` navigation** via the `ContainerValues` map and
   its application to non-empty structs/list items (incl. not inlining into
   empty tags). Matches all checked DCV shapes.
2. **List detection heuristic** for a lone text-only `<Item>`; exact on the
   shipped main file (20,000+ containers measured).
3. **Empty-text empty-number rule** for non-numeric/bool/enum values: we set
   empty text for non-numeric, keep inherited for numeric; the reference marks
   the empty-text outcome itself as INFERRED.
4. **Resident buffer index omitted ⇒ 0** (inferred from the 1,866 `.cfg`
   records = buffer 0's family count; parallel to archive index).
5. **XOR after inflate** for `Flags & 2` + `Flags & 1` (0 shipped records; the
   reference left the in-inflater use untraced).
6. **Stacking scenario layers** with later-wins precedence and snapshot copies;
   the engine's normal flow loads one scenario pack at a time.
7. **VectorElement/InheritanceMapV2 dropped** from effective values (authoring
   metadata; reference only describes `InheritedIndex`).
8. **Unknown template name**: kept as an asset with the template name recorded
   but an empty template base, counted in `unresolved_templates`; 0 shipped
   main/scenario cases (scenario templates all exist in `templates.xml`).
9. **Template/layer metadata merge** (`name`, `text_override`, `bcn`) mirrors
   the effective value rules for those fields; full effective values are
   authoritative and tested against the catalog metadata on real examples.
10. **Numeric text** for `Recording`/`Unresolved` decisions, trimming of leaf
    text, and ignoring XML attributes/comments (none in shipped value docs).

### Gaps / open questions / not claimed

* **RDA writer / repacking, checksum.db, signature** — not in this crate; the
  read path never writes. Archive block-level compression (zlib/XOR on RDA
  blocks) is handled by `modtool-formats::rda` for its own APIs; `file.db`
  entries are read directly from the archive bytes as the engine does.
* **`ArchiveFiles` second 0x8000 byte** (all 0x00) and footer `-8 = 8` remain
  undecoded (same as the reference).
* **Template missing fallback**: the 117 reader falls through to base tags when
  a named template is not in the template map; for 1800 we treat a present
  `<Template>` as the start rule and record unresolved templates. No shipped
  asset exercises this.
* **`DefaultValues` for properties absent from the chain** are not
  materialised; a consumer asking for an absent property must consult
  `PropertyDefaults::default_value`/`lookup_container` directly. This matches
  lazy engine readers but is a difference from "expand everything".
* **`Text` missing placeholder**: the game creates `TextID <id> Added`; our
  `display_name` falls back to the maker's `Standard/Name` (old-tool behaviour)
  and exposes `text_missing` so callers can choose.
* **Language selection**: only the `texts_<language>.xml` file given to
  `TextCatalog` is used; engine language tables/account settings and the
  Brazilian/Portuguese oddities are not modelled. Only one text file was
  loaded in validation.
* **`Text/LineID`, `LocaText` source export** and the second pair list from
  asset 2001271 are not followed (reference: not followed).
* **Reference count definitions**: the reference's "5,142 assets name a .cfg"
  is reproduced as 5,130 under "any `Filename`/`FileName` leaf containing
  `.cfg` anywhere in `Values`, or in a base chain"; the reference's table
  counts (454 override-only / 30 override+own / 489 BCN from template) were
  computed over that set with a narrower cfg definition. Our comparable
  numbers are 460 / 45 / 486 over 5,130 assets; 1,642 cfg assets without text
  matches exactly. BCN count 535 is over all 96,102 assets. Treat these as
  definitional differences, not disagreements about the naming rule.
* **BuildingType vs BuildingCategoryName**: `Building/BuildingType` (e.g.
  `Residence`, `Factory`) is a different property from the category id; the
  reference's grouping table is about `BuildingCategoryName`.
* **`Record` order**: the reference says records are "sorted by path"; the
  measured order is sorted per directory, depth-first, not a global path sort.
  `FileDbIndex` does not claim a global sort, and builds its own sorted index.
* **`TriggerCondition/Values`** repeated without `<Item>` is preserved
  occurrence-wise; the engine's exact field semantics for that construct were
  not verified.
* **Performance/memory**: streaming parse is ~4 s/490 MB peak; the XML
  `AssetDatabase` is ~1.0–1.26 GB peak and 1.8–2.7 s release because it keeps
  the full lossless DOM (needed for edits elsewhere). Effective value
  resolution materialises an owned tree per request; no memoisation of
  effective trees is kept. A memory-constrained caller can use `FileDbIndex`
  alone, or scan XML with its own streaming parser.
* **Archive handle cache**: `read_entry` opens the archive per call.
* **Scenario engine details** not modelled: the engine's pending-load queue,
  the two property lookups in `0x142046dc0`, and stack undo ordering for
  multiple scenarios are outside this crate; we model the observed start rule,
  copy, remove and overlay outcomes.
* **`BaseAssetGUID` order in main**: all 556 bases appear earlier in the main
  file and resolve; a base appearing later would be dropped (engine rule). The
  synthetic test covers a missing base.
* **compressed + `Flags & 2`** order, **unknown attributes/tags**, and **future
  FileDB v3 variants** (e.g. 117's FNV key layout) are not accepted by this
  parser: it is strict for the 1800 file.db shape and fails loudly otherwise.

---

## 7. Deviations from the old C#/AutoIt tools

* Old parse of `templates.xml` used `//Template[Name='…']/Properties`, which can
  hit nested property references; the loader here only accepts direct group
  children (988 vs raw nested count) and reports unnamed/duplicate definitions.
* Old AssetSplit's template merge rebuilt only a fixlist with the first
  `//DefaultValues/<section>` and did not apply `DefaultContainerValues`, base
  inheritance field-by-field, list `InheritedIndex`, scenario layers, or
  `TextOverride` naming. `AssetDatabase` implements the engine model; it does
  not reproduce AssetSplit's formatting/fix pipeline (that remains in
  `modtool-anno`/`modtool-tools`).
* Old tools named assets by `Standard/Name` or by `texts_*.xml` at the own GUID
  only. Here `TextOverride` wins over the own-GUID text, and maker's name is a
  documented fallback only.
* `BuildingCategoryName` from the template is resolved (template → asset
  inheritance), and `BuildingType` is not confused with it.
* Old VFS selection scanned archives; this crate reads `file.db` and agrees
  with the archive-scan resolver on all 21 live winners. It additionally
  resolves resident files, virtual `.a7m|member` paths and tombstones.
* XML handling uses this workspace's tolerant lossless DOM (`modtool-core`), not
  .NET `XDocument`; comments, `</>` and malformed markup are handled by that
  parser, and effective values are a clean tree independent of formatting.

## 8. Dependencies

* `modtool-core` — tolerant XML DOM.
* `modtool-anno` — `asset_definition_nodes` (definitions under `<Assets>`).
* `modtool-formats` — FileDB version detection, RDA flag constants,
  `decrypt_lcg`, `archive_load_order` (used by validation/reader).
* `flate2` — zlib used by the 695 compressed `.a7m|member` records (the
  workspace already uses it).
* `globset` — `glob_live` pattern matching (already in the workspace lock).
* `serde`/`serde_json` — report/catalog serialization and manifest parsing.
* `thiserror` — error types.
* Dev-only: `sha2` (manifest SHA-256 verification), `tempfile` (archives in
  synthetic tests).
* MD5 is implemented in-crate (`checksum`) because no MD5 crate was available
  in the workspace cache and it is only needed for reference validation (pure
  Rust, RFC 1321 vectors and streaming tested).

`Cargo.lock` was updated by Cargo for the dependency list of
`modtool-gameindex`; no other root file was edited.

## 9. Evidence notes

Reference documents read (read-only, outside this repo):
`anno-rda-extract/docs/anno1800/engine/resources/ANNO1800-ARCHIVE-FILEDB-MAP.md`
("file.db and VFS"), `ANNO1800-FILE-TYPE-ENGINE-MAP.md`,
`anno1800/engine/data-loading-speed.md` (asset database, scenario layers,
start rule, TextOverride, names), `anno1800/engine/world/ANNO1800-SESSION-MAP.md`,
`ANNO1800-07-ISLAND-DOCUMENTS.md`, `anno117/engine/resources/ANNO117-02-INDEX.md`
(flat 117 index, generic invariants), `anno117/engine/data-loading-speed.md`
(asset start/values/defaults/lists), `shared/engine/game-data-scan.md`,
`_research/validation/game_data_validation.md`,
`_research/upstream-research/sources/toolbox_filedb.md` and
`_research/reports/formats.md`.

All real counts, hashes, examples and timings in this README were produced by
the tests in this crate against the installed 5.5 install and the current
`target/retail-live` extraction; exploratory Python scripts used to establish
the format live only under `target/tmp/gameindex/` (scratch, not part of the
crate).
