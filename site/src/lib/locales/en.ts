export const en: Record<string, string> = {
  'brand.name': 'Skill Sync',

  'nav.github': 'GitHub',
  'nav.releases': 'Releases',

  'hero.badge': 'v1.2.0 · Single Global Root + Directory Symlinks',
  'hero.title':
    'Keep every AI Skill once, share via symlinks, sync across machines.',
  'hero.subtitle':
    'Store all Skills in ~/.agents/skills, link every AI tool to it with directory symlinks, and sync safely through your own private GitHub repository.',
  'hero.cta.download': 'Download v1.2.0',
  'hero.cta.github': 'View on GitHub',
  'hero.platforms':
    'Windows x64 · Apple Silicon · Open source · Zero telemetry',
  'hero.toolsLabel': 'One-click symlink presets for',

  'showcase.aria': 'Skill Sync v1.2.0 demo video',
  'showcase.caption':
    'Full flow: merge an existing folder into ~/.agents/skills, preview changes, resolve a conflict inline, and apply sync (sample data).',

  'visual.title': 'See How It Works in Seconds',
  'visual.subtitle':
    'No more copy-pasting Skills between tool directories or storing duplicate copies in the cloud.',
  'visual.symlinks.badge': 'Workflow 1 · Symlink Management',
  'visual.symlinks.title': 'One real folder, shared by every tool',
  'visual.symlinks.desc':
    'Every Skill lives once inside ~/.agents/skills while Claude Code, Codex, Cursor, and custom paths point to it via directory symlinks.',
  'visual.symlinks.b1':
    '7 built-in tool presets plus a native folder picker for any custom directory.',
  'visual.symlinks.b2':
    'Merge & link moves existing Skills safely and backs up conflicting copies locally.',
  'visual.symlinks.b3':
    'Automatic Directory Junction fallback on Windows without admin rights; safe unlink never deletes files.',
  'visual.symlinks.alt':
    'Skill Sync global root and directory symlink management screenshot',

  'visual.sync.badge': 'Workflow 2 · Sync Preview',
  'visual.sync.title': 'Preview every change, resolve conflicts inline',
  'visual.sync.desc':
    'Your symlink list syncs as lightweight config alongside your Skills. Connect a new machine to pull Skills and recreate missing symlinks automatically.',
  'visual.sync.b1':
    'Grouped by conflicts, deletions, uploads, and downloads with a clear commit summary bar.',
  'visual.sync.b2':
    'Three-way base / local / remote SHA-256 hashing with >1 MB Git Blobs API fallback.',
  'visual.sync.b3':
    'Inline conflict choices (Keep local / Use remote / Skip) and deferred deletes with guardrails.',
  'visual.sync.alt':
    'Skill Sync preview page with symlink config and inline conflict resolution screenshot',

  'features.title': 'Why Skill Sync',
  'features.subtitle':
    'Scanning, symlink management, three-way comparison, and apply all run locally—with no third-party server.',
  'features.localfirst.title': 'One copy, symlinked everywhere',
  'features.localfirst.desc':
    'Maintain only ~/.agents/skills. Reserved folders like .system are ignored automatically, eliminating duplicate cloud copies.',
  'features.preview.title': 'Safe migration & backups',
  'features.preview.desc':
    'Existing folders trigger a guided Merge & link flow with explicit conflict choices and automatic local backups.',
  'features.conflicts.title': 'Preview first, decide inline',
  'features.conflicts.desc':
    'Three-way content hashing detects real edits without relying on timestamps. Resolve conflicts directly in each row.',
  'features.nogit.title': 'Private Vault, no Git / PAT / SSH',
  'features.nogit.desc':
    'GitHub App Device Flow scoped to a single repository. Credentials stay in the OS keyring—no SaaS and no telemetry.',

  'how.title': 'Get Started in 3 Steps',
  'how.step1.title': 'Connect a private Vault repo',
  'how.step1.desc':
    'Authorize in your browser via Device Flow, create a private repo, and grant Skill Sync access to that repo only.',
  'how.step2.title': 'Link your AI tool directories',
  'how.step2.desc':
    'Open Settings and link Claude Code, Codex, Cursor, or custom directories to ~/.agents/skills in one click.',
  'how.step3.title': 'Preview & sync everywhere',
  'how.step3.desc':
    'Review changes and symlink config, resolve conflicts, and apply. Repeat on another machine to auto-restore links.',

  'download.title': 'Download',
  'download.subtitle':
    'Installers for the latest 1.2.0 release, direct from GitHub.',
  'download.platform': 'Platform',
  'download.type': 'Type',
  'download.file': 'Download',
  'download.winExe': 'Windows x64',
  'download.winMsi': 'Windows x64',
  'download.mac': 'Apple Silicon',
  'download.typeExe': 'EXE installer',
  'download.typeMsi': 'MSI installer',
  'download.typeDmg': 'macOS DMG',
  'download.note':
    'Windows may show a security warning because the installer is unsigned. See the releases page for other builds.',
  'download.more': 'All releases',

  'footer.tagline': 'Store every AI Skill once and sync across machines.',
  'footer.license': 'MIT © 2026 TreatTrick',

  'page.title': 'Skill Sync - One Source of Truth for All Your AI Skills',
  'a11y.theme': 'Toggle theme',
  'a11y.language': 'Switch language',
}
