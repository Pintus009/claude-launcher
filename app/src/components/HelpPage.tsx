// Guida: istruzioni passo per passo e comandi di Claude Code.
import { useState } from 'react';
import { GuideTab } from './GuideTab';
import { CommandsTab } from './CommandsTab';
import { ModelsTab } from './ModelsTab';
import { Tabs } from './ui';

export function HelpPage({ start }: { start: string }) {
  const [tab, setTab] = useState(start);
  return (
    <div className="page help">
      <Tabs
        value={tab} onChange={setTab} label="Sezioni della guida"
        items={[{ id: 'guide', label: 'Passo per passo', view: () => <GuideTab /> }, { id: 'models', label: 'Modelli gratuiti', view: () => <ModelsTab /> }, { id: 'cmds', label: 'Comandi di Claude Code', view: () => <CommandsTab /> }]}
      />
    </div>
  );
}
