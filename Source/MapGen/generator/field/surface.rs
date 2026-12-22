//! Paint the play area, stream the layers to PNG and stitch the metre grid
//! to the low detail woodland. Derived from Overgrowth Online's field_level.cpp.
// SPDX-License-Identifier: Apache-2.0
use super::super::output::{rows, Level, N};
use super::{layers::LAYERS, *};

#[derive(Clone, Copy, Default)]
struct Pixel {
    height: [u8; 2],
    colour: [u8; 3],
    weight: [u8; 3],
    cover: [u8; 9],
}
fn painted(base: f64) -> u8 {
    (255. * base) as u8
}

impl Field {
    fn paint(&self, x: f64, z: f64, y: f64, slope: f64) -> Pixel {
        let inside = self.inside(x, z);
        let n = |k, cell| noise(self.key.wrapping_add(k), x, z, cell);
        let (big, mid, fine) = (n(10, 17.), n(11, 6.), n(12, 2.3));
        let yard = len(x, z);
        let mut dirt =
            smooth(1.9 + 0.5 * fine, 0.7 + 0.3 * fine, self.path(x, z)) * (0.75 + 0.25 * mid);
        dirt = dirt.max(0.75 * smooth(5.2 + fine, 2.4, yard));
        let plot = self.plot(x, z, 0.3).map_or(0, |p| p.what);
        let furrows = plot == 1;
        if plot == 2 {
            dirt = dirt.max(0.8 + 0.2 * mid);
        }
        if furrows {
            dirt = 1.;
        }
        if self.centre == 3 {
            dirt = dirt.max(0.9 * smooth(9. + 1.5 * mid, 5.5, yard));
        }
        let mut rock = smooth(0.75, 1.3, slope);
        if inside > 0. {
            for t in &self.terraces {
                let edge = (x * cos(t.angle) + z * sin(t.angle) - t.at).abs();
                rock = rock.max(0.55 * smooth(1., 0.2, edge) * (0.6 + 0.4 * fine));
            }
        }
        let leaves = smooth(1.5, -5., inside + 2. * mid);
        let dry = smooth(0.1, 0.7, big + 0.3 * mid) * smooth(0., 4., inside);
        let grow = (1. - dirt - leaves * 0.85 - rock * 0.7).max(0.);
        let rim = smooth(9., 2.5, inside) * smooth(-5., -1., inside);
        let mut mask = [0.; 9];
        if !furrows {
            mask[0] = grow * (0.62 + 0.25 * fine + 0.2 * mid);
            mask[1] = grow
                * (0.85 * rim)
                    .max(smooth(0.25, 0.8, mid + 0.4 * big) * smooth(6., 11., yard) * 0.35);
            mask[2] = grow * dry * 0.7;
            mask[if n(14, 26.) > 0. { 4 } else { 3 }] =
                smooth(0.1, 0.55, n(13, 11.) + 0.3 * fine) * grow * smooth(6., 10., yard);
            mask[5] = grow * (0.5 * dry + 0.8 * smooth(0.35, 0.8, mid - 0.3 * big) * rim);
            if self.centre == 3 {
                mask[5] = mask[5]
                    .max(0.9 * smooth(6., 8., yard) * smooth(12., 9.5, yard) * (1. - dirt * 0.6));
            }
        } else {
            mask[0] = 0.34 + 0.3 * mid;
            mask[5] = 0.5 * smooth(-0.1, 0.5, mid - 0.3 * fine);
            mask[7] = 0.4 * smooth(0., 0.5, mid);
        }
        mask[6] = leaves * smooth(-0.1, 0.6, mid + 0.4 * big) * (1. - rock);
        mask[7] += leaves * 0.55 * smooth(-0.2, 0.5, fine + mid);
        mask[8] = leaves * smooth(0.1, 0.7, big + 0.4 * fine) * 0.8;

        let rock = rock * (1. - dirt);
        let leaves = leaves * (1. - dirt) * (1. - rock);
        let grass = (1. - rock - leaves - dirt).max(0.);
        let light = 1. + 0.13 * n(20, 23.) + 0.08 * n(21, 5.);
        let straw = 0.75 * dry;
        let meadow = [62. + 34. * straw, 73. + 12. * straw, 28. + 10. * straw];
        let colour = std::array::from_fn(|c| {
            (light
                * (grass * meadow[c]
                    + leaves * [44., 43., 26.][c]
                    + rock * [92., 88., 78.][c]
                    + dirt * [88., 70., 48.][c])) as u8
        });
        Pixel {
            height: ((y * 160. + 22400.5) as u16).to_be_bytes(),
            colour,
            weight: [grass, rock, leaves].map(painted),
            cover: mask.map(painted),
        }
    }
    pub(super) fn surface(&self, level: &mut Level) {
        // The extra metre on each edge supplies the central differences.
        const W: usize = N + 2;
        let mut heights = vec![0.; W * W];
        rows(&mut heights, W, |row, data| {
            for (col, h) in data.iter_mut().enumerate() {
                *h = self.height(col as f64 - 513., 512. - row as f64);
            }
        });
        let mut pixels = vec![Pixel::default(); N * N];
        rows(&mut pixels, N, |row, data| {
            for (x, pixel) in data.iter_mut().enumerate() {
                let i = (row + 1) * W + x + 1;
                let slope = len(
                    (heights[i + 1] - heights[i - 1]) * 0.5,
                    (heights[i - W] - heights[i + W]) * 0.5,
                );
                *pixel = self.paint(x as f64 - 512., 511. - row as f64, heights[i], slope);
            }
        });
        self.mesh(level);
        let mut bytes = Vec::with_capacity(3 * N * N);
        for row in pixels.chunks_exact(N).rev() {
            bytes.extend(row.iter().flat_map(|p| p.height));
        }
        level.png("hm", 1, 16, &bytes);
        bytes.clear();
        bytes.extend(pixels.iter().flat_map(|p| p.colour));
        level.png("c", 3, 8, &bytes);
        bytes.clear();
        bytes.extend(pixels.iter().flat_map(|p| p.weight));
        level.png("w", 3, 8, &bytes);
        // ImageSampler reads grass along columns with a one-pixel offset.
        // Write each pixel once and leave the unused edge at zero.
        bytes.clear();
        bytes.resize(N * N, 0);
        for (k, layer) in LAYERS.iter().enumerate() {
            for row in 1..N {
                for x in 0..N {
                    bytes[(N - 1 - x) * N + N - row] = pixels[row * N + x].cover[k];
                }
            }
            level.png(layer.name, 1, 8, &bytes);
        }
    }
    fn mesh(&self, level: &mut Level) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let boundary = FINE as i32;
        for x in -boundary..=boundary {
            for z in -boundary..=boundary {
                let (x, z) = (f64::from(x), f64::from(z));
                let y = if x.abs() == FINE && z.abs() != FINE {
                    let a = (z / 8.).floor() * 8.;
                    let u = (z - a) / 8.;
                    self.height(x, a) * (1. - u) + self.height(x, a + 8.) * u
                } else if z.abs() == FINE && x.abs() != FINE {
                    let a = (x / 8.).floor() * 8.;
                    let u = (x - a) / 8.;
                    self.height(a, z) * (1. - u) + self.height(a + 8., z) * u
                } else {
                    self.height(x, z)
                };
                vertices.push([x as f32, y as f32, z as f32]);
            }
        }
        let mut triangulate = |start: u32, side: u32, omit: std::ops::Range<u32>| {
            for i in 0..side - 1 {
                for j in 0..side - 1 {
                    if omit.contains(&i) && omit.contains(&j) {
                        continue;
                    }
                    let a = start + i * side + j;
                    indices.push([a, a + 1, a + side + 1]);
                    indices.push([a, a + side + 1, a + side]);
                }
            }
        };
        triangulate(0, 2 * boundary as u32 + 1, 0..0);
        let start = vertices.len() as u32;
        for x in (-512..=512).step_by(8) {
            for z in (-512..=512).step_by(8) {
                vertices.push([
                    x as f32,
                    self.height(f64::from(x), f64::from(z)) as f32,
                    z as f32,
                ]);
            }
        }
        triangulate(
            start,
            129,
            ((512 - boundary) / 8) as u32..((512 + boundary) / 8) as u32,
        );
        level.ground(&vertices, &indices);
    }
}
