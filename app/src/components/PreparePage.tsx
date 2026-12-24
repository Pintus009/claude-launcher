// «Prepara questo PC»: che cosa c'è, che cosa manca, installazione. Il lavoro lo fa prepara.rs e continua anche uscendo da qui.
import { useEffect, useRef, useState } from 'react';
import { useApp } from '../ctx';
import { api, type SetupItem } from '../lib/api';
import { GROUPS, partName, useSetup, type Part } from '../lib/prepara';
import { Ph } from './Ph';
import { Btn, Notice, Wait } from './ui';

const ALL = GROUPS.flatMap((g) => g.parts);
/** Scelte fatte a mano. Stanno fuori dalla pagina: uscendo e tornando restano. */
let chosen: Record<string, boolean> = {};

const size = (mb: number) => (mb >= 1000 ? `${(mb / 1000).toFixed(1).replace('.', ',')} GB` : `${mb} MB`);
const nOf = (n: number) => (n === 1 ? '1 componente' : `${n} componenti`);

function errorText(e: string) {
  return e.startsWith('manca:') ? `Prima serve ${partName(e.slice(6))}, che non si è installato.` : e;
}

function Row({ part, item, inBatch, picked, busy, onPick, onRetry }: { part: Part; item: SetupItem; inBatch: boolean; picked: boolean; busy: boolean; onPick: (v: boolean) => void; onRetry: () => void }) {
  const { state } = item;
  const id = `comp-${part.id}`;
  const canPick = state === 'missing' && !busy;
  const said = state === 'there' ? (item.version ? `Installato, ${item.version}` : 'Installato')
    : state === 'now' ? 'Installazione…' : state === 'wait' ? 'In attesa'
      : state === 'reboot' ? 'Riavvia il PC per finire' : state === 'missing' ? size(part.mb) : '';
  return (
    <li className={`comp ${state}${inBatch ? ' scelto' : ''}`}>
      <span className="comp-i">
        {state === 'there' ? <i className="comp-ok"><Ph name="check" size={11} /></i>
          : state === 'now' ? <i className="comp-ora" />
            : state === 'error' ? <span className="comp-err"><Ph name="error" size={20} /></span>
              : <input id={id} type="checkbox" checked={state === 'missing' ? picked : true} disabled={!canPick} onChange={(e) => onPick(e.target.checked)} aria-describedby={`${id}d`} />}
      </span>
      <span className="comp-t">
        {state === 'missing' || state === 'wait' || state === 'reboot' ? <label htmlFor={id}>{part.name}</label> : <b>{part.name}</b>}
        <small id={`${id}d`}>{state === 'error' ? errorText(item.error ?? '') : item.note || part.desc}</small>
      </span>
      <span className="comp-s">{said}</span>
      {state === 'error' && <Btn disabled={busy} onClick={onRetry} aria-label={`Riprova: ${part.name}`}>Riprova</Btn>}
    </li>
  );
}

export function PreparePage() {
  const { toast, setClaude, updateUi, go } = useApp();
  const { setup, setSetup, error, scan } = useSetup();
  const [picks, setPicks] = useState(chosen);
  const [fixing, setFixing] = useState(false);
  const was = useRef(false);
  const running = !!setup?.running;

  // finito: Claude Code può essere appena arrivato
  useEffect(() => {
    if (was.current && !running) api.claudeInfo().then(setClaude, () => {});
    was.current = running;
  }, [running, setClaude]);

  if (error) return <div className="page prep"><Notice intent="error" action={<Btn onClick={scan}>Riprova</Btn>}>Il controllo del PC non è riuscito: {error}</Notice></div>;
  if (!setup) return <div className="page prep"><Wait label="Guardo che cosa c'è già…" /></div>;

  const item = new Map(setup.items.map((i) => [i.id, i]));
  const on = (id: string) => item.get(id)?.state === 'missing' && (picks[id] ?? ALL.find((p) => p.id === id)?.on ?? false);
  /** Accendere un componente accende ciò che gli serve; spegnerlo spegne chi ne ha bisogno. */
  const pick = (id: string, v: boolean) => {
    const next = { ...picks };
    const set = (x: string) => {
      next[x] = v;
      for (const i of setup.items) if (v ? item.get(x)?.needs.includes(i.id) && !next[i.id] : i.needs.includes(x) && next[i.id] !== false) set(i.id);
    };
    set(id);
    chosen = next;
    setPicks(next);
  };
  const start = async (ids: string[]) => {
    try { setSetup(await api.setupStart(ids)); } catch (e) { toast(String(e), 'error'); }
  };
  const fix = async () => {
    setFixing(true);
    try { setSetup(await api.setupWinget()); } catch (e) { toast(String(e), 'error'); } finally { setFixing(false); }
  };
  const leave = (page: 'project' | 'help') => { updateUi({ prepare: 'done' }); go(page, page === 'help' ? 'models' : undefined); };

  const todo = ALL.filter((p) => on(p.id));
  const batch = setup.batch.map((id) => item.get(id)).filter((i) => !!i);
  const ended = batch.filter((i) => i.state !== 'now' && i.state !== 'wait').length;
  const bad = batch.filter((i) => i.state === 'error').length;
  const text = running ? `${setup.stopping ? 'Mi fermo dopo questo. ' : ''}${ended} di ${batch.length} fatti`
    : todo.length ? `${nOf(todo.length)}, circa ${size(todo.reduce((s, p) => s + p.mb, 0))} da scaricare`
      : bad ? `${bad === 1 ? 'Uno non è riuscito' : `${bad} non sono riusciti`}` : 'Non c\'è altro da installare tra quello che hai scelto.';

  return (
    <div className={`page prep${running ? ' corso' : ''}`}>
      <p className="prep-top">{running
        ? 'Puoi usare il launcher mentre lavora. Se Windows chiede il permesso, controlla il nome del programma e conferma. A volte lo scudo lampeggia soltanto nella barra in basso.'
        : 'Scegli che cosa installare. Quello che c\'è già resta com\'è, e puoi tornare qui quando vuoi da Impostazioni.'}</p>
      {!setup.winget && (
        <Notice action={<Btn disabled={fixing} className={fixing ? 'lavora' : ''} onClick={() => void fix()}>{fixing ? 'Attivazione…' : 'Attiva winget'}</Btn>}>
          Manca winget, il programma di Windows che scarica quasi tutti i componenti. Se non si attiva da solo si apre il Microsoft Store: installa “Programma di installazione app”, poi torna qui e premi di nuovo.
        </Notice>
      )}
      {GROUPS.map((g) => {
        const parts = g.parts.filter((p) => item.has(p.id));
        return parts.length > 0 && (
          <section key={g.title} className="prep-g">
            <h2>{g.title}{g.note && <small>{g.note}</small>}</h2>
            <ul>{parts.map((p) => <Row key={p.id} part={p} item={item.get(p.id)!} inBatch={setup.batch.includes(p.id)} picked={!running && on(p.id)} busy={running} onPick={(v) => pick(p.id, v)} onRetry={() => void start([p.id])} />)}</ul>
          </section>
        );
      })}
      <div className="prep-f">
        <span role="status">{text}</span>
        <span className="prep-b">
          {running ? <Btn kind="ghost" disabled={setup.stopping} onClick={() => void api.setupStop().then(setSetup, () => {})}>Ferma dopo questo</Btn> : <>
            <Btn kind="ghost" onClick={() => leave('project')}>{todo.length ? 'Non adesso' : 'Vai ai progetti'}</Btn>
            {todo.length ? <Btn kind="primary" onClick={() => void start(todo.map((p) => p.id))}>Installa {nOf(todo.length)}</Btn>
              : item.get('freellmapi')?.state === 'there' && <Btn kind="primary" onClick={() => leave('help')}>Aggiungi le chiavi</Btn>}
          </>}
        </span>
      </div>
    </div>
  );
}
