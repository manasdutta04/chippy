import { useEffect, useState, type RefObject } from 'react';
import { usePanelCore } from '../core/context';
import type { ClipPreview, ClipText } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';

/** Enough for several screens of reading, while a 1 MB clip still opens at once. */
const MAX_CHARS = 20_000;
const count = new Intl.NumberFormat('en');

interface FullTextProps {
  clip: ClipPreview;
  scrollRef: RefObject<HTMLDivElement | null>;
}

/** The whole clip, on screen only while the user holds Space. */
export function FullText({ clip, scrollRef }: FullTextProps) {
  const core = usePanelCore();
  const [content, setContent] = useState<ClipText | null>(null);

  useEffect(() => {
    let current = true;
    void core.readClip(clip.id, MAX_CHARS).then((text) => {
      if (current) setContent(text);
    });
    return () => {
      current = false;
    };
  }, [core, clip.id]);

  const shown = content?.text.length ?? 0;
  const total = content?.totalChars ?? 0;

  return (
    <section className="full-text" aria-label="Full text">
      <div className="full-text-source meta">
        <FlavourBar flavour={clip.origin.flavour} />
        <span className="chip-origin">{clip.origin.name}</span>
        {content && (
          <span className="full-text-count">
            {shown < total
              ? `First ${count.format(shown)} of ${count.format(total)} characters`
              : `${count.format(total)} ${total === 1 ? 'character' : 'characters'}`}
          </span>
        )}
      </div>
      <div
        ref={scrollRef}
        className={
          clip.kind === 'code' || clip.kind === 'secret'
            ? 'full-text-body chip-code'
            : 'full-text-body'
        }
        dir="auto"
      >
        {content?.text}
      </div>
    </section>
  );
}
