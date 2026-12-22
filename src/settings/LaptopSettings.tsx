import { useId, useState } from 'react';
import { useSettingsCore, useSettingsState } from '../core/context';
import { flavourNames, thisLaptopLabel } from '../core/format';
import { FLAVOURS, type Connection, type Flavour } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';

interface NameFieldProps {
  name: string;
  label: string;
  onRename: (name: string) => void;
}

/** Edits in place. An empty name goes back to what it was. */
function NameField({ name, label, onRename }: NameFieldProps) {
  const [draft, setDraft] = useState<string | null>(null);

  const finish = () => {
    const next = draft?.trim();
    if (next && next !== name) onRename(next);
    setDraft(null);
  };

  return (
    <input
      className="name-field"
      aria-label={label}
      maxLength={40}
      spellCheck={false}
      value={draft ?? name}
      onChange={(event) => setDraft(event.currentTarget.value)}
      onBlur={finish}
      onKeyDown={(event) => {
        if (event.key === 'Enter') finish();
        if (event.key === 'Escape' && draft !== null) {
          // Undoes the typing. A second Esc is for the window.
          event.preventDefault();
          setDraft(null);
        }
      }}
    />
  );
}

interface FlavourPickerProps {
  laptop: string;
  value: Flavour;
  onChange: (flavour: Flavour) => void;
}

function FlavourPicker({ laptop, value, onChange }: FlavourPickerProps) {
  const name = useId();
  return (
    <fieldset className="flavours">
      <legend className="visually-hidden">Flavour for {laptop}</legend>
      {FLAVOURS.map((flavour) => (
        <label key={flavour} className="flavour-choice" title={flavourNames[flavour]}>
          <input
            type="radio"
            name={name}
            className="visually-hidden"
            aria-label={flavourNames[flavour]}
            checked={flavour === value}
            onChange={() => onChange(flavour)}
          />
          <FlavourBar flavour={flavour} />
        </label>
      ))}
    </fieldset>
  );
}

const connectionText: Record<Connection, string> = {
  connected: 'Connected',
  connecting: 'Connecting',
  offline: 'Offline',
};

export function LaptopSettings() {
  const core = useSettingsCore();
  const { platform, thisLaptop, laptops } = useSettingsState();
  const [removing, setRemoving] = useState<string | null>(null);

  return (
    <ul className="laptops">
      <li className="laptop">
        <FlavourBar flavour={thisLaptop.flavour} />
        <div className="laptop-name">
          <NameField
            name={thisLaptop.name}
            label={`Name of ${thisLaptopLabel(platform).toLowerCase()}`}
            onRename={(name) => core.renameLaptop(null, name)}
          />
          <span className="meta">{thisLaptopLabel(platform)}</span>
        </div>
        <FlavourPicker
          laptop={thisLaptop.name}
          value={thisLaptop.flavour}
          onChange={(flavour) => core.setFlavour(null, flavour)}
        />
      </li>

      {laptops.map(({ id, name, flavour, connection }) =>
        removing === id ? (
          <li key={id} className="laptop laptop-removing">
            <p>
              Remove {name}? Syncing with it stops now. To use it again you’ll need to pair it
              again.
            </p>
            <button
              type="button"
              className="action"
              onClick={() => {
                core.removeLaptop(id);
                setRemoving(null);
              }}
            >
              Remove
            </button>
            <button
              type="button"
              className="action action-quiet"
              autoFocus
              onClick={() => setRemoving(null)}
            >
              Keep
            </button>
          </li>
        ) : (
          <li key={id} className="laptop">
            <FlavourBar flavour={flavour} connection={connection} />
            <div className="laptop-name">
              <NameField
                name={name}
                label={`Name of ${name}`}
                onRename={(next) => core.renameLaptop(id, next)}
              />
              <span className="meta">
                {connectionText[connection]}
                <button
                  type="button"
                  className="laptop-remove"
                  aria-label={`Remove ${name}`}
                  onClick={() => setRemoving(id)}
                >
                  Remove
                </button>
              </span>
            </div>
            <FlavourPicker
              laptop={name}
              value={flavour}
              onChange={(next) => core.setFlavour(id, next)}
            />
          </li>
        ),
      )}
    </ul>
  );
}
