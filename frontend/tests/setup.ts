import { afterEach } from 'vitest';
import { cleanup } from '@testing-library/svelte';

// jsdom has no matchMedia; components and the theme module read it at import time.
if (!window.matchMedia) {
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }),
  });
}

// Unmount components rendered by @testing-library/svelte after each test
// (automatic cleanup needs vitest globals, which this project does not use).
afterEach(() => cleanup());
