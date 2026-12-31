//! True peak with the 48-tap, 4-phase interpolator printed in BS.1770-4 Annex 2.

const TAPS: usize = 12;

const PHASES: [[f32; TAPS]; 4] = [
    [0.001708984375, 0.010986328125, -0.0196533203125, 0.033203125, -0.0594482421875, 0.1373291015625,
     0.9721679687500, -0.1022949218750, 0.0476074218750, -0.0266113281250, 0.0148925781250, -0.0083007812500],
    [-0.0291748046875, 0.0292968750000, -0.0517578125000, 0.0891113281250, -0.1665039062500, 0.4650878906250,
     0.7797851562500, -0.2003173828125, 0.1015625000000, -0.0582275390625, 0.0330810546875, -0.0189208984375],
    [-0.0189208984375, 0.0330810546875, -0.0582275390625, 0.1015625000000, -0.2003173828125, 0.7797851562500,
     0.4650878906250, -0.1665039062500, 0.0891113281250, -0.0517578125000, 0.0292968750000, -0.0291748046875],
    [-0.0083007812500, 0.0148925781250, -0.0266113281250, 0.0476074218750, -0.1022949218750, 0.9721679687500,
     0.1373291015625, -0.0594482421875, 0.0332031250000, -0.0196533203125, 0.0109863281250, 0.0017089843750],
];

/// Largest sum of |coefficient| over the phases: no output can exceed input peak times this.
fn max_growth() -> f32 {
    PHASES.iter().map(|p| p.iter().map(|c| c.abs()).sum::<f32>()).fold(0.0, f32::max)
}

const BLOCK: usize = 64;

/// One channel. Works on blocks of 64 samples and skips a block when even the worst case
/// could not beat the peak found so far.
pub struct TruePeak {
    phases: &'static [usize],
    /// The last TAPS-1 samples followed by the block being filled.
    buf: [f32; TAPS - 1 + BLOCK],
    n: usize,
    growth: f32,
    pub sample_peak: f32,
    peak: f32,
    pub blocks: u64,
    pub skipped: u64,
    pub skip: bool,
}

impl TruePeak {
    pub fn new(rate: u32) -> Self {
        // 4x below 96 kHz, 2x below 192 kHz, then none (BS.1770-4: higher rates need less).
        let phases: &'static [usize] = match rate {
            0..=95_999 => &[0, 1, 2, 3],
            96_000..=191_999 => &[0, 2],
            _ => &[],
        };
        Self {
            phases,
            buf: [0.0; TAPS - 1 + BLOCK],
            n: 0,
            growth: max_growth() * 1.0001,
            sample_peak: 0.0,
            peak: 0.0,
            blocks: 0,
            skipped: 0,
            skip: true,
        }
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buf[TAPS - 1 + self.n] = x;
        self.n += 1;
        if self.n == BLOCK {
            self.block(BLOCK);
        }
    }

    fn block(&mut self, len: usize) {
        let used = &self.buf[..TAPS - 1 + len];
        let input = used.iter().fold(0f32, |m, v| m.max(v.abs()));
        self.sample_peak = self.sample_peak.max(input);
        self.blocks += 1;
        if self.skip && input * self.growth <= self.peak.max(self.sample_peak) {
            self.skipped += 1;
        } else {
            for &p in self.phases {
                let h = &PHASES[p];
                for w in used.windows(TAPS) {
                    // Newest sample meets the first coefficient.
                    let mut y = 0f32;
                    for k in 0..TAPS {
                        y += h[k] * w[TAPS - 1 - k];
                    }
                    self.peak = self.peak.max(y.abs());
                }
            }
        }
        self.buf.copy_within(len..len + TAPS - 1, 0);
        self.n = 0;
    }

    /// Runs the filter tail and returns the linear peak, never below the sample peak.
    pub fn finish(&mut self) -> f32 {
        for _ in 0..TAPS {
            self.push(0.0);
        }
        if self.n > 0 {
            self.block(self.n);
        }
        self.peak.max(self.sample_peak)
    }
}
