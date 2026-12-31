# loudness-meter

Measures how loud an audio file is (**LUFS**) and its **true peak**, compares it with the targets of broadcasters, Apple Podcasts and Spotify, and writes a level-adjusted WAV. The core is Rust without dependencies. It runs in the browser as a 53 KB WebAssembly module and on the command line.

Files are not uploaded: all processing happens in the page.

Demo: https://sen.ltd/portfolio/loudness-meter/ (the interface is in Japanese)

![screenshot](assets/screenshot.png)

## Command line

```sh
cargo install --path core

loudness *.wav
#    LUFS    LRA   max M   max S    dBTP  file
#   -16.0   13.5   -10.9   -12.6    -1.9  episode-12.wav

loudness --target apple *.wav    # exits with 1 if any file is off target
loudness --json episode.wav
ffmpeg -v error -i episode.mp3 -f wav - | loudness -
```

The command line reads WAV (PCM 8 to 32 bit, float, RF64). The browser also opens whatever it can decode itself: MP3, FLAC, AAC, Opus and so on.

## Targets

| | LUFS | true peak | source |
|---|---|---|---|
| Apple Podcasts | −16 ±1 | −1 dBTP | [Apple](https://podcasters.apple.com/support/audio-requirements) |
| Spotify | −14 | −1 dBTP (−2 for louder masters) | [Spotify](https://support.spotify.com/us/artists/article/loudness-normalization/) |
| TV in Japan, ARIB TR-B32 | −24 ±1 | −1 dBTP | [ITU-R BS.2434-0](https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BS.2434-2018-PDF-E.pdf), table 2 |
| Europe, EBU R 128 | −23 ±0.2 (live: ±1) | −1 dBTP | [EBU](https://tech.ebu.ch/docs/r/r128.pdf) |
| USA, ATSC A/85 | −24 ±2 | −2 dBTP | ITU-R BS.2434-0, table 2 |

The adjustment is plain gain. If the target cannot be reached without breaking the true-peak limit, the tool stops at the limit and says so; it does not compress or limit the sound.

## How it was checked

- The synthetic test signals of [EBU Tech 3341](https://tech.ebu.ch/docs/tech/tech3341.pdf) (cases 1–6, 9, 10, 12, 13, 15–23) and [Tech 3342](https://tech.ebu.ch/docs/tech/tech3342.pdf) (1–4), generated from their written descriptions. Cases 7 and 8 use recordings from the EBU download and were **not** run; 11 and 14 are for live meters.
- Ten generated files at five sampling rates against ffmpeg's `ebur128` filter (`tools/compare_ffmpeg.py`): integrated loudness within 0.05 LU, true peak within 0.16 dB, loudness range within 0.61 LU. Applying the MATLAB listing of Tech 3342 to ffmpeg's own short-term values gives this tool's loudness range within 0.07 LU.

This is not a certified meter.

## Development

```sh
npm install
npm run dev
npm test                                   # page and WebAssembly module
(cd core && cargo test)                    # measurement
npm run wasm                               # rebuild src/loudness.wasm after changing core/
```

`src/loudness.wasm` is committed, so the page builds without a Rust toolchain. Rebuilding it needs `rustup target add wasm32-unknown-unknown`.

As a library:

```rust
let mut m = loudness::Meter::new(48_000, 2);
m.push(&interleaved_samples);
let r = m.finish();
println!("{:.1} LUFS, {:.1} dBTP", r.integrated, r.true_peak);
```

## License

MIT

<!-- sen-publish:links -->
## Links

- 🌐 Demo: https://sen.ltd/portfolio/loudness-meter/
- 📝 記事: https://qiita.com/sen-ltd/items/b7fbd3beb3aa00076e1b
<!-- /sen-publish:links -->
