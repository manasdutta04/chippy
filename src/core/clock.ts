import { useSyncExternalStore } from 'react';

function createClock(intervalMs: number) {
  let now = Date.now();
  let timer: number | undefined;
  const listeners = new Set<() => void>();

  return {
    getSnapshot: () => now,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      now = Date.now();
      timer ??= window.setInterval(() => {
        now = Date.now();
        for (const notify of listeners) notify();
      }, intervalMs);
      return () => {
        listeners.delete(listener);
        if (listeners.size > 0) return;
        window.clearInterval(timer);
        timer = undefined;
      };
    },
  };
}

// One timer per rate, shared by everything on screen and stopped when nothing is.
const ages = createClock(10_000);
const countdown = createClock(500);

/** Current time, refreshed often enough for clip ages. */
export const useNow = () => useSyncExternalStore(ages.subscribe, ages.getSnapshot);

/** Current time, refreshed often enough for a countdown in seconds. */
export const useCountdownNow = () =>
  useSyncExternalStore(countdown.subscribe, countdown.getSnapshot);
