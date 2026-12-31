import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { Report } from '../src/engine';
import { clock, num, signed } from '../src/format';
import { sniffRate } from '../src/samplerate';
import { judge, peakLimit, spotifyPlayback, TARGETS } from '../src/targets';

const report = (integrated: number, truePeak: number) => ({ integrated, truePeak }) as Report;
const target = (id: string) => TARGETS.find((t) => t.id === id)!;

describe('targets', () => {
  it('limits the gain by the true peak', () => {
    const v = judge(report(-24, -6), target('apple'));
    expect(v).toMatchObject({ ok: false, gain: 8, headroom: 5, safeGain: 5, loudnessOk: false, peakOk: true });
  });
  it('turns a loud file down in full', () => {
    expect(judge(report(-8, 0.5), target('apple')).safeGain).toBe(-8);
  });
  it('accepts the edges of the tolerance', () => {
    expect(judge(report(-17, -1), target('apple')).ok).toBe(true);
    expect(judge(report(-17.1, -1), target('apple')).ok).toBe(false);
    expect(judge(report(-16, -0.9), target('apple')).ok).toBe(false);
  });
  it('follows the examples on the Spotify page', () => {
    expect(spotifyPlayback(report(-20, -5))).toBe(-16);
    expect(spotifyPlayback(report(-9, 0))).toBe(-14);
    expect(spotifyPlayback(report(-20, 0))).toBe(-20); // no headroom: left alone
    expect(peakLimit(-9, target('spotify'))).toBe(-2);
    expect(peakLimit(-14, target('spotify'))).toBe(-1);
  });
});

describe('format', () => {
  it('numbers and times', () => {
    expect(num(-23.04)).toBe('−23.0');
    expect(num(-0.04)).toBe('0.0');
    expect(num(-Infinity)).toBe('−∞');
    expect(signed(3.21)).toBe('+3.2');
    expect(signed(0.01)).toBe('0.0');
    expect(clock(59.96, true)).toBe('1:00.0');
    expect(clock(3725)).toBe('1:02:05');
  });
});

const hasFfmpeg = spawnSync('ffmpeg', ['-version']).status === 0;
describe.skipIf(!hasFfmpeg)('sampling rate of files made by ffmpeg', () => {
  const cases: [string, number, string[]][] = [
    ['mp3', 44100, []], ['mp3', 48000, []], ['mp3', 22050, []], ['mp3', 11025, []],
    ['flac', 44100, []], ['flac', 96000, []],
    ['m4a', 44100, []], ['m4a', 48000, ['-movflags', '+faststart']],
    ['aac', 32000, []], ['opus', 48000, []],
  ];
  it.each(cases)('%s %i', (ext, rate, extra) => {
    const out = join(tmpdir(), `rate-${process.pid}-${rate}.${ext}`);
    execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', `sine=r=${rate}:d=1`, '-metadata', 'title=rate test', ...extra, out]);
    expect(sniffRate(readFileSync(out))).toBe(rate);
  });
  it('does not guess', () => {
    expect(sniffRate(new Uint8Array(5000))).toBeNull();
    expect(sniffRate(new Uint8Array(3))).toBeNull();
  });
});
