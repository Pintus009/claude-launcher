// Barra dei progetti: ricerca (Ctrl+F), sessioni aperte adesso, fissati in alto poi per ultimo uso, menu, larghezza regolabile.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent as RME, type PointerEvent as RPE } from 'react';
import { Add20Regular, MoreHorizontal20Regular, Pin16Filled, QuestionCircle20Regular, Settings20Regular } from '@fluentui/react-icons';
import { api, type LiveSession, type Project, type Summary } from '../lib/api';
import { projectActions } from '../lib/actions';
import { ago } from '../lib/format';
import { lineOf } from '../lib/lines';
import { newLaunch } from '../lib/options';
import { moves, stick, useFlip, useGlide } from '../lib/motion';
import { useApp } from '../ctx';
import { LiveList } from './Live';
import { Btn, Field, IconBtn, Modal, Plate, Search, rowKeys, useRove } from './ui';

export type Page = 'project' | 'settings' | 'help' | 'prepare';

const MIN_W = 200, MAX_W = 480, DEF_W = 248;

type Props = {
  projects: Project[]; sums: Record<string, Summary>; current: string | null; page: Page;
  onSelect: (path: string) => void; onPage: (p: Page) => void; onLive: (s: LiveSession, p: Project | null) => void;
  newOpen: boolean; setNewOpen: (v: boolean) => void;
};

export function Sidebar({ projects, sums, current, page, onSelect, onPage, onLive, newOpen, setNewOpen }: Props) {
  const { ui, updateUi, updateDb, toast, paths, codes, menu, live } = useApp();
  const [q, setQ] = useState('');
  const [opened, setOpened] = useState(''); // progetto aperto con Invio dalla ricerca, da far leggere
  const [width, setWidth] = useState(ui.sidebarW ?? DEF_W);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);

  // la fascia allinea il nome del progetto al contenuto: le serve la larghezza della barra
  useLayoutEffect(() => { document.documentElement.style.setProperty('--lato-w', `${width}px`); }, [width]);

  // Ctrl+F: ricerca dei progetti
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
        e.preventDefault(); // mai la barra "Trova" di WebView2
        if (document.querySelector('dialog[open]')) return;
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, []);

  const shown = useMemo(() => {
    const s = q.trim().toLowerCase();
    return s ? projects.filter((p) => p.name.toLowerCase().includes(s) || p.path.toLowerCase().includes(s)) : projects;
  }, [projects, q]);
  const lastOf = (p: Project) => Math.max(sums[p.path]?.last ?? 0, p.lastUsed ? new Date(p.lastUsed).getTime() || 0 : 0);
  const nPin = shown.filter((p) => p.pinned).length;
  const rove = useRove(shown.map((p) => p.path), current);
  useEffect(rove.reset, [current, q]); // eslint-disable-line react-hooks/exhaustive-deps

  // riga scelta, righe che cambiano posto, puntina: mai mentre si scrive nella ricerca
  const side = useRef<HTMLDivElement>(null), projs = useRef<HTMLDivElement>(null), pill = useRef<HTMLElement>(null);
  const foot = useRef<HTMLDivElement>(null), footPill = useRef<HTMLElement>(null);
  const wasQ = useRef(q);
  const on = !q && !wasQ.current;
  useEffect(() => { wasQ.current = q; }, [q]);
  const order = `${nPin}|${shown.map((p) => p.path).join('|')}`; // anche i fissati: lo stacco tra i due gruppi sposta le righe
  useFlip(side, `${!q}|${live.list.map((s) => s.pid).join()}`, { on });
  useFlip(projs, order, { on });
  useGlide(projs, pill, '.proj.sel', `${page}|${current}|${order}`);
  useGlide(foot, footPill, '[aria-current]', page);
  const pins = useRef<Set<string> | null>(null);
  useLayoutEffect(() => {
    const old = pins.current;
    pins.current = new Set(projects.filter((p) => p.pinned).map((p) => p.path));
    if (!old) return;
    for (const path of pins.current) if (!old.has(path)) projs.current?.querySelectorAll('.proj').forEach((e) => { const i = (e as HTMLElement).dataset.k === path && e.querySelector('.proj-pin'); if (i) stick(i); });
  }, [projects]);

  const setW = (w: number, save: boolean) => {
    const v = Math.max(MIN_W, Math.min(MAX_W, Math.round(w)));
    setWidth(v);
    if (save) updateUi({ sidebarW: v });
  };
  /** Doppio clic: torna alla larghezza di partenza, scorrendo. */
  const resetW = () => {
    if (moves()) { document.documentElement.classList.add('largh'); window.setTimeout(() => document.documentElement.classList.remove('largh'), 320); }
    setW(DEF_W, true);
  };
  const drag = (e: RPE<HTMLDivElement>) => {
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX, w0 = width;
    let w = w0;
    const move = (ev: PointerEvent) => { w = w0 + ev.clientX - x0; setW(w, false); };
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); setW(w, true); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const openMenu = (p: Project, at: HTMLElement | RME) => {
    let pos: HTMLElement | { x: number; y: number };
    if (at instanceof HTMLElement) pos = at;
    else {
      at.preventDefault();
      const r = (at.currentTarget as HTMLElement).getBoundingClientRect();
      // aperto da tastiera il puntatore non c'è: sotto la riga
      pos = { x: at.clientX || r.left + 40, y: at.clientY || r.bottom };
    }
    menu({ label: p.name, items: projectActions(p, { updateDb, toast }), at: pos });
  };

  return (
    <>
      <nav className="side" aria-label="Progetti">
        <div className="side-top">
          <Search
            inputRef={searchRef} value={q} label="Cerca progetti" placeholder="Cerca progetti" onChange={(v) => { setQ(v); setOpened(''); }}
            said={q ? (shown.length ? `${shown.length} ${shown.length === 1 ? 'progetto' : 'progetti'}` : 'Nessun progetto trovato.') : opened}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && shown[0]) { onSelect(shown[0].path); setQ(''); setOpened(`Aperto ${shown[0].name}`); }
              if (e.key === 'ArrowDown') { e.preventDefault(); listRef.current?.querySelector<HTMLButtonElement>('[data-row]')?.focus(); }
              if (e.key === 'Escape') { e.preventDefault(); setQ(''); }
            }}
          />
        </div>
        <div className="side-list" ref={side} data-flip>
          {!q && <LiveList onOpen={onLive} />}
          <div className="projs-w" ref={projs} data-k="projs" data-flip>
          <i className="pill" ref={pill} aria-hidden />
          <ul className="projs" ref={listRef} onKeyDown={(e) => rowKeys(e, () => searchRef.current?.focus())}>
            {shown.map((p, i) => {
              const sel = page === 'project' && p.path === current;
              const when = ago(lastOf(p));
              const l = lineOf(p);
              return (
                <li key={p.path} data-k={p.path} className={`proj${sel ? ' sel' : ''}${i === nPin && nPin > 0 ? ' gap' : ''}`} onContextMenu={(e) => openMenu(p, e)}>
                  <button type="button" data-row tabIndex={rove.tab(p.path)} onFocus={rove.focus(p.path)} className="proj-btn" aria-current={sel ? 'page' : undefined} title={when ? `${p.path}\nUltimo uso: ${when}` : p.path} onClick={() => onSelect(p.path)}>
                    <Plate code={codes.get(p.path) ?? ''} color={l.color} on={l.on} />
                    <span className="ellipsis">{p.name}</span>
                    {p.pinned && <span className="proj-pin" title="Fissato in alto"><Pin16Filled aria-label="fissato" /></span>}
                    <span className="proj-when">{when}</span>
                  </button>
                  <IconBtn className="proj-more" tabIndex={rove.tab(p.path)} label={`Altre azioni per ${p.name}`} icon={<MoreHorizontal20Regular className="i-altro" />} aria-haspopup="menu" onClick={(e) => openMenu(p, e.currentTarget)} />
                </li>
              );
            })}
          </ul>
          </div>
          {!shown.length && <p className="pad muted">{q ? 'Nessun progetto trovato.' : 'Nessun progetto.'}</p>}
        </div>
        <div className="side-foot" ref={foot}>
          <i className="pill" ref={footPill} aria-hidden />
          <Btn kind="ghost" icon={<Add20Regular className="i-piu" />} onClick={() => setNewOpen(true)}>Nuovo progetto</Btn>
          <Btn kind="ghost" icon={<Settings20Regular className="i-ruota" />} aria-current={page === 'settings' ? 'page' : undefined} onClick={() => onPage('settings')}>Impostazioni</Btn>
          <Btn kind="ghost" icon={<QuestionCircle20Regular className="i-domanda" />} aria-current={page === 'help' ? 'page' : undefined} onClick={() => onPage('help')}>Guida</Btn>
        </div>
        <div
          className="side-grip" role="separator" aria-orientation="vertical" aria-label="Larghezza della barra dei progetti"
          aria-valuemin={MIN_W} aria-valuemax={MAX_W} aria-valuenow={width} tabIndex={0}
          onPointerDown={drag} onDoubleClick={resetW}
          onKeyDown={(e) => {
            if (e.key === 'ArrowLeft') { e.preventDefault(); setW(width - 16, true); }
            if (e.key === 'ArrowRight') { e.preventDefault(); setW(width + 16, true); }
          }}
        />
      </nav>
      <NewProject open={newOpen} onClose={() => setNewOpen(false)} workspace={paths?.workspace ?? null} onCreated={onSelect} />
    </>
  );
}

const NEW_HINT = 'Parte con Opus, sforzo Alto, Ultracode e permessi Bypass (nessuna conferma): puoi cambiarli prima di avviare.';
function NewProject({ open, onClose, workspace, onCreated }: { open: boolean; onClose: () => void; workspace: string | null; onCreated: (path: string) => void }) {
  const { updateDb, toast } = useApp();
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => { if (open) { setName(''); setErr(''); } }, [open]);

  const create = async () => {
    const n = name.trim();
    if (!n || busy) return;
    setBusy(true); setErr('');
    try {
      const { path, created } = await api.newProject(n);
      let target = path; // se c'è già, il percorso com'è scritto nell'elenco: maiuscole e minuscole possono essere diverse
      await updateDb((d) => {
        d.settings.hidden = d.settings.hidden.filter((h) => h.toLowerCase() !== path.toLowerCase());
        const old = d.projects.find((p) => p.path.toLowerCase() === path.toLowerCase());
        if (old) target = old.path;
        const p: Project = old ?? { name: n, path, pinned: false, launches: 0, lastUsed: null };
        if (created) p.launch ??= newLaunch(); // una cartella che c'era già può contenere codice altrui: niente Bypass senza chiederlo
        if (!old) d.projects.push(p);
      });
      onCreated(target);
      toast(created ? `Progetto “${n}” creato` : `La cartella “${n}” c'era già: ora è nell'elenco`, created ? 'success' : 'info');
      onClose();
    } catch (e) { setErr(String(e)); field.current?.focus(); } finally { setBusy(false); }
  };

  return (
    <Modal
      open={open} onClose={onClose} title="Nuovo progetto" onSubmit={() => void create()}
      actions={<><Btn kind="primary" type="submit" disabled={!name.trim() || busy}>Crea</Btn><Btn kind="ghost" onClick={onClose}>Annulla</Btn></>}
    >
      <Field label="Nome della cartella" error={err} hint={workspace ? `Viene creata in ${workspace}, con un NOTE.md iniziale. ${NEW_HINT}` : `Viene creata nella cartella dei progetti, con un NOTE.md iniziale. ${NEW_HINT}`}>
        {(a) => <input {...a} ref={field} className="field" value={name} spellCheck={false} autoComplete="off" onChange={(e) => setName(e.target.value)} />}
      </Field>
    </Modal>
  );
}
