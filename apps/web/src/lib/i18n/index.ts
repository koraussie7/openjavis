import en, { type MessageKey } from "./en";
import ko from "./ko";
import { DEFAULT_LOCALE, localeTag, type UiLocale } from "./locales";
import { useLocale } from "./store";

const caches: Partial<Record<UiLocale, Record<MessageKey, string>>> = {
  en: en as unknown as Record<MessageKey, string>,
  ko,
};

/** Every message for `locale`. English is the base; a locale that lacks a key
 *  falls back to English, then to the key itself so nothing renders blank. */
export function messages(locale: UiLocale): Record<MessageKey, string> {
  return (caches[locale] ??= { ...(en as unknown as Record<MessageKey, string>), ...ko });
}

/** Fill {placeholders} in `text` from `vars`. An absent var is left as-is so a
 *  broken substitution is visible in the UI, not silently dropped. */
export function interpolate(text: string, vars?: Record<string, string | number>): string {
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

/** Translate `key` for `locale` with optional `vars`. Pure, so it is usable in a
 *  non-React helper: pass the locale explicitly (t(locale, "key")). */
export function t(locale: UiLocale, key: MessageKey, vars?: Record<string, string | number>): string {
  const table = messages(locale);
  const text = table[key] ?? messages(DEFAULT_LOCALE)[key] ?? key;
  return interpolate(text, vars);
}

/** The current locale + its translator. Deliberately NOT a hook: it reads the
 *  live locale from the store, so it is safe to call anywhere — including
 *  inside conditionals, ternaries, .map() and JSX — without breaking the Rules
 *  of Hooks (which a useT() hook used inline would). Re-rendering when the
 *  interface language changes is handled once, at the app root, by remounting
 *  the tree on the locale (see providers.tsx). */
export function useT(): {
  locale: UiLocale;
  t: (key: MessageKey, vars?: Record<string, string | number>) => string;
  lang: string;
} {
  const locale = useLocale.getState().locale;
  return {
    locale,
    lang: localeTag(locale),
    t: (key, vars) => t(locale, key, vars),
  };
}

/** A translator bound to the CURRENT interface language, read live from the
 *  store. Unlike useT() this is NOT a hook — safe to call inside event
 *  handlers, callbacks and plain functions. Components re-render when the
 *  locale changes via useT()/useLocale(); this is for side-effect code. */
export function getT(): (key: MessageKey, vars?: Record<string, string | number>) => string {
  const locale = useLocale.getState().locale;
  return (key, vars) => t(locale, key, vars);
}

export { useLocale } from "./store";
export { UI_LOCALES, DEFAULT_LOCALE, isUiLocale, localeTag } from "./locales";
export type { UiLocale } from "./locales";
export type { MessageKey } from "./en";
