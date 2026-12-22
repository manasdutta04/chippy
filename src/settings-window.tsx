import { CoreProvider } from './core/context';
import { loadMock } from './core/load';
import { followTheme } from './core/theme';
import { draw } from './mount';
import { Settings } from './settings/Settings';

// Not connected to the installed app yet, which has no window for it.
const core = await loadMock();
followTheme(() => core.getSnapshot().settings.theme, core.subscribe);
draw(
  <CoreProvider core={core}>
    <Settings />
  </CoreProvider>,
);
