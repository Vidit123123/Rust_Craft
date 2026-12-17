//! Pure-Rust PNG reader & writer (supports 8-bit RGBA, RGB, Gray, GrayAlpha, Indexed + zlib/DEFLATE).
use std::fs;
use std::io::Write;
use std::path::Path;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Writes an RGBA8 image as a valid PNG file (stored zlib DEFLATE blocks for speed & simplicity).
pub fn write_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(format!("RGBA length {} != expected {}", rgba.len(), expected));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    let stride = width as usize * 4;
    let mut raw = Vec::with_capacity(height as usize * (stride + 1));
    for y in 0..height as usize {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    // Wrap raw scanlines in a valid zlib stream using uncompressed DEFLATE blocks (<= 65535 bytes each).
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0;
    while pos < raw.len() {
        let take = (raw.len() - pos).min(65535);
        let is_final = u8::from(pos + take >= raw.len());
        zlib.push(is_final);
        let len = take as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + take]);
        pos += take;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&PNG_SIG);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type 6 = RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace = None
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    write_chunk(&mut png, b"IEND", &[]);

    let tmp = path.with_extension("png.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(&png).map_err(|e| e.to_string())?;
    }
    fs::rename(tmp, path).map_err(|e| e.to_string())
}

/// Decodes a PNG file from disk into `(width, height, rgba_bytes)`.
pub fn read_rgba_png(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_rgba_png(&data)
}

pub fn decode_rgba_png(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if data.len() < 8 || data[0..8] != PNG_SIG {
        return Err("Invalid PNG signature".into());
    }

    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat = Vec::new();
    let mut got_ihdr = false;

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        let tag = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start.checked_add(len).ok_or("Chunk overflow")?;
        if payload_end + 4 > data.len() {
            return Err("Truncated PNG chunk".into());
        }
        let payload = &data[payload_start..payload_end];

        match tag {
            b"IHDR" => {
                if payload.len() != 13 {
                    return Err("Invalid IHDR".into());
                }
                width = u32::from_be_bytes(payload[0..4].try_into().unwrap());
                height = u32::from_be_bytes(payload[4..8].try_into().unwrap());
                bit_depth = payload[8];
                color_type = payload[9];
                if payload[12] != 0 {
                    return Err("Interlaced PNGs are not supported".into());
                }
                got_ihdr = true;
            }
            b"PLTE" => {
                for rgb in payload.chunks_exact(3) {
                    palette.push([rgb[0], rgb[1], rgb[2]]);
                }
            }
            b"tRNS" => {
                trns.extend_from_slice(payload);
            }
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
        pos = payload_end + 4;
    }

    if !got_ihdr || width == 0 || height == 0 || bit_depth != 8 {
        return Err(format!("Unsupported PNG format (depth={bit_depth}, color={color_type})"));
    }

    let bpp: usize = match color_type {
        0 => 1, // Grayscale
        2 => 3, // RGB
        3 => 1, // Indexed
        4 => 2, // GrayAlpha
        6 => 4, // RGBA
        _ => return Err(format!("Unsupported PNG color type {color_type}")),
    };

    let raw = inflate_zlib(&idat)?;
    let row_bytes = width as usize * bpp;
    let expected = height as usize * (row_bytes + 1);
    if raw.len() < expected {
        return Err("Decompressed PNG data too short".into());
    }

    let mut prev = vec![0u8; row_bytes];
    let mut curr = vec![0u8; row_bytes];
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);

    for y in 0..height as usize {
        let src = &raw[y * (row_bytes + 1)..(y + 1) * (row_bytes + 1)];
        let filter = src[0];
        let filt = &src[1..];
        for i in 0..row_bytes {
            let a = if i >= bpp { curr[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            let recon = match filter {
                0 => filt[i],
                1 => filt[i].wrapping_add(a),
                2 => filt[i].wrapping_add(b),
                3 => filt[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => filt[i].wrapping_add(paeth(a, b, c)),
                _ => return Err(format!("Unknown PNG filter {filter}")),
            };
            curr[i] = recon;
        }

        match color_type {
            0 => {
                for &g in &curr {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            2 => {
                for px in curr.chunks_exact(3) {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            3 => {
                for &idx in &curr {
                    let rgb = palette.get(idx as usize).copied().unwrap_or([255, 0, 255]);
                    let alpha = trns.get(idx as usize).copied().unwrap_or(255);
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
                }
            }
            4 => {
                for px in curr.chunks_exact(2) {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            6 => rgba.extend_from_slice(&curr),
            _ => {}
        }

        std::mem::swap(&mut prev, &mut curr);
    }

    Ok((width, height, rgba))
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    byte: usize,
    bit: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, byte: 0, bit: 0 }
    }

    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        let mut val = 0u32;
        for i in 0..n {
            if self.byte >= self.data.len() {
                return Err("Unexpected end of DEFLATE stream".into());
            }
            let b = (self.data[self.byte] >> self.bit) & 1;
            val |= (b as u32) << i;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.byte += 1;
            }
        }
        Ok(val)
    }

    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.byte += 1;
        }
    }

    fn read_u16_le(&mut self) -> Result<u16, String> {
        self.align_byte();
        if self.byte + 2 > self.data.len() {
            return Err("DEFLATE truncated".into());
        }
        let v = u16::from_le_bytes([self.data[self.byte], self.data[self.byte + 1]]);
        self.byte += 2;
        Ok(v)
    }
}

struct HuffTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize >= 16 {
                return Err("Huffman code too long".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offs = [0u16; 16];
        for b in 1..15 {
            offs[b + 1] = offs[b] + counts[b];
        }
        let total: usize = counts.iter().map(|&c| c as usize).sum();
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offs[l as usize] as usize;
                offs[l as usize] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, r: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16usize {
            code |= r.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("Invalid Huffman code".into())
    }
}

fn inflate_zlib(zlib: &[u8]) -> Result<Vec<u8>, String> {
    if zlib.len() < 6 || (zlib[0] & 0x0F) != 8 {
        return Err("Invalid zlib header".into());
    }
    let mut start = 2usize;
    if (zlib[1] & 0x20) != 0 {
        start += 4;
    }
    if start >= zlib.len() {
        return Err("Truncated zlib stream".into());
    }
    let mut r = BitReader::new(&zlib[start..]);
    let mut out = Vec::new();

    loop {
        let bfinal = r.read_bits(1)?;
        let btype = r.read_bits(2)?;
        match btype {
            0 => {
                let len = r.read_u16_le()? as usize;
                let nlen = r.read_u16_le()? as usize;
                if (len ^ 0xFFFF) != nlen {
                    return Err("Invalid stored block length".into());
                }
                if r.byte + len > r.data.len() {
                    return Err("Stored block truncated".into());
                }
                out.extend_from_slice(&r.data[r.byte..r.byte + len]);
                r.byte += len;
            }
            1 | 2 => {
                let (lit_tree, dist_tree) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    ll[0..=143].fill(8);
                    ll[144..=255].fill(9);
                    ll[256..=279].fill(7);
                    ll[280..=287].fill(8);
                    let dl = [5u8; 32];
                    (HuffTree::build(&ll)?, HuffTree::build(&dl)?)
                } else {
                    const ORDER: [usize; 19] = [
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let hlit = r.read_bits(5)? as usize + 257;
                    let hdist = r.read_bits(5)? as usize + 1;
                    let hclen = r.read_bits(4)? as usize + 4;
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        cl[ORDER[i]] = r.read_bits(3)? as u8;
                    }
                    let cl_tree = HuffTree::build(&cl)?;
                    let mut lens = Vec::with_capacity(hlit + hdist);
                    while lens.len() < hlit + hdist {
                        let sym = cl_tree.decode(&mut r)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens.last().ok_or("Bad rep code")?;
                                let rep = r.read_bits(2)? as usize + 3;
                                lens.resize(lens.len() + rep, prev);
                            }
                            17 => {
                                let rep = r.read_bits(3)? as usize + 3;
                                lens.resize(lens.len() + rep, 0);
                            }
                            18 => {
                                let rep = r.read_bits(7)? as usize + 11;
                                lens.resize(lens.len() + rep, 0);
                            }
                            _ => return Err("Invalid code-length symbol".into()),
                        }
                    }
                    (
                        HuffTree::build(&lens[..hlit])?,
                        HuffTree::build(&lens[hlit..hlit + hdist])?,
                    )
                };

                const LEN_BASE: [u16; 29] = [
                    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67,
                    83, 99, 115, 131, 163, 195, 227, 258,
                ];
                const LEN_EXTRA: [u8; 29] = [
                    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5,
                    5, 5, 0,
                ];
                const DIST_BASE: [u16; 30] = [
                    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769,
                    1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
                ];
                const DIST_EXTRA: [u8; 30] = [
                    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11,
                    11, 12, 12, 13, 13,
                ];

                loop {
                    let sym = lit_tree.decode(&mut r)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = (sym - 257) as usize;
                        if li >= LEN_BASE.len() {
                            return Err("Invalid length symbol".into());
                        }
                        let length = LEN_BASE[li] as usize + r.read_bits(LEN_EXTRA[li])? as usize;
                        let di = dist_tree.decode(&mut r)? as usize;
                        if di >= DIST_BASE.len() {
                            return Err("Invalid distance symbol".into());
                        }
                        let dist = DIST_BASE[di] as usize + r.read_bits(DIST_EXTRA[di])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("Invalid DEFLATE back-reference".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err("Reserved DEFLATE block type".into()),
        }
        if bfinal == 1 {
            break;
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_write_read_roundtrip() {
        let path = std::env::temp_dir().join("rc_png_test.png");
        let w = 8u32;
        let h = 8u32;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&[(x * 32) as u8, (y * 32) as u8, 180, if (x + y) % 2 == 0 { 255 } else { 0 }]);
            }
        }
        write_rgba_png(&path, w, h, &pixels).expect("write png");
        let (rw, rh, decoded) = read_rgba_png(&path).expect("read png");
        let _ = fs::remove_file(path);
        assert_eq!((rw, rh), (w, h));
        assert_eq!(decoded, pixels);
    }
}
