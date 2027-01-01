//! How smoke, fire and other effects thin out from far away. Each game has a rule of its own.
use crate::cfg::Node;
use crate::effect_afar_117::EffectAfar as Afar117;
use crate::effect_afar_1800::EffectAfar as Afar1800;
use crate::game::{Game, Which};
use crate::rdp::Rdp;

/// What a PARTICLE entry says of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    pub is_always_visible: bool,
    pub is_delayed: bool,
    /// Anno 117.
    pub is_in_volume: bool,
    /// Its `Alpha` as written; only Anno 117 asks for it (+0xe8 of the entry, 0x1424c69ab). What a COLOR_TRANSFORM
    /// or what holds it does to its colour is not in that.
    pub alpha: f64,
}

impl Said {
    pub fn of(entry: &Node) -> Self {
        let is_on = |name| entry.number(name).is_some_and(|own| own > 0.0);
        Self {
            is_always_visible: is_on("alwaysvisible"),
            is_delayed: is_on("delayfadeout"),
            is_in_volume: is_on("volumeblended"),
            alpha: entry.number("alpha").unwrap_or(1.0),
        }
    }
}

/// What the effect itself has to do with it, before its place makes it larger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub(crate) edge: f64,
    pub(crate) only_bends: bool,
    pub(crate) has_wave: bool,
}

impl Size {
    pub fn of(effect: &Rdp) -> Self {
        let half = effect.extents.iter().copied().fold(0.0, f64::max);
        let all = &effect.materials;
        Self {
            edge: 2.0 * half + effect.max_scale,
            only_bends: all.iter().all(|own| own.refractive),
            has_wave: all.iter().any(|own| own.wave_particle),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectAfar {
    Anno1800(Afar1800),
    Anno117(Afar117),
}

impl EffectAfar {
    /// Err: what was not found; then none thins out.
    pub fn read(game: &Game) -> Result<Self, String> {
        match game.which {
            Which::Anno1800 => Afar1800::read(game).map(Self::Anno1800),
            Which::Anno117 => Afar117::read(game).map(Self::Anno117),
        }
    }

    /// Whether effects thin out at all in a file with those `RenderPropertyFlags`.
    pub fn holds(&self, flags: u32) -> bool {
        match self {
            Self::Anno1800(own) => own.holds(flags),
            Self::Anno117(_) => true,
        }
    }

    /// How much is left of its alpha. *away*: from it to the camera, in metres, the second one up; *angle*: that of the
    /// camera, `unit_scale::scale`; *grown*: how much larger its place makes it.
    pub fn share(&self, away: [f64; 3], angle: f64, (own, grown): (Size, f64), said: Said) -> f64 {
        match self {
            Self::Anno1800(rule) => rule.share(away, angle, (own, grown), said),
            Self::Anno117(rule) => rule.share(away, angle, (own, grown), said),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_alpha_of_its_entry_counts() {
        let text = "<Config><Alpha>0.5</Alpha><Transformer><Config><ConfigType>COLOR_TRANSFORM\
                     </ConfigType><Conditions>0</Conditions><State><Color.a>0.2</Color.a></State>\
                     </Config></Transformer></Config>";
        let root = Node::read(text);
        assert_eq!(Said::of(root.child("config").unwrap()).alpha, 0.5);
    }

    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn each_game_has_its_own_rule() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = EffectAfar::read(&game).unwrap();
            println!("{own:?}");
            assert_eq!(matches!(own, EffectAfar::Anno1800(_)), game.which == Which::Anno1800);
            let one = (Size { edge: 1.0, only_bends: false, has_wave: false }, 1.0);
            let said = Said { alpha: 1.0, ..Said::default() };
            assert_eq!(
                [1.0, 5000.0].map(|far| own.share([0.0, 0.0, far], 1.0, one, said)),
                [1.0, 0.0]
            );
        }
    }
}
