// Componenti di base su elementi nativi di WebView2: <dialog>, popover, <select>, radio e checkbox veri.
// Tastiera, fuoco e lettori di schermo funzionano perché li gestisce il browser.
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, useSyncExternalStore, type ButtonHTMLAttributes, type CSSProperties, type InputHTMLAttributes, type KeyboardEvent as RKE, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { CheckmarkCircle20Filled, Dismiss16Regular, ErrorCircle20Filled, Info20Filled, Search20Regular, Warning20Filled } from '@fluentui/react-icons';
import type { Intent } from '../ctx';
import type { Opt } from '../lib/options';
import type { Action } from '../lib/actions';
import { EASE, byKey, moves, useFlip, useGlide, useLinger, useRoll } from '../lib/motion';

// ---------- pulsanti ----------
type BtnProps = ButtonHTMLAttributes<HTMLButtonElement> & { kind?: 'plain' | 'primary' | 'ghost'; icon?: ReactNode; small?: boolean };
/** Spento resta raggiungibile con Tab (aria-disabled): chi lo ha appena premuto non perde il posto. */
export function Btn({ kind = 'plain', icon, small, className = '', children, type = 'button', disabled, onClick, ...p }: BtnProps) {
  return (
    <button
      type={type} className={`btn ${kind}${small ? ' small' : ''}${className ? ' ' + className : ''}`} {...p}
      aria-disabled={disabled || undefined} onClick={(e) => { if (disabled) e.preventDefault(); else onClick?.(e); }}
    >
      {icon && <span className="btn-ico" aria-hidden>{icon}</span>}
      {children}
    </button>
  );
}
/** Solo icona: il nome serve a chi usa il lettore di schermo e come suggerimento. */
export function IconBtn({ label, icon, className = '', ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; icon: ReactNode }) {
  return <button type="button" className={`icon-btn ${className}`} aria-label={label} title={label} {...p}><span aria-hidden>{icon}</span></button>;
}

// ---------- attesa ----------
/** Compare dopo 300 ms: per le letture veloci non lampeggia. */
export const Wait = ({ label }: { label?: string }) => (
  <span className="wait" role="status"><i aria-hidden />{label ?? <span className="sr-only">Attendi…</span>}</span>
);

// ---------- campi ----------
/** said: esito da far leggere ai lettori di schermo ("3 progetti", "Nessun comando corrisponde"). La regione c'è sempre, cambia il testo. */
export function Search({ value, onChange, label, inputRef, said, busy, className = '', ...p }: Omit<InputHTMLAttributes<HTMLInputElement>, 'onChange' | 'value'> & {
  value: string; onChange: (v: string) => void; label: string; inputRef?: RefObject<HTMLInputElement>; said?: string; /** Ricerca in corso: la lente cerca. */ busy?: boolean;
}) {
  return (
    <span className={`search${busy ? ' cerca' : ''} ${className}`}>
      <span className="search-ico" aria-hidden><Search20Regular /></span>
      <input ref={inputRef} type="search" className="field" value={value} aria-label={label} spellCheck={false} autoComplete="off" onChange={(e) => onChange(e.target.value)} {...p} />
      {value && <button type="button" className="search-x" aria-label="Cancella" title="Cancella" onClick={(e) => { onChange(''); (e.currentTarget.parentElement?.querySelector('input'))?.focus(); }}><Dismiss16Regular /></button>}
      <span className="sr-only" role="status">{said}</span>
    </span>
  );
}

/** Campo con etichetta sopra, aiuto o errore sotto. */
export function Field({ label, hint, error, children }: { label: string; hint?: ReactNode; error?: string; children: (a: { id: string; 'aria-describedby': string; 'aria-invalid'?: true }) => ReactNode }) {
  const id = useId();
  return (
    <div className="fld">
      <label htmlFor={id}>{label}</label>
      {children({ id, 'aria-describedby': id + 'd', ...(error ? { 'aria-invalid': true as const } : {}) })}
      <p id={id + 'd'} className={error ? 'fld-err' : 'fld-hint'} role={error ? 'alert' : undefined}>{error || hint}</p>
    </div>
  );
}

export function Select({ value, options, onChange, label, id, onHint, describedBy, description }: {
  value: string; options: Opt[]; onChange: (v: string) => void; label?: string; id?: string; onHint?: (o: Opt) => void; describedBy?: string; description?: string;
}) {
  return (
    <select className="select" id={id} aria-label={label} aria-describedby={describedBy} aria-description={description} value={value} onChange={(e) => onChange(e.target.value)}>
      {options.map((o) => <option key={o.value} value={o.value} aria-description={o.hint || undefined} onMouseEnter={() => onHint?.(o)} onFocus={(e) => { e.stopPropagation(); onHint?.(o); }}>{o.label}</option>)}
    </select>
  );
}

export function Switch({ checked, onChange, label, hideLabel, id, describedBy, description }: { checked: boolean; onChange: (v: boolean) => void; label: string; hideLabel?: boolean; id?: string; describedBy?: string; description?: string }) {
  return (
    <label className="switch">
      <input id={id} type="checkbox" role="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} aria-label={hideLabel ? label : undefined} aria-describedby={describedBy} aria-description={description} />
      <span className="switch-t" aria-hidden />
      {!hideLabel && <span>{label}</span>}
    </label>
  );
}

// ---------- scelte sempre visibili ----------
type PickProps = {
  label: string; value: string; options: Opt[]; onChange: (v: string) => void;
  /** Valori non disponibili, con il motivo. */
  off?: Record<string, string>;
  /** Voce sotto il mouse o con il fuoco: la riga di suggerimento la spiega. null = nessuna. */
  onHint?: (o: Opt | null) => void;
};
function usePick({ value, onChange, options, off, onHint }: PickProps) {
  const name = useId();
  const why = Object.values(off ?? {}).join(' ');
  /** Il motivo di un valore spento si legge nella riga di suggerimento: passandoci sopra, o con il fuoco sugli altri. */
  const say = (o: Opt): Opt => (off?.[o.value] ? { ...o, hint: off[o.value] } : why ? { ...o, hint: `${o.hint} ${why}` } : o);
  return (o: Opt) => ({
    label: { onMouseEnter: () => onHint?.(say(o)), onMouseLeave: () => onHint?.(null) },
    input: {
      type: 'radio' as const, name, value: o.value, checked: o.value === (options.some((x) => x.value === value) ? value : options[0].value), disabled: !!off?.[o.value],
      onChange: () => onChange(o.value), onFocus: () => onHint?.(say(o)), onBlur: () => onHint?.(null), 'aria-description': say(o).hint,
    },
  });
}

/** Da due a quattro valori: tutti in vista, uno acceso. */
export function Segments(p: PickProps) {
  const at = usePick(p);
  const box = useRef<HTMLDivElement>(null), pill = useRef<HTMLElement>(null);
  useGlide(box, pill, 'label:has(:checked)', `${p.value}|${p.options.length}`, p.label);
  return (
    <fieldset className="pick">
      <legend>{p.label}</legend>
      <div className="seg" ref={box}>
        <i className="pill" ref={pill} aria-hidden />
        {p.options.map((o) => { const a = at(o); return <label key={o.value} {...a.label}><input {...a.input} /><span>{o.label}</span></label>; })}
      </div>
    </fieldset>
  );
}

/** Ultima fermata di ogni scala. */
const stopAt = new Map<string, number>();
/** Valori in scala: fermate lungo una linea, colorata fino a quella scelta. */
export function Stops(p: PickProps) {
  const at = usePick(p);
  const cur = Math.max(0, p.options.findIndex((o) => o.value === p.value));
  // il treno parte da dov'era, anche se il progetto è cambiato e i comandi si sono ricreati
  const ref = useRef<HTMLDivElement>(null);
  const [x, setX] = useState(() => (moves() ? Math.min(stopAt.get(p.label) ?? cur, p.options.length - 1) : cur));
  const from = useRef(x);
  useLayoutEffect(() => {
    const box = ref.current;
    stopAt.set(p.label, cur);
    if (x === cur || !box) return;
    from.current = x;
    box.dataset.verso = cur > x ? 'avanti' : 'indietro';
    void box.offsetWidth; // disegna la posizione di partenza
    setX(cur);
  }, [cur, x, p.label]);
  return (
    <fieldset className="pick">
      <legend>{p.label}</legend>
      <div className="stops" ref={ref} style={{ '--n': p.options.length, '--x': x } as CSSProperties}>
        <span className="stops-f" aria-hidden />
        {p.options.map((o, i) => {
          const a = at(o);
          return <label key={o.value} className={i <= x ? 'on' : undefined} style={{ '--d': Math.abs(i - from.current) } as CSSProperties} {...a.label}><input {...a.input} /><i aria-hidden /><span>{o.label}</span></label>;
        })}
        <span className="stops-t" aria-hidden />
      </div>
    </fieldset>
  );
}

// ---------- schede ----------
export type TabItem = { id: string; label: string; count?: string | number; view: () => ReactNode };
/** Schede con i loro pannelli. Quella già vista resta montata: filtri, ricerche e righe aperte si ritrovano tornandoci. */
export function Tabs({ items, value, onChange, label }: { items: TabItem[]; value: string; onChange: (v: string) => void; label: string }) {
  const id = useId();
  const [seen] = useState(() => new Set<string>());
  seen.add(value);
  const box = useRef<HTMLDivElement>(null), pill = useRef<HTMLElement>(null);
  useGlide(box, pill, '[aria-selected=true]', value, label);
  // il pannello arriva dal lato della sua scheda; il primo no, ha già la sua entrata
  const was = useRef(value), side = useRef<string | undefined>(undefined);
  if (was.current !== value) { side.current = byKey() ? undefined : items.findIndex((t) => t.id === value) > items.findIndex((t) => t.id === was.current) ? 'destra' : 'sinistra'; was.current = value; }
  const key = (e: RKE<HTMLDivElement>) => {
    const i = items.findIndex((t) => t.id === value);
    const j = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : -2;
    if (j === -2) return;
    e.preventDefault();
    const t = items[(j + items.length) % items.length];
    onChange(t.id);
    e.currentTarget.querySelector<HTMLElement>(`[data-tab="${t.id}"]`)?.focus();
  };
  return (
    <>
      <div className="tabs" role="tablist" aria-label={label} onKeyDown={key} ref={box}>
        <i className="pill" ref={pill} role="presentation" />
        {items.map((t) => (
          <button key={t.id} type="button" role="tab" data-tab={t.id} id={`${id}-${t.id}`} aria-controls={seen.has(t.id) ? `${id}-${t.id}-p` : undefined} aria-selected={t.id === value} tabIndex={t.id === value ? 0 : -1} onClick={() => onChange(t.id)}>
            {t.label}{t.count != null && <> <Roll className="tab-n" text={String(t.count)} /></>}
          </button>
        ))}
      </div>
      {items.map((t) => seen.has(t.id) && (
        <div key={t.id} role="tabpanel" id={`${id}-${t.id}-p`} aria-labelledby={`${id}-${t.id}`} data-verso={t.id === value ? side.current : undefined} hidden={t.id !== value}>{t.view()}</div>
      ))}
    </>
  );
}

// ---------- finestra di dialogo ----------
/** Finestre aperte: gli avvisi vanno dentro l'ultima, fuori sarebbero coperti e non si potrebbero toccare. */
let dialogs: HTMLDialogElement[] = [];
const dialogSubs = new Set<() => void>();
const setDialog = (d: HTMLDialogElement, on: boolean) => { dialogs = on ? [...dialogs, d] : dialogs.filter((x) => x !== d); dialogSubs.forEach((f) => f()); };
const onDialogs = (f: () => void) => { dialogSubs.add(f); return () => { dialogSubs.delete(f); }; };

/** Un clic sullo sfondo chiude (premuto e rilasciato lì), ma non il secondo di un doppio clic: chi l'ha aperta così la vedrebbe sparire. */
export function Modal({ open, onClose, title, children, actions, onSubmit }: {
  open: boolean; onClose: () => void; title: string; children?: ReactNode; actions: ReactNode; onSubmit?: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const at = useRef(0);
  const down = useRef(false);
  const id = useId();
  // mentre le porte si richiudono dentro c'è ancora ciò che c'era, ma non si tocca
  const kept = useRef({ title, children, actions });
  if (open) kept.current = { title, children, actions };
  const on = useLinger(open, 220);
  useLayoutEffect(() => {
    const d = ref.current;
    if (!d || !open) return;
    at.current = performance.now();
    d.toggleAttribute('data-tasti', byKey()); // deciso all'apertura: un clic dopo un tasto non la fa ripartire
    d.showModal();
    setDialog(d, true);
    return () => { setDialog(d, false); d.close(); };
  }, [open]);
  if (!on) return <dialog ref={ref} className="modal" />;
  const show = kept.current;
  const body = (
    <>
      <h2 id={id}>{show.title}</h2>
      <div className="modal-b" id={id + 'b'}>{show.children}</div>
      <div className="modal-a">{show.actions}</div>
    </>
  );
  return (
    <dialog
      ref={ref} className="modal" {...(!open && { inert: '' })} aria-labelledby={id} aria-describedby={onSubmit ? undefined : id + 'b'}
      onCancel={(e) => { e.preventDefault(); onClose(); }}
      onMouseDown={(e) => { down.current = e.target === e.currentTarget && e.detail < 2 && e.timeStamp - at.current > 300; }}
      onClick={(e) => { if (down.current && e.target === e.currentTarget) onClose(); down.current = false; }}
    >
      {onSubmit ? <form className="modal-in" onSubmit={(e) => { e.preventDefault(); onSubmit(); }}>{body}</form> : <div className="modal-in">{body}</div>}
    </dialog>
  );
}

// ---------- menu ----------
export type MenuAt = { x: number; y: number } | HTMLElement;
export type MenuReq = { label: string; items: Action[]; at: MenuAt };

/** Un solo menu per tutta l'app: si apre al mouse o sotto il suo pulsante, sempre dentro la finestra. */
export function MenuHost({ req, onClose }: { req: MenuReq | null; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const last = useRef<MenuReq | null>(null); // le voci restano finché il menu non si è riavvolto
  if (req) last.current = req;
  const r = last.current;
  // si chiude prima di togliere le voci: così il browser riporta il fuoco dov'era
  const shut = () => { if (ref.current?.matches(':popover-open')) ref.current.hidePopover(); onClose(); };

  useLayoutEffect(() => {
    const m = ref.current;
    if (!m || !req) return;
    const back = document.activeElement as HTMLElement | null;
    delete m.dataset.su;
    m.toggleAttribute('data-tasti', byKey());
    // si misura prima di aprirlo: da che parte si srotola va deciso prima del primo fotogramma
    m.style.visibility = 'hidden'; m.style.display = 'block';
    const r = m.getBoundingClientRect();
    m.style.visibility = m.style.display = '';
    void m.offsetWidth;
    const a = req.at instanceof HTMLElement ? req.at.getBoundingClientRect() : null;
    let x = a ? a.right - r.width : (req.at as { x: number }).x;
    let y = a ? a.bottom + 4 : (req.at as { y: number }).y;
    if (y + r.height > innerHeight - 8) { y = a ? a.top - r.height - 4 : y - r.height; m.dataset.su = ''; }
    x = Math.max(8, Math.min(x, innerWidth - r.width - 8));
    m.style.left = `${x}px`;
    m.style.top = `${Math.max(8, y)}px`;
    m.showPopover();
    m.querySelector<HTMLElement>('[role^="menuitem"]:not(:disabled)')?.focus();
    const t = (e: Event) => { if ((e as ToggleEvent).newState === 'closed') close.current(); };
    m.addEventListener('toggle', t);
    return () => {
      m.removeEventListener('toggle', t);
      const inside = m.contains(document.activeElement);
      if (m.matches(':popover-open')) m.hidePopover();
      if (inside && back?.isConnected) back.focus();
    };
  }, [req]);

  const key = (e: RKE<HTMLDivElement>) => {
    const list = [...(ref.current?.querySelectorAll<HTMLElement>('[role^="menuitem"]:not(:disabled)') ?? [])];
    const i = list.indexOf(document.activeElement as HTMLElement);
    const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (e.key === 'Tab') { e.preventDefault(); shut(); return; }
    if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); list[e.key === 'Home' ? 0 : list.length - 1]?.focus(); return; }
    if (!step) return;
    e.preventDefault();
    list[(i + step + list.length) % list.length]?.focus();
  };

  return (
    <div
      ref={ref} popover="auto" className="menu" role="menu" aria-label={r?.label} onKeyDown={key} onContextMenu={(e) => e.preventDefault()}
      onBlur={(e) => { if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) shut(); }}
    >
      {r?.items.map((a) => (a.swatches ? (
        <div key={a.id} className="menu-sw" role="group" aria-label={a.label}>
          <span className="menu-l">{a.label}</span>
          <div>
            {a.swatches.map((s) => (
              <button
                key={s.id} type="button" role="menuitemradio" aria-checked={s.on} aria-label={s.name} title={s.name} tabIndex={-1}
                style={{ background: s.color }} onClick={() => { shut(); s.run(); }}
              />
            ))}
          </div>
        </div>
      ) : (
        <button key={a.id} type="button" role="menuitem" tabIndex={-1} disabled={a.disabled} onClick={() => { shut(); a.run?.(); }}>
          <span className="menu-i" aria-hidden>{a.icon}</span><span>{a.label}</span>
        </button>
      )))}
    </div>
  );
}

// ---------- avvisi ----------
export type ToastMsg = { id: number; at: number; text: string; intent: Intent };
const ICON = { success: <CheckmarkCircle20Filled />, info: <Info20Filled />, warning: <Warning20Filled />, error: <ErrorCircle20Filled /> };

/** Gli errori restano finché non si chiudono; gli altri se ne vanno da soli, ma non sotto il mouse o con il fuoco. */
function ToastCard({ m, onDone: drop }: { m: ToastMsg; onDone: (id: number) => void }) {
  const [hold, setHold] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const gone = useRef(false);
  useLayoutEffect(() => {
    const e = ref.current;
    if (e && moves()) e.animate({ translate: [`${e.offsetWidth + 40}px 0`, '0 0'] }, { duration: 760, easing: EASE.spring, fill: 'backwards' });
  }, []);
  /** Riparte verso destra, da dov'era arrivato. */
  const onDone = useCallback((id: number) => {
    const e = ref.current;
    if (!e || !moves()) { drop(id); return; }
    if (gone.current) return;
    gone.current = true;
    e.animate({ translate: `${e.offsetWidth + 40}px 0` }, { duration: 220, easing: EASE.leave, fill: 'forwards' });
    window.setTimeout(() => drop(id), 230); // a tempo e non a fine animazione: a finestra nascosta le animazioni si fermano
  }, [drop]);
  const timed = !hold && m.intent !== 'error';
  useEffect(() => {
    if (!timed) return;
    const t = window.setTimeout(() => onDone(m.id), 3500);
    return () => window.clearTimeout(t);
  }, [timed, m, onDone]);
  return (
    <div ref={ref} data-k={m.id} className={`toast ${m.intent}${timed ? ' conta' : ''}`} onMouseEnter={() => setHold(true)} onMouseLeave={() => setHold(false)} onFocus={() => setHold(true)} onBlur={() => setHold(false)}>
      <span className="toast-i" aria-hidden>{ICON[m.intent]}</span>
      <span className="toast-t">{m.text}</span>
      <IconBtn label="Chiudi l'avviso" icon={<Dismiss16Regular className="i-chiudi" />} onClick={() => onDone(m.id)} />
    </div>
  );
}
/** Popover manuale nella finestra di dialogo aperta, se c'è. Le due regioni per i lettori di schermo ci sono sempre: si legge solo l'avviso aggiunto. */
export function Toasts({ list, onDone }: { list: ToastMsg[]; onDone: (id: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const host = useSyncExternalStore(onDialogs, () => dialogs[dialogs.length - 1] ?? null);
  const n = list.length;
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (el.matches(':popover-open')) el.hidePopover();
    if (n) el.showPopover();
  }, [n, host]);
  useFlip(ref, list.map((m) => m.id).join(), { page: true, born: null });
  const said = (error: boolean) => list.filter((m) => (m.intent === 'error') === error).map((m) => <p key={m.id}>{m.text}</p>);
  return createPortal(
    <>
      <div ref={ref} popover="manual" data-flip className="toasts" role="region" aria-label="Avvisi">{list.map((m) => <ToastCard key={m.id} m={m} onDone={onDone} />)}</div>
      <div className="sr-only"><div role="status" aria-atomic="false">{said(false)}</div><div role="alert" aria-atomic="false">{said(true)}</div></div>
    </>, host ?? document.body,
  );
}

// ---------- pezzi di pagina ----------
/** Testo breve che cambia girando come un tabellone. end: numero, si allinea a destra e muove solo le cifre diverse. first: gira anche quando compare. */
export function Roll({ text, className = '', end = true, first }: { text: string; className?: string; end?: boolean; first?: boolean }) {
  return <span ref={useRoll<HTMLSpanElement>(text, { end, first })} className={`gira ${className}`}>{text}</span>;
}

/** Sigla del progetto su fondo del suo colore. */
export const Plate = ({ code, color, on, big }: { code: string; color: string; on: string; big?: boolean }) => (
  <span className={`plate${big ? ' big' : ''}`} style={{ background: color, color: on }} aria-hidden>{code}</span>
);

/** Messaggio che resta nella pagina, con l'eventuale azione. */
export const Notice = ({ intent = 'warning', children, action }: { intent?: Intent; children: ReactNode; action?: ReactNode }) => (
  <div className={`notice ${intent}`} role="note"><span className="toast-i" aria-hidden>{ICON[intent]}</span><span className="notice-t">{children}</span>{action}</div>
);

/** Un elenco è una sola fermata di Tab: ci si entra sull'ultima riga usata (o su `start`), poi si va con le frecce. */
export function useRove(ids: string[], start?: string | null) {
  const [at, setAt] = useState<string | null>(null);
  // una riga sparita (progetto nascosto, filtro) non lascia l'elenco senza fermata
  const cur = [at, start].find((x) => x != null && ids.includes(x)) ?? ids[0];
  return { tab: (id: string) => (id === cur ? 0 : -1), focus: (id: string) => () => setAt(id), reset: () => setAt(null) };
}

/** Frecce su e giù tra i pulsanti principali delle righe di un elenco ([data-row]). */
export function rowKeys(e: RKE<HTMLElement>, onTop?: () => void) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (!step || !(e.target as HTMLElement).matches('[data-row]')) return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('[data-row]')];
  const j = rows.indexOf(e.target as HTMLElement) + step;
  e.preventDefault();
  if (j < 0) onTop?.();
  else rows[Math.min(j, rows.length - 1)]?.focus();
}
