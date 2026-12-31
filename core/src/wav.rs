//! Streaming WAV reader. Bytes go in, in pieces of any size; interleaved f32 samples come out.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    U8,
    I16,
    I24,
    I32,
    F32,
    F64,
}

impl Kind {
    pub fn bytes(self) -> usize {
        match self {
            Kind::U8 => 1,
            Kind::I16 => 2,
            Kind::I24 => 3,
            Kind::I32 | Kind::F32 => 4,
            Kind::F64 => 8,
        }
    }

    fn decode(self, b: &[u8], out: &mut Vec<f32>) {
        let n = self.bytes();
        let it = b.chunks_exact(n);
        match self {
            Kind::U8 => out.extend(it.map(|b| (b[0] as f32 - 128.0) / 128.0)),
            Kind::I16 => out.extend(it.map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)),
            Kind::I24 => out.extend(it.map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)),
            Kind::I32 => out.extend(it.map(|b| (i32::from_le_bytes(b.try_into().unwrap()) as f64 / 2_147_483_648.0) as f32)),
            Kind::F32 => out.extend(it.map(|b| f32::from_le_bytes(b.try_into().unwrap()))),
            Kind::F64 => out.extend(it.map(|b| f64::from_le_bytes(b.try_into().unwrap()) as f32)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub kind: Kind,
    pub channels: u16,
    pub rate: u32,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Error {
    NotWav,
    Unsupported,
    BadHeader,
    NoData,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Error::NotWav => "not a WAV file",
            Error::Unsupported => "unsupported WAV encoding (PCM 8/16/24/32-bit and float only)",
            Error::BadHeader => "broken WAV header",
            Error::NoData => "no audio data",
        })
    }
}
impl std::error::Error for Error {}

enum State {
    Riff,
    Chunk,
    Skip(u64),
    Data(u64),
}

pub struct WavStream {
    state: State,
    pending: Vec<u8>,
    ds64: Option<u64>,
    pub format: Option<Format>,
}

impl Default for WavStream {
    fn default() -> Self {
        Self::new()
    }
}

impl WavStream {
    pub fn new() -> Self {
        Self { state: State::Riff, pending: Vec::new(), ds64: None, format: None }
    }

    /// True while bytes that belong to the data chunk are still expected.
    pub fn truncated(&self) -> bool {
        matches!(self.state, State::Data(n) if n > 0 && n != u64::MAX)
    }

    pub fn push(&mut self, input: &[u8], out: &mut Vec<f32>) -> Result<(), Error> {
        self.pending.extend_from_slice(input);
        let mut at = 0;
        let result = self.advance(&mut at, out);
        self.pending.drain(..at);
        result
    }

    fn advance(&mut self, at: &mut usize, out: &mut Vec<f32>) -> Result<(), Error> {
        loop {
            let buf = &self.pending[*at..];
            match self.state {
                State::Riff => {
                    if buf.len() < 12 {
                        return Ok(());
                    }
                    if !matches!(&buf[..4], b"RIFF" | b"RF64" | b"BW64") || &buf[8..12] != b"WAVE" {
                        return Err(Error::NotWav);
                    }
                    *at += 12;
                    self.state = State::Chunk;
                }
                State::Chunk => {
                    if buf.len() < 8 {
                        return Ok(());
                    }
                    let id: [u8; 4] = buf[..4].try_into().unwrap();
                    let size = u32::from_le_bytes(buf[4..8].try_into().unwrap());
                    match &id {
                        b"fmt " | b"ds64" => {
                            // Both are tiny; a huge size means a broken file, not a long wait.
                            if !(16..=4096).contains(&size) {
                                return Err(Error::BadHeader);
                            }
                            let whole = 8 + size as usize + (size as usize & 1);
                            if buf.len() < whole {
                                return Ok(());
                            }
                            let body = &buf[8..8 + size as usize];
                            if &id == b"fmt " {
                                self.format = Some(parse_format(body)?);
                            } else {
                                self.ds64 = Some(u64::from_le_bytes(body[8..16].try_into().unwrap()));
                            }
                            *at += whole;
                        }
                        b"data" => {
                            if self.format.is_none() {
                                return Err(Error::BadHeader);
                            }
                            // Encoders writing to a pipe leave 0 or 0xFFFFFFFF: read to the end.
                            let n = match (size, self.ds64) {
                                (u32::MAX, Some(n)) if n > 0 => n,
                                (0 | u32::MAX, _) => u64::MAX,
                                (n, _) => n as u64,
                            };
                            *at += 8;
                            self.state = State::Data(n);
                        }
                        _ => {
                            *at += 8;
                            self.state = State::Skip(size as u64 + (size as u64 & 1));
                        }
                    }
                }
                State::Skip(n) => {
                    let take = n.min(buf.len() as u64);
                    *at += take as usize;
                    self.state = if take == n { State::Chunk } else { State::Skip(n - take) };
                    if take < n {
                        return Ok(());
                    }
                }
                State::Data(left) => {
                    let kind = self.format.unwrap().kind;
                    let unit = kind.bytes();
                    let avail = left.min(buf.len() as u64) as usize;
                    let take = avail - avail % unit;
                    kind.decode(&buf[..take], out);
                    *at += take;
                    let left = if left == u64::MAX { left } else { left - take as u64 };
                    self.state = State::Data(left);
                    if left < unit as u64 {
                        // Anything after the audio (tags, padding) is not needed.
                        *at = self.pending.len();
                        self.state = State::Data(0);
                    }
                    return Ok(());
                }
            }
        }
    }
}

fn parse_format(b: &[u8]) -> Result<Format, Error> {
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let mut tag = u16_at(0);
    let channels = u16_at(2);
    let rate = u32::from_le_bytes(b[4..8].try_into().unwrap());
    let bits = u16_at(14);
    if tag == 0xFFFE {
        if b.len() < 26 {
            return Err(Error::BadHeader);
        }
        tag = u16_at(24);
    }
    let kind = match (tag, bits) {
        (1, 8) => Kind::U8,
        (1, 16) => Kind::I16,
        (1, 24) => Kind::I24,
        (1, 32) => Kind::I32,
        (3, 32) => Kind::F32,
        (3, 64) => Kind::F64,
        _ => return Err(Error::Unsupported),
    };
    if channels == 0 || channels > 32 || !(4_000..=768_000).contains(&rate) {
        return Err(Error::BadHeader);
    }
    if u16_at(12) as usize != kind.bytes() * channels as usize {
        return Err(Error::Unsupported);
    }
    Ok(Format { kind, channels, rate })
}

/// Header for 24-bit PCM. `frames` may be patched later by writing the header again.
pub fn header24(rate: u32, channels: u16, frames: u64) -> Vec<u8> {
    let align = channels as u32 * 3;
    let data = (frames * align as u64).min(u32::MAX as u64 - 100) as u32;
    let extensible = channels > 2;
    let fmt = if extensible { 40u32 } else { 16 };
    let mut h = Vec::with_capacity(68);
    h.extend(b"RIFF");
    h.extend((4 + 8 + fmt + 8 + data + (data & 1)).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(fmt.to_le_bytes());
    h.extend((if extensible { 0xFFFEu16 } else { 1 }).to_le_bytes());
    h.extend(channels.to_le_bytes());
    h.extend(rate.to_le_bytes());
    h.extend((rate * align).to_le_bytes());
    h.extend((align as u16).to_le_bytes());
    h.extend(24u16.to_le_bytes());
    if extensible {
        let mask: u32 = match channels {
            3 => 0x7,
            4 => 0x33,
            5 => 0x37,
            6 => 0x3F,
            8 => 0x63F,
            _ => 0,
        };
        h.extend(22u16.to_le_bytes());
        h.extend(24u16.to_le_bytes());
        h.extend(mask.to_le_bytes());
        h.extend([1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    }
    h.extend(b"data");
    h.extend(data.to_le_bytes());
    h
}

/// Applies a gain and writes 24-bit PCM. Returns how many samples had to be clipped.
pub fn encode24(samples: &[f32], gain: f64, out: &mut Vec<u8>) -> u64 {
    let mut clipped = 0;
    for &x in samples {
        let v = (x as f64 * gain * 8_388_608.0).round();
        let c = v.clamp(-8_388_608.0, 8_388_607.0);
        clipped += (v != c) as u64;
        out.extend_from_slice(&(c as i32).to_le_bytes()[..3]);
    }
    clipped
}
