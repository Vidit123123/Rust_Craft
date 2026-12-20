use std::path::Path;

use miniquad::{FilterMode, MipmapFilterMode, RenderingBackend, TextureFormat, TextureId, TextureParams, TextureWrap};

use crate::png::{read_rgba_png, write_rgba_png};

pub const ATLAS_PATH: &str = "assets/textures/atlas.png";

pub const ATLAS_SIZE: usize = 1024;
pub const TILE_SIZE: usize = 64;
const SOURCE_TILE_SIZE: usize = 16;
const PIXEL_SCALE: usize = TILE_SIZE / SOURCE_TILE_SIZE;
pub const TILES_PER_ROW: usize = 16;
pub const SOLID_WHITE_TILE: u8 = 30;
pub const FONT_TILE_BASE: u8 = 128;

#[inline]
fn hash2(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(374_761_393)
        ^ y.wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn shade(rgb: [u8; 3], delta: i32, alpha: u8) -> [u8; 4] {
    [
        (rgb[0] as i32 + delta).clamp(0, 255) as u8,
        (rgb[1] as i32 + delta).clamp(0, 255) as u8,
        (rgb[2] as i32 + delta).clamp(0, 255) as u8,
        alpha,
    ]
}

fn set_tile_pixel(atlas: &mut [u8], tile: u8, px: usize, py: usize, rgba: [u8; 4]) {
    let tx = (tile as usize) % TILES_PER_ROW;
    let ty = (tile as usize) / TILES_PER_ROW;
    // The existing hand-authored patterns use a 16x16 logical grid. Expand
    // each logical pixel to a 4x4 area in the 64x64 atlas tile.
    let ax = tx * TILE_SIZE + px * PIXEL_SCALE;
    let ay = ty * TILE_SIZE + py * PIXEL_SCALE;
    for dy in 0..PIXEL_SCALE {
        for dx in 0..PIXEL_SCALE {
            let idx = ((ay + dy) * ATLAS_SIZE + ax + dx) * 4;
            atlas[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
}

fn fill_noisy_tile(
    atlas: &mut [u8],
    tile: u8,
    base: [u8; 3],
    variance: i32,
    alpha: u8,
    seed: u32,
) {
    for y in 0..16 {
        for x in 0..16 {
            let n = (hash2(x as u32, y as u32, seed) % (variance as u32 * 2 + 1)) as i32 - variance;
            set_tile_pixel(atlas, tile, x, y, shade(base, n, alpha));
        }
    }
}

fn fill_ore_tile(atlas: &mut [u8], tile: u8, ore_rgb: [u8; 3], ore_hi: [u8; 3], seed: u32) {
    fill_noisy_tile(atlas, tile, [126, 128, 130], 14, 255, 300 + seed);
    let flecks = [
        (3, 3), (4, 3), (3, 4),
        (10, 2), (11, 2), (11, 3),
        (6, 7), (7, 7), (6, 8), (7, 8),
        (2, 11), (3, 12),
        (11, 10), (12, 10), (12, 11),
        (8, 13), (9, 13),
    ];
    for (i, &(x, y)) in flecks.iter().enumerate() {
        let px = (x + (seed as usize + i) % 2) % 14 + 1;
        let py = (y + (seed as usize / 2) % 2) % 14 + 1;
        let col = if i % 3 == 0 { ore_hi } else { ore_rgb };
        set_tile_pixel(atlas, tile, px, py, [col[0], col[1], col[2], 255]);
    }
}


/// Draw a recognizable 16x16 armor silhouette. D=outline, B=body,
/// H=highlight, S=material detail, .=transparent.
fn draw_armor_icon(atlas: &mut [u8], tile: u8, material: usize, part: usize) {
    const HELMET: [&str; 16] = [
        "................", "......DDDD......", "....DDBBBBDD....", "...DBBBBBBBBD...",
        "..DBBBBBBBBBBD..", "..DBBSSBBSSBBD..", "..DBBSSBBSSBBD..", "..DBBBBBBBBBBD..",
        "...DBBBBBBBBD...", "....DDDDDDDD....", "................", "................",
        "................", "................", "................", "................",
    ];
    const CHEST: [&str; 16] = [
        "................", "................", "...DD......DD...", "..DBBD....DBBD..",
        ".DBBBBDDDDBBBBD.", ".DBBBBBBBBBBBBD.", "..DBBBBBBBBBBD..", "..DBBBBBBBBBBD..",
        "..DBBBSSSSBBBBD.", "..DBBBSSSSBBBBD.", "..DBBBBBBBBBBD..", "..DBBBBBBBBBBD..",
        "...DBBBBBBBBD...", "...DDDDDDDDDD...", "................", "................",
    ];
    const LEGS: [&str; 16] = [
        "................", "................", "..DDDDDDDDDD....", "..DBBBBBBBBD....",
        "..DBBBBBBBBD....", "..DBBBSSBBBBD...", "..DBBBSSBBBBD...", "..DBBBBBBBBD....",
        "..DBBBBBBBBD....", "..DBBBD..DBBBD..", "..DBBBD..DBBBD..", "..DBBBD..DBBBD..",
        "..DBBBD..DBBBD..", "..DBBBD..DBBBD..", "...DDD....DDD...", "................",
    ];
    const BOOTS: [&str; 16] = [
        "................", "................", "................", "................",
        "................", "..DDD......DDD..", "..DBBD....DBBD..", "..DBBD....DBBD..",
        "..DBBD....DBBD..", "..DBBD....DBBD..", "..DBBBBBBBBBBD..", "..DBBBBBBBBBBD..",
        "..DBBBBBBBBBBD..", ".DDDDDDDDDDDDDD.", ".DHHHDDDHHHDDDD.", "................",
    ];
    let pattern = match part { 0 => &HELMET, 1 => &CHEST, 2 => &LEGS, _ => &BOOTS };
    let body = match material {
        0 => [156, 92, 48], 1 => [194, 198, 206], _ => [62, 220, 232],
    };
    let outline = shade(body, -62, 255);
    let highlight = shade(body, 38, 255);
    let detail = match material {
        0 => [224, 174, 104, 255],
        1 => [236, 240, 246, 255],
        _ => [174, 252, 255, 255],
    };
    for (y, row) in pattern.iter().enumerate() {
        for (x, mark) in row.chars().enumerate() {
            let color = match mark {
                'D' => Some(outline),
                'B' => Some([body[0], body[1], body[2], 255]),
                'H' => Some(highlight),
                'S' => Some(detail),
                _ => None,
            };
            if let Some(color) = color { set_tile_pixel(atlas, tile, x, y, color); }
        }
    }
}

fn generate_block_tiles(atlas: &mut [u8]) {
    draw_bed_tiles(atlas);
    // 0: Grass Top
    fill_noisy_tile(atlas, 0, [96, 168, 62], 18, 255, 10);
    for y in 0..16 {
        for x in 0..16 {
            if hash2(x as u32, y as u32, 11) % 7 == 0 {
                set_tile_pixel(atlas, 0, x, y, [78, 146, 49, 255]);
            }
        }
    }

    // 2: Dirt
    fill_noisy_tile(atlas, 2, [132, 92, 60], 16, 255, 20);
    for y in 0..16 {
        for x in 0..16 {
            if hash2(x as u32, y as u32, 21) % 11 == 0 {
                set_tile_pixel(atlas, 2, x, y, [104, 72, 46, 255]);
            }
        }
    }

    // 1: Grass Side (dirt bottom + jagged green overhang at top)
    fill_noisy_tile(atlas, 1, [132, 92, 60], 16, 255, 20);
    for x in 0..16 {
        let fringe = 3 + (hash2(x as u32, 0, 15) % 3) as usize;
        for y in 0..fringe {
            let n = (hash2(x as u32, y as u32, 16) % 16) as i32 - 8;
            set_tile_pixel(atlas, 1, x, y, shade([96, 168, 62], n, 255));
        }
    }

    // 3: Stone
    fill_noisy_tile(atlas, 3, [126, 128, 130], 14, 255, 30);
    for y in 0..16 {
        for x in 0..16 {
            if hash2(x as u32, y as u32, 31) % 9 == 0 {
                set_tile_pixel(atlas, 3, x, y, [106, 108, 112, 255]);
            }
        }
    }

    // 4: Cobblestone
    fill_noisy_tile(atlas, 4, [118, 118, 120], 14, 255, 40);
    for y in 0..16 {
        for x in 0..16 {
            let mortar = y % 4 == 0 || (x + (y / 4) * 3) % 5 == 0;
            if mortar {
                set_tile_pixel(atlas, 4, x, y, [78, 78, 82, 255]);
            } else if (x + y) % 5 == 1 {
                set_tile_pixel(atlas, 4, x, y, [144, 144, 148, 255]);
            }
        }
    }

    // 5: Sand
    fill_noisy_tile(atlas, 5, [224, 206, 148], 11, 255, 50);

    // 6: Gravel
    fill_noisy_tile(atlas, 6, [134, 130, 126], 24, 255, 60);

    // 7: Oak Log Side
    for y in 0..16 {
        for x in 0..16 {
            let streak = (hash2(x as u32, y as u32 / 3, 70) % 24) as i32 - 12;
            let base = if x % 4 == 0 { [88, 62, 38] } else { [108, 78, 48] };
            set_tile_pixel(atlas, 7, x, y, shade(base, streak, 255));
        }
    }

    // 8: Oak Log Top (concentric rings)
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            if border {
                set_tile_pixel(atlas, 8, x, y, [94, 66, 40, 255]);
            } else {
                let dx = (x as i32 - 7).abs().max((y as i32 - 7).abs());
                let col = if dx % 2 == 0 { [186, 148, 96] } else { [154, 118, 72] };
                set_tile_pixel(atlas, 8, x, y, [col[0], col[1], col[2], 255]);
            }
        }
    }

    // 9: Oak Leaves (alpha cutout holes!)
    for y in 0..16 {
        for x in 0..16 {
            let h = hash2(x as u32, y as u32, 90) % 10;
            if h < 2 {
                set_tile_pixel(atlas, 9, x, y, [30, 74, 28, 0]);
            } else if h < 5 {
                set_tile_pixel(atlas, 9, x, y, [46, 108, 40, 255]);
            } else {
                set_tile_pixel(atlas, 9, x, y, [68, 138, 54, 255]);
            }
        }
    }

    // 10: Oak Planks
    for y in 0..16 {
        for x in 0..16 {
            let seam_y = y % 4 == 0;
            let seam_x = (y / 4) % 2 == 0 && x == 8 || (y / 4) % 2 == 1 && x == 0;
            if seam_y || seam_x {
                set_tile_pixel(atlas, 10, x, y, [118, 86, 48, 255]);
            } else {
                let grain = (hash2(x as u32 / 2, y as u32, 100) % 14) as i32 - 7;
                set_tile_pixel(atlas, 10, x, y, shade([172, 134, 82], grain, 255));
            }
        }
    }

    // 11: Glass (alpha cutout)
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            let glint = (x + y == 5 || x + y == 6) && x >= 2 && x <= 5
                || (x + y == 24) && x >= 10 && x <= 13;
            if border {
                set_tile_pixel(atlas, 11, x, y, [175, 222, 238, 255]);
            } else if glint {
                set_tile_pixel(atlas, 11, x, y, [242, 252, 255, 255]);
            } else {
                set_tile_pixel(atlas, 11, x, y, [180, 230, 245, 0]);
            }
        }
    }

    // 12: Bricks
    for y in 0..16 {
        for x in 0..16 {
            let mortar_y = y % 4 == 0;
            let offset = if (y / 4) % 2 == 0 { 0 } else { 4 };
            let mortar_x = (x + offset) % 8 == 0;
            if mortar_y || mortar_x {
                set_tile_pixel(atlas, 12, x, y, [202, 198, 188, 255]);
            } else {
                let n = (hash2(x as u32, y as u32, 120) % 18) as i32 - 9;
                set_tile_pixel(atlas, 12, x, y, shade([162, 74, 58], n, 255));
            }
        }
    }

    // 13..=16: Ores (Coal, Iron, Gold, Diamond)
    fill_ore_tile(atlas, 13, [34, 34, 38], [56, 56, 62], 1);
    fill_ore_tile(atlas, 14, [208, 174, 146], [238, 206, 178], 2);
    fill_ore_tile(atlas, 15, [238, 198, 48], [255, 236, 110], 3);
    fill_ore_tile(atlas, 16, [74, 224, 232], [160, 250, 255], 4);

    // 17: Snow
    fill_noisy_tile(atlas, 17, [242, 248, 252], 8, 255, 170);

    // 18: Ice (translucent)
    fill_noisy_tile(atlas, 18, [138, 196, 244], 10, 205, 180);
    for i in 2..13 {
        set_tile_pixel(atlas, 18, i, i, [214, 240, 255, 225]);
    }

    // 19: Water (translucent)
    fill_noisy_tile(atlas, 19, [42, 116, 212], 14, 182, 190);
    for y in 0..16 {
        for x in 0..16 {
            if (x + y * 2) % 9 == 0 {
                set_tile_pixel(atlas, 19, x, y, [78, 152, 236, 190]);
            }
        }
    }

    // 20: Bedrock
    fill_noisy_tile(atlas, 20, [52, 52, 56], 24, 255, 200);

    // 21: Glowstone
    fill_noisy_tile(atlas, 21, [236, 188, 86], 24, 255, 210);
    for y in 0..16 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 15 || (x + y) % 6 == 0 {
                set_tile_pixel(atlas, 21, x, y, [168, 118, 42, 255]);
            } else if hash2(x as u32, y as u32, 211) % 5 == 0 {
                set_tile_pixel(atlas, 21, x, y, [255, 242, 172, 255]);
            }
        }
    }

    // 22: Birch Log Side
    fill_noisy_tile(atlas, 22, [224, 220, 212], 10, 255, 220);
    for y in 0..16 {
        for x in 0..16 {
            if (y % 4 == 1 || y % 5 == 3) && hash2(x as u32 / 3, y as u32, 221) % 4 == 0 {
                set_tile_pixel(atlas, 22, x, y, [56, 54, 52, 255]);
            }
        }
    }

    // 23: Birch Log Top
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            if border {
                set_tile_pixel(atlas, 23, x, y, [205, 200, 192, 255]);
            } else {
                let dx = (x as i32 - 7).abs().max((y as i32 - 7).abs());
                let col = if dx % 2 == 0 { [212, 190, 142] } else { [184, 162, 118] };
                set_tile_pixel(atlas, 23, x, y, [col[0], col[1], col[2], 255]);
            }
        }
    }

    // 24: Cactus Side
    for y in 0..16 {
        for x in 0..16 {
            let stripe = x % 4 == 0;
            let col = if stripe { [54, 114, 42] } else { [74, 148, 58] };
            let n = (hash2(x as u32, y as u32, 240) % 10) as i32 - 5;
            set_tile_pixel(atlas, 24, x, y, shade(col, n, 255));
            if stripe && y % 4 == 2 {
                set_tile_pixel(atlas, 24, x, y, [210, 220, 175, 255]);
            }
        }
    }

    // 25: Cactus Top
    fill_noisy_tile(atlas, 25, [76, 152, 60], 12, 255, 250);

    // 26: Crafting Table Top (3x3 grid on planks)
    fill_noisy_tile(atlas, 26, [162, 114, 68], 10, 255, 260);
    for y in 0..16 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 15 {
                set_tile_pixel(atlas, 26, x, y, [94, 62, 34, 255]);
            } else if x == 5 || x == 10 || y == 5 || y == 10 {
                set_tile_pixel(atlas, 26, x, y, [68, 44, 24, 255]);
            }
        }
    }

    // 27: Crafting Table Side
    fill_noisy_tile(atlas, 27, [154, 116, 70], 10, 255, 270);
    for y in 0..16 {
        for x in 0..16 {
            if y < 3 || y == 15 || x == 0 || x == 15 {
                set_tile_pixel(atlas, 27, x, y, [104, 72, 40, 255]);
            } else if (x == 5 || x == 6) && (5..=11).contains(&y) {
                set_tile_pixel(atlas, 27, x, y, [164, 170, 178, 255]);
            } else if (x == 10 || x == 11) && (6..=11).contains(&y) {
                set_tile_pixel(atlas, 27, x, y, [92, 60, 32, 255]);
            }
        }
    }

    // 28: Raw Pork (food item icon)
    fill_noisy_tile(atlas, 28, [232, 142, 150], 10, 255, 280);
    for y in 0..16 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 15 {
                set_tile_pixel(atlas, 28, x, y, [168, 88, 98, 255]);
            } else if (x + y) % 5 == 0 {
                set_tile_pixel(atlas, 28, x, y, [250, 206, 210, 255]);
            }
        }
    }

    // 31: Copper Ore
    fill_ore_tile(atlas, 31, [190, 112, 62], [238, 166, 92], 5);

    // 32: Copper Ingot (icon)
    draw_ingot_tile(atlas, 32, [196, 114, 62], [238, 162, 98]);

    // 33: Clay
    fill_noisy_tile(atlas, 33, [152, 160, 174], 10, 255, 330);

    // 34: Clay Bricks
    for y in 0..16 {
        for x in 0..16 {
            let mortar = y % 4 == 0 || (x + if (y / 4) % 2 == 0 { 0 } else { 4 }) % 8 == 0;
            let color = if mortar { [205, 190, 176, 255] } else { [174, 112, 86, 255] };
            set_tile_pixel(atlas, 34, x, y, color);
        }
    }

    // 35..=40: Tin & Silver Ores/Ingots/Blocks
    fill_ore_tile(atlas, 35, [175, 186, 196], [220, 228, 236], 6);
    draw_ingot_tile(atlas, 36, [170, 180, 192], [222, 230, 238]);
    draw_metal_block(atlas, 37, [166, 176, 188], [212, 222, 234]);
    fill_ore_tile(atlas, 38, [204, 212, 228], [244, 248, 255], 7);
    draw_ingot_tile(atlas, 39, [202, 210, 224], [246, 250, 255]);
    draw_metal_block(atlas, 40, [196, 204, 220], [238, 244, 255]);

    // 41..=47: Emerald, Lapis, Redstone
    fill_ore_tile(atlas, 41, [38, 188, 86], [120, 246, 152], 8);
    draw_metal_block(atlas, 42, [34, 176, 78], [104, 238, 140]);
    fill_ore_tile(atlas, 43, [34, 78, 194], [96, 148, 248], 9);
    draw_metal_block(atlas, 44, [32, 72, 184], [82, 128, 235]);
    fill_ore_tile(atlas, 45, [198, 28, 28], [252, 84, 72], 10);
    // 46: Redstone Dust
    draw_dust_tile(atlas, 46, [208, 24, 24], [255, 92, 84]);
    draw_metal_block(atlas, 47, [166, 22, 22], [228, 62, 54]);

    // 48..=56: Stone variants & Moss/Podzol
    fill_noisy_tile(atlas, 48, [34, 24, 48], 14, 255, 548); // Obsidian
    for i in 0..16 {
        set_tile_pixel(atlas, 48, (i * 3) % 16, (i * 5) % 16, [74, 44, 108, 255]);
    }
    fill_noisy_tile(atlas, 49, [58, 60, 68], 12, 255, 549); // Basalt
    fill_noisy_tile(atlas, 50, [152, 104, 88], 16, 255, 550); // Granite
    fill_noisy_tile(atlas, 51, [230, 228, 234], 10, 255, 551); // Marble
    for i in 0..16 {
        set_tile_pixel(atlas, 51, i, (i + 3) % 16, [196, 196, 206, 255]);
    }
    fill_noisy_tile(atlas, 52, [132, 136, 140], 14, 255, 552); // Andesite
    fill_noisy_tile(atlas, 53, [76, 78, 88], 14, 255, 553); // Deepslate
    // 54: Mossy Cobblestone
    fill_noisy_tile(atlas, 54, [118, 118, 120], 14, 255, 40);
    for y in 0..16 {
        for x in 0..16 {
            if y % 4 == 0 || (x + (y / 4) * 3) % 5 == 0 {
                set_tile_pixel(atlas, 54, x, y, [72, 118, 56, 255]);
            }
        }
    }
    fill_noisy_tile(atlas, 55, [86, 142, 58], 16, 255, 555); // Moss Block
    fill_noisy_tile(atlas, 56, [118, 78, 46], 14, 255, 556); // Podzol

    // 57..=65: Wood variants
    draw_planks_tile(atlas, 57, [182, 142, 88], [122, 90, 50], true); // Oak Slab
    draw_planks_tile(atlas, 58, [172, 134, 82], [108, 76, 42], false); // Oak Stairs
    draw_planks_tile(atlas, 59, [212, 198, 148], [164, 148, 102], false); // Birch Planks
    draw_leaves_tile(atlas, 60, [92, 152, 66], [64, 118, 44], 60); // Birch Leaves
    draw_log_tile(atlas, 61, [74, 52, 32], [54, 36, 20]); // Spruce Log
    draw_planks_tile(atlas, 62, [122, 86, 52], [84, 56, 32], false); // Spruce Planks
    draw_leaves_tile(atlas, 63, [46, 94, 54], [32, 70, 38], 63); // Spruce Leaves
    draw_log_tile(atlas, 64, [104, 96, 88], [76, 70, 64]); // Acacia Log
    draw_planks_tile(atlas, 65, [186, 102, 56], [134, 68, 34], false); // Acacia Planks
    draw_leaves_tile(atlas, 66, [102, 146, 54], [74, 112, 36], 66); // Acacia Leaves

    // 67: Wool
    fill_noisy_tile(atlas, 67, [238, 238, 240], 8, 255, 567);

    // 68: Hay Bale
    for y in 0..16 {
        for x in 0..16 {
            let band = y == 4 || y == 11;
            let col = if band { [172, 58, 42, 255] } else { shade([216, 182, 64], (hash2(x as u32, y as u32, 568) % 20) as i32 - 10, 255) };
            set_tile_pixel(atlas, 68, x, y, col);
        }
    }

    // 69: Pumpkin
    for y in 0..16 {
        for x in 0..16 {
            let rib = x % 4 == 0;
            let base = if rib { [196, 104, 24] } else { [228, 128, 34] };
            set_tile_pixel(atlas, 69, x, y, shade(base, 0, 255));
        }
    }

    // 70: Melon
    for y in 0..16 {
        for x in 0..16 {
            let stripe = x % 4 == 0;
            let base = if stripe { [58, 126, 42] } else { [116, 178, 56] };
            set_tile_pixel(atlas, 70, x, y, shade(base, 0, 255));
        }
    }

    // 71: Bookshelf
    draw_planks_tile(atlas, 71, [172, 134, 82], [118, 86, 48], false);
    for y in 2..=6 {
        for x in 1..15 {
            let col = match x % 4 {
                0 => [34, 34, 42, 255],
                1 => [178, 48, 44, 255],
                2 => [48, 112, 186, 255],
                _ => [64, 152, 74, 255],
            };
            set_tile_pixel(atlas, 71, x, y, col);
            set_tile_pixel(atlas, 71, x, y + 7, col);
        }
    }

    // 72: Torch
    for y in 5..15 {
        set_tile_pixel(atlas, 72, 7, y, [132, 92, 48, 255]);
        set_tile_pixel(atlas, 72, 8, y, [108, 72, 36, 255]);
    }
    for y in 2..5 {
        for x in 6..=9 {
            let c = if y == 2 || (x >= 7 && x <= 8) { [255, 232, 96, 255] } else { [248, 146, 36, 255] };
            set_tile_pixel(atlas, 72, x, y, c);
        }
    }

    // 73: Lantern
    fill_noisy_tile(atlas, 73, [44, 48, 56], 6, 255, 573);
    for y in 4..13 {
        for x in 4..12 {
            let glow = if (x + y) % 2 == 0 { [255, 224, 120, 255] } else { [244, 178, 64, 255] };
            set_tile_pixel(atlas, 73, x, y, glow);
        }
    }

    // 74: Furnace Front
    fill_noisy_tile(atlas, 74, [118, 118, 122], 12, 255, 574);
    for y in 2..6 {
        for x in 3..13 {
            set_tile_pixel(atlas, 74, x, y, [42, 42, 46, 255]);
        }
    }
    for y in 9..14 {
        for x in 4..12 {
            let c = if y >= 12 { [244, 132, 42, 255] } else { [34, 34, 38, 255] };
            set_tile_pixel(atlas, 74, x, y, c);
        }
    }

    // 75: Charcoal, 76: Stick, 77: Flint, 78: BrickItem, 79: CopperBlock
    draw_lump_tile(atlas, 75, [52, 46, 42], [86, 78, 70]);
    for i in 3..13 {
        set_tile_pixel(atlas, 76, i, 15 - i, [138, 96, 52, 255]);
        set_tile_pixel(atlas, 76, i, 14 - i, [168, 120, 68, 255]);
    }
    draw_lump_tile(atlas, 77, [48, 50, 56], [96, 100, 110]);
    draw_ingot_tile(atlas, 78, [164, 72, 56], [198, 96, 76]);
    draw_metal_block(atlas, 79, [190, 112, 62], [228, 152, 92]);

    // 80: Coal, 81: IronIngot, 82: GoldIngot, 83: Diamond
    draw_lump_tile(atlas, 80, [28, 28, 32], [62, 62, 70]);
    draw_ingot_tile(atlas, 81, [196, 198, 204], [242, 244, 248]);
    draw_ingot_tile(atlas, 82, [232, 188, 42], [255, 232, 108]);
    draw_gem_tile(atlas, 83, [68, 224, 234], [174, 252, 255]);

    // 84: Cooked Pork
    fill_noisy_tile(atlas, 84, [168, 94, 62], 10, 255, 584);
    for y in 0..16 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 15 {
                set_tile_pixel(atlas, 84, x, y, [112, 58, 36, 255]);
            }
        }
    }

    // 85: Paper
    for y in 2..14 {
        for x in 3..13 {
            let border = x == 3 || x == 12 || y == 2 || y == 13;
            set_tile_pixel(atlas, 85, x, y, if border { [186, 190, 198, 255] } else { [244, 244, 248, 255] });
        }
    }

    // 86: Book
    for y in 2..14 {
        for x in 3..13 {
            let spine = x <= 4;
            let page = x >= 11 && (y >= 4 && y <= 11);
            let col = if spine {
                [92, 54, 28, 255]
            } else if page {
                [238, 234, 220, 255]
            } else {
                [142, 86, 44, 255]
            };
            set_tile_pixel(atlas, 86, x, y, col);
        }
    }

    // 87: Stone Bricks, 88: Sandstone, 89: Smooth Stone
    for y in 0..16 {
        for x in 0..16 {
            let mortar = y % 8 == 0 || (x + if y >= 8 { 8 } else { 0 }) % 16 == 0;
            let col = if mortar { [88, 90, 94, 255] } else { shade([128, 130, 134], 0, 255) };
            set_tile_pixel(atlas, 87, x, y, col);
        }
    }
    fill_noisy_tile(atlas, 88, [218, 200, 146], 10, 255, 588);
    for x in 0..16 {
        set_tile_pixel(atlas, 88, x, 3, [194, 174, 120, 255]);
        set_tile_pixel(atlas, 88, x, 10, [194, 174, 120, 255]);
    }
    fill_noisy_tile(atlas, 89, [154, 156, 160], 6, 255, 589);

    // 90: Glass Pane, 91: Ladder, 92: Oak Fence
    for y in 0..16 {
        for x in 0..16 {
            if x == 0 || x == 15 || y == 0 || y == 15 {
                set_tile_pixel(atlas, 90, x, y, [170, 224, 240, 255]);
            } else if x == y {
                set_tile_pixel(atlas, 90, x, y, [238, 250, 255, 220]);
            }
        }
    }
    for y in 1..15 {
        set_tile_pixel(atlas, 91, 3, y, [152, 114, 68, 255]);
        set_tile_pixel(atlas, 91, 4, y, [122, 88, 48, 255]);
        set_tile_pixel(atlas, 91, 11, y, [152, 114, 68, 255]);
        set_tile_pixel(atlas, 91, 12, y, [122, 88, 48, 255]);
        if y == 3 || y == 7 || y == 11 {
            for x in 3..=12 {
                set_tile_pixel(atlas, 91, x, y, [176, 134, 82, 255]);
            }
        }
    }
    for y in 2..15 {
        for x in 6..10 {
            set_tile_pixel(atlas, 92, x, y, [168, 128, 76, 255]);
        }
        if y == 5 || y == 10 {
            for x in 1..15 {
                set_tile_pixel(atlas, 92, x, y, [142, 106, 62, 255]);
            }
        }
    }

    // 93..=96: Pickaxes (Wood, Stone, Iron, Diamond)
    draw_pickaxe_tile(atlas, 93, [168, 128, 76], [122, 88, 48]);
    draw_pickaxe_tile(atlas, 94, [138, 140, 146], [96, 98, 104]);
    draw_pickaxe_tile(atlas, 95, [212, 216, 222], [156, 162, 170]);
    draw_pickaxe_tile(atlas, 96, [74, 226, 234], [38, 176, 188]);

    // 97..=100: Swords (Wood, Stone, Iron, Diamond)
    draw_sword_tile(atlas, 97, [168, 128, 76], [122, 88, 48]);
    draw_sword_tile(atlas, 98, [138, 140, 146], [96, 98, 104]);
    draw_sword_tile(atlas, 99, [212, 216, 222], [156, 162, 170]);
    draw_sword_tile(atlas, 100, [74, 226, 234], [38, 176, 188]);

    // 101: Bone
    for i in 4..12 {
        set_tile_pixel(atlas, 101, i, 15 - i, [238, 232, 214, 255]);
        set_tile_pixel(atlas, 101, i, 14 - i, [218, 212, 194, 255]);
    }
    for (kx, ky) in [(3, 12), (4, 13), (12, 3), (11, 2)] {
        set_tile_pixel(atlas, 101, kx, ky, [244, 238, 222, 255]);
        set_tile_pixel(atlas, 101, kx + 1, ky, [224, 218, 200, 255]);
    }

    // 102: Gunpowder
    draw_dust_tile(atlas, 102, [82, 84, 88], [128, 132, 138]);

    // 103: String
    for i in 3..13 {
        let x = i + if i % 4 < 2 { 0 } else { 1 };
        set_tile_pixel(atlas, 103, x.min(14), i, [236, 238, 242, 255]);
    }

    // 104: Slimeball
    draw_lump_tile(atlas, 104, [104, 204, 84], [158, 242, 134]);

    // 105: Leather
    for y in 3..13 {
        for x in 3..13 {
            let border = x == 3 || x == 12 || y == 3 || y == 12;
            set_tile_pixel(
                atlas,
                105,
                x,
                y,
                if border { [112, 62, 32, 255] } else { [174, 102, 54, 255] },
            );
        }
    }

    // 106: Feather
    for i in 3..13 {
        set_tile_pixel(atlas, 106, i, 15 - i, [245, 245, 248, 255]);
        if i > 4 {
            set_tile_pixel(atlas, 106, i - 1, 15 - i, [216, 220, 228, 255]);
        }
    }

    // 107: Raw Beef & 108: Steak
    fill_noisy_tile(atlas, 107, [196, 62, 58], 10, 255, 607);
    fill_noisy_tile(atlas, 108, [132, 72, 46], 10, 255, 608);
    // 109: Raw Mutton & 110: Cooked Mutton
    fill_noisy_tile(atlas, 109, [218, 114, 114], 10, 255, 609);
    fill_noisy_tile(atlas, 110, [156, 94, 62], 10, 255, 610);

    // 111: Fully opaque tribute chest block/icon. Fill the entire tile first:
    // the previous sparse drawing left transparent pixels, making the chest see-through.
    for y in 0..16 {
        for x in 0..16 {
            let grain = ((x * 7 + y * 11 + x * y) % 9) as u8;
            let base = [112u8.saturating_add(grain), 66u8.saturating_add(grain / 2), 32u8.saturating_add(grain / 3), 255];
            set_tile_pixel(atlas, 111, x, y, base);
        }
    }
    // Dark outer frame and solid wooden panels.
    for y in 1..15 {
        for x in 1..15 {
            let edge = x == 1 || x == 14 || y == 1 || y == 14;
            let seam = y == 7 || y == 8;
            let col = if edge { [55, 34, 20, 255] }
                else if seam { [42, 28, 18, 255] }
                else if (x + y) % 5 == 0 { [151, 91, 43, 255] }
                else { [128, 76, 36, 255] };
            set_tile_pixel(atlas, 111, x, y, col);
        }
    }
    // Bright latch centered on the front.
    for y in 6..11 {
        for x in 7..10 {
            set_tile_pixel(atlas, 111, x, y, [224, 174, 72, 255]);
        }
    }
    set_tile_pixel(atlas, 111, 8, 8, [250, 218, 120, 255]);

    // 112..123: distinct silhouettes for helmets, chestplates, leggings and boots.
    for material in 0..3 {
        for part in 0..4 {
            draw_armor_icon(atlas, 112 + (material * 4 + part) as u8, material, part);
        }
    }

    // 30: Solid White (for tinted UI quads, crosshair, selection)
    for y in 0..16 {
        for x in 0..16 {
            set_tile_pixel(atlas, SOLID_WHITE_TILE, x, y, [255, 255, 255, 255]);
        }
    }
}

fn draw_ingot_tile(atlas: &mut [u8], tile: u8, body: [u8; 3], hi: [u8; 3]) {
    for y in 5..12 {
        for x in 2..14 {
            let border = x == 2 || x == 13 || y == 5 || y == 11;
            let col = if border {
                shade(body, -45, 255)
            } else if y <= 7 {
                [hi[0], hi[1], hi[2], 255]
            } else {
                [body[0], body[1], body[2], 255]
            };
            set_tile_pixel(atlas, tile, x, y, col);
        }
    }
}

fn draw_metal_block(atlas: &mut [u8], tile: u8, body: [u8; 3], hi: [u8; 3]) {
    fill_noisy_tile(atlas, tile, body, 8, 255, tile as u32 * 13);
    for i in 0..16 {
        set_tile_pixel(atlas, tile, i, 0, [hi[0], hi[1], hi[2], 255]);
        set_tile_pixel(atlas, tile, 0, i, [hi[0], hi[1], hi[2], 255]);
        set_tile_pixel(atlas, tile, i, 15, shade(body, -40, 255));
        set_tile_pixel(atlas, tile, 15, i, shade(body, -40, 255));
    }
}

fn draw_dust_tile(atlas: &mut [u8], tile: u8, body: [u8; 3], hi: [u8; 3]) {
    for y in 4..13 {
        for x in 4..13 {
            let dx = (x as i32 - 8).abs();
            let dy = (y as i32 - 8).abs();
            if dx + dy <= 5 {
                let col = if (x + y) % 3 == 0 { hi } else { body };
                set_tile_pixel(atlas, tile, x, y, [col[0], col[1], col[2], 255]);
            }
        }
    }
}

fn draw_lump_tile(atlas: &mut [u8], tile: u8, body: [u8; 3], hi: [u8; 3]) {
    for y in 4..12 {
        for x in 4..12 {
            let dx = (x as i32 - 8).abs();
            let dy = (y as i32 - 8).abs();
            if dx * dx + dy * dy <= 17 {
                let col = if x < 7 && y < 7 { hi } else { body };
                set_tile_pixel(atlas, tile, x, y, [col[0], col[1], col[2], 255]);
            }
        }
    }
}

fn draw_gem_tile(atlas: &mut [u8], tile: u8, body: [u8; 3], hi: [u8; 3]) {
    for y in 3..13 {
        for x in 3..13 {
            let dx = (x as i32 - 7).abs();
            let dy = (y as i32 - 7).abs();
            if dx + dy <= 5 {
                let col = if dx + dy <= 2 || (x < 7 && y < 7) { hi } else { body };
                set_tile_pixel(atlas, tile, x, y, [col[0], col[1], col[2], 255]);
            }
        }
    }
}

fn draw_planks_tile(atlas: &mut [u8], tile: u8, body: [u8; 3], seam: [u8; 3], half: bool) {
    let y_start = if half { 8 } else { 0 };
    for y in y_start..16 {
        for x in 0..16 {
            let seam_y = y % 4 == 0;
            let seam_x = (y / 4) % 2 == 0 && x == 8 || (y / 4) % 2 == 1 && x == 0;
            if seam_y || seam_x {
                set_tile_pixel(atlas, tile, x, y, [seam[0], seam[1], seam[2], 255]);
            } else {
                let n = (hash2(x as u32 / 2, y as u32, tile as u32 * 17) % 12) as i32 - 6;
                set_tile_pixel(atlas, tile, x, y, shade(body, n, 255));
            }
        }
    }
}

fn draw_log_tile(atlas: &mut [u8], tile: u8, bark: [u8; 3], dark: [u8; 3]) {
    for y in 0..16 {
        for x in 0..16 {
            let base = if x % 4 == 0 { dark } else { bark };
            let n = (hash2(x as u32, y as u32 / 2, tile as u32 * 19) % 14) as i32 - 7;
            set_tile_pixel(atlas, tile, x, y, shade(base, n, 255));
        }
    }
}

fn draw_leaves_tile(atlas: &mut [u8], tile: u8, light: [u8; 3], dark: [u8; 3], seed: u32) {
    for y in 0..16 {
        for x in 0..16 {
            let h = hash2(x as u32, y as u32, seed) % 10;
            if h < 2 {
                set_tile_pixel(atlas, tile, x, y, [dark[0], dark[1], dark[2], 0]);
            } else if h < 5 {
                set_tile_pixel(atlas, tile, x, y, [dark[0], dark[1], dark[2], 255]);
            } else {
                set_tile_pixel(atlas, tile, x, y, [light[0], light[1], light[2], 255]);
            }
        }
    }
}

fn draw_pickaxe_tile(atlas: &mut [u8], tile: u8, head: [u8; 3], edge: [u8; 3]) {
    for i in 2..12 {
        set_tile_pixel(atlas, tile, i, 15 - i, [132, 92, 48, 255]);
    }
    let pts = [(6, 2), (7, 2), (8, 2), (9, 2), (10, 3), (11, 4), (12, 5), (12, 6), (12, 7), (12, 8)];
    for &(x, y) in &pts {
        set_tile_pixel(atlas, tile, x, y, [head[0], head[1], head[2], 255]);
        set_tile_pixel(atlas, tile, x - 1, y + 1, [edge[0], edge[1], edge[2], 255]);
    }
}

fn draw_sword_tile(atlas: &mut [u8], tile: u8, blade: [u8; 3], edge: [u8; 3]) {
    set_tile_pixel(atlas, tile, 2, 13, [122, 86, 46, 255]);
    set_tile_pixel(atlas, tile, 3, 12, [122, 86, 46, 255]);
    set_tile_pixel(atlas, tile, 4, 11, [142, 102, 56, 255]);
    set_tile_pixel(atlas, tile, 3, 10, [142, 102, 56, 255]);
    set_tile_pixel(atlas, tile, 5, 12, [142, 102, 56, 255]);
    for i in 5..14 {
        set_tile_pixel(atlas, tile, i, 15 - i, [blade[0], blade[1], blade[2], 255]);
        if i < 13 {
            set_tile_pixel(atlas, tile, i, 14 - i, [edge[0], edge[1], edge[2], 255]);
        }
    }
}

/// Adds subtle per-pixel grain after scaling the original 16x16 patterns.
fn add_fine_texture_detail(atlas: &mut [u8]) {
    for tile in 0u8..=126 {
        // Keep the solid UI sampling tile perfectly uniform.
        if tile == SOLID_WHITE_TILE {
            continue;
        }

        let tile_x = (tile as usize % TILES_PER_ROW) * TILE_SIZE;
        let tile_y = (tile as usize / TILES_PER_ROW) * TILE_SIZE;
        for y in 0..TILE_SIZE {
            for x in 0..TILE_SIZE {
                let idx = ((tile_y + y) * ATLAS_SIZE + tile_x + x) * 4;
                if atlas[idx + 3] == 0 {
                    continue;
                }

                let delta = (hash2(x as u32, y as u32, tile as u32 * 97 + 701) % 5) as i32 - 2;
                for channel in 0..3 {
                    atlas[idx + channel] =
                        (atlas[idx + channel] as i32 + delta).clamp(0, 255) as u8;
                }
            }
        }
    }
}

/// Compact 5x7 bitmap font glyphs for ASCII 32..=126 (each row is 5 bits, MSB=left).
fn glyph_rows(ch: char) -> [u8; 7] {
    match ch {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '"' => [0b01010, 0b01010, 0b01010, 0, 0, 0, 0],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0],
        '$' => [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '\'' => [0b00100, 0b00100, 0b01000, 0, 0, 0, 0],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '*' => [0b00100, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00100],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        ',' => [0, 0, 0, 0, 0b00100, 0b00100, 0b01000],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        '/' => [0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b10000, 0],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        ';' => [0, 0b01100, 0b01100, 0, 0b01100, 0b00100, 0b01000],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0, 0b00100],
        '@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01110],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        '\\' => [0b10000, 0b01000, 0b00100, 0b00100, 0b00010, 0b00001, 0],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '^' => [0b00100, 0b01010, 0b10001, 0, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '`' => [0b01000, 0b00100, 0, 0, 0, 0, 0],
        'a' => [0, 0, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'b' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110],
        'c' => [0, 0, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        'd' => [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111],
        'e' => [0, 0, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        'f' => [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
        'g' => [0, 0, 0b01111, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'i' => [0b00100, 0, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        'j' => [0b00010, 0, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'm' => [0, 0, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001],
        'n' => [0, 0, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'o' => [0, 0, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        'p' => [0, 0, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0, 0, 0b01111, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0, 0, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
        's' => [0, 0, 0b01110, 0b10000, 0b01110, 0b00001, 0b11110],
        't' => [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
        'u' => [0, 0, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'v' => [0, 0, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'w' => [0, 0, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
        'x' => [0, 0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'y' => [0, 0, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'z' => [0, 0, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],
        '{' => [0b00010, 0b00100, 0b00100, 0b01000, 0b00100, 0b00100, 0b00010],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '}' => [0b01000, 0b00100, 0b00100, 0b00010, 0b00100, 0b00100, 0b01000],
        '~' => [0b01000, 0b10101, 0b00010, 0, 0, 0, 0],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

fn generate_font_tiles(atlas: &mut [u8]) {
    for code in 32u8..=126u8 {
        let tile = FONT_TILE_BASE + (code - 32);
        let rows = glyph_rows(code as char);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    // Place 5x7 glyph inside pixels (1..6, 1..8) of the 16x16 tile.
                    set_tile_pixel(atlas, tile, rx + 1, ry + 1, [255, 255, 255, 255]);
                }
            }
        }
    }
}

/// Upscales an existing 256x256 or 512x512 atlas without changing its artwork.
/// This keeps locally customized block and item textures when migrating to 64px tiles.
fn upscale_legacy_atlas(source: &[u8]) -> Vec<u8> {
    let mut upgraded = vec![0u8; ATLAS_SIZE * ATLAS_SIZE * 4];
    let legacy_size = ((source.len() / 4) as f64).sqrt() as usize;
    let scale = ATLAS_SIZE / legacy_size;

    for y in 0..legacy_size {
        for x in 0..legacy_size {
            let src = (y * legacy_size + x) * 4;
            let rgba = [
                source[src],
                source[src + 1],
                source[src + 2],
                source[src + 3],
            ];
            let dst_x = x * scale;
            let dst_y = y * scale;
            for dy in 0..scale {
                for dx in 0..scale {
                    let dst = ((dst_y + dy) * ATLAS_SIZE + dst_x + dx) * 4;
                    upgraded[dst..dst + 4].copy_from_slice(&rgba);
                }
            }
        }
    }

    upgraded
}

/// Draws a red-and-white bed icon on the 16x16 logical tile grid.
const BED_WOOD_DARK: [u8; 4] = [78, 48, 24, 255];
const BED_WOOD: [u8; 4] = [138, 90, 46, 255];
const BED_WOOD_LIGHT: [u8; 4] = [176, 122, 68, 255];
const BED_RED_DARK: [u8; 4] = [128, 30, 36, 255];
const BED_RED: [u8; 4] = [186, 44, 52, 255];
const BED_RED_LIGHT: [u8; 4] = [222, 78, 82, 255];
const BED_WHITE: [u8; 4] = [244, 240, 228, 255];
const BED_WHITE_SHADE: [u8; 4] = [208, 204, 190, 255];

/// Inventory icon (tile 124): a bed seen from the side, on a transparent background.
fn draw_bed_tile(atlas: &mut [u8], tile: u8) {
    for y in 0..16 { for x in 0..16 { set_tile_pixel(atlas, tile, x, y, [0, 0, 0, 0]); } }
    // Headboard (left, tall) and footboard (right, short).
    for y in 3..14 { for x in 1..3 {
        set_tile_pixel(atlas, tile, x, y, if x == 1 { BED_WOOD_LIGHT } else { BED_WOOD });
    }}
    for x in 1..3 { set_tile_pixel(atlas, tile, x, 3, BED_WOOD_LIGHT); }
    for y in 8..14 { for x in 13..15 {
        set_tile_pixel(atlas, tile, x, y, if x == 13 { BED_WOOD } else { BED_WOOD_DARK });
    }}
    // Frame rail and legs.
    for x in 1..15 { set_tile_pixel(atlas, tile, x, 11, BED_WOOD); set_tile_pixel(atlas, tile, x, 12, BED_WOOD_DARK); }
    for y in 13..15 { for x in [1, 2, 13, 14] { set_tile_pixel(atlas, tile, x, y, BED_WOOD_DARK); } }
    // Mattress.
    for y in 9..11 { for x in 3..13 {
        set_tile_pixel(atlas, tile, x, y, if y == 10 { BED_WHITE_SHADE } else { BED_WHITE });
    }}
    // Pillow.
    for y in 7..9 { for x in 3..7 {
        let corner = (x == 3 || x == 6) && y == 7;
        if !corner { set_tile_pixel(atlas, tile, x, y, if y == 8 { BED_WHITE_SHADE } else { BED_WHITE }); }
    }}
    // Blanket draped over the foot half, with a folded light edge and a hanging flap.
    for y in 7..11 { for x in 7..13 {
        let c = if y == 7 { BED_RED_LIGHT } else if y == 10 { BED_RED_DARK } else if (x + y) % 4 == 0 { BED_RED_LIGHT } else { BED_RED };
        set_tile_pixel(atlas, tile, x, y, c);
    }}
    for x in 8..12 { set_tile_pixel(atlas, tile, x, 11, BED_RED); }
}

/// Side face (tile 125): blanket on top, white mattress, wooden frame with corner legs.
fn draw_bed_side(atlas: &mut [u8], tile: u8) {
    for y in 0..16 { for x in 0..16 {
        let n = (hash2(x as u32, y as u32, 1250) % 3) as i32 - 1;
        let c = match y {
            0 => BED_RED_LIGHT,
            1..=4 => if (x + y) % 4 == 0 { BED_RED_LIGHT } else { BED_RED },
            5 => BED_RED_DARK,
            6..=8 => if y == 8 { BED_WHITE_SHADE } else { BED_WHITE },
            9 => BED_WOOD_LIGHT,
            10 => BED_WOOD,
            11..=14 => {
                if x <= 2 || x >= 13 { if x == 0 || x == 15 { BED_WOOD_DARK } else { BED_WOOD } }
                else { [58, 36, 20, 255] }
            }
            _ => BED_WOOD_DARK,
        };
        set_tile_pixel(atlas, tile, x, y, shade([c[0], c[1], c[2]], n * 2, 255));
    }}
}

/// Top face (tile 126): wooden frame, white pillow at the head, red blanket with a folded edge.
fn draw_bed_top(atlas: &mut [u8], tile: u8) {
    for y in 0..16 { for x in 0..16 {
        let n = (hash2(x as u32, y as u32, 1260) % 3) as i32 - 1;
        let frame = x == 0 || x == 15 || y == 0 || y == 15;
        let c = if frame { if y == 0 { BED_WOOD_LIGHT } else { BED_WOOD_DARK } }
            else if y <= 5 {
                // pillow
                let edge = y == 5 || x == 1 || x == 14;
                if (3..=12).contains(&x) && y >= 1 { if edge { BED_WHITE_SHADE } else { BED_WHITE } } else { BED_WOOD }
            }
            else if y == 6 || y == 7 { if y == 6 { BED_WHITE } else { BED_RED_LIGHT } } // folded sheet over the blanket
            else if y == 14 { BED_RED_DARK }
            else if (x + y) % 5 == 0 { BED_RED_LIGHT }
            else if x == 1 || x == 14 { BED_RED_DARK }
            else { BED_RED };
        set_tile_pixel(atlas, tile, x, y, shade([c[0], c[1], c[2]], n * 2, 255));
    }}
}

fn draw_bed_tiles(atlas: &mut [u8]) {
    draw_bed_tile(atlas, 124);
    draw_bed_side(atlas, 125);
    draw_bed_top(atlas, 126);
}

/// Refreshes only armor icon tiles, preserving the rest of an existing atlas.
fn repair_armor_tiles(atlas: &mut [u8]) {
    for material in 0..3 {
        for part in 0..4 {
            draw_armor_icon(atlas, 112 + (material * 4 + part) as u8, material, part);
        }
    }
}

fn repair_bed_tile(atlas: &mut [u8]) { draw_bed_tiles(atlas); }


// ============================================================
// FARMING / FURNACE / SPYGLASS TILES (ids 223..=247)
// ============================================================

/// First and last atlas tile used by the farming/furnace/tool art below.
pub const EXTRA_TILE_FIRST: u8 = 223;
pub const EXTRA_TILE_LAST: u8 = 248;

fn px(atlas: &mut [u8], tile: u8, x: usize, y: usize, rgb: [u8; 3]) {
    set_tile_pixel(atlas, tile, x, y, [rgb[0], rgb[1], rgb[2], 255]);
}

fn tile_is_empty(atlas: &[u8], tile: u8) -> bool {
    let ox = (tile as usize % TILES_PER_ROW) * TILE_SIZE;
    let oy = (tile as usize / TILES_PER_ROW) * TILE_SIZE;
    for y in 0..TILE_SIZE {
        let row = ((oy + y) * ATLAS_SIZE + ox) * 4;
        for x in 0..TILE_SIZE {
            if atlas[row + x * 4 + 3] != 0 {
                return false;
            }
        }
    }
    true
}

fn copy_tile(atlas: &mut [u8], src: u8, dst: u8) {
    let sx = (src as usize % TILES_PER_ROW) * TILE_SIZE;
    let sy = (src as usize / TILES_PER_ROW) * TILE_SIZE;
    let dx = (dst as usize % TILES_PER_ROW) * TILE_SIZE;
    let dy = (dst as usize / TILES_PER_ROW) * TILE_SIZE;
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let a = ((sy + y) * ATLAS_SIZE + sx + x) * 4;
            let b = ((dy + y) * ATLAS_SIZE + dx + x) * 4;
            let px4: [u8; 4] = [atlas[a], atlas[a + 1], atlas[a + 2], atlas[a + 3]];
            atlas[b..b + 4].copy_from_slice(&px4);
        }
    }
}

fn draw_lit_furnace_front(atlas: &mut [u8], tile: u8) {
    copy_tile(atlas, 74, tile);
    // Fire mouth: dark rim on top, hot orange body, bright yellow-white at the bottom.
    for y in 9..14usize {
        for x in 4..12usize {
            let flick = hash2(x as u32, y as u32, 7) % 3;
            let col = match y {
                9 => [92, 34, 16],
                10 => if flick == 0 { [255, 190, 60] } else { [214, 74, 20] },
                11 => if flick == 0 { [255, 210, 90] } else { [240, 120, 28] },
                12 => if flick == 2 { [255, 238, 150] } else { [255, 176, 48] },
                _ => [255, 226, 120],
            };
            px(atlas, tile, x, y, col);
        }
    }
    // Warm glow bleeding onto the stone around the opening.
    for x in 3..13usize {
        px(atlas, tile, x, 14, [176, 112, 70]);
    }
}

fn draw_farmland_top(atlas: &mut [u8], tile: u8) {
    for y in 0..16usize {
        for x in 0..16usize {
            let n = (hash2(x as u32, y as u32, 311) % 9) as i32 - 4;
            let furrow = y % 4 == 0;
            let base: [u8; 3] = if furrow { [62, 40, 26] } else { [104, 68, 42] };
            px(atlas, tile, x, y, [
                (base[0] as i32 + n).clamp(0, 255) as u8,
                (base[1] as i32 + n).clamp(0, 255) as u8,
                (base[2] as i32 + n).clamp(0, 255) as u8,
            ]);
        }
    }
}

/// Wheat stalks standing on the bottom edge. Stage 0 = sprouts, 3 = golden ripe ears.
fn draw_wheat_stage(atlas: &mut [u8], tile: u8, stage: usize) {
    let heights = [3usize, 6, 9, 12][stage];
    let stalk: [u8; 3] = match stage {
        0 => [96, 176, 58],
        1 => [88, 168, 52],
        2 => [150, 178, 62],
        _ => [200, 170, 70],
    };
    for (i, &x) in [1usize, 4, 7, 10, 13].iter().enumerate() {
        let h = heights - (i % 2) * if stage >= 2 { 1 } else { 0 };
        for dy in 0..h {
            let y = 15 - dy;
            px(atlas, tile, x, y, if dy % 3 == 1 { shade_rgb(stalk, -22) } else { stalk });
        }
        // Little leaf pixels.
        if stage >= 1 && h > 3 {
            px(atlas, tile, x.saturating_sub(1), 15 - h / 2, shade_rgb(stalk, 10));
            px(atlas, tile, (x + 1).min(15), 14 - h / 3, shade_rgb(stalk, 10));
        }
        // Ripe ears.
        if stage == 3 {
            let top = 15 - h;
            for (k, col) in [[236, 200, 84], [222, 180, 64], [206, 160, 52]].iter().enumerate() {
                px(atlas, tile, x, top.saturating_sub(k), *col);
            }
            px(atlas, tile, x.saturating_sub(1), top, [226, 188, 72]);
            px(atlas, tile, (x + 1).min(15), top, [226, 188, 72]);
        }
    }
}

fn shade_rgb(c: [u8; 3], d: i32) -> [u8; 3] {
    [
        (c[0] as i32 + d).clamp(0, 255) as u8,
        (c[1] as i32 + d).clamp(0, 255) as u8,
        (c[2] as i32 + d).clamp(0, 255) as u8,
    ]
}

/// Leafy root crops. `root` is the colour of the vegetable peeking out at ripe stage.
fn draw_root_stage(atlas: &mut [u8], tile: u8, stage: usize, leaf: [u8; 3], root: [u8; 3], flower: Option<[u8; 3]>) {
    let h = [3usize, 5, 8, 10][stage];
    for &cx in &[2usize, 6, 10, 13] {
        let top = 15 - h + (cx % 3);
        for y in top..16 {
            px(atlas, tile, cx, y, if y == top { shade_rgb(leaf, 18) } else { leaf });
        }
        // Fern-like side leaves.
        let mut y = top + 1;
        while y < 14 {
            px(atlas, tile, cx.saturating_sub(1), y, shade_rgb(leaf, -10));
            px(atlas, tile, (cx + 1).min(15), y + 1, shade_rgb(leaf, 6));
            y += 2;
        }
    }
    if stage == 3 {
        for &cx in &[3usize, 8, 11] {
            px(atlas, tile, cx, 15, root);
            px(atlas, tile, cx + 1, 15, shade_rgb(root, -24));
            px(atlas, tile, cx, 14, shade_rgb(root, 14));
        }
        if let Some(f) = flower {
            for &cx in &[2usize, 10] {
                px(atlas, tile, cx, 15 - h, f);
                px(atlas, tile, cx + 1, 15 - h, f);
            }
        }
    }
}

fn draw_seeds_item(atlas: &mut [u8], tile: u8) {
    let seeds = [(5, 10), (6, 9), (8, 11), (9, 10), (7, 12), (10, 12), (4, 12), (6, 11), (8, 9), (11, 11)];
    for (i, &(x, y)) in seeds.iter().enumerate() {
        let c = if i % 3 == 0 { [170, 205, 82] } else { [118, 158, 52] };
        px(atlas, tile, x, y, c);
        px(atlas, tile, x + 1, y, shade_rgb(c, -34));
    }
}

fn draw_wheat_item(atlas: &mut [u8], tile: u8) {
    // A tied sheaf: three golden stalks fanning out slightly, ears on top, red band.
    for (i, &(bx, lean)) in [(5usize, -1i32), (8, 0), (11, 1)].iter().enumerate() {
        for step in 0..10usize {
            let y = 14 - step;
            let x = (bx as i32 + lean * (step as i32 / 4)) as usize;
            px(atlas, tile, x, y, if step % 3 == 0 { [170, 140, 58] } else { [150, 124, 50] });
        }
        let ex = (bx as i32 + lean * 2) as usize;
        let ey = 4 + (i % 2);
        for k in 0..4usize {
            let c = if k % 2 == 0 { [238, 202, 88] } else { [214, 170, 60] };
            px(atlas, tile, ex, ey + k, c);
            if k % 2 == 1 {
                px(atlas, tile, ex.saturating_sub(1), ey + k, [226, 184, 70]);
            } else {
                px(atlas, tile, (ex + 1).min(15), ey + k, [226, 184, 70]);
            }
        }
        px(atlas, tile, ex, ey.saturating_sub(1), [246, 214, 104]);
    }
    for x in 4..13usize {
        px(atlas, tile, x, 11, [176, 56, 42]);
    }
}

fn draw_bread_item(atlas: &mut [u8], tile: u8) {
    for y in 5..13usize {
        for x in 2..14usize {
            let dx = (x as i32 - 8).abs() as f32 / 6.0;
            let dy = (y as i32 - 9).abs() as f32 / 4.0;
            if dx * dx + dy * dy <= 1.0 {
                let top = y < 8;
                let edge = dx * dx + dy * dy > 0.7;
                let col = if edge { [138, 84, 34] } else if top { [214, 150, 70] } else { [186, 124, 54] };
                px(atlas, tile, x, y, col);
            }
        }
    }
    for k in 0..3usize {
        px(atlas, tile, 5 + k * 2, 7, [150, 92, 38]);
        px(atlas, tile, 6 + k * 2, 8, [150, 92, 38]);
    }
}

fn draw_carrot_item(atlas: &mut [u8], tile: u8) {
    for i in 0..10usize {
        let x = 3 + i;
        let y = 12 - i;
        let w = if i < 7 { 2 } else { 1 };
        for k in 0..w {
            px(atlas, tile, x + k, y, if k == 0 { [244, 142, 36] } else { [214, 108, 22] });
            px(atlas, tile, x + k, y + 1, [226, 120, 28]);
        }
    }
    px(atlas, tile, 4, 11, [180, 80, 16]);
    px(atlas, tile, 8, 7, [180, 80, 16]);
    for &(x, y) in &[(11usize, 3usize), (12, 2), (12, 4), (13, 3), (10, 2), (13, 5)] {
        px(atlas, tile, x, y, [78, 170, 56]);
    }
}

fn draw_potato_item(atlas: &mut [u8], tile: u8, baked: bool) {
    for y in 4..13usize {
        for x in 3..14usize {
            let dx = (x as f32 - 8.5) / 5.5;
            let dy = (y as f32 - 8.5) / 4.2;
            if dx * dx + dy * dy <= 1.0 {
                let edge = dx * dx + dy * dy > 0.72;
                let col = if baked {
                    if edge { [112, 70, 32] } else { [158, 104, 50] }
                } else if edge { [150, 108, 62] } else { [200, 156, 96] };
                px(atlas, tile, x, y, col);
            }
        }
    }
    for &(x, y) in &[(6usize, 7usize), (10, 9), (8, 11), (11, 6)] {
        px(atlas, tile, x, y, if baked { [86, 52, 24] } else { [126, 88, 48] });
    }
    if baked {
        for x in 6..11usize {
            px(atlas, tile, x, 6, [252, 226, 124]);
        }
        px(atlas, tile, 8, 5, [255, 244, 170]);
    }
}

fn draw_hoe_tile(atlas: &mut [u8], tile: u8, head: [u8; 3], edge: [u8; 3]) {
    // Diagonal handle from bottom-left to the head at the top-right.
    for i in 0..11usize {
        let (x, y) = (2 + i, 14 - i);
        px(atlas, tile, x, y, [122, 82, 42]);
        if i % 2 == 0 {
            px(atlas, tile, x + 1, y, [96, 62, 30]);
        }
    }
    // Head: flat bar with the blade dropping down on the far end.
    for x in 8..14usize {
        px(atlas, tile, x, 2, head);
        px(atlas, tile, x, 3, shade_rgb(head, -16));
    }
    for y in 4..7usize {
        px(atlas, tile, 13, y, edge);
        px(atlas, tile, 12, y, shade_rgb(head, -30));
    }
    px(atlas, tile, 14, 2, edge);
    px(atlas, tile, 14, 3, edge);
}

fn draw_spyglass_tile(atlas: &mut [u8], tile: u8) {
    for i in 0..12usize {
        let (x, y) = (2 + i, 13 - i);
        let band = i % 4 == 0;
        let (c1, c2): ([u8; 3], [u8; 3]) = if i >= 10 {
            ([150, 214, 236], [96, 166, 200])
        } else if band {
            ([110, 64, 28], [88, 50, 22])
        } else {
            ([200, 128, 58], [162, 96, 40])
        };
        px(atlas, tile, x, y, c1);
        px(atlas, tile, x + 1, y, c2);
        px(atlas, tile, x, y + 1, c2);
    }
    // Eyepiece cap.
    px(atlas, tile, 1, 14, [70, 40, 18]);
    px(atlas, tile, 2, 14, [70, 40, 18]);
    px(atlas, tile, 1, 13, [70, 40, 18]);
}

/// Paints any missing farming/furnace/spyglass tile into `atlas` (never overwrites existing
/// art). Returns true if anything was drawn so the caller can persist the upgraded PNG.
pub fn paint_missing_extra_tiles(atlas: &mut [u8]) -> bool {
    let mut changed = false;
    for tile in EXTRA_TILE_FIRST..=EXTRA_TILE_LAST {
        if !tile_is_empty(atlas, tile) {
            continue;
        }
        match tile {
            223 => draw_lit_furnace_front(atlas, tile),
            224 => draw_farmland_top(atlas, tile),
            225..=228 => draw_wheat_stage(atlas, tile, (tile - 225) as usize),
            229..=232 => draw_root_stage(atlas, tile, (tile - 229) as usize, [68, 164, 52], [240, 132, 34], None),
            233..=236 => draw_root_stage(atlas, tile, (tile - 233) as usize, [86, 150, 62], [206, 160, 98], Some([244, 236, 246])),
            237 => draw_seeds_item(atlas, tile),
            238 => draw_wheat_item(atlas, tile),
            239 => draw_bread_item(atlas, tile),
            240 => draw_carrot_item(atlas, tile),
            241 => draw_potato_item(atlas, tile, false),
            242 => draw_potato_item(atlas, tile, true),
            243 => draw_hoe_tile(atlas, tile, [170, 126, 68], [120, 84, 40]),
            244 => draw_hoe_tile(atlas, tile, [140, 140, 146], [96, 96, 102]),
            245 => draw_hoe_tile(atlas, tile, [224, 226, 230], [160, 162, 170]),
            246 => draw_hoe_tile(atlas, tile, [96, 232, 240], [52, 168, 184]),
            247 => draw_spyglass_tile(atlas, tile),
            // Slab block texture: a FULL plank tile (the mesher uses its lower half on the sides).
            248 => draw_planks_tile(atlas, tile, [182, 142, 88], [122, 90, 50], false),
            _ => continue,
        }
        changed = true;
    }
    changed
}

fn repair_chest_tile(atlas: &mut [u8]) {
    let ox = (111usize % TILES_PER_ROW) * TILE_SIZE;
    let oy = (111usize / TILES_PER_ROW) * TILE_SIZE;
    for py in 0..TILE_SIZE {
        for px in 0..TILE_SIZE {
            let x = px / PIXEL_SCALE;
            let y = py / PIXEL_SCALE;
            let grain = ((x * 7 + y * 11 + x * y) % 9) as u8;
            let mut col = [112u8.saturating_add(grain), 66u8.saturating_add(grain / 2), 32u8.saturating_add(grain / 3), 255];
            if x >= 1 && x <= 14 && y >= 1 && y <= 14 {
                let edge = x == 1 || x == 14 || y == 1 || y == 14;
                let seam = y == 7 || y == 8;
                col = if edge { [55, 34, 20, 255] }
                    else if seam { [42, 28, 18, 255] }
                    else if (x + y) % 5 == 0 { [151, 91, 43, 255] }
                    else { [128, 76, 36, 255] };
            }
            if (7..10).contains(&x) && (6..11).contains(&y) {
                col = if x == 8 && y == 8 { [250, 218, 120, 255] } else { [224, 174, 72, 255] };
            }
            let idx = ((oy + py) * ATLAS_SIZE + ox + px) * 4;
            atlas[idx..idx + 4].copy_from_slice(&col);
        }
    }
}

fn ensure_atlas_png_base() -> Vec<u8> {
    let path = Path::new(ATLAS_PATH);
    if path.exists() {
        if let Ok((w, h, pixels)) = read_rgba_png(path) {
            if w == ATLAS_SIZE as u32 && h == ATLAS_SIZE as u32 {
                // Upgrade older atlas files when the new tribute chest / armor icons are missing.
                let tx = (123usize % TILES_PER_ROW) * TILE_SIZE + TILE_SIZE / 2;
                let ty = (123usize / TILES_PER_ROW) * TILE_SIZE + TILE_SIZE / 2;
                let idx = (ty * ATLAS_SIZE + tx) * 4;
                let chest_corner = ((6 * TILE_SIZE) * ATLAS_SIZE + 15 * TILE_SIZE) * 4;
                let bed_signature = (((7 * TILE_SIZE + 11 * PIXEL_SCALE) * ATLAS_SIZE
                    + 2 * PIXEL_SCALE) * 4) + 3;
                // Tile 126 (bed top) only exists in atlases made with the new bed art.
                let bed_top_signature = (((7 * TILE_SIZE + 8 * PIXEL_SCALE) * ATLAS_SIZE
                    + 14 * TILE_SIZE + 8 * PIXEL_SCALE) * 4) + 3;
                // New helmet silhouette reaches logical row 1; the old box icon began at row 3.
                let armor_signature = (((7 * TILE_SIZE + PIXEL_SCALE) * ATLAS_SIZE
                    + 8 * PIXEL_SCALE) * 4) + 3;
                if pixels.get(idx + 3).copied().unwrap_or(0) > 0
                    && pixels.get(chest_corner + 3).copied().unwrap_or(0) > 0
                    && pixels.get(armor_signature).copied().unwrap_or(0) > 0
                    && pixels.get(bed_signature).copied().unwrap_or(0) > 0
                    && pixels.get(bed_top_signature).copied().unwrap_or(0) > 0
                {
                    return pixels;
                }
                let mut repaired = pixels;
                repair_chest_tile(&mut repaired);
                repair_armor_tiles(&mut repaired);
                repair_bed_tile(&mut repaired);
                let _ = write_rgba_png(path, ATLAS_SIZE as u32, ATLAS_SIZE as u32, &repaired);
                return repaired;
            }

            // Preserve customized 16px/32px tile atlases when upgrading to 64px tiles.
            if (w == 256 && h == 256) || (w == 512 && h == 512) {
                let legacy_tile = if w == 256 { 16usize } else { 32usize };
                let legacy_idx = ((123usize / 16 * legacy_tile + legacy_tile / 2) * w as usize
                    + (123usize % 16 * legacy_tile + legacy_tile / 2)) * 4;
                if pixels.get(legacy_idx + 3).copied().unwrap_or(0) > 0 {
                    let mut upgraded = upscale_legacy_atlas(&pixels);
                    repair_chest_tile(&mut upgraded);
                    repair_armor_tiles(&mut upgraded);
                    repair_bed_tile(&mut upgraded);
                    let _ = write_rgba_png(path, ATLAS_SIZE as u32, ATLAS_SIZE as u32, &upgraded);
                    return upgraded;
                }
            }
        }
    }

    let mut pixels = vec![0u8; ATLAS_SIZE * ATLAS_SIZE * 4];
    generate_block_tiles(&mut pixels);
    add_fine_texture_detail(&mut pixels);
    generate_font_tiles(&mut pixels);
    let _ = write_rgba_png(path, ATLAS_SIZE as u32, ATLAS_SIZE as u32, &pixels);
    pixels
}

/// Ensures `assets/textures/atlas.png` exists and contains every tile the game needs.
/// Older atlases are upgraded in place: only blank tiles are painted, custom art is kept.
pub fn ensure_atlas_png() -> Vec<u8> {
    let mut pixels = ensure_atlas_png_base();
    if paint_missing_extra_tiles(&mut pixels) {
        let _ = write_rgba_png(Path::new(ATLAS_PATH), ATLAS_SIZE as u32, ATLAS_SIZE as u32, &pixels);
    }
    // One PNG per block/item: exported on first run, and any edited file replaces its tile
    // (in memory only; atlas.png itself is not rewritten).
    let dir = Path::new(crate::texpack::BLOCKS_DIR);
    if !dir.exists() {
        let _ = crate::texpack::export_all(&pixels, dir);
    }
    crate::texpack::apply_overrides(&mut pixels, dir);
    pixels
}

/// Loads `assets/textures/atlas.png` into a single 1024x1024 RGBA8 GPU texture (4 MB VRAM).
pub fn create_atlas_texture(ctx: &mut dyn RenderingBackend) -> TextureId {
    let pixels = ensure_atlas_png();

    ctx.new_texture_from_data_and_format(
        &pixels,
        TextureParams {
            format: TextureFormat::RGBA8,
            wrap: TextureWrap::Clamp,
            min_filter: FilterMode::Nearest,
            mag_filter: FilterMode::Nearest,
            mipmap_filter: MipmapFilterMode::None,
            width: ATLAS_SIZE as u32,
            height: ATLAS_SIZE as u32,
            allocate_mipmaps: false,
            sample_count: 1,
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_png_written_and_readable() {
        let pixels = ensure_atlas_png();
        assert_eq!(pixels.len(), ATLAS_SIZE * ATLAS_SIZE * 4);
        let (w, h, read_px) = read_rgba_png(Path::new(ATLAS_PATH)).expect("read atlas.png");
        assert_eq!((w, h), (1024, 1024));
        assert_eq!(read_px, pixels);
    }
}
