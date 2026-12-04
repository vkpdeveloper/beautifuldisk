<p align="center">
  <img src="assets/readme/banner.png" alt="Beautiful Disk, a free disk space analyzer and cleaner for macOS and Linux" width="800">
</p>

<h1 align="center">Beautiful Disk</h1>

<p align="center"><b>A free, open source disk space analyzer and cleaner for macOS, Windows and Linux.</b><br>See what fills your disk, then clear what your developer tools left behind.</p>

<p align="center">
  <a href="https://www.beautifuldisk.com">Website</a> ·
  <a href="https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/Beautiful-Disk.dmg">Download for Mac</a> ·
  <a href="https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/Beautiful-Disk-Setup.exe">Download for Windows</a> ·
  <a href="#install">Install on Linux</a> ·
  <a href="https://github.com/vkpdeveloper/beautifuldisk/releases">Releases</a>
</p>

<p align="center">
  <a href="https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/beautiful-disk-launch.mp4">
    <img src="assets/readme/launch.gif" alt="Beautiful Disk scanning a Mac, showing disk usage as a bar and clearing node_modules, Xcode data and Docker cache" width="800">
  </a>
  <br>
  <sub>Click for the video with sound.</sub>
</p>

Beautiful Disk is a native desktop app, written in Rust, that scans your whole disk in seconds and shows where the space went. It then finds the gigabytes that developer tools pile up, such as `node_modules` folders, Xcode DerivedData, iOS simulators, Docker build cache and package manager caches, and clears them in one go. Everything it offers can be downloaded or built again. It is free, with no account, no trial and no paid tier.

## What it does

- **Disk usage at a glance.** Scans your disk in seconds and shows it as one dithered bar: apps, developer files, photos, movies, documents, music, caches, trash and system data.
- **Developer cache cleaner.** Finds clutter that is safe to clear and lays it out as a treemap, sized by bytes:
  - `node_modules`, Rust `target` build output, Xcode DerivedData, archives and device support
  - iOS simulators and Android emulators, with their caches, snapshots and unused runtimes (running ones are kept)
  - Agent worktrees from T3 Code, Codex, Cursor and Conductor (only ones without changes)
  - Docker build cache and unused images (volumes and containers are never touched)
  - Package caches: Gradle, Maven, Yarn, pnpm, bun, npm, Go, Cargo, uv, pip, Deno, Composer, Dart, Homebrew, CocoaPods
  - Build caches: `.next`, `.turbo`, Bazel, ccache, sccache, JetBrains, VS Code, Python `.venv` folders
  - Test browsers (Playwright, Cypress, Puppeteer), browser caches, downloaded AI models (Hugging Face, Ollama, LM Studio, PyTorch), old installers and the Trash
  - Old versions: Rust toolchains, Python and Node versions, Android SDK packages, coding agent versions, and Homebrew packages nothing needs any more
  - Editor leftovers: extension versions VS Code, Cursor and Windsurf replaced, and the data they kept for folders you deleted
  - Unfinished downloads, temp files apps left behind, Quick Look thumbnails and the clang module cache
  - Site data in each browser, a line per site, so one site's data can go while the rest stays
  - Your own things, unpicked and moved to the Trash: WhatsApp and Telegram media, iPhone and iPad backups, Claude Code and Codex chats untouched for a week, old macOS installers and Xcode versions you don't use
- **Clears it all at once.** Everything you picked goes at the same time, with quiet ticks and a whoosh when it is gone.
- **Duplicate file finder.** Finds files you have more than one copy of, and screenshots older than three months, in Pictures, Documents, Movies, Desktop and Downloads. Open one to see its copies side by side and pick which to keep. They go to the Trash, with Put back.
- **Lives in the menu bar (macOS).** Rescans on its own every few hours, so it is ready when you open it. Settings let you hide the Dock icon, open it at login and turn sounds off.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.ps1 | iex
```

Works on Macs with Apple silicon or Intel (macOS 13 or later), x86_64 Linux and 64-bit Windows (x64 or Arm), then opens the app. Run it again to update.

- **macOS:** installs `Beautiful Disk.app` in `/Applications`. You can also download [`Beautiful-Disk.dmg`](https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/Beautiful-Disk.dmg) and drag the app to Applications. The app is not notarized yet, so a copy from the DMG is stopped the first time: go to System Settings, Privacy & Security, and click Open Anyway. The Terminal command skips this.
- **Linux:** installs to `~/.local/bin` with an app menu entry. Needs X11 or Wayland and Vulkan drivers.
- **Windows:** installs to `%LOCALAPPDATA%\Programs\Beautiful Disk` with a Start menu entry, for your user only. The `curl` command above also works from Git Bash. Or download [`Beautiful-Disk-Setup.exe`](https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/Beautiful-Disk-Setup.exe), which installs to the same place, works on x64 and Arm, and adds Beautiful Disk to Settings, Apps for uninstalling. For a portable copy, unzip [`beautiful-disk-windows-x86_64.zip`](https://github.com/vkpdeveloper/beautifuldisk/releases/latest/download/beautiful-disk-windows-x86_64.zip) (or the `aarch64` zip for Windows on Arm) and run `beautifuldisk.exe`. The app is not signed yet, so SmartScreen may stop a downloaded setup or exe the first time: click More info, then Run anyway. The PowerShell command skips this. Removing apps is not available on Windows yet.

## FAQ

### How do I free up disk space on a Mac as a developer?

Most of the space usually sits in tool output, not your own files: `node_modules` folders, Xcode DerivedData and old simulators, Docker build cache, and caches from npm, pnpm, Cargo, Gradle, Homebrew and others. Beautiful Disk finds all of these, shows how big each one is, and clears the ones you pick.

### Is it safe to delete what Beautiful Disk finds?

It only offers things that can be downloaded or built again. Running simulators and emulators are kept, agent worktrees with changes are kept, and Docker volumes and containers are never touched. Your own files, like duplicates and old screenshots, go to the Trash with Put back, never straight to deleted. Your own things the cleaner finds, like chat media, device backups and old agent chats, start unpicked and go to the Trash as well.

### How do I delete Xcode DerivedData and old iOS simulators?

Open Beautiful Disk, and Xcode build data, archives, device support and iOS simulators show up as their own blocks with their sizes. Pick them and clear. Simulators that are running are left alone.

### How do I find and delete all `node_modules` folders?

Beautiful Disk finds every `node_modules` folder on your disk, along with `.next`, `.turbo` and Python `.venv` folders, and lists them by size so you can clear the biggest first.

### Does it work on Linux?

Yes, on x86_64 Linux with X11 or Wayland and Vulkan drivers. The same install command sets it up in `~/.local/bin` with an app menu entry, and running it again updates the app.

### Is Beautiful Disk free?

Yes. No account, no trial and no paid tier. The full source code is in this repository.

## Privacy

Release builds send anonymous usage data to [PostHog](https://posthog.com), so we can see how many people use the app and which parts they use. You can turn it off in Settings with "Share anonymous usage data".

- **What is sent:** a random ID made on first launch, the app version, macOS, Windows or Linux version, CPU type, Mac model (like `Mac15,6`) or Linux distribution, and disk size. Then events: the app opening, scans (how long, how full the disk is, and whether it was a timed rescan in the background), what was cleared (the names from the app's own list, like "node_modules" or "iOS simulators", with sizes), how many duplicates and screenshots went to the Trash, your settings, and crash reports.
- **What is never sent:** file or folder paths and names, project names, your user or computer name, email, Docker image names or the apps you remove. IP addresses are not stored, and crash reports replace your home folder with `~`.
- **Feedback and problem reports** send only the score you pick and what you type, even with usage data off. After your first clear, the app asks once for a score; "Not now" puts it away for good.

Builds from source send nothing unless `POSTHOG_API_KEY` is set at build time.

## Build from source

```sh
cargo run --release            # run it
cargo run --release -- --demo  # sample data, deletes nothing
rustup target add aarch64-apple-darwin x86_64-apple-darwin  # once, for bundle.sh
./bundle.sh --dmg              # Beautiful Disk.app and the DMG (Apple silicon and Intel) in target/release
./bundle-linux.sh              # on Linux: the release tarball in target/release
cargo build --release          # on Windows: target\release\beautifuldisk.exe, with its icon
```

The website is a Next.js app in [`web/`](web): `bun install`, then `bun run dev`.

## License

[MIT](LICENSE)
