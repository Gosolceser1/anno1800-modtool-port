//! The portraits that an `assets.xml` lists, found without holding the file
//! in memory: it has some hundred megabytes and 89 portraits.

use std::collections::HashMap;
use std::io::{ErrorKind, Read};

/// What every Portrait asset begins with, and what every asset ends with.
const BEGINS: &str = "<Template>Portrait</Template>";
const ENDS: &str = "</Asset>";
/// How much of the file is read at a time.
pub(super) const PIECE: usize = 1 << 20;
/// An asset that has not ended after so much is none: the portraits of the
/// game have some 3000 bytes each.
const LONGEST: usize = 8 << 20;

/// Where `wanted` begins in `text`. The text is searched as what it is, a
/// text: the parts of it that are no UTF-8 cannot belong to `wanted`, which
/// has only plain letters and signs.
fn find(text: &[u8], wanted: &str) -> Option<usize> {
    let mut before = 0;
    for part in text.utf8_chunks() {
        if let Some(at) = part.valid().find(wanted) {
            return Some(before + at);
        }
        before += part.valid().len() + part.invalid().len();
    }
    None
}

/// The model file of every portrait in the `assets.xml` that `file` gives, by
/// its GUID. `piece` bytes are read at a time; only what is left of an asset
/// that goes on in the next piece is kept.
pub(super) fn models(mut file: impl Read, piece: usize) -> std::io::Result<HashMap<i64, String>> {
    let mut found = HashMap::new();
    let mut take = |asset: &[u8]| {
        let (all, _) = anno_portrait::assets::portraits(&String::from_utf8_lossy(asset));
        found.extend(all.into_iter().map(|own| (own.guid, own.cfg)));
    };
    // What is kept of the pieces before, and the piece that was read last.
    let mut held: Vec<u8> = Vec::new();
    loop {
        let kept = held.len();
        held.resize(kept + piece.max(1), 0);
        let read = loop {
            match file.read(&mut held[kept..]) {
                Err(why) if why.kind() == ErrorKind::Interrupted => {}
                read => break read?,
            }
        };
        held.truncate(kept + read);
        let ended = read == 0;
        // How much of what is held is done with.
        let mut done = 0;
        loop {
            let Some(begins) = find(&held[done..], BEGINS).map(|at| done + at) else {
                // No portrait begins here; the last bytes may be the
                // beginning of one that goes on in the next piece.
                done = done.max(held.len().saturating_sub(BEGINS.len() - 1));
                break;
            };
            let ends = find(&held[begins..], ENDS).map(|at| begins + at + ENDS.len());
            match ends {
                Some(ends) => {
                    take(&held[begins..ends]);
                    done = ends;
                }
                // It goes on in the next piece.
                None if !ended && held.len() - begins < LONGEST => {
                    done = begins;
                    break;
                }
                // The file ends inside it, or it is no asset at all.
                None => {
                    take(&held[begins..]);
                    done = held.len();
                    break;
                }
            }
        }
        held.drain(..done);
        if ended {
            return Ok(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(template: &str, guid: &str, name: &str, model: &str) -> String {
        format!(
            "<Asset>\n  <Template>{template}</Template>\n  <Values><Standard><GUID>{guid}</GUID>\
             <Name>{name}</Name></Standard>\n  <Object><Variations><Item><Filename>{model}\
             </Filename></Item></Variations></Object></Values>\n</Asset>\n"
        )
    }

    /// Four portraits among other assets, with signs of several bytes.
    fn text() -> String {
        let mut text = String::from("<AssetList><Assets>\n");
        text += &asset("Profile", "1", "a profile", "data/no.cfg");
        text += &asset("Portrait", "101825", "Bäuerin → farmer", "data/farmer.cfg");
        text += &asset("Portrait", "112795", "explorer", "data/dlc03/explorer.cfg");
        text += &asset(
            "FarmBuilding",
            "1010262",
            "Getreidefarm «1»",
            "data/farm.cfg",
        );
        // One without a model is left out, as the viewer leaves it out.
        text += "<Asset><Template>Portrait</Template><Values><Standard><GUID>5</GUID>\
                 </Standard></Values></Asset>";
        text += &asset("Portrait", "114620", "elder", "data/dlc06/elder.cfg");
        text += &asset("Portrait", "132104", "Kapitän", "data/dlc07/captain.cfg");
        text + "</Assets></AssetList>"
    }

    fn expected() -> HashMap<i64, String> {
        let all = [
            (101_825, "data/farmer.cfg"),
            (112_795, "data/dlc03/explorer.cfg"),
            (114_620, "data/dlc06/elder.cfg"),
            (132_104, "data/dlc07/captain.cfg"),
        ];
        all.map(|(guid, model)| (guid, model.to_owned())).into()
    }

    #[test]
    fn an_asset_that_lies_across_two_pieces_is_found() {
        let text = text();
        // With these piece sizes every asset, every tag and every sign of
        // several bytes is cut somewhere.
        for piece in [1, 2, 3, 5, 7, 16, 29, 64, 100, 1000, PIECE] {
            let found = models(text.as_bytes(), piece).expect("a text in memory is read");
            assert_eq!(found, expected(), "read {piece} bytes at a time");
        }
    }

    #[test]
    fn a_file_that_ends_inside_a_portrait_gives_what_it_has() {
        let text = text();
        let cut = text.rfind("</Asset>").expect("the last asset");
        for piece in [1, 7, 64, PIECE] {
            let found = models(&text.as_bytes()[..cut], piece).expect("read");
            assert_eq!(found, expected(), "read {piece} bytes at a time");
        }
        assert!(models(&b""[..], 7).expect("read").is_empty());
    }

    #[test]
    fn bytes_that_are_no_text_hide_no_portrait() {
        let mut bytes = vec![0xFF, 0xFE, 0x80];
        bytes.extend(asset("Portrait", "7", "one", "data/a.cfg").bytes());
        bytes.extend([0xC3]); // the first half of a sign
        bytes.extend(asset("Portrait", "8", "two", "data/b.cfg").bytes());
        for piece in [1, 4, 33, PIECE] {
            let found = models(&bytes[..], piece).expect("read");
            let all = [(7, "data/a.cfg"), (8, "data/b.cfg")];
            let expected: HashMap<i64, String> =
                all.map(|(guid, model)| (guid, model.to_owned())).into();
            assert_eq!(found, expected, "read {piece} bytes at a time");
        }
    }

    /// The time and the memory that the portraits of the real file cost, read
    /// as a whole (`MODTOOL_LIVE_PORTRAITS_LIST=whole`, as it was done before)
    /// and in pieces. Each way is run in a process of its own, so that the
    /// most memory the process ever had is that way's.
    #[test]
    fn the_portraits_of_the_real_file_are_all_found() {
        let Some(file) = std::env::var_os("MODTOOL_ASSETS_XML") else {
            eprintln!("SKIP: MODTOOL_ASSETS_XML names no file");
            return;
        };
        let whole = std::env::var("MODTOOL_LIVE_PORTRAITS_LIST").is_ok_and(|way| way == "whole");
        let memory = super::super::measure::memory_megabytes;
        let (before, begins) = (memory(), std::time::Instant::now());
        let found = if whole {
            let text = std::fs::read(&file).expect("the file is read");
            let (all, _) = anno_portrait::assets::portraits(&String::from_utf8_lossy(&text));
            all.into_iter().map(|own| (own.guid, own.cfg)).collect()
        } else {
            models(std::fs::File::open(&file).expect("the file"), PIECE).expect("read")
        };
        let (took, after) = (begins.elapsed(), memory());
        eprintln!(
            "live portrait: {} portraits listed {} in {took:?}; memory {:.0} MB before, {:.0} MB \
             after, {:.0} MB at most",
            found.len(),
            if whole {
                "from the whole file"
            } else {
                "in pieces"
            },
            before.0,
            after.0,
            after.1
        );
        assert_eq!(found.len(), 89, "the game of 2026 has 89 portraits");
        assert_eq!(
            found.get(&132_104).map(String::as_str),
            Some("data/dlc07/graphics/portraits/narrative/trader_captain/trader_captain.cfg")
        );
    }
}
