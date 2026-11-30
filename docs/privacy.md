# Privacy and Feedback

[简体中文](./privacy.zh-CN.md)

**vibeclean is local-first by design.** All scanning, L1 token budgeting, drift diagnostics, Skill convergence, and cache cleanup run directly on your machine. vibeclean does not collect analytics, telemetry, or usage statistics, and never uploads your prompts, Skill contents, or MCP credentials.

## How vibeclean Handles Files and Configurations

- **Trash by default**: Cleaning AI caches, developer caches, or unused AI clients moves targets to the system Trash (`~/.Trash` or Finder Trash on macOS) instead of running `rm -rf`, so every cleanup can be undone.
- **Automatic MCP config backups**: Before removing an MCP server entry from a JSON or TOML configuration file, the desktop app writes a backup copy beside the original file (`<config>.vibeclean.bak`).
- **Safe Skill convergence**: Converging duplicated Skills moves redundant copies into Trash or consolidates them into `~/.agents/skills/` with symlinks—while keeping project-scoped or Git-tracked copies isolated unless you explicitly choose a relative in-repo symlink.

## When vibeclean Connects to the Network

vibeclean makes **zero background network requests** on startup or during scanning. Network access only happens when you explicitly click an action in the desktop app:

- **Smart origin discovery**: Clicking smart origin lookup queries the public `skills.sh` search API (`https://skills.sh/api/search?q=<skill-name>`) with only the Skill's name.
- **Upstream update check & diff**: Checking for updates or applying an upstream update queries the GitHub API / raw content endpoints (`https://api.github.com`) for the bound repository path.
- **Zero-network CLI**: The `vibeclean` Node.js CLI has zero runtime dependencies and makes no network requests at all.

## Reporting a Problem

Please use [GitHub Issues](https://github.com/Loosand/vibeclean/issues) for bug reports and feature requests. Include:

- Your `vibeclean` version (`v1.3.0`) and mode (macOS Desktop App or Node.js CLI)
- Your macOS version and architecture (Apple silicon / Intel)
- Steps to reproduce with a minimal synthetic example

Before attaching screenshots or terminal output, redact personal usernames, local project paths, API keys, or tokens that might appear in MCP server environment blocks.
