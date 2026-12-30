<p align="center">
  <img src="src-tauri/icons/icon.png" width="128" alt="Skill Sync logo" />
</p>

<h1 align="center">Skill Sync</h1>

<p align="center">
  <strong>Store all AI Skills once in <code>~/.agents/skills</code>, share them with Claude Code / Codex / Cursor / Gemini via directory symlinks, and sync across machines through your private GitHub repo.</strong>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="https://treattrick.github.io/skill-sync/">Official Website</a>
</p>

<p align="center">
  <a href="https://github.com/TreatTrick/skill-sync/releases/latest"><img src="https://img.shields.io/github/v/release/TreatTrick/skill-sync?display_name=tag&amp;sort=semver" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/TreatTrick/skill-sync" alt="License" /></a>
  <a href="https://github.com/TreatTrick/skill-sync/releases/latest"><img src="https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Apple%20Silicon-0078D4" alt="Platform: Windows x64 and Apple Silicon" /></a>
</p>

<p align="center">
  <img src="gif/skillSyncEnglish.gif" alt="Skill Sync v1.2.0 interactive demo" width="840" />
</p>

<p align="center"><sub>End-to-end demo: merge an existing folder into <code>~/.agents/skills</code>, preview changes, resolve a conflict inline, and apply sync (sample data).</sub></p>

## Download (v1.2.0)

| Platform      | Installer                                                                                                                          | Type          |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------- |
| Windows x64   | [Skill.Sync_1.2.0_x64-setup.exe](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_x64-setup.exe) | EXE installer |
| Windows x64   | [Skill.Sync_1.2.0_x64_en-US.msi](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_x64_en-US.msi) | MSI installer |
| Apple Silicon | [Skill.Sync_1.2.0_aarch64.dmg](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_aarch64.dmg)     | macOS DMG     |

> Windows may display a security warning because the current installer is unsigned. See the [Releases page](https://github.com/TreatTrick/skill-sync/releases) for all versions.

## How It Works in One Picture

Stop copying the same Skill folders across three directories and syncing duplicates to the cloud. **Keep one source of truth in `~/.agents/skills`**, link every AI tool to it, and sync the symlink list as lightweight config.

```mermaid
flowchart LR
  C["Claude Code\n~/.claude/skills"] -- "directory symlink" --> A["Global root\n~/.agents/skills"]
  X["Codex / Cursor\nGemini / custom path"] -- "directory symlink" --> A
  A <-- "Three-way hash sync\n(Skills + symlink list)" --> V[("Your private GitHub Vault\nmanifest.json + blobs/")]
  V <-- "Pull & auto-link on new PC" --> B["Another machine\n~/.agents/skills"]
```

## Two Core Workflows

### 1. One Source of Truth, Shared via Symlinks

![Global root and directory symlink management](docs/images/symlinks-en.png)

- **One-click presets**: Add Claude Code, Codex, Cursor, Gemini CLI, Antigravity, Windsurf, or OpenCode in one click—or pick any custom directory.
- **Safe migration for existing folders**: Never overwrites existing Skills blindly. Click **Merge & link** to move files into `~/.agents/skills`, choose how to handle conflicts, and back up skipped/overwritten copies locally.
- **Cross-platform & safe**: Uses `symlink` on macOS/Linux and automatically falls back to Directory Junctions on Windows without admin rights. Removing a config entry only removes the link—never your files.

### 2. Preview Every Change, Resolve Conflicts Inline

![Sync preview with symlink config and inline conflict resolution](docs/images/sync-en.png)

- **Symlink config syncs with your Skills**: On a new computer, Skill Sync downloads your Skills and auto-creates missing symlinks while warning you about existing folders that need manual merging.
- **Three-way content hashing**: Compares `base` / `local` / `remote` SHA-256 content hashes rather than timestamps, with automatic Git Blobs API fallback for files over 1 MB.
- **No silent overwrites**: Resolve conflicts inline (**Keep local / Use remote / Skip**). Deletions default to deferred and trigger a confirmation guard past the configured threshold.

## Get Started in 3 Steps

1. **Authorize & bind a private Vault**: Sign in via GitHub Device Flow, create a **Private** repository, and install the GitHub App on that single repository only.
2. **Link your AI tools**: Open **Settings → Global root & symlinks** and link Claude Code, Codex, Cursor, etc. to `~/.agents/skills`.
3. **Preview & sync**: Open **Sync**, review changes and resolve conflicts inline, then click **Apply Sync**. Repeat on another machine to download and recreate symlinks automatically.

<details>
<summary><strong>Full 7-step setup guide</strong></summary>

1. **Authorize GitHub**: Click **Authorize with GitHub** and complete Device Flow verification in your browser.
2. **Create a Vault repository**: Create a dedicated GitHub repository (choose **Private**).
3. **Install the GitHub App**: Choose **Only select repositories** and grant access to your Vault repository only.
4. **Bind a branch**: Confirm owner, repository, and branch, then click **Bind this Vault**.
5. **Configure symlinks**: Add tools in **Settings → Global root & symlinks**; click **Merge & link** if a directory already contains Skills.
6. **Upload your first commit**: Review the symlink config and pending uploads in **Sync**, then click **Apply Sync**.
7. **Sync on another machine**: Bind the same Vault on your second machine to pull Skills and auto-link missing tool directories.

</details>

## Vault Format & Privacy

- **Vault layout (`schema: 2`)**: Contains only `manifest.json` (Skills index + portable `symlinks` list) and `blobs/sha256/<sha256>.skill.zip` (deduplicated content-addressed archives). Legacy `schema: 1` Vaults are parsed seamlessly.
- **Ignore rules**: Automatically ignores `.system`, `.git`, `node_modules`, `.env`, `.DS_Store`, cache folders, and `.log` files; add custom globs in Settings.
- **Minimal permissions & zero telemetry**: Requests only **Contents: read/write** and **Metadata: read-only**. Credentials live in your OS keyring. No Git CLI, PAT, SSH, SaaS account, or telemetry.
- **Large file support**: Automatically validates the 40-char Git SHA and falls back to the Git Blobs API for files over 1 MB.
- **Recovery-aware apply**: Interrupted applies keep a recovery journal so resuming never blindly repeats finished steps.

## Build from Source

Prerequisites: Node.js 20+, Rust 1.88.0, and [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
git clone https://github.com/TreatTrick/skill-sync.git
cd skill-sync
npm install

npm run tauri dev
npx tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

## Development Checks

```bash
npm run typecheck && npm run format:check && npm run lint && npm run build
npm run rust:fmt:check && npm run rust:clippy && npm run rust:test
```

## License

[MIT](LICENSE) © TreatTrick
