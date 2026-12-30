//! Reads the game's folder from the registry (`RegRead`, 55274).

use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

use crate::ui::native::wide;

/// A text below `HKEY_LOCAL_MACHINE`.
pub(super) fn read_text(key: &str, value: &str) -> Option<String> {
    let key = wide(key.strip_prefix("HKEY_LOCAL_MACHINE\\")?);
    let value = wide(value);
    let mut text = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&text) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let text = String::from_utf16_lossy(text.split(|&unit| unit == 0).next()?);
    (status == 0 && !text.trim().is_empty()).then(|| text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::read_text;

    #[test]
    fn a_text_of_the_registry_is_read() {
        let key = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(read_text(key, "ProductName").is_some());
        assert_eq!(read_text(key, "NoSuchValue"), None);
        assert_eq!(read_text(r"HKEY_CURRENT_USER\Software", "x"), None);
    }
}
