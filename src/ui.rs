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
    let panel_h = 336.0;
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
            id: PauseAction::Quit,
            rect: UiRect { x: bx, y: py + 288.0, w: bw, h: bh },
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
) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 125]);
    let (panel, buttons) = pause_menu_buttons(sw, sh, render_dist, day_cycle_enabled, time_label);
    ui.rect(panel.x, panel.y, panel.w, panel.h, [22, 26, 33, 242]);
    ui.rect_outline(panel.x, panel.y, panel.w, panel.h, 2.0, [130, 145, 170, 235]);

    let title = "RUSTCRAFT - PAUSED";
    let tw = text_pixel_width(title, 2.3);
    ui.text_shadow(panel.x + (panel.w - tw) * 0.5, panel.y + 18.0, 2.3, title, [245, 248, 255, 255]);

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


pub fn chest_slot_layout(sw: f32, sh: f32) -> (UiRect, Vec<UiRect>, Vec<UiRect>) {
    let cell = 38.0;
    let gap = 4.0;
    let width = 9.0 * cell + 8.0 * gap;
    let height = 410.0;
    let x = ((sw - width - 36.0) * 0.5).max(8.0);
    let y = ((sh - height) * 0.5).max(8.0);
    let mut chest = Vec::with_capacity(27);
    for i in 0..27 {
        chest.push(UiRect { x: x + 18.0 + (i % 9) as f32 * (cell + gap),
            y: y + 52.0 + (i / 9) as f32 * (cell + gap), w: cell, h: cell });
    }
    let mut player = Vec::with_capacity(36);
    let py = y + 226.0;
    for i in 0..36 {
        let row = if i < 27 { i / 9 } else { 3 };
        let col = if i < 27 { i % 9 } else { i - 27 };
        player.push(UiRect { x: x + 18.0 + col as f32 * (cell + gap),
            y: py + row as f32 * (cell + gap), w: cell, h: cell });
    }
    (UiRect { x, y, w: width + 36.0, h: height }, chest, player)
}

pub fn draw_chest_inventory(ui: &mut UiBatch, sw: f32, sh: f32, mx: f32, my: f32,
    chest: &[Option<Stack>; 27], inv: &Inventory, cursor: &Option<Stack>) {
    ui.rect(0.0, 0.0, sw, sh, [0, 0, 0, 145]);
    let (panel, chest_rects, player_rects) = chest_slot_layout(sw, sh);
    ui.rect(panel.x, panel.y, panel.w, panel.h, [26, 29, 36, 248]);
    ui.rect_outline(panel.x, panel.y, panel.w, panel.h, 2.0, [145, 158, 180, 245]);
    ui.text_shadow(panel.x + 18.0, panel.y + 16.0, 2.0, "CHEST", [245, 248, 255, 255]);
    for (i, rect) in chest_rects.iter().enumerate() {
        draw_item_slot(ui, rect, chest[i], rect.contains(mx,my), false);
    }
    ui.text_shadow(panel.x + 18.0, panel.y + 190.0, 1.7, "INVENTORY", [225, 232, 244, 255]);
    for (i, rect) in player_rects.iter().enumerate() {
        draw_item_slot(ui, rect, inv.slots[i], rect.contains(mx,my), false);
        if i >= 27 { ui.text_shadow(rect.x+3.0, rect.y+2.0, 1.1, &format!("{}", i-27+1), [210,215,225,170]); }
    }
    if let Some((b,n)) = cursor {
        let x = mx - 18.0; let y = my - 18.0;
        ui.tile(x+5.0,y+5.0,28.0,28.0,b.icon_tile(),[255,255,255,255]);
        if *n > 1 { ui.text_shadow(x+22.0,y+27.0,1.4,&n.to_string(),[255,255,255,255]); }
    }
}
