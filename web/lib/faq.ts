import { INSTALL, WINDOWS_INSTALL } from "./site";

// Shown on the page and sent to search engines as FAQ data, so both always
// say the same thing.
export const FAQ = [
  {
    q: "What is Beautiful Disk?",
    a: "Beautiful Disk is a free, open source app for macOS, Windows and Linux that shows what fills your disk and clears the clutter your developer tools leave behind. It scans the disk in seconds, draws it as one bar, and lays out everything that is safe to clear by size.",
  },
  {
    q: "Is Beautiful Disk free?",
    a: "Yes. It is free, with no account, no trial and no paid tier. The source code is public on GitHub.",
  },
  {
    q: "What does it clear?",
    a: "node_modules folders, Rust build output, Xcode build data, archives and device support, iOS simulators and Android emulators, agent worktrees from T3 Code, Codex, Cursor and Conductor, Docker build cache and unused images, package caches (Gradle, Maven, Yarn, pnpm, bun, npm, Go, Cargo, uv, pip, Deno, Composer, Dart, Homebrew, CocoaPods), build caches (.next, .turbo, Bazel, ccache, sccache, JetBrains, VS Code, Python .venv folders), test browsers from Playwright, Cypress and Puppeteer, browser caches, downloaded models from Hugging Face, Ollama, LM Studio and PyTorch, old installers and the Trash. It also finds old Rust toolchains, Python and Node versions, Android SDK packages, simulator runtimes and coding agent versions, editor extensions that were replaced, temp files apps left behind, unfinished downloads and site data in each browser. Your own things, like WhatsApp and Telegram media, iPhone and iPad backups and old Claude Code and Codex chats, show up unpicked and go to the Trash.",
  },
  {
    q: "Is it safe to use?",
    a: "It only offers things that can be downloaded or built again. Running simulators and emulators are kept, worktrees with changes are kept, and Docker volumes and stopped containers are only cleared when you pick them. Your own files, like duplicates and old screenshots, go to the Trash with Put back, never straight to deleted. Your own things the cleaner finds, like chat media, device backups and old agent chats, start unpicked and go to the Trash as well.",
  },
  {
    q: "How do I install Beautiful Disk on a Mac?",
    a: `Paste this in Terminal: ${INSTALL}. It installs Beautiful Disk.app in Applications and opens it. You can also download Beautiful-Disk.dmg and drag the app to Applications. It runs on Apple silicon and Intel Macs with macOS 13 or later.`,
  },
  {
    q: "How do I install Beautiful Disk on Linux?",
    a: `Paste this in a terminal: ${INSTALL}. It installs to ~/.local/bin with an app menu entry. It needs x86_64 Linux with X11 or Wayland and Vulkan drivers.`,
  },
  {
    q: "How do I install Beautiful Disk on Windows?",
    a: `Download Beautiful-Disk-Setup.exe and run it. It installs for your user only, with no admin rights, in %LOCALAPPDATA%\\Programs\\Beautiful Disk, adds a Start menu entry, and updates itself. Remove it from Settings > Apps. The app is not signed yet, so SmartScreen may stop the installer the first time: click More info, then Run anyway. Or paste this in PowerShell, which skips that and opens the app: ${WINDOWS_INSTALL}. Run it again to update. It runs on 64-bit Windows 10 and 11, on x64 and Arm.`,
  },
  {
    q: "Why does macOS say it cannot open Beautiful Disk?",
    a: "The app is not signed with Apple yet, so a copy from the DMG is stopped the first time. Click Done, then go to System Settings, Privacy & Security, scroll to Security and click Open Anyway. Installing with the Terminal command skips this.",
  },
  {
    q: "Can it find duplicate files?",
    a: "Yes. It finds files you have more than one copy of, and screenshots older than three months, in Pictures, Documents, Movies, Desktop and Downloads. Open one to see its copies side by side and pick which to keep.",
  },
];
