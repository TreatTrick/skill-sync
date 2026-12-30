// 软链接管理命令：总览、添加、单条/批量创建或迁移、移除，以及目录选择器。

use serde::Serialize;
use tauri_plugin_dialog::DialogExt;

use super::*;
use crate::symlink::{
    apply_symlink, canonicalize_targets, clear_symlink_backups as clear_symlink_backups_impl,
    inspect_all_symlinks, inspect_symlink_backups, normalize_symlink_path, symlink_key,
    unlink_symlink, ApplySymlinkResult, MergeConflictPolicy, SymlinkBackupStats, SymlinkOverview,
    SymlinkTarget,
};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SymlinkMutationResponse {
    pub overview: SymlinkOverview,
    pub apply_result: Option<ApplySymlinkResult>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SymlinkBatchApplyResponse {
    pub overview: SymlinkOverview,
    pub results: Vec<ApplySymlinkResult>,
}

#[tauri::command]
pub(crate) async fn get_symlink_overview(state: State<'_, AppRuntime>) -> Result<SymlinkOverview> {
    let result = async {
        let _gate = state.gate.inner.read().await;
        let config = load_config().await?;
        let home = dirs::home_dir().ok_or_else(|| AppError::Config("home not found".into()))?;
        let symlinks = config.symlinks;
        run_blocking(move || Ok(inspect_all_symlinks(&symlinks, &home))).await
    }
    .await;
    log_command_result("get_symlink_overview", result)
}

#[tauri::command]
pub(crate) async fn add_symlink_target(
    state: State<'_, AppRuntime>,
    path: String,
    label: Option<String>,
    apply_now: bool,
    conflict_policy: Option<MergeConflictPolicy>,
) -> Result<SymlinkMutationResponse> {
    let result = async {
        let _gate = state.gate.inner.write().await;
        ensure_no_pending_recovery().await?;
        let config_dir = config_dir()?;
        let home = dirs::home_dir().ok_or_else(|| AppError::Config("home not found".into()))?;
        let mut config = load_config().await?;

        let normalized = normalize_symlink_path(&path, &home)?;
        let key = symlink_key(&normalized);
        if config.symlinks.iter().any(|t| symlink_key(&t.path) == key) {
            return Err(AppError::Blocked(format!(
                "symlink target already configured: {normalized}"
            )));
        }

        let clean_label = label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let target = SymlinkTarget {
            path: normalized,
            label: clean_label,
        };
        config.symlinks.push(target.clone());
        config.symlinks = canonicalize_targets(&config.symlinks);
        let symlinks_snapshot = config.symlinks.clone();
        let policy = conflict_policy.unwrap_or(MergeConflictPolicy::SkipExisting);

        run_blocking({
            let config_dir = config_dir.clone();
            move || config.save_to(&config_dir)
        })
        .await?;

        let (overview, apply_result) = run_blocking(move || {
            let apply_result = if apply_now {
                Some(apply_symlink(&target, &home, &config_dir, policy)?)
            } else {
                None
            };
            let overview = inspect_all_symlinks(&symlinks_snapshot, &home);
            Ok((overview, apply_result))
        })
        .await?;

        Ok(SymlinkMutationResponse {
            overview,
            apply_result,
        })
    }
    .await;
    log_command_result("add_symlink_target", result)
}

#[tauri::command]
pub(crate) async fn apply_symlink_target(
    state: State<'_, AppRuntime>,
    path: String,
    conflict_policy: Option<MergeConflictPolicy>,
) -> Result<SymlinkMutationResponse> {
    let result = async {
        let _gate = state.gate.inner.write().await;
        ensure_no_pending_recovery().await?;
        let config_dir = config_dir()?;
        let home = dirs::home_dir().ok_or_else(|| AppError::Config("home not found".into()))?;
        let config = load_config().await?;
        let key = symlink_key(&path);
        let target = config
            .symlinks
            .iter()
            .find(|t| symlink_key(&t.path) == key)
            .cloned()
            .ok_or_else(|| AppError::Blocked(format!("symlink target not configured: {path}")))?;
        let symlinks_snapshot = config.symlinks.clone();
        let policy = conflict_policy.unwrap_or(MergeConflictPolicy::SkipExisting);

        let (overview, apply_result) = run_blocking(move || {
            let apply_result = apply_symlink(&target, &home, &config_dir, policy)?;
            let overview = inspect_all_symlinks(&symlinks_snapshot, &home);
            Ok((overview, Some(apply_result)))
        })
        .await?;

        Ok(SymlinkMutationResponse {
            overview,
            apply_result,
        })
    }
    .await;
    log_command_result("apply_symlink_target", result)
}

#[tauri::command]
pub(crate) async fn apply_all_symlinks(
    state: State<'_, AppRuntime>,
    conflict_policy: Option<MergeConflictPolicy>,
) -> Result<SymlinkBatchApplyResponse> {
    let result = async {
        let _gate = state.gate.inner.write().await;
        ensure_no_pending_recovery().await?;
        let config_dir = config_dir()?;
        let home = dirs::home_dir().ok_or_else(|| AppError::Config("home not found".into()))?;
        let config = load_config().await?;
        let symlinks = canonicalize_targets(&config.symlinks);
        let policy = conflict_policy.unwrap_or(MergeConflictPolicy::SkipExisting);

        let (overview, results) = run_blocking(move || {
            let mut results = Vec::new();
            for target in &symlinks {
                match apply_symlink(target, &home, &config_dir, policy) {
                    Ok(res) => results.push(res),
                    Err(err) => {
                        let status = crate::symlink::inspect_symlink(target, &home);
                        results.push(ApplySymlinkResult {
                            path: target.path.clone(),
                            resolved_path: status.resolved_path,
                            state: status.state,
                            migrated_skills: Vec::new(),
                            skipped_skills: Vec::new(),
                            backup_path: None,
                            message: Some(err.to_string()),
                        });
                    }
                }
            }
            let overview = inspect_all_symlinks(&symlinks, &home);
            Ok((overview, results))
        })
        .await?;

        Ok(SymlinkBatchApplyResponse { overview, results })
    }
    .await;
    log_command_result("apply_all_symlinks", result)
}

#[tauri::command]
pub(crate) async fn remove_symlink_target(
    state: State<'_, AppRuntime>,
    path: String,
    unlink_local: bool,
) -> Result<SymlinkOverview> {
    let result = async {
        let _gate = state.gate.inner.write().await;
        ensure_no_pending_recovery().await?;
        let config_dir = config_dir()?;
        let home = dirs::home_dir().ok_or_else(|| AppError::Config("home not found".into()))?;
        let mut config = load_config().await?;
        let key = symlink_key(&path);
        let removed = config
            .symlinks
            .iter()
            .find(|t| symlink_key(&t.path) == key)
            .cloned()
            .ok_or_else(|| AppError::Blocked(format!("symlink target not configured: {path}")))?;

        config.symlinks.retain(|t| symlink_key(&t.path) != key);
        let symlinks_snapshot = config.symlinks.clone();

        run_blocking({
            let config_dir = config_dir.clone();
            move || config.save_to(&config_dir)
        })
        .await?;

        run_blocking(move || {
            if unlink_local {
                let _ = unlink_symlink(&removed.path, &home)?;
            }
            Ok(inspect_all_symlinks(&symlinks_snapshot, &home))
        })
        .await
    }
    .await;
    log_command_result("remove_symlink_target", result)
}

#[tauri::command]
pub(crate) async fn get_symlink_backup_stats(
    state: State<'_, AppRuntime>,
) -> Result<SymlinkBackupStats> {
    let result = async {
        let _gate = state.gate.inner.read().await;
        let config_dir = config_dir()?;
        run_blocking(move || Ok(inspect_symlink_backups(&config_dir))).await
    }
    .await;
    log_command_result("get_symlink_backup_stats", result)
}

#[tauri::command]
pub(crate) async fn clear_symlink_backups(
    state: State<'_, AppRuntime>,
) -> Result<SymlinkBackupStats> {
    let result = async {
        let _gate = state.gate.inner.write().await;
        let config_dir = config_dir()?;
        run_blocking(move || {
            clear_symlink_backups_impl(&config_dir)?;
            Ok(inspect_symlink_backups(&config_dir))
        })
        .await
    }
    .await;
    log_command_result("clear_symlink_backups", result)
}

#[tauri::command]
pub(crate) async fn pick_symlink_directory(app: AppHandle) -> Result<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |folder| {
        drop(tx.send(folder.map(|f| f.to_string())));
    });
    match rx.await {
        Ok(selected) => Ok(selected),
        Err(_) => Ok(None),
    }
}
