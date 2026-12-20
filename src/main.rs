use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::{Mat4, Vec3, Vec4, vec3};
use miniquad::*;

mod atlas;
mod block;
mod crafting;
mod farm;
mod fasthash;
mod furnace;
mod inventory;
mod meteor;
mod mining;
mod mobs;
mod noise;
mod player;
mod png;
mod seasons;
mod storage;
mod structures;
mod texpack;
mod title;
mod ui;
mod world;
mod worlds;

use atlas::create_atlas_texture;
use block::{ChunkVertex, UiVertex};
use inventory::{Inventory, Stack};
use mining::Miner;
use mobs::Mobs;
use player::Player;
use ui::{
    MAX_UI_INDICES, MAX_UI_VERTS, PauseAction, RECIPE_PAGE_SIZE, UiBatch, craft_inv_layout,
    chest_storage_layout, draw_chest_storage, draw_crafting_inventory, draw_crosshair, draw_hearts, draw_hunger, draw_hotbar, draw_pause_menu,
    filtered_recipe_indices, pause_menu_buttons, CREATIVE_PER_PAGE, creative_layout, creative_page_count, draw_creative,
};
use world::{CHUNK_SIZE, SUBCHUNK_SIZE, SUBCHUNKS_PER_COL, World};

// ==========================================
// SHADERS (GLSL #version 100 for 128 MB / OpenGL 2.1+ compatibility)
// ==========================================

const MAX_WORLDS: u8 = 10;
fn world_dir_for_slot(slot: u8) -> PathBuf {
    worlds::dir_for_slot(Path::new("saves"), slot)
}
fn existing_world_slots() -> Vec<u8> {
    (1..=MAX_WORLDS).filter(|slot| world_dir_for_slot(*slot).is_dir()).collect()
}
fn next_world_slot() -> Option<u8> {
    (1..=MAX_WORLDS).find(|slot| !world_dir_for_slot(*slot).exists())
}
fn load_hunger(path: &Path) -> f32 {
    std::fs::read(path).ok().filter(|d| d.len() == 4)
        .map(|d| f32::from_le_bytes(d[..4].try_into().unwrap()).clamp(0.0, 20.0)).unwrap_or(20.0)
}

/// A different seed every session so meteor rolls aren't the same each launch.
fn meteor_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64 ^ (d.as_secs() << 7)) as u32)
        .unwrap_or(0xC0FF_EE11)
}

fn tribute_loot(x: i32, y: i32, z: i32) -> Vec<(block::BlockId, u16)> {
    use block::BlockId as B;
    let mut loot = Vec::with_capacity(4);
    for slot in 0..4u32 {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B9) ^ (y as u32).wrapping_mul(0x85EB_CA6B)
            ^ (z as u32).wrapping_mul(0xC2B2_AE35) ^ slot.wrapping_mul(0x27D4_EB2F) ^ 0xA341_316C;
        h ^= h >> 16; h = h.wrapping_mul(0x7FEB_352D); h ^= h >> 15;
        h = h.wrapping_mul(0x846C_A68B); h ^= h >> 16;
        let roll = h % 1000; let pick = (h >> 10) % 12;
        let item = if roll < 580 {
            match pick % 6 { 0 => (B::Stick, 2 + (h % 5) as u16), 1 => (B::Coal, 1 + (h % 3) as u16),
                2 => (B::CookedPork, 1 + (h % 2) as u16), 3 => (B::Melon, 2 + (h % 4) as u16),
                4 => (B::WheatSeeds, 3 + (h % 4) as u16),
                _ => ([B::Carrot, B::Potato, B::Bread][(h as usize >> 4) % 3], 2 + (h % 3) as u16) }
        } else if roll < 850 {
            match pick % 5 { 0 => (B::IronIngot, 1 + (h % 3) as u16), 1 => (B::GoldIngot, 1 + (h % 2) as u16),
                2 => (B::IronPickaxe, 1), 3 => (B::IronSword, 1),
                _ => ([B::LeatherHelmet, B::LeatherChestplate, B::LeatherLeggings, B::LeatherBoots][(h as usize >> 4) % 4], 1) }
        } else if roll < 970 {
            match pick % 5 { 0 => (B::Diamond, 1 + (h % 2) as u16), 1 => (B::DiamondPickaxe, 1),
                2 => (B::DiamondSword, 1), 3 => (B::IronChestplate, 1), _ => (B::IronLeggings, 1) }
        } else if roll < 997 {
            ([B::DiamondHelmet, B::DiamondChestplate, B::DiamondLeggings, B::DiamondBoots][(h as usize >> 5) % 4], 1)
        } else { ([B::DiamondChestplate, B::DiamondPickaxe, B::DiamondSword][(h as usize >> 7) % 3], 1) };
        loot.push(item);
    }
    loot
}

const CHUNK_VS: &str = r#"#version 100
attribute vec4 pos_meta;
attribute vec4 uv_light;

uniform mat4 mvp;
uniform vec3 chunk_offset;
uniform vec3 camera_pos;
uniform float time;

varying lowp vec2 v_uv;
varying lowp float v_tile;
varying lowp float v_shade;
varying lowp vec2 v_light;
varying mediump float v_dist;

void main() {
    float meta = pos_meta.w;
    float face = mod(floor(meta + 0.1), 8.0);
    float ao = mod(floor((meta + 0.1) / 8.0), 4.0);
    float water_dip = mod(floor((meta + 0.1) / 32.0), 2.0);
    float slab = floor((meta + 0.1) / 64.0);

    vec3 world_pos = chunk_offset + pos_meta.xyz;
    vec2 uv = uv_light.xy;
    if (slab > 0.5) {
        // Half-height slab: top face and the top edge of the sides drop by half a block;
        // side textures then show only the lower half of the tile.
        if (face < 0.5) {
            world_pos.y -= 0.5;
        } else if (face > 1.5 && uv.y < 0.5) {
            world_pos.y -= 0.5;
            uv.y += 0.5;
        }
    }
    if (water_dip > 0.5) {
        world_pos.y -= 0.12 + 0.025 * sin(time * 2.4 + world_pos.x * 0.9 + world_pos.z * 0.9);
    }

    float face_shade = 1.0;
    if (face > 0.5 && face < 1.5) {
        face_shade = 0.58;
    } else if (face >= 1.5 && face < 3.5) {
        face_shade = 0.86;
    } else if (face >= 3.5) {
        face_shade = 0.78;
    }

    float ao_shade = 0.54 + 0.46 * (ao / 3.0);

    float light_byte = floor(uv_light.w + 0.1);
    float sky = mod(light_byte, 16.0) / 15.0;
    float blk = floor(light_byte / 16.0) / 15.0;

    v_uv = uv;
    v_tile = uv_light.z;
    v_shade = face_shade * ao_shade;
    v_light = vec2(sky, blk);
    v_dist = distance(world_pos, camera_pos);

    gl_Position = mvp * vec4(world_pos, 1.0);
}
"#;

const CHUNK_FS: &str = r#"#version 100
precision mediump float;

uniform sampler2D atlas;
uniform float sun_intensity;
uniform vec3 fog_color;
uniform float fog_start;
uniform float fog_end;

varying lowp vec2 v_uv;
varying lowp float v_tile;
varying lowp float v_shade;
varying lowp vec2 v_light;
varying mediump float v_dist;

void main() {
    float tid = floor(v_tile + 0.25);
    float tx = mod(tid, 16.0);
    float ty = floor(tid / 16.0);
    vec2 sub_uv = clamp(fract(v_uv), 0.002, 0.998);
    vec2 atlas_uv = (vec2(tx, ty) + sub_uv) / 16.0;

    vec4 tex = texture2D(atlas, atlas_uv);
    if (tex.a < 0.12) {
        discard;
    }

    vec3 sky_l = vec3(v_light.x) * max(sun_intensity, 0.16);
    vec3 blk_l = vec3(v_light.y * 1.05, v_light.y * 0.86, v_light.y * 0.62);
    vec3 light_rgb = max(max(sky_l, blk_l), vec3(0.11));

    vec3 lit = tex.rgb * light_rgb * v_shade;
    float fog_f = clamp((v_dist - fog_start) / max(fog_end - fog_start, 1.0), 0.0, 1.0);
    gl_FragColor = vec4(mix(lit, fog_color, fog_f), tex.a);
}
"#;

const MOB_VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 uv;
attribute float shade;

uniform mat4 mvp;
uniform vec4 uv_rect;

varying lowp vec2 v_uv;
varying lowp float v_shade;

void main() {
    v_uv = uv_rect.xy + uv * uv_rect.zw;
    v_shade = shade;
    gl_Position = mvp * vec4(position, 1.0);
}
"#;

const MOB_FS: &str = r#"#version 100
precision mediump float;

uniform sampler2D mob_atlas;
uniform vec4 tint;

varying lowp vec2 v_uv;
varying lowp float v_shade;

void main() {
    vec4 tex = texture2D(mob_atlas, v_uv);
    if (tex.a < 0.05) {
        discard;
    }
    vec3 col = mix(tex.rgb * tint.rgb, vec3(1.0, 1.0, 1.0), tint.a);
    gl_FragColor = vec4(col * v_shade, 1.0);
}
"#;

const LINE_VS: &str = r#"#version 100
attribute vec3 position;
uniform mat4 mvp;
void main() {
    gl_Position = mvp * vec4(position, 1.0);
}
"#;

const LINE_FS: &str = r#"#version 100
precision lowp float;
uniform vec4 line_color;
void main() {
    gl_FragColor = line_color;
}
"#;

const UI_VS: &str = r#"#version 100
attribute vec2 pos;
attribute vec2 uv;
attribute vec4 color;

uniform mat4 mvp;

varying lowp vec2 v_uv;
varying lowp vec4 v_color;

void main() {
    v_uv = uv;
    v_color = color / 255.0;
    gl_Position = mvp * vec4(pos, 0.0, 1.0);
}
"#;

const UI_FS: &str = r#"#version 100
precision mediump float;

uniform sampler2D atlas;

varying lowp vec2 v_uv;
varying lowp vec4 v_color;

void main() {
    vec4 tex = texture2D(atlas, v_uv);
    vec4 col = tex * v_color;
    if (col.a < 0.02) {
        discard;
    }
    gl_FragColor = col;
}
"#;

#[repr(C)]
struct ChunkUniforms {
    mvp: Mat4,
    chunk_offset: [f32; 3],
    _pad0: f32,
    camera_pos: [f32; 3],
    time: f32,
    fog_color: [f32; 3],
    sun_intensity: f32,
    fog_start: f32,
    fog_end: f32,
}

#[repr(C)]
struct MobUniforms {
    mvp: Mat4,
    uv_rect: [f32; 4],
    tint: [f32; 4],
}

#[repr(C)]
struct LineUniforms {
    mvp: Mat4,
    line_color: [f32; 4],
}

#[repr(C)]
struct UiUniforms {
    mvp: Mat4,
}

// ==========================================
// GPU MESH STORAGE
// ==========================================

struct MeshBuffers {
    bindings: Bindings,
    index_count: i32,
    gpu_bytes: usize,
}

struct SubChunkGpu {
    opaque: Option<MeshBuffers>,
    trans: Option<MeshBuffers>,
}

impl SubChunkGpu {
    fn total_bytes(&self) -> usize {
        self.opaque.as_ref().map_or(0, |m| m.gpu_bytes)
            + self.trans.as_ref().map_or(0, |m| m.gpu_bytes)
    }
}

#[derive(Clone, Copy)]
struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    fn from_view_proj(m: Mat4) -> Self {
        let r0 = m.row(0);
        let r1 = m.row(1);
        let r2 = m.row(2);
        let r3 = m.row(3);
        let mut planes = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r3 + r2, // Near
            r3 - r2, // Far
        ];
        for p in &mut planes {
            let len = Vec3::new(p.x, p.y, p.z).length();
            if len > 1e-6 {
                *p /= len;
            }
        }
        Self { planes }
    }

    fn intersects_aabb(&self, min: Vec3, max: Vec3) -> bool {
        for p in &self.planes {
            let px = if p.x >= 0.0 { max.x } else { min.x };
            let py = if p.y >= 0.0 { max.y } else { min.y };
            let pz = if p.z >= 0.0 { max.z } else { min.z };
            if p.x * px + p.y * py + p.z * pz + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}

// ==========================================
// GAME STATE
// ==========================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverlayMode {
    None,
    Inventory,
    Chest,
    Furnace,
    Creative,
    PauseMenu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuScreen {
    Title,
    PlayOptions,
    NewWorld,
    LoadWorld,
    ConfirmDelete(u8),
    InGame,
}

struct RustCraft {
    ctx: Box<dyn RenderingBackend>,
    atlas: TextureId,

    opaque_pipeline: Pipeline,
    trans_pipeline: Pipeline,
    line_pipeline: Pipeline,
    ui_pipeline: Pipeline,
    sky_pipeline: Pipeline,

    selection_bindings: Bindings,
    sky_bindings: Bindings,
    ui_vb: BufferId,
    ui_ib: BufferId,
    ui_bindings: Bindings,
    ui_batch: UiBatch,

    subchunk_gpu: HashMap<(i32, usize, i32), SubChunkGpu>,
    total_mesh_bytes: usize,

    world: World,
    player: Player,
    active_world_dir: PathBuf,
    active_world_slot: Option<u8>,
    menu_screen: MenuScreen,
    /// Creative mode of the loaded world (instant mining, unlimited blocks, no damage/hunger).
    creative: bool,
    creative_items: Vec<block::BlockId>,
    creative_page: usize,
    /// Message on the menu screens, with the time it expires.
    menu_msg: Option<(String, f64)>,

    inventory: Inventory,
    chest_inventory: Inventory,
    open_chest: Option<(i32, i32, i32)>,
    furnaces: furnace::Furnaces,
    open_furnace: Option<(i32, i32, i32)>,
    farm: farm::Farm,
    furnace_sync: f32,
    slow_timer: f32,
    tower_target: Option<(i32, i32)>,
    tower_timer: f32,
    cursor: Option<Stack>,
    miner: Miner,
    selected_slot: usize,
    render_distance: i32,

    overlay: OverlayMode,
    show_debug: bool,

    time_of_day: f32, // 0.0..1.0 (0.25 = noon, 0.75 = midnight)
    day_cycle_enabled: bool,
    elapsed_time: f32,
    seasons: seasons::SeasonCycle,

    last_frame: Instant,
    fps_smooth: f32,
    frame_ms_smooth: f32,

    mouse_x: f32,
    mouse_y: f32,
    lmb_held: bool,
    rmb_held: bool,
    place_cooldown: f32,

    status_toast: Option<(String, f32)>,

    mob_pipeline: Pipeline,
    mob_bindings: Bindings,
    mob_head_bindings: Bindings,
    mob_index_count: i32,
    mobs: Mobs,
    meteors: meteor::MeteorSystem,
    health: f32, // 20 = 10 hearts
    hunger: f32, // 20 = 10 food icons
    hunger_distance: f32,
    hurt_flash: f32,
    /// Meteor impact feedback: camera shake strength and orange screen flash (both decay to 0).
    quake: f32,
    impact_flash: f32,
    regen_timer: f32,
    attack_cd: f32,
    spawn_pos: Vec3,
    craft_table: bool, // crafting screen opened from a placed Crafting Table
    craft_grid: [Option<Stack>; 9],
    show_recipe_book: bool,
    recipe_craftable_only: bool,
    recipe_page: usize,
    shift_held: bool,
}

impl RustCraft {
    fn new() -> Self {
        let mut ctx = window::new_rendering_backend();
        let atlas = create_atlas_texture(ctx.as_mut());

        let save_dir = world_dir_for_slot(1);
        let world = World::new(save_dir.clone());
        let spawn_y = world.spawn_height(8, 8);
        let player = Player::new(vec3(8.5, spawn_y, 8.5));

        // Chunk shader & pipelines
        let chunk_shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: CHUNK_VS,
                    fragment: CHUNK_FS,
                },
                ShaderMeta {
                    images: vec!["atlas".into()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("mvp", UniformType::Mat4),
                            UniformDesc::new("chunk_offset", UniformType::Float3),
                            UniformDesc::new("_pad0", UniformType::Float1),
                            UniformDesc::new("camera_pos", UniformType::Float3),
                            UniformDesc::new("time", UniformType::Float1),
                            UniformDesc::new("fog_color", UniformType::Float3),
                            UniformDesc::new("sun_intensity", UniformType::Float1),
                            UniformDesc::new("fog_start", UniformType::Float1),
                            UniformDesc::new("fog_end", UniformType::Float1),
                        ],
                    },
                },
            )
            .expect("chunk shader compile failed");

        let chunk_attrs = [
            VertexAttribute::new("pos_meta", VertexFormat::Byte4),
            VertexAttribute::new("uv_light", VertexFormat::Byte4),
        ];

        let opaque_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &chunk_attrs,
            chunk_shader,
            PipelineParams {
                cull_face: CullFace::Back,
                front_face_order: FrontFaceOrder::CounterClockwise,
                depth_test: Comparison::LessOrEqual,
                depth_write: true,
                ..Default::default()
            },
        );

        let trans_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &chunk_attrs,
            chunk_shader,
            PipelineParams {
                cull_face: CullFace::Nothing,
                depth_test: Comparison::LessOrEqual,
                // miniquad only enables the depth TEST when depth_write is true. With `false`
                // the water was drawn over everything (blue water seen through solid blocks).
                depth_write: true,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
        );

        // Selection box pipeline
        let line_shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: LINE_VS,
                    fragment: LINE_FS,
                },
                ShaderMeta {
                    images: vec![],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("mvp", UniformType::Mat4),
                            UniformDesc::new("line_color", UniformType::Float4),
                        ],
                    },
                },
            )
            .expect("line shader compile failed");

        let line_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[VertexAttribute::new("position", VertexFormat::Float3)],
            line_shader,
            PipelineParams {
                primitive_type: PrimitiveType::Lines,
                depth_test: Comparison::LessOrEqual,
                depth_write: true, // needed for the depth test to be active (see water pipeline)
                ..Default::default()
            },
        );

        let e0 = -0.004f32;
        let e1 = 1.004f32;
        let sel_verts: [[f32; 3]; 8] = [
            [e0, e0, e0],
            [e1, e0, e0],
            [e1, e1, e0],
            [e0, e1, e0],
            [e0, e0, e1],
            [e1, e0, e1],
            [e1, e1, e1],
            [e0, e1, e1],
        ];
        let sel_inds: [u16; 24] = [
            0, 1, 1, 2, 2, 3, 3, 0, 4, 5, 5, 6, 6, 7, 7, 4, 0, 4, 1, 5, 2, 6, 3, 7,
        ];
        let sel_vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&sel_verts),
        );
        let sel_ib = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&sel_inds),
        );
        let selection_bindings = Bindings {
            vertex_buffers: vec![sel_vb],
            index_buffer: sel_ib,
            images: vec![],
        };

        // Sky quad (sun / moon)
        let sky_verts: [[f32; 3]; 4] = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        let sky_inds: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let sky_vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&sky_verts),
        );
        let sky_ib = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&sky_inds),
        );
        let sky_bindings = Bindings {
            vertex_buffers: vec![sky_vb],
            index_buffer: sky_ib,
            images: vec![],
        };
        let sky_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[VertexAttribute::new("position", VertexFormat::Float3)],
            line_shader,
            PipelineParams {
                primitive_type: PrimitiveType::Triangles,
                depth_test: Comparison::Always,
                depth_write: false,
                ..Default::default()
            },
        );

        // UI shader & reusable dynamic stream buffers
        let ui_shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: UI_VS,
                    fragment: UI_FS,
                },
                ShaderMeta {
                    images: vec!["atlas".into()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![UniformDesc::new("mvp", UniformType::Mat4)],
                    },
                },
            )
            .expect("ui shader compile failed");

        let ui_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("pos", VertexFormat::Float2),
                VertexAttribute::new("uv", VertexFormat::Float2),
                VertexAttribute::new("color", VertexFormat::Byte4),
            ],
            ui_shader,
            PipelineParams {
                depth_test: Comparison::Always,
                depth_write: false,
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
        );

        let ui_vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Stream,
            BufferSource::empty::<UiVertex>(MAX_UI_VERTS),
        );
        let ui_ib = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Stream,
            BufferSource::empty::<u16>(MAX_UI_INDICES),
        );
        let ui_bindings = Bindings {
            vertex_buffers: vec![ui_vb],
            index_buffer: ui_ib,
            images: vec![atlas],
        };

        // Mob pipeline: PNG-textured, per-face-shaded boxes (one shared unit-cube mesh + 320x256 PNG atlas).
        let mob_atlas = mobs::create_mob_atlas_texture(ctx.as_mut());
        let mob_shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: MOB_VS,
                    fragment: MOB_FS,
                },
                ShaderMeta {
                    images: vec!["mob_atlas".into()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("mvp", UniformType::Mat4),
                            UniformDesc::new("uv_rect", UniformType::Float4),
                            UniformDesc::new("tint", UniformType::Float4),
                        ],
                    },
                },
            )
            .expect("mob shader compile failed");
        let mob_pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("position", VertexFormat::Float3),
                VertexAttribute::new("uv", VertexFormat::Float2),
                VertexAttribute::new("shade", VertexFormat::Float1),
            ],
            mob_shader,
            PipelineParams {
                cull_face: CullFace::Back,
                front_face_order: FrontFaceOrder::CounterClockwise,
                depth_test: Comparison::LessOrEqual,
                depth_write: true,
                ..Default::default()
            },
        );
        let (cube_v, cube_i) = mobs::cube_mesh();
        let mob_vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&cube_v),
        );
        let mob_ib = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&cube_i),
        );
        let mob_bindings = Bindings {
            vertex_buffers: vec![mob_vb],
            index_buffer: mob_ib,
            images: vec![mob_atlas],
        };
        let mob_index_count = cube_i.len() as i32;

        // A dedicated head mesh maps each physical side to a different skin quadrant.
        let (head_v, head_i) = mobs::head_cube_mesh();
        let mob_head_vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&head_v),
        );
        let mob_head_bindings = Bindings {
            vertex_buffers: vec![mob_head_vb],
            index_buffer: mob_ib,
            images: vec![mob_atlas],
        };
        debug_assert_eq!(head_i.len(), cube_i.len());

        let game = Self {
            ctx,
            atlas,
            opaque_pipeline,
            trans_pipeline,
            line_pipeline,
            ui_pipeline,
            sky_pipeline,
            selection_bindings,
            sky_bindings,
            ui_vb,
            ui_ib,
            ui_bindings,
            ui_batch: UiBatch::new(),
            subchunk_gpu: HashMap::new(),
            total_mesh_bytes: 0,
            world,
            player,
            active_world_dir: save_dir,
            active_world_slot: None,
            menu_screen: MenuScreen::Title,
            creative: false,
            creative_items: block::BlockId::creative_items(),
            creative_page: 0,
            menu_msg: None,
            inventory: Inventory::default(),
            chest_inventory: Inventory::default(),
            open_chest: None,
            furnaces: furnace::Furnaces::default(),
            open_furnace: None,
            farm: farm::Farm::default(),
            furnace_sync: 0.0,
            slow_timer: 0.0,
            tower_target: None,
            tower_timer: 0.0,
            cursor: None,
            miner: Miner::default(),
            selected_slot: 0,
            render_distance: 6,
            overlay: OverlayMode::None,
            show_debug: false,
            time_of_day: 0.22,
            day_cycle_enabled: true,
            elapsed_time: 0.0,
            seasons: seasons::SeasonCycle::default(),
            last_frame: Instant::now(),
            fps_smooth: 60.0,
            frame_ms_smooth: 16.6,
            mouse_x: 0.0,
            mouse_y: 0.0,
            lmb_held: false,
            rmb_held: false,
            place_cooldown: 0.0,
            status_toast: Some(("Survival: LMB mine | RMB use/eat | E inventory | C craft | Space jump".into(), 5.0)),
            mob_pipeline,
            mob_bindings,
            mob_head_bindings,
            mob_index_count,
            mobs: Mobs::new(0x9E37_79B9),
            meteors: meteor::MeteorSystem::new(meteor_seed()),
            health: 20.0,
            hunger: 20.0,
            hunger_distance: 0.0,
            hurt_flash: 0.0,
            quake: 0.0,
            impact_flash: 0.0,
            regen_timer: 0.0,
            attack_cd: 0.0,
            spawn_pos: vec3(8.5, spawn_y, 8.5),
            craft_table: false,
            craft_grid: [None; 9],
            show_recipe_book: true,
            recipe_craftable_only: false,
            recipe_page: 0,
            shift_held: false,
        };

        // The title screen keeps the cursor visible; world meshes are built after a world is selected.
        window::set_cursor_grab(false);
        window::show_mouse(true);
        game
    }

    fn set_mouse_captured(&mut self, captured: bool) {
        self.player.mouse_captured = captured;
        window::set_cursor_grab(captured);
        window::show_mouse(!captured);
        if !captured {
            self.player.clear_inputs();
            self.lmb_held = false;
            self.rmb_held = false;
            self.miner.reset();
        }
    }

    fn upload_mesh_part(
        &mut self,
        vertices: &[ChunkVertex],
        indices: &[u16],
    ) -> Option<MeshBuffers> {
        if indices.is_empty() {
            return None;
        }
        let vb = self.ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(vertices),
        );
        let ib = self.ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(indices),
        );
        let gpu_bytes = std::mem::size_of_val(vertices) + std::mem::size_of_val(indices);
        Some(MeshBuffers {
            bindings: Bindings {
                vertex_buffers: vec![vb],
                index_buffer: ib,
                images: vec![self.atlas],
            },
            index_count: indices.len() as i32,
            gpu_bytes,
        })
    }

    fn delete_subchunk_gpu(&mut self, key: (i32, usize, i32)) {
        if let Some(old) = self.subchunk_gpu.remove(&key) {
            self.total_mesh_bytes = self.total_mesh_bytes.saturating_sub(old.total_bytes());
            if let Some(m) = old.opaque {
                for vb in m.bindings.vertex_buffers {
                    self.ctx.delete_buffer(vb);
                }
                self.ctx.delete_buffer(m.bindings.index_buffer);
            }
            if let Some(m) = old.trans {
                for vb in m.bindings.vertex_buffers {
                    self.ctx.delete_buffer(vb);
                }
                self.ctx.delete_buffer(m.bindings.index_buffer);
            }
        }
    }

    fn rebuild_single_subchunk(&mut self, cx: i32, sy: usize, cz: i32) {
        let mesh = self.world.build_subchunk_mesh(cx, sy, cz);
        self.delete_subchunk_gpu((cx, sy, cz));
        let opaque = self.upload_mesh_part(&mesh.opaque_vertices, &mesh.opaque_indices);
        let trans = self.upload_mesh_part(&mesh.trans_vertices, &mesh.trans_indices);
        if opaque.is_some() || trans.is_some() {
            let gpu = SubChunkGpu { opaque, trans };
            self.total_mesh_bytes += gpu.total_bytes();
            self.subchunk_gpu.insert((cx, sy, cz), gpu);
        }
        if let Some(col) = self.world.chunks.get_mut(&(cx, cz)) {
            col.dirty_mask &= !(1 << sy);
        }
    }

    fn rebuild_dirty_subchunks(&mut self, budget: usize) {
        let pcx = (self.player.position.x.floor() as i32).div_euclid(CHUNK_SIZE);
        let pcz = (self.player.position.z.floor() as i32).div_euclid(CHUNK_SIZE);

        let mut dirty_list: Vec<(i32, i32, usize, i32)> = Vec::new();
        for (&(cx, cz), col) in &self.world.chunks {
            if col.dirty_mask == 0 {
                continue;
            }
            let dist2 = (cx - pcx) * (cx - pcx) + (cz - pcz) * (cz - pcz);
            for sy in 0..SUBCHUNKS_PER_COL {
                if (col.dirty_mask >> sy) & 1 != 0 {
                    dirty_list.push((dist2, cx, sy, cz));
                }
            }
        }

        dirty_list.sort_by_key(|item| item.0);
        // Count budget AND a ~5 ms time budget, so loading terrain while walking can never
        // stall a frame (mouse look stays smooth). Always builds at least one.
        let start = Instant::now();
        for (i, (_, cx, sy, cz)) in dirty_list.into_iter().take(budget).enumerate() {
            if budget != usize::MAX && i > 0 && start.elapsed().as_secs_f32() > 0.005 {
                break;
            }
            self.rebuild_single_subchunk(cx, sy, cz);
        }
    }

    fn remesh_after_edit(&mut self, wx: i32, wy: i32, wz: i32) {
        let cx = wx.div_euclid(CHUNK_SIZE);
        let cz = wz.div_euclid(CHUNK_SIZE);
        let sy = (wy.clamp(0, 127) as usize) >> 4;
        // Instant local subchunk remesh (0-frame latency!).
        self.rebuild_single_subchunk(cx, sy, cz);
        self.rebuild_dirty_subchunks(6);
    }

    /// A meteor hit `target`: dig the crater, stock its loot chest, shake the player if close.
    fn meteor_impact(&mut self, target: (i32, i32, i32)) {
        let Some(crash) = meteor::crash(&mut self.world, target) else {
            return; // the area unloaded while the rock was falling
        };
        let (x, y, z) = crash.chest;
        let path = self.chest_save_path(x, y, z);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        meteor::meteor_chest_inventory(x, y, z).save(&path);

        // No synchronous remesh here: the crater's chunks are marked dirty and the normal
        // per-frame budget (3 subchunks / 5 ms) rebuilds them over the next few frames, so the
        // impact never stalls a frame.
        let p = self.player.position;
        let d = ((p.x - target.0 as f32).powi(2) + (p.z - target.2 as f32).powi(2)).sqrt();
        let near = (1.0 - d / 90.0).clamp(0.0, 1.0);
        self.quake = self.quake.max(near * near * 1.2 + 0.1 * near);
        self.impact_flash = self.impact_flash.max(near * 0.55);
        if d < 9.0 {
            self.damage_player(((9.0 - d) * 1.2).min(8.0));
        }
        self.status_toast = Some((
            format!("Meteorite landed {d:.0} blocks away - loot chest at {x}, {y}, {z}"),
            9.0,
        ));
    }

    fn damage_player(&mut self, amount: f32) {
        if self.creative {
            return; // creative players are invulnerable
        }
        let armor_reduction = (self.inventory.armor_points() as f32 * 0.04).min(0.60);
        self.health -= amount * (1.0 - armor_reduction);
        self.hurt_flash = 0.3;
        self.regen_timer = 0.0;
        if self.health <= 0.0 {
            self.respawn();
        }
    }

    fn respawn(&mut self) {
        self.player.position = self.spawn_pos;
        self.player.velocity = Vec3::ZERO;
        self.player.fall_peak = self.spawn_pos.y;
        self.player.fall_damage = 0.0;
        self.health = 20.0;
        self.hunger = 20.0;
        self.hunger_distance = 0.0;
        self.mobs.list.clear();
        self.status_toast = Some(("You died! Respawned at spawn (items kept)".into(), 4.0));
    }

    /// Left click on a mob = hit it. Returns true if a mob is under the crosshair (so the
    /// click must not start mining the block behind it).
    fn attack_click(&mut self) -> bool {
        let eye = self.player.eye_position();
        let dir = self.player.get_direction();
        let Some((idx, t)) = self
            .mobs
            .raycast([eye.x, eye.y, eye.z], [dir.x, dir.y, dir.z], 3.6)
        else {
            return false;
        };
        if let Some(hit) = self.world.raycast(eye, dir) {
            let c = vec3(
                hit.block.0 as f32 + 0.5,
                hit.block.1 as f32 + 0.5,
                hit.block.2 as f32 + 0.5,
            );
            if (c - eye).length() - 0.5 < t {
                return false; // a block is in front of the mob
            }
        }
        if self.attack_cd > 0.0 {
            return true;
        }
        self.attack_cd = 0.45;
        let dmg = self
            .inventory
            .block_in(self.selected_slot)
            .map_or(2.0, |b| b.attack_damage());
        if let Some(kind) = self.mobs.damage(idx, dmg, [eye.x, eye.y, eye.z]) {
            let rv = self.mobs.rand_u32();
            if let Some((drop_item, n)) = mobs::Mobs::drops_for(kind, rv) {
                self.inventory.add(drop_item, n);
                let hint = if drop_item.is_food() { " (RMB to eat)" } else { "" };
                self.status_toast = Some((format!("+{n} {}{hint}", drop_item.name()), 2.0));
            }
        }
        true
    }

    /// Opens the unified inventory + crafting grid (2x2 by hand, 3x3 at a Crafting Table).
    fn open_crafting(&mut self, at_table: bool, show_book: bool) {
        self.craft_table = at_table;
        self.show_recipe_book = show_book;
        self.recipe_page = 0;
        self.overlay = OverlayMode::Inventory;
        self.set_mouse_captured(false);
    }

    fn close_overlay(&mut self) {
        self.overlay = OverlayMode::None;
        self.set_mouse_captured(true);
    }

    fn chest_save_path(&self, x: i32, y: i32, z: i32) -> PathBuf {
        self.active_world_dir.join("chests").join(format!("{x}_{y}_{z}.bin"))
    }

    fn open_chest_storage(&mut self, x: i32, y: i32, z: i32) {
        let path = self.chest_save_path(x, y, z);
        self.chest_inventory = Inventory::load(&path).unwrap_or_else(|| {
            let mut contents = Inventory::default();
            for (item, count) in tribute_loot(x, y, z) {
                contents.add(item, count);
            }
            contents
        });
        self.open_chest = Some((x, y, z));
        self.overlay = OverlayMode::Chest;
        self.set_mouse_captured(false);
    }

    fn close_chest_storage(&mut self) {
        if let Some((item, count)) = self.cursor.take() {
            let left = self.inventory.add(item, count);
            if left > 0 { self.chest_inventory.add(item, left); }
        }
        if let Some((x, y, z)) = self.open_chest.take() {
            let path = self.chest_save_path(x, y, z);
            if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
            self.chest_inventory.save(&path);
        }
        self.overlay = OverlayMode::None;
        self.set_mouse_captured(true);
    }

    fn open_furnace_ui(&mut self, x: i32, y: i32, z: i32) {
        let dir = self.active_world_dir.clone();
        self.furnaces.get_or_load(&dir, (x, y, z));
        self.open_furnace = Some((x, y, z));
        self.overlay = OverlayMode::Furnace;
        self.set_mouse_captured(false);
    }

    fn close_furnace_ui(&mut self) {
        if let Some((item, count)) = self.cursor.take() {
            let left = self.inventory.add(item, count);
            if left > 0 {
                self.status_toast = Some((format!("Inventory full - dropped {left} {}", item.name()), 2.0));
            }
        }
        self.open_furnace = None;
        self.overlay = OverlayMode::None;
        self.set_mouse_captured(true);
    }

    /// Keeps Furnace / LitFurnace blocks in step with whether the furnace is burning.
    fn sync_furnace_blocks(&mut self) {
        let list: Vec<((i32, i32, i32), bool)> = self.furnaces.map.iter().map(|(p, st)| (*p, st.is_lit())).collect();
        for ((x, y, z), lit) in list {
            let cur = self.world.get_block(x, y, z);
            let want = if lit { block::BlockId::LitFurnace } else { block::BlockId::Furnace };
            if cur.is_furnace() && cur != want {
                self.world.set_block(x, y, z, want);
            }
        }
    }

    /// Right-click with a hoe: till grass/dirt into farmland (sometimes turning up seeds).
    fn use_hoe(&mut self, pos: (i32, i32, i32), target: block::BlockId) -> bool {
        let (x, y, z) = pos;
        if !target.is_tillable() || self.world.get_block(x, y + 1, z) != block::BlockId::Air {
            return false;
        }
        self.world.set_block_same_light(x, y, z, block::BlockId::Farmland);
        if target == block::BlockId::Grass && self.farm.rand_u32() % 5 == 0 {
            if self.inventory.add(block::BlockId::WheatSeeds, 1) == 0 {
                self.status_toast = Some(("Found some wheat seeds!".into(), 1.6));
            }
        }
        true
    }

    /// Right-click with seeds/carrot/potato on the top of farmland.
    fn try_plant(&mut self, hit_pos: (i32, i32, i32), hit_block: block::BlockId, adj: (i32, i32, i32), crop: block::BlockId) -> bool {
        if hit_block != block::BlockId::Farmland
            || adj != (hit_pos.0, hit_pos.1 + 1, hit_pos.2)
            || self.world.get_block(adj.0, adj.1, adj.2) != block::BlockId::Air
        {
            return false;
        }
        self.world.set_block_same_light(adj.0, adj.1, adj.2, crop);
        if !self.creative {
            self.inventory.take_one(self.selected_slot);
        }
        true
    }

    fn place_action(&mut self) {
        let eye = self.player.eye_position();
        let hit = self.world.raycast(eye, self.player.get_direction());
        // Right-click opens a persistent storage container; contents stay in the chest.
        if let Some(h) = &hit {
            if h.hit_block == block::BlockId::Chest && !self.player.sneak_held {
                self.rmb_held = false;
                let (x, y, z) = h.block;
                self.open_chest_storage(x, y, z);
                return;
            }
            if h.hit_block == block::BlockId::Bed && !self.player.sneak_held {
                self.rmb_held = false;
                if (0.56..0.92).contains(&self.time_of_day) {
                    self.time_of_day = 0.22;
                    self.status_toast = Some(("You slept through the night".into(), 2.0));
                } else {
                    self.status_toast = Some(("You can only sleep at night".into(), 1.8));
                }
                return;
            }
            if h.hit_block == block::BlockId::CraftingTable && !self.player.sneak_held {
                self.open_crafting(true, true);
                return;
            }
            if h.hit_block.is_furnace() && !self.player.sneak_held {
                self.rmb_held = false;
                let (x, y, z) = h.block;
                self.open_furnace_ui(x, y, z);
                return;
            }
        }
        let Some(block) = self.inventory.block_in(self.selected_slot) else {
            return;
        };
        if let Some(h) = &hit {
            let (pos, hb, adj) = (h.block, h.hit_block, h.adjacent);
            if block.is_hoe() {
                self.rmb_held = false;
                self.use_hoe(pos, hb);
                return;
            }
            if let Some(crop) = block.planted_crop() {
                if self.try_plant(pos, hb, adj, crop) {
                    self.rmb_held = false;
                    return;
                }
            }
        }
        if block.is_food() {
            if self.hunger < 20.0 || self.health < 20.0 {
                let heal = block.food_heal();
                let food = block.food_hunger();
                self.inventory.take_one(self.selected_slot);
                self.health = (self.health + heal).min(20.0);
                self.hunger = (self.hunger + food).min(20.0);
                self.status_toast = Some((format!("Ate {}: +{food:.0} hunger, +{:.1} hearts", block.name(), heal * 0.5), 1.8));
            } else { self.status_toast = Some(("Hunger and health are already full!".into(), 1.2)); }
            return;
        }
        if !block.is_placeable() {
            return;
        }
        let Some(hit) = hit else {
            return;
        };
        let (ax, ay, az) = hit.adjacent;
        let can_place = !block.is_solid() || !self.player.overlaps_block(ax, ay, az);
        if can_place && self.world.place_block(ax, ay, az, block) {
            if !self.creative {
                self.inventory.take_one(self.selected_slot);
            }
            self.remesh_after_edit(ax, ay, az);
        }
    }

    /// Hold-to-break: progress, then collect the drop into the inventory.
    fn update_mining(&mut self, dt: f32) {
        let holding = self.lmb_held && self.player.mouse_captured && self.overlay == OverlayMode::None;
        let aim = if holding {
            let eye = self.player.eye_position();
            self.world
                .raycast(eye, self.player.get_direction())
                .map(|h| (h.block, h.hit_block))
        } else {
            None
        };
        self.miner.instant = self.creative;
        // Creative mode collects nothing, so a full inventory never blocks breaking.
        let can_collect = self.creative
            || match aim.and_then(|(_, b)| b.drops()) {
                Some(d) => self.inventory.can_add(d, 1),
                None => true,
            };
        if holding && !can_collect && self.miner.cooldown <= 0.0 && self.miner.fraction() == 0.0 {
            self.status_toast = Some(("Inventory full!".into(), 1.2));
        }
        let speed_mult = self
            .inventory
            .block_in(self.selected_slot)
            .map_or(1.0, |b| b.pickaxe_speed());
        if let Some(((bx, by, bz), block)) = self.miner.update(dt, holding, aim, can_collect, speed_mult) {
            let broke = if block.is_crop() {
                self.world.set_block_same_light(bx, by, bz, block::BlockId::Air)
            } else {
                self.world.break_block(bx, by, bz)
            };
            if broke {
                let roll = self.farm.rand_u32();
                if !self.creative {
                    for (item, n) in block.harvest(roll) {
                        self.inventory.add(item, n);
                    }
                }
                if block.is_furnace() {
                    let dir = self.active_world_dir.clone();
                    for (item, n) in self.furnaces.remove(&dir, (bx, by, bz)) {
                        self.inventory.add(item, n);
                    }
                }
                // A crop standing on a broken block is lost with it (seeds/produce are kept).
                let above = self.world.get_block(bx, by + 1, bz);
                if above.is_crop() {
                    self.world.set_block_same_light(bx, by + 1, bz, block::BlockId::Air);
                    if !self.creative {
                        for (item, n) in above.harvest(roll >> 3) {
                            self.inventory.add(item, n);
                        }
                    }
                }
                if !block.is_crop() {
                    self.remesh_after_edit(bx, by, bz);
                }
            }
        }
    }

    fn craft_grid_side(&self) -> usize {
        if self.craft_table { 3 } else { 2 }
    }

    fn close_inventory(&mut self) {
        if let Some((b, n)) = self.cursor.take() {
            let left = self.inventory.add(b, n);
            if left > 0 {
                self.status_toast = Some((format!("Inventory full - dropped {left} {}", b.name()), 2.0));
            }
        }
        let overflow = crafting::return_grid_to_inventory(&mut self.inventory, &mut self.craft_grid);
        if let Some((b, left)) = overflow.first() {
            self.status_toast = Some((format!("Inventory full - dropped {left} {}", b.name()), 2.0));
        }
        self.craft_table = false;
        self.overlay = OverlayMode::None;
        self.set_mouse_captured(true);
    }

    fn save_all(&mut self) -> usize {
        if self.active_world_slot.is_none() { return 0; }
        self.inventory.save(&self.active_world_dir.join("inventory.bin"));
        if let Some((x, y, z)) = self.open_chest {
            let path = self.chest_save_path(x, y, z);
            if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
            self.chest_inventory.save(&path);
        }
        {
            let dir = self.active_world_dir.clone();
            self.furnaces.save_all(&dir);
        }
        let hunger_path = self.active_world_dir.join("hunger.bin");
        if let Some(parent) = hunger_path.parent() { let _ = std::fs::create_dir_all(parent); }
        let _ = std::fs::write(&hunger_path, self.hunger.to_le_bytes());

        // Persist the player's location and view direction independently of the world spawn.
        let p = self.player.position;
        let player_state = format!("{:.6} {:.6} {:.6} {:.6} {:.6}\n",
            p.x, p.y, p.z, self.player.yaw, self.player.pitch);
        let _ = std::fs::write(self.active_world_dir.join("player.txt"), player_state);

        self.world.save_all_modified()
    }

    fn start_world(&mut self, slot: u8) -> bool {
        if !(1..=MAX_WORLDS).contains(&slot) { return false; }
        if self.active_world_slot.is_some() { self.save_all(); }
        let save_dir = world_dir_for_slot(slot);
        if std::fs::create_dir_all(&save_dir).is_err() { return false; }

        // Keep the legacy World 1 origin; other slots use distinct terrain coordinates.
        let base_x = if slot == 1 { 8 } else { slot as i32 * 10_000 + 8 };
        let center_cx = base_x.div_euclid(CHUNK_SIZE);
        let new_world = World::new_at(save_dir.clone(), center_cx, 0);

        // Look for a dry, solid spawn surface inside the synchronously loaded 3x3 chunk area.
        let (mut spawn_block_x, mut spawn_block_z) = (base_x, 8i32);
        let mut spawn_y = new_world.spawn_height(spawn_block_x, spawn_block_z);
        'find_spawn: for radius in 0i32..=15 {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius > 0 && dx.abs() != radius && dz.abs() != radius { continue; }
                    let x = base_x + dx;
                    let z = 8 + dz;
                    let y = new_world.spawn_height(x, z);
                    let feet_y = y.floor() as i32;
                    if new_world.get_block(x, feet_y, z) == block::BlockId::Air
                        && new_world.get_block(x, feet_y - 1, z).is_solid()
                    {
                        spawn_block_x = x;
                        spawn_block_z = z;
                        spawn_y = y;
                        break 'find_spawn;
                    }
                }
            }
        }
        let spawn_x = spawn_block_x as f32 + 0.5;
        let spawn_z = spawn_block_z as f32 + 0.5;

        let old_keys: Vec<_> = self.subchunk_gpu.keys().copied().collect();
        for key in old_keys { self.delete_subchunk_gpu(key); }

        self.world = new_world;
        self.player = Player::new(vec3(spawn_x, spawn_y, spawn_z));
        // Older worlds have no player.txt and continue to start at their generated spawn.
        if let Ok(saved) = std::fs::read_to_string(save_dir.join("player.txt")) {
            let values: Vec<f32> = saved.split_whitespace()
                .filter_map(|v| v.parse::<f32>().ok())
                .collect();
            if values.len() == 5 && values.iter().all(|v| v.is_finite())
                && values[1] > -64.0 && values[1] < 256.0
                && values[0].abs() < 30_000_000.0 && values[2].abs() < 30_000_000.0
            {
                self.player.position = vec3(values[0], values[1], values[2]);
                self.player.yaw = values[3];
                self.player.pitch = values[4].clamp(-1.54, 1.54);
                self.player.velocity = Vec3::ZERO;
                self.player.fall_peak = values[1];
            }
        }
        self.spawn_pos = vec3(spawn_x, spawn_y, spawn_z);
        self.inventory = Inventory::load(&save_dir.join("inventory.bin")).unwrap_or_default();
        self.chest_inventory = Inventory::default();
        self.open_chest = None;
        self.open_furnace = None;
        self.furnaces = furnace::Furnaces::load_all(&save_dir);
        self.farm = farm::Farm::default();
        self.tower_target = None;
        self.hunger = load_hunger(&save_dir.join("hunger.bin"));
        self.hunger_distance = 0.0;
        self.health = 20.0;
        self.hurt_flash = 0.0;
        self.quake = 0.0;
        self.impact_flash = 0.0;
        self.regen_timer = 0.0;
        self.mobs = Mobs::new(0x9E37_79B9);
        // Meteor dice: one roll right after loading, then one every 20 minutes of play.
        self.meteors = meteor::MeteorSystem::new(meteor_seed());
        self.meteors.on_world_loaded();
        self.cursor = None;
        self.selected_slot = 0;
        self.craft_grid = [None; 9];
        self.craft_table = false;
        self.overlay = OverlayMode::None;
        self.creative = worlds::read_mode(&save_dir) == worlds::GameMode::Creative;
        self.creative_page = 0;
        self.miner.instant = self.creative;
        self.player.flying = self.creative;
        if self.creative {
            self.status_toast = Some(("Creative mode: E = item picker, F = toggle flight, middle-click = pick block".into(), 6.0));
        }
        self.active_world_dir = save_dir;
        self.active_world_slot = Some(slot);
        self.menu_screen = MenuScreen::InGame;
        self.time_of_day = 0.22;
        self.elapsed_time = 0.0;
        self.set_mouse_captured(true);
        true
    }

    fn menu_notice(&mut self, text: impl Into<String>) {
        self.menu_msg = Some((text.into(), miniquad::date::now() + 3.5));
    }

    fn create_new_world(&mut self, mode: worlds::GameMode) {
        let Some(slot) = next_world_slot() else {
            self.menu_notice("World limit reached (10/10)");
            return;
        };
        if worlds::write_mode(&world_dir_for_slot(slot), mode).is_err() || !self.start_world(slot) {
            self.menu_notice("Could not create world");
        }
    }

    /// Permanently deletes a saved world from the menu.
    fn delete_world_slot(&mut self, slot: u8) {
        if self.active_world_slot == Some(slot) {
            self.active_world_slot = None; // never save into a folder that is being removed
        }
        match worlds::delete_world(Path::new("saves"), slot) {
            Ok(()) => self.menu_notice(format!("World {slot} deleted")),
            Err(e) => self.menu_notice(format!("Could not delete world {slot}: {e}")),
        }
        self.menu_screen = if existing_world_slots().is_empty() { MenuScreen::PlayOptions } else { MenuScreen::LoadWorld };
    }

    /// Saves, leaves the current world and returns to the title menu.
    fn exit_to_menu(&mut self) {
        if let Some((b, n)) = self.cursor.take() {
            self.inventory.add(b, n);
        }
        crafting::return_grid_to_inventory(&mut self.inventory, &mut self.craft_grid);
        self.save_all();
        self.active_world_slot = None;
        self.overlay = OverlayMode::None;
        self.lmb_held = false;
        self.rmb_held = false;
        self.miner.reset();
        self.set_mouse_captured(false);
        self.menu_screen = MenuScreen::Title;
    }

    fn open_creative(&mut self) {
        self.overlay = OverlayMode::Creative;
        self.set_mouse_captured(false);
    }

    fn close_creative(&mut self) {
        self.overlay = OverlayMode::None;
        self.set_mouse_captured(true);
    }

    /// Row rectangles of the world list: (world button, delete button).
    fn world_row_rects(sw: f32, i: usize) -> (ui::UiRect, ui::UiRect) {
        let x = (sw - 350.0) * 0.5;
        let y = 132.0 + i as f32 * 39.0;
        (
            ui::UiRect { x, y, w: 250.0, h: 34.0 },
            ui::UiRect { x: x + 256.0, y, w: 94.0, h: 34.0 },
        )
    }

    fn menu_button_rect(sw: f32, sh: f32, row: usize, count: usize) -> ui::UiRect {
        let w = 280.0; let h = 46.0; let gap = 12.0;
        let total = count as f32 * h + count.saturating_sub(1) as f32 * gap;
        ui::UiRect { x: (sw - w) * 0.5, y: sh * 0.5 + 22.0 - total * 0.5 + row as f32 * (h + gap), w, h }
    }

    fn draw_menu_button(&mut self, rect: &ui::UiRect, label: &str, hovered: bool, disabled: bool) {
        let t = (miniquad::date::now() % 100000.0) as f32;
        title::draw_button(&mut self.ui_batch, rect, label, hovered, disabled, t);
    }

    fn draw_menu(&mut self, sw: f32, sh: f32) {
        self.ui_batch.clear();
        let t = (miniquad::date::now() % 100000.0) as f32;
        title::draw_backdrop(&mut self.ui_batch, sw, sh, t, self.mouse_x);
        let big_logo = matches!(self.menu_screen, MenuScreen::Title | MenuScreen::PlayOptions | MenuScreen::NewWorld);
        title::draw_logo(&mut self.ui_batch, sw, sh, t, big_logo);
        title::draw_footer(&mut self.ui_batch, sw, sh);

        match self.menu_screen {
            MenuScreen::Title => {
                for (i, label) in ["PLAY", "QUIT"].iter().enumerate() {
                    let rect = Self::menu_button_rect(sw, sh, i, 2);
                    self.draw_menu_button(&rect, label, rect.contains(self.mouse_x, self.mouse_y), false);
                }
            }
            MenuScreen::PlayOptions => {
                for (i, label) in ["LOAD WORLD", "NEW WORLD", "BACK"].iter().enumerate() {
                    let rect = Self::menu_button_rect(sw, sh, i, 3);
                    let disabled = i == 1 && next_world_slot().is_none();
                    self.draw_menu_button(&rect, label, rect.contains(self.mouse_x, self.mouse_y), disabled);
                }
                let count = existing_world_slots().len();
                let status = format!("WORLDS: {count}/10");
                self.ui_batch.text_shadow((sw - ui::text_pixel_width(&status, 1.5)) * 0.5, sh * 0.82, 1.5, &status, [190, 205, 218, 255]);
            }
            MenuScreen::NewWorld => {
                self.ui_batch.text_shadow((sw - ui::text_pixel_width("CHOOSE A GAME MODE", 2.0)) * 0.5, sh * 0.34, 2.0, "CHOOSE A GAME MODE", [220, 235, 248, 255]);
                let mut hint = "";
                for (i, label) in ["SURVIVAL", "CREATIVE", "BACK"].iter().enumerate() {
                    let rect = Self::menu_button_rect(sw, sh, i, 3);
                    let hov = rect.contains(self.mouse_x, self.mouse_y);
                    if hov {
                        hint = match i {
                            0 => "GATHER, CRAFT, EAT AND SURVIVE",
                            1 => "UNLIMITED BLOCKS, INSTANT MINING, NO DAMAGE, FLY",
                            _ => "",
                        };
                    }
                    self.draw_menu_button(&rect, label, hov, false);
                }
                if !hint.is_empty() {
                    self.ui_batch.text_shadow((sw - ui::text_pixel_width(hint, 1.5)) * 0.5, sh * 0.84, 1.5, hint, [190, 205, 218, 255]);
                }
            }
            MenuScreen::LoadWorld => {
                self.ui_batch.text_shadow((sw - ui::text_pixel_width("SELECT A WORLD", 2.0)) * 0.5, 92.0, 2.0, "SELECT A WORLD", [220, 235, 248, 255]);
                let slots = existing_world_slots();
                if slots.is_empty() {
                    self.ui_batch.text_shadow((sw - ui::text_pixel_width("NO SAVED WORLDS", 1.8)) * 0.5, sh * 0.5, 1.8, "NO SAVED WORLDS", [190, 205, 218, 255]);
                }
                for (i, slot) in slots.iter().enumerate() {
                    let (row, del) = Self::world_row_rects(sw, i);
                    let mode = worlds::read_mode(&world_dir_for_slot(*slot));
                    let label = format!("WORLD {slot}  {}", mode.label());
                    self.draw_menu_button(&row, &label, row.contains(self.mouse_x, self.mouse_y), false);
                    let hov = del.contains(self.mouse_x, self.mouse_y);
                    self.ui_batch.rect(del.x, del.y, del.w, del.h, if hov { [176, 58, 52, 250] } else { [104, 38, 38, 245] });
                    self.ui_batch.rect_outline(del.x, del.y, del.w, del.h, 2.0, [226, 150, 140, 255]);
                    let tw = ui::text_pixel_width("DELETE", 1.8);
                    self.ui_batch.text_shadow(del.x + (del.w - tw) * 0.5, del.y + 10.0, 1.8, "DELETE", [255, 236, 232, 255]);
                }
                let back = ui::UiRect { x: (sw - 180.0) * 0.5, y: sh - 58.0, w: 180.0, h: 38.0 };
                self.draw_menu_button(&back, "BACK", back.contains(self.mouse_x, self.mouse_y), false);
            }
            MenuScreen::ConfirmDelete(slot) => {
                let mode = worlds::read_mode(&world_dir_for_slot(slot));
                let title = format!("DELETE WORLD {slot}?");
                self.ui_batch.text_shadow((sw - ui::text_pixel_width(&title, 3.0)) * 0.5, sh * 0.30, 3.0, &title, [255, 140, 130, 255]);
                for (k, line) in [
                    format!("{} WORLD", mode.label()),
                    "THE TERRAIN, CHESTS, FURNACES AND YOUR INVENTORY".to_string(),
                    "IN THIS WORLD WILL BE ERASED. THIS CANNOT BE UNDONE.".to_string(),
                ].iter().enumerate() {
                    self.ui_batch.text_shadow((sw - ui::text_pixel_width(line, 1.5)) * 0.5, sh * 0.30 + 46.0 + k as f32 * 20.0, 1.5, line, [214, 222, 232, 255]);
                }
                let cancel = Self::menu_button_rect(sw, sh, 0, 2);
                self.draw_menu_button(&cancel, "CANCEL", cancel.contains(self.mouse_x, self.mouse_y), false);
                let del = Self::menu_button_rect(sw, sh, 1, 2);
                let hov = del.contains(self.mouse_x, self.mouse_y);
                self.ui_batch.rect(del.x, del.y, del.w, del.h, if hov { [176, 58, 52, 250] } else { [112, 40, 40, 245] });
                self.ui_batch.rect_outline(del.x, del.y, del.w, del.h, 2.0, [226, 150, 140, 255]);
                let tw = ui::text_pixel_width("DELETE FOREVER", 2.0);
                self.ui_batch.text_shadow(del.x + (del.w - tw) * 0.5, del.y + (del.h - 14.0) * 0.5, 2.0, "DELETE FOREVER", [255, 236, 232, 255]);
            }
            MenuScreen::InGame => {}
        }

        if let Some((msg, until)) = &self.menu_msg {
            if miniquad::date::now() < *until {
                let tw = ui::text_pixel_width(msg, 1.8);
                self.ui_batch.rect((sw - tw) * 0.5 - 12.0, sh - 70.0, tw + 24.0, 28.0, [16, 22, 30, 235]);
                self.ui_batch.text_shadow((sw - tw) * 0.5, sh - 64.0, 1.8, msg, [165, 245, 175, 255]);
            }
        }

        if !self.ui_batch.indices.is_empty() {
            self.ctx.buffer_update(self.ui_vb, BufferSource::slice(&self.ui_batch.vertices));
            self.ctx.buffer_update(self.ui_ib, BufferSource::slice(&self.ui_batch.indices));
            let ortho = Mat4::orthographic_rh_gl(0.0, sw, sh, 0.0, -1.0, 1.0);
            self.ctx.apply_pipeline(&self.ui_pipeline);
            self.ctx.apply_bindings(&self.ui_bindings);
            self.ctx.apply_uniforms(UniformsSource::table(&UiUniforms { mvp: ortho }));
            self.ctx.draw(0, self.ui_batch.indices.len() as i32, 1);
        }
    }

    fn sky_lighting_params(&self) -> ([f32; 3], f32, Vec3) {
        let angle = self.time_of_day * std::f32::consts::TAU;
        let sun_dir = vec3(angle.cos(), angle.sin(), 0.28).normalize();
        let elevation = sun_dir.y;

        let season_tint = self.seasons.sky_tint();
        let weather_tint = self.seasons.weather_tint();
        let day_sky = vec3(0.50, 0.77, 0.96) * season_tint * weather_tint;
        let sunset_sky = vec3(0.86, 0.48, 0.30) * season_tint * weather_tint;
        let night_sky = vec3(0.05, 0.07, 0.14) * weather_tint;

        let sky_rgb = if elevation >= 0.18 {
            let t = ((elevation - 0.18) / 0.35).clamp(0.0, 1.0);
            sunset_sky.lerp(day_sky, t)
        } else if elevation >= -0.15 {
            let t = ((elevation + 0.15) / 0.33).clamp(0.0, 1.0);
            night_sky.lerp(sunset_sky, t)
        } else {
            night_sky
        };

        let sun_intensity = ((elevation + 0.18) / 0.52).clamp(0.16, 1.0);
        ([sky_rgb.x, sky_rgb.y, sky_rgb.z], sun_intensity, sun_dir)
    }

    fn time_label(&self) -> &'static str {
        let t = self.time_of_day;
        if (0.12..0.38).contains(&t) {
            "Noon"
        } else if (0.38..0.56).contains(&t) {
            "Sunset"
        } else if (0.56..0.92).contains(&t) {
            "Night"
        } else {
            "Sunrise"
        }
    }

    fn trigger_save(&mut self) {
        let saved = self.save_all();
        self.status_toast = Some((
            if saved > 0 {
                format!("Saved {saved} modified chunk(s) to HDD")
            } else {
                "World saved (up to date)".into()
            },
            2.5,
        ));
    }

    fn handle_pause_action(&mut self, action: PauseAction) {
        match action {
            PauseAction::Resume => {
                self.overlay = OverlayMode::None;
                self.set_mouse_captured(true);
            }
            PauseAction::RenderDistDown => {
                self.render_distance = (self.render_distance - 1).max(3);
            }
            PauseAction::RenderDistUp => {
                self.render_distance = (self.render_distance + 1).min(10);
            }
            PauseAction::CycleTimePreset => {
                self.time_of_day = if self.time_of_day < 0.35 {
                    0.48
                } else if self.time_of_day < 0.70 {
                    0.75
                } else {
                    0.22
                };
            }
            PauseAction::ToggleDayCycle => {
                self.day_cycle_enabled = !self.day_cycle_enabled;
            }
            PauseAction::SaveWorld => {
                self.trigger_save();
            }
            PauseAction::MainMenu => {
                self.exit_to_menu();
            }
            PauseAction::Quit => {
                self.save_all();
                window::quit();
            }
        }
    }
}

impl EventHandler for RustCraft {
    fn update(&mut self) {
        let now = Instant::now();
        let raw_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let dt = raw_dt.clamp(0.0005, 0.05);

        self.elapsed_time += dt;
        self.hurt_flash = (self.hurt_flash - dt).max(0.0);
        self.quake = (self.quake - dt * 0.9).max(0.0);
        self.impact_flash = (self.impact_flash - dt * 1.6).max(0.0);
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        if raw_dt > 0.0001 {
            let inst_fps = (1.0 / raw_dt).min(999.0);
            self.fps_smooth += (inst_fps - self.fps_smooth) * 0.1;
            self.frame_ms_smooth += (raw_dt * 1000.0 - self.frame_ms_smooth) * 0.1;
        }

        if let Some((_, ttl)) = &mut self.status_toast {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.status_toast = None;
            }
        }

        if self.menu_screen != MenuScreen::InGame { return; }

        self.seasons.tick(dt);

        // Adaptive view distance: if the frame time stays high, shrink the view a little so
        // the game stays smooth on weak GPUs/CPUs. (Never raises it again by itself.)
        if self.overlay == OverlayMode::None && raw_dt > 0.0001 {
            if self.frame_ms_smooth > 30.0 {
                self.slow_timer += raw_dt;
            } else {
                self.slow_timer = (self.slow_timer - raw_dt * 2.0).max(0.0);
            }
            if self.slow_timer > 6.0 && self.render_distance > 4 {
                self.render_distance -= 1;
                self.slow_timer = -4.0;
                self.status_toast = Some((format!("Auto-lowered view distance to {} for smoother play", self.render_distance), 3.0));
            }
        }

        // Furnaces keep smelting while their screen is open; crops keep growing.
        self.furnaces.tick(dt);
        self.furnace_sync += dt;
        if self.furnace_sync >= 0.5 {
            self.furnace_sync = 0.0;
            self.sync_furnace_blocks();
        }
        self.farm.tick(dt * self.seasons.crop_growth_multiplier(), &mut self.world, self.player.position);
        self.tower_timer -= dt;
        if self.tower_timer <= 0.0 {
            self.tower_timer = 0.5;
            self.tower_target = structures::nearest_tower(
                self.player.position.x.floor() as i32,
                self.player.position.z.floor() as i32,
                1,
            );
        }
        self.player.zoom = self.overlay == OverlayMode::None
            && self.rmb_held
            && self.inventory.block_in(self.selected_slot) == Some(block::BlockId::Spyglass);

        if self.overlay == OverlayMode::None {
            if self.day_cycle_enabled {
                self.time_of_day = (self.time_of_day + dt / 480.0) % 1.0;
            }
            let previous_position = self.player.position;
            self.player.update(dt, &self.world);

            // Survival: fall damage, distance-based hunger, hunger-gated regeneration, and mobs.
            let fall = std::mem::take(&mut self.player.fall_damage);
            if fall > 0.0 {
                self.damage_player(fall);
            }
            let travelled = glam::Vec2::new(
                self.player.position.x - previous_position.x,
                self.player.position.z - previous_position.z,
            ).length();
            if !self.player.flying {
                self.hunger_distance += travelled;
            }
            if self.creative {
                self.hunger = 20.0;
                self.health = 20.0;
                self.hunger_distance = 0.0;
            }
            while self.hunger_distance >= 50.0 {
                self.hunger_distance -= 50.0;
                self.hunger = (self.hunger - 1.0).max(0.0);
            }
            self.regen_timer += dt;
            if self.hunger >= 18.0 && self.health < 20.0 && self.regen_timer >= 4.0 {
                self.health = (self.health + 1.0).min(20.0);
                self.hunger = (self.hunger - 1.0).max(0.0);
                self.regen_timer = 0.0;
            } else if self.hunger <= 0.0 && self.regen_timer >= 5.0 {
                self.damage_player(1.0);
                self.regen_timer = 0.0;
            }
            let (_, sun, _) = self.sky_lighting_params();
            let (night, day) = (sun <= 0.45, sun >= 0.9);
            let p = self.player.position;
            let events = self.mobs.update(dt, &self.world, [p.x, p.y, p.z], night, day);
            if events.player_damage > 0.0 {
                self.damage_player(events.player_damage);
            }
            for exp in events.explosions {
                let ex = exp[0].floor() as i32;
                let ey = exp[1].floor() as i32;
                let ez = exp[2].floor() as i32;
                for dy in -2..=2 {
                    for dz in -2..=2 {
                        for dx in -2..=2 {
                            if dx * dx + dy * dy + dz * dz <= 5 {
                                let (bx, by, bz) = (ex + dx, ey + dy, ez + dz);
                                let b = self.world.get_block(bx, by, bz);
                                if b.is_breakable() && b != block::BlockId::Obsidian {
                                    self.world.break_block(bx, by, bz);
                                }
                            }
                        }
                    }
                }
                self.remesh_after_edit(ex, ey, ez);
                self.rebuild_dirty_subchunks(8);
            }

            // Random meteorite strikes (rolled on load and every 20 minutes of play).
            let mev = self.meteors.update(dt, &self.world, [p.x, p.y, p.z], self.render_distance);
            if !mev.spawned.is_empty() {
                self.status_toast = Some(("A meteor streaks across the sky!".into(), 4.0));
            }
            for target in mev.impacts {
                self.meteor_impact(target);
            }

            // Hold-to-mine (with break time + delay) / hold-to-place repeat
            self.update_mining(dt);
            self.place_cooldown = (self.place_cooldown - dt).max(0.0);
            if self.player.mouse_captured && self.rmb_held && self.place_cooldown <= 0.0 {
                self.place_action();
                self.place_cooldown = 0.20;
            }
        }

        let unloaded = self
            .world
            .request_chunks_around(self.player.position, self.render_distance);
        for (cx, cz) in unloaded {
            for sy in 0..SUBCHUNKS_PER_COL {
                self.delete_subchunk_gpu((cx, sy, cz));
            }
        }

        // Budget GPU mesh uploads to max 3 subchunks per frame for stutter-free movement on i3.
        self.rebuild_dirty_subchunks(3);
    }

    fn draw(&mut self) {
        let (sw, sh) = window::screen_size();
        let aspect = sw / sh.max(1.0);
        let far = (self.render_distance as f32 + 2.0) * 16.0;
        let projection = Mat4::perspective_rh_gl(self.player.current_fov.to_radians(), aspect, 0.1, far);
        let mut view = self.player.get_view_matrix();
        if self.quake > 0.0 {
            let t = self.elapsed_time;
            let a = self.quake * self.quake.min(1.0) * 0.12;
            view = Mat4::from_translation(vec3((t * 53.0).sin() * a, (t * 61.0).cos() * a, 0.0)) * view;
        }
        let vp = projection * view;
        let frustum = Frustum::from_view_proj(vp);

        let (sky_rgb, sun_intensity, sun_dir) = self.sky_lighting_params();
        let (clear_rgb, fog_start, fog_end) = if self.player.eyes_in_water {
            ([0.07, 0.24, 0.48], 2.0, 26.0)
        } else {
            let fe = (self.render_distance as f32 * 16.0 - 6.0).max(24.0);
            (sky_rgb, fe * 0.58, fe)
        };

        self.ctx
            .begin_default_pass(PassAction::clear_color(clear_rgb[0], clear_rgb[1], clear_rgb[2], 1.0));

        if self.menu_screen != MenuScreen::InGame {
            self.draw_menu(sw, sh);
            self.ctx.end_render_pass();
            self.ctx.commit_frame();
            return;
        }

        // 1. Sky pass: Sun & Moon quads
        if !self.player.eyes_in_water {
            let mut sky_view = view;
            sky_view.w_axis = Vec4::new(0.0, 0.0, 0.0, 1.0);
            self.ctx.apply_pipeline(&self.sky_pipeline);
            self.ctx.apply_bindings(&self.sky_bindings);

            // Sun
            let sun_pos = sun_dir * 40.0;
            let sun_rot = Mat4::look_at_rh(sun_pos, Vec3::ZERO, Vec3::Y).inverse();
            let sun_mvp = projection * sky_view * sun_rot * Mat4::from_scale(Vec3::splat(3.8));
            self.ctx.apply_uniforms(UniformsSource::table(&LineUniforms {
                mvp: sun_mvp,
                line_color: [1.0, 0.94, 0.68, 1.0],
            }));
            self.ctx.draw(0, 6, 1);

            // Moon
            let moon_pos = -sun_dir * 40.0;
            let moon_rot = Mat4::look_at_rh(moon_pos, Vec3::ZERO, Vec3::Y).inverse();
            let moon_mvp = projection * sky_view * moon_rot * Mat4::from_scale(Vec3::splat(2.7));
            self.ctx.apply_uniforms(UniformsSource::table(&LineUniforms {
                mvp: moon_mvp,
                line_color: [0.85, 0.90, 1.0, 1.0],
            }));
            self.ctx.draw(0, 6, 1);
        }

        let eye = self.player.eye_position();
        let max_dist_sq = (self.render_distance as f32 * 16.0 + 16.0).powi(2);

        // Collect frustum-visible subchunks once for both opaque and translucent passes.
        let mut visible_keys: Vec<(f32, (i32, usize, i32))> = Vec::with_capacity(self.subchunk_gpu.len());
        for (&(cx, sy, cz), _) in &self.subchunk_gpu {
            let ox = (cx * CHUNK_SIZE) as f32;
            let oy = (sy as i32 * SUBCHUNK_SIZE) as f32;
            let oz = (cz * CHUNK_SIZE) as f32;
            let min = vec3(ox, oy, oz);
            let max = min + Vec3::splat(16.0);
            let center = min + Vec3::splat(8.0);
            let dx = center.x - eye.x;
            let dz = center.z - eye.z;
            let d2 = dx * dx + dz * dz;
            if d2 <= max_dist_sq && frustum.intersects_aabb(min, max) {
                visible_keys.push((d2, (cx, sy, cz)));
            }
        }

        // 2. Opaque & alpha-cutout world pass (front-to-back reduces overdraw on 128 MB GPU!)
        visible_keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.ctx.apply_pipeline(&self.opaque_pipeline);
        for &(_, key) in &visible_keys {
            if let Some(gpu) = self.subchunk_gpu.get(&key) {
                if let Some(m) = &gpu.opaque {
                    let offset = [
                        (key.0 * CHUNK_SIZE) as f32,
                        (key.1 as i32 * SUBCHUNK_SIZE) as f32,
                        (key.2 * CHUNK_SIZE) as f32,
                    ];
                    self.ctx.apply_bindings(&m.bindings);
                    self.ctx.apply_uniforms(UniformsSource::table(&ChunkUniforms {
                        mvp: vp,
                        chunk_offset: offset,
                        _pad0: 0.0,
                        camera_pos: [eye.x, eye.y, eye.z],
                        time: self.elapsed_time,
                        fog_color: clear_rgb,
                        sun_intensity,
                        fog_start,
                        fog_end,
                    }));
                    self.ctx.draw(0, m.index_count, 1);
                }
            }
        }

        // 2b. Mobs (PNG-textured animated boxes, depth-tested against terrain)
        self.ctx.apply_pipeline(&self.mob_pipeline);
        self.ctx.apply_bindings(&self.mob_bindings);
        let mob_light = sun_intensity.max(0.35);
        for m in &self.mobs.list {
            let (dx, dz) = (m.pos[0] - eye.x, m.pos[2] - eye.z);
            if dx * dx + dz * dz > 70.0 * 70.0 {
                continue;
            }
            let swell = if m.kind == mobs::MobKind::Creeper && m.fuse > 0.0 {
                1.0 + (m.fuse * 0.24) * (1.0 + 0.15 * (m.fuse * 20.0).sin())
            } else {
                1.0
            };
            let base = Mat4::from_translation(vec3(m.pos[0], m.pos[1], m.pos[2]))
                * Mat4::from_rotation_y(m.yaw)
                * Mat4::from_scale(vec3(m.scale * swell, m.scale * swell, m.scale * swell));
            let flash = if m.hurt > 0.0 {
                [1.0, 0.35, 0.35, 0.45]
            } else if m.kind == mobs::MobKind::Creeper && m.fuse > 0.0 && ((m.fuse * 10.0) as i32) % 2 == 0 {
                [1.0, 1.0, 1.0, 0.72]
            } else {
                [mob_light, mob_light, mob_light, 0.0]
            };

            let swing = m.walk_phase.sin() * 0.45;
            for part in mobs::parts(m.kind) {
                let anim_rot = match part.anim {
                    mobs::LimbAnim::Static => Mat4::IDENTITY,
                    mobs::LimbAnim::LegA | mobs::LimbAnim::ArmB => Mat4::from_rotation_x(swing),
                    mobs::LimbAnim::LegB | mobs::LimbAnim::ArmA => Mat4::from_rotation_x(-swing),
                    mobs::LimbAnim::WingL => Mat4::from_rotation_z((self.elapsed_time * 18.0).sin() * 0.45),
                    mobs::LimbAnim::WingR => Mat4::from_rotation_z(-(self.elapsed_time * 18.0).sin() * 0.45),
                };
                let model = base
                    * Mat4::from_translation(vec3(part.center[0], part.center[1], part.center[2]))
                    * anim_rot
                    * Mat4::from_scale(vec3(part.size[0], part.size[1], part.size[2]));
                let (bindings, uv_rect) = if part.quadrant == 0 {
                    (&self.mob_head_bindings, mobs::head_uv_rect(m.kind))
                } else {
                    (&self.mob_bindings, mobs::part_uv_rect(m.kind, part.quadrant))
                };
                self.ctx.apply_bindings(bindings);
                self.ctx.apply_uniforms(UniformsSource::table(&MobUniforms {
                    mvp: vp * model,
                    uv_rect,
                    tint: flash,
                }));
                self.ctx.draw(0, self.mob_index_count, 1);
            }
        }

        // Restore the regular cube mesh for projectiles.
        self.ctx.apply_bindings(&self.mob_bindings);

        // 2c. Skeleton/Stray bone-arrow projectiles
        for pr in &self.mobs.projectiles {
            let model = Mat4::from_translation(vec3(pr.pos[0], pr.pos[1], pr.pos[2]))
                * Mat4::from_scale(vec3(0.14, 0.14, 0.42));
            self.ctx.apply_uniforms(UniformsSource::table(&MobUniforms {
                mvp: vp * model,
                uv_rect: mobs::part_uv_rect(mobs::MobKind::Skeleton, 0),
                tint: [mob_light, mob_light, mob_light, 0.0],
            }));
            self.ctx.draw(0, self.mob_index_count, 1);
        }

        // 2d. Falling meteors: a spinning glowing rock with a long, smoothly tapering fiery
        // trail (many small overlapping cubes, so it reads as one continuous streak).
        for mt in &self.meteors.falling {
            let pos = vec3(mt.pos[0], mt.pos[1], mt.pos[2]);
            let dir = vec3(mt.vel[0], mt.vel[1], mt.vel[2]).normalize_or_zero();
            let t = self.elapsed_time;
            let spin = Mat4::from_rotation_y(t * 2.4) * Mat4::from_rotation_x(t * 1.7);
            let uv_rect = mobs::part_uv_rect(mobs::MobKind::Spider, 3);
            // Grows from a speck as it enters the sky instead of popping in at full size.
            let grow = (mt.age / 0.8).clamp(0.15, 1.0);
            const SEGMENTS: i32 = 28;
            for i in (1..=SEGMENTS).rev() {
                let f = i as f32 / SEGMENTS as f32; // 0 = head, 1 = tail end
                let flicker = 1.0 + 0.12 * (t * 40.0 + i as f32 * 1.7).sin();
                let size = (2.4 * (1.0 - f).powf(0.8) + 0.25) * flicker * grow;
                let tint = [1.0, 0.30 + 0.55 * (1.0 - f), 0.05 + 0.35 * (1.0 - f) * (1.0 - f), 0.85 - 0.25 * f];
                let at = pos - dir * (f * 26.0);
                let model = Mat4::from_translation(at) * spin * Mat4::from_scale(vec3(size, size, size));
                self.ctx.apply_uniforms(UniformsSource::table(&MobUniforms { mvp: vp * model, uv_rect, tint }));
                self.ctx.draw(0, self.mob_index_count, 1);
            }
            // Hot core and a larger soft glow shell around it.
            let pulse = 1.0 + 0.06 * (t * 12.0).sin();
            for (size, tint) in [(3.0 * pulse * grow, [1.0, 0.55, 0.20, 0.25]), (2.2 * grow, [1.0, 0.85, 0.55, 0.0])] {
                let model = Mat4::from_translation(pos) * spin * Mat4::from_scale(vec3(size, size, size));
                self.ctx.apply_uniforms(UniformsSource::table(&MobUniforms { mvp: vp * model, uv_rect, tint }));
                self.ctx.draw(0, self.mob_index_count, 1);
            }
        }

        // 3. Translucent pass (Water & Ice, back-to-front)
        self.ctx.apply_pipeline(&self.trans_pipeline);
        for &(_, key) in visible_keys.iter().rev() {
            if let Some(gpu) = self.subchunk_gpu.get(&key) {
                if let Some(m) = &gpu.trans {
                    let offset = [
                        (key.0 * CHUNK_SIZE) as f32,
                        (key.1 as i32 * SUBCHUNK_SIZE) as f32,
                        (key.2 * CHUNK_SIZE) as f32,
                    ];
                    self.ctx.apply_bindings(&m.bindings);
                    self.ctx.apply_uniforms(UniformsSource::table(&ChunkUniforms {
                        mvp: vp,
                        chunk_offset: offset,
                        _pad0: 0.0,
                        camera_pos: [eye.x, eye.y, eye.z],
                        time: self.elapsed_time,
                        fog_color: clear_rgb,
                        sun_intensity,
                        fog_start,
                        fog_end,
                    }));
                    self.ctx.draw(0, m.index_count, 1);
                }
            }
        }

        // 4. Targeted block wireframe
        let ray_hit = self.world.raycast(eye, self.player.get_direction());
        let mine_frac = self.miner.fraction();
        if let Some(hit) = &ray_hit {
            self.ctx.apply_pipeline(&self.line_pipeline);
            self.ctx.apply_bindings(&self.selection_bindings);
            // The selection box follows the block's real height (slabs are half a block).
            let model = Mat4::from_translation(vec3(
                hit.block.0 as f32,
                hit.block.1 as f32,
                hit.block.2 as f32,
            )) * Mat4::from_scale(vec3(1.0, hit.hit_block.box_height(), 1.0));
            self.ctx.apply_uniforms(UniformsSource::table(&LineUniforms {
                mvp: vp * model,
                line_color: [0.08 + 0.8 * mine_frac, 0.08, 0.10, 1.0],
            }));
            self.ctx.draw(0, 24, 1);
            if mine_frac > 0.0 {
                // Shrinking-gap inner cube = break progress feedback.
                let inner = Mat4::from_translation(vec3(0.5, 0.5, 0.5))
                    * Mat4::from_scale(Vec3::splat(0.08 + 0.92 * mine_frac))
                    * Mat4::from_translation(vec3(-0.5, -0.5, -0.5));
                self.ctx.apply_uniforms(UniformsSource::table(&LineUniforms {
                    mvp: vp * model * inner,
                    line_color: [0.95, 0.15, 0.1, 1.0],
                }));
                self.ctx.draw(0, 24, 1);
            }
        }

        // 5. 2D HUD & Overlays
        self.ui_batch.clear();
        if self.player.eyes_in_water {
            self.ui_batch.rect(0.0, 0.0, sw, sh, [28, 78, 156, 72]);
        }

        if self.impact_flash > 0.0 {
            self.ui_batch.rect(0.0, 0.0, sw, sh, [255, 170, 70, (self.impact_flash * 160.0) as u8]);
        }
        if self.hurt_flash > 0.0 {
            let a = (self.hurt_flash / 0.3 * 110.0) as u8;
            self.ui_batch.rect(0.0, 0.0, sw, sh, [200, 20, 20, a]);
        }

        if self.overlay == OverlayMode::None {
            draw_crosshair(&mut self.ui_batch, sw, sh);
            let frac = self.miner.fraction();
            if frac > 0.0 {
                let (bx, by) = ((sw * 0.5 - 22.0).round(), (sh * 0.5 + 18.0).round());
                self.ui_batch.rect(bx - 1.0, by - 1.0, 46.0, 6.0, [10, 10, 12, 200]);
                self.ui_batch.rect(bx, by, 44.0 * frac, 4.0, [240, 70, 50, 255]);
            }
        }

        draw_hotbar(&mut self.ui_batch, sw, sh, &self.inventory, self.selected_slot);
        if self.creative {
            let label = "CREATIVE MODE";
            let tw = ui::text_pixel_width(label, 1.6);
            self.ui_batch.rect(sw - tw - 22.0, 8.0, tw + 14.0, 22.0, [16, 22, 34, 170]);
            self.ui_batch.text_shadow(sw - tw - 15.0, 13.0, 1.6, label, [140, 200, 255, 255]);
        } else {
            draw_hearts(&mut self.ui_batch, sw, sh, self.health);
            draw_hunger(&mut self.ui_batch, sw, sh, self.hunger);
        }

        if self.show_debug {
            let p = self.player.position;
            let pcx = (p.x.floor() as i32).div_euclid(CHUNK_SIZE);
            let pcz = (p.z.floor() as i32).div_euclid(CHUNK_SIZE);
            let mode = if self.player.in_water {
                "SWIM"
            } else if self.player.sneak_held {
                "SNEAK"
            } else if self.player.sprint_held && self.player.forward {
                "SPRINT"
            } else {
                "WALK"
            };
            let target_str = match &ray_hit {
                Some(h) => format!(
                    "{} @ ({}, {}, {})",
                    h.hit_block.name(),
                    h.block.0,
                    h.block.1,
                    h.block.2
                ),
                None => "None".into(),
            };
            let vram_mb = self.total_mesh_bytes as f32 / (1024.0 * 1024.0);
            let lines = [
                format!("RustCraft (Low-Spec Edition)  FPS: {:.0} ({:.1} ms)", self.fps_smooth, self.frame_ms_smooth),
                format!("XYZ: {:.2} / {:.2} / {:.2}  Chunk: ({}, {})  Mode: {}", p.x, p.y, p.z, pcx, pcz, mode),
                format!("Target: {}", target_str),
                format!(
                    "Cols: {}  Subchunks: {}  Mobs: {}  VRAM: {:.2} MB  View: {} ch",
                    self.world.chunks.len(),
                    self.subchunk_gpu.len(),
                    self.mobs.list.len(),
                    vram_mb,
                    self.render_distance
                ),
                format!(
                    "Time: {} ({:.0}%) | {} Day {} | {}",
                    self.time_label(),
                    self.time_of_day * 100.0,
                    self.seasons.season().label(),
                    self.seasons.season_day(),
                    self.seasons.weather().label()
                ),
            ];
            let box_h = lines.len() as f32 * 18.0 + 12.0;
            let box_w = lines.iter().map(|l| ui::text_pixel_width(l, 1.8)).fold(0.0, f32::max) + 16.0;
            self.ui_batch.rect(8.0, 8.0, box_w, box_h, [14, 16, 22, 175]);
            for (i, line) in lines.iter().enumerate() {
                self.ui_batch.text_shadow(16.0, 15.0 + i as f32 * 18.0, 1.8, line, [235, 240, 248, 255]);
            }
        } else {
            let hint = if self.player.mouse_captured {
                "WASD Move | Space Jump | E Inv | C Craft | F3 Info | Esc Menu"
            } else {
                "Click game to capture mouse | E Inventory | F3 Info | Esc Menu"
            };
            let hint_w = ui::text_pixel_width(hint, 1.6) + 12.0;
            self.ui_batch.rect(8.0, 8.0, hint_w, 24.0, [14, 16, 22, 140]);
            self.ui_batch.text_shadow(14.0, 14.0, 1.6, hint, [235, 240, 248, 240]);
        }

        if let Some((msg, ttl)) = &self.status_toast {
            // Above the hearts/hotbar (never over the info panel), clamped to the window and
            // fading out during its last half second.
            let scale = 1.8;
            let max_chars = (((sw - 40.0) / (6.0 * scale)).floor() as usize).max(8);
            let shown: String = if msg.chars().count() > max_chars {
                msg.chars().take(max_chars - 3).collect::<String>() + "..."
            } else {
                msg.clone()
            };
            let fade = (ttl / 0.5).clamp(0.0, 1.0);
            let tw = ui::text_pixel_width(&shown, scale);
            let ty = sh - 44.0 - 16.0 - 40.0 - 34.0;
            self.ui_batch
                .rect((sw - tw) * 0.5 - 10.0, ty, tw + 20.0, 26.0, [16, 20, 28, (200.0 * fade) as u8]);
            self.ui_batch
                .text_shadow((sw - tw) * 0.5, ty + 7.0, scale, &shown, [165, 245, 175, (255.0 * fade) as u8]);
        }

        if self.overlay == OverlayMode::None {
            let tower = self.tower_target.map(|(ax, az)| {
                (ax as f32 + 0.5 - self.player.position.x, az as f32 + 0.5 - self.player.position.z)
            });
            ui::draw_compass(&mut self.ui_batch, sw, self.player.yaw, tower);
        }

        match self.overlay {
            OverlayMode::Inventory => {
                let side = self.craft_grid_side();
                let output = crafting::match_grid(&self.craft_grid, side).map(|(_, b, n)| (b, n));
                draw_crafting_inventory(
                    &mut self.ui_batch,
                    sw,
                    sh,
                    self.mouse_x,
                    self.mouse_y,
                    &self.inventory,
                    &self.inventory.armor,
                    &self.craft_grid,
                    output,
                    &self.cursor,
                    self.selected_slot,
                    self.craft_table,
                    self.show_recipe_book,
                    self.recipe_craftable_only,
                    self.recipe_page,
                );
            }
            OverlayMode::Chest => {
                draw_chest_storage(
                    &mut self.ui_batch, sw, sh, self.mouse_x, self.mouse_y,
                    &self.chest_inventory, &self.inventory, &self.cursor,
                );
            }
            OverlayMode::Furnace => {
                if let Some(pos) = self.open_furnace {
                    let dir = self.active_world_dir.clone();
                    let st = *self.furnaces.get_or_load(&dir, pos);
                    ui::draw_furnace(
                        &mut self.ui_batch, sw, sh, self.mouse_x, self.mouse_y,
                        &st, &self.inventory, &self.cursor, miniquad::date::now() as f32,
                    );
                }
            }
            OverlayMode::Creative => {
                draw_creative(
                    &mut self.ui_batch, sw, sh, self.mouse_x, self.mouse_y,
                    &self.creative_items, self.creative_page, &self.inventory, self.selected_slot,
                );
            }
            OverlayMode::PauseMenu => {
                let time_lbl = self.time_label();
                draw_pause_menu(
                    &mut self.ui_batch,
                    sw,
                    sh,
                    self.mouse_x,
                    self.mouse_y,
                    self.render_distance,
                    self.day_cycle_enabled,
                    time_lbl,
                    if self.creative { "CREATIVE MODE" } else { "SURVIVAL MODE" },
                );
            }
            OverlayMode::None => {}
        }

        if !self.ui_batch.indices.is_empty() {
            self.ctx
                .buffer_update(self.ui_vb, BufferSource::slice(&self.ui_batch.vertices));
            self.ctx
                .buffer_update(self.ui_ib, BufferSource::slice(&self.ui_batch.indices));

            let ortho = Mat4::orthographic_rh_gl(0.0, sw, sh, 0.0, -1.0, 1.0);
            self.ctx.apply_pipeline(&self.ui_pipeline);
            self.ctx.apply_bindings(&self.ui_bindings);
            self.ctx
                .apply_uniforms(UniformsSource::table(&UiUniforms { mvp: ortho }));
            self.ctx.draw(0, self.ui_batch.indices.len() as i32, 1);
        }

        self.ctx.end_render_pass();
        self.ctx.commit_frame();
    }

    fn key_down_event(&mut self, key: KeyCode, mods: KeyMods, repeat: bool) {
        if self.menu_screen != MenuScreen::InGame {
            if !repeat && key == KeyCode::Escape {
                self.menu_screen = match self.menu_screen {
                    MenuScreen::NewWorld | MenuScreen::LoadWorld => MenuScreen::PlayOptions,
                    MenuScreen::ConfirmDelete(_) => MenuScreen::LoadWorld,
                    _ => MenuScreen::Title,
                };
            }
            return;
        }
        self.shift_held = mods.shift;
        if matches!(key, KeyCode::LeftShift | KeyCode::RightShift) {
            self.shift_held = true;
        }
        if !repeat {
            match key {
                KeyCode::Escape => {
                    match self.overlay {
                        OverlayMode::None => {
                            self.overlay = OverlayMode::PauseMenu;
                            self.set_mouse_captured(false);
                        }
                        OverlayMode::Inventory => self.close_inventory(),
                        OverlayMode::Chest => self.close_chest_storage(),
                        OverlayMode::Furnace => self.close_furnace_ui(),
                        OverlayMode::Creative => self.close_creative(),
                        OverlayMode::PauseMenu => self.close_overlay(),
                    }
                    return;
                }
                KeyCode::C => {
                    match self.overlay {
                        OverlayMode::None => self.open_crafting(false, true),
                        OverlayMode::Inventory => {
                            self.show_recipe_book = !self.show_recipe_book;
                        }
                        _ => {}
                    }
                    return;
                }
                KeyCode::E => {
                    match self.overlay {
                        OverlayMode::None if self.creative => self.open_creative(),
                        OverlayMode::None => self.open_crafting(false, true),
                        OverlayMode::Inventory => self.close_inventory(),
                        OverlayMode::Chest => self.close_chest_storage(),
                        OverlayMode::Furnace => self.close_furnace_ui(),
                        OverlayMode::Creative => self.close_creative(),
                        OverlayMode::PauseMenu => {}
                    }
                    return;
                }
                KeyCode::F if self.creative => {
                    self.player.flying = !self.player.flying;
                    self.player.velocity.y = 0.0;
                    self.player.fall_peak = self.player.position.y;
                    self.status_toast = Some((
                        if self.player.flying { "Flying enabled (Space up, Shift down)" } else { "Flying disabled" }.into(),
                        2.0,
                    ));
                    return;
                }
                KeyCode::F => return,
                KeyCode::F3 => {
                    self.show_debug = !self.show_debug;
                    return;
                }
                KeyCode::F5 => {
                    self.trigger_save();
                    return;
                }
                KeyCode::F8 => {
                    // Test/cheat key: skip the dice and send a meteor now.
                    self.meteors.force();
                    self.status_toast = Some(("Meteor on its way (F8)...".into(), 2.5));
                    return;
                }
                KeyCode::Q => {
                    if self.overlay != OverlayMode::PauseMenu {
                        let discarded = if mods.ctrl {
                            self.inventory.slots[self.selected_slot].take()
                        } else {
                            self.inventory.take_one(self.selected_slot).map(|block| (block, 1))
                        };
                        if let Some((block, count)) = discarded {
                            self.status_toast = Some((
                                format!("Discarded {count} {}", block.name()),
                                1.2,
                            ));
                        }
                    }
                    return;
                }
                KeyCode::T => {
                    self.time_of_day = (self.time_of_day + 0.125) % 1.0;
                    return;
                }
                KeyCode::Equal | KeyCode::KpAdd => {
                    self.render_distance = (self.render_distance + 1).min(10);
                    return;
                }
                KeyCode::Minus | KeyCode::KpSubtract => {
                    self.render_distance = (self.render_distance - 1).max(3);
                    return;
                }
                _ => {}
            }
        }

        // Hotbar keys always work (even inside the inventory)
        match key {
            KeyCode::Key1 => self.selected_slot = 0,
            KeyCode::Key2 => self.selected_slot = 1,
            KeyCode::Key3 => self.selected_slot = 2,
            KeyCode::Key4 => self.selected_slot = 3,
            KeyCode::Key5 => self.selected_slot = 4,
            KeyCode::Key6 => self.selected_slot = 5,
            KeyCode::Key7 => self.selected_slot = 6,
            KeyCode::Key8 => self.selected_slot = 7,
            KeyCode::Key9 => self.selected_slot = 8,
            _ => {}
        }

        if self.overlay != OverlayMode::None {
            return;
        }

        match key {
            KeyCode::W => self.player.forward = true,
            KeyCode::S => self.player.backward = true,
            KeyCode::A => self.player.left = true,
            KeyCode::D => self.player.right = true,
            KeyCode::Space => self.player.jump_held = true,
            KeyCode::Left => self.player.look_left = true,
            KeyCode::Right => self.player.look_right = true,
            KeyCode::Up => self.player.look_up = true,
            KeyCode::Down => self.player.look_down = true,
            KeyCode::LeftControl | KeyCode::RightControl => self.player.sprint_held = true,
            KeyCode::LeftShift | KeyCode::RightShift => self.player.sneak_held = true,
            _ => {}
        }
    }

    fn key_up_event(&mut self, key: KeyCode, mods: KeyMods) {
        self.shift_held = mods.shift;
        if matches!(key, KeyCode::LeftShift | KeyCode::RightShift) {
            self.shift_held = false;
        }
        match key {
            KeyCode::W => self.player.forward = false,
            KeyCode::S => self.player.backward = false,
            KeyCode::A => self.player.left = false,
            KeyCode::D => self.player.right = false,
            KeyCode::Space => self.player.jump_held = false,
            KeyCode::Left => self.player.look_left = false,
            KeyCode::Right => self.player.look_right = false,
            KeyCode::Up => self.player.look_up = false,
            KeyCode::Down => self.player.look_down = false,
            KeyCode::LeftControl | KeyCode::RightControl => self.player.sprint_held = false,
            KeyCode::LeftShift | KeyCode::RightShift => self.player.sneak_held = false,
            _ => {}
        }
    }

    fn mouse_motion_event(&mut self, x: f32, y: f32) {
        self.mouse_x = x;
        self.mouse_y = y;
    }

    fn mouse_button_down_event(&mut self, button: MouseButton, x: f32, y: f32) {
        self.mouse_x = x;
        self.mouse_y = y;
        let (sw, sh) = window::screen_size();

        if self.menu_screen != MenuScreen::InGame {
            if button != MouseButton::Left { return; }
            match self.menu_screen {
                MenuScreen::Title => {
                    for (i, _) in ["PLAY", "QUIT"].iter().enumerate() {
                        let rect = Self::menu_button_rect(sw, sh, i, 2);
                        if rect.contains(x, y) {
                            if i == 0 { self.menu_screen = MenuScreen::PlayOptions; }
                            else { self.save_all(); std::process::exit(0); }
                            return;
                        }
                    }
                }
                MenuScreen::PlayOptions => {
                    for (i, _) in ["LOAD WORLD", "NEW WORLD", "BACK"].iter().enumerate() {
                        let rect = Self::menu_button_rect(sw, sh, i, 3);
                        if rect.contains(x, y) {
                            match i {
                                0 => self.menu_screen = MenuScreen::LoadWorld,
                                1 if next_world_slot().is_some() => self.menu_screen = MenuScreen::NewWorld,
                                1 => {}
                                _ => self.menu_screen = MenuScreen::Title,
                            }
                            return;
                        }
                    }
                }
                MenuScreen::NewWorld => {
                    for i in 0..3 {
                        let rect = Self::menu_button_rect(sw, sh, i, 3);
                        if rect.contains(x, y) {
                            match i {
                                0 => self.create_new_world(worlds::GameMode::Survival),
                                1 => self.create_new_world(worlds::GameMode::Creative),
                                _ => self.menu_screen = MenuScreen::PlayOptions,
                            }
                            return;
                        }
                    }
                }
                MenuScreen::LoadWorld => {
                    let slots = existing_world_slots();
                    for (i, slot) in slots.iter().enumerate() {
                        let (row, del) = Self::world_row_rects(sw, i);
                        if del.contains(x, y) { self.menu_screen = MenuScreen::ConfirmDelete(*slot); return; }
                        if row.contains(x, y) { self.start_world(*slot); return; }
                    }
                    let back = ui::UiRect { x: (sw - 180.0) * 0.5, y: sh - 58.0, w: 180.0, h: 38.0 };
                    if back.contains(x, y) { self.menu_screen = MenuScreen::PlayOptions; }
                }
                MenuScreen::ConfirmDelete(slot) => {
                    if Self::menu_button_rect(sw, sh, 0, 2).contains(x, y) {
                        self.menu_screen = MenuScreen::LoadWorld;
                    } else if Self::menu_button_rect(sw, sh, 1, 2).contains(x, y) {
                        self.delete_world_slot(slot);
                    }
                }
                MenuScreen::InGame => {}
            }
            return;
        }

        if self.overlay == OverlayMode::Creative {
            let l = creative_layout(sw, sh);
            let right = button == MouseButton::Right;
            if button != MouseButton::Left && !right {
                return;
            }
            let pages = creative_page_count(self.creative_items.len());
            if !right && l.prev.contains(x, y) {
                self.creative_page = self.creative_page.saturating_sub(1);
            } else if !right && l.next.contains(x, y) {
                if self.creative_page + 1 < pages {
                    self.creative_page += 1;
                }
            } else if let Some(i) = l.grid.iter().position(|r| r.contains(x, y)) {
                if let Some(&b) = self.creative_items.get(self.creative_page * CREATIVE_PER_PAGE + i) {
                    let max = if b.armor_slot().is_some() { 1 } else { inventory::MAX_STACK };
                    let n = if right { 1 } else { max };
                    if self.shift_held {
                        self.inventory.add(b, n);
                    } else {
                        self.inventory.slots[self.selected_slot] = Some((b, n));
                    }
                }
            } else if let Some(i) = l.hotbar.iter().position(|r| r.contains(x, y)) {
                if right {
                    self.inventory.slots[i] = None;
                } else {
                    self.selected_slot = i;
                }
            }
            return;
        }

        if self.overlay == OverlayMode::Furnace {
            let right = button == MouseButton::Right;
            if button != MouseButton::Left && !right { return; }
            let l = ui::furnace_layout(sw, sh);
            if !l.panel.contains(x, y) {
                if !right { self.close_furnace_ui(); }
                return;
            }
            let Some(pos) = self.open_furnace else { return };
            let dir = self.active_world_dir.clone();
            let shift = self.shift_held;
            for (slot, rect) in [
                (furnace::FurnaceSlot::Input, &l.input),
                (furnace::FurnaceSlot::Fuel, &l.fuel),
                (furnace::FurnaceSlot::Output, &l.output),
            ] {
                if rect.contains(x, y) {
                    let st = self.furnaces.get_or_load(&dir, pos);
                    if shift {
                        st.quick_take(slot, &mut self.inventory);
                    } else {
                        st.click(slot, right, &mut self.cursor);
                    }
                    return;
                }
            }
            if let Some(i) = l.player_slots.iter().position(|r| r.contains(x, y)) {
                if shift {
                    if let Some((b, n)) = self.inventory.slots[i] {
                        let st = self.furnaces.get_or_load(&dir, pos);
                        let left = st.quick_insert(b, n);
                        self.inventory.slots[i] = if left > 0 { Some((b, left)) } else { None };
                    }
                } else {
                    self.inventory.click_slot(i, right, &mut self.cursor);
                }
            }
            return;
        }

        if self.overlay == OverlayMode::Chest {
            let right = button == MouseButton::Right;
            if button != MouseButton::Left && !right { return; }
            let (panel, chest_slots, player_slots) = chest_storage_layout(sw, sh);
            if !panel.contains(x, y) {
                if !right { self.close_chest_storage(); }
                return;
            }
            if let Some(i) = chest_slots.iter().position(|r| r.contains(x, y)) {
                self.chest_inventory.click_slot(i, right, &mut self.cursor);
                return;
            }
            if let Some(i) = player_slots.iter().position(|r| r.contains(x, y)) {
                self.inventory.click_slot(i, right, &mut self.cursor);
                return;
            }
            return;
        }

        if self.overlay == OverlayMode::Inventory {
            let right = button == MouseButton::Right;
            if button != MouseButton::Left && !right {
                return;
            }
            let filtered = filtered_recipe_indices(
                &self.inventory,
                self.craft_table,
                self.recipe_craftable_only,
            );
            let layout = craft_inv_layout(
                sw,
                sh,
                self.craft_table,
                self.show_recipe_book,
                &filtered,
                self.recipe_page,
            );

            if let Some((i, _)) = layout.armor_slots.iter().enumerate().find(|(_, rect)| rect.contains(x, y)) {
                self.inventory.click_armor_slot(i, &mut self.cursor);
                return;
            }

            let inside_main = layout.main_panel.contains(x, y);
            let inside_book = layout
                .book_panel
                .as_ref()
                .is_some_and(|bp| bp.contains(x, y));
            if !inside_main && !inside_book {
                if !right {
                    self.close_inventory();
                }
                return;
            }

            if !right && layout.book_toggle_btn.contains(x, y) {
                self.show_recipe_book = !self.show_recipe_book;
                return;
            }
            if !right && layout.clear_grid_btn.contains(x, y) {
                crafting::return_grid_to_inventory(&mut self.inventory, &mut self.craft_grid);
                return;
            }
            if layout.trash_slot.contains(x, y) {
                if !right {
                    if let Some((block, count)) = self.cursor.take() {
                        self.status_toast = Some((
                            format!("Discarded {count} {}", block.name()),
                            1.2,
                        ));
                    }
                }
                return;
            }

            // Recipe book controls
            if let Some(fb) = &layout.filter_btn {
                if !right && fb.contains(x, y) {
                    self.recipe_craftable_only = !self.recipe_craftable_only;
                    self.recipe_page = 0;
                    return;
                }
            }
            let total_pages = filtered.len().max(1).div_ceil(RECIPE_PAGE_SIZE);
            if let Some(pb) = &layout.prev_page_btn {
                if !right && pb.contains(x, y) {
                    self.recipe_page = if self.recipe_page == 0 {
                        total_pages - 1
                    } else {
                        self.recipe_page - 1
                    };
                    return;
                }
            }
            if let Some(nb) = &layout.next_page_btn {
                if !right && nb.contains(x, y) {
                    self.recipe_page = (self.recipe_page + 1) % total_pages;
                    return;
                }
            }
            for &(rec_idx, ref rect) in &layout.recipe_rows {
                if !right && rect.contains(x, y) {
                    let side = layout.grid_side;
                    let rec = &crafting::RECIPES[rec_idx];
                    if !crafting::autofill_recipe(&mut self.inventory, &mut self.craft_grid, rec, side) {
                        self.status_toast = Some(("Missing ingredients (or inventory full)".into(), 1.4));
                    }
                    return;
                }
            }

            // Output slot click
            if layout.output_slot.contains(x, y) {
                let side = layout.grid_side;
                if let Some((_, out_b, out_n)) = crafting::match_grid(&self.craft_grid, side) {
                    if self.shift_held || right {
                        let batches = crafting::max_grid_batches(&self.craft_grid, side);
                        let mut crafted = 0u16;
                        for _ in 0..batches {
                            if self.inventory.can_add(out_b, out_n) {
                                self.inventory.add(out_b, out_n);
                                crafting::consume_grid_batches(&mut self.craft_grid, side, 1);
                                crafted += 1;
                            } else {
                                break;
                            }
                        }
                        if crafted == 0 {
                            self.status_toast = Some(("Inventory full!".into(), 1.2));
                        }
                    } else {
                        let can_take = match self.cursor {
                            None => true,
                            Some((cb, cc)) => cb == out_b && cc + out_n <= inventory::MAX_STACK,
                        };
                        if can_take {
                            crafting::consume_grid_batches(&mut self.craft_grid, side, 1);
                            self.cursor = match self.cursor {
                                None => Some((out_b, out_n)),
                                Some((cb, cc)) => Some((cb, cc + out_n)),
                            };
                        }
                    }
                }
                return;
            }

            // Crafting grid input slots
            if let Some(i) = layout.grid_slots.iter().position(|r| r.contains(x, y)) {
                crafting::click_grid_slot(&mut self.craft_grid[i], right, &mut self.cursor);
                return;
            }

            // Inventory slots (with left, right split/place, and Shift+Click quick-move)
            if let Some(i) = layout.inv_slots.iter().position(|r| r.contains(x, y)) {
                if self.shift_held && !right {
                    self.inventory.quick_move(i);
                } else {
                    self.inventory.click_slot(i, right, &mut self.cursor);
                }
            }
            return;
        }

        if self.overlay == OverlayMode::PauseMenu {
            if button == MouseButton::Left {
                let (_, buttons) = pause_menu_buttons(
                    sw,
                    sh,
                    self.render_distance,
                    self.day_cycle_enabled,
                    self.time_label(),
                );
                for btn in buttons {
                    if btn.rect.contains(x, y) {
                        self.handle_pause_action(btn.id);
                        return;
                    }
                }
            }
            return;
        }

        if !self.player.mouse_captured {
            if button == MouseButton::Left {
                self.set_mouse_captured(true);
            }
            return;
        }

        match button {
            MouseButton::Left => {
                if !self.attack_click() {
                    self.lmb_held = true;
                }
            }
            MouseButton::Right => {
                self.rmb_held = true;
                self.place_action();
                self.place_cooldown = 0.22;
            }
            MouseButton::Middle => {
                // Survival: only jump to a hotbar slot that already holds this block.
                let eye = self.player.eye_position();
                if let Some(hit) = self.world.raycast(eye, self.player.get_direction()) {
                    if let Some(slot) = (0..9).find(|&i| self.inventory.block_in(i) == Some(hit.hit_block)) {
                        self.selected_slot = slot;
                    } else if self.creative && self.creative_items.contains(&hit.hit_block) {
                        // Creative pick-block: put the targeted block into the selected slot.
                        let b = hit.hit_block;
                        let n = if b.armor_slot().is_some() { 1 } else { inventory::MAX_STACK };
                        self.inventory.slots[self.selected_slot] = Some((b, n));
                    }
                }
            }
            _ => {}
        }
    }

    fn mouse_button_up_event(&mut self, button: MouseButton, _x: f32, _y: f32) {
        match button {
            MouseButton::Left => {
                self.lmb_held = false;
                self.miner.reset();
            }
            MouseButton::Right => self.rmb_held = false,
            _ => {}
        }
    }

    fn mouse_wheel_event(&mut self, _x: f32, y: f32) {
        if self.menu_screen != MenuScreen::InGame {
            return;
        }
        if self.overlay == OverlayMode::Creative {
            let pages = creative_page_count(self.creative_items.len());
            if y > 0.0 {
                self.creative_page = self.creative_page.saturating_sub(1);
            } else if y < 0.0 && self.creative_page + 1 < pages {
                self.creative_page += 1;
            }
            return;
        }
        if y > 0.0 {
            self.selected_slot = (self.selected_slot + 8) % 9;
        } else if y < 0.0 {
            self.selected_slot = (self.selected_slot + 1) % 9;
        }
    }

    fn raw_mouse_motion(&mut self, dx: f32, dy: f32) {
        if self.menu_screen == MenuScreen::InGame && self.player.mouse_captured && self.overlay == OverlayMode::None {
            self.player.look_around(dx, dy);
        }
    }

    fn window_minimized_event(&mut self) {
        self.set_mouse_captured(false);
    }

    fn quit_requested_event(&mut self) {
        if let Some((b, n)) = self.cursor.take() {
            self.inventory.add(b, n);
        }
        crafting::return_grid_to_inventory(&mut self.inventory, &mut self.craft_grid);
        self.save_all();
    }
}

fn main() {
    miniquad::start(
        conf::Conf {
            window_title: "RustCraft".to_string(),
            window_width: 1024,
            window_height: 640,
            high_dpi: false,
            platform: conf::Platform {
                // Explicit vsync: never burn the laptop CPU/GPU on uncapped frames.
                swap_interval: Some(1),
                ..Default::default()
            },
            ..Default::default()
        },
        || Box::new(RustCraft::new()),
    );
}
