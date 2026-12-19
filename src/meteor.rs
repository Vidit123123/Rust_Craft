//! Random meteorite strikes.
//!
//! A strike is *rolled* at two moments: once right after a world is loaded, and then every
//! `CHECK_INTERVAL_SECS` of play time (20 minutes). Each roll succeeds when `random(100) >= 50`
//! (`ROLL_SIDES` / `ROLL_WINNER`). When a roll wins, a meteor appears high above a random
//! dry spot inside the player's render distance, streaks down, and digs a crater with a loot
//! chest on its floor.
//!
//! This module is pure game logic (no GPU): `main.rs` draws the falling rock and applies
//! the impact's side effects (toasts, remeshing, writing the chest contents).
use crate::block::BlockId;
use crate::inventory::Inventory;
use crate::world::World;

/// Play time between rolls: 20 minutes.
pub const CHECK_INTERVAL_SECS: f32 = 20.0 * 60.0;
/// A roll picks `0..ROLL_SIDES` and the strike happens when it equals `ROLL_WINNER`.
pub const ROLL_SIDES: u32 = 100;
pub const ROLL_THRESHOLD: u32 = 50;

/// Blocks per second while falling (about 3.5 s from spawn to impact).
pub const FALL_SPEED: f32 = 34.0;
const SPAWN_HEIGHT: f32 = 100.0;
const SPAWN_SIDEWAYS: f32 = 60.0;
/// How long a winning roll keeps waiting for suitable loaded terrain before giving up.
const WAIT_FOR_TERRAIN_SECS: f32 = 45.0;
/// Never drop a meteor right on top of the player.
const MIN_DISTANCE: f32 = 20.0;

/// Crater radius and depth (the chest sits `CRATER_DEPTH` blocks below the hit surface).
const CRATER_RH: f32 = 7.5;
const CRATER_DEPTH: i32 = 5;

#[derive(Clone, Copy, Debug)]
pub struct Meteor {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    /// Surface block the crater is dug around.
    pub target: (i32, i32, i32),
    pub age: f32,
}

#[derive(Default, Debug)]
pub struct MeteorEvents {
    /// A meteor just appeared in the sky, heading for this surface block.
    pub spawned: Vec<(i32, i32, i32)>,
    /// A meteor just hit this surface block.
    pub impacts: Vec<(i32, i32, i32)>,
}

pub struct MeteorSystem {
    rng: u32,
    timer: f32,
    /// A roll was won and a landing site is still being searched for (seconds left to try).
    pending: Option<f32>,
    pub falling: Vec<Meteor>,
    /// Test hook: make every roll a winner.
    pub always_hit: bool,
}

impl MeteorSystem {
    pub fn new(seed: u32) -> Self {
        Self { rng: seed.max(1), timer: 0.0, pending: None, falling: Vec::new(), always_hit: false }
    }

    fn next(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// `random(100) >= 50`
    fn roll(&mut self) -> bool {
        self.always_hit || self.next() % ROLL_SIDES >= ROLL_THRESHOLD
    }

    /// Call right after a world has been loaded: resets the clock and makes the "on load" roll.
    pub fn on_world_loaded(&mut self) {
        self.timer = 0.0;
        self.falling.clear();
        self.pending = None;
        if self.roll() {
            self.pending = Some(WAIT_FOR_TERRAIN_SECS);
        }
    }

    /// Skips the dice: a meteor will be sent as soon as a landing site is available.
    pub fn force(&mut self) {
        self.pending = Some(WAIT_FOR_TERRAIN_SECS);
    }

    #[cfg(test)]
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn update(&mut self, dt: f32, world: &World, player: [f32; 3], render_dist: i32) -> MeteorEvents {
        let mut ev = MeteorEvents::default();

        self.timer += dt;
        if self.timer >= CHECK_INTERVAL_SECS {
            self.timer -= CHECK_INTERVAL_SECS;
            if self.roll() && self.pending.is_none() {
                self.pending = Some(WAIT_FOR_TERRAIN_SECS);
            }
        }

        if let Some(left) = self.pending {
            if let Some(target) = self.find_target(world, player, render_dist) {
                let m = self.spawn(target);
                self.falling.push(m);
                ev.spawned.push(target);
                self.pending = None;
            } else if left - dt <= 0.0 {
                self.pending = None;
            } else {
                self.pending = Some(left - dt);
            }
        }

        let mut i = 0;
        while i < self.falling.len() {
            let m = &mut self.falling[i];
            m.age += dt;
            for k in 0..3 {
                m.pos[k] += m.vel[k] * dt;
            }
            if m.pos[1] <= m.target.1 as f32 + 1.0 {
                ev.impacts.push(m.target);
                self.falling.swap_remove(i);
            } else {
                i += 1;
            }
        }
        ev
    }

    fn spawn(&mut self, target: (i32, i32, i32)) -> Meteor {
        let a = self.unit() * std::f32::consts::TAU;
        let end = [target.0 as f32 + 0.5, target.1 as f32 + 1.0, target.2 as f32 + 0.5];
        let start = [
            end[0] + a.cos() * SPAWN_SIDEWAYS,
            end[1] + SPAWN_HEIGHT,
            end[2] + a.sin() * SPAWN_SIDEWAYS,
        ];
        let d = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let vel = [d[0] / len * FALL_SPEED, d[1] / len * FALL_SPEED, d[2] / len * FALL_SPEED];
        Meteor { pos: start, vel, target, age: 0.0 }
    }

    /// A random dry, loaded surface spot between `MIN_DISTANCE` and the edge of the render
    /// distance, with the whole crater footprint inside loaded chunks.
    fn find_target(&mut self, world: &World, player: [f32; 3], render_dist: i32) -> Option<(i32, i32, i32)> {
        let max_d = (render_dist as f32 * 16.0 - 20.0).max(MIN_DISTANCE + 4.0);
        for _ in 0..24 {
            let a = self.unit() * std::f32::consts::TAU;
            let d = MIN_DISTANCE + self.unit() * (max_d - MIN_DISTANCE);
            let tx = (player[0] + a.cos() * d).floor() as i32;
            let tz = (player[2] + a.sin() * d).floor() as i32;
            let loaded = [(-13, -13), (13, -13), (-13, 13), (13, 13)]
                .iter()
                .all(|&(dx, dz)| world.chunks.contains_key(&((tx + dx).div_euclid(16), (tz + dz).div_euclid(16))));
            if !loaded {
                continue;
            }
            if let Some(ty) = surface_y(world, tx, tz) {
                if ty >= 10 {
                    return Some((tx, ty, tz));
                }
            }
        }
        None
    }
}

/// Top solid block of a column, looking through leaves, trunks and cacti. `None` for water,
/// ice or an empty column (so meteors never land in the sea).
pub fn surface_y(world: &World, x: i32, z: i32) -> Option<i32> {
    for y in (1..127).rev() {
        match world.get_block(x, y, z) {
            BlockId::Air
            | BlockId::OakLeaves
            | BlockId::BirchLeaves
            | BlockId::SpruceLeaves
            | BlockId::AcaciaLeaves
            | BlockId::OakLog
            | BlockId::BirchLog
            | BlockId::SpruceLog
            | BlockId::AcaciaLog
            | BlockId::Cactus => continue,
            BlockId::Water | BlockId::Ice => return None,
            _ => return Some(y),
        }
    }
    None
}

fn hash3(x: i32, y: i32, z: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B9)
        ^ (y as u32).wrapping_mul(0x85EB_CA6B)
        ^ (z as u32).wrapping_mul(0xC2B2_AE35)
        ^ salt.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^ (h >> 16)
}

pub struct Crash {
    /// Where the loot chest was placed.
    pub chest: (i32, i32, i32),
}

/// Digs the crater around `target` (the surface block that was hit), scorches the walls,
/// scatters debris and places the loot chest on the floor. Returns `None` if the chunk at the
/// target isn't loaded.
pub fn crash(world: &mut World, target: (i32, i32, i32)) -> Option<Crash> {
    // ~400 edits: relight each touched column once at the end instead of once per block
    // (that per-block relight was the multi-second freeze on impact).
    world.begin_batch();
    let r = crash_inner(world, target);
    world.end_batch();
    r
}

fn crash_inner(world: &mut World, target: (i32, i32, i32)) -> Option<Crash> {
    let (cx, cy, cz) = target;
    if !world.chunks.contains_key(&(cx.div_euclid(16), cz.div_euclid(16))) {
        return None;
    }
    let reach = CRATER_RH.ceil() as i32 + 1;
    let (y_lo, y_hi) = ((cy - CRATER_DEPTH - 2).max(2), (cy + 10).min(126));

    // Pass 1: carve the bowl (and clear everything above it: trees, hills).
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            for y in y_lo..=y_hi {
                if carved(dx, y - cy, dz) && world.get_block(cx + dx, y, cz + dz) != BlockId::Bedrock {
                    world.set_block(cx + dx, y, cz + dz, BlockId::Air);
                }
            }
        }
    }

    // Pass 2: scorch every solid block that touches the hole.
    let n6 = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
    for dx in -reach - 1..=reach + 1 {
        for dz in -reach - 1..=reach + 1 {
            for y in y_lo - 1..=(cy + 1).min(126) {
                if carved(dx, y - cy, dz) {
                    continue;
                }
                let touches = n6.iter().any(|&(a, b, c)| carved(dx + a, y + b - cy, dz + c));
                if !touches {
                    continue;
                }
                let (x, z) = (cx + dx, cz + dz);
                if matches!(world.get_block(x, y, z), BlockId::Air | BlockId::Water | BlockId::Bedrock) {
                    continue;
                }
                let blk = match hash3(x, y, z, 0x3E7E) % 100 {
                    0..=52 => BlockId::Basalt,
                    53..=66 => BlockId::Deepslate,
                    67..=78 => BlockId::Obsidian,
                    79..=89 => BlockId::IronOre,
                    90..=93 => BlockId::GoldOre,
                    94..=95 => BlockId::SilverOre,
                    _ => BlockId::Gravel,
                };
                world.set_block(x, y, z, blk);
            }
        }
    }

    // Pass 3: ejecta scattered just outside the rim.
    for dx in -reach - 3..=reach + 3 {
        for dz in -reach - 3..=reach + 3 {
            let r = ((dx * dx + dz * dz) as f32).sqrt();
            if !(CRATER_RH + 1.0..=CRATER_RH + 3.5).contains(&r) {
                continue;
            }
            let (x, z) = (cx + dx, cz + dz);
            let h = hash3(x, 0, z, 0xE1EC) % 100;
            if h >= 20 {
                continue;
            }
            if let Some(sy) = surface_y(world, x, z) {
                if (sy - cy).abs() <= 3 {
                    world.set_block(x, sy, z, if h < 12 { BlockId::Basalt } else { BlockId::Gravel });
                    if h < 3 && world.get_block(x, sy + 1, z) == BlockId::Air {
                        world.set_block(x, sy + 1, z, BlockId::Basalt);
                    }
                }
            }
        }
    }

    // Floor: the loot chest on a fused obsidian pad, lit by embers.
    let chest_y = cy - CRATER_DEPTH;
    for dx in -1..=1 {
        for dz in -1..=1 {
            world.set_block(cx + dx, chest_y - 1, cz + dz, BlockId::Obsidian);
            for y in chest_y..=chest_y + 2 {
                world.set_block(cx + dx, y, cz + dz, BlockId::Air);
            }
        }
    }
    world.set_block(cx + 1, chest_y, cz + 1, BlockId::Glowstone);
    world.set_block(cx - 1, chest_y, cz - 1, BlockId::Glowstone);
    world.set_block(cx - 1, chest_y, cz + 1, BlockId::Glowstone);
    world.set_block(cx, chest_y, cz, BlockId::Chest);

    Some(Crash { chest: (cx, chest_y, cz) })
}

/// Is the cell at offset (dx, dy, dz) from the hit surface block inside the crater?
/// The floor rises from `-CRATER_DEPTH` at the middle to ground level at the rim with a slope
/// below one block per block, so a player can always walk (jump) back out.
fn carved(dx: i32, dy: i32, dz: i32) -> bool {
    let r = ((dx * dx + dz * dz) as f32).sqrt();
    if r > CRATER_RH || dy > 10 {
        return false;
    }
    let floor = -(CRATER_DEPTH as f32) * (1.0 - (r / CRATER_RH).powf(1.4));
    dy as f32 >= floor.ceil()
}

/// Contents of a meteorite chest. Deterministic per position.
pub fn meteor_loot(x: i32, y: i32, z: i32) -> Vec<(BlockId, u16)> {
    use BlockId as B;
    let r = |slot: u32| hash3(x, y, z, 0x4C00 + slot);
    let span = |h: u32, lo: u16, hi: u16| lo + (h % (hi - lo + 1) as u32) as u16;

    let mut loot = vec![
        (B::IronIngot, span(r(1), 6, 12)),
        (B::GoldIngot, span(r(2), 3, 7)),
        (B::Diamond, span(r(3), 2, 5)),
        (B::Glowstone, span(r(4), 4, 9)),
        (if r(5) % 2 == 0 { B::TinIngot } else { B::SilverIngot }, span(r(6), 3, 8)),
    ];
    // One "rare mineral" slot.
    loot.push(match r(7) % 5 {
        0 => (B::Obsidian, span(r(8), 4, 8)),
        1 => (B::RedstoneBlock, span(r(8), 1, 2)),
        2 => (B::LapisBlock, span(r(8), 1, 3)),
        3 => (B::EmeraldBlock, 1),
        _ => (B::CopperBlock, span(r(8), 1, 3)),
    });
    // One piece of gear, occasionally diamond.
    let gear_roll = r(9) % 100;
    let pick = (r(10) >> 4) as usize;
    loot.push(if gear_roll < 12 {
        ([B::DiamondHelmet, B::DiamondChestplate, B::DiamondLeggings, B::DiamondBoots, B::DiamondSword, B::DiamondPickaxe][pick % 6], 1)
    } else {
        ([B::IronHelmet, B::IronChestplate, B::IronLeggings, B::IronBoots, B::IronSword, B::IronPickaxe][pick % 6], 1)
    });
    loot
}

/// Builds the chest inventory for a crash (the game saves it as the chest's file).
pub fn meteor_chest_inventory(x: i32, y: i32, z: i32) -> Inventory {
    let mut inv = Inventory::default();
    for (item, n) in meteor_loot(x, y, z) {
        inv.add(item, n);
    }
    inv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::ChunkColumn;

    fn flat_world() -> World {
        world_with_top(BlockId::Grass)
    }

    fn world_with_top(top: BlockId) -> World {
        let mut w = World::new(std::env::temp_dir().join("rc_meteor_test"));
        w.chunks.clear();
        for cz in -4..=4 {
            for cx in -4..=4 {
                let mut col = ChunkColumn::empty(cx, cz);
                for z in 0..16 {
                    for x in 0..16 {
                        for y in 0..=40 {
                            let b = if y == 0 {
                                BlockId::Bedrock
                            } else if y == 40 {
                                top
                            } else if y > 36 {
                                BlockId::Dirt
                            } else {
                                BlockId::Stone
                            };
                            col.set_block(x, y, z, b);
                        }
                    }
                }
                col.recompute_lighting();
                w.chunks.insert((cx, cz), col);
            }
        }
        w
    }

    #[test]
    fn roll_is_about_fifty_percent() {
        let mut s = MeteorSystem::new(12345);
        let n = 200_000;
        let hits = (0..n).filter(|_| s.roll()).count();
        let p = hits as f32 / n as f32;
        assert!((0.48..0.52).contains(&p), "hit rate {p}");
    }

    #[test]
    fn nothing_falls_before_a_roll_wins() {
        let w = flat_world();
        let mut s = MeteorSystem::new(1);
        // Seed 1 does not win the load roll or the first few interval rolls we simulate.
        s.pending = None;
        let ev = s.update(1.0, &w, [8.0, 41.0, 8.0], 6);
        assert!(ev.spawned.is_empty() && s.falling.is_empty());
    }

    #[test]
    fn winning_the_load_roll_sends_a_meteor_inside_render_distance() {
        let w = flat_world();
        for rd in [3, 6, 10] {
            let mut s = MeteorSystem::new(99);
            s.always_hit = true;
            s.on_world_loaded();
            assert!(s.is_pending());
            let p = [8.0, 41.0, 8.0];
            let ev = s.update(0.05, &w, p, rd);
            assert_eq!(ev.spawned.len(), 1, "rd {rd}");
            let (tx, ty, tz) = ev.spawned[0];
            let d = (((tx as f32 - p[0]).powi(2)) + ((tz as f32 - p[2]).powi(2))).sqrt();
            assert!(d >= MIN_DISTANCE - 1.0 && d <= rd as f32 * 16.0, "distance {d} rd {rd}");
            assert_eq!(ty, 40);
            assert!(!s.is_pending());
        }
    }

    #[test]
    fn meteor_falls_for_a_few_seconds_then_hits_its_target() {
        let w = flat_world();
        let mut s = MeteorSystem::new(7);
        s.always_hit = true;
        s.on_world_loaded();
        let p = [8.0, 41.0, 8.0];
        let mut t = 0.0;
        let mut hit = None;
        let mut start = None;
        while t < 10.0 && hit.is_none() {
            let ev = s.update(0.05, &w, p, 6);
            if let Some(&sp) = ev.spawned.first() {
                start = Some((sp, t));
            }
            if let Some(&i) = ev.impacts.first() {
                hit = Some((i, t));
            }
            // while in flight it must come downwards towards the target
            if let Some(m) = s.falling.first() {
                assert!(m.vel[1] < 0.0);
            }
            t += 0.05;
        }
        let ((target, t0), (impact, t1)) = (start.unwrap(), hit.expect("meteor never landed"));
        assert_eq!(target, impact);
        assert!((2.5..4.5).contains(&(t1 - t0)), "fall time {}", t1 - t0);
        assert!(s.falling.is_empty());
    }

    #[test]
    fn interval_roll_fires_every_twenty_minutes() {
        let w = flat_world();
        let mut s = MeteorSystem::new(3);
        s.always_hit = true;
        let p = [8.0, 41.0, 8.0];
        let mut spawned_at = Vec::new();
        let mut t = 0.0;
        while t < 2.0 * CHECK_INTERVAL_SECS + 30.0 {
            let ev = s.update(0.5, &w, p, 6);
            if !ev.spawned.is_empty() {
                spawned_at.push(t);
            }
            t += 0.5;
        }
        assert_eq!(spawned_at.len(), 2, "{spawned_at:?}");
        assert!((spawned_at[0] - CHECK_INTERVAL_SECS).abs() < 1.0);
        assert!((spawned_at[1] - 2.0 * CHECK_INTERVAL_SECS).abs() < 1.0);
    }

    #[test]
    fn never_lands_in_water_or_unloaded_terrain() {
        // Ocean world: every column is water on top, so the strike keeps waiting and gives up.
        let w = world_with_top(BlockId::Water);
        let mut s = MeteorSystem::new(5);
        s.force();
        for _ in 0..1200 {
            let ev = s.update(0.05, &w, [8.0, 41.0, 8.0], 6);
            assert!(ev.spawned.is_empty());
        }
        assert!(!s.is_pending(), "should give up after the wait");
        // Empty world: nothing loaded, nothing happens, no panic.
        let mut empty = flat_world();
        empty.chunks.clear();
        let mut s = MeteorSystem::new(5);
        s.force();
        assert!(s.update(0.05, &empty, [8.0, 41.0, 8.0], 6).spawned.is_empty());
    }

    #[test]
    fn crater_has_a_chest_on_solid_ground_and_is_walkable() {
        let mut w = flat_world();
        let t = (4, 40, 4);
        let c = crash(&mut w, t).expect("loaded");
        assert_eq!(c.chest, (4, 35, 4));
        assert_eq!(w.get_block(4, 35, 4), BlockId::Chest);
        assert_eq!(w.get_block(4, 34, 4), BlockId::Obsidian);
        assert_eq!(w.get_block(5, 34, 4), BlockId::Obsidian);
        assert!(!w.get_block(4, 36, 4).is_solid() && !w.get_block(4, 37, 4).is_solid());
        // bedrock untouched, far terrain untouched
        assert_eq!(w.get_block(4, 0, 4), BlockId::Bedrock);
        assert_eq!(w.get_block(40, 40, 40), BlockId::Grass);
        // the bowl is really empty at the middle of the old surface and rim stays terrain
        assert!(!w.get_block(4, 40, 4).is_solid());
        assert!(w.get_block(4 + 9, 40, 4).is_solid());
        assert!(w.get_block(4 + 7, 39, 4).is_solid(), "rim wall must be solid");
        // scorched blocks line the bowl
        let mut scorched = 0;
        for dx in -10..=10 {
            for dz in -10..=10 {
                for y in 30..=41 {
                    if matches!(w.get_block(4 + dx, y, 4 + dz), BlockId::Basalt | BlockId::Obsidian | BlockId::Deepslate | BlockId::IronOre) {
                        scorched += 1;
                    }
                }
            }
        }
        assert!(scorched > 100, "only {scorched} scorched blocks");

        // A jumping player (1 block up per step) can walk from outside the rim to the chest.
        use std::collections::{HashSet, VecDeque};
        let stand_ok = |w: &World, x: i32, y: i32, z: i32| {
            w.get_block(x, y - 1, z).is_solid() && !w.get_block(x, y, z).is_solid() && !w.get_block(x, y + 1, z).is_solid()
        };
        let from = (4 + 13, 41, 4);
        let goal = (4, 35, 5);
        assert!(stand_ok(&w, from.0, from.1, from.2));
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(from);
        seen.insert(from);
        let mut reached = false;
        while let Some((x, y, z)) = q.pop_front() {
            if (x, y, z) == goal {
                reached = true;
                break;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for dy in [-2, -1, 0, 1] {
                    let n = (x + dx, y + dy, z + dz);
                    if !seen.contains(&n) && (n.0 - 4).abs() < 22 && (n.2 - 4).abs() < 22 && stand_ok(&w, n.0, n.1, n.2)
                        && (dy <= 0 || !w.get_block(x, y + 2, z).is_solid())
                    {
                        seen.insert(n);
                        q.push_back(n);
                    }
                }
            }
        }
        assert!(reached, "cannot walk from the rim down to the chest");
    }

    #[test]
    fn crash_clears_trees_and_skips_unloaded_chunks() {
        let mut w = flat_world();
        for y in 41..=46 {
            w.set_block(5, y, 4, if y < 45 { BlockId::OakLog } else { BlockId::OakLeaves });
        }
        crash(&mut w, (4, 40, 4));
        assert_eq!(w.get_block(5, 43, 4), BlockId::Air);
        assert!(crash(&mut w, (4000, 40, 4000)).is_none());
    }

    #[test]
    fn loot_is_rich_deterministic_and_fits_a_chest() {
        let a = meteor_loot(10, 35, -7);
        assert_eq!(a, meteor_loot(10, 35, -7));
        assert_ne!(a, meteor_loot(11, 35, -7));
        assert!(a.len() >= 6);
        assert!(a.iter().any(|&(b, n)| b == BlockId::Diamond && n >= 2));
        let inv = meteor_chest_inventory(10, 35, -7);
        for &(b, n) in &a {
            assert!(inv.count(b) >= n as u32, "{b:?} missing");
        }
        // every roll across many positions stays inside stack limits and non-empty
        for i in 0..500 {
            for (b, n) in meteor_loot(i * 13, 30, i * 7) {
                assert!(n >= 1 && n <= 64 && b != BlockId::Air);
            }
        }
    }

    #[test]
    fn batched_crash_matches_per_block_lighting_and_is_fast() {
        // Reference: same crater with the old per-edit relight (batch disabled).
        let target = (3, 40, 5);
        let mut a = flat_world();
        let t0 = std::time::Instant::now();
        let ca = crash(&mut a, target).unwrap();
        let fast = t0.elapsed();

        let mut b = flat_world();
        let t1 = std::time::Instant::now();
        b.begin_batch();
        b.end_batch(); // no-op pair
        // emulate old behaviour: run inner edits with relight on every set_block
        let cb = super::crash_inner(&mut b, target).unwrap();
        let slow = t1.elapsed();
        assert_eq!(ca.chest, cb.chest);
        for dz in -10..=10 {
            for dx in -10..=10 {
                for y in 25..=60 {
                    let (x, z) = (target.0 + dx, target.2 + dz);
                    assert_eq!(a.get_block(x, y, z), b.get_block(x, y, z));
                    let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
                    let (lx, lz) = (x.rem_euclid(16) as usize, z.rem_euclid(16) as usize);
                    assert_eq!(
                        a.chunks[&(cx, cz)].get_light(lx, y as usize, lz),
                        b.chunks[&(cx, cz)].get_light(lx, y as usize, lz),
                        "light differs at {x},{y},{z}"
                    );
                }
            }
        }
        for col in a.chunks.values() {
            assert!(col.dirty_mask == 0xFF || !col.modified);
        }
        eprintln!("batched {fast:?} vs per-block {slow:?}");
        assert!(fast < slow, "batched {fast:?} not faster than {slow:?}");
    }
}
