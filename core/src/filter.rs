//! K-weighting. BS.1770 prints coefficients for 48 kHz only, so other rates are derived
//! from the analogue prototypes that reproduce the printed table at 48 kHz.

use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    pub b: [f64; 3],
    pub a: [f64; 2],
}

/// Stage 1: high shelf of about +4 dB, the effect of the head.
pub fn shelf(rate: f64) -> Biquad {
    let (f0, gain_db, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    }
}

/// Stage 2: high pass near 38 Hz. The numerator is 1, -2, 1 as printed.
pub fn highpass(rate: f64) -> Biquad {
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    }
}

/// Both stages for one channel (transposed direct form II).
#[derive(Clone)]
pub struct KFilter {
    s: Biquad,
    h: Biquad,
    z: [f64; 4],
}

impl KFilter {
    pub fn new(rate: f64) -> Self {
        Self { s: shelf(rate), h: highpass(rate), z: [0.0; 4] }
    }

    #[inline]
    pub fn run(&mut self, x: f64) -> f64 {
        let z = &mut self.z;
        let y = self.s.b[0] * x + z[0];
        z[0] = self.s.b[1] * x - self.s.a[0] * y + z[1];
        z[1] = self.s.b[2] * x - self.s.a[1] * y;
        let w = y + z[2];
        z[2] = -2.0 * y - self.h.a[0] * w + z[3];
        z[3] = y - self.h.a[1] * w;
        w
    }

    /// Clears values too small to matter; denormals make the loop many times slower.
    pub fn flush(&mut self) {
        for z in &mut self.z {
            if z.abs() < 1e-30 {
                *z = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproduces_the_printed_48k_table() {
        let s = shelf(48000.0);
        let h = highpass(48000.0);
        let got = [s.b[0], s.b[1], s.b[2], s.a[0], s.a[1], h.a[0], h.a[1]];
        let want = [
            1.53512485958697, -2.69169618940638, 1.19839281085285,
            -1.69065929318241, 0.73248077421585, -1.99004745483398, 0.99007225036621,
        ];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-8, "{g} vs {w}");
        }
    }
}
