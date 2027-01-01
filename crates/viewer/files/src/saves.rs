//! Where a game keeps the saved games of its player, and which there are. Files are only read.
//!
//! Both games keep them below `<documents>/<the game>/accounts/<account>`, in folders of the
//! player's profiles, with one ending for every save; the names come from the exe of each game.
//! What each name is for there, and what we take it for:
//! - Anno 1800, 0x140a70e20 puts the folder of an account together: the game's own folder,
//!   `accounts`, the account. We go through all accounts below it.
//! - Anno 1800, 0x140a70cd0 names the file of the account itself, `accountdata` and the ending
//!   that the saves have too. It is no save, so we leave it out.
//! - Anno 117: `account_117` reads the same names. There 0x1431143f0 makes the list of the saves:
//!   it looks through that folder and all below it for files with this ending.
//!
//! Found again by the texts `accounts` and `accountdata`. A save is told by its name and its time;
//! what stands in it, `layouts::saved` reads: 0.1 to 1 second for each, so not in a window's thread.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::account_117::Account;
use crate::game::{Game, Which};
use crate::language::target;
use crate::program::Program;
use crate::quality::folder_1800;

/// `mov r8d, letters`; `lea rdx, [accounts]`; `lea rcx, [rsp+28h]`; `call`
const ACCOUNTS: (u64, &str) =
    (0x1_40A7_0F5E, "41 b8 08 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 28 e8");
/// `mov r8d, letters`; `lea rdx, [accountdata]`; `mov rcx, rbx`; `call`; the same for the ending.
const FILE: (u64, &str) = (
    0x1_40A7_0CFF,
    "41 b8 0b 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8b cb e8 ?? ?? ?? ?? \
     41 b8 04 00 00 00 48 8d 15 ?? ?? ?? ?? 48 8b cb e8",
);
/// Folders in folders, of an account and of a profile; no more are looked into, for a link that
/// leads back would have no end. Ours: the games name no number.
const DEEPEST: usize = 4;

/// The names that lead to the saves of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saves {
    /// The accounts below the documents.
    folder: PathBuf,
    /// The file of an account itself.
    account: String,
    /// With its dot.
    ending: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub file: PathBuf,
    /// As the player called it, or the game: "Autosave 0".
    pub name: String,
    pub written: SystemTime,
    pub size: u64,
}

impl Saves {
    /// None: NOT FOUND, one of the names is not where it was in the exe.
    pub fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        match game.which {
            Which::Anno1800 => Self::of_1800(&program),
            Which::Anno117 => {
                let own = Account::read(&program)?;
                let (folder, account) = own.names();
                Self::new(folder.into(), account.into())
            }
        }
    }

    fn of_1800(program: &Program) -> Option<Self> {
        let accounts = program.located(ACCOUNTS.0, ACCOUNTS.1)?;
        let file = program.located(FILE.0, FILE.1)?;
        let text = |(at, code): &(u64, Vec<u8>), end| program.wide_text(target(*at, code, end)?);
        let folder = [folder_1800(program)?, text(&accounts, 13)?].iter().collect();
        Self::new(folder, text(&file, 13)? + &text(&file, 34)?)
    }

    fn new(folder: PathBuf, account: String) -> Option<Self> {
        let ending = account.get(account.rfind('.')?..)?.to_owned();
        Some(Self { folder, account, ending })
    }

    /// Where they are below the *documents*, to say it when there are none.
    pub fn place(&self, documents: &Path) -> PathBuf {
        documents.join(&self.folder)
    }

    /// All saves below the *documents*, the one that was written last first.
    pub fn all(&self, documents: &Path) -> Vec<Save> {
        let mut found = Vec::new();
        self.visit(&self.place(documents), 0, &mut found);
        found.sort_by(|one, other| (other.written, &one.file).cmp(&(one.written, &other.file)));
        found
    }

    fn visit(&self, folder: &Path, depth: usize, found: &mut Vec<Save>) {
        for own in fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = own.path();
            // Follows no link; the metadata of a file in the cloud do not fetch it.
            let Ok(about) = own.metadata() else { continue };
            if about.is_dir() {
                if depth < DEEPEST {
                    self.visit(&file, depth + 1, found);
                }
                continue;
            }
            let name = own.file_name().to_string_lossy().into_owned();
            let at = name.len().checked_sub(self.ending.len());
            let ends = |at: &usize| {
                name.get(*at..).is_some_and(|own| own.eq_ignore_ascii_case(&self.ending))
            };
            let Some(at) = at.filter(ends) else { continue };
            if let Ok(written) = about.modified()
                && !name.eq_ignore_ascii_case(&self.account)
            {
                let name = name[..at].trim().to_owned();
                found.push(Save { file, name, written, size: about.len() });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_an_account_is_no_save() {
        let documents = std::env::temp_dir().join(format!("anno_saves_{}", std::process::id()));
        let own = Saves::new("Game/accounts".into(), "account.s".into()).unwrap();
        assert_eq!(own.all(&documents), []);
        let account = documents.join("Game/accounts/one");
        fs::create_dir_all(account.join("Me")).unwrap();
        for name in ["account.s", "Me/First.S", "Me/Autosave .s", "Me/other.txt", "Me/s"] {
            fs::write(account.join(name), name).unwrap();
        }
        let mut names: Vec<_> = own.all(&documents).into_iter().map(|own| own.name).collect();
        fs::remove_dir_all(&documents).unwrap();
        names.sort_unstable();
        assert_eq!(names, ["Autosave", "First"]);
    }

    /// Told are the names from the exe and numbers, nothing of the player.
    #[test]
    #[ignore = "needs the games: ANNO_GAMES, and ANNO_DOCUMENTS for their saves"]
    fn both_games_say_where_their_saves_are() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(Path::new(folder)).unwrap();
            let own = Saves::read(&game).unwrap();
            println!("{:?}: {own:?}", game.which);
            let expected = if game.which == Which::Anno1800 { ".a7s" } else { ".a8s" };
            assert_eq!(own.ending, expected);
            assert!(own.folder.components().count() == 2);
            if let Ok(documents) = std::env::var("ANNO_DOCUMENTS") {
                let clock = std::time::Instant::now();
                let all = own.all(Path::new(&documents));
                let took = clock.elapsed().as_secs_f64();
                println!("  {} saves in {took:.3} s", all.len());
                assert!(all.windows(2).all(|two| two[0].written >= two[1].written));
            }
        }
    }
}
