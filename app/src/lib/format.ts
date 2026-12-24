// Formattazione in italiano: token, date, tempi relativi.
const LOC = 'it-IT';

/** Token: 950 -> "950", 1.234 -> "1,2K", 141.000 -> "141K", 1.250.000 -> "1,3M". */
export function fmtTok(n: number | null | undefined): string {
  if (n == null || !isFinite(n)) return '-';
  const one = (x: number) => x.toLocaleString(LOC, { maximumFractionDigits: 1 });
  if (n >= 999500) return `${one(n / 1e6)}M`;
  if (n >= 1e4) return `${Math.round(n / 1e3)}K`;
  if (n >= 1e3) return `${one(n / 1e3)}K`;
  return String(Math.round(n));
}

const startOfDay = (ms: number) => { const d = new Date(ms); d.setHours(0, 0, 0, 0); return d.getTime(); };
const hm = (ms: number) => new Date(ms).toLocaleTimeString(LOC, { hour: '2-digit', minute: '2-digit' });

/** "oggi 11:17", "ieri", "12/11" (con l'anno se non è quello in corso). */
export function fmtDate(ms: number | null | undefined): string {
  if (!ms) return '-';
  const days = Math.round((startOfDay(Date.now()) - startOfDay(ms)) / 86400000);
  if (days <= 0) return `oggi ${hm(ms)}`;
  if (days === 1) return 'ieri';
  const d = new Date(ms);
  const same = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleDateString(LOC, same ? { day: '2-digit', month: '2-digit' } : { day: '2-digit', month: '2-digit', year: '2-digit' });
}

/** Data e ora complete, per i tooltip. */
export const fmtFull = (ms: number) =>
  new Date(ms).toLocaleString(LOC, { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' });

/** Tempo trascorso, corto: "adesso", "5 min", "3 h", "ieri", "4 g", "12/11". */
export function ago(ms: number | null | undefined): string {
  if (!ms) return '';
  const s = (Date.now() - ms) / 1000;
  if (s < 90) return 'adesso';
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  if (s < 86400) return `${Math.floor(s / 3600)} h`;
  const days = Math.round((startOfDay(Date.now()) - startOfDay(ms)) / 86400000);
  if (days === 1) return 'ieri';
  if (days < 30) return `${days} g`;
  return fmtDate(ms);
}

/** Durata lunga per le frasi: "2 ore", "3 giorni". */
export function since(ms: number): string {
  const m = Math.max(1, Math.round((Date.now() - ms) / 60000));
  if (m < 60) return m === 1 ? '1 minuto' : `${m} minuti`;
  const h = Math.round(m / 60);
  if (h < 24) return h === 1 ? '1 ora' : `${h} ore`;
  const d = Math.round(h / 24);
  return d === 1 ? '1 giorno' : `${d} giorni`;
}

/** Famiglia del modello dal nome completo: "claude-opus-5-5" -> "opus". */
export const modelShort = (m: string | null | undefined) =>
  m ? (/(fable|opus|sonnet|haiku)/i.exec(m)?.[1].toLowerCase() ?? m.replace(/^claude-/, '')) : '';

/** Formato di (Get-Date).ToString('s'): ora locale senza fuso (come launcher.ps1). */
export function localIso(d = new Date()) {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

