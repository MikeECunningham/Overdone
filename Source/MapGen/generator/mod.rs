//! Deterministic levels shared by Overdone and Lichenthrope. Port of
//! crxhvrd's Overgrowth Online map generator at e0aabb90, adapted for
//! persistent recipes. No gameplay or rendering code runs during generation.
// SPDX-License-Identifier: Apache-2.0

#![forbid(unsafe_code)]

mod field;
mod forest;
mod land;
mod math;
pub mod objectives;
mod output;
mod png;
mod random;
pub(crate) mod simplify;

mod ground;
mod recipe;
mod storage;
pub use ground::Ground;
pub use recipe::Request;
#[allow(unused_imports)] // Only Lichenthrope has a checkpoint cache.
pub use storage::fixed_scenery;
pub use storage::{ensure, prepare};

// Shared by the PNG zlib envelope and HashNavMeshParameters.
fn adler32(raw: &[u8]) -> u32 {
    let (mut a, mut b) = (1_u32, 0_u32);
    for block in raw.chunks(5552) {
        for &v in block {
            a += u32::from(v);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}
