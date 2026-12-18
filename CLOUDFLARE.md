# Cloudflare setup for Termect

This guide configures `https://termect.arifcse21.com` using a Cloudflare Worker
for the `arifcse21.com` zone. The Worker serves the installer and redirects
release downloads to GitHub Releases.

## What the Worker serves

- `GET /` — plain-text install instructions and the local uninstaller path.
- `GET /install` and `GET /install.sh` — serves `install.sh` from the `main`
  branch of `Arifcse21/termect` (cached for 5 minutes).
- `GET /releases/latest/<asset>` — 302 redirect to the latest GitHub Release
  asset.
- `GET /releases/v<version>/<asset>` — 302 redirect to that tag's GitHub
  Release asset.
- Everything else — `404 Not Found`.

**No uninstaller page.** Do not add `/termect-uninstall.sh` or `/uninstall`
routes. `termect-uninstall.sh` is attached to each GitHub Release as an asset;
the installer downloads it, verifies `SHA256SUMS` when available, and copies it
locally next to the `termect` binary. Users then run the local copy:

```sh
~/.local/bin/termect-uninstall.sh
```

To also remove user configuration, sessions, vault, logs and caches:

```sh
TERMECT_PURGE=1 ~/.local/bin/termect-uninstall.sh
```

The `/releases/latest/termect-uninstall.sh` and
`/releases/v<version>/termect-uninstall.sh` paths only redirect to the GitHub
Release asset for the installer to download; they are not standalone script
pages.

## Prerequisites

1. `arifcse21.com` is active in Cloudflare with Cloudflare nameservers.
2. There is no conflicting DNS record for `termect.arifcse21.com`.
3. A GitHub Release (for example `v0.1.0`) has been published by
   `.github/workflows/release.yml` with these assets:
   - `termect-x86_64-unknown-linux-gnu.tar.gz`
   - `termect-aarch64-unknown-linux-gnu.tar.gz`
   - `termect-x86_64-unknown-linux-musl.tar.gz`
   - `termect-aarch64-unknown-linux-musl.tar.gz`
   - `termect-x86_64-apple-darwin.tar.gz`
   - `termect-aarch64-apple-darwin.tar.gz`
   - `install.sh`
   - `termect-uninstall.sh`
   - `SHA256SUMS`

The repository uses Git's SHA-256 object format. The release workflow therefore
uses `actions/checkout@v7` with `GIT_DEFAULT_HASH: sha256`. If an existing tag
(such as `v0.1.0`) points to an older commit without that workflow fix, the
release checkout fails with `couldn't find remote ref`. After pushing the fixed
commit, move or recreate the tag so the workflow runs from the fixed commit:

```sh
git push origin main
git tag -f v0.1.0
git push --force origin refs/tags/v0.1.0
```

Check the release assets before deploying the Worker:

```sh
gh release view v0.1.0 --json assets --jq '.assets[].name'
```

## Deploy the Worker

`install.js` at the repository root is the Worker source. The code is also
included below for dashboard copy/paste.

### Option A: Cloudflare dashboard (recommended)

1. In the Cloudflare dashboard, open **Workers & Pages**.
2. Choose **Create** → **Create Worker**, name it `termect-installer`, and
   deploy the placeholder.
3. Open **Edit code**, replace the Worker code with the contents of
   `install.js`, and deploy.
4. Open the Worker's **Settings** → **Domains & Routes** → **Add** →
   **Custom domain**.
5. Enter `termect.arifcse21.com` and confirm. Cloudflare creates the proxied
   DNS record and issues the TLS certificate automatically.

### Option B: Wrangler CLI

From the repository root:

```sh
npx wrangler deploy install.js \
  --name termect-installer \
  --compatibility-date 2025-01-01
```

Then add `termect.arifcse21.com` as a Custom Domain in the dashboard, or use an
optional `wrangler.toml`:

```toml
name = "termect-installer"
main = "install.js"
compatibility_date = "2025-01-01"

routes = [
  { pattern = "termect.arifcse21.com", custom_domain = true }
]
```

Deploy with:

```sh
npx wrangler deploy
```

### Option C: manual DNS record and Worker route

Use this only if Custom Domains are not available for the zone:

1. Under **DNS** → **Records**, add:
   - Type: `AAAA`
   - Name: `termect`
   - IPv6 address: `100::`
   - Proxy status: **Proxied** (orange cloud)
   - TTL: Auto
2. Under the Worker's **Settings** → **Domains & Routes** → **Add route**, add
   `termect.arifcse21.com/*` for the `termect-installer` Worker.

The `100::` record is a proxied placeholder used to route traffic to the Worker.
Custom Domains (Option A/B) are preferred.

## Worker code (`install.js`)

```js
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
```

## Verify the deployment

Wait for the custom domain certificate/status to become active (usually under a
minute), then run:

```sh
# Installer instructions
curl -fsSL https://termect.arifcse21.com/

# Installer script (canonical route and alias)
curl -fsSL https://termect.arifcse21.com/install | head -n 5
curl -fsSL https://termect.arifcse21.com/install.sh | head -n 5

# Release asset redirects (expect HTTP 302)
curl -sI https://termect.arifcse21.com/releases/latest/SHA256SUMS | head -n 1
curl -sI https://termect.arifcse21.com/releases/latest/termect-x86_64-unknown-linux-gnu.tar.gz | head -n 1

# Internal asset redirect used by the installer (expect HTTP 302)
curl -sI https://termect.arifcse21.com/releases/latest/termect-uninstall.sh | head -n 1

# No standalone uninstaller page (both expect 404)
curl -s -o /dev/null -w '%{http_code}\n' https://termect.arifcse21.com/termect-uninstall.sh
curl -s -o /dev/null -w '%{http_code}\n' https://termect.arifcse21.com/uninstall
```

End-to-end install and local uninstall on Linux/macOS/WSL:

```sh
curl -fsSL https://termect.arifcse21.com/install | sh
ls -l ~/.local/bin/termect ~/.local/bin/termect-uninstall.sh
~/.local/bin/termect --version
~/.local/bin/termect-uninstall.sh
```

Custom directory test:

```sh
curl -fsSL https://termect.arifcse21.com/install | \
  TERMECT_INSTALL_DIR="$HOME/.local/termect-test" sh
"$HOME/.local/termect-test/termect-uninstall.sh"
```

On Windows, run the install and uninstall commands inside WSL. Native Windows
is not supported because Termect requires Unix PTYs.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| `/install` returns 404 | Confirm the Worker is deployed and `termect.arifcse21.com` is attached as a Custom Domain or Worker route with proxied DNS. |
| `/install` returns 502 | The Worker could not fetch `install.sh` from raw GitHub. Check the `REPO` and `BRANCH` constants in `install.js`. |
| `/releases/...` returns 404 | The GitHub Release or asset is missing. Check `gh release view <tag> --json assets`. |
| Release workflow fails on checkout with `couldn't find remote ref` | The tag points to a commit whose workflow lacks `actions/checkout@v7` and `GIT_DEFAULT_HASH: sha256`. Commit the fix, move the tag, and push it again. |
| Install fails with `could not download termect-uninstall.sh` | The release lacks the `termect-uninstall.sh` asset and raw GitHub fallback failed. Re-run/repair the release so the asset is attached. |
| `/termect-uninstall.sh` or `/uninstall` returns 404 | Expected. The uninstaller is copied locally during installation; do not add a public uninstall route. |
