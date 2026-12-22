//! PCG32, derived from map_random.cpp in Overgrowth Online 0.52 by crxhvrd.
//! A separate stream for every stage keeps decorative changes out of gameplay.
// SPDX-License-Identifier: Apache-2.0

#[derive(Clone, Copy)]
pub(super) struct Random {
    state: u64,
    step: u64,
}

pub(super) const SHAPE: u32 = 1;
pub(super) const PATHS: u32 = 2;
pub(super) const HEIGHTS: u32 = 3;
pub(super) const COVER: u32 = 4;
pub(super) const STARTS: u32 = 5;
pub(super) const LAND: u32 = 6;
pub(super) const DRESS: u32 = 7;
pub(super) const COLOUR: u32 = 8;
pub(super) const LOOK: u32 = 9;

pub(super) fn mix64(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9E37_79B9_7F4A_7C15);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^ (v >> 31)
}

impl Random {
    pub fn new(seed: u64, stream: u32) -> Self {
        Self::for_arena(seed, stream, 0, 8, 0, false)
    }

    pub fn for_arena(
        seed: u64,
        stream: u32,
        attempt: u32,
        fighters: u8,
        sides: u8,
        duel: bool,
    ) -> Self {
        let key = mix64(mix64(seed) ^ u64::from(attempt));
        let key =
            mix64(key ^ ((u64::from(fighters) << 8) | (u64::from(sides) << 4) | u64::from(duel)));
        let mut out = Self {
            state: 0,
            step: (u64::from(stream) << 1) | 1,
        };
        out.next();
        out.state = out.state.wrapping_add(key);
        out.next();
        out
    }
    pub fn next(&mut self) -> u32 {
        let v = self.state;
        self.state = v.wrapping_mul(6364136223846793005).wrapping_add(self.step);
        (((v >> 18 ^ v) >> 27) as u32).rotate_right((v >> 59) as u32)
    }

    /// Inclusive integer range, using rejection to keep the ends equally likely.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let n = (hi - lo + 1) as u32;
        let lower = n.wrapping_neg() % n;
        loop {
            let r = self.next();
            if r >= lower {
                return lo + (r % n) as i32;
            }
        }
    }
    pub fn index(&mut self, count: usize) -> usize {
        self.range(0, count as i32 - 1) as usize
    }
    pub fn chance(&mut self, percent: i32) -> bool {
        self.range(0, 99) < percent
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    pub fn roll(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}
