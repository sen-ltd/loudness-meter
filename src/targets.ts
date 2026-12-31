import type { Report } from './engine';

export interface Target {
  id: string;
  name: string;
  lufs: number;
  /** Allowed distance in LU. Missing: the service changes playback volume instead of refusing. */
  tolerance?: number;
  /** Highest true peak in dBTP. */
  peak: number;
  source?: { title: string; url: string };
  note?: string;
}

const ITU = { title: 'ITU-R BS.2434-0 表 2', url: 'https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BS.2434-2018-PDF-E.pdf' };

export const TARGETS: Target[] = [
  {
    id: 'apple', name: 'Apple Podcasts', lufs: -16, tolerance: 1, peak: -1,
    source: { title: 'Apple: Audio requirements', url: 'https://podcasters.apple.com/support/audio-requirements' },
    note: '推奨値。',
  },
  {
    id: 'spotify', name: 'Spotify（音楽）', lufs: -14, peak: -1,
    source: { title: 'Spotify: Loudness normalization', url: 'https://support.spotify.com/us/artists/article/loudness-normalization/' },
    note: '基準から外れても、再生時に音量が変わるだけ。-14 より大きい音源は -2 dBTP 以下を推奨。',
  },
  {
    id: 'arib', name: '日本のテレビ放送（ARIB TR-B32）', lufs: -24, tolerance: 1, peak: -1, source: ITU,
  },
  {
    id: 'ebu', name: '欧州の放送（EBU R 128）', lufs: -23, tolerance: 0.2, peak: -1,
    source: { title: 'EBU R 128', url: 'https://tech.ebu.ch/docs/r/r128.pdf' },
    note: '±0.2 LU は測定誤差の分。生放送などでは ±1 LU まで。',
  },
  {
    id: 'atsc', name: '米国の放送（ATSC A/85）', lufs: -24, tolerance: 2, peak: -2, source: ITU,
  },
];

export interface Verdict {
  ok: boolean;
  /** Gain that reaches the target level. */
  gain: number;
  /** Largest gain that keeps the true peak under the limit. */
  headroom: number;
  /** Gain to apply: never pushes the peak over the limit. */
  safeGain: number;
  loudnessOk: boolean;
  peakOk: boolean;
}

export function judge(r: Report, t: Target): Verdict {
  const gain = t.lufs - r.integrated;
  // Spotify asks for 1 dB more room on masters above its own level.
  const limit = peakLimit(r.integrated, t);
  const headroom = t.peak - r.truePeak;
  const loudnessOk = Math.abs(gain) <= (t.tolerance ?? 1) + 0.005;
  const peakOk = r.truePeak <= limit + 0.005;
  return { ok: loudnessOk && peakOk, gain, headroom, safeGain: Math.min(gain, headroom), loudnessOk, peakOk };
}

export function peakLimit(lufs: number, t: Target): number {
  return t.id === 'spotify' && lufs > t.lufs + 0.005 ? -2 : t.peak;
}

/** Level at which Spotify plays the file ("Normal"): quiet files rise only as far as a -1 dBTP peak. */
export function spotifyPlayback(r: Report): number {
  const want = -14 - r.integrated;
  return r.integrated + (want <= 0 ? want : Math.max(0, Math.min(want, -1 - r.truePeak)));
}
