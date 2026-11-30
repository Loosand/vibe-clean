# Changelog

All notable changes to `vibeclean` will be documented in this file.

## [1.3.0] - 2026-11-30

### Added
- **Native macOS Desktop Studio (`vibeclean.app`)**: Rust CPU-rasterized desktop app (`winc-render` / `IOSurface`) combining Skills management, MCP inventory, Drift Diagnostics, and Space Maintenance in a ~3.8 MB native bundle.
- **Skills Studio**: Cross-harness observation across 20+ AI coding tools, L1 context token budgeting, rich live Markdown preview & inline editing, local snapshot/Git version history, smart origin discovery (`skills.sh`), and upstream GitHub update diffing.
- **MCP Studio**: Unified global and project-level MCP inventory, cross-client drift detection, one-click client sync, and safe removal with automatic `.vibeclean.bak` config backup.
- **Space Maintenance**: Dedicated AI Cache, Dev Cache (Xcode, pnpm, Bun, npm, Yarn, Homebrew, Python/uv/pip, Go, Rust/Cargo, Playwright/Puppeteer, CocoaPods/SwiftPM, Gradle), and Unused Client uninstaller—all moving items to Trash by default.
- **Official Brand Iconography**: Crisp 128×128 squircle brand icons for all developer caches and a new precision macOS app icon.
- **Documentation & Hygiene**: Added `VERSION`, `LICENSE` (MIT), `docs/privacy.md`, `docs/privacy.zh-CN.md`, Plinth-style bilingual READMEs, GitHub Actions CI for the CLI, `--dmg` packaging support in `desktop/bundle-macos.sh`, and Rust unit tests for `cleaner` and `model`.
