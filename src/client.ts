import type { Report } from './engine';
import { sniffRate } from './samplerate';
import type { Input, Reply, Request } from './worker';

const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
const waiting = new Map<number, (r: Reply) => void>();
let next = 1;
worker.addEventListener('message', (e: MessageEvent<Reply>) => waiting.get(e.data.id)?.(e.data));

type Body<T> = T extends { id: number } ? Omit<T, 'id'> : never;

function ask(body: Body<Request>, progress: (p: number) => void) {
  return new Promise<Reply>((resolve, reject) => {
    const id = next++;
    waiting.set(id, (r) => {
      if ('progress' in r) return progress(r.progress);
      waiting.delete(id);
      if ('error' in r) reject(new Error(r.error));
      else resolve(r);
    });
    worker.postMessage({ id, ...body });
  });
}

/** WAV files go to the worker as they are and are read in pieces; the rest is decoded by the browser. */
async function toInput(blob: Blob): Promise<Input> {
  const magic = new TextDecoder('latin1').decode(await blob.slice(0, 4).arrayBuffer());
  if (['RIFF', 'RF64', 'BW64'].includes(magic)) return { wav: blob };
  const bytes = await blob.arrayBuffer();
  const rate = sniffRate(new Uint8Array(bytes)) ?? 48000;
  let audio: AudioBuffer;
  try {
    audio = await new OfflineAudioContext(1, 1, rate).decodeAudioData(bytes);
  } catch {
    throw new Error('このブラウザでは読めない形式です。WAV、MP3、FLAC、AAC などを選んでください。');
  }
  return { rate: audio.sampleRate, channels: Array.from({ length: audio.numberOfChannels }, (_, c) => audio.getChannelData(c)) };
}

export async function measure(blob: Blob, dualMono: boolean, progress: (p: number) => void): Promise<Report> {
  const r = await ask({ op: 'measure', input: await toInput(blob), dualMono }, progress);
  if (!('report' in r)) throw new Error('unexpected reply');
  return r.report;
}

export async function encode(source: Blob | Input, gainDb: number, progress: (p: number) => void = () => {}) {
  const input = source instanceof Blob ? await toInput(source) : source;
  const r = await ask({ op: 'encode', input, gainDb }, progress);
  if (!('blob' in r)) throw new Error('unexpected reply');
  return r;
}
