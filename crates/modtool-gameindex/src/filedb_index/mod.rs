//! Streaming reader for the Anno 1800 `maindata/file.db` archive index
//! (FileDB v3), the VFS resolution built on it, and the byte reader for
//! entries it points at.
//!
//! # Confirmed file layout (installed 5.5 build)
//!
//! `maindata/file.db` is 589,185,296 bytes and a FileDB **v3** document. Its
//! node stream starts at offset 0 and ends at the tag dictionary; the last 24
//! bytes are the footer:
//!
//! ```text
//! -24  u32  reserved (0)
//! -20  u32  node count including the implicit root (6,650,774)
//! -16  u32  tag dictionary offset (589,185,016)
//! -12  u32  attribute dictionary offset (589,185,104)
//!  -8  u32  8 (meaning not decoded in the reference; kept verbatim)
//!  -4  i32  v3 sentinel 0xFFFFFFFD (-3)
//! ```
//!
//! Every chunk is `u32 payload_size, u32 id`, followed by `payload_size`
//! bytes of payload padded to an 8-byte boundary (`(size + 7) & !7`). Tags
//! and END chunks carry no payload; `id == 0` closes one level, `id == 1` is
//! the implicit `None` container and `id >= 0x8000` is an attribute.
//!
//! The 1800 document is a real tree (117's `file_h.db` is flat):
//!
//! ```text
//! ArchiveMap
//!   FileTree
//!     PathMap
//!       (KEY dir-name, None { PathMap*, FileMap* })*
//!     FileMap
//!       (KEY file-name, None { attributes })*
//!   FileTree END
//!   ArchiveFiles
//!     (None { KEY "maindata/<archive>.rda", KEY 0x00 })*
//!   ArchiveFiles END
//!   LastArchiveFile (UTF-16LE attribute)
//!   ResidentBuffers
//!     (None { Size u32, Buffer bytes })*
//!   ResidentBuffers END
//! ArchiveMap END
//! (root END)
//! ```
//!
//! The 1800 `0x8000` key is the **UTF-16 file or directory name**; unlike
//! 117's flat FileMap there is no FNV-1a64 hash. Attribute IDs are resolved
//! **by name** from the attribute dictionary because the IDs are not in name
//! order (`Flags` is 0x8003 while `UncompressedSize` is 0x8006).
//!
//! # Confirmed content (installed 5.5 build)
//!
//! * 442,067 live records + 606,849 tombstones (`Flags & 8`) = 1,048,916
//!   `FileName` records; 0 duplicate paths.
//! * Flags: 0 on 436,094 live records, 1 (compressed) on 695, 4 (resident)
//!   on 5,278, 8 (deleted) on 606,849. No `Flags & 2` (encrypted) records.
//! * 38 archives in `ArchiveFiles` order `data0..data33`, `de_de0`, `en_us0`,
//!   `fr_fr0`, `ru_ru0`; `LastArchiveFile = maindata/ru_ru0.rda`.
//! * 4 resident buffers holding 5,278 records (2,910 `.ifo`, 1,866 `.cfg`,
//!   497 `.fc`, 5 `.bfg`).
//! * 695 compressed `.a7m|gamedata.data` / `.a7t|gamedata.data` /
//!   `|rd3d.data` member records. Their `Position` is an absolute offset in
//!   the outer archive, already at the zlib stream (`78 01`); the
//!   `.a7m`/`.a7t` container itself is a separate stored record.
//! * 32 live records have no position and zero sizes (e.g. some Python/Lua
//!   stub files); strict VFS lookup (`CompressedSize != 0 && UncompressedSize
//!   != 0`) rejects them. 5,384 live records omit `ArchiveFileIndex` and
//!   therefore belong to archive 0 (`data0.rda`).
//! * MD5 of the file is `4e72cc883480ea26b719089537dd6981`.
//!
//! `modtool_formats::filedb::FileDbDocument` would materialise all 6.65M
//! nodes (and copies every name and payload); the reference reader avoids a
//! DOM and the `maindata/file.db` parser here streams chunks from a
//! `BufReader`, keeping only the 1,048,916 records that callers need. The
//! formats crate is still reused for `detect_version`, the RDA flag
//! constants, the recovered XOR stream and the archive load order.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use globset::GlobBuilder;
use modtool_formats::filedb::{FileDbVersion, detect_version};
use modtool_formats::game::{GameError, archive_load_order};
use modtool_formats::rda::{
    FLAG_COMPRESSED, FLAG_DELETED, FLAG_ENCRYPTED, FLAG_MEMORY_RESIDENT, decrypt_lcg,
};
use serde::Serialize;
use thiserror::Error;

mod index;
mod parser;
mod reader;
mod records;
mod reference;

pub use index::*;
use parser::*;
pub use records::*;
pub use reference::*;

/// The implicit `None` tag id used by file.db (never in a dictionary).
const NONE_TAG_ID: u16 = 1;
/// The implicit node-key attribute id (never in a dictionary).
const KEY_ATTRIBUTE_ID: u16 = 0x8000;
/// XOR stream seed recovered for `Flags & 2` (no shipped 1800 record uses it).
const XOR_SEED: u32 = 0x71c7_1c71;
/// Upper bound for dictionaries and attribute payloads, to fail cleanly on
/// garbage instead of trying to allocate absurd sizes.
const MAX_DICTIONARY_ENTRIES: u32 = 65_536;
const MAX_ATTRIBUTE_BYTES: u64 = 16 << 20;
