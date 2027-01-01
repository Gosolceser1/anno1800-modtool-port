//! What a cloth hangs on: the shapes of a .cfg's <Collisions>, which its CLOTH entries name by <CollisionIndex>.
//!
//! PROVEN in each exe on its own. Anno117.exe (analysed build): reader 0x14231d610, names 0x145568478, the index
//! 0x1425332f0, the space 0x142312bb0. Anno1800.exe: reader 0x141c949a0, names 0x1451f0840, the index 0x141c931b0 and
//! 0x141d88420, the space 0x141c87d70. A shape can be off in 1800 (bit 0 of +0x38): each update puts
//! it on (0x141c9439e), unless the part itself is hidden (0x141c9429f, 0x141c942c6).
//!
//! Left out: a shape or cloth that hangs on a bone alone (5 cloths and 2 shapes of 117, none of 1800), because the two
//! then move against each other.
use crate::cfg::{Node, Place, multiplied, rotated};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// All below its y is outside.
    Plane,
    Sphere,
    /// Along its y, with round ends.
    Cylinder { length: f64, radius: f64 },
    /// So far to either side.
    Box([f64; 3]),
}

/// One of them, as seen from the cloth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub at: [f64; 3],
    pub turn: [f64; 4],
    pub scale: f64,
}

fn kind(entry: &Node) -> Option<Kind> {
    let number = |name: &str| entry.number(name);
    Some(match entry.value("collisiontype").to_lowercase().as_str() {
        "plane" => Kind::Plane,
        "sphere" => Kind::Sphere,
        "cylinder" => Kind::Cylinder { length: number("length")?, radius: number("radius")? },
        "box" => Kind::Box([number("extents.x")?, number("extents.y")?, number("extents.z")?]),
        _ => return None,
    })
}

/// Those of *entry*, which stands at *stands* in its file, and which it names in vain.
pub(super) fn of(root: &Node, entry: &Node, stands: &Place, raised: u32) -> (Vec<Shape>, Vec<String>) {
    let mut named = Vec::new();
    crate::parts::gather(entry, "collisionindex", &mut named);
    let (mut found, mut left_out) = (Vec::new(), Vec::new());
    if named.is_empty() {
        return (found, left_out);
    }
    let shapes: Vec<&Node> = root.entries("collisions", "COLLISION").collect();
    let joint = entry.place(raised).1;
    for index in named.into_iter().filter_map(|own| own.text.parse::<usize>().ok()) {
        let shape = shapes.get(index).and_then(|own| Some((kind(own)?, own.place(raised))));
        let why = match shape {
            None => "there is no such shape",
            Some((_, (_, other))) if other != joint => "one of the two hangs on a joint",
            Some(_) if stands.scale[0] == 0.0 => "the cloth has no size",
            Some((kind, (place, _))) => {
                found.push(seen_from(stands, kind, &place));
                continue;
            }
        };
        left_out.push(format!("shape {index} of a cloth: {why}"));
    }
    (found, left_out)
}

fn seen_from(cloth: &Place, kind: Kind, own: &Place) -> Shape {
    let [x, y, z, w] = cloth.rotation;
    let back = [-x, -y, -z, w];
    let away = std::array::from_fn(|axis| own.position[axis] - cloth.position[axis]);
    let scale = cloth.scale[0];
    Shape {
        kind,
        at: rotated(back, away).map(|value| value / scale),
        turn: multiplied(back, own.rotation),
        scale: own.scale[0] / scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_seen_from_the_cloth() {
        let text = "<Clothes><Config><ConfigType>CLOTH</ConfigType><CollisionIndex>0</CollisionIndex>\
            <CollisionIndex>7</CollisionIndex><Position.x>2</Position.x><Scale>2</Scale></Config></Clothes>\
            <Collisions><Config><ConfigType>COLLISION</ConfigType><CollisionType>Sphere</CollisionType>\
            <Position.x>6</Position.x><Scale>3</Scale></Config></Collisions>";
        let root = Node::read(text);
        let entry = root.entries("clothes", "CLOTH").next().unwrap();
        let (found, left_out) = of(&root, entry, &entry.place(0).0, 0);
        assert_eq!((found[0].kind, found[0].at, found[0].scale), (Kind::Sphere, [2.0, 0.0, 0.0], 1.5));
        assert_eq!((found.len(), left_out.len()), (1, 1));
    }
}
