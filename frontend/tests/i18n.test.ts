import { describe, expect, it } from 'vitest';
import { translate } from '../src/lib/i18n';

describe('frontend i18n', () => {
  it('translates known keys and substitutes arguments', () => {
    expect(translate('en', 'welcome.open')).toBe('Open Tree');
    expect(translate('en', 'about.version', { version: '0.1.0' })).toBe('Version 0.1.0');
  });

  it('falls back to the key for unknown entries', () => {
    expect(translate('en', 'missing.key')).toBe('missing.key');
  });

  it('has a catalog for every supported language', () => {
    for (const code of ['en', 'de', 'es', 'fr', 'it', 'ru', 'zh-Hans']) {
      expect(translate(code, 'welcome.open')).not.toBe('welcome.open');
    }
  });
});
