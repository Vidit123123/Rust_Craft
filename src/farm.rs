//! Crop growth. Instead of tracking every plant, one loaded chunk is visited every tick
//! (oldest visit first) and each crop in it gets a growth roll scaled by the time since the
//! last visit. This costs almost nothing, needs no save data and survives chunk reloads.

use std::collections::HashMap;

use glam::Vec3;

use crate::block::BlockId;
use crate::noise::SEA_LEVEL;
use crate::storage::CHUNK_HEIGHT;
use crate::world::World;

/// Average seconds for a crop to advance one growth stage next to water.
pub const STAGE_SECONDS: f32 = 90.0;
/// Growth speed multiplier when no water is within reach.
pub const DRY_FACTOR: f32 = 0.4;
const VISIT_INTERVAL: f32 = 0.1;
const VISIT_RADIUS: i32 = 6;

pub struct Farm {
    clock: f32,
    accum: f32,
    last_visit: HashMap<(i32, i32), f32>,
    rng: u32,
}

impl Default for Farm {
    fn default() -> Self {
        Self { clock: 0.0, accum: 0.0, last_visit: HashMap::new(), rng: 0x2545_F491 }
    }
}

/// Is there water within 4 blocks horizontally of the farmland at (x, y, z)?
pub fn is_hydrated(world: &World, x: i32, y: i32, z: i32) -> bool {
    for dz in -4..=4 {
        for dx in -4..=4 {
            for dy in 0..=1 {
                if world.get_block(x + dx, y + dy, z + dz) == BlockId::Water {
                    return true;
                }
            }
        }
    }
    false
}

impl Farm {
    fn rand01(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn rand_u32(&mut self) -> u32 {
        self.rand01();
        self.rng
    }

    /// Chance that one crop advances a stage after `elapsed` seconds.
    pub fn growth_chance(elapsed: f32, hydrated: bool) -> f32 {
        let rate = if hydrated { 1.0 } else { DRY_FACTOR };
        1.0 - (-(elapsed * rate) / STAGE_SECONDS).exp()
    }

    /// Call every frame. Returns the number of crops that grew.
    pub fn tick(&mut self, dt: f32, world: &mut World, player: Vec3) -> usize {
        self.clock += dt;
        self.accum += dt;
        if self.accum < VISIT_INTERVAL {
            return 0;
        }
        self.accum = 0.0;

        let pcx = (player.x.floor() as i32).div_euclid(16);
        let pcz = (player.z.floor() as i32).div_euclid(16);
        // Oldest-visited loaded chunk near the player.
        let mut pick: Option<((i32, i32), f32)> = None;
        for dz in -VISIT_RADIUS..=VISIT_RADIUS {
            for dx in -VISIT_RADIUS..=VISIT_RADIUS {
                let key = (pcx + dx, pcz + dz);
                if !world.chunks.contains_key(&key) {
                    continue;
                }
                let last = self.last_visit.get(&key).copied().unwrap_or(self.clock - 5.0);
                if pick.map_or(true, |(_, best)| last < best) {
                    pick = Some((key, last));
                }
            }
        }
        let Some((key, last)) = pick else { return 0 };
        let elapsed = (self.clock - last).clamp(0.0, 60.0);
        self.last_visit.insert(key, self.clock);
        if self.last_visit.len() > 600 {
            let clock = self.clock;
            self.last_visit.retain(|_, t| clock - *t < 30.0);
        }

        // Collect crops first (immutable borrow), then apply changes.
        let mut crops: Vec<(i32, i32, i32, BlockId)> = Vec::new();
        if let Some(col) = world.chunks.get(&key) {
            let y0 = (SEA_LEVEL - 4).max(0) as usize;
            for y in y0..(CHUNK_HEIGHT - 1) {
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        let b = col.get_block(lx, y, lz);
                        if b.is_crop() {
                            crops.push((key.0 * 16 + lx as i32, y as i32, key.1 * 16 + lz as i32, b));
                        }
                    }
                }
            }
        }

        let mut grown = 0;
        for (x, y, z, b) in crops {
            // A crop needs farmland beneath it; otherwise it withers away.
            if world.get_block(x, y - 1, z) != BlockId::Farmland {
                world.set_block_same_light(x, y, z, BlockId::Air);
                continue;
            }
            let Some(next) = b.crop_next() else { continue };
            // Cheap roll first; the water scan only happens for the few that pass it.
            let r = self.rand01();
            if r >= Self::growth_chance(elapsed, true) {
                continue;
            }
            if !is_hydrated(world, x, y - 1, z) && self.rand01() >= DRY_FACTOR {
                continue;
            }
            if world.set_block_same_light(x, y, z, next) {
                grown += 1;
            }
        }
        grown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_crops_grow_slower_and_chance_is_sane() {
        let wet = Farm::growth_chance(10.0, true);
        let dry = Farm::growth_chance(10.0, false);
        assert!(wet > dry && dry > 0.0 && wet < 1.0);
        assert!(Farm::growth_chance(0.0, true) == 0.0);
    }

    #[test]
    fn crop_stage_helpers() {
        assert_eq!(BlockId::WheatCrop0.crop_next(), Some(BlockId::WheatCrop1));
        assert_eq!(BlockId::WheatCrop3.crop_next(), None);
        assert_eq!(BlockId::CarrotCrop2.crop_next(), Some(BlockId::CarrotCrop3));
        assert!(BlockId::PotatoCrop3.crop_is_ripe());
        assert!(!BlockId::PotatoCrop0.crop_is_ripe());
        assert_eq!(BlockId::Carrot.planted_crop(), Some(BlockId::CarrotCrop0));
        assert!(BlockId::WheatCrop3.harvest(1).iter().any(|&(b, _)| b == BlockId::Wheat));
        assert_eq!(BlockId::WheatCrop0.harvest(1), vec![(BlockId::WheatSeeds, 1)]);
        assert!(!BlockId::WheatCrop2.is_solid() && !BlockId::Ladder.is_solid());
    }
}
