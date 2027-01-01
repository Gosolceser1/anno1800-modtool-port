//! Anno 117: the file with what a player set for their account, below their documents, and the
//! language of the texts that it names. It is only read.
//!
//! PROVEN (Anno117.exe, read 2026-12-27; docs/anno117/engine/data-loading-speed.md, 7a):
//! - The file is `<documents>/Anno 117 - Pax Romana/accounts/<account>/accountdata.a8s`:
//!   0x143214560 takes the name of the game and that of the account, 0x143214830 puts `accounts`
//!   between them, 0x14ecc93d0 names the file and 0x143113d00 its ending. It is a tag file as the
//!   archives have them (`filedb`), with the mark of the newest layout.
//! - The language manager begins with the language of the platform (0x14d9d43a0 asks
//!   0x142decd00, which asks the platform for its locale). It saves three numbers in the file
//!   (0x142deb7e0): that one as `SelectedFirstPartyLanguage`, and those of the texts and of the
//!   speech, which the player can change, as `TextLanguage` and `AudioLanguage`. When it reads
//!   the file it takes these two only while the platform still has the language that the file
//!   names (0x142deb86a); else it stays with the platform's.
//! - 0x142e57650 goes into the tag of such a number, and 0x14d9d2110 reads its attribute `id`: a
//!   number that stands for a language in a list of twelve (0x145657808). The place of the
//!   number in that list is the language, in the order of the names (0x145657830,
//!   `language_117`). A number below 0 or one that the list does not have names none
//!   (0x14d9d21a5, 0x14d9d21c1 write 0xFFFF; read again by `checks` 2026-12-27), which the start mends, see below.
//! - A language that the player may not have is mended at the start: 0x142f79450 asks
//!   0x142dec510 and takes the first that they may have (0x142dec880).
//!
//! The viewer's own, for what only the running game knows:
//! - The account is that of who is signed in (0x1432145b6). Of several accounts the file that
//!   was written last is taken.
//! - The language of the platform is not known here, so `TextLanguage` counts as the game saved
//!   it last. Where the platform got another language since then, the game shows that one from
//!   its next start, and the file says so after it.
//!
//! Left out: two older ways to write the number, which 0x142e57650 tries after `id` (a tag
//! `value`, 0x142deb3f5, and a name, 0x142deafe0); the language that a script fixes (+0x46),
//! which is not in the file; whether the player may have the language (0x142dec510).
use std::fs;
use std::path::{Path, PathBuf};

use crate::filedb::{self, Entry, Held};
use crate::language::target;
use crate::program::Program;

/// `lea r8, [rbx+42h]`, the language of the texts; two more; `lea rax, [the name of its tag]`;
/// `mov dword ptr [rbp-40h], ..`
const KEY: (u64, &str) =
    (0x1_42DE_B873, "4c 8d 43 42 89 45 c4 48 8d 55 e0 48 8d 05 ?? ?? ?? ?? c7 45 c0");
/// The same for `lea r8, [rbx+44h]`, the language of the speech.
const SPEECH: (u64, &str) =
    (0x1_42DE_B8BD, "4c 8d 43 44 89 45 c4 48 8d 55 e0 48 8d 05 ?? ?? ?? ?? c7 45 c0");
/// `lea r14, [numbers]`; four more; `cmp di, the last language`; `ja`;
/// `movzx r9d, word ptr [r14+rdi*2]`; `cmp byte ptr [rdx+40h], 0`; `je`;
/// `lea rax, [the name of the attribute]`
const NUMBERS: (u64, &str) = (
    0x1_4D9D_2129,
    "4c 8d 35 ?? ?? ?? ?? bb ff ff ff ff 4c 89 c6 49 89 d2 44 0f b7 cb 66 83 ff ?? 77 05 \
     45 0f b7 0c 7e 80 7a 40 00 74 ?? 48 8d 05 ?? ?? ?? ??",
);
/// Each: `mov r8d, letters`; `lea rdx, [text]`; `lea rcx, [rbp+..]`; `call`.
const GAME: (u64, &str) = (0x1_4321_459F, "41 b8 15 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d ef e8");
const ACCOUNTS: (u64, &str) =
    (0x1_4321_489E, "41 b8 08 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d c7 e8");
const NAME: (u64, &str) = (0x1_4ECC_9409, "41 b8 0b 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d bf e8");
const ENDING: (u64, &str) =
    (0x1_4311_3DF1, "41 b8 04 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4d 90 e8");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// Where the accounts are below the documents.
    folder: PathBuf,
    /// How the file of each is called.
    file: String,
    /// The tag with the language of the texts, and the attribute with its number.
    key: [String; 2],
    /// The tag with the language of the speech; None: NOT FOUND.
    speech: Option<String>,
    /// The number that stands for each language, in the order of their names.
    numbers: Vec<u16>,
}

impl Account {
    pub(crate) fn read(program: &Program) -> Option<Self> {
        let wide = |(at, code): (u64, &str)| {
            let (at, code) = program.located(at, code)?;
            let text = program.wide_text(target(at, &code, 13)?)?;
            // As many letters as the instruction hands over.
            let letters: Vec<u16> = text.encode_utf16().take(code[2].into()).collect();
            String::from_utf16(&letters).ok()
        };
        let (at, code) = program.located(KEY.0, KEY.1)?;
        let tag = program.text(target(at, &code, 18)?)?;
        let speech = program.located(SPEECH.0, SPEECH.1);
        let speech = speech.and_then(|(at, code)| program.text(target(at, &code, 18)?));
        let (at, code) = program.located(NUMBERS.0, NUMBERS.1)?;
        let (list, last) = (target(at, &code, 7)?, u64::from(code[25]));
        let number = |id| Some(u16::from_le_bytes(program.exactly(list + 2 * id)?));
        Some(Self {
            folder: [wide(GAME)?, wide(ACCOUNTS)?].iter().collect(),
            file: wide(NAME)? + &wide(ENDING)?,
            key: [tag, program.text(target(at, &code, 46)?)?],
            speech,
            numbers: (0..=last).map(number).collect::<Option<_>>()?,
        })
    }

    /// For how many languages it has a number.
    pub(crate) fn languages(&self) -> usize {
        self.numbers.len()
    }

    /// Where the accounts are below the documents, and how the file of each is called.
    pub(crate) fn names(&self) -> (&Path, &str) {
        (&self.folder, &self.file)
    }

    /// Where the accounts are below the *documents*.
    pub fn place(&self, documents: &Path) -> PathBuf {
        documents.join(&self.folder)
    }

    /// The files of all accounts below the *documents*, the one that was written last first.
    pub fn files(&self, documents: &Path) -> Vec<PathBuf> {
        let all = fs::read_dir(self.place(documents)).into_iter().flatten().flatten();
        let mut found: Vec<_> = all
            .map(|own| own.path().join(&self.file))
            .filter_map(|own| Some((fs::metadata(&own).ok()?.modified().ok()?, own)))
            .collect();
        found.sort_by(|one, other| other.cmp(one));
        found.into_iter().map(|own| own.1).collect()
    }

    /// The place of the language of the texts among the names, as the bytes of such a *file*
    /// have it. None: they are no tag file. Some(None): it names none, or more than one.
    pub fn language(&self, file: &[u8]) -> Option<Option<usize>> {
        self.named(file, &self.key[0])
    }

    /// The same for the language of the speech. None also: its tag was NOT FOUND in the exe.
    pub fn speech(&self, file: &[u8]) -> Option<Option<usize>> {
        self.named(file, self.speech.as_ref()?)
    }

    fn named(&self, file: &[u8], tag: &str) -> Option<Option<usize>> {
        let all = filedb::read(file)?;
        let number = &self.key[1];
        let mut found = Vec::new();
        tags(&all, tag, &mut found);
        let &[own] = &found[..] else { return Some(None) };
        let own = filedb::bytes(own, number).and_then(|own| own.try_into().ok());
        let own = own.and_then(|own| u16::try_from(i16::from_le_bytes(own)).ok());
        Some(own.and_then(|own| self.numbers.iter().position(|&number| number == own)))
    }
}

/// All tags of that *name* in the tree. The game asks the tag of its language manager for the
/// one (0x142e57650); the file that was looked at has no other of that name.
fn tags<'t, 'a>(nodes: &'t [Entry<'a>], name: &str, found: &mut Vec<&'t [Entry<'a>]>) {
    for one in nodes {
        if let Held::Nodes(own) = &one.held {
            if one.name == name {
                found.push(own);
            }
            tags(own, name, found);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tag file as the game writes it: `Game > Languages > Texts > number`, with each of the
    /// *numbers* in two bytes in a tag `Texts` of its own.
    pub(crate) fn file(numbers: &[i16]) -> Vec<u8> {
        let node = |size: u32, number: u32| [size.to_le_bytes(), number.to_le_bytes()].concat();
        let mut data = [node(0, 2), node(0, 3)].concat();
        for number in numbers {
            let held = [number.to_le_bytes().to_vec(), vec![0; 6]].concat();
            data.extend([node(0, 4), node(2, 0x8001), held, node(0, 0)].concat());
        }
        if numbers.is_empty() {
            data.extend([node(0, 4), node(0, 0)].concat());
        }
        data.extend([node(0, 0), node(0, 0)].concat());
        let tags = data.len() as u32;
        let names = b"Game\0Languages\0Texts\0";
        data.extend([&3_u32.to_le_bytes()[..], &[2, 0, 3, 0, 4, 0], names].concat());
        let attributes = data.len() as u32;
        data.extend([&1_u32.to_le_bytes()[..], &[1, 0x80], b"number\0"].concat());
        data.extend([tags.to_le_bytes(), attributes.to_le_bytes()].concat());
        data.extend([8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff]);
        data
    }

    pub(crate) fn account() -> Account {
        Account {
            folder: "Game/accounts".into(),
            file: "data.file".into(),
            key: ["Texts", "number"].map(String::from),
            speech: Some("Texts".into()),
            numbers: vec![0, 5, 4],
        }
    }

    #[test]
    fn the_number_of_the_file_is_looked_up_in_the_list() {
        let own = account();
        let of = |numbers: &[i16]| own.language(&file(numbers));
        assert_eq!([of(&[0]), of(&[5]), of(&[4])], [0, 1, 2].map(|own| Some(Some(own))));
        // A number that the list does not have, one below 0, none at all and two say nothing.
        assert_eq!([of(&[1]), of(&[-1]), of(&[]), of(&[5, 5])], [Some(None); 4]);
        assert_eq!(own.language(b"no tag file"), None);
        // The speech has a tag of its own.
        assert_eq!(own.speech(&file(&[5])), Some(Some(1)));
        let other = Account { speech: Some("Speech".into()), ..account() };
        assert_eq!(other.speech(&file(&[5])), Some(None));
        assert_eq!(Account { speech: None, ..other }.speech(&file(&[5])), None);
    }

    #[test]
    fn the_account_that_was_written_last_comes_first() {
        let documents = std::env::temp_dir().join(format!("anno_account_{}", std::process::id()));
        let own = account();
        let folder = documents.join(&own.folder);
        for (name, age) in [("first", 60), ("second", 10), ("empty", 0)] {
            fs::create_dir_all(folder.join(name)).unwrap();
            if name != "empty" {
                let path = folder.join(name).join(&own.file);
                fs::write(&path, file(&[5])).unwrap();
                let then = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
                fs::File::options().write(true).open(&path).unwrap().set_modified(then).unwrap();
            }
        }
        let found = own.files(&documents);
        fs::remove_dir_all(&documents).unwrap();
        let name = |own: &PathBuf| own.parent().unwrap().file_name().unwrap().to_owned();
        assert_eq!(found.iter().map(name).collect::<Vec<_>>(), ["second", "first"]);
        assert!(own.files(&documents).is_empty());
    }

    /// The names and numbers that 0x142deb7e0, 0x14d9d2110 and the four that name the file have.
    #[test]
    #[ignore = "needs the games"]
    fn the_account_of_anno_117() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = crate::game::Game::open(folder.as_ref()).unwrap();
            let own = Account::read(&Program::open(&game.exe()).unwrap());
            println!("ACCOUNT {:?}: {own:?}", game.which);
            if game.which != crate::game::Which::Anno117 {
                continue;
            }
            let own = own.unwrap();
            let all = crate::language::Languages::read(&game).unwrap();
            assert_eq!(own.numbers.len(), all.names.len());
            let mut numbers = own.numbers.clone();
            numbers.sort_unstable();
            numbers.dedup();
            assert_eq!(numbers.len(), all.names.len(), "two languages with one number");
            assert!(own.folder.ends_with("accounts") && own.file.contains('.'));
            assert!(own.key.iter().all(|own| !own.is_empty()));
            assert!(own.speech.is_some_and(|speech| !speech.is_empty() && speech != own.key[0]));
        }
    }
}
