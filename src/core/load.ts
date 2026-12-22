import type { MockCore } from '../dev/mock-core';

/**
 * A stand-in for the Rust core, for working on the UI in a browser. It is never part of a
 * build that ships.
 */
export async function loadMock(): Promise<MockCore> {
  if (!import.meta.env.DEV) throw new Error('This window is not connected to Chippy yet.');
  const [{ createMockCore }, { scenarios }] = await Promise.all([
    import('../dev/mock-core'),
    import('../dev/scenarios'),
  ]);
  return createMockCore(scenarios.connected);
}
