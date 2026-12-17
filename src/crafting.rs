//! Minecraft-style 2x2 (hand) and 3x3 (Crafting Table) shaped & shapeless grid crafting.
use crate::block::BlockId;
use crate::inventory::{Inventory, MAX_STACK, Stack};

#[derive(Clone, Copy)]
pub enum RecipeKind {
    Shaped {
        width: u8,
        height: u8,
        /// Row-major 3x3 pattern (top-left aligned within 3x3: index = r * 3 + c).
        pattern: [Option<BlockId>; 9],
        mirror: bool,
    },
    Shapeless {
        inputs: &'static [(BlockId, u16)],
    },
}

pub struct Recipe {
    pub kind: RecipeKind,
    pub output: (BlockId, u16),
    pub needs_table: bool,
}

const fn shaped(
    width: u8,
    height: u8,
    pattern: [Option<BlockId>; 9],
    mirror: bool,
    output: (BlockId, u16),
    needs_table: bool,
) -> Recipe {
    Recipe {
        kind: RecipeKind::Shaped {
            width,
            height,
            pattern,
            mirror,
        },
        output,
        needs_table,
    }
}

const fn shapeless(
    inputs: &'static [(BlockId, u16)],
    output: (BlockId, u16),
    needs_table: bool,
) -> Recipe {
    Recipe {
        kind: RecipeKind::Shapeless { inputs },
        output,
        needs_table,
    }
}

const fn fill_2x2(b: BlockId) -> [Option<BlockId>; 9] {
    [
        Some(b), Some(b), None,
        Some(b), Some(b), None,
        None, None, None,
    ]
}

const fn fill_3x3(b: BlockId) -> [Option<BlockId>; 9] {
    [
        Some(b), Some(b), Some(b),
        Some(b), Some(b), Some(b),
        Some(b), Some(b), Some(b),
    ]
}

const fn vert_2(top: BlockId, bot: BlockId) -> [Option<BlockId>; 9] {
    [
        Some(top), None, None,
        Some(bot), None, None,
        None, None, None,
    ]
}

const fn pickaxe_pat(head: BlockId) -> [Option<BlockId>; 9] {
    [
        Some(head), Some(head), Some(head),
        None, Some(BlockId::Stick), None,
        None, Some(BlockId::Stick), None,
    ]
}

const fn sword_pat(blade: BlockId) -> [Option<BlockId>; 9] {
    [
        Some(blade), None, None,
        Some(blade), None, None,
        Some(BlockId::Stick), None, None,
    ]
}

pub const RECIPES: &[Recipe] = &[
    // --- 1..=4: Wood Logs -> Planks (2x2 Hand) ---
    shapeless(&[(BlockId::OakLog, 1)], (BlockId::OakPlanks, 4), false),
    shapeless(&[(BlockId::BirchLog, 1)], (BlockId::BirchPlanks, 4), false),
    shapeless(&[(BlockId::SpruceLog, 1)], (BlockId::SprucePlanks, 4), false),
    shapeless(&[(BlockId::AcaciaLog, 1)], (BlockId::AcaciaPlanks, 4), false),

    // --- 5..=8: Planks -> Sticks (2x2 Hand) ---
    shaped(1, 2, vert_2(BlockId::OakPlanks, BlockId::OakPlanks), false, (BlockId::Stick, 4), false),
    shaped(1, 2, vert_2(BlockId::BirchPlanks, BlockId::BirchPlanks), false, (BlockId::Stick, 4), false),
    shaped(1, 2, vert_2(BlockId::SprucePlanks, BlockId::SprucePlanks), false, (BlockId::Stick, 4), false),
    shaped(1, 2, vert_2(BlockId::AcaciaPlanks, BlockId::AcaciaPlanks), false, (BlockId::Stick, 4), false),

    // --- 9..=12: Crafting Tables (2x2 Hand) ---
    shaped(2, 2, fill_2x2(BlockId::OakPlanks), false, (BlockId::CraftingTable, 1), false),
    shaped(2, 2, fill_2x2(BlockId::BirchPlanks), false, (BlockId::CraftingTable, 1), false),
    shaped(2, 2, fill_2x2(BlockId::SprucePlanks), false, (BlockId::CraftingTable, 1), false),
    shaped(2, 2, fill_2x2(BlockId::AcaciaPlanks), false, (BlockId::CraftingTable, 1), false),

    // --- 13..=15: Torches (2x2 Hand) ---
    shaped(1, 2, vert_2(BlockId::Coal, BlockId::Stick), false, (BlockId::Torch, 4), false),
    shaped(1, 2, vert_2(BlockId::Charcoal, BlockId::Stick), false, (BlockId::Torch, 4), false),
    shaped(1, 2, vert_2(BlockId::CoalOre, BlockId::Stick), false, (BlockId::Torch, 4), false),

    // --- 16..=21: Wood Structures (3x3 Crafting Table) ---
    shaped(
        3,
        1,
        [Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), None, None, None, None, None, None],
        false,
        (BlockId::OakSlab, 6),
        true,
    ),
    shaped(
        3,
        3,
        [
            Some(BlockId::OakPlanks), None, None,
            Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), None,
            Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), Some(BlockId::OakPlanks),
        ],
        true,
        (BlockId::OakStairs, 4),
        true,
    ),
    shaped(
        3,
        2,
        [
            Some(BlockId::OakPlanks), Some(BlockId::Stick), Some(BlockId::OakPlanks),
            Some(BlockId::OakPlanks), Some(BlockId::Stick), Some(BlockId::OakPlanks),
            None, None, None,
        ],
        false,
        (BlockId::OakFence, 3),
        true,
    ),
    shaped(
        3,
        3,
        [
            Some(BlockId::Stick), None, Some(BlockId::Stick),
            Some(BlockId::Stick), Some(BlockId::Stick), Some(BlockId::Stick),
            Some(BlockId::Stick), None, Some(BlockId::Stick),
        ],
        false,
        (BlockId::Ladder, 3),
        true,
    ),
    shaped(
        3,
        3,
        [
            Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), Some(BlockId::OakPlanks),
            Some(BlockId::Book), Some(BlockId::Book), Some(BlockId::Book),
            Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), Some(BlockId::OakPlanks),
        ],
        false,
        (BlockId::Bookshelf, 1),
        true,
    ),
    shaped(
        3,
        2,
        [
            Some(BlockId::Glass), Some(BlockId::Glass), Some(BlockId::Glass),
            Some(BlockId::Glass), Some(BlockId::Glass), Some(BlockId::Glass),
            None, None, None,
        ],
        false,
        (BlockId::GlassPane, 16),
        true,
    ),

    // --- 22..=28: Masonry & 2x2 Blocks ---
    shaped(2, 2, fill_2x2(BlockId::Sand), false, (BlockId::Sandstone, 1), false),
    shaped(2, 2, fill_2x2(BlockId::Stone), false, (BlockId::StoneBricks, 4), false),
    shaped(2, 2, fill_2x2(BlockId::Cobblestone), false, (BlockId::SmoothStone, 4), false),
    shaped(2, 2, fill_2x2(BlockId::Clay), false, (BlockId::ClayBricks, 1), false),
    shaped(2, 2, fill_2x2(BlockId::BrickItem), false, (BlockId::Bricks, 1), false),
    shaped(2, 2, fill_2x2(BlockId::Snow), false, (BlockId::Ice, 1), false),
    shapeless(&[(BlockId::Cobblestone, 1), (BlockId::MossBlock, 1)], (BlockId::MossyCobblestone, 1), false),

    // --- 29..=36: Stone & Biome Variants (2x2 Hand) ---
    shapeless(&[(BlockId::Dirt, 1), (BlockId::OakLeaves, 1)], (BlockId::MossBlock, 1), false),
    shapeless(&[(BlockId::Dirt, 1), (BlockId::SpruceLeaves, 1)], (BlockId::Podzol, 1), false),
    shapeless(&[(BlockId::Stone, 1), (BlockId::Coal, 1)], (BlockId::Basalt, 2), false),
    shapeless(&[(BlockId::Stone, 1), (BlockId::Sand, 1)], (BlockId::Granite, 2), false),
    shapeless(&[(BlockId::Stone, 1), (BlockId::Gravel, 1)], (BlockId::Andesite, 2), false),
    shapeless(&[(BlockId::Stone, 1), (BlockId::Clay, 1)], (BlockId::Marble, 2), false),
    shaped(2, 2, fill_2x2(BlockId::Basalt), false, (BlockId::Deepslate, 4), false),
    shaped(2, 2, fill_2x2(BlockId::Deepslate), false, (BlockId::Obsidian, 1), false),

    // --- 37..=42: Furnace, Lighting, Paper & Books ---
    shaped(
        3,
        3,
        [
            Some(BlockId::Cobblestone), Some(BlockId::Cobblestone), Some(BlockId::Cobblestone),
            Some(BlockId::Cobblestone), None, Some(BlockId::Cobblestone),
            Some(BlockId::Cobblestone), Some(BlockId::Cobblestone), Some(BlockId::Cobblestone),
        ],
        false,
        (BlockId::Furnace, 1),
        true,
    ),
    shapeless(&[(BlockId::Glowstone, 1), (BlockId::Glass, 1)], (BlockId::Lantern, 1), false),
    shaped(
        3,
        3,
        [
            Some(BlockId::IronIngot), Some(BlockId::IronIngot), Some(BlockId::IronIngot),
            Some(BlockId::IronIngot), Some(BlockId::Torch), Some(BlockId::IronIngot),
            Some(BlockId::IronIngot), Some(BlockId::IronIngot), Some(BlockId::IronIngot),
        ],
        false,
        (BlockId::Lantern, 4),
        true,
    ),
    shaped(
        3,
        1,
        [Some(BlockId::Cactus), Some(BlockId::Cactus), Some(BlockId::Cactus), None, None, None, None, None, None],
        false,
        (BlockId::Paper, 3),
        true,
    ),
    shaped(
        3,
        1,
        [Some(BlockId::BirchLeaves), Some(BlockId::BirchLeaves), Some(BlockId::BirchLeaves), None, None, None, None, None, None],
        false,
        (BlockId::Paper, 3),
        true,
    ),
    shapeless(&[(BlockId::Paper, 3), (BlockId::OakPlanks, 1)], (BlockId::Book, 1), false),

    // --- 43..=54: Ore Refining, Glass, Brick, Charcoal & Food ---
    shapeless(&[(BlockId::IronOre, 1), (BlockId::Coal, 1)], (BlockId::IronIngot, 1), false),
    shapeless(&[(BlockId::IronOre, 1), (BlockId::Charcoal, 1)], (BlockId::IronIngot, 1), false),
    shapeless(&[(BlockId::GoldOre, 1), (BlockId::Coal, 1)], (BlockId::GoldIngot, 1), false),
    shapeless(&[(BlockId::GoldOre, 1), (BlockId::Charcoal, 1)], (BlockId::GoldIngot, 1), false),
    shapeless(&[(BlockId::CopperOre, 1), (BlockId::Coal, 1)], (BlockId::CopperIngot, 1), false),
    shapeless(&[(BlockId::TinOre, 1), (BlockId::Coal, 1)], (BlockId::TinIngot, 1), false),
    shapeless(&[(BlockId::SilverOre, 1), (BlockId::Coal, 1)], (BlockId::SilverIngot, 1), false),
    shapeless(&[(BlockId::Sand, 1), (BlockId::Coal, 1)], (BlockId::Glass, 2), false),
    shapeless(&[(BlockId::Sand, 1), (BlockId::Charcoal, 1)], (BlockId::Glass, 2), false),
    shapeless(&[(BlockId::Clay, 1), (BlockId::Coal, 1)], (BlockId::BrickItem, 1), false),
    shapeless(&[(BlockId::Pork, 1), (BlockId::Coal, 1)], (BlockId::CookedPork, 1), false),
    shapeless(&[(BlockId::Pork, 1), (BlockId::Charcoal, 1)], (BlockId::CookedPork, 1), false),
    shapeless(&[(BlockId::OakLog, 1), (BlockId::Coal, 1)], (BlockId::Charcoal, 2), false),
    shapeless(&[(BlockId::BirchLog, 1), (BlockId::Coal, 1)], (BlockId::Charcoal, 2), false),

    // --- 57..=62: 3x3 Storage Blocks (Crafting Table) ---
    shaped(3, 3, fill_3x3(BlockId::CopperIngot), false, (BlockId::CopperBlock, 1), true),
    shaped(3, 3, fill_3x3(BlockId::TinIngot), false, (BlockId::TinBlock, 1), true),
    shaped(3, 3, fill_3x3(BlockId::SilverIngot), false, (BlockId::SilverBlock, 1), true),
    shaped(3, 3, fill_3x3(BlockId::EmeraldOre), false, (BlockId::EmeraldBlock, 1), true),
    shaped(3, 3, fill_3x3(BlockId::LapisOre), false, (BlockId::LapisBlock, 1), true),
    shaped(3, 3, fill_3x3(BlockId::RedstoneDust), false, (BlockId::RedstoneBlock, 1), true),

    // --- 63..=68: Uncraft Storage Blocks -> 9 Ingots/Gems (Hand) ---
    shapeless(&[(BlockId::CopperBlock, 1)], (BlockId::CopperIngot, 9), false),
    shapeless(&[(BlockId::TinBlock, 1)], (BlockId::TinIngot, 9), false),
    shapeless(&[(BlockId::SilverBlock, 1)], (BlockId::SilverIngot, 9), false),
    shapeless(&[(BlockId::EmeraldBlock, 1)], (BlockId::EmeraldOre, 9), false),
    shapeless(&[(BlockId::LapisBlock, 1)], (BlockId::LapisOre, 9), false),
    shapeless(&[(BlockId::RedstoneBlock, 1)], (BlockId::RedstoneDust, 9), false),

    // --- 69..=72: Pickaxes (3x3 Crafting Table) ---
    shaped(3, 3, pickaxe_pat(BlockId::OakPlanks), false, (BlockId::WoodPickaxe, 1), true),
    shaped(3, 3, pickaxe_pat(BlockId::Cobblestone), false, (BlockId::StonePickaxe, 1), true),
    shaped(3, 3, pickaxe_pat(BlockId::IronIngot), false, (BlockId::IronPickaxe, 1), true),
    shaped(3, 3, pickaxe_pat(BlockId::Diamond), false, (BlockId::DiamondPickaxe, 1), true),

    // --- 73..=76: Swords (3x3 Crafting Table) ---
    shaped(1, 3, sword_pat(BlockId::OakPlanks), false, (BlockId::WoodSword, 1), true),
    shaped(1, 3, sword_pat(BlockId::Cobblestone), false, (BlockId::StoneSword, 1), true),
    shaped(1, 3, sword_pat(BlockId::IronIngot), false, (BlockId::IronSword, 1), true),
    shaped(1, 3, sword_pat(BlockId::Diamond), false, (BlockId::DiamondSword, 1), true),

    // --- 77..=86: Wool, Hay Bale, Glowstone & Mob Drop Recipes ---
    shaped(3, 3, fill_3x3(BlockId::OakLeaves), false, (BlockId::HayBale, 1), true),
    shaped(2, 2, fill_2x2(BlockId::BirchLeaves), false, (BlockId::Wool, 1), false),
    shaped(2, 2, fill_2x2(BlockId::StringItem), false, (BlockId::Wool, 1), false),
    shapeless(&[(BlockId::Paper, 3), (BlockId::Leather, 1)], (BlockId::Book, 1), false),
    shapeless(&[(BlockId::RawBeef, 1), (BlockId::Coal, 1)], (BlockId::CookedBeef, 1), false),
    shapeless(&[(BlockId::RawBeef, 1), (BlockId::Charcoal, 1)], (BlockId::CookedBeef, 1), false),
    shapeless(&[(BlockId::RawMutton, 1), (BlockId::Coal, 1)], (BlockId::CookedMutton, 1), false),
    shapeless(&[(BlockId::RawMutton, 1), (BlockId::Charcoal, 1)], (BlockId::CookedMutton, 1), false),
    shaped(2, 2, fill_2x2(BlockId::Slimeball), false, (BlockId::MossBlock, 2), false),
    shapeless(&[(BlockId::Pumpkin, 1), (BlockId::Torch, 1)], (BlockId::Glowstone, 1), false),
    shapeless(&[(BlockId::Gravel, 1), (BlockId::Flint, 1)], (BlockId::Clay, 2), false),
    shapeless(&[(BlockId::Gunpowder, 2), (BlockId::Sand, 2)], (BlockId::SmoothStone, 4), false),

    // Bed: three wool across the top, three planks beneath (crafting table).
    shaped(3, 2, [
        Some(BlockId::Wool), Some(BlockId::Wool), Some(BlockId::Wool),
        Some(BlockId::OakPlanks), Some(BlockId::OakPlanks), Some(BlockId::OakPlanks),
        None, None, None,
    ], false, (BlockId::Bed, 1), true),
];

/// Returns `(recipe_index, output_block, output_count)` for the active `side x side` grid.
pub fn match_grid(grid: &[Option<Stack>], side: usize) -> Option<(usize, BlockId, u16)> {
    let mut min_r = side;
    let mut max_r = 0;
    let mut min_c = side;
    let mut max_c = 0;
    let mut total_slots = 0usize;

    for r in 0..side {
        for c in 0..side {
            if grid.get(r * side + c).copied().flatten().is_some() {
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_c = min_c.min(c);
                max_c = max_c.max(c);
                total_slots += 1;
            }
        }
    }

    if total_slots == 0 {
        return None;
    }

    let gw = max_c - min_c + 1;
    let gh = max_r - min_r + 1;

    for (idx, rec) in RECIPES.iter().enumerate() {
        if rec.needs_table && side < 3 {
            continue;
        }

        match rec.kind {
            RecipeKind::Shaped {
                width,
                height,
                pattern,
                mirror,
            } => {
                if gw != width as usize || gh != height as usize {
                    continue;
                }
                let matches_normal = (0..gh).all(|r| {
                    (0..gw).all(|c| {
                        let got = grid[(min_r + r) * side + (min_c + c)].map(|(b, _)| b);
                        got == pattern[r * 3 + c]
                    })
                });
                let matches_mirror = mirror
                    && (0..gh).all(|r| {
                        (0..gw).all(|c| {
                            let got = grid[(min_r + r) * side + (min_c + (gw - 1 - c))].map(|(b, _)| b);
                            got == pattern[r * 3 + c]
                        })
                    });
                if matches_normal || matches_mirror {
                    return Some((idx, rec.output.0, rec.output.1));
                }
            }
            RecipeKind::Shapeless { inputs } => {
                let expected_slots: usize = inputs.iter().map(|&(_, n)| n as usize).sum();
                if total_slots != expected_slots {
                    continue;
                }
                let ok = inputs.iter().all(|&(b, need)| {
                    let count = (0..side * side)
                        .filter(|&i| grid.get(i).copied().flatten().map(|(gb, _)| gb) == Some(b))
                        .count();
                    count == need as usize
                });
                if ok {
                    return Some((idx, rec.output.0, rec.output.1));
                }
            }
        }
    }

    None
}

/// Minecraft-style left/right click interaction for a single crafting grid slot.
pub fn click_grid_slot(
    slot: &mut Option<Stack>,
    right_click: bool,
    cursor: &mut Option<Stack>,
) {
    match (*cursor, *slot) {
        (None, Some((b, c))) => {
            if right_click {
                let take = (c + 1) / 2;
                *cursor = Some((b, take));
                *slot = if c > take { Some((b, c - take)) } else { None };
            } else {
                *cursor = slot.take();
            }
        }
        (Some((b, c)), None) => {
            if right_click {
                *slot = Some((b, 1));
                *cursor = if c > 1 { Some((b, c - 1)) } else { None };
            } else {
                *slot = Some((b, c));
                *cursor = None;
            }
        }
        (Some((cb, cc)), Some((tb, tc))) if cb == tb => {
            let room = MAX_STACK - tc;
            if room > 0 {
                let amt = if right_click { 1.min(room).min(cc) } else { room.min(cc) };
                *slot = Some((tb, tc + amt));
                *cursor = if cc > amt { Some((cb, cc - amt)) } else { None };
            }
        }
        (Some(cs), Some(ts)) => {
            if !right_click {
                *slot = Some(cs);
                *cursor = Some(ts);
            }
        }
        (None, None) => {}
    }
}

pub fn max_grid_batches(grid: &[Option<Stack>], side: usize) -> u16 {
    let mut min_c = u16::MAX;
    for i in 0..(side * side) {
        if let Some((_, c)) = grid[i] {
            min_c = min_c.min(c);
        }
    }
    if min_c == u16::MAX { 0 } else { min_c }
}

pub fn consume_grid_batches(grid: &mut [Option<Stack>], side: usize, batches: u16) {
    if batches == 0 {
        return;
    }
    for i in 0..(side * side) {
        if let Some((b, c)) = grid[i] {
            grid[i] = if c > batches {
                Some((b, c - batches))
            } else {
                None
            };
        }
    }
}

/// Returns total unique ingredient counts for display/auto-fill in the Recipe Book.
pub fn recipe_ingredients(rec: &Recipe) -> Vec<(BlockId, u16)> {
    let mut list: Vec<(BlockId, u16)> = Vec::new();
    match rec.kind {
        RecipeKind::Shaped {
            width,
            height,
            pattern,
            ..
        } => {
            for r in 0..height as usize {
                for c in 0..width as usize {
                    if let Some(b) = pattern[r * 3 + c] {
                        if let Some(entry) = list.iter_mut().find(|(eb, _)| *eb == b) {
                            entry.1 += 1;
                        } else {
                            list.push((b, 1));
                        }
                    }
                }
            }
        }
        RecipeKind::Shapeless { inputs } => {
            list.extend_from_slice(inputs);
        }
    }
    list
}

pub fn has_ingredients(inv: &Inventory, rec: &Recipe) -> bool {
    recipe_ingredients(rec)
        .into_iter()
        .all(|(b, need)| inv.count(b) >= need as u32)
}

/// Returns all items currently in `grid` back into `inv` (dropping excess only if full).
pub fn return_grid_to_inventory(inv: &mut Inventory, grid: &mut [Option<Stack>]) -> Vec<Stack> {
    let mut overflow = Vec::new();
    for slot in grid.iter_mut() {
        if let Some((b, n)) = slot.take() {
            let left = inv.add(b, n);
            if left > 0 {
                overflow.push((b, left));
            }
        }
    }
    overflow
}

/// Clears `grid` back to `inv`, then places 1 craft batch of `rec` into `grid`.
pub fn autofill_recipe(
    inv: &mut Inventory,
    grid: &mut [Option<Stack>; 9],
    rec: &Recipe,
    side: usize,
) -> bool {
    if rec.needs_table && side < 3 {
        return false;
    }
    let mut inv_tmp = inv.clone();
    let mut grid_tmp = *grid;
    if !return_grid_to_inventory(&mut inv_tmp, &mut grid_tmp).is_empty() {
        return false;
    }
    for (b, need) in recipe_ingredients(rec) {
        if !inv_tmp.remove(b, need) {
            return false;
        }
    }
    match rec.kind {
        RecipeKind::Shaped {
            width,
            height,
            pattern,
            ..
        } => {
            if width as usize > side || height as usize > side {
                return false;
            }
            for r in 0..height as usize {
                for c in 0..width as usize {
                    if let Some(b) = pattern[r * 3 + c] {
                        grid_tmp[r * side + c] = Some((b, 1));
                    }
                }
            }
        }
        RecipeKind::Shapeless { inputs } => {
            let mut idx = 0usize;
            for &(b, need) in inputs {
                for _ in 0..need {
                    if idx >= side * side {
                        return false;
                    }
                    grid_tmp[idx] = Some((b, 1));
                    idx += 1;
                }
            }
        }
    }
    *inv = inv_tmp;
    *grid = grid_tmp;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn has_at_least_60_unique_recipes() {
        assert!(RECIPES.len() >= 60, "expected >= 60 recipes, got {}", RECIPES.len());
        let mut seen = HashSet::new();
        for (i, r) in RECIPES.iter().enumerate() {
            let sig = match r.kind {
                RecipeKind::Shaped { width, height, pattern, .. } => {
                    format!("S:{width}x{height}:{pattern:?}:{}", r.needs_table)
                }
                RecipeKind::Shapeless { inputs } => {
                    let mut v: Vec<(u8, u16)> = inputs.iter().map(|&(b, n)| (b as u8, n)).collect();
                    v.sort();
                    format!("L:{v:?}:{}", r.needs_table)
                }
            };
            assert!(seen.insert(sig), "duplicate recipe pattern at index {i}");
        }
    }

    #[test]
    fn shaped_offset_and_mirror_work() {
        // Torch placed in right column of 2x2 grid
        let mut g2 = [None; 9];
        g2[1] = Some((BlockId::Coal, 2));
        g2[3] = Some((BlockId::Stick, 2));
        let m = match_grid(&g2, 2).expect("torch should match in column 1");
        assert_eq!((m.1, m.2), (BlockId::Torch, 4));

        // Mirrored Oak Stairs in 3x3 grid (slope facing left instead of right)
        let mut g3 = [None; 9];
        g3[2] = Some((BlockId::OakPlanks, 1));
        g3[4] = Some((BlockId::OakPlanks, 1));
        g3[5] = Some((BlockId::OakPlanks, 1));
        g3[6] = Some((BlockId::OakPlanks, 1));
        g3[7] = Some((BlockId::OakPlanks, 1));
        g3[8] = Some((BlockId::OakPlanks, 1));
        let m2 = match_grid(&g3, 3).expect("mirrored stairs should match");
        assert_eq!((m2.1, m2.2), (BlockId::OakStairs, 4));
    }

    #[test]
    fn table_only_recipes_blocked_in_2x2() {
        // 1x3 Diamond Sword does not fit in 2x2; 3x1 OakSlab requires table
        let mut g2 = [None; 9];
        g2[0] = Some((BlockId::OakPlanks, 1));
        g2[1] = Some((BlockId::OakPlanks, 1));
        assert!(match_grid(&g2, 2).is_none());

        let mut g3 = [None; 9];
        g3[3] = Some((BlockId::OakPlanks, 1));
        g3[4] = Some((BlockId::OakPlanks, 1));
        g3[5] = Some((BlockId::OakPlanks, 1));
        let m = match_grid(&g3, 3).expect("slab should match in 3x3");
        assert_eq!((m.1, m.2), (BlockId::OakSlab, 6));
    }

    #[test]
    fn autofill_and_consume_grid() {
        let mut inv = Inventory::default();
        inv.add(BlockId::OakLog, 2);
        inv.add(BlockId::Stick, 2);
        let mut grid = [None; 9];
        let planks_rec = &RECIPES[0];
        assert!(autofill_recipe(&mut inv, &mut grid, planks_rec, 2));
        assert_eq!(inv.count(BlockId::OakLog), 1);
        let (_, out_b, out_n) = match_grid(&grid, 2).unwrap();
        assert_eq!((out_b, out_n), (BlockId::OakPlanks, 4));
        consume_grid_batches(&mut grid, 2, 1);
        assert!(grid.iter().all(|s| s.is_none()));
    }
}
