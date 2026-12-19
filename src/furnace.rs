//! Working furnaces: fuel + input + output slots, timed smelting, per-world save files.
//!
//! Ores (iron, gold, copper, tin, silver), sand, clay, raw food and logs can only be
//! processed here. A furnace keeps working while the player is away (as long as the world
//! is open) and remembers its contents between sessions.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::block::BlockId;
use crate::inventory::{Inventory, MAX_STACK, Stack};

/// Seconds of burning needed to smelt one item.
pub const SMELT_SECONDS: f32 = 8.0;

const MAGIC: &[u8; 4] = b"RCF1";
const FILE_LEN: usize = 4 + 3 * 3 + 3 * 4;

pub type FurnacePos = (i32, i32, i32);

/// What smelting `input` produces (one input -> `count` outputs).
pub fn smelt_result(input: BlockId) -> Option<Stack> {
    use BlockId as B;
    Some(match input {
        B::IronOre => (B::IronIngot, 1),
        B::GoldOre => (B::GoldIngot, 1),
        B::CopperOre => (B::CopperIngot, 1),
        B::TinOre => (B::TinIngot, 1),
        B::SilverOre => (B::SilverIngot, 1),
        B::Sand => (B::Glass, 1),
        B::Clay => (B::BrickItem, 1),
        B::Cobblestone => (B::Stone, 1),
        B::Stone => (B::SmoothStone, 1),
        B::Pork => (B::CookedPork, 1),
        B::RawBeef => (B::CookedBeef, 1),
        B::RawMutton => (B::CookedMutton, 1),
        B::Potato => (B::BakedPotato, 1),
        B::OakLog | B::BirchLog | B::SpruceLog | B::AcaciaLog => (B::Charcoal, 1),
        _ => return None,
    })
}

/// Seconds of heat one item of `item` provides as fuel.
pub fn fuel_seconds(item: BlockId) -> Option<f32> {
    use BlockId as B;
    Some(match item {
        B::Coal | B::Charcoal => 80.0,
        B::OakLog | B::BirchLog | B::SpruceLog | B::AcaciaLog => 15.0,
        B::OakPlanks | B::BirchPlanks | B::SprucePlanks | B::AcaciaPlanks => 7.5,
        B::OakFence | B::CraftingTable | B::Bookshelf => 7.5,
        B::WoodPickaxe | B::WoodSword | B::WoodHoe => 10.0,
        B::Stick => 5.0,
        _ => return None,
    })
}

/// Number of items one unit of fuel can smelt, for UI hints ("Coal smelts 10 items").
#[allow(dead_code)]
pub fn items_per_fuel(item: BlockId) -> Option<f32> {
    fuel_seconds(item).map(|s| s / SMELT_SECONDS)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FurnaceSlot {
    Input,
    Fuel,
    Output,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct FurnaceState {
    pub input: Option<Stack>,
    pub fuel: Option<Stack>,
    pub output: Option<Stack>,
    /// Seconds of heat left in the currently burning fuel item.
    pub burn_left: f32,
    /// Total seconds that fuel item provided (for the flame gauge).
    pub burn_total: f32,
    /// Seconds spent smelting the current input item.
    pub cook: f32,
}

#[inline]
fn max_stack(b: BlockId) -> u16 {
    if b.armor_slot().is_some() { 1 } else { MAX_STACK }
}

impl FurnaceState {
    #[inline]
    pub fn is_lit(&self) -> bool {
        self.burn_left > 0.0
    }

    /// Nothing stored and nothing burning: safe to forget.
    pub fn is_empty(&self) -> bool {
        self.input.is_none()
            && self.fuel.is_none()
            && self.output.is_none()
            && self.burn_left <= 0.0
            && self.cook <= 0.0
    }

    /// 0..=1 progress of the current smelt.
    pub fn progress(&self) -> f32 {
        (self.cook / SMELT_SECONDS).clamp(0.0, 1.0)
    }

    /// 0..=1 remaining heat of the burning fuel item.
    pub fn flame(&self) -> f32 {
        if self.burn_total > 0.0 { (self.burn_left / self.burn_total).clamp(0.0, 1.0) } else { 0.0 }
    }

    fn can_smelt(&self) -> bool {
        let Some((item, _)) = self.input else { return false };
        let Some((res, n)) = smelt_result(item) else { return false };
        match self.output {
            None => true,
            Some((o, c)) => o == res && c + n <= max_stack(o),
        }
    }

    fn try_refuel(&mut self) {
        if self.burn_left > 0.0 || !self.can_smelt() {
            return;
        }
        let Some((fuel, count)) = self.fuel else { return };
        let Some(secs) = fuel_seconds(fuel) else { return };
        self.burn_left = secs;
        self.burn_total = secs;
        self.fuel = if count <= 1 { None } else { Some((fuel, count - 1)) };
    }

    fn finish_one(&mut self) {
        let Some((item, count)) = self.input else { return };
        let Some((res, n)) = smelt_result(item) else { return };
        self.output = Some(match self.output {
            Some((o, c)) => (o, c + n),
            None => (res, n),
        });
        self.input = if count <= 1 { None } else { Some((item, count - 1)) };
    }

    /// Advances the furnace by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
        self.try_refuel();
        if self.burn_left > 0.0 {
            self.burn_left = (self.burn_left - dt).max(0.0);
            if self.can_smelt() {
                self.cook += dt;
                // Small tolerance so one coal (80 s) reliably smelts exactly ten items despite
                // f32 rounding in the accumulated frame times.
                if self.cook >= SMELT_SECONDS - 0.02 {
                    self.cook = (self.cook - SMELT_SECONDS).max(0.0);
                    self.finish_one();
                    if !self.can_smelt() {
                        self.cook = 0.0;
                    }
                }
            } else {
                self.cook = 0.0;
            }
            // Keep burning without a dark frame in between when more fuel is available.
            self.try_refuel();
        } else {
            // Cooling down: progress drains twice as fast as it builds.
            self.cook = (self.cook - dt * 2.0).max(0.0);
        }
    }

    pub fn accepts(slot: FurnaceSlot, item: BlockId) -> bool {
        match slot {
            FurnaceSlot::Input => smelt_result(item).is_some(),
            FurnaceSlot::Fuel => fuel_seconds(item).is_some(),
            FurnaceSlot::Output => false,
        }
    }

    fn slot_mut(&mut self, slot: FurnaceSlot) -> &mut Option<Stack> {
        match slot {
            FurnaceSlot::Input => &mut self.input,
            FurnaceSlot::Fuel => &mut self.fuel,
            FurnaceSlot::Output => &mut self.output,
        }
    }

    pub fn slot(&self, slot: FurnaceSlot) -> Option<Stack> {
        match slot {
            FurnaceSlot::Input => self.input,
            FurnaceSlot::Fuel => self.fuel,
            FurnaceSlot::Output => self.output,
        }
    }

    /// Mouse click on a furnace slot, using the shared cursor stack.
    /// Input/fuel accept only valid items; the output slot is take-only.
    pub fn click(&mut self, slot: FurnaceSlot, right: bool, cursor: &mut Option<Stack>) {
        let before = self.slot(slot).map(|s| s.0);
        {
            let target = self.slot_mut(slot);
            match slot {
                FurnaceSlot::Output => take_from_output(target, cursor),
                _ => click_stack(target, right, cursor, |b| Self::accepts(slot, b)),
            }
        }
        if slot == FurnaceSlot::Input && self.slot(slot).map(|s| s.0) != before {
            self.cook = 0.0;
        }
    }

    /// Shift-click from the furnace into the player's inventory. Returns items that did not fit
    /// back into the slot (they stay in the furnace).
    #[allow(dead_code)]
    pub fn quick_take(&mut self, slot: FurnaceSlot, inv: &mut Inventory) {
        let before = self.slot(slot).map(|s| s.0);
        let target = self.slot_mut(slot);
        if let Some((item, count)) = *target {
            let left = inv.add(item, count);
            *target = if left > 0 { Some((item, left)) } else { None };
        }
        if slot == FurnaceSlot::Input && self.slot(slot).map(|s| s.0) != before {
            self.cook = 0.0;
        }
    }

    /// Shift-click from the inventory into the furnace: smeltable items go to the input,
    /// fuel goes to the fuel slot. Returns the amount that did not fit.
    #[allow(dead_code)]
    pub fn quick_insert(&mut self, item: BlockId, mut count: u16) -> u16 {
        let slot = if Self::accepts(FurnaceSlot::Input, item) && !Self::accepts(FurnaceSlot::Fuel, item) {
            FurnaceSlot::Input
        } else if Self::accepts(FurnaceSlot::Fuel, item) && !Self::accepts(FurnaceSlot::Input, item) {
            FurnaceSlot::Fuel
        } else if Self::accepts(FurnaceSlot::Input, item) {
            // Logs are both smeltable and fuel: fill the input first, then the fuel slot.
            match self.input {
                None => FurnaceSlot::Input,
                Some((b, c)) if b == item && c < MAX_STACK => FurnaceSlot::Input,
                _ => FurnaceSlot::Fuel,
            }
        } else {
            return count;
        };
        let before = self.slot(slot).map(|s| s.0);
        let target = self.slot_mut(slot);
        match target {
            None => {
                let n = count.min(MAX_STACK);
                *target = Some((item, n));
                count -= n;
            }
            Some((b, c)) if *b == item => {
                let n = count.min(MAX_STACK.saturating_sub(*c));
                *c += n;
                count -= n;
            }
            _ => {}
        }
        if slot == FurnaceSlot::Input && self.slot(slot).map(|s| s.0) != before {
            self.cook = 0.0;
        }
        count
    }

    /// Everything stored in the furnace (used when the block is broken).
    #[allow(dead_code)]
    pub fn contents(&self) -> Vec<Stack> {
        [self.input, self.fuel, self.output].into_iter().flatten().collect()
    }

    pub fn save(&self, path: &Path) {
        let mut out = Vec::with_capacity(FILE_LEN);
        out.extend_from_slice(MAGIC);
        for s in [self.input, self.fuel, self.output] {
            match s {
                Some((b, c)) => {
                    out.push(b as u8);
                    out.extend_from_slice(&c.to_le_bytes());
                }
                None => out.extend_from_slice(&[0, 0, 0]),
            }
        }
        for v in [self.burn_left, self.burn_total, self.cook] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &out).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }

    pub fn load(path: &Path) -> Option<Self> {
        let data = fs::read(path).ok()?;
        if data.len() != FILE_LEN || &data[0..4] != MAGIC {
            return None;
        }
        let mut st = Self::default();
        let read_stack = |off: usize| -> Option<Stack> {
            let b = BlockId::from_u8(data[off]);
            let c = u16::from_le_bytes([data[off + 1], data[off + 2]]).min(MAX_STACK);
            if b != BlockId::Air && c > 0 { Some((b, c)) } else { None }
        };
        st.input = read_stack(4);
        st.fuel = read_stack(7);
        st.output = read_stack(10);
        let f = |off: usize| f32::from_le_bytes(data[off..off + 4].try_into().unwrap());
        let sane = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        st.burn_left = sane(f(13));
        st.burn_total = sane(f(17));
        st.cook = sane(f(21)).min(SMELT_SECONDS);
        Some(st)
    }
}

fn take_from_output(target: &mut Option<Stack>, cursor: &mut Option<Stack>) {
    let Some((tb, tc)) = *target else { return };
    match *cursor {
        None => {
            *cursor = Some((tb, tc));
            *target = None;
        }
        Some((cb, cc)) if cb == tb => {
            let room = max_stack(cb).saturating_sub(cc);
            let n = room.min(tc);
            if n > 0 {
                *cursor = Some((cb, cc + n));
                *target = if tc > n { Some((tb, tc - n)) } else { None };
            }
        }
        _ => {}
    }
}

/// Minecraft-style click on a single slot with an acceptance filter.
fn click_stack(
    target: &mut Option<Stack>,
    right: bool,
    cursor: &mut Option<Stack>,
    accept: impl Fn(BlockId) -> bool,
) {
    match (*cursor, *target) {
        (None, Some((b, c))) => {
            if right {
                let take = (c + 1) / 2;
                *cursor = Some((b, take));
                *target = if c > take { Some((b, c - take)) } else { None };
            } else {
                *cursor = target.take();
            }
        }
        (Some((cb, cc)), None) => {
            if !accept(cb) {
                return;
            }
            let n = if right { 1 } else { cc.min(max_stack(cb)) };
            *target = Some((cb, n));
            *cursor = if cc > n { Some((cb, cc - n)) } else { None };
        }
        (Some((cb, cc)), Some((tb, tc))) if cb == tb => {
            let room = max_stack(tb).saturating_sub(tc);
            let n = if right { 1.min(room).min(cc) } else { room.min(cc) };
            if n > 0 {
                *target = Some((tb, tc + n));
                *cursor = if cc > n { Some((cb, cc - n)) } else { None };
            }
        }
        (Some(cs), Some(ts)) => {
            if !right && accept(cs.0) {
                *target = Some(cs);
                *cursor = Some(ts);
            }
        }
        (None, None) => {}
    }
}

/// All furnaces that currently hold something, keyed by block position.
#[derive(Default)]
pub struct Furnaces {
    pub map: HashMap<FurnacePos, FurnaceState>,
}

impl Furnaces {
    pub fn tick(&mut self, dt: f32) {
        for st in self.map.values_mut() {
            if st.is_lit() || st.input.is_some() || st.cook > 0.0 {
                st.update(dt);
            }
        }
    }

    pub fn file_path(dir: &Path, p: FurnacePos) -> std::path::PathBuf {
        dir.join("furnaces").join(format!("{}_{}_{}.bin", p.0, p.1, p.2))
    }

    /// Loads one furnace (from memory, else disk, else empty) and keeps it registered.
    pub fn get_or_load(&mut self, dir: &Path, p: FurnacePos) -> &mut FurnaceState {
        self.map
            .entry(p)
            .or_insert_with(|| FurnaceState::load(&Self::file_path(dir, p)).unwrap_or_default())
    }

    /// Reads every saved furnace of a world so they keep smelting from the start.
    pub fn load_all(dir: &Path) -> Self {
        let mut f = Self::default();
        let Ok(entries) = fs::read_dir(dir.join("furnaces")) else { return f };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("bin") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let parts: Vec<&str> = stem.split('_').collect();
            if parts.len() != 3 {
                continue;
            }
            let (Ok(x), Ok(y), Ok(z)) = (parts[0].parse(), parts[1].parse(), parts[2].parse()) else { continue };
            if let Some(st) = FurnaceState::load(&path) {
                f.map.insert((x, y, z), st);
            }
        }
        f
    }

    /// Writes every furnace to disk, deleting files of furnaces that became empty.
    pub fn save_all(&mut self, dir: &Path) {
        for (&p, st) in &self.map {
            let path = Self::file_path(dir, p);
            if st.is_empty() {
                let _ = fs::remove_file(&path);
            } else {
                st.save(&path);
            }
        }
        self.map.retain(|_, st| !st.is_empty());
    }

    /// Removes a broken furnace and returns what was inside it.
    #[allow(dead_code)]
    pub fn remove(&mut self, dir: &Path, p: FurnacePos) -> Vec<Stack> {
        let _ = fs::remove_file(Self::file_path(dir, p));
        match self.map.remove(&p) {
            Some(st) => st.contents(),
            None => FurnaceState::load(&Self::file_path(dir, p)).map(|s| s.contents()).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BlockId as B;

    fn loaded(input: Stack, fuel: Option<Stack>) -> FurnaceState {
        FurnaceState { input: Some(input), fuel, ..Default::default() }
    }

    #[test]
    fn iron_ore_smelts_with_coal_over_time() {
        let mut f = loaded((B::IronOre, 2), Some((B::Coal, 1)));
        for _ in 0..70 {
            f.update(0.1); // 7 s: not done yet
        }
        assert_eq!(f.output, None);
        assert!(f.is_lit());
        for _ in 0..20 {
            f.update(0.1); // past 8 s
        }
        assert_eq!(f.output, Some((B::IronIngot, 1)));
        assert_eq!(f.input, Some((B::IronOre, 1)));
    }

    #[test]
    fn no_fuel_means_no_smelting_and_progress_drains() {
        let mut f = loaded((B::GoldOre, 1), None);
        f.update(5.0);
        assert!(!f.is_lit());
        assert_eq!(f.output, None);
        f.cook = 4.0;
        f.update(1.0);
        assert!(f.cook < 4.0);
    }

    #[test]
    fn fuel_burns_one_item_and_lasts_for_many_smelts() {
        let mut f = loaded((B::CopperOre, 10), Some((B::Coal, 1)));
        for _ in 0..(10 * 80) {
            f.update(0.1);
        }
        assert_eq!(f.output, Some((B::CopperIngot, 10)));
        assert_eq!(f.fuel, None);
        assert_eq!(f.input, None);
    }

    #[test]
    fn output_blocked_by_a_different_item() {
        let mut f = loaded((B::IronOre, 1), Some((B::Coal, 1)));
        f.output = Some((B::GoldIngot, 3));
        f.update(20.0);
        assert_eq!(f.input, Some((B::IronOre, 1)));
        assert_eq!(f.output, Some((B::GoldIngot, 3)));
    }

    #[test]
    fn stays_lit_across_consecutive_fuel_items() {
        // Planks give 7.5 s; smelting takes 8 s so a second plank must be picked up
        // without the furnace ever reporting "unlit" while work remains.
        let mut f = loaded((B::Sand, 3), Some((B::OakPlanks, 8)));
        let mut dark_frames = 0;
        for _ in 0..200 {
            f.update(0.1);
            if f.input.is_some() && !f.is_lit() {
                dark_frames += 1;
            }
        }
        assert_eq!(dark_frames, 0);
        assert!(f.output.is_some());
    }

    #[test]
    fn click_rules() {
        let mut f = FurnaceState::default();
        let mut cursor = Some((B::Dirt, 4));
        f.click(FurnaceSlot::Input, false, &mut cursor); // dirt is not smeltable
        assert_eq!(f.input, None);
        assert_eq!(cursor, Some((B::Dirt, 4)));

        let mut cursor = Some((B::IronOre, 5));
        f.click(FurnaceSlot::Input, true, &mut cursor); // right click places one
        assert_eq!(f.input, Some((B::IronOre, 1)));
        assert_eq!(cursor, Some((B::IronOre, 4)));

        let mut cursor = Some((B::Coal, 3));
        f.click(FurnaceSlot::Fuel, false, &mut cursor);
        assert_eq!(f.fuel, Some((B::Coal, 3)));

        f.output = Some((B::IronIngot, 2));
        let mut cursor = Some((B::Stone, 1));
        f.click(FurnaceSlot::Output, false, &mut cursor); // cannot insert into output
        assert_eq!(f.output, Some((B::IronIngot, 2)));
        let mut cursor = None;
        f.click(FurnaceSlot::Output, false, &mut cursor);
        assert_eq!(cursor, Some((B::IronIngot, 2)));
        assert_eq!(f.output, None);
    }

    #[test]
    fn quick_insert_routes_ore_and_fuel() {
        let mut f = FurnaceState::default();
        assert_eq!(f.quick_insert(B::IronOre, 10), 0);
        assert_eq!(f.quick_insert(B::Coal, 4), 0);
        assert_eq!(f.quick_insert(B::Dirt, 3), 3);
        assert_eq!(f.input, Some((B::IronOre, 10)));
        assert_eq!(f.fuel, Some((B::Coal, 4)));
        // Logs are smeltable AND fuel. The input holds iron ore and the fuel slot holds coal,
        // so nothing can be merged and the logs stay with the player.
        assert_eq!(f.quick_insert(B::OakLog, 2), 2);
        assert_eq!(f.fuel, Some((B::Coal, 4)));
        // With an empty furnace logs go to the input slot first, then the fuel slot.
        let mut g = FurnaceState::default();
        assert_eq!(g.quick_insert(B::OakLog, 3), 0);
        assert_eq!(g.input, Some((B::OakLog, 3)));
    }

    #[test]
    fn save_load_roundtrip_and_registry() {
        let dir = std::env::temp_dir().join("rc_furnace_test_world");
        let _ = fs::remove_dir_all(&dir);
        let mut fs_ = Furnaces::default();
        {
            let st = fs_.get_or_load(&dir, (-3, 40, 12));
            st.input = Some((B::TinOre, 7));
            st.fuel = Some((B::Charcoal, 2));
            st.burn_left = 12.5;
            st.burn_total = 80.0;
            st.cook = 3.0;
        }
        fs_.save_all(&dir);
        let loaded = Furnaces::load_all(&dir);
        let st = loaded.map.get(&(-3, 40, 12)).expect("furnace reloaded");
        assert_eq!(st.input, Some((B::TinOre, 7)));
        assert_eq!(st.fuel, Some((B::Charcoal, 2)));
        assert!((st.burn_left - 12.5).abs() < 1e-4 && (st.cook - 3.0).abs() < 1e-4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_ore_has_a_furnace_recipe() {
        for ore in [B::IronOre, B::GoldOre, B::CopperOre, B::TinOre, B::SilverOre] {
            assert!(smelt_result(ore).is_some(), "{ore:?} must be smeltable");
        }
    }
}
