<p align="center">
  <img src="./assets/icon.svg" alt="vibeclean" width="112" />
</p>

<h1 align="center">vibeclean</h1>

<p align="center">
  <b>One calm native studio for your AI coding Skills, MCP servers, and disk space.</b><br />
  Built in Rust for macOS alongside a zero-dependency Node.js CLI. Trash-first, local-first, and reversible.
</p>

<p align="center">
  English · <a href="./README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/Loosand/vibeclean/releases/latest"><img src="./.github/assets/download-en.svg" alt="Download vibeclean" width="208" /></a>
</p>

<p align="center">
  <a href="./LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-2f6feb" /></a>
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-b7410e" />
  <img alt="Platform: macOS" src="https://img.shields.io/badge/macOS-13%2B-555" />
  <img alt="CLI: npx vibeclean" src="https://img.shields.io/badge/CLI-npx%20vibeclean-0ea5e9" />
</p>

<p align="center">
  <a href="#why-vibeclean">Why vibeclean</a> ·
  <a href="#features">Features</a> ·
  <a href="#get-started">Get Started</a> ·
  <a href="#privacy--safety">Privacy &amp; Safety</a> ·
  <a href="#license">License</a>
</p>

<p align="center">
  <img src="./.github/assets/readme-overview.webp" width="100%" alt="vibeclean overview showing Global Harnesses (~/.agents, Claude Code, Cursor, Antigravity, Codex, OpenCode) with L1 token budget and Project Directories." />
</p>

---

## Why vibeclean

**Your AI tools multiply faster than your mental model.** Claude Code, Codex, Cursor, Windsurf, Zed, Antigravity, Kiro—each keeps its own `~/.claude`, `~/.codex`, `~/.cursor`, caches, MCP configs, and duplicate copies of the exact same `SKILL.md`. vibeclean gives you one calm surface across 20+ AI coding harnesses.

**One source of truth for Skills & MCP.** Inspect every global and project-level Skill, measure its L1 context token footprint, catch copy drift before edits diverge silently, and converge duplicates to `~/.agents/skills/` via symlinks—while leaving Git-tracked project files intact.

**Reclaim gigabytes without `rm -rf` anxiety.** Scan only 100% rebuildable AI caches, developer package caches (`pnpm`, `bun`, `npm`, `brew`, `uv`, `go-build`, `cargo`, `playwright`, `Xcode`), and retired AI clients. Every deletion moves to the system Trash and can be restored anytime.

**Native Rust speed (~3.8 MB), plus a zero-dependency CLI.** The macOS desktop app renders directly on a custom Rust CPU rasterizer (`winc-render` + `IOSurface`) with instant startup and zero Electron memory tax. Need a quick terminal sweep? Run `npx vibeclean` with Node.js >= 20.

---

## Features

### Skills Studio & L1 Context Budget

<p align="center">
  <img src="./.github/assets/readme-home.webp" width="100%" alt="vibeclean desktop Skills Studio view showing unified AI coding skills across harnesses, L1 token count, and live-formatted Markdown instructions." />
</p>

<p align="center">
  <img src="./.github/assets/readme-skills.webp" width="100%" alt="vibeclean Skills distribution and cross-harness sync matrix showing duplicate copy detection and one-click convergence to ~/.agents/skills." />
</p>

Manage all global and project-scoped `SKILL.md` files from one unified tree:

- **Cross-Harness Matrix**: See which harnesses (`~/.agents`, Claude Code, Codex, Cursor, Windsurf, Zed, Antigravity, etc.) carry each Skill and whether instances are symlinks or physical copies.
- **L1 Token Budgeting**: Track the metadata prompt budget loaded by your agents across installed Skills.
- **Live Markdown View, Editor & Version History**: Read formatted `SKILL.md` content, make quick inline edits, create local snapshots, inspect Git history, discover upstream repos via `skills.sh`, and diff upstream GitHub updates before applying.

### MCP Server Control Plane

<p align="center">
  <img src="./.github/assets/readme-mcp-dark.webp" width="100%" alt="vibeclean dark mode MCP Control Plane listing unified stdio and HTTP/SSE servers across Claude Code, Codex, Cursor, Windsurf, and project configs." />
</p>

Stop grepping `claude.json`, `config.toml`, and per-IDE MCP configs by hand:

- **Unified Inventory**: View `stdio` and HTTP/SSE MCP servers across global and project configs with transport and command/URL details.
- **Cross-Client Sync & Drift Check**: Spot mismatched definitions across tools and sync an MCP entry to another supported client in one click.
- **Safe Removal with Backup**: Removing an entry from JSON or TOML automatically writes a `<config>.vibeclean.bak` backup beside the file first.

### Drift Diagnostics & Safe Convergence

<p align="center">
  <img src="./.github/assets/readme-diagnostics.webp" width="100%" alt="vibeclean Drift Diagnostics view flagging diverged and duplicated global skills alongside L1 context token budget and governance guide." />
</p>

Catch silent config rot before it costs debugging time:

- **Global Drift Detection**: Flags `Duplicate` (identical physical copies across global harnesses) and `Diverged` (diverged edits across harnesses) so you can inspect diffs and converge to `~/.agents/skills/`.
- **Respects Project Boundaries**: Project-local Skills and external Git symlinks are surfaced clearly without forced mutations.

### Space Maintenance (AI Cache, Dev Cache & Clients)

<p align="center">
  <img src="./.github/assets/readme-space.webp" width="100%" alt="vibeclean Space Maintenance view listing Xcode, pnpm, Bun, npm, Homebrew, Playwright, Go, Python, and Rust caches with Trash-first cleanup." />
</p>

Free tens of gigabytes in seconds without playing file detective:

- **AI Caches**: Safely reclaim rebuildable caches, logs, and temporary artifacts left by AI coding tools.
- **Developer Caches**: Clean `Xcode DerivedData/Simulators`, `pnpm store`, `Bun`, `npm/_npx`, `Yarn`, `Homebrew`, `Python (uv/pip)`, `Go`, `Rust/Cargo`, `Playwright/Puppeteer`, `CocoaPods/SwiftPM`, and `Gradle` caches—unchecked by default so you choose intentionally.
- **Unused AI Clients**: Inspect retired AI desktop apps and their lingering support/cache footprints by size, and send the full bundle to Trash.

### Zero-Dependency Interactive CLI

Prefer staying inside Ghostty, Kitty, WezTerm, or iTerm2? The CLI ships with zero runtime dependencies and native 8×8 true-color / terminal PNG harness icons:

```bash
npx vibeclean            # Interactive Chinese/TUI overview menu
npx vibeclean --dry-run  # Read-only scan summary (no changes)
npx vibeclean clean      # Clean AI caches
npx vibeclean dev        # Clean developer build & package caches
npx vibeclean manage     # Manage Skills & MCP servers
npx vibeclean uninstall  # Remove unused AI clients to Trash
```

---

## Get Started

### Desktop App (macOS 13+)

Download the latest macOS release from [GitHub Releases](https://github.com/Loosand/vibeclean/releases/latest), open the DMG, and drag **vibeclean** to **Applications**.

> [!NOTE]
> If the release build is not yet Apple-notarized and macOS Gatekeeper warns on first launch, right-click `vibeclean.app` → **Open**, or run `xattr -dr com.apple.quarantine /Applications/vibeclean.app`.

### CLI (Node.js >= 20)

```bash
npx vibeclean --dry-run
```

<details>
<summary>For Developers: Workspace Layout, Tests &amp; Packaging</summary>

#### Repository Structure

| Path | Responsibility |
| --- | --- |
| `src/` | Zero-dependency Node.js CLI & terminal UI (`clean`, `dev`, `manage`, `skills`, `mcp`, `projects`, `uninstall`) |
| `desktop/src/` | Native macOS desktop app in Rust (`scanner`, `cleaner`, `skills_ops`, `provenance`, `editor`, `rich_markdown`, `ui`) |
| `assets/icons/` | 128×128 RGBA squircle brand icons for AI harnesses and developer toolchains |
| `skills/vibeclean/` | Companion Skill definition for agent-assisted cleanup |

#### CLI Development & Checks

```bash
pnpm install --frozen-lockfile
pnpm run typecheck
pnpm run build
node dist/cli.js --dry-run
```

#### Desktop App Build & Tests

> **Note on `winc`**: The Rust desktop crate depends on the sibling workspace `../../winc/crates/winc-{render,preview,typeset,syntax}` (native CPU UI & typeset engine). Make sure `../winc` is checked out beside `vibeclean` when building the desktop binary from source.

```bash
cd desktop
cargo test
./bundle-macos.sh         # Builds release binary and bundles desktop/vibeclean.app
./bundle-macos.sh --dmg   # Also packages desktop/vibeclean-<version>-macos.dmg
```

</details>

---

## Privacy & Safety

vibeclean runs 100% locally with zero telemetry. Deletions go to the system Trash by default, and MCP removals create `.vibeclean.bak` backups. Network requests occur only when you explicitly trigger smart origin search (`skills.sh`) or upstream GitHub update checks.

See [Privacy and Feedback](./docs/privacy.md) for full details.

---

## License

Released under the [MIT License](./LICENSE).
