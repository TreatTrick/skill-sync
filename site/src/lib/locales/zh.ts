export const zh: Record<string, string> = {
  'brand.name': 'Skill Sync',

  'nav.github': 'GitHub',
  'nav.releases': '发行版',

  'hero.badge': 'v1.2.0 · 单一全局目录 + 整目录软链接',
  'hero.title': '所有 AI Skills 只存一份，多工具软链接共享，跨电脑一键同步。',
  'hero.subtitle':
    '把 Skills 统一放在 ~/.agents/skills，通过目录软链接共享给所有 AI 工具，再经由你自己的私有 GitHub 仓库安全同步。',
  'hero.cta.download': '下载 v1.2.0',
  'hero.cta.github': '在 GitHub 上查看',
  'hero.platforms': 'Windows x64 · Apple Silicon · 开源免费 · 零遥测',
  'hero.toolsLabel': '支持通过软链接一键共享到',

  'showcase.aria': 'Skill Sync v1.2.0 演示视频',
  'showcase.caption':
    '完整演示：汇总已有目录建立软链接 → 预览变更 → 行内解决冲突 → 一键同步（示例数据）。',

  'visual.title': '点开即懂的核心体验',
  'visual.subtitle':
    '不再需要在多个工具目录里来回复制粘贴，云端也不再重复保存多份副本。',
  'visual.symlinks.badge': '场景 1 · 软链接管理',
  'visual.symlinks.title': '一份真实文件，所有工具共用',
  'visual.symlinks.desc':
    '所有 Skills 集中存放在 ~/.agents/skills，Claude Code、Codex、Cursor 等工具目录通过整目录软链接指向它。',
  'visual.symlinks.b1':
    '内置 7 大常用 AI 工具一键预设，也支持弹窗选择任意自定义目录。',
  'visual.symlinks.b2':
    '已有实体目录点「汇总并链接」，重名冲突自动备份、绝不瞎覆盖。',
  'visual.symlinks.b3':
    'Windows 无管理员权限自动回退 Directory Junction，移除只拆链接不删文件。',
  'visual.symlinks.alt': 'Skill Sync 全局目录与软链接管理界面截图',

  'visual.sync.badge': '场景 2 · 同步预览',
  'visual.sync.title': '变更先看清，冲突行内选',
  'visual.sync.desc':
    '软链接目录列表会作为轻量配置与 Skills 一并同步；换新电脑拉取仓库后，自动为缺失目录建好软链接。',
  'visual.sync.b1':
    '按冲突、删除、上传、下载分组展示，底部汇总即将产生的 commit。',
  'visual.sync.b2':
    '基于 base / local / remote 三方 SHA-256 哈希比对，支持 >1 MB 大文件下载。',
  'visual.sync.b3':
    '冲突行内选择保留本地 / 使用云端 / 跳过；删除默认暂缓并带护栏确认。',
  'visual.sync.alt': 'Skill Sync 同步预览与软链接配置界面截图',

  'features.title': '为什么选择 Skill Sync',
  'features.subtitle':
    '把扫描、软链接管理、三方比对与应用全部留在你本机，没有第三方服务器。',
  'features.localfirst.title': '一份存储，软链接共享',
  'features.localfirst.desc':
    '只维护 ~/.agents/skills 一份真实数据，.system 等保留目录自动忽略，云端与本机都不再重复存三份。',
  'features.preview.title': '安全迁移与冲突备份',
  'features.preview.desc':
    '目标目录已有 Skills 时引导「汇总并链接」，迁移前让你选冲突策略，被跳过或覆盖的版本自动备份。',
  'features.conflicts.title': '变更先预览，冲突行内决断',
  'features.conflicts.desc':
    '不依赖文件时间，用三方内容哈希判断真实修改，在列表行内即可决定保留本地、采用云端或跳过。',
  'features.nogit.title': '私有 Vault，零 Git / PAT / SSH',
  'features.nogit.desc':
    '通过 GitHub App 设备流授权，仅申请单个仓库读写权限，凭据存系统钥匙串，无 SaaS 无遥测。',

  'how.title': '3 步快速上手',
  'how.step1.title': '连接私有 GitHub 仓库',
  'how.step1.desc':
    '按引导完成浏览器设备授权，新建私有仓库并仅将它授权给 Skill Sync。',
  'how.step2.title': '添加工具软链接',
  'how.step2.desc':
    '在设置页把 Claude Code、Codex、Cursor 等目录一键软链接到 ~/.agents/skills。',
  'how.step3.title': '预览并同步',
  'how.step3.desc':
    '在同步页核对软链接配置与变更、处理冲突后执行；换电脑连接同一 Vault 自动还原。',

  'download.title': '下载',
  'download.subtitle': '最新 1.2.0 版本的安装包，直接来自 GitHub。',
  'download.platform': '平台',
  'download.type': '类型',
  'download.file': '下载',
  'download.winExe': 'Windows x64',
  'download.winMsi': 'Windows x64',
  'download.mac': 'Apple Silicon',
  'download.typeExe': 'EXE 安装程序',
  'download.typeMsi': 'MSI 安装程序',
  'download.typeDmg': 'macOS DMG',
  'download.note':
    'Windows 可能因安装包未签名而弹出安全警告。其他构建版本请见发行版页面。',
  'download.more': '全部发行版',

  'footer.tagline': '所有 AI Skills 只存一份，跨设备安全同步。',
  'footer.license': 'MIT © 2026 TreatTrick',

  'page.title': 'Skill Sync - 所有 AI Skills 只存一份，软链接共享与跨设备同步',
  'a11y.theme': '切换主题',
  'a11y.language': '切换语言',
}
