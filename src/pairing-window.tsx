import { PairingProvider } from './core/context';
import { closePairingWindow, connectPairing } from './core/pairing-bridge';
import { followTheme } from './core/theme';
import { draw } from './mount';
import { PairingWindow } from './pairing/PairingWindow';

// Right click would offer Refresh and Print. Text fields keep Paste.
document.addEventListener('contextmenu', (event) => {
  if (!(event.target instanceof HTMLInputElement)) event.preventDefault();
});

followTheme();
const core = await connectPairing();
draw(
  <PairingProvider core={core}>
    <PairingWindow onClose={closePairingWindow} autoFocus />
  </PairingProvider>,
);
