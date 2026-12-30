// 远端 vault manifest DTO 与校验。Task 8/10 接入前，非测试构建中为 dead code，整模块 allow。

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::errors::{AppError, Result};
use crate::portable_path::validate_component;
use crate::skill::{normalize_skill_name, SkillNamespace};
use crate::symlink::{validate_symlink_targets, SymlinkTarget};
use unicode_normalization::UnicodeNormalization;

pub(crate) const SCHEMA_VERSION: u32 = 2;

/// 远端 vault manifest 中的单个 skill 条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct VaultSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub namespace: SkillNamespace,
    pub folder_name: String,
    pub hash: String,
    pub blob: String,
    pub size: u64,
    pub updated_at: String,
    pub updated_by: String,
}

/// 远端 `manifest.json` 的 DTO，使用 BTreeMap 保证稳定序列化。
/// schema 2：仅保存 `agents` 全局目录中的 skills，以及同步到其他工具目录的 `symlinks` 配置。
/// 读取时兼容 schema 1（将旧 `codex:*` / `claude-code:*` 折叠为 `agents:*`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct VaultManifest {
    pub schema: u32,
    pub updated_at: String,
    pub updated_by: String,
    #[serde(deserialize_with = "deserialize_skills_map", default)]
    pub skills: BTreeMap<String, VaultSkill>,
    #[serde(default)]
    pub symlinks: Vec<SymlinkTarget>,
}

impl VaultManifest {
    /// 构造空 manifest（schema 2，无 skill，无 symlink）。
    pub(crate) fn empty(device_id: &str) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            updated_at: String::new(),
            updated_by: device_id.to_string(),
            skills: BTreeMap::new(),
            symlinks: Vec::new(),
        }
    }

    /// 解析远端 manifest JSON 的唯一入口；任何单项校验失败都使整个 manifest 无效。
    /// adapter 不得直接调用 `serde_json::from_slice::<VaultManifest>` 绕过校验。
    pub(crate) fn parse_validated(bytes: &[u8]) -> Result<Self> {
        let header: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|e| AppError::Vault(format!("invalid manifest json: {e}")))?;
        let schema = header
            .get("schema")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| AppError::Vault("manifest missing numeric schema".into()))?;
        let manifest = match schema {
            1 => parse_legacy_v1_manifest(bytes)?,
            2 => {
                let m: VaultManifest = serde_json::from_slice(bytes)
                    .map_err(|e| AppError::Vault(format!("invalid manifest json: {e}")))?;
                m
            }
            other => {
                return Err(AppError::Vault(format!(
                    "unsupported manifest schema: {other}"
                )));
            }
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// 序列化自身并通过现有 parser 校验，返回确定性字节。
    /// 同时用于 GitHub commit preflight 与预期 next_manifest 的 SHA-256。
    pub(crate) fn validated_bytes(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self)
            .map_err(|e| AppError::Vault(format!("manifest serialize failed: {e}")))?;
        VaultManifest::parse_validated(&bytes)?;
        Ok(bytes)
    }

    fn validate(&self) -> Result<()> {
        if self.schema != 1 && self.schema != SCHEMA_VERSION {
            let schema = self.schema;
            return Err(AppError::Vault(format!(
                "unsupported manifest schema: {schema}"
            )));
        }
        validate_symlink_targets(&self.symlinks)?;
        let mut folder_collision: HashSet<(SkillNamespace, String)> = HashSet::new();
        for (key, skill) in &self.skills {
            if key != &skill.id {
                return Err(AppError::Vault(format!(
                    "manifest skill key {key:?} != id {:?}",
                    skill.id
                )));
            }
            validate_skill_entry(skill)?;
            let collision = folder_collision_key(&skill.folder_name);
            if !folder_collision.insert((skill.namespace, collision.clone())) {
                return Err(AppError::Vault(format!(
                    "manifest folder_name collision: {collision:?}"
                )));
            }
        }
        Ok(())
    }
}

/// 兼容解析 schema 1 的老 Vault：允许 `agents` / `codex` / `claude-code` namespace，
/// 将所有条目折叠到单一 `agents:<name>`，并在同 id 冲突时优先保留原 `agents` 条目或较新的 `updated_at`。
fn parse_legacy_v1_manifest(bytes: &[u8]) -> Result<VaultManifest> {
    #[derive(Deserialize)]
    struct LegacyVaultSkill {
        id: String,
        name: String,
        description: String,
        namespace: String,
        folder_name: String,
        hash: String,
        blob: String,
        size: u64,
        updated_at: String,
        updated_by: String,
    }

    #[derive(Deserialize)]
    struct LegacyVaultManifest {
        updated_at: String,
        updated_by: String,
        #[serde(default)]
        skills: BTreeMap<String, LegacyVaultSkill>,
    }

    let legacy: LegacyVaultManifest = serde_json::from_slice(bytes)
        .map_err(|e| AppError::Vault(format!("invalid legacy manifest json: {e}")))?;
    let mut skills: BTreeMap<String, (VaultSkill, bool)> = BTreeMap::new();
    for (key, raw) in legacy.skills {
        if key != raw.id {
            return Err(AppError::Vault(format!(
                "manifest skill key {key:?} != id {:?}",
                raw.id
            )));
        }
        if !matches!(raw.namespace.as_str(), "agents" | "codex" | "claude-code") {
            return Err(AppError::Vault(format!(
                "invalid legacy skill namespace: {:?}",
                raw.namespace
            )));
        }
        let (prefix, suffix) = raw.id.split_once(':').ok_or_else(|| {
            AppError::Vault(format!(
                "skill id missing namespace separator: {:?}",
                raw.id
            ))
        })?;
        if prefix != raw.namespace {
            return Err(AppError::Vault(format!(
                "skill id namespace {prefix:?} != field {:?}",
                raw.namespace
            )));
        }
        let norm_suffix = normalize_skill_name(suffix);
        if norm_suffix.is_empty() {
            return Err(AppError::Vault(format!(
                "skill id has empty name: {:?}",
                raw.id
            )));
        }
        let was_agents = raw.namespace == "agents";
        let folded_id = format!("agents:{norm_suffix}");
        let converted = VaultSkill {
            id: folded_id.clone(),
            name: raw.name,
            description: raw.description,
            namespace: SkillNamespace::Agents,
            folder_name: raw.folder_name,
            hash: raw.hash,
            blob: raw.blob,
            size: raw.size,
            updated_at: raw.updated_at,
            updated_by: raw.updated_by,
        };
        validate_skill_entry(&converted)?;
        match skills.get(&folded_id) {
            None => {
                skills.insert(folded_id, (converted, was_agents));
            }
            Some((existing, existing_was_agents)) => {
                let replace = (was_agents && !*existing_was_agents)
                    || (was_agents == *existing_was_agents
                        && converted.updated_at > existing.updated_at);
                if replace {
                    skills.insert(folded_id, (converted, was_agents));
                }
            }
        }
    }
    let folded_map = skills.into_iter().map(|(k, (v, _))| (k, v)).collect();
    Ok(VaultManifest {
        schema: 1,
        updated_at: legacy.updated_at,
        updated_by: legacy.updated_by,
        skills: folded_map,
        symlinks: Vec::new(),
    })
}

/// 校验单个 skill 条目：id 前缀与 namespace 一致、hash/blob/size/folder_name 合法。
fn validate_skill_entry(skill: &VaultSkill) -> Result<()> {
    let namespace_value = namespace_ser_value(skill.namespace);
    let (prefix, name) = skill.id.split_once(':').ok_or_else(|| {
        AppError::Vault(format!(
            "skill id missing namespace separator: {:?}",
            skill.id
        ))
    })?;
    if prefix != namespace_value {
        return Err(AppError::Vault(format!(
            "skill id namespace {prefix:?} != field {namespace_value:?} (id={:?})",
            skill.id
        )));
    }
    if name.is_empty() {
        return Err(AppError::Vault(format!(
            "skill id has empty name: {:?}",
            skill.id
        )));
    }

    let hex = skill.hash.strip_prefix("sha256:").ok_or_else(|| {
        AppError::Vault(format!(
            "invalid hash (no sha256: prefix): {:?}",
            skill.hash
        ))
    })?;
    if hex.len() != 64 || !hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Err(AppError::Vault(format!(
            "invalid hash (expect sha256:64 lowercase hex): {:?}",
            skill.hash
        )));
    }
    let expected_blob = format!("blobs/sha256/{hex}.skill.zip");
    if skill.blob != expected_blob {
        return Err(AppError::Vault(format!(
            "blob {:?} != expected {expected_blob:?}",
            skill.blob
        )));
    }
    if skill.size == 0 {
        return Err(AppError::Vault(format!(
            "skill size must be > 0: {:?}",
            skill.id
        )));
    }
    validate_component(&skill.folder_name)?;
    Ok(())
}

fn namespace_ser_value(ns: SkillNamespace) -> &'static str {
    match ns {
        SkillNamespace::Agents => "agents",
    }
}

/// folder_name 的 NFC + lowercase 折叠 collision key。
fn folder_collision_key(folder_name: &str) -> String {
    folder_name.nfc().collect::<String>().to_lowercase()
}

/// 自定义 skills map 反序列化：遇重复 skill key 返回错误。
/// BTreeMap 默认会静默保留最后一个 entry，必须显式拒绝重复 key。
fn deserialize_skills_map<'de, D>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, VaultSkill>, D::Error>
where
    D: Deserializer<'de>,
{
    struct SkillsVisitor;

    impl<'de> Visitor<'de> for SkillsVisitor {
        type Value = BTreeMap<String, VaultSkill>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a skills map")
        }

        fn visit_map<A: MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut skills = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                if skills.contains_key(&key) {
                    return Err(de::Error::custom(format!("duplicate skill key: {key}")));
                }
                let value: VaultSkill = map.next_value()?;
                skills.insert(key, value);
            }
            Ok(skills)
        }
    }

    deserializer.deserialize_map(SkillsVisitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH_A: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const BLOB_A: &str =
        "blobs/sha256/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.skill.zip";

    fn valid_skill() -> VaultSkill {
        VaultSkill {
            id: "agents:ponytail".into(),
            name: "ponytail".into(),
            description: "desc".into(),
            namespace: SkillNamespace::Agents,
            folder_name: "ponytail".into(),
            hash: HASH_A.into(),
            blob: BLOB_A.into(),
            size: 123,
            updated_at: "2026-07-07T13:00:00Z".into(),
            updated_by: "device-a".into(),
        }
    }

    fn valid_skill_value() -> serde_json::Value {
        serde_json::json!({
            "id": "agents:ponytail",
            "name": "ponytail",
            "description": "desc",
            "namespace": "agents",
            "folder_name": "ponytail",
            "hash": HASH_A,
            "blob": BLOB_A,
            "size": 123,
            "updated_at": "2026-07-07T13:00:00Z",
            "updated_by": "device-a",
        })
    }

    fn manifest_with(skill_key: &str, skill: serde_json::Value) -> String {
        let mut skills = serde_json::Map::new();
        skills.insert(skill_key.to_string(), skill);
        let manifest = serde_json::json!({
            "schema": 2,
            "updated_at": "",
            "updated_by": "device-a",
            "skills": serde_json::Value::Object(skills),
            "symlinks": [],
        });
        serde_json::to_string(&manifest).unwrap()
    }

    #[test]
    fn manifest_roundtrip_preserves_skill_entry_and_symlinks() {
        let mut manifest = VaultManifest::empty("device-a");
        manifest
            .skills
            .insert("agents:ponytail".into(), valid_skill());
        manifest.symlinks.push(SymlinkTarget {
            path: "~/.claude/skills".into(),
            label: Some("Claude Code".into()),
        });
        let text = serde_json::to_string(&manifest).unwrap();
        let back = VaultManifest::parse_validated(text.as_bytes()).unwrap();
        assert_eq!(back.schema, 2);
        assert_eq!(back.skills["agents:ponytail"].hash, HASH_A);
        assert_eq!(back.symlinks.len(), 1);
        assert_eq!(back.symlinks[0].path, "~/.claude/skills");
    }

    #[test]
    fn manifest_valid_parses_successfully() {
        let json = manifest_with("agents:ponytail", valid_skill_value());
        assert!(VaultManifest::parse_validated(json.as_bytes()).is_ok());
    }

    #[test]
    fn manifest_folds_legacy_schema_1_namespaces_to_agents() {
        let mut codex_skill = valid_skill_value();
        codex_skill["id"] = serde_json::json!("codex:shared");
        codex_skill["name"] = serde_json::json!("shared");
        codex_skill["namespace"] = serde_json::json!("codex");
        codex_skill["folder_name"] = serde_json::json!("shared");
        codex_skill["updated_at"] = serde_json::json!("2026-07-08T00:00:00Z");

        let mut claude_skill = valid_skill_value();
        claude_skill["id"] = serde_json::json!("claude-code:only-claude");
        claude_skill["name"] = serde_json::json!("only-claude");
        claude_skill["namespace"] = serde_json::json!("claude-code");
        claude_skill["folder_name"] = serde_json::json!("only-claude");

        let mut agents_skill = valid_skill_value();
        agents_skill["id"] = serde_json::json!("agents:shared");
        agents_skill["name"] = serde_json::json!("shared");
        agents_skill["namespace"] = serde_json::json!("agents");
        agents_skill["folder_name"] = serde_json::json!("shared");
        agents_skill["updated_at"] = serde_json::json!("2026-07-07T00:00:00Z");

        let manifest = serde_json::json!({
            "schema": 1,
            "updated_at": "",
            "updated_by": "device-a",
            "skills": {
                "codex:shared": codex_skill,
                "claude-code:only-claude": claude_skill,
                "agents:shared": agents_skill,
            },
        });
        let json = serde_json::to_string(&manifest).unwrap();
        let parsed = VaultManifest::parse_validated(json.as_bytes()).unwrap();
        assert_eq!(parsed.skills.len(), 2);
        assert!(parsed.skills.contains_key("agents:shared"));
        assert!(parsed.skills.contains_key("agents:only-claude"));
        assert_eq!(
            parsed.skills["agents:shared"].updated_at,
            "2026-07-07T00:00:00Z"
        );
        assert!(parsed.symlinks.is_empty());
    }

    #[test]
    fn manifest_rejects_same_folder_name_in_one_namespace() {
        let mut first_skill = valid_skill_value();
        first_skill["id"] = serde_json::json!("agents:shared-a");
        first_skill["name"] = serde_json::json!("shared-a");
        first_skill["folder_name"] = serde_json::json!("Shared");

        let mut second_skill = valid_skill_value();
        second_skill["id"] = serde_json::json!("agents:shared-b");
        second_skill["name"] = serde_json::json!("shared-b");
        second_skill["folder_name"] = serde_json::json!("shared");

        let manifest = serde_json::json!({
            "schema": 2,
            "updated_at": "",
            "updated_by": "device-a",
            "skills": {
                "agents:shared-a": first_skill,
                "agents:shared-b": second_skill,
            },
            "symlinks": [],
        });
        let json = serde_json::to_string(&manifest).unwrap();

        assert!(VaultManifest::parse_validated(json.as_bytes()).is_err());
    }

    #[test]
    fn manifest_rejects_duplicate_or_invalid_symlinks() {
        for symlinks in [
            serde_json::json!([{ "path": "~/.agents/skills" }]),
            serde_json::json!([
                { "path": "~/.claude/skills" },
                { "path": "~/.Claude/skills/" }
            ]),
            serde_json::json!([{ "path": "relative/skills" }]),
        ] {
            let manifest = serde_json::json!({
                "schema": 2,
                "updated_at": "",
                "updated_by": "device-a",
                "skills": {},
                "symlinks": symlinks,
            });
            let json = serde_json::to_string(&manifest).unwrap();
            assert!(VaultManifest::parse_validated(json.as_bytes()).is_err());
        }
    }

    #[test]
    fn manifest_rejects_key_id_namespace_and_unsafe_folder_mismatches() {
        for invalid in manifest_validation_fixtures() {
            assert!(
                VaultManifest::parse_validated(invalid.as_bytes()).is_err(),
                "expected invalid: {invalid}"
            );
        }
    }

    #[test]
    fn manifest_rejects_schema_duplicate_keys_hash_blob_and_size_violations() {
        for invalid in [
            unsupported_schema_fixture(),
            duplicate_skill_key_fixture(),
            invalid_hash_fixture("sha256:ABC"),
            invalid_hash_fixture("sha256:abc"),
            mismatched_blob_fixture("blobs/sha256/other.skill.zip"),
            invalid_size_fixture(0),
        ] {
            assert!(
                VaultManifest::parse_validated(invalid.as_bytes()).is_err(),
                "expected invalid: {invalid}"
            );
        }
    }

    fn manifest_validation_fixtures() -> Vec<String> {
        let mut fixtures = Vec::new();
        // map key != entry id
        fixtures.push(manifest_with("agents:other", valid_skill_value()));
        // id namespace 前缀 != namespace 字段
        let mut s = valid_skill_value();
        s["id"] = serde_json::json!("codex:ponytail");
        fixtures.push(manifest_with("codex:ponytail", s));
        // 不安全 folder_name：分隔符 / Windows 设备名 / 末尾点
        for folder in ["has/slash", "CON", "ends."] {
            let mut s = valid_skill_value();
            s["folder_name"] = serde_json::json!(folder);
            fixtures.push(manifest_with("agents:ponytail", s));
        }
        fixtures
    }

    fn unsupported_schema_fixture() -> String {
        let mut skills = serde_json::Map::new();
        skills.insert("agents:ponytail".into(), valid_skill_value());
        let manifest = serde_json::json!({
            "schema": 3,
            "updated_at": "",
            "updated_by": "device-a",
            "skills": serde_json::Value::Object(skills),
        });
        serde_json::to_string(&manifest).unwrap()
    }

    fn duplicate_skill_key_fixture() -> String {
        // serde_json::Map 无法承载重复 key，手动拼出含重复 skill key 的 JSON。
        let skill = serde_json::to_string(&valid_skill_value()).unwrap();
        format!(
            r#"{{"schema":2,"updated_at":"","updated_by":"device-a","skills":{{"agents:ponytail":{skill},"agents:ponytail":{skill}}},"symlinks":[]}}"#
        )
    }

    fn invalid_hash_fixture(hash: &str) -> String {
        let mut s = valid_skill_value();
        s["hash"] = serde_json::json!(hash);
        manifest_with("agents:ponytail", s)
    }

    fn mismatched_blob_fixture(blob: &str) -> String {
        let mut s = valid_skill_value();
        s["blob"] = serde_json::json!(blob);
        manifest_with("agents:ponytail", s)
    }

    fn invalid_size_fixture(size: u64) -> String {
        let mut s = valid_skill_value();
        s["size"] = serde_json::json!(size);
        manifest_with("agents:ponytail", s)
    }
}
