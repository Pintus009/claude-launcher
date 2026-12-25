// Modalità che adesso non si possono usare: le trova il backend (hidden_modes in lib.rs). Spariscono dalle opzioni e tornano da sole.
import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api, type HiddenMode } from './api';

const KEY = 'modes-2'; // cambia con le regole: un elenco calcolato con quelle vecchie nasconderebbe voci disponibili
// l'ultimo elenco noto: all'apertura le voci nascoste non compaiono per un attimo
const before = (): HiddenMode[] => { try { const l = JSON.parse(localStorage.getItem(KEY) ?? '[]'); return Array.isArray(l) ? l : []; } catch { return []; } };

/** Si rilegge all'avvio, cambiando progetto o account, tornando sulla finestra e quando arrivano pagine nuove della documentazione. */
export function useModes(path: string | null, ready: boolean, key: string): HiddenMode[] {
  const [list, setList] = useState(before);
  useEffect(() => {
    if (!ready) return;
    let on = true, n = 0, off: (() => void) | undefined;
    const load = () => {
      const me = ++n;
      api.modes(path).then((l) => {
        if (!on || me !== n) return; // vale solo l'ultima risposta
        const text = JSON.stringify(l);
        setList((old) => (JSON.stringify(old) === text ? old : l));
        try { localStorage.setItem(KEY, text); } catch { /* solo una comodità */ }
      }, () => {});
    };
    load();
    window.addEventListener('focus', load);
    listen('modes', load).then((f) => { if (on) off = f; else f(); }).catch(() => {});
    return () => { on = false; window.removeEventListener('focus', load); off?.(); };
  }, [path, ready, key]);
  return list;
}
