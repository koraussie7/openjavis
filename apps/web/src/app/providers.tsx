"use client";

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ThemeProvider } from "next-themes";
import { MotionConfig } from "motion/react";
import { useEffect, useLayoutEffect, useState, type ReactNode, Fragment } from "react";
import { useUi } from "@/lib/uiStore";
import { localeTag, useLocale } from "@/lib/i18n";
import { seedPersisted, type Saved } from "@/lib/persist";
import { migrateLocalStorage } from "@/lib/migrateLocal";
import { warmupOnLaunch } from "@/lib/live/warmup";
import { useAppearanceSync } from "@/lib/look";
import { watchRendererErrors } from "@/lib/rendererError";
import { watchPipelineConfig } from "@/lib/settingChanges";
import { watchWindowShown } from "@/lib/windowShown";

/** Keeps <html lang> equal to the interface language (screen readers, fonts,
 *  hyphenation read it), without a server/client round trip: the store is
 *  already seeded from ui.json before the first paint. */
function HtmlLangSync() {
  const locale = useLocale((s) => s.locale);
  useEffect(() => { document.documentElement.lang = localeTag(locale); }, [locale]);
  return null;
}
// Inside the ThemeProvider, which it reads the theme from.
/** Remounts the tree whenever the interface language changes, so every string
 *  drawn through useT()/getT() (which read the store live, not as a hook) is
 *  redrawn. One subscription here, instead of a hook in every component. */
function LocaleRoot({ children }: { children: ReactNode }) {
  const locale = useLocale((s) => s.locale);
  return <Fragment key={locale}>{children}</Fragment>;
}
function AppearanceSync() {
  useAppearanceSync();
  return null;
}

export function Providers({ saved, children }: { saved: Saved; children: ReactNode }) {
  // Before anything below renders, on the server and in the page alike, so both
  // draw the remembered view and hydration matches.
  useState(() => seedPersisted(saved));
  // Before the first paint the page owns: what an older version left in localStorage.
  useLayoutEffect(() => void migrateLocalStorage(), []);
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { staleTime: 10_000, refetchOnWindowFocus: false } } }),
  );
  // Desktop: the native menu (⌘,) opens Settings.
  useEffect(() => {
    (window as unknown as { openlive?: { onOpenSettings?: (cb: () => void) => void } })
      .openlive?.onOpenSettings?.(() => useUi.getState().openSettings());
    // Quietly pre-warm the voice stack (cached weights + shaders + mic driver)
    // so the first call doesn't pay the cold start.
    warmupOnLaunch();
  }, []);
  useEffect(watchRendererErrors, []);
  useEffect(watchPipelineConfig, []);
  useEffect(() => watchWindowShown(client, (window as unknown as { openlive?: { onWindowShown?: (cb: (shown: boolean) => void) => () => void } }).openlive?.onWindowShown), [client]);
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem disableTransitionOnChange>
      <AppearanceSync />
      <HtmlLangSync />
      {/* Reduce Motion, app-wide: motion drops transforms and layout moves and keeps fades. */}
      <MotionConfig reducedMotion="user">
        <QueryClientProvider client={client}><LocaleRoot>{children}</LocaleRoot></QueryClientProvider>
      </MotionConfig>
    </ThemeProvider>
  );
}
