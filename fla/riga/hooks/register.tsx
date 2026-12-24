// Righetta di `fla flow` sotto la riga di stato (quella con il modello): «▸ titolo: passo in corso · 3/4 agenti». Al clic si apre l'elenco. Niente rete, niente modelli:
// legge ogni secondo gli stati che flow.py scrive in FLA_FLOWS, o ~/.claude/freellm/flow: <sessione>.<flusso>.json.
import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Agent, Flow } from '../types'

const LINGER = 20_000 // la riga resta ancora un po' dopo la fine
const STALE = 30_000 // stato fermo da tanto: il flusso è stato interrotto

const flows = atom({ plugin: 'fla-riga', key: 'flows' } as const, [])
const open = atom({ plugin: 'fla-riga', key: 'open' } as const, [])

const LOOK: Record<string, { mark: string; label: string; color?: 'success' | 'error' | 'warning' }> = {
  attesa: { mark: '·', label: 'in attesa' },
  lavora: { mark: '●', label: 'al lavoro', color: 'warning' },
  ok: { mark: '✓', label: 'finito', color: 'success' },
  fail: { mark: '✗', label: 'non riuscito', color: 'error' },
  saltato: { mark: '–', label: 'saltato' },
}
const isDone = (a: Agent) => a.status !== 'attesa' && a.status !== 'lavora'

function parse(text: string, now: number): Flow | null {
  const s = JSON.parse(text)
  const last = s.ended ? s.ended * 1000 + LINGER : s.at * 1000 + STALE
  if (now > last) return null
  const agents = s.agents.map((a: any) => ({
    name: String(a.name),
    status: String(a.status),
    model: String(a.model ?? ''),
    seconds: a.started ? Math.max(0, Math.floor((a.ended ?? now / 1000) - a.started)) : null,
  }))
  return { id: String(s.id), name: String(s.name), agents, isEnded: Boolean(s.ended) }
}

let shown = '' // vuoto: dopo una ricarica il primo giro riscrive sempre

async function poll($: EngineInterface) {
  const home = await $.env.get('USERPROFILE')
  const dir = (await $.env.get('FLA_FLOWS')) || (home && `${home}/.claude/freellm/flow`) // FLA_FLOWS: fla installato dal launcher
  if (!dir || !(await $.fs.exists(dir))) return
  const prefix = `${await $.session.id()}.`
  const now = await $.clock.now()
  const found: Flow[] = []
  for (const f of await $.fs.list(dir)) {
    if (!f.name.startsWith(prefix) || !f.name.endsWith('.json') || now - f.mtimeMs > STALE + LINGER) continue
    try {
      const flow = parse(await $.fs.read(`${dir}/${f.name}`), now)
      if (flow) found.push(flow)
    } catch {
      // file sostituito proprio in quell'istante: si rilegge tra un secondo
      const before = (await read($, flows)).find(x => f.name === `${prefix}${x.id}.json`)
      if (before) found.push(before)
    }
  }
  // da chiusa la riga non mostra i secondi: si ridisegna solo se cambia qualcosa di visibile
  const opened = await read($, open)
  const next = found.map(f => (opened.includes(f.id) ? f : { ...f, agents: f.agents.map(a => ({ ...a, seconds: null })) }))
  const key = JSON.stringify(next)
  if (key === shown) return
  shown = key
  await update($, flows, () => next)
}

/** Titolo, passi in corso (al massimo due) e conto: «Riassemblaggio del codice: analisi, ricerca · 1/4 agenti». */
function headline(f: Flow): string {
  const now = f.agents.filter(a => a.status === 'lavora').map(a => a.name)
  const steps = f.isEnded ? 'finito' : now.slice(0, 2).join(', ') + (now.length > 2 ? ` +${now.length - 2}` : '')
  const failed = f.agents.filter(a => a.status === 'fail' || a.status === 'saltato').length
  return `${f.name}${steps && `: ${steps}`} · ${f.agents.filter(isDone).length}/${f.agents.length} agenti${failed ? ` · ${failed} non riusciti` : ''}`
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    let isBusy = false
    $.clock.every(1000, async () => {
      if (isBusy) return
      isBusy = true
      try {
        await poll($)
      } finally {
        isBusy = false
      }
    })
    return next(e)
  })

  // PromptHint è la riga dei suggerimenti, subito sotto StatusLine, che invece non accetta pulsanti
  on('ui.render', { component: 'PromptHint' }, async ($, e, next) => {
    const list = await read($, flows)
    if (list.length === 0) return next(e)
    const opened = await read($, open)
    const hint = await next(e)
    const { Box, Button, Text } = $.ui.resolve(e)

    return (
      <Box flexDirection="column">
        {list.map(f => {
          const isOpen = opened.includes(f.id)
          const wide = Math.max(...f.agents.map(a => a.name.length))
          return (
            <Box flexDirection="column">
              <Button
                key={f.id}
                plain
                label={`${isOpen ? '▾' : '▸'} ${headline(f)}`}
                onPress={() => update($, open, ids => (ids.includes(f.id) ? ids.filter(x => x !== f.id) : [...ids, f.id]))}
              />
              {isOpen &&
                f.agents.map(a => {
                  const look = LOOK[a.status] ?? { mark: '?', label: a.status }
                  return (
                    <Text wrap="truncate" color={look.color} dimColor={!look.color}>
                      {`  ${look.mark} ${a.name.padEnd(wide)}  ${look.label.padEnd(12)}  ${(a.seconds === null ? '' : `${a.seconds} s`).padStart(5)}  ${a.model}`}
                    </Text>
                  )
                })}
            </Box>
          )
        })}
        {hint}
      </Box>
    )
  })
}
