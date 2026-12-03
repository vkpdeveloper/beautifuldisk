// Answers to the questions people search for, each ending with how the app
// handles it. Paths and behavior match the app's own code (src/clutter.rs,
// src/docker.rs), so keep them in step when that changes.
//
// Text may hold `inline code`. The same data renders the pages and
// llms-full.txt, so both always say the same thing.

type Block = string | { code: string; lang?: "sh" | "json" } | { list: string[] };

export type Guide = {
  slug: string;
  title: string;
  description: string;
  /** ISO date of the last real change to the content. */
  updated: string;
  /** The answer in a few sentences, shown first. */
  answer: string;
  sections: { heading: string; blocks: Block[] }[];
  faq: { q: string; a: string }[];
};

export const GUIDES: Guide[] = [
  {
    slug: "clear-xcode-derived-data",
    title: "How to clear Xcode DerivedData and free up space",
    description:
      "Where Xcode keeps DerivedData, device support and archives on a Mac, which are safe to delete, and the commands to clear them.",
    updated: "2026-12-03",
    answer:
      "Quit Xcode and delete everything in `~/Library/Developer/Xcode/DerivedData`. Xcode rebuilds it on the next build, so you lose nothing but build time. Device support files and old simulators often take even more space, and are just as safe to remove.",
    sections: [
      {
        heading: "Where Xcode keeps its data",
        blocks: [
          {
            list: [
              "`~/Library/Developer/Xcode/DerivedData`: build output and indexes for every project you have opened. Safe to delete.",
              "`~/Library/Developer/Xcode/iOS DeviceSupport`: debug symbols copied from each iPhone and iOS version you connected. Copied again the next time you connect that device.",
              "`~/Library/Developer/Xcode/Archives`: builds you archived for release.",
              "`~/Library/Developer/CoreSimulator/Devices`: every simulator, with the apps and data installed in it.",
              "`~/Library/Caches/com.apple.dt.Xcode`: Xcode's own download cache.",
            ],
          },
        ],
      },
      {
        heading: "Clear DerivedData",
        blocks: [
          "Quit Xcode first, then run:",
          { code: "rm -rf ~/Library/Developer/Xcode/DerivedData/*" },
          "To do it from Xcode instead, open Settings, then Locations, and click the arrow next to the Derived Data path to open the folder in Finder.",
          "Product, Clean Build Folder (Shift-Command-K) only clears the build folder of the project that is open. Folders for every other project stay.",
        ],
      },
      {
        heading: "Clear device support and simulators",
        blocks: [
          {
            code: `rm -rf ~/Library/Developer/Xcode/"iOS DeviceSupport"/*
xcrun simctl delete unavailable`,
          },
          "`simctl delete unavailable` removes simulators for iOS versions that are no longer installed.",
        ],
      },
      {
        heading: "Is it safe?",
        blocks: [
          "DerivedData, device support and caches are rebuilt or copied again when needed. The first build after clearing is slower. Archives are the exception: keep the ones for versions you still ship, since you need them to read crash reports.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk finds Xcode build data, Xcode caches, previews, simulator caches, device support and archives, and shows each with its size. Build data and caches are picked for you. Device support and archives wait for you to pick them. Xcode's own data is only cleared once Xcode is closed.",
        ],
      },
    ],
    faq: [
      {
        q: "Is it safe to delete Xcode DerivedData?",
        a: "Yes. It only holds build output and indexes, and Xcode rebuilds it on the next build. Quit Xcode first so it does not write to the folder while you delete it.",
      },
      {
        q: "Why does DerivedData get so big?",
        a: "Xcode keeps a folder for every project you open, with its build products and index, and does not remove folders for projects you stopped opening.",
      },
      {
        q: "Does Clean Build Folder delete DerivedData?",
        a: "Only the build folder of the open project. DerivedData folders for every other project stay.",
      },
    ],
  },
  {
    slug: "delete-node-modules",
    title: "How to find and delete every node_modules folder",
    description:
      "Find every node_modules folder on your Mac or Linux machine with its size, delete the ones you don't need, and get them back with one install.",
    updated: "2026-12-03",
    answer:
      "Use `find` to list every node_modules folder under your projects with its size, then delete the ones you don't need. Any project gets them back with `npm install`, `pnpm install`, `yarn` or `bun install`.",
    sections: [
      {
        heading: "List them with sizes",
        blocks: [
          { code: "find ~/Developer -name node_modules -type d -prune -exec du -sh {} + | sort -h" },
          "`-prune` stops `find` from going inside each node_modules, so nested ones are not listed twice. Change `~/Developer` to wherever you keep projects.",
        ],
      },
      {
        heading: "Delete them",
        blocks: [
          { code: "find ~/Developer -name node_modules -type d -prune -exec rm -rf {} +" },
          "This deletes all of them at once. Projects you are working on need an install before they run again.",
          "`npx npkill` does the same in a terminal list, where you pick folders one at a time.",
        ],
      },
      {
        heading: "Is it safe?",
        blocks: [
          "node_modules is rebuilt from `package.json` and the lockfile. Two things to watch: a project without a lockfile may install newer versions than before, and edits made by hand inside node_modules are lost unless they are saved as patches.",
          "With pnpm, files in node_modules are links into one shared store, so deleting node_modules frees less than its size suggests. Run `pnpm store prune` to remove packages no project uses.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk finds node_modules folders in Developer, Projects, Documents, Desktop and Downloads and shows their total. The confirmation lists every folder, so you can untick projects you are working on. Folders inside coding agent worktrees are left alone, and node_modules is never picked for you.",
        ],
      },
    ],
    faq: [
      {
        q: "Will deleting node_modules break my project?",
        a: "No. Run your package manager's install command and it comes back from package.json and the lockfile.",
      },
      {
        q: "Why is node_modules so large?",
        a: "Every package brings its own dependencies, and with npm and Yarn every project keeps its own full copy. Ten projects on the same framework hold ten copies of it.",
      },
    ],
  },
  {
    slug: "docker-disk-space",
    title: "How to free up disk space used by Docker",
    description:
      "See what Docker is using with docker system df, then clear the build cache, unused images, stopped containers and logs, with what each command keeps.",
    updated: "2026-12-03",
    answer:
      "Run `docker system df` to see what takes the space. Then `docker builder prune -af` clears the build cache and `docker image prune -af` removes images no container uses. The build cache is often the largest part, and it is safe to clear.",
    sections: [
      {
        heading: "See what Docker is using",
        blocks: [{ code: "docker system df\ndocker system df -v" }, "The second command lists every image, container, volume and cache entry with its size."],
      },
      {
        heading: "Clear the build cache and unused images",
        blocks: [
          { code: "docker builder prune -af\ndocker image prune -af" },
          "Builds are slower until the cache fills again. `image prune -a` removes every image no container uses, including ones you pulled and may want later. Without `-a` it only removes untagged images.",
        ],
      },
      {
        heading: "Stopped containers and volumes",
        blocks: [
          { code: "docker container prune -f\ndocker volume prune -af" },
          "Volumes hold databases and other data. Only prune them when nothing in them matters.",
        ],
      },
      {
        heading: "Keep container logs small",
        blocks: [
          "With the default json-file log driver, a container's log grows without limit. Cap it in Docker's `daemon.json` (Docker Desktop: Settings, Docker Engine; Linux: `/etc/docker/daemon.json`), then restart Docker:",
          { lang: "json", code: '{\n  "log-driver": "json-file",\n  "log-opts": { "max-size": "10m", "max-file": "3" }\n}' },
          "The limit applies to containers created after the change.",
        ],
      },
      {
        heading: "Docker Desktop on a Mac",
        blocks: [
          "Docker Desktop keeps every image, container and volume inside one virtual disk, which macOS often counts as System Data. You can cap its size in Docker Desktop under Settings, Resources.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk's Docker panel shows container logs, the build cache, old builds of your own images, unused images, stopped containers and volumes, each with its size. Logs, the build cache, old builds and unused images are picked for you. Stopped containers and volumes are only cleared when you pick them. It can also cap logs of new containers at 30 MB each.",
        ],
      },
    ],
    faq: [
      {
        q: "Is docker system prune safe?",
        a: "It removes stopped containers, unused networks, untagged images and dangling build cache. Add `-a` to remove every unused image and all build cache too. It does not remove volumes unless you add `--volumes`.",
      },
      {
        q: "Why does Docker still use space after I delete containers?",
        a: "Images and the build cache stay until you prune them, and on a Mac, Docker Desktop's virtual disk can take a while to give freed space back.",
      },
    ],
  },
  {
    slug: "delete-ios-simulators",
    title: "How to delete old iOS simulators and Android emulators",
    description:
      "Remove iOS simulators, simulator runtimes and Android emulators you no longer use, with simctl, avdmanager or Xcode and Android Studio.",
    updated: "2026-12-03",
    answer:
      "Run `xcrun simctl delete unavailable` to remove simulators for iOS versions you no longer have, or `xcrun simctl delete all` to remove every simulator. Android emulators live in `~/.android/avd` and are removed with `avdmanager delete avd -n NAME` or from Android Studio's Device Manager.",
    sections: [
      {
        heading: "See what you have",
        blocks: [{ code: "xcrun simctl list devices\ndu -sh ~/Library/Developer/CoreSimulator/Devices" }],
      },
      {
        heading: "Delete iOS simulators",
        blocks: [
          { code: "xcrun simctl delete unavailable   # iOS versions you no longer have\nxcrun simctl delete all           # every simulator\nxcrun simctl delete <UDID>        # one simulator" },
          "Each simulator holds the apps installed in it and their data. You can add simulators again in Xcode under Window, Devices and Simulators.",
        ],
      },
      {
        heading: "Delete simulator runtimes",
        blocks: [
          "Each iOS version's runtime is a separate download of several gigabytes. List and remove them with:",
          { code: "xcrun simctl runtime list\nxcrun simctl runtime delete <ID>" },
          "Or remove them in Xcode Settings, under Components (Platforms in older versions).",
        ],
      },
      {
        heading: "Delete Android emulators",
        blocks: [
          "Each emulator is a `NAME.avd` folder and a `NAME.ini` file in `~/.android/avd`.",
          { code: "avdmanager list avd\navdmanager delete avd -n Pixel_8_API_35" },
          "System images are separate, in the `system-images` folder of your Android SDK. Remove the ones you don't use from Android Studio's SDK Manager.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk lists every iOS simulator and Android emulator with the space it takes. Simulators are deleted through simctl, and any simulator or emulator that is running is kept.",
        ],
      },
    ],
    faq: [
      {
        q: "Will deleting a simulator delete my app?",
        a: "Only the copy installed in that simulator and its data. Your project and source code are not touched.",
      },
      {
        q: "Where are iOS simulators stored?",
        a: "In `~/Library/Developer/CoreSimulator/Devices`, one folder per simulator, named by its UDID.",
      },
    ],
  },
  {
    slug: "clear-package-caches",
    title: "How to clear npm, pnpm, Yarn, bun, pip, Cargo, Go and Gradle caches",
    description:
      "The command that clears each package manager's download cache, where each cache lives, and what happens after you clear it.",
    updated: "2026-12-03",
    answer:
      "Every package manager keeps a download cache that only grows. Each one has a command to clear it, and anything removed downloads again the next time a project needs it.",
    sections: [
      {
        heading: "The commands",
        blocks: [
          {
            list: [
              "npm: `npm cache clean --force`",
              "pnpm: `pnpm store prune` (removes packages no project uses)",
              "Yarn: `yarn cache clean`",
              "bun: `bun pm cache rm`",
              "pip: `pip cache purge`",
              "uv: `uv cache clean`",
              "Go: `go clean -modcache` and `go clean -cache`",
              "Cargo: delete `~/.cargo/registry/cache` and `~/.cargo/registry/src`",
              "Gradle: stop the daemon with `./gradlew --stop`, then delete `~/.gradle/caches`",
              "Homebrew: `brew cleanup --prune=all`",
              "CocoaPods: `pod cache clean --all`",
              "Composer: `composer clear-cache`",
            ],
          },
        ],
      },
      {
        heading: "Where the caches are",
        blocks: [
          "On Linux most of them live in `~/.cache`. On a Mac most live in `~/Library/Caches`, and some in your home folder: `~/.npm`, `~/.bun/install/cache`, `~/.cargo`, `~/.gradle`, `~/go/pkg/mod` and `~/.m2/repository` for Maven.",
        ],
      },
      {
        heading: "Is it safe?",
        blocks: [
          "Yes. The next install downloads what it needs, so it is slower once and fails without internet. One exception: Maven's `~/.m2/repository` also holds anything you installed locally with `mvn install`, which only comes back when you build it again.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk finds the caches of dozens of tools, from npm, pnpm, Yarn and bun to Gradle, Cargo, Go, uv, pip, Homebrew and CocoaPods, and clears the developer caches together from one row. Caches that hold your own work, like Maven's, are shown but not picked for you.",
        ],
      },
    ],
    faq: [
      {
        q: "Will clearing the npm cache break anything?",
        a: "No. npm downloads packages again when a project installs them. Your projects' node_modules folders are not touched.",
      },
      {
        q: "What is the difference between node_modules and the npm cache?",
        a: "node_modules holds the packages one project uses. The cache, in `~/.npm`, holds downloaded copies shared by every project so installs are faster.",
      },
    ],
  },
  {
    slug: "clean-rust-target-folders",
    title: "How to clean up Rust target folders",
    description:
      "Why Rust target folders grow to tens of gigabytes, how to find every one on your disk, and how to clear them with cargo clean or cargo sweep.",
    updated: "2026-12-03",
    answer:
      "Run `cargo clean` in a project to delete its `target` folder. To find every target folder on your disk, look for the `CACHEDIR.TAG` file Cargo writes into each one.",
    sections: [
      {
        heading: "Why target folders get so big",
        blocks: [
          "Cargo keeps a separate build for every profile, target and dependency version you have built, plus incremental compilation data, and never removes old builds on its own. A project you build often can reach 20 GB.",
        ],
      },
      {
        heading: "Find every target folder",
        blocks: [
          { code: "find ~/Developer -type d -name target -prune -exec test -f {}/CACHEDIR.TAG \\; -exec du -sh {} +" },
          "Only folders that contain `CACHEDIR.TAG` are listed, so a `target` folder that is not Cargo's is left out. Swap `du -sh` for `rm -rf` to delete them.",
        ],
      },
      {
        heading: "Keep recent builds",
        blocks: [
          "`cargo sweep` removes build files you have not used for a while and keeps the rest:",
          { code: "cargo install cargo-sweep\ncargo sweep --time 30" },
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk finds target folders Cargo marked as build output in your project folders, picks them for you and lists each one in the confirmation. Cargo's download caches in `~/.cargo` are a separate row.",
        ],
      },
    ],
    faq: [
      {
        q: "Is it safe to delete the Rust target folder?",
        a: "Yes. It only holds build output. The next `cargo build` rebuilds what it needs, which takes as long as a first build.",
      },
    ],
  },
  {
    slug: "delete-ai-models",
    title: "Where Ollama, Hugging Face and LM Studio keep models, and how to delete them",
    description:
      "The folders where Ollama, Hugging Face, LM Studio and PyTorch store downloaded models on Mac and Linux, and how to remove the ones you no longer use.",
    updated: "2026-12-03",
    answer:
      "Ollama keeps models in `~/.ollama/models`, Hugging Face in `~/.cache/huggingface`, LM Studio in `~/.lmstudio/models` and PyTorch in `~/.cache/torch`. Remove an Ollama model with `ollama rm NAME`. For the others, delete the model's folder.",
    sections: [
      {
        heading: "Ollama",
        blocks: [
          { code: "ollama list\nollama rm llama3.2" },
          "On Linux, Ollama installed as a service keeps models in `/usr/share/ollama/.ollama/models` instead.",
        ],
      },
      {
        heading: "Hugging Face",
        blocks: [
          "Models downloaded with `transformers`, `diffusers` or the Hugging Face CLI go to `~/.cache/huggingface/hub`, one folder per model, named like `models--org--name`. Delete the folder of a model you no longer use. If `HF_HOME` is set, the cache is there instead.",
        ],
      },
      {
        heading: "LM Studio and PyTorch",
        blocks: [
          "LM Studio keeps models in `~/.lmstudio/models` and can delete them from its model list. PyTorch keeps weights it downloaded, for example through `torch.hub`, in `~/.cache/torch`.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk shows Ollama, Hugging Face, LM Studio and PyTorch models with their sizes. They are your downloads, so they are never picked for you.",
        ],
      },
    ],
    faq: [
      {
        q: "Can I move Ollama models to another drive?",
        a: "Yes. Set the `OLLAMA_MODELS` environment variable to the new folder and restart Ollama.",
      },
    ],
  },
  {
    slug: "mac-system-data",
    title: "Why System Data is so large on a Mac, and how to shrink it",
    description:
      "What macOS counts as System Data, why it grows so large on a developer's Mac, and which parts of it you can safely clear.",
    updated: "2026-12-03",
    answer:
      "System Data is everything macOS does not put in another category: caches, logs, local Time Machine snapshots and, on a developer's Mac, Xcode data, simulators and Docker's virtual disk. Clearing developer caches and old snapshots often shrinks it by tens of gigabytes.",
    sections: [
      {
        heading: "What counts as System Data",
        blocks: [
          {
            list: [
              "App caches in `~/Library/Caches` and logs in `~/Library/Logs`.",
              "Local Time Machine snapshots.",
              "Xcode DerivedData, device support and simulators in `~/Library/Developer`.",
              "Docker Desktop's virtual disk.",
              "Package manager caches and other hidden folders in your home folder.",
            ],
          },
        ],
      },
      {
        heading: "Check local snapshots",
        blocks: [
          { code: "tmutil listlocalsnapshots /\ntmutil deletelocalsnapshots <date>" },
          "macOS removes these by itself when space runs low, so they matter most when you need space right now.",
        ],
      },
      {
        heading: "Find the large folders",
        blocks: [
          { code: "du -sh ~/Library/* ~/.[!.]* 2>/dev/null | sort -h | tail -20" },
          "Terminal needs Full Disk Access (System Settings, Privacy & Security) to read every folder. On a developer's Mac, Xcode, simulators, Docker and package caches are usually near the top.",
        ],
      },
      {
        heading: "With Beautiful Disk",
        blocks: [
          "Beautiful Disk draws your whole disk as one bar, including the part macOS calls System Data, and lists what inside it is safe to clear, largest first.",
        ],
      },
    ],
    faq: [
      {
        q: "Can I delete System Data on a Mac?",
        a: "Not as one thing, since it is many different files. Clear the parts that are caches, build data, old simulators and snapshots, and leave the rest to macOS.",
      },
    ],
  },
];

export function guideMarkdown(guide: Guide) {
  const blocks = (list: Block[]) =>
    list.map((block) => {
      if (typeof block === "string") return block;
      if ("list" in block) return block.list.map((item) => `- ${item}`).join("\n");
      return `\`\`\`${block.lang ?? "sh"}\n${block.code}\n\`\`\``;
    });

  return [
    `# ${guide.title}`,
    guide.answer,
    ...guide.sections.flatMap((section) => [`## ${section.heading}`, ...blocks(section.blocks)]),
    "## Questions",
    ...guide.faq.flatMap(({ q, a }) => [`### ${q}`, a]),
  ].join("\n\n");
}
