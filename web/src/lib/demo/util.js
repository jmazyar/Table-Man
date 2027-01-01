/** Small helpers shared by the demo's modules: errors answered as the server answers them, dates, form values. */
export const MINUTE = 60000, HOUR = 60 * MINUTE, DAY = 24 * HOUR;

export class Fail extends Error {
  constructor(status, detail) { super(detail); this.status = status; }
}
export const bad = detail => new Fail(400, detail);
export const missing = detail => new Fail(404, detail);
export const invalid = () => bad('Please check the form');

export const iso = ms => new Date(ms).toISOString();
export const token = () => Array.from(crypto.getRandomValues(new Uint8Array(18)), b => b.toString(16).padStart(2, '0')).join('');
export const localZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
export const dayKey = ms => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
export const parseDay = text => { const [y, m, d] = text.split('-').map(Number); return new Date(y, m - 1, d); };
export const trimmed = value => (typeof value === 'string' && value.trim()) ? value.trim() : null;
export const int = value => (value === '' || value == null) ? null : Number.isInteger(Number(value)) ? Number(value) : NaN;

export const OK = {ok: true};
