/** Thin wrapper around the C ABI in core/src/wasm.rs. Runs in the worker and in Node tests. */

export interface Report {
  integrated: number;
  range: number;
  maxMomentary: number;
  maxShort: number;
  truePeak: number;
  samplePeak: number;
  gate: number;
  rate: number;
  channels: number;
  seconds: number;
  truncated: boolean;
  /** One value per 100 ms; index 0 is the window that ends at 0.4 s. */
  momentary: Float32Array;
  /** One value per 100 ms; index 0 is the window that ends at 3 s. */
  short: Float32Array;
}

export type Source =
  | { kind: 'wav'; chunks: () => AsyncIterable<Uint8Array<ArrayBuffer>> }
  | { kind: 'pcm'; rate: number; channels: Float32Array[] };

interface Exports {
  memory: WebAssembly.Memory;
  alloc(n: number): number;
  dealloc(p: number, n: number): void;
  open(rate: number, channels: number, dualMono: number, gain: number): number;
  push(s: number, p: number, bytes: number): number;
  finish(s: number): number;
  result_len(s: number): number;
  out_ptr(s: number): number;
  out_len(s: number): number;
  header(s: number): void;
  clipped(s: number): number;
  close(s: number): void;
}

const ERRORS: Record<number, string> = {
  [-1]: 'WAV ファイルではありません。',
  [-2]: '対応していない WAV の形式です（対応: PCM 8〜32 ビット、浮動小数点）。',
  [-3]: 'WAV のヘッダーが壊れています。',
};

const CHUNK = 1 << 18;

export async function load(wasm: BufferSource): Promise<Engine> {
  const { instance } = await WebAssembly.instantiate(wasm);
  return new Engine(instance.exports as unknown as Exports);
}

export class Engine {
  constructor(private x: Exports) {}

  /** Feeds the whole source through one session; `each` runs after every piece. */
  private async feed(session: number, src: Source, each: (bytesDone: number) => void) {
    const p = this.x.alloc(CHUNK);
    let done = 0;
    const send = (bytes: number) => {
      const code = this.x.push(session, p, bytes);
      if (code < 0) throw new Error(ERRORS[code] ?? '読み込みに失敗しました。');
      each((done += bytes));
    };
    try {
      if (src.kind === 'wav') {
        for await (const piece of src.chunks()) {
          for (let i = 0; i < piece.length; i += CHUNK) {
            const part = piece.subarray(i, i + CHUNK);
            // Memory may have grown, so the view is made again every time.
            new Uint8Array(this.x.memory.buffer, p, part.length).set(part);
            send(part.length);
          }
        }
      } else {
        const n = src.channels.length;
        const total = src.channels[0].length;
        const step = Math.floor(CHUNK / 4 / n);
        for (let i = 0; i < total; i += step) {
          const len = Math.min(step, total - i);
          const view = new Float32Array(this.x.memory.buffer, p, len * n);
          for (let c = 0; c < n; c++) {
            const ch = src.channels[c];
            for (let k = 0; k < len; k++) view[k * n + c] = ch[i + k];
          }
          send(len * n * 4);
        }
      }
    } finally {
      this.x.dealloc(p, CHUNK);
    }
  }

  private open(src: Source, dualMono: boolean, gain: number) {
    return src.kind === 'wav'
      ? this.x.open(0, 0, +dualMono, gain)
      : this.x.open(src.rate, src.channels.length, +dualMono, gain);
  }

  async measure(src: Source, dualMono = false, progress: (bytes: number) => void = () => {}): Promise<Report> {
    const s = this.open(src, dualMono, -1);
    try {
      await this.feed(s, src, progress);
      const p = this.x.finish(s);
      const v = new Float64Array(this.x.memory.buffer, p, this.x.result_len(s));
      if (v.length === 0 || v[9] === 0) throw new Error('音声データがありません。');
      const [nm, ns] = [v[11], v[12]];
      return {
        integrated: v[0], range: v[1], maxMomentary: v[2], maxShort: v[3], truePeak: v[4], samplePeak: v[5],
        gate: v[6], rate: v[7], channels: v[8], seconds: v[9] / v[7], truncated: v[10] === 1,
        momentary: Float32Array.from(v.subarray(13, 13 + nm)),
        short: Float32Array.from(v.subarray(13 + nm, 13 + nm + ns)),
      };
    } finally {
      this.x.close(s);
    }
  }

  /** Applies a gain in dB and returns the parts of a 24-bit WAV file. */
  async encode(src: Source, gainDb: number, progress: (bytes: number) => void = () => {}) {
    const s = this.open(src, false, 10 ** (gainDb / 20));
    const out = () => new Uint8Array(this.x.memory.buffer, this.x.out_ptr(s), this.x.out_len(s)).slice();
    try {
      const parts: Uint8Array<ArrayBuffer>[] = [];
      let size = 0;
      await this.feed(s, src, (b) => {
        const o = out();
        size += o.length;
        if (size > 0xffff_ff00) throw new Error('書き出す WAV が 4 GB を超えます。');
        parts.push(o);
        progress(b);
      });
      if (size % 2) parts.push(new Uint8Array(1));
      this.x.header(s);
      parts.unshift(out());
      return { parts, clipped: this.x.clipped(s) };
    } finally {
      this.x.close(s);
    }
  }
}
