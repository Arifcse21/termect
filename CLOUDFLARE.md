# Cloudflare setup for Termect

This guide configures `https://termect.arifcse21.com` using a Cloudflare Worker
for the `arifcse21.com` zone. The Worker serves the static landing page and
installer, and redirects release downloads to GitHub Releases.

## What the Worker serves

- `GET /` — a self-contained static HTML landing page with an overview,
  feature highlights, copyable install commands, platform requirements and
  local uninstaller instructions. CSS and JavaScript are inlined; no external
  fonts, images or scripts are loaded.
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

[`install.js`](./install.js) at the repository root is the complete Worker
source. It embeds the landing page and serves all routes without any bindings
or static asset configuration. For the dashboard option below, open
[`install.js`](./install.js) and copy its full contents into the Worker editor.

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

[`install.js`](./install.js) at the repository root is the single source of
truth for the Worker. It contains the inline landing page HTML/CSS/JS, serves
`/install` and `/install.sh` from the `main` branch, and redirects
`/releases/latest/<asset>` and `/releases/v<version>/<asset>` requests to
GitHub Releases.

The Worker needs no KV, R2, D1 or static-assets binding. For the Cloudflare
dashboard option, copy the entire contents of
[`install.js`](./install.js) into the Worker editor and deploy. The landing
page is returned with a restrictive Content-Security-Policy (inline styles and
script only, no external resources) and standard security headers.

## Verify the deployment

Wait for the custom domain certificate/status to become active (usually under a
minute), then run:

```sh
# Landing page (expect HTML containing the hero title and install command)
curl -fsSL https://termect.arifcse21.com/ | grep -m1 'Every connection'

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
