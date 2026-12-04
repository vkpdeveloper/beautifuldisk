// What the comparison page says about each tool. Facts about other tools
// come from their own sites, stores and repositories, read on CHECKED, and
// each entry lists where. Recheck them before changing that date.

export const CHECKED = "2026-12-03";

// true and false draw a tick or a dash; a string is shown as written.
type Value = boolean | string;

export const ROWS = [
  { key: "price", label: "Price" },
  { key: "open", label: "Open source" },
  { key: "mac", label: "macOS" },
  { key: "linux", label: "Linux" },
  { key: "kind", label: "Runs as" },
  { key: "view", label: "Shows what fills the disk" },
  { key: "dev", label: "Clears developer clutter" },
  { key: "duplicates", label: "Finds duplicates" },
  { key: "apps", label: "Removes apps with their files" },
] as const;

export type Tool = {
  name: string;
  slug: string;
  maker: string;
  url: string;
  tone: string;
  /** A logo the site already has: a file in public/brand, or apple or linux. */
  logo?: string;
  cells: Record<(typeof ROWS)[number]["key"], Value>;
  chips: string[];
  /** What it is good at, in its own terms. */
  good: string;
  /** Where Beautiful Disk differs. */
  differs: string;
  sources: string[];
};

const BLUE = "#4a8cff";
const GREEN = "#2fbf71";
const PINK = "#ff4f8b";
const PURPLE = "#9b6bff";
const TEAL = "#22c3b5";
const ORANGE = "#ff8a3d";

export const OURS: Tool = {
  name: "Beautiful Disk",
  slug: "beautiful-disk",
  maker: "vkpdeveloper",
  url: "https://www.beautifuldisk.com",
  tone: BLUE,
  cells: {
    price: "Free",
    open: "MIT",
    mac: "Apple silicon and Intel",
    linux: "x86_64",
    kind: "App",
    view: "Bar and treemap",
    dev: "node_modules, Xcode, simulators, Docker, 50+ caches",
    duplicates: true,
    apps: "macOS and Linux",
  },
  chips: [],
  good: "",
  differs: "",
  sources: ["https://github.com/vkpdeveloper/beautifuldisk"],
};

export const RIVALS: Tool[] = [
  {
    name: "DaisyDisk",
    slug: "daisydisk",
    maker: "Software Ambience",
    url: "https://daisydiskapp.com/",
    tone: PINK,
    logo: "apple",
    cells: {
      price: "$9.99 once",
      open: false,
      mac: true,
      linux: false,
      kind: "App",
      view: "Circular map",
      dev: false,
      duplicates: false,
      apps: false,
    },
    chips: ["$9.99 once", "macOS", "Mac App Store"],
    good: "A lovely circular map of your disk that you click into folder by folder. Drag what you want gone to the collector and delete it all at once. One license covers five Macs.",
    differs: "DaisyDisk shows you everything, and you decide what is safe to delete. Beautiful Disk finds what developer tools left behind and clears it for you, finds duplicates, and is free and open source.",
    sources: ["https://daisydiskapp.com/", "https://daisydiskapp.com/support/faq/", "https://apps.apple.com/us/app/daisydisk/id411643860"],
  },
  {
    name: "CleanMyMac",
    slug: "cleanmymac",
    maker: "MacPaw",
    url: "https://macpaw.com/cleanmymac",
    tone: GREEN,
    logo: "apple",
    cells: {
      price: "$39.95 a year, or $119.95 once",
      open: false,
      mac: true,
      linux: false,
      kind: "App",
      view: "Bubble map",
      dev: "Xcode, and more in a separate CLI beta",
      duplicates: true,
      apps: true,
    },
    chips: ["Paid", "macOS", "7-day trial"],
    good: "An all-in-one Mac cleaner: system junk including Xcode data, a bubble map of your storage, duplicates and similar photos, app removal, and malware and speed tools. A separate free CLI, in beta, clears node_modules, Docker and package caches.",
    differs: "CleanMyMac is paid and closed source, and its developer cleanup is split between the app and a beta CLI. Beautiful Disk does that cleanup in one free, open source app, on Windows and Linux too.",
    sources: [
      "https://macpaw.com/cleanmymac",
      "https://cleanmymac.com/blog/is-cleanmymac-safe",
      "https://macpaw.com/support/cleanmymac/knowledgebase/system-junk-cleanup-list",
      "https://github.com/MacPaw/cleanmymac-cli",
    ],
  },
  {
    name: "Mole",
    slug: "mole",
    maker: "tw93",
    url: "https://github.com/tw93/Mole",
    tone: PURPLE,
    logo: "apple",
    cells: {
      price: "Free CLI, $19 for the app",
      open: "GPL-3.0 (CLI)",
      mac: true,
      linux: "Early release",
      kind: "Terminal",
      view: "Terminal browser",
      dev: "node_modules, Xcode, simulators, Docker cache, package caches",
      duplicates: false,
      apps: true,
    },
    chips: ["Free CLI", "Open source", "Terminal"],
    good: "A wide cleanup tool for the terminal: caches, logs, project build output, Xcode and simulator data, package caches, installers and app removal, plus a disk browser and system monitor.",
    differs: "Mole's free side is a terminal tool, and its Mac app is a separate paid product. Beautiful Disk is a free, open source app with a window, and it also finds duplicate files and clears unused Docker images.",
    sources: ["https://github.com/tw93/Mole", "https://mole.fit"],
  },
  {
    name: "npkill",
    slug: "npkill",
    maker: "voidcosmos",
    url: "https://npkill.js.org",
    tone: GREEN,
    logo: "nodedotjs",
    cells: {
      price: "Free",
      open: "MIT",
      mac: true,
      linux: true,
      kind: "Terminal",
      view: false,
      dev: "node_modules and project build output",
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "Open source", "npx npkill"],
    good: "Lists node_modules folders with their size and age, and deletes the ones you pick. Version 1.0 added profiles for build output in Python, Rust, Java and many other languages.",
    differs: "It cleans project folders only. Beautiful Disk also clears Xcode data, simulators, Docker, global package caches and browser caches, and shows your whole disk.",
    sources: ["https://github.com/voidcosmos/npkill", "https://github.com/voidcosmos/npkill/releases/tag/v1.0.0"],
  },
  {
    name: "DevCleaner for Xcode",
    slug: "devcleaner",
    maker: "Konrad Kołakowski",
    url: "https://apps.apple.com/us/app/devcleaner-for-xcode/id1388020431",
    tone: BLUE,
    logo: "apple",
    cells: {
      price: "Free",
      open: "GPL-3.0",
      mac: true,
      linux: false,
      kind: "App",
      view: false,
      dev: "Xcode only",
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "Open source", "Mac App Store"],
    good: "A careful Xcode cleaner: DerivedData, archives, device support, documentation caches and old simulator logs, with the newest device support kept by default.",
    differs: "It covers Xcode and nothing else, and does not delete simulators. Beautiful Disk clears Xcode data and simulators along with everything else developer tools leave behind.",
    sources: ["https://github.com/vashpan/xcode-dev-cleaner", "https://apps.apple.com/us/app/devcleaner-for-xcode/id1388020431"],
  },
  {
    name: "OmniDiskSweeper",
    slug: "omnidisksweeper",
    maker: "The Omni Group",
    url: "https://www.omnigroup.com/more",
    tone: ORANGE,
    logo: "apple",
    cells: {
      price: "Free",
      open: false,
      mac: true,
      linux: false,
      kind: "App",
      view: "Sorted list",
      dev: false,
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "macOS"],
    good: "A simple, free classic from the Omni Group. It lists your files and folders largest first and lets you open or trash them.",
    differs: "You hunt through the list yourself and decide what is safe. Beautiful Disk knows which folders are caches and build output, and clears them together.",
    sources: ["https://www.omnigroup.com/more", "https://www.omnigroup.com/blog/ready-for-os-26"],
  },
  {
    name: "GrandPerspective",
    slug: "grandperspective",
    maker: "Erwin Bonsma",
    url: "https://grandperspectiv.sourceforge.net/",
    tone: TEAL,
    logo: "apple",
    cells: {
      price: "Free, or $2.99 on the App Store",
      open: "GPL-2.0",
      mac: true,
      linux: false,
      kind: "App",
      view: "Treemap",
      dev: false,
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "Open source", "macOS"],
    good: "A fast, simple treemap of your disk, where every file is a rectangle sized by how much space it takes. You can delete files from the view.",
    differs: "It shows the files but does not tell you which ones are safe to clear. Beautiful Disk finds caches and build output for you and clears them together.",
    sources: [
      "https://grandperspectiv.sourceforge.net/",
      "https://apps.apple.com/us/app/grandperspective/id1111570163",
    ],
  },
  {
    name: "ncdu",
    slug: "ncdu",
    maker: "Yorhel",
    url: "https://dev.yorhel.nl/ncdu",
    tone: PINK,
    logo: "linux",
    cells: {
      price: "Free",
      open: "MIT",
      mac: true,
      linux: true,
      kind: "Terminal",
      view: "Sorted list",
      dev: false,
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "Open source", "Terminal"],
    good: "The classic terminal disk usage browser. Folders sorted by size, quick to move around, and it runs on almost any Unix system, servers included.",
    differs: "You find and delete things yourself, one folder at a time. Beautiful Disk knows what can be rebuilt and clears it all at once, in a window.",
    sources: ["https://dev.yorhel.nl/ncdu", "https://dev.yorhel.nl/ncdu/man"],
  },
  {
    name: "BleachBit",
    slug: "bleachbit",
    maker: "BleachBit project",
    url: "https://www.bleachbit.org/",
    tone: ORANGE,
    logo: "linux",
    cells: {
      price: "Free",
      open: "GPL-3.0",
      mac: "Experimental",
      linux: true,
      kind: "App",
      view: false,
      dev: "node_modules, venv, Linux package caches",
      duplicates: false,
      apps: false,
    },
    chips: ["Free", "Open source", "Linux and Windows"],
    good: "Cleans browser caches, logs, temporary files and app traces on Linux and Windows, with a privacy focus and a preview before anything is deleted.",
    differs: "It has no view of what fills your disk, and does not clear Xcode, simulators, Docker images or caches like npm, pip and Homebrew. Beautiful Disk does, on macOS too.",
    sources: [
      "https://www.bleachbit.org/",
      "https://www.bleachbit.org/download",
      "https://github.com/bleachbit/bleachbit/tree/v6.0.6/cleaners",
    ],
  },
];

export const COMPARE_FAQ = [
  {
    q: "Is there a free alternative to CleanMyMac?",
    a: "Yes. Beautiful Disk is free and open source, with no account or trial. It clears the clutter developer tools leave behind (node_modules, Xcode data, simulators, Docker, package caches), finds duplicate files and removes apps with their files. CleanMyMac costs $39.95 a year or $119.95 once, according to MacPaw, and adds malware and speed tools Beautiful Disk does not have.",
  },
  {
    q: "Beautiful Disk or DaisyDisk?",
    a: "DaisyDisk is a polished, paid disk map for any Mac user, and you choose what to delete. Beautiful Disk is free, also runs on Windows and Linux, and finds what is safe to clear for you, especially developer caches and build output. It also finds duplicates, which DaisyDisk's own FAQ says it does not plan to do.",
  },
  {
    q: "Is there a free alternative to DaisyDisk?",
    a: "Beautiful Disk, GrandPerspective and OmniDiskSweeper are all free on macOS. GrandPerspective draws a treemap, OmniDiskSweeper a sorted list, and Beautiful Disk a bar and treemap plus a list of what is safe to clear.",
  },
  {
    q: "What is the best disk cleaner for developers on a Mac?",
    a: "For one app that covers it all, Beautiful Disk: node_modules, Rust build output, Xcode data, simulators, Docker, coding agent worktrees and more than 50 caches, free and open source. If you prefer the terminal, Mole covers much of the same. For one job only, DevCleaner handles Xcode and npkill handles project folders.",
  },
  {
    q: "How is Beautiful Disk different from Mole?",
    a: "Both are open source and clear developer clutter. Mole's free version runs in the terminal, and its Mac app is a separate $19 product. Beautiful Disk is a free app with a window, finds duplicate files, and clears unused Docker images and old builds, where Mole's cleanup clears Docker's build cache and untagged images.",
  },
  {
    q: "What can I use on Linux?",
    a: "Beautiful Disk runs on x86_64 Linux with X11 or Wayland. ncdu is a fast disk browser for the terminal, and BleachBit cleans browser, system and package manager caches.",
  },
];
