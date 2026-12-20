//! Title screen art: an animated dusk landscape, the RUSTCRAFT logo and styled menu buttons.
//! Everything is built from flat rectangles and atlas tiles, so it costs only a few thousand
//! vertices and needs no extra assets.
use crate::ui::{text_pixel_width, UiBatch, UiRect};

fn hash(i: u32, seed: u32) -> u32 {
    let mut h = i.wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

fn unit(i: u32, seed: u32) -> f32 {
    (hash(i, seed) & 0xFFFF) as f32 / 65535.0
}

fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

fn rgb(c: [f32; 3], a: u8) -> [u8; 4] {
    [c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8, a]
}

/// Sky colour at height fraction `k` (0 = top of sky, 1 = horizon): a dusk gradient.
fn sky_color(k: f32) -> [f32; 3] {
    const STOPS: [[f32; 3]; 5] = [
        [12.0, 20.0, 52.0],
        [44.0, 46.0, 102.0],
        [136.0, 78.0, 122.0],
        [240.0, 138.0, 98.0],
        [255.0, 202.0, 128.0],
    ];
    let x = k.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x.floor() as usize).min(STOPS.len() - 2);
    mix(STOPS[i], STOPS[i + 1], x - i as f32)
}

/// Terrain surface height (in pixels from the top) of one hill layer at horizontal position `x`.
fn hill_y(layer: usize, x: f32, base: f32, amp: f32) -> f32 {
    let p = layer as f32 * 1.7;
    let h = (x * 0.0042 + p).sin() * 0.55 + (x * 0.0113 + p * 2.3).sin() * 0.3 + (x * 0.027 + p * 0.7).sin() * 0.15;
    // Quantised to 8px steps so the silhouette looks like blocks.
    (((base - h * amp) / 8.0).round()) * 8.0
}

const HILL_STEP: f32 = 8.0;

pub fn draw_backdrop(ui: &mut UiBatch, sw: f32, sh: f32, t: f32, mouse_x: f32) {
    let u = (sh / 720.0).clamp(0.7, 3.0);
    let horizon = sh * 0.74;
    let par = (mouse_x / sw.max(1.0) - 0.5).clamp(-0.5, 0.5);

    // Sky gradient.
    let bands = 44;
    let bh = horizon / bands as f32;
    for i in 0..bands {
        let c = sky_color(i as f32 / (bands - 1) as f32);
        ui.rect(0.0, i as f32 * bh, sw, bh + 1.0, rgb(c, 255));
    }
    ui.rect(0.0, horizon, sw, sh - horizon, rgb(sky_color(1.0), 255));

    // Twinkling stars in the upper sky.
    for i in 0..80u32 {
        let x = unit(i, 1) * sw;
        let y = unit(i, 2) * horizon * 0.5;
        let tw = 0.5 + 0.5 * (t * (1.0 + unit(i, 3) * 2.5) + unit(i, 4) * 6.28).sin();
        let fade = 1.0 - y / (horizon * 0.5);
        let a = (60.0 + 170.0 * tw) * fade;
        let s = if hash(i, 5) % 5 == 0 { 3.0 } else { 2.0 };
        ui.rect(x, y, s, s, [255, 246, 220, a as u8]);
    }

    // Setting sun with a soft blocky glow.
    let (sx, sy) = (sw * 0.70 - par * 20.0, horizon - 20.0 * u);
    for (r, a) in [(150.0, 14u8), (112.0, 22), (84.0, 34)] {
        disc(ui, sx, sy, r * u, [255, 170, 96, a]);
    }
    disc(ui, sx, sy, 56.0 * u, [255, 232, 158, 255]);

    // Drifting clouds.
    for i in 0..7u32 {
        let speed = 6.0 + unit(i, 10) * 9.0;
        let span = sw + 420.0;
        let x = (unit(i, 11) * span + t * speed - par * 30.0).rem_euclid(span) - 210.0;
        let y = horizon * (0.08 + unit(i, 12) * 0.46);
        let w = (110.0 + unit(i, 13) * 120.0) * u;
        let col = rgb(mix([255.0, 188.0, 170.0], [255.0, 222.0, 200.0], unit(i, 14)), 150);
        ui.rect(x, y, w, 16.0 * u, col);
        ui.rect(x + w * 0.18, y - 10.0 * u, w * 0.5, 12.0 * u, col);
        ui.rect(x + w * 0.5, y - 5.0 * u, w * 0.36, 8.0 * u, col);
        ui.rect(x - w * 0.08, y + 8.0 * u, w * 0.7, 10.0 * u, rgb([210.0, 140.0, 150.0], 90));
    }

    // Three parallax hill layers, farthest first. The nearest carries grass and trees.
    let layers: [([f32; 3], f32, f32, f32, f32); 3] = [
        ([96.0, 76.0, 138.0], horizon - 36.0 * u, 70.0 * u, 5.0, 8.0),
        ([62.0, 58.0, 112.0], horizon - 8.0 * u, 62.0 * u, 11.0, 18.0),
        ([30.0, 46.0, 68.0], horizon + 40.0 * u, 54.0 * u, 22.0, 34.0),
    ];
    for (li, (col, base, amp, speed, mouse)) in layers.iter().enumerate() {
        let off = t * speed + par * mouse * 2.0;
        let mut x = -HILL_STEP;
        while x < sw + HILL_STEP {
            let y = hill_y(li, x + off, *base, amp.max(1.0));
            ui.rect(x, y, HILL_STEP + 0.5, sh - y + 2.0, rgb(*col, 255));
            if li == 2 {
                ui.rect(x, y, HILL_STEP + 0.5, 8.0, [52, 104, 66, 255]);
                ui.rect(x, y + 8.0, HILL_STEP + 0.5, 6.0, [64, 56, 52, 255]);
            }
            x += HILL_STEP;
        }
        if li == 2 {
            // Trees standing on the front hills.
            let spacing = 170.0 * u;
            let first = ((off - 60.0) / spacing).floor() as i32 - 1;
            let last = ((off + sw + 60.0) / spacing).ceil() as i32 + 1;
            for k in first..=last {
                if hash(k as u32, 20) % 3 == 0 {
                    continue;
                }
                let wx = k as f32 * spacing + unit(k as u32, 21) * spacing * 0.6;
                let x = wx - off;
                let gy = hill_y(li, wx, *base, amp.max(1.0));
                let s = (0.8 + unit(k as u32, 22) * 0.7) * u;
                ui.rect(x - 4.0 * s, gy - 26.0 * s, 8.0 * s, 28.0 * s, [58, 40, 34, 255]);
                ui.rect(x - 22.0 * s, gy - 52.0 * s, 44.0 * s, 28.0 * s, [26, 66, 54, 255]);
                ui.rect(x - 14.0 * s, gy - 70.0 * s, 28.0 * s, 20.0 * s, [30, 76, 60, 255]);
            }
        }
    }

    // Fireflies over the front hills.
    for i in 0..16u32 {
        let fx = (unit(i, 30) * sw + (t * (8.0 + unit(i, 31) * 8.0)).sin() * 40.0).rem_euclid(sw);
        let fy = horizon + (unit(i, 32) * 0.22 - 0.02) * sh + (t * 0.9 + i as f32).sin() * 10.0;
        let a = 0.5 + 0.5 * (t * 2.2 + unit(i, 33) * 6.28).sin();
        ui.rect(fx - 4.0, fy - 4.0, 8.0, 8.0, [255, 230, 120, (a * 46.0) as u8]);
        ui.rect(fx - 1.5, fy - 1.5, 3.0, 3.0, [255, 244, 170, (120.0 + a * 135.0) as u8]);
    }

    // Floating blocks beside the logo.
    let tiles: [(u8, f32, f32); 6] = [(0, 0.10, 0.10), (16, 0.17, 0.34), (21, 0.90, 0.14), (111, 0.83, 0.38), (26, 0.05, 0.50), (14, 0.95, 0.52)];
    for (i, (tile, fxp, fyp)) in tiles.iter().enumerate() {
        let size = (40.0 + (i % 3) as f32 * 8.0) * u;
        let bob = (t * 1.3 + i as f32 * 1.1).sin() * 9.0 * u;
        let x = sw * fxp - par * (14.0 + i as f32 * 3.0);
        let y = sh * fyp + bob;
        ui.rect(x + 4.0, y + 6.0, size, size, [10, 8, 30, 70]);
        ui.tile(x, y, size, size, *tile, [255, 255, 255, 255]);
        ui.rect_outline(x, y, size, size, 2.0, [20, 14, 40, 190]);
    }

    // Darkened edges.
    for i in 0..6 {
        let a = (90 - i * 15) as u8;
        let hgt = sh * 0.025;
        ui.rect(0.0, i as f32 * hgt, sw, hgt + 1.0, [6, 8, 24, a]);
        ui.rect(0.0, sh - (i as f32 + 1.0) * hgt, sw, hgt + 1.0, [6, 8, 24, a]);
    }
}

fn disc(ui: &mut UiBatch, cx: f32, cy: f32, r: f32, color: [u8; 4]) {
    let step = 6.0f32.max(r / 14.0).round();
    let mut dy = -r;
    while dy < r {
        let mid = dy + step * 0.5;
        let half = (r * r - mid * mid).max(0.0).sqrt();
        let w = ((half * 2.0) / step).round() * step;
        ui.rect((cx - w * 0.5).round(), (cy + dy).round(), w, step + 1.0, color);
        dy += step;
    }
}

const SPLASHES: [&str; 9] = [
    "NOW WITH CREATIVE MODE!",
    "WATCH THE SKY FOR METEORS!",
    "BRING A TORCH!",
    "BUILT WITH RUST!",
    "ALSO TRY BREAD!",
    "DIG DOWN, CAREFULLY!",
    "WATCHTOWERS HAVE LOOT!",
    "SMELT YOUR ORES!",
    "100% BLOCKY!",
];

/// The big logo (title and mode screens) or a small corner logo (list/confirm screens).
pub fn draw_logo(ui: &mut UiBatch, sw: f32, sh: f32, t: f32, big: bool) {
    if !big {
        let s = 3.0;
        ui.text(18.0 + 3.0, 16.0 + 3.0, s, "RUSTCRAFT", [70, 28, 10, 255]);
        ui.text(18.0, 16.0, s, "RUSTCRAFT", [255, 206, 130, 255]);
        return;
    }
    let s = (sw / 1280.0 * 7.5).clamp(4.0, 11.0).min(sh / 720.0 * 9.0).max(4.0);
    let text = "RUSTCRAFT";
    let n = text.chars().count();
    let lw = text_pixel_width(text, s);
    let lx = ((sw - lw) * 0.5).round();
    let ly = (sh * 0.13 + (t * 1.2).sin() * 3.0).round();

    // Extruded block-letter depth, darkest at the back.
    let depth = (s * 0.9).round() as i32;
    for k in (1..=depth).rev() {
        let f = k as f32 / depth as f32;
        let c = mix([186.0, 78.0, 28.0], [58.0, 22.0, 12.0], f);
        ui.text(lx + k as f32, ly + k as f32, s, text, rgb(c, 255));
    }
    // Face colour, with a bright sweep running across the letters.
    let sweep = (t * 3.2).rem_euclid(n as f32 + 8.0) - 4.0;
    for (i, ch) in text.chars().enumerate() {
        let glow = (1.0 - (i as f32 - sweep).abs() / 2.2).max(0.0);
        let c = mix([255.0, 192.0, 108.0], [255.0, 252.0, 232.0], glow);
        let mut buf = [0u8; 4];
        ui.text(lx + i as f32 * 6.0 * s, ly, s, ch.encode_utf8(&mut buf), rgb(c, 255));
    }
    // Lower highlight edge for a bevelled look.
    ui.rect(lx, ly + 7.0 * s + depth as f32 + 6.0, lw + depth as f32, 3.0, [255, 190, 110, 150]);

    let sub = "VOXEL SURVIVAL";
    let ss = 2.2;
    let sy = ly + 7.0 * s + depth as f32 + 16.0;
    ui.text_shadow(((sw - text_pixel_width(sub, ss)) * 0.5).round(), sy, ss, sub, [255, 226, 186, 255]);

    // A pulsing splash line that changes every few seconds.
    let splash = SPLASHES[((t / 8.0) as usize) % SPLASHES.len()];
    let pulse = 1.7 + 0.12 * (t * 5.0).sin();
    let sw_px = text_pixel_width(splash, pulse);
    ui.text_shadow(((sw - sw_px) * 0.5).round(), sy + 30.0, pulse, splash, [255, 238, 96, 255]);
}

pub fn draw_footer(ui: &mut UiBatch, sw: f32, sh: f32) {
    let msg = "RUSTCRAFT 0.2  -  RUST + MINIQUAD";
    ui.text_shadow(14.0, sh - 22.0, 1.4, msg, [214, 204, 224, 200]);
    let r = "ESC = BACK";
    ui.text_shadow(sw - text_pixel_width(r, 1.4) - 14.0, sh - 22.0, 1.4, r, [214, 204, 224, 200]);
}

pub fn draw_button(ui: &mut UiBatch, r: &UiRect, label: &str, hovered: bool, disabled: bool, t: f32) {
    let (top, bottom, edge, text) = if disabled {
        ([46, 48, 58, 235], [38, 40, 50, 235], [86, 90, 104, 255], [132, 136, 146, 255])
    } else if hovered {
        ([104, 86, 168, 250], [78, 62, 134, 250], [255, 214, 120, 255], [255, 255, 255, 255])
    } else {
        ([48, 56, 96, 238], [34, 40, 74, 238], [150, 160, 206, 255], [240, 244, 252, 255])
    };
    ui.rect(r.x + 3.0, r.y + 4.0, r.w, r.h, [6, 6, 20, 110]);
    ui.rect(r.x, r.y, r.w, r.h * 0.5, top);
    ui.rect(r.x, r.y + r.h * 0.5, r.w, r.h * 0.5, bottom);
    ui.rect(r.x + 2.0, r.y + 2.0, r.w - 4.0, 2.0, [255, 255, 255, if disabled { 10 } else { 40 }]);
    ui.rect_outline(r.x, r.y, r.w, r.h, 2.0, edge);
    let scale = 2.0;
    let tw = text_pixel_width(label, scale);
    let mut tx = r.x + (r.w - tw) * 0.5;
    if hovered && !disabled {
        // Animated pointer arrows slide in from both sides of the label.
        let slide = (t * 6.0).sin() * 2.0;
        ui.rect(r.x + 8.0 + slide, r.y + r.h * 0.5 - 6.0, 4.0, 12.0, [255, 214, 120, 255]);
        ui.rect(r.x + r.w - 12.0 - slide, r.y + r.h * 0.5 - 6.0, 4.0, 12.0, [255, 214, 120, 255]);
        tx += 0.0;
    }
    ui.text_shadow(tx.round(), (r.y + (r.h - 14.0) * 0.5).round(), scale, label, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{MAX_UI_INDICES, MAX_UI_VERTS};

    fn scene(sw: f32, sh: f32, t: f32) -> UiBatch {
        let mut ui = UiBatch::new();
        draw_backdrop(&mut ui, sw, sh, t, sw * 0.4);
        draw_logo(&mut ui, sw, sh, t, true);
        draw_footer(&mut ui, sw, sh);
        for i in 0..4 {
            let r = UiRect { x: sw * 0.5 - 140.0, y: sh * 0.5 + i as f32 * 58.0, w: 280.0, h: 46.0 };
            draw_button(&mut ui, &r, "LOAD WORLD", i == 1, i == 3, t);
        }
        ui
    }

    #[test]
    fn fits_vertex_budget_at_every_window_size_and_stays_finite() {
        for (sw, sh) in [(640.0, 480.0), (800.0, 600.0), (1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0)] {
            for t in [0.0, 1.3, 47.9, 99999.0] {
                let ui = scene(sw, sh, t);
                // Leaves headroom for the menu's own labels and delete buttons.
                assert!(ui.vertices.len() <= MAX_UI_VERTS - 2500, "{sw}x{sh}: {} verts", ui.vertices.len());
                assert!(ui.indices.len() <= MAX_UI_INDICES - 3700);
                assert!(ui.vertices.iter().all(|v| v.pos[0].is_finite() && v.pos[1].is_finite()), "NaN at {sw}x{sh}");
            }
        }
    }

    #[test]
    fn animation_moves_but_is_deterministic() {
        let a = scene(1280.0, 720.0, 5.0);
        let b = scene(1280.0, 720.0, 5.0);
        let c = scene(1280.0, 720.0, 9.0);
        let sig = |u: &UiBatch| u.vertices.iter().map(|v| (v.pos[0] * 7.0 + v.pos[1] * 13.0) as f64).sum::<f64>();
        assert_eq!(sig(&a), sig(&b));
        assert_ne!(sig(&a), sig(&c), "nothing animates");
    }

    #[test]
    fn logo_and_buttons_stay_on_screen() {
        for (sw, sh) in [(800.0, 600.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            let mut ui = UiBatch::new();
            draw_logo(&mut ui, sw, sh, 3.0, true);
            for v in &ui.vertices {
                assert!(v.pos[0] >= -1.0 && v.pos[0] <= sw + 1.0, "x {} off {sw}x{sh}", v.pos[0]);
                assert!(v.pos[1] >= -1.0 && v.pos[1] <= sh * 0.5, "logo reaches the button area at {sw}x{sh}: y {}", v.pos[1]);
            }
        }
    }

    #[test]
    fn sky_gradient_runs_dark_to_warm() {
        let top = sky_color(0.0);
        let low = sky_color(1.0);
        assert!(top[0] + top[1] + top[2] < low[0] + low[1] + low[2]);
        assert!(low[0] > low[2], "horizon should be warm");
    }
}

#[cfg(test)]
mod preview_tool {
    use super::*;

    /// `TITLE_DUMP=<file> cargo test preview_tool -- --ignored` writes the quads for an offline preview.
    #[test]
    #[ignore]
    fn dump_scene() {
        let path = std::env::var("TITLE_DUMP").expect("TITLE_DUMP");
        let (sw, sh, t) = (1280.0, 720.0, 6.0);
        let mut ui = UiBatch::new();
        draw_backdrop(&mut ui, sw, sh, t, 700.0);
        draw_logo(&mut ui, sw, sh, t, true);
        draw_footer(&mut ui, sw, sh);
        for (i, l) in ["PLAY", "QUIT"].iter().enumerate() {
            let r = UiRect { x: (sw - 280.0) * 0.5, y: 330.0 + i as f32 * 58.0, w: 280.0, h: 46.0 };
            draw_button(&mut ui, &r, l, i == 0, false, t);
        }
        let mut out = String::new();
        for q in ui.vertices.chunks(4) {
            out += &format!("{} {} {} {} {} {} {} {} {} {} {}\n", q[0].pos[0], q[0].pos[1], q[2].pos[0], q[2].pos[1], q[0].uv[0], q[0].uv[1], q[2].uv[0], q[2].uv[1], q[0].color[0], q[0].color[1], format!("{} {}", q[0].color[2], q[0].color[3]));
        }
        std::fs::write(path, out).unwrap();
    }
}
