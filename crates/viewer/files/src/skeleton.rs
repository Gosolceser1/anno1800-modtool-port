//! How the joints of a model stand while clips play.
//!
//! The twin of `SkinRig` in app/rdm_skin.py, which names the code of the games.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use crate::cfg;
use crate::clip::{Clip, Turn, dot, unit};
use crate::frames::{Packed, packed};
use crate::rdm::{Joint, Model, NO_PARENT, fnv1a};

/// Column by column, as OpenGL has them.
pub type Matrix = [f64; 16];
pub const UNMOVED: Matrix = standing([0.0, 0.0, 0.0, 1.0], [0.0; 3]);

/// What becomes of a joint that a clip does not move (`Animations::rule`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// It stands exactly on the joint before it, and carries those behind it. Beside a clip that moves it, the other one
    /// counts for its place; for its turn only where *turns* says so.
    Live { turns: bool },
    /// Its vertices stay where the mesh has them, and the joints behind it stand on nothing. Anno 1800 takes the poses
    /// of a clip once, at most so many seconds apart, and mixes these (0x1423a9730, 0x142399490). 0: not found.
    Baked { step: f64 },
}

impl Rule {
    /// csSampleCurves (animation.fx) gives every joint a turn, one that no track names the turn of nothing.
    pub const LIVE_117: Self = Self::Live { turns: true };
    /// The search for a joint that no track names ends behind both sums (0x14239908a), and the turn is made one of length
    /// 1 after them (0x14239a0af to 0x14239a12a).
    pub const LIVE_1800: Self = Self::Live { turns: false };

    pub fn is_live(self) -> bool {
        matches!(self, Self::Live { .. })
    }
}

#[derive(Clone, Debug)]
struct Bone {
    name: String,
    parent: Option<usize>,
    /// The first joint of its tree.
    root: usize,
    /// The way back from the pose in which the mesh stands, and that pose.
    back: Matrix,
    bind: Matrix,
    /// That way back as a turn and a place.
    way: (Turn, [f64; 3]),
}

/// The joints of a model, in the order in which its vertices name them.
#[derive(Clone, Debug)]
pub struct Skeleton {
    bones: Vec<Bone>,
}

/// Which track of a clip moves each joint of a skeleton. Copies of it share the poses.
#[derive(Clone, Debug)]
pub struct Bound(Arc<Tied>);

#[derive(Debug)]
struct Tied {
    tracks: Vec<Option<usize>>,
    /// For `Rule::Baked`, taken when the clip is seen for the first time.
    poses: OnceLock<Poses>,
}

impl PartialEq for Bound {
    fn eq(&self, other: &Self) -> bool {
        self.0.tracks == other.0.tracks
    }
}

/// The poses of a clip, evenly spread from its beginning to its end.
#[derive(Debug)]
struct Poses {
    /// How many there are but the first.
    last: usize,
    /// What moves the vertices of each joint, one pose after the other; None: the clip does not move it.
    joints: Vec<Option<Vec<Rows>>>,
}

/// Column by column without the last number of each, which is 0, 0, 0 and 1.
type Rows = [f32; 12];

impl Bound {
    /// The track of joint *index*; None: the clip does not move it.
    pub fn track(&self, index: usize) -> Option<usize> {
        self.0.tracks.get(index).copied().flatten()
    }
}

/// A clip that plays, and how much of what is seen is of it.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    pub clip: &'a Clip,
    pub bound: &'a Bound,
    /// Seconds into the clip.
    pub seconds: f64,
    pub share: f64,
}

impl Skeleton {
    /// None: the model has no joints.
    pub fn of(model: &Model) -> Option<Self> {
        let mut bones: Vec<Bone> = Vec::with_capacity(model.skeleton.len());
        for (place, Joint { name, parent, rotation, translation, .. }) in
            model.skeleton.iter().enumerate()
        {
            let parent = (*parent != NO_PARENT).then_some(usize::from(*parent));
            let way = (*rotation, translation.map(f64::from));
            let back = standing(way.0, way.1);
            let root = parent.map_or(place, |parent| bones[parent].root);
            bones.push(Bone {
                name: name.trim_end_matches('\0').into(),
                parent,
                root,
                back,
                bind: undone(&back),
                way,
            });
        }
        (!bones.is_empty()).then_some(Self { bones })
    }

    /// Joints and tracks belong together by name, letter for letter. Of joints with one name in one tree the first is
    /// moved. None: the clip moves no joint of this skeleton, and the game does not play it.
    pub fn bind(&self, clip: &Clip) -> Option<Bound> {
        let mut tracks = HashMap::new();
        for (place, track) in clip.tracks.iter().enumerate() {
            if !track.joint.is_empty() && !track.keys.is_empty() {
                tracks.entry(track.joint.as_str()).or_insert(place);
            }
        }
        let mut taken = HashSet::new();
        let of_one = |bone: &Bone| {
            tracks
                .get(bone.name.as_str())
                .copied()
                .filter(|&track| taken.insert((bone.root, track)))
        };
        let bound: Vec<Option<usize>> = self.bones.iter().map(of_one).collect();
        bound
            .iter()
            .any(Option::is_some)
            .then(|| Bound(Arc::new(Tied { tracks: bound, poses: OnceLock::new() })))
    }

    /// What moves the vertices of each joint, from where the mesh has them to where the clips put them, in the space of
    /// the mesh. The first of *layers* says which joints are moved at all; without one all stay.
    pub fn pose(&self, layers: &[Layer], rule: Rule) -> Vec<Matrix> {
        if layers.is_empty() {
            return vec![UNMOVED; self.bones.len()];
        }
        if let Rule::Baked { step } = rule {
            return self.baked(layers, step);
        }
        self.moved(layers, rule)
    }

    fn moved(&self, layers: &[Layer], rule: Rule) -> Vec<Matrix> {
        self.moves(layers, rule).map(|own| own.unwrap_or(UNMOVED)).collect()
    }

    /// None: nothing moves that joint.
    fn moves(&self, layers: &[Layer], rule: Rule) -> impl Iterator<Item = Option<Matrix>> + '_ {
        let mut stand: Vec<Option<Matrix>> = Vec::with_capacity(self.bones.len());
        for (place, bone) in self.bones.iter().enumerate() {
            let own = mixed(layers, place, rule).or(rule.is_live().then_some(UNMOVED));
            // A joint comes after that on which it stands (rdm.rs).
            let before = bone.parent.and_then(|parent| stand[parent]);
            stand.push(own.map(|own| before.map_or(own, |before| product(&before, &own))));
        }
        stand.into_iter().zip(&self.bones).map(|(stand, bone)| Some(product(&stand?, &bone.back)))
    }

    /// The poses that Anno 1800 keeps of a clip: as many as *step* asks for, and one more (0x1423a97f8 to 0x1423a980e).
    fn poses(&self, clip: &Clip, bound: &Bound, step: f64) -> Poses {
        let long = clip.seconds();
        let last = (long / step).ceil().max(0.0) as usize;
        let mut joints: Vec<Option<Vec<Rows>>> = (0..self.bones.len())
            .map(|joint| bound.track(joint).map(|_| Vec::with_capacity(last + 1)))
            .collect();
        for number in 0..=last {
            let seconds = if last > 0 { number as f64 * long / last as f64 } else { 0.0 };
            let alone = [Layer { clip, bound, seconds, share: 1.0 }];
            for (own, joint) in self.moves(&alone, Rule::Baked { step }).zip(&mut joints) {
                if let Some((own, joint)) = own.zip(joint.as_mut()) {
                    joint.push(std::array::from_fn(|at| own[at / 3 * 4 + at % 3] as f32));
                }
            }
        }
        Poses { last, joints }
    }

    /// The kept poses of all *layers*, added up by their shares. A clip that does not move a joint counts there as the
    /// mesh itself (0x1423994a8).
    fn baked(&self, layers: &[Layer], step: f64) -> Vec<Matrix> {
        let whole: f64 = layers.iter().map(|own| own.share.max(0.0)).sum();
        if step <= 0.0 || whole <= 0.0 {
            return vec![UNMOVED; self.bones.len()];
        }
        let mut found = vec![[0.0; 16]; self.bones.len()];
        for layer in layers.iter().filter(|own| own.share > 0.0) {
            let poses =
                layer.bound.0.poses.get_or_init(|| self.poses(layer.clip, layer.bound, step));
            let long = layer.clip.seconds();
            let place = if long > 0.0 {
                poses.last as f64 * (layer.seconds / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let first = (place as usize).min(poses.last);
            let (next, over) = ((first + 1).min(poses.last), place - place.floor());
            let share = layer.share / whole;
            for (sum, joint) in found.iter_mut().zip(&poses.joints) {
                let Some(joint) = joint else {
                    (0..4).for_each(|at| sum[5 * at] += share);
                    continue;
                };
                let (one, two) = (&joint[first], &joint[next]);
                for at in 0..12 {
                    let own = f64::from(one[at]) * (1.0 - over) + f64::from(two[at]) * over;
                    sum[at / 3 * 4 + at % 3] += share * own;
                }
                sum[15] += share;
            }
        }
        found
    }

    /// Where joint *index* itself stands in *pose*, for what hangs on it.
    pub fn stand(&self, pose: &[Matrix], index: usize) -> Option<Matrix> {
        Some(product(pose.get(index)?, &self.bones.get(index)?.bind))
    }

    /// Each joint that hangs on another one, with that one.
    pub fn pairs(&self) -> impl Iterator<Item = [usize; 2]> + '_ {
        self.bones.iter().enumerate().filter_map(|(at, own)| Some([at, own.parent?]))
    }

    /// Where a joint is while the mesh stands as it was made.
    pub fn rest(&self, index: usize) -> [f64; 3] {
        let bind = &self.bones[index].bind;
        [bind[12], bind[13], bind[14]]
    }

    /// As the graphics card gets it in Anno 117 (`CompressedBone`).
    pub fn packed(&self) -> impl Iterator<Item = Packed> + '_ {
        self.bones.iter().enumerate().map(|(at, own)| {
            let mut found = packed(own.way.0, own.way.1);
            found[3] |= own.parent.map_or(0, |parent| (at - parent) as u32) << 16;
            found
        })
    }

    pub fn joints(&self) -> usize {
        self.bones.len()
    }
}

/// Which joint of the *model* an entry of a .cfg means that hangs on it.
pub fn joint_of(model: &Model, joint: &cfg::Joint) -> Option<usize> {
    if joint.hash == 0 {
        return Some(joint.number as usize).filter(|&number| number < model.skeleton.len());
    }
    let hash = |name: &str| fnv1a(name.trim_end_matches('\0').as_bytes());
    model.skeleton.iter().position(|own| own.hash == joint.hash || hash(&own.name) == joint.hash)
}

/// The transform of the joint *place* on the one before it.
fn mixed(layers: &[Layer], place: usize, rule: Rule) -> Option<Matrix> {
    let of_one = |layer: &Layer| {
        let track = layer.bound.track(place)?;
        layer.clip.tracks.get(track)?.at(layer.seconds.clamp(0.0, layer.clip.seconds()))
    };
    if let [alone] = layers {
        return of_one(alone).map(|(turn, stand)| standing(turn, stand));
    }
    let all: Vec<_> = layers.iter().map(of_one).collect();
    let first = *all.iter().flatten().next()?;
    let (mut sum, mut turned, mut moved) = (0.0, [0.0; 4], [0.0; 3]);
    for (layer, own) in layers.iter().zip(all) {
        // A clip that does not move the joint still counts for the place, in 1800 too (0x142399dee, 0x14239a19c).
        let still = [0.0, 0.0, 0.0, if rule == Rule::LIVE_1800 { 0.0 } else { 1.0 }];
        let (other, stand) = own.unwrap_or((still, [0.0; 3]));
        let share = if dot(turned, other) < 0.0 { -layer.share } else { layer.share };
        turned.iter_mut().zip(other).for_each(|(sum, one)| *sum += one * share);
        moved.iter_mut().zip(stand).for_each(|(sum, one)| *sum += one * layer.share);
        sum += layer.share;
    }
    let is_nothing = sum <= 0.0;
    Some(if is_nothing {
        standing(first.0, first.1)
    } else {
        standing(unit(turned), moved.map(|one| one / sum))
    })
}

const fn standing([x, y, z, w]: Turn, [across, up, along]: [f64; 3]) -> Matrix {
    [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        0.0,
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        0.0,
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
        across,
        up,
        along,
        1.0,
    ]
}

/// First *b*, then *a*.
pub fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|at| (0..4).map(|step| a[4 * step + at % 4] * b[at / 4 * 4 + step]).sum())
}

/// The way back from *of*, which turns and moves only.
fn undone(of: &Matrix) -> Matrix {
    let mut found = UNMOVED;
    for row in 0..3 {
        for column in 0..3 {
            found[4 * column + row] = of[4 * row + column];
        }
        found[12 + row] = -(0..3).map(|axis| of[4 * row + axis] * of[12 + axis]).sum::<f64>();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Key, Track};

    const STILL: Turn = [0.0, 0.0, 0.0, 1.0];

    /// Three joints on each other, one metre apart.
    fn arm() -> Skeleton {
        let joint = |(place, name): (usize, &str)| Joint {
            name: name.into(),
            hash: 0,
            parent: if place == 0 { NO_PARENT } else { place as u16 - 1 },
            rotation: STILL,
            translation: [0.0, -(place as f32), 0.0],
        };
        let skeleton = ["arm", "elbow", "hand"].into_iter().enumerate().map(joint).collect();
        Skeleton::of(&Model {
            meshes: Vec::new(),
            materials: Vec::new(),
            skeleton,
            is_skinned: true,
        })
        .unwrap()
    }

    fn clip(joints: &[(&str, f64)]) -> Clip {
        let track = |&(joint, up): &(&str, f64)| Track {
            joint: joint.into(),
            keys: vec![Key { turn: STILL, place: [0.0, up, 0.0], time: 0.0 }],
        };
        Clip {
            name: String::new(),
            rate: 0,
            length: 1.0,
            tracks: joints.iter().map(track).collect(),
        }
    }

    fn heights(own: &Skeleton, layers: &[Layer], rule: Rule) -> Vec<f64> {
        let pose = own.pose(layers, rule);
        (0..pose.len()).map(|index| own.stand(&pose, index).unwrap()[13]).collect()
    }

    #[test]
    fn joints_that_no_track_names_follow_the_rule() {
        let (own, clip) = (arm(), clip(&[("arm", 5.0), ("hand", 1.0)]));
        let bound = own.bind(&clip).unwrap();
        let layers = [Layer { clip: &clip, bound: &bound, seconds: 0.0, share: 1.0 }];
        for live in [Rule::LIVE_117, Rule::LIVE_1800] {
            assert_eq!(heights(&own, &layers, live), [5.0, 5.0, 6.0]);
        }
        let baked = Rule::Baked { step: 0.1 };
        assert_eq!(heights(&own, &layers, baked), [5.0, 1.0, 1.0]);
        assert_eq!(heights(&own, &[], baked), [0.0, 1.0, 2.0]);
        assert_eq!(own.bind(&self::clip(&[("Arm", 1.0)])), None);
    }

    /// Halfway through a quarter turn a line between two poses is shorter than the turn itself: so it is in the game.
    #[test]
    fn baked_poses_are_added_up() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let key = |time, turn| Key { turn, place: [0.0; 3], time };
        let keys = vec![key(0.0, STILL), key(1.0, [0.0, 0.0, half, half])];
        let tracks = vec![Track { joint: "arm".into(), keys }];
        let turning = Clip { name: String::new(), rate: 0, length: 1.0, tracks };
        let own = arm();
        let pose = |seconds, step| {
            let bound = own.bind(&turning).unwrap();
            let layers = [Layer { clip: &turning, bound: &bound, seconds, share: 0.5 }];
            own.pose(&layers, Rule::Baked { step })[0]
        };
        assert!((pose(0.5, 1.0)[0] - 0.5).abs() < 1e-6);
        assert!((pose(0.5, 0.5)[0] - half).abs() < 1e-6 && (pose(1.0, 0.3)[0]).abs() < 1e-6);
        // Four steps of 0.25 s, not three of 0.3 and a rest.
        let quarter = own.pose(
            &[Layer {
                clip: &turning,
                bound: &own.bind(&turning).unwrap(),
                seconds: 0.25,
                share: 1.0,
            }],
            Rule::LIVE_1800,
        );
        assert!((pose(0.25, 0.3)[0] - quarter[0][0]).abs() < 1e-6);
        assert_eq!(pose(0.5, 0.0), UNMOVED);
        // The other clip leaves the arm alone: half of each.
        let (other, turned) = (clip(&[("hand", 0.0)]), own.bind(&turning).unwrap());
        let still = own.bind(&other).unwrap();
        let layers = [
            Layer { clip: &turning, bound: &turned, seconds: 1.0, share: 1.0 },
            Layer { clip: &other, bound: &still, seconds: 0.0, share: 1.0 },
        ];
        let both = own.pose(&layers, Rule::Baked { step: 0.1 });
        assert!((both[0][0] - 0.5).abs() < 1e-6 && (both[0][15] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn clips_are_mixed_by_their_shares() {
        let (own, low, high) = (arm(), clip(&[("arm", 1.0)]), clip(&[("arm", 5.0)]));
        let (one, two) = (own.bind(&low).unwrap(), own.bind(&high).unwrap());
        let layers = [
            Layer { clip: &low, bound: &one, seconds: 0.0, share: 0.75 },
            Layer { clip: &high, bound: &two, seconds: 0.0, share: 0.25 },
        ];
        assert_eq!(heights(&own, &layers, Rule::LIVE_117)[0], 2.0);
        // One of the two leaves the hand alone.
        let hand = clip(&[("arm", 1.0), ("hand", 4.0)]);
        let bound = own.bind(&hand).unwrap();
        let both = [Layer { clip: &hand, bound: &bound, seconds: 0.0, share: 0.5 }, layers[0]];
        let both = both.map(|own| Layer { share: 0.5, ..own });
        for live in [Rule::LIVE_117, Rule::LIVE_1800] {
            assert_eq!(heights(&own, &both, live)[2], 3.0);
        }
    }

    /// A quarter turn with a quarter of the weight, beside a clip that has no track for the joint.
    #[test]
    fn a_clip_without_a_track_turns_only_in_anno_117() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let keys = vec![Key { turn: [0.0, 0.0, half, half], place: [1.0, 2.0, 3.0], time: 0.0 }];
        let tracks = vec![Track { joint: "arm".into(), keys }];
        let turned = Clip { name: String::new(), rate: 0, length: 1.0, tracks };
        let (own, other) = (arm(), clip(&[("hand", 0.0)]));
        let (one, two) = (own.bind(&turned).unwrap(), own.bind(&other).unwrap());
        for (share, on_117) in [(0.25, 21.598), (0.75, 68.402)] {
            let layers = [
                Layer { clip: &other, bound: &two, seconds: 0.0, share: 1.0 - share },
                Layer { clip: &turned, bound: &one, seconds: 0.0, share },
            ];
            for (live, degrees) in [(Rule::LIVE_1800, 90.0), (Rule::LIVE_117, on_117)] {
                let found = own.stand(&own.pose(&layers, live), 0).unwrap();
                let turn = found[1].atan2(found[0]).to_degrees();
                assert!((turn - degrees).abs() < 0.01, "{live:?}: {turn}");
                let place = [1.0, 2.0, 3.0].map(|own| own * share);
                assert!((0..3).all(|at| (found[12 + at] - place[at]).abs() < 1e-9), "{found:?}");
            }
        }
    }

    /// ANNO_GAMES: how far the kept poses of Anno 1800 are from the clip itself, for every joint, and how long both take.
    #[test]
    #[ignore = "needs the games"]
    fn kept_poses_of_all_objects() {
        use crate::animation::Animations;
        use crate::game::{Game, Which};
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let animations = Animations::open(&game).unwrap();
            assert!(animations.missing.is_empty(), "{:?}", animations.missing);
            let (mut all, mut poses, mut far, mut took) = (0, 0_usize, Vec::new(), [0.0; 3]);
            for cfg in game.names().filter(|own| own.ends_with(".cfg")).step_by(4) {
                let Ok(bytes) = game.bytes(cfg) else { continue };
                let root = cfg::Node::read(&String::from_utf8_lossy(&bytes));
                let rule = animations.rule(&root);
                let Rule::Baked { step } = rule else { continue };
                assert!((step - 0.1).abs() < 1e-6 && game.which == Which::Anno1800);
                for (number, model) in root.entries("models", "MODEL").enumerate() {
                    let mesh = cfg::resolved(cfg, model.value("filename"));
                    let Some(mesh) =
                        game.bytes(&mesh).ok().and_then(|own| crate::rdm::read(&own, false).ok())
                    else {
                        continue;
                    };
                    let Some(own) = Skeleton::of(&mesh).filter(|_| mesh.is_skinned) else {
                        continue;
                    };
                    for file in animations
                        .of(&game, cfg, &root, number)
                        .into_iter()
                        .flatten()
                        .map(|own| own.file)
                    {
                        let Ok(clip) = animations.clip(&game, &file) else { continue };
                        let Some(bound) = own.bind(&clip) else { continue };
                        all += 1;
                        let mut most = 0.0_f64;
                        for look in 0..12 {
                            let seconds = clip.seconds() * (f64::from(look) + 0.37) / 12.0;
                            let layers =
                                [Layer { clip: &clip, bound: &bound, seconds, share: 1.0 }];
                            let begins = std::time::Instant::now();
                            let kept = own.pose(&layers, rule);
                            let between = std::time::Instant::now();
                            let exact = own.moved(&layers, rule);
                            took[usize::from(look > 0)] += (between - begins).as_secs_f64();
                            took[2] += between.elapsed().as_secs_f64();
                            poses += 1;
                            for joint in 0..own.joints() {
                                let at = |pose: &[Matrix]| {
                                    own.stand(pose, joint).map(|own| [own[12], own[13], own[14]])
                                };
                                let (a, b) = (at(&kept).unwrap(), at(&exact).unwrap());
                                most = most.max(
                                    (0..3)
                                        .map(|axis| (a[axis] - b[axis]).powi(2))
                                        .sum::<f64>()
                                        .sqrt(),
                                );
                            }
                        }
                        far.push((most, file));
                    }
                }
            }
            far.sort_by(|a, b| b.0.total_cmp(&a.0));
            let over = |least: f64| far.iter().filter(|own| own.0 > least).count();
            println!(
                "KEPT {:?}: {all} clips, {poses} poses; over 1 cm {}, over 5 cm {}",
                game.which,
                over(0.01),
                over(0.05)
            );
            println!("KEPT the farthest: {:?}", far.iter().take(5).collect::<Vec<_>>());
            println!(
                "KEPT seconds: the first time {:.2}, then {:.3}, from the clip itself {:.3}",
                took[0], took[1], took[2]
            );
        }
    }
}
