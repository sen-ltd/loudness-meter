use loudness::meter::to_db;
use loudness::wav::{encode24, header24, Error, WavStream};
use loudness::{Meter, Report};

/// Small deterministic noise source.
fn noise(n: usize, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|i| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let swell = 0.1 + 0.4 * (i as f32 / 40000.0).sin().abs();
            (s as f32 / u32::MAX as f32 - 0.5) * 2.0 * swell
        })
        .collect()
}

fn run(rate: u32, ch: usize, x: &[f32], piece: usize) -> Report {
    let mut m = Meter::new(rate, ch);
    x.chunks(piece).for_each(|c| m.push(c));
    m.finish()
}

#[test]
fn result_does_not_depend_on_piece_size() {
    let x = noise(48000 * 8, 7);
    let a = run(48000, 2, &x, usize::MAX);
    for piece in [1, 7, 4096] {
        let b = run(48000, 2, &x, piece);
        assert_eq!((a.integrated, a.range, a.true_peak), (b.integrated, b.range, b.true_peak));
        assert_eq!(a.short, b.short);
    }
}

#[test]
fn skipping_blocks_never_changes_the_peak() {
    let mut saved = 0.0;
    for seed in 1..=20 {
        let x = noise(100_000, seed);
        let peak = |skip: bool| {
            let mut m = Meter::new(48000, 1);
            m.peaks[0].skip = skip;
            m.push(&x);
            let share = m.peaks[0].skipped as f64 / m.peaks[0].blocks as f64;
            (m.finish().true_peak, share)
        };
        let (fast, share) = peak(true);
        assert_eq!(fast, peak(false).0);
        saved += share / 20.0;
    }
    println!("blocks skipped: {:.0}%", saved * 100.0);
    assert!(saved > 0.0); // otherwise this test compares nothing
}

#[test]
fn gain_moves_every_level_by_the_same_amount() {
    let x = noise(48000 * 8, 3);
    let y: Vec<f32> = x.iter().map(|v| v * 0.5).collect();
    let (a, b) = (run(48000, 2, &x, 999), run(48000, 2, &y, 999));
    let d = to_db(0.5);
    assert!((b.integrated - a.integrated - d).abs() < 1e-6);
    assert!((b.true_peak - a.true_peak - d).abs() < 1e-4);
    assert!((b.range - a.range).abs() < 1e-6);
}

#[test]
fn mono_reads_3_lu_lower_than_two_speakers() {
    let x = noise(48000 * 5, 5);
    let stereo: Vec<f32> = x.iter().flat_map(|&v| [v, v]).collect();
    let mono = run(48000, 1, &x, 999).integrated;
    let mut m = Meter::new(48000, 1);
    m.set_dual_mono(true);
    m.push(&x);
    let dual = m.finish().integrated;
    assert!((dual - mono - 3.0103).abs() < 1e-3);
    assert!((dual - run(48000, 2, &stereo, 999).integrated).abs() < 1e-9);
}

#[test]
fn silence_short_and_broken_input() {
    let r = run(48000, 2, &vec![0.0; 96000 * 4], 999);
    assert_eq!(r.integrated, f64::NEG_INFINITY);
    assert_eq!(r.range, 0.0);
    let r = run(48000, 1, &noise(4800, 1), 999); // 0.1 s: shorter than one window
    assert_eq!(r.integrated, f64::NEG_INFINITY);
    assert!(r.true_peak.is_finite());
    let mut x = noise(48000 * 4, 1);
    x[1000] = f32::NAN;
    assert!(run(48000, 1, &x, 999).integrated.is_finite());
}

fn wav(tag: u16, bits: u16, ch: u16, data: &[u8], size: u32) -> Vec<u8> {
    let align = ch * bits / 8;
    let mut v = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec(); // odd chunk with padding
    v.extend(tag.to_le_bytes());
    v.extend(ch.to_le_bytes());
    v.extend(48000u32.to_le_bytes());
    v.extend((48000 * align as u32).to_le_bytes());
    v.extend(align.to_le_bytes());
    v.extend(bits.to_le_bytes());
    v.extend(b"data");
    v.extend(size.to_le_bytes());
    v.extend(data);
    v
}

fn read(bytes: &[u8], piece: usize) -> Result<Vec<f32>, Error> {
    let (mut s, mut out) = (WavStream::new(), Vec::new());
    for c in bytes.chunks(piece) {
        s.push(c, &mut out)?;
    }
    Ok(out)
}

#[test]
fn wav_encodings() {
    let want = [0.5f32, -0.25, -1.0];
    let bytes = |f: &dyn Fn(f32) -> Vec<u8>| want.iter().flat_map(|&v| f(v)).collect::<Vec<u8>>();
    let cases = [
        (1, 8, bytes(&|v| vec![(v * 128.0 + 128.0) as u8])),
        (1, 16, bytes(&|v| ((v * 32768.0) as i16).to_le_bytes().to_vec())),
        (1, 24, bytes(&|v| ((v * 8388608.0) as i32).to_le_bytes()[..3].to_vec())),
        (1, 32, bytes(&|v| ((v * 2147483648.0) as i32).to_le_bytes().to_vec())),
        (3, 32, bytes(&|v| v.to_le_bytes().to_vec())),
        (3, 64, bytes(&|v| (v as f64).to_le_bytes().to_vec())),
    ];
    for (tag, bits, data) in cases {
        let mut file = wav(tag, bits, 1, &data, data.len() as u32);
        file.extend(b"id3 junk after the audio");
        for piece in [1, 5, 1000] {
            assert_eq!(read(&file, piece).unwrap(), want, "{tag}/{bits} in pieces of {piece}");
        }
        // A size of 0 or 0xFFFFFFFF comes from encoders that write to a pipe.
        for size in [0, u32::MAX] {
            assert_eq!(read(&wav(tag, bits, 1, &data, size), 1000).unwrap(), want);
        }
    }
}

#[test]
fn wav_errors() {
    assert_eq!(read(b"ID3\x04 this is an mp3 file", 100), Err(Error::NotWav));
    assert_eq!(read(&wav(0x11, 4, 1, &[0; 8], 8), 100), Err(Error::Unsupported));
    assert_eq!(read(&wav(1, 16, 0, &[0; 8], 8), 100), Err(Error::BadHeader));
    let mut s = WavStream::new();
    s.push(&wav(1, 16, 1, &[0; 8], 800), &mut Vec::new()).unwrap();
    assert!(s.truncated());
}

#[test]
fn encode_and_read_back() {
    for ch in [1u16, 2, 6] {
        let x = noise(600, 9);
        let mut file = header24(48000, ch, 600 / ch as u64);
        assert_eq!(encode24(&x, 0.5, &mut file), 0);
        let y = read(&file, 100).unwrap();
        assert_eq!(y.len(), 600);
        assert!(x.iter().zip(&y).all(|(a, b)| (a * 0.5 - b).abs() < 1.0 / 8388608.0));
    }
    assert_eq!(encode24(&[0.9, -0.9, 0.1], 2.0, &mut Vec::new()), 2);
}
