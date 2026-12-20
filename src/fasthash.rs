//! Tiny, fast non-cryptographic hasher (FxHash style) for hot integer-keyed maps such as the
//! chunk table. The default SipHash is noticeably slower on low-end CPUs when the mesher
//! looks up neighbouring blocks tens of thousands of times per chunk.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, v: u64) {
        self.hash = (self.hash.rotate_left(5) ^ v).wrapping_mul(SEED);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.add(b as u64);
        }
    }
    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.add(i as u32 as u64);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_like_a_hashmap() {
        let mut m: FastMap<(i32, i32), u32> = FastMap::default();
        for x in -20..20 {
            for z in -20..20 {
                m.insert((x, z), (x * 100 + z) as u32);
            }
        }
        assert_eq!(m.len(), 1600);
        assert_eq!(m.get(&(-3, 7)), Some(&((-300 + 7) as u32)));
        assert!(m.get(&(99, 99)).is_none());
    }
}
