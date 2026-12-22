import { isTauri } from '@tauri-apps/api/core';
import { CoreProvider, PanelProvider } from './core/context';
import { loadMock } from './core/load';
import { connectPanel } from './core/panel-bridge';
import { followTheme } from './core/theme';
import { draw, leaveOutTheBrowserMenu } from './mount';
import { PanelWindow } from './panel/PanelWindow';

const REOPEN_MS = 600;

if (isTauri()) {
  leaveOutTheBrowserMenu();
  followTheme();
  const core = await connectPanel();
  draw(
    <PanelProvider core={core}>
      <PanelWindow />
    </PanelProvider>,
  );
} else {
  // In a browser there is no shell to open the panel, so it opens itself, again and again.
  const core = await loadMock();
  followTheme(() => core.getSnapshot().settings.theme, core.subscribe);
  core.onPanelMove((move) => {
    if (move.type === 'hidden') setTimeout(() => core.showPanel(), REOPEN_MS);
  });
  draw(
    <CoreProvider core={core}>
      <PanelWindow />
    </CoreProvider>,
  );
  core.showPanel();
}
