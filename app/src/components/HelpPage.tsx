// Guida: istruzioni passo per passo e comandi di Claude Code.
import { useState } from 'react';
import { GuideTab } from './GuideTab';
import { CommandsTab } from './CommandsTab';
import { Tabs } from './ui';

export function HelpPage() {
  const [tab, setTab] = useState('guide');
  return (
    <div className="page help">
      <Tabs
        value={tab} onChange={setTab} label="Sezioni della guida"
        items={[{ id: 'guide', label: 'Passo per passo', view: () => <GuideTab /> }, { id: 'cmds', label: 'Comandi di Claude Code', view: () => <CommandsTab /> }]}
      />
    </div>
  );
}
