import { Install } from "@/components/install";
import { AppleLogo, GitHubLogo, LinuxLogo } from "@/components/logos";
import { SoundToggle } from "@/components/sound-toggle";
import { Tour } from "@/components/tour";
import { FAQ } from "@/lib/faq";
import { DESCRIPTION, DMG, NAME, REPO, SITE_URL } from "@/lib/site";

// The app's tones, as on the icon's color strip.
const BLUE = "#4a8cff";
const GREEN = "#2fbf71";
const PINK = "#ff4f8b";
const PURPLE = "#9b6bff";
const TEAL = "#22c3b5";
const ORANGE = "#ff8a3d";

const CLEARS = [
  {
    title: "node_modules",
    note: "Every forgotten one, across all your projects.",
    logos: ["nodedotjs"],
    tone: GREEN,
    span: "sm:col-span-2",
  },
  {
    title: "Xcode build data",
    note: "Build data, archives and device support.",
    apple: true,
    tone: BLUE,
    span: "",
  },
  {
    title: "Rust build output",
    note: "The target folders that quietly reach 20 GB.",
    logos: ["rust"],
    tone: ORANGE,
    span: "",
  },
  {
    title: "Simulators and emulators",
    note: "iOS and Android. Running ones are kept.",
    logos: ["android"],
    apple: true,
    tone: TEAL,
    span: "",
  },
  {
    title: "Docker",
    note: "Logs, build cache, old builds and unused images. Volumes are never touched.",
    logos: ["docker"],
    tone: BLUE,
    span: "sm:col-span-2",
  },
  {
    title: "Agent worktrees",
    note: "From T3 Code, Codex, Cursor and Conductor. Only ones without changes.",
    logos: ["git"],
    tone: PINK,
    span: "",
  },
  {
    title: "Package caches",
    note: "Gradle, Maven, Yarn, pnpm, bun, npm, Go, Cargo, uv, pip, Deno, Composer, Dart, Homebrew, CocoaPods.",
    logos: ["pnpm", "npm", "yarn", "bun", "go", "python", "uv", "gradle", "homebrew", "cocoapods"],
    tone: PURPLE,
    span: "sm:col-span-2",
  },
  {
    title: "Downloaded models",
    note: "Hugging Face, Ollama, LM Studio and PyTorch.",
    logos: ["huggingface", "ollama"],
    tone: ORANGE,
    span: "",
  },
  {
    title: "Browsers",
    note: "Browser caches, and test browsers from Playwright, Cypress and Puppeteer.",
    logos: ["googlechrome"],
    tone: GREEN,
    span: "",
  },
  {
    title: "Apps, with their files",
    note: "Remove an app together with everything it keeps, and find what deleted apps left behind.",
    tone: TEAL,
    span: "sm:col-span-2",
  },
  {
    title: "Build caches",
    note: ".next, .turbo, Bazel, ccache, sccache, JetBrains, VS Code and Python .venv folders.",
    tone: PINK,
    span: "",
  },
  {
    title: "Old installers and the Trash",
    note: "The last few gigabytes nobody remembers.",
    tone: PURPLE,
    span: "",
  },
];

const jsonLd = {
  "@context": "https://schema.org",
  "@graph": [
    {
      "@type": "SoftwareApplication",
      "@id": `${SITE_URL}/#app`,
      name: NAME,
      description: DESCRIPTION,
      url: SITE_URL,
      image: `${SITE_URL}/opengraph-image.png`,
      screenshot: `${SITE_URL}/app-poster.jpg`,
      applicationCategory: "UtilitiesApplication",
      operatingSystem: "macOS, Linux",
      processorRequirements: "Apple silicon on macOS, x86_64 on Linux",
      downloadUrl: DMG,
      installUrl: SITE_URL,
      codeRepository: REPO,
      isAccessibleForFree: true,
      offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
      author: { "@type": "Person", name: "vkpdeveloper", url: "https://github.com/vkpdeveloper" },
      sameAs: [REPO],
      featureList: CLEARS.map((item) => item.title),
    },
    {
      "@type": "WebSite",
      "@id": `${SITE_URL}/#site`,
      name: NAME,
      url: SITE_URL,
    },
    {
      "@type": "FAQPage",
      mainEntity: FAQ.map(({ q, a }) => ({
        "@type": "Question",
        name: q,
        acceptedAnswer: { "@type": "Answer", text: a },
      })),
    },
  ],
};

export default function Home() {
  return (
    <>
      <script
        type="application/ld+json"
        // Escaped so no text in it can close the script tag.
        dangerouslySetInnerHTML={{ __html: JSON.stringify(jsonLd).replace(/</g, "\\u003c") }}
      />

      <header className="mx-auto flex h-14 w-full max-w-[1120px] items-center justify-between px-4 sm:px-6">
        <a href="/" className="flex items-center gap-2.5 text-[15px] font-semibold">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src="/icon.png" alt="" width={28} height={28} className="size-7" />
          {NAME}
        </a>
        <nav className="flex items-center gap-1">
          <SoundToggle />
          <a
            href={REPO}
            target="_blank"
            rel="noreferrer"
            data-tick
            className="flex h-8 items-center gap-2 rounded-md px-2.5 text-[13px] text-muted transition-colors hover:bg-white/5 hover:text-fg"
          >
            <GitHubLogo className="size-3.5" />
            GitHub
          </a>
        </nav>
      </header>

      <main className="mx-auto w-full max-w-[1120px] px-4 sm:px-6">
        <section className="pb-10 pt-10 text-center sm:pt-14">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img
            src="/icon.png"
            alt="Beautiful Disk app icon"
            width={112}
            height={112}
            className="mx-auto size-20 sm:size-24"
          />
          <h1 className="dot-text mx-auto mt-6 max-w-[12ch] text-balance text-[52px] font-bold leading-[1.02] tracking-tight sm:text-[84px]">
            See what fills your disk.
          </h1>
          <p className="mx-auto mt-6 max-w-[520px] text-lg leading-relaxed text-muted">
            Then clear what your tools left behind. Free and open source, for{" "}
            <span className="whitespace-nowrap text-fg">
              <AppleLogo className="mb-1 mr-1 inline size-4" />
              macOS
            </span>{" "}
            and{" "}
            <span className="whitespace-nowrap text-fg">
              <LinuxLogo className="mb-1 mr-1 inline size-4" />
              Linux
            </span>
            .
          </p>
          <div className="mt-9">
            <Install />
          </div>
        </section>

        <section aria-labelledby="how" className="pb-12 pt-6 sm:pb-20 sm:pt-10">
          <h2 id="how" className="sr-only">
            How Beautiful Disk works
          </h2>
          <Tour />
        </section>

        <section aria-labelledby="clears" className="py-12 sm:py-20">
          <h2 id="clears" className="text-3xl font-bold tracking-tight sm:text-5xl">
            What it clears
          </h2>
          <p className="mt-3 max-w-[520px] text-lg text-muted">
            Only things that can be downloaded or built again.
          </p>
          <ul className="mt-8 grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
            {CLEARS.map((item) => (
              <li
                key={item.title}
                data-tick
                className={`tile flex min-h-[124px] sm:min-h-[168px] flex-col rounded-lg p-4 ${item.span}`}
                style={{ "--tone": item.tone } as React.CSSProperties}
              >
                <div className="relative flex h-6 flex-wrap items-center gap-2.5">
                  {item.apple && <AppleLogo className="size-5" />}
                  {item.logos?.map((logo) => (
                    // eslint-disable-next-line @next/next/no-img-element
                    <img key={logo} src={`/brand/${logo}.svg`} alt="" width={20} height={20} className="size-5" loading="lazy" />
                  ))}
                </div>
                <h3 className="relative mt-auto pt-6 text-[17px] font-semibold">{item.title}</h3>
                <p className="relative mt-1 text-sm leading-snug text-muted">{item.note}</p>
              </li>
            ))}
          </ul>
        </section>

        <section aria-labelledby="open" className="py-12 sm:py-20">
          <div className="flex flex-col items-start justify-between gap-6 rounded-xl border border-line bg-bg p-6 sm:flex-row sm:items-center sm:p-8">
            <div>
              <h2 id="open" className="text-2xl font-bold tracking-tight sm:text-3xl">
                Free and open source
              </h2>
              <p className="mt-2 max-w-[520px] text-muted">
                No account, no trial, nothing to pay. Read the code, build it yourself, or send a fix.
              </p>
            </div>
            <a
              href={REPO}
              target="_blank"
              rel="noreferrer"
              data-tick
              className="flex h-10 flex-none items-center gap-2 rounded-lg border border-white/15 bg-white/5 px-4 text-sm font-semibold transition-colors hover:bg-white/10"
            >
              <GitHubLogo className="size-4" />
              vkpdeveloper/beautifuldisk
            </a>
          </div>
        </section>

        <section aria-labelledby="faq" className="mx-auto max-w-[760px] py-12 sm:py-20">
          <h2 id="faq" className="text-3xl font-bold tracking-tight sm:text-5xl">
            Questions
          </h2>
          <div className="mt-8 border-t border-line">
            {FAQ.map(({ q, a }) => (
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
      </main>

      <footer className="mx-auto flex w-full max-w-[1120px] flex-col items-center justify-between gap-3 border-t border-line px-4 py-8 text-[13px] text-muted sm:flex-row sm:px-6">
        <p>{NAME}. Free and open source.</p>
        <a href="https://maczone.app/apps/beautiful-disk?ref=badge" target="_blank">
          <img src="https://maczone.app/badge.svg?theme=light" alt="Featured on MacZone" width={200} height={54} />
        </a>
        <a href={REPO} target="_blank" rel="noreferrer" className="flex items-center gap-2 hover:text-fg">
          <GitHubLogo className="size-3.5" />
          Source on GitHub
        </a>
      </footer>
    </>
  );
}
