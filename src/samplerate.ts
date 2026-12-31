/**
 * Finds the sampling rate of an encoded file. decodeAudioData converts everything to the rate of
 * its context, so the context has to be made at the rate of the file or the peaks change.
 */
export function sniffRate(b: Uint8Array): number | null {
  const tag = (i: number, s: string) => [...s].every((c, k) => b[i + k] === c.charCodeAt(0));
  const be32 = (i: number) => ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]) >>> 0;
  let at = 0;
  if (tag(0, 'ID3')) {
    // ID3v2 size: four 7-bit bytes, plus 10 for the header and 10 more if there is a footer.
    at = 10 + ((b[6] << 21) | (b[7] << 14) | (b[8] << 7) | b[9]) + (b[5] & 0x10 ? 10 : 0);
  }
  if (tag(at, 'fLaC')) return (b[at + 18] << 12) | (b[at + 19] << 4) | (b[at + 20] >> 4);
  if (tag(0, 'OggS')) {
    const p = 27 + b[26];
    if (tag(p, 'OpusHead')) return 48000;
    if (tag(p + 1, 'vorbis')) return (b[p + 12] | (b[p + 13] << 8) | (b[p + 14] << 16) | (b[p + 15] << 24)) >>> 0;
    return null;
  }
  if (tag(4, 'ftyp')) return mp4Rate(b, be32, tag);
  for (let i = at; i + 4 < Math.min(b.length, at + 8192); i++) {
    if (b[i] !== 0xff || (b[i + 1] & 0xe0) !== 0xe0) continue;
    const version = (b[i + 1] >> 3) & 3; // 0: 2.5, 2: 2, 3: 1
    const layer = (b[i + 1] >> 1) & 3;
    if (layer === 0 && (b[i + 1] & 0xf0) === 0xf0) {
      // ADTS AAC
      return [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350][(b[i + 2] >> 2) & 15] ?? null;
    }
    const r = (b[i + 2] >> 2) & 3;
    const bitrate = b[i + 2] >> 4;
    if (version === 1 || layer === 0 || r === 3 || bitrate === 0 || bitrate === 15) continue;
    return [44100, 48000, 32000][r] / (version === 3 ? 1 : version === 2 ? 2 : 4);
  }
  return null;
}

/** Reads the time scale of the first sound track, which is the sampling rate for audio. */
function mp4Rate(b: Uint8Array, be32: (i: number) => number, tag: (i: number, s: string) => boolean): number | null {
  const walk = (from: number, to: number, path: string[]): [number, number][] => {
    const found: [number, number][] = [];
    for (let i = from; i + 8 <= to; ) {
      let size = be32(i);
      let head = 8;
      if (size === 1) {
        size = be32(i + 8) * 2 ** 32 + be32(i + 12);
        head = 16;
      } else if (size === 0) size = to - i;
      if (size < head) break;
      const end = Math.min(i + size, to);
      if (tag(i + 4, path[0])) {
        if (path.length === 1) found.push([i + head, end]);
        else found.push(...walk(i + head, end, path.slice(1)));
      }
      i += size;
    }
    return found;
  };
  for (const [from, to] of walk(0, b.length, ['moov', 'trak', 'mdia'])) {
    const hdlr = walk(from, to, ['hdlr'])[0];
    const mdhd = walk(from, to, ['mdhd'])[0];
    if (hdlr && mdhd && tag(hdlr[0] + 8, 'soun')) return be32(mdhd[0] + (b[mdhd[0]] === 1 ? 20 : 12));
  }
  return null;
}
