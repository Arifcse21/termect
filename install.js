const REPO = "Arifcse21/termect";
const BRANCH = "main";
const RAW_BASE = `https://raw.githubusercontent.com/${REPO}/${BRANCH}`;

const LANDING_HTML = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Termect — Every connection. One terminal.</title>
<meta name="description" content="Termect is a Rust TUI workspace that brings tabs, SSH, SFTP, S3, tunnels, an encrypted vault, and network tools into one terminal window.">
<meta name="theme-color" content="#070b0f">
<meta name="color-scheme" content="dark">
<meta property="og:title" content="Termect — Every connection. One terminal.">
<meta property="og:description" content="A keyboard-and-mouse TUI workspace for SSH, SFTP, S3, tunnels, secrets, and everyday network tools. Prebuilt binaries, no Rust required.">
<meta property="og:type" content="website">
<meta property="og:url" content="https://termect.arifcse21.com/">
<meta name="twitter:card" content="summary">
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Crect width='64' height='64' rx='14' fill='%2308121a'/%3E%3Crect x='25.9' y='18.5' width='12.2' height='32' rx='4.5' fill='none' stroke='%2367b7ff' stroke-width='4.3'/%3E%3Crect x='12.1' y='13.5' width='39.8' height='10.3' rx='4' fill='none' stroke='%236ef2b6' stroke-width='4.3'/%3E%3C/svg%3E">
<style>
:root {
  --bg: #070b0f;
  --bg-soft: #0a1118;
  --panel: #0d1620;
  --panel-soft: #101c28;
  --border: rgba(154, 184, 210, 0.14);
  --border-strong: rgba(154, 184, 210, 0.25);
  --text: #edf5fa;
  --muted: #93a7b9;
  --faint: #677c90;
  --accent: #6ef2b6;
  --accent-soft: rgba(110, 242, 182, 0.1);
  --accent-2: #7cc4ff;
  --warm: #ffcf80;
  --mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace;
  --sans: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
  --radius: 14px;
}
*, *::before, *::after { box-sizing: border-box; }
html { scroll-behavior: smooth; }
body {
  margin: 0;
  min-width: 320px;
  background:
    radial-gradient(1100px 620px at 82% -12%, rgba(110, 242, 182, 0.10), transparent 62%),
    radial-gradient(900px 520px at 2% 18%, rgba(124, 196, 255, 0.085), transparent 60%),
    var(--bg);
  color: var(--text);
  font-family: var(--sans);
  line-height: 1.55;
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
}
a { color: inherit; }
button { font: inherit; }
a:focus-visible, button:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
::selection { background: rgba(110, 242, 182, 0.26); color: #fff; }
[id] { scroll-margin-top: 88px; }
.wrap { width: calc(100% - 48px); max-width: 1160px; margin: 0 auto; }
.skip-link {
  position: absolute;
  left: 16px;
  top: -100px;
  z-index: 100;
  padding: 10px 14px;
  border-radius: 8px;
  background: var(--accent);
  color: #06130d;
  font-weight: 700;
  text-decoration: none;
}
.skip-link:focus { top: 12px; }
code {
  font-family: var(--mono);
  font-size: 0.88em;
  color: #c9e7ff;
  background: rgba(124, 196, 255, 0.07);
  border: 1px solid rgba(124, 196, 255, 0.12);
  border-radius: 5px;
  padding: 1px 5px;
}
pre { margin: 0; }
pre code { padding: 0; border: 0; background: none; color: inherit; font-size: inherit; }

/* Header */
.site-header {
  position: sticky;
  top: 0;
  z-index: 50;
  background: rgba(7, 11, 15, 0.78);
  border-bottom: 1px solid var(--border);
  -webkit-backdrop-filter: blur(14px);
  backdrop-filter: blur(14px);
}
.nav { min-height: 68px; display: flex; align-items: center; gap: 22px; }
.brand { display: inline-flex; align-items: center; gap: 10px; text-decoration: none; color: var(--text); flex: none; }
.brand-mark {
  width: 32px;
  height: 32px;
  flex: none;
  border-radius: 9px;
  background: linear-gradient(145deg, #10212e, #071018 58%, #050b10);
  border: 1px solid rgba(154, 184, 210, 0.2);
  box-shadow: 0 8px 24px -12px rgba(110, 242, 182, 0.6);
}
.brand-mark svg { width: 100%; height: 100%; display: block; }
.brand-name { font-family: var(--mono); font-size: 1.05rem; font-weight: 700; letter-spacing: -0.02em; }
.brand-badge {
  padding-left: 10px;
  border-left: 1px solid var(--border);
  color: var(--faint);
  font-family: var(--mono);
  font-size: 0.68rem;
  white-space: nowrap;
}
.nav-links { display: flex; align-items: center; gap: 24px; margin-left: auto; }
.nav-links a {
  color: var(--muted);
  font-size: 0.9rem;
  font-weight: 500;
  text-decoration: none;
  transition: color 0.15s ease;
}
.nav-links a:hover { color: var(--text); }
.nav-github { display: inline-flex; align-items: center; gap: 5px; }
.nav-cta {
  display: inline-flex;
  align-items: center;
  min-height: 38px;
  padding: 8px 14px;
  border: 1px solid rgba(110, 242, 182, 0.28);
  border-radius: 8px;
  background: rgba(110, 242, 182, 0.07);
  color: var(--accent);
  font-size: 0.86rem;
  font-weight: 650;
  text-decoration: none;
  white-space: nowrap;
  transition: background 0.15s ease, border-color 0.15s ease;
}
.nav-cta:hover { background: rgba(110, 242, 182, 0.13); border-color: rgba(110, 242, 182, 0.45); }

/* Buttons and copy controls */
.btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 44px;
  padding: 10px 17px;
  border-radius: 10px;
  font-size: 0.93rem;
  font-weight: 680;
  text-decoration: none;
  transition: transform 0.15s ease, background 0.15s ease, border-color 0.15s ease;
}
.btn svg { width: 16px; height: 16px; }
.btn-primary {
  background: var(--accent);
  color: #06130d;
  box-shadow: 0 12px 32px -16px rgba(110, 242, 182, 0.75);
}
.btn-primary:hover { background: #88f7c7; transform: translateY(-1px); }
.btn-ghost { border: 1px solid var(--border-strong); background: rgba(255, 255, 255, 0.025); color: var(--text); }
.btn-ghost:hover { border-color: rgba(154, 184, 210, 0.42); background: rgba(255, 255, 255, 0.055); }
.copy-btn {
  appearance: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 64px;
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: rgba(255, 255, 255, 0.035);
  color: var(--muted);
  font-family: var(--mono);
  font-size: 0.7rem;
  font-weight: 600;
  line-height: 1.3;
  cursor: pointer;
  transition: color 0.15s ease, border-color 0.15s ease, background 0.15s ease;
}
.copy-btn:hover { color: var(--text); border-color: var(--border-strong); background: rgba(255, 255, 255, 0.07); }
.copy-btn.copied { color: var(--accent); border-color: rgba(110, 242, 182, 0.4); background: rgba(110, 242, 182, 0.08); }
.prompt { color: var(--accent); user-select: none; }

/* Hero */
.hero { position: relative; isolation: isolate; overflow: hidden; padding: clamp(52px, 7vw, 92px) 0 clamp(54px, 7vw, 88px); }
.hero::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  background-image:
    linear-gradient(rgba(146, 178, 207, 0.045) 1px, transparent 1px),
    linear-gradient(90deg, rgba(146, 178, 207, 0.045) 1px, transparent 1px);
  background-size: 54px 54px;
  -webkit-mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.9), transparent 88%);
  mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.9), transparent 88%);
}
.hero-grid { display: grid; grid-template-columns: minmax(0, 1.04fr) minmax(0, 0.96fr); gap: clamp(32px, 5vw, 64px); align-items: center; }
.eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin: 0;
  padding: 6px 11px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.025);
  color: #b6c9d9;
  font-family: var(--mono);
  font-size: 0.7rem;
  font-weight: 600;
  letter-spacing: 0.015em;
}
.eyebrow-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 3px rgba(110, 242, 182, 0.14);
}
h1 {
  margin: 20px 0 18px;
  font-size: clamp(2.55rem, 5vw, 4.05rem);
  font-weight: 760;
  line-height: 0.99;
  letter-spacing: -0.045em;
}
.grad {
  background: linear-gradient(102deg, #6ef2b6 8%, #7cc4ff 92%);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.lede { max-width: 560px; margin: 0; color: var(--muted); font-size: clamp(1.01rem, 1.35vw, 1.15rem); line-height: 1.66; }
.hero-actions { display: flex; flex-wrap: wrap; gap: 11px; margin-top: 26px; }
.hero-points { display: flex; flex-wrap: wrap; gap: 8px 18px; margin: 20px 0 0; padding: 0; list-style: none; color: var(--faint); font-size: 0.85rem; }
.hero-points li::before { content: "✓"; margin-right: 7px; color: var(--accent); font-weight: 700; }
.quick-install {
  max-width: 610px;
  margin-top: 24px;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: linear-gradient(180deg, rgba(16, 28, 40, 0.9), rgba(10, 17, 24, 0.94));
  box-shadow: 0 22px 46px -32px rgba(0, 0, 0, 0.95);
}
.quick-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 7px 9px 7px 14px;
  border-bottom: 1px solid var(--border);
  color: var(--faint);
  font-family: var(--mono);
  font-size: 0.69rem;
}
.quick-install pre { padding: 12px 14px; overflow-x: auto; font-family: var(--mono); font-size: 0.82rem; line-height: 1.6; }
.hero-visual { position: relative; min-width: 0; }

/* Terminal preview */
.terminal-scene { position: relative; width: 100%; max-width: 620px; margin-left: auto; }
.terminal-glow {
  position: absolute;
  inset: 10% -4% -8% 6%;
  z-index: 0;
  border-radius: 50%;
  background: radial-gradient(closest-side, rgba(110, 242, 182, 0.2), transparent 72%);
  filter: blur(28px);
  pointer-events: none;
}
.terminal {
  position: relative;
  z-index: 1;
  overflow: hidden;
  border: 1px solid rgba(160, 189, 214, 0.24);
  border-radius: 16px;
  background: #091017;
  box-shadow: 0 38px 80px -36px rgba(0, 0, 0, 0.95), inset 0 0 0 1px rgba(255, 255, 255, 0.025);
  color: #c8d7e4;
  font-family: var(--mono);
  font-size: 11px;
  line-height: 1.55;
}
.term-bar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 12px;
  border-bottom: 1px solid rgba(160, 189, 214, 0.14);
  background: linear-gradient(180deg, #111b25, #0d151d);
}
.term-dots { display: flex; gap: 6px; flex: none; }
.term-dots i { display: block; width: 9px; height: 9px; border-radius: 50%; background: #334355; }
.term-dots i:nth-child(1) { background: #e97979; }
.term-dots i:nth-child(2) { background: #e7be6d; }
.term-dots i:nth-child(3) { background: #65cc8d; }
.term-title { flex: 1; overflow: hidden; color: #7f93a6; font-size: 10px; text-align: center; text-overflow: ellipsis; white-space: nowrap; }
.term-keys { flex: none; color: #5e7286; font-size: 9px; white-space: nowrap; }
.term-body { display: grid; grid-template-columns: 164px minmax(0, 1fr); min-height: 362px; }
.term-side {
  display: flex;
  flex-direction: column;
  min-width: 0;
  padding: 10px 8px;
  border-right: 1px solid rgba(160, 189, 214, 0.12);
  background: rgba(8, 14, 20, 0.65);
}
.term-side-head { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 0 4px 8px; color: #e7f1f8; font-size: 10px; font-weight: 700; }
.term-new { color: var(--accent); font-size: 9px; font-weight: 600; white-space: nowrap; }
.term-filter { margin: 0 2px 9px; padding: 5px 7px; overflow: hidden; border: 1px solid rgba(160, 189, 214, 0.12); border-radius: 6px; background: rgba(255, 255, 255, 0.02); color: #62788c; font-size: 9px; text-overflow: ellipsis; white-space: nowrap; }
.tree { display: flex; flex-direction: column; gap: 1px; font-size: 10px; }
.tree-group { display: flex; align-items: center; gap: 5px; padding: 5px 4px 3px; color: #b3c4d2; font-weight: 600; }
.tree-group .caret { color: var(--accent); font-size: 9px; }
.tree-row { display: flex; align-items: center; gap: 5px; overflow: hidden; padding: 3px 4px 3px 10px; border-radius: 5px; color: #c8d6e2; text-overflow: ellipsis; white-space: nowrap; }
.tree-row.active { background: rgba(110, 242, 182, 0.1); box-shadow: inset 2px 0 0 var(--accent); color: #eefaf5; }
.tree-row .branch { color: #4f6579; }
.badge { display: inline-flex; align-items: center; justify-content: center; flex: none; width: 22px; height: 14px; border-radius: 4px; font-size: 7.5px; font-weight: 700; letter-spacing: 0.02em; }
.badge.ssh { background: rgba(124, 196, 255, 0.12); color: #7cc4ff; }
.badge.s3 { background: rgba(255, 207, 128, 0.12); color: var(--warm); }
.badge.local { background: rgba(110, 242, 182, 0.12); color: var(--accent); }
.tree-sub { overflow: hidden; padding: 0 4px 3px 46px; color: #5d7185; font-size: 9px; text-overflow: ellipsis; white-space: nowrap; }
.term-vault { display: flex; justify-content: space-between; gap: 8px; margin-top: auto; padding: 8px 5px 2px; border-top: 1px solid rgba(160, 189, 214, 0.1); color: #5e7286; font-size: 9px; }
.term-vault b { color: #8b9eb0; font-weight: 600; }
.term-main { display: flex; flex-direction: column; min-width: 0; }
.term-tabs { display: flex; align-items: center; overflow: hidden; padding: 0 8px; border-bottom: 1px solid rgba(160, 189, 214, 0.12); background: rgba(255, 255, 255, 0.015); font-size: 9.5px; }
.tab { padding: 7px 9px; border-bottom: 1.5px solid transparent; color: #73879a; white-space: nowrap; }
.tab.active { border-bottom-color: var(--accent); background: rgba(110, 242, 182, 0.05); color: #dde9f3; }
.tab-add { padding: 7px 6px; color: #607588; }
.term-split { display: grid; flex: 1; grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr); min-width: 0; }
.term-pane { min-width: 0; overflow: hidden; padding: 14px 14px 10px; border-right: 1px solid rgba(160, 189, 214, 0.1); }
.term-prompt { margin-bottom: 8px; overflow: hidden; color: #dce8f1; text-overflow: ellipsis; white-space: nowrap; }
.term-prompt .u { color: var(--accent); }
.term-prompt .p { color: #6f8497; }
.term-prompt .dir { color: #82baf0; }
.term-line { overflow: hidden; color: #94a8ba; font-size: 10px; line-height: 1.8; text-overflow: ellipsis; white-space: nowrap; }
.term-line .dim { color: #5f7285; }
.term-line .ok { color: var(--accent); }
.term-cursor { display: inline-block; width: 6px; height: 12px; margin-left: 2px; background: var(--accent); vertical-align: -2px; animation: blink 1.15s steps(1) infinite; }
@keyframes blink { 50% { opacity: 0; } }
.term-files { display: flex; flex-direction: column; min-width: 0; background: rgba(5, 10, 15, 0.3); }
.files-head { overflow: hidden; padding: 10px 12px 8px; border-bottom: 1px solid rgba(160, 189, 214, 0.1); color: #a9b9c7; font-size: 9.5px; text-overflow: ellipsis; white-space: nowrap; }
.files-head span { color: #607588; }
.files-row { overflow: hidden; padding: 5px 12px; color: #8fa3b5; font-size: 9.5px; text-overflow: ellipsis; white-space: nowrap; }
.files-row.dir { color: #b7c7d5; }
.files-row.dir::before { content: "▸ "; color: #607588; }
.files-row.sel { background: rgba(124, 196, 255, 0.08); color: #dceaf6; }
.term-foot { display: flex; flex-wrap: wrap; gap: 3px 10px; padding: 7px 12px; border-top: 1px solid rgba(160, 189, 214, 0.12); background: rgba(5, 10, 15, 0.35); color: #5e7286; font-size: 8.5px; }
.term-foot span:first-child { color: #93a7ba; }

/* Capability strip */
.cap-strip { border-top: 1px solid rgba(154, 184, 210, 0.09); border-bottom: 1px solid rgba(154, 184, 210, 0.09); background: rgba(9, 16, 23, 0.44); }
.cap-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 10px 24px; padding: 15px 0; color: #8196aa; font-family: var(--mono); font-size: 0.7rem; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; }
.cap-row span { display: inline-flex; align-items: center; gap: 10px; white-space: nowrap; }
.cap-row span::before { content: ""; width: 4px; height: 4px; border-radius: 50%; background: var(--accent); opacity: 0.75; }

/* Shared sections */
.section { padding: clamp(64px, 8vw, 104px) 0; }
.section + .section { border-top: 1px solid rgba(154, 184, 210, 0.08); }
.section-head { max-width: 730px; margin-bottom: 38px; }
.kicker { margin: 0 0 12px; color: var(--accent); font-family: var(--mono); font-size: 0.7rem; font-weight: 700; letter-spacing: 0.13em; text-transform: uppercase; }
h2 { margin: 0; font-size: clamp(1.95rem, 3.7vw, 3.1rem); font-weight: 730; line-height: 1.08; letter-spacing: -0.035em; }
.section-head > p:last-child { max-width: 620px; margin: 16px 0 0; color: var(--muted); font-size: 1.02rem; line-height: 1.65; }

/* Features */
.feature-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 15px; }
.feature-card {
  position: relative;
  padding: 21px 20px 22px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: linear-gradient(180deg, rgba(17, 28, 40, 0.75), rgba(10, 17, 24, 0.7));
  transition: transform 0.18s ease, border-color 0.18s ease, background 0.18s ease;
}
.feature-card:hover { transform: translateY(-2px); border-color: rgba(110, 242, 182, 0.3); background: linear-gradient(180deg, rgba(20, 34, 46, 0.82), rgba(11, 19, 27, 0.76)); }
.feature-icon {
  display: grid;
  place-items: center;
  width: 38px;
  height: 38px;
  margin-bottom: 15px;
  border: 1px solid rgba(110, 242, 182, 0.17);
  border-radius: 10px;
  background: rgba(110, 242, 182, 0.075);
  color: var(--accent);
}
.feature-icon svg { width: 19px; height: 19px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
.feature-card h3 { margin: 0 0 8px; font-size: 1.01rem; font-weight: 680; line-height: 1.3; letter-spacing: -0.01em; }
.feature-card p { margin: 0; color: var(--muted); font-size: 0.89rem; line-height: 1.62; }

/* Install */
.install-section { background: linear-gradient(180deg, transparent, rgba(110, 242, 182, 0.022) 38%, transparent); }
.install-grid { display: grid; grid-template-columns: minmax(0, 0.82fr) minmax(0, 1.18fr); gap: clamp(30px, 5vw, 62px); align-items: start; }
.install-copy h2 { font-size: clamp(1.9rem, 3.2vw, 2.75rem); }
.install-copy > p { margin: 16px 0 0; color: var(--muted); font-size: 0.97rem; line-height: 1.68; }
.check-list { display: grid; gap: 10px; margin: 23px 0 0; padding: 0; list-style: none; color: #c2d0dc; font-size: 0.9rem; }
.check-list li { position: relative; padding-left: 24px; line-height: 1.5; }
.check-list li::before { content: "✓"; position: absolute; left: 0; top: 0; color: var(--accent); font-weight: 700; }
.code-stack { display: grid; gap: 13px; min-width: 0; }
.code-panel {
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 13px;
  background: #091017;
  box-shadow: 0 22px 46px -32px rgba(0, 0, 0, 0.92);
}
.code-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 9px 10px 9px 15px; border-bottom: 1px solid var(--border); background: rgba(255, 255, 255, 0.022); color: var(--muted); font-family: var(--mono); font-size: 0.72rem; font-weight: 600; }
.code-panel pre { padding: 15px 16px; overflow-x: auto; font-family: var(--mono); font-size: 0.84rem; line-height: 1.65; }
.code-panel .panel-note { margin: 0; padding: 10px 15px 12px; border-top: 1px solid var(--border); color: var(--faint); font-size: 0.79rem; line-height: 1.55; }
.panel-note code { font-size: 0.76rem; }

/* Uninstall */
.uninstall-card {
  display: grid;
  grid-template-columns: minmax(0, 0.9fr) minmax(0, 1.1fr);
  gap: 26px;
  align-items: center;
  margin-top: 20px;
  padding: 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: linear-gradient(135deg, rgba(16, 28, 40, 0.78), rgba(9, 16, 23, 0.82));
}
.uninstall-card h3 { margin: 0 0 8px; font-size: 1.15rem; font-weight: 680; letter-spacing: -0.015em; }
.uninstall-card p { margin: 0; color: var(--muted); font-size: 0.89rem; line-height: 1.62; }
.uninstall-card p + p { margin-top: 8px; color: var(--faint); font-size: 0.82rem; }
.mini-commands { display: grid; gap: 9px; min-width: 0; }
.mini-command { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-width: 0; padding: 8px 9px 8px 13px; border: 1px solid var(--border); border-radius: 9px; background: rgba(5, 10, 15, 0.55); }
.mini-command > div { min-width: 0; max-width: 100%; }
.mini-command code { display: block; max-width: 100%; overflow-x: auto; padding: 0; border: 0; background: none; color: #cfe6f5; font-family: var(--mono); font-size: 0.78rem; line-height: 1.5; white-space: nowrap; }
.mini-command .copy-btn { flex: none; }
.mini-label { display: block; margin-bottom: 3px; color: var(--faint); font-family: var(--mono); font-size: 0.64rem; letter-spacing: 0.08em; text-transform: uppercase; }

/* Platforms */
.platform-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 15px; }
.platform-card { display: flex; flex-direction: column; padding: 22px; border: 1px solid var(--border); border-radius: var(--radius); background: linear-gradient(180deg, rgba(17, 28, 40, 0.7), rgba(10, 17, 24, 0.62)); }
.platform-top { display: flex; align-items: center; gap: 10px; margin-bottom: 12px; }
.platform-icon { display: grid; place-items: center; width: 34px; height: 34px; border: 1px solid rgba(124, 196, 255, 0.17); border-radius: 9px; background: rgba(124, 196, 255, 0.07); color: var(--accent-2); }
.platform-icon svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
.platform-card h3 { margin: 0; font-size: 1.05rem; font-weight: 680; letter-spacing: -0.01em; }
.platform-meta { margin: 0 0 9px; color: var(--accent); font-family: var(--mono); font-size: 0.7rem; }
.platform-card p { margin: 0; color: var(--muted); font-size: 0.89rem; line-height: 1.62; }
.req-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 15px; margin-top: 15px; }
.req-card { padding: 22px; border: 1px solid var(--border); border-radius: var(--radius); background: rgba(10, 17, 24, 0.55); }
.req-card h3 { margin: 0 0 5px; font-size: 1rem; font-weight: 680; }
.req-sub { margin: 0; color: var(--faint); font-size: 0.84rem; }
.tag-list { display: flex; flex-wrap: wrap; gap: 8px; margin: 14px 0 0; padding: 0; list-style: none; }
.tag-list li { padding: 5px 9px; border: 1px solid var(--border); border-radius: 7px; background: rgba(255, 255, 255, 0.028); color: #bdcbd8; font-family: var(--mono); font-size: 0.74rem; line-height: 1.35; }
.req-note { margin: 15px 0 0; color: var(--faint); font-size: 0.81rem; line-height: 1.58; }

/* Footer */
.site-footer { border-top: 1px solid var(--border); background: rgba(6, 10, 14, 0.56); }
.footer-main { display: grid; grid-template-columns: minmax(0, 1.3fr) minmax(0, 0.8fr) minmax(0, 0.8fr); gap: clamp(28px, 5vw, 64px); padding: 46px 0 36px; }
.footer-brand p { max-width: 340px; margin: 14px 0 10px; color: var(--muted); font-size: 0.88rem; line-height: 1.65; }
.footer-note { color: var(--faint); font-family: var(--mono); font-size: 0.7rem; }
.footer-note a { color: var(--muted); text-decoration: underline; text-underline-offset: 2px; }
.footer-note a:hover { color: var(--text); }
.footer-col h3 { margin: 2px 0 13px; color: #c4d3e0; font-family: var(--mono); font-size: 0.68rem; font-weight: 700; letter-spacing: 0.1em; text-transform: uppercase; }
.footer-col a { display: block; width: fit-content; margin: 8px 0; color: var(--muted); font-size: 0.87rem; text-decoration: none; transition: color 0.15s ease; }
.footer-col a:hover { color: var(--text); }
.footer-bottom { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 20px; padding: 16px 0 22px; border-top: 1px solid rgba(154, 184, 210, 0.09); color: var(--faint); font-family: var(--mono); font-size: 0.69rem; }

/* Responsive */
@media (max-width: 1080px) {
  .feature-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
@media (max-width: 980px) {
  .hero-grid { grid-template-columns: minmax(0, 1fr); }
  .hero-copy { max-width: 680px; }
  .terminal-scene { max-width: 660px; margin: 8px auto 0; }
  .install-grid { grid-template-columns: minmax(0, 1fr); }
  .install-copy { max-width: 680px; }
}
@media (max-width: 820px) {
  .brand-badge { display: none; }
  .nav-links { gap: 16px; }
  .nav-links a:not(.nav-github) { display: none; }
  .platform-grid { grid-template-columns: minmax(0, 1fr); }
  .req-grid { grid-template-columns: minmax(0, 1fr); }
  .uninstall-card { grid-template-columns: minmax(0, 1fr); gap: 18px; }
  .footer-main { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
  .footer-brand { grid-column: 1 / -1; }
}
@media (max-width: 620px) {
  .wrap { width: calc(100% - 32px); }
  .nav { min-height: 62px; gap: 12px; }
  .nav-links { margin-left: auto; }
  .nav-cta { padding: 7px 11px; }
  .hero { padding-top: 40px; }
  .hero-actions .btn { flex: 1 1 auto; }
  .quick-install pre { font-size: 0.76rem; }
  .feature-grid { grid-template-columns: minmax(0, 1fr); }
  .terminal { font-size: 10px; }
  .term-body { grid-template-columns: 130px minmax(0, 1fr); min-height: 340px; }
  .term-side { padding: 8px 6px; }
  .tree-sub { padding-left: 38px; }
  .term-keys { display: none; }
  .term-split { grid-template-columns: minmax(0, 1fr); }
  .term-files { display: none; }
  .term-pane { border-right: 0; }
  .code-panel pre { font-size: 0.78rem; }
  .mini-command { align-items: flex-start; flex-direction: column; gap: 7px; }
  .footer-main { grid-template-columns: minmax(0, 1fr); gap: 26px; }
}
@media (max-width: 420px) {
  .term-body { grid-template-columns: 116px minmax(0, 1fr); }
  .brand-name { font-size: 0.98rem; }
  .cap-row { gap: 8px 16px; font-size: 0.64rem; }
}
@media (prefers-reduced-motion: reduce) {
  html { scroll-behavior: auto; }
  *, *::before, *::after { animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; transition-duration: 0.01ms !important; }
}
</style>
</head>
<body id="top">
<a class="skip-link" href="#main">Skip to content</a>
<header class="site-header">
  <div class="wrap nav">
    <a class="brand" href="#top" aria-label="Termect home">
      <span class="brand-mark" aria-hidden="true">
        <svg viewBox="0 0 512 512"><rect x="207" y="148" width="98" height="256" rx="36" fill="none" stroke="#67b7ff" stroke-width="38"/><rect x="97" y="108" width="318" height="82" rx="32" fill="none" stroke="#6ef2b6" stroke-width="38"/></svg>
      </span>
      <span class="brand-name">termect</span>
      <span class="brand-badge">TUI workspace</span>
    </a>
    <nav class="nav-links" aria-label="Primary">
      <a href="#features">Features</a>
      <a href="#install">Install</a>
      <a href="#platforms">Platforms</a>
      <a class="nav-github" href="https://github.com/Arifcse21/termect">GitHub <span aria-hidden="true">↗</span></a>
    </nav>
    <a class="nav-cta" href="#install">Install</a>
  </div>
</header>
<main id="main">
  <section class="hero" aria-labelledby="hero-title">
    <div class="wrap hero-grid">
      <div class="hero-copy">
        <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span> Open source · Rust TUI · Linux / macOS / WSL</p>
        <h1 id="hero-title">Every connection.<br><span class="grad">One terminal.</span></h1>
        <p class="lede">Termect is a keyboard-and-mouse TUI workspace that puts tabs, SSH, SFTP, S3, tunnels, an encrypted vault, and network tools in one terminal window — built as a single Rust binary.</p>
        <div class="hero-actions">
          <a class="btn btn-primary" href="#install">Install Termect
            <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14M13 6l6 6-6 6"/></svg>
          </a>
          <a class="btn btn-ghost" href="https://github.com/Arifcse21/termect">View source</a>
        </div>
        <div class="quick-install">
          <div class="quick-head">
            <span>Quick install</span>
            <button class="copy-btn" type="button" data-copy="curl -fsSL https://termect.arifcse21.com/install | sh" aria-label="Copy quick install command"><span class="copy-label">Copy</span></button>
          </div>
          <pre><code><span class="prompt">$</span> curl -fsSL https://termect.arifcse21.com/install | sh</code></pre>
        </div>
        <ul class="hero-points">
          <li>Prebuilt binaries</li>
          <li>No Rust required</li>
          <li>Checksums verified</li>
        </ul>
      </div>
      <div class="hero-visual">
        <div class="terminal-scene">
          <div class="terminal-glow" aria-hidden="true"></div>
          <div class="terminal" role="img" aria-label="Illustration of Termect: a terminal workspace with a grouped session sidebar, tabbed terminal, and SFTP file panel.">
            <div class="term-bar" aria-hidden="true">
              <div class="term-dots"><i></i><i></i><i></i></div>
              <div class="term-title">termect — workspace</div>
              <div class="term-keys">F1 Help · Ctrl+P Palette</div>
            </div>
            <div class="term-body" aria-hidden="true">
              <aside class="term-side">
                <div class="term-side-head"><span>Sessions</span><span class="term-new">+ New</span></div>
                <div class="term-filter">⌕ filter sessions…</div>
                <div class="tree">
                  <div class="tree-group"><span class="caret">▾</span> Production</div>
                  <div class="tree-row active"><span class="branch">├──</span><span class="badge ssh">ssh</span> prod-web</div>
                  <div class="tree-sub">deploy@10.0.1.12</div>
                  <div class="tree-row"><span class="branch">└──</span><span class="badge ssh">ssh</span> api</div>
                  <div class="tree-sub">deploy@10.0.1.18</div>
                  <div class="tree-group"><span class="caret">▾</span> Lab</div>
                  <div class="tree-row"><span class="branch">├──</span><span class="badge s3">s3</span> assets</div>
                  <div class="tree-sub">bucket · eu-west-1</div>
                  <div class="tree-row"><span class="branch">└──</span><span class="badge local">local</span> dev</div>
                  <div class="tree-sub">~/projects/termect</div>
                </div>
                <div class="term-vault"><span>vault</span><b>locked</b></div>
              </aside>
              <div class="term-main">
                <div class="term-tabs">
                  <span class="tab active">● local</span>
                  <span class="tab">ssh prod-web</span>
                  <span class="tab">s3 assets</span>
                  <span class="tab-add">+</span>
                </div>
                <div class="term-split">
                  <div class="term-pane">
                    <div class="term-prompt"><span class="u">deploy@prod-web</span><span class="p">:</span><span class="dir">~/app</span><span class="p">$</span> ls -la</div>
                    <div class="term-line"><span class="dim">drwxr-xr-x</span>  releases/</div>
                    <div class="term-line"><span class="dim">drwxr-xr-x</span>  shared/</div>
                    <div class="term-line"><span class="dim">-rw-r--r--</span>  README.md</div>
                    <div class="term-line"><span class="dim">-rw-r--r--</span>  .env.example</div>
                    <div class="term-line">&nbsp;</div>
                    <div class="term-line"><span class="ok">✓</span> ControlMaster connected</div>
                    <div class="term-line"><span class="dim">  shared across tabs &amp; SFTP</span></div>
                    <div class="term-line">&nbsp;</div>
                    <div class="term-line"><span class="u">deploy@prod-web</span><span class="p">:</span><span class="dir">~/app</span><span class="p">$</span> <span class="term-cursor"></span></div>
                  </div>
                  <div class="term-files">
                    <div class="files-head">SFTP <span>/srv/app</span></div>
                    <div class="files-row">..</div>
                    <div class="files-row dir">releases</div>
                    <div class="files-row dir">shared</div>
                    <div class="files-row sel">README.md</div>
                    <div class="files-row">.env.example</div>
                    <div class="files-row">deploy.sh</div>
                    <div class="files-row">healthcheck</div>
                  </div>
                </div>
                <div class="term-foot">
                  <span>F1 Help</span>
                  <span>F3 Files</span>
                  <span>F4 Tunnels</span>
                  <span>Ctrl+P Palette</span>
                  <span>F6 Focus</span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <div class="cap-strip" aria-label="Termect capabilities at a glance">
    <div class="wrap cap-row">
      <span>SSH</span>
      <span>SFTP</span>
      <span>S3</span>
      <span>Tunnels</span>
      <span>Vault</span>
      <span>Network tools</span>
      <span>Snippets</span>
      <span>Multi-exec</span>
    </div>
  </div>

  <section class="section" id="features" aria-labelledby="features-title">
    <div class="wrap">
      <div class="section-head">
        <p class="kicker">Everything in one window</p>
        <h2 id="features-title">Stop juggling tabs.<br>Start moving faster.</h2>
        <p>Termect keeps the terminal at the center and brings the rest of your remote toolkit alongside it — without leaving the keyboard.</p>
      </div>
      <div class="feature-grid">
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/></svg>
          </div>
          <h3>SSH that stays connected</h3>
          <p>Password, key, agent, and keyboard-interactive auth, jump hosts, and X11 forwarding on by default. Shared ControlMaster connections keep extra tabs instant.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 17v-5m0 0-2 2m2-2 2 2"/></svg>
          </div>
          <h3>SFTP in the side panel</h3>
          <p>Browse remote files beside your session. Upload files or whole folders, rename, create directories, and cancel background transfers with live progress.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path d="M6.5 19h11a4.2 4.2 0 0 0 .7-8.34A6.2 6.2 0 0 0 6.2 9.4 4.8 4.8 0 0 0 6.5 19Z"/><path d="M12 12v5m0 0-2-2m2 2 2-2"/></svg>
          </div>
          <h3>S3, without the console</h3>
          <p>Browse buckets and prefixes, transfer files, and target S3-compatible endpoints through the AWS CLI. Secrets travel only in environment variables, never argv.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path d="M4 7h16M4 17h16M8 7v10M16 7v10"/><path d="m6 12 2-2 2 2M14 12l2-2 2 2"/></svg>
          </div>
          <h3>Tunnels on your terms</h3>
          <p>Local, remote, and dynamic SOCKS forwarding attached to saved SSH sessions — start, stop, auto-start, and keep per-tunnel logs.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><rect x="5" y="10" width="14" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3M12 14v3"/></svg>
          </div>
          <h3>An encrypted vault built in</h3>
          <p>Keep saved session passwords behind Argon2id and ChaCha20-Poly1305. Unlock for the run, and pass secrets via stdin or SSH_ASKPASS — never argv.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path d="m12 3 9 5-9 5-9-5 9-5Z"/><path d="m3 13 9 5 9-5M3 17l9 5 9-5"/></svg>
          </div>
          <h3>Sessions that stay organized</h3>
          <p>Group hosts into collapsible sidebar folders, import ~/.ssh/config, and save SSH, SFTP, S3, local, telnet, serial, RDP, and VNC sessions.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><path d="M14.7 6.3a4 4 0 0 0-5.4 5.4L4 17v3h3l5.3-5.3a4 4 0 0 0 5.4-5.4l-2.3 2.3-2-2 2.3-2.3Z"/></svg>
          </div>
          <h3>Network tools &amp; snippets</h3>
          <p>Ping, traceroute, DNS, Whois, TCP port checks, curl, and Wake-on-LAN in their own tabs. Save repeatable commands and launch them from the palette.</p>
        </article>
        <article class="feature-card">
          <div class="feature-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24"><rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M6 14h12"/></svg>
          </div>
          <h3>A terminal that keeps up</h3>
          <p>Real PTYs, vt100 emulation, truecolor, configurable scrollback, Kitty keyboard support, mouse reporting, drag-to-copy, multi-exec, and session logging.</p>
        </article>
      </div>
    </div>
  </section>

  <section class="section install-section" id="install" aria-labelledby="install-title">
    <div class="wrap">
      <div class="install-grid">
        <div class="install-copy">
          <p class="kicker">One-line install</p>
          <h2 id="install-title">Up and running in a single command.</h2>
          <p>Pick your platform and let the installer do the rest. Termect ships as prebuilt archives for Linux, macOS, and WSL; the script verifies <code>SHA256SUMS</code> when available and places the binary in <code>~/.local/bin</code> — or <code>/usr/local/bin</code> when run as root.</p>
          <ul class="check-list">
            <li>Prebuilt binaries only — no Rust or Cargo toolchain needed</li>
            <li>Linux x86_64 / aarch64 with glibc or musl; macOS Intel / Apple silicon</li>
            <li>Checksum verification when <code>SHA256SUMS</code> is present</li>
            <li>Uninstaller copied locally next to the binary</li>
            <li>Overrides for version, install directory, and site URL</li>
          </ul>
        </div>
        <div class="code-stack">
          <article class="code-panel">
            <div class="code-head">
              <span>Linux · macOS · WSL</span>
              <button class="copy-btn" type="button" data-copy="curl -fsSL https://termect.arifcse21.com/install | sh" aria-label="Copy Linux, macOS, and WSL install command"><span class="copy-label">Copy</span></button>
            </div>
            <pre><code><span class="prompt">$</span> curl -fsSL https://termect.arifcse21.com/install | sh</code></pre>
            <p class="panel-note"><code>/install.sh</code> is also available as an alias. Installed as root? The binary and uninstaller go to <code>/usr/local/bin</code>. Custom directory? Set <code>TERMECT_INSTALL_DIR</code>.</p>
          </article>
          <article class="code-panel">
            <div class="code-head">
              <span>Windows — run inside WSL</span>
              <button class="copy-btn" type="button" data-copy="wsl sh -c &quot;curl -fsSL https://termect.arifcse21.com/install | sh&quot;" aria-label="Copy Windows WSL install command"><span class="copy-label">Copy</span></button>
            </div>
            <pre><code><span class="prompt">&gt;</span> wsl sh -c &quot;curl -fsSL https://termect.arifcse21.com/install | sh&quot;</code></pre>
            <p class="panel-note">Native Windows isn’t supported because Termect needs Unix PTYs. Install and run it inside WSL. From Git Bash, the installer can hand off to WSL automatically.</p>
          </article>
        </div>
      </div>

      <div class="uninstall-card">
        <div>
          <p class="kicker">Local uninstaller</p>
          <h3>Installed locally. Removed locally.</h3>
          <p>The installer copies <code>termect-uninstall.sh</code> next to the binary. No standalone uninstaller page is hosted here — run the local copy whenever you need it.</p>
          <p>By default your config, sessions, vault, logs, and caches are kept. Add <code>TERMECT_PURGE=1</code> to remove those too.</p>
        </div>
        <div class="mini-commands">
          <div class="mini-command">
            <div>
              <span class="mini-label">Keep user data</span>
              <code>~/.local/bin/termect-uninstall.sh</code>
            </div>
            <button class="copy-btn" type="button" data-copy="~/.local/bin/termect-uninstall.sh" aria-label="Copy uninstall command"><span class="copy-label">Copy</span></button>
          </div>
          <div class="mini-command">
            <div>
              <span class="mini-label">Remove user data too</span>
              <code>TERMECT_PURGE=1 ~/.local/bin/termect-uninstall.sh</code>
            </div>
            <button class="copy-btn" type="button" data-copy="TERMECT_PURGE=1 ~/.local/bin/termect-uninstall.sh" aria-label="Copy purge uninstall command"><span class="copy-label">Copy</span></button>
          </div>
        </div>
      </div>
    </div>
  </section>

  <section class="section" id="platforms" aria-labelledby="platforms-title">
    <div class="wrap">
      <div class="section-head">
        <p class="kicker">Runs where you work</p>
        <h2 id="platforms-title">Prebuilt for Linux, macOS, and WSL.</h2>
        <p>A single Rust binary, installed with one command. Optional features call the CLI clients you already trust instead of bundling a daemon.</p>
      </div>
      <div class="platform-grid">
        <article class="platform-card">
          <div class="platform-top">
            <span class="platform-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/></svg>
            </span>
            <h3>Linux</h3>
          </div>
          <p class="platform-meta">x86_64 / aarch64 · glibc &amp; musl</p>
          <p>Four prebuilt target builds cover standard x86_64 and aarch64 Linux systems, including musl distributions such as Alpine.</p>
        </article>
        <article class="platform-card">
          <div class="platform-top">
            <span class="platform-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24"><path d="M12 4a7 7 0 0 0-2.2 13.6c1.1.3 2-.5 2-1.6v-1.2c0-.6-.4-1-.9-1.2-2.3-.5-3.6-1.6-3.6-4A4.2 4.2 0 0 1 8.6 6.2a4.8 4.8 0 0 1 6.8 0 4.2 4.2 0 0 1 1.3 3.4c0 2.4-1.3 3.5-3.6 4-.5.1-.9.6-.9 1.2v1.7c0 .8-.6 1.4-1.4 1.4"/><path d="M9.5 16.5c.8.5 1.6.5 2.5.5s1.7 0 2.5-.5"/></svg>
            </span>
            <h3>macOS</h3>
          </div>
          <p class="platform-meta">Intel &amp; Apple silicon · x86_64 / aarch64</p>
          <p>Prebuilt x86_64 and aarch64 archives are published with each release. Termect is primarily developed and tested on Linux, so treat macOS as a lighter-tested path.</p>
        </article>
        <article class="platform-card">
          <div class="platform-top">
            <span class="platform-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/></svg>
            </span>
            <h3>Windows via WSL</h3>
          </div>
          <p class="platform-meta">Windows Subsystem for Linux</p>
          <p>Termect needs Unix PTYs, so run it inside WSL. Native Windows is not supported; the installer can delegate from Git Bash or MSYS2 to WSL when available.</p>
        </article>
      </div>
      <div class="req-grid">
        <div class="req-card">
          <h3>Before you start</h3>
          <p class="req-sub">The essentials:</p>
          <ul class="tag-list">
            <li>OpenSSH (ssh, sftp)</li>
            <li>Unicode + 256-color terminal</li>
            <li>curl or wget</li>
            <li>Linux, macOS, or WSL</li>
          </ul>
          <p class="req-note">A terminal that supports the Kitty keyboard protocol makes Ctrl+Shift shortcuts and F-keys feel natural; legacy encodings still work.</p>
        </div>
        <div class="req-card">
          <h3>Optional sidekicks</h3>
          <p class="req-sub">Only needed for the matching session type:</p>
          <ul class="tag-list">
            <li>aws CLI v2</li>
            <li>FreeRDP (xfreerdp3 / wlfreerdp3)</li>
            <li>vncviewer</li>
            <li>telnet</li>
            <li>picocom / screen / minicom</li>
            <li>ping, traceroute, dig, whois</li>
            <li>wl-copy / xclip</li>
          </ul>
          <p class="req-note">Termect runs in your terminal and launches these CLI tools only when you open the matching session or tool.</p>
        </div>
      </div>
    </div>
  </section>
</main>
<footer class="site-footer">
  <div class="wrap footer-main">
    <div class="footer-brand">
      <a class="brand" href="#top" aria-label="Termect home">
        <span class="brand-mark" aria-hidden="true">
          <svg viewBox="0 0 512 512"><rect x="207" y="148" width="98" height="256" rx="36" fill="none" stroke="#67b7ff" stroke-width="38"/><rect x="97" y="108" width="318" height="82" rx="32" fill="none" stroke="#6ef2b6" stroke-width="38"/></svg>
        </span>
        <span class="brand-name">termect</span>
      </a>
      <p>An all-in-one TUI workspace for SSH, files, tunnels, secrets, and everyday network tools — right inside your terminal.</p>
      <span class="footer-note">Open source · <a href="https://github.com/Arifcse21/termect/blob/main/LICENSE">MIT licensed</a> · Built with Rust</span>
    </div>
    <div class="footer-col">
      <h3>Project</h3>
      <a href="https://github.com/Arifcse21/termect">GitHub repository <span aria-hidden="true">↗</span></a>
      <a href="https://github.com/Arifcse21/termect/releases">Releases <span aria-hidden="true">↗</span></a>
      <a href="https://github.com/Arifcse21/termect#readme">README &amp; docs <span aria-hidden="true">↗</span></a>
      <a href="https://crates.io/crates/termect">crates.io <span aria-hidden="true">↗</span></a>
    </div>
    <div class="footer-col">
      <h3>On this page</h3>
      <a href="#features">Features</a>
      <a href="#install">Install &amp; uninstall</a>
      <a href="#platforms">Platforms &amp; requirements</a>
    </div>
  </div>
  <div class="wrap footer-bottom">
    <span>termect.arifcse21.com</span>
    <span>Built with Rust, ratatui &amp; vt100</span>
  </div>
</footer>
<script>
(function () {
  function fallbackCopy(text) {
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    var ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (err) {
      ok = false;
    }
    document.body.removeChild(area);
    return ok;
  }

  var buttons = document.querySelectorAll("[data-copy]");
  for (var i = 0; i < buttons.length; i++) {
    (function (button) {
      button.addEventListener("click", function () {
        var text = button.getAttribute("data-copy") || "";
        var label = button.querySelector(".copy-label") || button;
        var original = label.textContent;

        function showResult(ok) {
          label.textContent = ok ? "Copied" : "Copy failed";
          if (ok) {
            button.classList.add("copied");
          }
          window.setTimeout(function () {
            label.textContent = original;
            button.classList.remove("copied");
          }, 1800);
        }

        if (navigator.clipboard && window.isSecureContext) {
          navigator.clipboard.writeText(text).then(
            function () { showResult(true); },
            function () { showResult(fallbackCopy(text)); }
          );
        } else {
          showResult(fallbackCopy(text));
        }
      });
    })(buttons[i]);
  }
})();
</script>
</body>
</html>`;

const LANDING_LENGTH = new TextEncoder().encode(LANDING_HTML).byteLength;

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
      return serveLanding(request.method);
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

function serveLanding(method) {
  const headers = new Headers({
    "Content-Type": "text/html; charset=utf-8",
    "Content-Length": String(LANDING_LENGTH),
    "Cache-Control": "public, max-age=300",
    "Content-Security-Policy":
      "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    "Referrer-Policy": "strict-origin-when-cross-origin",
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=()",
  });

  return new Response(method === "HEAD" ? null : LANDING_HTML, {
    status: 200,
    headers,
  });
}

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
