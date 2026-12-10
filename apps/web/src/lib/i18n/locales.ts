// Languages the UI itself can be drawn in. This is the *interface* language,
// separate from the spoken/reply language in lib/live/pipelineConfig.ts (which
// is what the AI answers in and what the voice engines speak).
export type UiLocale = "en" | "ko";

/** Every UI locale, shown in its own language in the picker. */
export const UI_LOCALES: readonly { code: UiLocale; name: string }[] = [
  { code: "en", name: "English" },
  { code: "ko", name: "한국어" },
];

export const DEFAULT_LOCALE: UiLocale = "en";

export const isUiLocale = (v: unknown): v is UiLocale =>
  v === "en" || v === "ko";

/** The BCP-47 tag for Intl/`<html lang>`: our UI codes map straight across. */
export const localeTag = (l: UiLocale): string => l;
