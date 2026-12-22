import { useLayoutEffect, useRef, type RefObject } from 'react';

/**
 * Slides rows to their new places when the list changes. The animations are additive, so a
 * change that lands mid-slide continues from where the row is instead of jumping.
 */
export function useListMotion(listRef: RefObject<HTMLElement | null>, order: string) {
  const positions = useRef(new Map<string, number>());

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const animate = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const next = new Map<string, number>();

    for (const row of list.querySelectorAll<HTMLElement>('[data-clip-id]')) {
      const id = row.dataset.clipId ?? '';
      const top = row.offsetTop;
      const previous = positions.current.get(id);
      next.set(id, top);
      if (!animate || previous === undefined || previous === top) continue;
      row.animate(
        [{ transform: `translateY(${previous - top}px)` }, { transform: 'translateY(0)' }],
        { duration: 220, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)', composite: 'add' },
      );
    }
    positions.current = next;
  }, [listRef, order]);
}
