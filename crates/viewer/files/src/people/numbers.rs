//! The numbers behind the people of both games, read from the exe of the game that is open.
//!
//! The twin of app/feedback_constants_1800.py and _117.py and of `feedback_config_defaults` in app/engine_runtime.py.
//! Each game was traced on its own; an address belongs to the game it stands for here. One number that is not where
//! its instruction should be is NOT FOUND, and then no people are planned.
use crate::game::{Game, Which};
use crate::program::Program;

/// What an entry of a .fc has where it says nothing.
pub(super) struct Usual {
    pub actor_count: i64,
    pub most_actors: i64,
    pub create_chance: i64,
    pub render_flags: i64,
}

/// How a game uses the numbers it draws.
pub(super) enum Chance {
    Anno1800 { range: f64, bits: f64 },
    Anno117 { shift: u32, step: f64, events: Events },
}

/// The generator behind the choice of a sequence event.
pub(super) struct Events {
    pub seeds: i64,
    pub weight_steps: u64,
    pub weight_top: f64,
    pub ring_factor: u32,
    pub ring_add: u32,
    pub ring_warmup: i64,
    pub ring_at: usize,
    pub ring_other: usize,
    pub ring_last: usize,
    pub ring_turn: u32,
    pub ring_turn_other: u32,
}

/// What only Anno 117 has.
pub(super) struct Own117 {
    /// SpeedFactor to SpeedFactorF.
    pub old_speed_share: f64,
    pub random_walk_factor: f64,
    /// The height of a cell of a floor that has none.
    pub no_floor: f64,
    /// Names of properties, and of a kind of building.
    pub race_track: String,
    pub monument_event: String,
    pub movement_feedback: String,
    pub music_hall: String,
    /// The property of what produces: its productivity tells whether it works.
    pub factory: String,
    /// The event of an object that does not work; the next one is that of one that does.
    pub idle: i64,
    /// The numbers that old sequences have, by the place of their info in its dataset: variant and number.
    pub legacy: Vec<Vec<(u8, i64)>>,
}

pub(super) struct Numbers {
    pub usual: Usual,
    pub chance: Chance,
    pub own_117: Option<Own117>,
    pub seed_shift: u32,
    pub seed_factor: u32,
    pub seed_words: i64,

    pub milliseconds: f64,
    pub two_pi: f64,
    pub radians: f64,
    pub primitive_merge: f64,
    pub merge: f64,
    pub speed_limit: f64,
    // A turn at the start.
    pub start_turn_angle: f64,
    pub full_movement: f64,
    pub movement_percent: f64,
    pub movement_floor: f64,
    // Way points.
    pub push_mean: f64,
    pub push_seconds: f64,
    pub push_angle: f64,
    pub push_share: f64,
    // The arcs of corners.
    pub corner_leg: f64,
    pub fold_dot: f64,
    pub straight_dot: f64,
    pub straight_leg: f64,
    pub half: f64,
    pub corner_floor: f64,
    pub quarter_turn: f64,
    /// Milliseconds: for low, medium and high density of a curve; Anno 117 has one for all.
    pub arc_steps: [i64; 3],
    pub fewest_samples: i64,
    pub most_samples: i64,
    // Speeding up and braking.
    /// Anno 1800 mixes the speeds of the last two points; Anno 117 only limits the last one.
    pub blend_next: Option<f64>,
    pub blend_own: f64,
    pub blend_first: f64,
    pub short_segment: f64,
    pub ramp_slack: f64,
    // Smoother turns, and the turn at the end.
    pub smooth_seconds: f64,
    pub smooth_floor: f64,
    pub end_turn: f64,
    // Scripts.
    pub fade_rate: f64,
    pub fade_ms: i64,
    pub show_wait_ms: i64,
    pub event_ms: i64,
    pub percent: i64,
    /// A branch as likely as this needs no draw.
    pub sure_percent: i64,
    /// Bits: the states that no .fc has to list.
    pub accepted_states: i64,
    /// None: not found, and all people stay out.
    pub night: Option<NightNumbers>,
    pub reach: Option<ReachNumbers>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightNumbers {
    /// Lots are whole numbers of these parts.
    pub parts: u32,
    /// How long somebody takes to come or go.
    pub seconds: f64,
    /// The seconds of a tick.
    pub tick: f64,
}

/// From how far somebody is seen (reach.rs).
#[derive(Clone, Copy, Debug)]
pub struct ReachNumbers {
    /// These bits of the lot count, in whole numbers of these parts.
    pub mask: u32,
    pub parts: u32,
    /// While the share is not below this they come.
    pub whole: f64,
    /// How long somebody takes to come or go.
    pub seconds: f64,
}

struct Reader {
    program: Program,
}

impl Reader {
    /// Where the instruction ends that begins with *form* and has *size* more bytes, and those bytes.
    fn code(&self, at: u64, form: &str, size: usize) -> Result<(u64, Vec<u8>), String> {
        let found = self.program.located(at, &format!("{form}{}", "??".repeat(size)));
        let (at, code) = found.ok_or_else(|| format!("{at:#x}: NOT FOUND in the exe"))?;
        Ok((at + code.len() as u64, code[code.len() - size..].to_vec()))
    }

    /// *places*: the instructions with the parts of a lot, the step of one tick and what it stops at, and the
    /// milliseconds of a tick, each with the place of its numbers.
    fn night(&self, places: [(u64, &str, usize); 3], stop: usize) -> Option<NightNumbers> {
        let code = |(at, form, _): (u64, &str, usize)| Some(self.program.located(at, form)?.1);
        let [parts, step, tick] = [code(places[0])?, code(places[1])?, code(places[2])?];
        let one = |code: &[u8], number: usize| f64::from(code[places[number].2]);
        let last = u32::from_le_bytes(step[stop..stop + 4].try_into().ok()?);
        let tick = one(&tick, 2) / 1000.0;
        let seconds = f64::from(last) / one(&step, 1) * tick;
        Some(NightNumbers { parts: u32::from(parts[places[0].2]), seconds, tick })
            .filter(|own| own.parts != 0)
    }

    /// *places*: the instructions with the bits and the parts of a lot, with the least share, with the step of one tick
    /// and with what it stops at, each with the place of its number.
    fn reach(&self, places: [(u64, &str, usize); 5], tick: f64) -> Option<ReachNumbers> {
        let found = places.map(|(at, form, number)| {
            let (at, code) = self.program.located(at, form)?;
            Some((at + code.len() as u64, code.get(number..)?.to_vec()))
        });
        let [
            Some((_, mask)),
            Some((_, parts)),
            Some((end, whole)),
            Some((_, step)),
            Some((_, last)),
        ] = found
        else {
            return None;
        };
        let four = |own: &[u8]| Some(u32::from_le_bytes(own.get(..4)?.try_into().ok()?));
        let whole = end.checked_add_signed((four(&whole)? as i32).into())?;
        Some(ReachNumbers {
            mask: four(&mask)?,
            parts: u32::from(parts[0]),
            whole: f64::from_le_bytes(self.program.exactly(whole)?),
            seconds: f64::from(four(&last)?) / f64::from(step[0]) * tick,
        })
        .filter(|own| own.parts != 0 && own.seconds.is_finite())
    }

    /// The number in an instruction; as there, its first bit is its sign.
    fn whole(&self, at: u64, form: &str, size: usize) -> Result<i64, String> {
        let (_, raw) = self.code(at, form, size)?;
        Ok(match raw[..] {
            [one] => i64::from(one as i8),
            [a, b, c, d] => i64::from(i32::from_le_bytes([a, b, c, d])),
            _ => return Err(format!("{at:#x}: a number of {size} bytes")),
        })
    }

    /// The same number without a sign.
    fn bits(&self, at: u64, form: &str, size: usize) -> Result<u32, String> {
        Ok(self.whole(at, form, size)? as u32)
    }

    /// The address that an instruction names by its distance.
    fn target(&self, at: u64, form: &str) -> Result<u64, String> {
        let (end, raw) = self.code(at, form, 4)?;
        let step = i32::from_le_bytes(raw.try_into().unwrap_or_default());
        end.checked_add_signed(step.into()).ok_or_else(|| format!("{at:#x}: leads nowhere"))
    }

    fn float(&self, at: u64, form: &str) -> Result<f64, String> {
        let raw = self
            .program
            .exactly(self.target(at, form)?)
            .ok_or_else(|| format!("{at:#x}: no number there"))?;
        Ok(f32::from_le_bytes(raw).into())
    }

    /// Entry *number* of the list of names that the instruction loads.
    fn name(&self, at: u64, form: &str, number: i64) -> Result<String, String> {
        let entry = self.target(at, form)? + 8 * number as u64;
        let name =
            self.program.exactly(entry).and_then(|raw| self.program.text(u64::from_le_bytes(raw)));
        name.ok_or_else(|| format!("{at:#x}: no name {number}"))
    }

    /// The switch 0x144975070 over the place of an info in its dataset.
    fn legacy(&self) -> Result<Vec<Vec<(u8, i64)>>, String> {
        let last = self.whole(0x144979C6D, "83f8", 1)?;
        let table = self.program.base + u64::from(self.bits(0x144979C7D, "418b9480", 4)?);
        let case = |place: i64| {
            let start = self.program.exactly(table + 4 * place as u64).map(u32::from_le_bytes);
            let code = start
                .and_then(|start| self.program.read(self.program.base + u64::from(start), 1024));
            code.map(|code| variants(&code))
                .ok_or_else(|| "the old sequences: NOT FOUND".to_string())
        };
        (0..=last).map(case).collect()
    }
}

/// `cmp r9b, variant; jne; mov dword [rcx], number`, again and again.
fn variants(code: &[u8]) -> Vec<(u8, i64)> {
    let (mut found, mut at) = (Vec::new(), 0);
    while let Some([0x41, 0x80, 0xf9, variant, jump @ ..]) = code.get(at..at + 10) {
        let (body, next) = match jump {
            [0x75, step, ..] => (at + 6, Some(at + 6 + usize::from(*step))),
            [0x0f, 0x85, ..] => (at + 10, None),
            _ => break,
        };
        let Some([0xc7, 0x01, a, b, c, d]) = code.get(body..body + 6) else { break };
        found.push((*variant, i64::from(i32::from_le_bytes([*a, *b, *c, *d]))));
        let Some(next) = next else { break };
        at = next;
    }
    found
}

/// The numbers that old sequences of Anno 117 have (`Own117::legacy`).
pub(super) fn legacy(game: &Game) -> Result<Vec<Vec<(u8, i64)>>, String> {
    Reader { program: Program::open(&game.exe())? }.legacy()
}

/// Where the FeedbackController of Anno 117 has the number of its event.
const IDLE: (u64, &str) = (0x1_4372_5C5A, "6683c2");

/// Anno 117: the number of the event that shows an object that does not work, by its place in datasets.xml; the next one
/// shows one that does. `movzx edx, is_working; add dx, number` in the FeedbackController.
pub fn idle_event(game: &Game) -> Result<i64, String> {
    Reader { program: Program::open(&game.exe())? }.whole(IDLE.0, IDLE.1, 1)
}

impl Numbers {
    pub fn read(game: &Game) -> Result<Self, String> {
        let reader = Reader { program: Program::open(&game.exe())? };
        match game.which {
            Which::Anno1800 => Self::read_1800(&reader),
            Which::Anno117 => Self::read_117(&reader),
        }
    }

    fn read_1800(own: &Reader) -> Result<Self, String> {
        let chance = own.code(0x144039464, "48c787b0000000", 4)?;
        let night = own.night(
            [
                (0x140ED5121, "0f57c948c1ea05486bc2??482bc87807", 10),
                (0x140ED5182, "418d48??ba????????3bca0fb6c10f42d0", 3),
                (0x140D55D7C, "488b9b080500004883c3??f30f107424700f1f00", 10),
            ],
            5,
        );
        let tick = night.map(|own| own.tick);
        Ok(Self {
            // The constructor stores chance and flags as one number of eight bytes, so the flags are its sign: 0.
            usual: Usual {
                actor_count: own.whole(0x144039450, "c787a8000000", 4)?,
                most_actors: own.whole(0x14403945A, "c787ac000000", 4)?,
                create_chance: number(&chance.1),
                render_flags: number(&chance.1) >> 32,
            },
            chance: Chance::Anno1800 {
                range: own.float(0x141E20BBE, "f30f1035")?,
                bits: own.float(0x141E20BCE, "f30f100d")?,
            },
            own_117: None,
            seed_shift: own.bits(0x14402AE52, "c1e9", 1)?,
            seed_factor: own.bits(0x14402AE57, "69c9", 4)?,
            seed_words: own.whole(0x14402AE6A, "4881fb", 4)?,
            milliseconds: own.float(0x141BDF7BC, "f30f5905")?,
            two_pi: own.float(0x141C16A2E, "f30f103d")?,
            radians: own.float(0x14402C065, "f30f101d")?,
            primitive_merge: own.float(0x141C168B0, "f30f101d")?,
            merge: own.float(0x141C17176, "f30f101d")?,
            speed_limit: own.float(0x141C17121, "f30f1005")?,
            start_turn_angle: own.float(0x141C17410, "0f2f3d")?,
            full_movement: own.float(0x141C17428, "f30f1005")?,
            movement_percent: own.float(0x141C17516, "f30f5935")?,
            movement_floor: own.float(0x141C1751E, "f30f101d")?,
            push_mean: own.float(0x141C1B027, "f3440f5e15")?,
            push_seconds: own.float(0x141C1B03B, "0f2f3d")?,
            push_angle: own.float(0x141C1B048, "0f2f05")?,
            push_share: own.float(0x141C1B055, "f30f1005")?,
            corner_leg: own.float(0x141C177E1, "f3440f100d")?,
            fold_dot: own.float(0x141C17A72, "0f2f0d")?,
            straight_dot: own.float(0x141C17A7F, "f30f1005")?,
            straight_leg: own.float(0x141C17AA7, "f30f1005")?,
            half: own.float(0x141C17ACB, "f30f1035")?,
            corner_floor: own.float(0x141C17B22, "f3440f101d")?,
            quarter_turn: own.float(0x141C17E5F, "f30f1005")?,
            arc_steps: [
                own.whole(0x141C17697, "41bc", 4)?,
                own.whole(0x141C176BC, "41bc", 4)?,
                own.whole(0x141C176B4, "41bc", 4)?,
            ],
            fewest_samples: own.whole(0x141C17D5A, "bf", 4)?,
            most_samples: own.whole(0x141C17D64, "b8", 4)?,
            blend_next: Some(own.float(0x141C1835C, "f3440f100d")?),
            blend_own: own.float(0x141C18365, "f3440f1005")?,
            blend_first: own.float(0x141C1836E, "f3440f1015")?,
            short_segment: own.float(0x141C1A2D8, "f30f100d")?,
            ramp_slack: own.float(0x141C1A7D3, "f30f1005")?,
            smooth_seconds: own.float(0x141C1855E, "f3440f1015")?,
            smooth_floor: own.float(0x141C18567, "f3440f101d")?,
            end_turn: own.float(0x141C18A28, "f30f100d")?,
            fade_rate: own.float(0x14403557A, "f3440f100d")?,
            fade_ms: own.whole(0x144035557, "488d88", 4)?,
            show_wait_ms: own.whole(0x144032392, "be", 4)?,
            event_ms: own.whole(0x144032397, "b8", 4)?,
            percent: own.whole(0x140ED4B49, "ba", 4)?,
            sure_percent: own.whole(0x14402DCD8, "ba", 4)?,
            accepted_states: own.whole(0x140D568C4, "ba", 4)?,
            night,
            reach: tick.and_then(|tick| {
                own.reach(
                    [
                        (0x141864F52, "81e1????????0f297c2420", 2),
                        (0x141864F7C, "6bc0??2bc88bc1f3480f2af0", 2),
                        (0x140ED4FFF, "f20f1035????????", 4),
                        (0x140ED5229, "83c2??41b8????????413bd0", 2),
                        (0x140ED522C, "41b8????????413bd00fb6c2440f42c0", 2),
                    ],
                    tick,
                )
            }),
        })
    }

    fn read_117(own: &Reader) -> Result<Self, String> {
        let chance = own.code(0x152188381, "48c7879c000000", 4)?;
        // mov eax, [memory]; sub eax, number
        let ring = own.target(0x1482F2F4D, "8b05")?;
        let ring = own
            .program
            .exactly(ring)
            .map(u32::from_le_bytes)
            .ok_or("the ring's start: NOT FOUND")?;
        let property = |number| own.name(0x1427A0747, "4c8d35", number);
        let night = own.night(
            [
                (0x142CFDE07, "49f7e0c5f857c048c1ea05486bc2??4c2bc07807", 14),
                (0x143C2DD12, "8d46??4080c60f400fb6cebe????????3bc60f47ce", 2),
                (0x143723A28, "488b9b080600004883c3??eb03488bdfc5fa10842490000000", 10),
            ],
            12,
        );
        let tick = night.map(|own| own.tick);
        Ok(Self {
            usual: Usual {
                actor_count: own.whole(0x15218836D, "c78794000000", 4)?,
                most_actors: own.whole(0x152188377, "c78798000000", 4)?,
                create_chance: number(&chance.1),
                render_flags: number(&chance.1) >> 32,
            },
            chance: Chance::Anno117 {
                shift: own.bits(0x14456CA55, "c1e8", 1)?,
                step: own.float(0x14456CA5D, "c5fa591d")?,
                events: Events {
                    seeds: own.whole(0x144572BF1, "4869d1", 4)?,
                    weight_steps: own.whole(0x140458B5E, "4869c1", 4)? as u64,
                    weight_top: own.float(0x140458B6E, "c5fa5e0d")?,
                    ring_factor: own.bits(0x1482F2E1D, "69c2", 4)?,
                    ring_add: own.bits(0x1482F2E23, "b9", 4)?,
                    ring_warmup: own.whole(0x1482F2E28, "bf", 4)?,
                    ring_at: ring.wrapping_sub(own.bits(0x1482F2F53, "2d", 4)?) as usize,
                    ring_other: own.bits(0x1482F2F5A, "c74304", 4)? as usize,
                    ring_last: own.bits(0x1482F2F77, "c703", 4)? as usize,
                    ring_turn: own.bits(0x1482F2FA5, "c1c0", 1)?,
                    ring_turn_other: own.bits(0x1482F2FA8, "41c1c0", 1)?,
                },
            },
            own_117: Some(Own117 {
                old_speed_share: own.float(0x14457223E, "c5fa5905")?,
                random_walk_factor: f32::from_bits(own.bits(0x14456C8A8, "c74028", 4)?).into(),
                no_floor: own.float(0x142D2634C, "c57a102d")?,
                race_track: property(own.whole(0x143725328, "ba", 4)?)?,
                monument_event: property(own.whole(0x143725D99, "ba", 4)?)?,
                movement_feedback: property(own.whole(0x1429F90A3, "b8", 4)?)?,
                music_hall: own.name(
                    0x1428DC92B,
                    "4c8d35",
                    own.whole(0x143725399, "66837810", 1)?,
                )?,
                factory: property(own.whole(0x143725241, "ba", 4)?)?,
                idle: own.whole(IDLE.0, IDLE.1, 1)?,
                legacy: own.legacy()?,
            }),
            seed_shift: own.bits(0x14456C2B2, "c1e9", 1)?,
            seed_factor: own.bits(0x14456C2B7, "69c9", 4)?,
            seed_words: own.whole(0x14456C2CA, "4881fb", 4)?,
            milliseconds: own.float(0x1404C5F12, "c5fa5905")?,
            two_pi: own.float(0x1404EC618, "c5fa1035")?,
            radians: own.float(0x14456D27B, "c5fa1015")?,
            primitive_merge: own.float(0x1404EC49A, "c5fa1015")?,
            merge: own.float(0x1404ED7F2, "c5fa1015")?,
            speed_limit: own.float(0x1404ED78A, "c5fa1005")?,
            start_turn_angle: own.float(0x1404EDADA, "c5f82f3d")?,
            full_movement: own.float(0x1404EDAE8, "c5fa1005")?,
            movement_percent: own.float(0x1404EDBFD, "c5f25905")?,
            movement_floor: own.float(0x1404EDC05, "c5fa1015")?,
            push_mean: own.float(0x1404F0C8B, "c5f25e0d")?,
            push_seconds: own.float(0x1404F0C97, "c5f82f05")?,
            push_angle: own.float(0x1404F0CAE, "c5f82f1d")?,
            push_share: own.float(0x1404F0CC0, "c5fa1005")?,
            corner_leg: own.float(0x1404EDE4B, "c5fa1005")?,
            fold_dot: own.float(0x1404EE084, "c5f82f0d")?,
            straight_dot: own.float(0x1404EE08E, "c5fa1025")?,
            straight_leg: own.float(0x1404EE0BC, "c5fa1005")?,
            half: own.float(0x1404EFF88, "c57a102d")?,
            corner_floor: own.float(0x1404EE2E1, "c5fa1005")?,
            quarter_turn: own.float(0x1404EE4A8, "c5fa100d")?,
            arc_steps: [own.whole(0x1404EDD58, "ba", 4)?; 3],
            fewest_samples: own.whole(0x1404EE387, "41be", 4)?,
            most_samples: own.whole(0x1404EE394, "41be", 4)?,
            blend_next: None,
            blend_own: own.float(0x1404EE76C, "c57a1005")?,
            blend_first: own.float(0x1404EE774, "c57a101d")?,
            short_segment: own.float(0x1404EFF32, "c5fa1005")?,
            ramp_slack: own.float(0x1404F0429, "c5fa1005")?,
            smooth_seconds: own.float(0x1404EE996, "c57a101d")?,
            smooth_floor: own.float(0x1404EE99E, "c57a1025")?,
            end_turn: own.float(0x1404EF1DB, "c5fa100d")?,
            fade_rate: own.float(0x144577BDF, "c57a100d")?,
            fade_ms: own.whole(0x144577BBB, "488d88", 4)?,
            show_wait_ms: own.whole(0x1445752B2, "bd", 4)?,
            event_ms: own.whole(0x1445752BA, "b8", 4)?,
            percent: own.whole(0x143C2D58D, "486bc1", 1)?,
            sure_percent: own.whole(0x15215BA14, "41833b", 1)?,
            accepted_states: own.whole(0x1437235B6, "b8", 4)?,
            night,
            reach: tick.and_then(|tick| {
                own.reach(
                    [
                        (0x143E2E533, "81e3????????8bcb", 2),
                        (0x143E2E54F, "6bc1??488d0c7f2bd8", 2),
                        (0x143C2DBCF, "c5fb103d????????", 4),
                        (0x143C2DDC6, "80c2??83c1??3bce0fb6d20f47d6", 2),
                        (0x143C2DD1D, "be????????3bc60f47ce", 1),
                    ],
                    tick,
                )
            }),
        })
    }
}

/// Four bytes that are stored as eight.
fn number(raw: &[u8]) -> i64 {
    raw.try_into().map_or(0, |raw| i64::from(i32::from_le_bytes(raw)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cases_of_the_switch_are_followed() {
        let mut code = vec![0x41, 0x80, 0xf9, 1, 0x75, 7, 0xc7, 0x01, 0xe8, 3, 0, 0, 0xc3];
        code.extend([0x41, 0x80, 0xf9, 2, 0x0f, 0x85, 0, 0, 0, 0, 0xc7, 0x01, 0xe9, 3, 0, 0]);
        assert_eq!(variants(&code), [(1, 1000), (2, 1001)]);
    }
}
