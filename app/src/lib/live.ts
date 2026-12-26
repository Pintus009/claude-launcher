// Sessioni aperte adesso: le legge e le controlla il backend (thread `watch_sessions` in lib.rs), qui arrivano solo i cambiamenti.
import { useEffect, useMemo, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api, type LiveSession } from './api';

export type Live = { list: LiveSession[]; byId: Map<string, LiveSession> };
const RANK: Record<LiveSession['status'], number> = { waiting: 0, busy: 1, idle: 2, open: 3 };

export function useLive(): Live {
  const [list, setList] = useState<LiveSession[]>([]);
  useEffect(() => {
    let on = true, off: (() => void) | undefined;
    // prima l'ascolto, poi la lettura: un cambiamento in mezzo non si perde
    listen<LiveSession[]>('sessions', (e) => setList(e.payload)).then((f) => {
      if (!on) return f();
      off = f;
      return api.openSessions().then((l) => { if (on) setList(l); });
    }).catch(() => {});
    return () => { on = false; off?.(); };
  }, []);
  return useMemo(() => {
    const sorted = [...list].sort((a, b) => RANK[a.status] - RANK[b.status] || b.since - a.since);
    // la stessa sessione aperta due volte: vale quella che aspetta o lavora, cioè la prima
    return { list: sorted, byId: new Map([...sorted].reverse().map((s) => [s.id, s])) };
  }, [list]);
}

/** Si ridisegna ogni 30 s: i tempi scritti a parole restano giusti. */
export function useTick(on: boolean) {
  const [, set] = useState(0);
  useEffect(() => {
    if (!on) return;
    const t = window.setInterval(() => set((n) => n + 1), 30000);
    return () => window.clearInterval(t);
  }, [on]);
}

const mins = (ms: number) => {
  const m = Math.floor(Math.max(0, Date.now() - ms) / 60000);
  if (m < 1) return '';
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h} h` : `${Math.floor(h / 24)} g`;
};
/** "lavora da 4 min", "ti aspetta", "ha finito 3 min fa". */
export function liveText(s: LiveSession): string {
  const t = mins(s.since);
  if (s.status === 'waiting') return t ? `ti aspetta da ${t}` : 'ti aspetta';
  if (s.status === 'busy') return t ? `lavora da ${t}` : 'lavora';
  if (s.status === 'idle' && s.prompted) return t ? `ha finito ${t} fa` : 'ha appena finito';
  return 'aperta';
}

/** Nome della finestra di un avvio. Diverso ogni volta, così la sessione sta sempre nella prima scheda della sua finestra. */
export const windowName = (id: string, at: number) => `cl-${id.slice(0, 8)}-${at.toString(36)}`;
/** Avvii da ricordare, il nuovo compreso. Quello di prima della stessa sessione resta come "id#ora": dopo /clear la sua finestra è ancora aperta. */
export const withOpened = (opened: Record<string, number> | undefined, id: string, at: number, keep: number): Record<string, number> => {
  const old = opened?.[id];
  const all = { ...(opened ?? {}), ...(old != null && { [`${id}#${old.toString(36)}`]: old }), [id]: at };
  return Object.fromEntries(Object.entries(all).sort((a, b) => b[1] - a[1]).slice(0, keep));
};
/** Finestra di una sessione avviata dal launcher; null se è partita da un altro terminale. `opened`: sessione -> ora dell'avvio. */
export const windowOf = (s: LiveSession | undefined, opened: Record<string, number> | undefined): string | null => {
  const id = s?.origin ?? s?.id;
  if (!s || !id || !opened) return null;
  const ats = Object.entries(opened).filter(([k, at]) => (k === id || k.startsWith(`${id}#`)) && s.started > at - 5000 && s.started < at + 180000).map(([, at]) => at);
  return ats.length ? windowName(id, Math.max(...ats)) : null;
};
