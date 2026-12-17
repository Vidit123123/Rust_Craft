//! Deterministic natural structure generation.
//!
//! Structures are generated as part of new terrain columns. Every column checks
//! nearby anchors, so a hut crossing a chunk border is generated consistently
//! on both sides of that border.

use crate::block::BlockId;
use crate::noise::{Biome, WORLD_SEED, hash2i, sample_column_climate};
use crate::storage::CHUNK_HEIGHT;
use crate::world::ChunkColumn;

const HUT_RADIUS: i32 = 3;
const STRUCTURE_SEED: u32 = WORLD_SEED ^ 0x5A71_2C39;
const HUT_CHANCE_DENOMINATOR: u32 = 1100;

/// Adds deterministic abandoned huts to a newly generated chunk column.
///
/// The function only writes to the supplied column. It samples world terrain
/// using absolute coordinates, which keeps structures consistent across
/// chunk boundaries and independent of generation order.
pub fn generate_in_column(col: &mut ChunkColumn, cx: i32, cz: i32) {
    let base_x = cx * 16;
    let base_z = cz * 16;

    // A hut is 7x7, so inspect anchors just outside this chunk too.
    for anchor_z in (base_z - HUT_RADIUS)..=(base_z + 15 + HUT_RADIUS) {
        for anchor_x in (base_x - HUT_RADIUS)..=(base_x + 15 + HUT_RADIUS) {
            // Keep the immediate spawn region clear for a predictable start.
            if anchor_x.abs() < 48 && anchor_z.abs() < 48 {
                continue;
            }

            let hash = hash2i(anchor_x, anchor_z, STRUCTURE_SEED);
            if hash % HUT_CHANCE_DENOMINATOR != 0 {
                continue;
            }

            if let Some(floor_y) = suitable_hut_site(anchor_x, anchor_z) {
                build_abandoned_hut(col, cx, cz, anchor_x, anchor_z, floor_y);
            }
        }
    }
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
            let (height, biome) =
                sample_column_climate(anchor_x + dx, anchor_z + dz, WORLD_SEED);
            if biome != center_biome {
                return None;
            }
            min_height = min_height.min(height);
            max_height = max_height.max(height);
        }
    }

    // Avoid steep slopes and keep enough vertical room for the roof.
    if max_height - min_height > 1 || max_height + 5 >= CHUNK_HEIGHT as i32 {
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

    // Flatten the small footprint with dirt supports, then clear the interior.
    for dz in -HUT_RADIUS..=HUT_RADIUS {
        for dx in -HUT_RADIUS..=HUT_RADIUS {
            let world_x = anchor_x + dx;
            let world_z = anchor_z + dz;
            let local_x = world_x - chunk_x;
            let local_z = world_z - chunk_z;
            if !(0..16).contains(&local_x) || !(0..16).contains(&local_z) {
                continue;
            }

            let (ground_y, _) = sample_column_climate(world_x, world_z, WORLD_SEED);
            for y in (ground_y + 1)..floor_y {
                col.set_block(local_x as usize, y as usize, local_z as usize, BlockId::Dirt);
            }

            col.set_block(
                local_x as usize,
                floor_y as usize,
                local_z as usize,
                BlockId::OakPlanks,
            );

            for y in (floor_y + 1)..=(floor_y + 4) {
                col.set_block(local_x as usize, y as usize, local_z as usize, BlockId::Air);
            }
        }
    }

    // Four log corners and simple plank walls, with an open doorway and windows.
    for dy in 1..=3 {
        for dz in -HUT_RADIUS..=HUT_RADIUS {
            for dx in -HUT_RADIUS..=HUT_RADIUS {
                let perimeter = dx.abs() == HUT_RADIUS || dz.abs() == HUT_RADIUS;
                if !perimeter {
                    continue;
                }

                // Front wall faces negative Z. Leave a two-block-high doorway.
                if dz == -HUT_RADIUS && dx == 0 && dy <= 2 {
                    continue;
                }

                let corner = dx.abs() == HUT_RADIUS && dz.abs() == HUT_RADIUS;
                let window = dy == 2
                    && ((dz == -HUT_RADIUS || dz == HUT_RADIUS) && dx.abs() == 2
                        || dx.abs() == HUT_RADIUS && dz == 0);
                let block = if corner {
                    BlockId::OakLog
                } else if window {
                    BlockId::Glass
                } else {
                    BlockId::OakPlanks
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

    // Flat wooden roof with a small raised ridge.
    for dz in -HUT_RADIUS..=HUT_RADIUS {
        for dx in -HUT_RADIUS..=HUT_RADIUS {
            set_local(
                col,
                chunk_x,
                chunk_z,
                anchor_x + dx,
                floor_y + 4,
                anchor_z + dz,
                BlockId::OakPlanks,
            );
        }
    }
    for dx in -2..=2 {
        set_local(
            col,
            chunk_x,
            chunk_z,
            anchor_x + dx,
            floor_y + 5,
            anchor_z,
            BlockId::OakLog,
        );
    }

    // Furnishings are placed only by the chunk containing each block.
    set_local(
        col,
        chunk_x,
        chunk_z,
        anchor_x - 1,
        floor_y + 1,
        anchor_z,
        BlockId::CraftingTable,
    );
    set_local(
        col,
        chunk_x,
        chunk_z,
        anchor_x + 1,
        floor_y + 1,
        anchor_z,
        BlockId::Furnace,
    );
    set_local(
        col,
        chunk_x,
        chunk_z,
        anchor_x,
        floor_y + 1,
        anchor_z + 2,
        BlockId::Torch,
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
    if !(0..16).contains(&(world_x - chunk_x))
        || !(0..CHUNK_HEIGHT as i32).contains(&world_y)
        || !(0..16).contains(&(world_z - chunk_z))
    {
        return;
    }

    col.set_block(
        (world_x - chunk_x) as usize,
        world_y as usize,
        (world_z - chunk_z) as usize,
        block,
    );
}
