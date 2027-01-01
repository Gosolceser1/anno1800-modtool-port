//! Who can be at one object: what the scripts of its .fc ask of the assets and of the .ifo files beside their looks.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::assets::{self, Assets, Event, Moves};
use super::movement::Mover;
use super::numbers::Numbers;
use crate::game::Game;

/// The sequences of a .cfg: milliseconds and speed of each.
pub(super) type Table = Arc<HashMap<i64, (i64, f64)>>;

pub(super) struct Cast<'a> {
    pub assets: &'a Assets,
    pub numbers: &'a Numbers,
    pub game: &'a Game,
    /// The object itself, which can play too.
    pub owner: &'a str,
    pub tables: &'a RefCell<HashMap<String, Table>>,
}

impl Cast<'_> {
    /// None: whoever it is lacks the sequence. *guid* None: the object itself.
    pub fn sequence(&self, guid: Option<i64>, variation: usize, number: i64) -> Option<(i64, f64)> {
        let cfg = match guid {
            Some(guid) => self.assets.looks(guid).get(variation)?,
            None => self.owner,
        };
        if let Some(table) = self.tables.borrow().get(cfg) {
            return table.get(&number).copied();
        }
        let table = Arc::new(assets::sequences(cfg, self.game));
        let found = table.get(&number).copied();
        self.tables.borrow_mut().insert(cfg.into(), table);
        found
    }

    pub fn event(&self, number: i64) -> Option<&Event> {
        self.assets.events.get(&number)
    }

    /// How an asset moves, *factor* times as fast. None: it does not (Anno 1800; in Anno 117 it has no speed).
    pub fn mover(&self, guid: Option<i64>, factor: f64) -> Option<Mover> {
        let own = self.numbers;
        let is_117 = own.own_117.is_some();
        let Some(Moves { numbers, density, is_primitive }) =
            guid.and_then(|guid| self.assets.moves(guid, own))
        else {
            return is_117.then(|| Mover { arc_step: own.arc_steps[0], ..Mover::default() });
        };
        let [
            speed,
            acceleration,
            slower,
            turn,
            in_place,
            turn_radius,
            turn_slowdown,
            turn_movement,
        ] = numbers;
        let [turn_speed, in_place] = [turn, in_place].map(|degrees| degrees * own.radians);
        Some(Mover {
            speed: factor * speed,
            acceleration,
            deceleration: if is_117 { -slower } else { -slower.abs() },
            turn_speed,
            turn_in_place: if in_place != 0.0 { in_place } else { turn_speed },
            turn_radius,
            turn_slowdown,
            turn_movement,
            arc_step: own.arc_steps[density],
            is_primitive,
        })
    }
}
