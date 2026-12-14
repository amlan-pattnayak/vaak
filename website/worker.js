const REPO = "amlan-pattnayak/vaak";
const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
const RELEASES_API = `https://api.github.com/repos/${REPO}/releases?per_page=10`;
const RELEASES_ATOM = `https://github.com/${REPO}/releases.atom`;
const EDGE_CACHE_TTL_SECS = 300;

const TARGETS = {
  "/download/windows": {
    asset: "vaak-setup-x64.exe",
    fallback: `https://github.com/${REPO}/releases/download/v0.2.0-alpha.1/vaak-setup-x64.exe`,
  },
  "/download/vaak-setup-x64.exe": {
    asset: "vaak-setup-x64.exe",
    fallback: `https://github.com/${REPO}/releases/download/v0.2.0-alpha.1/vaak-setup-x64.exe`,
  },
  "/download/linux": {
    asset: "vaak-linux-x64.tar.gz",
    fallback: `https://github.com/${REPO}/releases/download/v0.2.0-alpha.1/vaak-linux-x64.tar.gz`,
  },
  "/download/vaak-linux-x64.tar.gz": {
    asset: "vaak-linux-x64.tar.gz",
    fallback: `https://github.com/${REPO}/releases/download/v0.2.0-alpha.1/vaak-linux-x64.tar.gz`,
  },
};

async function resolveFromApi(assetName) {
  try {
    const res = await fetch(RELEASES_API, {
      headers: {
        Accept: "application/vnd.github+json",
        "User-Agent": "vaak-site-downloader",
      },
    });
    if (!res.ok) return null;
    const releases = await res.json();
    if (!Array.isArray(releases)) return null;
    for (const rel of releases) {
      if (rel.draft) continue;
      const asset = (rel.assets || []).find((a) => a.name === assetName);
      if (asset && asset.browser_download_url) {
        return asset.browser_download_url;
      }
    }
  } catch (_) {}
  return null;
}

// GitHub's Atom feed is not subject to api.github.com's 60 req/hr shared-IP limit.
async function resolveFromAtom(assetName) {
  try {
    const res = await fetch(RELEASES_ATOM, {
      headers: { "User-Agent": "vaak-site-downloader" },
    });
    if (!res.ok) return null;
    const xml = await res.text();
    const tags = [...xml.matchAll(/\/releases\/tag\/([^"'<>\s]+)/g)].map((m) => m[1]);
    for (const tag of tags.slice(0, 5)) {
      const candidate = `https://github.com/${REPO}/releases/download/${tag}/${assetName}`;
      const head = await fetch(candidate, {
        method: "HEAD",
        redirect: "manual",
        headers: { "User-Agent": "vaak-site-downloader" },
      });
      if (head.status === 200 || head.status === 302) {
        return candidate;
      }
    }
  } catch (_) {}
  return null;
}

export default {
  async fetch(request, _env, ctx) {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method Not Allowed", { status: 405 });
    }
    const url = new URL(request.url);
    const normalized = url.pathname.replace(/\/+$/, "");
    const target = TARGETS[normalized];
    if (!target) {
      return new Response("Not Found", { status: 404 });
    }

    const cacheKey = new Request(`https://vaak.amlan.io/_dl-cache/${target.asset}`, { method: "GET" });
    const cache = caches.default;
    const cached = await cache.match(cacheKey);
    if (cached) {
      const location = cached.headers.get("Location");
      if (location) {
        return new Response(null, {
          status: 302,
          headers: {
            Location: location,
            "Cache-Control": "no-store",
          },
        });
      }
    }

    const assetUrl =
      (await resolveFromApi(target.asset)) ||
      (await resolveFromAtom(target.asset));

    if (assetUrl) {
      const cacheEntry = new Response(null, {
        status: 302,
        headers: {
          Location: assetUrl,
          "Cache-Control": `public, max-age=${EDGE_CACHE_TTL_SECS}`,
        },
      });
      ctx.waitUntil(cache.put(cacheKey, cacheEntry));
      return new Response(null, {
        status: 302,
        headers: {
          Location: assetUrl,
          "Cache-Control": "no-store",
        },
      });
    }

    return new Response(null, {
      status: 302,
      headers: {
        Location: target.fallback,
        "Cache-Control": "no-store",
      },
    });
  },
};
