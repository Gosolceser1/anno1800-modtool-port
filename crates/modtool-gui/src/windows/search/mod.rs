//! `FILTERXML` (70818): find objects by a value in their XML.

mod presets;
pub(crate) mod query;
mod window;

use windows_sys::Win32::Foundation::HWND;

use crate::editors::object_icon::IconContext;

/// How the search ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterXmlResult {
    /// `LOADOBJECT` this GUID (71137).
    OpenAsset(String),
    /// `IMPORTOBJECT` (71105)
    ImportObject,
    Cancelled,
}

/// Show the search window; the caller loads what it returns.
pub fn find_by_xml(parent: HWND, icons: &IconContext<'_>) -> FilterXmlResult {
    match window::FilterWindow::open(parent, *icons) {
        Ok(window) => crate::ui::tool_dialog::run(window, parent, icons.resources).result,
        Err(error) => {
            crate::ui::native::message_box(parent, &error, "ModTool", 0x10);
            FilterXmlResult::Cancelled
        }
    }
}
