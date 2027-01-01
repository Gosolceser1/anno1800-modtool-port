//! What burns where a building burns: the effects that the fire incident of a game lists.
//!
//! Anno 1800: the asset with `IncidentTypesConfig` names it, and it has a list for walls (`Vertical`), one for roofs
//! (`Horizontal`) and one for both (`General`). Anno 117: the template FireIncident names it, and each of its lists
//! says itself for which dummies it is; those for `Horizontal` ones are its burning windows. No numbers of assets are
//! typed here, so that a patch or a mod that names other files is followed.
use crate::assets::{self, Reading, Wanted};
use crate::catalogue;
use crate::cfg::{Node, resolved};
use crate::game::{Game, Which};

/// The files of each, in the order of the game's lists; of several it takes one by lot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IncidentFire {
    pub wall: Vec<String>,
    pub roof: Vec<String>,
    pub smoke: Vec<String>,
}

const TYPES: &str = "incidenttypesconfig";
const EFFECTS: &str = "incidenteffectconfiguration";

fn paths(list: Option<&Node>) -> Vec<String> {
    let items = list.into_iter().flat_map(|own| &own.children);
    let named = items.map(|own| own.value("path")).filter(|own| !own.is_empty());
    named.map(|own| resolved("", own)).collect()
}

/// The first template of that *name*, however deep in its groups. `Node` has the names of all tags in lower case.
fn template<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    let is_it = node.name == "template" && node.value("name").eq_ignore_ascii_case(name);
    if is_it { Some(node) } else { node.children.iter().find_map(|own| template(own, name)) }
}

fn of_1800(effects: &Node) -> Option<IncidentFire> {
    let lists = effects.child("dummyeffectinformation")?.child("dummyeffects")?;
    let of = |name: &str| paths(lists.child(name).and_then(|own| own.child("configfiles")));
    Some(IncidentFire { wall: of("vertical"), roof: of("horizontal"), smoke: of("general") })
}

fn of_117(effects: &Node) -> Option<IncidentFire> {
    let mut found = IncidentFire::default();
    for own in &effects.child("effectstospawn")?.children {
        let files = paths(own.child("cfgs"));
        let is_wall =
            own.child("dummydata").is_some_and(|own| own.value("direction") == "Horizontal");
        // Nothing but its files tells the smoke from the fire of a roof.
        let is_smoke =
            files.iter().all(|own| own.rsplit('/').next().is_some_and(|own| own.contains("smoke")));
        let to = match (is_wall, is_smoke) {
            (true, _) => &mut found.wall,
            (_, true) => &mut found.smoke,
            _ => &mut found.roof,
        };
        to.extend(files);
    }
    Some(found)
}

impl IncidentFire {
    pub fn read(game: &Game) -> Result<Self, String> {
        let from = catalogue::sources(game.which);
        let text = game.together(from.assets)?;
        let entries = Wanted::new(b"", b"<IncidentTypesConfig>\n<IncidentEffectConfiguration>")
            .and_then(|wanted| assets::entries(&text, &wanted, Reading::Bytes))
            .ok_or_else(|| format!("{}: not readable", from.assets))?;
        let tagged = entries.iter().filter(|own| own.tags != 0);
        let nodes: Vec<(i64, Node)> = tagged
            .map(|own| (own.guid, &text[own.start as usize..own.end as usize]))
            .map(|(guid, own)| (guid, Node::read(&String::from_utf8_lossy(own))))
            .collect();
        let named = match game.which {
            Which::Anno1800 => {
                let types = nodes.iter().find_map(|own| own.1.find(TYPES));
                types.and_then(|own| Some(own.child("fire")?.value("config").to_owned()))
            }
            Which::Anno117 => {
                let all = Node::read(&String::from_utf8_lossy(&game.bytes(from.templates)?));
                let own = template(&all, "FireIncident").and_then(|own| own.find("infection"));
                own.map(|own| own.text.clone())
            }
        };
        let guid =
            named.and_then(|own| own.parse::<i64>().ok()).ok_or("NOT FOUND: the fire incident")?;
        let own = nodes.iter().find(|own| own.0 == guid).and_then(|own| own.1.find(EFFECTS));
        let found = own.and_then(|own| match game.which {
            Which::Anno1800 => of_1800(own),
            Which::Anno117 => of_117(own),
        });
        found.ok_or_else(|| format!("NOT FOUND: the effects of the fire incident {guid}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_list_burns_where_its_game_puts_it() {
        let item = |name: &str| format!("<Item><Path>data\\{name}.cfg</Path></Item>");
        let list = |of: &str, name: &str| {
            format!("<{of}><ConfigFiles>{}</ConfigFiles></{of}>", item(name))
        };
        let old = format!(
            "<A><DummyEffectInformation><DummyEffects>{}{}{}</DummyEffects></DummyEffectInformation></A>",
            list("Vertical", "up"),
            list("Horizontal", "flat"),
            list("General", "both")
        );
        let is = |own: &[String], name: &str| assert_eq!(own, [format!("data/{name}.cfg")]);
        let own = of_1800(&Node::read(&old).children[0]).unwrap();
        is(&own.wall, "up");
        is(&own.roof, "flat");
        is(&own.smoke, "both");
        let spawn = |name: &str, more: &str| {
            format!(
                "<Item><CFGs>{}</CFGs><DummyData>{more}<Name>D</Name></DummyData></Item>",
                item(name)
            )
        };
        let window = spawn("smoke_window", "<Direction>Horizontal</Direction>");
        let roof = spawn("fire", "") + &spawn("smoke_1", "");
        let new = format!("<A><EffectsToSpawn>{roof}{window}</EffectsToSpawn></A>");
        let own = of_117(&Node::read(&new).children[0]).unwrap();
        is(&own.wall, "smoke_window");
        is(&own.roof, "fire");
        is(&own.smoke, "smoke_1");
    }

    /// ANNO_GAMES: the files that were typed until 2026-12-27.
    #[test]
    #[ignore = "reads the installed games"]
    fn the_fires_of_both_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let since = std::time::Instant::now();
            let own = IncidentFire::read(&game).unwrap();
            println!("FIRE {:.2} s: {own:#?}", since.elapsed().as_secs_f64());
            let ends = |own: &[String], name: &str| assert!(own[0].ends_with(name), "{own:?}");
            match game.which {
                Which::Anno1800 => {
                    assert_eq!([&own.wall, &own.roof, &own.smoke].map(Vec::len), [1; 3]);
                    ends(&own.wall, "/fire_vert_01.cfg");
                    ends(&own.roof, "/fire_01.cfg");
                    ends(&own.smoke, "/fire_smoke_01.cfg");
                }
                Which::Anno117 => {
                    assert_eq!([&own.wall, &own.roof, &own.smoke].map(Vec::len), [2, 2, 4]);
                    ends(&own.wall, "/fire_window_01.cfg");
                    ends(&own.roof, "/fire_roof_damage_01.cfg");
                    ends(&own.smoke, "/smoke_burning_roof_01.cfg");
                }
            }
        }
    }
}
