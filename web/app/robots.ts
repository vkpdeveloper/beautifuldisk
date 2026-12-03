import type { MetadataRoute } from "next";
import { SITE_URL } from "@/lib/site";

// Everyone is welcome, and the crawlers behind search engines and AI
// assistants are named so there is no doubt they are too.
export default function robots(): MetadataRoute.Robots {
  return {
    rules: [
      { userAgent: "*", allow: "/" },
      {
        userAgent: [
          "Googlebot",
          "Bingbot",
          "Applebot",
          "DuckDuckBot",
          "GPTBot",
          "OAI-SearchBot",
          "ChatGPT-User",
          "ClaudeBot",
          "Claude-SearchBot",
          "Claude-User",
          "Google-Extended",
          "PerplexityBot",
          "Perplexity-User",
          "Applebot-Extended",
          "Meta-ExternalAgent",
          "Amazonbot",
          "DuckAssistBot",
          "MistralAI-User",
          "CCBot",
        ],
        allow: "/",
      },
    ],
    sitemap: `${SITE_URL}/sitemap.xml`,
  };
}
