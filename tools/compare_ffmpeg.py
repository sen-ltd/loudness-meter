"""Compares the CLI with ffmpeg's ebur128 filter on generated files.
usage: python3 tools/compare_ffmpeg.py   (needs ffmpeg and a release build of core/)"""
import json, math, pathlib, random, re, struct, subprocess, tempfile
from concurrent.futures import ProcessPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
CLI = ROOT / "core/target/release/loudness"

def write(path, rate, ch, seconds, seed):
    """Band-limited noise and tones whose level wanders, 16-bit."""
    r = random.Random(seed)
    segs = [(r.uniform(0.3, 6), 10 ** (r.uniform(-45, -3) / 20), r.uniform(60, 6000)) for _ in range(60)]
    out, lp, n, t = bytearray(), [0.0] * ch, 0, 0
    total = int(seconds * rate)
    seg, end = segs[0], segs[0][0] * rate
    k = 0
    while n < total:
        if n >= end:
            k += 1; seg = segs[k % len(segs)]; end += seg[0] * rate
        tone = math.sin(2 * math.pi * seg[2] * n / rate)
        for c in range(ch):
            lp[c] += 0.4 * (r.uniform(-1, 1) - lp[c])
            v = seg[1] * (0.5 * tone + 0.8 * lp[c])
            out += struct.pack("<h", max(-32768, min(32767, round(v * 32767))))
        n += 1
    hdr = b"RIFF" + struct.pack("<I", 36 + len(out)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, ch, rate, rate * ch * 2, ch * 2, 16) + b"data" + struct.pack("<I", len(out))
    path.write_bytes(hdr + out)

def cli(path):
    return json.loads(subprocess.run([CLI, "--json", path], capture_output=True, text=True, check=True).stdout)

def tech3342(short):
    """The MATLAB listing of Tech 3342, applied to a list of short-term values."""
    v = [x for x in short if x >= -70]
    gate = 10 * math.log10(sum(10 ** (x / 10) for x in v) / len(v)) - 20
    v = sorted(x for x in v if x >= gate)
    at = lambda q: v[math.floor((len(v) - 1) * q + 0.5)]
    return at(0.95) - at(0.10)

def ffmpeg(path):
    e = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", path, "-af", "ebur128=peak=true+sample:framelog=info", "-f", "null", "-"], capture_output=True, text=True).stderr
    short = [float(x) for x in re.findall(r" S:\s*(-?[\d.]+)", e)]
    s = e[e.rindex("Summary:"):]
    return [float(x) for x in (re.search(r"I:\s+(\S+)", s)[1], re.search(r"LRA:\s+(\S+)", s)[1], *re.findall(r"Peak:\s+(\S+)", s), tech3342(short))]

def one(job):
    d, i, rate, ch = job
    p = d / f"{i}-{rate}-{ch}.wav"
    write(p, rate, ch, 25, i)
    a = cli(p)
    theirs = ffmpeg(p)
    return p.name, [a["integrated"], a["range"], a["samplePeak"], a["truePeak"], a["range"]], theirs

if __name__ == "__main__":
  with tempfile.TemporaryDirectory() as d:
      d = pathlib.Path(d)
      jobs = [(d, i, rate, ch) for i, (rate, ch) in enumerate((r, c) for r in (48000, 44100, 32000, 22050, 96000) for c in (1, 2))]
      worst = [0.0] * 5
      with ProcessPoolExecutor(4) as ex:
          for name, a, b in ex.map(one, jobs):
              print(f"{name:14}", " ".join(f"{x:7.2f}/{y:6.1f}" for x, y in zip(a, b)))
              worst = [max(w, abs(x - y)) for w, x, y in zip(worst, a, b)]
  print("largest difference  I %.2f LU  LRA %.2f LU  sample peak %.2f dB  true peak %.2f dB  LRA recomputed from ffmpeg's short-term values %.2f LU" % tuple(worst))
  assert worst[0] <= 0.1 and worst[1] <= 1.0 and worst[2] <= 0.1 and worst[3] <= 0.4 and worst[4] <= 0.15
