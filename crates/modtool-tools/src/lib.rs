//! The helper programs of ModTool: `BeautifyXML.exe` (layout of every saved
//! file), the world map commands of `AssetFix.exe` and the parts of
//! `WatchDog.exe` that the program needs. Their C# sources are in
//! `_research/extracted/ilspy`. The programs passed files to each other in
//! fixed folders; here every function gets its paths, writes a file as a whole
//! and returns [`common::ToolsError`] instead of ending the program.

pub mod beautify;
pub mod common;
pub mod pretty;
pub mod watchdog;
pub mod worldmap;
pub mod xpath;
