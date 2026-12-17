//! Survival inventory with Minecraft-style item handling.
//! 36 slots: 0-8 hotbar, 9-35 main inventory.
//! Supports stacking, splitting, swapping and saving.

use std::fs;
use std::path::Path;

use crate::block::BlockId;

pub const SLOTS: usize = 36;
pub const HOTBAR_SLOTS: usize = 9;
pub const MAX_STACK: u16 = 64;

const MAGIC_V1: &[u8; 4] = b"RCI1";
const MAGIC_V2: &[u8; 4] = b"RCI2";

pub type Stack = (BlockId, u16);

#[derive(Clone)]
pub struct Inventory {
    pub slots: [Option<Stack>; SLOTS],
    /// Helmet, chestplate, leggings, boots.
    pub armor: [Option<BlockId>; 4],
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [None; SLOTS],
            armor: [None; 4],
        }
    }
}

impl Inventory {
    // Check whether all items can fit.
    pub fn can_add(&self, block: BlockId, n: u16) -> bool {
        let max_stack = if block.armor_slot().is_some() { 1 } else { MAX_STACK };
        let mut room: u32 = 0;

        for slot in &self.slots {
            match slot {
                None => room += max_stack as u32,
                Some((b, c)) if *b == block => {
                    room += (max_stack.saturating_sub(*c)) as u32;
                }
                _ => {}
            }
        }

        room >= n as u32
    }

    // Add items to inventory.
    // Returns the amount that could not fit.
    pub fn add(&mut self, block: BlockId, mut n: u16) -> u16 {
        let max_stack = if block.armor_slot().is_some() { 1 } else { MAX_STACK };
        // Fill existing stacks first.
        for slot in self.slots.iter_mut() {
            if n == 0 {
                break;
            }

            if let Some((b, count)) = slot {
                if *b == block && *count < max_stack {
                    let amount = n.min(max_stack - *count);

                    *count += amount;
                    n -= amount;
                }
            }
        }

        // Fill empty slots.
        for slot in self.slots.iter_mut() {
            if n == 0 {
                break;
            }

            if slot.is_none() {
                let amount = n.min(max_stack);

                *slot = Some((block, amount));
                n -= amount;
            }
        }

        n
    }

    // Count all items of a block.
    pub fn count(&self, block: BlockId) -> u32 {
        self.slots
            .iter()
            .filter_map(|s| *s)
            .filter(|(b, _)| *b == block)
            .map(|(_, c)| c as u32)
            .sum()
    }

    // Remove items from inventory.
    // All or nothing.
    pub fn remove(&mut self, block: BlockId, mut n: u16) -> bool {
        if self.count(block) < n as u32 {
            return false;
        }

        for slot in self.slots.iter_mut().rev() {
            if n == 0 {
                break;
            }

            let mut emptied = false;

            if let Some((b, count)) = slot {
                if *b == block {
                    let amount = n.min(*count);

                    *count -= amount;
                    n -= amount;

                    emptied = *count == 0;
                }
            }

            if emptied {
                *slot = None;
            }
        }

        true
    }

    /// Click an armor equipment slot using the same cursor stack as inventory clicks.
    pub fn click_armor_slot(&mut self, slot: usize, cursor: &mut Option<Stack>) {
        if slot >= self.armor.len() {
            return;
        }
        match (*cursor, self.armor[slot]) {
            (None, Some(old)) => {
                self.armor[slot] = None;
                *cursor = Some((old, 1));
            }
            (Some((new, _count)), old) if new.armor_slot() == Some(slot) => {
                self.armor[slot] = Some(new);
                *cursor = old.map(|b| (b, 1));
            }
            _ => {}
        }
    }

    pub fn armor_points(&self) -> u8 {
        self.armor.iter().flatten().map(|b| b.armor_points()).sum()
    }

    // Get block from a slot.
    pub fn block_in(&self, slot: usize) -> Option<BlockId> {
        self.slots
            .get(slot)
            .and_then(|s| s.map(|(b, _)| b))
    }

    // Take one item from a slot.
    pub fn take_one(&mut self, slot: usize) -> Option<BlockId> {
        let s = self.slots.get_mut(slot)?;

        let (block, count) = (*s)?;

        *s = if count <= 1 {
            None
        } else {
            Some((block, count - 1))
        };

        Some(block)
    }

    /// Shift-click quick move between hotbar (0..9) and main inventory (9..36).
    pub fn quick_move(&mut self, slot: usize) {
        let Some((block, mut count)) = self.slots.get(slot).copied().flatten() else {
            return;
        };
        let range = if slot < HOTBAR_SLOTS {
            HOTBAR_SLOTS..SLOTS
        } else {
            0..HOTBAR_SLOTS
        };

        let max_stack = if block.armor_slot().is_some() { 1 } else { MAX_STACK };
        for dst in range.clone() {
            if count == 0 {
                break;
            }
            if let Some((b, c)) = &mut self.slots[dst] {
                if *b == block && *c < max_stack {
                    let add = count.min(max_stack - *c);
                    *c += add;
                    count -= add;
                }
            }
        }
        for dst in range {
            if count == 0 {
                break;
            }
            if self.slots[dst].is_none() {
                let add = count.min(max_stack);
                self.slots[dst] = Some((block, add));
                count -= add;
            }
        }
        self.slots[slot] = if count > 0 { Some((block, count)) } else { None };
    }

    // Minecraft-style left/right mouse clicking.
    //
    // Left click:
    // - Pick up the entire stack.
    // - Place the entire carried stack.
    // - Merge matching stacks.
    // - Swap different stacks.
    //
    // Right click:
    // - Pick up half a stack.
    // - Place one item.
    // - Merge one item into a matching stack.
    pub fn click_slot(
        &mut self,
        slot: usize,
        right_click: bool,
        cursor: &mut Option<Stack>,
    ) {
        if slot >= SLOTS {
            return;
        }

        let target = &mut self.slots[slot];

        match (*cursor, *target) {

            // Empty cursor + occupied slot.
            (None, Some((block, count))) => {
                if right_click {
                    let take = (count + 1) / 2;

                    *cursor = Some((block, take));

                    *target = if count > take {
                        Some((block, count - take))
                    } else {
                        None
                    };
                } else {
                    *cursor = target.take();
                }
            }

            // Cursor has items + empty slot.
            (Some((block, count)), None) => {
                if right_click {
                    *target = Some((block, 1));

                    *cursor = if count > 1 {
                        Some((block, count - 1))
                    } else {
                        None
                    };
                } else {
                    *target = Some((block, count));
                    *cursor = None;
                }
            }

            // Both stacks contain the same block.
            (Some((cursor_block, cursor_count)),
             Some((target_block, target_count)))
                if cursor_block == target_block =>
            {
                let max_stack = if cursor_block.armor_slot().is_some() { 1 } else { MAX_STACK };
                let room = max_stack.saturating_sub(target_count);

                if room > 0 {
                    let amount = if right_click {
                        1.min(room).min(cursor_count)
                    } else {
                        room.min(cursor_count)
                    };

                    *target = Some((target_block, target_count + amount));

                    *cursor = if cursor_count > amount {
                        Some((cursor_block, cursor_count - amount))
                    } else {
                        None
                    };
                }
            }

            // Different blocks: swap stacks.
            (Some(cursor_stack), Some(target_stack)) => {
                if !right_click {
                    *target = Some(cursor_stack);
                    *cursor = Some(target_stack);
                }
            }

            // Nothing to do.
            (None, None) => {}
        }
    }

    // Save inventory and equipped armor. RCI1 files remain readable.
    pub fn save(&self, path: &Path) {
        let mut out = Vec::with_capacity(4 + SLOTS * 3 + 4);
        out.extend_from_slice(MAGIC_V2);
        for slot in &self.slots {
            match slot {
                Some((block, count)) => {
                    out.push(*block as u8);
                    out.extend_from_slice(&count.to_le_bytes());
                }
                None => out.extend_from_slice(&[0, 0, 0]),
            }
        }
        for armor in self.armor {
            out.push(armor.map_or(0, |b| b as u8));
        }
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &out).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }

    // Load both the previous inventory format and the new armor-aware format.
    pub fn load(path: &Path) -> Option<Self> {
        let data = fs::read(path).ok()?;
        let v1_len = 4 + SLOTS * 3;
        let v2_len = v1_len + 4;
        let is_v1 = data.len() == v1_len && &data[0..4] == MAGIC_V1;
        let is_v2 = data.len() == v2_len && &data[0..4] == MAGIC_V2;
        if !is_v1 && !is_v2 {
            return None;
        }
        let mut inv = Self::default();
        for i in 0..SLOTS {
            let offset = 4 + i * 3;
            let block = BlockId::from_u8(data[offset]);
            let count = u16::from_le_bytes([data[offset + 1], data[offset + 2]])
                .min(if block.armor_slot().is_some() { 1 } else { MAX_STACK });
            if block != BlockId::Air && count > 0 {
                inv.slots[i] = Some((block, count));
            }
        }
        if is_v2 {
            for i in 0..4 {
                let block = BlockId::from_u8(data[v1_len + i]);
                if block.armor_slot() == Some(i) {
                    inv.armor[i] = Some(block);
                }
            }
        }
        Some(inv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_stacks_and_overflow() {
        let mut inv = Inventory::default();

        assert_eq!(inv.add(BlockId::Dirt, 70), 0);

        assert_eq!(inv.slots[0], Some((BlockId::Dirt, 64)));
        assert_eq!(inv.slots[1], Some((BlockId::Dirt, 6)));

        assert_eq!(inv.add(BlockId::Dirt, 1), 0);

        assert_eq!(inv.slots[1], Some((BlockId::Dirt, 7)));
    }

    #[test]
    fn mouse_pickup_and_place() {
        let mut inv = Inventory::default();

        inv.add(BlockId::Stone, 20);

        let mut cursor = None;

        inv.click_slot(0, false, &mut cursor);

        assert_eq!(cursor, Some((BlockId::Stone, 20)));
        assert_eq!(inv.slots[0], None);

        inv.click_slot(1, false, &mut cursor);

        assert_eq!(cursor, None);
        assert_eq!(inv.slots[1], Some((BlockId::Stone, 20)));
    }

    #[test]
    fn right_click_splits_stack() {
        let mut inv = Inventory::default();

        inv.add(BlockId::Dirt, 10);

        let mut cursor = None;

        inv.click_slot(0, true, &mut cursor);

        assert_eq!(cursor, Some((BlockId::Dirt, 5)));
        assert_eq!(inv.slots[0], Some((BlockId::Dirt, 5)));
    }

    #[test]
    fn right_click_places_one() {
        let mut inv = Inventory::default();

        let mut cursor = Some((BlockId::Dirt, 5));

        inv.click_slot(0, true, &mut cursor);

        assert_eq!(inv.slots[0], Some((BlockId::Dirt, 1)));
        assert_eq!(cursor, Some((BlockId::Dirt, 4)));
    }

    #[test]
    fn take_one_empties_slot() {
        let mut inv = Inventory::default();

        inv.add(BlockId::Sand, 2);

        assert_eq!(inv.take_one(0), Some(BlockId::Sand));
        assert_eq!(inv.take_one(0), Some(BlockId::Sand));
        assert_eq!(inv.take_one(0), None);
    }

    #[test]
    fn save_load_roundtrip() {
        let path = std::env::temp_dir().join("rc_inv_test.bin");

        let mut inv = Inventory::default();

        inv.add(BlockId::Cobblestone, 100);
        inv.add(BlockId::DiamondOre, 3);
        inv.armor[0] = Some(BlockId::DiamondHelmet);
        inv.armor[1] = Some(BlockId::IronChestplate);

        inv.save(&path);

        let loaded = Inventory::load(&path).expect("load");

        assert_eq!(loaded.slots, inv.slots);
        assert_eq!(loaded.armor, inv.armor);

        let _ = fs::remove_file(path);
    }
    #[test]
    fn armor_items_equip_only_in_matching_slots_and_reduce_damage() {
        let mut inv = Inventory::default();
        let mut cursor = Some((BlockId::DiamondHelmet, 1));
        inv.click_armor_slot(0, &mut cursor);
        assert_eq!(inv.armor[0], Some(BlockId::DiamondHelmet));
        assert_eq!(cursor, None);
        assert_eq!(inv.armor_points(), 3);

        let mut wrong_slot_cursor = Some((BlockId::IronBoots, 1));
        inv.click_armor_slot(1, &mut wrong_slot_cursor);
        assert_eq!(inv.armor[1], None);
        assert_eq!(wrong_slot_cursor, Some((BlockId::IronBoots, 1)));
    }

}