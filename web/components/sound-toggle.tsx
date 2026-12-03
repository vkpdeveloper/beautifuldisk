"use client";

import { useEffect, useSyncExternalStore } from "react";
import { setSound, soundOn, subscribe, tick, unlock } from "@/lib/sound";

export function useSound() {
  return useSyncExternalStore(subscribe, soundOn, () => true);
}

/**
 * The header's sound switch. It also wires up the page: the first click
 * starts audio, and anything marked `data-tick` ticks when the pointer
 * enters it, pitched by how far across the page it is.
 */
export function SoundToggle() {
  const on = useSound();

  useEffect(() => {
    const over = (event: PointerEvent) => {
      if (event.pointerType !== "mouse" || !(event.target instanceof Element)) return;
      const target = event.target.closest("[data-tick]");
      const from = event.relatedTarget instanceof Node ? event.relatedTarget : null;
      if (!target || (from && target.contains(from))) return;
      tick(event.clientX / window.innerWidth);
    };
    document.addEventListener("pointerdown", unlock);
    document.addEventListener("keydown", unlock);
    document.addEventListener("pointerover", over);
    return () => {
      document.removeEventListener("pointerdown", unlock);
      document.removeEventListener("keydown", unlock);
      document.removeEventListener("pointerover", over);
    };
  }, []);

  return (
    <button
      type="button"
      data-tick
      aria-pressed={on}
      onClick={() => {
        unlock();
        setSound(!on);
        // After the switch, so turning sound on is heard.
        tick(0.8);
      }}
      className="flex h-8 items-center gap-2 rounded-md px-2.5 text-[13px] text-muted transition-colors hover:bg-white/5 hover:text-fg"
    >
      <svg viewBox="0 0 16 16" className="size-3.5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M2 6v4h2.5L8 13V3L4.5 6H2Z" />
        {on ? <path d="M10.5 5.5a3.5 3.5 0 0 1 0 5M12.5 3.5a6.3 6.3 0 0 1 0 9" /> : <path d="m11 6 3.5 4M14.5 6 11 10" />}
      </svg>
      <span className="sr-only sm:not-sr-only">Sound {on ? "on" : "off"}</span>
    </button>
  );
}
