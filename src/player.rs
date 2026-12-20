use std::f32::consts::PI;

use glam::{Mat4, Vec3, vec3};

use crate::block::BlockId;
use crate::world::World;

const GRAVITY: f32 = 26.0;
const JUMP_VELOCITY: f32 = 8.4;
const WATER_GRAVITY: f32 = 5.5;
const SWIM_UP_SPEED: f32 = 4.2;

const WALK_SPEED: f32 = 4.6;
const SPRINT_SPEED: f32 = 6.9;
const SNEAK_SPEED: f32 = 2.1;

const PLAYER_HALF_WIDTH: f32 = 0.29;
const PLAYER_HEIGHT: f32 = 1.80;
const EYE_HEIGHT_STAND: f32 = 1.62;
const EYE_HEIGHT_SNEAK: f32 = 1.35;

pub struct Player {
    /// World-space position of the player's feet center.
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub sensitivity: f32,

    pub grounded: bool,
    pub flying: bool,
    pub in_water: bool,
    pub eyes_in_water: bool,

    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump_held: bool,
    pub sprint_held: bool,
    pub sneak_held: bool,
    /// Arrow-key look (for touchpads that switch off while a key is held).
    pub look_left: bool,
    pub look_right: bool,
    pub look_up: bool,
    pub look_down: bool,
    /// Highest y since last on the ground; fall damage is applied when landing.
    pub fall_peak: f32,
    /// Accumulated fall damage (health points) for the game to collect.
    pub fall_damage: f32,

    pub mouse_captured: bool,

    eye_height: f32,
    bob_phase: f32,
    bob_strength: f32,
    pub current_fov: f32,
    /// True while the player's body overlaps a ladder.
    pub on_ladder: bool,
    /// Spyglass zoom (set by the game while the item is held and used).
    pub zoom: bool,
}

impl Player {
    pub fn new(spawn_pos: Vec3) -> Self {
        Self {
            position: spawn_pos,
            velocity: Vec3::ZERO,
            yaw: PI,
            pitch: -0.12,
            sensitivity: 0.0022,
            grounded: false,
            flying: false,
            in_water: false,
            eyes_in_water: false,
            forward: false,
            backward: false,
            left: false,
            right: false,
            jump_held: false,
            sprint_held: false,
            sneak_held: false,
            look_left: false,
            look_right: false,
            look_up: false,
            look_down: false,
            fall_peak: spawn_pos.y,
            fall_damage: 0.0,
            mouse_captured: false,
            eye_height: EYE_HEIGHT_STAND,
            bob_phase: 0.0,
            bob_strength: 0.0,
            current_fov: 68.0,
            on_ladder: false,
            zoom: false,
        }
    }

    pub fn clear_inputs(&mut self) {
        self.forward = false;
        self.backward = false;
        self.left = false;
        self.right = false;
        self.jump_held = false;
        self.sprint_held = false;
        self.sneak_held = false;
        self.look_left = false;
        self.look_right = false;
        self.look_up = false;
        self.look_down = false;
    }

    #[inline]
    pub fn eye_position(&self) -> Vec3 {
        let bob_y = (self.bob_phase * 2.0).sin() * 0.035 * self.bob_strength;
        self.position + vec3(0.0, self.eye_height + bob_y, 0.0)
    }

    #[inline]
    pub fn get_direction(&self) -> Vec3 {
        vec3(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        )
        .normalize()
    }

    pub fn look_around(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * self.sensitivity;
        self.pitch = (self.pitch - dy * self.sensitivity).clamp(-1.54, 1.54);
    }

    pub fn get_view_matrix(&self) -> Mat4 {
        let eye = self.eye_position();
        Mat4::look_at_rh(eye, eye + self.get_direction(), Vec3::Y)
    }

    pub fn collides_at(&self, pos: Vec3, world: &World) -> bool {
        let min_x = (pos.x - PLAYER_HALF_WIDTH).floor() as i32;
        let max_x = (pos.x + PLAYER_HALF_WIDTH).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + PLAYER_HEIGHT - 0.01).floor() as i32;
        let min_z = (pos.z - PLAYER_HALF_WIDTH).floor() as i32;
        let max_z = (pos.z + PLAYER_HALF_WIDTH).floor() as i32;

        for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    let b = world.get_block(x, y, z);
                    if b.is_solid() {
                        // Half-height blocks (slabs) only collide below their top surface.
                        if b.box_height() >= 1.0 || pos.y < y as f32 + b.box_height() - 1e-4 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn has_support_below(&self, pos: Vec3, world: &World) -> bool {
        let probe = vec3(pos.x, pos.y - 0.08, pos.z);
        self.collides_at(probe, world)
    }

    pub fn overlaps_block(&self, bx: i32, by: i32, bz: i32) -> bool {
        let p_min_x = self.position.x - PLAYER_HALF_WIDTH;
        let p_max_x = self.position.x + PLAYER_HALF_WIDTH;
        let p_min_y = self.position.y;
        let p_max_y = self.position.y + PLAYER_HEIGHT;
        let p_min_z = self.position.z - PLAYER_HALF_WIDTH;
        let p_max_z = self.position.z + PLAYER_HALF_WIDTH;

        p_max_x > bx as f32
            && p_min_x < (bx + 1) as f32
            && p_max_y > by as f32
            && p_min_y < (by + 1) as f32
            && p_max_z > bz as f32
            && p_min_z < (bz + 1) as f32
    }

    pub fn update(&mut self, dt: f32, world: &World) {
        // Arrow-key look: ~125 degrees per second.
        let turn = 2.2 * dt;
        if self.look_left {
            self.yaw += turn;
        }
        if self.look_right {
            self.yaw -= turn;
        }
        if self.look_up {
            self.pitch = (self.pitch + turn).min(1.54);
        }
        if self.look_down {
            self.pitch = (self.pitch - turn).max(-1.54);
        }

        // Never simulate in a chunk that hasn't been generated yet: unloaded space reads as
        // Air, so the player would fall straight through the world into the void.
        let pcx = (self.position.x.floor() as i32).div_euclid(16);
        let pcz = (self.position.z.floor() as i32).div_euclid(16);
        if !world.chunks.contains_key(&(pcx, pcz)) {
            self.velocity = Vec3::ZERO;
            return;
        }

        let feet_block = world.get_block(
            self.position.x.floor() as i32,
            (self.position.y + 0.25).floor() as i32,
            self.position.z.floor() as i32,
        );
        let eye = self.position + vec3(0.0, self.eye_height, 0.0);
        let eye_block = world.get_block(
            eye.x.floor() as i32,
            eye.y.floor() as i32,
            eye.z.floor() as i32,
        );
        let body_block = world.get_block(
            self.position.x.floor() as i32,
            (self.position.y + 1.0).floor() as i32,
            self.position.z.floor() as i32,
        );
        self.on_ladder = !self.flying && (feet_block.is_climbable() || body_block.is_climbable());
        self.in_water = feet_block == BlockId::Water;
        self.eyes_in_water = eye_block == BlockId::Water;

        let target_eye = if self.sneak_held {
            EYE_HEIGHT_SNEAK
        } else {
            EYE_HEIGHT_STAND
        };
        self.eye_height += (target_eye - self.eye_height) * (dt * 14.0).min(1.0);

        let forward = vec3(self.yaw.sin(), 0.0, self.yaw.cos()).normalize();
        let right = vec3(-forward.z, 0.0, forward.x);

        let mut wish_dir = Vec3::ZERO;
        if self.forward {
            wish_dir += forward;
        }
        if self.backward {
            wish_dir -= forward;
        }
        if self.right {
            wish_dir += right;
        }
        if self.left {
            wish_dir -= right;
        }
        if wish_dir.length_squared() > 0.0 {
            wish_dir = wish_dir.normalize();
        }

        let is_sprinting = self.sprint_held && self.forward && !self.sneak_held;
        let target_fov = if self.zoom { 18.0 } else if is_sprinting { 75.0 } else { 68.0 };
        self.current_fov += (target_fov - self.current_fov) * (dt * 10.0).min(1.0);

        let move_speed = if self.in_water {
            if is_sprinting { 3.6 } else { 2.8 }
        } else if self.sneak_held {
            SNEAK_SPEED
        } else if is_sprinting {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };

        self.velocity.x = wish_dir.x * move_speed;
        self.velocity.z = wish_dir.z * move_speed;

        if self.flying {
            self.velocity.y = if self.jump_held { 6.0 } else if self.sneak_held { -6.0 } else { 0.0 };
            self.grounded = false;
        } else if self.on_ladder {
            // Climb with forward/jump, descend with sneak, otherwise hang on.
            self.velocity.y = if self.jump_held || self.forward {
                3.4
            } else if self.sneak_held {
                -3.4
            } else {
                0.0
            };
            self.velocity.x *= 0.55;
            self.velocity.z *= 0.55;
            self.grounded = false;
            self.fall_peak = self.position.y;
        } else if self.in_water {
            self.velocity.y -= WATER_GRAVITY * dt;
            if self.jump_held {
                self.velocity.y = SWIM_UP_SPEED;
            } else if self.sneak_held {
                self.velocity.y = -3.8;
            }
            self.velocity.y = self.velocity.y.clamp(-6.0, 5.5);
        } else {
            if self.jump_held && self.grounded {
                self.velocity.y = JUMP_VELOCITY;
                self.grounded = false;
            }
            self.velocity.y = (self.velocity.y - GRAVITY * dt).max(-48.0);
        }

        // Sub-step horizontal + vertical movement to prevent tunneling on low FPS spikes.
        // Each substep moves at most ~0.25 blocks, preventing tunneling on low FPS spikes.
        let max_move = self
            .velocity
            .x
            .abs()
            .max(self.velocity.y.abs())
            .max(self.velocity.z.abs())
            * dt;
        let steps = ((max_move / 0.25).ceil() as usize).clamp(2, 16);
        let step_dt = dt / steps as f32;
        for _ in 0..steps {
            // Move X
            let dx = self.velocity.x * step_dt;
            if dx.abs() > 0.0 {
                let candidate = vec3(self.position.x + dx, self.position.y, self.position.z);
                let blocked = self.collides_at(candidate, world);
                if !blocked
                    && (!self.sneak_held || !self.grounded || self.has_support_below(candidate, world))
                {
                    self.position.x = candidate.x;
                } else if blocked && self.grounded && !self.sneak_held && self.velocity.y <= 0.001 {
                    // Auto-step onto half-block ledges (slabs) without needing to jump.
                    let up = candidate + vec3(0.0, 0.5, 0.0);
                    if !self.collides_at(up, world) {
                        self.position = up;
                    } else {
                        self.velocity.x = 0.0;
                    }
                } else {
                    self.velocity.x = 0.0;
                }
            }

            // Move Z
            let dz = self.velocity.z * step_dt;
            if dz.abs() > 0.0 {
                let candidate = vec3(self.position.x, self.position.y, self.position.z + dz);
                let blocked = self.collides_at(candidate, world);
                if !blocked
                    && (!self.sneak_held || !self.grounded || self.has_support_below(candidate, world))
                {
                    self.position.z = candidate.z;
                } else if blocked && self.grounded && !self.sneak_held && self.velocity.y <= 0.001 {
                    // Auto-step onto half-block ledges (slabs) without needing to jump.
                    let up = candidate + vec3(0.0, 0.5, 0.0);
                    if !self.collides_at(up, world) {
                        self.position = up;
                    } else {
                        self.velocity.z = 0.0;
                    }
                } else {
                    self.velocity.z = 0.0;
                }
            }

            // Move Y
            let dy = self.velocity.y * step_dt;
            let candidate_y = vec3(self.position.x, self.position.y + dy, self.position.z);
            if !self.collides_at(candidate_y, world) {
                self.position.y = candidate_y.y;
            } else {
                if self.velocity.y < 0.0 {
                    // Snap cleanly to block top surface.
                    // Land on the highest surface: block top (+1.0), slab top (+0.5) or ground.
                    let base = self.position.y.floor();
                    self.position.y = base;
                    for lift in [0.0, 0.5, 1.0] {
                        let cand = vec3(self.position.x, base + lift, self.position.z);
                        if !self.collides_at(cand, world) {
                            self.position.y = base + lift;
                            break;
                        }
                    }
                }
                self.velocity.y = 0.0;
            }
        }

        // Grounded is decided ONCE per frame, after all substeps, by probing just under the
        // feet, so jumping remains reliable after removing the old flight toggle.
        self.grounded = self.velocity.y <= 0.001
            && self.collides_at(self.position - vec3(0.0, 0.03, 0.0), world);

        // Clamp world floor safety above bedrock void.
        if self.position.y < 1.0 {
            self.position.y = 1.0;
            self.velocity.y = 0.0;
            self.grounded = true;
            self.fall_peak = 1.0;
        }

        // Fall damage: every block fallen beyond 3 costs 1 health point (half a heart).
        if self.flying {
            self.fall_peak = self.position.y;
        } else if self.in_water || self.on_ladder {
            self.fall_peak = self.position.y;
        } else if self.grounded {
            let drop = self.fall_peak - self.position.y;
            if drop > 3.0 {
                self.fall_damage += (drop - 3.0).ceil();
            }
            self.fall_peak = self.position.y;
        } else {
            self.fall_peak = self.fall_peak.max(self.position.y);
        }

        // View bobbing when walking on ground.
        let horiz_speed = vec3(self.velocity.x, 0.0, self.velocity.z).length();
        if !self.flying && self.grounded && horiz_speed > 0.2 {
            self.bob_phase += dt * horiz_speed * 1.45;
            self.bob_strength += (1.0 - self.bob_strength) * (dt * 8.0).min(1.0);
        } else {
            self.bob_strength += (0.0 - self.bob_strength) * (dt * 8.0).min(1.0);
        }
    }
}

#[cfg(test)]
mod slab_tests {
    use super::*;
    use crate::world::{ChunkColumn, World};

    fn world_with(blocks: &[(usize, usize, usize, BlockId)]) -> World {
        let mut world = World::new(std::env::temp_dir().join("rustcraft_test_slab_player"));
        world.chunks.clear();
        let mut col = ChunkColumn::empty(0, 0);
        for z in 0..16 {
            for x in 0..16 {
                col.set_block(x, 9, z, BlockId::Stone); // floor, top surface y = 10
            }
        }
        for &(x, y, z, b) in blocks {
            col.set_block(x, y, z, b);
        }
        world.chunks.insert((0, 0), col);
        world
    }

    #[test]
    fn player_lands_on_slab_top_and_steps_up_onto_it() {
        let world = world_with(&[(8, 10, 8, BlockId::OakSlab)]);
        let mut p = Player::new(vec3(8.5, 14.0, 8.5));
        p.mouse_captured = true;
        for _ in 0..180 {
            p.update(1.0 / 60.0, &world);
        }
        assert!((p.position.y - 10.5).abs() < 0.02, "should rest on the slab top, got {}", p.position.y);

        // Walk into the slab from the floor: should step up automatically.
        let mut q = Player::new(vec3(6.5, 10.0, 8.5));
        for _ in 0..30 {
            q.update(1.0 / 60.0, &world);
        }
        q.forward = true;
        q.yaw = std::f32::consts::FRAC_PI_2; // face +X
        let mut peak = 0.0f32;
        for _ in 0..90 {
            q.update(1.0 / 60.0, &world);
            peak = peak.max(q.position.y);
        }
        assert!(peak > 10.4, "should have stepped up onto the slab, peak y = {peak}");
        assert!(q.position.x > 9.0, "should have walked across it, x = {}", q.position.x);
    }

    #[test]
    fn player_can_walk_under_the_gap_above_a_slab() {
        let world = world_with(&[(8, 10, 8, BlockId::OakSlab)]);
        let p = Player::new(vec3(8.5, 10.5, 8.5));
        assert!(!p.collides_at(vec3(8.5, 10.5, 8.5), &world));
        assert!(p.collides_at(vec3(8.5, 10.2, 8.5), &world));
    }
}
