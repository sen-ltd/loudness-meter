//! Plain C ABI for the browser; no binding generator. One session measures (and optionally
//! re-encodes) one file. All pointers come from `alloc` or from the session itself.

use crate::meter::Meter;
use crate::wav::{encode24, header24, Error, WavStream};

pub struct Session {
    wav: Option<WavStream>,
    meter: Option<Meter>,
    dual_mono: bool,
    /// Some(linear gain): encode instead of measuring.
    gain: Option<f64>,
    samples: Vec<f32>,
    out: Vec<u8>,
    result: Vec<f64>,
    rate: u32,
    channels: usize,
    count: u64,
    clipped: u64,
}

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut f64 {
    Box::into_raw(vec![0f64; n.div_ceil(8)].into_boxed_slice()) as *mut f64
}

/// # Safety
/// `p` and `n` must come from one `alloc` call.
#[no_mangle]
pub unsafe extern "C" fn dealloc(p: *mut f64, n: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n.div_ceil(8))));
}

/// rate = 0: the input is WAV bytes. Otherwise it is interleaved f32.
/// gain < 0: measure. Otherwise: apply the linear gain and encode.
#[no_mangle]
pub extern "C" fn open(rate: u32, channels: usize, dual_mono: u32, gain: f64) -> *mut Session {
    let mut s = Session {
        wav: (rate == 0).then(WavStream::new),
        meter: None,
        dual_mono: dual_mono != 0,
        gain: (gain >= 0.0).then_some(gain),
        samples: Vec::new(),
        out: Vec::new(),
        result: Vec::new(),
        rate: 0,
        channels: 0,
        count: 0,
        clipped: 0,
    };
    if rate != 0 {
        s.start(rate, channels);
    }
    Box::into_raw(Box::new(s))
}

impl Session {
    fn start(&mut self, rate: u32, channels: usize) {
        self.rate = rate;
        self.channels = channels;
        if self.gain.is_none() {
            let mut m = Meter::new(rate, channels);
            m.set_dual_mono(self.dual_mono);
            self.meter = Some(m);
        }
    }

    fn consume(&mut self) {
        self.count += self.samples.len() as u64;
        self.out.clear();
        if let Some(g) = self.gain {
            self.clipped += encode24(&self.samples, g, &mut self.out);
        } else if let Some(m) = &mut self.meter {
            m.push(&self.samples);
        }
        self.samples.clear();
    }
}

/// Returns 0, or a negative error code. `bytes` is the length in bytes for both input kinds.
/// # Safety
/// `s` must be open and `p` must hold `bytes` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn push(s: *mut Session, p: *const f64, bytes: usize) -> i32 {
    let s = &mut *s;
    if let Some(w) = &mut s.wav {
        let input = std::slice::from_raw_parts(p as *const u8, bytes);
        if let Err(e) = w.push(input, &mut s.samples) {
            return match e {
                Error::NotWav => -1,
                Error::Unsupported => -2,
                Error::BadHeader => -3,
                Error::NoData => -4,
            };
        }
        if s.rate == 0 {
            if let Some(f) = w.format {
                s.start(f.rate, f.channels as usize);
            }
        }
    } else {
        s.samples.extend_from_slice(std::slice::from_raw_parts(p as *const f32, bytes / 4));
    }
    s.consume();
    0
}

/// # Safety
/// `s` must be open.
#[no_mangle]
pub unsafe extern "C" fn out_ptr(s: *const Session) -> *const u8 {
    (*s).out.as_ptr()
}
/// # Safety
/// `s` must be open.
#[no_mangle]
pub unsafe extern "C" fn out_len(s: *const Session) -> usize {
    (*s).out.len()
}
/// # Safety
/// `s` must be open.
#[no_mangle]
pub unsafe extern "C" fn clipped(s: *const Session) -> f64 {
    (*s).clipped as f64
}

/// Writes the header for everything encoded so far into the output buffer.
/// # Safety
/// `s` must be open.
#[no_mangle]
pub unsafe extern "C" fn header(s: *mut Session) {
    let s = &mut *s;
    s.out = header24(s.rate, s.channels as u16, s.count / s.channels.max(1) as u64);
}

/// Ends the measurement. Layout: 13 numbers, then momentary[n], then short[m].
/// # Safety
/// `s` must be open and measuring.
#[no_mangle]
pub unsafe extern "C" fn finish(s: *mut Session) -> *const f64 {
    let s = &mut *s;
    s.result.clear();
    if let Some(m) = s.meter.take() {
        let truncated = s.wav.as_ref().is_some_and(|w| w.truncated());
        let r = m.finish();
        s.result.extend([
            r.integrated, r.range, r.max_momentary, r.max_short, r.true_peak, r.sample_peak,
            r.relative_gate, r.rate as f64, r.channels as f64, r.frames as f64, truncated as u32 as f64,
            r.momentary.len() as f64, r.short.len() as f64,
        ]);
        s.result.extend(r.momentary.iter().map(|&x| x as f64));
        s.result.extend(r.short.iter().map(|&x| x as f64));
    }
    s.result.as_ptr()
}
/// # Safety
/// `s` must be open.
#[no_mangle]
pub unsafe extern "C" fn result_len(s: *const Session) -> usize {
    (*s).result.len()
}

/// # Safety
/// `s` must come from `open` and is invalid afterwards.
#[no_mangle]
pub unsafe extern "C" fn close(s: *mut Session) {
    drop(Box::from_raw(s));
}
