//! `GETUSERGUID` (55898): asks for a GUID. Only whole numbers from 1400000000
//! to 2100000000 are accepted; the original also took "1.5e9" or "1400000000abc".
//! Cancelling gives back a number only if this window took it.

use super::*;

/// Inputs of `GETUSERGUID($TEXT = "", $PARENT = "", $DEF = "")` (55898).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GetUserGuidOptions<'a> {
    /// `$TEXT` — heading label and tooltip (translated through
    /// `translate(lang, ...)`, like `_GUICTRLCREATELABELTIP`).
    pub text: &'a str,
    /// `$DEF` — initial GUID text; empty allocates the next free GUID from
    /// `$G_BASEGUID` (`1400000000`) using the thread-local used-GUID list.
    pub default: &'a str,
}

/// Fixed GUID validation (55928–55930): a non-empty string of ASCII digits
/// whose numeric value lies in `GUID_MIN..=GUID_MAX`.
///
/// The AutoIt check was `Number($RET) >= $G_GUID_MIN And Number($RET) <=
/// $G_GUID_MAX And StringLen($RET)`, which accepted trailing garbage,
/// floating point/exponent notation and surrounding spaces.
pub fn valid_guid(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value
            .parse::<u64>()
            .is_ok_and(|number| (GUID_MIN..=GUID_MAX).contains(&number))
}

/// `@DesktopWidth/2 - 100, @DesktopHeight/2 - 54` (55905).
fn user_guid_position() -> (i32, i32) {
    unsafe {
        let screen_w = GetSystemMetrics(0); // SM_CXSCREEN
        let screen_h = GetSystemMetrics(1); // SM_CYSCREEN
        (screen_w / 2 - USERGUID_W / 2, screen_h / 2 - 54)
    }
}

/// AutoIt's `GUICreate(w, h, ...)` treats `w`/`h` as the **client area**
/// ("the size specified is the size of the client area of the window"),
/// whereas `NativeForm::create` passes the window spec size straight to
/// `CreateWindowExW` as the outer window size. `GETUSERGUID` is the only one
/// of the five dialogs with a non-client frame (`WS_POPUP | WS_SIZEBOX`), so
/// its outer size is expanded with `AdjustWindowRectEx` to keep a 200x104
/// client area like the original (with an unadjusted 200x104 outer window the
/// 7 px sizing border would clip the Cancel button at the bottom/right).
fn outer_size_for_client(style: u32, exstyle: u32, client_w: i32, client_h: i32) -> (i32, i32) {
    unsafe {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        if AdjustWindowRectEx(&mut rect, style, 0, exstyle) != 0 {
            (rect.right - rect.left, rect.bottom - rect.top)
        } else {
            (client_w, client_h)
        }
    }
}

/// `GETUSERGUID` control table (55907–55910): heading label, GUID input, OK
/// and Cancel. Font: `GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT)` (55906).
pub(super) fn get_user_guid_specs(
    text: (&'static str, &'static str),
    default: &'static str,
) -> Vec<ControlSpec> {
    let base = base_spec("GETUSERGUID", FontSpec::new(10.0, 400, BOOKMAN));
    let (ok_en, ok_de) = text_pair("OK");
    let (cancel_en, cancel_de) = text_pair("Cancel");
    vec![
        ControlSpec {
            instance: "GUG-01",
            line: 55907,
            kind: Kind::Label,
            var: "$DTEXT",
            text_en: text.0,
            text_de: text.1,
            rect: Rect::new(8, 8, 184, 24),
            style_value: 1, // $SS_CENTER
            tooltip_en: text.0,
            tooltip_de: text.1,
            ..base
        },
        ControlSpec {
            instance: "GUG-02",
            line: 55908,
            kind: Kind::Input,
            var: "$DUSERINPUT",
            text_en: default,
            text_de: default,
            rect: Rect::new(8, 36, 184, 24),
            ..base
        },
        // $_OK (55909): BS_DEFPUSHBUTTON (source ORs $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUG-03",
            line: 55909,
            kind: Kind::Button,
            var: "$_OK",
            text_en: ok_en,
            text_de: ok_de,
            rect: Rect::new(20, 74, 67, 20),
            style_value: 1,
            tooltip_en: ok_en,
            tooltip_de: ok_de,
            ..base
        },
        // $_NO (55910): BS_PUSHBUTTON (source $BS_BITMAP; fixed).
        ControlSpec {
            instance: "GUG-04",
            line: 55910,
            kind: Kind::Button,
            var: "$_NO",
            text_en: cancel_en,
            text_de: cancel_de,
            rect: Rect::new(119, 74, 67, 20),
            style_value: 0,
            tooltip_en: cancel_en,
            tooltip_de: cancel_de,
            ..base
        },
    ]
}

/// Non-blocking `GETUSERGUID` dialog core.
pub struct GetUserGuid {
    pub form: NativeForm,
    pub parent: HWND,
    /// Resolved `$TEXT` (restored after the 750 ms `"invalid"` message).
    pub text: String,
    /// Resolved `GUI_TRANSLATE("invalid")`.
    pub invalid_text: String,
    /// `Some(guid)` after a valid OK.
    pub result: Option<String>,
    pub done: bool,
    pub accepted: bool,
    /// Whether the default value came from the `GETFREEGUID` emulation (so a
    /// cancel must pop it again).
    pub allocated_default: bool,
    /// Deadline of the 750 ms `"invalid"` label message.
    pub invalid_until: Option<Instant>,
}

impl GetUserGuid {
    /// Build and show the dialog (55898–55918).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &GetUserGuidOptions<'_>,
    ) -> Result<Self, String> {
        let resolved_text = translate(lang, options.text);
        let heading = leak_both(resolved_text.clone());
        let invalid_text = translate(lang, "invalid");
        let (default, allocated_default) = if options.default.is_empty() {
            (allocate_free_guid(), true) // 55914–55916
        } else {
            (options.default.to_owned(), false)
        };
        let default = leak(default);
        let specs: &'static [ControlSpec] =
            Box::leak(get_user_guid_specs(heading, default).into_boxed_slice());
        let style = 0x8004_0000u32; // $WS_POPUP | $WS_SIZEBOX
        let (outer_w, outer_h) = outer_size_for_client(style, 0, USERGUID_W, USERGUID_H);
        let window = WindowSpec {
            title: "",
            width: outer_w,
            height: outer_h,
            style,
            exstyle: 0, // AutoIt default (-1)
            color_key: 0,
            background: USER_GUID_BACKCOLOR,
            function: "GETUSERGUID",
            source_line: 55905,
        };
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(user_guid_position()),
                owner: live_parent(parent),
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let dialog = Self {
            form,
            parent,
            text: resolved_text,
            invalid_text,
            result: None,
            done: false,
            accepted: false,
            allocated_default,
            invalid_until: None,
        };
        dialog.form.show();
        dialog.form.foreground();
        dialog.form.set_focus_var("$DUSERINPUT"); // 55917
        Ok(dialog)
    }

    /// `Case $_OK` (55926–55936): validate the GUID; on failure show the
    /// `"invalid"` label for 750 ms and stay open.
    pub fn accept(&mut self) -> bool {
        if self.done {
            return true;
        }
        let value = self.form.text("$DUSERINPUT");
        if valid_guid(&value) {
            // If the 750 ms "invalid" message was still showing, restore
            // $TEXT (the original Sleep(750) always restored it before the
            // next event was processed).
            if self.invalid_until.take().is_some() {
                self.form.set_text("$DTEXT", &self.text);
            }
            self.result = Some(value);
            self.accepted = true;
            self.done = true;
            true
        } else {
            self.form.set_text("$DTEXT", &self.invalid_text);
            self.invalid_until = Some(Instant::now() + Duration::from_millis(INVALID_MESSAGE_MS));
            false
        }
    }

    /// `Case $GUI_EVENT_SECONDARYUP, $_NO` (55923–55925): cancel and give an
    /// allocated default GUID back (only when this dialog allocated it).
    pub fn cancel(&mut self) -> bool {
        if self.done {
            return true;
        }
        if self.allocated_default {
            pop_used_guid();
            self.allocated_default = false;
        }
        self.invalid_until = None;
        self.result = None;
        self.accepted = false;
        self.done = true;
        true
    }

    /// Restore `$TEXT` once the 750 ms `"invalid"` message has elapsed.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        if let Some(until) = self.invalid_until {
            if now >= until {
                self.invalid_until = None;
                if !self.done {
                    self.form.set_text("$DTEXT", &self.text);
                }
            }
        }
        self.done
    }

    /// Process one UI event; returns `true` when the dialog is finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        self.tick_at(Instant::now());
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => self.cancel(),
            UiEvent::ContextMenu { window, .. } if window == hwnd => self.cancel(),
            UiEvent::Key { vk, .. } => match vk {
                // Added keyboard handling (the source has none; see module doc).
                VK_ESCAPE => self.cancel(),
                VK_RETURN => self.accept(),
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd && code == 0 => {
                match self.form.var_by_control_id(id) {
                    Some("$_OK") => self.accept(),
                    Some("$_NO") => self.cancel(),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Blocking modal loop; returns the same value as [`get_user_guid`].
    pub fn run(mut self) -> Option<String> {
        let parent = self.parent;
        let parent_alive = begin_modal(&self.form, parent);
        self.form.set_focus_var("$DUSERINPUT");
        let mut quit = false;
        loop {
            if self.done {
                break;
            }
            let now = Instant::now();
            self.tick_at(now);
            if self.done {
                break;
            }
            let timeout = match self.invalid_until {
                Some(until) => until
                    .saturating_duration_since(now)
                    .as_millis()
                    .clamp(1, 10) as u32,
                None => 10,
            };
            let (q, events) = crate::native::pump_shortcuts(&[VK_RETURN, VK_ESCAPE], timeout);
            if q {
                quit = true;
                break;
            }
            for event in events {
                if self.handle_event(event) {
                    break;
                }
            }
        }
        if quit && !self.done {
            self.cancel();
        }
        let result = self.result.take();
        drop(self);
        end_modal(parent, parent_alive);
        result
    }
}

/// Blocking `GETUSERGUID` (55898–55943): asks for a GUID in
/// `1400000000..=2100000000`; returns `None` on cancel.
pub fn get_user_guid(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &GetUserGuidOptions<'_>,
) -> Option<String> {
    match GetUserGuid::open(parent, lang, resources, options) {
        Ok(dialog) => dialog.run(),
        Err(error) => {
            eprintln!("warning: GETUSERGUID dialog could not be created: {error}");
            None
        }
    }
}
