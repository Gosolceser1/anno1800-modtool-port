//! Entries that are attached to another entry of their .cfg (OBJECTLINK_TRANSFORM), a rule of its own in each game.
//!
//! app/object_links_117.py and app/object_links_1800.py name the code. Here the steps that a link stands for are put
//! beside it, so that everything that runs steps sees plain ones.
use std::collections::HashMap;

use crate::cfg::Node;
use crate::game::Which;

const LINK: &str = "OBJECTLINK_TRANSFORM";
/// A link that has been followed. In Anno 117 it has the height above the ground of the part that it names.
pub const FOLLOWED: &str = "FOLLOWEDLINK_TRANSFORM";
pub const HEIGHT: &str = "ownheight";
pub const GROUND: &str = "UNEVENTERRAIN_TRANSFORM";
/// What Anno 117 runs of the part that a link names.
const MOVING: [&str; 4] =
    ["ANIMATION_TRANSFORM", "BONELINK_TRANSFORM", LINK, "ORIENTATION_TRANSFORM"];

/// How often an ANIMATION_TRANSFORM of Anno 117 runs in a picture: once for its part, and once for each link to it.
pub const RUNS: &str = "runs";
const SECTIONS: [&str; 2] = ["models", "files"];

struct Parts {
    which: Which,
    models: Vec<Node>,
    files: Vec<Node>,
}

/// Put the steps in place for every link of the .cfg *root*.
pub fn follow(root: &mut Node, which: Which) {
    if !has_link(root) {
        return;
    }
    if which == Which::Anno117 {
        let parts = Parts::of(root, which);
        let mut runs = HashMap::new();
        parts.count(root, &mut runs);
        for ((is_file, number), runs) in runs {
            let own = root.find_mut(SECTIONS[usize::from(is_file)]);
            let own = own
                .into_iter()
                .flat_map(|own| &mut own.children)
                .filter(|one| one.name == "config");
            let steps = own.skip(number).take(1).filter_map(|own| own.find_mut("transformer"));
            let steps = steps.flat_map(|own| &mut own.children);
            steps
                .filter(|own| own.is_type(MOVING[0]))
                .for_each(|own| own.set(RUNS, &(1 + runs).to_string()));
        }
    }
    Parts::of(root, which).place(root);
}

fn has_link(node: &Node) -> bool {
    node.is_type(LINK) || node.children.iter().any(has_link)
}

impl Parts {
    fn of(root: &Node, which: Which) -> Self {
        let list = |section| -> Vec<Node> {
            let own = root.find(section).into_iter().flat_map(|list| &list.children);
            own.filter(|one| one.name == "config").cloned().collect()
        };
        Self { which, models: list(SECTIONS[0]), files: list(SECTIONS[1]) }
    }

    /// How often the links in *node* run the steps of each part in a picture, beside its own turn.
    fn count(&self, node: &Node, runs: &mut HashMap<(bool, usize), usize>) {
        if node.name == "transformer" {
            self.count_steps(node, &mut Vec::new(), runs);
        } else {
            node.children.iter().for_each(|one| self.count(one, runs));
        }
    }

    fn count_steps(
        &self,
        steps: &Node,
        seen: &mut Vec<(bool, usize)>,
        runs: &mut HashMap<(bool, usize), usize>,
    ) {
        for link in
            steps.children.iter().filter(|one| one.is_type(LINK) && one.bits("conditions") == 0)
        {
            let Some((own, name)) = self.target(link).filter(|own| !seen.contains(&own.1)) else {
                continue;
            };
            *runs.entry(name).or_default() += 1;
            seen.push(name);
            own.child("transformer")
                .into_iter()
                .for_each(|steps| self.count_steps(steps, seen, runs));
            seen.pop();
        }
    }

    fn place(&self, node: &mut Node) {
        if node.name == "transformer" {
            let steps = std::mem::take(&mut node.children);
            node.children =
                steps.into_iter().flat_map(|step| self.worth(step, &mut Vec::new())).collect();
        } else {
            node.children.iter_mut().for_each(|one| self.place(one));
        }
    }

    fn target(&self, link: &Node) -> Option<(&Node, (bool, usize))> {
        let number = |name: &str| link.value(name).parse::<usize>().ok();
        let (is_file, number) = match self.which {
            Which::Anno1800 => (false, number("modelid")?),
            Which::Anno117 => match link.value("targettype").to_uppercase().as_str() {
                "FILE" => (true, number("targetid")?),
                "MODEL" => (false, number("targetid")?),
                _ => return None,
            },
        };
        let list = if is_file { &self.files } else { &self.models };
        list.get(number).map(|own| (own, (is_file, number)))
    }

    /// The steps that *step* stands for. *seen*: a ring of links ends where it began.
    fn worth(&self, step: Node, seen: &mut Vec<(bool, usize)>) -> Vec<Node> {
        // No shipped link has conditions of its own; one that had is left as it is.
        if !step.is_type(LINK) || step.bits("conditions") != 0 {
            return vec![step];
        }
        let target = self.target(&step);
        let steps = || target.into_iter().flat_map(|(own, _)| own.steps());
        let mut followed = step.clone();
        followed.set("configtype", FOLLOWED);
        if self.which == Which::Anno1800 {
            // It only stands on the ground where its model does.
            return [followed]
                .into_iter()
                .chain(steps().filter(|one| one.is_type(GROUND)).cloned())
                .collect();
        }
        let mut found = Vec::new();
        if let Some((own, name)) = target {
            if !seen.contains(&name) {
                seen.push(name);
                for one in steps().filter(|one| MOVING.iter().any(|kind| one.is_type(kind))) {
                    found.extend(self.worth(one.clone(), seen));
                }
                seen.pop();
            }
            if own.value("adaptterrainheight") == "1" {
                followed.set(HEIGHT, &measured_height(own).to_string());
            }
        }
        found.push(followed);
        found
    }
}

/// The height of an entry above the one that holds it, as Anno 117 works it out when it reads the file: from every
/// ORIENTATION, whatever its conditions, by its plain scale alone. On a joint or a link it is 0.
pub fn measured_height(entry: &Node) -> f64 {
    let is_hung =
        |step: &Node| ["BONELINK_TRANSFORM", LINK, FOLLOWED].iter().any(|kind| step.is_type(kind));
    if entry.steps().any(is_hung) {
        return 0.0;
    }
    let mut place = crate::cfg::Place::default();
    for step in entry.steps().filter(|step| step.is_type("ORIENTATION_TRANSFORM")) {
        let mut step = step.clone();
        step.children.retain(|one| {
            !one.name.starts_with("scale.") && !one.name.starts_with("nonuniformscale.")
        });
        place.turn(&step);
    }
    place.position[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<Models><Config><ConfigType>MODEL</ConfigType><AdaptTerrainHeight>1</AdaptTerrainHeight>
        <Transformer><Config><ConfigType>ORIENTATION_TRANSFORM</ConfigType><Position.y>3</Position.y></Config><Config>
        <ConfigType>UNEVENTERRAIN_TRANSFORM</ConfigType></Config></Transformer></Config><Config><Transformer><Config>
        <ConfigType>OBJECTLINK_TRANSFORM</ConfigType><TargetType>MODEL</TargetType><TargetID>0</TargetID>
        <ModelID>0</ModelID></Config></Transformer></Config></Models>";

    #[test]
    fn each_game_follows_a_link_in_its_own_way() {
        let kinds = |which| {
            let mut root = Node::read(TEXT);
            follow(&mut root, which);
            let own = &root.find("models").unwrap().children[1];
            own.steps()
                .map(|step| (step.value("configtype").to_string(), step.number(HEIGHT)))
                .collect::<Vec<_>>()
        };
        let named = |kind: &str, height| (kind.to_string(), height);
        assert_eq!(
            kinds(Which::Anno117),
            [named("ORIENTATION_TRANSFORM", None), named(FOLLOWED, Some(3.0))]
        );
        assert_eq!(kinds(Which::Anno1800), [named(FOLLOWED, None), named(GROUND, None)]);
    }
}
