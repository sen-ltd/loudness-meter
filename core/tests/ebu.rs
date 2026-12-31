//! The synthetic cases of EBU Tech 3341 (2023) table 1 and Tech 3342 table 1, built from
//! their written descriptions. Cases 7 and 8 (and 3342's 5 and 6) use recordings that only
//! come with the EBU download, so they are not covered here.

use loudness::{Meter, Report};
use std::f64::consts::PI;

const RATES: [u32; 5] = [48000, 44100, 96000, 32000, 22050];

fn db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}

/// 1 kHz tone made of (seconds, dBFS) parts, the same in every channel, times a gain per channel.
fn tones(rate: u32, gains: &[f64], parts: &[(f64, f64)]) -> Report {
    let mut m = Meter::new(rate, gains.len());
    let (mut n, mut t) = (0u64, 0.0);
    for &(sec, level) in parts {
        t += sec;
        let end = (t * rate as f64).round() as u64;
        while n < end {
            let x = db(level) * (2.0 * PI * 1000.0 * n as f64 / rate as f64).sin();
            for g in gains {
                m.push(&[(x * g) as f32]);
            }
            n += 1;
        }
    }
    m.finish()
}
const STEREO: [f64; 2] = [1.0, 1.0];
const SILENCE: f64 = -300.0;

#[track_caller]
fn near(got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol, "got {got:.3}, want {want} ±{tol}");
}

#[test]
fn case_1_to_5_integrated() {
    for rate in RATES {
        for level in [-23.0, -33.0] {
            let r = tones(rate, &STEREO, &[(20.0, level)]);
            near(r.integrated, level, 0.1);
            near(r.max_short, level, 0.1);
            near(r.max_momentary, level, 0.1);
        }
        let c3 = [(10.0, -36.0), (60.0, -23.0), (10.0, -36.0)];
        near(tones(rate, &STEREO, &c3).integrated, -23.0, 0.1);
        let c4 = [(10.0, -72.0), (10.0, -36.0), (60.0, -23.0), (10.0, -36.0), (10.0, -72.0)];
        near(tones(rate, &STEREO, &c4).integrated, -23.0, 0.1);
        let c5 = [(20.0, -26.0), (20.1, -20.0), (20.0, -26.0)];
        near(tones(rate, &STEREO, &c5).integrated, -23.0, 0.1);
    }
}

#[test]
fn case_6_surround() {
    let g = [-28.0, -28.0, -24.0, -30.0, -30.0].map(db);
    near(tones(48000, &g, &[(20.0, 0.0)]).integrated, -23.0, 0.1);
    // 5.1: whatever is in the LFE channel must not count.
    let g = [db(-28.0), db(-28.0), db(-24.0), 1.0, db(-30.0), db(-30.0)];
    near(tones(48000, &g, &[(20.0, 0.0)]).integrated, -23.0, 0.1);
}

#[test]
fn case_9_and_12_stay_constant() {
    for rate in RATES {
        let r = tones(rate, &STEREO, &[(1.34, -20.0), (1.66, -30.0)].repeat(5));
        r.short.iter().for_each(|&s| near(s as f64, -23.0, 0.1));
        let r = tones(rate, &STEREO, &[(0.18, -20.0), (0.22, -30.0)].repeat(25));
        r.momentary.iter().skip(6).for_each(|&m| near(m as f64, -23.0, 0.1));
    }
}

#[test]
fn case_10_max_short() {
    for i in 0..20 {
        let r = tones(48000, &STEREO, &[(i as f64 * 0.15, SILENCE), (3.0, -23.0), (1.0, SILENCE)]);
        near(r.max_short, -23.0, 0.1);
    }
}

#[test]
fn case_13_max_momentary() {
    for rate in RATES {
        for i in 0..20 {
            let r = tones(rate, &STEREO, &[(i as f64 * 0.02, SILENCE), (0.4, -23.0), (1.0, SILENCE)]);
            near(r.max_momentary, -23.0, 0.1);
        }
    }
}

/// Reading only every 100 ms, as the gating blocks do, is not enough for case 13.
#[test]
fn case_13_fails_with_100ms_steps() {
    let worst = (0..20)
        .map(|i| {
            let r = tones(48000, &STEREO, &[(i as f64 * 0.02, SILENCE), (0.4, -23.0), (1.0, SILENCE)]);
            r.momentary.iter().copied().fold(f32::MIN, f32::max) as f64
        })
        .fold(0.0, f64::min);
    println!("worst case-13 reading with 100 ms steps: {worst:.2}");
    assert!(worst < -23.4 && worst > -23.7, "{worst}");
}

/// fs/div tone with a phase, 10 ms fades.
fn peak_tone(rate: u32, div: f64, amp: f64, phase: f64) -> f64 {
    let n = rate as usize / 2;
    let fade = rate as f64 * 0.01;
    let mut m = Meter::new(rate, 2);
    for i in 0..n {
        let env = (i as f64 / fade).min((n - i) as f64 / fade).min(1.0);
        let x = env * amp * (2.0 * PI * i as f64 / div + phase.to_radians()).sin();
        m.push(&[x as f32; 2]);
    }
    m.finish().true_peak
}

#[track_caller]
fn peak_ok(got: f64, want: f64) {
    println!("true peak {got:.3} (want {want})");
    assert!(got <= want + 0.2 && got >= want - 0.4, "got {got:.3}, want {want} +0.2/-0.4");
}

#[test]
fn case_15_to_19_true_peak() {
    for (div, amp, phase, want) in
        [(4.0, 0.5, 0.0, -6.0), (4.0, 0.5, 45.0, -6.0), (6.0, 0.5, 60.0, -6.0), (8.0, 0.5, 67.5, -6.0), (4.0, 1.41, 45.0, 3.0)]
    {
        peak_ok(peak_tone(48000, div, amp, phase), want);
        peak_ok(peak_tone(44100, div, amp, phase), want);
    }
}

#[test]
fn case_20_to_23_true_peak_between_samples() {
    // Built at 192 kHz: fs/6 at 0.5, one period of fs/4 at 1.0, fs/6 again; then low pass and take 1 of 4.
    let fs4 = 192_000.0;
    let (slow, fast) = (48000.0 / 6.0, 48000.0 / 4.0);
    let lead = (fs4 / slow) as usize * 400; // whole periods, so the phase is continuous
    let period = (fs4 / fast) as usize;
    let total = lead * 2 + period;
    let x: Vec<f64> = (0..total)
        .map(|i| {
            let env = (i as f64 / 1920.0).min((total - i) as f64 / 1920.0).min(1.0);
            if (lead..lead + period).contains(&i) {
                (2.0 * PI * fast * (i - lead) as f64 / fs4).sin()
            } else {
                let k = if i < lead { i } else { i - lead - period };
                env * 0.5 * (2.0 * PI * slow * k as f64 / fs4).sin()
            }
        })
        .collect();
    let half = 256i64;
    let h: Vec<f64> = (-half..=half)
        .map(|k| {
            let t = k as f64 / 4.0;
            let sinc = if k == 0 { 1.0 } else { (PI * t).sin() / (PI * t) };
            sinc / 4.0 * (0.5 + 0.5 * (PI * k as f64 / half as f64).cos())
        })
        .collect();
    for offset in 0..4usize {
        let mut m = Meter::new(48000, 1);
        for i in (offset..total).step_by(4) {
            let y: f64 = h.iter().enumerate()
                .filter_map(|(j, c)| x.get((i as i64 + j as i64 - half) as usize).map(|v| v * c))
                .sum();
            m.push(&[y as f32]);
        }
        peak_ok(m.finish().true_peak, 0.0);
    }
}

#[test]
fn tech_3342_loudness_range() {
    for (levels, want) in [
        (vec![-20.0, -30.0], 10.0),
        (vec![-20.0, -15.0], 5.0),
        (vec![-40.0, -20.0], 20.0),
        (vec![-50.0, -35.0, -20.0, -35.0, -50.0], 15.0),
    ] {
        let parts: Vec<_> = levels.iter().map(|&l| (20.0, l)).collect();
        near(tones(48000, &STEREO, &parts).range, want, 1.0);
        near(tones(48000, &STEREO, &parts.repeat(2)).range, want, 1.0);
    }
}
