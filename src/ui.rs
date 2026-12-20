use crate::atlas::{ATLAS_SIZE, FONT_TILE_BASE, SOLID_WHITE_TILE, TILE_SIZE, TILES_PER_ROW};
use crate::block::UiVertex;
use crate::crafting::{RECIPES, has_ingredients, recipe_ingredients};
use crate::inventory::{HOTBAR_SLOTS, Inventory, SLOTS, Stack};

pub const MAX_UI_VERTS: usize = 16384;
pub const MAX_UI_INDICES: usize = 24576;
pub const RECIPE_PAGE_SIZE: usize = 8;

pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct PauseButton {
    pub id: PauseAction,
    pub rect: UiRect,
    pub label: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    Resume,
    RenderDistDown,
    RenderDistUp,
    CycleTimePreset,
    ToggleDayCycle,
    SaveWorld,
    MainMenu,
    Quit,
}

pub struct UiBatch {
    pub vertices: Vec<UiVertex>,
    pub indices: Vec<u16>,
}

impl UiBatch {
    pub fn new() -> Self {
        Self {
            vertices: Vec::with_capacity(4096),
            indices: Vec::with_capacity(6144),
        }
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    fn push_quad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        color: [u8; 4],
    ) {
        if self.vertices.len() + 4 > MAX_UI_VERTS || self.indices.len() + 6 > MAX_UI_INDICES {
            return;
        }
        let base = self.vertices.len() as u16;
        self.vertices.push(UiVertex { pos: [x, y], uv: [u0, v0], color });
        self.vertices.push(UiVertex { pos: [x + w, y], uv: [u1, v0], color });
        self.vertices.push(UiVertex { pos: [x + w, y + h], uv: [u1, v1], color });
        self.vertices.push(UiVertex { pos: [x, y + h], uv: [u0, v1], color });
        self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    #[inline]
    fn tile_uv_bounds(tile: u8) -> (f32, f32, f32, f32) {
        let tx = (tile as usize % TILES_PER_ROW) * TILE_SIZE;
        let ty = (tile as usize / TILES_PER_ROW) * TILE_SIZE;
        let inv = 1.0 / ATLAS_SIZE as f32;
        let pad = 0.05 * inv;
        (
            tx as f32 * inv + pad,
            ty as f32 * inv + pad,
            (tx + TILE_SIZE) as f32 * inv - pad,
            (ty + TILE_SIZE) as f32 * inv - pad,
        )
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
        let tx = (SOLID_WHITE_TILE as usize % TILES_PER_ROW) * TILE_SIZE + TILE_SIZE / 2;
        let ty = (SOLID_WHITE_TILE as usize / TILES_PER_ROW) * TILE_SIZE + TILE_SIZE / 2;
        let u = tx as f32 / ATLAS_SIZE as f32;
        let v = ty as f32 / ATLAS_SIZE as f32;
        self.push_quad(x, y, w, h, u, v, u, v, color);
    }

    pub fn rect_outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, color: [u8; 4]) {
        self.rect(x, y, w, t, color);
        self.rect(x, y + h - t, w, t, color);
        self.rect(x, y + t, t, (h - 2.0 * t).max(0.0), color);
        self.rect(x + w - t, y + t, t, (h - 2.0 * t).max(0.0), color);
    }

    pub fn tile(&mut self, x: f32, y: f32, w: f32, h: f32, tile: u8, tint: [u8; 4]) {
        let (u0, v0, u1, v1) = Self::tile_uv_bounds(tile);
        self.push_quad(x, y, w, h, u0, v0, u1, v1, tint);
    }

    pub fn text(&mut self, mut x: f32, y: f32, scale: f32, text: &str, color: [u8; 4]) {
        let inv = 1.0 / ATLAS_SIZE as f32;
        let gw = 5.0 * scale;
        let gh = 7.0 * scale;
        let step = 6.0 * scale;

        for ch in text.chars() {
            let code = ch as u32;
            if (32..=126).contains(&code) && code != 32 {
                let tile = FONT_TILE_BASE + (code as u8 - 32);
                // Font glyph pixels are expanded by the same 2x scale as
                // the rest of the atlas, while their on-screen size stays 5x7.
                let pixel_scale = TILE_SIZE / 16;
                let tx = (tile as usize % TILES_PER_ROW) * TILE_SIZE + pixel_scale;
                let ty = (tile as usize / TILES_PER_ROW) * TILE_SIZE + pixel_scale;
                let u0 = tx as f32 * inv;
                let v0 = ty as f32 * inv;
                let u1 = (tx + 5 * pixel_scale) as f32 * inv;
                let v1 = (ty + 7 * pixel_scale) as f32 * inv;
                self.push_quad(x, y, gw, gh, u0, v0, u1, v1, color);
            }
            x += step;
        }
    }

    pub fn text_shadow(&mut self, x: f32, y: f32, scale: f32, text: &str, color: [u8; 4]) {
        let shadow = [18, 18, 22, ((color[3] as u16 * 200) / 255) as u8];
        self.text(x + scale * 0.8, y + scale * 0.8, scale, text, shadow);
        self.text(x, y, scale, text, color);
    }
}

pub fn text_pixel_width(text: &str, scale: f32) -> f32 {
    if text.is_empty() {
        0.0
    } else {
        (text.chars().count() as f32 * 6.0 - 1.0) * scale
    }
}

pub fn draw_crosshair(ui: &mut UiBatch, sw: f32, sh: f32) {
    let cx = (sw * 0.5).round();
    let cy = (sh * 0.5).round();
    ui.rect(cx - 9.0, cy - 1.0, 18.0, 2.0, [245, 245, 245, 220]);
    ui.rect(cx - 1.0, cy - 9.0, 2.0, 18.0, [245, 245, 245, 220]);
}

fn draw_count(ui: &mut UiBatch, x: f32, y: f32, size: f32, count: u16) {
    if count > 1 {
        let s = count.to_string();
        let w = text_pixel_width(&s, 1.5);
        ui.text_shadow(
            x + size - w - 3.0,
            y + size - 12.0,
            1.5,
            &s,
            [245, 245, 245, 255],
        );
    }
}

pub fn draw_hotbar(
    ui: &mut UiBatch,
    sw: f32,
    sh: f32,
    inv: &Inventory,
    selected: usize,
) {
    let slot_size = 44.0;
    let gap = 4.0;
    let total_w = 9.0 * slot_size + 8.0 * gap;
    let start_x = ((sw - total_w) * 0.5).round();
    let y = sh - slot_size - 16.0;

    ui.rect(start_x - 4.0, y - 4.0, total_w + 8.0, slot_size + 8.0, [16, 18, 22, 195]);

    for i in 0..HOTBAR_SLOTS {
        let sx = start_x + i as f32 * (slot_size + gap);
        ui.rect(sx, y, slot_size, slot_size, [42, 46, 54, 215]);
        if let Some((block, count)) = inv.slots[i] {
            ui.tile(
                sx + 7.0,
                y + 7.0,
                slot_size - 14.0,
                slot_size - 14.0,
                block.icon_tile(),
                [255, 255, 255, 255],
            );
            draw_count(ui, sx, y, slot_size, count);
        }
        ui.text_shadow(sx + 3.0, y + 3.0, 1.4, &format!("{}", i + 1), [210, 215, 225, 190]);
        if i == selected {
            ui.rect_outline(sx - 2.0, y - 2.0, slot_size + 4.0, slot_size + 4.0, 2.5, [255, 255, 255, 255]);
        }
    }

    if let Some(block) = inv.block_in(selected) {
        let name = block.name();
        let nw = text_pixel_width(name, 2.0);
        ui.text_shadow(((sw - nw) * 0.5).round(), y - 24.0, 2.0, name, [245, 245, 245, 245]);
    }
}

pub fn draw_hearts(ui: &mut UiBatch, sw: f32, sh: f32, health: f32) {
    const HEART: [&str; 6] = [
        "0110110",
        "1111111",
        "1111111",
        "0111110",
        "0011100",
        "0001000",
    ];
    let cell = 2.0;
    let slot_size = 44.0;
    let total_w = 9.0 * slot_size + 8.0 * 4.0;
    let start_x = ((sw - total_w) * 0.5).round();
    let y = sh - slot_size - 16.0 - 44.0;

    for i in 0..10 {
        let hp = health - (i as f32) * 2.0;
        let x0 = start_x + i as f32 * 17.0;
        for (ry, row) in HEART.iter().enumerate() {
            for (rx, ch) in row.bytes().enumerate() {
                if ch != b'1' {
                    continue;
                }
                let filled = hp >= 2.0 || (hp >= 1.0 && rx <= 3);
                let col = if filled { [222, 38, 48, 255] } else { [66, 20, 26, 220] };
                ui.rect(x0 + rx as f32 * cell, y + ry as f32 * cell, cell, cell, col);
            }
        }
    }
}

// ============================================================
// MINECRAFT STYLE INTEGRATED INVENTORY + 2x2 / 3x3 GRID + RECIPE BOOK
// ============================================================


pub fn draw_hunger(ui: &mut UiBatch, sw: f32, sh: f32, hunger: f32) {
    const FOOD: [&str; 6] = [
        "0011100",
        "0111110",
        "1111111",
        "0111110",
        "0011100",
        "0001000",
    ];
    let cell = 2.0;
    let slot_size = 44.0;
    let total_w = 9.0 * slot_size + 8.0 * 4.0;
    let start_x = ((sw - total_w) * 0.5).round();
    let y = sh - slot_size - 16.0 - 44.0;
    for i in 0..10 {
        let points = hunger - (i as f32) * 2.0;
        let x0 = start_x + total_w - 17.0 * (i as f32 + 1.0);
        for (ry, row) in FOOD.iter().enumerate() {
            for (rx, ch) in row.bytes().enumerate() {
                if ch != b'1' { continue; }
                let filled = points >= 2.0 || (points >= 1.0 && rx <= 3);
                let col = if filled { [192, 112, 48, 255] } else { [62, 42, 28, 220] };
                ui.rect(x0 + rx as f32 * cell, y + ry as f32 * cell, cell, cell, col);
            }
        }
    }
}

pub struct CraftInvLayout {
    pub main_panel: UiRect,
    pub book_panel: Option<UiRect>,
    pub grid_side: usize,
    pub grid_slots: Vec<UiRect>,
    pub output_slot: UiRect,
    pub inv_slots: Vec<UiRect>,
    pub armor_slots: Vec<UiRect>,
    pub book_toggle_btn: UiRect,
    pub clear_grid_btn: UiRect,
    pub trash_slot: UiRect,
    pub filter_btn: Option<UiRect>,
    pub prev_page_btn: Option<UiRect>,
    pub next_page_btn: Option<UiRect>,
    pub recipe_rows: Vec<(usize, UiRect)>,
}

pub fn filtered_recipe_indices(inv: &Inventory, at_table: bool, craftable_only: bool) -> Vec<usize> {
    RECIPES
        .iter()
        .enumerate()
        .filter(|(_, r)| (!r.needs_table || at_table) && (!craftable_only || has_ingredients(inv, r)))
        .map(|(i, _)| i)
        .collect()
}

pub fn craft_inv_layout(
    sw: f32,
    sh: f32,
    at_table: bool,
    show_book: bool,
    filtered_indices: &[usize],
    recipe_page: usize,
) -> CraftInvLayout {
    let grid_side = if at_table { 3 } else { 2 };
    let cell = 44.0;
    let gap = 5.0;

    let inv_w = 9.0 * cell + 8.0 * gap;
    let main_w = inv_w + 36.0;
    let top_h = 166.0;
    let inv_h = 3.0 * (cell + gap) + 12.0 + cell;
    let main_h = 38.0 + top_h + 14.0 + inv_h + 32.0;

    let book_w = if show_book { 310.0 } else { 0.0 };
    let book_gap = if show_book { 12.0 } else { 0.0 };
    let total_w = main_w + book_gap + book_w;

    let start_x = ((sw - total_w) * 0.5).round().max(8.0);
    let py = ((sh - main_h) * 0.5).round().max(8.0);
    let main_x = if show_book { start_x + book_w + book_gap } else { start_x };

    let grid_x = main_x + 58.0;
    let grid_y = py + 44.0 + if grid_side == 2 { 16.0 } else { 8.0 };

    let mut grid_slots = Vec::with_capacity(grid_side * grid_side);
    for r in 0..grid_side {
        for c in 0..grid_side {
            grid_slots.push(UiRect {
                x: grid_x + c as f32 * (cell + gap),
                y: grid_y + r as f32 * (cell + gap),
                w: cell,
                h: cell,
            });
        }
    }

    let grid_right = grid_x + grid_side as f32 * cell + (grid_side - 1) as f32 * gap;
    let grid_mid_y = grid_y + (grid_side as f32 * cell + (grid_side - 1) as f32 * gap) * 0.5;
    let output_slot = UiRect {
        x: grid_right + 56.0,
        y: (grid_mid_y - cell * 0.5).round(),
        w: cell,
        h: cell,
    };

    let book_toggle_btn = UiRect {
        x: main_x + main_w - 134.0,
        y: py + 44.0,
        w: 116.0,
        h: 28.0,
    };
    let clear_grid_btn = UiRect {
        x: main_x + main_w - 134.0,
        y: py + 78.0,
        w: 116.0,
        h: 26.0,
    };
    let trash_slot = UiRect {
        x: main_x + main_w - 134.0,
        y: py + 110.0,
        w: 116.0,
        h: 34.0,
    };

    let inv_y0 = py + 38.0 + top_h + 10.0;
    let mut inv_slots = Vec::with_capacity(SLOTS);
    for slot in 0..SLOTS {
        let (c, y) = if slot < HOTBAR_SLOTS {
            (slot, inv_y0 + 3.0 * (cell + gap) + 12.0)
        } else {
            let idx = slot - HOTBAR_SLOTS;
            (idx % 9, inv_y0 + (idx / 9) as f32 * (cell + gap))
        };
        inv_slots.push(UiRect {
            x: main_x + 18.0 + c as f32 * (cell + gap),
            y,
            w: cell,
            h: cell,
        });
    }

    let armor_slots = (0..4).map(|i| UiRect {
        x: main_x + 12.0,
        y: py + 48.0 + i as f32 * 38.0,
        w: 32.0,
        h: 32.0,
    }).collect();

    let mut book_panel = None;
    let mut filter_btn = None;
    let mut prev_page_btn = None;
    let mut next_page_btn = None;
    let mut recipe_rows = Vec::new();

    if show_book {
        let bx = start_x;
        let by = py;
        let bh = main_h;
        book_panel = Some(UiRect { x: bx, y: by, w: book_w, h: bh });
        filter_btn = Some(UiRect { x: bx + 12.0, y: by + 38.0, w: book_w - 24.0, h: 26.0 });

        let total_pages = filtered_indices.len().max(1).div_ceil(RECIPE_PAGE_SIZE);
        let page = recipe_page.min(total_pages - 1);
        let start = page * RECIPE_PAGE_SIZE;
        let end = (start + RECIPE_PAGE_SIZE).min(filtered_indices.len());

        let row_h = 36.0;
        let row_gap = 4.0;
        let rows_y = by + 72.0;
        for (pos, &rec_idx) in filtered_indices[start..end].iter().enumerate() {
            recipe_rows.push((
                rec_idx,
                UiRect {
                    x: bx + 12.0,
                    y: rows_y + pos as f32 * (row_h + row_gap),
                    w: book_w - 24.0,
                    h: row_h,
                },
            ));
        }

        let nav_y = by + bh - 36.0;
        prev_page_btn = Some(UiRect { x: bx + 12.0, y: nav_y, w: 72.0, h: 24.0 });
        next_page_btn = Some(UiRect { x: bx + book_w - 84.0, y: nav_y, w: 72.0, h: 24.0 });
    }

    CraftInvLayout {
        main_panel: UiRect { x: main_x, y: py, w: main_w, h: main_h },
        book_panel,
        grid_side,
        grid_slots,
        output_slot,
        inv_slots,
        armor_slots,
        book_toggle_btn,
        clear_grid_btn,
        trash_slot,
        filter_btn,
        prev_page_btn,
        next_page_btn,
        recipe_rows,
    }
}

pub fn chest_storage_layout(sw: f32, sh: f32) -> (UiRect, Vec<UiRect>, Vec<UiRect>) {
    let slot = 42.0;
    let gap = 6.0;
    let panel_w = 9.0 * slot + 8.0 * gap + 40.0;
    let panel_h = 500.0;
    let px = (sw - panel_w) * 0.5;
    let py = (sh - panel_h) * 0.5;
    let chest_slots = (0..27).map(|i| UiRect {
        x: px + 20.0 + (i % 9) as f32 * (slot + gap),
        y: py + 68.0 + (i / 9) as f32 * (slot + gap),
        w: slot, h: slot,
    }).collect();
    let player_slots = (0..36).map(|i| UiRect {
        x: px + 20.0 + (i % 9) as f32 * (slot + gap),
        y: py + 282.0 + (i / 9) as f32 * (slot + gap),
        w: slot, h: slot,
    }).collect();
    (UiRect { x: px, y: py, w: panel_w, h: panel_h }, chest_slots, player_slots)
}

pub fn draw_chest_storage(
    ui: &mut UiBatch, sw: f32, sh: f32, mx: f32, my: f32,
    chest: &Inventory, player: &Inventory, cursor: &Option<Stack>,
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 155]);
    let (panel, chest_slots, player_slots) = chest_storage_layout(sw, sh);
    ui.rect(panel.x, panel.y, panel.w, panel.h, [26, 29, 36, 248]);
    ui.rect_outline(panel.x, panel.y, panel.w, panel.h, 2.0, [150, 126, 88, 245]);
    ui.text_shadow(panel.x + 18.0, panel.y + 16.0, 2.0, "CHEST", [250, 224, 170, 255]);
    for (i, rect) in chest_slots.iter().enumerate() {
        draw_item_slot(ui, rect, chest.slots[i], rect.contains(mx, my), false);
    }
    ui.text_shadow(panel.x + 18.0, panel.y + 252.0, 1.6, "INVENTORY", [230, 235, 245, 255]);
    for (i, rect) in player_slots.iter().enumerate() {
        draw_item_slot(ui, rect, player.slots[i], rect.contains(mx, my), false);
    }
    if cursor.is_none() {
        let hov = chest_slots.iter().position(|r| r.contains(mx, my)).and_then(|i| chest.slots[i])
            .or_else(|| player_slots.iter().position(|r| r.contains(mx, my)).and_then(|i| player.slots[i]));
        if let Some((b, _)) = hov {
            draw_tooltip(ui, sw, sh, mx, my, b.name());
        }
    }
    if let Some((b, n)) = cursor {
        let rect = UiRect { x: mx - 18.0, y: my - 18.0, w: 36.0, h: 36.0 };
        draw_item_slot(ui, &rect, Some((*b, *n)), false, true);
    }
}

pub fn draw_item_slot(ui: &mut UiBatch, rect: &UiRect, stack: Option<Stack>, hovered: bool, selected: bool) {
    let bg = if hovered { [80, 94, 118, 245] } else { [46, 52, 62, 235] };
    ui.rect(rect.x, rect.y, rect.w, rect.h, bg);

    if hovered {
        ui.rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, [255, 225, 120, 255]);
    } else if selected {
        ui.rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, [255, 255, 255, 255]);
    } else {
        ui.rect_outline(rect.x, rect.y, rect.w, rect.h, 1.5, [95, 105, 122, 210]);
    }

    if let Some((block, count)) = stack {
        ui.tile(
            rect.x + 6.0,
            rect.y + 6.0,
            rect.w - 12.0,
            rect.h - 12.0,
            block.icon_tile(),
            [255, 255, 255, 255],
        );
        draw_count(ui, rect.x, rect.y, rect.w, count);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_crafting_inventory(
    ui: &mut UiBatch,
    sw: f32,
    sh: f32,
    mx: f32,
    my: f32,
    inv: &Inventory,
    armor: &[Option<crate::block::BlockId>; 4],
    grid: &[Option<Stack>; 9],
    output: Option<Stack>,
    cursor: &Option<Stack>,
    selected_slot: usize,
    at_table: bool,
    show_book: bool,
    craftable_only: bool,
    recipe_page: usize,
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 125]);

    let filtered = filtered_recipe_indices(inv, at_table, craftable_only);
    let layout = craft_inv_layout(sw, sh, at_table, show_book, &filtered, recipe_page);

    // Main panel
    let p = &layout.main_panel;
    ui.rect(p.x, p.y, p.w, p.h, [26, 29, 36, 245]);
    ui.rect_outline(p.x, p.y, p.w, p.h, 2.0, [135, 148, 172, 235]);

    let title = if at_table {
        "CRAFTING TABLE (3x3 Grid)"
    } else {
        "INVENTORY & CRAFTING (2x2 Grid)"
    };
    ui.text_shadow(p.x + 18.0, p.y + 13.0, 1.9, title, [245, 248, 255, 255]);

    let mut hovered_name: Option<String> = None;

    for (i, rect) in layout.grid_slots.iter().enumerate() {
        let hov = rect.contains(mx, my);
        let stack = grid[i];
        draw_item_slot(ui, rect, stack, hov, false);
        if hov {
            if let Some((b, _)) = stack {
                hovered_name = Some(b.name().to_string());
            }
        }
    }

    // Arrow + Output slot
    let arrow_x = layout.output_slot.x - 42.0;
    let arrow_y = layout.output_slot.y + 15.0;
    ui.text_shadow(arrow_x, arrow_y, 2.0, "==>", [220, 226, 238, 255]);

    let out_hov = layout.output_slot.contains(mx, my);
    draw_item_slot(ui, &layout.output_slot, output, out_hov, false);
    if out_hov {
        if let Some((b, n)) = output {
            hovered_name = Some(format!("{} x{} (Click: 1 | Shift/RMB: Max)", b.name(), n));
        }
    }

    // Book & Clear buttons
    for (btn, label) in [
        (&layout.book_toggle_btn, if show_book { "Hide Recipes" } else { "Recipe Book" }),
        (&layout.clear_grid_btn, "Clear Grid"),
    ] {
        let hov = btn.contains(mx, my);
        ui.rect(btn.x, btn.y, btn.w, btn.h, if hov { [72, 92, 120, 245] } else { [48, 56, 68, 235] });
        ui.rect_outline(btn.x, btn.y, btn.w, btn.h, 1.5, [120, 134, 156, 220]);
        let lw = text_pixel_width(label, 1.4);
        ui.text_shadow(btn.x + (btn.w - lw) * 0.5, btn.y + 8.0, 1.4, label, [240, 244, 250, 255]);
    }

    // Trash slot: items on the cursor can be permanently discarded here.
    let trash_hovered = layout.trash_slot.contains(mx, my);
    ui.rect(
        layout.trash_slot.x,
        layout.trash_slot.y,
        layout.trash_slot.w,
        layout.trash_slot.h,
        if trash_hovered { [112, 58, 58, 245] } else { [66, 42, 46, 235] },
    );
    ui.rect_outline(
        layout.trash_slot.x,
        layout.trash_slot.y,
        layout.trash_slot.w,
        layout.trash_slot.h,
        1.5,
        [170, 112, 112, 230],
    );
    ui.text_shadow(
        layout.trash_slot.x + 15.0,
        layout.trash_slot.y + 12.0,
        1.4,
        "TRASH ITEM",
        [255, 225, 225, 255],
    );
    if trash_hovered {
        hovered_name = Some("Trash slot: click to permanently discard the cursor stack".into());
    }

    // Equipped armor column.
    ui.text_shadow(p.x + 8.0, p.y + 30.0, 1.15, "ARMOR", [215, 224, 238, 255]);
    for (i, rect) in layout.armor_slots.iter().enumerate() {
        let stack = armor[i].map(|b| (b, 1));
        let hov = rect.contains(mx, my);
        draw_item_slot(ui, rect, stack, hov, false);
        if hov {
            hovered_name = Some(match armor[i] {
                Some(b) => format!("{} (equipped)", b.name()),
                None => ["Helmet slot", "Chestplate slot", "Leggings slot", "Boots slot"][i].to_string(),
            });
        }
    }

    // Inventory slots
    for (i, rect) in layout.inv_slots.iter().enumerate() {
        let hov = rect.contains(mx, my);
        let stack = inv.slots[i];
        draw_item_slot(ui, rect, stack, hov, i == selected_slot);
        if i < HOTBAR_SLOTS {
            ui.text_shadow(rect.x + 3.0, rect.y + 3.0, 1.2, &format!("{}", i + 1), [210, 215, 225, 165]);
        }
        if hov {
            if let Some((b, _)) = stack {
                hovered_name = Some(b.name().to_string());
            }
        }
    }

    // Recipe Book Panel
    if let Some(bp) = &layout.book_panel {
        ui.rect(bp.x, bp.y, bp.w, bp.h, [22, 25, 32, 245]);
        ui.rect_outline(bp.x, bp.y, bp.w, bp.h, 2.0, [135, 148, 172, 235]);
        ui.text_shadow(bp.x + 12.0, bp.y + 13.0, 1.7, &format!("RECIPE BOOK ({})", RECIPES.len()), [245, 248, 255, 255]);

        if let Some(fb) = &layout.filter_btn {
            let hov = fb.contains(mx, my);
            ui.rect(fb.x, fb.y, fb.w, fb.h, if hov { [70, 88, 114, 240] } else { [46, 54, 66, 230] });
            ui.rect_outline(fb.x, fb.y, fb.w, fb.h, 1.5, [110, 124, 146, 210]);
            let flabel = if craftable_only { "Filter: Craftable Only" } else { "Filter: All Recipes" };
            let fw = text_pixel_width(flabel, 1.4);
            ui.text_shadow(fb.x + (fb.w - fw) * 0.5, fb.y + 8.0, 1.4, flabel, [235, 240, 248, 255]);
        }

        for &(rec_idx, ref rect) in &layout.recipe_rows {
            let rec = &RECIPES[rec_idx];
            let ok = has_ingredients(inv, rec);
            let hov = rect.contains(mx, my);
            let bg = if ok {
                if hov { [64, 116, 76, 245] } else { [44, 82, 54, 230] }
            } else if hov {
                [66, 72, 86, 235]
            } else {
                [42, 46, 56, 220]
            };
            ui.rect(rect.x, rect.y, rect.w, rect.h, bg);
            if hov {
                ui.rect_outline(rect.x, rect.y, rect.w, rect.h, 1.5, [255, 225, 120, 255]);
                let ings = recipe_ingredients(rec)
                    .into_iter()
                    .map(|(b, n)| format!("{}x{}", b.name(), n))
                    .collect::<Vec<_>>()
                    .join(" + ");
                hovered_name = Some(format!("{} x{} <- {}", rec.output.0.name(), rec.output.1, ings));
            }

            ui.tile(rect.x + 5.0, rect.y + 4.0, 28.0, 28.0, rec.output.0.icon_tile(), [255, 255, 255, 255]);
            let out_txt = format!("{} x{}", rec.output.0.name(), rec.output.1);
            ui.text_shadow(rect.x + 38.0, rect.y + 6.0, 1.3, &out_txt, [245, 245, 248, 255]);

            let ings = recipe_ingredients(rec);
            let mut ix = rect.x + 38.0;
            for (b, need) in ings.iter().take(4) {
                ui.tile(ix, rect.y + 19.0, 14.0, 14.0, b.icon_tile(), [255, 255, 255, 255]);
                let have = inv.count(*b);
                let col = if have >= *need as u32 { [155, 242, 165, 255] } else { [242, 120, 110, 255] };
                let cnt = format!("{need}");
                ui.text_shadow(ix + 16.0, rect.y + 21.0, 1.15, &cnt, col);
                ix += 22.0 + text_pixel_width(&cnt, 1.15);
            }
        }

        let total_pages = filtered.len().max(1).div_ceil(RECIPE_PAGE_SIZE);
        let cur_page = recipe_page.min(total_pages - 1) + 1;
        let page_txt = format!("{cur_page}/{total_pages}");
        let pw = text_pixel_width(&page_txt, 1.5);
        ui.text_shadow(bp.x + (bp.w - pw) * 0.5, bp.y + bp.h - 29.0, 1.5, &page_txt, [230, 235, 245, 255]);

        for (btn_opt, label) in [(&layout.prev_page_btn, "< Prev"), (&layout.next_page_btn, "Next >")] {
            if let Some(btn) = btn_opt {
                let hov = btn.contains(mx, my);
                ui.rect(btn.x, btn.y, btn.w, btn.h, if hov { [72, 92, 120, 245] } else { [46, 54, 66, 235] });
                ui.rect_outline(btn.x, btn.y, btn.w, btn.h, 1.5, [110, 124, 146, 210]);
                let lw = text_pixel_width(label, 1.35);
                ui.text_shadow(btn.x + (btn.w - lw) * 0.5, btn.y + 7.0, 1.35, label, [240, 244, 250, 255]);
            }
        }
    }

    let footer = hovered_name.unwrap_or_else(|| {
        "LMB: Place/Take | RMB: Split/One | Shift+Click: Quick Move | Q: Discard | E/C/Esc Close".into()
    });
    let fw = text_pixel_width(&footer, 1.35);
    ui.text_shadow(p.x + (p.w - fw) * 0.5, p.y + p.h - 21.0, 1.35, &footer, [225, 230, 242, 250]);

    if let Some((block, count)) = cursor {
        ui.tile(mx - 18.0, my - 18.0, 36.0, 36.0, block.icon_tile(), [255, 255, 255, 255]);
        draw_count(ui, mx - 22.0, my - 22.0, 44.0, *count);
    }
}

pub fn pause_menu_buttons(
    sw: f32,
    sh: f32,
    render_dist: i32,
    day_cycle_enabled: bool,
    time_label: &str,
) -> (UiRect, Vec<PauseButton>) {
    let panel_w = 360.0;
    let panel_h = 382.0;
    let px = ((sw - panel_w) * 0.5).round();
    let py = ((sh - panel_h) * 0.5).round();
    let bw = panel_w - 48.0;
    let bh = 36.0;
    let bx = px + 24.0;

    let half_w = (bw - 10.0) * 0.5;
    let buttons = vec![
        PauseButton {
            id: PauseAction::Resume,
            rect: UiRect { x: bx, y: py + 58.0, w: bw, h: bh },
            label: "Resume Game".to_string(),
        },
        PauseButton {
            id: PauseAction::RenderDistDown,
            rect: UiRect { x: bx, y: py + 104.0, w: half_w, h: bh },
            label: format!("View Dist - ({render_dist})"),
        },
        PauseButton {
            id: PauseAction::RenderDistUp,
            rect: UiRect { x: bx + half_w + 10.0, y: py + 104.0, w: half_w, h: bh },
            label: format!("View Dist + ({render_dist})"),
        },
        PauseButton {
            id: PauseAction::CycleTimePreset,
            rect: UiRect { x: bx, y: py + 150.0, w: bw, h: bh },
            label: format!("Time Preset: {time_label}"),
        },
        PauseButton {
            id: PauseAction::ToggleDayCycle,
            rect: UiRect { x: bx, y: py + 196.0, w: bw, h: bh },
            label: format!("Day/Night Cycle: {}", if day_cycle_enabled { "ON" } else { "PAUSED" }),
        },
        PauseButton {
            id: PauseAction::SaveWorld,
            rect: UiRect { x: bx, y: py + 242.0, w: bw, h: bh },
            label: "Save World (F5)".to_string(),
        },
        PauseButton {
            id: PauseAction::MainMenu,
            rect: UiRect { x: bx, y: py + 288.0, w: bw, h: bh },
            label: "Save & Main Menu".to_string(),
        },
        PauseButton {
            id: PauseAction::Quit,
            rect: UiRect { x: bx, y: py + 334.0, w: bw, h: bh },
            label: "Save & Quit".to_string(),
        },
    ];

    (UiRect { x: px, y: py, w: panel_w, h: panel_h }, buttons)
}

pub fn draw_pause_menu(
    ui: &mut UiBatch,
    sw: f32,
    sh: f32,
    mouse_x: f32,
    mouse_y: f32,
    render_dist: i32,
    day_cycle_enabled: bool,
    time_label: &str,
    mode_label: &str,
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 125]);
    let (panel, buttons) = pause_menu_buttons(sw, sh, render_dist, day_cycle_enabled, time_label);
    ui.rect(panel.x, panel.y, panel.w, panel.h, [22, 26, 33, 242]);
    ui.rect_outline(panel.x, panel.y, panel.w, panel.h, 2.0, [130, 145, 170, 235]);

    let title = "RUSTCRAFT - PAUSED";
    let tw = text_pixel_width(title, 2.3);
    ui.text_shadow(panel.x + (panel.w - tw) * 0.5, panel.y + 12.0, 2.3, title, [245, 248, 255, 255]);
    let mw = text_pixel_width(mode_label, 1.4);
    ui.text_shadow(panel.x + (panel.w - mw) * 0.5, panel.y + 36.0, 1.4, mode_label, [150, 190, 230, 255]);

    for btn in &buttons {
        let hovered = btn.rect.contains(mouse_x, mouse_y);
        let fill = if hovered { [72, 92, 120, 245] } else { [46, 54, 66, 235] };
        ui.rect(btn.rect.x, btn.rect.y, btn.rect.w, btn.rect.h, fill);
        ui.rect_outline(
            btn.rect.x,
            btn.rect.y,
            btn.rect.w,
            btn.rect.h,
            1.5,
            if hovered { [230, 235, 245, 255] } else { [90, 102, 120, 210] },
        );
        let lw = text_pixel_width(&btn.label, 1.8);
        ui.text_shadow(btn.rect.x + (btn.rect.w - lw) * 0.5, btn.rect.y + 11.0, 1.8, &btn.label, [245, 245, 248, 255]);
    }
}

// ============================================================
// FURNACE SCREEN, TOOLTIPS AND COMPASS
// ============================================================

use crate::furnace::{self, FurnaceState};

pub struct FurnaceLayout {
    pub panel: UiRect,
    pub input: UiRect,
    pub fuel: UiRect,
    pub output: UiRect,
    pub player_slots: Vec<UiRect>,
}

pub fn furnace_layout(sw: f32, sh: f32) -> FurnaceLayout {
    let slot = 42.0;
    let gap = 6.0;
    let panel_w = 9.0 * slot + 8.0 * gap + 40.0;
    let panel_h = 474.0;
    let px = (sw - panel_w) * 0.5;
    let py = (sh - panel_h) * 0.5;
    let player_slots = (0..36)
        .map(|i| UiRect {
            x: px + 20.0 + (i % 9) as f32 * (slot + gap),
            y: py + 262.0 + (i / 9) as f32 * (slot + gap),
            w: slot,
            h: slot,
        })
        .collect();
    FurnaceLayout {
        panel: UiRect { x: px, y: py, w: panel_w, h: panel_h },
        input: UiRect { x: px + 70.0, y: py + 62.0, w: 48.0, h: 48.0 },
        fuel: UiRect { x: px + 70.0, y: py + 168.0, w: 48.0, h: 48.0 },
        output: UiRect { x: px + panel_w - 70.0 - 60.0, y: py + 108.0, w: 60.0, h: 60.0 },
        player_slots,
    }
}

/// Small floating label next to the mouse, kept on screen.
pub fn draw_tooltip(ui: &mut UiBatch, sw: f32, sh: f32, mx: f32, my: f32, text: &str) {
    let scale = 1.6;
    let tw = text_pixel_width(text, scale);
    let w = tw + 16.0;
    let h = 24.0;
    let x = (mx + 16.0).min(sw - w - 4.0).max(4.0);
    let y = (my - 4.0).min(sh - h - 4.0).max(4.0);
    ui.rect(x, y, w, h, [18, 12, 30, 235]);
    ui.rect_outline(x, y, w, h, 1.5, [120, 90, 200, 235]);
    ui.text_shadow(x + 8.0, y + 6.0, scale, text, [255, 255, 255, 255]);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_furnace(
    ui: &mut UiBatch, sw: f32, sh: f32, mx: f32, my: f32,
    st: &FurnaceState, player: &Inventory, cursor: &Option<Stack>, time: f32,
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 155]);
    let l = furnace_layout(sw, sh);
    let p = &l.panel;
    ui.rect(p.x, p.y, p.w, p.h, [26, 29, 36, 248]);
    ui.rect(p.x, p.y, p.w, 40.0, [44, 36, 34, 255]);
    ui.rect_outline(p.x, p.y, p.w, p.h, 2.0, [190, 120, 70, 245]);
    ui.text_shadow(p.x + 18.0, p.y + 12.0, 2.0, "FURNACE", [255, 214, 150, 255]);
    let status = if st.is_lit() { "BURNING" } else { "IDLE" };
    let sc = if st.is_lit() { [255, 170, 70, 255] } else { [150, 150, 160, 255] };
    ui.text_shadow(p.x + p.w - 18.0 - text_pixel_width(status, 1.6), p.y + 15.0, 1.6, status, sc);

    ui.text_shadow(l.input.x, l.input.y - 18.0, 1.3, "ORE / FOOD", [200, 205, 215, 255]);
    ui.text_shadow(l.fuel.x, l.fuel.y + l.fuel.h + 4.0, 1.3, "FUEL", [200, 205, 215, 255]);
    ui.text_shadow(l.output.x, l.output.y - 18.0, 1.3, "RESULT", [200, 205, 215, 255]);
    draw_item_slot(ui, &l.input, st.input, l.input.contains(mx, my), false);
    draw_item_slot(ui, &l.fuel, st.fuel, l.fuel.contains(mx, my), false);
    draw_item_slot(ui, &l.output, st.output, l.output.contains(mx, my), false);

    // Flame gauge between input and fuel: drains from the top as the fuel item burns.
    let fx = l.input.x + 16.0;
    let fy = l.input.y + l.input.h + 8.0;
    let (fw, fh) = (16.0, 40.0);
    ui.rect(fx - 2.0, fy - 2.0, fw + 4.0, fh + 4.0, [14, 14, 18, 255]);
    ui.rect(fx, fy, fw, fh, [58, 38, 30, 255]);
    if st.is_lit() {
        let flicker = 0.92 + 0.08 * (time * 14.0).sin();
        let lit_h = fh * st.flame() * flicker;
        ui.rect(fx, fy + fh - lit_h, fw, lit_h, [236, 112, 26, 255]);
        ui.rect(fx + 3.0, fy + fh - lit_h * 0.6, fw - 6.0, lit_h * 0.6, [255, 206, 84, 255]);
    }

    // Progress arrow.
    let ax = l.input.x + l.input.w + 30.0;
    let ay = l.input.y + 66.0;
    let aw = l.output.x - ax - 26.0;
    ui.rect(ax - 2.0, ay - 2.0, aw + 4.0, 22.0, [14, 14, 18, 255]);
    ui.rect(ax, ay, aw, 18.0, [48, 52, 62, 255]);
    ui.rect(ax, ay, aw * st.progress(), 18.0, [255, 190, 70, 255]);
    ui.text_shadow(ax + aw * 0.5 - 8.0, ay + 3.0, 1.6, ">>>", [255, 255, 255, 200]);

    // Context hint line.
    let hint = match st.input {
        Some((b, _)) => match furnace::smelt_result(b) {
            Some((r, _)) => format!("{} -> {}", b.name(), r.name()),
            None => "Cannot smelt that".to_string(),
        },
        None => "Smelts ore, sand, clay, raw food, logs".to_string(),
    };
    ui.text_shadow(p.x + 18.0, p.y + 232.0, 1.4, &hint, [190, 205, 230, 255]);
    let fuel_hint = match st.fuel.and_then(|(b, _)| furnace::items_per_fuel(b).map(|n| (b, n))) {
        Some((b, n)) => format!("{} smelts {:.1} items", b.name(), n),
        None => "Fuel: coal, charcoal, logs, planks".to_string(),
    };
    let fw2 = text_pixel_width(&fuel_hint, 1.4);
    ui.text_shadow(p.x + p.w - 18.0 - fw2, p.y + 232.0, 1.4, &fuel_hint, [230, 190, 140, 255]);

    for (i, rect) in l.player_slots.iter().enumerate() {
        draw_item_slot(ui, rect, player.slots[i], rect.contains(mx, my), false);
    }

    // Tooltip for whatever is under the mouse.
    let hovered = if l.input.contains(mx, my) { st.input }
        else if l.fuel.contains(mx, my) { st.fuel }
        else if l.output.contains(mx, my) { st.output }
        else { l.player_slots.iter().position(|r| r.contains(mx, my)).and_then(|i| player.slots[i]) };
    if cursor.is_none() {
        if let Some((b, _)) = hovered {
            draw_tooltip(ui, sw, sh, mx, my, b.name());
        }
    }
    if let Some((b, n)) = cursor {
        let rect = UiRect { x: mx - 18.0, y: my - 18.0, w: 36.0, h: 36.0 };
        draw_item_slot(ui, &rect, Some((*b, *n)), false, true);
    }
}

/// Top-centre compass strip with N/E/S/W marks and an optional watch-tower marker.
/// `yaw` follows the game's convention (looking along -Z, "north", is yaw = PI).
pub fn draw_compass(ui: &mut UiBatch, sw: f32, yaw: f32, tower: Option<(f32, f32)>) {
    use std::f32::consts::PI;
    let (w, h) = (260.0, 24.0);
    let x = (sw - w) * 0.5;
    let y = 8.0;
    ui.rect(x, y, w, h, [12, 14, 22, 150]);
    ui.rect_outline(x, y, w, h, 1.0, [120, 130, 160, 190]);
    let half = PI * 0.5; // visible window: +-90 degrees
    let wrap = |a: f32| (a + PI).rem_euclid(2.0 * PI) - PI;
    let marks = [("N", PI), ("E", PI * 0.5), ("S", 0.0), ("W", -PI * 0.5)];
    for (label, ang) in marks {
        let rel = wrap(ang - yaw);
        if rel.abs() < half {
            let mx = x + w * 0.5 - rel / half * (w * 0.5 - 8.0);
            let col = if label == "N" { [255, 110, 100, 255] } else { [225, 230, 240, 255] };
            ui.text_shadow(mx - 4.0, y + 6.0, 1.6, label, col);
        }
    }
    ui.rect(x + w * 0.5 - 1.0, y + h - 5.0, 2.0, 5.0, [255, 225, 120, 255]);
    if let Some((dx, dz)) = tower {
        let rel = wrap(dx.atan2(dz) - yaw);
        let dist = (dx * dx + dz * dz).sqrt();
        let mx = x + w * 0.5 - rel.clamp(-half, half) / half * (w * 0.5 - 8.0);
        ui.rect(mx - 4.0, y + 3.0, 8.0, 14.0, [120, 200, 255, 255]);
        ui.rect_outline(mx - 4.0, y + 3.0, 8.0, 14.0, 1.0, [20, 30, 50, 255]);
        let label = format!("Watch tower {:.0}m", dist);
        let lw = text_pixel_width(&label, 1.3);
        ui.text_shadow(x + (w - lw) * 0.5, y + h + 3.0, 1.3, &label, [170, 220, 255, 255]);
    }
}

// ============================================================
// CREATIVE INVENTORY (item palette)
// ============================================================

pub const CREATIVE_COLS: usize = 9;
pub const CREATIVE_ROWS: usize = 5;
pub const CREATIVE_PER_PAGE: usize = CREATIVE_COLS * CREATIVE_ROWS;

pub struct CreativeLayout {
    pub panel: UiRect,
    pub grid: Vec<UiRect>,
    pub prev: UiRect,
    pub next: UiRect,
    pub hotbar: Vec<UiRect>,
}

pub fn creative_page_count(items: usize) -> usize {
    items.div_ceil(CREATIVE_PER_PAGE).max(1)
}

pub fn creative_layout(sw: f32, sh: f32) -> CreativeLayout {
    let slot = 42.0;
    let gap = 6.0;
    let panel_w = CREATIVE_COLS as f32 * slot + (CREATIVE_COLS - 1) as f32 * gap + 40.0;
    let panel_h = 462.0;
    let px = ((sw - panel_w) * 0.5).round();
    let py = ((sh - panel_h) * 0.5).max(4.0).round();
    let grid = (0..CREATIVE_PER_PAGE)
        .map(|i| UiRect {
            x: px + 20.0 + (i % CREATIVE_COLS) as f32 * (slot + gap),
            y: py + 56.0 + (i / CREATIVE_COLS) as f32 * (slot + gap),
            w: slot,
            h: slot,
        })
        .collect();
    let nav_y = py + 56.0 + CREATIVE_ROWS as f32 * (slot + gap) + 4.0;
    let prev = UiRect { x: px + 20.0, y: nav_y, w: 96.0, h: 30.0 };
    let next = UiRect { x: px + panel_w - 20.0 - 96.0, y: nav_y, w: 96.0, h: 30.0 };
    let hotbar = (0..HOTBAR_SLOTS)
        .map(|i| UiRect {
            x: px + 20.0 + i as f32 * (slot + gap),
            y: py + panel_h - 20.0 - slot,
            w: slot,
            h: slot,
        })
        .collect();
    CreativeLayout { panel: UiRect { x: px, y: py, w: panel_w, h: panel_h }, grid, prev, next, hotbar }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_creative(
    ui: &mut UiBatch,
    sw: f32,
    sh: f32,
    mx: f32,
    my: f32,
    items: &[crate::block::BlockId],
    page: usize,
    inv: &Inventory,
    selected: usize,
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 150]);
    let l = creative_layout(sw, sh);
    let pages = creative_page_count(items.len());
    let page = page.min(pages - 1);
    ui.rect(l.panel.x, l.panel.y, l.panel.w, l.panel.h, [26, 29, 36, 248]);
    ui.rect_outline(l.panel.x, l.panel.y, l.panel.w, l.panel.h, 2.0, [120, 170, 230, 245]);
    ui.text_shadow(l.panel.x + 18.0, l.panel.y + 16.0, 2.0, "CREATIVE INVENTORY", [170, 215, 255, 255]);

    let mut hovered: Option<crate::block::BlockId> = None;
    for (i, rect) in l.grid.iter().enumerate() {
        let item = items.get(page * CREATIVE_PER_PAGE + i).copied();
        let hov = rect.contains(mx, my);
        draw_item_slot(ui, rect, item.map(|b| (b, 1)), hov, false);
        if hov {
            hovered = item;
        }
    }

    for (rect, label, enabled) in [(&l.prev, "< PREV", page > 0), (&l.next, "NEXT >", page + 1 < pages)] {
        let hov = enabled && rect.contains(mx, my);
        let fill = if !enabled { [34, 38, 46, 235] } else if hov { [72, 92, 120, 245] } else { [46, 54, 66, 235] };
        ui.rect(rect.x, rect.y, rect.w, rect.h, fill);
        ui.rect_outline(rect.x, rect.y, rect.w, rect.h, 1.5, [90, 102, 120, 210]);
        let tw = text_pixel_width(label, 1.5);
        let col = if enabled { [245, 245, 248, 255] } else { [110, 116, 126, 255] };
        ui.text_shadow(rect.x + (rect.w - tw) * 0.5, rect.y + 9.0, 1.5, label, col);
    }
    let page_txt = format!("PAGE {}/{}", page + 1, pages);
    let pw = text_pixel_width(&page_txt, 1.5);
    ui.text_shadow(l.panel.x + (l.panel.w - pw) * 0.5, l.prev.y + 9.0, 1.5, &page_txt, [210, 220, 235, 255]);

    ui.text_shadow(
        l.panel.x + 18.0,
        l.hotbar[0].y - 20.0,
        1.4,
        "HOTBAR  (CLICK = SELECT, RIGHT-CLICK = CLEAR)",
        [190, 200, 215, 255],
    );
    for (i, rect) in l.hotbar.iter().enumerate() {
        draw_item_slot(ui, rect, inv.slots[i], rect.contains(mx, my), i == selected);
    }

    ui.text_shadow(
        l.panel.x + 18.0,
        l.panel.y + 34.0,
        1.2,
        "CLICK = STACK  RIGHT = 1  SHIFT = TO INVENTORY  WHEEL = PAGE",
        [140, 152, 170, 255],
    );

    if let Some(b) = hovered {
        draw_tooltip(ui, sw, sh, mx, my, b.name());
    } else if let Some(i) = l.hotbar.iter().position(|r| r.contains(mx, my)) {
        if let Some((b, _)) = inv.slots[i] {
            draw_tooltip(ui, sw, sh, mx, my, b.name());
        }
    }
}

#[cfg(test)]
mod creative_ui_tests {
    use super::*;

    fn overlaps(a: &UiRect, b: &UiRect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn creative_layout_fits_and_does_not_overlap() {
        for (sw, sh) in [(1280.0, 720.0), (1366.0, 768.0), (1024.0, 600.0), (800.0, 520.0)] {
            let l = creative_layout(sw, sh);
            assert!(l.panel.x >= 0.0 && l.panel.y >= 0.0 && l.panel.x + l.panel.w <= sw && l.panel.y + l.panel.h <= sh, "{sw}x{sh}");
            let last = l.grid.last().unwrap();
            assert!(last.y + last.h < l.prev.y, "grid runs into nav buttons");
            assert!(l.prev.y + l.prev.h < l.hotbar[0].y - 20.0, "nav runs into hotbar label");
            assert!(!overlaps(&l.prev, &l.next));
            assert_eq!(l.grid.len(), CREATIVE_PER_PAGE);
            assert_eq!(l.hotbar.len(), HOTBAR_SLOTS);
            for p in &l.grid { assert!(!overlaps(p, &l.prev) && !overlaps(p, &l.next)); }
        }
        assert_eq!(creative_page_count(0), 1);
        assert_eq!(creative_page_count(45), 1);
        assert_eq!(creative_page_count(46), 2);
    }

    #[test]
    fn pause_buttons_fit_in_panel() {
        let (panel, buttons) = pause_menu_buttons(1280.0, 720.0, 6, true, "Day");
        assert_eq!(buttons.len(), 8);
        for b in &buttons {
            assert!(b.rect.y + b.rect.h <= panel.y + panel.h, "button outside panel");
        }
        for w in buttons.windows(2) {
            assert!(!overlaps(&w[0].rect, &w[1].rect));
        }
    }
}
