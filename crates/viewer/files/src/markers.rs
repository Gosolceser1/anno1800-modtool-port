//! What the game itself uses of an object and never draws: the boxes and outlines of the .ifo
//! beside its .cfg. The twin of app/ifo_markers.py; both games write them alike. Counted over
//! every shipped .ifo in docs/shared/engine/game-data-scan.md section 6. Grids and height maps
//! (FeedbackArea, MeshHeightmap) and the Spline of Anno 1800 are not read.
use crate::cfg::Node;
use crate::game::Game;

/// Where fire, damage and people begin, what a click hits, and how large the object is.
pub const BOXES: [&str; 5] = ["Dummy", "IntersectBox", "HitBox", "BoundingBox", "MeshBoundingBox"];
/// The ground that a building takes.
pub const BUILDS: &str = "BuildBlocker";
/// Lines on the ground: the footprint, where nobody walks, water and paths.
pub const OUTLINES: [&str; 10] = [
    BUILDS,
    "UnevenBlocker",
    "FeedbackBlocker",
    "PriorityFeedbackBlocker",
    "QuayArea",
    "InvisibleQuayArea",
    "WaterBlocker",
    "PathBlocker",
    "ExtraBlocker",
    "AirBlocker",
];
/// What dummies are named by. A file of Anno 117 says two of them 1.3 million times, 102 MB.
const TAGS: [&str; 2] = ["<MetaTags>", "</MetaTags>"];

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// One of BOXES.
    pub kind: &'static str,
    pub name: String,
    pub place: [f64; 3],
    pub turn: [f64; 4],
    /// From its middle to its sides.
    pub half: [f64; 3],
}

/// All of one file, in the space of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Markers {
    /// The .ifo; "": there is none.
    pub path: String,
    pub boxes: Vec<Marker>,
    /// Each one's kind, of OUTLINES, and its corners: x and z.
    pub outlines: Vec<(&'static str, Vec<[f64; 2]>)>,
}

impl Markers {
    /// Those beside the *cfg*; nothing without a readable .ifo.
    pub fn read(cfg: &str, game: &Game) -> Self {
        let path = cfg.strip_suffix(".cfg").map(|own| format!("{own}.ifo")).unwrap_or_default();
        let bytes = game.bytes(&path).ok();
        bytes.map_or(Self::default(), |own| Self {
            path,
            ..Self::of_text(&String::from_utf8_lossy(&own))
        })
    }

    /// A number that is not there is 0, and the last of a rotation 1: the games leave them out.
    fn of_text(text: &str) -> Self {
        let file = Node::read(&without_tags(text));
        let Some(root) = file.children.first() else { return Self::default() };
        let of = |kind: &str| {
            let kind = kind.to_lowercase();
            root.children.iter().filter(move |own| own.name == kind)
        };
        let boxes = BOXES.iter().flat_map(|&kind| of(kind).map(move |own| marker(kind, own)));
        let outlines = OUTLINES.iter().flat_map(|&kind| {
            of(kind).map(move |own| {
                let points = own.children.iter().filter(|point| point.name == "position");
                (kind, points.map(|own| ["xf", "zf"].map(|axis| number(own, axis))).collect())
            })
        });
        let boxes = boxes.collect();
        let outlines = outlines.filter(|own: &(_, Vec<_>)| own.1.len() > 1).collect();
        Self { path: String::new(), boxes, outlines }
    }

    /// The outlines of that *kind*.
    pub fn of_kind(&self, kind: &str) -> impl Iterator<Item = &Vec<[f64; 2]>> {
        self.outlines.iter().filter(move |own| own.0 == kind).map(|own| &own.1)
    }

    /// How many there are of each kind that is there.
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        let mut found: Vec<(&'static str, usize)> = Vec::new();
        let kinds = self.boxes.iter().map(|own| own.kind);
        for kind in kinds.chain(self.outlines.iter().map(|own| own.0)) {
            match found.iter_mut().find(|own| own.0 == kind) {
                Some(own) => own.1 += 1,
                None => found.push((kind, 1)),
            }
        }
        found
    }
}

fn number(own: &Node, name: &str) -> f64 {
    own.number(name).unwrap_or(0.0)
}

fn marker(kind: &'static str, own: &Node) -> Marker {
    let of = |name: &str| {
        let own = own.child(name);
        ["xf", "yf", "zf"].map(|axis| own.map_or(0.0, |own| number(own, axis)))
    };
    let name = own.value("name").trim();
    let last = own.child("rotation").and_then(|own| own.number("wf")).unwrap_or(1.0);
    let [x, y, z] = of("rotation");
    Marker {
        kind,
        name: if name.is_empty() { kind } else { name }.into(),
        place: of("position"),
        turn: [x, y, z, last],
        half: of("extents"),
    }
}

fn without_tags(text: &str) -> String {
    let mut parts = text.split(TAGS[0]);
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |own, part| own + part.split_once(TAGS[1]).map_or(part, |own| own.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_has_its_corners_in_order() {
        let text = "<Info><BuildBlocker><Position><xf>-2</xf><zf>1.5</zf></Position><Position />
            <Position><zf>3</zf></Position></BuildBlocker><BuildBlocker><Position /></BuildBlocker>
            <WaterBlocker><Position /><Position /></WaterBlocker></Info>";
        let own = Markers::of_text(text);
        let builds: Vec<_> = own.of_kind(BUILDS).collect();
        assert_eq!(builds, [&vec![[-2.0, 1.5], [0.0, 0.0], [0.0, 3.0]]]);
        assert_eq!(own.counts(), [(BUILDS, 1), ("WaterBlocker", 1)]);
        assert_eq!(Markers::of_text(""), Markers::default());
    }

    #[test]
    fn a_box_says_where_it_is_and_which_way() {
        let text = "<Info><Dummy><Name>FireDummy_1</Name><Position><xf>1</xf></Position>
            <Rotation><yf>0.5</yf></Rotation><Extents><xf>2</xf><yf>3</yf><zf>4</zf></Extents>
            <MetaTags><Tag><Value>7</Value></Tag></MetaTags></Dummy><HitBox /></Info>";
        let own = Markers::of_text(text).boxes;
        assert_eq!((own[0].kind, own[0].name.as_str()), ("Dummy", "FireDummy_1"));
        assert_eq!((own[0].place, own[0].half), ([1.0, 0.0, 0.0], [2.0, 3.0, 4.0]));
        assert_eq!(own[0].turn, [0.0, 0.5, 0.0, 1.0]);
        assert_eq!((own[1].kind, own[1].name.as_str()), ("HitBox", "HitBox"));
    }
}
