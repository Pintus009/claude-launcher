// Scheda "Comandi di Claude Code" della Guida: comandi slash, scorciatoie e flag della CLI, dalla documentazione ufficiale di Claude Code.
// I testi della documentazione restano in inglese. Se il download fallisce valgono le copie incluse nell'app.
import { useEffect, useMemo, useState } from 'react';
import { Checkmark16Regular, Copy16Regular } from '@fluentui/react-icons';
import { api } from '../lib/api';
import { useApp } from '../ctx';
import { commands, firstSentence, tables, type WikiCmd, type WikiTable } from '../wiki/parse';
import { Btn, Search, Wait } from './ui';
import snapCommands from '../wiki/docs/commands.md?raw';
import snapInteractive from '../wiki/docs/interactive-mode.md?raw';
import snapCli from '../wiki/docs/cli-reference.md?raw';

const SNAP = { commands: snapCommands, 'interactive-mode': snapInteractive, 'cli-reference': snapCli };
type Key = keyof typeof SNAP;
const KEY_GROUPS = ['General controls', 'Text editing', 'Multiline input', 'Quick commands', 'Transcript viewer', 'Theme and display'];
const CLI_GROUPS = ['CLI commands', 'CLI flags'];
type Sec = 'cmds' | 'keys' | 'cli';

const has = (q: string, ...xs: (string | null | undefined)[]) => !q || xs.some((x) => !!x && x.toLowerCase().includes(q));
const byHead = (ts: WikiTable[], heads: string[]) => heads.map((h) => ts.find((t) => t.head === h)).filter((t): t is WikiTable => !!t);

/** Testo inglese con `codice` e **grassetto**, senza HTML (i testi possono arrivare dalla rete). */
function Inline({ text }: { text: string }) {
  return <span lang="en">{text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g).map((p, i) => (
    p.length > 2 && p.startsWith('`') && p.endsWith('`') ? <code key={i}>{p.slice(1, -1)}</code>
      : p.length > 4 && p.startsWith('**') && p.endsWith('**') ? <b key={i}>{p.slice(2, -2)}</b> : p
  ))}</span>;
}

export function CommandsTab() {
  const { rev, toast } = useApp();
  const [src, setSrc] = useState<Record<Key, string>>(SNAP);
  const [loading, setLoading] = useState(true);
  const [sec, setSec] = useState<Sec>('cmds');
  const [q, setQ] = useState('');
  const [copied, setCopied] = useState<string | null>(null);
  const [open, setOpen] = useState<Record<string, boolean>>({});

  useEffect(() => {
    let live = true;
    api.wikiDocs(false).then((r) => {
      if (!live || !r) return;
      setSrc((s) => {
        const n = { ...s };
        (Object.keys(SNAP) as Key[]).forEach((k) => { if (r.docs[k]?.text) n[k] = r.docs[k].text; });
        return n;
      });
    }).catch(() => {}).finally(() => { if (live) setLoading(false); });
    return () => { live = false; };
  }, [rev]);

  // una pagina scaricata che cambia formato e non dà risultati lascia il posto alla copia inclusa
  const data = useMemo(() => {
    const pick = <T,>(k: Key, f: (md: string) => T[]) => { const r = f(src[k]); return r.length ? r : f(SNAP[k]); };
    return {
      cmds: pick('commands', commands),
      keys: byHead(pick('interactive-mode', tables), KEY_GROUPS),
      cli: byHead(pick('cli-reference', tables), CLI_GROUPS),
    };
  }, [src]);

  const qq = q.trim().toLowerCase();
  const cmds = data.cmds.filter((c: WikiCmd) => has(qq, c.syn, c.text, c.alias.join(' ')));
  const filt = (ts: WikiTable[]) => ts.map((t) => ({ ...t, rows: t.rows.filter((r) => has(qq, ...r)) })).filter((t) => t.rows.length);
  const keys = filt(data.keys);
  const cli = filt(data.cli);
  const n = (ts: WikiTable[]) => ts.reduce((a, t) => a + t.rows.length, 0);

  const copy = (t: string) => {
    navigator.clipboard.writeText(t).then(() => { setCopied(t); window.setTimeout(() => setCopied((c) => (c === t ? null : c)), 1200); }, () => toast('Copia non riuscita', 'error'));
  };
  // funzione, non componente: altrimenti a ogni aggiornamento il pulsante viene ricreato e perde il fuoco
  const copyBtn = (t: string, label: string) => (
    <Btn small kind="ghost" icon={copied === t ? <Checkmark16Regular /> : <Copy16Regular />} aria-label={label} onClick={() => copy(t)}>
      {copied === t ? 'Copiato' : 'Copia'}
    </Btn>
  );
  const toggle = (k: string) => setOpen((o) => ({ ...o, [k]: !o[k] }));
  const moreBtn = (k: string, of: string) => (
    <button type="button" className="link" aria-expanded={!!open[k]} aria-label={`${open[k] ? 'Meno' : 'Altro'} su ${of}`} onClick={() => toggle(k)}>{open[k] ? 'Meno' : 'Altro'}</button>
  );
  const plain = (t: string) => t.replace(/`/g, '');

  const table = (t: WikiTable, id: string, copyFirst: boolean) => (
    <table className="wk-table" key={id}>
      <thead><tr>{t.cols.map((c, j) => <th key={j} lang="en">{c}</th>)}{copyFirst && <th><span className="sr-only">Copia</span></th>}</tr></thead>
      <tbody>
        {t.rows.map((r, i) => (
          <tr key={i}>
            {r.map((cell, j) => {
              const k = `${id}:${i}:${j}`;
              const first = j > 0 ? firstSentence(cell) : cell;
              return (
                <td key={j}>
                  <Inline text={open[k] ? cell : first} />
                  {first.length < cell.length && moreBtn(k, plain(r[0]))}
                </td>
              );
            })}
            {copyFirst && <td>{copyBtn(plain(r[0]), `Copia ${plain(r[0])}`)}</td>}
          </tr>
        ))}
      </tbody>
    </table>
  );

  const secs: [Sec, string, number][] = [['cmds', 'Comandi slash', cmds.length], ['keys', 'Scorciatoie', n(keys)], ['cli', 'Terminale', n(cli)]];
  const said = !qq ? '' : secs.map(([, name, tot]) => `${name} ${tot}`).join(', ');
  return (
    <div className="wk">
      <div className="wk-bar">
        <Search value={q} said={said} label="Cerca nei comandi" placeholder="Cerca un comando, una scorciatoia o un flag" onChange={setQ} />
        <div className="seg" role="group" aria-label="Sezione">
          {secs.map(([id, name, tot]) => <button key={id} type="button" aria-pressed={sec === id} onClick={() => setSec(id)}>{name} ({tot})</button>)}
        </div>
        {loading && <Wait />}
        <span className="sr-only" role="status">{copied && 'Copiato'}</span>
      </div>
      <p className="muted">Dalla documentazione ufficiale di Claude Code, in inglese. Comandi slash e scorciatoie si usano dentro la sessione, comandi e flag nel terminale.</p>

      {sec === 'cmds' && (
        <ul className="wk-list">
          {!cmds.length && <li className="muted">Nessun comando corrisponde.</li>}
          {cmds.map((c) => {
            const k = `c:${c.syn}`;
            const first = firstSentence(c.text);
            return (
              <li key={k}>
                <div className="wk-h">
                  <code>{c.syn}</code>
                  {c.kind !== 'cmd' && <span className="muted">{c.kind === 'skill' ? 'skill' : 'workflow'}</span>}
                  {c.alias.length > 0 && <span className="muted">anche {c.alias.join(', ')}</span>}
                  {copyBtn(c.name, `Copia ${c.name}`)}
                </div>
                <p>
                  <Inline text={open[k] ? c.text : first} />
                  {first.length < c.text.length && moreBtn(k, c.name)}
                </p>
              </li>
            );
          })}
        </ul>
      )}
      {sec === 'keys' && (keys.length ? keys.map((t) => <section key={t.head}><h2 lang="en">{t.head}</h2>{table(t, `k:${t.head}`, false)}</section>) : <p className="muted">Nessuna scorciatoia corrisponde.</p>)}
      {sec === 'cli' && (cli.length ? cli.map((t) => <section key={t.head}><h2 lang="en">{t.head}</h2>{table(t, `l:${t.head}`, true)}</section>) : <p className="muted">Nessun comando o flag corrisponde.</p>)}
    </div>
  );
}
