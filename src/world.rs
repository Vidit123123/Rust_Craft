use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use glam::Vec3;

use crate::block::{BlockId, ChunkVertex, Face};
use crate::noise::{Biome, SEA_LEVEL, WORLD_SEED, hash2i, noise2, noise3, sample_column_climate};
use crate::storage::{CHUNK_HEIGHT, CHUNK_VOXELS, CHUNK_WIDTH, WorldStorage};

pub const CHUNK_SIZE: i32 = 16;
pub const SUBCHUNK_SIZE: i32 = 16;
pub const SUBCHUNKS_PER_COL: usize = CHUNK_HEIGHT / 16; // 8 (y = 0..128)
pub const REACH_DISTANCE: f32 = 5.5;

#[inline]
fn sub_idx(x: usize, y: usize, z: usize) -> usize {
    (y << 8) | (z << 4) | x
}

#[derive(Clone)]
pub enum SubChunkData {
    Uniform(BlockId),
    Dense(Box<[BlockId; 4096]>),
}

impl SubChunkData {
    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        match self {
            Self::Uniform(b) => *b,
            Self::Dense(arr) => arr[sub_idx(x, y, z)],
        }
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, block: BlockId) {
        match self {
            Self::Uniform(curr) => {
                if *curr == block {
                    return;
                }
                let mut arr = Box::new([*curr; 4096]);
                arr[sub_idx(x, y, z)] = block;
                *self = Self::Dense(arr);
            }
            Self::Dense(arr) => {
                arr[sub_idx(x, y, z)] = block;
            }
        }
    }

    pub fn compact(&mut self) {
        if let Self::Dense(arr) = self {
            let first = arr[0];
            if arr.iter().all(|&b| b == first) {
                *self = Self::Uniform(first);
            }
        }
    }

    #[inline]
    pub fn is_all_air(&self) -> bool {
        matches!(self, Self::Uniform(BlockId::Air))
    }
}

#[derive(Clone)]
pub enum LightSubChunk {
    Uniform(u8),
    Dense(Box<[u8; 4096]>),
}

impl LightSubChunk {
    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        match self {
            Self::Uniform(v) => *v,
            Self::Dense(arr) => arr[sub_idx(x, y, z)],
        }
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, val: u8) {
        match self {
            Self::Uniform(curr) => {
                if *curr == val {
                    return;
                }
                let mut arr = Box::new([*curr; 4096]);
                arr[sub_idx(x, y, z)] = val;
                *self = Self::Dense(arr);
            }
            Self::Dense(arr) => {
                arr[sub_idx(x, y, z)] = val;
            }
        }
    }
}

pub struct ChunkColumn {
    pub cx: i32,
    pub cz: i32,
    pub subchunks: [SubChunkData; SUBCHUNKS_PER_COL],
    pub lights: [LightSubChunk; SUBCHUNKS_PER_COL],
    pub modified: bool,
    pub dirty_mask: u8,
}

impl ChunkColumn {
    pub fn empty(cx: i32, cz: i32) -> Self {
        Self {
            cx,
            cz,
            subchunks: std::array::from_fn(|_| SubChunkData::Uniform(BlockId::Air)),
            lights: std::array::from_fn(|_| LightSubChunk::Uniform(0x0F)), // sky=15, block=0
            modified: false,
            dirty_mask: 0xFF,
        }
    }

    #[inline]
    pub fn get_block(&self, lx: usize, y: usize, lz: usize) -> BlockId {
        let sy = y >> 4;
        self.subchunks[sy].get(lx, y & 15, lz)
    }

    #[inline]
    pub fn set_block(&mut self, lx: usize, y: usize, lz: usize, block: BlockId) {
        let sy = y >> 4;
        self.subchunks[sy].set(lx, y & 15, lz, block);
        self.dirty_mask |= 1 << sy;
        if (y & 15) == 0 && sy > 0 {
            self.dirty_mask |= 1 << (sy - 1);
        } else if (y & 15) == 15 && sy + 1 < SUBCHUNKS_PER_COL {
            self.dirty_mask |= 1 << (sy + 1);
        }
    }

    #[inline]
    pub fn get_light(&self, lx: usize, y: usize, lz: usize) -> (u8, u8) {
        let sy = y >> 4;
        let packed = self.lights[sy].get(lx, y & 15, lz);
        (packed & 0x0F, (packed >> 4) & 0x0F)
    }

    #[inline]
    pub fn set_light(&mut self, lx: usize, y: usize, lz: usize, sky: u8, block: u8) {
        let sy = y >> 4;
        let packed = (sky & 0x0F) | ((block & 0x0F) << 4);
        self.lights[sy].set(lx, y & 15, lz, packed);
    }

    pub fn to_flat_blocks(&self) -> Vec<BlockId> {
        let mut flat = vec![BlockId::Air; CHUNK_VOXELS];
        for y in 0..CHUNK_HEIGHT {
            for z in 0..16 {
                for x in 0..16 {
                    flat[y * 256 + z * 16 + x] = self.get_block(x, y, z);
                }
            }
        }
        flat
    }

    pub fn from_flat_blocks(cx: i32, cz: i32, flat: &[BlockId], modified: bool) -> Self {
        let mut col = Self::empty(cx, cz);
        col.modified = modified;
        for sy in 0..SUBCHUNKS_PER_COL {
            let y_base = sy * 16;
            let first = flat[y_base * 256];
            let mut uniform = true;
            'check: for ly in 0..16 {
                let row_off = (y_base + ly) * 256;
                for i in 0..256 {
                    if flat[row_off + i] != first {
                        uniform = false;
                        break 'check;
                    }
                }
            }
            if uniform {
                col.subchunks[sy] = SubChunkData::Uniform(first);
            } else {
                let mut arr = Box::new([BlockId::Air; 4096]);
                for ly in 0..16 {
                    let y = y_base + ly;
                    for lz in 0..16 {
                        for lx in 0..16 {
                            arr[sub_idx(lx, ly, lz)] = flat[y * 256 + lz * 16 + lx];
                        }
                    }
                }
                col.subchunks[sy] = SubChunkData::Dense(arr);
            }
        }
        col.recompute_lighting();
        col
    }

    /// Recomputes column skylight + local glowstone floodlight cleanly.
    pub fn recompute_lighting(&mut self) {
        let mut sources: VecDeque<(usize, usize, usize, u8)> = VecDeque::new();

        for lz in 0..16 {
            for lx in 0..16 {
                let mut sky: u8 = 15;
                for y in (0..CHUNK_HEIGHT).rev() {
                    let b = self.get_block(lx, y, lz);
                    let att = b.light_attenuation();
                    if att >= 15 {
                        sky = 0;
                    } else if att > 0 {
                        sky = sky.saturating_sub(att);
                    }
                    let emit = b.light_emission();
                    if emit > 0 {
                        sources.push_back((lx, y, lz, emit));
                    }
                    self.set_light(lx, y, lz, sky, emit);
                }
            }
        }

        // Propagate glowstone blocklight inside column.
        while let Some((x, y, z, lvl)) = sources.pop_front() {
            if lvl <= 1 {
                continue;
            }
            let next_lvl = lvl - 1;
            let neighbors = [
                (x.wrapping_sub(1), y, z),
                (x + 1, y, z),
                (x, y.wrapping_sub(1), z),
                (x, y + 1, z),
                (x, y, z.wrapping_sub(1)),
                (x, y, z + 1),
            ];
            for (nx, ny, nz) in neighbors {
                if nx < 16 && nz < 16 && ny < CHUNK_HEIGHT {
                    let b = self.get_block(nx, ny, nz);
                    if !b.is_opaque() {
                        let (cur_sky, cur_blk) = self.get_light(nx, ny, nz);
                        if cur_blk < next_lvl {
                            self.set_light(nx, ny, nz, cur_sky, next_lvl);
                            sources.push_back((nx, ny, nz, next_lvl));
                        }
                    }
                }
            }
        }

        // 2-pass local skylight horizontal bleed for natural cave entrance gradients.
        for _ in 0..2 {
            for y in 0..CHUNK_HEIGHT {
                for lz in 0..16 {
                    for lx in 0..16 {
                        let b = self.get_block(lx, y, lz);
                        if b.is_opaque() {
                            continue;
                        }
                        let (mut sky, blk) = self.get_light(lx, y, lz);
                        let mut best = sky;
                        if lx > 0 {
                            best = best.max(self.get_light(lx - 1, y, lz).0.saturating_sub(2));
                        }
                        if lx < 15 {
                            best = best.max(self.get_light(lx + 1, y, lz).0.saturating_sub(2));
                        }
                        if lz > 0 {
                            best = best.max(self.get_light(lx, y, lz - 1).0.saturating_sub(2));
                        }
                        if lz < 15 {
                            best = best.max(self.get_light(lx, y, lz + 1).0.saturating_sub(2));
                        }
                        if y + 1 < CHUNK_HEIGHT {
                            best = best.max(self.get_light(lx, y + 1, lz).0.saturating_sub(2));
                        }
                        if best > sky {
                            sky = best;
                            self.set_light(lx, y, lz, sky, blk);
                        }
                    }
                }
            }
        }
    }
}

// Cave and ravine carving is evaluated in world coordinates so neighbouring
// chunks produce exactly matching tunnel walls at their shared borders.
#[inline]
fn cave_carves(wx: i32, y: i32, wz: i32) -> bool {
    if y < 4 {
        return false;
    }

    let x = wx as f32;
    let fy = y as f32;
    let z = wz as f32;

    // Narrow, winding tunnels joined by occasional wider chambers.
    let tunnels = noise3(x * 0.032, fy * 0.045, z * 0.032, WORLD_SEED + 0x401)
        + 0.42 * noise3(x * 0.067, fy * 0.075, z * 0.067, WORLD_SEED + 0x417);
    let chambers = noise3(x * 0.018, fy * 0.025, z * 0.018, WORLD_SEED + 0x42B);
    tunnels > 0.48 || (tunnels > 0.28 && chambers > 0.38)
}

#[inline]
fn ravine_carves(wx: i32, y: i32, wz: i32, surface_y: i32) -> bool {
    // A sparse grid gives each ravine a stable anchor, direction, length and width.
    const CELL: i32 = 176;
    let cell_x = wx.div_euclid(CELL);
    let cell_z = wz.div_euclid(CELL);

    for cz in (cell_z - 1)..=(cell_z + 1) {
        for cx in (cell_x - 1)..=(cell_x + 1) {
            let h = hash2i(cx, cz, WORLD_SEED + 0x51A7);
            if h % 5 != 0 {
                continue;
            }

            let anchor_x = cx * CELL + 24 + (h % 128) as i32;
            let anchor_z = cz * CELL + 24 + ((h >> 8) % 128) as i32;
            let angle = ((h >> 16) as f32 / 65535.0) * std::f32::consts::TAU;
            let (dx, dz) = (angle.cos(), angle.sin());
            let (px, pz) = ((wx - anchor_x) as f32, (wz - anchor_z) as f32);
            let along = px * dx + pz * dz;
            let across = -px * dz + pz * dx;
            let length = 54.0 + ((h >> 4) % 70) as f32;
            if along.abs() > length {
                continue;
            }

            // Gentle bends and rough edges keep ravines from looking ruler-straight.
            let bend = noise2(along * 0.018 + cx as f32, cz as f32 + along * 0.011,
                              WORLD_SEED + 0x52B9) * 5.0;
            let width = 2.5 + ((h >> 12) % 5) as f32 + noise2(
                wx as f32 * 0.045, wz as f32 * 0.045, WORLD_SEED + 0x531D
            ) * 1.4;
            if (across - bend).abs() > width {
                continue;
            }

            let depth = 15 + ((h >> 20) % 19) as i32;
            let floor_y = (surface_y - depth).max(5);
            let edge = ((across - bend).abs() / width).clamp(0.0, 1.0);
            let ravine_floor = floor_y + (edge * 4.0) as i32;
            if y >= ravine_floor && y < surface_y - 1 {
                return true;
            }
        }
    }
    false
}

pub fn generate_chunk_column(cx: i32, cz: i32) -> ChunkColumn {
    let mut col = ChunkColumn::empty(cx, cz);

    for lz in 0..16 {
        for lx in 0..16 {
            let wx = cx * CHUNK_WIDTH as i32 + lx as i32;
            let wz = cz * CHUNK_WIDTH as i32 + lz as i32;
            let (surf_y, biome) = sample_column_climate(wx, wz, WORLD_SEED);

            for y in 0..=surf_y.max(SEA_LEVEL) {
                if y == 0 || (y <= 2 && hash2i(wx + y * 13, wz - y * 7, WORLD_SEED) % 3 == 0) {
                    col.set_block(lx, y as usize, lz, BlockId::Bedrock);
                    continue;
                }

                if y > surf_y {
                    if y <= SEA_LEVEL {
                        let b = if biome == Biome::Mountains && y == SEA_LEVEL {
                            BlockId::Ice
                        } else {
                            BlockId::Water
                        };
                        col.set_block(lx, y as usize, lz, b);
                    }
                    continue;
                }

                // Keep a protective roof over ocean floors. Caves stay underground,
                // while ravines break through the surface and expose their walls.
                if !(surf_y <= SEA_LEVEL && y >= surf_y - 4) {
                    if (y < surf_y - 1 && cave_carves(wx, y, wz))
                        || ravine_carves(wx, y, wz, surf_y)
                    {
                        continue;
                    }
                }

                let block = if y == surf_y {
                    let h_surf = hash2i(wx * 19, wz * 23, WORLD_SEED + 555);
                    match biome {
                        Biome::Desert => BlockId::Sand,
                        Biome::Ocean => {
                            if h_surf % 14 == 0 {
                                BlockId::Clay
                            } else {
                                BlockId::Sand
                            }
                        }
                        Biome::Mountains => {
                            if y >= 54 {
                                BlockId::Snow
                            } else if y >= 42 {
                                BlockId::Stone
                            } else {
                                BlockId::Grass
                            }
                        }
                        Biome::Plains | Biome::Forest => {
                            if y <= SEA_LEVEL + 1 {
                                if h_surf % 18 == 0 {
                                    BlockId::Clay
                                } else {
                                    BlockId::Sand
                                }
                            } else {
                                BlockId::Grass
                            }
                        }
                    }
                } else if y >= surf_y - 3 {
                    match biome {
                        Biome::Desert | Biome::Ocean => BlockId::Sand,
                        Biome::Mountains if y >= 40 => BlockId::Stone,
                        _ => {
                            if surf_y <= SEA_LEVEL + 1 {
                                BlockId::Sand
                            } else {
                                BlockId::Dirt
                            }
                        }
                    }
                } else {
                    // Underground stone + ores + gravel pockets.
                    let h = hash2i(wx * 31 + y * 17, wz * 29 - y * 11, WORLD_SEED + 999);
                    if y <= 14 && h % 95 == 0 {
                        BlockId::DiamondOre
                    } else if y <= 28 && h % 70 == 0 {
                        BlockId::GoldOre
                    } else if y <= 50 && h % 42 == 0 {
                        BlockId::IronOre
                    } else if y <= 70 && h % 26 == 0 {
                        BlockId::CoalOre
                    } else if y <= 34 && h % 83 == 0 {
                        BlockId::TinOre
                    } else if y <= 24 && h % 97 == 0 {
                        BlockId::SilverOre
                    } else if y <= 18 && h % 113 == 0 {
                        BlockId::LapisOre
                    } else if y <= 20 && h % 127 == 0 {
                        BlockId::RedstoneOre
                    } else if y <= 12 && h % 149 == 0 {
                        BlockId::EmeraldOre
                    } else if y <= 24 && h % 45 == 0 {
                        BlockId::Gravel
                    } else {
                        BlockId::Stone
                    }
                };

                col.set_block(lx, y as usize, lz, block);
            }
        }
    }

    // Deterministic trees & cacti checking anchor cells [-2..18] so canopies cross borders cleanly.
    for az in -2..18 {
        for ax in -2..18 {
            let awx = cx * 16 + ax;
            let awz = cz * 16 + az;
            let (base_y, biome) = sample_column_climate(awx, awz, WORLD_SEED);
            if base_y <= SEA_LEVEL + 1 || base_y >= 52 {
                continue;
            }
            let h = hash2i(awx, awz, WORLD_SEED + 777);

            match biome {
                Biome::Desert => {
                    if h % 120 == 0 && ax >= 0 && ax < 16 && az >= 0 && az < 16 {
                        let cactus_h = 2 + (h % 3) as i32;
                        for dy in 1..=cactus_h {
                            let ty = base_y + dy;
                            if (ty as usize) < CHUNK_HEIGHT {
                                col.set_block(ax as usize, ty as usize, az as usize, BlockId::Cactus);
                            }
                        }
                    }
                }
                Biome::Forest | Biome::Plains => {
                    if h % 430 == 0 && (0..16).contains(&ax) && (0..16).contains(&az) {
                        let ty = base_y + 1;
                        if (ty as usize) < CHUNK_HEIGHT
                            && col.get_block(ax as usize, ty as usize, az as usize) == BlockId::Air
                        {
                            let fruit = if (h / 430) % 2 == 0 {
                                BlockId::Pumpkin
                            } else {
                                BlockId::Melon
                            };
                            col.set_block(ax as usize, ty as usize, az as usize, fruit);
                        }
                        continue;
                    }
                    let freq = if biome == Biome::Forest { 48 } else { 180 };
                    if h % freq != 0 {
                        continue;
                    }
                    // Keep trees spaced apart deterministically.
                    if (awx.rem_euclid(3) != 1) || (awz.rem_euclid(3) != 1) {
                        continue;
                    }
                    let variant = (h / freq) % 6;
                    let (log_block, leaf_block) = if base_y >= 36 {
                        (BlockId::SpruceLog, BlockId::SpruceLeaves)
                    } else if variant == 0 {
                        (BlockId::BirchLog, BlockId::BirchLeaves)
                    } else {
                        (BlockId::OakLog, BlockId::OakLeaves)
                    };
                    let trunk_h = 4 + ((h / 13) % 2) as i32;

                    // Canopy leaves
                    for dy in (trunk_h - 1)..=(trunk_h + 2) {
                        let rad: i32 = if dy >= trunk_h + 1 { 1 } else { 2 };
                        for dz in -rad..=rad {
                            for dx in -rad..=rad {
                                if dx.abs() == rad && dz.abs() == rad && (dy == trunk_h + 2 || (dx + dz + dy) % 2 == 0) {
                                    continue;
                                }
                                let lx = ax + dx;
                                let lz = az + dz;
                                let ty = base_y + dy;
                                if (0..16).contains(&lx)
                                    && (0..16).contains(&lz)
                                    && (0..CHUNK_HEIGHT as i32).contains(&ty)
                                    && col.get_block(lx as usize, ty as usize, lz as usize) == BlockId::Air
                                {
                                    col.set_block(lx as usize, ty as usize, lz as usize, leaf_block);
                                }
                            }
                        }
                    }

                    // Trunk
                    if (0..16).contains(&ax) && (0..16).contains(&az) {
                        for dy in 1..=trunk_h {
                            let ty = base_y + dy;
                            if (ty as usize) < CHUNK_HEIGHT {
                                col.set_block(ax as usize, ty as usize, az as usize, log_block);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // Generate deterministic structures after terrain and vegetation.
    crate::structures::generate_in_column(&mut col, cx, cz);

    for sub in &mut col.subchunks {
        sub.compact();
    }
    col.recompute_lighting();
    col.dirty_mask = 0xFF;
    col
}

pub struct SubChunkMeshData {
    pub opaque_vertices: Vec<ChunkVertex>,
    pub opaque_indices: Vec<u16>,
    pub trans_vertices: Vec<ChunkVertex>,
    pub trans_indices: Vec<u16>,
}

pub struct RaycastHit {
    pub block: (i32, i32, i32),
    pub adjacent: (i32, i32, i32),
    pub hit_block: BlockId,
}

enum WorkerRequest {
    LoadOrGenerate { cx: i32, cz: i32 },
}

pub struct WorkerResponse {
    pub column: ChunkColumn,
}

pub struct World {
    pub chunks: crate::fasthash::FastMap<(i32, i32), ChunkColumn>,
    pub storage: WorldStorage,
    pending_gen: HashSet<(i32, i32)>,
    req_tx: Sender<WorkerRequest>,
    res_rx: Receiver<WorkerResponse>,
    /// While `Some`, `set_block` skips per-edit relighting and only records which columns
    /// were touched; `end_batch` relights each of them once.
    batch: Option<HashSet<(i32, i32)>>,
}

impl World {
    pub fn new(save_dir: PathBuf) -> Self {
        Self::new_at(save_dir, 0, 0)
    }

    pub fn new_at(save_dir: PathBuf, center_cx: i32, center_cz: i32) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<WorkerRequest>();
        let (res_tx, res_rx) = mpsc::channel::<WorkerResponse>();
        let worker_storage = WorldStorage::new(&save_dir);

        thread::Builder::new()
            .name("rustcraft-worldgen".into())
            .spawn(move || {
                while let Ok(req) = req_rx.recv() {
                    match req {
                        WorkerRequest::LoadOrGenerate { cx, cz } => {
                            let column = if let Some(flat) = worker_storage.load_chunk(cx, cz) {
                                ChunkColumn::from_flat_blocks(cx, cz, &flat, false)
                            } else {
                                generate_chunk_column(cx, cz)
                            };
                            if res_tx.send(WorkerResponse { column }).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .expect("failed to spawn worldgen worker");

        let mut world = Self {
            chunks: Default::default(),
            storage: WorldStorage::new(save_dir),
            pending_gen: HashSet::new(),
            req_tx,
            res_rx,
            batch: None,
        };

        // Synchronously generate immediate 3x3 spawn area so player spawns standing on terrain.
        for cz in (center_cz - 1)..=(center_cz + 1) {
            for cx in (center_cx - 1)..=(center_cx + 1) {
                let col = if let Some(flat) = world.storage.load_chunk(cx, cz) {
                    ChunkColumn::from_flat_blocks(cx, cz, &flat, false)
                } else {
                    generate_chunk_column(cx, cz)
                };
                world.chunks.insert((cx, cz), col);
            }
        }

        world
    }

    pub fn spawn_height(&self, wx: i32, wz: i32) -> f32 {
        for y in (1..CHUNK_HEIGHT as i32).rev() {
            let b = self.get_block(wx, y, wz);
            if b.is_solid() {
                return y as f32 + 1.01;
            }
        }
        (SEA_LEVEL + 4) as f32
    }

    pub fn request_chunks_around(&mut self, player_pos: Vec3, render_dist: i32) -> Vec<(i32, i32)> {
        let pcx = (player_pos.x.floor() as i32).div_euclid(CHUNK_SIZE);
        let pcz = (player_pos.z.floor() as i32).div_euclid(CHUNK_SIZE);

        // Drain completed worker chunks.
        while let Ok(resp) = self.res_rx.try_recv() {
            let key = (resp.column.cx, resp.column.cz);
            self.pending_gen.remove(&key);
            self.chunks.insert(key, resp.column);
            // Mark adjacent chunks dirty so border faces cull/open cleanly.
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                if let Some(neigh) = self.chunks.get_mut(&(key.0 + dx, key.1 + dz)) {
                    neigh.dirty_mask = 0xFF;
                }
            }
        }

        // Queue missing chunks sorted closest-first.
        let mut missing = Vec::new();
        for dz in -render_dist..=render_dist {
            for dx in -render_dist..=render_dist {
                if dx * dx + dz * dz > render_dist * render_dist + 2 {
                    continue;
                }
                let key = (pcx + dx, pcz + dz);
                if !self.chunks.contains_key(&key) && !self.pending_gen.contains(&key) {
                    missing.push((dx * dx + dz * dz, key));
                }
            }
        }
        missing.sort_by_key(|m| m.0);
        for (_, key) in missing.into_iter().take(16) {
            self.pending_gen.insert(key);
            let _ = self.req_tx.send(WorkerRequest::LoadOrGenerate {
                cx: key.0,
                cz: key.1,
            });
        }

        // Unload distant chunks (saving modified ones to region files).
        let unload_r2 = (render_dist + 2) * (render_dist + 2);
        let mut to_unload = Vec::new();
        for &(cx, cz) in self.chunks.keys() {
            let dx = cx - pcx;
            let dz = cz - pcz;
            if dx * dx + dz * dz > unload_r2 {
                to_unload.push((cx, cz));
            }
        }

        if !to_unload.is_empty() {
            let mut save_batch: Vec<(i32, i32, Vec<BlockId>)> = Vec::new();
            for &key in &to_unload {
                if let Some(col) = self.chunks.remove(&key) {
                    if col.modified {
                        save_batch.push((col.cx, col.cz, col.to_flat_blocks()));
                    }
                }
            }
            if !save_batch.is_empty() {
                self.storage
                    .save_chunks(save_batch.iter().map(|(cx, cz, v)| (*cx, *cz, v.as_slice())));
            }
        }

        to_unload
    }

    pub fn save_all_modified(&mut self) -> usize {
        let mut batch: Vec<(i32, i32, Vec<BlockId>)> = Vec::new();
        for col in self.chunks.values_mut() {
            if col.modified {
                batch.push((col.cx, col.cz, col.to_flat_blocks()));
                col.modified = false;
            }
        }
        let count = batch.len();
        if count > 0 {
            self.storage
                .save_chunks(batch.iter().map(|(cx, cz, v)| (*cx, *cz, v.as_slice())));
        }
        count
    }

    #[inline]
    pub fn get_block(&self, wx: i32, wy: i32, wz: i32) -> BlockId {
        if !(0..CHUNK_HEIGHT as i32).contains(&wy) {
            return BlockId::Air;
        }
        let cx = wx.div_euclid(CHUNK_SIZE);
        let cz = wz.div_euclid(CHUNK_SIZE);
        let Some(col) = self.chunks.get(&(cx, cz)) else {
            return BlockId::Air;
        };
        col.get_block(
            wx.rem_euclid(CHUNK_SIZE) as usize,
            wy as usize,
            wz.rem_euclid(CHUNK_SIZE) as usize,
        )
    }

    #[inline]
    pub fn is_solid(&self, wx: i32, wy: i32, wz: i32) -> bool {
        self.get_block(wx, wy, wz).is_solid()
    }

    #[inline]
    pub fn get_light(&self, wx: i32, wy: i32, wz: i32) -> (u8, u8) {
        if wy >= CHUNK_HEIGHT as i32 {
            return (15, 0);
        }
        if wy < 0 {
            return (0, 0);
        }
        let cx = wx.div_euclid(CHUNK_SIZE);
        let cz = wz.div_euclid(CHUNK_SIZE);
        let Some(col) = self.chunks.get(&(cx, cz)) else {
            return (15, 0);
        };
        col.get_light(
            wx.rem_euclid(CHUNK_SIZE) as usize,
            wy as usize,
            wz.rem_euclid(CHUNK_SIZE) as usize,
        )
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: BlockId) -> bool {
        if !(0..CHUNK_HEIGHT as i32).contains(&wy) {
            return false;
        }
        let cx = wx.div_euclid(CHUNK_SIZE);
        let cz = wz.div_euclid(CHUNK_SIZE);
        let lx = wx.rem_euclid(CHUNK_SIZE) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE) as usize;

        let Some(col) = self.chunks.get_mut(&(cx, cz)) else {
            return false;
        };
        if col.get_block(lx, wy as usize, lz) == block {
            return false;
        }
        col.set_block(lx, wy as usize, lz, block);
        col.modified = true;
        if let Some(touched) = self.batch.as_mut() {
            // Bulk edit: lighting and the full dirty mask are applied once in `end_batch`.
            touched.insert((cx, cz));
        } else {
            col.recompute_lighting();
            // Lighting changes in column can affect multiple vertical subchunks in this column.
            col.dirty_mask = 0xFF;
        }

        // Mark touching neighbor chunks dirty on border edits.
        let sy = (wy as usize) >> 4;
        if lx == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx - 1, cz)) {
                n.dirty_mask |= 1 << sy;
            }
        } else if lx == 15 {
            if let Some(n) = self.chunks.get_mut(&(cx + 1, cz)) {
                n.dirty_mask |= 1 << sy;
            }
        }
        if lz == 0 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz - 1)) {
                n.dirty_mask |= 1 << sy;
            }
        } else if lz == 15 {
            if let Some(n) = self.chunks.get_mut(&(cx, cz + 1)) {
                n.dirty_mask |= 1 << sy;
            }
        }

        true
    }

    /// Like `set_block`, but skips relighting and only dirties the touched subchunk (plus border
    /// neighbours). The caller must guarantee the old and new block have the same light emission
    /// and attenuation (crop growth, tilling, planting, harvesting).
    pub fn set_block_same_light(&mut self, wx: i32, wy: i32, wz: i32, block: BlockId) -> bool {
        if !(0..CHUNK_HEIGHT as i32).contains(&wy) {
            return false;
        }
        let cx = wx.div_euclid(CHUNK_SIZE);
        let cz = wz.div_euclid(CHUNK_SIZE);
        let lx = wx.rem_euclid(CHUNK_SIZE) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE) as usize;
        let Some(col) = self.chunks.get_mut(&(cx, cz)) else { return false };
        if col.get_block(lx, wy as usize, lz) == block {
            return false;
        }
        col.set_block(lx, wy as usize, lz, block);
        col.modified = true;
        let sy = (wy as usize) >> 4;
        let mut touch = |dx: i32, dz: i32| {
            if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                n.dirty_mask |= 1 << sy;
            }
        };
        if lx == 0 { touch(-1, 0); } else if lx == 15 { touch(1, 0); }
        if lz == 0 { touch(0, -1); } else if lz == 15 { touch(0, 1); }
        true
    }

    /// Start a bulk edit (e.g. a meteor crater). Pair with `end_batch`.
    pub fn begin_batch(&mut self) {
        if self.batch.is_none() {
            self.batch = Some(HashSet::new());
        }
    }

    /// Finish a bulk edit: relight every touched column exactly once.
    pub fn end_batch(&mut self) {
        if let Some(touched) = self.batch.take() {
            for key in touched {
                if let Some(col) = self.chunks.get_mut(&key) {
                    col.recompute_lighting();
                    col.dirty_mask = 0xFF;
                }
            }
        }
    }

    pub fn break_block(&mut self, wx: i32, wy: i32, wz: i32) -> bool {
        let cur = self.get_block(wx, wy, wz);
        if !cur.is_breakable() {
            return false;
        }
        self.set_block(wx, wy, wz, BlockId::Air)
    }

    pub fn place_block(&mut self, wx: i32, wy: i32, wz: i32, block: BlockId) -> bool {
        if block == BlockId::Air {
            return false;
        }
        let cur = self.get_block(wx, wy, wz);
        if cur != BlockId::Air && cur != BlockId::Water {
            return false;
        }
        self.set_block(wx, wy, wz, block)
    }

    /// Amanatides & Woo 3D DDA voxel traversal in O(reach).
    pub fn raycast(&self, origin: Vec3, direction: Vec3) -> Option<RaycastHit> {
        let dir = direction.normalize_or_zero();
        if dir.length_squared() < 0.0001 {
            return None;
        }

        let mut bx = origin.x.floor() as i32;
        let mut by = origin.y.floor() as i32;
        let mut bz = origin.z.floor() as i32;

        let step_x = if dir.x > 0.0 { 1 } else { -1 };
        let step_y = if dir.y > 0.0 { 1 } else { -1 };
        let step_z = if dir.z > 0.0 { 1 } else { -1 };

        let t_delta_x = if dir.x.abs() < 1e-6 { f32::INFINITY } else { (1.0 / dir.x).abs() };
        let t_delta_y = if dir.y.abs() < 1e-6 { f32::INFINITY } else { (1.0 / dir.y).abs() };
        let t_delta_z = if dir.z.abs() < 1e-6 { f32::INFINITY } else { (1.0 / dir.z).abs() };

        let mut t_max_x = if dir.x > 0.0 {
            ((bx + 1) as f32 - origin.x) * t_delta_x
        } else {
            (origin.x - bx as f32) * t_delta_x
        };
        let mut t_max_y = if dir.y > 0.0 {
            ((by + 1) as f32 - origin.y) * t_delta_y
        } else {
            (origin.y - by as f32) * t_delta_y
        };
        let mut t_max_z = if dir.z > 0.0 {
            ((bz + 1) as f32 - origin.z) * t_delta_z
        } else {
            (origin.z - bz as f32) * t_delta_z
        };

        let mut normal = (0, 0, 0);
        let mut dist = 0.0;

        while dist <= REACH_DISTANCE {
            let block = self.get_block(bx, by, bz);
            if block.is_targetable() {
                if block.is_slab() {
                    // Only the lower half is solid: test the ray against that box and keep
                    // marching (look through the empty upper half) when it misses.
                    if let Some((t, n)) = ray_vs_box(origin, dir, bx, by, bz, block.box_height()) {
                        if t <= REACH_DISTANCE {
                            return Some(RaycastHit {
                                block: (bx, by, bz),
                                adjacent: (bx + n.0, by + n.1, bz + n.2),
                                hit_block: block,
                            });
                        }
                    }
                } else {
                    return Some(RaycastHit {
                        block: (bx, by, bz),
                        adjacent: (bx + normal.0, by + normal.1, bz + normal.2),
                        hit_block: block,
                    });
                }
            }

            if t_max_x < t_max_y && t_max_x < t_max_z {
                dist = t_max_x;
                t_max_x += t_delta_x;
                bx += step_x;
                normal = (-step_x, 0, 0);
            } else if t_max_y < t_max_z {
                dist = t_max_y;
                t_max_y += t_delta_y;
                by += step_y;
                normal = (0, -step_y, 0);
            } else {
                dist = t_max_z;
                t_max_z += t_delta_z;
                bz += step_z;
                normal = (0, 0, -step_z);
            }
        }

        None
    }

    #[inline]
    fn ao_sample(&self, wx: i32, wy: i32, wz: i32) -> u8 {
        u8::from(self.get_block(wx, wy, wz).is_opaque())
    }

    fn compute_face_ao(&self, wx: i32, wy: i32, wz: i32, face: Face) -> [u8; 4] {
        // Compute classic 4-corner Minecraft AO matching quad corners p0..p3.
        let (n, u_vec, v_vec) = match face {
            Face::Top => ((0, 1, 0), (0, 0, 1), (1, 0, 0)),
            Face::Bottom => ((0, -1, 0), (1, 0, 0), (0, 0, 1)),
            Face::South => ((0, 0, 1), (1, 0, 0), (0, 1, 0)),
            Face::North => ((0, 0, -1), (-1, 0, 0), (0, 1, 0)),
            Face::East => ((1, 0, 0), (0, 0, -1), (0, 1, 0)),
            Face::West => ((-1, 0, 0), (0, 0, 1), (0, 1, 0)),
        };

        let ox = wx + n.0;
        let oy = wy + n.1;
        let oz = wz + n.2;

        let corner_signs = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
        let mut ao = [3u8; 4];

        for (i, &(su, sv)) in corner_signs.iter().enumerate() {
            let s1 = self.ao_sample(ox + u_vec.0 * su, oy + u_vec.1 * su, oz + u_vec.2 * su);
            let s2 = self.ao_sample(ox + v_vec.0 * sv, oy + v_vec.1 * sv, oz + v_vec.2 * sv);
            let c = self.ao_sample(
                ox + u_vec.0 * su + v_vec.0 * sv,
                oy + u_vec.1 * su + v_vec.1 * sv,
                oz + u_vec.2 * su + v_vec.2 * sv,
            );
            ao[i] = if s1 == 1 && s2 == 1 {
                0
            } else {
                3 - (s1 + s2 + c)
            };
        }
        ao
    }

    #[inline]
    fn should_emit_face(&self, block: BlockId, neighbor: BlockId) -> bool {
        if block == BlockId::Air {
            return false;
        }
        if block.is_translucent() {
            // Water/Ice only emit faces against Air or non-matching non-opaque blocks.
            return neighbor != block && !neighbor.is_opaque();
        }
        if !block.is_opaque() {
            // Leaves / Glass: hide internal shared faces of identical cutout blocks for 128 MB GPU fillrate.
            if block == neighbor
                && matches!(
                    block,
                    BlockId::OakLeaves
                        | BlockId::BirchLeaves
                        | BlockId::SpruceLeaves
                        | BlockId::AcaciaLeaves
                        | BlockId::Glass
                        | BlockId::GlassPane
                        | BlockId::OakSlab
                )
            {
                return false;
            }
            return !neighbor.is_opaque();
        }
        !neighbor.is_opaque()
    }

    /// Greedy meshes one 16x16x16 subchunk into compact 8-byte ChunkVertex + u16 indices.
    pub fn build_subchunk_mesh(&self, cx: i32, sy: usize, cz: i32) -> SubChunkMeshData {
        let mut opaque_vertices = Vec::new();
        let mut opaque_indices = Vec::new();
        let mut trans_vertices = Vec::new();
        let mut trans_indices = Vec::new();

        let Some(col) = self.chunks.get(&(cx, cz)) else {
            return SubChunkMeshData {
                opaque_vertices,
                opaque_indices,
                trans_vertices,
                trans_indices,
            };
        };

        if col.subchunks[sy].is_all_air() {
            return SubChunkMeshData {
                opaque_vertices,
                opaque_indices,
                trans_vertices,
                trans_indices,
            };
        }

        let base_wx = cx * 16;
        let base_wy = (sy as i32) * 16;
        let base_wz = cz * 16;

        #[derive(Clone, Copy, PartialEq, Eq)]
        struct MaskCell {
            tile: u8,
            ao_packed: u8,
            sky: u8,
            blk: u8,
            translucent: bool,
            water_dip: bool,
            slab: bool,
        }

        let faces = [
            Face::Top,
            Face::Bottom,
            Face::South,
            Face::North,
            Face::East,
            Face::West,
        ];

        let mut mask: [Option<MaskCell>; 256] = [None; 256];

        for face in faces {
            for k in 0..16i32 {
                mask.fill(None);

                for v in 0..16i32 {
                    for u in 0..16i32 {
                        let (lx, ly, lz, nx, ny, nz) = match face {
                            Face::Top => (v, k, u, 0, 1, 0),
                            Face::Bottom => (u, k, v, 0, -1, 0),
                            Face::South => (u, v, k, 0, 0, 1),
                            Face::North => (15 - u, v, k, 0, 0, -1),
                            Face::East => (k, v, 15 - u, 1, 0, 0),
                            Face::West => (k, v, u, -1, 0, 0),
                        };

                        let block = col.subchunks[sy].get(lx as usize, ly as usize, lz as usize);
                        if block == BlockId::Air {
                            continue;
                        }

                        let wx = base_wx + lx;
                        let wy = base_wy + ly;
                        let wz = base_wz + lz;
                        let neighbor = self.get_block(wx + nx, wy + ny, wz + nz);

                        // A slab's top face is visible even under a solid block (half-block gap).
                        let slab_top = block.is_slab() && face == Face::Top;
                        if !slab_top && !self.should_emit_face(block, neighbor) {
                            continue;
                        }

                        let (sky, blk) = self.get_light(wx + nx, wy + ny, wz + nz);
                        let ao = if block.is_translucent() {
                            [3, 3, 3, 3]
                        } else {
                            self.compute_face_ao(wx, wy, wz, face)
                        };
                        let ao_packed = ao[0] | (ao[1] << 2) | (ao[2] << 4) | (ao[3] << 6);
                        let water_dip =
                            block == BlockId::Water && face == Face::Top && neighbor == BlockId::Air;

                        mask[(v * 16 + u) as usize] = Some(MaskCell {
                            tile: block.tile_for_face(face),
                            ao_packed,
                            sky,
                            blk,
                            translucent: block.is_translucent(),
                            water_dip,
                            slab: block.is_slab(),
                        });
                    }
                }

                // Greedy merge 16x16 slice.
                for v in 0..16usize {
                    let mut u = 0usize;
                    while u < 16 {
                        let Some(cell) = mask[v * 16 + u] else {
                            u += 1;
                            continue;
                        };

                        let mut w = 1usize;
                        while u + w < 16 && mask[v * 16 + u + w] == Some(cell) {
                            w += 1;
                        }

                        let mut h = 1usize;
                        // Slabs never merge vertically: each one is only half a block tall.
                        'grow_h: while !cell.slab && v + h < 16 {
                            for du in 0..w {
                                if mask[(v + h) * 16 + u + du] != Some(cell) {
                                    break 'grow_h;
                                }
                            }
                            h += 1;
                        }

                        for dv in 0..h {
                            for du in 0..w {
                                mask[(v + dv) * 16 + u + du] = None;
                            }
                        }

                        let (verts, inds) = if cell.translucent {
                            (&mut trans_vertices, &mut trans_indices)
                        } else {
                            (&mut opaque_vertices, &mut opaque_indices)
                        };

                        // Guard u16 index limit safely.
                        if verts.len() + 4 <= u16::MAX as usize {
                            let u0 = u as u8;
                            let u1 = (u + w) as u8;
                            let v0 = v as u8;
                            let v1 = (v + h) as u8;
                            let k_u8 = k as u8;
                            let wu = w as u8;
                            let hv = h as u8;

                            let (p0, p1, p2, p3, uv0, uv1, uv2, uv3) = match face {
                                Face::Top => (
                                    [v0, k_u8 + 1, u0],
                                    [v0, k_u8 + 1, u1],
                                    [v1, k_u8 + 1, u1],
                                    [v1, k_u8 + 1, u0],
                                    [0, 0],
                                    [wu, 0],
                                    [wu, hv],
                                    [0, hv],
                                ),
                                Face::Bottom => (
                                    [u0, k_u8, v0],
                                    [u1, k_u8, v0],
                                    [u1, k_u8, v1],
                                    [u0, k_u8, v1],
                                    [0, 0],
                                    [wu, 0],
                                    [wu, hv],
                                    [0, hv],
                                ),
                                Face::South => (
                                    [u0, v0, k_u8 + 1],
                                    [u1, v0, k_u8 + 1],
                                    [u1, v1, k_u8 + 1],
                                    [u0, v1, k_u8 + 1],
                                    [0, hv],
                                    [wu, hv],
                                    [wu, 0],
                                    [0, 0],
                                ),
                                Face::North => (
                                    [16 - u0, v0, k_u8],
                                    [16 - u1, v0, k_u8],
                                    [16 - u1, v1, k_u8],
                                    [16 - u0, v1, k_u8],
                                    [0, hv],
                                    [wu, hv],
                                    [wu, 0],
                                    [0, 0],
                                ),
                                Face::East => (
                                    [k_u8 + 1, v0, 16 - u0],
                                    [k_u8 + 1, v0, 16 - u1],
                                    [k_u8 + 1, v1, 16 - u1],
                                    [k_u8 + 1, v1, 16 - u0],
                                    [0, hv],
                                    [wu, hv],
                                    [wu, 0],
                                    [0, 0],
                                ),
                                Face::West => (
                                    [k_u8, v0, u0],
                                    [k_u8, v0, u1],
                                    [k_u8, v1, u1],
                                    [k_u8, v1, u0],
                                    [0, hv],
                                    [wu, hv],
                                    [wu, 0],
                                    [0, 0],
                                ),
                            };

                            let ao0 = cell.ao_packed & 0x03;
                            let ao1 = (cell.ao_packed >> 2) & 0x03;
                            let ao2 = (cell.ao_packed >> 4) & 0x03;
                            let ao3 = (cell.ao_packed >> 6) & 0x03;

                            let slab_flag = cell.slab && face != Face::Bottom;
                            let base = verts.len() as u16;
                            verts.push(ChunkVertex::new(
                                p0[0], p0[1], p0[2], face, ao0, cell.water_dip, uv0[0], uv0[1],
                                cell.tile, cell.sky, cell.blk,
                            ).with_slab_if(slab_flag));
                            verts.push(ChunkVertex::new(
                                p1[0], p1[1], p1[2], face, ao1, cell.water_dip, uv1[0], uv1[1],
                                cell.tile, cell.sky, cell.blk,
                            ).with_slab_if(slab_flag));
                            verts.push(ChunkVertex::new(
                                p2[0], p2[1], p2[2], face, ao2, cell.water_dip, uv2[0], uv2[1],
                                cell.tile, cell.sky, cell.blk,
                            ).with_slab_if(slab_flag));
                            verts.push(ChunkVertex::new(
                                p3[0], p3[1], p3[2], face, ao3, cell.water_dip, uv3[0], uv3[1],
                                cell.tile, cell.sky, cell.blk,
                            ).with_slab_if(slab_flag));

                            if ao0 + ao2 > ao1 + ao3 {
                                inds.extend_from_slice(&[
                                    base,
                                    base + 1,
                                    base + 2,
                                    base,
                                    base + 2,
                                    base + 3,
                                ]);
                            } else {
                                inds.extend_from_slice(&[
                                    base + 1,
                                    base + 2,
                                    base + 3,
                                    base + 1,
                                    base + 3,
                                    base,
                                ]);
                            }
                        }

                        u += w;
                    }
                }
            }
        }

        SubChunkMeshData {
            opaque_vertices,
            opaque_indices,
            trans_vertices,
            trans_indices,
        }
    }
}

/// Ray vs. the box occupying the bottom `height` of cell (bx,by,bz). Returns the entry distance
/// and the outward normal of the face that was hit.
fn ray_vs_box(o: Vec3, d: Vec3, bx: i32, by: i32, bz: i32, height: f32) -> Option<(f32, (i32, i32, i32))> {
    let min = [bx as f32, by as f32, bz as f32];
    let max = [bx as f32 + 1.0, by as f32 + height, bz as f32 + 1.0];
    let (o, d) = ([o.x, o.y, o.z], [d.x, d.y, d.z]);
    let (mut tmin, mut tmax) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut normal = (0, 1, 0);
    for axis in 0..3 {
        if d[axis].abs() < 1e-8 {
            if o[axis] < min[axis] || o[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let (mut t1, mut t2) = ((min[axis] - o[axis]) / d[axis], (max[axis] - o[axis]) / d[axis]);
        let mut sign = -1; // entering through the min face => normal points to -axis
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
            sign = 1;
        }
        if t1 > tmin {
            tmin = t1;
            normal = match axis {
                0 => (sign, 0, 0),
                1 => (0, sign, 0),
                _ => (0, 0, sign),
            };
        }
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    if tmax < 0.0 {
        return None;
    }
    Some((tmin.max(0.0), normal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_looks_through_empty_upper_half_of_slab() {
        let mut world = World::new(std::env::temp_dir().join("rustcraft_test_slab"));
        world.chunks.clear();
        let mut col = ChunkColumn::empty(0, 0);
        col.set_block(5, 10, 5, BlockId::OakSlab);
        col.set_block(8, 10, 5, BlockId::Stone);
        world.chunks.insert((0, 0), col);
        // Horizontal ray at 0.8 up the cell passes over the slab and hits the stone behind it.
        let hit = world.raycast(Vec3::new(2.5, 10.8, 5.5), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert_eq!(hit.block, (8, 10, 5));
        // Same ray at 0.3 hits the slab's side.
        let hit = world.raycast(Vec3::new(2.5, 10.3, 5.5), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert_eq!((hit.block, hit.hit_block), ((5, 10, 5), BlockId::OakSlab));
        assert_eq!(hit.adjacent, (4, 10, 5));
        // A ray coming down from above hits the slab top at half height; adjacent is above it.
        let hit = world.raycast(Vec3::new(5.5, 12.0, 5.5), Vec3::new(0.0, -1.0, 0.0)).unwrap();
        assert_eq!(hit.block, (5, 10, 5));
        assert_eq!(hit.adjacent, (5, 11, 5));
    }

    #[test]
    fn slab_mesh_has_flagged_vertices_and_visible_top() {
        let mut world = World::new(std::env::temp_dir().join("rustcraft_test_slab2"));
        world.chunks.clear();
        let mut col = ChunkColumn::empty(0, 0);
        col.set_block(3, 2, 3, BlockId::OakSlab);
        col.set_block(3, 3, 3, BlockId::Stone); // solid block directly above
        col.recompute_lighting();
        world.chunks.insert((0, 0), col);
        let mesh = world.build_subchunk_mesh(0, 0, 0);
        let flagged = mesh.opaque_vertices.iter().filter(|v| v.pos_meta[3] & 64 != 0).count();
        // top (4) + four side faces (16) are flagged; the bottom face is not.
        assert_eq!(flagged, 20);
    }

    #[test]
    fn greedy_mesh_merges_flat_layer() {
        let mut world = World::new(std::env::temp_dir().join("rustcraft_test_unused"));
        let mut col = ChunkColumn::empty(0, 0);
        for z in 0..16 {
            for x in 0..16 {
                col.set_block(x, 0, z, BlockId::Stone);
            }
        }
        col.recompute_lighting();
        world.chunks.clear();
        world.chunks.insert((0, 0), col);

        let mesh = world.build_subchunk_mesh(0, 0, 0);
        // Top & bottom & 4 side strips merge down dramatically (<= 24 vertices total for entire 256-block slab!)
        assert!(
            mesh.opaque_vertices.len() <= 24,
            "expected greedy merge <= 24 verts, got {}",
            mesh.opaque_vertices.len()
        );
    }

    #[test]
    fn dda_raycast_hits_block_and_adjacent() {
        let mut world = World::new(std::env::temp_dir().join("rustcraft_test_unused2"));
        world.chunks.clear();
        let mut col = ChunkColumn::empty(0, 0);
        col.set_block(5, 10, 5, BlockId::Stone);
        world.chunks.insert((0, 0), col);

        let hit = world
            .raycast(Vec3::new(2.5, 10.5, 5.5), Vec3::new(1.0, 0.0, 0.0))
            .expect("ray should hit stone block");
        assert_eq!(hit.block, (5, 10, 5));
        assert_eq!(hit.adjacent, (4, 10, 5));
        assert_eq!(hit.hit_block, BlockId::Stone);
    }
}
