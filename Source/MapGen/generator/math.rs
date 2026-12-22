//! Float operations with the same rounding on each target. Port of Overgrowth
//! Online 0.52's steady_math.h. A branch at a slope or shoreline threshold
//! must consume the same random samples on all peers.
// SPDX-License-Identifier: Apache-2.0
//
// Coefficients and algorithms derived from fdlibm.
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunPro, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this software is freely
// granted, provided that this notice is preserved.

#![allow(clippy::excessive_precision)]

use std::f64::consts::{FRAC_2_PI, FRAC_PI_2, FRAC_PI_4, LOG2_E, PI};

#[inline]
fn sin_near(x: f64) -> f64 {
    let z = x * x;
    x + x
        * z
        * (-1.66666666666666324348e-01
            + z * (8.33333333332248946124e-03
                + z * (-1.98412698298579493134e-04
                    + z * (2.75573137070700676789e-06
                        + z * (-2.50507602534068634195e-08 + z * 1.58969099521155010221e-10)))))
}
#[inline]
fn cos_near(x: f64) -> f64 {
    let z = x * x;
    1.0 - 0.5 * z
        + z * z
            * (4.16666666666666019037e-02
                + z * (-1.38888888888741095749e-03
                    + z * (2.48015872894767294178e-05
                        + z * (-2.75573143513906633035e-07
                            + z * (2.08757232129817482790e-09 - z * 1.13596475577881948265e-11)))))
}
#[inline]
fn quarter(x: f64) -> (u8, f64) {
    let k = (x * FRAC_2_PI + 0.5).floor();
    (
        (k as i64 & 3) as u8,
        ((x - k * 1.57079632673412561417) - k * 6.07710050630396597660e-11)
            - k * 2.02226624879595063154e-21,
    )
}
pub fn sin(x: f64) -> f64 {
    let (q, r) = quarter(x);
    match q {
        0 => sin_near(r),
        1 => cos_near(r),
        2 => -sin_near(r),
        _ => -cos_near(r),
    }
}
pub fn cos(x: f64) -> f64 {
    let (q, r) = quarter(x);
    match q {
        0 => cos_near(r),
        1 => -sin_near(r),
        2 => -cos_near(r),
        _ => sin_near(r),
    }
}
pub fn atan(value: f64) -> f64 {
    const A: [f64; 11] = [
        3.33333333333329318027e-01,
        -1.99999999998764832476e-01,
        1.42857142725034663711e-01,
        -1.11111104054623557880e-01,
        9.09088713343650656196e-02,
        -7.69187620504482999495e-02,
        6.66107313738753120669e-02,
        -5.83357013379057348645e-02,
        4.97687799461593236017e-02,
        -3.65315727442169155270e-02,
        1.62858201153657823623e-02,
    ];
    let t = value.abs();
    let (x, base) = if t >= 2.4375 {
        (-1.0 / t, FRAC_PI_2)
    } else if t >= 1.1875 {
        ((t - 1.5) / (1.0 + 1.5 * t), 9.82793723247329054082e-01)
    } else if t >= 0.6875 {
        ((t - 1.0) / (1.0 + t), FRAC_PI_4)
    } else if t >= 0.4375 {
        ((2.0 * t - 1.0) / (2.0 + t), 4.63647609000806093515e-01)
    } else {
        (t, 0.0)
    };
    let z = x * x;
    let sum = A.iter().rev().fold(0.0, |s, &v| v + z * s);
    let r = base + (x - x * z * sum);
    if value < 0.0 {
        -r
    } else {
        r
    }
}
pub fn atan2(y: f64, x: f64) -> f64 {
    if x == 0.0 {
        return if y == 0.0 { 0.0 } else { FRAC_PI_2.copysign(y) };
    }
    let r = atan(y / x);
    if x > 0.0 {
        r
    } else if y >= 0.0 {
        r + PI
    } else {
        r - PI
    }
}
const LN_HI: f64 = 6.93147180369123816490e-01;
const LN_LO: f64 = 1.90821492927058770002e-10;

/// Positive quantities on the scale of the generator (including all positive f32s).
fn log(x: f64) -> f64 {
    debug_assert!(x.is_normal() && x > 0.);
    let mut e = ((x.to_bits() >> 52) as i32) - 1022;
    let mut m = f64::from_bits((x.to_bits() & ((1 << 52) - 1)) | (1022 << 52));
    if m < std::f64::consts::FRAC_1_SQRT_2 {
        m *= 2.;
        e -= 1;
    }
    let f = m - 1.;
    let s = f / (2. + f);
    let z = s * s;
    let r = z
        * (6.666666666666735130e-01
            + z * (3.999999999940941908e-01
                + z * (2.857142874366239149e-01
                    + z * (2.222219843214978396e-01
                        + z * (1.818357216161805012e-01
                            + z * (1.531383769920937332e-01 + z * 1.479819860511658591e-01))))));
    let half = 0.5 * f * f;
    f64::from(e) * LN_HI - ((half - (s * (half + r) + f64::from(e) * LN_LO)) - f)
}

pub fn exp(x: f64) -> f64 {
    if x < -700. {
        return 0.;
    }
    if x > 709. {
        return f64::INFINITY;
    }
    let k = (x * LOG2_E + 0.5).floor();
    let hi = x - k * LN_HI;
    let lo = k * LN_LO;
    let r = hi - lo;
    let z = r * r;
    let c = r - z
        * (1.66666666666666019037e-01
            + z * (-2.77777777770155933842e-03
                + z * (6.61375632143793436117e-05
                    + z * (-1.65339022054652515390e-06 + z * 4.13813679705723846039e-08))));
    (1. - ((lo - r * c / (2. - c)) - hi)) * f64::from_bits(((k as i32 + 1023) as u64) << 52)
}
pub fn pow(x: f64, y: f64) -> f64 {
    if x <= 0. {
        if y == 0. {
            1.
        } else {
            0.
        }
    } else {
        exp(y * log(x))
    }
}

pub fn sinf(x: f32) -> f32 {
    sin(x as f64) as f32
}
pub fn cosf(x: f32) -> f32 {
    cos(x as f64) as f32
}
pub fn atan2f(y: f32, x: f32) -> f32 {
    atan2(y as f64, x as f64) as f32
}
pub fn powf(x: f32, y: f32) -> f32 {
    pow(x as f64, y as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terrain_math_accuracy() {
        for i in -1000..=1000 {
            let x = f64::from(i) / 24.;
            assert!((sin(x) - x.sin()).abs() < 3e-15);
            assert!((cos(x) - x.cos()).abs() < 3e-15);
            assert!((atan(x) - x.atan()).abs() < 3e-15);
            let t = 0.001 + x.abs();
            assert!((log(t) - t.ln()).abs() < 3e-15);
            assert!((pow(t, 0.77) - t.powf(0.77)).abs() < 2e-14);
        }
    }
}
