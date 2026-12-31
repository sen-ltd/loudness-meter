import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { load, type Engine, type Source } from '../src/engine';
import { sample } from '../src/sample';

let engine: Engine;
beforeAll(async () => {
  engine = await load(readFileSync(new URL('../src/loudness.wasm', import.meta.url)));
});

const wavSource = (bytes: Uint8Array<ArrayBuffer>, piece = 65536): Source => ({
  kind: 'wav',
  async *chunks() {
    for (let i = 0; i < bytes.length; i += piece) yield bytes.subarray(i, i + piece);
  },
});
const join8 = (parts: Uint8Array[]) => new Uint8Array(Buffer.concat(parts));
const tone = (db: number, sec: number, channels = 2, rate = 48000): Source => ({
  kind: 'pcm',
  rate,
  channels: Array.from({ length: channels }, () =>
    Float32Array.from({ length: sec * rate }, (_, i) => 10 ** (db / 20) * Math.sin((2 * Math.PI * 1000 * i) / rate)),
  ),
});

describe('wasm engine', () => {
  it('reads -23 LUFS for the first EBU test tone', async () => {
    const r = await engine.measure(tone(-23, 20));
    expect(r.integrated).toBeCloseTo(-23, 1);
    expect(r.momentary.length).toBe(197);
    expect(r.short.length).toBe(171);
    expect(r).toMatchObject({ rate: 48000, channels: 2, seconds: 20, truncated: false });
  });

  it('adds 3 LU for mono on two speakers', async () => {
    const a = await engine.measure(tone(-20, 5, 1));
    const b = await engine.measure(tone(-20, 5, 1), true);
    expect(b.integrated - a.integrated).toBeCloseTo(3.0103, 3);
  });

  it('gain → WAV → measure lands on the target', async () => {
    const src: Source = { kind: 'pcm', ...sample() };
    const before = await engine.measure(src);
    const { parts, clipped } = await engine.encode(src, -20 - before.integrated);
    expect(clipped).toBe(0);
    const file = join8(parts);
    for (const piece of [1000, 1 << 20]) {
      const after = await engine.measure(wavSource(file, piece));
      expect(after.integrated).toBeCloseTo(-20, 3);
      expect(after.truePeak - before.truePeak).toBeCloseTo(-20 - before.integrated, 3);
      expect(after.seconds).toBe(before.seconds);
    }
  });

  it('reports clipping', async () => {
    expect((await engine.encode(tone(-6, 1), 12)).clipped).toBeGreaterThan(1000);
  });

  it('rejects files it cannot read, and still works afterwards', async () => {
    await expect(engine.measure(wavSource(new Uint8Array(100)))).rejects.toThrow('WAV ファイルではありません');
    await expect(engine.measure(wavSource(new Uint8Array(3)))).rejects.toThrow('音声データがありません');
    expect((await engine.measure(tone(-23, 1))).integrated).toBeCloseTo(-23, 1);
  });

  const cli = new URL('../core/target/release/loudness', import.meta.url).pathname;
  it.skipIf(!existsSync(cli))('gives the same numbers as the command line', async () => {
    const { parts } = await engine.encode({ kind: 'pcm', ...sample() }, 0);
    const file = join8(parts);
    const path = join(tmpdir(), `loudness-${process.pid}.wav`);
    writeFileSync(path, file);
    const native = JSON.parse(execFileSync(cli, ['--json', path], { encoding: 'utf8' }));
    const r = await engine.measure(wavSource(file));
    for (const k of ['integrated', 'range', 'truePeak', 'maxShort', 'maxMomentary'] as const) expect(r[k]).toBeCloseTo(native[k], 1);
  });
});
