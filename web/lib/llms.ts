import { FAQ } from "./faq";
import { GUIDES, guideMarkdown, type Guide } from "./guides";
import { DESCRIPTION, DMG, INSTALL, LAUNCH_VIDEO, NAME, REPO, SETUP_EXE, SITE_URL, TAGLINE, WINDOWS_INSTALL, WINDOWS_ZIPS } from "./site";

// The plain text summary of the app for AI assistants (llmstxt.org), built
// from the same facts the pages show. llms.txt links to the guides,
// llms-full.txt includes them.
export function llmsText({ full }: { full: boolean }) {
  const guides = full
    ? GUIDES.map((guide) => `${guideMarkdownFor(guide)}\n\nSource: ${SITE_URL}/guides/${guide.slug}`).join("\n\n---\n\n")
    : GUIDES.map((guide) => `- [${guide.title}](${SITE_URL}/guides/${guide.slug}): ${guide.description}`).join("\n");

  return `# ${NAME}

> ${TAGLINE} Free and open source, for macOS, Windows and Linux.

${DESCRIPTION}

## Facts

- Price: free. No account, no trial, no paid tier.
- License: MIT. Source code: ${REPO}
- Platforms: macOS 13 or later on Apple silicon and Intel, 64-bit Windows 10 and 11 on x64 and Arm, and x86_64 Linux (X11 or Wayland, Vulkan drivers).
- On Windows, files go to the Recycle Bin. Removing apps is not on Windows yet.
- Written in Rust. Scans a whole disk in seconds.
- Only offers what can be downloaded or built again. Running simulators and emulators, and worktrees with changes, are kept.
- Your own files go to the Trash with Put back. Chat media, device backups and old agent chats start unpicked and go to the Trash too. Docker volumes and stopped containers are only cleared when you pick them.

## Install

- macOS and Linux, in a terminal: \`${INSTALL}\`
- Windows, in PowerShell: \`${WINDOWS_INSTALL}\`
- macOS disk image: ${DMG}
- Windows installer (x64 and Arm): ${SETUP_EXE}
- Windows portable zips: ${WINDOWS_ZIPS.x64} and ${WINDOWS_ZIPS.arm}

## Questions

${FAQ.map(({ q, a }) => `### ${q}\n\n${a}`).join("\n\n")}

## Guides

${guides}

## Links

- [Website](${SITE_URL})
- [Guides](${SITE_URL}/guides)
- [How it compares with DaisyDisk, CleanMyMac, Mole and others](${SITE_URL}/compare)
- [Source code on GitHub](${REPO})
- [Releases](${REPO}/releases)
- [Launch video](${LAUNCH_VIDEO})
- [Report a problem](${REPO}/issues)
${full ? "" : `- [Everything above with the full guides](${SITE_URL}/llms-full.txt)\n`}`;
}

// Guide headings move down two levels so each guide sits under "## Guides".
function guideMarkdownFor(guide: Guide) {
  return guideMarkdown(guide).replace(/^(#+) /gm, "##$1 ");
}
