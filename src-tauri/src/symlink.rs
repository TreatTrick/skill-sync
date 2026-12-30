// 整目录软链接管理与安全迁移：将其他工具的 skills 目录链接到 `~/.agents/skills`。
// Unix 使用 symlink；Windows 优先 symlink_dir，遇权限不足自动回退 Directory Junction。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::errors::{AppError, Result};
use crate::skill::canonical_skill_root;

/// 云端与本地共用的软链接目标配置条目（可移植路径，通常归一化为 `~/...`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SymlinkTarget {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

const SYMLINK_BACKUPS_DIR: &str = "symlink-backups";

/// 本机软链接合并冲突备份目录的统计信息。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SymlinkBackupStats {
    pub path: String,
    pub exists: bool,
    pub entries: usize,
    pub bytes: u64,
}

/// 单个软链接在当前机器上的实时状态。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SymlinkLinkState {
    Linked,
    Missing,
    WrongTarget,
    DirectoryExists,
    FileConflict,
    Invalid,
}

/// 已有实体目录汇总迁移到 `~/.agents/skills` 时的重名冲突处理策略。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MergeConflictPolicy {
    SkipExisting,
    OverwriteTarget,
    AbortOnConflict,
}

/// 单个软链接条目的检查详情。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SymlinkEntryStatus {
    pub path: String,
    pub label: Option<String>,
    pub resolved_path: String,
    pub state: SymlinkLinkState,
    pub current_target: Option<String>,
    pub existing_skill_count: usize,
    pub conflict_skill_names: Vec<String>,
    pub error: Option<String>,
}

/// 主目录与所有软链接条目的总览。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SymlinkOverview {
    pub canonical_root: String,
    pub canonical_root_exists: bool,
    pub canonical_root_readable: bool,
    pub links: Vec<SymlinkEntryStatus>,
}

/// 执行单个软链接创建/修复/迁移的结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ApplySymlinkResult {
    pub path: String,
    pub resolved_path: String,
    pub state: SymlinkLinkState,
    pub migrated_skills: Vec<String>,
    pub skipped_skills: Vec<String>,
    pub backup_path: Option<String>,
    pub message: Option<String>,
}

/// 计算路径的确定性比较 key（NFC + `/` + lowercase）。
pub(crate) fn symlink_key(path: &str) -> String {
    path.replace('\\', "/")
        .nfc()
        .collect::<String>()
        .to_lowercase()
}

/// 按规范化路径去重并排序，保证序列化、指纹与三方比较的确定性。
/// 同路径出现多条时优先保留非空 label。
pub(crate) fn canonicalize_targets(targets: &[SymlinkTarget]) -> Vec<SymlinkTarget> {
    let mut map: BTreeMap<String, SymlinkTarget> = BTreeMap::new();
    for target in targets {
        let path = clean_portable_slashes(&target.path);
        if path.is_empty() {
            continue;
        }
        let label = target
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let key = symlink_key(&path);
        match map.get_mut(&key) {
            Some(existing) => {
                if existing.label.is_none() && label.is_some() {
                    existing.label = label;
                }
            }
            None => {
                map.insert(key, SymlinkTarget { path, label });
            }
        }
    }
    map.into_values().collect()
}

/// 合并本地与云端软链接目标列表（按路径去重并排序，保留非空 label）。
pub(crate) fn merge_targets(
    local: &[SymlinkTarget],
    remote: &[SymlinkTarget],
) -> Vec<SymlinkTarget> {
    let mut combined = Vec::with_capacity(local.len() + remote.len());
    combined.extend(local.iter().cloned());
    combined.extend(remote.iter().cloned());
    canonicalize_targets(&combined)
}

fn clean_portable_slashes(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    // 保留根路径 `/` 或 Windows 盘符根 `C:/`，其余去除末尾 `/`
    if trimmed == "/" {
        return trimmed;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() == 3 && bytes[1] == b':' && bytes[2] == b'/' {
        return trimmed;
    }
    trimmed.trim_end_matches('/').to_string()
}

/// 将用户输入的原始路径归一化为可移植路径（位于 home 下时转为 `~/...`）。
pub(crate) fn normalize_symlink_path(raw: &str, home: &Path) -> Result<String> {
    let cleaned = clean_portable_slashes(raw);
    if cleaned.is_empty() {
        return Err(AppError::Vault("symlink path cannot be empty".into()));
    }
    if cleaned.contains('\0') {
        return Err(AppError::Vault("symlink path contains NUL".into()));
    }
    let home_norm = clean_portable_slashes(&home.to_string_lossy());
    let portable = if cleaned == "~" || cleaned.starts_with("~/") {
        cleaned
    } else if is_under_home(&cleaned, &home_norm) {
        let suffix = &cleaned[home_norm.len()..];
        let suffix = suffix.trim_start_matches('/');
        if suffix.is_empty() {
            "~".to_string()
        } else {
            format!("~/{suffix}")
        }
    } else if is_absolute_path(&cleaned) {
        cleaned
    } else {
        return Err(AppError::Vault(format!(
            "symlink path must start with ~/ or be absolute: {raw:?}"
        )));
    };
    validate_portable_symlink_syntax(&portable)?;
    // 同时按本机 home 做循环与祖先/子目录校验
    resolve_and_validate_symlink_path(&portable, home)?;
    Ok(portable)
}

fn is_under_home(path: &str, home: &str) -> bool {
    if home.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        let (p_cmp, h_cmp) = (path.to_lowercase(), home.to_lowercase());
        if p_cmp == h_cmp {
            return true;
        }
        p_cmp
            .strip_prefix(&h_cmp)
            .is_some_and(|rest| rest.starts_with('/') || h_cmp.ends_with('/'))
    }
    #[cfg(not(windows))]
    {
        if path == home {
            return true;
        }
        path.strip_prefix(home)
            .is_some_and(|rest| rest.starts_with('/') || home.ends_with('/'))
    }
}

fn is_absolute_path(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/'
}

/// 不依赖本机 `home` 的纯语法校验（供 `VaultManifest` 等远端校验复用）。
pub(crate) fn validate_portable_symlink_syntax(portable: &str) -> Result<String> {
    let cleaned = clean_portable_slashes(portable);
    if cleaned.is_empty() {
        return Err(AppError::Vault("symlink path cannot be empty".into()));
    }
    if cleaned.contains('\0') {
        return Err(AppError::Vault("symlink path contains NUL".into()));
    }
    if cleaned == "~" || cleaned == "/" {
        return Err(AppError::Vault(format!(
            "symlink path cannot be home or filesystem root: {portable:?}"
        )));
    }
    if !cleaned.starts_with("~/") && !is_absolute_path(&cleaned) {
        return Err(AppError::Vault(format!(
            "symlink path must start with ~/ or be absolute: {portable:?}"
        )));
    }
    // 禁止任何 `..` 路径段
    if cleaned.split('/').any(|seg| seg == "..") {
        return Err(AppError::Vault(format!(
            "symlink path must not contain '..': {portable:?}"
        )));
    }
    // 禁止指向 ~/.agents 或 ~/.agents/skills 及其子目录
    let lowered = symlink_key(&cleaned);
    if lowered == "~/.agents"
        || lowered == "~/.agents/skills"
        || lowered.starts_with("~/.agents/skills/")
    {
        return Err(AppError::Vault(format!(
            "symlink path conflicts with canonical root ~/.agents/skills: {portable:?}"
        )));
    }
    Ok(cleaned)
}

/// 批量校验软链接配置列表：每条语法合法且无重复（忽略大小写与 Unicode 规范化差异）。
pub(crate) fn validate_symlink_targets(targets: &[SymlinkTarget]) -> Result<()> {
    let mut seen: HashSet<String> = HashSet::new();
    for target in targets {
        let cleaned = validate_portable_symlink_syntax(&target.path)?;
        let key = symlink_key(&cleaned);
        if !seen.insert(key) {
            return Err(AppError::Vault(format!(
                "duplicate symlink target path: {:?}",
                target.path
            )));
        }
    }
    Ok(())
}

/// 将可移植路径展开为本机 `PathBuf`，并严格禁止指向 `~/.agents/skills` 自身、其祖先或子目录。
pub(crate) fn resolve_and_validate_symlink_path(portable: &str, home: &Path) -> Result<PathBuf> {
    let cleaned = validate_portable_symlink_syntax(portable)?;
    let resolved = if let Some(rel) = cleaned.strip_prefix("~/") {
        let mut p = home.to_path_buf();
        for seg in rel.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            p.push(seg);
        }
        p
    } else {
        PathBuf::from(&cleaned)
    };

    let canonical_root = canonical_skill_root(home);
    let resolved_norm = normalize_path_for_compare(&resolved);
    let root_norm = normalize_path_for_compare(&canonical_root);

    if resolved_norm == root_norm {
        return Err(AppError::Vault(
            "symlink path cannot be the canonical root ~/.agents/skills".into(),
        ));
    }
    if root_norm.starts_with(&resolved_norm) {
        return Err(AppError::Vault(format!(
            "symlink path cannot be an ancestor of ~/.agents/skills: {portable:?}"
        )));
    }
    if resolved_norm.starts_with(&root_norm) {
        return Err(AppError::Vault(format!(
            "symlink path cannot be inside ~/.agents/skills: {portable:?}"
        )));
    }

    Ok(resolved)
}

fn normalize_path_for_compare(path: &Path) -> PathBuf {
    let cleaned = clean_portable_slashes(&path.to_string_lossy());
    #[cfg(windows)]
    let cleaned = cleaned.to_lowercase();
    PathBuf::from(cleaned)
}

/// 判断路径是否为目录软链接（Unix symlink 或 Windows symlink / junction）。
pub(crate) fn is_dir_link(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        fs::read_link(path).is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// 判断 `link` 是否是指向 `expected` 的软链接/联接。
pub(crate) fn is_link_pointing_to(link: &Path, expected: &Path) -> bool {
    if !is_dir_link(link) {
        return false;
    }
    let Ok(link_real) = fs::canonicalize(link) else {
        return false;
    };
    let Ok(expected_real) = fs::canonicalize(expected) else {
        return false;
    };
    link_real == expected_real
}

#[cfg(unix)]
fn create_dir_link(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link)
        .map_err(|e| AppError::Io(format!("create symlink failed: {e}")))
}

#[cfg(windows)]
fn create_dir_link(target: &Path, link: &Path) -> Result<()> {
    match std::os::windows::fs::symlink_dir(target, link) {
        Ok(()) => Ok(()),
        Err(err) => {
            // 普通 Windows 账户未启用开发者模式时，symlink_dir 返回 ERROR_PRIVILEGE_NOT_HELD (1314)
            if err.kind() == std::io::ErrorKind::PermissionDenied
                || err.raw_os_error() == Some(1314)
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let output = std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(link)
                    .arg(target)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| AppError::Io(format!("create directory junction failed: {e}")))?;
                if output.status.success() {
                    Ok(())
                } else {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    Err(AppError::Io(format!(
                        "create directory junction failed: {}",
                        stderr.trim()
                    )))
                }
            } else {
                Err(AppError::Io(format!("create symlink failed: {err}")))
            }
        }
    }
}

#[cfg(unix)]
fn remove_dir_link(link: &Path) -> Result<()> {
    fs::remove_file(link).map_err(|e| AppError::Io(format!("remove symlink failed: {e}")))
}

#[cfg(windows)]
fn remove_dir_link(link: &Path) -> Result<()> {
    // remove_dir 仅移除 symlink/junction 本身，不会删除目标目录内容
    fs::remove_dir(link).map_err(|e| AppError::Io(format!("remove directory link failed: {e}")))
}

fn is_reserved_entry(name: &str) -> bool {
    matches!(
        name,
        ".system" | ".skill-sync-staging" | ".skill-sync-rollback"
    )
}

fn is_transient_entry(name: &str) -> bool {
    matches!(name, ".skill-sync-staging" | ".skill-sync-rollback")
}

/// 检查单个软链接条目的当前本机状态。
pub(crate) fn inspect_symlink(target: &SymlinkTarget, home: &Path) -> SymlinkEntryStatus {
    let resolved = match resolve_and_validate_symlink_path(&target.path, home) {
        Ok(path) => path,
        Err(error) => {
            return SymlinkEntryStatus {
                path: target.path.clone(),
                label: target.label.clone(),
                resolved_path: String::new(),
                state: SymlinkLinkState::Invalid,
                current_target: None,
                existing_skill_count: 0,
                conflict_skill_names: Vec::new(),
                error: Some(error.to_string()),
            };
        }
    };
    let resolved_path = resolved.to_string_lossy().to_string();
    let canonical_root = canonical_skill_root(home);

    let meta = match fs::symlink_metadata(&resolved) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return SymlinkEntryStatus {
                path: target.path.clone(),
                label: target.label.clone(),
                resolved_path,
                state: SymlinkLinkState::Missing,
                current_target: None,
                existing_skill_count: 0,
                conflict_skill_names: Vec::new(),
                error: None,
            };
        }
        Err(err) => {
            return SymlinkEntryStatus {
                path: target.path.clone(),
                label: target.label.clone(),
                resolved_path,
                state: SymlinkLinkState::Invalid,
                current_target: None,
                existing_skill_count: 0,
                conflict_skill_names: Vec::new(),
                error: Some(err.to_string()),
            };
        }
    };

    if is_dir_link(&resolved) {
        let current_target = fs::read_link(&resolved)
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        if is_link_pointing_to(&resolved, &canonical_root) {
            return SymlinkEntryStatus {
                path: target.path.clone(),
                label: target.label.clone(),
                resolved_path,
                state: SymlinkLinkState::Linked,
                current_target,
                existing_skill_count: 0,
                conflict_skill_names: Vec::new(),
                error: None,
            };
        }
        return SymlinkEntryStatus {
            path: target.path.clone(),
            label: target.label.clone(),
            resolved_path,
            state: SymlinkLinkState::WrongTarget,
            current_target,
            existing_skill_count: 0,
            conflict_skill_names: Vec::new(),
            error: None,
        };
    }

    if meta.is_dir() {
        let (existing_skill_count, conflict_skill_names) =
            inspect_existing_directory(&resolved, &canonical_root);
        return SymlinkEntryStatus {
            path: target.path.clone(),
            label: target.label.clone(),
            resolved_path,
            state: SymlinkLinkState::DirectoryExists,
            current_target: None,
            existing_skill_count,
            conflict_skill_names,
            error: None,
        };
    }

    SymlinkEntryStatus {
        path: target.path.clone(),
        label: target.label.clone(),
        resolved_path,
        state: SymlinkLinkState::FileConflict,
        current_target: None,
        existing_skill_count: 0,
        conflict_skill_names: Vec::new(),
        error: Some("a file already exists at this path".into()),
    }
}

fn inspect_existing_directory(dir: &Path, canonical_root: &Path) -> (usize, Vec<String>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return (0, Vec::new());
    };
    let mut skill_count = 0usize;
    let mut conflicts = Vec::new();
    for entry in read_dir.flatten() {
        let name = match entry.file_name().to_str() {
            Some(n) => n.to_string(),
            None => continue,
        };
        if is_transient_entry(&name) {
            continue;
        }
        let path = entry.path();
        if !is_reserved_entry(&name) && path.is_dir() && path.join("SKILL.md").exists() {
            skill_count += 1;
            if canonical_root.join(&name).exists() {
                conflicts.push(name);
            }
        }
    }
    conflicts.sort();
    (skill_count, conflicts)
}

/// 返回 `~/.agents/skills` 与所有已配置软链接条目的总览。
pub(crate) fn inspect_all_symlinks(targets: &[SymlinkTarget], home: &Path) -> SymlinkOverview {
    let canonical_root = canonical_skill_root(home);
    let exists = canonical_root.exists();
    let readable = exists && fs::read_dir(&canonical_root).is_ok();
    let links = canonicalize_targets(targets)
        .iter()
        .map(|target| inspect_symlink(target, home))
        .collect();
    SymlinkOverview {
        canonical_root: canonical_root.to_string_lossy().to_string(),
        canonical_root_exists: exists,
        canonical_root_readable: readable,
        links,
    }
}

/// 对单个软链接目标执行创建、修复或已有目录的安全汇总迁移。
pub(crate) fn apply_symlink(
    target: &SymlinkTarget,
    home: &Path,
    config_dir: &Path,
    policy: MergeConflictPolicy,
) -> Result<ApplySymlinkResult> {
    let resolved = resolve_and_validate_symlink_path(&target.path, home)?;
    let canonical_root = canonical_skill_root(home);
    fs::create_dir_all(&canonical_root)?;
    let status = inspect_symlink(target, home);

    match status.state {
        SymlinkLinkState::Linked => Ok(ApplySymlinkResult {
            path: target.path.clone(),
            resolved_path: status.resolved_path,
            state: SymlinkLinkState::Linked,
            migrated_skills: Vec::new(),
            skipped_skills: Vec::new(),
            backup_path: None,
            message: None,
        }),
        SymlinkLinkState::Missing => {
            if let Some(parent) = resolved.parent() {
                fs::create_dir_all(parent)?;
            }
            create_dir_link(&canonical_root, &resolved)?;
            Ok(ApplySymlinkResult {
                path: target.path.clone(),
                resolved_path: status.resolved_path,
                state: SymlinkLinkState::Linked,
                migrated_skills: Vec::new(),
                skipped_skills: Vec::new(),
                backup_path: None,
                message: None,
            })
        }
        SymlinkLinkState::WrongTarget => {
            remove_dir_link(&resolved)?;
            create_dir_link(&canonical_root, &resolved)?;
            Ok(ApplySymlinkResult {
                path: target.path.clone(),
                resolved_path: status.resolved_path,
                state: SymlinkLinkState::Linked,
                migrated_skills: Vec::new(),
                skipped_skills: Vec::new(),
                backup_path: None,
                message: None,
            })
        }
        SymlinkLinkState::FileConflict => Err(AppError::Blocked(format!(
            "cannot create symlink because a file exists at {}",
            status.resolved_path
        ))),
        SymlinkLinkState::Invalid => {
            Err(AppError::Blocked(status.error.unwrap_or_else(|| {
                format!("invalid symlink path: {}", target.path)
            })))
        }
        SymlinkLinkState::DirectoryExists => {
            migrate_directory_and_link(target, &resolved, &canonical_root, config_dir, policy)
        }
    }
}

fn migrate_directory_and_link(
    target: &SymlinkTarget,
    dir: &Path,
    canonical_root: &Path,
    config_dir: &Path,
    policy: MergeConflictPolicy,
) -> Result<ApplySymlinkResult> {
    let entries: Vec<(String, PathBuf)> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            if is_transient_entry(&name) {
                return None;
            }
            Some((name, e.path()))
        })
        .collect();

    // 先检查冲突，AbortOnConflict 时在任何修改前失败
    let mut conflicts = Vec::new();
    for (name, _) in &entries {
        if canonical_root.join(name).exists() {
            conflicts.push(name.clone());
        }
    }
    if policy == MergeConflictPolicy::AbortOnConflict && !conflicts.is_empty() {
        conflicts.sort();
        return Err(AppError::Blocked(format!(
            "directory merge conflict for {}: {}",
            target.path,
            conflicts.join(", ")
        )));
    }

    let mut migrated_skills = Vec::new();
    let mut skipped_skills = Vec::new();
    let mut backup_root: Option<PathBuf> = None;

    let ensure_backup_dir = |backup_root: &mut Option<PathBuf>| -> Result<PathBuf> {
        if let Some(existing) = backup_root.as_ref() {
            return Ok(existing.clone());
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| AppError::Vault(format!("system clock error: {e}")))?
            .as_secs();
        let slug = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("skills")
            .to_string();
        let path = symlink_backups_dir(config_dir)
            .join(format!("{timestamp}-{slug}-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&path)?;
        *backup_root = Some(path.clone());
        Ok(path)
    };

    for (name, src) in &entries {
        let dst = canonical_root.join(name);
        let is_skill = !is_reserved_entry(name) && src.is_dir() && src.join("SKILL.md").exists();
        if dst.exists() {
            match policy {
                MergeConflictPolicy::SkipExisting => {
                    let bdir = ensure_backup_dir(&mut backup_root)?;
                    copy_entry(src, &bdir.join(name))?;
                    if is_skill {
                        skipped_skills.push(name.clone());
                    }
                }
                MergeConflictPolicy::OverwriteTarget => {
                    let bdir = ensure_backup_dir(&mut backup_root)?;
                    copy_entry(&dst, &bdir.join(name))?;
                    remove_entry(&dst)?;
                    copy_entry(src, &dst)?;
                    if is_skill {
                        migrated_skills.push(name.clone());
                    }
                }
                MergeConflictPolicy::AbortOnConflict => unreachable!(),
            }
        } else {
            copy_entry(src, &dst)?;
            if is_skill {
                migrated_skills.push(name.clone());
            }
        }
    }

    // 原子移开原目录并创建软链接；失败时立即还原原目录
    let parent = dir
        .parent()
        .ok_or_else(|| AppError::Vault("symlink path has no parent directory".into()))?;
    let dir_name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("skills");
    let old_path = parent.join(format!(
        ".{dir_name}.skill-sync-old-{}",
        Uuid::new_v4().simple()
    ));
    fs::rename(dir, &old_path)?;
    if let Err(err) = create_dir_link(canonical_root, dir) {
        drop(fs::rename(&old_path, dir));
        return Err(err);
    }
    drop(fs::remove_dir_all(&old_path));

    Ok(ApplySymlinkResult {
        path: target.path.clone(),
        resolved_path: dir.to_string_lossy().to_string(),
        state: SymlinkLinkState::Linked,
        migrated_skills,
        skipped_skills,
        backup_path: backup_root.map(|p| p.to_string_lossy().to_string()),
        message: None,
    })
}

fn copy_entry(src: &Path, dst: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        // 遇到目录内子软链接时跟随目标内容或复制符号链接目标
        let target = fs::read_link(src)?;
        if src.is_dir() {
            copy_dir_recursive(src, dst)?;
        } else {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            if src.exists() {
                fs::copy(src, dst)?;
            } else {
                return Err(AppError::Io(format!(
                    "broken symlink while migrating {}: {:?}",
                    src.display(),
                    target
                )));
            }
        }
        return Ok(());
    }
    if meta.is_dir() {
        copy_dir_recursive(src, dst)
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        Ok(())
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        copy_entry(&entry.path(), &dst.join(name))?;
    }
    Ok(())
}

fn remove_entry(path: &Path) -> Result<()> {
    if is_dir_link(path) {
        return remove_dir_link(path);
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// 返回本机软链接合并冲突备份根目录。
fn symlink_backups_dir(config_dir: &Path) -> PathBuf {
    config_dir.join(SYMLINK_BACKUPS_DIR)
}

fn is_os_metadata_file(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db")
}

/// 统计普通文件与目录字节数，遇到软链接时直接忽略避免越界跟随。
fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if meta.is_dir() {
        let Ok(read_dir) = fs::read_dir(path) else {
            return 0;
        };
        return read_dir
            .flatten()
            .map(|entry| dir_size_bytes(&entry.path()))
            .sum();
    }
    0
}

/// 读取本机软链接合并冲突备份目录的条目数与占用空间。
pub(crate) fn inspect_symlink_backups(config_dir: &Path) -> SymlinkBackupStats {
    let root = symlink_backups_dir(config_dir);
    let path_str = root.to_string_lossy().to_string();
    let Ok(meta) = fs::symlink_metadata(&root) else {
        return SymlinkBackupStats {
            path: path_str,
            exists: false,
            entries: 0,
            bytes: 0,
        };
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return SymlinkBackupStats {
            path: path_str,
            exists: false,
            entries: 0,
            bytes: 0,
        };
    }

    let mut entries = 0usize;
    let mut bytes = 0u64;
    if let Ok(read_dir) = fs::read_dir(&root) {
        for entry in read_dir.flatten() {
            if entry.file_name().to_str().is_some_and(is_os_metadata_file) {
                continue;
            }
            entries += 1;
            bytes += dir_size_bytes(&entry.path());
        }
    }
    SymlinkBackupStats {
        path: path_str,
        exists: true,
        entries,
        bytes,
    }
}

/// 清空本机软链接合并冲突备份目录，返回删除的备份条目数。
pub(crate) fn clear_symlink_backups(config_dir: &Path) -> Result<usize> {
    let root = symlink_backups_dir(config_dir);
    let meta = match fs::symlink_metadata(&root) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(AppError::Blocked(
            "symlink backup path is not a regular directory".into(),
        ));
    }

    let mut removed = 0usize;
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let is_metadata = entry.file_name().to_str().is_some_and(is_os_metadata_file);
        remove_entry(&entry.path())?;
        if !is_metadata {
            removed += 1;
        }
    }
    drop(fs::remove_dir(&root));
    Ok(removed)
}

/// 仅对 `Missing` 状态自动创建软链接；非空目录/错误指向/文件冲突不强行覆盖，返回 warning。
pub(crate) fn auto_apply_missing_symlinks(
    targets: &[SymlinkTarget],
    home: &Path,
    config_dir: &Path,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for target in canonicalize_targets(targets) {
        let status = inspect_symlink(&target, home);
        match status.state {
            SymlinkLinkState::Linked => {}
            SymlinkLinkState::Missing => {
                if let Err(error) = apply_symlink(
                    &target,
                    home,
                    config_dir,
                    MergeConflictPolicy::AbortOnConflict,
                ) {
                    warnings.push(format!("symlink {}: failed to link ({error})", target.path));
                }
            }
            SymlinkLinkState::DirectoryExists => {
                warnings.push(format!(
                    "symlink {}: existing directory needs manual merge in Settings",
                    target.path
                ));
            }
            SymlinkLinkState::WrongTarget => {
                warnings.push(format!(
                    "symlink {}: points to another target; repair it in Settings",
                    target.path
                ));
            }
            SymlinkLinkState::FileConflict => {
                warnings.push(format!(
                    "symlink {}: blocked by an existing file",
                    target.path
                ));
            }
            SymlinkLinkState::Invalid => {
                warnings.push(format!(
                    "symlink {}: invalid path ({})",
                    target.path,
                    status.error.unwrap_or_default()
                ));
            }
        }
    }
    warnings
}

/// 安全移除软链接本身；若目标不是软链接（例如普通目录），绝不删除，返回 `Ok(false)`。
pub(crate) fn unlink_symlink(portable_path: &str, home: &Path) -> Result<bool> {
    let resolved = resolve_and_validate_symlink_path(portable_path, home)?;
    if !is_dir_link(&resolved) {
        return Ok(false);
    }
    remove_dir_link(&resolved)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_skill(dir: &Path, folder: &str, content: &str) {
        let skill_dir = dir.join(folder);
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(
            skill_dir.join("SKILL.md"),
            format!("---\nname: {folder}\ndescription: {content}\n---\n{content}\n"),
        )
        .unwrap();
    }

    #[test]
    fn normalizes_paths_under_home_and_rejects_cycles() {
        let home = tempdir_home();
        let abs = home.path().join(".claude").join("skills");
        assert_eq!(
            normalize_symlink_path(&abs.to_string_lossy(), home.path()).unwrap(),
            "~/.claude/skills"
        );
        assert_eq!(
            normalize_symlink_path("~/.codex/skills/", home.path()).unwrap(),
            "~/.codex/skills"
        );

        for bad in [
            "",
            "~",
            "/",
            "relative/path",
            "~/.agents",
            "~/.agents/skills",
            "~/.agents/skills/sub",
            "~/.claude/../.agents/skills",
        ] {
            assert!(
                normalize_symlink_path(bad, home.path()).is_err(),
                "expected error for {bad:?}"
            );
        }
    }

    #[test]
    fn canonicalize_deduplicates_and_keeps_label() {
        let out = canonicalize_targets(&[
            SymlinkTarget {
                path: "~/.codex/skills/".into(),
                label: None,
            },
            SymlinkTarget {
                path: "~/.Codex/skills".into(),
                label: Some("Codex".into()),
            },
            SymlinkTarget {
                path: "~/.claude/skills".into(),
                label: Some("Claude".into()),
            },
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].path, "~/.claude/skills");
        assert_eq!(out[1].label.as_deref(), Some("Codex"));
    }

    #[test]
    fn creates_missing_symlink_and_unlink_preserves_canonical_root() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let canonical = canonical_skill_root(home.path());
        make_skill(&canonical, "alpha", "keep me");

        let target = SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: Some("Claude".into()),
        };
        assert_eq!(
            inspect_symlink(&target, home.path()).state,
            SymlinkLinkState::Missing
        );

        let res = apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::SkipExisting,
        )
        .unwrap();
        assert_eq!(res.state, SymlinkLinkState::Linked);
        assert_eq!(
            inspect_symlink(&target, home.path()).state,
            SymlinkLinkState::Linked
        );
        assert!(home.path().join(".claude/skills/alpha/SKILL.md").exists());

        assert!(unlink_symlink("~/.claude/skills", home.path()).unwrap());
        assert_eq!(
            inspect_symlink(&target, home.path()).state,
            SymlinkLinkState::Missing
        );
        assert!(canonical.join("alpha/SKILL.md").exists());
    }

    #[test]
    fn migrates_directory_skip_existing_and_backs_up_conflict() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let canonical = canonical_skill_root(home.path());
        make_skill(&canonical, "shared", "canonical version");

        let claude = home.path().join(".claude/skills");
        make_skill(&claude, "shared", "claude version");
        make_skill(&claude, "only-claude", "unique");
        fs::create_dir_all(claude.join(".system/builtin")).unwrap();
        fs::write(claude.join(".system/builtin/info.txt"), "sys").unwrap();

        let target = SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: None,
        };
        let status = inspect_symlink(&target, home.path());
        assert_eq!(status.state, SymlinkLinkState::DirectoryExists);
        assert_eq!(status.existing_skill_count, 2);
        assert_eq!(status.conflict_skill_names, vec!["shared"]);

        let res = apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::SkipExisting,
        )
        .unwrap();
        assert_eq!(res.state, SymlinkLinkState::Linked);
        assert_eq!(res.migrated_skills, vec!["only-claude"]);
        assert_eq!(res.skipped_skills, vec!["shared"]);
        assert!(res.backup_path.is_some());
        assert!(canonical.join("only-claude/SKILL.md").exists());
        assert!(canonical.join(".system/builtin/info.txt").exists());
        assert!(fs::read_to_string(canonical.join("shared/SKILL.md"))
            .unwrap()
            .contains("canonical version"));
    }

    #[test]
    fn migrates_directory_overwrite_and_abort_on_conflict() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let canonical = canonical_skill_root(home.path());
        make_skill(&canonical, "shared", "canonical version");

        let codex = home.path().join(".codex/skills");
        make_skill(&codex, "shared", "codex version");

        let target = SymlinkTarget {
            path: "~/.codex/skills".into(),
            label: None,
        };
        assert!(apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::AbortOnConflict
        )
        .is_err());
        assert_eq!(
            inspect_symlink(&target, home.path()).state,
            SymlinkLinkState::DirectoryExists
        );

        let res = apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::OverwriteTarget,
        )
        .unwrap();
        assert_eq!(res.state, SymlinkLinkState::Linked);
        assert!(res.backup_path.is_some());
        assert!(fs::read_to_string(canonical.join("shared/SKILL.md"))
            .unwrap()
            .contains("codex version"));
    }

    #[test]
    fn repairs_wrong_target_and_rejects_file_conflict() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let claude = home.path().join(".claude/skills");
        fs::create_dir_all(claude.parent().unwrap()).unwrap();
        create_dir_link(other.path(), &claude).unwrap();

        let target = SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: None,
        };
        assert_eq!(
            inspect_symlink(&target, home.path()).state,
            SymlinkLinkState::WrongTarget
        );
        let res = apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::AbortOnConflict,
        )
        .unwrap();
        assert_eq!(res.state, SymlinkLinkState::Linked);

        let file_target_path = home.path().join(".cursor/skills");
        fs::create_dir_all(file_target_path.parent().unwrap()).unwrap();
        fs::write(&file_target_path, "not a dir").unwrap();
        let file_target = SymlinkTarget {
            path: "~/.cursor/skills".into(),
            label: None,
        };
        assert_eq!(
            inspect_symlink(&file_target, home.path()).state,
            SymlinkLinkState::FileConflict
        );
        assert!(apply_symlink(
            &file_target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::SkipExisting
        )
        .is_err());
        assert!(!unlink_symlink("~/.cursor/skills", home.path()).unwrap());
        assert!(file_target_path.exists());
    }

    #[test]
    fn auto_apply_only_links_missing_and_warns_for_existing_dir() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let codex = home.path().join(".codex/skills");
        make_skill(&codex, "existing", "stay");

        let warnings = auto_apply_missing_symlinks(
            &[
                SymlinkTarget {
                    path: "~/.claude/skills".into(),
                    label: None,
                },
                SymlinkTarget {
                    path: "~/.codex/skills".into(),
                    label: None,
                },
            ],
            home.path(),
            cfg.path(),
        );
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("~/.codex/skills"));
        assert!(is_link_pointing_to(
            &home.path().join(".claude/skills"),
            &canonical_skill_root(home.path())
        ));
        assert!(!is_dir_link(&codex));
    }

    #[test]
    fn inspect_symlink_backups_reports_empty_when_missing() {
        let cfg = tempfile::tempdir().unwrap();
        let stats = inspect_symlink_backups(cfg.path());
        assert!(!stats.exists);
        assert_eq!(stats.entries, 0);
        assert_eq!(stats.bytes, 0);
        assert_eq!(clear_symlink_backups(cfg.path()).unwrap(), 0);
    }

    #[test]
    fn inspect_and_clear_symlink_backups_after_conflict_merge() {
        let home = tempdir_home();
        let cfg = tempfile::tempdir().unwrap();
        let canonical = canonical_skill_root(home.path());
        make_skill(&canonical, "shared", "canonical version");

        let claude = home.path().join(".claude/skills");
        make_skill(&claude, "shared", "claude version");

        let target = SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: None,
        };
        let res = apply_symlink(
            &target,
            home.path(),
            cfg.path(),
            MergeConflictPolicy::SkipExisting,
        )
        .unwrap();
        assert!(res.backup_path.is_some());

        let stats = inspect_symlink_backups(cfg.path());
        assert!(stats.exists);
        assert_eq!(stats.entries, 1);
        assert!(stats.bytes > 0);

        // 操作系统元数据文件不计入备份数量
        fs::write(symlink_backups_dir(cfg.path()).join(".DS_Store"), b"meta").unwrap();
        let stats_with_meta = inspect_symlink_backups(cfg.path());
        assert_eq!(stats_with_meta.entries, 1);

        assert_eq!(clear_symlink_backups(cfg.path()).unwrap(), 1);
        let after = inspect_symlink_backups(cfg.path());
        assert!(!after.exists);
        assert_eq!(after.entries, 0);
        assert_eq!(after.bytes, 0);

        // 清理备份不会影响主目录或已建立的软链接
        assert!(canonical.join("shared/SKILL.md").exists());
        assert!(is_link_pointing_to(&claude, &canonical));
    }

    #[test]
    fn clear_symlink_backups_rejects_file_or_symlink() {
        let cfg = tempfile::tempdir().unwrap();
        fs::write(symlink_backups_dir(cfg.path()), b"not a directory").unwrap();
        assert!(matches!(
            clear_symlink_backups(cfg.path()),
            Err(AppError::Blocked(_))
        ));
    }

    fn tempdir_home() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }
}
