// Avvisi di servizio: prossimi passi (STATE.md o NOTE.md) e modifiche Git. A destra se c'è posto, altrimenti due righe sopra le sessioni.
import { useMemo, type ReactNode } from 'react';
import { ChevronDown16Regular } from '@fluentui/react-icons';
import type { ProjectInfo } from '../lib/api';
import { nextSteps } from '../lib/steps';

const MAX_STEPS = 12, MAX_FILES = 10;
const plain = (t: string) => t.replace(/\*\*|`/g, '');
const mods = (n: number) => `${n} ${n === 1 ? 'modifica' : 'modifiche'}`;

/** wide: sezione con titolo; altrimenti una riga che si apre. */
function Box({ wide, title, line, children }: { wide: boolean; title: string; line: string; children?: ReactNode }) {
  if (wide) return <section className="svc"><h2>{title}</h2>{children || <p className="muted">{line}</p>}</section>;
  if (!children) return <p className="svc-line"><b>{title}</b><span className="ellipsis">{line}</span></p>;
  return (
    <details className="svc-line">
      <summary><b>{title}</b><span className="ellipsis">{line}</span><span className="chev" aria-hidden><ChevronDown16Regular /></span></summary>
      {children}
    </details>
  );
}

export function Service({ info, wide }: { info: ProjectInfo | null | undefined; wide: boolean }) {
  const st = info?.steps ?? null;
  const steps = useMemo(() => (st ? nextSteps(st.text) : []), [st]);
  const git = info?.git ?? null;
  const g = git && !('error' in git) ? git : null;

  const stepsLine = info === undefined ? 'Lettura…' : !st ? 'Nessun STATE.md o NOTE.md nel progetto' : steps.length ? plain(steps[0].text) : `Nessun passo aperto in ${st.file}`;
  const sync = g ? [g.ahead > 0 && `${g.ahead} da inviare`, g.behind > 0 && `${g.behind} da ricevere`].filter(Boolean).join(', ') : '';
  const gitLine = info === undefined ? 'Lettura…' : git && !g ? 'Git non risponde: stato non leggibile' : info === null ? 'Stato non leggibile' : !g ? 'Non è un repository Git' : [g.branch ?? 'nessun branch', g.total ? mods(g.total) : 'nessuna modifica', sync].filter(Boolean).join(', ');

  return (
    <aside className={wide ? 'service wide' : 'service'} aria-label="Stato del progetto">
      <Box wide={wide} title="Prossimi passi" line={stepsLine}>
        {steps.length > 0 && st && (
          <>
            <ol className="steps">
              {steps.slice(0, MAX_STEPS).map((s, i) => <li key={i}>{plain(s.text)}</li>)}
            </ol>
            <p className="muted">{steps.length > MAX_STEPS ? `E altri ${steps.length - MAX_STEPS}, da ${st.file}` : `Da ${st.file}`}</p>
          </>
        )}
      </Box>
      <Box wide={wide} title="Git" line={gitLine}>
        {g && (
          <>
            <p className="git-b"><b>{g.branch ?? 'nessun branch'}</b> <span className="muted">{g.upstream ? (sync ? `${sync} (${g.upstream})` : `allineato con ${g.upstream}`) : 'senza remoto'}</span></p>
            {g.total > 0 ? (
              <ul className="files">
                {g.files.slice(0, MAX_FILES).map((f) => <li key={f.path}><code title="Stato in Git">{f.status.trim() || '?'}</code><span className="ellipsis" title={f.path}>{f.path}</span></li>)}
                {g.total > MAX_FILES && <li className="muted">e altri {g.total - MAX_FILES}</li>}
              </ul>
            ) : <p className="muted">Nessuna modifica in sospeso.</p>}
          </>
        )}
      </Box>
    </aside>
  );
}
