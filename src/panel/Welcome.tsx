import { thisLaptopLabel } from '../core/format';
import type { PanelState } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';

interface WelcomeProps {
  snapshot: PanelState;
  autoFocus: boolean;
  onAddLaptop: () => void;
}

/** First launch. The hollow bar is the laptop that is still missing. Pairing fills it. */
export function Welcome({ snapshot, autoFocus, onAddLaptop }: WelcomeProps) {
  return (
    <main className="welcome">
      <h2>Copy on one laptop, paste on the other</h2>
      <p className="muted">Encrypted from one laptop to the other, with no account.</p>
      <ul className="laptop-pair">
        <li>
          <FlavourBar flavour={snapshot.thisLaptop.flavour} />
          <span>{thisLaptopLabel(snapshot.platform)}</span>
          <span className="muted">Ready</span>
        </li>
        <li>
          <FlavourBar flavour="paprika" connection="offline" />
          <span>Your other laptop</span>
          <span className="muted">Open Chippy there</span>
        </li>
      </ul>
      <button
        type="button"
        className="action action-primary"
        autoFocus={autoFocus}
        onClick={onAddLaptop}
      >
        Add a laptop
      </button>
    </main>
  );
}
