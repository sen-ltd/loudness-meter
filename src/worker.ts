import wasmUrl from './loudness.wasm?url';
import { load, type Report, type Source } from './engine';

export type Input = { wav: Blob } | { rate: number; channels: Float32Array[] };
export type Request = { id: number; input: Input } & (
  | { op: 'measure'; dualMono: boolean }
  | { op: 'encode'; gainDb: number }
);
export type Reply =
  | { id: number; progress: number }
  | { id: number; report: Report }
  | { id: number; blob: Blob; clipped: number }
  | { id: number; error: string };

// Not a top-level await: messages sent before the listener below exists would be lost.
const engine = fetch(wasmUrl).then((r) => r.arrayBuffer()).then(load);

async function* read(blob: Blob) {
  const reader = blob.stream().getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    yield value;
  }
}

async function handle(q: Request) {
  const input = q.input;
  const src: Source =
    'wav' in input ? { kind: 'wav', chunks: () => read(input.wav) } : { kind: 'pcm', ...input };
  const total = 'wav' in input ? input.wav.size : input.channels.length * input.channels[0].length * 4;
  let last = 0;
  const progress = (bytes: number) => {
    const now = performance.now();
    if (now - last < 50) return;
    last = now;
    postMessage({ id: q.id, progress: bytes / total } satisfies Reply);
  };
  const e = await engine;
  if (q.op === 'measure') {
    postMessage({ id: q.id, report: await e.measure(src, q.dualMono, progress) } satisfies Reply);
  } else {
    const { parts, clipped } = await e.encode(src, q.gainDb, progress);
    postMessage({ id: q.id, blob: new Blob(parts, { type: 'audio/wav' }), clipped } satisfies Reply);
  }
}

// One at a time, so several large files do not fill the memory together.
let queue: Promise<void> = Promise.resolve();
addEventListener('message', (ev: MessageEvent<Request>) => {
  queue = queue.then(() =>
    handle(ev.data).catch((e) => postMessage({ id: ev.data.id, error: e instanceof Error ? e.message : String(e) } satisfies Reply)),
  );
});
