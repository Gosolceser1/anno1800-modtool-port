//! The lines that the assets of Anno 1800 give.
use super::entry::{Entry, shown};
use super::{Line, amount, economy, modules};

/// Texts are filed under the asset's own number, or the one that it points to.
pub(super) fn name(entry: &Entry) -> String {
    let own = [
        entry.own("text/textoverride"),
        &entry.guid.to_string(),
        &entry.value("text/textoverride"),
    ]
    .map(|id| entry.text(id).to_string());
    own.into_iter().find(|name| !name.is_empty()).unwrap_or_default()
}

pub(super) fn lines(entry: &Entry) -> Vec<Line> {
    let both = |one: &str, other: &str| {
        let own = (entry.number(one), entry.number(other));
        Some(own)
            .filter(|(one, other)| *one != 0.0 && *other != 0.0)
            .map(|(one, other)| (shown(one), shown(other)))
    };
    let mut found = economy(entry);
    let mut line = |label, text: String| found.push(Line::new(label, text));
    let level = entry.name_of(&entry.value("residence7/populationlevel7"));
    let most = entry.number("residence7/residentmax");
    line(
        "Residents",
        if level.is_empty() || most == 0.0 {
            level
        } else {
            format!("up to {} {level}", shown(most))
        },
    );
    line("Provides", entry.names("publicservice/publicserviceoutputs", "product"));
    let reach =
        both("publicservice/fullsatisfactiondistance", "publicservice/nosatisfactiondistance");
    line(
        "Reach",
        reach.map_or(String::new(), |(near, far)| format!("full up to {near}, none from {far}")),
    );
    let beauty = entry.number("culture/attractiveness");
    let sign = if beauty > 0.0 { "+" } else { "" };
    line(
        "Attractiveness",
        if beauty == 0.0 { String::new() } else { format!("{sign}{}", shown(beauty)) },
    );
    found.push(modules(entry));
    found.push(amount(entry, "Storage", "warehouse/warehousestorage/storagemax"));
    let mut line = |label, text: String| found.push(Line::new(label, text));
    line("Upgrades to", entry.name_of(&entry.value("upgradable/nextguid")));
    let recipes = entry.linked("recipebuilding/recipelist");
    line("Recipes", recipes.map_or(String::new(), |own| own.names("recipelist/recipes", "recipe")));
    let attack = both("attacker/basedamage", "attacker/attackrange");
    line(
        "Attack",
        attack.map_or(String::new(), |(damage, far)| format!("{damage} damage, up to {far} away")),
    );
    found.push(amount(entry, "Hit points", "attackable/maximumhitpoints"));
    found.push(Line::new("Region", entry.regions().join(", ")));
    found.push(Line::new("DLC", entry.name_of(&entry.value("locked/dlcdependency"))));
    found
}
