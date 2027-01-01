//! The text of a .cfg as a tree, its entries, and where each of them stands.
//!
//! An entry (MODEL, FILE, DECAL, ...) starts from the state of the CFG it is in, and the steps of its
//! `<Transformer>` run on that state in the order of the file. app/transform_steps.py names the code of both games
//! that does this. Each game was read on its own, and both do the same.

/// One element. Names are in lower case, because the files do not always keep theirs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    /// What stands in it before its first child, without the space around it.
    pub text: String,
    pub children: Vec<Node>,
}

/// The name of an element without what else its tag has. The files of Anno 2070 put `m_` before each.
fn name_of(tag: &str) -> String {
    let name =
        tag.split(|letter: char| letter.is_whitespace() || letter == '/').next().unwrap_or("");
    let name = name.strip_prefix("m_").unwrap_or(name);
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.to_lowercase() }
}

impl Node {
    /// Read a text. An end without a name (`</>`) closes what is open, an end of something that is not open is
    /// left out, and what is still open at the end is closed there.
    pub fn read(text: &str) -> Self {
        let mut open = vec![Self::default()];
        let mut rest = text;
        while let Some(start) = rest.find('<') {
            let (before, tag) = rest.split_at(start);
            if let Some(inside) = open.last_mut()
                && inside.children.is_empty()
                && inside.text.is_empty()
            {
                inside.text = before.trim().to_string();
            }
            if let Some(comment) = tag.strip_prefix("<!--") {
                rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
                continue;
            }
            let Some(end) = tag.find('>') else { break };
            let inside = &tag[1..end];
            rest = &tag[end + 1..];
            if let Some(name) = inside.strip_prefix('/') {
                // Nearly always the last one opened ends, and no name has to be made for that.
                let is_last = |own: &Self| own.name.eq_ignore_ascii_case(name);
                if open.len() > 1 && open.last().is_some_and(is_last) {
                    close(&mut open);
                    continue;
                }
                let name = name_of(name);
                let place =
                    open.iter().skip(1).rposition(|one| name.is_empty() || one.name == name);
                let Some(place) = place else { continue };
                while open.len() > place + 1 {
                    close(&mut open);
                }
            } else if !inside.starts_with(['?', '!']) {
                // `<Normal [ModelCommon]>`: what a group of a material belongs to counts as its text.
                let group =
                    inside.split_once(" [").map_or(String::new(), |(_, class)| format!("[{class}"));
                open.push(Self { name: name_of(inside), text: group, ..Self::default() });
                if inside.ends_with('/') {
                    close(&mut open);
                }
            }
        }
        while open.len() > 1 {
            close(&mut open);
        }
        open.pop().unwrap_or_default()
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|one| one.name == name)
    }

    /// The first element of that name in the order of the text, however deep.
    pub fn find(&self, name: &str) -> Option<&Self> {
        self.children
            .iter()
            .find_map(|one| if one.name == name { Some(one) } else { one.find(name) })
    }

    /// The numbers of the children that lead to what `find` finds.
    pub(crate) fn way_to(&self, name: &str) -> Option<Vec<usize>> {
        self.children.iter().enumerate().find_map(|(at, one)| {
            let mut way = if one.name == name { Vec::new() } else { one.way_to(name)? };
            way.insert(0, at);
            Some(way)
        })
    }

    pub(crate) fn find_mut(&mut self, name: &str) -> Option<&mut Self> {
        let at =
            self.children.iter().position(|one| one.name == name || one.find(name).is_some())?;
        let own = &mut self.children[at];
        if own.name == name { Some(own) } else { own.find_mut(name) }
    }

    /// What a child of it says; "" without one.
    pub fn value(&self, name: &str) -> &str {
        self.child(name).map_or("", |one| &one.text)
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.value(name).parse().ok()
    }

    pub(crate) fn numbers<const N: usize>(
        &self,
        name: &str,
        axes: [char; N],
        without: [f64; N],
    ) -> [f64; N] {
        std::array::from_fn(|axis| {
            self.number(&format!("{name}.{}", axes[axis])).unwrap_or(without[axis])
        })
    }

    /// The bits of a mask; the files write some as negative numbers.
    pub fn bits(&self, name: &str) -> u32 {
        self.value(name).parse::<i64>().map_or(0, |value| value as u32)
    }

    /// Give its child of that name another text, or a child of that name.
    pub(crate) fn set(&mut self, name: &str, text: &str) {
        match self.children.iter_mut().find(|one| one.name == name) {
            Some(own) => own.text = text.into(),
            None => self.children.push(Self {
                name: name.into(),
                text: text.into(),
                children: Vec::new(),
            }),
        }
    }

    pub fn is_type(&self, name: &str) -> bool {
        self.name == "config" && self.value("configtype").eq_ignore_ascii_case(name)
    }

    /// The entries of a type in the list *section*, such as MODEL in Models.
    pub fn entries<'a>(&'a self, section: &str, kind: &'a str) -> impl Iterator<Item = &'a Self> {
        self.find(section)
            .into_iter()
            .flat_map(|list| &list.children)
            .filter(move |one| one.is_type(kind))
    }

    pub(crate) fn steps(&self) -> impl Iterator<Item = &Self> {
        self.child("transformer")
            .into_iter()
            .flat_map(|list| &list.children)
            .filter(|one| one.name == "config")
    }

    /// The bits that it waits for to be shown; 0: none.
    pub fn need(&self) -> u32 {
        self.steps()
            .find(|one| one.is_type("VISIBILITY_TRANSFORM"))
            .map_or(0, |one| one.bits("conditions"))
    }

    /// The state in which it is drawn. One that is shown although nothing raises the bits that it waits for
    /// stands as in the lowest state that shows it.
    pub(crate) fn drawn_state(&self, raised: u32) -> u32 {
        let need = self.need();
        if need == 0 || raised & need != 0 { raised } else { raised | need.isolate_lowest_one() }
    }

    /// Its steps that run while the bits *raised* are up.
    fn running(&self, raised: u32) -> impl Iterator<Item = &Self> {
        let state = self.drawn_state(raised);
        self.steps().filter(move |step| {
            let conditions = step.bits("conditions");
            conditions == 0 || state & conditions != 0
        })
    }

    /// The bits that its steps of that *kind* put up in their `Flags`.
    pub(crate) fn flags(&self, kind: &str, raised: u32) -> u32 {
        self.running(raised)
            .filter(|step| step.is_type(kind))
            .fold(0, |all, step| all | step.bits("flags"))
    }

    /// The last step that sets it on the ground: where it stands before that step, and how high above the ground
    /// *height* puts it there (None: that step does not).
    pub(crate) fn grounded(
        &self,
        raised: u32,
        height: impl Fn(&Self) -> Option<f64>,
    ) -> Option<(Place, f64)> {
        let (mut place, mut found) = (Place::default(), None);
        for step in self.running(raised) {
            if let Some(height) = height(step) {
                found = Some((place, height));
            } else if step.is_type("ORIENTATION_TRANSFORM") {
                place.turn(step);
            }
        }
        found
    }

    /// Where it stands in the CFG while the bits *raised* are up, and the joint that it hangs on.
    pub fn place(&self, raised: u32) -> (Place, Option<Joint>) {
        let ran = self.ran(raised);
        let mut place = Place { scale: ran.scale, ..Place::default() };
        ran.steps.into_iter().for_each(|step| place.then(step));
        (place, ran.joint)
    }

    /// Where it stands before that *step* of it runs. None: a joint takes over behind the step.
    pub(crate) fn before(&self, raised: u32, step: &Self) -> Option<Place> {
        let joints = |raised| self.ran(raised).joint.is_some();
        let mut cut = self.clone();
        let steps = cut.children.iter_mut().find(|own| own.name == "transformer")?;
        let at =
            self.child("transformer")?.children.iter().position(|own| std::ptr::eq(own, step))?;
        steps.children.truncate(at);
        // What it is drawn in depends on all of its steps.
        let raised = self.drawn_state(raised);
        (joints(raised) == cut.ran(raised).joint.is_some()).then(|| cut.place(raised).0)
    }

    /// The same step by step.
    pub(crate) fn ran(&self, raised: u32) -> Ran {
        let mut ran = Ran { joint: None, scale: [1.0; 3], steps: Vec::new() };
        if self.child("transformer").is_none() {
            ran.steps.push(Place::of(self));
            return ran;
        }
        for step in self.running(raised) {
            if step.is_type("ORIENTATION_TRANSFORM") {
                ran.steps.push(Place::of(step));
            } else if step.is_type("BONELINK_TRANSFORM")
                && let Some(found) = Joint::of(step)
            {
                // The joint's pose takes the place of what was before it, all but the scale.
                ran.joint = Some(found);
                ran.scale =
                    ran.steps.drain(..).fold(ran.scale, |scale, step| product(scale, step.scale));
            }
        }
        ran
    }
}

/// What the steps of an entry do.
pub(crate) struct Ran {
    pub joint: Option<Joint>,
    /// How large the state is where the last joint takes over.
    pub scale: [f64; 3],
    /// What runs behind that joint, or all of it without one.
    pub steps: Vec<Place>,
}

fn close(open: &mut Vec<Node>) {
    if let Some(done) = open.pop()
        && let Some(above) = open.last_mut()
    {
        above.children.push(done);
    }
}

/// The joint of another model that an entry hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub model: u32,
    /// FNV-1a of its name; 0: its number says which it is.
    pub hash: u32,
    pub number: u32,
    pub skeleton: u32,
}

impl Joint {
    fn of(step: &Node) -> Option<Self> {
        let number = |name| step.value(name).parse::<u32>().ok();
        // What the exporter writes for no joint.
        let hash = number("bonehash").filter(|&hash| hash != 0 && hash != u32::MAX);
        let (model, bone) = (number("modelid")?, number("boneid"));
        Some(match hash {
            Some(hash) => Self { model, hash, number: 0, skeleton: 0 },
            None => {
                Self { model, hash: 0, number: bone?, skeleton: number("skeletonid").unwrap_or(0) }
            }
        })
    }
}

/// The state that the steps run on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub position: [f64; 3],
    pub rotation: [f64; 4],
    pub scale: [f64; 3],
}

impl Default for Place {
    fn default() -> Self {
        Self { position: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] }
    }
}

impl Place {
    /// Run a step: `pos += scale * rotate(quat, P); quat = quat * Q; scale *= S`.
    pub(crate) fn turn(&mut self, step: &Node) {
        self.then(Self::of(step));
    }

    /// What a step says, as `then` takes it.
    fn of(step: &Node) -> Self {
        let xyz = ['x', 'y', 'z'];
        let position = step.numbers("position", xyz, [0.0; 3]);
        let rotation = step.numbers("rotation", ['x', 'y', 'z', 'w'], [0.0, 0.0, 0.0, 1.0]);
        let scale = step.number("scale").unwrap_or(1.0);
        let (scale, uneven) = (
            step.numbers("scale", xyz, [scale; 3]),
            step.numbers("nonuniformscale", xyz, [1.0; 3]),
        );
        Self { position, rotation: unit(rotation), scale: product(scale, uneven) }
    }

    /// Put *inner*, which stands in it, where that is in the world.
    pub fn then(&mut self, inner: Self) {
        let moved = product(self.scale, rotated(self.rotation, inner.position));
        self.position = std::array::from_fn(|axis| self.position[axis] + moved[axis]);
        self.rotation = multiplied(self.rotation, inner.rotation);
        self.scale = product(self.scale, inner.scale);
    }

    /// Column by column.
    pub fn matrix(&self) -> [f64; 16] {
        let mut found = [0.0; 16];
        for (axis, scale) in self.scale.into_iter().enumerate() {
            let mut one = [0.0; 3];
            one[axis] = scale;
            found[axis * 4..axis * 4 + 3].copy_from_slice(&rotated(self.rotation, one));
        }
        found[12..15].copy_from_slice(&self.position);
        found[15] = 1.0;
        found
    }
}

pub(crate) fn product(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| a[axis] * b[axis])
}

pub fn unit(q: [f64; 4]) -> [f64; 4] {
    let length = q.iter().map(|one| one * one).sum::<f64>().sqrt();
    if length > 1e-8 { q.map(|one| one / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

/// First *b*, then *a*.
pub fn multiplied([ax, ay, az, aw]: [f64; 4], [bx, by, bz, bw]: [f64; 4]) -> [f64; 4] {
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn rotated([x, y, z, w]: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let t = [2.0 * (y * v[2] - z * v[1]), 2.0 * (z * v[0] - x * v[2]), 2.0 * (x * v[1] - y * v[0])];
    [
        v[0] + w * t[0] + y * t[2] - z * t[1],
        v[1] + w * t[1] + z * t[0] - x * t[2],
        v[2] + w * t[2] + x * t[1] - y * t[0],
    ]
}

/// The file in the archives that *named* in the file *from* means, in lower case. A path of the studio's own
/// computers counts from its folder `data` or `shared`.
pub fn resolved(from: &str, named: &str) -> String {
    let named = named.trim().replace('\\', "/").to_lowercase();
    let named = named.trim_start_matches('/');
    let is_root = |part: &str| matches!(part, "data" | "shared");
    let parts: Vec<&str> = named.split('/').collect();
    let foreign = parts[0].ends_with(':') || parts[0] == "..";
    let root = if foreign {
        parts.iter().take(parts.len() - 1).position(|part| is_root(part))
    } else {
        None
    };
    let inside = &parts[root.unwrap_or(0)..];
    let from = from.to_lowercase();
    let mut found: Vec<&str> = if inside.len() > 1 && is_root(inside[0]) {
        Vec::new()
    } else {
        from.rsplit_once('/').map_or(Vec::new(), |(folder, _)| folder.split('/').collect())
    };
    for part in inside {
        match *part {
            "" | "." => {}
            ".." if found.last().is_some_and(|last| *last != "..") => {
                found.pop();
            }
            part => found.push(part),
        }
    }
    found.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUSE: &str = "<Config><Models><Config><Transformer><Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType>
        <Conditions>0</Conditions><Position.x>2</Position.x><Rotation.y>1</Rotation.y><Rotation.w>0</Rotation.w>
        <Scale>2</Scale></Config><Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType><Conditions>4</Conditions>
        <Position.x>1</Position.x></Config></Transformer><FileName>rdm\\Wall.rdm</FileName>
        <ConfigType>MODEL</ConfigType></Config></Models></Config>";

    #[test]
    fn a_way_leads_to_what_is_found() {
        let text = Node::read("<A><B><C>1</C></B><D><E/><C>2</C></D></A><F/>");
        let go = |name| {
            text.way_to(name).map(|way| way.iter().fold(&text, |own, &at| &own.children[at]))
        };
        for name in ["a", "b", "c", "d", "e", "f"] {
            assert!(std::ptr::eq(go(name).unwrap(), text.find(name).unwrap()), "{name}");
        }
        assert!(go("g").is_none() && text.find("g").is_none());
    }

    #[test]
    fn the_steps_run_one_after_the_other() {
        let text = Node::read(HOUSE);
        let model = text.entries("models", "MODEL").next().unwrap();
        assert_eq!(model.place(0).0.position, [2.0, 0.0, 0.0]);
        let place = model.place(4).0;
        assert_eq!((place.position, place.scale), ([0.0, 0.0, 0.0], [2.0; 3]));
        assert_eq!(resolved("data/a/house.cfg", model.value("filename")), "data/a/rdm/wall.rdm");
    }

    #[test]
    fn unusual_texts_are_read() {
        let found = Node::read("<A><m_B>1</><C/><!-- <D> --></X><B>2</B>");
        let a = found.child("a").unwrap();
        assert_eq!(
            a.children.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(),
            ["b", "c", "b"]
        );
        assert_eq!(a.value("b"), "1");
        assert_eq!(Node::read("<A").children.len(), 0);
    }

    #[test]
    fn paths_of_the_studio_are_found() {
        for (named, wanted) in [
            ("../b/X.rdm", "data/b/x.rdm"),
            ("D:\\work\\data\\c\\x.rdm", "data/c/x.rdm"),
            ("../../work/data/c/x.rdm", "data/c/x.rdm"),
            ("/shared/x.rdm", "shared/x.rdm"),
            ("x.rdm", "data/a/x.rdm"),
        ] {
            assert_eq!(resolved("data/a/h.cfg", named), wanted, "{named}");
        }
    }
}
