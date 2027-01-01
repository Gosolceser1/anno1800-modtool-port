//! The sky of Anno 117 that is a finished picture: a document with `UseAtmosphere` 0 names one all around
//! (`EnvironmentMapPath`), turned by `EnvironmentMapRotation`, and its light on the ground (`LightColor`). Nothing of the
//! air is worked out then (0x1425f0643, 0x1425f0f06). Portraits, campaign scenes and the world map have such documents.
//!
//! PROVEN: 0x1425f17e0 with csCreateReflectionMapFromHDR of sky.fx puts the picture on six sides, 0x1425f1a90 blurs them with
//! more rays than the sky that is worked out, and 0x1425f0013 writes LightColor as the light on the ground.
//! The game's maker of coarser levels takes the mean of four texels (generate_mips.fx, 0x14239c600). INFERRED: that it is
//! what the call between them does (slot 23 of the texture, 0x1425f1a3e).

use crate::atmosphere_117::plain_words;
use crate::daylight::{Rgb, each};
use crate::environment::{Cube, HALF_FLOATS, HEADER, number};
use crate::game::Game;
use crate::program::Program;
use crate::rdm::half;
use crate::shadow::find;
use crate::sky_cube_117::{Rules, Whole};

/// Four half floats.
const TEXEL: usize = 8;

/// The numbers of sky.fx.
struct Words {
    /// What makes turns of the angles around and up.
    turns: [f64; 2],
    middle: f64,
    /// The level of the sides that is blurred: the first number, and so many more for a wholly rough surface.
    level: [f64; 2],
}

impl Words {
    fn read(sky: &str) -> Result<Self, String> {
        let words = plain_words(sky);
        let all = |pattern: &str, many: usize| {
            let own = find(&words, pattern).filter(|own| own.len() == many);
            own.ok_or_else(|| format!("sky.fx: {pattern}"))
        };
        let turns = all("invAtan = float2 ( # , # )", 2)?;
        let level = all("lod = # + cSkyRoughness * #", 2)?;
        Ok(Self {
            turns: [turns[0], turns[1]],
            middle: all("uv * = invAtan ; uv + = #", 1)?[0],
            level: [level[0], level[1]],
        })
    }

    /// Where the picture has what is seen that way. Its top is the sky: the shader goes down each side of the cube
    /// and turns the two sides above and below over, so on all six the height counts the other way round.
    fn place(&self, [x, y, z]: Rgb, turn: f64) -> [f64; 2] {
        let across = z.atan2(x) * self.turns[0] + self.middle + turn;
        [across - across.floor(), (-y).clamp(-1.0, 1.0).asin() * self.turns[1] + self.middle]
    }
}

/// The largest level of the picture, a row after the other from the top.
struct Around {
    across: usize,
    down: usize,
    texels: Vec<Rgb>,
}

impl Around {
    fn read(file: &[u8]) -> Option<Self> {
        let is_it = file.starts_with(b"DDS ") && number(file, 84)? == HALF_FLOATS;
        let [down, across] = [number(file, 12)? as usize, number(file, 16)? as usize];
        let size = across.checked_mul(down)?.checked_mul(TEXEL).filter(|&own| is_it && own > 0)?;
        let raw = file.get(HEADER..HEADER.checked_add(size)?)?;
        let one = |own: &[u8; TEXEL]| {
            std::array::from_fn(|k| half(u16::from_le_bytes([own[2 * k], own[2 * k + 1]])).into())
        };
        Some(Self { across, down, texels: raw.as_chunks::<TEXEL>().0.iter().map(one).collect() })
    }

    /// Between four texels, not across an edge (cLinearClampSampler).
    fn at(&self, [u, v]: [f64; 2]) -> Rgb {
        let [x, y] = [u * self.across as f64 - 0.5, v * self.down as f64 - 0.5];
        let texel = |x: f64, y: f64| {
            let [x, y] = [(x, self.across), (y, self.down)]
                .map(|(at, many)| at.clamp(0.0, (many - 1) as f64) as usize);
            self.texels[y * self.across + x]
        };
        let (left, top) = (x.floor(), y.floor());
        let line = |y: f64| mixed(texel(left, y), texel(left + 1.0, y), x - left);
        mixed(line(top), line(top + 1.0), y - top)
    }
}

fn mixed(first: Rgb, second: Rgb, share: f64) -> Rgb {
    each(|k| first[k] + (second[k] - first[k]) * share)
}

/// The six sides, each level half as large as the one before.
pub struct Finished {
    rules: Rules,
    level: [f64; 2],
    levels: Vec<Whole>,
}

impl Finished {
    /// The picture *path* of a document, turned by *turn*. *sky*: the text of sky.fx. Err: what is not there.
    pub fn read(
        game: &Game,
        program: &Program,
        sky: &str,
        path: &str,
        turn: f64,
    ) -> Result<Self, String> {
        let rules = Rules::finished(program).ok_or("the size of the finished sky in the exe")?;
        let words = Words::read(sky)?;
        let file = crate::clouds_117::shipped(path);
        let around = Around::read(&game.bytes(&file)?).ok_or(file)?;
        Ok(Self::of(rules, &words, &around, turn))
    }

    fn of(rules: Rules, words: &Words, around: &Around, turn: f64) -> Self {
        let mut levels = vec![Whole::new(rules.side, |own| around.at(words.place(own, turn)))];
        while levels.len() < rules.levels {
            let Some(next) = levels.last().and_then(Whole::halved) else { break };
            levels.push(next);
        }
        Self { rules, level: words.level, levels }
    }

    /// Its side, in texels.
    pub fn side(&self) -> usize {
        self.rules.side
    }

    pub fn at(&self, direction: Rgb) -> Rgb {
        self.levels[0].at(direction)
    }

    /// The light that shines back, that *factor* of it.
    pub fn blurred(&self, factor: f64) -> Cube {
        self.levels[0].blurred_from(&self.rules, factor, |rough| {
            let level = (self.level[0] + self.level[1] * rough).min((self.levels.len() - 1) as f64);
            let first = level as usize;
            let next = (first + 1).min(self.levels.len() - 1);
            let [first, next] = [&self.levels[first], &self.levels[next]];
            move |own| mixed(first.at(own), next.at(own), level.fract())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PI: f64 = std::f64::consts::PI;
    const WORDS: Words = Words { turns: [0.5 / PI, 1.0 / PI], middle: 0.5, level: [4.0, 6.0] };

    #[test]
    fn the_top_of_the_picture_is_the_sky() {
        let near = |[a, b]: [f64; 2], [x, y]: [f64; 2]| {
            assert!((a - x).abs() < 1e-9 && (b - y).abs() < 1e-9, "{a} {b}")
        };
        near(WORDS.place([0.0, 1.0, 0.0], 0.0), [0.5, 0.0]);
        near(WORDS.place([0.0, -1.0, 0.0], 0.0), [0.5, 1.0]);
        near(WORDS.place([1.0, 0.0, 0.0], 0.0), [0.5, 0.5]);
        near(WORDS.place([0.0, 0.0, 1.0], 0.0), [0.75, 0.5]);
        near(WORDS.place([0.0, 0.0, 1.0], 0.5), [0.25, 0.5]);
    }

    #[test]
    fn the_sides_are_seen_as_the_picture_has_them() {
        // Red to the right, green downwards.
        let (across, down) = (64, 32);
        let texels = (0..across * down)
            .map(|at| [(at % across) as f64, (at / across) as f64, 1.0])
            .collect();
        let around = Around { across, down, texels };
        let rules = Rules { side: 16, levels: 4, rays: [16.0, 64.0] };
        let own = Finished::of(rules, &WORDS, &around, 0.0);
        assert_eq!((own.side(), own.levels.len()), (16, 4));
        let [_, high, _] = own.at([0.05, 1.0, 0.05]);
        let [_, low, _] = own.at([0.05, -1.0, 0.05]);
        let [red, level, one] = own.at([1.0, 0.0, 0.0]);
        assert!(high < 2.0 && low > 29.0 && (level - 15.5).abs() < 0.2, "{high} {low} {level}");
        assert!((red - 31.5).abs() < 0.5 && (one - 1.0).abs() < 1e-9, "{red}");
        // What is the same everywhere stays so however rough, and the coarser levels are half as large.
        let blurred = own.blurred(2.0);
        assert_eq!(blurred.levels.iter().map(|own| own.0).collect::<Vec<_>>(), [16, 8, 4, 2]);
        let is_even = |own: &[u16]| crate::half::single(own[2]) == 2.0;
        assert!(blurred.levels.iter().flat_map(|own| &own.1).all(|own| own.chunks(4).all(is_even)));
    }

    #[test]
    fn a_picture_of_one_texel_is_the_same_all_around() {
        let mut file = vec![0_u8; HEADER];
        file[..4].copy_from_slice(b"DDS ");
        for (at, own) in [(12, 1_u32), (16, 1), (84, HALF_FLOATS)] {
            file[at..at + 4].copy_from_slice(&own.to_le_bytes());
        }
        file.extend([0x00, 0x3c, 0x00, 0x40, 0x00, 0x38, 0x00, 0x3c]);
        let own = Around::read(&file).unwrap();
        assert_eq!([own.at([0.0, 0.0]), own.at([0.99, 0.5])], [[1.0, 2.0, 0.5]; 2]);
        assert!(Around::read(&file[..HEADER + 4]).is_none());
    }

    /// ANNO_117: the folder of the game.
    #[test]
    #[ignore = "needs Anno 117"]
    fn the_finished_skies_of_all_documents_are_read() {
        use crate::daylight::Document;
        let game = Game::open(std::env::var("ANNO_117").unwrap().as_ref()).unwrap();
        let names =
            game.names().filter(|own| own.contains("/ambientsettings/") && own.ends_with(".xml"));
        let names: Vec<String> = names.map(str::to_owned).collect();
        let (mut many, mut empty) = (0, 0);
        for name in names {
            let own = Document::read(&game, &name).unwrap();
            if own.number("useatmosphere") != Some(0.0) {
                continue;
            }
            let short = name.rsplit('/').next().unwrap().trim_end_matches(".xml").to_owned();
            if own.path("environmentmappath").is_empty() {
                empty += 1;
                continue;
            }
            let begun = std::time::Instant::now();
            let read = crate::daylight_117::read(&game, &short, None).unwrap();
            println!(
                "{short}: {:.0} ms, sky {:?}",
                begun.elapsed().as_secs_f64() * 1e3,
                read.sky[0]
            );
            assert!(
                !read.without.iter().any(|own| own.contains("finished")),
                "{short}: {:?}",
                read.without
            );
            many += 1;
        }
        println!("{many} documents, {empty} without a picture");
        assert!(many > 0);
    }

    #[test]
    fn the_shader_says_its_numbers() {
        let own = "const float2 invAtan = float2(0.1591, 0.3183); uv *= invAtan;\n    uv += 0.5; float lod = 4 + cSkyRoughness * 6u;";
        let own = Words::read(own).unwrap();
        let turns = ["0.1591", "0.3183"].map(|own| own.parse().unwrap()); // as the text rounds them
        assert_eq!((own.turns, own.middle, own.level), (turns, 0.5, [4.0, 6.0]));
        assert!(Words::read("").is_err());
    }
}
