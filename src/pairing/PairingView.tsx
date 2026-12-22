import { useState, type SubmitEvent, type ReactNode } from 'react';
import { useCountdownNow } from '../core/clock';
import { useCore, useSnapshot } from '../core/context';
import { flavourNames, formatCountdown, thisLaptopLabel } from '../core/format';
import { CODE_LENGTH, CODE_SPLIT } from '../core/pairing-code';
import type { JoinResult, Laptop, NearbyLaptop, PairingCode } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';
import { Icon } from '../ui/Icon';
import { CodeInput } from './CodeInput';
import './pairing.css';

export type PairingStep =
  | { readonly name: 'start' }
  | {
      readonly name: 'enter-code';
      readonly laptop: NearbyLaptop;
      /** Begins with a failed try already on screen. Used by the gallery. */
      readonly failed?: Exclude<JoinResult, 'paired'>;
    }
  | { readonly name: 'invitation' };

interface PairingViewProps {
  step: PairingStep;
  onStep: (step: PairingStep) => void;
  onClose: () => void;
  autoFocus: boolean;
}

export function PairingView({ step, onStep, onClose, autoFocus }: PairingViewProps) {
  const { laptops, pairing } = useSnapshot();
  const paired = laptops.find(({ id }) => id === pairing.completed);

  if (paired) return <Paired laptop={paired} autoFocus={autoFocus} onDone={onClose} />;

  const backToStart = () => onStep({ name: 'start' });
  switch (step.name) {
    case 'start':
      return <Start autoFocus={autoFocus} onStep={onStep} onBack={onClose} />;
    case 'enter-code':
      return (
        <EnterCode
          laptop={step.laptop}
          failed={step.failed ?? null}
          autoFocus={autoFocus}
          onBack={backToStart}
        />
      );
    case 'invitation':
      return <Invitation autoFocus={autoFocus} onBack={backToStart} />;
  }
}

interface ScreenProps {
  title: string;
  autoFocus: boolean;
  onBack: () => void;
  children: ReactNode;
}

function Screen({ title, autoFocus, onBack, children }: ScreenProps) {
  return (
    <>
      <header className="pairing-header">
        <button
          type="button"
          className="icon-button"
          aria-label="Back"
          autoFocus={autoFocus}
          onClick={onBack}
        >
          <Icon name="back" />
        </button>
        <h1>{title}</h1>
      </header>
      <main className="pairing">{children}</main>
    </>
  );
}

function CodeOffer({ code }: { code: PairingCode }) {
  const core = useCore();
  const { thisLaptop } = useSnapshot();
  const left = code.expiresAt - useCountdownNow();

  if (left <= 0) {
    return (
      <div className="code-offer">
        <p>This code has expired.</p>
        <button type="button" className="action" onClick={() => core.startPairing()}>
          Get a new code
        </button>
      </div>
    );
  }

  const { text } = code;
  return (
    <div className="code-offer">
      <p>
        On your other laptop, choose <strong>{thisLaptop.name}</strong> and type this code.
      </p>
      <p className="code" aria-label={`Code: ${text.split('').join(' ')}`}>
        <span>{text.slice(0, CODE_SPLIT)}</span>
        <span>{text.slice(CODE_SPLIT)}</span>
      </p>
      <p className="meta">Works for {formatCountdown(left)}</p>
    </div>
  );
}

interface StartProps {
  autoFocus: boolean;
  onStep: (step: PairingStep) => void;
  onBack: () => void;
}

function Start({ autoFocus, onStep, onBack }: StartProps) {
  const { pairing } = useSnapshot();
  return (
    <Screen title="Add a laptop" autoFocus={autoFocus} onBack={onBack}>
      {pairing.code && <CodeOffer code={pairing.code} />}

      <section className="nearby">
        <h2>Or type the code from</h2>
        {pairing.nearby.length === 0 ? (
          <p className="muted">
            No laptops found on this network yet. Open Chippy on the other one.
          </p>
        ) : (
          <ul>
            {pairing.nearby.map((laptop) => (
              <li key={laptop.id}>
                <button
                  type="button"
                  className="nearby-laptop"
                  onClick={() => onStep({ name: 'enter-code', laptop })}
                >
                  {laptop.name}
                  <Icon name="forward" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <button
        type="button"
        className="action action-quiet pairing-other"
        onClick={() => onStep({ name: 'invitation' })}
      >
        Laptops on different networks
      </button>
    </Screen>
  );
}

function joinProblem(result: Exclude<JoinResult, 'paired'>, name: string): string {
  switch (result) {
    case 'wrong-code':
      return 'That code didn’t match. Check the other laptop and try again.';
    case 'locked':
      return `Too many tries. Get a new code on ${name}, then start again.`;
    case 'expired':
      return `That code has expired. Get a new one on ${name}.`;
    case 'unreachable':
      return `Can’t reach ${name}. Check that both laptops are on the same network.`;
  }
}

interface EnterCodeProps {
  laptop: NearbyLaptop;
  failed: Exclude<JoinResult, 'paired'> | null;
  autoFocus: boolean;
  onBack: () => void;
}

function EnterCode({ laptop, failed, autoFocus, onBack }: EnterCodeProps) {
  const core = useCore();
  const [code, setCode] = useState('');
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState(failed);
  const locked = problem === 'locked';

  const change = async (next: string) => {
    setCode(next);
    if (next.length > 0) setProblem(null);
    if (next.length < CODE_LENGTH) return;
    setChecking(true);
    const result = await core.joinNearby(laptop.id, next);
    setChecking(false);
    if (result === 'paired') return;
    setProblem(result);
    setCode('');
  };

  return (
    <Screen title={laptop.name} autoFocus={false} onBack={onBack}>
      <p>Type the code shown on {laptop.name}.</p>
      <CodeInput
        value={code}
        label={`Code shown on ${laptop.name}`}
        invalid={problem !== null}
        disabled={checking || locked}
        autoFocus={autoFocus}
        onChange={(next) => void change(next)}
      />
      <div className="pairing-result" role="status">
        {checking && <p className="muted">Checking</p>}
        {problem && (
          <p className="problem">
            <Icon name="alert" />
            <span>{joinProblem(problem, laptop.name)}</span>
          </p>
        )}
      </div>
    </Screen>
  );
}

function Invitation({ autoFocus, onBack }: { autoFocus: boolean; onBack: () => void }) {
  const core = useCore();
  const [copied, setCopied] = useState(false);
  const [text, setText] = useState('');
  const [connecting, setConnecting] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const accept = async (event: SubmitEvent) => {
    event.preventDefault();
    setProblem(null);
    setConnecting(true);
    const result = await core.acceptInvitation(text.trim());
    setConnecting(false);
    if (result === 'invalid') {
      setProblem('That invitation didn’t work. Copy a new one on the other laptop.');
    } else if (result === 'unreachable') {
      setProblem('Can’t reach the other laptop. Check that it’s awake and online.');
    }
  };

  return (
    <Screen title="Different networks" autoFocus={autoFocus} onBack={onBack}>
      <section className="invitation">
        <h2>From this laptop</h2>
        <p className="muted">
          Copy an invitation and send it to your other laptop. It works once. Anyone who has it
          can pair, so keep it private.
        </p>
        <button
          type="button"
          className="action"
          onClick={() => void core.copyInvitation().then(() => setCopied(true))}
        >
          {copied ? 'Invitation copied' : 'Copy invitation'}
        </button>
      </section>

      <form className="invitation" onSubmit={(event) => void accept(event)}>
        <h2>
          <label htmlFor="invitation">From the other laptop</label>
        </h2>
        <div className="invitation-row">
          <input
            id="invitation"
            className="field"
            placeholder="Paste the invitation"
            autoComplete="off"
            spellCheck={false}
            value={text}
            onChange={(event) => setText(event.currentTarget.value)}
          />
          <button
            type="submit"
            className="action"
            disabled={connecting || text.trim().length === 0}
          >
            {connecting ? 'Connecting' : 'Connect'}
          </button>
        </div>
        <div role="status">
          {problem && (
            <p className="problem">
              <Icon name="alert" />
              <span>{problem}</span>
            </p>
          )}
        </div>
      </form>
    </Screen>
  );
}

interface PairedProps {
  laptop: Laptop;
  autoFocus: boolean;
  onDone: () => void;
}

/** Both screens show this. It is also where people learn what the colours mean. */
function Paired({ laptop, autoFocus, onDone }: PairedProps) {
  const { platform, thisLaptop } = useSnapshot();
  return (
    <main className="pairing paired">
      <h1>Paired with {laptop.name}</h1>
      <p className="muted">
        Copy something on either laptop. Its colour shows where it came from.
      </p>
      <ul className="laptop-pair">
        <li>
          <FlavourBar flavour={thisLaptop.flavour} />
          <span>{thisLaptopLabel(platform)}</span>
          <span className="muted">{flavourNames[thisLaptop.flavour]}</span>
        </li>
        <li>
          <FlavourBar flavour={laptop.flavour} />
          <span>{laptop.name}</span>
          <span className="muted">{flavourNames[laptop.flavour]}</span>
        </li>
      </ul>
      <button
        type="button"
        className="action action-primary"
        autoFocus={autoFocus}
        onClick={onDone}
      >
        Done
      </button>
    </main>
  );
}
