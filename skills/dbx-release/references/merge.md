# 上游合并手册

这份手册对应发布流程的阶段 1，负责把上游 `origin/main` 合进 `dev`，保住全部分支定制，最后打出本地合并提交 `M1`。

## 合并前清点工作区

在 PowerShell 里确认当前分支就是 `dev`，且没有未提交改动。

```powershell
git branch --show-current
git status --porcelain
git update-index --refresh
git diff --numstat
```

有时 `crates/dbx-core/assets/database-drivers.manifest.json` 或 `src-tauri/Cargo.toml` 会在状态里显示已修改，但 `git diff --numstat` 为空，说明只是 Windows 换行符或文件 stat 标记漂移，用 `git checkout -- <文件>` 复原即可。文件一旦有真实内容差异就绝不能 checkout。

## 拉取并执行合并

先把远端 `main` 拉下来并快进本地 `main`，看看两边各自前进的提交数，再以 `--no-ff --no-commit` 合并，留出检查和手工修正的空间。

```powershell
git fetch origin main
git fetch origin main:main
git rev-list --left-right --count origin/main...dev
git merge --no-ff --no-commit origin/main
```

碰到冲突必须逐文件手工解决，先保留 `dev` 的定制语义，再把上游的新能力接进来，不要偷懒整文件取任一侧。

## 核对版本联动

合并完成后，先打开 `plugins/jdbc/manifest.json` 读出 `version`，再逐个对照下面几处是否一致。

| 文件 | 核对字段 |
| --- | --- |
| `plugins/jdbc/build.gradle` | `version = '...'` |
| `plugins/jdbc/manifest.json` | `"version"` |
| `scripts/windows-runtime.lock.json` | `jdbcPluginVersion` |
| `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`、`Cargo.lock` | 应用版本号（`Cargo.lock` 里 `name = "dbx"` 需同步，避免阶段 4 构建改脏工作区） |

只要 `scripts/windows-runtime.lock.json` 和 `plugins/jdbc/manifest.json` 的插件版本对不上，后续 `prepare-windows-runtime.ps1` 会直接拒绝准备。说明文档本身不再写死插件版本号，省得每次发版多改一处。

## 逐项核对定制点

不要相信“Git 没报冲突就等于没事”。用下面这组命令逐项核对，前八组检查任何一条为空（或策略开关不是 `false`）都说明定制被覆盖了；界面精简那两组命令则应该查不出结果。

```powershell
# Sybase JDBC 插件适配（行限制、jTDS URL、切 catalog）
git grep -n "applySybaseRowLimit" -- plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java
git grep -n "jdbc:jtds:sybase" -- plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java
git grep -n "setCatalog" -- plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java

# Sybase 结构化表单接线
git grep -n "sybase" -- apps/desktop/src/components/connection/ConnectionDialog.vue

# 内置 JDBC 运行时接线（install_if_needed / ensure_bundled_jdbc_runtime）
git grep -n "bundled_jdbc" -- src-tauri/src/lib.rs

# 连接树缓存清理（保存与恢复两条路径都要在）
git grep -n "stripTreeNodeExpansionState" -- apps/desktop/src/stores/connectionStore.ts

# 官方更新保护（确认 app 与 jdbc 均为 false）与工具栏设置隐藏
Get-Content apps/desktop/src/lib/updates/officialUpdatePolicy.ts
git grep -n "OFFICIAL_UPDATE_POLICY" -- apps/desktop/src
git grep -n "officialAppUpdateOnly" -- apps/desktop/src/lib/settings/settingsSearch.ts

# 连接前关闭远端更新检查链路
git grep -n -E "checkUpdates|check_updates" -- apps/desktop/src/lib/backend src-tauri/src/commands/plugins.rs crates/dbx-web/src/routes/jdbc.rs crates/dbx-core/src/connection/jdbc.rs

# Windows Sybase dsedit 工具接线
git grep -n -E "read_sybase_dsedit|save_sybase_dsedit" -- src-tauri/src/lib.rs
git grep -n -E "DseditDialog|dsedit" -- apps/desktop/src/components/layout/AppToolbar.vue apps/desktop/src/lib/settings/toolbarCustomization.ts

# 界面精简校验（以下两条应无输出）
git grep -in "github" -- apps/desktop/src/components/layout/AppToolbar.vue
git grep -in -E "ChangelogPanel|discord|wechat|feishu" -- apps/desktop/src/components/editor/EditorSettingsDialog.vue
```

定制点全部健在以后，再对照本次合并产生过冲突的文件及 `git diff --stat dev...origin/main` 抽查上游新增改动，确认没有在解冲突时把上游新能力误删。

## 提交合并结果 M1

全部核对无误后暂存并提交，记录下最新短 SHA。此时不要推送，也先不改 `handoff.md`。

```powershell
git add -A
git commit -m "merge: sync upstream main (<旧版本> -> <新版本>)"
git log --oneline -1
```

版本区间取合并前后 `src-tauri/tauri.conf.json` 里的版本号。所有提交统一使用英文 conventional commits，类型前缀小写，描述用祈使句且末尾不加句号。

| 场景 | 格式 | 示例 |
| --- | --- | --- |
| 合并上游 | `merge: sync upstream main (<旧版本> -> <新版本>)` | `merge: sync upstream main (0.6.75 -> 0.6.76)` |
| 合并并附带修复 | 在上式后追加 ` and <修复描述>` | `merge: sync upstream main (0.6.72 -> 0.6.75) and fix persisted schema loading state` |
| 本地功能或修复 | `<type>(<scope>): <英文描述>` | `feat(dsedit): add Sybase sql.ini editor and hide update toolbar setting` |
| 文档更新 | `docs: <英文描述>` | `docs: record 0.6.76 merge and minimal installer verification` |
