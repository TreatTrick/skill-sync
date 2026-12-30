// 三方比较的 merge_plan、plan fingerprint 与 build_plan 入口：把 base/local/remote
// 按 13 行真值表合并成 SyncPlan，并计算稳定 fingerprint。不含任何持久化副作用。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::config::{AppConfig, LimitsConfig, RemoteConfig};
use crate::detect::{ScanCollision, ScanRootStatus};
use crate::errors::{AppError, Result};
use crate::pack::{PackOptions, PackOutcome, SkillPackInput, SkillPacker};
use crate::portable_path::collision_key;
use crate::progress::ProgressReporter;
use crate::remote_store::RemoteStore;
use crate::skill::{namespace_value, SkillNamespace};
use crate::symlink::{canonicalize_targets, symlink_key, SymlinkTarget};
use crate::sync_state::{RemoteIdentity, SkillSyncState, SyncState};
use crate::vault_manifest::{VaultManifest, VaultSkill};

use super::model::{
    BaseAdoption, BlockedSkill, CommitSummary, Conflict, ConflictReason, DeleteDirection,
    SymlinkSyncPlan, SymlinkSyncStatus, SyncPlan, SyncSkillEntry, SyncStatus,
};

// ---- build_plan / merge_plan ----

/// 已打包的本地 skill 信息（scan + pack 后合并），作为 merge_plan 的 local 输入。
#[derive(Debug, Clone)]
pub(crate) struct LocalSkillInfo {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub folder_name: String,
    pub namespace: SkillNamespace,
    pub relative_dir: String,
    pub source_path: String,
    pub hash: String,
    pub zip_size: u64,
    pub warnings: Vec<String>,
    pub blocked_reason: Option<String>,
}

/// 三方比较的中间结果，包含 SyncSkillEntry 全部字段 + adoption/removal 内部标记。
struct RawEntry {
    skill_id: String,
    name: String,
    namespace: SkillNamespace,
    folder_name: String,
    relative_dir: Option<String>,
    status: SyncStatus,
    local_hash: Option<String>,
    remote_hash: Option<String>,
    base_hash: Option<String>,
    local_path: Option<String>,
    remote_blob: Option<String>,
    conflict_reason: Option<ConflictReason>,
    delete_direction: Option<DeleteDirection>,
    blocked_reason: Option<String>,
    warnings: Vec<String>,
    adoption: Option<String>,
    removal: bool,
}

/// 按 13 行真值表推导单个 skill 的状态与字段。
#[allow(clippy::too_many_arguments)]
fn derive_entry(
    id: &str,
    b: Option<&SkillSyncState>,
    l: Option<&LocalSkillInfo>,
    r: Option<&VaultSkill>,
) -> RawEntry {
    let local_hash = l.and_then(|x| x.blocked_reason.is_none().then(|| x.hash.clone()));
    let remote_hash = r.map(|x| x.hash.clone());
    let base_hash = b.map(|x| x.base_hash.clone());
    let namespace = l
        .map(|x| x.namespace)
        .or(r.map(|x| x.namespace))
        .or(b.map(|x| x.namespace))
        .unwrap_or(SkillNamespace::Agents);
    let folder_name = l
        .map(|x| x.folder_name.clone())
        .or(r.map(|x| x.folder_name.clone()))
        .or(b.map(|x| x.relative_dir.clone()))
        .unwrap_or_default();
    let relative_dir = l
        .map(|l| l.relative_dir.clone())
        .or_else(|| b.map(|b| b.relative_dir.clone()))
        .or_else(|| r.map(|r| r.folder_name.clone()));
    let name = l
        .map(|x| x.name.clone())
        .or(r.map(|x| x.name.clone()))
        .unwrap_or_default();
    let local_path = l.map(|x| x.source_path.clone());
    let remote_blob = r.map(|x| x.blob.clone());

    let (status, conflict_reason, delete_direction, adoption, removal) = match (b, l, r) {
        (None, Some(_), None) => (SyncStatus::LocalUpdate, None, None, None, false),
        (None, None, Some(_)) => (SyncStatus::RemoteUpdate, None, None, None, false),
        (None, Some(l), Some(r)) => {
            if l.hash == r.hash {
                (SyncStatus::Synced, None, None, Some(l.hash.clone()), false)
            } else {
                (
                    SyncStatus::Conflict,
                    Some(ConflictReason::SameNameFirstSeen),
                    None,
                    None,
                    false,
                )
            }
        }
        (Some(b), Some(l), Some(r)) => {
            if l.hash == r.hash {
                let adoption = if b.base_hash != l.hash {
                    Some(l.hash.clone())
                } else {
                    None
                };
                (SyncStatus::Synced, None, None, adoption, false)
            } else if r.hash == b.base_hash {
                (SyncStatus::LocalUpdate, None, None, None, false)
            } else if l.hash == b.base_hash {
                (SyncStatus::RemoteUpdate, None, None, None, false)
            } else {
                (
                    SyncStatus::Conflict,
                    Some(ConflictReason::BothChanged),
                    None,
                    None,
                    false,
                )
            }
        }
        (Some(b), None, Some(r)) => {
            if r.hash == b.base_hash {
                (
                    SyncStatus::LocalDeleted,
                    None,
                    Some(DeleteDirection::DeleteRemote),
                    None,
                    false,
                )
            } else {
                (
                    SyncStatus::Conflict,
                    Some(ConflictReason::LocalDeletedRemoteChanged),
                    Some(DeleteDirection::DeleteRemote),
                    None,
                    false,
                )
            }
        }
        (Some(b), Some(l), None) => {
            if l.hash == b.base_hash {
                (
                    SyncStatus::RemoteDeleted,
                    None,
                    Some(DeleteDirection::DeleteLocal),
                    None,
                    false,
                )
            } else {
                (
                    SyncStatus::Conflict,
                    Some(ConflictReason::RemoteDeletedLocalChanged),
                    Some(DeleteDirection::DeleteLocal),
                    None,
                    false,
                )
            }
        }
        (Some(_), None, None) => (SyncStatus::BothDeleted, None, None, None, true),
        (None, None, None) => unreachable!("skill_id must come from base/local/remote"),
    };

    RawEntry {
        skill_id: id.to_string(),
        name,
        namespace,
        folder_name,
        relative_dir,
        status,
        local_hash,
        remote_hash,
        base_hash,
        local_path,
        remote_blob,
        conflict_reason,
        delete_direction,
        blocked_reason: None,
        warnings: l.map(|x| x.warnings.clone()).unwrap_or_default(),
        adoption,
        removal,
    }
}

/// 由状态推导 action_kind（action_id 前缀）。
pub(crate) fn action_kind_for(status: SyncStatus) -> &'static str {
    match status {
        SyncStatus::LocalUpdate => "upload",
        SyncStatus::RemoteUpdate => "download",
        SyncStatus::LocalDeleted => "delete_remote",
        SyncStatus::RemoteDeleted => "delete_local",
        SyncStatus::Conflict => "conflict",
        SyncStatus::Synced => "synced",
        SyncStatus::BothDeleted => "both_deleted",
        SyncStatus::Blocked => "blocked",
        SyncStatus::Unknown => "unknown",
    }
}

/// 校验 action_id 全计划唯一，重复返回 `Blocked`。
fn ensure_unique_action_ids(entries: &[SyncSkillEntry]) -> Result<()> {
    let mut seen: HashSet<&str> = HashSet::new();
    for e in entries {
        if !seen.insert(e.action_id.as_str()) {
            return Err(AppError::Blocked(format!(
                "duplicate action_id: {}",
                e.action_id
            )));
        }
    }
    Ok(())
}

fn collision_entry(id: &str, collision: &ScanCollision) -> RawEntry {
    let index = collision
        .skill_ids
        .iter()
        .position(|skill_id| skill_id == id);
    let folder_name = index
        .and_then(|i| collision.paths.get(i))
        .and_then(|path| path.rsplit(['/', '\\']).next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| collision.collision_key.clone());
    let name = id
        .split_once(':')
        .map(|(_, name)| name.to_string())
        .unwrap_or_else(|| id.to_string());

    RawEntry {
        skill_id: id.to_string(),
        name,
        namespace: collision.namespace,
        folder_name: folder_name.clone(),
        relative_dir: Some(folder_name),
        status: SyncStatus::Blocked,
        local_hash: None,
        remote_hash: None,
        base_hash: None,
        local_path: index.and_then(|i| collision.paths.get(i).cloned()),
        remote_blob: None,
        conflict_reason: None,
        delete_direction: None,
        blocked_reason: Some("scan collision".into()),
        warnings: Vec::new(),
        adoption: None,
        removal: false,
    }
}

fn namespace_matches_id(id: &str, namespace: SkillNamespace) -> bool {
    id.split_once(':')
        .is_some_and(|(prefix, name)| !name.is_empty() && prefix == namespace_value(namespace))
}

/// 计算软链接配置列表的三方比对计划（纯函数）。
pub(crate) fn derive_symlink_plan(
    base: Option<&[SymlinkTarget]>,
    local: &[SymlinkTarget],
    remote: &[SymlinkTarget],
) -> SymlinkSyncPlan {
    let local_c = canonicalize_targets(local);
    let remote_c = canonicalize_targets(remote);
    let base_c = base.map(canonicalize_targets);

    let local_keys: BTreeSet<String> = local_c.iter().map(|t| symlink_key(&t.path)).collect();
    let remote_keys: BTreeSet<String> = remote_c.iter().map(|t| symlink_key(&t.path)).collect();
    let base_keys: BTreeSet<String> = base_c
        .as_ref()
        .map(|items| items.iter().map(|t| symlink_key(&t.path)).collect())
        .unwrap_or_default();

    let added_locally = local_c
        .iter()
        .filter(|t| !base_keys.contains(&symlink_key(&t.path)))
        .map(|t| t.path.clone())
        .collect();
    let removed_locally = base_c
        .as_ref()
        .map(|items| {
            items
                .iter()
                .filter(|t| !local_keys.contains(&symlink_key(&t.path)))
                .map(|t| t.path.clone())
                .collect()
        })
        .unwrap_or_default();
    let added_remotely = remote_c
        .iter()
        .filter(|t| !base_keys.contains(&symlink_key(&t.path)))
        .map(|t| t.path.clone())
        .collect();
    let removed_remotely = base_c
        .as_ref()
        .map(|items| {
            items
                .iter()
                .filter(|t| !remote_keys.contains(&symlink_key(&t.path)))
                .map(|t| t.path.clone())
                .collect()
        })
        .unwrap_or_default();

    let (status, needs_base_adoption) = if local_c == remote_c {
        let adopt = match base_c.as_ref() {
            Some(b) => *b != local_c,
            None => !local_c.is_empty(),
        };
        (SymlinkSyncStatus::Synced, adopt)
    } else if let Some(b) = base_c.as_ref() {
        if remote_c == *b {
            (SymlinkSyncStatus::LocalUpdate, false)
        } else if local_c == *b {
            (SymlinkSyncStatus::RemoteUpdate, false)
        } else {
            (SymlinkSyncStatus::Conflict, false)
        }
    } else if local_c.is_empty() {
        (SymlinkSyncStatus::RemoteUpdate, false)
    } else if remote_c.is_empty() {
        (SymlinkSyncStatus::LocalUpdate, false)
    } else {
        (SymlinkSyncStatus::Conflict, false)
    };

    SymlinkSyncPlan {
        status,
        local: local_c,
        remote: remote_c,
        base: base_c,
        added_locally,
        removed_locally,
        added_remotely,
        removed_remotely,
        needs_base_adoption,
    }
}

/// 把 base/local/remote 三方按 13 行真值表合并成 SyncPlan。纯函数，不含 IO，
/// 供 build_plan 与测试直接调用。不写本地、不上传、不下载、不删除。
#[allow(clippy::too_many_arguments)]
pub(crate) fn merge_plan(
    base: &BTreeMap<String, SkillSyncState>,
    local: &[LocalSkillInfo],
    remote: &VaultManifest,
    scan_roots: &[ScanRootStatus],
    scan_collisions: &[ScanCollision],
    limits: &LimitsConfig,
    expected_remote_commit: &str,
    base_symlinks: Option<&[SymlinkTarget]>,
    local_symlinks: &[SymlinkTarget],
) -> Result<SyncPlan> {
    let mut local_ids = HashSet::new();
    for skill in local {
        if !local_ids.insert(skill.skill_id.as_str()) {
            return Err(AppError::Blocked(format!(
                "duplicate local skill_id: {}",
                skill.skill_id
            )));
        }
    }

    let local_map: HashMap<&str, &LocalSkillInfo> =
        local.iter().map(|l| (l.skill_id.as_str(), l)).collect();

    let mut identity_blocked_ids = HashSet::new();
    for (id, state) in base {
        if !namespace_matches_id(id, state.namespace) {
            identity_blocked_ids.insert(id.clone());
        }
    }
    for skill in local {
        if !namespace_matches_id(&skill.skill_id, skill.namespace) {
            identity_blocked_ids.insert(skill.skill_id.clone());
        }
    }
    for (id, skill) in &remote.skills {
        if id != &skill.id || !namespace_matches_id(id, skill.namespace) {
            identity_blocked_ids.insert(id.clone());
        }
    }

    // 全集 skill_id（base ∪ local ∪ remote ∪ scan_collision）
    let mut all_ids: BTreeSet<String> = base.keys().cloned().collect();
    for l in local {
        all_ids.insert(l.skill_id.clone());
    }
    for k in remote.skills.keys() {
        all_ids.insert(k.clone());
    }
    for c in scan_collisions {
        for id in &c.skill_ids {
            all_ids.insert(id.clone());
        }
    }

    let scan_collision_ids: HashSet<String> = scan_collisions
        .iter()
        .flat_map(|c| c.skill_ids.iter().cloned())
        .collect();

    // 推导原始 entry
    let mut raw: Vec<RawEntry> = Vec::new();
    for id in &all_ids {
        let b = base.get(id);
        let l = local_map.get(id.as_str()).copied();
        let r = remote.skills.get(id);
        if b.is_none() && l.is_none() && r.is_none() {
            if let Some(collision) = scan_collisions
                .iter()
                .find(|collision| collision.skill_ids.iter().any(|skill_id| skill_id == id))
            {
                raw.push(collision_entry(id, collision));
            }
        } else {
            raw.push(derive_entry(id, b, l, r));
        }
    }

    // pack、identity 与 scan collision 都不能进入三方动作。
    for e in raw.iter_mut() {
        if let Some(local) = local_map.get(e.skill_id.as_str()) {
            if let Some(reason) = &local.blocked_reason {
                block_entry(e, reason);
            }
        }
        if identity_blocked_ids.contains(&e.skill_id) {
            block_entry(e, "skill identity namespace mismatch");
        }
        if scan_collision_ids.contains(&e.skill_id) {
            block_entry(e, "scan collision");
        }
    }

    // 远端 entry manifest size 超限 -> Blocked（不 fetch blob）
    for e in raw.iter_mut() {
        if let Some(r) = remote.skills.get(&e.skill_id) {
            if r.size > limits.max_skill_zip_bytes {
                block_entry(e, "remote skill exceeds max_skill_zip_bytes");
            }
        }
    }

    // 合并目标 key (namespace, folded folder) collision -> Blocked
    let mut target_groups: HashMap<(SkillNamespace, String), Vec<String>> = HashMap::new();
    for e in &raw {
        if e.folder_name.is_empty() || (e.local_path.is_none() && e.remote_blob.is_none()) {
            continue;
        }
        let key = (e.namespace, collision_key(&e.folder_name));
        target_groups
            .entry(key)
            .or_default()
            .push(e.skill_id.clone());
    }
    let merge_collision_ids: HashSet<String> = target_groups
        .values()
        .filter_map(|ids| {
            let distinct: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
            (distinct.len() > 1).then(|| ids.clone())
        })
        .flatten()
        .collect();
    for e in raw.iter_mut() {
        if merge_collision_ids.contains(&e.skill_id) {
            block_entry(e, "target collision");
        }
    }

    // base 删除推断行（9/10/13）在 namespace root 不健康时标 Unknown，不推断删除
    for e in raw.iter_mut() {
        let is_delete_inference =
            matches!(e.status, SyncStatus::LocalDeleted | SyncStatus::BothDeleted)
                || (e.status == SyncStatus::Conflict
                    && matches!(
                        e.conflict_reason,
                        Some(ConflictReason::LocalDeletedRemoteChanged)
                    ));
        if is_delete_inference {
            let root = scan_roots.iter().find(|r| r.namespace == e.namespace);
            let root_healthy =
                root.is_some_and(|root| root.exists && root.readable && root.scan_complete);
            if !root_healthy {
                e.status = SyncStatus::Unknown;
                e.conflict_reason = None;
                e.delete_direction = None;
                e.adoption = None;
                e.removal = false;
                let root_path = root
                    .map(|root| root.root_path.as_str())
                    .unwrap_or("missing scan root status");
                e.blocked_reason = Some(format!("namespace root unhealthy: {root_path}"));
            }
        }
    }

    // 构建 entries + 列表
    let mut entries: Vec<SyncSkillEntry> = Vec::new();
    let mut uploads: Vec<String> = Vec::new();
    let mut downloads: Vec<String> = Vec::new();
    let mut delete_remote: Vec<String> = Vec::new();
    let mut delete_local: Vec<String> = Vec::new();
    let mut conflicts: Vec<Conflict> = Vec::new();
    let mut blocked: Vec<BlockedSkill> = Vec::new();
    let mut base_adoptions: Vec<BaseAdoption> = Vec::new();
    let mut base_removals: Vec<String> = Vec::new();

    for e in &raw {
        let action_kind = action_kind_for(e.status);
        let action_id = format!("{action_kind}:{}", e.skill_id);
        entries.push(SyncSkillEntry {
            action_id: action_id.clone(),
            skill_id: e.skill_id.clone(),
            name: e.name.clone(),
            namespace: e.namespace,
            folder_name: e.folder_name.clone(),
            relative_dir: e.relative_dir.clone(),
            status: e.status,
            local_hash: e.local_hash.clone(),
            remote_hash: e.remote_hash.clone(),
            base_hash: e.base_hash.clone(),
            local_path: e.local_path.clone(),
            remote_blob: e.remote_blob.clone(),
            conflict_reason: e.conflict_reason,
            delete_direction: e.delete_direction,
            blocked_reason: e.blocked_reason.clone(),
            warnings: e.warnings.clone(),
        });
        match e.status {
            SyncStatus::LocalUpdate => uploads.push(action_id),
            SyncStatus::RemoteUpdate => downloads.push(action_id),
            SyncStatus::LocalDeleted => delete_remote.push(action_id),
            SyncStatus::RemoteDeleted => delete_local.push(action_id),
            SyncStatus::Conflict => {
                let conflict_reason = e.conflict_reason.ok_or_else(|| {
                    AppError::Blocked(format!("conflict entry missing reason: {}", e.skill_id))
                })?;
                conflicts.push(Conflict {
                    skill_id: e.skill_id.clone(),
                    name: e.name.clone(),
                    namespace: e.namespace,
                    folder_name: e.folder_name.clone(),
                    relative_dir: e.relative_dir.clone(),
                    conflict_reason,
                    local_hash: e.local_hash.clone(),
                    remote_hash: e.remote_hash.clone(),
                    base_hash: e.base_hash.clone(),
                    local_path: e.local_path.clone(),
                    remote_blob: e.remote_blob.clone(),
                    warnings: e.warnings.clone(),
                });
            }
            SyncStatus::Blocked => blocked.push(BlockedSkill {
                skill_id: e.skill_id.clone(),
                name: e.name.clone(),
                namespace: e.namespace,
                folder_name: e.folder_name.clone(),
                reason: e.blocked_reason.clone().unwrap_or_default(),
            }),
            _ => {}
        }
        if let Some(h) = &e.adoption {
            base_adoptions.push(BaseAdoption {
                skill_id: e.skill_id.clone(),
                hash: h.clone(),
            });
        }
        if e.removal {
            base_removals.push(e.skill_id.clone());
        }
    }

    ensure_unique_action_ids(&entries)?;

    // 删除护栏：definite 删除 + 删除侧 conflict
    let delete_count = raw
        .iter()
        .filter(|e| {
            matches!(
                e.status,
                SyncStatus::LocalDeleted | SyncStatus::RemoteDeleted
            ) || (e.status == SyncStatus::Conflict
                && matches!(
                    e.conflict_reason,
                    Some(ConflictReason::LocalDeletedRemoteChanged)
                        | Some(ConflictReason::RemoteDeletedLocalChanged)
                ))
        })
        .count();
    let tracked = base.len();
    let delete_guard_tripped =
        delete_count > limits.max_auto_delete || (tracked > 0 && delete_count * 2 > tracked);

    let symlink_plan = derive_symlink_plan(base_symlinks, local_symlinks, &remote.symlinks);

    let mut state_ids: HashSet<&str> = HashSet::new();
    for a in &base_adoptions {
        state_ids.insert(a.skill_id.as_str());
    }
    for r in &base_removals {
        state_ids.insert(r.as_str());
    }
    let local_state_updates = state_ids.len() + usize::from(symlink_plan.needs_base_adoption);

    let will_create_commit = !uploads.is_empty()
        || !delete_remote.is_empty()
        || symlink_plan.status == SymlinkSyncStatus::LocalUpdate;

    let commit_summary = CommitSummary {
        uploads: uploads.len(),
        downloads: downloads.len(),
        delete_remote: delete_remote.len(),
        delete_local: delete_local.len(),
        local_state_updates,
    };

    let mut plan = SyncPlan {
        entries,
        uploads,
        downloads,
        delete_remote,
        delete_local,
        conflicts,
        blocked,
        warnings: Vec::new(),
        delete_guard_tripped,
        expected_remote_commit: expected_remote_commit.to_string(),
        plan_fingerprint: String::new(),
        base_adoptions,
        base_removals,
        will_create_commit,
        commit_summary,
        symlink_plan,
    };
    plan.plan_fingerprint = compute_fingerprint(&plan)?;
    Ok(plan)
}

fn block_entry(e: &mut RawEntry, reason: &str) {
    e.status = SyncStatus::Blocked;
    e.conflict_reason = None;
    e.delete_direction = None;
    e.adoption = None;
    e.removal = false;
    e.blocked_reason = Some(reason.to_string());
}

// ---- plan fingerprint ----

#[derive(Serialize)]
struct FpEntry<'a> {
    action_id: &'a str,
    namespace: &'a str,
    folder_name: &'a str,
    relative_dir: Option<&'a str>,
    status: SyncStatus,
    local_hash: Option<&'a str>,
    remote_hash: Option<&'a str>,
    base_hash: Option<&'a str>,
    local_path: Option<&'a str>,
    remote_blob: Option<&'a str>,
    delete_direction: Option<DeleteDirection>,
    conflict_reason: Option<ConflictReason>,
    blocked_reason: Option<&'a str>,
}

#[derive(Serialize)]
struct FpAdoption<'a> {
    skill_id: &'a str,
    hash: &'a str,
}

#[derive(Serialize)]
struct FpSymlinks<'a> {
    status: SymlinkSyncStatus,
    local: &'a [SymlinkTarget],
    remote: &'a [SymlinkTarget],
    needs_base_adoption: bool,
}

#[derive(Serialize)]
struct FpInput<'a> {
    expected_remote_commit: &'a str,
    delete_guard_tripped: bool,
    base_adoptions: Vec<FpAdoption<'a>>,
    base_removals: Vec<&'a str>,
    entries: Vec<FpEntry<'a>>,
    symlinks: FpSymlinks<'a>,
}

fn fingerprint_input(plan: &SyncPlan) -> FpInput<'_> {
    let mut entries: Vec<FpEntry> = plan
        .entries
        .iter()
        .map(|e| FpEntry {
            action_id: &e.action_id,
            namespace: namespace_value(e.namespace),
            folder_name: &e.folder_name,
            relative_dir: e.relative_dir.as_deref(),
            status: e.status,
            local_hash: e.local_hash.as_deref(),
            remote_hash: e.remote_hash.as_deref(),
            base_hash: e.base_hash.as_deref(),
            local_path: e.local_path.as_deref(),
            remote_blob: e.remote_blob.as_deref(),
            delete_direction: e.delete_direction,
            conflict_reason: e.conflict_reason,
            blocked_reason: e.blocked_reason.as_deref(),
        })
        .collect();
    entries.sort_by(|a, b| a.action_id.cmp(b.action_id));

    let mut adoptions: Vec<FpAdoption> = plan
        .base_adoptions
        .iter()
        .map(|a| FpAdoption {
            skill_id: &a.skill_id,
            hash: &a.hash,
        })
        .collect();
    adoptions.sort_by(|a, b| a.skill_id.cmp(b.skill_id));

    let mut removals: Vec<&str> = plan.base_removals.iter().map(|s| s.as_str()).collect();
    removals.sort();

    FpInput {
        expected_remote_commit: &plan.expected_remote_commit,
        delete_guard_tripped: plan.delete_guard_tripped,
        base_adoptions: adoptions,
        base_removals: removals,
        entries,
        symlinks: FpSymlinks {
            status: plan.symlink_plan.status,
            local: &plan.symlink_plan.local,
            remote: &plan.symlink_plan.remote,
            needs_base_adoption: plan.symlink_plan.needs_base_adoption,
        },
    }
}

fn canonical_fingerprint_bytes(plan: &SyncPlan) -> Result<Vec<u8>> {
    let input = fingerprint_input(plan);
    let bytes = serde_json::to_vec(&input)
        .map_err(|e| AppError::Vault(format!("fingerprint serialize failed: {e}")))?;
    Ok(bytes)
}

/// 计算 plan fingerprint：固定字段顺序，optional 缺失为显式 null，entries/adoptions/
/// removals 按 id 字节序排序；`serde_json::to_vec` 后 sha256。不含展示 warnings/顺序/时间戳。
fn compute_fingerprint(plan: &SyncPlan) -> Result<String> {
    let bytes = canonical_fingerprint_bytes(plan)?;
    Ok(format!("sha256:{}", hex::encode(Sha256::digest(&bytes))))
}

/// 验证 config.remote 存在且与 state.remote identity（installation/repository/branch）一致。
/// 缺失返回 `NotConfigured`，不一致返回 `Blocked`，均发生在任何 RemoteStore 调用前。
pub(crate) fn validate_remote(cfg: &RemoteConfig, state: &RemoteIdentity) -> Result<()> {
    if cfg.installation_id != state.installation_id
        || cfg.repository_id != state.repository_id
        || cfg.branch != state.branch
    {
        return Err(AppError::Blocked(
            "sync state remote identity mismatch".into(),
        ));
    }
    Ok(())
}

/// 构建同步计划：校验远端配置与 state identity -> fetch manifest -> spawn_blocking
/// 扫描固定 root 与打包本地 skill -> merge_plan。预览结束清理临时 zip 目录。
/// 不写本地、不上传、不下载、不删除。
pub(crate) async fn build_plan<S: RemoteStore>(
    config: &AppConfig,
    state: &SyncState,
    store: &S,
) -> Result<SyncPlan> {
    build_plan_with_cache(config, state, store, None).await
}

pub(crate) async fn build_plan_with_cache<S: RemoteStore>(
    config: &AppConfig,
    state: &SyncState,
    store: &S,
    cache_dir: Option<&Path>,
) -> Result<SyncPlan> {
    build_plan_with_cache_and_progress(config, state, store, cache_dir, None).await
}

pub(crate) async fn build_plan_with_cache_and_progress<S: RemoteStore>(
    config: &AppConfig,
    state: &SyncState,
    store: &S,
    cache_dir: Option<&Path>,
    reporter: Option<ProgressReporter>,
) -> Result<SyncPlan> {
    let remote_cfg = config.remote.as_ref().ok_or_else(|| {
        AppError::NotConfigured("remote not configured; onboarding required".into())
    })?;
    validate_remote(remote_cfg, &state.remote)?;
    config.limits.validate()?;

    let snapshot = store.fetch_manifest().await?;

    let home =
        dirs::home_dir().ok_or_else(|| AppError::Config("cannot determine home dir".into()))?;
    let scan = {
        let home = home.clone();
        tauri::async_runtime::spawn_blocking(move || crate::detect::scan_fixed_roots(&home))
            .await
            .map_err(|e| AppError::Vault(format!("scan task failed: {e}")))?
    }?;
    if let Some(reporter) = &reporter {
        reporter.emit(
            "scan",
            scan.skills.len(),
            Some(scan.skills.len()),
            None,
            true,
            0,
            0,
            "running",
            None,
        );
    }

    let pack_inputs: Vec<SkillPackInput> = scan
        .skills
        .iter()
        .map(|s| SkillPackInput {
            source_path: PathBuf::from(&s.source_path),
        })
        .collect();
    let batch = {
        let limits = config.limits.clone();
        let user_ignore = config.ignore.clone();
        let cache_dir = cache_dir.map(PathBuf::from);
        let reporter = reporter.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let options = PackOptions {
                limits,
                user_ignore,
            };
            match cache_dir {
                Some(cache_dir) => SkillPacker::pack_batch_cached(
                    &pack_inputs,
                    &options,
                    &cache_dir,
                    reporter.as_ref(),
                ),
                None => SkillPacker::pack_batch(&pack_inputs, &options),
            }
        })
        .await
        .map_err(|e| AppError::Vault(format!("pack task failed: {e}")))?
    }?;

    let local_infos: Vec<LocalSkillInfo> = scan
        .skills
        .iter()
        .zip(batch.outcomes.iter())
        .map(|(s, o)| match o {
            PackOutcome::Packed(p) => LocalSkillInfo {
                skill_id: s.id.clone(),
                name: s.name.clone(),
                description: s.description.clone(),
                folder_name: s.folder_name.clone(),
                namespace: s.namespace,
                relative_dir: s.relative_dir.clone(),
                source_path: s.source_path.clone(),
                hash: p.hash.clone(),
                zip_size: p.zip_size,
                warnings: p
                    .warnings
                    .iter()
                    .map(|warning| format!("{:?}: {}", warning.kind, warning.relative_path))
                    .collect(),
                blocked_reason: None,
            },
            PackOutcome::Blocked(blocked) => LocalSkillInfo {
                skill_id: s.id.clone(),
                name: s.name.clone(),
                description: s.description.clone(),
                folder_name: s.folder_name.clone(),
                namespace: s.namespace,
                relative_dir: s.relative_dir.clone(),
                source_path: s.source_path.clone(),
                hash: String::new(),
                zip_size: 0,
                warnings: Vec::new(),
                blocked_reason: Some(blocked.reason.clone()),
            },
        })
        .collect();

    let mut plan = merge_plan(
        &state.skills,
        &local_infos,
        &snapshot.manifest,
        &scan.roots,
        &scan.collisions,
        &config.limits,
        &snapshot.commit_sha,
        state.symlinks_base.as_deref(),
        &config.symlinks,
    )?;
    plan.warnings.extend(scan.warnings);
    drop(batch);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_store::{RemoteChanges, RemoteCommit, RemoteSnapshot};

    const HASH_L: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    const HASH_R: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
    const HASH_B: &str = "sha256:3333333333333333333333333333333333333333333333333333333333333333";
    const HASH_LR: &str = "sha256:4444444444444444444444444444444444444444444444444444444444444444";

    use SkillNamespace::*;

    fn lid(id: &str, hash: &str, ns: SkillNamespace, folder: &str) -> LocalSkillInfo {
        LocalSkillInfo {
            skill_id: id.into(),
            name: id.into(),
            description: "d".into(),
            folder_name: folder.into(),
            namespace: ns,
            relative_dir: folder.into(),
            source_path: format!("/home/x/{folder}"),
            hash: hash.into(),
            zip_size: 100,
            warnings: Vec::new(),
            blocked_reason: None,
        }
    }

    fn vskill(id: &str, hash: &str, ns: SkillNamespace, folder: &str) -> VaultSkill {
        let hex = &hash["sha256:".len()..];
        VaultSkill {
            id: id.into(),
            name: id.into(),
            description: "d".into(),
            namespace: ns,
            folder_name: folder.into(),
            hash: hash.into(),
            blob: format!("blobs/sha256/{hex}.skill.zip"),
            size: 100,
            updated_at: String::new(),
            updated_by: "d".into(),
        }
    }

    fn manifest_of(skills: &[VaultSkill]) -> VaultManifest {
        let mut m = VaultManifest::empty("d");
        for s in skills {
            m.skills.insert(s.id.clone(), s.clone());
        }
        m
    }

    fn base_map(
        entries: &[(&str, &str, SkillNamespace, &str)],
    ) -> BTreeMap<String, SkillSyncState> {
        entries
            .iter()
            .map(|(id, h, ns, rel)| {
                (
                    id.to_string(),
                    SkillSyncState {
                        base_hash: h.to_string(),
                        last_remote_hash: h.to_string(),
                        last_synced_at: String::new(),
                        namespace: *ns,
                        relative_dir: rel.to_string(),
                    },
                )
            })
            .collect()
    }

    fn healthy_roots() -> Vec<ScanRootStatus> {
        [Agents]
            .iter()
            .map(|ns| ScanRootStatus {
                namespace: *ns,
                root_path: format!("/home/x/{}/skills", namespace_value(*ns)),
                exists: true,
                readable: true,
                scan_complete: true,
                error: None,
            })
            .collect()
    }

    fn root(ns: SkillNamespace, exists: bool, readable: bool, complete: bool) -> ScanRootStatus {
        ScanRootStatus {
            namespace: ns,
            root_path: format!("/home/x/{}/skills", namespace_value(ns)),
            exists,
            readable,
            scan_complete: complete,
            error: None,
        }
    }

    fn merge(
        base: &[(&str, &str, SkillNamespace, &str)],
        local: &[LocalSkillInfo],
        remote: &[VaultSkill],
    ) -> SyncPlan {
        let bm = base_map(base);
        let m = manifest_of(remote);
        merge_plan(
            &bm,
            local,
            &m,
            &healthy_roots(),
            &[],
            &LimitsConfig::default(),
            "commit-sha",
            None,
            &[],
        )
        .unwrap()
    }

    fn entry_of<'a>(plan: &'a SyncPlan, skill_id: &str) -> &'a SyncSkillEntry {
        plan.entries
            .iter()
            .find(|e| e.skill_id == skill_id)
            .unwrap()
    }
    // ---- 三方比较 13 行真值表 ----

    #[test]
    fn base_empty_local_only_is_local_update() {
        let plan = merge(&[], &[lid("agents:demo", HASH_L, Agents, "demo")], &[]);
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::LocalUpdate);
        assert_eq!(e.local_hash.as_deref(), Some(HASH_L));
        assert!(plan.uploads.iter().any(|a| a == "upload:agents:demo"));
        assert!(plan.will_create_commit);
        assert!(plan.base_adoptions.is_empty());
    }

    #[test]
    fn base_empty_remote_only_is_remote_update() {
        let plan = merge(&[], &[], &[vskill("agents:demo", HASH_R, Agents, "demo")]);
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::RemoteUpdate);
        assert_eq!(e.remote_hash.as_deref(), Some(HASH_R));
        assert_eq!(e.relative_dir.as_deref(), Some("demo"));
        assert!(!plan.will_create_commit);
    }

    #[test]
    fn base_empty_both_same_emits_base_adoption_without_writing_state() {
        let plan = merge(
            &[],
            &[lid("agents:demo", HASH_LR, Agents, "demo")],
            &[vskill("agents:demo", HASH_LR, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Synced);
        assert_eq!(plan.base_adoptions.len(), 1);
        assert_eq!(plan.base_adoptions[0].skill_id, "agents:demo");
        assert_eq!(plan.base_adoptions[0].hash, HASH_LR);
        assert!(!plan.will_create_commit);
    }

    #[test]
    fn both_same_new_hash_advances_existing_base() {
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[lid("agents:demo", HASH_LR, Agents, "demo")],
            &[vskill("agents:demo", HASH_LR, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Synced);
        assert_eq!(plan.base_adoptions.len(), 1);
        assert_eq!(plan.base_adoptions[0].hash, HASH_LR);
    }

    #[test]
    fn both_same_current_base_emits_no_adoption() {
        let plan = merge(
            &[("agents:demo", HASH_LR, Agents, "demo")],
            &[lid("agents:demo", HASH_LR, Agents, "demo")],
            &[vskill("agents:demo", HASH_LR, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Synced);
        assert!(plan.base_adoptions.is_empty());
    }

    #[test]
    fn base_empty_both_different_is_same_name_conflict() {
        let plan = merge(
            &[],
            &[lid("agents:demo", HASH_L, Agents, "demo")],
            &[vskill("agents:demo", HASH_R, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Conflict);
        assert_eq!(e.conflict_reason, Some(ConflictReason::SameNameFirstSeen));
        assert_eq!(plan.conflicts.len(), 1);
    }

    #[test]
    fn local_deleted_remote_base_is_local_deleted() {
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[],
            &[vskill("agents:demo", HASH_B, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::LocalDeleted);
        assert_eq!(e.delete_direction, Some(DeleteDirection::DeleteRemote));
        assert!(plan.will_create_commit);
    }

    #[test]
    fn local_deleted_remote_changed_is_conflict() {
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[],
            &[vskill("agents:demo", HASH_R, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Conflict);
        assert_eq!(
            e.conflict_reason,
            Some(ConflictReason::LocalDeletedRemoteChanged)
        );
    }

    #[test]
    fn remote_deleted_local_base_is_remote_deleted() {
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[lid("agents:demo", HASH_B, Agents, "demo")],
            &[],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::RemoteDeleted);
        assert_eq!(e.delete_direction, Some(DeleteDirection::DeleteLocal));
        assert!(!plan.will_create_commit);
    }

    #[test]
    fn remote_deleted_local_changed_is_conflict() {
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[lid("agents:demo", HASH_L, Agents, "demo")],
            &[],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Conflict);
        assert_eq!(
            e.conflict_reason,
            Some(ConflictReason::RemoteDeletedLocalChanged)
        );
    }

    #[test]
    fn both_deleted_emits_base_removal_without_writing_state() {
        let plan = merge(&[("agents:demo", HASH_B, Agents, "demo")], &[], &[]);
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::BothDeleted);
        assert_eq!(plan.base_removals, vec!["agents:demo".to_string()]);
        assert!(!plan.will_create_commit);
    }

    #[test]
    fn both_deleted_base_does_not_collide_with_remote_new_target() {
        let plan = merge(
            &[("agents:old", HASH_B, Agents, "demo")],
            &[],
            &[vskill("agents:new", HASH_R, Agents, "demo")],
        );
        assert_eq!(
            entry_of(&plan, "agents:old").status,
            SyncStatus::BothDeleted
        );
        assert_eq!(
            entry_of(&plan, "agents:new").status,
            SyncStatus::RemoteUpdate
        );
        assert!(plan.blocked.is_empty());
    }

    // ---- plan fingerprint ----

    /// 一个含 adoption + removal + conflict 的丰富计划，用于 fingerprint 测试。
    fn rich_plan() -> SyncPlan {
        let base = base_map(&[
            ("agents:adv", HASH_B, Agents, "adv"),
            ("agents:del", HASH_B, Agents, "del"),
            ("agents:cnf", HASH_B, Agents, "cnf"),
        ]);
        let local = vec![lid("agents:adv", HASH_LR, Agents, "adv")];
        let remote = vec![
            vskill("agents:adv", HASH_LR, Agents, "adv"),
            vskill("agents:cnf", HASH_R, Agents, "cnf"),
        ];
        merge_plan(
            &base,
            &local,
            &manifest_of(&remote),
            &healthy_roots(),
            &[],
            &LimitsConfig::default(),
            "commit-sha",
            None,
            &[],
        )
        .unwrap()
    }

    #[test]
    fn plan_fingerprint_is_stable_when_entry_order_changes() {
        let plan = rich_plan();
        let fp1 = plan.plan_fingerprint.clone();
        let mut shuffled = plan.clone();
        shuffled.entries.reverse();
        shuffled.base_adoptions.reverse();
        shuffled.base_removals.reverse();
        let fp2 = compute_fingerprint(&shuffled).unwrap();
        assert_eq!(fp1, fp2);
    }

    #[test]
    fn plan_fingerprint_changes_when_action_input_changes() {
        let base_plan = rich_plan();
        let base_fp = base_plan.plan_fingerprint.clone();
        let check = |mutated: SyncPlan, label: &str| {
            let fp = compute_fingerprint(&mutated).unwrap();
            assert_ne!(fp, base_fp, "fingerprint did not change for {label}");
        };
        let mut p = base_plan.clone();
        p.expected_remote_commit = "other".into();
        check(p, "expected_remote_commit");
        let mut p = base_plan.clone();
        p.delete_guard_tripped = !p.delete_guard_tripped;
        check(p, "delete_guard_tripped");
        let mut p = base_plan.clone();
        p.entries[0].action_id = "x:agents:adv".into();
        check(p, "action_id");
        let mut p = base_plan.clone();
        p.entries[0].name = "ignored".into();
        p.symlink_plan.status = SymlinkSyncStatus::LocalUpdate;
        check(p, "symlink_plan.status");
        let mut p = base_plan.clone();
        p.symlink_plan.local.push(SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: None,
        });
        check(p, "symlink_plan.local");
        let mut p = base_plan.clone();
        p.entries[0].folder_name = "other".into();
        check(p, "folder_name");
        let mut p = base_plan.clone();
        p.entries[0].relative_dir = Some("other".into());
        check(p, "relative_dir");
        let mut p = base_plan.clone();
        p.entries[0].status = SyncStatus::Blocked;
        check(p, "status");
        let mut p = base_plan.clone();
        p.entries[0].local_hash = Some("sha256:9999".into());
        check(p, "local_hash");
        let mut p = base_plan.clone();
        p.entries[0].remote_hash = Some("sha256:8888".into());
        check(p, "remote_hash");
        let mut p = base_plan.clone();
        p.entries[0].base_hash = Some("sha256:7777".into());
        check(p, "base_hash");
        let mut p = base_plan.clone();
        p.entries[0].local_path = Some("/other".into());
        check(p, "local_path");
        let mut p = base_plan.clone();
        p.entries[0].remote_blob = Some("other".into());
        check(p, "remote_blob");
        let mut p = base_plan.clone();
        p.entries[0].delete_direction = Some(DeleteDirection::DeleteLocal);
        check(p, "delete_direction");
        let mut p = base_plan.clone();
        p.entries[0].conflict_reason = Some(ConflictReason::BothChanged);
        check(p, "conflict_reason");
        let mut p = base_plan.clone();
        p.entries[0].blocked_reason = Some("r".into());
        check(p, "blocked_reason");
        let mut p = base_plan.clone();
        p.base_adoptions[0].skill_id = "agents:other".into();
        check(p, "adoption skill_id");
        let mut p = base_plan.clone();
        p.base_adoptions[0].hash = "sha256:aaaa".into();
        check(p, "adoption hash");
        let mut p = base_plan.clone();
        p.base_removals.push("agents:extra".into());
        check(p, "removal membership");
    }

    #[test]
    fn plan_fingerprint_uses_explicit_nulls_and_excludes_display_warnings() {
        let mut plan = rich_plan();
        let fp1 = plan.plan_fingerprint.clone();
        // 纯展示 warnings 不影响 fingerprint
        plan.entries[0].warnings.push("display warning".into());
        plan.warnings.push("plan warning".into());
        let fp2 = compute_fingerprint(&plan).unwrap();
        assert_eq!(fp1, fp2);
        // optional 缺失序列化为显式 null
        let e = FpEntry {
            action_id: "x",
            namespace: "agents",
            folder_name: "f",
            relative_dir: None,
            status: SyncStatus::Synced,
            local_hash: None,
            remote_hash: None,
            base_hash: None,
            local_path: None,
            remote_blob: None,
            delete_direction: None,
            conflict_reason: None,
            blocked_reason: None,
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"relative_dir\":null"));
        assert!(json.contains("\"local_hash\":null"));
        assert!(json.contains("\"conflict_reason\":null"));
    }

    #[test]
    fn plan_fingerprint_matches_golden_json_and_digest() {
        let plan = rich_plan();
        let json = String::from_utf8(canonical_fingerprint_bytes(&plan).unwrap()).unwrap();
        assert_eq!(json, GOLDEN_JSON);
        assert_eq!(plan.plan_fingerprint, GOLDEN_FP);
    }

    // golden vector 锁定 canonical serialization；rich_plan 含非空 adoption+removal。
    const GOLDEN_JSON: &str = "{\"expected_remote_commit\":\"commit-sha\",\"delete_guard_tripped\":false,\"base_adoptions\":[{\"skill_id\":\"agents:adv\",\"hash\":\"sha256:4444444444444444444444444444444444444444444444444444444444444444\"}],\"base_removals\":[\"agents:del\"],\"entries\":[{\"action_id\":\"both_deleted:agents:del\",\"namespace\":\"agents\",\"folder_name\":\"del\",\"relative_dir\":\"del\",\"status\":\"both_deleted\",\"local_hash\":null,\"remote_hash\":null,\"base_hash\":\"sha256:3333333333333333333333333333333333333333333333333333333333333333\",\"local_path\":null,\"remote_blob\":null,\"delete_direction\":null,\"conflict_reason\":null,\"blocked_reason\":null},{\"action_id\":\"conflict:agents:cnf\",\"namespace\":\"agents\",\"folder_name\":\"cnf\",\"relative_dir\":\"cnf\",\"status\":\"conflict\",\"local_hash\":null,\"remote_hash\":\"sha256:2222222222222222222222222222222222222222222222222222222222222222\",\"base_hash\":\"sha256:3333333333333333333333333333333333333333333333333333333333333333\",\"local_path\":null,\"remote_blob\":\"blobs/sha256/2222222222222222222222222222222222222222222222222222222222222222.skill.zip\",\"delete_direction\":\"delete_remote\",\"conflict_reason\":\"local_deleted_remote_changed\",\"blocked_reason\":null},{\"action_id\":\"synced:agents:adv\",\"namespace\":\"agents\",\"folder_name\":\"adv\",\"relative_dir\":\"adv\",\"status\":\"synced\",\"local_hash\":\"sha256:4444444444444444444444444444444444444444444444444444444444444444\",\"remote_hash\":\"sha256:4444444444444444444444444444444444444444444444444444444444444444\",\"base_hash\":\"sha256:3333333333333333333333333333333333333333333333333333333333333333\",\"local_path\":\"/home/x/adv\",\"remote_blob\":\"blobs/sha256/4444444444444444444444444444444444444444444444444444444444444444.skill.zip\",\"delete_direction\":null,\"conflict_reason\":null,\"blocked_reason\":null}],\"symlinks\":{\"status\":\"synced\",\"local\":[],\"remote\":[],\"needs_base_adoption\":false}}";
    const GOLDEN_FP: &str =
        "sha256:e180c8c45b817dd50e0362fdcaf7b6d76671f0a98124e5f971b330861fed93a3";

    #[test]
    fn duplicate_action_id_is_blocked() {
        fn dummy(action_id: &str) -> SyncSkillEntry {
            SyncSkillEntry {
                action_id: action_id.into(),
                skill_id: "agents:x".into(),
                name: String::new(),
                namespace: Agents,
                folder_name: String::new(),
                relative_dir: None,
                status: SyncStatus::Synced,
                local_hash: None,
                remote_hash: None,
                base_hash: None,
                local_path: None,
                remote_blob: None,
                conflict_reason: None,
                delete_direction: None,
                blocked_reason: None,
                warnings: Vec::new(),
            }
        }
        assert!(ensure_unique_action_ids(&[dummy("a:x"), dummy("a:x")]).is_err());
        assert!(ensure_unique_action_ids(&[dummy("a:x"), dummy("b:y")]).is_ok());
    }

    #[test]
    fn adoptions_and_removals_are_unique_disjoint_and_deduped() {
        let plan = rich_plan();
        let adopt_ids: HashSet<&str> = plan
            .base_adoptions
            .iter()
            .map(|a| a.skill_id.as_str())
            .collect();
        let rem_ids: HashSet<&str> = plan.base_removals.iter().map(|s| s.as_str()).collect();
        assert_eq!(adopt_ids.len(), plan.base_adoptions.len());
        assert_eq!(rem_ids.len(), plan.base_removals.len());
        assert!(adopt_ids.intersection(&rem_ids).next().is_none());
        assert_eq!(
            plan.commit_summary.local_state_updates,
            adopt_ids.len() + rem_ids.len()
        );
    }

    // ---- 删除护栏 ----

    #[test]
    fn unreadable_root_does_not_infer_local_deletes() {
        let roots = vec![root(Agents, true, false, false)];
        let plan = merge_plan(
            &base_map(&[("agents:demo", HASH_B, Agents, "demo")]),
            &[],
            &manifest_of(&[vskill("agents:demo", HASH_B, Agents, "demo")]),
            &roots,
            &[],
            &LimitsConfig::default(),
            "c",
            None,
            &[],
        )
        .unwrap();
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Unknown);
    }

    #[test]
    fn empty_scan_does_not_delete_tracked_skills() {
        // scan_complete=false 表示扫描未完成（空扫描），不得推断删除
        let roots = vec![root(Agents, true, true, false)];
        let plan = merge_plan(
            &base_map(&[("agents:demo", HASH_B, Agents, "demo")]),
            &[],
            &manifest_of(&[]),
            &roots,
            &[],
            &LimitsConfig::default(),
            "c",
            None,
            &[],
        )
        .unwrap();
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Unknown);
    }

    #[test]
    fn missing_namespace_status_does_not_infer_local_deletes() {
        let plan = merge_plan(
            &base_map(&[("agents:demo", HASH_B, Agents, "demo")]),
            &[],
            &manifest_of(&[vskill("agents:demo", HASH_B, Agents, "demo")]),
            &[],
            &[],
            &LimitsConfig::default(),
            "c",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(entry_of(&plan, "agents:demo").status, SyncStatus::Unknown);
    }

    #[test]
    fn delete_count_over_threshold_trips_guard() {
        // 11 个 local_deleted（row 9），max_auto_delete=10 -> 超过阈值
        let mut base_entries: Vec<(&str, &str, SkillNamespace, &str)> = Vec::new();
        let mut remote_skills: Vec<VaultSkill> = Vec::new();
        for i in 0..11 {
            let id = Box::leak(format!("agents:s{i}").into_boxed_str());
            let folder = Box::leak(format!("s{i}").into_boxed_str());
            base_entries.push((id, HASH_B, Agents, folder));
            remote_skills.push(vskill(id, HASH_B, Agents, folder));
        }
        let limits = LimitsConfig {
            max_auto_delete: 10,
            ..LimitsConfig::default()
        };
        let plan = merge_plan(
            &base_map(&base_entries),
            &[],
            &manifest_of(&remote_skills),
            &healthy_roots(),
            &[],
            &limits,
            "c",
            None,
            &[],
        )
        .unwrap();
        assert!(plan.delete_guard_tripped);
    }

    #[test]
    fn delete_guard_counts_delete_side_conflicts() {
        // row 10 (local_deleted_remote_changed) 与 row 12 (remote_deleted_local_changed) 都算删除侧
        let base = base_map(&[
            ("agents:r10", HASH_B, Agents, "r10"),
            ("agents:r12", HASH_B, Agents, "r12"),
        ]);
        let local = vec![lid("agents:r12", HASH_L, Agents, "r12")]; // l!=b -> row 12
        let remote = vec![vskill("agents:r10", HASH_R, Agents, "r10")]; // r!=b -> row 10
        let limits = LimitsConfig {
            max_auto_delete: 1,
            ..LimitsConfig::default()
        };
        let plan = merge_plan(
            &base,
            &local,
            &manifest_of(&remote),
            &healthy_roots(),
            &[],
            &limits,
            "c",
            None,
            &[],
        )
        .unwrap();
        assert!(plan.delete_guard_tripped);
    }

    #[test]
    fn unhealthy_namespace_only_blocks_deletes_for_that_namespace() {
        // Agents root 不健康 -> Agents 删除推断变 Unknown；Agents root 健康 -> Agents 删除正常
        let roots = vec![root(Agents, true, false, false)];
        let base = base_map(&[("agents:c", HASH_B, Agents, "c")]);
        let remote = vec![vskill("agents:c", HASH_B, Agents, "c")];
        let plan = merge_plan(
            &base,
            &[],
            &manifest_of(&remote),
            &roots,
            &[],
            &LimitsConfig::default(),
            "c",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(entry_of(&plan, "agents:c").status, SyncStatus::Unknown);
    }

    #[test]
    fn scan_collision_blocks_all_involved_paths() {
        let collision = ScanCollision {
            namespace: Agents,
            collision_key: "demo".into(),
            kind: crate::detect::ScanCollisionKind::NormalizedId,
            skill_ids: vec!["agents:demo".into(), "agents:demo2".into()],
            paths: vec!["/x/demo".into(), "/x/demo2".into()],
        };
        let plan = merge_plan(
            &base_map(&[("agents:demo", HASH_B, Agents, "demo")]),
            &[],
            &manifest_of(&[vskill("agents:demo", HASH_B, Agents, "demo")]),
            &healthy_roots(),
            &[collision],
            &LimitsConfig::default(),
            "c",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(entry_of(&plan, "agents:demo").status, SyncStatus::Blocked);
        assert_eq!(entry_of(&plan, "agents:demo2").status, SyncStatus::Blocked);
        assert!(plan.blocked.iter().any(|b| b.skill_id == "agents:demo"));
        assert!(plan.blocked.iter().any(|b| b.skill_id == "agents:demo2"));
    }

    #[test]
    fn remote_or_merged_target_collision_blocks_all_involved_entries() {
        // local skill agents:foo (folder demo) 与 remote skill agents:bar (folder demo) 同 namespace 同 folded folder
        let plan = merge(
            &[],
            &[lid("agents:foo", HASH_L, Agents, "demo")],
            &[vskill("agents:bar", HASH_R, Agents, "demo")],
        );
        assert_eq!(entry_of(&plan, "agents:foo").status, SyncStatus::Blocked);
        assert_eq!(entry_of(&plan, "agents:bar").status, SyncStatus::Blocked);
        assert_eq!(plan.blocked.len(), 2);
    }

    #[test]
    fn blocked_local_pack_is_not_inferred_as_local_delete() {
        let mut local = lid("agents:demo", HASH_B, Agents, "demo");
        local.blocked_reason = Some("skill zip exceeds limit".into());
        let plan = merge(
            &[("agents:demo", HASH_B, Agents, "demo")],
            &[local],
            &[vskill("agents:demo", HASH_B, Agents, "demo")],
        );
        let e = entry_of(&plan, "agents:demo");
        assert_eq!(e.status, SyncStatus::Blocked);
        assert!(plan.delete_remote.is_empty());
        assert!(plan.base_adoptions.is_empty());
    }

    #[test]
    fn remote_entry_over_local_compressed_limit_is_blocked_before_blob_fetch() {
        let limits = LimitsConfig {
            max_skill_zip_bytes: 10,
            ..LimitsConfig::default()
        };
        let big = VaultSkill {
            size: 100,
            ..vskill("agents:demo", HASH_R, Agents, "demo")
        };
        let plan = merge_plan(
            &base_map(&[]),
            &[],
            &manifest_of(&[big]),
            &healthy_roots(),
            &[],
            &limits,
            "c",
            None,
            &[],
        )
        .unwrap();
        assert_eq!(entry_of(&plan, "agents:demo").status, SyncStatus::Blocked);
    }

    // ---- build_plan 预检（async）----

    struct NoFetchStore;
    #[async_trait::async_trait]
    impl RemoteStore for NoFetchStore {
        async fn fetch_manifest(&self) -> Result<RemoteSnapshot> {
            Err(AppError::Vault("fetch_manifest must not be called".into()))
        }
        async fn fetch_blob(&self, _: &str, _: &str) -> Result<Vec<u8>> {
            Ok(vec![])
        }
        async fn commit_changes(&self, _: RemoteChanges) -> Result<RemoteCommit> {
            Ok(RemoteCommit {
                commit_sha: "c".into(),
            })
        }
    }

    fn remote_cfg(install: u64, repo: u64, branch: &str) -> RemoteConfig {
        RemoteConfig {
            installation_id: install,
            repository_id: repo,
            owner: "o".into(),
            repo: "r".into(),
            branch: branch.into(),
        }
    }

    fn remote_identity(install: u64, repo: u64, branch: &str) -> RemoteIdentity {
        RemoteIdentity {
            provider: "github".into(),
            installation_id: install,
            repository_id: repo,
            owner: "o".into(),
            repo: "r".into(),
            branch: branch.into(),
            commit_sha: "c".into(),
        }
    }

    #[tokio::test]
    async fn missing_remote_config_requires_onboarding() {
        let config = AppConfig::default_config(); // remote = None
        let state = SyncState::empty(remote_identity(1, 10, "main"));
        let err = build_plan(&config, &state, &NoFetchStore)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::NotConfigured(_)));
    }

    #[tokio::test]
    async fn state_remote_identity_mismatch_is_blocked_before_fetch() {
        let mut config = AppConfig::default_config();
        config.remote = Some(remote_cfg(1, 10, "main"));
        let state = SyncState::empty(remote_identity(2, 10, "main")); // installation_id 不同
        let err = build_plan(&config, &state, &NoFetchStore)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Blocked(_)));
    }

    #[tokio::test]
    async fn invalid_limits_are_rejected_before_manifest_fetch() {
        let mut config = AppConfig::default_config();
        config.remote = Some(remote_cfg(1, 10, "main"));
        config.limits.max_skill_zip_bytes = 0;
        let state = SyncState::empty(remote_identity(1, 10, "main"));
        let err = build_plan(&config, &state, &NoFetchStore)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Config(_)));
    }

    #[test]
    fn derive_symlink_plan_handles_all_cases() {
        let claude = SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: Some("Claude".into()),
        };
        let codex = SymlinkTarget {
            path: "~/.codex/skills".into(),
            label: Some("Codex".into()),
        };
        let cursor = SymlinkTarget {
            path: "~/.cursor/skills".into(),
            label: None,
        };

        // local == remote, no base -> synced + needs_base_adoption
        let p = derive_symlink_plan(
            None,
            std::slice::from_ref(&claude),
            std::slice::from_ref(&claude),
        );
        assert_eq!(p.status, SymlinkSyncStatus::Synced);
        assert!(p.needs_base_adoption);

        // no base, local only -> local_update
        let p = derive_symlink_plan(None, std::slice::from_ref(&claude), &[]);
        assert_eq!(p.status, SymlinkSyncStatus::LocalUpdate);
        assert_eq!(p.added_locally, vec!["~/.claude/skills"]);

        // no base, remote only -> remote_update
        let p = derive_symlink_plan(None, &[], std::slice::from_ref(&codex));
        assert_eq!(p.status, SymlinkSyncStatus::RemoteUpdate);
        assert_eq!(p.added_remotely, vec!["~/.codex/skills"]);

        // no base, both non-empty and different -> conflict
        let p = derive_symlink_plan(
            None,
            std::slice::from_ref(&claude),
            std::slice::from_ref(&codex),
        );
        assert_eq!(p.status, SymlinkSyncStatus::Conflict);

        // with base, both changed -> conflict
        let p = derive_symlink_plan(
            Some(std::slice::from_ref(&claude)),
            &[claude.clone(), cursor],
            &[claude.clone(), codex],
        );
        assert_eq!(p.status, SymlinkSyncStatus::Conflict);
        assert_eq!(p.added_locally, vec!["~/.cursor/skills"]);
        assert_eq!(p.added_remotely, vec!["~/.codex/skills"]);
    }
}
