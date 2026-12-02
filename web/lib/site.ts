export const REPO = "https://github.com/vkpdeveloper/beautifuldisk";
export const DMG = `${REPO}/releases/latest/download/Beautiful-Disk.dmg`;
export const INSTALL =
  "curl -fsSL https://raw.githubusercontent.com/vkpdeveloper/beautifuldisk/main/install.sh | sh";
export const UNBLOCK = 'xattr -dr com.apple.quarantine "/Applications/Beautiful Disk.app"';

export const NAME = "Beautiful Disk";
export const TAGLINE = "See what fills your disk, then clear what your tools left behind.";
export const DESCRIPTION =
  "Beautiful Disk is a free, open source disk cleaner for macOS and Linux. It scans your disk in seconds, shows what fills it, and clears node_modules, Xcode build data, simulators, Docker build cache, package caches and duplicate files.";

// Set NEXT_PUBLIC_SITE_URL once the site has its own domain. Until then
// Vercel's production URL is used for canonical links and share images.
export const SITE_URL =
  process.env.NEXT_PUBLIC_SITE_URL ??
  (process.env.VERCEL_PROJECT_PRODUCTION_URL
    ? `https://${process.env.VERCEL_PROJECT_PRODUCTION_URL}`
    : "http://localhost:3000");
