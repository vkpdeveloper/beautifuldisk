"use client";

import { useEffect, useRef, useState } from "react";
import { soundOn, subscribe, tick } from "@/lib/sound";

// Where each part starts in public/app.mp4, a recording of the app playing
// its own demo (`beautifuldisk --autoplay`), in seconds.
const CHAPTERS = [
  {
    at: 1.2,
    title: "Scans in seconds",
    body: "Your whole disk as one bar: apps, developer files, photos, movies, documents, music, caches, trash and system data.",
  },
  {
    at: 4.4,
    title: "Shows what can go",
    body: "Everything safe to clear, laid out by size: node_modules, build output, simulators, package caches, old agent worktrees.",
  },
  {
    at: 7.5,
    title: "Clears it all at once",
    body: "Everything you picked goes at the same time, with quiet ticks and a whoosh when it is gone.",
  },
  {
    at: 9.8,
    title: "Finds extra copies",
    body: "Files you have more than once, and screenshots older than three months. Open one to see its copies side by side and pick which to keep.",
  },
  {
    at: 15.3,
    title: "Nothing is lost",
    body: "Your own files go to the Trash, never straight to deleted. Put back is one click.",
  },
];

// The recording has no pointer in it, so one is drawn on top. Each stop is
// where the pointer is at that second, as a fraction of the frame, timed to
// what the app does there.
const STOPS = [
  { t: 0, x: 0.62, y: 0.42 },
  { t: 1.45, x: 0.955, y: 0.046, click: true }, // Rescan
  { t: 3.2, x: 0.7, y: 0.36 },
  { t: 6.0, x: 0.24, y: 0.785 }, // iOS simulators
  { t: 6.6, x: 0.71, y: 0.89 }, // Chrome cache
  { t: 7.2, x: 0.54, y: 0.785 }, // worktrees
  { t: 7.75, x: 0.94, y: 0.518, click: true }, // Clear
  { t: 10.6, x: 0.16, y: 0.78 },
  { t: 11.4, x: 0.16, y: 0.78, click: true }, // open the file
  { t: 13.2, x: 0.74, y: 0.75, click: true }, // keep the other copy
  { t: 14.5, x: 0.04, y: 0.966, click: true }, // move the spare copy
  { t: 15.5, x: 0.93, y: 0.607, click: true }, // Back
  { t: 16.2, x: 0.78, y: 0.518, click: true }, // Pick all
  { t: 17.2, x: 0.9, y: 0.518, click: true }, // Move to Trash
  { t: 19.5, x: 0.6, y: 0.72 },
];
const TRAVEL = 0.55;
const RIPPLE = 0.4;

function pointerAt(time: number) {
  let next = STOPS.findIndex((stop) => stop.t > time);
  if (next === -1) next = STOPS.length - 1;
  const to = STOPS[next];
  const from = STOPS[Math.max(0, next - 1)];
  const start = Math.max(from.t, to.t - TRAVEL);
  const p = Math.min(1, Math.max(0, (time - start) / Math.max(0.001, to.t - start)));
  const eased = p * p * (3 - 2 * p);
  const clicked = STOPS.findLast((stop) => stop.click && stop.t <= time);
  return {
    x: from.x + (to.x - from.x) * eased,
    y: from.y + (to.y - from.y) * eased,
    ripple: clicked ? (time - clicked.t) / RIPPLE : 1,
  };
}

const chapterAt = (time: number) => Math.max(0, CHAPTERS.findLastIndex((c) => c.at <= time));

export function Tour() {
  const video = useRef<HTMLVideoElement>(null);
  const pointer = useRef<HTMLDivElement>(null);
  const ripple = useRef<HTMLDivElement>(null);
  const progress = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(0);

  useEffect(() => {
    const v = video.current;
    if (!v) return;

    // Plays only while on screen, and with sound only after a first click,
    // which is when browsers allow it.
    let clicked = false;
    const mute = () => {
      v.muted = !(clicked && soundOn());
    };
    const onClick = () => {
      clicked = true;
      mute();
    };
    document.addEventListener("pointerdown", onClick);
    const unsubscribe = subscribe(mute);

    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const seen = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting && !still) void v.play().catch(() => {});
        else v.pause();
      },
      { threshold: 0.35 },
    );
    seen.observe(v);

    let frame = 0;
    const draw = () => {
      frame = requestAnimationFrame(draw);
      const time = v.currentTime;
      const at = pointerAt(time);
      if (pointer.current) {
        pointer.current.style.left = `${at.x * 100}%`;
        pointer.current.style.top = `${at.y * 100}%`;
      }
      if (ripple.current) {
        const r = Math.min(1, at.ripple);
        ripple.current.style.opacity = `${1 - r}`;
        ripple.current.style.transform = `translate(-50%, -50%) scale(${0.3 + r})`;
      }
      const index = chapterAt(time);
      setActive(index);
      if (progress.current) {
        const start = CHAPTERS[index].at;
        const end = CHAPTERS[index + 1]?.at ?? v.duration ?? start + 1;
        progress.current.style.transform = `scaleX(${Math.min(1, Math.max(0, (time - start) / (end - start)))})`;
      }
    };
    frame = requestAnimationFrame(draw);

    return () => {
      cancelAnimationFrame(frame);
      seen.disconnect();
      unsubscribe();
      document.removeEventListener("pointerdown", onClick);
    };
  }, []);

  const jump = (index: number) => {
    const v = video.current;
    if (!v) return;
    v.currentTime = CHAPTERS[index].at;
    void v.play().catch(() => {});
    tick(index / (CHAPTERS.length - 1));
  };

  return (
    <div className="grid items-center gap-10 lg:grid-cols-[minmax(0,1fr)_minmax(0,560px)] lg:gap-16">
      <ol className="order-2 lg:order-1">
        {CHAPTERS.map((chapter, index) => {
          const on = index === active;
          return (
            <li key={chapter.title} className="border-b border-line last:border-0">
              <button
                type="button"
                data-tick
                aria-current={on ? "step" : undefined}
                onClick={() => jump(index)}
                className="group relative block w-full py-4 text-left"
              >
                <h3
                  className={`text-xl font-semibold tracking-tight transition-colors sm:text-2xl ${on ? "text-fg" : "text-muted/70 group-hover:text-fg"}`}
                >
                  {chapter.title}
                </h3>
                <div
                  className={`grid transition-[grid-template-rows,opacity] duration-300 ${on ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"}`}
                >
                  <p className="overflow-hidden text-[15px] leading-relaxed text-muted">
                    <span className="block pt-2">{chapter.body}</span>
                  </p>
                </div>
                {on && (
                  <div
                    ref={progress}
                    className="absolute inset-x-0 -bottom-px h-px origin-left bg-fg"
                    style={{ transform: "scaleX(0)" }}
                  />
                )}
              </button>
            </li>
          );
        })}
      </ol>

      <figure className="order-1 overflow-hidden rounded-xl border border-white/10 bg-bg shadow-[0_40px_120px_-20px_rgb(0_0_0/0.9),0_0_0_1px_rgb(0_0_0)] lg:order-2">
        <div className="flex h-9 items-center gap-2 border-b border-line px-3.5">
          <span className="size-3 rounded-full bg-[#ff5f57]" />
          <span className="size-3 rounded-full bg-[#febc2e]" />
          <span className="size-3 rounded-full bg-[#28c840]" />
          <figcaption className="flex-1 pr-12 text-center text-[13px] font-medium text-muted">
            Beautiful Disk
          </figcaption>
        </div>
        <div className="relative">
          <video
            ref={video}
            className="block aspect-[1440/1360] w-full"
            src="/app.mp4"
            poster="/app-poster.jpg"
            width={1440}
            height={1360}
            muted
            loop
            playsInline
            preload="metadata"
            aria-label="Beautiful Disk scanning a disk, clearing 81 GB of developer clutter, then moving duplicate files to the Trash"
          />
          <div ref={pointer} className="pointer-events-none absolute left-[62%] top-[42%]" aria-hidden="true">
            <div
              ref={ripple}
              className="absolute size-9 rounded-full border-2 border-white/80 opacity-0"
            />
            <svg viewBox="0 0 16 22" className="h-[22px] w-4 drop-shadow-[0_2px_3px_rgb(0_0_0/0.6)]">
              <path
                d="M1 1v16.5l4.2-3.9 2.9 6.9 2.6-1.1-2.9-6.8H14L1 1Z"
                fill="#000"
                stroke="#fff"
                strokeWidth="1.2"
                strokeLinejoin="round"
              />
            </svg>
          </div>
        </div>
      </figure>
    </div>
  );
}
