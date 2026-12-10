import { persisted } from "@/lib/persist";
import { DEFAULT_LOCALE, isUiLocale, type UiLocale } from "./locales";

// The remembered interface language. Lives in ui.json like the rest of the
// window's view (lib/persist.ts), so it comes back on the next launch and the
// server can seed it before the first paint.
interface LocaleState {
  locale: UiLocale;
  setLocale: (l: UiLocale) => void;
}

export const useLocale = persisted<LocaleState>("i18n", (set) => ({
  locale: DEFAULT_LOCALE,
  setLocale: (l) => set({ locale: l }),
}), {
  partialize: (s) => ({ locale: s.locale }),
  clean: (f) => (isUiLocale(f.locale) ? { locale: f.locale } : {}),
});
