const REPO = "amlan-pattnayak/vaak";
const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
const RELEASES_API = `https://api.github.com/repos/${REPO}/releases?per_page=10`;
const CACHE_TTL_SECS = 300;

const TARGETS = {
  "/download/windows": "vaak-setup-x64.exe",
  "/download/linux": "vaak-linux-x64.tar.gz",
};

async function resolveAssetUrl(assetName) {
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
  } catch (_) {
    // Fall back to the releases page if GitHub is unreachable.
  }
  return null;
}

export default {
  async fetch(request, _env, ctx) {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method Not Allowed", { status: 405 });
    }
    const url = new URL(request.url);
    const normalized = url.pathname.replace(/\/+$/, "");
    const assetName = TARGETS[normalized];
    if (!assetName) {
      return new Response("Not Found", { status: 404 });
    }

    const cacheKey = new Request(`https://vaak.amlan.io${normalized}`, { method: "GET" });
    const cache = caches.default;
    const cached = await cache.match(cacheKey);
    if (cached) {
      return request.method === "HEAD"
        ? new Response(null, { status: cached.status, headers: cached.headers })
        : cached;
    }

    const assetUrl = await resolveAssetUrl(assetName);
    if (assetUrl) {
      const response = new Response(null, {
        status: 302,
        headers: {
          Location: assetUrl,
          "Cache-Control": `public, max-age=${CACHE_TTL_SECS}`,
        },
      });
      ctx.waitUntil(cache.put(cacheKey, response.clone()));
      return response;
    }

    return new Response(null, {
      status: 302,
      headers: {
        Location: RELEASES_PAGE,
        "Cache-Control": "no-store",
      },
    });
  },
};
