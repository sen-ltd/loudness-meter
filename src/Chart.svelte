<script lang="ts">
  import type { Report } from './engine';
  import { clock, num } from './format';

  let { report, target, time, onseek }: { report: Report; target: number; time: number; onseek: (t: number) => void } = $props();

  const H = 260;
  const PAD = { l: 40, r: 92, t: 12, b: 24 };
  const TOP = 0;
  const BOTTOM = -60;
  let width = $state(900);
  let hover = $state<number | null>(null);

  const plot = $derived(Math.max(100, width - PAD.l - PAD.r));
  const y = (v: number) => PAD.t + ((TOP - Math.max(BOTTOM, Math.min(TOP, v))) / (TOP - BOTTOM)) * (H - PAD.t - PAD.b);
  const x = (t: number) => PAD.l + (t / Math.max(report.seconds, 0.1)) * plot;

  /** Loudest value per pixel column, so short bursts stay visible in long files. */
  function path(v: Float32Array, first: number): string {
    const per = Math.max(1, Math.ceil(v.length / plot));
    let d = '';
    for (let i = 0; i < v.length; i += per) {
      let m = -Infinity;
      for (let k = i; k < Math.min(v.length, i + per); k++) m = Math.max(m, v[k]);
      d += `${d ? 'L' : 'M'}${x(first + (i + per / 2) * 0.1).toFixed(1)},${y(m).toFixed(1)}`;
    }
    return d;
  }
  const momentary = $derived(path(report.momentary, 0.4));
  const short = $derived(path(report.short, 3));

  const ticks = $derived.by(() => {
    const steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];
    const step = steps.find((s) => report.seconds / s <= plot / 70) ?? 14400;
    return Array.from({ length: Math.floor(report.seconds / step) + 1 }, (_, i) => i * step);
  });
  const at = (v: Float32Array, first: number, t: number) => v[Math.round((t - first) / 0.1)];
  const timeOf = (e: MouseEvent) => {
    const box = (e.currentTarget as Element).getBoundingClientRect();
    return Math.max(0, Math.min(report.seconds, ((e.clientX - box.left - PAD.l) / plot) * report.seconds));
  };
  const rows = $derived.by(() => {
    const n = Math.min(20, Math.ceil(report.seconds));
    return Array.from({ length: n }, (_, i) => {
      const [a, b] = [(report.seconds * i) / n, (report.seconds * (i + 1)) / n];
      const max = (v: Float32Array, first: number) =>
        v.subarray(Math.max(0, Math.ceil((a - first) / 0.1)), Math.max(0, Math.ceil((b - first) / 0.1))).reduce((p, c) => Math.max(p, c), -Infinity);
      return { a, b, m: max(report.momentary, 0.4), s: max(report.short, 3) };
    });
  });
  function keys(e: KeyboardEvent) {
    const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!d) return;
    e.preventDefault();
    hover = Math.max(0, Math.min(report.seconds, (hover ?? time) + (d * report.seconds) / 100));
    onseek(hover);
  }
</script>

<div class="legend">
  <span><i class="s"></i>短期（3 秒）</span>
  <span><i class="m"></i>瞬間（0.4 秒）</span>
  <span><i class="g"></i>灰色の範囲は、全体の値の計算に入らない（{num(report.gate)} LUFS 以下）</span>
</div>
<div class="chart" bind:clientWidth={width}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <svg {width} height={H} role="slider" aria-label="時間ごとのラウドネス。クリックでその位置から再生" aria-valuemin="0" aria-valuemax={report.seconds} aria-valuenow={time} aria-valuetext={clock(time)} tabindex="0"
    onpointermove={(e) => (hover = timeOf(e))} onpointerleave={() => (hover = null)} onclick={(e) => onseek(timeOf(e))} onkeydown={keys}>
    {#if Number.isFinite(report.gate)}
      <rect class="gate" x={PAD.l} y={y(report.gate)} width={plot} height={Math.max(0, H - PAD.b - y(report.gate))} />
    {/if}
    {#each [0, -10, -20, -30, -40, -50, -60] as v}
      <line class="grid" x1={PAD.l} x2={PAD.l + plot} y1={y(v)} y2={y(v)} />
      <text class="tick" x={PAD.l - 8} y={y(v) + 4} text-anchor="end">{num(v, 0)}</text>
    {/each}
    {#each ticks as t}
      <text class="tick" x={x(t)} y={H - 6} text-anchor="middle">{clock(t)}</text>
    {/each}
    <path class="momentary" d={momentary} />
    <path class="short" d={short} />
    <line class="target" x1={PAD.l} x2={PAD.l + plot} y1={y(target)} y2={y(target)} />
    <text class="label" x={PAD.l + plot + 6} y={y(target) + 4}>基準 {num(target)}</text>
    {#if time > 0}<line class="now" x1={x(time)} x2={x(time)} y1={PAD.t} y2={H - PAD.b} />{/if}
    {#if hover !== null}<line class="cross" x1={x(hover)} x2={x(hover)} y1={PAD.t} y2={H - PAD.b} />{/if}
  </svg>
  {#if hover !== null}
    {const m = $derived(at(report.momentary, 0.4, hover))}
    {const s = $derived(at(report.short, 3, hover))}
    <div class="tip" style:left="{Math.min(x(hover) + 10, width - 150)}px">
      <b>{clock(hover, true)}</b>
      <span><i class="s"></i>短期 {s === undefined ? '–' : num(s)}</span>
      <span><i class="m"></i>瞬間 {m === undefined ? '–' : num(m)}</span>
    </div>
  {/if}
</div>
<details>
  <summary>グラフを表で見る</summary>
  <div class="scroll">
    <table>
      <thead><tr><th>区間</th><th>短期の最大（LUFS）</th><th>瞬間の最大（LUFS）</th></tr></thead>
      <tbody>{#each rows as r}<tr><td>{clock(r.a, true)}–{clock(r.b, true)}</td><td>{num(r.s)}</td><td>{num(r.m)}</td></tr>{/each}</tbody>
    </table>
  </div>
</details>
