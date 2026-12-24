// Se il comando con il fuoco sparisce (riga tolta, elenco cambiato, pagina ricreata) il fuoco passa a quello più vicino:
// senza, tornerebbe all'inizio della pagina e chi usa la tastiera perderebbe il posto.
import { useEffect } from 'react';

const ABLE = '[data-row], button:not(:disabled, [tabindex="-1"]), input:not(:disabled), select:not(:disabled), summary';
const shown = (e: Element) => e.getClientRects().length > 0;

export function useFocusKeeper() {
  useEffect(() => {
    let last: HTMLElement | null = null, x = 0, y = 0, up: HTMLElement[] = [], raf = 0;
    const measure = () => {
      if (!last) return;
      const r = last.getBoundingClientRect();
      x = r.x + r.width / 2; y = r.y + r.height / 2;
    };
    const into = (e: FocusEvent) => {
      last = e.target as HTMLElement;
      up = [];
      for (let p = last.parentElement; p && p !== document.body; p = p.parentElement) up.push(p);
      measure();
    };
    // l'utente se n'è andato di sua volontà (clic nel vuoto): l'elemento c'è ancora e non va ripreso
    const out = () => queueMicrotask(() => { if (last?.isConnected && shown(last) && document.activeElement !== last) last = null; });
    const check = () => {
      if (!last || document.activeElement !== document.body) { measure(); return; }
      if (last.isConnected && shown(last) && !last.matches(':disabled')) return;
      for (const host of up) {
        const list = host.isConnected ? [...host.querySelectorAll<HTMLElement>(ABLE)].filter(shown) : [];
        if (!list.length) continue;
        const far = (e: HTMLElement) => { const r = e.getBoundingClientRect(); return (r.x + r.width / 2 - x) ** 2 + (r.y + r.height / 2 - y) ** 2; };
        list.reduce((a, b) => (far(b) < far(a) ? b : a)).focus();
        return;
      }
    };
    // subito per ciò che viene tolto; al prossimo disegno per ciò che viene nascosto o spento, quando il browser gli toglie il fuoco
    const seen = new MutationObserver(() => { check(); raf ||= requestAnimationFrame(() => { raf = 0; check(); }); });
    seen.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['disabled', 'hidden'] });
    document.addEventListener('focusin', into);
    document.addEventListener('focusout', out);
    return () => { seen.disconnect(); cancelAnimationFrame(raf); document.removeEventListener('focusin', into); document.removeEventListener('focusout', out); };
  }, []);
}
