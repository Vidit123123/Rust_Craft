//! Deterministic structure generation for newly generated terrain columns.
//!
//! Hut candidates are selected from a 2x2-chunk grid. This creates deliberate
//! spacing instead of rolling a chance at every world block. Each grid cell
//! uses only coordinate hashes, so structures do not depend on chunk load order.

use crate::block::BlockId;
use crate::noise::{hash2i, sample_column_climate, Biome, WORLD_SEED};
use crate::storage::CHUNK_HEIGHT;
use crate::world::ChunkColumn;

const HUT_RADIUS: i32 = 4;
const HUT_CELL_SIZE: i32 = 64; // 4x4 chunks (16 chunks) per candidate cell.
const STRUCTURE_SEED: u32 = WORLD_SEED ^ 0x5A71_2C39;
const HUT_CELL_ROLL: u32 = 2; // Half of 16-chunk cells may contain a hut.
const SITE_ATTEMPTS: u32 = 8;

/// Adds deterministic abandoned huts to a newly generated chunk column.
///
/// Candidate cells are 64x64 blocks (sixteen chunks). Half of the cells
/// are eligible, and several deterministic sites are tested inside each cell.
/// In suitable Plains/Forest terrain this targets roughly one hut per 16-32
/// chunks, while preserving generous space between buildings.
pub fn generate_in_column(col: &mut ChunkColumn, cx: i32, cz: i32) {
    let base_x = cx * 16;
    let base_z = cz * 16;

    let min_cell_x = (base_x - HUT_RADIUS).div_euclid(HUT_CELL_SIZE);
    let max_cell_x = (base_x + 15 + HUT_RADIUS).div_euclid(HUT_CELL_SIZE);
    let min_cell_z = (base_z - HUT_RADIUS).div_euclid(HUT_CELL_SIZE);
    let max_cell_z = (base_z + 15 + HUT_RADIUS).div_euclid(HUT_CELL_SIZE);

    for cell_z in min_cell_z..=max_cell_z {
        for cell_x in min_cell_x..=max_cell_x {
            let cell_hash = hash2i(cell_x, cell_z, STRUCTURE_SEED);
            if cell_hash % HUT_CELL_ROLL == 0 {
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
                let anchor_x = cell_x * HUT_CELL_SIZE + 16 + (h & 31) as i32;
                let anchor_z = cell_z * HUT_CELL_SIZE + 16 + ((h >> 8) & 31) as i32;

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
