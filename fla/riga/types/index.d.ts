export type Agent = { name: string; status: string; model: string; seconds: number | null }
export type Flow = { id: string; name: string; agents: Agent[]; isEnded: boolean }

declare module 'claude-code' {
  interface PluginState {
    'fla-riga': { flows: Flow[]; open: string[] }
  }
}
