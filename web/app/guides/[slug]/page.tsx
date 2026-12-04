import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { JsonLd } from "@/components/json-ld";
import { GUIDES } from "@/lib/guides";
import { AUTHOR, NAME, SHARE_IMAGES, SITE_URL } from "@/lib/site";

export function generateStaticParams() {
  return GUIDES.map(({ slug }) => ({ slug }));
}

async function find(params: PageProps<"/guides/[slug]">["params"]) {
  const { slug } = await params;
  return GUIDES.find((guide) => guide.slug === slug) ?? notFound();
}

export async function generateMetadata({ params }: PageProps<"/guides/[slug]">): Promise<Metadata> {
  const guide = await find(params);
  const url = `/guides/${guide.slug}`;
  return {
    title: guide.title,
    description: guide.description,
    alternates: { canonical: url },
    openGraph: {
      type: "article",
      url,
      title: guide.title,
      description: guide.description,
      modifiedTime: guide.updated,
      ...SHARE_IMAGES.openGraph,
    },
    twitter: { ...SHARE_IMAGES.twitter, title: guide.title, description: guide.description },
  };
}

// Text with `inline code`, as the guides write it.
function Text({ text }: { text: string }) {
  return text.split(/`([^`]+)`/).map((part, i) =>
    i % 2 ? (
      <code key={i} className="break-words rounded bg-panel px-1.5 py-0.5 font-mono text-[0.88em] text-fg">
        {part}
      </code>
    ) : (
      part
    ),
  );
}

export default async function GuidePage({ params }: PageProps<"/guides/[slug]">) {
  const guide = await find(params);
  const url = `${SITE_URL}/guides/${guide.slug}`;
  const others = GUIDES.filter((other) => other.slug !== guide.slug);

  return (
    <main className="mx-auto w-full max-w-[760px] px-4 pb-20 pt-8 sm:px-6 sm:pt-12">
      <JsonLd
        data={{
          "@context": "https://schema.org",
          "@graph": [
            {
              "@type": "TechArticle",
              headline: guide.title,
              description: guide.description,
              url,
              mainEntityOfPage: url,
              datePublished: guide.updated,
              dateModified: guide.updated,
              inLanguage: "en",
              author: AUTHOR,
              publisher: { "@type": "Organization", name: NAME, url: SITE_URL, logo: `${SITE_URL}/icon.png` },
              about: { "@id": `${SITE_URL}/#app` },
              isPartOf: { "@id": `${SITE_URL}/#site` },
            },
            {
              "@type": "BreadcrumbList",
              itemListElement: [
                { "@type": "ListItem", position: 1, name: NAME, item: SITE_URL },
                { "@type": "ListItem", position: 2, name: "Guides", item: `${SITE_URL}/guides` },
                { "@type": "ListItem", position: 3, name: guide.title, item: url },
              ],
            },
            {
              "@type": "FAQPage",
              mainEntity: guide.faq.map(({ q, a }) => ({
                "@type": "Question",
                name: q,
                acceptedAnswer: { "@type": "Answer", text: a },
              })),
            },
          ],
        }}
      />

      <nav aria-label="Breadcrumb" className="text-[13px] text-muted">
        <a href="/guides" className="hover:text-fg">
          Guides
        </a>
      </nav>

      <article>
        <h1 className="mt-4 text-balance text-4xl font-bold leading-[1.08] tracking-tight sm:text-5xl">{guide.title}</h1>
        <p className="mt-3 text-[13px] text-muted">
          Updated <time dateTime={guide.updated}>{new Date(guide.updated).toLocaleDateString("en-US", { dateStyle: "long", timeZone: "UTC" })}</time>
        </p>
        <p className="mt-8 text-lg leading-relaxed">
          <Text text={guide.answer} />
        </p>

        {guide.sections.map((section) => (
          <section key={section.heading} className="mt-12">
            <h2 className="text-2xl font-bold tracking-tight">{section.heading}</h2>
            {section.blocks.map((block, i) => {
              if (typeof block === "string") {
                return (
                  <p key={i} className="mt-4 leading-relaxed text-muted">
                    <Text text={block} />
                  </p>
                );
              }
              if ("list" in block) {
                return (
                  <ul key={i} className="mt-4 list-disc space-y-2 pl-5 leading-relaxed text-muted marker:text-line">
                    {block.list.map((item) => (
                      <li key={item}>
                        <Text text={item} />
                      </li>
                    ))}
                  </ul>
                );
              }
              return (
                <pre key={i} className="mt-4 overflow-x-auto rounded-lg border border-line bg-bg p-4 font-mono text-[13px] leading-relaxed">
                  <code>{block.code}</code>
                </pre>
              );
            })}
          </section>
        ))}

        <section className="mt-12">
          <h2 className="text-2xl font-bold tracking-tight">Questions</h2>
          <dl className="mt-2">
            {guide.faq.map(({ q, a }) => (
              <div key={q} className="mt-5">
                <dt className="font-semibold">{q}</dt>
                <dd className="mt-1.5 leading-relaxed text-muted">
                  <Text text={a} />
                </dd>
              </div>
            ))}
          </dl>
        </section>
      </article>

      <aside className="mt-14 flex flex-col items-start justify-between gap-5 rounded-xl border border-line bg-bg p-6 sm:flex-row sm:items-center">
        <p className="font-semibold">{NAME} finds all of this and clears it in one click. Free for Mac, Windows and Linux.</p>
        <a
          href="/"
          data-tick
          className="flex h-10 flex-none items-center rounded-lg bg-fg px-4 text-sm font-semibold text-page transition-opacity hover:opacity-90"
        >
          Get {NAME}
        </a>
      </aside>

      <section aria-labelledby="more" className="mt-14">
        <h2 id="more" className="text-[13px] font-semibold uppercase tracking-wider text-muted">
          More guides
        </h2>
        <ul className="mt-3 border-t border-line">
          {others.map((other) => (
            <li key={other.slug} className="border-b border-line">
              <a href={`/guides/${other.slug}`} data-tick className="block py-3.5 font-semibold transition-colors hover:text-muted">
                {other.title}
              </a>
            </li>
          ))}
        </ul>
      </section>
    </main>
  );
}
