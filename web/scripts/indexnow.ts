// Tells Bing, Yandex and other IndexNow engines that the site's pages
// changed. Run after a deploy: bun scripts/indexnow.ts
// The key is public on purpose: engines check it at /8d6a459697877f85958eed96fb976ebb.txt.
const SITE = "https://www.beautifuldisk.com";
const KEY = "8d6a459697877f85958eed96fb976ebb";

const sitemap = await (await fetch(`${SITE}/sitemap.xml`)).text();
const urls = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]);

const response = await fetch("https://api.indexnow.org/indexnow", {
  method: "POST",
  headers: { "content-type": "application/json; charset=utf-8" },
  body: JSON.stringify({ host: new URL(SITE).host, key: KEY, keyLocation: `${SITE}/${KEY}.txt`, urlList: urls }),
});
console.log(response.status, response.statusText, `(${urls.length} URLs)`);

// A module, so top-level await works.
export {};
