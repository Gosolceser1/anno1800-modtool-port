//! Colours, backgrounds, lists and buttons as the original draws them.

use super::*;

/// Brush in the background colour of a window or of the window of a control.
pub(super) unsafe fn background_brush(hdc: HDC, window: HWND) -> HBRUSH {
    let window = unsafe { GetAncestor(window, GA_ROOT) } as isize;
    let color = BACKGROUNDS.with_borrow(|colors| colors.get(&window).copied());
    unsafe { color_brush(hdc, color.unwrap_or(0xFF_FF_FF)) as HBRUSH }
}

/// Fills a control with a colour. The brush belongs to the device context, so
/// it need not be freed.
pub(super) unsafe fn color_brush(hdc: HDC, color: u32) -> LRESULT {
    let color = rgb_to_colorref(color);
    unsafe {
        SetBkColor(hdc, color);
        SetDCBrushColor(hdc, color);
        GetStockObject(DC_BRUSH) as LRESULT
    }
}

pub(super) unsafe fn handle_ctlcolor(msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hwnd = lparam as HWND;
    let hdc = wparam as HDC;
    let info = |hwnd: HWND| PAINT.with(|paint| paint.borrow().get(&(hwnd as isize)).copied());
    // The field of a combo box has the colours of the combo box.
    let Some(info) = info(hwnd).or_else(|| info(unsafe { GetParent(hwnd) })) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    if let Some(fg) = info.fg {
        unsafe { SetTextColor(hdc, fg) };
    }
    match msg {
        WM_CTLCOLORSTATIC => match info.bg {
            PaintBg::Solid(color) => unsafe { color_brush(hdc, color) },
            PaintBg::Transparent | PaintBg::Default => {
                unsafe {
                    SetBkMode(hdc, 1 /* TRANSPARENT */)
                };
                if unsafe { paint_pictures_behind(hwnd, hdc) } {
                    return unsafe { GetStockObject(NULL_BRUSH) } as LRESULT;
                }
                if unsafe { fill_around_labels(hwnd, hdc) } {
                    return unsafe { GetStockObject(NULL_BRUSH) } as LRESULT;
                }
                unsafe { background_brush(hdc, hwnd) as LRESULT }
            }
        },
        WM_CTLCOLORBTN => match info.bg {
            PaintBg::Solid(color) => {
                unsafe {
                    SetBkMode(hdc, 2 /* OPAQUE */);
                    color_brush(hdc, color)
                }
            }
            // The corners of a button without a colour show the window.
            _ => unsafe { background_brush(hdc, hwnd) as LRESULT },
        },
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => match info.bg {
            PaintBg::Solid(color) => unsafe { color_brush(hdc, color) },
            _ => unsafe { GetStockObject(WHITE_BRUSH) as LRESULT },
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Draw the part of the form that lies behind a transparent label (window
/// colour plus the `Pic` controls created before it) into the label's DC, so
/// titles show the title bar picture instead of a box in the window colour.
/// Returns `false` when no picture is behind the control.
pub(super) unsafe fn paint_pictures_behind(hwnd: HWND, hdc: HDC) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_CHILD, GW_HWNDNEXT, GetDlgCtrlID};
    unsafe {
        let parent = GetParent(hwnd);
        let own_id = GetDlgCtrlID(hwnd);
        let mut own: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut own);
        let mut pictures = Vec::new();
        // Earlier controls (title bar buttons) stay visible through the label.
        let mut covered = Vec::new();
        let mut sibling = GetWindow(parent, GW_CHILD);
        while !sibling.is_null() {
            let sibling_id = GetDlgCtrlID(sibling);
            let info = PAINT.with(|paint| paint.borrow().get(&(sibling as isize)).copied());
            let is_picture = info.is_some_and(|info| info.kind == Kind::Pic);
            // The empty author label lies over short titles (67779): only its
            // colour is seen.
            let plain = info.and_then(|info| match info.bg {
                PaintBg::Solid(color) if info.kind == Kind::Label => Some(color),
                _ => None,
            });
            let plain = plain.filter(|_| GetWindowTextLengthW(sibling) == 0);
            if (is_picture || plain.is_some()) && IsWindowVisible(sibling) != 0 {
                let id = GetDlgCtrlID(sibling);
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(sibling, &mut rect);
                let overlaps = rect.left < own.right
                    && own.left < rect.right
                    && rect.top < own.bottom
                    && own.top < rect.bottom;
                let bitmap = match plain {
                    Some(_) => std::ptr::null_mut(),
                    None => SendMessageW(sibling, STM_GETIMAGE, 0, 0) as HBITMAP,
                };
                if id < own_id && overlaps && (plain.is_some() || !bitmap.is_null()) {
                    pictures.push((id, rect, bitmap, plain));
                }
            }
            let above = !is_picture && plain.is_none();
            if above && IsWindowVisible(sibling) != 0 && sibling_id < own_id {
                covered.push(sibling);
            }
            sibling = GetWindow(sibling, GW_HWNDNEXT);
        }
        if pictures.iter().all(|(.., plain)| plain.is_some()) {
            return false;
        }
        pictures.sort_by_key(|(id, ..)| *id);
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        let mut origin = POINT { x: 0, y: 0 };
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        for control in covered {
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(control, &mut rect);
            windows_sys::Win32::Graphics::Gdi::ExcludeClipRect(
                hdc,
                rect.left - origin.x,
                rect.top - origin.y,
                rect.right - origin.x,
                rect.bottom - origin.y,
            );
        }
        FillRect(hdc, &client, background_brush(hdc, hwnd));
        let memory = CreateCompatibleDC(hdc);
        for (_, rect, bitmap, plain) in pictures {
            if let Some(color) = plain {
                let area = RECT {
                    left: rect.left - origin.x,
                    top: rect.top - origin.y,
                    right: rect.right - origin.x,
                    bottom: rect.bottom - origin.y,
                };
                let brush = CreateSolidBrush(rgb_to_colorref(color));
                FillRect(hdc, &area, brush);
                DeleteObject(brush as HGDIOBJ);
                continue;
            }
            let mut info: BITMAP = std::mem::zeroed();
            GetObjectW(
                bitmap as HGDIOBJ,
                std::mem::size_of::<BITMAP>() as i32,
                (&raw mut info).cast(),
            );
            let old = SelectObject(memory, bitmap as HGDIOBJ);
            BitBlt(
                hdc,
                rect.left - origin.x,
                rect.top - origin.y,
                info.bmWidth.min(rect.right - rect.left),
                info.bmHeight.abs().min(rect.bottom - rect.top),
                memory,
                0,
                0,
                SRCCOPY,
            );
            SelectObject(memory, old);
        }
        DeleteDC(memory);
    }
    true
}

/// Two labels may overlap (`%` and `Income`, 62142 and 62153): the later one
/// does not wipe out the text of the earlier one. Fills the background of the
/// later label apart from the earlier ones; `false` when none is below it.
unsafe fn fill_around_labels(hwnd: HWND, hdc: HDC) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, ExcludeClipRect, IntersectRect, RestoreDC, SaveDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GW_HWNDPREV, GetDlgCtrlID};
    let is_label = |hwnd: HWND| {
        PAINT.with(|paint| {
            let paint = paint.borrow();
            paint
                .get(&(hwnd as isize))
                .is_some_and(|info| info.kind == Kind::Label)
        })
    };
    if !is_label(hwnd) {
        return false;
    }
    unsafe {
        let mut own: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut own);
        let mut below = Vec::new();
        for direction in [GW_HWNDPREV, GW_HWNDNEXT] {
            let mut sibling = GetWindow(hwnd, direction);
            while !sibling.is_null() {
                let mut rect: RECT = std::mem::zeroed();
                let mut common: RECT = std::mem::zeroed();
                GetWindowRect(sibling, &mut rect);
                if GetDlgCtrlID(sibling) < GetDlgCtrlID(hwnd)
                    && IntersectRect(&mut common, &rect, &own) != 0
                    && IsWindowVisible(sibling) != 0
                    && is_label(sibling)
                    && GetWindowTextLengthW(sibling) > 0
                {
                    below.push(common);
                }
                sibling = GetWindow(sibling, direction);
            }
        }
        if below.is_empty() {
            return false;
        }
        let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut origin);
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        let saved = SaveDC(hdc);
        for rect in below {
            ExcludeClipRect(
                hdc,
                rect.left - origin.x,
                rect.top - origin.y,
                rect.right - origin.x,
                rect.bottom - origin.y,
            );
        }
        FillRect(hdc, &client, background_brush(hdc, hwnd));
        RestoreDC(hdc, saved);
    }
    true
}

/// Background erase for top-level windows created by this crate.
pub(super) unsafe fn erase_background(hwnd: HWND, hdc: HDC) -> LRESULT {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rect);
        FillRect(hdc, &rect, background_brush(hdc, hwnd));
    }
    1
}

/// Answer a ListView `NM_CUSTOMDRAW` notification delivered to the parent
/// form's window procedure. Only controls with stored row colours take part:
/// `CDDS_PREPAINT` asks for item notifications (`CDRF_NOTIFYITEMDRAW`) and
/// `CDDS_ITEMPREPAINT` fills `clrTextBk` for coloured rows (`CDRF_NEWFONT`);
/// uncoloured rows and uncoloured ListViews return `CDRF_DODEFAULT` (0) and
/// draw exactly as before.
pub(super) unsafe fn handle_listview_custom_draw(lparam: LPARAM) -> LRESULT {
    let draw = lparam as *mut NMLVCUSTOMDRAW;
    if draw.is_null() {
        return CDRF_DODEFAULT as LRESULT;
    }
    let draw = unsafe { &mut *draw };
    let key = draw.nmcd.hdr.hwndFrom as isize;
    let has_colors = LISTVIEW_COLORS.with(|colors| {
        colors
            .borrow()
            .get(&key)
            .is_some_and(|state| !state.rows.is_empty())
    });
    if !has_colors && !strong_rows::has(draw.nmcd.hdr.hwndFrom) {
        return CDRF_DODEFAULT as LRESULT;
    }
    match draw.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
        CDDS_ITEMPREPAINT => {
            let row = list_order::row_at(draw.nmcd.hdr.hwndFrom, draw.nmcd.dwItemSpec);
            let rgb = LISTVIEW_COLORS.with(|colors| {
                colors
                    .borrow()
                    .get(&key)
                    .and_then(|state| state.rows.get(&row).copied())
            });
            if let Some(color) = rgb {
                draw.clrTextBk = rgb_to_colorref(color);
            }
            if strong_rows::prepare(draw) || rgb.is_some() {
                CDRF_NEWFONT as LRESULT
            } else {
                CDRF_DODEFAULT as LRESULT
            }
        }
        _ => CDRF_DODEFAULT as LRESULT,
    }
}

/// Border colour AutoIt draws around a push button that has a background
/// colour (`GUICtrlSetBkColor`).
pub(super) const COLOR_BUTTON_BORDER: u32 = 0x00_3C_74;

/// Paint a push button with an explicit background colour the way AutoIt does:
/// a rounded dark blue frame filled with the colour. Bitmap buttons and
/// buttons without a colour keep the themed drawing (`None`).
pub(super) unsafe fn handle_button_custom_draw(lparam: LPARAM) -> Option<LRESULT> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreatePen, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawFocusRect, DrawTextW, PS_SOLID,
        RoundRect,
    };
    use windows_sys::Win32::UI::Controls::{
        CDDS_PREERASE, CDIS_DISABLED, CDIS_FOCUS, CDIS_SELECTED, CDRF_SKIPDEFAULT,
    };
    let draw = unsafe { &*(lparam as *const NMCUSTOMDRAW) };
    let hwnd = draw.hdr.hwndFrom;
    let info = PAINT.with(|paint| paint.borrow().get(&(hwnd as isize)).copied())?;
    let PaintBg::Solid(color) = info.bg else {
        return None;
    };
    if info.kind != Kind::Button || unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) } != 0 {
        return None;
    }
    if draw.dwDrawStage != CDDS_PREERASE && draw.dwDrawStage != CDDS_PREPAINT {
        return Some(CDRF_DODEFAULT as LRESULT);
    }
    let hdc = draw.hdc;
    let mut rect = draw.rc;
    unsafe {
        FillRect(hdc, &rect, background_brush(hdc, hwnd));
        let grey = windows_sys::Win32::Graphics::Gdi::GetSysColor(17 /* COLOR_GRAYTEXT */);
        let disabled = draw.uItemState & CDIS_DISABLED != 0;
        // A disabled button has a grey frame, measured in the original.
        let border = if disabled {
            grey
        } else {
            rgb_to_colorref(COLOR_BUTTON_BORDER)
        };
        let pen = CreatePen(PS_SOLID, 1, border);
        let brush = CreateSolidBrush(rgb_to_colorref(color));
        let old_pen = SelectObject(hdc, pen as HGDIOBJ);
        let old_brush = SelectObject(hdc, brush as HGDIOBJ);
        RoundRect(
            hdc,
            rect.left + 1,
            rect.top + 1,
            rect.right - 1,
            rect.bottom - 1,
            6,
            6,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);

        let length = GetWindowTextLengthW(hwnd);
        let mut text = vec![0u16; length as usize + 1];
        let length = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
        let font = SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0) as HGDIOBJ;
        let old_font = SelectObject(hdc, font);
        SetBkMode(hdc, 1 /* TRANSPARENT */);
        SetTextColor(hdc, if disabled { grey } else { info.fg.unwrap_or(0) });
        if draw.uItemState & CDIS_SELECTED != 0 {
            rect.left += 1;
            rect.top += 1;
            rect.right += 1;
            rect.bottom += 1;
        }
        DrawTextW(
            hdc,
            text.as_ptr(),
            length,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old_font);
        if draw.uItemState & CDIS_FOCUS != 0 {
            let mut focus = draw.rc;
            focus.left += 3;
            focus.top += 3;
            focus.right -= 3;
            focus.bottom -= 3;
            DrawFocusRect(hdc, &focus);
        }
    }
    Some(CDRF_SKIPDEFAULT as LRESULT)
}
