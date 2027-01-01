//! The lines that the assets of Anno 117 give.
use super::entry::{Entry, shown};
use super::{Line, amount, economy, modules};

/// Each asset names the line of its text.
pub(super) fn name(entry: &Entry) -> String {
    entry.text(&entry.value("text/oasisid")).into()
}

pub(super) fn lines(entry: &Entry) -> Vec<Line> {
    let mut found = economy(entry);
    found.push(Line::new("Residents", entry.name_of(&entry.value("residence7/populationlevel"))));
    let mut effects = entry.names("building/functionaleffects", "functionaleffect");
    if effects.is_empty() {
        effects = entry.name_of(&entry.value("publicservice/publicserviceeffect"));
    }
    let (around, along) =
        (entry.number("effectsource/radiusdistance"), entry.number("effectsource/streetdistance"));
    let reach = if effects.is_empty() || around == 0.0 || along == 0.0 {
        String::new()
    } else {
        format!("{} around it, {} along streets", shown(around), shown(along))
    };
    found.push(Line::new("Effect", effects));
    found.push(Line::new("Reach", reach));
    found.push(modules(entry));
    found.push(amount(entry, "Aqueduct water", "aqueductconsumer/aqueductconsumedwatersupply"));
    found.push(amount(entry, "Storage", "warehouse/warehousestorage/storagemax"));
    found.push(amount(entry, "Hit points", "health/basehealth"));
    found.push(Line::new("Region", entry.regions().join(", ")));
    found
}
