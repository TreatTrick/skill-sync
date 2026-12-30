import { invokeCmd } from '@/shared/lib'
import {
  appConfigSchema,
  cacheStatsSchema,
  symlinkBackupStatsSchema,
  symlinkBatchApplyResponseSchema,
  symlinkMutationResponseSchema,
  symlinkOverviewSchema,
  type AppConfig,
  type CacheStats,
  type MergeConflictPolicy,
  type SymlinkBackupStats,
  type SymlinkBatchApplyResponse,
  type SymlinkMutationResponse,
  type SymlinkOverview,
} from '@/shared/schemas'

export const saveConfig = async (config: AppConfig): Promise<void> => {
  const parsed = appConfigSchema.parse(config)
  await invokeCmd('save_config', { config: parsed })
}

export const disconnectGithub = async (
  expectedRepositoryId: number,
): Promise<void> => {
  await invokeCmd('disconnect_github', {
    expectedRepositoryId,
  })
}

export const getCacheStats = async (): Promise<CacheStats> =>
  cacheStatsSchema.parse(await invokeCmd<unknown>('get_cache_stats'))

export const clearSkillPackCache = async (): Promise<void> => {
  await invokeCmd('clear_skill_pack_cache')
}

export const addSymlinkTarget = async (args: {
  path: string
  label?: string | null
  applyNow: boolean
  conflictPolicy?: MergeConflictPolicy
}): Promise<SymlinkMutationResponse> =>
  symlinkMutationResponseSchema.parse(
    await invokeCmd<unknown>('add_symlink_target', {
      path: args.path,
      label: args.label ?? null,
      applyNow: args.applyNow,
      conflictPolicy: args.conflictPolicy ?? null,
    }),
  )

export const applySymlinkTarget = async (args: {
  path: string
  conflictPolicy?: MergeConflictPolicy
}): Promise<SymlinkMutationResponse> =>
  symlinkMutationResponseSchema.parse(
    await invokeCmd<unknown>('apply_symlink_target', {
      path: args.path,
      conflictPolicy: args.conflictPolicy ?? null,
    }),
  )

export const applyAllSymlinks = async (
  conflictPolicy?: MergeConflictPolicy,
): Promise<SymlinkBatchApplyResponse> =>
  symlinkBatchApplyResponseSchema.parse(
    await invokeCmd<unknown>('apply_all_symlinks', {
      conflictPolicy: conflictPolicy ?? null,
    }),
  )

export const removeSymlinkTarget = async (args: {
  path: string
  unlinkLocal: boolean
}): Promise<SymlinkOverview> =>
  symlinkOverviewSchema.parse(
    await invokeCmd<unknown>('remove_symlink_target', {
      path: args.path,
      unlinkLocal: args.unlinkLocal,
    }),
  )

export const getSymlinkBackupStats = async (): Promise<SymlinkBackupStats> =>
  symlinkBackupStatsSchema.parse(
    await invokeCmd<unknown>('get_symlink_backup_stats'),
  )

export const clearSymlinkBackups = async (): Promise<SymlinkBackupStats> =>
  symlinkBackupStatsSchema.parse(
    await invokeCmd<unknown>('clear_symlink_backups'),
  )

export const pickSymlinkDirectory = async (): Promise<string | null> => {
  const result = await invokeCmd<unknown>('pick_symlink_directory')
  return typeof result === 'string' && result.trim().length > 0 ? result : null
}
