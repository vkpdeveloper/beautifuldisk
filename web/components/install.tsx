"use client";

import { useRef, useState, useSyncExternalStore } from "react";
import { DMG, INSTALL, REPO, SETUP_EXE, WINDOWS_INSTALL, WINDOWS_ZIPS } from "@/lib/site";
import { tick, whoosh } from "@/lib/sound";
import { track, type Os } from "@/lib/track";
import { AppleLogo, GitHubLogo, LinuxLogo, WindowsLogo } from "./logos";

const never = () => () => {};
const detect = (): Os => {
  const agent = navigator.userAgent;
  if (/Windows NT/.test(agent)) return "windows";
  if (/Linux|X11|CrOS/.test(agent) && !/Android/.test(agent)) return "linux";
  return "mac";
};

function Command({ text, os, place, quiet }: {
  text: string;
  os: Os;
  place: "hero" | "download_dialog";
  /** A plain Copy button, for when the command is not the main choice. */
  quiet?: boolean;
}) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="flex items-center gap-2 rounded-lg border border-line bg-panel p-1.5 pl-4">
      <code className="min-w-0 flex-1 overflow-x-auto whitespace-nowrap py-1.5 text-left font-mono text-[13px] text-fg [scrollbar-width:none]">
        <span className="select-none text-muted">{os === "windows" ? "PS> " : "$ "}</span>
        {text}
      </code>
      <button
        type="button"
        data-tick
        onClick={() => {
          void navigator.clipboard.writeText(text);
          tick(1);
          track("copy_install_command", { os, place });
          setCopied(true);
          setTimeout(() => setCopied(false), 1600);
        }}
        className={`h-8 w-[72px] flex-none rounded-md text-[13px] font-semibold transition-opacity hover:opacity-90 ${quiet ? "bg-white/10 text-fg" : "bg-fg text-bg"}`}
      >
        {copied ? "Copied" : "Copy"}
      </button>
    </div>
  );
}

const STEPS = [
  {
    text: "Open the DMG and drag Beautiful Disk to Applications.",
    picture: (
      <div className="flex items-center justify-center gap-4">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/icon.png" alt="" className="size-12 [image-rendering:pixelated]" />
        <svg viewBox="0 0 40 12" className="w-10 text-muted" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M1 6h36m-5-5 5 5-5 5" />
        </svg>
        <div className="flex size-12 items-center justify-center rounded-xl bg-[#3b8ff7]/15 text-[#5aa5ff]">
          <svg viewBox="0 0 24 24" className="size-7" fill="currentColor">
            <path d="M3 6.5A2.5 2.5 0 0 1 5.5 4h3.6c.7 0 1.3.3 1.8.8L12 6h6.5A2.5 2.5 0 0 1 21 8.500v9a2.500 2.500 0 0 1-2.500 2.500h-13A2.500 2.500 0 0 1 3 17.500v-11Z" />
          </svg>
        </div>
      </div>
    ),
  },
  {
    text: "Open the app. macOS says it could not check it. Click Done.",
    picture: (
      <div className="mx-auto w-44 rounded-xl bg-[#2a2a2d] p-3 text-center shadow-lg">
        <p className="text-[11px] font-semibold leading-tight text-fg">“Beautiful Disk” Not Opened</p>
        <p className="mt-1 text-[9px] leading-tight text-muted">
          Apple could not verify “Beautiful Disk” is free of malware.
        </p>
        <div className="mt-2 grid gap-1 text-[10px] font-medium">
          <span className="rounded-md bg-white/10 py-1 text-muted">Move to Trash</span>
          <span className="rounded-md bg-[#3b8ff7] py-1 text-white">Done</span>
        </div>
      </div>
    ),
  },
  {
    text: "Go to System Settings, Privacy & Security. Scroll to Security and click Open Anyway.",
    picture: (
      <div className="mx-auto w-44 rounded-xl bg-[#2a2a2d] p-3 text-left shadow-lg">
        <p className="text-[9px] font-semibold text-muted">Security</p>
        <p className="mt-1 text-[10px] leading-tight text-fg">
          “Beautiful Disk” was blocked to protect your Mac.
        </p>
        <span className="mt-2 inline-block rounded-md bg-white/15 px-2 py-1 text-[10px] font-medium text-fg ring-2 ring-[#3b8ff7]">
          Open Anyway
        </span>
      </div>
    ),
  },
];

export function Install() {
  const detected = useSyncExternalStore<Os>(never, detect, () => "mac");
  const [picked, setPicked] = useState<Os>();
  const os = picked ?? detected;
  const dialog = useRef<HTMLDialogElement>(null);

  const tabs = [
    { id: "mac", label: "macOS", Logo: AppleLogo, pitch: 0.3 },
    { id: "windows", label: "Windows", Logo: WindowsLogo, pitch: 0.5 },
    { id: "linux", label: "Linux", Logo: LinuxLogo, pitch: 0.7 },
  ] as const;

  return (
    <div className="mx-auto w-full max-w-[620px]">
      <div role="tablist" aria-label="Your computer" className="mx-auto mb-5 flex w-fit rounded-lg border border-line bg-panel p-1">
        {tabs.map(({ id, label, Logo, pitch }) => (
          <button
            key={id}
            type="button"
            role="tab"
            data-tick
            aria-selected={os === id}
            onClick={() => {
              setPicked(id);
              tick(pitch);
            }}
            className={`flex h-8 items-center gap-2 rounded-md px-3.5 text-[13px] font-medium transition-colors ${os === id ? "bg-white/10 text-fg" : "text-muted hover:text-fg"}`}
          >
            <Logo className="size-3.5" />
            {label}
          </button>
        ))}
      </div>

      {os === "mac" && (
        <>
          <a
            href={DMG}
            data-tick
            onClick={() => {
              whoosh();
              track("download_dmg", { place: "hero" });
              dialog.current?.showModal();
            }}
            className="mx-auto flex h-12 w-fit items-center gap-2.5 rounded-xl bg-fg px-6 text-base font-semibold text-bg transition-opacity hover:opacity-90"
          >
            <AppleLogo className="size-[18px]" />
            Download for Mac
          </a>
          <p className="mt-3 text-[13px] text-muted">For Apple silicon and Intel Macs, macOS 13 or later.</p>
          <p className="mb-2 mt-8 text-[13px] text-muted">Or install it from Terminal</p>
          <Command text={INSTALL} os="mac" place="hero" quiet />
        </>
      )}

      {os === "windows" && (
        <>
          <a
            href={SETUP_EXE}
            data-tick
            onClick={() => {
              whoosh();
              track("download_exe", { place: "hero" });
            }}
            className="mx-auto flex h-12 w-fit items-center gap-2.5 rounded-xl bg-fg px-6 text-base font-semibold text-bg transition-opacity hover:opacity-90"
          >
            <WindowsLogo className="size-4" />
            Download for Windows
          </a>
          <p className="mx-auto mt-3 max-w-[460px] text-balance text-[13px] text-muted">
            For 64-bit Windows 10 and 11, x64 and Arm. If SmartScreen stops it, click More info, then Run anyway.
          </p>
          <p className="mb-2 mt-8 text-[13px] text-muted">Or install it from PowerShell</p>
          <Command text={WINDOWS_INSTALL} os="windows" place="hero" quiet />
          <p className="mt-3 text-[13px] text-muted">
            Run it again to update. Or get the portable zip for{" "}
            <a href={WINDOWS_ZIPS.x64} className="text-fg underline underline-offset-2">x64</a> or{" "}
            <a href={WINDOWS_ZIPS.arm} className="text-fg underline underline-offset-2">Arm</a>.
          </p>
        </>
      )}

      {os === "linux" && (
        <>
          <Command text={INSTALL} os="linux" place="hero" />
          <p className="mt-4 text-[13px] text-muted">
            For x86_64 Linux with X11 or Wayland and Vulkan drivers. Run it again to update.
          </p>
        </>
      )}

      <dialog
        ref={dialog}
        aria-labelledby="first-open"
        onClick={(event) => {
          // A click on the backdrop lands on the dialog itself.
          if (event.target === event.currentTarget) event.currentTarget.close();
        }}
        className="m-auto w-[min(680px,calc(100vw-32px))] rounded-2xl border border-white/10 bg-bg p-0 text-left text-fg shadow-2xl"
      >
        <div className="p-5 sm:p-7">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 id="first-open" className="text-xl font-semibold tracking-tight">
                Opening it the first time
              </h2>
              <p className="mt-1.5 text-sm leading-relaxed text-muted">
                Your download has started. The app is not signed with Apple yet, so macOS stops it
                once. This gets you past it.
              </p>
            </div>
            <form method="dialog">
              <button aria-label="Close" data-tick className="flex size-8 items-center justify-center rounded-md text-muted hover:bg-white/5 hover:text-fg">
                <svg viewBox="0 0 12 12" className="size-3" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round">
                  <path d="m1 1 10 10M11 1 1 11" />
                </svg>
              </button>
            </form>
          </div>

          <ol className="mt-5 grid gap-3 sm:grid-cols-3">
            {STEPS.map((step, index) => (
              <li
                key={step.text}
                className="step flex flex-col rounded-xl border border-line bg-panel"
                style={{ "--i": index } as React.CSSProperties}
              >
                <div className="flex h-36 items-center justify-center border-b border-line px-3">
                  {step.picture}
                </div>
                <p className="flex gap-2 p-3 text-[13px] leading-snug text-fg">
                  <span className="font-mono text-muted">{index + 1}</span>
                  {step.text}
                </p>
              </li>
            ))}
          </ol>

          <div className="step mt-5" style={{ "--i": 3 } as React.CSSProperties}>
            <p className="mb-2 text-sm text-muted">
              Or skip all of that. This installs it from Terminal and macOS never asks:
            </p>
            <Command text={INSTALL} os="mac" place="download_dialog" />
          </div>

          <div
            className="step mt-6 flex flex-col items-start justify-between gap-3 border-t border-line pt-5 sm:flex-row sm:items-center"
            style={{ "--i": 4 } as React.CSSProperties}
          >
            <p className="text-sm text-muted">
              Beautiful Disk is free and open source. Want to star it on GitHub?
            </p>
            <a
              href={REPO}
              target="_blank"
              rel="noreferrer"
              data-tick
              onClick={() => track("star_on_github", { place: "download_dialog" })}
              className="flex h-9 flex-none items-center gap-2 rounded-lg bg-fg px-3.5 text-[13px] font-semibold text-bg hover:opacity-90"
            >
              <GitHubLogo className="size-4" />
              Star on GitHub
            </a>
          </div>
          <p className="mt-4 text-xs text-muted">
            Download did not start?{" "}
            <a
              href={DMG}
              onClick={() => track("download_dmg", { place: "download_dialog" })}
              className="text-fg underline underline-offset-2"
            >
              Get Beautiful-Disk.dmg
            </a>
          </p>
        </div>
      </dialog>
    </div>
  );
}
