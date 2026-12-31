//! A window from its control table.

use super::*;

/// Options for creating a form window.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateOptions {
    /// Explicit screen position; `None` centres on the primary monitor.
    pub position: Option<(i32, i32)>,
    /// Owner/parent window (QuickLoad is owned by the Product editor).
    pub owner: Option<HWND>,
    /// `$G_MANUAL_GUID` (`Global $G_MANUAL_GUID = 0`, line 38399).
    pub manual_guid: bool,
    /// Do not show the window immediately (the caller shows it after binding).
    pub hidden: bool,
    /// Initial text override for specific spec instances (e.g. `$LBAPPTITLE`).
    pub initial_text: &'static [(&'static str, &'static str)],
    /// Source position offset relative to the owner (QuickLoad: +410,+26).
    pub owner_offset: Option<(i32, i32)>,
}

/// Image of a picture control or button in a control table. The original shows
/// the button-face grey of pictures (only `back_chain*.bmp` has it) in the
/// window colour.
pub(super) fn table_image(resources: &Resources, file: &str, kind: Kind) -> Option<RgbaImage> {
    let mut image = crate::windows::icon_ui::decode_image(&resources.res_file(file)?).ok()?;
    if kind == Kind::Pic {
        for pixel in image.pixels_mut() {
            if pixel.0[..3] == [240, 240, 240] {
                pixel.0 = [0xDA, 0xCF, 0xA7, 255];
            }
        }
    }
    Some(image)
}

impl NativeForm {
    /// Create the top-level window and every active control in AutoIt creation
    /// order. `owned` forms are centred relative to their owner like
    /// `QUICKLOAD` (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2`).
    pub fn create(
        window: &WindowSpec,
        specs: &'static [ControlSpec],
        menus: &'static [MenuSpec],
        resources: &Resources,
        lang: Lang,
        options: CreateOptions,
    ) -> Result<Self, String> {
        ensure_common_controls();
        ensure_class_registered();
        // The original only names "Bookman Old Style"; it never loads the TTF in
        // `res`, so GDI picks the installed font or its own substitute.
        let hinstance = hinstance();
        let class_name = class_name_wide(CLASS_NAME);
        let title = wide(window.title);

        let editor = (window.width, window.height) == EDITOR_SIZE;
        let (x, y) = if let Some(position) = options.position {
            position
        } else if editor {
            editor_origin()
        } else if let (Some(owner), Some((dx, dy))) = (options.owner, options.owner_offset) {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(owner, &mut rect) };
            (rect.left + dx, rect.top + dy)
        } else {
            let sw = unsafe { GetSystemMetrics(0) };
            let sh = unsafe { GetSystemMetrics(1) };
            ((sw - window.width) / 2, (sh - window.height) / 2)
        };

        let hwnd = unsafe {
            CreateWindowExW(
                window.exstyle,
                class_name.as_ptr(),
                title.as_ptr(),
                window.style & !WS_VISIBLE,
                x,
                y,
                window.width,
                window.height,
                options.owner.unwrap_or(std::ptr::null_mut()),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW failed for the top-level form window".to_owned());
        }
        // AutoIt's windows start without focus lines and underlined letters
        // (state 3, read from the original's interpreter); Tab shows them.
        unsafe {
            SendMessageW(hwnd, WM_UPDATEUISTATE, 3 << 16 | 1 /* UIS_SET */, 0)
        };
        BACKGROUNDS.with_borrow_mut(|colors| colors.insert(hwnd as isize, window.background));
        if editor {
            EDITOR_WINDOW.set(hwnd as isize);
            set_editor_origin((x, y));
        }
        MESSAGE_CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            if editor || context.is_none() {
                *context = Some((resources.clone(), lang));
            }
        });
        // Main forms: `_WinAPI_SetLayeredWindowAttributes($GUI, 16711935)` ->
        // magenta colour key. `$FACTORYEXGUI` is created with WS_EX_LAYERED but
        // the source never sets attributes; Windows will not show a layered
        // window without them, so use a full alpha (fixed defect).
        if window.color_key != 0 {
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, window.color_key, 0, LWA_COLORKEY);
            }
        } else if (window.exstyle & 0x0008_0000) != 0 {
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
        }

        let (tabs, control_page) = compute_tab_layout(specs, lang);
        let mut form = NativeForm {
            hwnd,
            specs,
            menus,
            lang,
            controls: Vec::with_capacity(specs.len()),
            menu_handles: Vec::new(),
            menu_items: HashMap::new(),
            tabs,
            control_page,
            tooltip: std::ptr::null_mut(),
            hinstance,
            background: window.background,
            pictures: RefCell::new(HashMap::new()),
            menu_pictures: RefCell::default(),
        };

        // Image files that several controls show are read once.
        let mut images = HashMap::new();
        let mut in_radios = false;

        for (index, spec) in specs.iter().enumerate() {
            if !spec.active(options.manual_guid) {
                form.controls.push(None);
                continue;
            }
            match spec.kind {
                Kind::TabItem => {
                    // GUICtrlCreateTabItem: insert the page label into the
                    // active tab control. An empty label closes the structure
                    // and inserts nothing.
                    if let Some((tab, page)) = form.control_page[index]
                        && page != usize::MAX
                        && let Some(tab_hwnd) = form
                            .controls
                            .get(form.tabs[tab].tab_index)
                            .copied()
                            .flatten()
                    {
                        let label = spec.text(lang);
                        if !label.is_empty() {
                            let mut buffer = wide(label);
                            let mut item: TCITEMW = unsafe { std::mem::zeroed() };
                            item.mask = TCIF_TEXT;
                            item.pszText = buffer.as_mut_ptr();
                            item.cchTextMax = buffer.len() as i32;
                            unsafe {
                                SendMessageW(
                                    tab_hwnd,
                                    TCM_INSERTITEMW,
                                    page,
                                    &item as *const TCITEMW as isize,
                                );
                            }
                        }
                    }
                    form.controls.push(None);
                    continue;
                }
                Kind::Dummy => {
                    form.controls.push(None);
                    continue;
                }
                _ => {}
            }
            let hidden_page = form.control_page[index].is_some_and(|(_, page)| page > 0);
            let control =
                form.create_control(spec, index, resources, lang, &mut images, hidden_page)?;
            // GUIStartGroup() stands before and after every row of radio buttons.
            // Without it a click would switch off those of all other rows.
            let radio = spec.kind == Kind::Radio;
            if std::mem::replace(&mut in_radios, radio) != radio {
                unsafe {
                    let style = GetWindowLongPtrW(control, GWL_STYLE);
                    SetWindowLongPtrW(control, GWL_STYLE, style | WS_GROUP as isize);
                }
            }
            form.controls.push(Some(control));
            form.install_paint(spec, control);
        }

        // `_GUICtrlTab_SetBkColor`: the background label is positioned from the
        // tab control's display rectangle (TCM_GETITEMRECT with index -1) after
        // all tab items have been inserted, then placed below the tab header.
        form.place_tab_background_labels();

        // UpDown buddy association (`GUICtrlCreateUpdown($IEXPBASEMORALE)`).
        for (index, spec) in specs.iter().enumerate() {
            if spec.kind != Kind::Updown {
                continue;
            }
            let Some(updown) = form.controls[index] else {
                continue;
            };
            let buddy = specs
                .iter()
                .enumerate()
                .find(|(_, other)| other.var == spec.parent && other.kind == Kind::Input)
                .and_then(|(other_index, _)| form.controls[other_index]);
            if let Some(buddy) = buddy {
                unsafe {
                    SendMessageW(updown, UDM_SETBUDDY, buddy as usize, 0);
                    // AutoIt's default range, read from the running original.
                    SendMessageW(updown, UDM_SETRANGE32, -32767i32 as usize, 32767);
                }
            }
        }

        // Native tooltip control (AutoIt's GUICtrlSetTip target).
        form.install_tooltips(resources, lang);

        // Native HMENU popup menus (GUICtrlCreateContextMenu/MenuItem).
        form.install_menus(menus, lang);

        if !options.hidden {
            if offscreen_ui_enabled() {
                show_offscreen(hwnd);
            } else {
                unsafe {
                    ShowWindow(hwnd, SW_SHOW);
                    UpdateWindow(hwnd);
                }
            }
        }
        if let Some(label) = form.hwnd_by_var("$LBAPPTITLE") {
            STATUS_LABEL.with(|cell| cell.set(label as isize));
        }
        crate::program::timing::mark(&format!(
            "window made: {} controls, \"{}\"",
            specs.len(),
            window.title
        ));
        Ok(form)
    }

    pub(super) fn create_control(
        &self,
        spec: &ControlSpec,
        index: usize,
        resources: &Resources,
        lang: Lang,
        images: &mut HashMap<(&'static str, Kind), Option<RgbaImage>>,
        hidden_inactive_page: bool,
    ) -> Result<HWND, String> {
        // AutoIt hides controls of non-selected tab pages at creation time.
        let mut effective = *spec;
        if hidden_inactive_page {
            effective.visible = false;
        }
        let class = class_name_wide(spec.kind.class_name());
        let text = if spec.kind == Kind::ListView {
            String::new()
        } else {
            spec.text(lang).to_owned()
        };
        let text_wide = wide(&text);
        let id = CONTROL_ID_BASE + index as u32;
        let style = native_style(&effective);
        let exstyle = native_exstyle(spec);
        let control = unsafe {
            CreateWindowExW(
                exstyle,
                class.as_ptr(),
                text_wide.as_ptr(),
                style,
                spec.rect.x,
                spec.rect.y,
                spec.rect.w,
                spec.rect.h,
                self.hwnd,
                id as usize as HMENU,
                self.hinstance,
                std::ptr::null(),
            )
        };
        if control.is_null() {
            return Err(format!(
                "CreateWindowExW failed for {} ({}, line {})",
                spec.instance,
                spec.kind.class_name(),
                spec.line
            ));
        }
        // Store the control index as user data for WM_CTLCOLOR/notification lookup.
        unsafe {
            SetWindowLongPtrW(control, GWLP_USERDATA, index as isize);
        }
        let list = spec.kind == Kind::ListView;
        if list {
            self.setup_listview(spec, control);
        }
        // A list without `GUISetFont` keeps the font of the system.
        if !list || spec.font != FontSpec::DEFAULT {
            let font = font(spec.font.pt, spec.font.weight, spec.font.face);
            unsafe { SendMessageW(control, WM_SETFONT, font as usize, 1) };
        }
        // Declarative initial check state (`ControlSpec::checked`, e.g. F52's
        // `$CBBONUSMODS`, `$CBCRAFT[*]`, `$BTCLOSERESEARCH`). Apps still
        // override it from their models during initialisation.
        if spec.checked && matches!(spec.kind, Kind::Checkbox | Kind::Radio) {
            unsafe {
                SendMessageW(
                    control, 0x00F1, /* BM_SETCHECK */
                    1,      /* BST_CHECKED */
                    0,
                );
            }
        }
        let shows_image = spec.kind == Kind::Pic
            || spec.kind == Kind::Button && native_style(&effective) & 0x80 /* BS_BITMAP */ != 0;
        let file = spec.image_for(lang);
        if shows_image && !file.is_empty() {
            let image = images
                .entry((file, spec.kind))
                .or_insert_with(|| table_image(resources, file, spec.kind));
            if let Some(image) = image {
                self.show_image(control, spec.kind, image);
            }
        }
        // Drag-handle pictures ($GUI_WS_EX_PARENTDRAG 0x100000).
        // Fixed defect: `form::is_drag_handle` tests the raw `exstyle_value as
        // u32`, so the default sentinel `-1` (0xFFFF_FFFF) matched every Pic
        // and subclassed all of them as drag handles (clicking any picture
        // dragged the form and leaked `DRAG_PROCS` entries). Only an explicit
        // non-negative exstyle with the drag bit is a drag handle.
        let drag_handle = spec.kind == Kind::Pic
            && spec.exstyle_value >= 0
            && (spec.exstyle_value as u32 & 0x10_0000) != 0;
        if drag_handle {
            unsafe {
                let old = SetWindowLongPtrW(control, GWLP_WNDPROC, drag_proc as *const () as isize);
                DRAG_PROCS.with(|procs| {
                    procs.borrow_mut().insert(control as isize, old);
                });
            }
        }
        Ok(control)
    }

    pub(super) fn install_paint(&self, spec: &ControlSpec, control: HWND) {
        if spec.kind == Kind::ListView && spec.fg >= 0 {
            // LVM_SETTEXTCOLOR
            let color = rgb_to_colorref(spec.fg as u32);
            unsafe { SendMessageW(control, 0x1024, 0, color as isize) };
        }
        let fg = if spec.fg >= 0 {
            Some(rgb_to_colorref(spec.fg as u32))
        } else {
            None
        };
        let bg = match spec.bg {
            -2 => PaintBg::Transparent,
            -3 => {
                // Label/checkbox/radio and default buttons: transparent/classic face.
                if matches!(spec.kind, Kind::Label | Kind::Checkbox | Kind::Radio) {
                    PaintBg::Transparent
                } else {
                    PaintBg::Default
                }
            }
            value if value >= 0 => PaintBg::Solid(value as u32),
            _ => PaintBg::Default,
        };
        PAINT.with(|paint| {
            paint.borrow_mut().insert(
                control as isize,
                PaintInfo {
                    kind: spec.kind,
                    fg,
                    bg,
                    form: self.hwnd as isize,
                },
            );
        });
    }
}
