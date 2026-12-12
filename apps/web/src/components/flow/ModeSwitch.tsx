"use client";

import { useLayoutEffect, useRef } from "react";
import { AudioLines, Mic, MessageSquare, Waves } from "lucide-react";
import { cn } from "@/lib/cn";
import { MODE_LABEL, useUi, type AppMode } from "@/lib/uiStore";
import { featureUsed } from "@/lib/featureUse";
import { defaultPttKey } from "@openlive/flow-store/shared";
import { desktopPlatform, isDesktop } from "@/lib/platform";
import { useFlowConfig } from "@/lib/flow/useFlowConfig";
import { t as tr, useLocale, type MessageKey, getT } from "@/lib/i18n";
import { keysListen, useFlowCapabilities } from "@/lib/flow/useCapabilities";
import { hotkeyKeys, keyName, liveKeys, silenceLabel, type Talk } from "@/lib/dictate/hotkey";
import { Keycaps, Segmented } from "@/components/ui";

// The app-level switch, and what each mode is. Flow's and Dictate's keys stay
// armed in every mode, so this only changes what the window shows.
//
// It has exactly one home, top centre of the window in every mode, because a
// control that moves when you use it is a control you have to find again.

/** The one place each mode is described: the switch, Welcome, the homes, the
 *  tour, Settings and the palette all read these. How to start each is ModeStart. */
/** Translated copy in the current interface language. `modeCopy(id)` reads the
 *  store synchronously so every caller (Settings, homes, onboarding, palette)
 *  gets the same strings without prop drilling. */
const copyOf = (id: AppMode, locale = useLocale.getState().locale) => ({
  tagline: tr(locale, (`modes.${id}.tagline`) as MessageKey),
  body: tr(locale, (`modes.${id}.body`) as MessageKey),
});


const modeLabel = (id: AppMode, locale = useLocale.getState().locale) => tr(locale, (`modes.${id}.label`) as MessageKey);
export const MODES = ([
  { id: "chat" as const, icon: MessageSquare },
  { id: "flow" as const, icon: Waves },
  { id: "dictate" as const, icon: Mic },
  { id: "voice" as const, icon: AudioLines },
]).map((m) => ({ ...m, label: modeLabel(m.id), ...copyOf(m.id), title: `${modeLabel(m.id)}: ${copyOf(m.id).tagline}` }));
export const modeCopy = (id: AppMode) => copyOf(id);

/** Until Flow's settings are read: the default keys. */
const DEFAULT_TALK: Talk = { mode: "handsFree", pttKey: defaultPttKey(desktopPlatform), flowKey: "ctrl", dictateKey: "option", closeAfterSilenceMs: 30_000 };

const cap = (k: string) => <Keycaps keys={hotkeyKeys(k, desktopPlatform)} label={keyName(k, desktopPlatform)} className="align-middle" />;

/** How to start and close `mode`, with this person's keys and how they talk.
 *  `on`: whether Flow or Dictate is on already. */
export function ModeStart({ mode, on = false }: { mode: AppMode; on?: boolean }) {
  const talk = useFlowConfig().config?.talk ?? DEFAULT_TALK;
  const { caps } = useFlowCapabilities();
  const keys = liveKeys(talk);
  const ptt = talk.mode === "ptt";
  const silence = talk.closeAfterSilenceMs;
  const t = getT();
  const quiet = silence === null ? null : t("ms.silence", { t: silenceLabel(silence) });
  if (mode === "chat") {
    if (!ptt) return <>{t("ms.chat.pressNewTalk")}</>;
    // Only a key that would be heard is named; without one, the call's own button is the way.
    return isDesktop && keysListen(caps)
      ? <>{t("ms.chat.pressNewHold.pre")}{cap(keys.ptt)}{t("ms.chat.pressNewHold.post")}</>
      : <>{t("ms.chat.pressNewHoldBtn")}</>;
  }
  if (mode === "flow") {
    return (
      <>
        {on ? t("ms.flow.on") : t("ms.flow.off")}
        {" "}{cap(keys.flow)}{t("ms.flow.then.pre")}
        {ptt ? <>{t("ms.flow.hold.pre")}{cap(keys.ptt)}{t("ms.flow.then.post")}</> : t("ms.flow.then.post")}
        {quiet}
      </>
    );
  }
  return (
    <>
      {on ? t("ms.dictate.on") : t("ms.dictate.off")}{t("ms.dictate.then.pre")}
      {cap(keys.dictate)}
      {ptt ? <>{t("ms.dictate.hold.pre")}{cap(keys.ptt)}{t("ms.dictate.then.post")}</> : t("ms.dictate.then.post")}
      {quiet}
    </>
  );
}
/** `ModeStart` for Flow's and Dictate's homes: open, talk and close as three tiles, so
 *  no key ever sits in a sentence that wraps. Side by side when the room allows,
 *  stacked when it does not. Settings holds the rest (close after silence). */
export function ModeSteps({ mode, on = false }: { mode: "flow" | "dictate"; on?: boolean }) {
  const talk = useFlowConfig().config?.talk ?? DEFAULT_TALK;
  const keys = liveKeys(talk);
  const toggle = mode === "flow" ? keys.flow : keys.dictate;
  const ptt = talk.mode === "ptt";
  const steps = [
    { name: mode === "flow" ? getT()("ms.steps.open") : getT()("ms.steps.start"), how: getT()("ms.steps.doubleTap"), cue: cap(toggle) },
    { name: getT()("ms.steps.talk"), how: ptt ? getT()("ms.steps.hold") : getT()("ms.steps.handsFree"), cue: ptt ? cap(keys.ptt) : <Mic aria-hidden className="size-4 text-muted-foreground" /> },
    { name: mode === "flow" ? getT()("ms.steps.close") : getT()("ms.steps.stop"), how: getT()("ms.steps.doubleTap"), cue: cap(toggle) },
  ];
  return (
    <div className="@container w-full max-w-[30rem]">
      {!on && <p className="sr-only">{getT()("ms.steps.turnOnFirst")}</p>}
      <ol className={cn("grid list-none grid-cols-1 gap-2 transition-opacity @min-[24rem]:grid-cols-3", !on && "opacity-60")}>
        {steps.map((s) => (
          <li key={s.name} className="flex items-center justify-between gap-3 rounded-xl border border-border bg-surface-raised/40 px-3 py-2.5 text-left @min-[24rem]:flex-col @min-[24rem]:justify-center @min-[24rem]:gap-2 @min-[24rem]:text-center">
            <span className="flex flex-col">
              <span className="text-label font-medium text-foreground">{s.name}</span>
              <span className="text-caption text-faint">{s.how}</span>
            </span>
            {s.cue}
          </li>
        ))}
      </ol>
    </div>
  );
}
/** The counter a switch to each mode counts, shared with the command palette. */
export const MODE_COUNTER = { chat: "n_mode_to_chat", flow: "n_mode_to_flow", dictate: "n_mode_to_dictate", voice: "n_mode_to_voice" } as const satisfies Record<AppMode, string>;
// A narrow window keeps the icons and drops the words; the tooltips and the
// accessible names still say them.
const ICONS_WHEN_NARROW = "max-sm:[&_[role=radio]>span]:sr-only max-sm:[&_[role=radio]]:px-2";

/** MODES is a module constant, so its labels are fixed at import (English).
 *  Recompute the label per the live locale at render, keeping icon/alts. */
function modeLabelAll(): Record<AppMode, string> {
  const loc = useLocale.getState().locale;
  return {
    chat: tr(loc, "modes.chat.label" as MessageKey),
    flow: tr(loc, "modes.flow.label" as MessageKey),
    dictate: tr(loc, "modes.dictate.label" as MessageKey),
    voice: tr(loc, "modes.voice.label" as MessageKey),
  };
}
function modeOptionsFor(): typeof MODES {
  const m = modeLabelAll();
  return MODES.map((o) => ({ ...o, label: m[o.id] }));
}
export function ModeSwitch({ className }: { className?: string }) {
  const mode = useUi((s) => s.mode);
  const setMode = useUi((s) => s.setMode);
  const box = useRef<HTMLDivElement>(null);
  // Every drag bar under the switch cuts a hole this size (see SwitchHole), so a
  // longer label, another mode or the narrow icon-only form is never swallowed.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const root = document.documentElement.style;
    const ro = new ResizeObserver(() => {
      const r = el.getBoundingClientRect();
      root.setProperty("--mode-switch-w", `${r.width}px`);
      root.setProperty("--mode-switch-bottom", `${r.bottom}px`);
    });
    ro.observe(el);
    return () => { ro.disconnect(); root.removeProperty("--mode-switch-w"); root.removeProperty("--mode-switch-bottom"); };
  }, []);
  // The wrapper is what the home tour points at; Segmented takes no data attributes.
  return (
    <div ref={box} className={className} data-tour="mode">
      <Segmented options={modeOptionsFor()} value={mode} onChange={(m) => { if (m !== mode) featureUsed(MODE_COUNTER[m]); setMode(m); }} label={tr(useLocale.getState().locale, "modes.whatThisShows" as MessageKey)} className={ICONS_WHEN_NARROW} />
    </div>
  );
}

/**
 * The hole the mode switch sits in.
 *
 * Electron only subtracts a no-drag element from a drag region when it is a
 * DESCENDANT of it. The switch is neither: it floats over this bar from the
 * page, so its own no-drag counts for nothing here and every click on it was
 * being swallowed as a window drag. The bar reserves the space instead, as its
 * LAST child: the bar's other children inherit its drag, and a region later in
 * the page wins, so a title stretched under the switch would drag again.
 *
 * Window-centred rather than centred in this flex row, because that is where
 * the switch is, and every bar is padded unevenly for the traffic lights. Sized
 * from the switch's own measured box, above.
 */
export const SwitchHole = () => (
  <div aria-hidden className="fixed left-1/2 top-0 h-(--mode-switch-bottom) w-(--mode-switch-w) -translate-x-1/2 [-webkit-app-region:no-drag]" />
);
