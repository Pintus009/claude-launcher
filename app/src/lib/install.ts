// Installazione di Claude Code: una sola alla volta. Lo stato sta fuori dalle pagine, così cambiando pagina il pulsante resta spento.
import { useSyncExternalStore } from 'react';
import { api } from './api';
import { useApp } from '../ctx';

let on = false;
const subs = new Set<() => void>();
const set = (v: boolean) => { on = v; subs.forEach((f) => f()); };
const watch = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };

export function useInstall() {
  const { toast, setClaude } = useApp();
  const installing = useSyncExternalStore(watch, () => on);
  const install = async () => {
    if (on) return;
    set(true);
    try {
      const i = await api.installClaude();
      setClaude(i);
      toast(i.exe ? `Claude Code ${i.version ?? ''} installato` : 'Claude Code non trovato: controlla la finestra di PowerShell', i.exe ? 'success' : 'error');
    } catch (e) { toast(String(e), 'error'); } finally { set(false); }
  };
  return { installing, install };
}
