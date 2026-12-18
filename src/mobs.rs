//! 20 Overworld Mobs (passive, neutral, hostile) with 64x64 PNG skins, projectiles,
//! Creeper explosions, Slime splitting, and biome-aware spawning.
use std::f32::consts::TAU;
use std::path::Path;

use miniquad::{FilterMode, MipmapFilterMode, RenderingBackend, TextureFormat, TextureId, TextureParams, TextureWrap};

use crate::block::BlockId;
use crate::noise::{Biome, SEA_LEVEL, WORLD_SEED, sample_column_climate};
use crate::png::read_rgba_png;
#[cfg(test)]
use crate::png::write_rgba_png;
use crate::world::World;

pub const MAX_PASSIVE: usize = 12;
pub const MAX_HOSTILE: usize = 12;
const DESPAWN_DIST: f32 = 72.0;

pub const MOB_SKIN_SIZE: usize = 64;
const SOURCE_MOB_SKIN_SIZE: usize = 32;
pub const MOB_ATLAS_COLS: usize = 5;
pub const MOB_ATLAS_ROWS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum MobKind {
    Pig = 0,
    Cow = 1,
    Sheep = 2,
    Chicken = 3,
    Rabbit = 4,
    Fox = 5,
    Turtle = 6,
    Horse = 7,
    Wolf = 8,
    IronGolem = 9,
    Bee = 10,
    Goat = 11,
    Zombie = 12,
    Skeleton = 13,
    Creeper = 14,
    Spider = 15,
    Slime = 16,
    Husk = 17,
    Stray = 18,
    Drowned = 19,
}

pub const ALL_MOBS: [MobKind; 20] = [
    MobKind::Pig,
    MobKind::Cow,
    MobKind::Sheep,
    MobKind::Chicken,
    MobKind::Rabbit,
    MobKind::Fox,
    MobKind::Turtle,
    MobKind::Horse,
    MobKind::Wolf,
    MobKind::IronGolem,
    MobKind::Bee,
    MobKind::Goat,
    MobKind::Zombie,
    MobKind::Skeleton,
    MobKind::Creeper,
    MobKind::Spider,
    MobKind::Slime,
    MobKind::Husk,
    MobKind::Stray,
    MobKind::Drowned,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disposition {
    Passive,
    Neutral,
    Hostile,
}

impl MobKind {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Pig => "pig",
            Self::Cow => "cow",
            Self::Sheep => "sheep",
            Self::Chicken => "chicken",
            Self::Rabbit => "rabbit",
            Self::Fox => "fox",
            Self::Turtle => "turtle",
            Self::Horse => "horse",
            Self::Wolf => "wolf",
            Self::IronGolem => "iron_golem",
            Self::Bee => "bee",
            Self::Goat => "goat",
            Self::Zombie => "zombie",
            Self::Skeleton => "skeleton",
            Self::Creeper => "creeper",
            Self::Spider => "spider",
            Self::Slime => "slime",
            Self::Husk => "husk",
            Self::Stray => "stray",
            Self::Drowned => "drowned",
        }    }

    pub fn disposition(self) -> Disposition {
        match self {
            Self::Pig
            | Self::Cow
            | Self::Sheep
            | Self::Chicken
            | Self::Rabbit
            | Self::Fox
            | Self::Turtle
            | Self::Horse => Disposition::Passive,
            Self::Wolf | Self::IronGolem | Self::Bee | Self::Goat => Disposition::Neutral,
            Self::Zombie
            | Self::Skeleton
            | Self::Creeper
            | Self::Spider
            | Self::Slime
            | Self::Husk
            | Self::Stray
            | Self::Drowned => Disposition::Hostile,
        }
    }

    pub fn is_hostile(self) -> bool {
        self.disposition() == Disposition::Hostile
    }

    pub fn half_width(self) -> f32 {
        match self {
            Self::Chicken | Self::Rabbit | Self::Bee => 0.25,
            Self::Fox | Self::Turtle | Self::Wolf => 0.35,
            Self::Pig | Self::Sheep | Self::Goat => 0.4,
            Self::Cow | Self::Horse => 0.45,
            Self::Spider => 0.55,
            Self::Slime => 0.45,
            Self::IronGolem => 0.55,
            Self::Zombie | Self::Skeleton | Self::Creeper | Self::Husk | Self::Stray | Self::Drowned => 0.3,
        }
    }

    pub fn height(self) -> f32 {
        match self {
            Self::Bee | Self::Rabbit | Self::Turtle => 0.55,
            Self::Chicken => 0.7,
            Self::Fox | Self::Wolf => 0.85,
            Self::Pig | Self::Sheep | Self::Goat | Self::Spider => 0.9,
            Self::Slime => 0.95,
            Self::Cow => 1.3,
            Self::Horse => 1.6,
            Self::Creeper => 1.7,
            Self::Zombie | Self::Skeleton | Self::Husk | Self::Stray | Self::Drowned => 1.9,
            Self::IronGolem => 2.5,
        }
    }

    pub fn max_hp(self) -> f32 {
        match self {
            Self::Rabbit | Self::Chicken => 4.0,
            Self::Bee => 5.0,
            Self::Pig | Self::Sheep | Self::Fox => 6.0,
            Self::Cow | Self::Turtle | Self::Goat | Self::Wolf => 8.0,
            Self::Slime => 10.0,
            Self::Spider | Self::Skeleton | Self::Stray => 12.0,
            Self::Creeper | Self::Zombie | Self::Husk | Self::Drowned => 14.0,
            Self::Horse => 16.0,
            Self::IronGolem => 40.0,
        }
    }

    pub fn burns_in_sun(self) -> bool {
        matches!(self, Self::Zombie | Self::Skeleton)
    }

    pub fn is_flyer(self) -> bool {
        self == Self::Bee
    }

    pub fn is_ranged(self) -> bool {
        matches!(self, Self::Skeleton | Self::Stray)
    }

    pub fn melee_damage(self) -> f32 {
        match self {
            Self::Bee => 1.5,
            Self::Wolf | Self::Spider | Self::Slime => 2.5,
            Self::Zombie | Self::Husk | Self::Drowned | Self::Goat => 3.0,
            Self::IronGolem => 6.0,
            _ => 2.0,
        }
    }
}

pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }
    pub fn next_u32(&mut self) -> u32 {        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
}

pub struct Attack {
    pub damage: f32,
}

pub struct Mob {
    pub kind: MobKind,
    pub pos: [f32; 3], // feet centre
    pub vel: [f32; 3],
    pub kb: [f32; 2],
    pub yaw: f32, // forward = (sin yaw, cos yaw)
    pub hp: f32,
    pub scale: f32,
    pub on_ground: bool,
    pub hurt: f32,
    pub walk_phase: f32,
    pub fuse: f32,
    pub angered: bool,
    attack_cd: f32,
    ai_timer: f32,
    wander: Option<f32>,
    flee: f32,
    burn: f32,
    shot_out: Option<Projectile>,
    exploded: bool,
}

#[derive(Clone, Copy)]
pub struct Projectile {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub dmg: f32,
    pub ttl: f32,
}

pub struct MobEvents {
    pub player_damage: f32,
    pub explosions: Vec<[f32; 3]>,
}

fn collides(world: &World, p: [f32; 3], hw: f32, h: f32) -> bool {
    let (x0, x1) = ((p[0] - hw).floor() as i32, (p[0] + hw).floor() as i32);
    let (y0, y1) = (p[1].floor() as i32, (p[1] + h - 0.01).floor() as i32);
    let (z0, z1) = ((p[2] - hw).floor() as i32, (p[2] + hw).floor() as i32);
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if world.is_solid(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

impl Mob {
    pub fn new(kind: MobKind, pos: [f32; 3], yaw: f32) -> Self {
        Self {
            kind,
            pos,
            vel: [0.0; 3],
            kb: [0.0; 2],
            yaw,
            hp: kind.max_hp(),
            scale: 1.0,
            on_ground: false,
            hurt: 0.0,
            walk_phase: 0.0,
            fuse: 0.0,
            angered: false,
            attack_cd: 0.0,
            ai_timer: 0.0,
            wander: None,
            flee: 0.0,
            burn: 0.0,
            shot_out: None,
            exploded: false,
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        world: &World,
        player: [f32; 3],
        rng: &mut Rng,
        daylight: bool,    ) -> Option<Attack> {
        let cx = (self.pos[0].floor() as i32).div_euclid(16);
        let cz = (self.pos[2].floor() as i32).div_euclid(16);
        if !world.chunks.contains_key(&(cx, cz)) {
            return None; // frozen until its chunk exists (never fall into the void)
        }
        let hw = self.kind.half_width() * self.scale;
        let h = self.kind.height() * self.scale;
        self.hurt = (self.hurt - dt).max(0.0);
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        self.shot_out = None;

        // Burn undead mobs in direct sunlight (except Husk, Creeper, Spider, Slime, Stray, Drowned).
        if self.kind.burns_in_sun() && daylight {
            let sky = world
                .get_light(
                    self.pos[0].floor() as i32,
                    (self.pos[1] + 1.0).floor() as i32,
                    self.pos[2].floor() as i32,
                )
                .0;
            if sky >= 14 {
                self.burn += dt;
                if self.burn >= 1.0 {
                    self.burn -= 1.0;
                    self.hp -= 1.0;
                    self.hurt = 0.3;
                }
            }
        }
        if self.pos[1] < -5.0 {
            self.hp = 0.0;
        }

        let dx = player[0] - self.pos[0];
        let dz = player[2] - self.pos[2];
        let dy = player[1] - self.pos[1];
        let dist = (dx * dx + dz * dz).sqrt();

        // Spider is neutral in bright daylight unless angered.
        let aggressive = match self.kind {
            MobKind::Spider => !daylight || self.angered,
            _ => match self.kind.disposition() {
                Disposition::Hostile => true,
                Disposition::Neutral => self.angered,
                Disposition::Passive => false,
            },
        };

        let mut dir = [0.0f32; 2];
        let mut speed = 0.0f32;

        // Creeper fuse logic
        if self.kind == MobKind::Creeper && dist < 3.2 && dy.abs() < 2.5 {
            self.fuse += dt;
            if dist > 0.05 {
                self.yaw = dx.atan2(dz);
            }
            if self.fuse >= 1.5 {
                self.exploded = true;
                self.hp = 0.0;
                return Some(Attack {
                    damage: if dist < 2.2 { 10.0 } else { 5.0 },
                });
            }
        } else if self.kind == MobKind::Creeper {
            self.fuse = (self.fuse - dt * 1.5).max(0.0);
        }

        if aggressive && dist < 22.0 && dy.abs() < 12.0 {
            if self.kind.is_ranged() && dist < 14.0 && dist > 5.0 {
                // Ranged skeletons strafe slowly and fire bone-arrows.
                self.yaw = dx.atan2(dz);
                if self.attack_cd <= 0.0 {
                    self.attack_cd = 2.1;
                    let eye_y = self.pos[1] + h * 0.85;
                    let target_y = player[1] + 1.25;
                    let d3 = [
                        player[0] - self.pos[0],
                        target_y - eye_y,
                        player[2] - self.pos[2],
                    ];
                    let len = (d3[0] * d3[0] + d3[1] * d3[1] + d3[2] * d3[2]).sqrt().max(0.01);
                    let arrow_speed = 16.0;
                    self.shot_out = Some(Projectile {
                        pos: [self.pos[0], eye_y, self.pos[2]],
                        vel: [
                            d3[0] / len * arrow_speed,
                            d3[1] / len * arrow_speed + 1.4,
                            d3[2] / len * arrow_speed,
                        ],
                        dmg: 2.5,
                        ttl: 3.0,
                    });
                }
            } else if dist > 0.9 && !(self.kind == MobKind::Creeper && self.fuse > 0.1) {
                dir = [dx / dist, dz / dist];
                speed = match self.kind {
                    MobKind::Spider => 3.5,
                    MobKind::Wolf | MobKind::Goat => 4.1,                    MobKind::IronGolem => 2.2,
                    MobKind::Bee => 4.2,
                    MobKind::Slime => 2.4,
                    _ => 2.8,
                };
            }
            if dist > 0.05 {
                self.yaw = dx.atan2(dz);
            }
        } else if self.kind.disposition() == Disposition::Passive && self.flee > 0.0 {
            self.flee -= dt;
            if dist > 0.05 {
                dir = [-dx / dist, -dz / dist];
                speed = match self.kind {
                    MobKind::Horse | MobKind::Fox | MobKind::Rabbit => 5.0,
                    _ => 4.0,
                };
                self.yaw = dir[0].atan2(dir[1]);
            }
        } else {
            self.ai_timer -= dt;
            if self.ai_timer <= 0.0 {
                self.ai_timer = 1.8 + rng.f32() * 3.0;
                self.wander = if rng.f32() < 0.58 { Some(rng.f32() * TAU) } else { None };
            }
            if let Some(a) = self.wander {
                dir = [a.sin(), a.cos()];
                speed = match self.kind {
                    MobKind::Horse => 2.4,
                    MobKind::Rabbit | MobKind::Fox | MobKind::Bee => 2.0,
                    MobKind::Turtle => 0.7,
                    MobKind::IronGolem => 1.0,
                    _ if self.kind.is_hostile() => 1.0,
                    _ => 1.3,
                };
                self.yaw = a;
            }
        }

        // Knockback decays quickly
        let decay = (1.0 - 6.0 * dt).max(0.0);
        self.kb[0] *= decay;
        self.kb[1] *= decay;

        if collides(world, self.pos, hw, h) {
            self.pos[1] += 4.0 * dt;
        }

        let in_water = world.get_block(
            self.pos[0].floor() as i32,
            (self.pos[1] + 0.3).floor() as i32,
            self.pos[2].floor() as i32,
        ) == BlockId::Water;

        if self.kind.is_flyer() {
            // Bees hover above ground and follow player height smoothly.
            let ground_probe = (0..6)
                .find(|&dy_p| world.is_solid(self.pos[0].floor() as i32, self.pos[1].floor() as i32 - dy_p, self.pos[2].floor() as i32))
                .map(|dy_p| self.pos[1].floor() - dy_p as f32 + 1.0);
            let target_y = if aggressive {
                player[1] + 1.2
            } else if let Some(gy) = ground_probe {
                gy + 1.8 + (self.walk_phase * 0.5).sin() * 0.35
            } else {
                self.pos[1]
            };
            let diff = target_y - self.pos[1];
            let max_step = (diff / dt.max(0.001)).abs();
            self.vel[1] = (diff * 3.0).clamp(-max_step.min(4.0), max_step.min(4.0));
        } else if in_water {
            self.vel[1] = if self.kind == MobKind::Drowned || self.kind == MobKind::Turtle {
                if aggressive && player[1] < self.pos[1] - 0.5 { -1.4 } else { 1.4 }
            } else {
                1.8
            };
        } else {
            let grav = if self.kind == MobKind::Chicken { 11.0 } else { 26.0 };
            self.vel[1] = (self.vel[1] - grav * dt).max(-40.0);
        }

        let vx = dir[0] * speed + self.kb[0];
        let vz = dir[1] * speed + self.kb[1];
        let max_move = vx.abs().max(vz.abs()).max(self.vel[1].abs()) * dt;
        let steps = ((max_move / 0.2).ceil() as usize).clamp(1, 12);
        let sdt = dt / steps as f32;
        let mut blocked = false;
        for _ in 0..steps {
            let nx = self.pos[0] + vx * sdt;
            if !collides(world, [nx, self.pos[1], self.pos[2]], hw, h) {
                self.pos[0] = nx;
            } else if vx.abs() > 0.01 {
                blocked = true;
            }
            let nz = self.pos[2] + vz * sdt;
            if !collides(world, [self.pos[0], self.pos[1], nz], hw, h) {
                self.pos[2] = nz;
            } else if vz.abs() > 0.01 {
                blocked = true;
            }
            let ny = self.pos[1] + self.vel[1] * sdt;            if !collides(world, [self.pos[0], ny, self.pos[2]], hw, h) {
                self.pos[1] = ny;
            } else {
                if self.vel[1] < 0.0 {
                    self.pos[1] = self.pos[1].floor();
                    if collides(world, self.pos, hw, h) {
                        self.position_lift_one();
                    }
                }
                self.vel[1] = 0.0;
            }
        }
        self.on_ground = !self.kind.is_flyer()
            && self.vel[1] <= 0.001
            && collides(world, [self.pos[0], self.pos[1] - 0.03, self.pos[2]], hw, h);

        // Hopping mobs (Slime, Rabbit) bounce along; other grounded mobs hop over 1-block steps; Spiders climb walls.
        if !in_water && !self.kind.is_flyer() {
            if self.kind == MobKind::Spider && blocked {
                self.vel[1] = 4.6;
            } else if blocked && self.on_ground && speed > 0.0 {
                self.vel[1] = if self.kind == MobKind::Goat { 10.2 } else { 8.0 };
            } else if matches!(self.kind, MobKind::Slime | MobKind::Rabbit) && self.on_ground && speed > 0.2 {
                self.vel[1] = if self.kind == MobKind::Slime { 6.2 } else { 5.2 };
            }
        }

        if speed > 0.05 || self.kind.is_flyer() {
            self.walk_phase += dt * (speed.max(1.5) * 3.0);
        }

        if aggressive
            && !self.kind.is_ranged()
            && self.kind != MobKind::Creeper
            && dist < 1.35 * self.scale.max(0.85)
            && dy > -1.4
            && dy < h + 0.3
            && self.attack_cd <= 0.0
        {
            self.attack_cd = 1.0;
            return Some(Attack {
                damage: self.kind.melee_damage(),
            });
        }
        None
    }

    fn position_lift_one(&mut self) {
        self.pos[1] += 1.0;
    }
}

pub struct Mobs {
    pub list: Vec<Mob>,
    pub projectiles: Vec<Projectile>,
    rng: Rng,
    spawn_timer: f32,
}

impl Mobs {
    pub fn new(seed: u32) -> Self {
        Self {
            list: Vec::new(),
            projectiles: Vec::new(),
            rng: Rng::new(seed),
            spawn_timer: 1.2,
        }
    }

    pub fn rand_u32(&mut self) -> u32 {
        self.rng.next_u32()
    }

    pub fn drops_for(kind: MobKind, rng_val: u32) -> Option<(BlockId, u16)> {
        let n = 1 + (rng_val % 2) as u16;
        match kind {
            MobKind::Pig => Some((BlockId::Pork, n)),
            MobKind::Cow => Some((
                if rng_val % 2 == 0 { BlockId::RawBeef } else { BlockId::Leather },
                n,
            )),
            MobKind::Sheep => Some((
                if rng_val % 2 == 0 { BlockId::Wool } else { BlockId::RawMutton },
                n,
            )),
            MobKind::Chicken => Some((BlockId::Feather, n)),
            MobKind::Rabbit | MobKind::Horse | MobKind::Fox => Some((BlockId::Leather, 1)),
            MobKind::Turtle => Some((BlockId::Clay, n)),
            MobKind::Goat => Some((BlockId::Wool, 1)),
            MobKind::Wolf => Some((BlockId::Bone, 1)),
            MobKind::IronGolem => Some((BlockId::IronIngot, 2 + (rng_val % 2) as u16)),
            MobKind::Bee => None,
            MobKind::Zombie | MobKind::Husk => {
                if rng_val % 5 == 0 {
                    Some((BlockId::IronIngot, 1))
                } else {
                    Some((BlockId::Coal, 1))
                }
            }
            MobKind::Drowned => Some((BlockId::CopperIngot, 1)),            MobKind::Skeleton | MobKind::Stray => Some((BlockId::Bone, n)),
            MobKind::Creeper => Some((BlockId::Gunpowder, n)),
            MobKind::Spider => Some((BlockId::StringItem, n)),
            MobKind::Slime => Some((BlockId::Slimeball, n)),
        }
    }

    /// Updates all mobs and projectiles, returning player damage + Creeper explosions.
    pub fn update(&mut self, dt: f32, world: &World, player: [f32; 3], night: bool, day: bool) -> MobEvents {
        let mut dmg = 0.0;
        let mut explosions = Vec::new();
        let mut new_shots = Vec::new();

        for m in self.list.iter_mut() {
            if let Some(a) = m.update(dt, world, player, &mut self.rng, day) {
                dmg += a.damage;
            }
            if m.exploded {
                explosions.push([m.pos[0], m.pos[1] + 0.7, m.pos[2]]);
            }
            if let Some(shot) = m.shot_out.take() {
                new_shots.push(shot);
            }
        }
        self.projectiles.extend(new_shots);

        // Iron Golems defend the Overworld by attacking nearby hostile mobs.
        let hostile_targets: Vec<(usize, [f32; 3])> = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, m)| m.kind.is_hostile() && m.hp > 0.0)
            .map(|(i, m)| (i, m.pos))
            .collect();

        if !hostile_targets.is_empty() {
            let mut golem_hits: Vec<(usize, f32, [f32; 3])> = Vec::new();
            for m in self.list.iter_mut() {
                if m.kind == MobKind::IronGolem && !m.angered && m.attack_cd <= 0.0 {
                    if let Some(&(hi, hpos)) = hostile_targets.iter().min_by(|a, b| {
                        let da = (a.1[0] - m.pos[0]).powi(2) + (a.1[2] - m.pos[2]).powi(2);
                        let db = (b.1[0] - m.pos[0]).powi(2) + (b.1[2] - m.pos[2]).powi(2);
                        da.total_cmp(&db)
                    }) {
                        let dx = hpos[0] - m.pos[0];
                        let dz = hpos[2] - m.pos[2];
                        let d2 = dx * dx + dz * dz;
                        if d2 < 2.2 * 2.2 && (hpos[1] - m.pos[1]).abs() < 2.0 {
                            m.attack_cd = 1.0;
                            m.yaw = dx.atan2(dz);
                            golem_hits.push((hi, 6.0, m.pos));
                        }
                    }
                }
            }
            for (hi, gdmg, gpos) in golem_hits {
                if let Some(hm) = self.list.get_mut(hi) {
                    hm.hp -= gdmg;
                    hm.hurt = 0.35;
                    let dx = hm.pos[0] - gpos[0];
                    let dz = hm.pos[2] - gpos[2];
                    let l = (dx * dx + dz * dz).sqrt().max(0.01);
                    hm.kb = [dx / l * 6.0, dz / l * 6.0];
                    hm.vel[1] = 6.5;
                }
            }
        }

        // Advance bone-arrow projectiles
        let mut alive_proj = Vec::with_capacity(self.projectiles.len());
        for mut pr in self.projectiles.drain(..) {
            pr.ttl -= dt;
            if pr.ttl <= 0.0 {
                continue;
            }
            pr.vel[1] -= 12.0 * dt;
            pr.pos[0] += pr.vel[0] * dt;
            pr.pos[1] += pr.vel[1] * dt;
            pr.pos[2] += pr.vel[2] * dt;

            if world.is_solid(
                pr.pos[0].floor() as i32,
                pr.pos[1].floor() as i32,
                pr.pos[2].floor() as i32,
            ) {
                continue;
            }
            let pdx = pr.pos[0] - player[0];
            let pdz = pr.pos[2] - player[2];
            if pdx * pdx + pdz * pdz < 0.45 * 0.45 && pr.pos[1] >= player[1] && pr.pos[1] <= player[1] + 1.8 {
                dmg += pr.dmg;
                continue;
            }
            alive_proj.push(pr);
        }
        self.projectiles = alive_proj;

        // Slime splitting on death (full-size slime -> 2 mini slimes)
        let mut extra_slimes = Vec::new();
        for m in &self.list {            if m.kind == MobKind::Slime && m.hp <= 0.0 && m.scale > 0.7 {
                for off in [-0.4f32, 0.4] {
                    let mut mini = Mob::new(MobKind::Slime, [m.pos[0] + off, m.pos[1] + 0.2, m.pos[2] - off], m.yaw);
                    mini.scale = 0.55;
                    mini.hp = 4.0;
                    mini.vel[1] = 4.5;
                    extra_slimes.push(mini);
                }
            }
        }

        self.list.retain(|m| {
            let dx = m.pos[0] - player[0];
            let dz = m.pos[2] - player[2];
            m.hp > 0.0 && dx * dx + dz * dz < DESPAWN_DIST * DESPAWN_DIST
        });
        self.list.extend(extra_slimes);

        self.spawn_timer -= dt;
        if self.spawn_timer <= 0.0 {
            self.spawn_timer = 1.2;
            self.try_spawn(world, player, night);
        }
        MobEvents {
            player_damage: dmg,
            explosions,
        }
    }

    fn try_spawn(&mut self, world: &World, player: [f32; 3], night: bool) {
        let hostiles = self.list.iter().filter(|m| m.kind.is_hostile()).count();
        let passives = self.list.len() - hostiles;

        let ang = self.rng.f32() * TAU;
        let dist = 14.0 + self.rng.f32() * 18.0;
        let x = (player[0] + ang.sin() * dist).floor() as i32;
        let z = (player[2] + ang.cos() * dist).floor() as i32;
        if !world.chunks.contains_key(&(x.div_euclid(16), z.div_euclid(16))) {
            return;
        }
        let (_, biome) = sample_column_climate(x, z, WORLD_SEED);

        let spawn_hostile = night && hostiles < MAX_HOSTILE && (passives >= MAX_PASSIVE || self.rng.f32() < 0.72);
        if !spawn_hostile && passives >= MAX_PASSIVE {
            return;
        }

        let top = (player[1] as i32 + 16).min(126);
        let bottom = (player[1] as i32 - 16).max(1);
        let Some(gy) = (bottom..=top).rev().find(|&y| world.is_solid(x, y, z)) else {
            return;
        };
        let surf = world.get_block(x, gy, z);
        if matches!(
            surf,
            BlockId::OakLeaves
                | BlockId::BirchLeaves
                | BlockId::SpruceLeaves
                | BlockId::AcaciaLeaves
                | BlockId::Cactus
                | BlockId::Glass
        ) {
            return;
        }
        let above1 = world.get_block(x, gy + 1, z);
        let above2 = world.get_block(x, gy + 2, z);
        let in_water_spawn = above1 == BlockId::Water;

        let kind = if spawn_hostile {
            if in_water_spawn {
                MobKind::Drowned
            } else {
                match biome {
                    Biome::Desert => match self.rng.next_u32() % 4 {
                        0 => MobKind::Husk,
                        1 => MobKind::Creeper,
                        2 => MobKind::Skeleton,
                        _ => MobKind::Spider,
                    },
                    Biome::Mountains => match self.rng.next_u32() % 4 {
                        0 => MobKind::Stray,
                        1 => MobKind::Creeper,
                        2 => MobKind::Spider,
                        _ => MobKind::Zombie,
                    },
                    _ => match self.rng.next_u32() % 5 {
                        0 => MobKind::Zombie,
                        1 => MobKind::Skeleton,
                        2 => MobKind::Creeper,
                        3 => MobKind::Spider,
                        _ => MobKind::Slime,
                    },
                }
            }
        } else if in_water_spawn {
            MobKind::Turtle
        } else {
            match biome {
                Biome::Desert => match self.rng.next_u32() % 2 {
                    0 => MobKind::Rabbit,                    _ => MobKind::Turtle,
                },
                Biome::Mountains => match self.rng.next_u32() % 3 {
                    0 => MobKind::Goat,
                    1 => MobKind::Wolf,
                    _ => MobKind::Sheep,
                },
                Biome::Forest => match self.rng.next_u32() % 5 {
                    0 => MobKind::Fox,
                    1 => MobKind::Wolf,
                    2 if !night => MobKind::Bee,
                    3 => MobKind::Chicken,
                    _ => MobKind::Pig,
                },
                Biome::Ocean => MobKind::Turtle,
                Biome::Plains => match self.rng.next_u32() % 7 {
                    0 => MobKind::Pig,
                    1 => MobKind::Cow,
                    2 => MobKind::Sheep,
                    3 => MobKind::Chicken,
                    4 => MobKind::Horse,
                    5 => MobKind::Rabbit,
                    _ => {
                        if self.rng.next_u32() % 4 == 0 {
                            MobKind::IronGolem
                        } else if !night {
                            MobKind::Bee
                        } else {
                            MobKind::Wolf
                        }
                    }
                },
            }
        };

        if !in_water_spawn && (above1 != BlockId::Air || above2 != BlockId::Air) {
            return;
        }
        if kind == MobKind::Turtle && gy > SEA_LEVEL + 3 {
            return;
        }
        if matches!(kind, MobKind::Pig | MobKind::Cow | MobKind::Sheep | MobKind::Horse)
            && surf != BlockId::Grass
        {
            return;
        }

        let yaw = self.rng.f32() * TAU;
        self.list.push(Mob::new(kind, [x as f32 + 0.5, gy as f32 + 1.0, z as f32 + 0.5], yaw));
    }

    /// Nearest mob hit by a ray (slab test). Returns (index, distance).
    pub fn raycast(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        'mob: for (i, m) in self.list.iter().enumerate() {
            let hw = m.kind.half_width() * m.scale + 0.1;
            let h = m.kind.height() * m.scale;
            let min = [m.pos[0] - hw, m.pos[1], m.pos[2] - hw];
            let max = [m.pos[0] + hw, m.pos[1] + h, m.pos[2] + hw];
            let (mut t0, mut t1) = (0.0f32, reach);
            for a in 0..3 {
                if d[a].abs() < 1e-6 {
                    if o[a] < min[a] || o[a] > max[a] {
                        continue 'mob;
                    }
                } else {
                    let (a1, a2) = ((min[a] - o[a]) / d[a], (max[a] - o[a]) / d[a]);
                    t0 = t0.max(a1.min(a2));
                    t1 = t1.min(a1.max(a2));
                    if t0 > t1 {
                        continue 'mob;
                    }
                }
            }
            if best.map_or(true, |(_, bt)| t0 < bt) {
                best = Some((i, t0));
            }
        }
        best
    }

    /// Damage a mob with knockback away from `from`. Returns its kind if it died.
    pub fn damage(&mut self, idx: usize, dmg: f32, from: [f32; 3]) -> Option<MobKind> {
        let m = self.list.get_mut(idx)?;
        m.hp -= dmg;
        m.hurt = 0.4;
        let dx = m.pos[0] - from[0];
        let dz = m.pos[2] - from[2];
        let l = (dx * dx + dz * dz).sqrt().max(0.001);
        m.kb = [dx / l * 6.0, dz / l * 6.0];
        m.vel[1] = 5.0;
        match m.kind.disposition() {
            Disposition::Passive => m.flee = 3.0,
            Disposition::Neutral | Disposition::Hostile => m.angered = true,
        }
        if m.hp <= 0.0 {
            let k = m.kind;
            let (m_pos, m_yaw, m_scale) = (m.pos, m.yaw, m.scale);
            self.list.swap_remove(idx);
            if k == MobKind::Slime && m_scale > 0.7 {                for off in [-0.4f32, 0.4] {
                    let mut mini = Mob::new(MobKind::Slime, [m_pos[0] + off, m_pos[1] + 0.2, m_pos[2] - off], m_yaw);
                    mini.scale = 0.55;
                    mini.hp = 4.0;
                    mini.vel[1] = 4.5;
                    self.list.push(mini);
                }
            }
            Some(k)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------- rendering data

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MobVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub shade: f32,
}

/// Unit cube (centred, size 1), 24 vertices with UVs [0..1] per face and per-face shading.
pub fn cube_mesh() -> (Vec<MobVertex>, Vec<u16>) {
    let faces: [([f32; 3], [f32; 3], [f32; 3], f32); 6] = [
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.55),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.72),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0.72),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.88),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 0.82),
    ];
    let mut verts = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (n, u, v, shade) in faces {
        let base = verts.len() as u16;
        for (a, b) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (ca, cb) = (a - 0.5, b - 0.5);
            verts.push(MobVertex {
                pos: [
                    n[0] * 0.5 + u[0] * ca + v[0] * cb,
                    n[1] * 0.5 + u[1] * ca + v[1] * cb,
                    n[2] * 0.5 + u[2] * ca + v[2] * cb,
                ],
                uv: [a, 1.0 - b],
                shade,
            });
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, idx)
}


/// Head cube with a different 32x32 skin quadrant on each direction.
/// +Z is the face; -Z is the back; X sides use the side quadrant;
/// top and bottom use the accent/underside quadrant.
pub fn head_cube_mesh() -> (Vec<MobVertex>, Vec<u16>) {
    let faces: [([f32; 3], [f32; 3], [f32; 3], f32, u8); 6] = [
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0, 3),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.55, 3),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.72, 2),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0.72, 2),
        // Quadruped heads and their snouts point toward +Z in local model space.
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.88, 0),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 0.82, 1),
    ];
    let mut verts = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (n, u, v, shade, quadrant) in faces {
        let base = verts.len() as u16;
        let qx = (quadrant % 2) as f32 * 0.5;
        let qy = (quadrant / 2) as f32 * 0.5;
        for (a, b) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (ca, cb) = (a - 0.5, b - 0.5);
            verts.push(MobVertex {
                pos: [
                    n[0] * 0.5 + u[0] * ca + v[0] * cb,
                    n[1] * 0.5 + u[1] * ca + v[1] * cb,
                    n[2] * 0.5 + u[2] * ca + v[2] * cb,
                ],
                uv: [qx + a * 0.5, qy + (1.0 - b) * 0.5],
                shade,
            });
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, idx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LimbAnim {
    Static,
    LegA,
    LegB,
    ArmA,
    ArmB,    WingL,
    WingR,
}

pub struct Part {
    pub center: [f32; 3],
    pub size: [f32; 3],
    /// Quadrant in the 64x64 mob PNG: 0=Head/Face, 1=Body, 2=Limbs, 3=Accent/Snout/Horns/Wings
    pub quadrant: u8,
    pub anim: LimbAnim,
}

const fn p(center: [f32; 3], size: [f32; 3], quadrant: u8, anim: LimbAnim) -> Part {
    Part { center, size, quadrant, anim }
}

const QUADRUPED_PARTS: [Part; 8] = [
    p([0.0, 0.55, 0.0], [0.6, 0.5, 0.9], 1, LimbAnim::Static),
    p([0.0, 0.62, 0.6], [0.42, 0.42, 0.38], 0, LimbAnim::Static),
    p([0.0, 0.55, 0.82], [0.22, 0.16, 0.10], 3, LimbAnim::Static),
    p([0.2, 0.18, 0.28], [0.16, 0.36, 0.16], 2, LimbAnim::LegA),
    p([-0.2, 0.18, 0.28], [0.16, 0.36, 0.16], 2, LimbAnim::LegB),
    p([0.2, 0.18, -0.28], [0.16, 0.36, 0.16], 2, LimbAnim::LegB),
    p([-0.2, 0.18, -0.28], [0.16, 0.36, 0.16], 2, LimbAnim::LegA),
    p([0.0, 0.72, -0.48], [0.10, 0.10, 0.12], 3, LimbAnim::Static),
];

const TALL_QUADRUPED_PARTS: [Part; 9] = [
    p([0.0, 0.85, 0.0], [0.64, 0.56, 1.05], 1, LimbAnim::Static),
    p([0.0, 1.15, 0.65], [0.46, 0.46, 0.44], 0, LimbAnim::Static),
    p([0.22, 1.44, 0.65], [0.09, 0.22, 0.09], 3, LimbAnim::Static),
    p([-0.22, 1.44, 0.65], [0.09, 0.22, 0.09], 3, LimbAnim::Static),
    p([0.22, 0.30, 0.34], [0.18, 0.60, 0.18], 2, LimbAnim::LegA),
    p([-0.22, 0.30, 0.34], [0.18, 0.60, 0.18], 2, LimbAnim::LegB),
    p([0.22, 0.30, -0.34], [0.18, 0.60, 0.18], 2, LimbAnim::LegB),
    p([-0.22, 0.30, -0.34], [0.18, 0.60, 0.18], 2, LimbAnim::LegA),
    p([0.0, 0.92, -0.56], [0.10, 0.32, 0.10], 3, LimbAnim::Static),
];

const CHICKEN_PARTS: [Part; 7] = [
    p([0.0, 0.36, 0.0], [0.36, 0.32, 0.44], 1, LimbAnim::Static),
    p([0.0, 0.56, 0.22], [0.24, 0.28, 0.22], 0, LimbAnim::Static),
    p([0.0, 0.54, 0.37], [0.16, 0.08, 0.10], 3, LimbAnim::Static),
    p([0.22, 0.38, 0.0], [0.06, 0.22, 0.30], 3, LimbAnim::WingL),
    p([-0.22, 0.38, 0.0], [0.06, 0.22, 0.30], 3, LimbAnim::WingR),
    p([0.10, 0.11, 0.0], [0.07, 0.22, 0.07], 2, LimbAnim::LegA),
    p([-0.10, 0.11, 0.0], [0.07, 0.22, 0.07], 2, LimbAnim::LegB),
];

const RABBIT_PARTS: [Part; 6] = [
    p([0.0, 0.24, 0.0], [0.30, 0.26, 0.40], 1, LimbAnim::Static),
    p([0.0, 0.34, 0.24], [0.24, 0.24, 0.24], 0, LimbAnim::Static),
    p([0.08, 0.54, 0.22], [0.07, 0.22, 0.07], 3, LimbAnim::Static),
    p([-0.08, 0.54, 0.22], [0.07, 0.22, 0.07], 3, LimbAnim::Static),
    p([0.10, 0.08, -0.10], [0.10, 0.14, 0.18], 2, LimbAnim::LegA),
    p([-0.10, 0.08, -0.10], [0.10, 0.14, 0.18], 2, LimbAnim::LegB),
];

const TURTLE_PARTS: [Part; 6] = [
    p([0.0, 0.24, 0.0], [0.68, 0.32, 0.78], 1, LimbAnim::Static),
    p([0.0, 0.22, 0.48], [0.28, 0.24, 0.26], 0, LimbAnim::Static),
    p([0.42, 0.08, 0.24], [0.22, 0.08, 0.18], 2, LimbAnim::LegA),
    p([-0.42, 0.08, 0.24], [0.22, 0.08, 0.18], 2, LimbAnim::LegB),
    p([0.42, 0.08, -0.24], [0.22, 0.08, 0.18], 2, LimbAnim::LegB),
    p([-0.42, 0.08, -0.24], [0.22, 0.08, 0.18], 2, LimbAnim::LegA),
];

const BEE_PARTS: [Part; 4] = [
    p([0.0, 0.28, 0.0], [0.36, 0.34, 0.48], 1, LimbAnim::Static),
    p([0.0, 0.28, 0.25], [0.32, 0.30, 0.06], 0, LimbAnim::Static),
    p([0.22, 0.48, 0.0], [0.28, 0.04, 0.26], 3, LimbAnim::WingL),
    p([-0.22, 0.48, 0.0], [0.28, 0.04, 0.26], 3, LimbAnim::WingR),
];

const HUMANOID_PARTS: [Part; 6] = [
    p([0.14, 0.45, 0.0], [0.26, 0.90, 0.26], 2, LimbAnim::LegA),
    p([-0.14, 0.45, 0.0], [0.26, 0.90, 0.26], 2, LimbAnim::LegB),
    p([0.0, 1.15, 0.0], [0.56, 0.68, 0.28], 1, LimbAnim::Static),
    p([0.0, 1.72, 0.0], [0.48, 0.48, 0.48], 0, LimbAnim::Static),
    p([0.38, 1.24, 0.24], [0.20, 0.20, 0.56], 3, LimbAnim::ArmA),
    p([-0.38, 1.24, 0.24], [0.20, 0.20, 0.56], 3, LimbAnim::ArmB),
];

const GOLEM_PARTS: [Part; 6] = [
    p([0.22, 0.55, 0.0], [0.32, 1.10, 0.32], 2, LimbAnim::LegA),
    p([-0.22, 0.55, 0.0], [0.32, 1.10, 0.32], 2, LimbAnim::LegB),
    p([0.0, 1.48, 0.0], [0.92, 0.96, 0.48], 1, LimbAnim::Static),
    p([0.0, 2.22, 0.06], [0.52, 0.56, 0.48], 0, LimbAnim::Static),
    p([0.62, 1.32, 0.0], [0.26, 1.15, 0.28], 3, LimbAnim::ArmA),
    p([-0.62, 1.32, 0.0], [0.26, 1.15, 0.28], 3, LimbAnim::ArmB),
];

const CREEPER_PARTS: [Part; 6] = [
    p([0.0, 0.85, 0.0], [0.46, 0.78, 0.28], 1, LimbAnim::Static),
    p([0.0, 1.48, 0.0], [0.48, 0.48, 0.48], 0, LimbAnim::Static),
    p([0.16, 0.22, 0.18], [0.22, 0.44, 0.22], 2, LimbAnim::LegA),
    p([-0.16, 0.22, 0.18], [0.22, 0.44, 0.22], 2, LimbAnim::LegB),
    p([0.16, 0.22, -0.18], [0.22, 0.44, 0.22], 2, LimbAnim::LegB),
    p([-0.16, 0.22, -0.18], [0.22, 0.44, 0.22], 2, LimbAnim::LegA),
];
const SPIDER_PARTS: [Part; 11] = [
    p([0.0, 0.42, 0.0], [0.42, 0.34, 0.46], 1, LimbAnim::Static),
    p([0.0, 0.44, -0.48], [0.58, 0.44, 0.62], 3, LimbAnim::Static),
    p([0.0, 0.42, 0.42], [0.44, 0.38, 0.42], 0, LimbAnim::Static),
    p([0.48, 0.26, 0.26], [0.58, 0.12, 0.12], 2, LimbAnim::LegA),
    p([0.52, 0.26, 0.08], [0.62, 0.12, 0.12], 2, LimbAnim::LegB),
    p([0.52, 0.26, -0.10], [0.62, 0.12, 0.12], 2, LimbAnim::LegA),
    p([0.48, 0.26, -0.28], [0.58, 0.12, 0.12], 2, LimbAnim::LegB),
    p([-0.48, 0.26, 0.26], [0.58, 0.12, 0.12], 2, LimbAnim::LegB),
    p([-0.52, 0.26, 0.08], [0.62, 0.12, 0.12], 2, LimbAnim::LegA),
    p([-0.52, 0.26, -0.10], [0.62, 0.12, 0.12], 2, LimbAnim::LegB),
    p([-0.48, 0.26, -0.28], [0.58, 0.12, 0.12], 2, LimbAnim::LegA),
];

const SLIME_PARTS: [Part; 2] = [
    p([0.0, 0.46, 0.0], [0.88, 0.88, 0.88], 1, LimbAnim::Static),
    p([0.0, 0.48, 0.04], [0.58, 0.56, 0.82], 0, LimbAnim::Static),
];

pub fn parts(kind: MobKind) -> &'static [Part] {
    match kind {
        MobKind::Pig | MobKind::Sheep | MobKind::Fox | MobKind::Wolf => &QUADRUPED_PARTS,
        MobKind::Cow | MobKind::Horse | MobKind::Goat => &TALL_QUADRUPED_PARTS,
        MobKind::Chicken => &CHICKEN_PARTS,
        MobKind::Rabbit => &RABBIT_PARTS,
        MobKind::Turtle => &TURTLE_PARTS,
        MobKind::Bee => &BEE_PARTS,
        MobKind::Zombie | MobKind::Skeleton | MobKind::Husk | MobKind::Stray | MobKind::Drowned => &HUMANOID_PARTS,
        MobKind::IronGolem => &GOLEM_PARTS,
        MobKind::Creeper => &CREEPER_PARTS,
        MobKind::Spider => &SPIDER_PARTS,
        MobKind::Slime => &SLIME_PARTS,
    }
}

/// Returns `[u_offset, v_offset, u_scale, v_scale]` inside the 320x256 mob PNG atlas.
pub fn part_uv_rect(kind: MobKind, quadrant: u8) -> [f32; 4] {
    let idx = kind as usize;
    let col = idx % MOB_ATLAS_COLS;
    let row = idx / MOB_ATLAS_COLS;
    let qx = (quadrant % 2) as usize;
    let qy = (quadrant / 2) as usize;

    let atlas_w = (MOB_ATLAS_COLS * MOB_SKIN_SIZE) as f32;
    let atlas_h = (MOB_ATLAS_ROWS * MOB_SKIN_SIZE) as f32;
    let x0 = (col * MOB_SKIN_SIZE + qx * 32) as f32 + 0.15;
    let y0 = (row * MOB_SKIN_SIZE + qy * 32) as f32 + 0.15;
    let sz = 31.7;
    [x0 / atlas_w, y0 / atlas_h, sz / atlas_w, sz / atlas_h]
}


/// UV rectangle for the complete 64x64 skin tile, used by the six-sided head mesh.
pub fn head_uv_rect(kind: MobKind) -> [f32; 4] {
    let idx = kind as usize;
    let col = idx % MOB_ATLAS_COLS;
    let row = idx / MOB_ATLAS_COLS;
    let atlas_w = (MOB_ATLAS_COLS * MOB_SKIN_SIZE) as f32;
    let atlas_h = (MOB_ATLAS_ROWS * MOB_SKIN_SIZE) as f32;
    let x0 = (col * MOB_SKIN_SIZE) as f32 + 0.15;
    let y0 = (row * MOB_SKIN_SIZE) as f32 + 0.15;
    let sz = MOB_SKIN_SIZE as f32 - 0.3;
    [x0 / atlas_w, y0 / atlas_h, sz / atlas_w, sz / atlas_h]
}

// ---------------------------------------------------------------- PNG skin generator & loader

fn fill_quad(img: &mut [u8], q: u8, rgb: [u8; 3], var: i32, seed: u32) {
    let qx = (q % 2) as usize * 16;
    let qy = (q / 2) as usize * 16;
    for y in 0..16 {
        for x in 0..16 {
            let mut h = (x as u32).wrapping_mul(374_761_393)
                ^ (y as u32).wrapping_mul(668_265_263)
                ^ seed.wrapping_mul(1_274_126_177);
            h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
            let d = if var > 0 { (h % (var as u32 * 2 + 1)) as i32 - var } else { 0 };
            let px = qx + x;
            let py = qy + y;
            let idx = (py * SOURCE_MOB_SKIN_SIZE + px) * 4;
            img[idx] = (rgb[0] as i32 + d).clamp(0, 255) as u8;
            img[idx + 1] = (rgb[1] as i32 + d).clamp(0, 255) as u8;
            img[idx + 2] = (rgb[2] as i32 + d).clamp(0, 255) as u8;
            img[idx + 3] = 255;
        }
    }
}

fn px_quad(img: &mut [u8], q: u8, x: usize, y: usize, rgb: [u8; 3]) {
    if x >= 16 || y >= 16 {
        return;
    }
    let px = (q % 2) as usize * 16 + x;
    let py = (q / 2) as usize * 16 + y;
    let idx = (py * SOURCE_MOB_SKIN_SIZE + px) * 4;
    img[idx] = rgb[0];
    img[idx + 1] = rgb[1];
    img[idx + 2] = rgb[2];
    img[idx + 3] = 255;}

fn draw_eyes(img: &mut [u8], white: [u8; 3], pupil: [u8; 3]) {
    for (x, p) in [(3, white), (4, pupil), (11, pupil), (12, white)] {
        px_quad(img, 0, x, 6, p);
        px_quad(img, 0, x, 7, p);
    }
}

fn build_mob_skin_png(kind: MobKind) -> Vec<u8> {
    let mut img = vec![0u8; SOURCE_MOB_SKIN_SIZE * SOURCE_MOB_SKIN_SIZE * 4];
    let s = (kind as u32 + 1) * 97;

    match kind {
        MobKind::Pig => {
            fill_quad(&mut img, 0, [242, 162, 172], 8, s);
            fill_quad(&mut img, 1, [242, 162, 172], 8, s + 1);
            fill_quad(&mut img, 2, [218, 134, 146], 6, s + 2);
            fill_quad(&mut img, 3, [224, 122, 138], 6, s + 3);
            draw_eyes(&mut img, [255, 255, 255], [30, 30, 34]);
            px_quad(&mut img, 3, 4, 7, [120, 48, 58]);
            px_quad(&mut img, 3, 11, 7, [120, 48, 58]);
        }
        MobKind::Cow => {
            fill_quad(&mut img, 0, [82, 56, 38], 10, s);
            fill_quad(&mut img, 1, [232, 230, 224], 8, s + 1);
            for y in 2..12 {
                for x in 2..10 {
                    if (x + y * 2) % 5 < 2 {
                        px_quad(&mut img, 1, x, y, [72, 50, 34]);
                    }
                }
            }
            fill_quad(&mut img, 2, [74, 50, 34], 8, s + 2);
            fill_quad(&mut img, 3, [196, 192, 184], 8, s + 3);
            draw_eyes(&mut img, [255, 255, 255], [24, 24, 28]);
            for x in 5..11 {
                for y in 10..14 {
                    px_quad(&mut img, 0, x, y, [214, 178, 170]);
                }
            }
        }
        MobKind::Sheep => {
            fill_quad(&mut img, 0, [224, 196, 174], 8, s);
            fill_quad(&mut img, 1, [244, 244, 246], 10, s + 1);
            fill_quad(&mut img, 2, [214, 184, 162], 6, s + 2);
            fill_quad(&mut img, 3, [238, 238, 242], 6, s + 3);
            for y in 0..4 {
                for x in 0..16 {
                    px_quad(&mut img, 0, x, y, [242, 242, 246]);
                }
            }
            draw_eyes(&mut img, [255, 255, 255], [28, 28, 32]);
        }
        MobKind::Chicken => {
            fill_quad(&mut img, 0, [246, 246, 248], 6, s);
            fill_quad(&mut img, 1, [242, 242, 244], 8, s + 1);
            fill_quad(&mut img, 2, [232, 182, 52], 6, s + 2);
            fill_quad(&mut img, 3, [236, 176, 44], 6, s + 3);
            px_quad(&mut img, 0, 4, 6, [24, 24, 28]);
            px_quad(&mut img, 0, 11, 6, [24, 24, 28]);
            for y in 9..13 {
                for x in 6..10 {
                    px_quad(&mut img, 0, x, y, [212, 42, 42]);
                }
            }
        }
        MobKind::Rabbit => {
            fill_quad(&mut img, 0, [186, 152, 114], 10, s);
            fill_quad(&mut img, 1, [192, 158, 120], 10, s + 1);
            fill_quad(&mut img, 2, [168, 134, 98], 8, s + 2);
            fill_quad(&mut img, 3, [232, 184, 184], 6, s + 3);
            draw_eyes(&mut img, [255, 255, 255], [142, 34, 34]);
            px_quad(&mut img, 0, 7, 10, [234, 134, 152]);
        }
        MobKind::Fox => {
            fill_quad(&mut img, 0, [224, 112, 38], 10, s);
            fill_quad(&mut img, 1, [218, 106, 36], 10, s + 1);
            fill_quad(&mut img, 2, [46, 36, 32], 6, s + 2);
            fill_quad(&mut img, 3, [244, 242, 238], 6, s + 3);
            for y in 11..16 {
                for x in 3..13 {
                    px_quad(&mut img, 0, x, y, [244, 242, 238]);
                }
            }
            draw_eyes(&mut img, [255, 255, 255], [32, 38, 28]);
            px_quad(&mut img, 0, 7, 13, [24, 24, 28]);
        }
        MobKind::Turtle => {
            fill_quad(&mut img, 0, [82, 166, 74], 8, s);
            fill_quad(&mut img, 1, [54, 118, 48], 10, s + 1);
            for x in 0..16 {
                px_quad(&mut img, 1, x, 0, [196, 178, 112]);
                px_quad(&mut img, 1, x, 15, [196, 178, 112]);
            }
            fill_quad(&mut img, 2, [74, 154, 66], 8, s + 2);
            fill_quad(&mut img, 3, [62, 134, 54], 8, s + 3);
            draw_eyes(&mut img, [255, 255, 255], [22, 22, 26]);
        }
        MobKind::Horse => {            fill_quad(&mut img, 0, [142, 88, 46], 10, s);
            fill_quad(&mut img, 1, [148, 92, 48], 10, s + 1);
            fill_quad(&mut img, 2, [104, 64, 34], 8, s + 2);
            fill_quad(&mut img, 3, [44, 32, 24], 6, s + 3);
            for y in 3..11 {
                px_quad(&mut img, 0, 7, y, [244, 242, 238]);
                px_quad(&mut img, 0, 8, y, [244, 242, 238]);
            }
            draw_eyes(&mut img, [255, 255, 255], [24, 24, 28]);
        }
        MobKind::Wolf => {
            fill_quad(&mut img, 0, [186, 188, 192], 10, s);
            fill_quad(&mut img, 1, [176, 178, 184], 10, s + 1);
            fill_quad(&mut img, 2, [146, 148, 154], 8, s + 2);
            fill_quad(&mut img, 3, [202, 54, 48], 6, s + 3); // collar/snout accent
            draw_eyes(&mut img, [255, 255, 255], [32, 32, 36]);
            for x in 5..11 {
                for y in 10..15 {
                    px_quad(&mut img, 0, x, y, [224, 224, 228]);
                }
            }
            px_quad(&mut img, 0, 7, 11, [24, 24, 28]);
        }
        MobKind::IronGolem => {
            fill_quad(&mut img, 0, [204, 204, 206], 8, s);
            fill_quad(&mut img, 1, [196, 196, 200], 8, s + 1);
            for y in 2..10 {
                px_quad(&mut img, 1, 3, y, [78, 142, 56]);
                px_quad(&mut img, 1, 12, y + 3, [78, 142, 56]);
            }
            fill_quad(&mut img, 2, [168, 168, 174], 8, s + 2);
            fill_quad(&mut img, 3, [186, 186, 190], 8, s + 3);
            draw_eyes(&mut img, [40, 40, 44], [218, 56, 48]);
            for y in 8..14 {
                px_quad(&mut img, 0, 7, y, [168, 142, 134]);
                px_quad(&mut img, 0, 8, y, [168, 142, 134]);
            }
        }
        MobKind::Bee => {
            fill_quad(&mut img, 0, [242, 196, 42], 6, s);
            fill_quad(&mut img, 1, [242, 196, 42], 6, s + 1);
            for y in 0..16 {
                if (y / 4) % 2 == 1 {
                    for x in 0..16 {
                        px_quad(&mut img, 1, x, y, [42, 34, 28]);
                    }
                }
            }
            fill_quad(&mut img, 2, [42, 34, 28], 4, s + 2);
            fill_quad(&mut img, 3, [218, 240, 252], 6, s + 3);
            draw_eyes(&mut img, [32, 32, 36], [110, 210, 240]);
        }
        MobKind::Goat => {
            fill_quad(&mut img, 0, [238, 236, 230], 8, s);
            fill_quad(&mut img, 1, [242, 240, 236], 10, s + 1);
            fill_quad(&mut img, 2, [196, 192, 184], 8, s + 2);
            fill_quad(&mut img, 3, [118, 98, 82], 8, s + 3);
            draw_eyes(&mut img, [238, 218, 96], [24, 24, 28]);
        }
        MobKind::Zombie => {
            fill_quad(&mut img, 0, [96, 154, 78], 10, s);
            fill_quad(&mut img, 1, [54, 152, 166], 10, s + 1);
            fill_quad(&mut img, 2, [48, 58, 148], 8, s + 2);
            fill_quad(&mut img, 3, [88, 144, 72], 8, s + 3);
            for (x, y) in [(3, 6), (4, 6), (11, 6), (12, 6), (3, 7), (4, 7), (11, 7), (12, 7)] {
                px_quad(&mut img, 0, x, y, [24, 28, 24]);
            }
        }
        MobKind::Skeleton => {
            fill_quad(&mut img, 0, [224, 224, 220], 8, s);
            fill_quad(&mut img, 1, [202, 202, 198], 10, s + 1);
            for y in 3..13 {
                if y % 3 == 0 {
                    for x in 3..13 {
                        px_quad(&mut img, 1, x, y, [72, 72, 76]);
                    }
                }
            }
            fill_quad(&mut img, 2, [188, 188, 184], 8, s + 2);
            fill_quad(&mut img, 3, [212, 212, 208], 8, s + 3);
            for y in 6..9 {
                for x in [3, 4, 5, 10, 11, 12] {
                    px_quad(&mut img, 0, x, y, [28, 28, 32]);
                }
            }
            for x in 5..11 {
                px_quad(&mut img, 0, x, 12, [42, 42, 46]);
            }
        }
        MobKind::Creeper => {
            fill_quad(&mut img, 0, [74, 172, 64], 18, s);
            fill_quad(&mut img, 1, [68, 162, 58], 18, s + 1);
            fill_quad(&mut img, 2, [58, 146, 48], 16, s + 2);
            fill_quad(&mut img, 3, [74, 172, 64], 16, s + 3);
            // Iconic Creeper face
            for y in 4..7 {
                for x in [3, 4, 5, 10, 11, 12] {
                    px_quad(&mut img, 0, x, y, [20, 22, 20]);
                }
            }            for y in 7..12 {
                for x in 6..10 {
                    px_quad(&mut img, 0, x, y, [20, 22, 20]);
                }
            }
            for y in 9..14 {
                px_quad(&mut img, 0, 5, y, [20, 22, 20]);
                px_quad(&mut img, 0, 10, y, [20, 22, 20]);
            }
        }
        MobKind::Spider => {
            fill_quad(&mut img, 0, [42, 36, 44], 8, s);
            fill_quad(&mut img, 1, [38, 34, 40], 8, s + 1);
            fill_quad(&mut img, 2, [52, 46, 54], 8, s + 2);
            fill_quad(&mut img, 3, [32, 28, 34], 8, s + 3);
            for (x, y) in [(3, 5), (5, 5), (10, 5), (12, 5), (4, 8), (6, 8), (9, 8), (11, 8)] {
                px_quad(&mut img, 0, x, y, [228, 34, 34]);
            }
        }
        MobKind::Slime => {
            fill_quad(&mut img, 0, [118, 222, 92], 10, s);
            fill_quad(&mut img, 1, [98, 204, 74], 12, s + 1);
            fill_quad(&mut img, 2, [84, 186, 62], 10, s + 2);
            fill_quad(&mut img, 3, [140, 240, 118], 8, s + 3);
            for (x, y) in [(4, 6), (5, 6), (10, 6), (11, 6), (4, 7), (5, 7), (10, 7), (11, 7), (7, 10), (8, 10)] {
                px_quad(&mut img, 0, x, y, [32, 68, 28]);
            }
        }
        MobKind::Husk => {
            fill_quad(&mut img, 0, [174, 152, 108], 12, s);
            fill_quad(&mut img, 1, [142, 122, 86], 12, s + 1);
            fill_quad(&mut img, 2, [118, 98, 68], 10, s + 2);
            fill_quad(&mut img, 3, [164, 142, 98], 10, s + 3);
            draw_eyes(&mut img, [38, 34, 26], [38, 34, 26]);
        }
        MobKind::Stray => {
            fill_quad(&mut img, 0, [156, 178, 186], 10, s);
            fill_quad(&mut img, 1, [82, 106, 118], 10, s + 1);
            fill_quad(&mut img, 2, [114, 134, 144], 8, s + 2);
            fill_quad(&mut img, 3, [186, 218, 232], 8, s + 3);
            draw_eyes(&mut img, [34, 42, 48], [164, 242, 255]);
        }
        MobKind::Drowned => {
            fill_quad(&mut img, 0, [74, 148, 134], 10, s);
            fill_quad(&mut img, 1, [54, 112, 108], 10, s + 1);
            fill_quad(&mut img, 2, [44, 82, 92], 8, s + 2);
            fill_quad(&mut img, 3, [68, 138, 126], 8, s + 3);
            draw_eyes(&mut img, [28, 42, 40], [116, 255, 224]);
        }
    }

    img
}

/// Nearest-neighbour 2x enlargement used to migrate legacy 32x32 mob skins and face sheets.
fn upscale_rgba_2x(source: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * 2 * height * 2 * 4];
    for y in 0..height {
        for x in 0..width {
            let src = (y * width + x) * 4;
            for dy in 0..2 {
                for dx in 0..2 {
                    let dst = (((y * 2 + dy) * (width * 2)) + x * 2 + dx) * 4;
                    out[dst..dst + 4].copy_from_slice(&source[src..src + 4]);
                }
            }
        }
    }
    out
}

/// Adds restrained pixel-art texture to the body/side quadrants without touching
/// the dedicated face quadrant. This runs at load time, so existing skins receive it too.
fn enrich_body_texture(skin: &mut [u8], kind: MobKind) {
    let seed = (kind as u32 + 1).wrapping_mul(0x45d9_f3b);
    for quadrant in 1u8..=3 {
        let qx = (quadrant as usize % 2) * 32;
        let qy = (quadrant as usize / 2) * 32;
        for y in 0..32usize {
            for x in 0..32usize {
                let px = qx + x;
                let py = qy + y;
                let i = (py * MOB_SKIN_SIZE + px) * 4;
                let mut h = (x as u32).wrapping_mul(374_761_393)
                    ^ (y as u32).wrapping_mul(668_265_263)
                    ^ seed
                    ^ (quadrant as u32).wrapping_mul(0x27d4_eb2d);
                h ^= h >> 15;
                h = h.wrapping_mul(0x85eb_ca6b);
                h ^= h >> 13;

                // Small clustered pixel highlights/shadows add material definition
                // while preserving each mob's original palette.
                let shade = match h % 11 {
                    0 => 15,
                    1 => -13,
                    2 => 9,
                    3 => -8,
                    _ => 0,
                };                if shade != 0 {
                    for channel in 0..3 {
                        skin[i + channel] =
                            (skin[i + channel] as i16 + shade).clamp(0, 255) as u8;
                    }
                }

                // A few tiny 2x2 marks give fur, wool, scales and worn-cloth
                // surfaces a readable pixel texture instead of flat noise.
                if h % 29 == 0 && x < 31 && y < 31 {
                    let delta = if h & 0x100 != 0 { 18i16 } else { -16i16 };
                    for oy in 0..2 {
                        for ox in 0..2 {
                            let j = ((qy + y + oy) * MOB_SKIN_SIZE + qx + x + ox) * 4;
                            for channel in 0..3 {
                                skin[j + channel] =
                                    (skin[j + channel] as i16 + delta).clamp(0, 255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Loads the single 80x64 face sheet (20 tiles, in `ALL_MOBS` order), overlays each
/// 32x32 portrait onto the front/head quadrant, then packs the mob skins into the GPU atlas.
pub fn create_mob_atlas_texture(ctx: &mut dyn RenderingBackend) -> TextureId {
    let atlas_w = MOB_ATLAS_COLS * MOB_SKIN_SIZE;
    let atlas_h = MOB_ATLAS_ROWS * MOB_SKIN_SIZE;
    let mut atlas = vec![0u8; atlas_w * atlas_h * 4];
    let face_atlas_pixels = read_rgba_png(Path::new("assets/textures/mobs/faces_atlas.png"))
        .ok()
        .and_then(|(w, h, pixels)| {
            if w == 160 && h == 128 {
                Some(pixels)
            } else if w == 80 && h == 64 {
                Some(upscale_rgba_2x(&pixels, 80, 64))
            } else {
                None
            }
        });

    for (idx, &kind) in ALL_MOBS.iter().enumerate() {
        let path_str = format!("assets/textures/mobs/{}.png", kind.slug());
        let path = Path::new(&path_str);

        let mut skin = if path.exists() {
            match read_rgba_png(path) {
                Ok((w, h, px)) if w == MOB_SKIN_SIZE as u32 && h == MOB_SKIN_SIZE as u32 => px,
                Ok((w, h, px)) if w == 32 && h == 32 => upscale_rgba_2x(&px, 32, 32),
                _ => upscale_rgba_2x(&build_mob_skin_png(kind), 32, 32),
            }
        } else {
            upscale_rgba_2x(&build_mob_skin_png(kind), 32, 32)
        };

        // Enrich the body, side and accent quadrants; leave the face quadrant untouched.
        enrich_body_texture(&mut skin, kind);

        // The head/front face is the top-left 32x32 quadrant of each 64x64 skin.
        if let Some(face_pixels) = face_atlas_pixels.as_ref() {
            let face_col = idx % MOB_ATLAS_COLS;
            let face_row = idx / MOB_ATLAS_COLS;
            for y in 0..32 {
                for x in 0..32 {
                    let src = ((face_row * 32 + y) * 160 + face_col * 32 + x) * 4;
                    let dst = (y * MOB_SKIN_SIZE + x) * 4;
                    skin[dst..dst + 4].copy_from_slice(&face_pixels[src..src + 4]);
                }
            }
        }

        let col = idx % MOB_ATLAS_COLS;
        let row = idx / MOB_ATLAS_COLS;
        for y in 0..MOB_SKIN_SIZE {
            let src_off = y * MOB_SKIN_SIZE * 4;
            let dst_x = col * MOB_SKIN_SIZE;
            let dst_y = row * MOB_SKIN_SIZE + y;
            let dst_off = (dst_y * atlas_w + dst_x) * 4;
            atlas[dst_off..dst_off + MOB_SKIN_SIZE * 4]
                .copy_from_slice(&skin[src_off..src_off + MOB_SKIN_SIZE * 4]);
        }
    }

    ctx.new_texture_from_data_and_format(
        &atlas,
        TextureParams {
            format: TextureFormat::RGBA8,
            wrap: TextureWrap::Clamp,
            min_filter: FilterMode::Nearest,
            mag_filter: FilterMode::Nearest,
            mipmap_filter: MipmapFilterMode::None,
            width: atlas_w as u32,
            height: atlas_h as u32,
            allocate_mipmaps: false,
            sample_count: 1,
            ..Default::default()
        },    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::ChunkColumn;

    fn flat_world() -> World {
        let mut w = World::new(std::env::temp_dir().join("rc_mobs_test"));
        w.chunks.clear();
        for cz in -1..=1 {
            for cx in -1..=1 {
                let mut col = ChunkColumn::empty(cx, cz);
                for z in 0..16 {
                    for x in 0..16 {
                        for y in 0..=10 {
                            col.set_block(x, y, z, if y == 10 { BlockId::Grass } else { BlockId::Stone });
                        }
                    }
                }
                col.recompute_lighting();
                w.chunks.insert((cx, cz), col);
            }
        }
        w
    }

    fn step(m: &mut Mob, w: &World, p: [f32; 3], day: bool, secs: f32) -> f32 {
        let mut rng = Rng::new(7);
        let mut dmg = 0.0;
        let mut t = 0.0;
        while t < secs {
            if let Some(a) = m.update(1.0 / 30.0, w, p, &mut rng, day) {
                dmg += a.damage;
            }
            t += 1.0 / 30.0;
        }
        dmg
    }

    #[test]
    fn cube_faces_wind_outward() {
        let (v, i) = cube_mesh();
        for tri in i.chunks_exact(3) {
            let (a, b, c) = (v[tri[0] as usize].pos, v[tri[1] as usize].pos, v[tri[2] as usize].pos);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let dot = n[0] * a[0] + n[1] * a[1] + n[2] * a[2];
            assert!(dot > 0.0, "inward triangle {a:?} {b:?} {c:?}");
        }
    }

    #[test]
    fn twenty_mobs_have_unique_png_skins() {
        assert_eq!(ALL_MOBS.len(), 20);
        for &kind in &ALL_MOBS {
            let path = Path::new("assets/textures/mobs").join(format!("{}.png", kind.slug()));
            let px = build_mob_skin_png(kind);
            write_rgba_png(&path, SOURCE_MOB_SKIN_SIZE as u32, SOURCE_MOB_SKIN_SIZE as u32, &px).expect("write mob png");
            let (w, h, read_px) = read_rgba_png(&path).expect("read mob png");
            assert_eq!((w, h), (SOURCE_MOB_SKIN_SIZE as u32, SOURCE_MOB_SKIN_SIZE as u32));
            assert_eq!(read_px, px);
        }
    }

    #[test]
    fn pig_lands_and_stays_on_ground() {
        let w = flat_world();
        let mut pig = Mob::new(MobKind::Pig, [5.5, 14.0, 5.5], 0.0);
        step(&mut pig, &w, [0.0, 11.0, 0.0], true, 1.5);
        assert!((pig.pos[1] - 11.0).abs() < 0.05, "y = {}", pig.pos[1]);
    }

    #[test]
    fn zombie_chases_and_attacks() {
        let w = flat_world();
        let mut z = Mob::new(MobKind::Zombie, [5.5, 11.0, 5.5], 0.0);
        let dmg = step(&mut z, &w, [5.5, 11.0, 11.5], false, 3.0);
        assert!(z.pos[2] > 8.5, "did not chase: z = {}", z.pos[2]);
        assert!(dmg > 0.0, "did not attack");
    }

    #[test]
    fn creeper_fuses_and_explodes() {
        let w = flat_world();
        let mut c = Mob::new(MobKind::Creeper, [5.5, 11.0, 5.5], 0.0);
        let dmg = step(&mut c, &w, [5.5, 11.0, 6.5], false, 2.0);
        assert!(c.exploded, "creeper should have exploded");
        assert!(dmg >= 5.0);
    }

    #[test]
    fn zombie_hops_over_one_block_step() {
        let mut w = flat_world();        for x in 0..16 {
            w.set_block(x, 11, 8, BlockId::Stone);
        }
        let mut z = Mob::new(MobKind::Zombie, [5.5, 11.0, 6.5], 0.0);
        step(&mut z, &w, [5.5, 11.0, 11.5], false, 3.0);
        assert!(z.pos[2] > 9.0, "stuck on 1-block wall: z = {}", z.pos[2]);
    }

    #[test]
    fn zombie_burns_in_daylight_but_not_at_night() {
        let w = flat_world();
        let mut z_day = Mob::new(MobKind::Zombie, [5.5, 11.0, 5.5], 0.0);
        let mut husk_day = Mob::new(MobKind::Husk, [5.5, 11.0, 5.5], 0.0);
        let mut z_night = Mob::new(MobKind::Zombie, [5.5, 11.0, 5.5], 0.0);
        step(&mut z_day, &w, [5.5, 11.0, 30.0], true, 6.0);
        step(&mut husk_day, &w, [5.5, 11.0, 30.0], true, 6.0);
        step(&mut z_night, &w, [5.5, 11.0, 30.0], false, 6.0);
        assert!(z_day.hp < MobKind::Zombie.max_hp());
        assert_eq!(husk_day.hp, MobKind::Husk.max_hp());
        assert_eq!(z_night.hp, MobKind::Zombie.max_hp());
    }

    #[test]
    fn spawns_zombies_at_night_on_valid_ground_and_respects_cap() {
        let w = flat_world();
        let mut mobs = Mobs::new(123);
        for _ in 0..60 {
            mobs.update(1.5, &w, [0.5, 11.0, 0.5], true, false);
        }
        let hostiles = mobs.list.iter().filter(|m| m.kind.is_hostile()).count();
        assert!(hostiles > 0 && hostiles <= MAX_HOSTILE, "hostiles = {hostiles}");
        for m in &mobs.list {
            assert!((m.pos[1] - 11.0).abs() < 0.5, "spawned off ground: {}", m.pos[1]);
        }
    }

    #[test]
    fn ray_hits_nearest_mob_and_damage_kills() {
        let mut mobs = Mobs::new(1);
        mobs.list.push(Mob::new(MobKind::Pig, [0.0, 0.0, 3.0], 0.0));
        mobs.list.push(Mob::new(MobKind::Zombie, [0.0, 0.0, 2.0], 0.0));
        let (idx, _) = mobs.raycast([0.0, 0.8, 0.0], [0.0, 0.0, 1.0], 4.0).unwrap();
        assert_eq!(mobs.list[idx].kind, MobKind::Zombie);
        let max_hp = MobKind::Zombie.max_hp();
        assert!(mobs.damage(idx, max_hp - 1.0, [0.0, 0.8, 0.0]).is_none());
        assert_eq!(mobs.damage(idx, 2.0, [0.0, 0.8, 0.0]), Some(MobKind::Zombie));
        assert_eq!(mobs.list.len(), 1);
    }
}