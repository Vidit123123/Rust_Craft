//! Deterministic structure generation for newly generated terrain columns.
//!
//! Hut candidates are selected from deterministic 50-chunk regions. Each region
//! gets one 1..=100 roll; rolls 1 through 90 permit a hut. Coordinate
//! hashes keep generation independent of chunk load order.

use crate::block::BlockId;
use crate::noise::{hash2i, sample_column_climate, Biome, SEA_LEVEL, WORLD_SEED};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use crate::storage::CHUNK_HEIGHT;
use crate::world::ChunkColumn;

const HUT_RADIUS: i32 = 4;
const HUT_CELL_SIZE_X: i32 = 160; // 10 chunks.
const HUT_CELL_SIZE_Z: i32 = 80;  // 5 chunks: 50 chunks per region.
const STRUCTURE_SEED: u32 = WORLD_SEED ^ 0x5A71_2C39;
const HUT_CHANCE_PERCENT: u32 = 90; // 90% chance per 50-chunk region.
const SITE_ATTEMPTS: u32 = 8;

/// Adds deterministic abandoned huts to a newly generated chunk column.
///
/// Each 160x80-block region contains 50 chunks and receives one deterministic
/// roll from 1..=100. A hut is considered when the roll is at most 90
/// (90% chance per region), then suitable terrain is tested.
pub fn generate_in_column(col: &mut ChunkColumn, cx: i32, cz: i32) {
    let base_x = cx * 16;
    let base_z = cz * 16;

    let min_cell_x = (base_x - HUT_RADIUS).div_euclid(HUT_CELL_SIZE_X);
    let max_cell_x = (base_x + 15 + HUT_RADIUS).div_euclid(HUT_CELL_SIZE_X);
    let min_cell_z = (base_z - HUT_RADIUS).div_euclid(HUT_CELL_SIZE_Z);
    let max_cell_z = (base_z + 15 + HUT_RADIUS).div_euclid(HUT_CELL_SIZE_Z);

    for cell_z in min_cell_z..=max_cell_z {
        for cell_x in min_cell_x..=max_cell_x {
            let cell_hash = hash2i(cell_x, cell_z, STRUCTURE_SEED);
            let roll = cell_hash % 100 + 1;
            if roll > HUT_CHANCE_PERCENT {
                continue;
            }

            // Try a few deterministic positions so a cell near a biome edge
            // or on uneven ground does not waste its only structure opportunity.
            for attempt in 0..SITE_ATTEMPTS {
                let h = hash2i(
                    cell_x.wrapping_mul(17).wrapping_add(attempt as i32 * 31),
                    cell_z.wrapping_mul(29).wrapping_sub(attempt as i32 * 13),
                    STRUCTURE_SEED.wrapping_add(0x9E37_79B9u32.wrapping_mul(attempt + 1)),
                );
                // Keep candidate centers away from cell edges. Adjacent cells
                // therefore cannot place these 9x9 structures on top of each other.
                let anchor_x = cell_x * HUT_CELL_SIZE_X + 24 + (h % 112) as i32;
                let anchor_z = cell_z * HUT_CELL_SIZE_Z + 12 + ((h >> 8) % 56) as i32;

                // Keep the immediate spawn region clear.
                if anchor_x.abs() < 48 && anchor_z.abs() < 48 {
                    continue;
                }

                if let Some(floor_y) = suitable_hut_site(anchor_x, anchor_z) {
                    build_abandoned_hut(col, cx, cz, anchor_x, anchor_z, floor_y);
                    break;
                }
            }
        }
    }

    generate_towers_in_column(col, cx, cz);
}

// ============================================================
// WATCH TOWERS
// ============================================================

const TOWER_CELL: i32 = 192; // 12 chunks per side.
const TOWER_CHANCE_PERCENT: u32 = 80;
const TOWER_SEED: u32 = WORLD_SEED ^ 0x7B3E_91D5;
/// Deck height above the ground level `b` the tower is anchored to.
const TOWER_DECK: i32 = 12;
const TOWER_REACH: i32 = 3; // footprint radius incl. the stone porch/deck overhang.

/// (anchor_x, anchor_z, ground_y) of the tower in a cell, if one is placed there.
pub type TowerSite = (i32, i32, i32);

fn tower_cache() -> &'static Mutex<HashMap<(i32, i32), Option<TowerSite>>> {
    static CACHE: OnceLock<Mutex<HashMap<(i32, i32), Option<TowerSite>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn compute_tower_site(cell_x: i32, cell_z: i32) -> Option<TowerSite> {
    let cell_hash = hash2i(cell_x, cell_z, TOWER_SEED);
    if cell_hash % 100 >= TOWER_CHANCE_PERCENT {
        return None;
    }
    for attempt in 0..SITE_ATTEMPTS {
        let h = hash2i(
            cell_x.wrapping_mul(23).wrapping_add(attempt as i32 * 41),
            cell_z.wrapping_mul(37).wrapping_sub(attempt as i32 * 19),
            TOWER_SEED.wrapping_add(0x85EB_CA6Bu32.wrapping_mul(attempt + 1)),
        );
        let ax = cell_x * TOWER_CELL + 24 + (h % 144) as i32;
        let az = cell_z * TOWER_CELL + 24 + ((h >> 10) % 144) as i32;
        if ax.abs() < 56 && az.abs() < 56 {
            continue;
        }
        let (_, biome) = sample_column_climate(ax, az, WORLD_SEED);
        if biome == Biome::Ocean {
            continue;
        }
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        let mut wet = false;
        for dz in (-TOWER_REACH..=TOWER_REACH).step_by(3) {
            for dx in (-TOWER_REACH..=TOWER_REACH).step_by(3) {
                let (ht, _) = sample_column_climate(ax + dx, az + dz, WORLD_SEED);
                lo = lo.min(ht);
                hi = hi.max(ht);
                wet |= ht <= SEA_LEVEL + 1;
            }
        }
        if wet || hi - lo > 4 || hi + TOWER_DECK + 6 >= CHUNK_HEIGHT as i32 {
            continue;
        }
        return Some((ax, az, hi));
    }
    None
}

/// Cached lookup of the tower site of one cell (safe to call from any thread).
pub fn tower_site_in_cell(cell_x: i32, cell_z: i32) -> Option<TowerSite> {
    if let Some(v) = tower_cache().lock().ok().and_then(|c| c.get(&(cell_x, cell_z)).copied()) {
        return v;
    }
    let v = compute_tower_site(cell_x, cell_z);
    if let Ok(mut c) = tower_cache().lock() {
        c.insert((cell_x, cell_z), v);
    }
    v
}

/// Nearest known watch tower to (px, pz) for the HUD compass. At most `budget` uncached cells
/// are computed per call so the main thread never hitches; results fill in over a few frames.
pub fn nearest_tower(px: i32, pz: i32, mut budget: u32) -> Option<(i32, i32)> {
    let (ccx, ccz) = (px.div_euclid(TOWER_CELL), pz.div_euclid(TOWER_CELL));
    let mut best: Option<(i64, (i32, i32))> = None;
    for cz in ccz - 1..=ccz + 1 {
        for cx in ccx - 1..=ccx + 1 {
            let cached = tower_cache().lock().ok().and_then(|c| c.get(&(cx, cz)).copied());
            let site = match cached {
                Some(v) => v,
                None if budget > 0 => {
                    budget -= 1;
                    tower_site_in_cell(cx, cz)
                }
                None => None,
            };
            if let Some((ax, az, _)) = site {
                let (dx, dz) = ((ax - px) as i64, (az - pz) as i64);
                let d = dx * dx + dz * dz;
                if best.map_or(true, |(bd, _)| d < bd) {
                    best = Some((d, (ax, az)));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn generate_towers_in_column(col: &mut ChunkColumn, cx: i32, cz: i32) {
    let (bx, bz) = (cx * 16, cz * 16);
    let r = TOWER_REACH + 1;
    for cell_z in (bz - r).div_euclid(TOWER_CELL)..=(bz + 15 + r).div_euclid(TOWER_CELL) {
        for cell_x in (bx - r).div_euclid(TOWER_CELL)..=(bx + 15 + r).div_euclid(TOWER_CELL) {
            if let Some((ax, az, ground)) = tower_site_in_cell(cell_x, cell_z) {
                if ax + r >= bx && ax - r <= bx + 15 && az + r >= bz && az - r <= bz + 15 {
                    build_watch_tower(col, bx, bz, ax, az, ground);
                }
            }
        }
    }
}

/// Stone-brick lookout: 3x3 interior, three levels joined by a ladder shaft, glass arrow
/// slits, a torch-lit interior and an open battlemented deck with a loot chest on top.
fn build_watch_tower(col: &mut ChunkColumn, bx: i32, bz: i32, ax: i32, az: i32, b: i32) {
    use BlockId as B;
    let deck = b + TOWER_DECK;
    let mut put = |dx: i32, y: i32, dz: i32, block: BlockId| {
        set_local(col, bx, bz, ax + dx, y, az + dz, block);
    };
    let wall_block = |dx: i32, y: i32, dz: i32| -> BlockId {
        match hash2i(ax + dx + y * 7, az + dz - y * 3, TOWER_SEED) % 8 {
            0 | 1 => B::Cobblestone,
            2 => B::MossyCobblestone,
            _ => B::StoneBricks,
        }
    };

    for dz in -TOWER_REACH..=TOWER_REACH {
        for dx in -TOWER_REACH..=TOWER_REACH {
            let ring = dx.abs().max(dz.abs());
            let (ground, _) = sample_column_climate(ax + dx, az + dz, WORLD_SEED);
            // Foundation / porch up to ground level b.
            for y in (ground + 1)..=b {
                put(dx, y, dz, B::Cobblestone);
            }
            if ring == 3 {
                put(dx, b, dz, B::StoneBricks);
                // Deck overhang with battlements.
                put(dx, deck, dz, B::StoneBricks);
                if (dx + dz).rem_euclid(2) == 0 {
                    put(dx, deck + 1, dz, B::StoneBricks);
                }
                continue;
            }
            // Ground floor.
            put(dx, b, dz, if ring == 2 { B::StoneBricks } else { B::OakPlanks });
            for y in (b + 1)..deck {
                if ring == 2 {
                    put(dx, y, dz, wall_block(dx, y, dz));
                } else {
                    put(dx, y, dz, B::Air);
                }
            }
            // Deck level.
            put(dx, deck, dz, if ring == 2 { B::StoneBricks } else { B::OakPlanks });
            for y in (deck + 1)..=(deck + 3) {
                if ring < 3 {
                    put(dx, y, dz, B::Air);
                }
            }
        }
    }

    // Corner pillars with lanterns.
    for &(sx, sz) in &[(-3, -3), (3, -3), (-3, 3), (3, 3)] {
        put(sx, deck + 1, sz, B::StoneBricks);
        put(sx, deck + 2, sz, B::StoneBricks);
        put(sx, deck + 3, sz, B::Lantern);
    }

    // Intermediate floors (planks) at +4 and +8.
    for &fy in &[b + 4, b + 8] {
        for dz in -1..=1 {
            for dx in -1..=1 {
                put(dx, fy, dz, B::OakPlanks);
            }
        }
    }

    // Door facing north (-z), two blocks tall, and a ground porch step.
    put(0, b + 1, -2, B::Air);
    put(0, b + 2, -2, B::Air);

    // Arrow slits.
    for &wy in &[b + 6, b + 10] {
        put(2, wy, 0, B::GlassPane);
        put(-2, wy, 0, B::GlassPane);
        put(0, wy, 2, B::GlassPane);
    }

    // Ladder shaft in the (+1,+1) corner, from the ground up through the deck.
    for y in (b + 1)..=(deck + 1) {
        put(1, y, 1, B::Ladder);
    }

    // Light on every level and loot on the deck.
    for &ty in &[b + 2, b + 6, b + 10] {
        put(-1, ty, 1, B::Torch);
    }
    put(-1, deck + 1, -1, B::Chest);
    put(-1, deck + 1, 1, B::Torch);
}

/// The footprint is deliberately asymmetric: a main room, a short side wing,
/// and a tiny front porch form an irregular, old homestead silhouette.
#[inline]
fn in_footprint(dx: i32, dz: i32) -> bool {
    let main_room = (-3..=3).contains(&dx) && (-3..=2).contains(&dz);
    let side_wing = (-4..=-2).contains(&dx) && (1..=4).contains(&dz);
    let porch = (-1..=1).contains(&dx) && dz == -4;
    main_room || side_wing || porch
}

fn suitable_hut_site(anchor_x: i32, anchor_z: i32) -> Option<i32> {
    let (_, center_biome) = sample_column_climate(anchor_x, anchor_z, WORLD_SEED);
    if !matches!(center_biome, Biome::Plains | Biome::Forest) {
        return None;
    }

    let mut min_height = i32::MAX;
    let mut max_height = i32::MIN;

    for dz in -HUT_RADIUS..=HUT_RADIUS {
        for dx in -HUT_RADIUS..=HUT_RADIUS {
            if !in_footprint(dx, dz) {
                continue;
            }

            let (height, biome) =
                sample_column_climate(anchor_x + dx, anchor_z + dz, WORLD_SEED);
            if biome != center_biome {
                return None;
            }
            min_height = min_height.min(height);
            max_height = max_height.max(height);
        }
    }

    // Slightly more tolerance than the first hut so the larger irregular
    // footprint can use natural rolling terrain without excessive supports.
    if max_height - min_height > 2 || max_height + 6 >= CHUNK_HEIGHT as i32 {
        return None;
    }

    Some(max_height)
}

fn build_abandoned_hut(
    col: &mut ChunkColumn,
    cx: i32,
    cz: i32,
    anchor_x: i32,
    anchor_z: i32,
    floor_y: i32,
) {
    let chunk_x = cx * 16;
    let chunk_z = cz * 16;

    // Foundation and floor. Stone variants make the building look weathered.
    for dz in -HUT_RADIUS..=HUT_RADIUS {
        for dx in -HUT_RADIUS..=HUT_RADIUS {
            if !in_footprint(dx, dz) {
                continue;
            }

            let wx = anchor_x + dx;
            let wz = anchor_z + dz;
            let (ground_y, _) = sample_column_climate(wx, wz, WORLD_SEED);

            for y in (ground_y + 1)..floor_y {
                set_local(
                    col, chunk_x, chunk_z, wx, y, wz,
                    if (dx + dz).rem_euclid(3) == 0 {
                        BlockId::Cobblestone
                    } else {
                        BlockId::Dirt
                    },
                );
            }

            let edge = !in_footprint(dx - 1, dz)
                || !in_footprint(dx + 1, dz)
                || !in_footprint(dx, dz - 1)
                || !in_footprint(dx, dz + 1);
            let floor_block = if edge && (dx * 3 + dz * 5).rem_euclid(4) == 0 {
                BlockId::MossyCobblestone
            } else if edge {
                BlockId::StoneBricks
            } else if (dx + dz).rem_euclid(5) == 0 {
                BlockId::SprucePlanks
            } else {
                BlockId::OakPlanks
            };
            set_local(col, chunk_x, chunk_z, wx, floor_y, wz, floor_block);

            for y in (floor_y + 1)..=(floor_y + 5) {
                set_local(col, chunk_x, chunk_z, wx, y, wz, BlockId::Air);
            }
        }
    }

    // Build walls along the irregular footprint boundary.
    for dz in -HUT_RADIUS..=HUT_RADIUS {
        for dx in -HUT_RADIUS..=HUT_RADIUS {
            if !in_footprint(dx, dz) {
                continue;
            }

            let boundary = !in_footprint(dx - 1, dz)
                || !in_footprint(dx + 1, dz)
                || !in_footprint(dx, dz - 1)
                || !in_footprint(dx, dz + 1);
            if !boundary {
                continue;
            }

            for dy in 1..=3 {
                // Front doorway, with a little porch in front of it.
                if dx == 0 && dz == -3 && dy <= 2 {
                    continue;
                }

                let corner_post = (dx.abs() == 3 && dz == -3)
                    || (dx == 3 && dz == 2)
                    || (dx == -4 && dz == 4)
                    || (dx == -2 && dz == 4);
                let window = dy == 2
                    && ((dz == 2 && dx == 1)
                        || (dx == -4 && dz == 2)
                        || (dx == 3 && dz == 0));

                let block = if corner_post {
                    BlockId::SpruceLog
                } else if window {
                    BlockId::GlassPane
                } else if dy == 1 && (dx + dz).rem_euclid(3) == 0 {
                    BlockId::MossyCobblestone
                } else if (dx * 7 + dz * 3).rem_euclid(5) == 0 {
                    BlockId::AcaciaPlanks
                } else {
                    BlockId::SprucePlanks
                };

                set_local(
                    col,
                    chunk_x,
                    chunk_z,
                    anchor_x + dx,
                    floor_y + dy,
                    anchor_z + dz,
                    block,
                );
            }
        }
    }

    // Uneven roof: the side wing is lower, and slabs form a broken-looking
    // overhang around the main room rather than a plain flat square.
    for dz in -3..=2 {
        for dx in -3i32..=3 {
            let roof_y = floor_y + 4;
            let roof_block = if dx.abs() == 3 || dz == -3 || dz == 2 {
                BlockId::OakSlab
            } else {
                BlockId::AcaciaPlanks
            };
            set_local(
                col, chunk_x, chunk_z,
                anchor_x + dx, roof_y, anchor_z + dz, roof_block,
            );
        }
    }

    for dz in 1..=4 {
        for dx in -4..=-2 {
            set_local(
                col, chunk_x, chunk_z,
                anchor_x + dx, floor_y + 3, anchor_z + dz,
                if dx == -4 || dx == -2 || dz == 4 {
                    BlockId::OakSlab
                } else {
                    BlockId::SprucePlanks
                },
            );
        }
    }

    // A short offset ridge and a small chimney give the roof an unusual profile.
    for dx in -2..=1 {
        set_local(
            col, chunk_x, chunk_z,
            anchor_x + dx, floor_y + 5, anchor_z,
            BlockId::SpruceLog,
        );
    }
    for dy in 1..=2 {
        set_local(
            col, chunk_x, chunk_z,
            anchor_x + 2, floor_y + 3 + dy, anchor_z + 1,
            BlockId::StoneBricks,
        );
    }

    // Porch posts and an overhang.
    for dx in [-2, 2] {
        set_local(
            col, chunk_x, chunk_z,
            anchor_x + dx, floor_y + 1, anchor_z - 4,
            BlockId::OakFence,
        );
        set_local(
            col, chunk_x, chunk_z,
            anchor_x + dx, floor_y + 2, anchor_z - 4,
            BlockId::OakFence,
        );
    }
    for dx in -2..=2 {
        set_local(
            col, chunk_x, chunk_z,
            anchor_x + dx, floor_y + 3, anchor_z - 4,
            BlockId::OakSlab,
        );
    }

    // Interior details: lantern, shelves, workbench and furnace.
    set_local(
        col, chunk_x, chunk_z,
        anchor_x, floor_y + 3, anchor_z - 1,
        BlockId::Lantern,
    );
    set_local(
        col, chunk_x, chunk_z,
        anchor_x - 2, floor_y + 1, anchor_z + 1,
        BlockId::Chest,
    );
    set_local(
        col, chunk_x, chunk_z,
        anchor_x + 1, floor_y + 1, anchor_z + 1,
        BlockId::CraftingTable,
    );
    set_local(
        col, chunk_x, chunk_z,
        anchor_x + 2, floor_y + 1, anchor_z + 1,
        BlockId::Furnace,
    );
}

#[inline]
fn set_local(
    col: &mut ChunkColumn,
    chunk_x: i32,
    chunk_z: i32,
    world_x: i32,
    world_y: i32,
    world_z: i32,
    block: BlockId,
) {
    let local_x = world_x - chunk_x;
    let local_z = world_z - chunk_z;
    if !(0..16).contains(&local_x)
        || !(0..CHUNK_HEIGHT as i32).contains(&world_y)
        || !(0..16).contains(&local_z)
    {
        return;
    }

    col.set_block(
        local_x as usize,
        world_y as usize,
        local_z as usize,
        block,
    );
}

#[cfg(test)]
mod tower_tests {
    use super::*;

    #[test]
    fn towers_exist_deterministically_and_compass_finds_one() {
        let mut found = Vec::new();
        for cz in -4..4 {
            for cx in -4..4 {
                if let Some(site) = tower_site_in_cell(cx, cz) {
                    assert_eq!(Some(site), tower_site_in_cell(cx, cz));
                    found.push(site);
                }
            }
        }
        assert!(found.len() >= 8, "expected several towers in 64 cells, got {}", found.len());
        let (ax, az, _) = found[0];
        assert_eq!(nearest_tower(ax, az, 9).map(|p| p), Some((ax, az)));
    }
}
