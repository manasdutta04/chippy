import type { Connection, Flavour } from '../core/types';

interface FlavourBarProps {
  flavour: Flavour;
  /** Offline bars are hollow and connecting bars fill, so state never depends on colour. */
  connection?: Connection;
}

/** The mark that says which laptop something belongs to. Always shown next to that laptop's name. */
export function FlavourBar({ flavour, connection = 'connected' }: FlavourBarProps) {
  return (
    <span
      className="flavour-bar"
      data-flavour={flavour}
      data-connection={connection}
      aria-hidden="true"
    />
  );
}
