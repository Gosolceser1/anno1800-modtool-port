use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use modtool_formats::dds::decode_dds_png;

fn files_with_extension(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension() == Some(OsStr::new(extension)) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn bundled_dds_textures_decode_to_png_in_pure_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    if !root.is_dir() {
        eprintln!("skipping DDS fixture test: ModTool 5.5 distribution not present");
        return;
    }
    let files = files_with_extension(&root, "dds");
    assert_eq!(files.len(), 8);
    for path in &files {
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..4], b"DDS ");
        let height = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let width = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        let png = decode_dds_png(&bytes, 0).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{}", path.display());
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (width, height), "{}", path.display());
        assert!(
            image.pixels().any(|pixel| pixel.0[3] != 0),
            "{}",
            path.display()
        );
    }
}
