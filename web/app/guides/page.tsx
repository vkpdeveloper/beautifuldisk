import type { Metadata } from "next";
import { JsonLd } from "@/components/json-ld";
import { GUIDES } from "@/lib/guides";
import { NAME, SHARE_IMAGES, SITE_URL } from "@/lib/site";

const description = "How to free up disk space on a Mac or Linux machine used for development: Xcode, node_modules, Docker, simulators, package caches and more.";

export const metadata: Metadata = {
  title: "Guides to freeing up disk space",
  description,
  alternates: { canonical: "/guides" },
  openGraph: { ...SHARE_IMAGES.openGraph, url: "/guides", title: `Guides to freeing up disk space | ${NAME}`, description },
  twitter: { ...SHARE_IMAGES.twitter, title: `Guides to freeing up disk space | ${NAME}`, description },
};

export default function Guides() {
  return (
    <main className="mx-auto w-full max-w-[760px] px-4 pb-20 pt-10 sm:px-6 sm:pt-16">
      <JsonLd
        data={{
          "@context": "https://schema.org",
          "@type": "CollectionPage",
          name: "Guides to freeing up disk space",
          description,
          url: `${SITE_URL}/guides`,
          isPartOf: { "@id": `${SITE_URL}/#site` },
          hasPart: GUIDES.map((guide) => ({
            "@type": "TechArticle",
            headline: guide.title,
            url: `${SITE_URL}/guides/${guide.slug}`,
          })),
        }}
      />
      <h1 className="text-4xl font-bold tracking-tight sm:text-6xl">Guides</h1>
      <ul className="mt-10 border-t border-line">
        {GUIDES.map((guide) => (
          <li key={guide.slug} className="border-b border-line">
            <a href={`/guides/${guide.slug}`} data-tick className="group block py-5">
              <h2 className="text-[19px] font-semibold transition-colors group-hover:text-muted">{guide.title}</h2>
              <p className="mt-1.5 leading-relaxed text-muted">{guide.description}</p>
            </a>
          </li>
        ))}
      </ul>
    </main>
  );
}
