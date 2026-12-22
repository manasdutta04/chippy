import { PairingProvider } from './core/context';
import { closePairingWindow, connectPairing } from './core/pairing-bridge';
import { followTheme } from './core/theme';
import { draw, leaveOutTheBrowserMenu } from './mount';
import { PairingWindow } from './pairing/PairingWindow';

leaveOutTheBrowserMenu();
followTheme();
const core = await connectPairing();
draw(
  <PairingProvider core={core}>
    <PairingWindow onClose={closePairingWindow} autoFocus />
  </PairingProvider>,
);
