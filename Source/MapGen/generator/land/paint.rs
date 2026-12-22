//! Ground colour, material weights and detail masks. Derived from land_cover.cpp
//! and land_level.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;
use layers::LAYERS;

const GRASS: usize = 0;
const TALL: usize = 1;
const BLOOM: usize = 2;
const SEED: usize = 3;
const FERNS: usize = 4;
const GRAVEL: usize = 5;
const LITTER: usize = 6;
const YELLOW: usize = 7;
const WHITE: usize = 8;
const PINK: usize = 9;
const BRUSH: usize = 10;
const TUFTS: usize = 11;
const HERBS: usize = 12;

#[derive(Clone, Copy, Default)]
struct Pixel {
    colour: [u8; 3],
    weight: [u8; 3],
    mask: [u8; LAYERS.len()],
}
fn shade(l: &Land) -> Vec<f32> {
    let mut shade = vec![0f32; N * N];
    for o in &l.objects {
        if o.kind != Kind::Tree {
            continue;
        }
        let r = (o.radius + 3.) as i32;
        for z in (grid(o.foot.z) - r).max(-512)..=(grid(o.foot.z) + r).min(511) {
            for x in (grid(o.foot.x) - r).max(-512)..=(grid(o.foot.x) + r).min(511) {
                let v = &mut shade[at(x, z)];
                *v = v.max(
                    1. - smooth(
                        0.15,
                        1.12,
                        len(x as f32 - o.foot.x, z as f32 - o.foot.z) / o.radius,
                    ),
                );
            }
        }
    }
    shade
}

fn paint(l: &Land) -> Vec<Pixel> {
    let shade = shade(l);
    let mut pixels = vec![Pixel::default(); N * N];
    output::rows(&mut pixels, N, |row, line| {
        let z = 511. - row as f32;
        for (j, p) in line.iter_mut().enumerate() {
            let x = j as f32 - 512.;
            let i = row * N + j;
            let c = &l.cells[i];
            let a = noise(x, z, 52., l.key.wrapping_add(51));
            let b = noise(x, z, 16., l.key.wrapping_add(52));
            let f = noise(x, z, 4., l.key.wrapping_add(53));
            let worn = if c.bank > 0. {
                c.wear * (0.93 + 0.07 * f)
            } else {
                0.
            };
            let bed = 1. - smooth(0.1, 1.6 + 0.67 * f, c.brook);
            let margin = (6. + 3.3 * b + 1.4 * f + 6. * c.bar) * (0.25 + 1.5 * l.look.beach);
            let shore = worn.max(bed).max(1. - smooth(1., margin.max(2.), c.bank));
            let rock = c.stone * (1. - shore);
            let cover = (0.87 * c.forest).max(shade[i]);
            let leaves = (1. - rock - shore) * cover;
            let grass = sat(1. - rock - shore - leaves);
            let light = 1. + 0.14 * a + 0.1 * b + 0.07 * f - 0.12 * shade[i] - 0.4 * bed;
            let wet = c.wet * (1. - worn);
            let channel = |meadow, wood, cliff, beach| {
                (light * (grass * meadow + leaves * wood + rock * cliff + shore * beach)) as u8
            };
            let meadow = l.look.meadow;
            p.colour = [
                channel(
                    (62. - 12. * wet) * meadow.x,
                    42.,
                    96.,
                    90. - 26. * wet + 13. * worn,
                ),
                channel(
                    (73. - 5. * wet) * meadow.y,
                    44.,
                    92.,
                    82. - 23. * wet - 2. * worn,
                ),
                channel(
                    (28. + 2. * wet) * meadow.z,
                    25.,
                    85.,
                    71. - 18. * wet - 19. * worn,
                ),
            ];
            p.weight = [grass, rock, leaves].map(|v| (255. * v) as u8);
            let mask = |v| (sat(v) * 255.) as u8;
            let clear = smooth(1.6, 4., c.trail) * smooth(-1., 4., c.opening) * (1. - c.wear);
            let dry = if c.rock > 0.25 {
                0.
            } else {
                smooth(1., 3., c.bank) * smooth(0., 1., c.brook)
            };
            let field = grass * dry;
            p.mask[GRASS] =
                mask(field * (0.83 + 0.18 * f + 0.15 * b) * (0.47 + 0.53 * clear) * (1. - c.wear));
            p.mask[TALL] = mask(field * clear * smooth(0.04, 0.61, b + 0.35 * f + wet * 0.48));
            let edge = 4. * cover * (1. - cover);
            let reed = smooth(7. + 9. * l.look.reeds, 2., c.bank.min(c.brook * 2.))
                * smooth(-0.29, 0.58, b + 0.56 * f);
            let thin = smooth(0.31, 0.84, c.slope) * smooth(0.58, 0.2, wet) * grass;
            p.mask[BRUSH] = mask(
                dry * clear
                    * (reed + 0.64 * thin + 0.5 * l.look.dry * grass * smooth(-0.2, 0.4, b)),
            );
            p.mask[TUFTS] = mask(
                dry * clear * (0.67 * reed + thin + l.look.dry * grass) * smooth(-0.5, 0.53, f - a),
            );
            p.mask[HERBS] =
                mask(dry * clear * (0.56 * leaves + 0.32 * edge) * smooth(-0.3, 0.51, b + f));
            p.mask[FERNS] =
                mask(l.look.ferns * leaves * clear * dry * smooth(0.02, 0.76, -b + 0.6 * wet));
            p.mask[GRAVEL] = mask(
                dry * (clear * (shore + 0.42 * rock) + worn * (0.62 + 0.31 * b)) * (0.8 + 0.2 * f),
            );
            p.mask[LITTER] = mask(clear * dry * leaves * smooth(0., 0.77, a + 0.33 * f));
        }
    });
    flowers(l, &mut pixels);
    pixels
}
fn flowers(l: &Land, pixels: &mut [Pixel]) {
    let mut r = Random::new(l.seed, random::COLOUR);
    let mut taken = vec![false; N * N];
    for i in 0..(3800. * l.look.flowers) as i32 {
        let mut x = r.range(-400, 400);
        let mut z = r.range(-400, 400);
        if i < 480 {
            let off = r.range(-54, 54) as f32;
            let p = l.beside(r.index(l.route.path.len()), off);
            x = grid(p.x);
            z = grid(p.z);
        }
        if taken[at(x, z)] || pixels[at(x, z)].mask[GRASS] < 125 {
            continue;
        }
        let colour = match r.range(0, 99) {
            0..=43 => YELLOW,
            44..=81 => WHITE,
            82..=91 => PINK,
            92..=95 => SEED,
            _ => BLOOM,
        };
        let a = r.roll(0., 3.14);
        let (cs, sn) = (cos(a), sin(a));
        let radius = r.roll(9., 29.);
        let w = r.roll(0.23, 0.58) * radius;
        let pad = (1.45 * radius + 4.) as i32;
        for v in -pad..=pad {
            for u in -pad..=pad {
                let j = at(x + u, z + v);
                if taken[j] {
                    continue;
                }
                let d = len(
                    (u as f32 * cs + v as f32 * sn) / radius,
                    (v as f32 * cs - u as f32 * sn) / w,
                );
                if d > 1.39 + 2. / w {
                    continue;
                }
                taken[j] = true;
                if d > 1.39 {
                    continue;
                }
                let c = &l.cells[j];
                let f = noise((x + u) as f32, (z + v) as f32, 5., l.key.wrapping_add(54));
                let mut density = smooth(0.98, 0.23, d + 0.39 * f) * smooth(-0.8, 0.2, f);
                density *= smooth(1., 5., c.opening) * smooth(2., 5., c.trail) * (1. - c.wear);
                pixels[j].mask[colour] = (density * pixels[j].mask[GRASS] as f32) as u8;
            }
        }
    }
}

pub(super) fn textures(l: &Land, level: &mut output::Level) -> Result<(), String> {
    let mut height = Vec::with_capacity(N * N * 2);
    for row in l.cells.chunks_exact(N).rev() {
        for c in row {
            height.extend_from_slice(&((c.y * 160. + 22400.5) as u16).to_be_bytes());
        }
    }
    level.png("hm", 1, 16, &height);
    let pixels = paint(l);
    if l.cells
        .iter()
        .zip(&pixels)
        .any(|(c, p)| c.bank <= 0. && p.mask.iter().any(|&v| v > 0))
    {
        return Err("Ground cover in open water".into());
    }
    let colour: Vec<_> = pixels.iter().flat_map(|p| p.colour).collect();
    level.png("c", 3, 8, &colour);
    let weight: Vec<_> = pixels.iter().flat_map(|p| p.weight).collect();
    level.png("w", 3, 8, &weight);
    // ImageSampler uses transposed coordinates and a half-pixel offset.
    // Compute all layers together for one traversal of the source.
    let mut masks: Vec<_> = LAYERS.iter().map(|_| vec![0u8; N * N]).collect();
    for row in 0..N {
        for col in 0..N {
            let x = 511 - row as i32;
            let z = (col as i32 - 513).max(-512);
            let a = &pixels[at(x, z)].mask;
            let b = &pixels[at((x - 1).max(-512), z)].mask;
            for i in 0..LAYERS.len() {
                masks[i][row * N + col] = ((a[i] as u16 + b[i] as u16 + 1) / 2) as u8;
            }
        }
    }
    for (layer, mask) in LAYERS.iter().zip(masks) {
        level.png(layer.name, 1, 8, &mask);
    }
    Ok(())
}
