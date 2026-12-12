"use client";

import { Button } from "@/components/ui";
import { cn } from "@/lib/cn";
import { useT, getT } from "@/lib/i18n";

/** Skip for a first run that never comes back: it asks first, the same way in
 *  Welcome, Flow's setup and Dictate's first run. Controlled, so Esc can ask too. */
export function SkipSetup({ asking, onAsk, onKeep, onSkip, className }: {
  asking: boolean; onAsk: () => void; onKeep: () => void; onSkip: () => void; className?: string;
}) {
  if (!asking) return <Button variant="ghost" size="sm" onClick={onAsk} className={className}>{useT().t("skip.skip")}</Button>;
  return (
    <span role="group" aria-label={useT().t("skip.question")} className={cn("flex shrink-0 flex-wrap items-center gap-2", className)}>
      <span aria-live="polite" className="whitespace-nowrap text-label text-muted-strong">{useT().t("skip.question")}</span>
      <Button variant="ghost" size="sm" autoFocus onClick={onKeep}>{useT().t("skip.keepGoing")}</Button>
      <Button variant="secondary" size="sm" onClick={onSkip}>{useT().t("skip.skip")}</Button>
    </span>
  );
}
