# 合并上游 main

## 1. 合并前

```bash
git branch --show-current          # 必须是 dev
git status --porcelain             # 必须为空
git update-index --refresh >/dev/null 2>&1 || true
git diff --numstat                 # 只允许空输出
```

若文件显示已修改但 `git diff --numstat` 为空（常见于 `crates/dbx-core/assets/database-drivers.manifest.json`、`src-tauri/Cargo.toml`），说明只是 CRLF/stat 标记：

```bash
git checkout -- <这些文件>
```

不要在有真实内容改动时 checkout。

## 2. 拉取与合并

```bash
git fetch origin main
git fetch origin main:main          # 本地 main 是 origin/main 祖先时可快进
git rev-list --left-right --count origin/main...dev
git merge --no-ff --no-commit origin/main
```

有冲突时逐文件人工合并：保留 dev 的定制语义，再引入上游新功能；不要整体取任一侧。

## 3. 版本同步

以 `plugins/jdbc/manifest.json` 的 `version` 为准，检查并同步：

| 位置 | 字段 |
| --- | --- |
| `plugins/jdbc/build.gradle` | `version = '...'` |
| `plugins/jdbc/manifest.json` | `"version"` |
| `scripts/windows-runtime.lock.json` | `jdbcPluginVersion` |
| `docs/windows-custom-runtime.md` | 文案中的 upstream plugin version |
| `package.json` / `src-tauri/Cargo.toml` / `src-tauri/tauri.conf.json` | 应用版本 |

锁文件与 manifest 不一致时 `prepare-windows-runtime.ps1` 会拒绝准备。

## 4. 定制点核对

逐项 grep，确认合并没有覆盖定制（结果为空即为丢失）：

```bash
# JDBC 插件：Sybase 行限制、jTDS URL、schema 前 setCatalog
grep -n 'applySybaseRowLimit' plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java
grep -n 'jdbc:jtds:sybase' plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java
grep -n 'setCatalog' plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java

# 连接树缓存清理：保存与恢复两条路径都要有
grep -n 'stripTreeNodeExpansionState' apps/desktop/src/stores/connectionStore.ts

# 更新保护
grep -rn 'OFFICIAL_UPDATE_POLICY' apps/desktop/src --include='*.ts' --include='*.vue'
grep -n 'officialAppUpdateOnly' apps/desktop/src/lib/settings/settingsSearch.ts

# Windows Sybase dsedit 工具接线
grep -n 'read_sybase_dsedit\|save_sybase_dsedit' src-tauri/src/lib.rs
grep -n 'DseditDialog\|dsedit' apps/desktop/src/components/layout/AppToolbar.vue apps/desktop/src/lib/settings/toolbarCustomization.ts

# 官方更新检查关闭链路
grep -rn 'checkUpdates\|check_updates' apps/desktop/src/lib/backend src-tauri/src/commands/plugins.rs crates/dbx-web/src/routes/jdbc.rs crates/dbx-core/src/connection/jdbc.rs

# 界面精简：GitHub 按钮、社群卡片、ChangelogPanel 应为空
grep -n 'github\|Github\|GitHub' apps/desktop/src/components/layout/AppToolbar.vue
grep -n 'ChangelogPanel\|discord\|wechat\|feishu' apps/desktop/src/components/editor/EditorSettingsDialog.vue -i

# Sybase 表单接线
grep -n 'sybase' apps/desktop/src/components/connection/ConnectionDialog.vue
```

同时确认上游新增功能仍在：`AppToolbar` 的 S3 同步入口、`ConnectionDialog` 的水印设置、`connectionStore` 的 lazy child table。文本合并不代表行为一致。

## 5. 提交 M1

```bash
git add -A
git commit -m "merge: sync upstream main (<旧版本> -> <新版本>)"
git log --oneline -1
```

提交信息规范（2026-12-01 历史规范化时确定）：

| 类型 | 格式 | 示例 |
| --- | --- | --- |
| 合并上游 | `merge: sync upstream main (<旧版本> -> <新版本>)` | `merge: sync upstream main (0.6.75 -> 0.6.76)` |
| 合并且含修复 | 在上式后追加 ` and <修复描述>` | `merge: sync upstream main (0.6.72 -> 0.6.75) and fix persisted schema loading state` |
| 本地功能 | `<type>(<scope>): <英文描述>` | `feat(sybase): support ASE 12 basic queries` |
| 文档 | `docs: <英文描述>` | `docs: record 0.6.76 merge and minimal installer verification` |

统一使用英文 conventional commits，类型前缀小写，描述用祈使句、不加句号。版本区间取合并前后的 `src-tauri/tauri.conf.json` 版本。

此时**不推送**，也不更新 handoff。
