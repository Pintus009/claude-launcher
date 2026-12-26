// Stato condiviso dell'app: dati di projects.json, preferenze di launcher-ui.json, sessioni aperte e azioni comuni.
import { createContext, useContext } from 'react';
import type { Account, ClaudeInfo, Db, HiddenMode, Paths, Ui } from './lib/api';
import type { Live } from './lib/live';
import type { MenuReq } from './components/ui';
import type { Page } from './components/Sidebar';

export type Intent = 'success' | 'error' | 'info' | 'warning';

export type AppCtx = {
  db: Db;
  ui: Ui;
  paths: Paths | null;
  account: Account | null;
  claude: ClaudeInfo | undefined;
  /** Modalità non disponibili adesso per l'account e il progetto aperto. */
  gone: HiddenMode[];
  /** Quelle tolte dalle opzioni: le stesse, oppure nessuna se in Impostazioni si è scelto di vederle comunque. */
  hidden: HiddenMode[];
  /** Sessioni di Claude Code aperte adesso. */
  live: Live;
  /** Sigle dei progetti: percorso -> due lettere. */
  codes: Map<string, string>;
  /** Cambia a ogni rilettura completa: le pagine ricaricano i loro dati. */
  rev: number;
  updateDb: (fn: (d: Db) => void) => Promise<void>;
  /** Una funzione parte dalle preferenze di quel momento, non da quelle dell'ultimo disegno. */
  updateUi: (patch: Partial<Ui> | ((ui: Ui) => Partial<Ui>)) => Promise<boolean>;
  toast: (text: string, intent?: Intent) => void;
  /** Apre un menu al mouse o sotto il suo pulsante. */
  menu: (r: MenuReq) => void;
  switchAccount: (id: string) => Promise<void>;
  reloadAll: () => Promise<void>;
  setClaude: (c: ClaudeInfo) => void;
  /** Cambia pagina; tab: scheda della Guida. */
  go: (page: Page, tab?: string) => void;
  /** Conferma generica: risolve true se l'utente sceglie il pulsante principale. */
  confirm: (o: { title: string; body: string; ok: string }) => Promise<boolean>;
};

export const Ctx = createContext<AppCtx | null>(null);
export const useApp = () => {
  const c = useContext(Ctx);
  if (!c) throw new Error('useApp fuori da Ctx');
  return c;
};

/** Soglia del contesto oltre cui riprendere chiede conferma. */
export const warnOf = (ui: Ui) => (typeof ui.warnCtx === 'number' && ui.warnCtx > 0 ? ui.warnCtx : 150000);
/** Lingua delle risposte: se manca, italiano quando l'interfaccia era in italiano. */
export const replyLangOf = (ui: Ui): string => (typeof ui.replyLang === 'string' ? ui.replyLang : ui.lang === 'it' ? 'italian' : '');
