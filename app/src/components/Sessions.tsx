// Sessioni del progetto: fermate lungo la linea, la più recente in alto. Filtro per titolo, ricerca nei messaggi, archiviate.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent as RKE, type MouseEvent as RME, type ReactNode, type Ref } from 'react';
import { flushSync } from 'react-dom';
import { Warning16Filled } from '@fluentui/react-icons';
import { api, type SearchHit, type SessionRow } from '../lib/api';
import { sessionActions, type SessionDo } from '../lib/actions';
import { fmtDate, fmtFull, fmtTok, modelShort } from '../lib/format';
import { liveText, useTick, windowOf } from '../lib/live';
import { MODELS } from '../lib/options';
import { byKey, newStop, useFlip, useFresh } from '../lib/motion';
import { useApp } from '../ctx';
import { Btn, Search, Wait, rowKeys, useRove } from './ui';

const FIRST = 10;
const modelName = (m: string | null) => { const s = modelShort(m); return MODELS.find((o) => o.value === s)?.label ?? s; };
/** Doppio clic partito da un pulsante della riga: agisce già il pulsante. */
const onButton = (e: { target: EventTarget }) => !!(e.target as HTMLElement).closest('button');

/** La linea si traccia quando compare. Non se ricompare mentre si scrive un filtro (still) o per un tasto (Invio, Esc). */
function Line({ still, children, on }: { still?: boolean; children: ReactNode; on?: Ref<HTMLUListElement> }) {
  const fresh = useFresh(1100);
  const [draw] = useState(() => !still && !byKey());
  return <ul className={draw && fresh ? 'line entra' : 'line'} ref={on} onKeyDown={(e: RKE<HTMLUListElement>) => rowKeys(e)}>{children}</ul>;
}

type Props = { sessions: SessionRow[] | null; isArch: (s: SessionRow) => boolean; warn: number; path: string; go: SessionDo };

export function Sessions({ sessions, isArch, warn, path, go }: Props) {
  const { toast, live, ui, menu } = useApp();
  const [q, setQ] = useState('');
  const [all, setAll] = useState(false);
  const [showArch, setShowArch] = useState(false);
  const [hits, setHits] = useState<{ q: string; list: SearchHit[] } | null>(null);
  const [searching, setSearching] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  useTick(!!sessions?.some((s) => live.byId.has(s.id)));

  const nArch = useMemo(() => sessions?.filter(isArch).length ?? 0, [sessions, isArch]);
  const rows = useMemo(() => {
    const s = q.trim().toLowerCase();
    return (sessions ?? []).filter((r) => (showArch || !isArch(r)) && (!s || r.title.toLowerCase().includes(s) || (r.first ?? '').toLowerCase().includes(s)));
  }, [sessions, q, showArch, isArch]);
  const shown = all || q ? rows : rows.slice(0, FIRST);
  const byId = useMemo(() => new Map((sessions ?? []).map((s) => [s.id, s])), [sessions]);
  const rove = useRove(hits ? hits.list.map((h) => h.id) : shown.map((s) => s.id));
  useEffect(rove.reset, [q, hits, showArch]); // eslint-disable-line react-hooks/exhaustive-deps

  // sessione nuova, archiviate, altre: le righe si fanno posto. Mai mentre si scrive un filtro
  const box = useRef<HTMLDivElement>(null);
  const wasQ = useRef(q);
  useFlip(box, hits ? 'hits' : `${shown.map((s) => s.id).join()}|${rows.length > shown.length}`, { on: !q && !wasQ.current && !hits, born: newStop });
  useEffect(() => { wasQ.current = q; }, [q]);

  // vale solo l'ultima ricerca: cambiare o cancellare il testo la annulla
  const seq = useRef(0);
  const change = (v: string) => { seq.current++; setQ(v); setHits(null); setSearching(false); };
  const search = async () => {
    const s = q.trim();
    if (!s) return;
    const n = ++seq.current;
    field.current?.focus(); // il pulsante "Cerca nei tuoi messaggi" sparisce
    setSearching(true);
    try {
      const found = await api.searchSessions(path, s);
      if (n === seq.current) setHits({ q: s, list: found });
    } catch (e) { if (n === seq.current) toast(`Ricerca non riuscita: ${e}`, 'error'); } finally { if (n === seq.current) setSearching(false); }
  };

  /** Il fuoco passa alla prima riga comparsa. */
  const more = () => { flushSync(() => setAll(true)); list.current?.querySelectorAll<HTMLElement>('[data-row]')[FIRST]?.focus(); };
  const found = !q.trim() ? ''
    : hits ? (hits.list.length ? `${hits.list.length} ${hits.list.length === 1 ? 'sessione contiene' : 'sessioni contengono'} “${hits.q}”` : `Nessuno dei tuoi messaggi contiene “${hits.q}”.`)
      : rows.length ? `${rows.length} ${rows.length === 1 ? 'titolo corrisponde' : 'titoli corrispondono'}` : 'Nessun titolo corrisponde.';

  const row = (s: SessionRow, snippet?: string) => {
    const lv = live.byId.get(s.id);
    const mine = !!windowOf(lv, ui.opened);
    const long = (s.ctx ?? 0) >= warn;
    const arch = isArch(s);
    const ctxMenu = (e: RME) => {
      e.preventDefault();
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      menu({ label: s.title, items: sessionActions(s, !!lv, mine, go), at: { x: e.clientX || r.left + 40, y: e.clientY || r.bottom } });
    };
    return (
      <li key={s.id} data-k={s.id} data-id={s.id} className={`stop${lv ? ` live ${lv.status}` : ''}${arch ? ' arch' : ''}`} onDoubleClick={(e) => { if (!onButton(e)) go.resume(s); }} onContextMenu={ctxMenu}>
        <i className="stop-i" aria-hidden />
        <span className="stop-t">
          <span className="ellipsis" title={s.first && s.first !== s.title ? `${s.title}\n\n${s.first}` : s.title}>{s.title}</span>
          {snippet ? <small className="stop-s">{snippet}</small> : s.first && s.first !== s.title && <span className="stop-f ellipsis">{s.first}</span>}
        </span>
        {arch && <span className="stop-a">archiviata</span>}
        {lv ? <span className="stop-l">{liveText(lv)}</span> : (
          <>
            <span className="stop-m">{modelName(s.model)}</span>
            <span className={`stop-c${long ? ' warn-text' : ''}`} title={long ? 'Sessione lunga: riprenderla rilegge tutto il contesto' : s.ctx != null ? 'Token di contesto' : undefined}>
              {long && <Warning16Filled aria-label="Sessione lunga" />}{s.ctx != null ? fmtTok(s.ctx) : ''}
            </span>
            <span className="stop-d" title={fmtFull(s.mtime)}>{fmtDate(s.mtime)}</span>
          </>
        )}
        <button
          type="button" data-row tabIndex={rove.tab(s.id)} onFocus={rove.focus(s.id)} className="btn ghost small" onClick={() => (mine ? go.focus(s) : go.resume(s))}
          aria-label={mine ? `Vai alla finestra di ${s.title}, ${liveText(lv!)}` : `Riprendi ${s.title}, ${lv ? liveText(lv) : fmtDate(s.mtime)}`}
        >
          {mine ? 'Vai' : 'Riprendi'}
        </button>
      </li>
    );
  };

  return (
    <div className="sessions" ref={box} data-flip>
      <div className="tools">
        <Search inputRef={field} value={q} busy={searching} said={searching ? '' : found} label="Filtra le sessioni" placeholder="Filtra o cerca nei tuoi messaggi" onChange={change} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void search(); } if (e.key === 'Escape' && q) { e.preventDefault(); change(''); } }} />
      </div>

      {q.trim() && (
        <div className="found">
          <span>{found}</span>
          {hits ? <Btn small kind="ghost" onClick={() => setHits(null)}>Torna all'elenco</Btn>
            : searching ? <Wait label="Ricerca nei tuoi messaggi…" />
              : <Btn small onClick={() => void search()}>Cerca nei tuoi messaggi<kbd>Invio</kbd></Btn>}
        </div>
      )}

      {hits ? <Line key="hits">{hits.list.map((h) => row(byId.get(h.id) ?? h.session, h.snippet))}</Line>
        : sessions == null ? <div className="pad"><Wait label="Lettura delle sessioni…" /></div>
          : (
            <>
              {shown.length > 0 && <Line key="line" still={!!q} on={list}>{shown.map((s) => row(s))}</Line>}
              {!rows.length && !q && <p className="pad muted">Nessuna sessione in questo progetto. La prima nasce con “Nuova sessione”.</p>}
              {(rows.length > shown.length || nArch > 0) && (
                <div className="more" data-k="more">
                  {rows.length > shown.length && <Btn small onClick={more}>Mostra altre {rows.length - shown.length}</Btn>}
                  {nArch > 0 && <Btn small kind="ghost" onClick={() => setShowArch(!showArch)}>{showArch ? 'Nascondi archiviate' : `Mostra archiviate (${nArch})`}</Btn>}
                </div>
              )}
            </>
          )}
    </div>
  );
}
