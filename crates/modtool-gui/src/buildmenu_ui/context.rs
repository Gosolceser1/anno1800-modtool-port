//! Names, icons, numbers and answers for the menu and production chain windows.

use super::*;

/// Names, icons, GUIDs and object files for the build-menu windows.
pub struct BuildMenuContext<'a> {
    pub objects: IconContext<'a>,
    loaded: &'a LoadedCatalog,
    allocator: Option<&'a GuidAllocator>,
    pub(crate) layout: BuildMenuLayout,
    assets: AssetFiles,
    /// Names and icons given in these windows.
    names: GameTexts,
    pub(crate) icons: IconTable,
    given: Vec<u32>,
}

impl<'a> BuildMenuContext<'a> {
    /// `None` while the game's objects are still being read.
    pub fn new(objects: IconContext<'a>, allocator: Option<&'a GuidAllocator>) -> Option<Self> {
        Self::with_layout(objects, allocator, menu_layout(objects.resources))
    }

    pub fn with_layout(
        objects: IconContext<'a>,
        allocator: Option<&'a GuidAllocator>,
        layout: BuildMenuLayout,
    ) -> Option<Self> {
        let mut names = GameTexts::default();
        add_custom_names(&mut names, &layout, objects.lang);
        let given = CustomAssetKind::ALL
            .iter()
            .filter_map(|kind| buildmenu::custom_assets(&layout, *kind).ok())
            .flatten()
            .filter_map(|entry| entry.guid.parse().ok())
            .collect();
        Some(Self {
            loaded: objects.loaded?,
            allocator,
            assets: AssetFiles::new([layout.menu_mods_dir(), layout.chain_mods_dir()])
                .with_prefer_mods(true),
            layout,
            names,
            icons: IconTable::new(),
            given,
            objects,
        })
    }

    /// `TEXTFORID`
    pub fn text(&self, guid: &str) -> String {
        if self.names.contains(guid) {
            self.names.text_for_id(guid)
        } else {
            self.objects.texts.text_for_id(guid)
        }
    }

    /// `ICONFORID`: an `IconFilename` or a file; empty without one.
    pub fn icon(&self, guid: &str) -> String {
        self.icons
            .raw(guid)
            .map(str::to_owned)
            .or_else(|| self.objects.icon_name(guid))
            .or_else(|| self.assets.icon_filename(guid).ok().flatten())
            .unwrap_or_default()
    }

    /// Give a new object its name and icon (`$ODICTIONARY`, `$ODICTICONS`).
    pub fn set_object(&mut self, guid: &str, name: &str, icon: &str) {
        self.names.insert(guid, name);
        // The file is needed for the copy in the mod.
        let file = resolve_icon_path(self.objects.resources, icon).map_or_else(
            || icon.to_owned(),
            |file| file.to_string_lossy().into_owned(),
        );
        self.icons.insert(guid, file);
    }

    /// `GETFREEGUID` (57401)
    pub fn next_guid(&mut self) -> String {
        let guid = free_guid_with_extra(self.loaded, self.allocator, &self.given);
        self.given.extend(guid.parse::<u32>());
        guid
    }

    /// The object files, with `guid` in them if the game or a mod has it.
    pub fn object(&mut self, guid: &str) -> &AssetFiles {
        if self.assets.resolve(guid).is_none()
            && let Some(node) = self.loaded.index.first_node_for_guid(guid)
            && let Ok(asset) = serialize_asset_xml(&self.loaded.document, node)
        {
            self.assets.insert_object(guid, asset);
        }
        &self.assets
    }
}

/// Answers given in advance to the questions of a window (tests).
#[derive(Default)]
pub struct Answers(VecDeque<Option<String>>);

impl Answers {
    /// `None` cancels the question.
    pub fn push(&mut self, answer: Option<&str>) {
        self.0.push_back(answer.map(str::to_owned));
    }

    pub(crate) fn or_ask(&mut self, ask: impl FnOnce() -> Option<String>) -> Option<String> {
        self.0.pop_front().unwrap_or_else(ask)
    }

    /// `QUICKLOAD`; a prepared answer holds the GUIDs separated by `;`.
    pub(crate) fn pick(
        &mut self,
        parent: HWND,
        objects: &IconContext<'_>,
        request: &QuickRequest<'_>,
    ) -> Vec<String> {
        match self.0.pop_front() {
            Some(answer) => answer
                .iter()
                .flat_map(|guids| guids.split(';'))
                .map(str::to_owned)
                .collect(),
            None => quick_load(
                parent,
                objects.lang,
                objects.resources,
                objects.loaded,
                objects.texts,
                request,
            ),
        }
    }
}
