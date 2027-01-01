//! What Anno 1800 calls the places of a gun: that on which its turret stands, and those from which it fires. PROVEN,
//! Anno1800.exe: 0x140cab4a0 collects the dummies of the four groups of muzzles, that of a turret last; 0x1418e69f0
//! puts the turrets on their own group; 0x140cabe00 makes the group of a dummy's name by leaving out the digits and
//! lines at its end. Upper and lower case are not the same.
//!
//! Anno 117 has names and a way of its own (`Leaves`). PROVEN, Anno117.exe: 0x143595be0 goes through the marks of the
//! sequence that plays, and for that with the number that 0x1435968c0 compares with a projectile leaves the dummy of
//! that very name. The game lets it go one picture after the mark; how long a picture lasts is not in its files.
use crate::game::Game;
use crate::mounts::{dummies, marks};
use crate::operands::place;
use crate::program::Program;

/// `lea rcx, [??]`, `jmp`, `lea rcx, [??]` of the group before it.
const MUZZLE: (u64, &str) =
    (0x1_40CA_B4FB, "488d0d????????eb19488d0d????????eb10488d0d????????eb07488d0d????????");
/// `mov [rbp-80h], sil`, `lea rax, [??]`, `mov [rsp+40h], rax`, `mov [rsp+48h], 6`.
const TURRET: (u64, &str) = (0x1_418E_6A3A, "40887580488d05????????488944244048c744244806000000");
/// `mov [rsp+20h], 0Bh`, `lea r9, [??]`, `mov rdx, rbx`.
const ENDS: (u64, &str) = (0x1_40CA_BE3F, "48c74424200b0000004c8d0d????????488bd3");

/// `lea rax, [??]`, `vmovaps [rsp+50h], xmm6`, `cmp r8w, ??`.
const RANGED: (u64, &str) = (0x1_4359_68D1, "488d05????????c5f829742450664183f8??");

/// Where and when a projectile of Anno 117 leaves who shoots it.
#[derive(Debug, PartialEq)]
pub struct Leaves {
    /// In the model, as the file has it.
    pub place: [f64; 3],
    /// Of the sequence.
    pub seconds: f64,
}

impl Leaves {
    /// Of Anno 117 alone: that of the model *cfg* in the sequence *id*.
    pub fn read(game: &Game, cfg: &str, id: i64) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let found = || {
            let (start, own) = program.located(RANGED.0, RANGED.1)?;
            Some((program.text(place(start, &own, 7, 7)?)?, i64::from(*own.last()?)))
        };
        let (name, number) = found()
            .ok_or("NOT FOUND: what the game calls the place where a shot leaves, in the exe")?;
        let at = dummies(cfg, game).into_iter().find(|own| own.0 == name);
        let when = marks(cfg, game).into_iter().find(|own| (own.0, own.1) == (id, number));
        let (at, when) =
            at.zip(when).ok_or_else(|| format!("NOT FOUND: {name} or its mark, of {cfg}"))?;
        Ok(Self { place: at.1.position, seconds: when.2 })
    }
}

#[derive(Debug, PartialEq)]
pub struct Muzzles {
    /// The group of the places from which the gun of a turret fires.
    pub muzzle: String,
    /// The group of the places of turrets.
    pub turret: String,
    /// What at the end of a name does not count.
    ends: String,
}

impl Muzzles {
    /// Of Anno 1800 alone.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let text = |(address, code): (u64, &str), end: usize| {
            let (start, own) = program.located(address, code)?;
            program.text(place(start, &own, end, end)?)
        };
        let found = || {
            Some(Self {
                muzzle: text(MUZZLE, 7)?,
                turret: text(TURRET, 11)?,
                ends: text(ENDS, 16)?,
            })
        };
        found()
            .ok_or_else(|| "NOT FOUND: what the game calls the places of a gun, in the exe".into())
    }

    /// The group of a dummy with that *name*.
    pub fn group<'a>(&self, name: &'a str) -> &'a str {
        name.trim_end_matches(|own| self.ends.contains(own))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Which;

    #[test]
    fn a_number_at_the_end_does_not_count() {
        let own = Muzzles { muzzle: "at".into(), turret: "on".into(), ends: "01_".into() };
        assert_eq!(["at_10", "at0b", "At_1"].map(|name| own.group(name)), ["at", "at0b", "At"]);
    }

    #[test]
    #[ignore = "reads the installed games"]
    fn both_games_say_where_a_gun_fires() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            if game.which == Which::Anno1800 {
                let own = Muzzles::read(&game).unwrap();
                assert_eq!((&own.muzzle[..], &own.turret[..]), ("shootTurret", "turret"));
                assert_eq!(own.group("shootTurret_0"), own.muzzle);
            } else {
                let cfg = "data/base/graphics/roman/units/army/onager/onager.cfg";
                let own = Leaves::read(&game, cfg, 16803329).unwrap();
                assert_eq!((own.seconds, own.place[1]), (1.566, 1.5513191));
                assert!(Leaves::read(&game, cfg, 0).is_err());
            }
        }
    }
}
