//! Preview, icon chooser, search and settings of the editor.

use super::*;

impl ItemApp {
    pub(super) fn close_preview(&mut self) {
        if let Some(mut preview) = self.preview.take() {
            preview.close();
        }
    }

    /// `PROPSPREVIEW` (72690) for the buff of the item, else the item itself.
    pub(super) fn open_preview(&mut self) {
        self.close_preview();
        let home = crate::paths::home(&self.resources);
        let enabled = modtool_features::settings::Settings::load(&home)
            .map_or(true, |load| load.settings.item_preview);
        let mut rect = unsafe { std::mem::zeroed() };
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.form.hwnd, &mut rect)
        };
        let options = ItemPreviewOptions {
            id: Some(match self.form.text("$IACTIONBUFF").trim() {
                "" => "0".to_owned(),
                buff => buff.to_owned(),
            }),
            position: Some((rect.left + 1024, rect.top + 180)),
            close_param: 1,
            enabled,
            app_dir: Some(home),
            prefer_mods: crate::quickload::quickload_memory().prefer_mods,
            ..Default::default()
        };
        match ItemPreview::open(self.form.hwnd, self.lang, &self.resources, &options) {
            Ok(preview) => self.preview = preview,
            Err(error) => self.warn(&format!("Could not open the item preview: {error}")),
        }
    }

    /// Tools menu `$M_DEFSETTINGS`: native `CREATEABOUTGUI` (F44, 65472–65743).
    pub(super) fn open_about_dialog(&mut self) {
        let app_dir = crate::settings_ui::settings_app_root(&self.resources);
        let options = crate::settings_ui::AboutOptions::new(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &app_dir,
        );
        match crate::settings_ui::open_about(options) {
            Ok(outcome) => {
                let hwnd = self.form.hwnd;
                if apply_about_outcome(&self.resources, &outcome, |notice| {
                    message_box(hwnd, notice, APP_TITLE, 0x30);
                }) {
                    self.quit = true;
                    self.next_editor = None;
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the configuration: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// Tools menu `$DEFXMLSEARCH` / F8: native `FILTERXML` (F54, 70818–71286).
    /// Preset files are writable copies under `<settings-app-root>/filterxml/`
    /// seeded from the shipped `res/filter_all.txt` / `filter_all.Backup`.
    pub(super) fn open_xml_search_dialog(&mut self) {
        let dir = self.tools().tool_sandbox_root().join("filterxml");
        let presets = dir.join("filter_all.txt");
        let backup = dir.join("filter_all.Backup");
        let result = {
            let options = crate::search_ui::FilterXmlOptions::new(
                &presets,
                &backup,
                self.loaded.as_ref(),
                &self.texts,
            );
            crate::search_ui::filter_xml(self.form.hwnd, self.lang, &self.resources, &options)
        };
        match result {
            crate::search_ui::FilterXmlResult::OpenAsset(guid) => {
                self.load_search_result_guid(&guid);
            }
            crate::search_ui::FilterXmlResult::ImportObject => {
                self.import_object();
            }
            crate::search_ui::FilterXmlResult::Cancelled => {}
        }
    }

    pub(super) fn icon_path(&self, icon: &str) -> Option<String> {
        crate::object_icon::resolve_icon_path(&self.resources, icon)
            .map(|file| file.to_string_lossy().into_owned())
    }

    /// `$CURRENTICON`: the chosen picture or the one of the loaded object.
    pub(super) fn current_icon_path(&self) -> Option<String> {
        self.current_icon.clone().or_else(|| {
            let icon = self
                .item
                .as_ref()?
                .editor
                .model
                .standard
                .icon_filename
                .as_ref()?;
            self.icon_path(icon.trim())
                .or_else(|| Some(icon.trim().replace('/', "\\")))
                .filter(|icon| !icon.is_empty())
        })
    }

    /// `$BTICON`: `GETITEMIMAGE` + `UPDATEICON` (43645–43665, 43721–43740,
    /// 71755–71756 / 71975–71976 / 72471–72472 / 73442–73443 / 73739–73740 /
    /// 74242–74243). Converted icons go to the writable
    /// `<settings-app-root>/modgraphics` sandbox (deviation: the shipped
    /// `ModTool_5.5/ModTool/modgraphics` is never written).
    pub(super) fn open_icon_chooser_dialog(&mut self) {
        let chosen = {
            let modgraphics = self.tools().tool_sandbox_root().join("modgraphics");
            let current = self.current_icon_path();
            let options = crate::icon_ui::IconChooserOptions {
                current_icon: current.as_deref(),
                ctrl_pressed: unsafe {
                    (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL as i32,
                    ) as i16)
                        < 0
                },
                modgraphics_dir: Some(modgraphics.as_path()),
                pick_file: None,
                background: None,
            };
            crate::icon_ui::get_item_image(self.form.hwnd, self.lang, &self.resources, &options)
        };
        if let Some(path) = chosen {
            let icon = path.replace('/', "\\");
            self.current_icon = Some(icon.clone());
            self.icons()
                .update_icon(&self.form, &icon, "back_factory.bmp");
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
        crate::help::show(anchor, self.lang, &self.resources);
    }

    /// `$BTSWITCHLANG` (72187): ModTool starts again in the chosen language.
    pub(super) fn switch_language(&mut self) {
        let chosen =
            crate::language_ui::choose_language(self.form.hwnd, self.lang, &self.resources);
        if let Some(lang) = chosen {
            self.save_quick_state();
            self.lang = lang;
            self.next_editor = None;
            self.quit = true;
        }
    }
}
