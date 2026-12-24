// Prossimi passi non spuntati da STATE.md o NOTE.md (sola lettura). Stessa lettura delle sezioni della 3.x.
const HEAD = /^(#{1,6})\s+(.*?)\s*#*$/;
const PSEUDO = /^([A-Za-zÀ-ÿ][\wÀ-ÿ ()/'.-]{0,40}):\s*$/;
const ITEM = /^(\s*)(?:[-*+]|\d+\.)\s+(?:\[( |x|X)\]\s*)?(.*)$/;
const NEXT = /prossim|next|todo|to-do|da fare/i;

export type Step = { text: string; indent: number; section: string };

export function nextSteps(text: string): Step[] {
  const out: Step[] = [];
  let section: string | null = null;
  let title = false;
  for (const raw of text.split(/\r?\n/)) {
    const h = HEAD.exec(raw);
    const p = !h && PSEUDO.exec(raw);
    if (h && h[1].length === 1 && !title) { title = true; continue; }
    if (h || p) {
      const t = (h ? h[2] : (p as RegExpExecArray)[1]).trim();
      section = NEXT.test(t) ? t : null;
      continue;
    }
    if (section == null) continue;
    const m = ITEM.exec(raw);
    if (!m || (m[2] && m[2] !== ' ')) continue;
    const t = m[3].trim();
    // segnaposto come "(niente)" o righe vuote non sono passi
    if (!t || /^\(.*\)$/.test(t)) continue;
    out.push({ text: t, indent: m[1].replace(/\t/g, '  ').length, section });
  }
  return out;
}
