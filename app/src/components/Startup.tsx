// "All'avvio": quanto pesa ciò che Claude Code legge prima del primo messaggio, con gli interruttori per toglierlo.
// Le disattivazioni valgono solo per le sessioni avviate dal launcher (--settings).
import { useId, useState, type ReactNode, type RefObject } from 'react';
import { ChevronDown16Regular } from '@fluentui/react-icons';
import type { Off, StartupInfo } from '../lib/api';
import { emptyOff, offCount } from '../lib/options';
import { fmtTok } from '../lib/format';
import { useFold } from '../lib/motion';
import { Btn, Notice, Roll, Switch } from './ui';

const sum = (xs: number[]) => xs.reduce((a, b) => a + (Number(b) || 0), 0);
const toggle = (list: string[], v: string, on: boolean) => (on ? list.filter((x) => x !== v) : list.includes(v) ? list : [...list, v]);
const fileName = (p: string) => p.replace(/[\\/]+$/, '').split(/[\\/]/).slice(-2).join('\\');
const mdTok = (f: StartupInfo['claudemd'][number]) => (Number(f.tokens) || 0) + sum(f.imports.map((i) => i.tokens));

/** Pesi stimati per categoria, tolto quello che è spento. */
export function weights(info: StartupInfo, off: Off) {
  const md = sum(info.claudemd.filter((f) => !off.claudemd.includes(f.path)).map(mdTok));
  const memAll = (Number(info.memory.tokens) || 0) + (Number(info.memory.instructions) || 0);
  const mem = off.memory ? 0 : memAll;
  const plugins = sum(info.plugins.filter((p) => p.enabled && !off.plugins.includes(p.key)).map((p) => p.tokens));
  const skills = sum(info.skills.filter((s) => !off.skills.includes(s.name)).map((s) => s.tokens));
  const agents = sum(info.agents.map((a) => a.tokens));
  return { md, mem, memAll, plugins, skills, agents, total: md + mem + plugins + skills + agents };
}

/** Una voce: nome, dettaglio, peso, interruttore. Il peso resta incolonnato anche senza interruttore. */
function Row({ title, note, tok, off, sw, sub }: { title: ReactNode; note?: ReactNode; tok?: number; off?: boolean; sw?: ReactNode; sub?: boolean }) {
  return (
    <li className={`ld${off ? ' off' : ''}${sub ? ' sub' : ''}`}>
      <span className="ld-t"><span className="ellipsis">{title}</span>{note && <small>{note}</small>}</span>
      <span className="ld-w">{tok != null && <span>{fmtTok(tok)}</span>}</span>
      <span className="ld-s">{sw}</span>
    </li>
  );
}

/** Categoria che si apre: nome, numero di voci, barra proporzionale alla più pesante e peso. */
function Cat({ title, count, tok, max, note, open: first = false, children }: { title: string; count: number; tok?: number; max: number; note?: string; open?: boolean; children: ReactNode }) {
  const [open, setOpen] = useState(first);
  const id = useId();
  const { ref, shown } = useFold(open);
  return (
    <section className="cat">
      <button type="button" className="cat-h" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <span className="chev" aria-hidden><ChevronDown16Regular /></span>
        <b>{title}</b><span className="muted">{count}</span>
        <span className="cat-bar" aria-hidden>{!!tok && <i style={{ scale: `${Math.max(0.02, tok / max)} 1` }} />}</span>
        <span className="ld-w">{tok != null ? <Roll text={fmtTok(tok)} /> : note}</span>
      </button>
      {shown && <ul id={id} ref={ref as RefObject<HTMLUListElement>} {...(!open && { inert: '' })}>{children}</ul>}
    </section>
  );
}

type Props = { info: StartupInfo | null | undefined; error: string | null; off: Off; setOff: (o: Off) => void };

export function Startup({ info, error, off, setOff }: Props) {
  if (info === undefined) return <p className="pad muted">Lettura della configurazione…</p>;
  if (!info) return <div className="startup"><Notice intent="error"><b>Configurazione di Claude Code non leggibile.</b> {error}</Notice></div>;

  const set = (patch: Partial<Off>) => setOff({ ...off, ...patch });
  const w = weights(info, off);
  const max = Math.max(w.md, w.mem, w.plugins, w.skills, w.agents, 1);
  const nOff = offCount(off);
  const hookCtx = info.hooks.filter((h) => h.context).length;

  return (
    <div className="startup">
      <div className="found">
        <span><b>Circa <Roll text={fmtTok(w.total)} /> token</b> prima del tuo primo messaggio{info.measured ? `. L'ultimo avvio ne ha letti ${fmtTok(info.measured.ctx)}, strumenti compresi` : ''}.</span>
        {nOff > 0 && <Btn small onClick={() => setOff(emptyOff())}>Riattiva tutto ({nOff})</Btn>}
      </div>

      <Cat title="File CLAUDE.md" count={info.claudemd.length} tok={w.md} max={max} open>
        {!info.claudemd.length && <Row title="Nessun CLAUDE.md trovato." off />}
        {info.claudemd.flatMap((f) => {
          const isOff = off.claudemd.includes(f.path);
          return [
            <Row
              key={f.path} title={<span title={f.path}>{fileName(f.path)}</span>} note={f.scope} tok={f.tokens} off={isOff}
              sw={<Switch checked={!isOff} hideLabel label={`Carica ${f.path}`} onChange={(v) => set({ claudemd: toggle(off.claudemd, f.path, v) })} />}
            />,
            ...f.imports.map((i) => <Row key={`${f.path}>${i.path}`} sub title={<span title={i.path}>@{fileName(i.path)}</span>} tok={i.tokens} off={isOff} />),
          ];
        })}
      </Cat>

      <Cat title="Memoria automatica" count={1} tok={w.mem} max={max} open>
        <Row
          title={info.memory.path ? <span title={info.memory.path}>{fileName(info.memory.path)}</span> : 'MEMORY.md, non ancora creato'}
          note={`${fmtTok(info.memory.instructions)} token sono istruzioni nel prompt di sistema`} tok={w.memAll} off={off.memory}
          sw={<Switch checked={!off.memory} hideLabel label="Carica la memoria automatica" onChange={(v) => set({ memory: !v })} />}
        />
      </Cat>

      <Cat title="Hook" count={info.hooks.length} note="variabile" max={max}>
        {!info.hooks.length ? <Row title="Nessun hook configurato." off /> : (
          <>
            <Row
              title="Tutti gli hook" off={off.hooks}
              note={`${hookCtx ? `${hookCtx} ${hookCtx === 1 ? 'aggiunge' : 'aggiungono'} testo al contesto e il peso dipende da cosa scrivono.` : 'Nessuno aggiunge testo al contesto.'} Senza hook Claude Code spegne anche la barra di stato e fla.`}
              sw={<Switch checked={!off.hooks} hideLabel label="Esegui gli hook" onChange={(v) => set({ hooks: !v })} />}
            />
            {info.hooks.map((h, i) => (
              <Row key={i} sub off={off.hooks} title={`${h.event}, ${h.source}${h.context ? ', aggiunge contesto' : ''}`} note={<code className="ellipsis" title={h.command}>{h.command}</code>} />
            ))}
          </>
        )}
      </Cat>

      <Cat title="Plugin" count={info.plugins.length} tok={w.plugins} max={max}>
        {!info.plugins.length && <Row title="Nessun plugin installato." off />}
        {info.plugins.map((p) => {
          const isOff = !p.enabled || off.plugins.includes(p.key);
          const parts = [
            p.skills && `${p.skills} skill`,
            p.agents && `${p.agents} ${p.agents === 1 ? 'agente' : 'agenti'}`,
            p.commands && `${p.commands} ${p.commands === 1 ? 'comando' : 'comandi'}`,
            p.hooks && `${p.hooks} hook`,
            p.mcp.length && `MCP: ${p.mcp.join(', ')}`,
          ].filter(Boolean).join(', ');
          return (
            <Row
              key={p.key} title={<span title={p.key}>{p.name}</span>} note={p.enabled ? parts || 'nessun componente' : 'disattivato in Claude Code'} tok={p.enabled ? p.tokens : undefined} off={isOff}
              sw={p.enabled && <Switch checked={!isOff} hideLabel label={`Carica il plugin ${p.name}`} onChange={(v) => set({ plugins: toggle(off.plugins, p.key, v) })} />}
            />
          );
        })}
      </Cat>

      <Cat title="Skill utente e progetto" count={info.skills.length} tok={w.skills} max={max}>
        {!info.skills.length && <Row title="Nessuna skill utente o di progetto." off />}
        {info.skills.map((s) => {
          const isOff = off.skills.includes(s.name);
          return (
            <Row
              key={`${s.source}:${s.name}`} title={`${s.name}, ${s.source}`} note={<span className="clamp" title={s.description}>{s.description}</span>} tok={s.tokens} off={isOff}
              sw={<Switch checked={!isOff} hideLabel label={`Carica la skill ${s.name}`} onChange={(v) => set({ skills: toggle(off.skills, s.name, v) })} />}
            />
          );
        })}
      </Cat>

      {info.agents.length > 0 && (
        <Cat title="Agenti" count={info.agents.length} tok={w.agents} max={max}>
          <Row title="Nome e descrizione entrano sempre nel contesto. Da qui non si disattivano." off />
          {info.agents.map((a) => <Row key={`${a.source}:${a.name}`} title={`${a.name}, ${a.source}`} tok={a.tokens} />)}
        </Cat>
      )}

      <Cat title="Server MCP" count={info.mcp.length} note="quando servono" max={max} open>
        {!info.mcp.length ? <Row title="Nessun server MCP configurato." off /> : (
          <>
            <Row title="All'avvio entrano solo i nomi degli strumenti, il resto quando serve." off />
            {info.mcp.map((m) => {
              const isOff = off.mcp.includes(m.name);
              return (
                <Row
                  key={`${m.source}:${m.name}`} title={`${m.name}, ${m.source}`} off={isOff}
                  sw={<Switch checked={!isOff} hideLabel label={`Collega il server MCP ${m.name}`} onChange={(v) => set({ mcp: toggle(off.mcp, m.name, v) })} />}
                />
              );
            })}
          </>
        )}
      </Cat>

      <p className="muted foot">
        Vale solo per le sessioni avviate da qui, la configurazione di Claude Code non cambia. I pesi sono stime. Quello esatto, con le skill integrate
        e quelle sincronizzate da claude.ai, lo dà /context dentro la sessione.
      </p>
    </div>
  );
}
