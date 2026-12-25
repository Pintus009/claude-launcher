// Fornitori di modelli gratuiti della scheda «Modelli gratuiti», nell'ordine in cui conviene attivarli per fla.
// id = nome del fornitore in FreeLLMAPI; l'indirizzo della pagina delle chiavi sta in prepara.rs (PAGES).
// Fonti: pagine ufficiali lette il 24 dicembre 2026. Dove il sito non lo dice, qui c'è scritto.
export type Provider = {
  id: string; name: string;
  /** A che cosa serve, in poche parole. */
  use: string;
  steps: string[]; models: string[]; limits: string; data: string;
};
export const PROVIDERS: Provider[] = [
  {
    id: 'google', name: 'Google AI Studio', use: 'Ricerche, riassunti, traduzioni',
    steps: ['Entra con un account Google e accetta le condizioni. Devi avere almeno 18 anni.', 'Se l\'account è nuovo trovi già una chiave pronta. Altrimenti premi “Create API key”.', 'Copia la chiave.'],
    models: ['gemini-3.8-flash', 'gemini-3.5-flash-lite', 'gemma-4-31b'],
    limits: 'Circa 20 richieste al giorno per ogni modello Gemini, 1000 per Gemma. Senza carta.',
    data: 'In Europa Google non usa le richieste per migliorare i suoi prodotti. Fuori sì, e possono leggerle delle persone.',
  },
  {
    id: 'groq', name: 'Groq', use: 'Codice, revisioni, piani',
    steps: ['Accedi, o crea un account.', 'Premi “Create API Key” e dalle un nome, per esempio FreeLLMAPI.', 'Copia la chiave.'],
    models: ['gpt-oss-120b', 'gpt-oss-20b', 'gpt-oss-safeguard-20b', 'qwen3.8-27b'],
    limits: '10 richieste al minuto e 100 al giorno per modello.',
    data: 'Di norma non conserva le richieste.',
  },
  {
    id: 'agnes', name: 'Agnes', use: 'Riassunti, documenti, traduzioni, riserva per il codice',
    steps: ['Premi “Sign up” e crea un account.', 'Apri la sezione “API Key” e crea una chiave.', 'Copiala subito: il sito la mostra una volta sola.'],
    models: ['agnes-2.5-flash', 'agnes-3.0-flash'],
    limits: 'Gratis durante la promozione. Il numero di richieste al minuto non è dichiarato.',
    data: 'Può usare le richieste per migliorare i suoi modelli, salvo rinuncia dove prevista.',
  },
  {
    id: 'openrouter', name: 'OpenRouter', use: 'Analisi lunghe, classificazione',
    steps: ['Accedi, o crea un account. Non serve comprare crediti.', 'Crea una chiave nuova e dalle un nome.', 'Copia la chiave.', 'Se i modelli gratuiti danno errore, nelle impostazioni di privacy del sito c\'è un interruttore che ammette i fornitori che si addestrano sulle richieste. Decidi tu se accenderlo.'],
    models: ['nemotron-3.5-super-vl', 'nemotron-3.5-lightning', 'nemotron-3-nano-omni', 'lfm-3-1.7b'],
    limits: '50 richieste al giorno in tutto, per i modelli gratuiti.',
    data: 'OpenRouter non registra le richieste. Il fornitore del modello può farlo solo se accendi quell\'interruttore.',
  },
  {
    id: 'nvidia', name: 'NVIDIA', use: 'Analisi, come riserva',
    steps: ['Accedi, o crea un account con la tua email.', 'Accetta di entrare nel programma per sviluppatori, che è gratuito.', 'Crea una chiave e copiala.'],
    models: ['nemotron-3.5-lightning', 'nemotron-3-nano-omni', 'nemotron-3-ultra-550b', 'glm-5.3-flash'],
    limits: '40 richieste al minuto, secondo FreeLLMAPI.',
    data: 'La pagina delle chiavi non lo dice. Controlla le condizioni prima di inviare testi riservati.',
  },
  {
    id: 'typhoon', name: 'Typhoon', use: 'Riserva per codice e analisi',
    steps: ['Accedi, o crea un account.', 'Nel Playground apri “API Keys”.', 'Crea una chiave e copiala.'],
    models: ['typhoon-v2.5-30b'],
    limits: '5 richieste al secondo e 200 al minuto.',
    data: 'Il sito non lo dice chiaramente.',
  },
  {
    id: 'simplellm', name: 'SimpleLLM', use: 'Compiti piccoli, ultima riserva',
    steps: ['Accedi, o crea un account.', 'Nel pannello apri “API Keys” e crea una chiave.', 'Copia la chiave.'],
    models: ['gemma-4-E4B', 'Llama-3.1-8B'],
    limits: 'Una richiesta per volta. Le quote si leggono solo dal pannello.',
    data: 'La documentazione non lo dice chiaramente. I server sono in Europa.',
  },
];
