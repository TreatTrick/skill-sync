import { z } from 'zod'

import {
  namespaceSchema,
  recoveryInfoSchema,
  symlinkTargetSchema,
} from '@/shared/schemas'

const symlinkSyncStatusSchema = z.enum([
  'synced',
  'local_update',
  'remote_update',
  'conflict',
])

const symlinkSyncActionSchema = z.enum([
  'upload_local',
  'apply_remote',
  'merge_both',
  'skip',
])

export type SymlinkSyncAction = z.infer<typeof symlinkSyncActionSchema>

const symlinkSyncPlanSchema = z.object({
  status: symlinkSyncStatusSchema,
  local: z.array(symlinkTargetSchema),
  remote: z.array(symlinkTargetSchema),
  base: z.array(symlinkTargetSchema).nullable(),
  added_locally: z.array(z.string()),
  removed_locally: z.array(z.string()),
  added_remotely: z.array(z.string()),
  removed_remotely: z.array(z.string()),
  needs_base_adoption: z.boolean(),
})

export type SymlinkSyncPlan = z.infer<typeof symlinkSyncPlanSchema>

const syncStatusSchema = z.enum([
  'synced',
  'local_update',
  'remote_update',
  'local_deleted',
  'remote_deleted',
  'both_deleted',
  'conflict',
  'blocked',
  'unknown',
])

export type SyncStatus = z.infer<typeof syncStatusSchema>

const conflictReasonSchema = z.enum([
  'same_name_first_seen',
  'both_changed',
  'local_deleted_remote_changed',
  'remote_deleted_local_changed',
])

export type ConflictReason = z.infer<typeof conflictReasonSchema>

const deleteDirectionSchema = z.enum(['delete_local', 'delete_remote'])

const syncDecisionSchema = z.enum([
  'keep_local',
  'use_remote',
  'delete_remote',
  'restore_remote',
  'accept_delete',
  'skip',
])

export type SyncDecision = z.infer<typeof syncDecisionSchema>

// Shared shape between plan entries and conflict entries (11 common fields).
// conflict_reason differs (nullable vs required), so it is added per-schema.
const skillEntryBaseSchema = z.object({
  skill_id: z.string(),
  name: z.string(),
  namespace: namespaceSchema,
  folder_name: z.string(),
  relative_dir: z.string().nullable(),
  local_hash: z.string().nullable(),
  remote_hash: z.string().nullable(),
  base_hash: z.string().nullable(),
  local_path: z.string().nullable(),
  remote_blob: z.string().nullable(),
  warnings: z.array(z.string()),
})

const syncSkillEntrySchema = skillEntryBaseSchema.extend({
  action_id: z.string(),
  status: syncStatusSchema,
  conflict_reason: conflictReasonSchema.nullable(),
  delete_direction: deleteDirectionSchema.nullable(),
  blocked_reason: z.string().nullable(),
})

export type SyncSkillEntry = z.infer<typeof syncSkillEntrySchema>

const conflictSchema = skillEntryBaseSchema.extend({
  conflict_reason: conflictReasonSchema,
})

export type Conflict = z.infer<typeof conflictSchema>

const blockedSkillSchema = z.object({
  skill_id: z.string(),
  name: z.string(),
  namespace: namespaceSchema,
  folder_name: z.string(),
  reason: z.string(),
})

const commitSummarySchema = z.object({
  uploads: z.number().int().nonnegative(),
  downloads: z.number().int().nonnegative(),
  delete_remote: z.number().int().nonnegative(),
  delete_local: z.number().int().nonnegative(),
  local_state_updates: z.number().int().nonnegative(),
})

const baseAdoptionSchema = z.object({
  skill_id: z.string(),
  hash: z.string(),
})

export const syncPlanSchema = z.object({
  entries: z.array(syncSkillEntrySchema),
  uploads: z.array(z.string()),
  downloads: z.array(z.string()),
  delete_remote: z.array(z.string()),
  delete_local: z.array(z.string()),
  conflicts: z.array(conflictSchema),
  blocked: z.array(blockedSkillSchema),
  warnings: z.array(z.string()),
  delete_guard_tripped: z.boolean(),
  expected_remote_commit: z.string(),
  plan_fingerprint: z.string(),
  base_adoptions: z.array(baseAdoptionSchema),
  base_removals: z.array(z.string()),
  will_create_commit: z.boolean(),
  commit_summary: commitSummarySchema,
  symlink_plan: symlinkSyncPlanSchema,
})

export type SyncPlan = z.infer<typeof syncPlanSchema>

const applyResultSchema = z.object({
  applied: z.array(z.string()),
  state_updated: z.array(z.string()),
  warnings: z.array(z.string()),
  remote_commit: z.string().nullable(),
})

export const applySyncRequestSchema = z.object({
  expected_remote_commit: z.string(),
  plan_fingerprint: z.string(),
  selected_action_ids: z.array(z.string()),
  decisions: z.record(z.string(), syncDecisionSchema),
  delete_guard_ack: z.boolean(),
  symlink_action: symlinkSyncActionSchema.optional(),
})

export type ApplySyncRequest = z.infer<typeof applySyncRequestSchema>

export const applySyncResponseSchema = z.discriminatedUnion('status', [
  z.object({ status: z.literal('applied'), result: applyResultSchema }),
  z.object({
    status: z.literal('plan_changed'),
    reason: z.enum(['remote_changed', 'plan_changed']),
    latest_plan: syncPlanSchema,
  }),
  z.object({
    status: z.literal('recovery_required'),
    recovery: recoveryInfoSchema,
  }),
])

export type ApplySyncResponse = z.infer<typeof applySyncResponseSchema>
