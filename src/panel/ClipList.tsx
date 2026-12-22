import { useState, type RefObject } from 'react';
import { useNow } from '../core/clock';
import { formatAge } from '../core/format';
import type { ClipPreview } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';
import { ClipPreviewText } from './ClipPreviewText';
import { useListMotion } from './useListMotion';

interface ClipListProps {
  clips: readonly ClipPreview[];
  selectedId: string | null;
  listRef: RefObject<HTMLDivElement | null>;
  onSelect: (id: string) => void;
  onPaste: (id: string) => void;
}

const rowId = (clip: ClipPreview) => `chip-${clip.id}`;

export function ClipList({ clips, selectedId, listRef, onSelect, onPaste }: ClipListProps) {
  const now = useNow();
  // Clips that were here when the panel opened do not get an entrance.
  const [initialIds] = useState(() => new Set(clips.map(({ id }) => id)));
  useListMotion(listRef, clips.map(({ id }) => id).join());

  const arrivalOf = (clip: ClipPreview) => {
    if (initialIds.has(clip.id)) return undefined;
    return clip.origin.isThisLaptop ? 'local' : 'remote';
  };
  const selected = clips.find(({ id }) => id === selectedId);

  return (
    <div
      ref={listRef}
      className="chips"
      role="listbox"
      aria-label="Recent clips"
      aria-activedescendant={selected && rowId(selected)}
      tabIndex={0}
    >
      {clips.map((clip, index) => (
        <div key={clip.id} data-clip-id={clip.id} role="presentation">
          <div
            id={rowId(clip)}
            className="chip"
            role="option"
            aria-selected={clip.id === selectedId}
            data-arrival={arrivalOf(clip)}
            onPointerDown={() => onSelect(clip.id)}
            onClick={() => onPaste(clip.id)}
          >
            <FlavourBar flavour={clip.origin.flavour} />
            <span className="chip-body">
              <ClipPreviewText clip={clip} />
              <span className="chip-meta meta">
                <span className="chip-origin">{clip.origin.name}</span>
                <span>, {formatAge(now - clip.copiedAt)}</span>
                {clip.tooLarge && <span>, not synced</span>}
              </span>
            </span>
            <span className="chip-number meta" aria-hidden="true">
              {index + 1}
            </span>
          </div>
        </div>
      ))}
    </div>
  );
}
