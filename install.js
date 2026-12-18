const REPO = "Arifcse21/termect";
const BRANCH = "main";
const RAW_BASE = `https://raw.githubusercontent.com/${REPO}/${BRANCH}`;

export default {
  async fetch(request) {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method Not Allowed\n", {
        status: 405,
        headers: { Allow: "GET, HEAD" },
      });
    }

    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";

    if (path === "/") {
      return new Response(
        "Termect installer:\n" +
          "  curl -fsSL https://termect.arifcse21.com/install | sh\n" +
          "\n" +
          "After installing, uninstall with the local copy:\n" +
          "  ~/.local/bin/termect-uninstall.sh\n",
        {
          headers: { "Content-Type": "text/plain; charset=utf-8" },
        }
      );
    }

    if (path === "/install" || path === "/install.sh") {
      return serveScript(`${RAW_BASE}/install.sh`, request.method);
    }

    const match = path.match(
      /^\/releases\/(latest|v[A-Za-z0-9._-]+)\/([A-Za-z0-9._-]+)$/
    );

    if (match) {
      const [, channel, asset] = match;

      const target =
        channel === "latest"
          ? `https://github.com/${REPO}/releases/latest/download/${encodeURIComponent(asset)}`
          : `https://github.com/${REPO}/releases/download/${encodeURIComponent(
              channel
            )}/${encodeURIComponent(asset)}`;

      return Response.redirect(target, 302);
    }

    return new Response("Not Found\n", { status: 404 });
  },
};

async function serveScript(url, method) {
  const upstream = await fetch(url, {
    cf: {
      cacheEverything: true,
      cacheTtl: 300,
    },
  });

  if (!upstream.ok) {
    return new Response(
      `Failed to load script from GitHub (${upstream.status})\n`,
      {
        status: 502,
        headers: { "Content-Type": "text/plain; charset=utf-8" },
      }
    );
  }

  const headers = new Headers();
  headers.set("Content-Type", "text/x-shellscript; charset=utf-8");
  headers.set("Cache-Control", "public, max-age=300");
  headers.set("X-Content-Type-Options", "nosniff");

  return new Response(method === "HEAD" ? null : upstream.body, {
    status: 200,
    headers,
  });
}