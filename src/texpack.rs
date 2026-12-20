//! One PNG per block and item (`assets/textures/blocks/<name>.png`).
//!
//! The files are exported from the texture atlas the first time the game runs (or are shipped in
//! the assets folder). Editing or replacing a file changes that texture in the game; a missing file
//! simply keeps the atlas art. Files may be 64x64 (native) or 16x16 (scaled up 4x).
use crate::atlas::{ATLAS_SIZE, FONT_TILE_BASE, TILES_PER_ROW, TILE_SIZE};
use crate::block::{BlockId, Face};
use crate::png::{read_rgba_png, write_rgba_png};
use std::collections::HashSet;
use std::path::Path;

pub const BLOCKS_DIR: &str = "assets/textures/blocks";
const FONT_TILES: usize = 95;
/// Lists `file hash` for every exported file, so an untouched export is never mistaken for an edit.
const MANIFEST: &str = "_exported.txt";

fn fnv64(data: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn read_manifest(dir: &Path) -> std::collections::HashMap<String, u64> {
    let mut m = std::collections::HashMap::new();
    if let Ok(text) = std::fs::read_to_string(dir.join(MANIFEST)) {
        for line in text.lines() {
            if let Some((f, h)) = line.rsplit_once(' ') {
                if let Ok(h) = h.parse::<u64>() {
                    m.insert(f.to_string(), h);
                }
            }
        }
    }
    m
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub tile: u8,
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

fn is_font_tile(t: usize) -> bool {
    (FONT_TILE_BASE as usize..FONT_TILE_BASE as usize + FONT_TILES).contains(&t)
}

/// Every exported texture: file name and the atlas tile it maps to. Each tile appears once.
pub fn entries() -> Vec<Entry> {
    let blocks: Vec<BlockId> = (1..=255u8).map(BlockId::from_u8).filter(|b| *b != BlockId::Air).collect();
    let mut out: Vec<Entry> = Vec::new();
    let mut claimed: HashSet<u8> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut add = |out: &mut Vec<Entry>, claimed: &mut HashSet<u8>, names: &mut HashSet<String>, base: String, id: u8, tile: u8| {
        if !claimed.insert(tile) {
            return;
        }
        let mut file = format!("{base}.png");
        if !names.insert(file.clone()) {
            file = format!("{base}_{id}.png");
            names.insert(file.clone());
        }
        out.push(Entry { file, tile });
    };
    let faces = [Face::Top, Face::Bottom, Face::South, Face::North, Face::East, Face::West];
    // Pass 1: blocks and items with one texture (so e.g. Dirt owns the dirt tile, not Grass's bottom).
    for b in &blocks {
        let t: Vec<u8> = faces.iter().map(|f| b.tile_for_face(*f)).collect();
        if t.iter().all(|x| *x == t[0]) && b.icon_tile() == t[0] {
            add(&mut out, &mut claimed, &mut names, slug(b.name()), *b as u8, t[0]);
        }
    }
    // Pass 2: multi-face blocks claim whatever is left.
    for b in &blocks {
        let t: Vec<u8> = faces.iter().map(|f| b.tile_for_face(*f)).collect();
        let base = slug(b.name());
        let id = *b as u8;
        add(&mut out, &mut claimed, &mut names, format!("{base}_top"), id, t[0]);
        add(&mut out, &mut claimed, &mut names, format!("{base}_bottom"), id, t[1]);
        if t[2..].iter().all(|x| *x == t[2]) {
            add(&mut out, &mut claimed, &mut names, format!("{base}_side"), id, t[2]);
        } else {
            for (suffix, tile) in [("south", t[2]), ("north", t[3]), ("east", t[4]), ("west", t[5])] {
                add(&mut out, &mut claimed, &mut names, format!("{base}_{suffix}"), id, tile);
            }
        }
        add(&mut out, &mut claimed, &mut names, format!("{base}_icon"), id, b.icon_tile());
    }
    out.sort_by_key(|e| e.tile);
    out
}

fn tile_origin(tile: usize) -> (usize, usize) {
    ((tile % TILES_PER_ROW) * TILE_SIZE, (tile / TILES_PER_ROW) * TILE_SIZE)
}

fn tile_has_pixels(atlas: &[u8], tile: usize) -> bool {
    let (ox, oy) = tile_origin(tile);
    (0..TILE_SIZE).any(|y| (0..TILE_SIZE).any(|x| atlas[((oy + y) * ATLAS_SIZE + ox + x) * 4 + 3] > 0))
}

/// Writes every texture of the atlas as its own PNG, plus any unnamed non-empty tile as
/// `misc_tile_NNN.png`. Existing files are left alone, so edits are never overwritten.
pub fn export_all(atlas: &[u8], dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut list = entries();
    let named: HashSet<u8> = list.iter().map(|e| e.tile).collect();
    for t in 0..=255usize {
        if !named.contains(&(t as u8)) && !is_font_tile(t) && tile_has_pixels(atlas, t) {
            list.push(Entry { file: format!("misc_tile_{t:03}.png"), tile: t as u8 });
        }
    }
    let mut written = 0;
    let mut manifest = read_manifest(dir);
    for e in &list {
        let path = dir.join(&e.file);
        if path.exists() {
            continue;
        }
        let (ox, oy) = tile_origin(e.tile as usize);
        let mut buf = Vec::with_capacity(TILE_SIZE * TILE_SIZE * 4);
        for y in 0..TILE_SIZE {
            let row = ((oy + y) * ATLAS_SIZE + ox) * 4;
            buf.extend_from_slice(&atlas[row..row + TILE_SIZE * 4]);
        }
        write_rgba_png(&path, TILE_SIZE as u32, TILE_SIZE as u32, &buf)?;
        if let Ok(bytes) = std::fs::read(&path) {
            manifest.insert(e.file.clone(), fnv64(&bytes));
        }
        written += 1;
    }
    if written > 0 {
        let mut lines: Vec<String> = manifest.iter().map(|(f, h)| format!("{f} {h}")).collect();
        lines.sort();
        std::fs::write(dir.join(MANIFEST), lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    }
    Ok(written)
}

fn blit(atlas: &mut [u8], tile: usize, w: u32, h: u32, px: &[u8]) -> bool {
    let (ox, oy) = tile_origin(tile);
    let scale = match (w as usize, h as usize) {
        (64, 64) => 1,
        (16, 16) => 4,
        _ => return false,
    };
    let mut changed = false;
    for y in 0..TILE_SIZE {
        for x in 0..TILE_SIZE {
            let src = (((y / scale) * w as usize) + x / scale) * 4;
            let dst = ((oy + y) * ATLAS_SIZE + ox + x) * 4;
            if atlas[dst..dst + 4] != px[src..src + 4] {
                atlas[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                changed = true;
            }
        }
    }
    changed
}

/// Replaces atlas tiles with the PNG files in `dir` that were edited or added by the player
/// (files identical to what was exported are skipped). Returns how many tiles changed.
/// Unreadable or wrongly sized files are ignored.
pub fn apply_overrides(atlas: &mut [u8], dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    let mut list = entries();
    for t in 0..=255usize {
        if !is_font_tile(t) {
            list.push(Entry { file: format!("misc_tile_{t:03}.png"), tile: t as u8 });
        }
    }
    let manifest = read_manifest(dir);
    let mut applied = 0;
    for e in &list {
        let path = dir.join(&e.file);
        let Ok(bytes) = std::fs::read(&path) else { continue };
        // An exported file the player never touched must not hide newer atlas art.
        if manifest.get(&e.file) == Some(&fnv64(&bytes)) {
            continue;
        }
        if let Ok((w, h, px)) = crate::png::decode_rgba_png(&bytes) {
            if blit(atlas, e.tile as usize, w, h, &px) {
                applied += 1;
            }
        }
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient_atlas() -> Vec<u8> {
        let mut a = vec![0u8; ATLAS_SIZE * ATLAS_SIZE * 4];
        for t in 0..256usize {
            let (ox, oy) = tile_origin(t);
            for y in 0..TILE_SIZE {
                for x in 0..TILE_SIZE {
                    let i = ((oy + y) * ATLAS_SIZE + ox + x) * 4;
                    a[i..i + 4].copy_from_slice(&[t as u8, x as u8, y as u8, 255]);
                }
            }
        }
        a
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rc_texpack_{name}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn entries_are_unique_clean_and_cover_every_block() {
        let list = entries();
        assert!(list.len() > 150, "only {} textures", list.len());
        let files: HashSet<&String> = list.iter().map(|e| &e.file).collect();
        let tiles: HashSet<u8> = list.iter().map(|e| e.tile).collect();
        assert_eq!(files.len(), list.len(), "duplicate file names");
        assert_eq!(tiles.len(), list.len(), "a tile is exported twice");
        for e in &list {
            assert!(e.file.ends_with(".png") && !e.file.contains(' ') && !e.file.contains('/'), "{}", e.file);
            assert!(!is_font_tile(e.tile as usize), "font tile exported as a block: {}", e.file);
        }
        for b in (1..=255u8).map(BlockId::from_u8).filter(|b| *b != BlockId::Air) {
            for f in [Face::Top, Face::Bottom, Face::South, Face::North, Face::East, Face::West] {
                assert!(tiles.contains(&b.tile_for_face(f)), "{:?} {:?} has no png", b, f);
            }
            assert!(tiles.contains(&b.icon_tile()), "{:?} icon has no png", b);
        }
        assert!(files.contains(&"dirt.png".to_string()), "dirt tile should belong to Dirt");
        assert!(files.contains(&"grass_block_top.png".to_string()));
    }

    #[test]
    fn export_then_edit_then_apply_changes_only_that_tile() {
        let dir = temp("roundtrip");
        let atlas = gradient_atlas();
        let n = export_all(&atlas, &dir).unwrap();
        assert!(n > 150);
        // Untouched files reproduce the atlas exactly.
        let mut same = atlas.clone();
        assert_eq!(apply_overrides(&mut same, &dir), 0);
        assert_eq!(same, atlas);
        // A newer atlas (e.g. repainted tiles) is not hidden by stale, untouched exports.
        let mut newer = atlas.clone();
        newer[(tile_origin(3).1 * ATLAS_SIZE + tile_origin(3).0) * 4] ^= 0x55;
        let want = newer.clone();
        assert_eq!(apply_overrides(&mut newer, &dir), 0);
        assert_eq!(newer, want);
        // Repaint dirt.png solid red.
        let dirt = entries().into_iter().find(|e| e.file == "dirt.png").unwrap();
        let red: Vec<u8> = (0..TILE_SIZE * TILE_SIZE).flat_map(|_| [255u8, 0, 0, 255]).collect();
        write_rgba_png(&dir.join("dirt.png"), 64, 64, &red).unwrap();
        let mut edited = atlas.clone();
        assert_eq!(apply_overrides(&mut edited, &dir), 1);
        let (ox, oy) = tile_origin(dirt.tile as usize);
        assert_eq!(&edited[((oy + 5) * ATLAS_SIZE + ox + 7) * 4..][..4], &[255, 0, 0, 255]);
        let diff = edited.iter().zip(&atlas).filter(|(a, b)| a != b).count();
        assert!(diff > 0 && diff <= TILE_SIZE * TILE_SIZE * 4, "changed pixels outside the dirt tile");
        // Re-export never overwrites the edit.
        assert_eq!(export_all(&atlas, &dir).unwrap(), 0);
        assert_eq!(read_rgba_png(&dir.join("dirt.png")).unwrap().2, red);
    }

    #[test]
    fn sixteen_pixel_files_scale_up_and_bad_files_are_ignored() {
        let dir = temp("small");
        std::fs::create_dir_all(&dir).unwrap();
        let stone = entries().into_iter().find(|e| e.file == "stone.png").unwrap();
        let mut px = Vec::new();
        for y in 0..16u8 {
            for x in 0..16u8 {
                px.extend_from_slice(&[x * 16, y * 16, 9, 255]);
            }
        }
        write_rgba_png(&dir.join("stone.png"), 16, 16, &px).unwrap();
        write_rgba_png(&dir.join("dirt.png"), 10, 10, &vec![1u8; 400]).unwrap(); // wrong size
        std::fs::write(dir.join("sand.png"), b"not a png").unwrap();
        let mut atlas = gradient_atlas();
        let before = atlas.clone();
        assert_eq!(apply_overrides(&mut atlas, &dir), 1);
        let (ox, oy) = tile_origin(stone.tile as usize);
        // logical pixel (3,2) covers atlas pixels x 12..16, y 8..12 inside the tile
        assert_eq!(&atlas[((oy + 9) * ATLAS_SIZE + ox + 14) * 4..][..4], &[48, 32, 9, 255]);
        let dirt = entries().into_iter().find(|e| e.file == "dirt.png").unwrap();
        let (dx, dy) = tile_origin(dirt.tile as usize);
        assert_eq!(atlas[(dy * ATLAS_SIZE + dx) * 4..][..4], before[(dy * ATLAS_SIZE + dx) * 4..][..4]);
    }
}

#[cfg(test)]
mod export_tool {
    /// `EXPORT_OUT=<dir> cargo test export_tool -- --ignored` writes the PNGs for the atlas in `ATLAS_PATH`.
    #[test]
    #[ignore]
    fn export_to_dir() {
        let out = std::env::var("EXPORT_OUT").expect("EXPORT_OUT");
        let atlas = crate::atlas::ensure_atlas_png();
        let n = super::export_all(&atlas, std::path::Path::new(&out)).unwrap();
        eprintln!("EXPORTED {n}");
    }
}
