import type { PanelState } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';
import { Icon } from '../ui/Icon';
import { PanelMenu } from './PanelMenu';

interface StatusProps {
  snapshot: PanelState;
  /** The notice below already says who is offline, so the header does not repeat it. */
  offlineExplained: boolean;
}

function Status({ snapshot, offlineExplained }: StatusProps) {
  const { laptops, paused } = snapshot;
  const [first] = laptops;
  if (!first) return <span className="status" />;

  if (paused) {
    return (
      <span className="status">
        <Icon name="pause" />
        Paused
      </span>
    );
  }

  const connected = laptops.filter(({ connection }) => connection === 'connected').length;
  return (
    <span className="status">
      {laptops.map(({ id, flavour, connection }) => (
        <FlavourBar key={id} flavour={flavour} connection={connection} />
      ))}
      {laptops.length === 1 ? (
        <span className="status-text">
          <span className="status-name">{first.name}</span>
          {first.connection === 'connected' || offlineExplained ? (
            <span className="visually-hidden">{first.connection}</span>
          ) : (
            <span className="muted">{first.connection}</span>
          )}
        </span>
      ) : (
        <span className="status-text">
          {connected} of {laptops.length} connected
        </span>
      )}
    </span>
  );
}

interface HeaderProps {
  snapshot: PanelState;
  offlineExplained: boolean;
  menuOpen: boolean;
  onMenuOpenChange: (open: boolean) => void;
  onAddLaptop: () => void;
}

export function Header({
  snapshot,
  offlineExplained,
  menuOpen,
  onMenuOpenChange,
  onAddLaptop,
}: HeaderProps) {
  return (
    <header className="panel-header">
      <Icon name="mark" />
      <h1>Chippy</h1>
      <Status snapshot={snapshot} offlineExplained={offlineExplained} />
      <PanelMenu
        snapshot={snapshot}
        open={menuOpen}
        onOpenChange={onMenuOpenChange}
        onAddLaptop={onAddLaptop}
      />
    </header>
  );
}
