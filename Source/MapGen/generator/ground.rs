//! Read the actual triangles used for placing trees and starts. Re-running
//! the game's generic heightmap decimation can leave actors above a cliff.
// SPDX-License-Identifier: Apache-2.0
use std::{
    io::{self, Read},
    path::Path,
};

pub struct Ground {
    pub vertices: Vec<f32>,
    pub faces: Vec<u32>,
}
impl Ground {
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(48 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        Self::decode(&bytes)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid generated terrain"))
    }
    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 48 * 1024 * 1024 || !bytes.starts_with(b"GRND\x01\x00\x00\x00") {
            return None;
        }
        let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let n = word(bytes.get(8..12)?) as usize;
        let m = word(bytes.get(12..16)?) as usize;
        if !(3..=1_048_576).contains(&n)
            || !(1..=2_097_152).contains(&m)
            || bytes.len() != 16 + 12 * (n + m)
        {
            return None;
        }
        let (points, indices) = bytes[16..].split_at(n * 12);
        let vertices: Vec<_> = points
            .chunks_exact(4)
            .map(|w| f32::from_bits(word(w)))
            .collect();
        let faces: Vec<_> = indices.chunks_exact(4).map(word).collect();
        if vertices.iter().any(|v| !v.is_finite() || v.abs() > 4096.)
            || faces.iter().any(|&i| i as usize >= n)
        {
            return None;
        }
        Some(Self { vertices, faces })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_incomplete_or_bad_triangles() {
        let mut data: Vec<u8> = [0x444e5247u32, 1, 3, 1, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 2]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        assert_eq!(Ground::decode(&data).unwrap().faces, [0, 1, 2]);
        for len in 0..data.len() {
            assert!(Ground::decode(&data[..len]).is_none());
        }
        data[60] = 3;
        assert!(Ground::decode(&data).is_none());
        data[60] = 2;
        data[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Ground::decode(&data).is_none());
    }
}
