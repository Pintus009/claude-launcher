// Opzioni di avvio: valori della CLI, etichette e una riga su cosa fanno e quanto consumano. I permessi non cambiano i token.
import type { Db, HiddenMode, LaunchCfg, Off, Project, Settings } from './api';

export type Opt = { value: string; label: string; hint: string };

export const MODELS: Opt[] = [
  { value: 'fable', label: 'Fable', hint: 'Il modello più potente, se il tuo account può usarlo. Consuma più quota degli altri.' },
  { value: 'opus', label: 'Opus', hint: 'Per i lavori complessi. Consuma più quota di Sonnet.' },
  { value: 'sonnet', label: 'Sonnet', hint: 'Un buon equilibrio per l\'uso di ogni giorno, con un consumo medio.' },
  { value: 'haiku', label: 'Haiku', hint: 'Il più veloce e leggero. Consuma meno quota degli altri.' },
];

export const EFFORTS: Opt[] = [
  { value: 'low', label: 'Basso', hint: 'Risponde in fretta e usa meno token.' },
  { value: 'medium', label: 'Medio', hint: 'Ragionamento e consumo nella media.' },
  { value: 'high', label: 'Alto', hint: 'Ragiona di più prima di rispondere e usa più token.' },
  { value: 'xhigh', label: 'Molto alto', hint: 'Ragiona a lungo e usa molti più token.' },
  { value: 'max', label: 'Massimo', hint: 'Il ragionamento più lungo, con il consumo più alto.' },
];

export const PERMS: Opt[] = [
  { value: 'default', label: 'Chiedi sempre', hint: 'Chiede conferma prima di modificare file o eseguire comandi.' },
  { value: 'acceptEdits', label: 'Accetta modifiche', hint: 'Modifica i file senza chiedere. Per i comandi chiede.' },
  { value: 'auto', label: 'Automatico', hint: 'Approva da solo le azioni sicure e chiede per le altre.' },
  { value: 'plan', label: 'Pianifica', hint: 'Legge e propone un piano senza modificare nulla.' },
  { value: 'bypassPermissions', label: 'Bypass', hint: 'Claude modifica i file ed esegue i comandi da solo, senza nessuna conferma.' },
];

export const SPEEDS: Opt[] = [
  { value: 'standard', label: 'Standard', hint: 'Velocità normale, inclusa nell\'abbonamento.' },
  { value: 'fast', label: 'Fast', hint: 'Più rapido, solo con Opus. Usa crediti extra.' },
];

export const REPLY_LANGS: Opt[] = [
  { value: 'italian', label: 'Italiano', hint: '' },
  { value: 'english', label: 'Inglese', hint: '' },
  { value: '', label: 'Come in Claude Code', hint: '' },
];

export const SHELLS: Opt[] = [
  { value: '', label: 'Nessuna', hint: '' },
  { value: 'powershell', label: 'PowerShell', hint: '' },
  { value: 'cmd', label: 'Prompt dei comandi', hint: '' },
  { value: 'gitbash', label: 'Git Bash', hint: '' },
  { value: 'wsl', label: 'WSL', hint: '' },
];

export const optOf = (list: Opt[], v: string) => list.find((o) => o.value === v) ?? list[0];

export const emptyOff = (): Off => ({ claudemd: [], memory: false, hooks: false, plugins: [], skills: [], mcp: [] });
const strs = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []);
const pick = (v: unknown, list: Opt[], def: string) => (typeof v === 'string' && list.some((o) => o.value === v) ? v : def);

/** Con cosa nasce un progetto creato da "Nuovo progetto". Quelli già in elenco e le cartelle trovate restano sulle impostazioni generali. */
export const newLaunch = (): Partial<LaunchCfg> => ({ model: 'opus', effort: 'high', ultracode: true, perm: 'bypassPermissions', speed: 'standard' });

/** Impostazioni di avvio del progetto; se mancano valgono quelle generali di projects.json. */
export function cfgOf(p: Project | null, s: Settings): LaunchCfg {
  const l = (p?.launch ?? {}) as Partial<LaunchCfg>;
  const o = (l.off ?? {}) as Partial<Off>;
  const model = pick(l.model ?? s.model, MODELS, 'sonnet');
  const speed = (l.speed ?? s.speed) === 'fast' ? 'fast' : 'standard'; // se vale davvero lo decide usable(), dal modello con cui si parte
  return {
    model, speed,
    effort: pick(l.effort ?? s.effort, EFFORTS, 'medium'),
    ultracode: l.ultracode === true,
    screen: l.screen === true,
    perm: pick(l.perm ?? s.perm, PERMS, 'default'),
    off: {
      claudemd: strs(o.claudemd), memory: o.memory === true, hooks: o.hooks === true,
      plugins: strs(o.plugins), skills: strs(o.skills), mcp: strs(o.mcp),
    },
  };
}

/** Le voci da mostrare. Se risultassero tutte nascoste c'è un errore di lettura: si mostrano tutte. */
export function shownOf(list: Opt[], kind: HiddenMode['kind'], hidden: HiddenMode[]): Opt[] {
  const out = list.filter((o) => !hidden.some((h) => h.kind === kind && h.value === o.value));
  return out.length ? out : list;
}
/** Con cosa si parte adesso: al posto di una modalità nascosta, la più vicina disponibile. La scelta salvata resta e torna con la voce. */
export function usable(c: LaunchCfg, hidden: HiddenMode[]): LaunchCfg {
  const near = (list: Opt[], kind: HiddenMode['kind'], v: string, prefer: string[]) => {
    const l = shownOf(list, kind, hidden).map((o) => o.value);
    return l.includes(v) ? v : prefer.find((p) => l.includes(p)) ?? l[0];
  };
  const model = near(MODELS, 'model', c.model, ['opus', 'sonnet', 'haiku']);
  // sforzo: il più alto rimasto sotto quello scelto
  const below = EFFORTS.slice(0, EFFORTS.findIndex((o) => o.value === c.effort)).map((o) => o.value).reverse();
  return {
    ...c, model,
    effort: near(EFFORTS, 'effort', c.effort, below),
    perm: near(PERMS, 'perm', c.perm, ['default', 'plan']), // mai verso un permesso più largo
    speed: model === 'opus' ? near(SPEEDS, 'speed', c.speed, ['standard']) : 'standard',
    ultracode: c.ultracode && !hidden.some((h) => h.kind === 'ultracode'),
    screen: c.screen && !hidden.some((h) => h.kind === 'screen'),
  };
}
const GROUP: Record<HiddenMode['kind'], [string, Opt[]]> = {
  model: ['Modello', MODELS], effort: ['Sforzo', EFFORTS], perm: ['Permessi', PERMS], speed: ['Velocità', SPEEDS], ultracode: ['Ultracode', []], screen: ['Controllo PC', []],
};
/** "Modello Fable", "Ultracode". */
export const modeName = (h: HiddenMode) => { const [g, l] = GROUP[h.kind]; const o = l.find((x) => x.value === h.value); return o ? `${g} ${o.label}` : g; };

export const offCount = (o: Off) =>
  o.claudemd.length + o.plugins.length + o.skills.length + o.mcp.length + Number(o.memory) + Number(o.hooks);

const asArr = (v: unknown) => (Array.isArray(v) ? v : v == null || v === '' ? [] : [v]) as string[];

/** Valori mancanti o vecchi di projects.json, senza togliere chiavi sconosciute. */
export function normDb(d: Db): Db {
  const s = (d.settings ?? {}) as Settings;
  s.model = pick(s.model, MODELS, 'sonnet');
  s.effort = pick(s.effort, EFFORTS, 'medium');
  s.perm = pick(s.perm, PERMS, 'default');
  if (s.speed !== 'fast' || s.model !== 'opus') s.speed = 'standard';
  s.hidden = asArr(s.hidden);
  s.archived = asArr(s.archived);
  s.accounts = (Array.isArray(s.accounts) ? s.accounts : []).filter((a) => !!a && typeof a.id === 'string' && !!a.id && typeof a.name === 'string' && typeof a.dir === 'string');
  if (typeof s.account !== 'string' || !s.accounts.some((a) => a.id === s.account)) s.account = '';
  d.settings = s;
  d.projects = Array.isArray(d.projects) ? d.projects : [];
  return d;
}

export const accountOf = (s: Settings | undefined) => s?.accounts?.find((a) => a.id === s.account) ?? null;
