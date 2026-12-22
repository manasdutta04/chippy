import { useEffect, useRef, type KeyboardEvent } from 'react';
import { usePanelCore } from '../core/context';
import type { PanelState } from '../core/types';
import { Icon } from '../ui/Icon';

interface PanelMenuProps {
  snapshot: PanelState;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAddLaptop: () => void;
}

interface MenuItem {
  readonly label: string;
  readonly hint?: string;
  readonly run: () => void;
}

export function PanelMenu({ snapshot, open, onOpenChange, onAddLaptop }: PanelMenuProps) {
  const core = usePanelCore();
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: PointerEvent) => {
      if (event.target instanceof Node && !root.current?.contains(event.target)) {
        onOpenChange(false);
      }
    };
    document.addEventListener('pointerdown', closeOutside);
    return () => document.removeEventListener('pointerdown', closeOutside);
  }, [open, onOpenChange]);

  const { openSettings } = core;
  const items: MenuItem[] = [
    { label: 'Add a laptop', run: onAddLaptop },
    ...(openSettings ? [{ label: 'Settings', run: openSettings }] : []),
    { label: 'Quit Chippy', run: () => core.quit() },
  ];
  if (snapshot.laptops.length > 0) {
    items.unshift({
      label: snapshot.paused ? 'Resume sync' : 'Pause sync',
      hint: 'P',
      run: () => core.setPaused(!snapshot.paused),
    });
  }

  const close = () => {
    onOpenChange(false);
    button.current?.focus({ preventScroll: true });
  };

  const onMenuKeyDown = (event: KeyboardEvent) => {
    // The menu owns the keyboard while it is open.
    event.stopPropagation();
    const buttons = [...(menu.current?.querySelectorAll('button') ?? [])];
    const index = buttons.findIndex((item) => item === document.activeElement);
    const targets: Record<string, number> = {
      ArrowDown: (index + 1) % buttons.length,
      ArrowUp: index - 1,
      Home: 0,
      End: -1,
    };
    const target = targets[event.key];
    if (target !== undefined) {
      event.preventDefault();
      buttons.at(target)?.focus();
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      close();
    }
  };

  return (
    <div ref={root} className="menu-anchor">
      <button
        ref={button}
        type="button"
        className="icon-button"
        aria-label="Menu"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => onOpenChange(!open)}
      >
        <Icon name="menu" />
      </button>
      {open && (
        <div ref={menu} className="menu" role="menu" tabIndex={-1} onKeyDown={onMenuKeyDown}>
          {items.map(({ label, hint, run }, index) => (
            <button
              key={label}
              type="button"
              role="menuitem"
              tabIndex={-1}
              className="menu-item"
              ref={index === 0 ? focusWhenShown : undefined}
              onPointerMove={(event) => event.currentTarget.focus({ preventScroll: true })}
              onClick={() => {
                close();
                run();
              }}
            >
              {label}
              {hint && (
                <span className="meta" aria-hidden="true">
                  {hint}
                </span>
              )}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function focusWhenShown(element: HTMLButtonElement | null) {
  element?.focus({ preventScroll: true });
}
