//! The languages of a game: their names, the file with the texts of each, and what stands in for a text that is missing.
//! Each game has its own rule for them: `language_1800` and `language_117`.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::account_117::Account;
use crate::game::{Game, Which};
use crate::json::Json;
use crate::program::Program;
use crate::{language_117, language_1800};

/// The languages of a game and the name of the one that was chosen.
pub type Taken = (Languages, String);

/// The language that counts in this program, one of these names, for each game: both can be open. Without one: English.
static TAKEN: Mutex<Vec<(Which, Arc<Taken>)>> = Mutex::new(Vec::new());

/// Take this language of that game from now on, for what is read after this.
pub fn takes(which: Which, own: Option<Taken>) {
    let mut all = TAKEN.lock().unwrap_or_else(|own| own.into_inner());
    all.retain(|own| own.0 != which);
    all.extend(own.map(|own| (which, Arc::new(own))));
}

/// The one that was taken for that *game*.
pub fn taken(game: &Game) -> Option<Arc<Taken>> {
    taken_for(game.which)
}

fn taken_for(which: Which) -> Option<Arc<Taken>> {
    let all = TAKEN.lock().unwrap_or_else(|own| own.into_inner());
    all.iter().find(|own| own.0 == which).map(|own| own.1.clone())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages {
    /// As the game writes them, in its order.
    pub names: Vec<String>,
    pub(crate) file: [String; 2],
    /// What is shown for a missing text, around its number. None: it is not known what the game shows.
    pub(crate) missing: Option<[String; 2]>,
    /// The part of engine.ini and the name in it that say the language. None: that game has it elsewhere.
    pub(crate) setting: Option<[String; 2]>,
    /// Anno 117: the file of a player's account, which says it there. None: that game has none,
    /// or NOT FOUND.
    pub(crate) account: Option<Account>,
    /// Anno 117: the one for the voices, as the file of the player has it; Some(None): it names none. None: the voices
    /// go with the language that was taken, as when it was picked in this program.
    pub speech: Option<Option<String>>,
}

/// Why the file of an account gives no language although it was read.
const UNNAMED: &str = "names no language";

/// Where the last four of the first *end* bytes of *code* lead.
pub(crate) fn target(at: u64, code: &[u8], end: usize) -> Option<u64> {
    let away = i32::from_le_bytes(code.get(end.checked_sub(4)?..end)?.try_into().ok()?);
    (at + end as u64).checked_add_signed(away.into())
}

/// What stands before and behind the one *sign* of a form.
pub(crate) fn around(form: &str, sign: &str) -> Option<[String; 2]> {
    form.split_once(sign).map(|(before, behind)| [before.into(), behind.into()])
}

/// The names in the *table* of addresses, up to the number *last*.
pub(crate) fn names(program: &Program, table: u64, last: u8) -> Option<Vec<String>> {
    let name = |id| program.text(u64::from_le_bytes(program.exactly(table + 8 * id)?));
    (0..=u64::from(last)).map(name).collect()
}

impl Languages {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let own = match game.which {
            Which::Anno1800 => language_1800::read(&program),
            Which::Anno117 => language_117::read(&program),
        };
        own.ok_or_else(|| "NOT FOUND: the languages of the game".into())
    }

    /// The file with the texts of the language *name*, in small letters (1800 0x144029540, 117 0x14fd0834b).
    pub fn file(&self, name: &str) -> String {
        let [before, behind] = &self.file;
        format!("{before}{name}{behind}").to_lowercase()
    }

    /// Those whose texts the archives of the *game* have.
    pub fn shipped<'a>(&'a self, game: &'a Game) -> impl Iterator<Item = &'a str> {
        self.names.iter().map(String::as_str).filter(|own| game.has(&self.file(own)))
    }

    /// The language that the game would take by its *saved* engine.ini. None: that says nothing.
    pub fn chosen(&self, saved: &Json) -> Option<&str> {
        let [part, setting] = self.setting.as_ref()?;
        let own = saved.get(part)?.get(setting)?.text()?;
        self.names.iter().find(|name| *name == own).or(self.names.first()).map(String::as_str)
    }

    /// Anno 117: the language that the game saved last for the player, and the file below their
    /// *documents* that says so: that of the account that was written last. Without a language:
    /// why that file, or the folder of the accounts, gives none. None: the game has no such file.
    pub fn in_account(&self, documents: &Path) -> Option<(PathBuf, Result<&str, &'static str>)> {
        let account = self.account.as_ref()?;
        let Some(path) = account.files(documents).into_iter().next() else {
            return Some((account.place(documents), Err("has no account with its settings")));
        };
        let place = fs::read(&path).map_err(|_| "cannot be read");
        let place = place.and_then(|own| account.language(&own).ok_or("is no tag file"));
        // Without one the game stays with the language of the platform (0x14d9d43a0).
        let name = place.and_then(|own| own.and_then(|own| self.names.get(own)).ok_or(UNNAMED));
        Some((path, name.map(String::as_str)))
    }

    /// Anno 117: the language of the voices that the same file names; Some(None): it names none. None: the game
    /// has no such file, or it cannot be read.
    pub fn spoken(&self, documents: &Path) -> Option<Option<&str>> {
        let account = self.account.as_ref()?;
        let own = fs::read(account.files(documents).into_iter().next()?).ok()?;
        Some(account.speech(&own)?.and_then(|own| self.names.get(own)).map(String::as_str))
    }

    /// The language that the voices take, where *taken* is the one of the texts. None: the first that has a speech.
    pub fn of_speech<'a>(&'a self, taken: &'a str) -> Option<&'a str> {
        self.speech.as_ref().map_or(Some(taken), |own| own.as_deref())
    }

    /// Whether the game keeps its language in a file that was not found in its exe.
    pub fn lacks_account(&self) -> bool {
        self.setting.is_none() && self.account.is_none()
    }

    /// What the game shows for the text *id* that the file of its language does not have. None: not known.
    pub fn missing(&self, id: &str) -> Option<String> {
        self.missing.as_ref().map(|[before, behind]| format!("{before}{id}{behind}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn languages() -> Languages {
        let own = |two: [&str; 2]| two.map(String::from);
        Languages {
            names: ["One", "Two"].map(String::from).into(),
            file: own(["a/texts_", ".xml"]),
            missing: Some(own(["No ", "!"])),
            setting: Some(own(["Part", "Language"])),
            account: None,
            speech: None,
        }
    }

    #[test]
    fn a_language_has_its_file_and_its_missing_text() {
        assert_eq!(languages().file("Two"), "a/texts_two.xml");
        assert_eq!(languages().missing("12").as_deref(), Some("No 12!"));
        assert_eq!(Languages { missing: None, ..languages() }.missing("12"), None);
    }

    #[test]
    fn the_voices_have_a_language_of_their_own() {
        let of = |speech: Option<Option<&str>>| {
            let speech = speech.map(|own| own.map(String::from));
            Languages { speech, ..languages() }.of_speech("One").map(String::from)
        };
        assert_eq!(of(None).as_deref(), Some("One"));
        assert_eq!(of(Some(Some("Two"))).as_deref(), Some("Two"));
        // The file names none: not that of the texts.
        assert_eq!(of(Some(None)), None);
    }

    #[test]
    fn each_game_keeps_its_own_language() {
        let name = |which| taken_for(which).map(|own| own.1.clone());
        takes(Which::Anno1800, Some((languages(), "One".into())));
        takes(Which::Anno117, Some((languages(), "Two".into())));
        assert_eq!(
            [name(Which::Anno1800), name(Which::Anno117)],
            ["One", "Two"].map(|own| Some(own.into()))
        );
        takes(Which::Anno1800, None);
        assert_eq!([name(Which::Anno1800), name(Which::Anno117)], [None, Some("Two".into())]);
        takes(Which::Anno117, None);
    }

    #[test]
    fn an_unknown_name_counts_as_the_first_and_no_name_as_none() {
        let own = languages();
        let of = |text: &str| own.chosen(&Json::read(text).unwrap()).map(str::to_string);
        assert_eq!(of(r#"{"Part": {"Language": "Two"}}"#).as_deref(), Some("Two"));
        assert_eq!(of(r#"{"Part": {"Language": "two"}}"#).as_deref(), Some("One"));
        assert_eq!(of(r#"{"Part": {}}"#), None);
        let elsewhere = Languages { setting: None, ..languages() };
        assert_eq!(
            elsewhere.chosen(&Json::read(r#"{"Part": {"Language": "Two"}}"#).unwrap()),
            None
        );
    }

    #[test]
    fn the_file_of_an_account_says_the_language() {
        use crate::account_117::tests::{account, file};
        let documents = std::env::temp_dir().join(format!("anno_language_{}", std::process::id()));
        let path = documents.join("Game/accounts/one/data.file");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let own = Languages { setting: None, account: Some(account()), ..languages() };
        let of = |bytes: Vec<u8>| {
            fs::write(&path, bytes).unwrap();
            own.in_account(&documents).unwrap()
        };
        // The second number of the list is the second language; one that it does not have and
        // a number for a language without a name say nothing.
        let found = [of(file(&[5])), of(file(&[9])), of(file(&[4])), of(b"no tag file".into())];
        fs::remove_dir_all(&documents).unwrap();
        let said = |own: Result<&'static str, &'static str>| (path.clone(), own);
        let wanted = [Ok("Two"), Err(UNNAMED), Err(UNNAMED), Err("is no tag file")].map(said);
        assert_eq!(found, wanted);
        let folder = documents.join("Game/accounts");
        let empty = Some((folder, Err("has no account with its settings")));
        // A game that has its language in engine.ini is not asked for an account.
        let other = languages();
        assert_eq!([own.in_account(&documents), other.in_account(&documents)], [empty, None]);
        assert_eq!([own.lacks_account(), languages().lacks_account()], [false; 2]);
        assert!(Languages { setting: None, ..languages() }.lacks_account());
    }

    /// The setting has to be what 0x140a6f7a0 of Anno 1800 reads, and each language that a game can take has to be shipped.
    #[test]
    #[ignore = "needs the games"]
    fn the_languages_of_the_game() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Languages::read(&game).unwrap();
            println!("LANGUAGES {own:?}");
            assert_eq!(own.shipped(&game).count(), own.names.len());
            assert_eq!(own.file(&own.names[0]), crate::catalogue::sources(game.which).texts);
            let is_1800 = game.which == Which::Anno1800;
            assert_eq!([own.missing.is_some(), own.setting.is_some()], [is_1800; 2]);
            assert_eq!(own.account.is_some(), !is_1800);
            if !is_1800 {
                let assets = game.bytes(crate::catalogue::sources(game.which).assets).unwrap();
                let folder = |own: &str| format!("data/sound/generatedsoundbanks/windows/{own}/");
                let there = |own: &str| game.names().any(|name| name.starts_with(&folder(own)));
                let of = |lost: &[&str]| {
                    let is_there = |own: &str| !lost.contains(&own) && there(own);
                    language_117::speech(&game, &assets, None, is_there).unwrap()
                };
                // All are there; without the English ones the next that has its own.
                let own = [
                    of(&[]),
                    of(&["en_us"]),
                    of(&["en_us", "de_de"]),
                    of(&["en_us", "de_de", "fr_fr"]),
                ];
                assert_eq!(own, ["en_us", "de_de", "fr_fr", "zh_cn"]);
                let all = Languages::read(&game).unwrap().names;
                let picked: Vec<_> = all
                    .iter()
                    .map(|name| language_117::speech(&game, &assets, Some(name), there).unwrap())
                    .collect();
                for (name, folder) in all.iter().zip(&picked) {
                    println!("VOICES {name}: {folder}");
                }
                let own =
                    |name: &str| picked[all.iter().position(|own| own == name).unwrap()].as_str();
                let own = ["English", "German", "French", "Simplified_Chinese"].map(own);
                assert_eq!(own, ["en_us", "de_de", "fr_fr", "zh_cn"]);
            }
        }
    }
}
