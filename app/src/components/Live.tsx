// "Aperte adesso": le sessioni in corso di tutti i progetti, prima quelle che aspettano. Compare solo se ce n'è una.
import type { LiveSession, Project } from '../lib/api';
import { liveText, useTick } from '../lib/live';
import { lineOf } from '../lib/lines';
import { useApp } from '../ctx';
import { Plate, rowKeys, useRove } from './ui';

const norm = (p: string) => p.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
export const projectOf = (s: LiveSession, projects: Project[]) => projects.find((p) => norm(p.path) === norm(s.cwd)) ?? null;

export function LiveList({ onOpen }: { onOpen: (s: LiveSession, p: Project | null) => void }) {
  const { live, db, codes } = useApp();
  useTick(live.list.length > 0);
  const rove = useRove(live.list.map((s) => String(s.pid)));
  if (!live.list.length) return null;
  return (
    <section className="now" aria-labelledby="live-h">
      <h2 id="live-h">Aperte adesso</h2>
      <ul onKeyDown={(e) => rowKeys(e)}>
        {live.list.map((s) => {
          const p = projectOf(s, db.projects);
          const l = lineOf(p);
          const where = p?.name ?? s.cwd.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '';
          return (
            <li key={s.pid} data-k={`l${s.pid}`}>
              <button type="button" data-row tabIndex={rove.tab(String(s.pid))} onFocus={rove.focus(String(s.pid))} className={`live-btn ${s.status}`} title={`${s.title}\n${s.cwd}`} onClick={() => onOpen(s, p)}>
                <Plate code={(p && codes.get(p.path)) || where.slice(0, 2).toUpperCase()} color={l.color} on={l.on} />
                <span className="live-t"><span className="ellipsis">{s.title}</span><small className="ellipsis"><b>{liveText(s)}</b><span aria-hidden> · </span><span className="sr-only"> in </span>{where}</small></span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
