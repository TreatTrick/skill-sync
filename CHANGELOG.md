# Changelog

All notable changes to Skill Sync are documented here.

## [1.2.1] - 2026-12-30

### Added

- Added merge conflict backup management under Settings (`Global root & symlinks`), displaying local backup count and disk usage with actions to open the backup folder or clear all backups after confirmation.
- Refreshed the bilingual README and GitHub Pages landing site with real v1.2 screenshots, demos, and a product showcase section.

### Changed

- Clarified merge conflict resolution labels in the `Merge & link` dialog to name the concrete source directory path alongside `~/.agents/skills`.
- Temporarily switched the GitHub release workflow to build Windows installers in CI while macOS Apple Silicon builds are generated locally during hosted macOS runner capacity constraints.
- Updated application, website, Rust crate, and installer links to version `1.2.1`.

### Fixed

- Collapsed long conflict name lists inside the `Merge & link` dialog into a compact preview with an expandable scrollable list so dialog options and action buttons stay visible.

## [1.2.0] - 2026-12-30

### Added

- Unified all Skills under a single global directory (`~/.agents/skills`) with cross-platform whole-directory symlink management (`symlink` on macOS/Linux; `symlink_dir` with automatic Directory Junction fallback on Windows without requiring admin privileges).
- Added symlink management in Settings with one-click presets (Claude Code, Codex, Cursor, Gemini CLI, Antigravity, Windsurf, OpenCode), custom directory input with a native folder picker, repair/batch apply actions, and safe unlink confirmation.
- Added safe migration for existing non-empty directories (`Merge & link`), letting users choose conflict resolution while automatically backing up skipped or overwritten copies locally.
- Added cloud sync for symlink configuration in `manifest.json` (`schema: 2`) with full three-way diffing, conflict choices (`Keep local`, `Use remote`, `Merge both`, `Skip`), automatic creation of missing symlinks on new machines, and warnings for existing directories that require manual merge.

### Changed

- Replaced the legacy three-namespace (`agents` / `codex` / `claude-code`) duplicated sync model with the single `~/.agents/skills` source of truth; reserved directories such as `.system` are ignored automatically.
- Maintained backward-compatible parsing for legacy `schema: 1` Vault manifests (folding `codex:*` and `claude-code:*` into `agents:*`) and legacy `sync_state.json` files.
- Updated application, website, Rust crate, and installer links to version `1.2.0`.

### Fixed

- Fixed downloading Skill packages or `manifest.json` files larger than 1 MB from GitHub by validating the 40-character Git blob SHA and falling back to the Git Blobs API when the Contents API returns `encoding: "none"`.

## [1.1.1] - 2026-11-17

### Added

- Added a dedicated About page alongside Sync and Settings, with application details, project links, and GitHub stable release checks.
- Added a green update indicator in the About navigation entry, release notes, download progress, signature verification, installation confirmation, and restart controls.
- Added signed updater packages and a complete multi-platform update manifest to the GitHub release workflow.

### Changed

- Moved software information out of Settings into the About page and added English and Simplified Chinese update messages.
- Publish releases only after Windows x64 and macOS Apple Silicon builds complete.
- Updated application, website, Rust crate, and installer links to version `1.1.1`.

## [1.1.0] - 2026-11-17

### Changed

- Reworked Sync into a grouped change list with inline conflict and delete decisions, hash details, collapsed synced items, and a persistent apply summary.
- Reorganized Settings into section navigation and setting rows, with MiB inputs, cache usage, and a separate GitHub disconnect danger zone.
- Rebuilt first-run onboarding as a six-step guided setup with an embedded welcome page.
- Updated the bilingual README demos and the website videos and copy to reflect the redesigned interface.
- Updated application, website, Rust crate, and installer links to version `1.1.0`.

## [1.0.1] - 2026-08-21

### Added

- Added skill-pack caching with fingerprint validation, cache statistics, deterministic LRU eviction, and a clear-cache action.
- Added operation-scoped progress reporting across scanning, packing, downloads, local changes, remote commits, recovery, and completion states.
- Added progress feedback and cache management controls to the Sync and Settings pages in English and Simplified Chinese.
- Added a bilingual GitHub Pages homepage with SEO metadata, sitemap, and direct installer links.

### Changed

- Preview planning and apply-time re-planning now reuse compatible skill-pack cache entries while validating the bytes uploaded to GitHub.
- Updated application, website, Rust crate, documentation, and installer links to version `1.0.1`.

## [1.0.0] - 2026-07-11

- Initial public release.
