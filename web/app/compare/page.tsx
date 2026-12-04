import type { Metadata } from "next";
import { Install } from "@/components/install";
import { JsonLd } from "@/components/json-ld";
import { AppleLogo, LinuxLogo, WindowsLogo } from "@/components/logos";
import { CHECKED, COMPARE_FAQ, OURS, RIVALS, ROWS, type Tool } from "@/lib/compare";
import { NAME, SHARE_IMAGES, SITE_URL } from "@/lib/site";

const title = `${NAME} vs DaisyDisk, CleanMyMac and other disk cleaners`;
const description =
  "How Beautiful Disk compares with DaisyDisk, CleanMyMac, OmniDiskSweeper, GrandPerspective, DevCleaner, npkill, Mole, ncdu and BleachBit: price, platforms, open source, and what each one clears.";

export const metadata: Metadata = {
  // Already starts with the name, so the layout's "| Beautiful Disk" is left off.
  title: { absolute: title },
  description,
  alternates: { canonical: "/compare" },
  openGraph: { ...SHARE_IMAGES.openGraph, url: "/compare", title, description },
  twitter: { ...SHARE_IMAGES.twitter, title, description },
};

const TOOLS = [OURS, ...RIVALS];

// Narrow table columns may break long words, but only where a reader
// expects it: between the words of a name like OmniDiskSweeper, and after
// the underscore in node_modules.
const breakable = (text: string) => text.replace(/([a-z])([A-Z])/g, "$1\u200B$2").replace(/_/g, "_\u200B");

function Cell({ value, tone }: { value: Tool["cells"][keyof Tool["cells"]]; tone: string }) {
  if (value === true) {
    return (
      <span className="inline-flex size-5 items-center justify-center rounded-full" style={{ background: `color-mix(in srgb, ${tone} 22%, transparent)`, color: tone }}>
        <svg viewBox="0 0 12 12" className="size-3" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-label="Yes">
          <path d="m2.5 6.2 2.3 2.3 4.7-5" />
        </svg>
      </span>
    );
  }
  if (value === false) {
    return (
      <span className="text-line" aria-label="No">
        <svg viewBox="0 0 12 12" className="size-3" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
          <path d="M3 6h6" />
        </svg>
      </span>
    );
  }
  return <span className="block text-[12px] leading-snug text-fg">{breakable(value)}</span>;
}

function Mark({ tool, size = "size-5" }: { tool: Tool; size?: string }) {
  if (tool.logo === "apple") return <AppleLogo className={size} />;
  if (tool.logo === "linux") return <LinuxLogo className={size} />;
  if (tool.logo) {
    // eslint-disable-next-line @next/next/no-img-element
    return <img src={`/brand/${tool.logo}.svg`} alt="" width={20} height={20} className={size} loading="lazy" />;
  }
  return null;
}

export default function Compare() {
  return (
    <>
      <JsonLd
        data={{
          "@context": "https://schema.org",
          "@graph": [
            {
              "@type": "WebPage",
              name: title,
              description,
              url: `${SITE_URL}/compare`,
              dateModified: CHECKED,
              isPartOf: { "@id": `${SITE_URL}/#site` },
              about: { "@id": `${SITE_URL}/#app` },
              mentions: RIVALS.map((rival) => ({ "@type": "SoftwareApplication", name: rival.name, url: rival.url })),
            },
            {
              "@type": "FAQPage",
              mainEntity: COMPARE_FAQ.map(({ q, a }) => ({
                "@type": "Question",
                name: q,
                acceptedAnswer: { "@type": "Answer", text: a },
              })),
            },
          ],
        }}
      />

      <main className="mx-auto w-full max-w-[1120px] px-4 sm:px-6">
        <section className="pb-10 pt-10 text-center sm:pt-14">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src="/icon.png" alt="Beautiful Disk app icon" width={112} height={112} className="mx-auto size-20 sm:size-24" />
          <h1 className="dot-text mx-auto mt-6 max-w-[11ch] text-balance text-[52px] font-bold leading-[1.02] tracking-tight sm:text-[84px]">
            How it compares.
          </h1>
          <p className="mx-auto mt-6 max-w-[600px] text-lg leading-relaxed text-muted">
            Most disk tools either show you what is big, or clear the caches macOS knows about. {NAME} does both, and
            also finds what developer tools leave behind. Free and open source, for{" "}
            <span className="whitespace-nowrap text-fg">
              <AppleLogo className="mb-1 mr-1 inline size-4" />
              macOS
            </span>
            ,{" "}
            <span className="whitespace-nowrap text-fg">
              <WindowsLogo className="mb-1 mr-1 inline size-3.5" />
              Windows
            </span>{" "}
            and{" "}
            <span className="whitespace-nowrap text-fg">
              <LinuxLogo className="mb-1 mr-1 inline size-4" />
              Linux
            </span>
            .
          </p>
        </section>

        <section aria-labelledby="table" className="py-10 sm:py-16">
          <h2 id="table" className="text-3xl font-bold tracking-tight sm:text-5xl">
            Side by side
          </h2>
          <div className="mt-8 overflow-x-auto rounded-xl border border-line bg-bg [scrollbar-width:thin]">
            <table className="w-full min-w-[1000px] table-fixed border-collapse text-left">
              <thead>
                <tr className="border-b border-line">
                  <th scope="col" className="sticky left-0 z-10 w-[118px] bg-bg p-3">
                    <span className="sr-only">Feature</span>
                  </th>
                  {TOOLS.map((tool) => (
                    <th
                      key={tool.name}
                      scope="col"
                      className="p-3 align-bottom text-[12px] font-semibold"
                      style={tool === OURS ? { background: `color-mix(in srgb, ${tool.tone} 9%, transparent)` } : undefined}
                    >
                      <div className="flex h-5 items-center">
                        {tool === OURS ? (
                          // eslint-disable-next-line @next/next/no-img-element
                          <img src="/icon.png" alt="" width={20} height={20} className="size-5" />
                        ) : (
                          <Mark tool={tool} />
                        )}
                      </div>
                      <div className="mt-2 leading-tight">{breakable(tool.name)}</div>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {ROWS.map((row) => (
                  <tr key={row.key} className="border-b border-line last:border-0">
                    <th scope="row" className="sticky left-0 z-10 bg-bg p-3 text-[12px] font-medium leading-snug text-muted">
                      {row.label}
                    </th>
                    {TOOLS.map((tool) => (
                      <td
                        key={tool.name}
                        className="p-3 align-middle"
                        style={tool === OURS ? { background: `color-mix(in srgb, ${tool.tone} 9%, transparent)` } : undefined}
                      >
                        <Cell value={tool.cells[row.key]} tone={tool === OURS ? tool.tone : "#8b8b90"} />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="mt-3 text-[13px] text-muted">
            Checked{" "}
            <time dateTime={CHECKED}>{new Date(CHECKED).toLocaleDateString("en-US", { dateStyle: "long", timeZone: "UTC" })}</time>{" "}
            against each tool&apos;s own site.
          </p>
        </section>

        <section aria-labelledby="each" className="py-10 sm:py-16">
          <h2 id="each" className="text-3xl font-bold tracking-tight sm:text-5xl">
            One by one
          </h2>
          <ul className="mt-8 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
            {RIVALS.map((rival) => (
              <li
                key={rival.name}
                id={rival.slug}
                className="tile flex min-h-[260px] scroll-mt-20 flex-col rounded-lg p-5"
                style={{ "--tone": rival.tone } as React.CSSProperties}
              >
                <div className="relative flex items-start justify-between gap-3">
                  <div>
                    <h3 className="text-[22px] font-bold leading-tight tracking-tight">{rival.name}</h3>
                    <p className="mt-1 text-[13px] text-muted">{rival.maker}</p>
                  </div>
                  <div className="flex h-7 flex-none items-center">
                    <Mark tool={rival} size="size-6" />
                  </div>
                </div>
                <div className="relative mt-4 flex flex-wrap gap-1.5">
                  {rival.chips.map((chip) => (
                    <span
                      key={chip}
                      className="rounded-full px-2.5 py-1 text-[12px] font-medium"
                      style={{ background: `color-mix(in srgb, ${rival.tone} 16%, transparent)`, color: `color-mix(in srgb, ${rival.tone} 55%, white)` }}
                    >
                      {chip}
                    </span>
                  ))}
                </div>
                <p className="relative mt-4 text-sm leading-relaxed text-muted">{rival.good}</p>
                <p className="relative mt-auto pt-5 text-sm leading-relaxed">
                  <span className="font-semibold">vs {NAME}: </span>
                  <span className="text-muted">{rival.differs}</span>
                </p>
              </li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="faq" className="mx-auto max-w-[760px] py-10 sm:py-16">
          <h2 id="faq" className="text-3xl font-bold tracking-tight sm:text-5xl">
            Questions
          </h2>
          <div className="mt-8 border-t border-line">
            {COMPARE_FAQ.map(({ q, a }) => (
              <details key={q} className="group border-b border-line">
                <summary
                  data-tick
                  className="flex cursor-pointer list-none items-center justify-between gap-4 py-4 text-[17px] font-semibold [&::-webkit-details-marker]:hidden"
                >
                  <h3>{q}</h3>
                  <svg viewBox="0 0 12 12" className="size-3 flex-none text-muted transition-transform group-open:rotate-45" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true">
                    <path d="M6 1v10M1 6h10" />
                  </svg>
                </summary>
                <p className="break-words pb-5 leading-relaxed text-muted">{a}</p>
              </details>
            ))}
          </div>
        </section>

        <section aria-labelledby="try" className="pb-20 pt-10 text-center sm:pb-28">
          <h2 id="try" className="dot-text mx-auto max-w-[12ch] text-balance text-[44px] font-bold leading-[1.02] tracking-tight sm:text-[64px]">
            Try it free.
          </h2>
          <div className="mt-9">
            <Install />
          </div>
        </section>
      </main>
    </>
  );
}
