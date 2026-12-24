// "Comandi": skill e comandi del progetto; un clic avvia una sessione nuova con "/nome" come primo messaggio.
import { useEffect, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import type { Off, Skill } from '../lib/api';
import { Btn, Search, rowKeys, useRove } from './ui';

const FIRST = 8;
const SOURCE: Record<string, string> = { user: 'utente', project: 'progetto' };

/** Attivi per la prossima sessione: senza le skill e i plugin spenti in "All'avvio". */
export function usableCommands(skills: Skill[] | null, off: Off): Skill[] {
  const plugOff = new Set(off.plugins.map((k) => k.replace(/@[^@]*$/, '')));
  return (skills ?? []).filter((k) => k.enabled && (k.source in SOURCE ? !(k.kind === 'skill' && off.skills.includes(k.name)) : !plugOff.has(k.source)));
}

export function QuickCommands({ skills, off, onRun }: { skills: Skill[] | null; off: Off; onRun: (name: string) => void }) {
  const [q, setQ] = useState('');
  const [all, setAll] = useState(false);
  const usable = useMemo(() => usableCommands(skills, off), [skills, off]);
  const list = useMemo(() => {
    const s = q.trim().toLowerCase().replace(/^\//, '');
    return usable
      .filter((k) => !s || k.name.toLowerCase().includes(s) || (k.description ?? '').toLowerCase().includes(s))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [usable, q]);
  const shown = all || q ? list : list.slice(0, FIRST);
  const idOf = (k: Skill) => `${k.kind}:${k.source}:${k.name}`;
  const rove = useRove(shown.map(idOf));
  const ul = useRef<HTMLUListElement>(null);
  /** Il fuoco passa alla prima riga comparsa. */
  const more = () => { flushSync(() => setAll(true)); ul.current?.querySelectorAll<HTMLElement>('[data-row]')[FIRST]?.focus(); };
  useEffect(rove.reset, [q]); // eslint-disable-line react-hooks/exhaustive-deps

  if (skills === null) return <p className="pad muted">Lettura dei comandi…</p>;
  if (!usable.length) return <p className="pad muted">Nessuna skill e nessun comando personale per questo progetto.</p>;
  return (
    <div className="cmds">
      <div className="tools"><Search value={q} said={!q ? '' : list.length ? `${list.length} ${list.length === 1 ? 'comando' : 'comandi'}` : 'Nessun comando corrisponde.'} label="Cerca un comando" placeholder="Cerca un comando" onChange={setQ} onKeyDown={(e) => { if (e.key === 'Escape' && q) { e.preventDefault(); setQ(''); } }} /></div>
      <p className="muted foot top">Apre una sessione nuova e invia il comando. Consuma token come un messaggio.</p>
      {!shown.length && <p className="pad muted">Nessun comando corrisponde.</p>}
      <ul ref={ul} onKeyDown={(e) => rowKeys(e)}>
        {shown.map((k) => {
          const what = `${k.kind === 'skill' ? 'Skill' : 'Comando'}, ${SOURCE[k.source] ?? k.source}`;
          return (
            <li key={idOf(k)} className="cmd" title={k.description ? `${k.description}\n(${what})` : what} onDoubleClick={(e) => { if (!(e.target as HTMLElement).closest('button')) onRun(k.name); }}>
              <span className="cmd-t"><code>/{k.name}</code><small className="ellipsis">{k.description || what}</small></span>
              <button type="button" data-row tabIndex={rove.tab(idOf(k))} onFocus={rove.focus(idOf(k))} className="btn ghost small" aria-label={`Avvia /${k.name}`} onClick={() => onRun(k.name)}>Avvia</button>
            </li>
          );
        })}
      </ul>
      {list.length > shown.length && <div className="more"><Btn small onClick={more}>Mostra tutti ({list.length})</Btn></div>}
    </div>
  );
}
