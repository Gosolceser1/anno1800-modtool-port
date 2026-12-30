//! Preview, icon chooser, search and settings of the editor.

use super::*;

impl ItemApp {
    /// `PROPSPREVIEW` (72690) of the buff in `$IACTIONBUFF`, or of the item
    /// itself without one.
    pub(super) fn open_preview(&mut self) {
        self.preview = None;
        let (Some(loaded), true) = (self.loaded.as_ref(), self.tools().settings().item_preview)
        else {
            return;
        };
        let buff = self.form.text("$IACTIONBUFF");
        let document = match buff.trim() {
            "" | "0" => read_current_asset(&self.resources)
                .and_then(|asset| Document::parse(&asset).ok())
                .or_else(|| {
                    let record = loaded.find_object(&self.guid())?;
                    crate::windows::item_preview::document_of(loaded, loaded.node_of(record)?)
                }),
            guid => loaded
                .find_object(guid)
                .and_then(|record| loaded.node_of(record))
                .and_then(|node| crate::windows::item_preview::document_of(loaded, node)),
        };
        let Some(document) = document else {
            return;
        };
        match ItemPreview::open(self.form.hwnd, &self.icons(), &document, None) {
            Ok(preview) => {
                if let Some(preview) = &preview {
                    crate::ui::native::follow(&preview.form, self.form.hwnd, (1024, 180));
                }
                self.preview = preview;
            }
            Err(error) => eprintln!("warning: item preview: {error}"),
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    pub(super) fn open_about_dialog(&mut self) {
        if crate::program::settings::configure(self.form.hwnd, self.lang, &self.resources) {
            self.quit = true;
            self.next_editor = None;
        }
    }

    /// `FILTERXML` (70818)
    pub(super) fn open_xml_search_dialog(&mut self) {
        match find_by_xml(self.form.hwnd, &self.icons()) {
            FilterXmlResult::OpenAsset(guid) => self.load_search_result_guid(&guid),
            FilterXmlResult::ImportObject => self.import_object(),
            FilterXmlResult::Cancelled => {}
        }
    }

    pub(super) fn icon_path(&self, icon: &str) -> Option<String> {
        crate::editors::object_icon::resolve_icon_path(&self.resources, icon)
            .map(|file| file.to_string_lossy().into_owned())
    }

    /// `$CURRENTICON`: the chosen picture or the one of the loaded object.
    pub(super) fn current_icon_path(&self) -> Option<String> {
        self.current_icon.clone().or_else(|| {
            let icon = self.item.as_ref()?.loaded.standard.icon_filename.as_ref()?;
            self.icon_path(icon.trim())
                .or_else(|| Some(icon.trim().replace('/', "\\")))
                .filter(|icon| !icon.is_empty())
        })
    }

    /// `GETITEMIMAGE` (43645)
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let current = self.current_icon_path();
        let chosen = crate::windows::icon_ui::choose_object_icon(
            self.form.hwnd,
            self.lang,
            &self.resources,
            current.as_deref(),
        );
        if let Some(icon) = chosen {
            self.icons().update_icon(
                &self.form,
                &icon,
                crate::editors::object_icon::DEFAULT_BACKDROP,
            );
            self.current_icon = Some(icon);
        }
    }

    /// Close this window and open the same editor again.
    pub(super) fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Item);
        self.quit = true;
    }

    /// Switch to another editor (the outer `run` loop creates its form).
    pub(super) fn request_editor(&mut self, editor: EditorKind) {
        // `CHECKGLOBALSWITCH` 52058 / `CHECKDEFBUTTONS` 72204–72240: DEFSAVE
        // before switching editors.
        self.save_quick_state();
        self.next_editor = Some(editor);
        self.quit = true;
    }

    pub(super) fn open_help(&mut self, anchor: &str) {
        crate::windows::help::show(anchor, self.lang, &self.resources);
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen = crate::program::language_ui::choose_language(
            self.form.hwnd,
            self.lang,
            &self.resources,
        );
        if let Some(lang) = chosen {
            self.save_quick_state();
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }
}
