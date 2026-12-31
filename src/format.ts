export const num = (x: number, digits = 1) =>
  Number.isFinite(x) ? x.toFixed(digits).replace('-', '−').replace(/^−(0\.?0*)$/, '$1') : '−∞';
export const signed = (x: number, digits = 1) => (x > 0 && Number(x.toFixed(digits)) !== 0 ? '+' : '') + num(x, digits);
export function clock(sec: number, tenths = false): string {
  const t = tenths ? Math.round(sec * 10) / 10 : Math.floor(sec);
  const h = Math.floor(t / 3600);
  const m = Math.floor(t / 60) % 60;
  const s = (t % 60).toFixed(tenths ? 1 : 0).padStart(tenths ? 4 : 2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}
