//! Where the interface of Anno 117 takes its pictures from.
//!
//! assets.xml names nearly all of them in one folder, and the archives have them in another. The reader of a picture
//! (Anno117.exe 0x144631ad0) puts the second in the place of the first in every path before it asks for the file
//! (0x144632007 to 0x14463203c), also when the first folder has that file. Both names are in the exe.
//! Films go the other way on a screen of 1200 lines or less (0x1422fd2ff); the players' logos go this way (0x143125b27).
use crate::game::{Game, Which};
use crate::operands::place;
use crate::program::Program;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    named: String,
    shipped: String,
}

impl Folders {
    /// None: another game, which has no such rule. Err: NOT FOUND.
    pub fn read(game: &Game) -> Result<Option<Self>, String> {
        if game.which != Which::Anno117 {
            return Ok(None);
        }
        let program = Program::open(&game.exe())?;
        let text = |at, code: &str| {
            let (at, code) = program.located(at, code)?;
            let own = program.wide_text(place(at, &code, 7, 7)?)?;
            Some(own.replace('\\', "/").to_lowercase())
        };
        let named =
            text(0x1_4463_1e11, "4c 8d 2d ?? ?? ?? ?? 48 8b 05 ?? ?? ?? ?? 80 78 ?? 00 0f 85");
        let shipped = text(
            0x1_4463_2007,
            "48 8d 05 ?? ?? ?? ?? 48 89 44 24 50 48 c7 44 24 58 ?? ?? 00 00 4c 89 6c 24 60",
        );
        let both = named.zip(shipped).map(|(named, shipped)| Self { named, shipped });
        both.map(Some).ok_or_else(|| "Anno117.exe: the folders of the interface's pictures".into())
    }

    /// The path that the game asks for; *path* in lower case with `/`.
    pub fn asked(&self, path: &str) -> String {
        path.replace(&self.named, &self.shipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_folder_stands_for_the_other() {
        let own = Folders { named: "ui/a/".into(), shipped: "ui/b/".into() };
        assert_eq!(own.asked("data/ui/a/base/x.png"), "data/ui/b/base/x.png");
        assert_eq!(own.asked("data/ui/c/base/x.png"), "data/ui/c/base/x.png");
    }

    /// ANNO_GAMES: folders of games, `;` between them.
    #[test]
    #[ignore]
    fn the_exe_names_both() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            println!("{:?} {:?}", game.which, Folders::read(&game).unwrap());
        }
    }
}
