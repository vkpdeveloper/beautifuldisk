import type { Metadata, Viewport } from "next";
import { Figtree } from "next/font/google";
import Script from "next/script";
import { DESCRIPTION, NAME, SITE_URL, TAGLINE } from "@/lib/site";
import "./globals.css";

// The font the app itself uses.
const figtree = Figtree({ variable: "--font-figtree", subsets: ["latin"] });

const GTM_ID = "GTM-P2JD4DSC";

const title = `${NAME}: see what fills your disk, then clear it`;

export const metadata: Metadata = {
  metadataBase: new URL(SITE_URL),
  title: { default: title, template: `%s | ${NAME}` },
  description: DESCRIPTION,
  applicationName: NAME,
  category: "technology",
  keywords: [
    "disk cleaner",
    "free disk cleaner for Mac",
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
    description: TAGLINE + " Free and open source, for macOS and Linux.",
    locale: "en_US",
  },
  twitter: {
    card: "summary_large_image",
    title,
    description: TAGLINE + " Free and open source, for macOS and Linux.",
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
        {children}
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
