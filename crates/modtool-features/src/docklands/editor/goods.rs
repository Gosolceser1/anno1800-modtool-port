//! The menu of a goods button (WM_COMMAND 45111-45267).

use super::*;

impl DocklandsController {
    fn edit_goods(
        &mut self,
        slot: usize,
        edit: impl FnOnce(&mut GoodsGrid) -> bool,
    ) -> Result<bool, DocklandsError> {
        if slot >= GOODS_SLOTS {
            return Err(DocklandsError::InvalidSlot {
                slot,
                len: GOODS_SLOTS,
            });
        }
        let trader = self
            .state
            .current_trader
            .as_ref()
            .map(|record| record.guid)
            .ok_or(DocklandsError::NoTraderSelected)?;
        let before = self.state.goods.clone();
        if !edit(&mut self.state.goods) {
            return Ok(false);
        }
        if let Err(error) = self.save_trade_trader() {
            self.state.goods = before;
            return Err(error);
        }
        self.select_trader(trader)?;
        Ok(true)
    }

    /// "Set level".
    pub fn set_goods_level(
        &mut self,
        slot: usize,
        level: TradeLevel,
    ) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| match goods.get_mut(slot) {
            Some(entry) => {
                entry.level = level;
                true
            }
            None => false,
        })
    }

    /// A trigger dropped on a good (`WM_NOTIFY`, `LVN_BEGINDRAG`).
    pub fn set_goods_trigger(
        &mut self,
        slot: usize,
        trigger: Guid,
    ) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| match goods.get_mut(slot) {
            Some(entry) => {
                entry.unlock = trigger;
                true
            }
            None => false,
        })
    }

    /// "Choose..." and "Add...": the good keeps level and trigger of its place.
    pub fn choose_goods(&mut self, slot: usize, good: Guid) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| {
            let (level, unlock) = goods.level_and_trigger(slot);
            goods.slots[slot] = Some(GoodsEntry {
                good,
                level,
                unlock,
            });
            true
        })
    }

    /// "Insert...": only while the last place is free (45236).
    pub fn insert_goods(&mut self, slot: usize, good: Guid) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| {
            let (level, unlock) = goods.level_and_trigger(slot);
            goods.insert(
                slot,
                GoodsEntry {
                    good,
                    level,
                    unlock,
                },
            )
        })
    }

    /// "Remove".
    pub fn remove_goods(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.remove(slot))
    }

    /// "Move left".
    pub fn move_goods_left(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.move_left(slot))
    }

    /// "Move right".
    pub fn move_goods_right(&mut self, slot: usize) -> Result<bool, DocklandsError> {
        self.edit_goods(slot, |goods| goods.move_right(slot))
    }
}
