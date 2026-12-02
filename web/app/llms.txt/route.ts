import { FAQ } from "@/lib/faq";
import { DESCRIPTION, DMG, INSTALL, NAME, REPO, SITE_URL, TAGLINE } from "@/lib/site";

// A plain text summary of the app for AI assistants (llmstxt.org), built
// from the same facts the page shows.
export function GET() {
  const body = `# ${NAME}

> ${TAGLINE} Free and open source, for macOS and Linux.

${DESCRIPTION}

## Facts

- Price: free. No account, no trial, no paid tier.
- Source code: ${REPO}
- Platforms: macOS on Apple silicon, and x86_64 Linux (X11 or Wayland, Vulkan drivers).
- Written in Rust. Scans a whole disk in seconds.
- Your own files go to the Trash with Put back. Docker volumes and containers are never touched.

## Install

- macOS and Linux, in a terminal: \`${INSTALL}\`
- macOS disk image: ${DMG}

## Questions

${FAQ.map(({ q, a }) => `### ${q}\n\n${a}`).join("\n\n")}

## Links

- [Website](${SITE_URL})
- [Source code on GitHub](${REPO})
- [Releases](${REPO}/releases)
- [Report a problem](${REPO}/issues)
`;
  return new Response(body, { headers: { "content-type": "text/plain; charset=utf-8" } });
}
