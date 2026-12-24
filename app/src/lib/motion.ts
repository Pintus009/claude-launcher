// Movimento. Scene, tempi e curve sono disegnati in OpenPencil: design/animazioni-5.3.fig (si rifà con design/strumenti/animazioni.mjs).
// Il CSS (styles/moto.css) fa ciò che parte da uno stato; qui sta ciò che ha bisogno di una misura: scorrere da un posto a un altro, tabelloni, treni.
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';

export type MotionPref = '' | 'on' | 'off';

// ---------- acceso o spento ----------
const mq = matchMedia('(prefers-reduced-motion: reduce)');
const root = document.documentElement;
let pref: MotionPref = '';
const apply = () => { root.dataset.moto = pref === 'on' || (pref !== 'off' && !mq.matches) ? 'si' : 'no'; };
mq.addEventListener('change', apply);
apply();
/** '' = come Windows (Impostazioni, Accessibilità, Effetti visivi). */
export const setMotion = (p: MotionPref | undefined) => { pref = p ?? ''; apply(); };
export const systemStill = () => mq.matches;
export const moves = () => root.dataset.moto === 'si';

// ciò che nasce da un tasto è immediato: lo legge il CSS di menu e finestre
addEventListener('keydown', (e) => { if (!['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) root.dataset.da = 'tasti'; }, true);
addEventListener('pointerdown', () => { root.dataset.da = 'mouse'; }, true);
export const byKey = () => root.dataset.da === 'tasti';

// ---------- curve di OpenPencil ----------
export const EASE = {
  out: 'cubic-bezier(.23, 1, .32, 1)',
  move: 'cubic-bezier(.77, 0, .175, 1)',
  /** Arriva veloce e frena a lungo. */
  brake: 'cubic-bezier(.16, 1, .3, 1)',
  /** Parte piano ed esce di scena: solo per ciò che se ne va. */
  leave: 'cubic-bezier(.6, 0, .9, .4)',
  /** GENTLE_SPRING, come la esporta OpenPencil. */
  spring: 'linear(0, .029, .101, .198, .308, .42, .528, .627, .714, .789, .852, .902, .942, .972, .995, 1.01, 1.02, 1.026, 1.028, 1.028, 1.027, 1.024, 1.021, 1.018, 1.015, 1.012, 1.01, 1.007, 1.005, 1.004, 1.002, 1.001, 1, 1, 1, .999, .999, .999, .999, .999, 1)',
};

// ---------- apertura ----------
/** La finestra nasce nascosta: la prima scena aspetta ferma e parte quando si vede (App.tsx). */
root.dataset.scena = 'attesa';
export function openScene() {
  if (root.dataset.scena !== 'attesa') return;
  root.dataset.scena = 'apertura';
  dispatchEvent(new Event('scena'));
  // le animazioni avviate da qui (tabelloni, treno) erano in pausa come quelle del CSS
  document.getAnimations().forEach((a) => { if (a.playState === 'paused') a.play(); });
  setTimeout(() => { delete root.dataset.scena; }, 1500);
}
/** Avvia un'animazione; prima che la finestra si veda resta ferma sul primo fotogramma. */
function play(el: Element, frames: Keyframe[] | PropertyIndexedKeyframes, o: KeyframeAnimationOptions) {
  const a = el.animate(frames, { fill: 'backwards', ...o });
  if (root.dataset.scena === 'attesa') a.pause();
  return a;
}

// ---------- scelta che scorre ----------
type Box = { l: number; r: number; t: number; b: number };
/** Ultima posizione di ogni gruppo con un nome: cambiando progetto i comandi si ricreano, ma la scelta scorre da dov'era. */
const places = new Map<string, Box>();

/** Muove `pill` (un elemento assoluto dentro `box`) sull'elemento scelto. Il lato davanti va più svelto di quello dietro, come un treno che si allunga in partenza. */
export function useGlide(box: RefObject<HTMLElement>, pill: RefObject<HTMLElement>, sel: string, dep: unknown, name?: string) {
  const at = useRef<Box | null>(null);
  useLayoutEffect(() => {
    const b = box.current, p = pill.current;
    if (!b || !p) return;
    const target = b.querySelector<HTMLElement>(sel);
    const put = (x: Box) => { p.style.inset = `${x.t}px ${x.r}px ${x.b}px ${x.l}px`; };
    const measure = (): Box | null => {
      if (!target || !target.offsetWidth) return null;
      const l = target.offsetLeft, t = target.offsetTop;
      return { l, t, r: b.clientWidth - l - target.offsetWidth, b: b.clientHeight - t - target.offsetHeight };
    };
    const same = (x: Box, y: Box | null) => !!y && x.l === y.l && x.r === y.r && x.t === y.t && x.b === y.b;
    const still = (x: Box) => { p.style.transition = 'none'; put(x); void p.offsetWidth; p.style.transition = ''; };
    const go = (animate: boolean) => {
      const to = measure();
      // niente di scelto qui (Impostazioni, Guida): si ritira verso sinistra
      if (!to) { if (target) return; const o = at.current; at.current = null; p.dataset.vuota = ''; if (o) put({ ...o, r: b.clientWidth - o.l }); return; }
      const first = !at.current;
      if (same(to, at.current)) return;
      const from = at.current ?? (name ? places.get(name) : undefined) ?? ('vuota' in p.dataset ? { ...to, r: b.clientWidth - to.l } : null);
      delete p.dataset.vuota;
      if (first) still(animate && from ? from : to);
      if (from) p.dataset.verso = to.l - from.l + (to.t - from.t) >= 0 ? 'avanti' : 'indietro';
      if (animate) put(to); else still(to);
      at.current = to;
      if (name) places.set(name, to);
    };
    go(moves());
    // caratteri caricati, numeri nelle schede, finestra ridimensionata: si rimette al posto senza scorrere
    const o = new ResizeObserver(() => go(false));
    o.observe(b);
    for (const c of b.children) if (c !== p) o.observe(c); // anche i vicini: se cambiano misura spostano quello scelto
    if (target) o.observe(target);
    return () => o.disconnect();
  }, [dep]); // eslint-disable-line react-hooks/exhaustive-deps
}

// ---------- elenchi che si riordinano ----------
const shiftOf = (el: Element) => { const [x, y] = getComputedStyle(el).translate.split(' ').map(parseFloat); return { x: x || 0, y: y || 0 }; };

type FlipOpts = {
  /** Falso mentre si scrive un filtro: le righe si spostano e basta. */
  on?: boolean;
  /** Come entra un elemento nuovo (tail: dopo di lui non ce ne sono di vecchi; n: quanti nuovi si vedono); null = ci pensa lui. */
  born?: ((e: HTMLElement, i: number, tail: boolean, n: number) => void) | null;
  /** Posizioni nella finestra e non nell'elenco: per ciò che è ancorato in basso. */
  page?: boolean;
};
/** Gli elementi con data-k scivolano dal posto di prima a quello nuovo quando cambia `key`. L'elenco ha data-flip: se ce n'è uno dentro l'altro, ognuno muove i suoi. */
export function useFlip(host: RefObject<HTMLElement>, key: string, { on = true, born = enter, page = false }: FlipOpts = {}) {
  const was = useRef<Map<string, number> | null>(null);
  useLayoutEffect(() => {
    const h = host.current;
    if (!h) return;
    if (!h.getClientRects().length) { was.current = null; return; } // scheda nascosta: niente da misurare
    const els = [...h.querySelectorAll<HTMLElement>('[data-k]')].filter((e) => e.parentElement?.closest('[data-flip]') === h);
    // posizioni nel layout, senza le animazioni in corso né lo scorrimento
    const top = page ? innerHeight : h.getBoundingClientRect().top - h.scrollTop;
    const now = new Map<string, number>(), live = new Map<HTMLElement, number>();
    for (const e of els) { const s = shiftOf(e).y; live.set(e, s); now.set(e.dataset.k!, e.getBoundingClientRect().top - top - s); }
    const old = was.current;
    was.current = now;
    if (!old?.size || !on || !moves() || root.dataset.scena) return;
    // ciò che è fuori dalla finestra, prima e dopo, non si anima
    const seen = els.filter((e) => { const to = now.get(e.dataset.k!)!, y = old.get(e.dataset.k!) ?? to; return Math.min(y, to) + top < innerHeight && Math.max(y, to) + top + e.offsetHeight > 0; });
    const fresh = seen.filter((e) => !old.has(e.dataset.k!));
    for (const e of seen) {
      const y = old.get(e.dataset.k!), to = now.get(e.dataset.k!)!;
      if (y === undefined) { born?.(e, fresh.indexOf(e), !els.slice(els.indexOf(e) + 1).some((x) => x.parentElement === e.parentElement && old.has(x.dataset.k!)), fresh.length); continue; }
      const d = y + live.get(e)! - to;
      if (Math.abs(d) < 1 || Math.abs(d) > innerHeight * 1.5) continue;
      e.getAnimations().forEach((a) => { if (a.id === 'posto') a.cancel(); });
      // 'add': un avviso che sta entrando o uscendo di lato continua la sua strada
      const a = play(e, { translate: [`0 ${d}px`, '0 0'] }, { duration: 340, easing: EASE.out, id: 'posto', composite: 'add' });
      if (Math.abs(d) > e.offsetHeight * 1.5) { // passa davanti alle altre, con il suo fondo
        e.dataset.passa = '';
        const end = () => { if (!e.getAnimations().some((x) => x.id === 'posto' && x !== a)) delete e.dataset.passa; };
        a.finished.then(end, end);
      }
    }
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
}
/** Una riga nuova esce dalla linea, da sinistra. */
const enter = (e: HTMLElement, i: number) => play(e, { translate: ['-20px 0', '0 0'], clipPath: ['inset(0 100% 0 0)', 'inset(0 -40px 0 0)'] }, { duration: 380, delay: 60 + Math.min(i, 12) * 28, easing: EASE.out });

/** Una sessione nuova: in fondo la linea si allunga verso il basso; in mezzo la linea c'è già e si scopre il resto, mentre le righe sotto si spostano. */
export const newStop = (e: HTMLElement, i: number, tail: boolean, n: number) => {
  const each = Math.min(60, 300 / n), delay = tail ? i * each : 0; // una riga dopo l'altra: la linea non si spezza
  if (tail) play(e, { clipPath: ['inset(0 0 100% 0)', 'inset(0 -40px 0 -8px)'] }, { duration: each, delay, easing: 'linear' });
  else play(e, { clipPath: ['0', '100%'].map((y) => `polygon(0 0, 100% 0, 100% ${y}, 30px ${y}, 30px 100%, 0 100%)`) }, { duration: 340, easing: EASE.out });
  const dot = e.querySelector('.stop-i'), text = e.querySelector('.stop-t');
  if (dot) play(dot, { scale: ['.01', '1'] }, { duration: 520, delay: delay + 60, easing: EASE.spring });
  if (text) play(text, { translate: ['-26px 0', '0 0'], clipPath: ['inset(0 100% 0 0)', 'inset(0)'] }, { duration: 420, delay: delay + 60, easing: EASE.out });
};
/** La puntina si pianta sul progetto appena fissato. */
export const stick = (e: Element) => { if (moves()) play(e, { translate: ['3px -14px', '0 0'], rotate: ['50deg', '0deg'] }, { duration: 560, delay: 180, easing: EASE.spring }); };

/** Vero per `ms` dopo la nascita del componente: chi compare più tardi nello stesso elenco non rifà l'entrata. */
export function useFresh(ms: number) {
  const [fresh, set] = useState(true);
  useEffect(() => {
    let t = 0;
    const go = () => { t = window.setTimeout(() => set(false), ms); };
    if (root.dataset.scena === 'attesa') addEventListener('scena', go, { once: true }); else go();
    return () => { removeEventListener('scena', go); window.clearTimeout(t); };
  }, [ms]);
  return fresh;
}

// ---------- tabellone ----------
type Glyph = { c: string; x: number };
const boards = new WeakMap<HTMLElement, Glyph[]>();

/** Posizione di ogni carattere così com'è scritto, spaziatura tra lettere compresa. */
function glyphs(el: HTMLElement): Glyph[] {
  const n = [...el.childNodes].find((x) => x.nodeType === 3) as Text | undefined;
  if (!n) return [];
  const box = el.getBoundingClientRect(), r = document.createRange(), out: Glyph[] = [];
  // titolo tagliato: la copia finisce con i puntini, come quello vero
  let end = box.right + 1, cut = false;
  if (el.scrollWidth > el.clientWidth + 1) {
    const dots = document.createElement('span');
    dots.textContent = '…';
    el.append(dots);
    end = box.right - dots.getBoundingClientRect().width;
    dots.remove();
    cut = true;
  }
  for (let i = 0; i < n.data.length; ) {
    const c = String.fromCodePoint(n.data.codePointAt(i)!);
    r.setStart(n, i); r.setEnd(n, i + c.length);
    const q = r.getBoundingClientRect();
    if (cut ? q.right > end : q.left > end) { if (cut) out.push({ c: '…', x: q.left - box.left }); break; }
    out.push({ c, x: q.left - box.left });
    i += c.length;
  }
  return out;
}

/** Il testo nuovo gira al posto di quello vecchio, un carattere dopo l'altro. Il testo vero resta nella pagina: qui si muove solo la sua copia, disegnata dal CSS. */
export function useRoll<T extends HTMLElement>(text: string, o: { end?: boolean; first?: boolean; step?: number; delay?: number } = {}) {
  const ref = useRef<T>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.querySelector(':scope > .tab-r')?.remove();
    delete el.dataset.gira;
    const old = boards.get(el), now = glyphs(el);
    boards.set(el, now);
    if (!moves() || !now.length || (!old && !o.first)) return;
    const view = document.createElement('i');
    view.className = 'tab-r';
    view.ariaHidden = 'true';
    view.style.color = getComputedStyle(el).color;
    const run: Animation[] = [];
    const put = (g: Glyph, into: boolean, i: number, turn: boolean) => {
      const s = document.createElement('i');
      s.dataset.c = g.c;
      s.style.left = `${g.x}px`;
      view.append(s);
      if (!turn) return;
      const step = Math.min(o.step ?? 16, 240 / Math.max(now.length, old?.length ?? 0, 1));
      run.push(play(s, { translate: into ? ['0 110%', '0 0'] : ['0 0', '0 -110%'] }, { duration: 380, delay: (o.delay ?? 0) + i * step, easing: EASE.out, fill: 'both' }));
    };
    // i numeri si incolonnano a destra, e le cifre uguali restano ferme
    const pair = (i: number) => (o.end ? (old?.length ?? 0) - now.length + i : i);
    old?.forEach((g, i) => { const j = o.end ? now.length - old.length + i : i; if (!(o.end && now[j]?.c === g.c)) put(g, false, i, true); });
    now.forEach((g, i) => put(g, true, i, !(o.end && old?.[pair(i)]?.c === g.c)));
    if (!run.length) return;
    el.append(view);
    el.dataset.gira = '';
    const end = () => { view.remove(); if (!el.querySelector(':scope > .tab-r')) delete el.dataset.gira; };
    void Promise.allSettled(run.map((a) => a.finished)).then(end);
  }, [text]); // eslint-disable-line react-hooks/exhaustive-deps
  return ref;
}

// ---------- treni ----------
/** Il treno del progetto attraversa la fascia e scopre il colore nuovo. Se ne parte un altro prima che esca, viaggia dietro. */
export function passTrain(band: HTMLElement, before: string, slow: boolean) {
  if (!moves()) return;
  const t = document.createElement('i');
  t.className = 'treno';
  t.ariaHidden = 'true';
  t.style.setProperty('--prima', before);
  t.append(document.createElement('i'));
  band.prepend(t);
  const w = band.clientWidth;
  const a = play(t, { translate: ['-200px 0', `${w}px 0`] }, { duration: slow ? 900 : 560, easing: slow ? 'cubic-bezier(.3, .3, .2, 1)' : 'cubic-bezier(.25, .4, .25, 1)', fill: 'both' });
  const end = () => t.remove();
  a.finished.then(end, end);
}

/** Partenza: il triangolo scatta in avanti, sotto passa il treno. Niente attraversa la scritta. */
export function depart(btn: HTMLElement | null) {
  if (!btn || !moves()) return;
  const icon = btn.querySelector('.btn-ico svg'), w = btn.clientWidth;
  btn.animate({ scale: ['1', '.97', '1'] }, { duration: 420, easing: EASE.out });
  icon?.animate([{ translate: '0 0', easing: EASE.out }, { translate: '7px 0', offset: 0.22, easing: EASE.spring }, { translate: '0 0' }], { duration: 760 });
  const t = document.createElement('i');
  t.className = 'binario';
  t.ariaHidden = 'true';
  btn.append(t);
  const end = () => t.remove();
  t.animate({ translate: ['-120px 0', `${w}px 0`] }, { duration: 620, easing: EASE.move, fill: 'both' }).finished.then(end, end);
}
/** Partenza da una fermata: un anello si allarga dal punto della sessione. */
export function ring(stop: HTMLElement | null) {
  if (!stop || !moves()) return;
  stop.animate({ scale: ['1', '1.5', '1'] }, { duration: 520, easing: EASE.spring });
  const t = document.createElement('i');
  t.className = 'anello';
  stop.append(t);
  const end = () => t.remove();
  t.animate({ opacity: [1, 0] }, { duration: 560, fill: 'both' });
  t.animate({ scale: ['1', '3.4'] }, { duration: 560, easing: EASE.out, fill: 'both' }).finished.then(end, end);
}
/** Frenata brusca: qualcosa non è partito. */
export function jolt(el: Element | null) {
  if (el && moves()) el.animate({ translate: ['0 0', '7px 0', '-5px 0', '3px 0', '-1px 0', '0 0'] }, { duration: 340, easing: 'ease-out' });
}

// ---------- pieghe ----------
/** Un elenco che si apre e si chiude: resta montato finché non è richiuso. Invertibile a metà. */
export function useFold(open: boolean) {
  const ref = useRef<HTMLElement>(null);
  const [shown, setShown] = useState(open);
  const first = useRef(true);
  const run = useRef<Animation | null>(null);
  if (open && !shown) setShown(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (first.current) { first.current = false; return; }
    if (!el || !shown) { run.current = null; return; }
    const from = run.current ? el.getBoundingClientRect().height : open ? 0 : el.offsetHeight;
    run.current?.cancel();
    run.current = null;
    if (!moves()) { if (!open) setShown(false); return; }
    // di un elenco lungo si anima solo la parte che sta nella finestra
    const full = Math.min(el.offsetHeight, innerHeight);
    const a = el.animate({ height: [`${Math.min(from, full)}px`, `${open ? full : 0}px`], overflow: ['clip', 'clip'] }, { duration: open ? 300 : 200, easing: open ? EASE.out : EASE.move, fill: open ? 'none' : 'forwards' });
    run.current = a;
    if (open && !from) [...el.children].slice(0, 20).forEach((c, i) => c.animate({ translate: [`0 ${-24 - i * 6}px`, '0 0'] }, { duration: 340 + i * 12, easing: EASE.out }));
    // chiusa, l'animazione tiene ancora l'altezza a zero: si ricorda, così chi riapre in quel momento la annulla
    a.onfinish = () => { if (run.current !== a) return; if (open) run.current = null; else setShown(false); };
  }, [open, shown]);
  return { ref, shown };
}

/** Continua a mostrare l'ultimo contenuto per `ms` dopo la chiusura: serve a chi esce di scena. */
export function useLinger(open: boolean, ms: number) {
  const [on, set] = useState(open);
  useEffect(() => {
    if (open) { set(true); return; }
    const t = window.setTimeout(() => set(false), ms);
    return () => window.clearTimeout(t);
  }, [open, ms]);
  return open || on;
}
