import type { Metadata } from "next";
import { connection } from "next/server";
import { chatExists, readUiState } from "@openlive/db";
import { Geist, Geist_Mono } from "next/font/google";
import { Providers } from "./providers";
import { WindowControls } from "@/components/WindowControls";
import { Toasts } from "@/components/Toasts";
import "./globals.css";

// Bundled at BUILD time by next/font (self-hosted, no runtime fetch): the same
// Geist files ship inside the app, so type renders identically on macOS and
// Windows — the layout's spacing was designed around Geist metrics.
const geistSans = Geist({ subsets: ["latin", "cyrillic"], variable: "--font-geist-sans" });
const geistMono = Geist_Mono({ subsets: ["latin", "cyrillic"], variable: "--font-geist-mono" });


export const metadata: Metadata = {
  title: "OpenLive",
  description: "Ears, eyes, and a voice for your AI. Bring your own model or talk to your coding agents. The whole voice loop runs on your device.",
};

/** What ui.json remembers, minus an open chat that has since been deleted:
 *  the window comes back to the home instead. */
function remembered() {
  const groups = readUiState();
  const chat = groups.ui?.openChat;
  if (typeof chat === "string") {
    let there = false;
    try { there = chatExists(chat); } catch { /* the database cannot be read: the home it is */ }
    if (!there) delete groups.ui!.openChat;
  }
  return groups;
}

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  // Read per request, never at build: the first HTML is the view the person left.
  await connection();
  return (
    // data-look="flat": the first paint is always flat. lib/look.ts (useAppearanceSync)
    // promotes it to "glass" right after hydration when the desktop shell reports it
    // supports glass. This used to be an inline <script> in <head>, but React does not
    // execute script tags inside components on the client and warns about it; the desktop
    // window briefly showing flat before its first glass frame is the cost of dropping
    // the render-blocking script.
    <html data-look="flat" lang="en" suppressHydrationWarning className={`${geistSans.variable} ${geistMono.variable}`}>
      <body className="h-full antialiased">

        <Providers saved={remembered()}>{children}</Providers>
        <Toasts />
        {/* Last in the body on purpose: Chromium builds the window's drag region in
            DOM order, so any later `-webkit-app-region: drag` header re-covers these
            controls' no-drag rect and the OS swallows the clicks as window drags. */}
        <WindowControls />
      </body>
    </html>
  );
}
