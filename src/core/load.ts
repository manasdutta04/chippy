import type { Core } from './types';

/**
 * Returns the core for this window. During development that is the mock. The bridge to the
 * Rust core is added with the app shell and becomes the only path in a production build.
 */
export async function loadCore(): Promise<Core> {
  if (import.meta.env.DEV) {
    const [{ createMockCore }, { scenarios }] = await Promise.all([
      import('../dev/mock-core'),
      import('../dev/scenarios'),
    ]);
    return createMockCore(scenarios.connected);
  }
  throw new Error('This build has no connection to the Chippy core yet.');
}
