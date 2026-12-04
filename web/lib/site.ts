export const REPO = "https://github.com/vkpdeveloper/beautifuldisk";
export const DMG = `${REPO}/releases/latest/download/Beautiful-Disk.dmg`;
export const INSTALL =
  "curl -fsSL https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.sh | sh";
export const SETUP_EXE = `${REPO}/releases/latest/download/Beautiful-Disk-Setup.exe`;
export const WINDOWS_INSTALL =
  "irm https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.ps1 | iex";
export const WINDOWS_ZIPS = {
  x64: `${REPO}/releases/latest/download/beautiful-disk-windows-x86_64.zip`,
  arm: `${REPO}/releases/latest/download/beautiful-disk-windows-aarch64.zip`,
};
export const UNBLOCK = 'xattr -dr com.apple.quarantine "/Applications/Beautiful Disk.app"';

export const LAUNCH_VIDEO = "https://www.youtube.com/watch?v=Q8C3hQjBE50";
export const AUTHOR = { "@type": "Person", name: "vkpdeveloper", url: "https://github.com/vkpdeveloper" };

export const NAME = "Beautiful Disk";

// A page that sets its own openGraph or twitter metadata replaces the root's,
// share image included, so those pages pass these again.
export const SHARE_IMAGES = {
  openGraph: { images: { url: "/opengraph-image.png", width: 1200, height: 630 } },
  twitter: { card: "summary_large_image", images: "/twitter-image.png" },
} as const;
export const TAGLINE = "See what fills your disk, then clear what your tools left behind.";
export const DESCRIPTION =
  "Beautiful Disk is a free, open source disk cleaner for macOS, Windows and Linux. It scans your disk in seconds, shows what fills it, and clears node_modules, Xcode build data, simulators, Docker build cache, package caches and duplicate files.";

// Set NEXT_PUBLIC_SITE_URL once the site has its own domain. Until then
// Vercel's production URL is used for canonical links and share images.
export const SITE_URL =
  process.env.NEXT_PUBLIC_SITE_URL ??
  (process.env.VERCEL_PROJECT_PRODUCTION_URL
    ? `https://${process.env.VERCEL_PROJECT_PRODUCTION_URL}`
    : "http://localhost:3000");
