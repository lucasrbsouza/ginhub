import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/svelte';
import CompatGlyph from '../../src/lib/components/CompatGlyph.svelte';
import { i18n } from '../../src/lib/i18n/index.svelte';

describe('CompatGlyph', () => {
  it('gives each status a text label, not just a color or shape', () => {
    i18n.setLocale('en-US');
    for (const [status, label] of [
      ['compatible', 'Compatible'],
      ['partial', 'Partially compatible'],
      ['incompatible', 'Incompatible'],
      ['unverified', 'Not verified'],
    ] as const) {
      const { container, unmount } = render(CompatGlyph, { props: { status } });
      expect(container.textContent).toContain(label);
      unmount();
    }
  });
});
