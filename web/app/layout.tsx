import type { Metadata, Viewport } from "next";
import { Figtree } from "next/font/google";
import Script from "next/script";
import { GitHubLogo } from "@/components/logos";
import { SoundToggle } from "@/components/sound-toggle";
import { DESCRIPTION, NAME, REPO, SITE_URL, TAGLINE } from "@/lib/site";
import "./globals.css";

// The font the app itself uses.
const figtree = Figtree({ variable: "--font-figtree", subsets: ["latin"] });

const GTM_ID = "GTM-P2JD4DSC";

const title = `${NAME}: free, open source disk cleaner for Mac, Windows and Linux`;

export const metadata: Metadata = {
  metadataBase: new URL(SITE_URL),
  title: { default: title, template: `%s | ${NAME}` },
  description: DESCRIPTION,
  applicationName: NAME,
  category: "technology",
  keywords: [
    "disk cleaner",
    "free disk cleaner for Mac",
    "free disk cleaner for Windows",
    "disk space analyzer",
    "clean node_modules",
    "clear Xcode derived data",
    "delete iOS simulators",
    "Docker build cache cleanup",
    "developer cache cleaner",
    "duplicate file finder",
    "macOS storage",
    "Linux disk usage",
    "open source disk cleaner",
  ],
  authors: [{ name: "vkpdeveloper", url: "https://github.com/vkpdeveloper" }],
  creator: "vkpdeveloper",
  alternates: { canonical: "/" },
  openGraph: {
    type: "website",
    url: "/",
    siteName: NAME,
    title,
    description: TAGLINE + " Free and open source, for macOS, Windows and Linux.",
    locale: "en_US",
  },
  twitter: {
    card: "summary_large_image",
    title,
    description: TAGLINE + " Free and open source, for macOS, Windows and Linux.",
  },
  robots: {
    index: true,
    follow: true,
    googleBot: { "max-image-preview": "large", "max-snippet": -1, "max-video-preview": -1 },
  },
};

export const viewport: Viewport = {
  themeColor: "#0a0a0b",
  colorScheme: "dark",
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${figtree.variable} antialiased`}>
      <body className="font-sans">
        <header className="mx-auto flex h-14 w-full max-w-[1120px] items-center justify-between px-4 sm:px-6">
          <a href="/" className="flex items-center gap-2.5 whitespace-nowrap text-[15px] font-semibold">
            {/* eslint-disable-next-line @next/next/no-img-element */}
            <img src="/icon.png" alt="" width={28} height={28} className="size-7" />
            {NAME}
          </a>
          <nav className="flex items-center gap-1">
            <SoundToggle />
            <a
              href="/compare"
              data-tick
              className="flex h-8 items-center rounded-md px-2.5 text-[13px] text-muted transition-colors hover:bg-white/5 hover:text-fg"
            >
              Compare
            </a>
            <a
              href="/guides"
              data-tick
              className="flex h-8 items-center rounded-md px-2.5 text-[13px] text-muted transition-colors hover:bg-white/5 hover:text-fg"
            >
              Guides
            </a>
            <a
              href={REPO}
              target="_blank"
              rel="noreferrer"
              data-tick
              className="flex h-8 items-center gap-2 rounded-md px-2.5 text-[13px] text-muted transition-colors hover:bg-white/5 hover:text-fg"
            >
              <GitHubLogo className="size-3.5" />
              <span className="sr-only sm:not-sr-only">GitHub</span>
            </a>
          </nav>
        </header>

        {children}

        <footer className="mx-auto flex w-full max-w-[1120px] flex-col items-center justify-between gap-3 border-t border-line px-4 py-8 text-[13px] text-muted sm:flex-row sm:px-6">
          <p>{NAME}. Free and open source.</p>
          <a href="https://maczone.app/apps/beautiful-disk?ref=badge" target="_blank">
            {/* eslint-disable-next-line @next/next/no-img-element */}
            <img src="https://maczone.app/badge.svg?theme=light" alt="Featured on MacZone" width={200} height={54} />
          </a>
          <a href={REPO} target="_blank" rel="noreferrer" className="flex items-center gap-2 hover:text-fg">
            <GitHubLogo className="size-3.5" />
            Source on GitHub
          </a>
        </footer>
        {/* Google Tag Manager. The first push is what tells the container it has started. */}
        <Script id="gtm" strategy="afterInteractive">
          {`window.dataLayer = window.dataLayer || [];
function gtag(){dataLayer.push(arguments);}
dataLayer.push({ "gtm.start": Date.now(), event: "gtm.js" });
gtag("js", new Date());`}
        </Script>
        <Script src={`https://www.googletagmanager.com/gtm.js?id=${GTM_ID}`} strategy="afterInteractive" />
      </body>
    </html>
  );
}
