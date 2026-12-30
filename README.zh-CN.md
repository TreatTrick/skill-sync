<p align="center">
  <img src="src-tauri/icons/icon.png" width="128" alt="Skill Sync 图标" />
</p>

<h1 align="center">Skill Sync</h1>

<p align="center">
  <strong>所有 AI Skills 只存一份到 <code>~/.agents/skills</code>，用软链接共享给 Claude Code / Codex / Cursor / Gemini，再通过你的私有 GitHub 仓库跨电脑同步。</strong>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="https://treattrick.github.io/skill-sync/">官方网站</a>
</p>

<p align="center">
  <a href="https://github.com/TreatTrick/skill-sync/releases/latest"><img src="https://img.shields.io/github/v/release/TreatTrick/skill-sync?display_name=tag&amp;sort=semver" alt="最新版本" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/TreatTrick/skill-sync" alt="许可证" /></a>
  <a href="https://github.com/TreatTrick/skill-sync/releases/latest"><img src="https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Apple%20Silicon-0078D4" alt="平台：Windows x64 与 Apple Silicon" /></a>
</p>

<p align="center">
  <img src="gif/skillSyncChinese.gif" alt="Skill Sync v1.2.0 核心流程演示" width="840" />
</p>

<p align="center"><sub>从「汇总已有目录并建立软链接」到「预览变更 → 行内解决冲突 → 一键同步」完整演示（示例数据）。</sub></p>

## 立即下载（v1.2.0）

| 平台          | 安装包                                                                                                                             | 类型       |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| Windows x64   | [Skill.Sync_1.2.0_x64-setup.exe](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_x64-setup.exe) | EXE 安装包 |
| Windows x64   | [Skill.Sync_1.2.0_x64_en-US.msi](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_x64_en-US.msi) | MSI 安装包 |
| Apple Silicon | [Skill.Sync_1.2.0_aarch64.dmg](https://github.com/TreatTrick/skill-sync/releases/download/v1.2.0/Skill.Sync_1.2.0_aarch64.dmg)     | macOS DMG  |

> Windows 安装包当前未签名，安装时可能出现安全提示。更多历史版本请访问 [Releases 页面](https://github.com/TreatTrick/skill-sync/releases)。

## 一张图看懂原理

告别在多个工具目录里复制粘贴、云端存三份的麻烦：**本机只维护 `~/.agents/skills` 一份真实数据**，其他工具通过整目录软链接共用，软链接清单也作为配置同步到云端。

```mermaid
flowchart LR
  C["Claude Code\n~/.claude/skills"] -- "目录软链接" --> A["全局主目录\n~/.agents/skills"]
  X["Codex / Cursor\nGemini / 自定义目录"] -- "目录软链接" --> A
  A <-- "三方哈希同步\n(Skills + 软链接配置)" --> V[("你的私有 GitHub Vault\nmanifest.json + blobs/")]
  V <-- "换新电脑自动下载并建链" --> B["另一台电脑\n~/.agents/skills"]
```

## 两大核心场景

### 1. 只存一份，多工具软链接共享

![全局目录与软链接管理界面](docs/images/symlinks-zh.png)

- **一键接入常用工具**：内置 Claude Code、Codex、Cursor、Gemini CLI、Antigravity、Windsurf、OpenCode 预设，也支持浏览添加任意自定义目录。
- **已有目录安全汇总**：目标目录里已有 skills 时不会直接覆盖，点「汇总并链接」自动迁移到 `~/.agents/skills`，遇到重名可选择保留哪边并自动备份。
- **跨平台开箱即用**：macOS/Linux 使用 `symlink`；Windows 无需管理员权限自动回退 Directory Junction；移除配置只拆链接，绝不删真实文件。

### 2. 变更先预览，冲突行内解决

![同步预览与软链接配置同步界面](docs/images/sync-zh.png)

- **软链接配置随云端同步**：换新电脑拉取仓库后，不仅下载 skills，还会为不存在的目录自动创建软链接；已存在实体目录时提示手动合并。
- **三方内容哈希比对**：使用 `base` / `local` / `remote` 内容 hash 判断真实变化，不依赖文件修改时间，支持大于 1 MB 的大文件下载。
- **冲突与删除绝不瞎覆盖**：双端修改直接在行内选择「保留本地 / 使用云端 / 跳过」，删除默认暂缓并配有阈值护栏确认。

## 3 步快速上手

1. **授权并绑定 Vault**：打开应用按引导完成 GitHub Device Flow 登录，新建一个**私有仓库**并只把这个仓库授权给 Skill Sync。
2. **添加工具软链接**：进入「设置 → 全局目录与软链接」，把 Claude Code、Codex、Cursor 等目录一键链接到 `~/.agents/skills`。
3. **预览并同步**：回到「同步」查看变更、行内处理冲突后点击「执行同步」。在另一台电脑连接同一仓库即可自动拉取并还原软链接。

<details>
<summary><strong>展开查看完整 7 步图文说明</strong></summary>

1. **授权 GitHub**：点击「使用 GitHub 授权」，在浏览器输入验证码完成 Device Flow 登录。
2. **新建 Vault 仓库**：从引导页打开 GitHub 创建仓库（推荐选择 **Private** 私有）。
3. **安装 GitHub App**：只勾选刚刚新建的 Vault 仓库（**Only select repositories**），无需开放全部仓库权限。
4. **绑定分支**：确认所有者、仓库和分支信息无误后点击「绑定此 Vault」。
5. **配置软链接**：在「设置 → 全局目录与软链接」添加常用工具；如原目录已有 skills，点击「汇总并链接」安全合并。
6. **首次同步上传**：在「同步」页核对软链接配置与待上传 skills，点击「执行同步」生成第一条 Vault commit。
7. **在另一台电脑还原**：安装 Skill Sync 并绑定同一个 Vault，自动拉取全部 skills 并为缺失目录重建软链接。

</details>

## 技术细节与隐私安全

- **Vault 结构（`schema: 2`）**：仅包含 `manifest.json`（skills 索引 + `symlinks` 可移植配置列表）和 `blobs/sha256/<sha256>.skill.zip`（内容寻址去重压缩包）。旧版 `schema: 1` Vault 升级后自动兼容读取。
- **忽略规则**：内置忽略 `.system`、`.git`、`node_modules`、`.env`、`.DS_Store`、缓存目录与 `.log`，也可在设置中自定义 glob。
- **最小权限与零遥测**：GitHub App 仅申请 **Contents: read/write** 和 **Metadata: read-only**；凭据存于系统钥匙串；无需安装 Git、PAT 或 SSH；无任何遥测或第三方服务器。
- **大文件支持**：超过 1 MB 的 skill 包与 `manifest.json` 自动校验 SHA 并回退 Git Blobs API 下载。
- **可恢复 apply**：同步中断时保留恢复状态，下次继续不会盲目重复已完成步骤。

## 从源码构建

前置条件：Node.js 20+、Rust 1.88.0、[Tauri v2 系统依赖](https://v2.tauri.app/start/prerequisites/)。

```bash
git clone https://github.com/TreatTrick/skill-sync.git
cd skill-sync
npm install

npm run tauri dev
npx tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

## 开发检查

```bash
npm run typecheck && npm run format:check && npm run lint && npm run build
npm run rust:fmt:check && npm run rust:clippy && npm run rust:test
```

## 开源协议

[MIT](LICENSE) © TreatTrick
