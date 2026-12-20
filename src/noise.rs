pub const WORLD_SEED: u32 = 2026_1214;
pub const SEA_LEVEL: i32 = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Biome {
    Ocean,
    Plains,
    Forest,
    Desert,
    Mountains,
}

#[inline]
pub fn hash2i(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (z as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
pub fn hash3i(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(982_451_653)
        ^ (z as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn val2(x: i32, z: i32, seed: u32) -> f32 {
    (hash2i(x, z, seed) & 0xFFFF) as f32 / 32767.5 - 1.0
}

#[inline]
fn val3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    (hash3i(x, y, z, seed) & 0xFFFF) as f32 / 32767.5 - 1.0
}

pub fn noise2(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - xi as f32;
    let zf = z - zi as f32;
    let u = fade(xf);
    let v = fade(zf);

    let n00 = val2(xi, zi, seed);
    let n10 = val2(xi + 1, zi, seed);
    let n01 = val2(xi, zi + 1, seed);
    let n11 = val2(xi + 1, zi + 1, seed);

    lerp(lerp(n00, n10, u), lerp(n01, n11, u), v)
}

pub fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let zf = z - zi as f32;

    let u = fade(xf);
    let v = fade(yf);
    let w = fade(zf);

    let c000 = val3(xi, yi, zi, seed);
    let c100 = val3(xi + 1, yi, zi, seed);
    let c010 = val3(xi, yi + 1, zi, seed);
    let c110 = val3(xi + 1, yi + 1, zi, seed);
    let c001 = val3(xi, yi, zi + 1, seed);
    let c101 = val3(xi + 1, yi, zi + 1, seed);
    let c011 = val3(xi, yi + 1, zi + 1, seed);
    let c111 = val3(xi + 1, yi + 1, zi + 1, seed);

    let x00 = lerp(c000, c100, u);
    let x10 = lerp(c010, c110, u);
    let x01 = lerp(c001, c101, u);
    let x11 = lerp(c011, c111, u);

    let y0 = lerp(x00, x10, v);
    let y1 = lerp(x01, x11, v);

    lerp(y0, y1, w)
}

pub fn fbm2(x: f32, z: f32, seed: u32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += noise2(x * freq, z * freq, seed.wrapping_add(i * 97)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.02;
    }
    sum / norm
}

/// Returns true for the connected, winding underground cave network.
pub fn is_cave_block(wx: i32, y: i32, wz: i32, seed: u32) -> bool {
    let x = wx as f32;
    let fy = y as f32;
    let z = wz as f32;

    let broad = noise3(x * 0.034, fy * 0.048, z * 0.034, seed.wrapping_add(401));
    let detail = noise3(x * 0.078, fy * 0.092, z * 0.078, seed.wrapping_add(409));
    let winding = noise3(x * 0.019, fy * 0.030, z * 0.019, seed.wrapping_add(419));

    // The broad field makes tunnels; the smaller fields bend them and open chambers.
    broad + detail * 0.28 + winding * 0.18 > 0.43
}

/// Surface depth of a ravine at this world coordinate, or None outside a ravine.
pub fn ravine_cut_depth(wx: i32, wz: i32, seed: u32) -> Option<i32> {
    // Keep the starting area intact while allowing ravines farther into the world.
    let distance_sq = i64::from(wx) * i64::from(wx) + i64::from(wz) * i64::from(wz);
    if distance_sq < 80_i64 * 80_i64 {
        return None;
    }

    // A narrow contour band creates long, winding fissures rather than round pits.
    let band = noise2(wx as f32 * 0.0065, wz as f32 * 0.0065, seed.wrapping_add(431)).abs();
    let half_width = 0.045;
    if band >= half_width {
        return None;
    }

    let edge = 1.0 - band / half_width;
    let variation = noise2(wx as f32 * 0.018, wz as f32 * 0.018, seed.wrapping_add(443));
    let max_depth = (17.0 + variation * 7.0).clamp(10.0, 24.0);
    let depth = (max_depth * edge).round() as i32;
    (depth >= 3).then_some(depth)
}

pub fn sample_column_climate(wx: i32, wz: i32, seed: u32) -> (i32, Biome) {
    let fx = wx as f32;
    let fz = wz as f32;

    let continental = fbm2(fx * 0.0045, fz * 0.0045, seed + 11, 3);
    let detail = fbm2(fx * 0.018, fz * 0.018, seed + 23, 3);
    let ridge = 1.0 - fbm2(fx * 0.0085, fz * 0.0085, seed + 37, 2).abs();
    let temp = fbm2(fx * 0.0038, fz * 0.0038, seed + 53, 2);
    let moist = fbm2(fx * 0.0042, fz * 0.0042, seed + 71, 2);

    // Keep spawn area near (0,0) gentle and mostly above sea level.
    let dist_origin = ((fx * fx + fz * fz).sqrt() / 36.0).min(1.0);
    let cont_biased = lerp(0.18, continental, dist_origin);

    let mut height = 27.0 + cont_biased * 18.0 + detail * 7.5;
    if cont_biased > 0.25 {
        let mountain_factor = ((cont_biased - 0.25) / 0.55).clamp(0.0, 1.0);
        height += mountain_factor * ridge * ridge * 36.0;
    }

    let h = (height.round() as i32).clamp(4, 108);

    let biome = if h <= SEA_LEVEL - 2 {
        Biome::Ocean
    } else if h >= 48 || (cont_biased > 0.35 && ridge > 0.72) {
        Biome::Mountains
    } else if temp > 0.22 && moist < -0.05 {
        Biome::Desert
    } else if moist > 0.08 {
        Biome::Forest
    } else {
        Biome::Plains
    };

    (h, biome)
}


#[cfg(test)]
mod cave_ravine_tests {
    use super::{is_cave_block, ravine_cut_depth};

    #[test]
    fn cave_carving_is_deterministic() {
        for &(x, y, z) in &[(120, 18, -90), (241, 32, 177), (-330, 11, 410)] {
            assert_eq!(
                is_cave_block(x, y, z, 2026_1214),
                is_cave_block(x, y, z, 2026_1214)
            );
        }
    }

    #[test]
    fn ravines_are_deterministic_and_have_bounded_depth() {
        let mut found_ravine = false;
        for x in (-600..=600).step_by(7) {
            for z in (-600..=600).step_by(7) {
                let depth = ravine_cut_depth(x, z, 2026_1214);
                assert_eq!(depth, ravine_cut_depth(x, z, 2026_1214));
                if let Some(depth) = depth {
                    found_ravine = true;
                    assert!((3..=24).contains(&depth));
                }
            }
        }
        assert!(found_ravine, "the sampled world area should contain ravines");
    }

    #[test]
    fn ravines_do_not_cut_the_spawn_area() {
        for x in -79..=79 {
            for z in -79..=79 {
                assert_eq!(ravine_cut_depth(x, z, 2026_1214), None);
            }
        }
    }
}
