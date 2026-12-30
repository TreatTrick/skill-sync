<script lang="ts">
  import { ArrowDownToLine, ArrowUpFromLine, Check, Link2, TriangleAlert } from '@lucide/svelte'

  import { t } from '@/shared/i18n'
  import { cn } from '@/shared/lib'
  import { Checkbox } from '@/shared/ui'
  import type { SymlinkSyncAction, SymlinkSyncPlan } from '../schemas/syncPlan'

  interface Props {
    plan: SymlinkSyncPlan
    action: SymlinkSyncAction | undefined
    onAction: (action: SymlinkSyncAction | undefined) => void
  }

  let { plan, action, onAction }: Props = $props()

  const isConflict = $derived(plan.status === 'conflict')
  const isLocal = $derived(plan.status === 'local_update')
  const isRemote = $derived(plan.status === 'remote_update')
  const selected = $derived(
    isLocal ? action === 'upload_local' : isRemote ? action === 'apply_remote' : false,
  )
  const conflictOptions = [
    { value: 'upload_local', label: 'sync.symlinks.keepLocal', tone: 'up' },
    { value: 'apply_remote', label: 'sync.symlinks.useRemote', tone: 'down' },
    { value: 'merge_both', label: 'sync.symlinks.mergeBoth', tone: 'up' },
    { value: 'skip', label: 'sync.symlinks.skip', tone: undefined },
  ] as const
</script>

{#if plan.status !== 'synced'}
  <section class={isConflict ? 'g-conflict' : isLocal ? 'g-up' : 'g-down'}>
    <div class="group-head">
      <span class="lead">
        {#if isConflict}
          <TriangleAlert class="ic" />
        {:else}
          <Link2 class="ic" />
        {/if}
      </span>
      <h2>{t('sync.symlinks.title')}</h2>
      <span class="hint">{t('sync.symlinks.groupHint')}</span>
    </div>
    <div class="rows">
      <article class={cn('row', action === 'skip' && 'dim')}>
        <div class="row-main">
          <span class="lead">
            {#if !isConflict}
              <Checkbox
                aria-label={t('sync.symlinks.title')}
                checked={selected}
                class="row-check"
                onCheckedChange={(checked) => {
                  if (isLocal) onAction(checked === true ? 'upload_local' : undefined)
                  else if (isRemote) onAction(checked === true ? 'apply_remote' : undefined)
                }}
              />
            {:else if action && action !== 'skip'}
              <span class="ok"><Check class="ic" /></span>
            {:else if !action}
              <span class="pend" title={t('sync.undecidedConflict')}></span>
            {:else}
              <span class="skip" title={t('sync.skip')}></span>
            {/if}
          </span>
          <div class="ident">
            <span class="name">{t('sync.symlinks.title')}</span>
            <span class="ns">
              {t('sync.symlinks.localCount', { count: plan.local.length })} · {t('sync.symlinks.remoteCount', { count: plan.remote.length })}
            </span>
          </div>
          <div class={cn('what', isLocal ? 'up' : isRemote ? 'down' : !action ? 'warn' : action === 'skip' ? 'off' : 'up')}>
            {#if isLocal}
              <ArrowUpFromLine class="ic" />
              <span>{t('sync.symlinks.uploadAction')}</span>
            {:else if isRemote}
              <ArrowDownToLine class="ic" />
              <span>{t('sync.symlinks.applyAction')}</span>
            {:else}
              <span>{t('sync.symlinks.conflict')}</span>
            {/if}
          </div>
          <div class="act">
            {#if isConflict}
              <div aria-label={t('sync.symlinks.title')} class="seg" role="group">
                {#each conflictOptions as opt (opt.value)}
                  <button
                    aria-pressed={action === opt.value}
                    data-tone={opt.tone}
                    onclick={() => onAction(action === opt.value ? undefined : opt.value)}
                    type="button"
                  >
                    {t(opt.label)}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </div>
        <div class="grid gap-1 border-t border-border px-4 py-2.5 text-xs text-muted-foreground">
          {#if plan.added_locally.length > 0 || plan.removed_locally.length > 0}
            <div class="flex flex-wrap items-center gap-2">
              <span class="font-medium text-foreground">{t('sync.hashLabels.local')}:</span>
              {#each plan.added_locally as path (`local-add-${path}`)}
                <code class="text-success">+{path}</code>
              {/each}
              {#each plan.removed_locally as path (`local-rem-${path}`)}
                <code class="text-destructive">-{path}</code>
              {/each}
            </div>
          {/if}
          {#if plan.added_remotely.length > 0 || plan.removed_remotely.length > 0}
            <div class="flex flex-wrap items-center gap-2">
              <span class="font-medium text-foreground">{t('sync.hashLabels.remote')}:</span>
              {#each plan.added_remotely as path (`remote-add-${path}`)}
                <code class="text-success">+{path}</code>
              {/each}
              {#each plan.removed_remotely as path (`remote-rem-${path}`)}
                <code class="text-destructive">-{path}</code>
              {/each}
            </div>
          {/if}
        </div>
      </article>
    </div>
  </section>
{/if}
