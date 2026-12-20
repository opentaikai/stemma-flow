import { derived, get, writable } from 'svelte/store';
import catalogs from './i18n/catalogs.json';

type Catalog = Record<string, string>;

const allCatalogs = catalogs as unknown as Record<string, Catalog>;
const fallback: Catalog = allCatalogs.en ?? {};

export const language = writable('en');

export function translate(
  code: string,
  key: string,
  args?: Record<string, string | number>,
): string {
  const catalog = allCatalogs[code] ?? fallback;
  let text = catalog[key] ?? fallback[key] ?? key;
  if (args) {
    for (const [name, value] of Object.entries(args)) {
      text = text.replaceAll(`{${name}}`, String(value));
    }
  }
  return text;
}

export const t = derived(
  language,
  ($language) =>
    (key: string, args?: Record<string, string | number>): string =>
      translate($language, key, args),
);

export function tr(key: string, args?: Record<string, string | number>): string {
  return translate(get(language), key, args);
}

export function setLanguage(code: string): void {
  if (allCatalogs[code]) {
    language.set(code);
  }
}

export const availableLanguages = [
  { code: 'en', label: 'English' },
  { code: 'de', label: 'Deutsch' },
  { code: 'es', label: 'Español' },
  { code: 'fr', label: 'Français' },
  { code: 'it', label: 'Italiano' },
  { code: 'ru', label: 'Русский' },
  { code: 'zh-Hans', label: '简体中文' },
];
