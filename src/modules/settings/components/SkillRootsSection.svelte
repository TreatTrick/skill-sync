<script lang="ts">
  import {
    AlertTriangle,
    Check,
    Copy,
    ExternalLink,
    FolderOpen,
    Link2,
    Plus,
    RefreshCw,
    Trash2,
    Wrench,
  } from '@lucide/svelte'

  import { t } from '@/shared/i18n'
  import { errorMessage } from '@/shared/lib'
  import type {
    ApplySymlinkResult,
    MergeConflictPolicy,
    SymlinkBackupStats,
    SymlinkEntryStatus,
    SymlinkOverview,
  } from '@/shared/schemas'
  import {
    Button,
    Checkbox,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Input,
    Skeleton,
    toast,
  } from '@/shared/ui'

  import {
    addSymlinkTarget,
    applyAllSymlinks,
    applySymlinkTarget,
    pickSymlinkDirectory,
    removeSymlinkTarget,
  } from '../api/configApi'

  interface Props {
    isLoading: boolean
    overview: SymlinkOverview | undefined
    backups: SymlinkBackupStats | undefined
    backupsLoading: boolean
    clearBackupsPending: boolean
    onChanged: () => void | Promise<void>
    onClearBackups: () => void
    onOpenPath: (path: string) => void
    onCopyPath: (path: string) => void
  }

  let {
    isLoading,
    overview,
    backups,
    backupsLoading,
    clearBackupsPending,
    onChanged,
    onClearBackups,
    onOpenPath,
    onCopyPath,
  }: Props = $props()

  const PRESETS = [
    { labelKey: 'settings.symlinks.presets.claudeCode', path: '~/.claude/skills' },
    { labelKey: 'settings.symlinks.presets.codex', path: '~/.codex/skills' },
    { labelKey: 'settings.symlinks.presets.cursor', path: '~/.cursor/skills' },
    { labelKey: 'settings.symlinks.presets.geminiCli', path: '~/.gemini/skills' },
    { labelKey: 'settings.symlinks.presets.antigravity', path: '~/.gemini/antigravity/skills' },
    { labelKey: 'settings.symlinks.presets.windsurf', path: '~/.codeium/windsurf/skills' },
    { labelKey: 'settings.symlinks.presets.opencode', path: '~/.config/opencode/skills' },
  ] as const

  const MAX_PREVIEW_CONFLICTS = 5

  let customPath = $state('')
  let customLabel = $state('')
  let busy = $state(false)
  let migrateTarget = $state<SymlinkEntryStatus | null>(null)
  let migrateDialogOpen = $state(false)
  let migratePolicy = $state<MergeConflictPolicy>('skip_existing')
  let conflictsExpanded = $state(false)
  let removeTarget = $state<SymlinkEntryStatus | null>(null)
  let removeDialogOpen = $state(false)
  let unlinkLocal = $state(true)
  let clearBackupsDialogOpen = $state(false)

  const formatBytes = (value: number): string => {
    if (value >= 1024 * 1024 * 1024) return `${(value / 1024 / 1024 / 1024).toFixed(1)} GiB`
    if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(1)} MiB`
    if (value >= 1024) return `${Math.round(value / 1024)} KiB`
    return `${value} B`
  }

  const confirmClearBackups = (): void => {
    clearBackupsDialogOpen = false
    onClearBackups()
  }

  const configuredKeys = $derived(
    new Set((overview?.links ?? []).map((entry) => entry.path.toLowerCase())),
  )
  const availablePresets = $derived(
    PRESETS.filter((preset) => !configuredKeys.has(preset.path.toLowerCase())),
  )
  const actionableCount = $derived(
    (overview?.links ?? []).filter(
      (entry) => entry.state === 'missing' || entry.state === 'wrong_target',
    ).length,
  )

  const showApplyToast = (result: ApplySymlinkResult): void => {
    if (result.state !== 'linked') {
      toast.error(result.message ?? result.path)
      return
    }
    if (result.skipped_skills.length > 0) {
      toast.success(
        t('settings.symlinks.mergedWithSkipped', {
          migrated: result.migrated_skills.length,
          skipped: result.skipped_skills.length,
          path: result.path,
        }),
      )
    } else if (result.migrated_skills.length > 0) {
      toast.success(
        t('settings.symlinks.mergedSuccess', {
          migrated: result.migrated_skills.length,
          path: result.path,
        }),
      )
    } else {
      toast.success(t('settings.symlinks.linkedSuccess', { path: result.path }))
    }
    if (result.backup_path) {
      toast.info(t('settings.symlinks.backupSaved', { path: result.backup_path }))
    }
  }

  const handleAdd = async (path: string, label?: string): Promise<void> => {
    const trimmed = path.trim()
    if (!trimmed || busy) return
    busy = true
    try {
      const response = await addSymlinkTarget({
        path: trimmed,
        label: label?.trim() || null,
        applyNow: false,
      })
      const normalizeKey = (value: string): string =>
        value.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()
      const targetKey = normalizeKey(trimmed)
      const added = response.overview.links.find(
        (entry) =>
          normalizeKey(entry.path) === targetKey ||
          normalizeKey(entry.resolved_path) === targetKey,
      )
      if (added && added.state === 'missing') {
        const applied = await applySymlinkTarget({ path: added.path })
        if (applied.apply_result?.state === 'linked') {
          toast.success(t('settings.symlinks.addedLinked', { path: added.path }))
        } else {
          toast.success(t('settings.symlinks.addedMissing', { path: added.path }))
        }
      } else if (added && added.state === 'directory_exists') {
        toast.info(t('settings.symlinks.addedPendingMerge'))
      } else {
        toast.success(t('settings.symlinks.addedMissing', { path: trimmed }))
      }
      if (path === customPath) {
        customPath = ''
        customLabel = ''
      }
      await onChanged()
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      busy = false
    }
  }

  const handleBrowse = async (): Promise<void> => {
    try {
      const selected = await pickSymlinkDirectory()
      if (selected) customPath = selected
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const handleApplyOne = async (
    entry: SymlinkEntryStatus,
    policy?: MergeConflictPolicy,
  ): Promise<void> => {
    if (busy) return
    busy = true
    try {
      const response = await applySymlinkTarget({
        path: entry.path,
        conflictPolicy: policy,
      })
      if (response.apply_result) showApplyToast(response.apply_result)
      await onChanged()
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      busy = false
    }
  }

  const handleApplyAll = async (): Promise<void> => {
    if (busy) return
    busy = true
    try {
      const response = await applyAllSymlinks('abort_on_conflict')
      const ok = response.results.filter((r) => r.state === 'linked').length
      const failed = response.results.length - ok
      if (failed === 0) {
        toast.success(t('settings.symlinks.batchDone', { count: ok }))
      } else {
        toast.info(t('settings.symlinks.batchPartial', { ok, failed }))
      }
      await onChanged()
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      busy = false
    }
  }

  const openMigrateDialog = (entry: SymlinkEntryStatus): void => {
    migrateTarget = entry
    migratePolicy = 'skip_existing'
    conflictsExpanded = false
    migrateDialogOpen = true
  }

  const confirmMigrate = async (): Promise<void> => {
    if (!migrateTarget) return
    const target = migrateTarget
    migrateDialogOpen = false
    await handleApplyOne(target, migratePolicy)
    migrateTarget = null
  }

  const openRemoveDialog = (entry: SymlinkEntryStatus): void => {
    removeTarget = entry
    unlinkLocal = entry.state === 'linked' || entry.state === 'wrong_target'
    removeDialogOpen = true
  }

  const confirmRemove = async (): Promise<void> => {
    if (!removeTarget || busy) return
    busy = true
    const target = removeTarget
    removeDialogOpen = false
    try {
      await removeSymlinkTarget({
        path: target.path,
        unlinkLocal: unlinkLocal && (target.state === 'linked' || target.state === 'wrong_target'),
      })
      toast.success(t('settings.symlinks.removed', { path: target.path }))
      await onChanged()
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      busy = false
      removeTarget = null
    }
  }
</script>

<div class="grid gap-4">
  <div class="srows">
    {#if isLoading}
      <div class="srow"><Skeleton class="h-5 w-48" /></div>
    {:else if overview}
      <div class="srow root">
        <div class="lab">
          <b>{t('settings.symlinks.canonicalTitle')}</b>
          <span class="path">{overview.canonical_root}</span>
        </div>
        <div class="ctl">
          <span class="tag" class:ok={overview.canonical_root_exists && overview.canonical_root_readable}>
            {overview.canonical_root_exists
              ? overview.canonical_root_readable
                ? t('common.status.ready')
                : t('settings.rootUnreadable')
              : t('settings.rootNotFound')}
          </span>
          <Button class="btn sm" onclick={() => onOpenPath(overview.canonical_root)} variant="outline">
            <ExternalLink class="size-3.5" />{t('common.actions.open')}
          </Button>
          <Button
            aria-label={t('settings.copyPath')}
            class="btn sm ghost icon"
            onclick={() => onCopyPath(overview.canonical_root)}
            title={t('settings.copyPath')}
            variant="ghost"
          >
            <Copy class="size-3.5" />
          </Button>
        </div>
      </div>
    {/if}
  </div>

  <div class="grid gap-2">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h3 class="text-sm font-semibold text-foreground">{t('settings.symlinks.linksTitle')}</h3>
      {#if actionableCount > 0}
        <Button class="btn sm" disabled={busy} onclick={() => void handleApplyAll()} variant="outline">
          <RefreshCw class="size-3.5" />{t('settings.symlinks.applyAll')}
        </Button>
      {/if}
    </div>

    <div class="srows">
      {#if isLoading}
        {#each Array(2) as _, i (i)}<div class="srow"><Skeleton class="h-5 w-40" /></div>{/each}
      {:else if !overview || overview.links.length === 0}
        <div class="srow">
          <p class="text-sm text-muted-foreground">{t('settings.symlinks.linksEmpty')}</p>
        </div>
      {:else}
        {#each overview.links as entry (entry.path)}
          <div class="srow root">
            <div class="lab">
              <div class="flex flex-wrap items-center gap-2">
                <b>{entry.label ?? entry.path}</b>
                <span class="tag" class:ok={entry.state === 'linked'}>
                  {#if entry.state === 'linked'}
                    <Check class="size-3" />
                  {:else if entry.state === 'directory_exists' || entry.state === 'wrong_target' || entry.state === 'file_conflict' || entry.state === 'invalid'}
                    <AlertTriangle class="size-3" />
                  {/if}
                  {t(`settings.symlinks.state.${entry.state}`)}
                </span>
              </div>
              <span class="path">{entry.path}</span>
              {#if entry.state === 'directory_exists'}
                <small class="text-muted-foreground">
                  {t('settings.symlinks.skillCount', { count: entry.existing_skill_count })}
                  {#if entry.conflict_skill_names.length > 0}
                    · <span class="text-warning">{t('settings.symlinks.conflictCount', { count: entry.conflict_skill_names.length })}</span>
                  {/if}
                </small>
              {:else if entry.state === 'wrong_target' && entry.current_target}
                <small class="text-warning">{t('settings.symlinks.currentTarget', { target: entry.current_target })}</small>
              {:else if entry.error}
                <small class="text-destructive">{entry.error}</small>
              {/if}
            </div>
            <div class="ctl">
              {#if entry.state === 'missing'}
                <Button class="btn sm" disabled={busy} onclick={() => void handleApplyOne(entry)} variant="outline">
                  <Link2 class="size-3.5" />{t('settings.symlinks.createLink')}
                </Button>
              {:else if entry.state === 'wrong_target'}
                <Button class="btn sm" disabled={busy} onclick={() => void handleApplyOne(entry)} variant="outline">
                  <Wrench class="size-3.5" />{t('settings.symlinks.repairLink')}
                </Button>
              {:else if entry.state === 'directory_exists'}
                <Button class="btn sm primary" disabled={busy} onclick={() => openMigrateDialog(entry)}>
                  <Link2 class="size-3.5" />{t('settings.symlinks.mergeAndLink')}
                </Button>
              {/if}
              {#if entry.state === 'linked' || entry.state === 'directory_exists'}
                <Button
                  aria-label={t('common.actions.open')}
                  class="btn sm ghost icon"
                  onclick={() => onOpenPath(entry.resolved_path)}
                  title={t('common.actions.open')}
                  variant="ghost"
                >
                  <ExternalLink class="size-3.5" />
                </Button>
              {/if}
              <Button
                aria-label={t('settings.symlinks.remove')}
                class="btn sm ghost icon"
                disabled={busy}
                onclick={() => openRemoveDialog(entry)}
                title={t('settings.symlinks.remove')}
                variant="ghost"
              >
                <Trash2 class="size-3.5 text-destructive" />
              </Button>
            </div>
          </div>
        {/each}
      {/if}
    </div>
  </div>

  {#if availablePresets.length > 0}
    <div class="grid gap-2">
      <h3 class="text-sm font-semibold text-foreground">{t('settings.symlinks.quickAdd')}</h3>
      <div class="flex flex-wrap gap-2">
        {#each availablePresets as preset (preset.path)}
          <Button
            class="btn sm"
            disabled={busy}
            onclick={() => void handleAdd(preset.path, t(preset.labelKey))}
            variant="outline"
          >
            <Plus class="size-3.5" />{t(preset.labelKey)}
            <span class="mono text-xs text-muted-foreground">{preset.path}</span>
          </Button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="grid gap-2 rounded-lg border border-border bg-surface p-3">
    <h3 class="text-sm font-semibold text-foreground">{t('settings.symlinks.customTitle')}</h3>
    <div class="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_auto]">
      <div class="flex items-center gap-2">
        <Input
          aria-label={t('settings.symlinks.pathPlaceholder')}
          bind:value={customPath}
          placeholder={t('settings.symlinks.pathPlaceholder')}
        />
        <Button class="btn sm shrink-0" disabled={busy} onclick={() => void handleBrowse()} variant="outline">
          <FolderOpen class="size-3.5" />{t('settings.symlinks.browse')}
        </Button>
      </div>
      <Input
        aria-label={t('settings.symlinks.labelPlaceholder')}
        bind:value={customLabel}
        placeholder={t('settings.symlinks.labelPlaceholder')}
      />
      <Button
        class="btn sm primary"
        disabled={busy || customPath.trim().length === 0}
        onclick={() => void handleAdd(customPath, customLabel)}
      >
        <Plus class="size-3.5" />{busy ? t('settings.symlinks.adding') : t('settings.symlinks.add')}
      </Button>
    </div>
  </div>

  <div class="srows">
    <div class="srow root">
      <div class="lab">
        <b>{t('settings.symlinks.backupsTitle')}</b>
        {#if backupsLoading || !backups}
          <small>{t('sync.progress.working')}</small>
        {:else}
          <span class="path">{backups.path}</span>
          <small class="text-muted-foreground">
            {backups.entries > 0
              ? t('settings.symlinks.backupsSummary', {
                  count: backups.entries,
                  size: formatBytes(backups.bytes),
                })
              : t('settings.symlinks.backupsEmpty')}
          </small>
        {/if}
      </div>
      <div class="ctl">
        <Button
          class="btn sm"
          disabled={!backups?.exists}
          onclick={() => backups && onOpenPath(backups.path)}
          variant="outline"
        >
          <ExternalLink class="size-3.5" />{t('settings.symlinks.openBackupDir')}
        </Button>
        <Button
          class="btn sm"
          disabled={busy || clearBackupsPending || backupsLoading || !backups?.entries}
          loading={clearBackupsPending}
          onclick={() => (clearBackupsDialogOpen = true)}
          variant="outline"
        >
          <Trash2 class="size-3.5" />{t('settings.symlinks.clearBackups')}
        </Button>
      </div>
    </div>
  </div>
</div>

<Dialog bind:open={migrateDialogOpen}>
  <DialogContent>
    <DialogHeader>
      <DialogTitle>{t('settings.symlinks.migrateTitle')}</DialogTitle>
      <DialogDescription>
        {t('settings.symlinks.migrateDescription', { path: migrateTarget?.path ?? '' })}
      </DialogDescription>
    </DialogHeader>
    {#if migrateTarget}
      <div class="grid gap-3 text-sm">
        <p class="text-muted-foreground">
          {t('settings.symlinks.migrateSkillCount', { count: migrateTarget.existing_skill_count })}
        </p>
        {#if migrateTarget.conflict_skill_names.length > 0}
          {@const totalConflicts = migrateTarget.conflict_skill_names.length}
          {@const hasExtraConflicts = totalConflicts > MAX_PREVIEW_CONFLICTS}
          {@const visibleConflicts = conflictsExpanded
            ? migrateTarget.conflict_skill_names
            : migrateTarget.conflict_skill_names.slice(0, MAX_PREVIEW_CONFLICTS)}
          <div class="callout">
            <AlertTriangle class="ic" />
            <div class="grid min-w-0 grow gap-2">
              <p>
                {t('settings.symlinks.migrateConflictWarning', {
                  count: totalConflicts,
                })}
              </p>
              {#if conflictsExpanded}
                <div
                  class="max-h-40 overflow-y-auto rounded-md border border-border bg-surface p-2 font-mono text-xs text-foreground"
                >
                  {visibleConflicts.join(', ')}
                </div>
              {:else}
                <p class="font-mono text-xs text-muted-foreground">
                  {visibleConflicts.join(', ')}{#if hasExtraConflicts}
                    · {t('settings.symlinks.migrateConflictMore', {
                      count: totalConflicts - MAX_PREVIEW_CONFLICTS,
                    })}
                  {/if}
                </p>
              {/if}
              {#if hasExtraConflicts}
                <div>
                  <Button
                    class="btn sm ghost"
                    onclick={() => (conflictsExpanded = !conflictsExpanded)}
                    type="button"
                    variant="ghost"
                  >
                    {conflictsExpanded
                      ? t('settings.symlinks.collapseConflicts')
                      : t('settings.symlinks.showAllConflicts', {
                          count: totalConflicts,
                        })}
                  </Button>
                </div>
              {/if}
            </div>
          </div>
          <div class="grid gap-2">
            <label class="flex items-start gap-2 rounded-md border border-border p-2.5">
              <input
                checked={migratePolicy === 'skip_existing'}
                name="migrate-policy"
                onchange={() => (migratePolicy = 'skip_existing')}
                type="radio"
                value="skip_existing"
              />
              <span>{t('settings.symlinks.policySkip', { path: migrateTarget.path })}</span>
            </label>
            <label class="flex items-start gap-2 rounded-md border border-border p-2.5">
              <input
                checked={migratePolicy === 'overwrite_target'}
                name="migrate-policy"
                onchange={() => (migratePolicy = 'overwrite_target')}
                type="radio"
                value="overwrite_target"
              />
              <span>{t('settings.symlinks.policyOverwrite', { path: migrateTarget.path })}</span>
            </label>
          </div>
        {/if}
      </div>
    {/if}
    <DialogFooter>
      <Button onclick={() => (migrateDialogOpen = false)} variant="outline">
        {t('common.actions.cancel')}
      </Button>
      <Button disabled={busy} onclick={() => void confirmMigrate()}>
        {t('settings.symlinks.confirmMigrate')}
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>

<Dialog bind:open={removeDialogOpen}>
  <DialogContent>
    <DialogHeader>
      <DialogTitle>{t('settings.symlinks.removeTitle')}</DialogTitle>
      <DialogDescription>
        {t('settings.symlinks.removeDescription', { path: removeTarget?.path ?? '' })}
      </DialogDescription>
    </DialogHeader>
    {#if removeTarget}
      <div class="text-sm">
        {#if removeTarget.state === 'linked' || removeTarget.state === 'wrong_target'}
          <label class="flex items-start gap-2">
            <Checkbox
              checked={unlinkLocal}
              onCheckedChange={(checked) => (unlinkLocal = checked === true)}
            />
            <span>{t('settings.symlinks.removeUnlinkCheckbox')}</span>
          </label>
        {:else if removeTarget.state === 'directory_exists'}
          <p class="text-muted-foreground">{t('settings.symlinks.removeDirWarning')}</p>
        {/if}
      </div>
    {/if}
    <DialogFooter>
      <Button onclick={() => (removeDialogOpen = false)} variant="outline">
        {t('common.actions.cancel')}
      </Button>
      <Button disabled={busy} onclick={() => void confirmRemove()} variant="destructive">
        {t('settings.symlinks.confirmRemove')}
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>

<Dialog bind:open={clearBackupsDialogOpen}>
  <DialogContent>
    <DialogHeader>
      <DialogTitle>{t('settings.symlinks.clearBackupsTitle')}</DialogTitle>
      <DialogDescription>
        {t('settings.symlinks.clearBackupsConfirm', {
          count: backups?.entries ?? 0,
          size: formatBytes(backups?.bytes ?? 0),
        })}
      </DialogDescription>
    </DialogHeader>
    <DialogFooter>
      <Button onclick={() => (clearBackupsDialogOpen = false)} variant="outline">
        {t('common.actions.cancel')}
      </Button>
      <Button onclick={confirmClearBackups} variant="destructive">
        {t('settings.symlinks.clearBackups')}
      </Button>
    </DialogFooter>
  </DialogContent>
</Dialog>
