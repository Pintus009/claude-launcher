import { expect, mock, test } from 'claude-code/testing'

const BAND = {
  plugin: 'fla-riga',
  component: 'PromptHint',
  surface: 'terminal',
  props: { isDraft: false, isWorking: false, hint: 'suggerimento' },
} as const

const NOW = 1_800_000_000_000
const state = (ended: number | null, at = NOW / 1000) =>
  JSON.stringify({
    id: 'abc', name: 'Prova', ended, at,
    agents: [
      { name: 'uno', status: 'ok', model: 'm-ok', started: NOW / 1000 - 9, ended: NOW / 1000 - 2 },
      { name: 'secondo', status: 'lavora', model: 'm-altro', started: NOW / 1000 - 5 },
      { name: 'terzo', status: 'attesa' },
    ],
  })

for (const [title, file, text, isShown] of [
  ['un flusso di questa chat', 's1.abc.json', state(null), true],
  ['un flusso di un\'altra chat', 's2.abc.json', state(null), false],
  ['un flusso interrotto', 's1.abc.json', state(null, NOW / 1000 - 60), false],
  ['un flusso finito da un pezzo', 's1.abc.json', state(NOW / 1000 - 60), false],
] as const) {
  test(title, async ($, on) => {
    const clock = mock.clock(on, { now: NOW })
    on('env.get', () => ({ value: 'C:/Users/x' }))
    on('session.id', () => ({ value: 's1' }))
    on('session.start', (_, e) => ({ cwd: e.cwd }))
    on('fs.exists', () => ({ value: true }))
    on('fs.list', () => ({ value: [{ name: file, kind: 'file', size: 9, mtimeMs: NOW, isLink: false }] }))
    on('fs.read', () => ({ value: text }))
    await $.session.start({ cwd: '/', surface: 'terminal', isInteractive: true })
    await clock.advance(1000)

    const ui = await $.ui.mount(BAND)
    const row = await ui.find({ type: 'Button', text: /Prova/ })
    if (!isShown) {
      expect(row).toBe(undefined)
      await ui.unmount()
      return
    }
    expect(row?.text).toBe('▸ Prova: secondo · 1/3 agenti')
    expect(await ui.find({ type: 'Text', text: /secondo/ })).toBe(undefined)

    await ui.press({ key: 'abc' })
    await clock.advance(1000)
    expect((await ui.find({ type: 'Text', text: /secondo/ }))?.text).toMatch(/● secondo {2}al lavoro\s+\d+ s {2}m-altro/)
    expect((await ui.find({ type: 'Button', text: /Prova/ }))?.text).toBe('▾ Prova: secondo · 1/3 agenti')

    await ui.press({ key: 'abc' })
    expect(await ui.find({ type: 'Text', text: /secondo/ })).toBe(undefined)
    await ui.unmount()
  })
}
