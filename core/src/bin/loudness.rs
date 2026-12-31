use loudness::{meter::Report, wav, Meter};
use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

const HELP: &str = "\
Measure WAV files (ITU-R BS.1770-4, EBU R 128).

usage: loudness [options] <file.wav>...      (use - for standard input)

  --target <name|LUFS>  check against a target; exits with 1 if any file is off
                        names: ebu, arib, atsc, apple, spotify
  --tolerance <LU>      allowed difference (default: from the target, or 1)
  --max-peak <dBTP>     highest true peak (default: from the target, or -1)
  --dual-mono           measure mono files as if played on two speakers (+3 LU)
  --json                one JSON object per line
";

/// name, LUFS, tolerance, dBTP
const TARGETS: [(&str, f64, f64, f64); 5] = [
    ("ebu", -23.0, 0.2, -1.0),
    ("arib", -24.0, 1.0, -1.0),
    ("atsc", -24.0, 2.0, -2.0),
    ("apple", -16.0, 1.0, -1.0),
    ("spotify", -14.0, 1.0, -1.0),
];

fn measure(path: &str, dual_mono: bool) -> Result<(Report, bool), Box<dyn std::error::Error>> {
    let mut input: Box<dyn Read> = if path == "-" { Box::new(io::stdin().lock()) } else { Box::new(File::open(path)?) };
    let mut stream = wav::WavStream::new();
    let mut meter: Option<Meter> = None;
    let mut buf = vec![0u8; 1 << 16];
    let mut samples = Vec::new();
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stream.push(&buf[..n], &mut samples)?;
        if let Some(f) = stream.format {
            meter
                .get_or_insert_with(|| {
                    let mut m = Meter::new(f.rate, f.channels as usize);
                    m.set_dual_mono(dual_mono);
                    m
                })
                .push(&samples);
        }
        samples.clear();
    }
    match meter {
        Some(m) if m.frames() > 0 => Ok((m.finish(), stream.truncated())),
        _ => Err(wav::Error::NoData.into()),
    }
}

fn number(x: f64) -> String {
    if x.is_finite() { format!("{x:.2}") } else { "null".into() }
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => o.extend(['\\', c]),
            c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("loudness: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let (mut files, mut json, mut dual) = (Vec::new(), false, false);
    let (mut target, mut tolerance, mut peak) = (None, None, None);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        let parse = |v: String| v.parse::<f64>().map_err(|_| format!("not a number: {v}"));
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(true);
            }
            "--json" => json = true,
            "--dual-mono" => dual = true,
            "--tolerance" => tolerance = Some(parse(value()?)?),
            "--max-peak" => peak = Some(parse(value()?)?),
            "--target" => {
                let v = value()?;
                target = Some(match TARGETS.iter().find(|t| t.0 == v) {
                    Some(t) => (t.1, t.2, t.3),
                    None => (parse(v)?, 1.0, -1.0),
                });
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n\n{HELP}")),
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        return Err(format!("no input file\n\n{HELP}"));
    }
    if target.is_none() && (tolerance.is_some() || peak.is_some()) {
        return Err("--tolerance and --max-peak need --target".into());
    }
    let mut all_ok = true;
    if !json {
        println!("{:>7} {:>6} {:>7} {:>7} {:>7}  {}", "LUFS", "LRA", "max M", "max S", "dBTP", "file");
    }
    for f in &files {
        let (r, truncated) = measure(f, dual).map_err(|e| format!("{f}: {e}"))?;
        if truncated {
            eprintln!("loudness: {f}: the file is shorter than its header says");
        }
        let ok = target.map(|(lufs, tol, max)| {
            (r.integrated - lufs).abs() <= tolerance.unwrap_or(tol) + 0.005 && r.true_peak <= peak.unwrap_or(max) + 0.005
        });
        all_ok &= ok.unwrap_or(true);
        if json {
            let pass = ok.map_or(String::new(), |o| format!(",\"pass\":{o}"));
            println!(
                "{{\"file\":{},\"seconds\":{:.3},\"rate\":{},\"channels\":{},\"integrated\":{},\"range\":{},\"maxMomentary\":{},\"maxShort\":{},\"truePeak\":{},\"samplePeak\":{}{pass}}}",
                quote(f), r.seconds(), r.rate, r.channels, number(r.integrated), number(r.range),
                number(r.max_momentary), number(r.max_short), number(r.true_peak), number(r.sample_peak)
            );
        } else {
            let mark = match ok { Some(true) => "ok   ", Some(false) => "FAIL ", None => "" };
            println!("{:>7.1} {:>6.1} {:>7.1} {:>7.1} {:>7.1}  {mark}{f}", r.integrated, r.range, r.max_momentary, r.max_short, r.true_peak);
        }
    }
    Ok(all_ok)
}
