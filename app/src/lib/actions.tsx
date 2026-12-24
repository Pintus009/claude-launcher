// Azioni di progetti e sessioni, in un solo elenco: da qui nascono i menu. Una funzione nuova è una voce in più.
import type { ReactNode } from 'react';
import { BranchFork20Regular, Code20Regular, EyeOff20Regular, FolderOpen20Regular, History20Regular, Pin20Regular, PinOff20Regular, Window20Regular } from '@fluentui/react-icons';
import { api, type Project, type SessionRow } from './api';
import type { AppCtx } from '../ctx';
import { LINES, lineOf } from './lines';

export type Swatch = { id: string; name: string; color: string; on: boolean; run: () => void };
export type Action = { id: string; label: string; icon?: ReactNode; disabled?: boolean; run?: () => void; /** Campioni di colore al posto di una voce. */ swatches?: Swatch[] };

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

export function projectActions(p: Project, { updateDb, toast }: Pick<AppCtx, 'updateDb' | 'toast'>): Action[] {
  const edit = (fn: (x: Project) => void) => void updateDb((d) => { const x = d.projects.find((y) => y.path === p.path); if (x) fn(x); });
  const open = (f: (path: string) => Promise<void>) => void f(p.path).catch((e) => toast(String(e), 'error'));
  return [
    { id: 'pin', label: p.pinned ? 'Togli dall\'alto' : 'Fissa in alto', icon: p.pinned ? <PinOff20Regular /> : <Pin20Regular />, run: () => edit((x) => { x.pinned = !x.pinned; }) },
    { id: 'dir', label: 'Apri cartella', icon: <FolderOpen20Regular />, run: () => open(api.openDir) },
    { id: 'code', label: 'Apri in VS Code', icon: <Code20Regular />, run: () => open(api.openCode) },
    {
      id: 'hide', label: 'Nascondi', icon: <EyeOff20Regular />, run: () => {
        void updateDb((d) => { if (!d.settings.hidden.some((h) => same(h, p.path))) d.settings.hidden.push(p.path); });
        toast(`“${p.name}” nascosto. Puoi mostrarlo di nuovo dalle Impostazioni`, 'info');
      },
    },
    { id: 'line', label: 'Colore della linea', swatches: LINES.map((l) => ({ id: l.id, name: l.name, color: l.color, on: lineOf(p).id === l.id, run: () => edit((x) => { x.line = l.id; }) })) },
  ];
}

export type SessionDo = { resume: (s: SessionRow) => void; fork: (s: SessionRow) => void; focus: (s: SessionRow) => void };
/** open: la sessione è aperta adesso; mine: in una finestra che il launcher sa ritrovare. */
export function sessionActions(s: SessionRow, open: boolean, mine: boolean, go: SessionDo): Action[] {
  return [
    open
      ? { id: 'focus', label: 'Vai alla finestra', icon: <Window20Regular />, disabled: !mine, run: () => go.focus(s) }
      : { id: 'resume', label: 'Riprendi', icon: <History20Regular />, run: () => go.resume(s) },
    { id: 'fork', label: 'Apri una copia', icon: <BranchFork20Regular />, run: () => go.fork(s) },
  ];
}
