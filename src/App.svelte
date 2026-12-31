<script lang="ts">
  import { onMount } from 'svelte';
  import Chart from './Chart.svelte';
  import { encode, measure } from './client';
  import type { Report } from './engine';
  import { clock, num, signed } from './format';
  import { sample } from './sample';
  import { judge, peakLimit, spotifyPlayback, TARGETS, type Target } from './targets';

  interface Item {
    id: number;
    name: string;
    blob: Blob;
    dualMono: boolean;
    progress: number;
    report?: Report;
    error?: string;
  }

  let items = $state<Item[]>([]);
  let selected = $state(0);
  let targetId = $state('apple');
  let custom = $state({ lufs: -16, tolerance: 1, peak: -1 });
  let dragging = $state(false);
  let message = $state('');
  let saving = $state(false);
  let time = $state(0);
  let playing = $state<'' | 'before' | 'after'>('');
  let nextId = 1;

  const target = $derived<Target>(TARGETS.find((t) => t.id === targetId) ?? { id: 'custom', name: '自分で決める', ...custom });
  const item = $derived(items.find((i) => i.id === selected));
  const report = $derived(item?.report);
  const verdict = $derived(report && Number.isFinite(report.integrated) ? judge(report, target) : undefined);

  async function run(id: number) {
    const it = items.find((i) => i.id === id)!;
    it.report = undefined;
    it.error = undefined;
    it.progress = 0;
    try {
      it.report = await measure(it.blob, it.dualMono, (p) => (it.progress = p));
    } catch (e) {
      it.error = (e as Error).message;
    }
  }

  function add(files: { name: string; blob: Blob }[]) {
    if (!files.length) return;
    stop();
    message = '';
    const added = files.map((f) => ({ id: nextId++, name: f.name, blob: f.blob, dualMono: false, progress: 0 }));
    items.push(...added);
    selected = added[0].id;
    added.forEach((a) => run(a.id));
  }
  const addFiles = (list: FileList | null | undefined) => add([...(list ?? [])].map((f) => ({ name: f.name, blob: f })));

  async function addSample() {
    const { blob } = await encode(sample(), 0);
    add([{ name: '見本（合成したラジオ番組）.wav', blob }]);
  }
  onMount(addSample);

  function remove(id: number) {
    if (id === selected) stop();
    items = items.filter((i) => i.id !== id);
    if (id === selected) selected = items[0]?.id ?? 0;
  }
  function select(id: number) {
    if (id !== selected) stop();
    selected = id;
  }

  // --- playback -------------------------------------------------------------
  let audio: HTMLAudioElement | undefined;
  let gainNode: GainNode | undefined;
  let context: AudioContext | undefined;
  let loaded = 0;

  async function play(which: 'before' | 'after', from?: number) {
    if (!item || !verdict) return;
    if (!audio) {
      audio = new Audio();
      context = new AudioContext();
      gainNode = context.createGain();
      context.createMediaElementSource(audio).connect(gainNode).connect(context.destination);
      audio.addEventListener('timeupdate', () => (time = audio!.currentTime));
      audio.addEventListener('ended', stop);
    }
    if (loaded !== item.id) {
      URL.revokeObjectURL(audio.src);
      audio.src = URL.createObjectURL(item.blob);
      loaded = item.id;
    }
    await context!.resume();
    gainNode!.gain.value = which === 'after' ? 10 ** (verdict.safeGain / 20) : 1;
    if (from !== undefined) audio.currentTime = from;
    playing = which;
    try {
      await audio.play();
    } catch (e) {
      if ((e as Error).name === 'AbortError') return;
      stop();
      message = 'このファイルは、このブラウザでは再生できません。';
    }
  }
  function toggle(which: 'before' | 'after') {
    if (playing === which) {
      audio?.pause();
      playing = '';
    } else play(which);
  }
  function stop() {
    audio?.pause();
    if (audio?.src) audio.currentTime = 0;
    playing = '';
    time = 0;
  }
  function changeTarget(id: string) {
    targetId = id;
    if (playing === 'after' && verdict) gainNode!.gain.value = 10 ** (verdict.safeGain / 20);
  }

  async function save() {
    if (!item || !verdict) return;
    saving = true;
    message = '';
    const { name, blob: source } = item;
    try {
      const { blob, clipped } = await encode(source, verdict.safeGain);
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = `${name.replace(/\.[^.]*$/, '')}_${(report!.integrated + verdict.safeGain).toFixed(1)}LUFS.wav`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
      message = clipped ? `書き出しました。${clipped} サンプルが上限を超えたため、切りそろえました。` : '書き出しました（24 ビット WAV）。';
    } catch (e) {
      message = (e as Error).message;
    }
    saving = false;
  }

  const layout = (n: number) => ({ 1: 'モノラル', 2: 'ステレオ', 6: '5.1ch' })[n] ?? `${n}ch`;
  const mark = (ok: boolean) => (ok ? '✓' : '!');
</script>

<svelte:window
  ondragover={(e) => { e.preventDefault(); dragging = true; }}
  ondragleave={(e) => { if (!e.relatedTarget) dragging = false; }}
  ondrop={(e) => { e.preventDefault(); dragging = false; addFiles(e.dataTransfer?.files); }}
/>

<main class={{ dragging }}>
  <header>
    <div>
      <h1>ラウドネスメーター</h1>
      <p>音声ファイルの音の大きさ（LUFS）を測り、配信先の基準に合わせます。ファイルは外部に送信されません。</p>
    </div>
    <div class="actions">
      <label class="button primary">音声ファイルを選ぶ<input type="file" accept="audio/*,video/mp4,.wav,.flac,.m4a,.opus" multiple onchange={(e) => { addFiles(e.currentTarget.files); e.currentTarget.value = ''; }} /></label>
      <small>ここにドロップしても開けます</small>
    </div>
  </header>

  <section class="bar">
    <label>基準
      <select value={targetId} onchange={(e) => changeTarget(e.currentTarget.value)}>
        {#each TARGETS as t}<option value={t.id}>{t.name}　{num(t.lufs, 0)} LUFS</option>{/each}
        <option value="custom">自分で決める</option>
      </select>
    </label>
    {#if targetId === 'custom'}
      <label>LUFS <input type="number" step="0.5" min="-60" max="0" bind:value={custom.lufs} /></label>
      <label>許容 ± <input type="number" step="0.1" min="0" max="10" bind:value={custom.tolerance} /></label>
      <label>最大 dBTP <input type="number" step="0.5" min="-20" max="0" bind:value={custom.peak} /></label>
    {:else}
      <span class="note">
        {target.tolerance ? `±${target.tolerance} LU、` : ''}トゥルーピーク {num(target.peak, 0)} dBTP 以下。{target.note ?? ''}
        <a href={target.source!.url} target="_blank" rel="noreferrer">出典</a>
      </span>
    {/if}
  </section>

  {#if items.length > 1}
    <section class="scroll">
      <table class="files">
        <thead><tr><th>ファイル</th><th>LUFS</th><th>dBTP</th><th>LRA</th><th>判定</th><th></th></tr></thead>
        <tbody>
          {#each items as i (i.id)}
            {const v = $derived(i.report && Number.isFinite(i.report.integrated) ? judge(i.report, target) : undefined)}
            <tr class={{ on: i.id === selected }}>
              <td><button class="link" onclick={() => select(i.id)}>{i.name}</button></td>
              {#if i.report}
                <td>{num(i.report.integrated)}</td><td>{num(i.report.truePeak)}</td><td>{num(i.report.range)}</td>
                <td>{#if v}<span class={['chip', { good: v.ok }]}>{mark(v.ok)} {v.ok ? '範囲内' : `${signed(v.gain)} dB`}</span>{:else}測定不可{/if}</td>
              {:else}
                <td colspan="4">{i.error ?? `測定中… ${Math.round(i.progress * 100)}%`}</td>
              {/if}
              <td><button class="link" aria-label="{i.name} を一覧から外す" onclick={() => remove(i.id)}>×</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if item}
    <section class="card">
      <h2>{item.name}
        {#if report}<small>{clock(report.seconds)}・{(report.rate / 1000).toLocaleString('ja-JP')} kHz・{layout(report.channels)}</small>{/if}
      </h2>
      {#if item.error}
        <p class="error">{item.error}</p>
      {:else if !report}
        <progress value={item.progress} max="1"></progress>
      {:else if !Number.isFinite(report.integrated)}
        <p class="error">{report.seconds < 0.4 ? '0.4 秒より短いので測れません。' : '無音、または音が小さすぎる（−70 LUFS 以下）ので測れません。'}</p>
      {:else if verdict}
        {#if report.truncated}<p class="error">ファイルが途中で切れています。読めた分だけを測りました。</p>{/if}
        <div class="top">
          <div class="hero">
            <span>全体のラウドネス</span>
            <strong>{num(report.integrated)}<em>LUFS</em></strong>
            <span class={['chip', { good: verdict.loudnessOk }]}>{mark(verdict.loudnessOk)} {verdict.loudnessOk ? '基準の範囲内' : `基準より ${num(Math.abs(verdict.gain))} LU ${verdict.gain > 0 ? '小さい' : '大きい'}`}</span>
          </div>
          <dl>
            <div><dt>トゥルーピーク</dt><dd>{num(report.truePeak)} <em>dBTP</em></dd><dd class={['chip', { good: verdict.peakOk }]}>{mark(verdict.peakOk)} 上限 {num(peakLimit(report.integrated, target), 0)}</dd></div>
            <div><dt>ラウドネスレンジ</dt><dd>{num(report.range)} <em>LU</em></dd></div>
            <div><dt>短期の最大</dt><dd>{num(report.maxShort)} <em>LUFS</em></dd></div>
            <div><dt>瞬間の最大</dt><dd>{num(report.maxMomentary)} <em>LUFS</em></dd></div>
          </dl>
        </div>
        {#if report.channels === 1}
          <label class="mono"><input type="checkbox" checked={item.dualMono} onchange={(e) => { item.dualMono = e.currentTarget.checked; run(item.id); }} />
            左右 2 つのスピーカーで鳴らすものとして測る（モノラルの値は、同じ音のステレオより 3 LU 低く出ます）</label>
        {/if}

        <Chart {report} target={target.lufs} {time} onseek={(t) => play(playing || 'before', t)} />

        <div class="fix">
          <div>
            <h3>音量の調整 <b>{signed(verdict.safeGain)} dB</b></h3>
            {#if verdict.safeGain < verdict.gain - 0.05}
              <p>基準まで {signed(verdict.gain)} dB 必要ですが、それではトゥルーピークが {num(target.peak, 0)} dBTP を超えます。上限に収まる {signed(verdict.safeGain)} dB（{num(report.integrated + verdict.safeGain)} LUFS）にとどめます。さらに上げるには、先にリミッターかコンプレッサーが必要です。</p>
            {:else}
              <p>調整後は {num(report.integrated + verdict.safeGain)} LUFS、トゥルーピークは {num(report.truePeak + verdict.safeGain)} dBTP です。</p>
            {/if}
            {#if target.id === 'spotify'}
              <p>元のまま配信すると、Spotify の標準設定では {num(spotifyPlayback(report))} LUFS で再生される計算です。</p>
            {/if}
          </div>
          <div class="buttons">
            <button onclick={() => toggle('before')}>{playing === 'before' ? '❚❚' : '▶'} 元の音</button>
            <button onclick={() => toggle('after')}>{playing === 'after' ? '❚❚' : '▶'} 調整後</button>
            <button class="primary" disabled={saving} onclick={save}>{saving ? '書き出し中…' : 'WAV で保存'}</button>
          </div>
        </div>
      {/if}
      {#if message}<p role="status">{message}</p>{/if}
    </section>

    {#if report && verdict}
      <section class="card">
        <h2>ほかの基準との差</h2>
        <div class="scroll">
          <table>
            <thead><tr><th>基準</th><th>LUFS</th><th>必要な調整</th><th>ピークの余裕</th><th>判定</th></tr></thead>
            <tbody>
              {#each TARGETS as t}
                {const v = $derived(judge(report, t))}
                <tr class={{ on: t.id === targetId }}>
                  <td><button class="link" onclick={() => changeTarget(t.id)}>{t.name}</button></td>
                  <td>{num(t.lufs, 0)}{t.tolerance ? ` ±${t.tolerance}` : ''}</td>
                  <td>{signed(v.gain)} dB</td>
                  <td>{signed(v.headroom)} dB</td>
                  <td><span class={['chip', { good: v.ok }]}>{mark(v.ok)} {v.ok ? '範囲内' : !v.loudnessOk ? '音量を調整' : 'ピークが高い'}</span></td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {/if}
  {:else}
    <section class="card empty"><p>音声ファイルを選ぶと、ここに結果が出ます。</p><button onclick={addSample}>見本を開く</button></section>
  {/if}

  <footer>
    測定方法は ITU-R BS.1770-4 と EBU Tech 3341 / 3342 に従っています。計算部分は Rust 製で、コマンドラインでも使えます。
    <a href="https://github.com/sen-ltd/loudness-meter">GitHub</a>・<a href="https://sen.ltd/portfolio/">SEN 合同会社</a>
  </footer>
</main>
