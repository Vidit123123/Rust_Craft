use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::block::BlockId;

pub const CHUNK_WIDTH: usize = 16;
pub const CHUNK_HEIGHT: usize = 128;
pub const CHUNK_VOXELS: usize = CHUNK_WIDTH * CHUNK_HEIGHT * CHUNK_WIDTH; // 32,768 bytes

const REGION_SIDE: i32 = 16; // 16x16 chunks per .rcr region file
const REGION_CHUNKS: usize = (REGION_SIDE * REGION_SIDE) as usize;
const HEADER_BYTES: usize = REGION_CHUNKS * 8; // (offset: u32, length: u32)
const MAGIC: &[u8; 4] = b"RCR1";

pub struct WorldStorage {
    save_dir: PathBuf,
}

impl WorldStorage {
    pub fn new(save_dir: impl AsRef<Path>) -> Self {
        Self {
            save_dir: save_dir.as_ref().to_path_buf(),
        }
    }

    fn region_path(&self, rx: i32, rz: i32) -> PathBuf {
        self.save_dir.join(format!("r.{rx}.{rz}.rcr"))
    }

    #[inline]
    fn slot_index(cx: i32, cz: i32) -> usize {
        let lx = cx.rem_euclid(REGION_SIDE) as usize;
        let lz = cz.rem_euclid(REGION_SIDE) as usize;
        lz * REGION_SIDE as usize + lx
    }

    /// Loads a modified chunk from its region file if present; returns None for unmodified chunks.
    pub fn load_chunk(&self, cx: i32, cz: i32) -> Option<Vec<BlockId>> {
        let rx = cx.div_euclid(REGION_SIDE);
        let rz = cz.div_euclid(REGION_SIDE);
        let path = self.region_path(rx, rz);
        let file = File::open(path).ok()?;
        let mut reader = BufReader::new(file);

        let slot = Self::slot_index(cx, cz);
        reader.seek(SeekFrom::Start((slot * 8) as u64)).ok()?;
        let mut entry = [0u8; 8];
        reader.read_exact(&mut entry).ok()?;
        let offset = u32::from_le_bytes(entry[0..4].try_into().ok()?);
        let length = u32::from_le_bytes(entry[4..8].try_into().ok()?);
        if offset == 0 || length < 4 {
            return None;
        }

        reader.seek(SeekFrom::Start(offset as u64)).ok()?;
        let mut compressed = vec![0u8; length as usize];
        reader.read_exact(&mut compressed).ok()?;
        rle_decode(&compressed)
    }

    /// Saves a batch of modified chunks grouped by region file to minimize HDD seeks.
    pub fn save_chunks<'a>(&self, chunks: impl Iterator<Item = (i32, i32, &'a [BlockId])>) {
        let mut by_region: std::collections::HashMap<(i32, i32), Vec<(i32, i32, Vec<u8>)>> =
            std::collections::HashMap::new();

        for (cx, cz, blocks) in chunks {
            let rx = cx.div_euclid(REGION_SIDE);
            let rz = cz.div_euclid(REGION_SIDE);
            let encoded = rle_encode(blocks);
            by_region.entry((rx, rz)).or_default().push((cx, cz, encoded));
        }

        if by_region.is_empty() {
            return;
        }

        if fs::create_dir_all(&self.save_dir).is_err() {
            return;
        }

        for ((rx, rz), items) in by_region {
            let _ = self.write_region(rx, rz, items);
        }
    }

    fn write_region(&self, rx: i32, rz: i32, items: Vec<(i32, i32, Vec<u8>)>) -> std::io::Result<()> {
        let path = self.region_path(rx, rz);
        let mut slots = vec![(0u32, 0u32); REGION_CHUNKS];
        let mut existing_payloads: Vec<Option<Vec<u8>>> = vec![None; REGION_CHUNKS];

        if path.exists() {
            if let Ok(file) = File::open(&path) {
                let mut reader = BufReader::new(file);
                let mut hdr = vec![0u8; HEADER_BYTES];
                if reader.read_exact(&mut hdr).is_ok() {
                    for i in 0..REGION_CHUNKS {
                        let off = u32::from_le_bytes(hdr[i * 8..i * 8 + 4].try_into().unwrap());
                        let len = u32::from_le_bytes(hdr[i * 8 + 4..i * 8 + 8].try_into().unwrap());
                        if off >= HEADER_BYTES as u32 && len > 0 {
                            let mut buf = vec![0u8; len as usize];
                            if reader.seek(SeekFrom::Start(off as u64)).is_ok()
                                && reader.read_exact(&mut buf).is_ok()
                            {
                                existing_payloads[i] = Some(buf);
                            }
                        }
                    }
                }
            }
        }

        for (cx, cz, payload) in items {
            let slot = Self::slot_index(cx, cz);
            existing_payloads[slot] = Some(payload);
        }

        // Write compacted region file cleanly via temp file then rename (crash-safe on HDD).
        let tmp_path = self.save_dir.join(format!("r.{rx}.{rz}.rcr.tmp"));
        {
            let file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            writer.write_all(&vec![0u8; HEADER_BYTES])?;

            let mut cursor = HEADER_BYTES as u32;
            for (i, payload_opt) in existing_payloads.iter().enumerate() {
                if let Some(payload) = payload_opt {
                    slots[i] = (cursor, payload.len() as u32);
                    writer.write_all(payload)?;
                    cursor = cursor.saturating_add(payload.len() as u32);
                }
            }

            writer.flush()?;
            let mut file = writer.into_inner().map_err(|e| e.into_error())?;
            file.seek(SeekFrom::Start(0))?;
            let mut hdr = Vec::with_capacity(HEADER_BYTES);
            for (off, len) in slots {
                hdr.extend_from_slice(&off.to_le_bytes());
                hdr.extend_from_slice(&len.to_le_bytes());
            }
            file.write_all(&hdr)?;
            file.sync_data()?;
        }
        fs::rename(tmp_path, path)?;
        Ok(())
    }
}

/// Fast RLE encoder: [MAGIC(4)] + repeated (count: u16 LE, block_id: u8).
fn rle_encode(blocks: &[BlockId]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2048);
    out.extend_from_slice(MAGIC);
    let mut i = 0;
    while i < blocks.len() {
        let b = blocks[i];
        let mut run = 1u16;
        while i + (run as usize) < blocks.len() && blocks[i + (run as usize)] == b && run < u16::MAX {
            run += 1;
        }
        out.extend_from_slice(&run.to_le_bytes());
        out.push(b as u8);
        i += run as usize;
    }
    out
}

fn rle_decode(data: &[u8]) -> Option<Vec<BlockId>> {
    if data.len() < 4 || &data[0..4] != MAGIC {
        return None;
    }
    let mut out = Vec::with_capacity(CHUNK_VOXELS);
    let mut i = 4;
    while i + 3 <= data.len() {
        let run = u16::from_le_bytes([data[i], data[i + 1]]) as usize;
        let id = BlockId::from_u8(data[i + 2]);
        for _ in 0..run {
            out.push(id);
        }
        i += 3;
    }
    if out.len() == CHUNK_VOXELS {
        Some(out)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_roundtrip_preserves_chunk() {
        let mut blocks = vec![BlockId::Air; CHUNK_VOXELS];
        for i in 0..5000 {
            blocks[i] = BlockId::Stone;
        }
        blocks[12345] = BlockId::DiamondOre;
        blocks[25000] = BlockId::Glowstone;
        let encoded = rle_encode(&blocks);
        assert!(encoded.len() < 128);
        let decoded = rle_decode(&encoded).expect("valid RLE");
        assert_eq!(decoded, blocks);
    }
}
