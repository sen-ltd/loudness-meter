//! Momentary, short-term, integrated loudness and loudness range.

use crate::filter::KFilter;
use crate::truepeak::TruePeak;

const ABS_GATE: f64 = -70.0;
/// Energies are stored per 10 ms so the maximum momentary value does not depend on where a
/// sound happens to start (Tech 3341 cases 10 and 13). Gating still steps by 100 ms.
const CELLS_PER_SEC: u64 = 100;
const STEP: usize = 10;
const MOMENTARY: usize = 40;
const SHORT: usize = 300;

pub fn to_lufs(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.log10()
}
fn to_energy(lufs: f64) -> f64 {
    10f64.powf((lufs + 0.691) / 10.0)
}
pub fn to_db(x: f64) -> f64 {
    20.0 * x.log10()
}

/// Channel weights by count, in WAV order (L R C LFE ...). LFE is left out of the measurement.
pub fn weights(channels: usize) -> Vec<f64> {
    match channels {
        4 => vec![1.0, 1.0, 1.41, 1.41],
        5 => vec![1.0, 1.0, 1.0, 1.41, 1.41],
        6 => vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41],
        // 7.1: back pair is at 135 degrees (weight 1), side pair at 90 degrees (1.41)
        8 => vec![1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.41, 1.41],
        n => vec![1.0; n],
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub rate: u32,
    pub channels: usize,
    pub frames: u64,
    /// -inf when nothing passes the gate.
    pub integrated: f64,
    pub range: f64,
    pub max_momentary: f64,
    pub max_short: f64,
    pub true_peak: f64,
    pub sample_peak: f64,
    pub relative_gate: f64,
    /// Every 100 ms. The value at index i covers the window that ends at (i + 1) * 100 ms.
    pub momentary: Vec<f32>,
    pub short: Vec<f32>,
}

impl Report {
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }
}

pub struct Meter {
    rate: u32,
    weight: Vec<f64>,
    filters: Vec<KFilter>,
    pub peaks: Vec<TruePeak>,
    frames: u64,
    cell_end: u64,
    cell_start: u64,
    acc: f64,
    /// Weighted mean square of each 10 ms cell.
    cells: Vec<f64>,
    ch: usize,
}

impl Meter {
    pub fn new(rate: u32, channels: usize) -> Self {
        let mut m = Self {
            rate,
            weight: weights(channels),
            filters: vec![KFilter::new(rate as f64); channels],
            peaks: (0..channels).map(|_| TruePeak::new(rate)).collect(),
            frames: 0,
            cell_end: 0,
            cell_start: 0,
            acc: 0.0,
            cells: Vec::new(),
            ch: 0,
        };
        m.cell_end = m.boundary(1);
        m
    }

    /// Counts a mono file twice, as when it plays on two speakers: +3.01 LU.
    pub fn set_dual_mono(&mut self, on: bool) {
        if self.weight.len() == 1 {
            self.weight[0] = if on { 2.0 } else { 1.0 };
        }
    }

    /// Sample index where cell k ends. Rounded from the exact time, so 22,050 Hz and
    /// 11,025 Hz do not drift.
    fn boundary(&self, k: u64) -> u64 {
        (k * self.rate as u64 + CELLS_PER_SEC / 2) / CELLS_PER_SEC
    }

    /// Interleaved samples; may stop in the middle of a frame.
    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            let c = self.ch;
            // A NaN would poison the filter for the rest of the file.
            let x = if x.is_finite() { x } else { 0.0 };
            self.peaks[c].push(x);
            if self.weight[c] != 0.0 {
                let y = self.filters[c].run(x as f64);
                self.acc += self.weight[c] * y * y;
            }
            self.ch += 1;
            if self.ch == self.weight.len() {
                self.ch = 0;
                self.frames += 1;
                if self.frames == self.cell_end {
                    self.close_cell();
                }
            }
        }
    }

    fn close_cell(&mut self) {
        self.cells.push(self.acc / (self.cell_end - self.cell_start) as f64);
        self.acc = 0.0;
        self.cell_start = self.cell_end;
        self.cell_end = self.boundary(self.cells.len() as u64 + 1);
        self.filters.iter_mut().for_each(KFilter::flush);
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn finish(mut self) -> Report {
        let max_of = |v: &[f64]| to_lufs(v.iter().copied().fold(0.0, f64::max));
        let m = windows(&self.cells, MOMENTARY);
        let s = windows(&self.cells, SHORT);
        let gating: Vec<f64> = m.iter().copied().step_by(STEP).collect();
        let (integrated, relative_gate) = integrated(&gating);
        let short_steps: Vec<f64> = s.iter().copied().step_by(STEP).collect();
        let peak = self.peaks.iter_mut().map(|p| p.finish()).fold(0f32, f32::max);
        let sample = self.peaks.iter().map(|p| p.sample_peak).fold(0f32, f32::max);
        Report {
            rate: self.rate,
            channels: self.weight.len(),
            frames: self.frames,
            integrated,
            range: loudness_range(&short_steps),
            max_momentary: max_of(&m),
            max_short: max_of(&s),
            true_peak: to_db(peak as f64),
            sample_peak: to_db(sample as f64),
            relative_gate,
            momentary: gating.iter().map(|&e| to_lufs(e) as f32).collect(),
            short: short_steps.iter().map(|&e| to_lufs(e) as f32).collect(),
        }
    }
}

/// Mean of every run of `len` cells.
fn windows(cells: &[f64], len: usize) -> Vec<f64> {
    cells.windows(len).map(|w| w.iter().sum::<f64>() / len as f64).collect()
}

fn mean_above(v: &[f64], gate: f64) -> Option<f64> {
    let (sum, n) = v.iter().filter(|&&e| e > gate).fold((0.0, 0u64), |(s, n), e| (s + e, n + 1));
    (n > 0).then(|| sum / n as f64)
}

/// Two-stage gate of BS.1770: -70 LUFS, then 10 LU below what is left.
fn integrated(blocks: &[f64]) -> (f64, f64) {
    let abs = to_energy(ABS_GATE);
    let Some(first) = mean_above(blocks, abs) else {
        return (f64::NEG_INFINITY, f64::NEG_INFINITY);
    };
    let gate = (first / 10.0).max(abs);
    let level = mean_above(blocks, gate).map_or(f64::NEG_INFINITY, to_lufs);
    (level, to_lufs(gate))
}

/// Tech 3342: 10th to 95th percentile of short-term loudness above a -20 LU gate.
fn loudness_range(short: &[f64]) -> f64 {
    let abs = to_energy(ABS_GATE);
    let mut v: Vec<f64> = short.iter().copied().filter(|&e| e >= abs).collect();
    if v.is_empty() {
        return 0.0;
    }
    let gate = v.iter().sum::<f64>() / v.len() as f64 / 100.0;
    v.retain(|&e| e >= gate);
    v.sort_by(f64::total_cmp);
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    to_lufs(at(0.95)) - to_lufs(at(0.10))
}
