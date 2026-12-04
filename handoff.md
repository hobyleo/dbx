# DBX 定制版交接文档

更新日期：2026-12-04

项目目录：`D:\code\dbx`

交接主题：当前 dev 分支相对已同步上游的定制功能、维护边界、构建和验证流程。

## 1. 阅读范围与当前状态

本文件依据当前 Git 差异、源代码和项目文档整理。2026-12-01 对 `dev` 独有的 12 个提交做了提交信息规范化，并据此重建了安装包（旧历史保存在 `archive/dev-20261201` tag）；真实 ASE 数据库、GUI 安装与覆盖升级仍未验证。

| 项目 | 本次核对结果 |
| --- | --- |
| 当前分支 | `dev` |
| 当前提交 | 最新代码提交 `cf2168e26`（最新已构建安装包仍来自 `d43bccc30`）；本文档提交后 `dev` 再前进一个文档提交 |
| 定制对比基线 | `origin/main`，提交 `a9c497363` |
| 本地 main | `a9c497363`，已快进到 origin/main |
| 当前远程配置 | `origin = https://github.com/hobyleo/dbx.git` |
| 定制差异规模 | 本文档更新前，`origin/main` 到 `dev` 为 79 个文件，新增 3693 行、删除 331 行 |
| 基线时效 | 2026-11-30 已 fetch，基线为 `a9c497363` |
| 原有工作区状态 | 合并前两个文件仅有换行标记；确认内容一致后已清除，工作区干净 |

“已实现”表示当前代码存在对应逻辑，不等于已经完成全部实际环境验收。合并进来的上游功能不作为本项目独有定制统计。

## 2. 项目结构与运行方式

| 目录 | 作用 |
| --- | --- |
| `apps/desktop/src/` | Vue 3 / TypeScript 前端，桌面与 Web 共享的交互和状态逻辑 |
| `src-tauri/` | Tauri 桌面壳、桌面命令、安装包资源初始化 |
| `crates/dbx-core/` | 数据库连接、查询、元数据和 JDBC 公共逻辑 |
| `crates/dbx-web/` | Web 后端及 HTTP 接口 |
| `plugins/jdbc/` | 本次 Sybase 定制所修改的 Java JDBC 插件 |
| `agents/` | 其他数据库代理工程；不要与 plugins/jdbc 的测试入口混淆 |
| `scripts/` | 定制运行时准备、Windows 打包、验证和缓存优化脚本 |
| `docs/` | 开发和运行时说明 |

当前 `.nvmrc` 为 Node.js `22.23.3`，仓库指南要求 pnpm `10.34.7`、Rust >= `1.88`，JDBC 插件使用 Java 21。Windows 原生构建还需 Visual Studio x64 C++ 工具链及 Perl。

常用入口：`pnpm dev:tauri`（Windows 桌面调试构建需先导入 `.dbx-dev/Enter-Dev.ps1` 并设置 `$env:CARGO_PROFILE_DEV_DEBUG='line-tables-only'`，避免 `dbx-core` `.rlib` 超过 4 GB COFF 归档限制）；Web 开发分别使用 `pnpm dev:web` 和 `pnpm dev:backend`。前端检查使用 `pnpm build:checked` 或完整的 `pnpm check`。

## 3. 定制化改动详细清单

### 3.1 Sybase ASE 12 基础支持

1. 在 SQL 分类注册 `Sybase ASE (jTDS)`，内部配置标识为 `sybase-ase`，使用通用 JDBC 连接类型。
2. 增加 jTDS 1.3.1 托管驱动，Maven 坐标为 `net.sourceforge.jtds:jtds:1.3.1`，驱动类为 `net.sourceforge.jtds.jdbc.Driver`。
3. 保留已有配置中显式指定本地 jTDS JAR 的优先级，便于沿用已经验证可用的驱动。
4. 修正 Sybase 与 SQL Server 的识别：二者共用 jTDS 驱动类，但 Sybase URL 不应启用 SQL Server 专属元数据逻辑。
5. Sybase 保持通用 JDBC 方言，使用 JDBC 元数据及带所有者的对象名，避免套用 ASE 12 不支持的现代分页 SQL。
6. 读取 schema 前切换 JDBC catalog，使 jTDS 的旧版 `getSchemas()` 从目标数据库读取所有者。
7. 分页继续通过结果集跳行实现，并对 SELECT 设置“偏移量 + 页大小 + 1”上限。多取的一行用于判断下一页，避免关闭结果集时继续读取大量未消费的数据。
8. 行数限制仅作用于匹配的 SELECT；jTDS 的 ROWCOUNT 会影响写语句，维护时不能将此限制无条件应用于所有 SQL。

主要代码：

- [Sybase 配置和托管驱动定义](apps/desktop/src/lib/database/sybaseConnection.ts)
- [产品配置注册](apps/desktop/src/lib/database/jdbcProductProfiles.ts)
- [托管驱动注册](apps/desktop/src/lib/database/managedJdbcDrivers.ts)
- [方言识别](apps/desktop/src/lib/database/jdbcDialect.ts)
- [JDBC 插件实现](plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java)：`isSqlServerConnection`、`applySybaseRowLimit`、schema/catalog 读取路径

边界：当前定位是 ASE 12 基础连接、对象浏览及查询适配。深分页仍可能慢，应结合筛选和稳定排序；高级 DDL 编辑、存储过程脚本及完整事务行为不能仅凭此实现宣布全面兼容。

### 3.2 Sybase 连接表单

- 采用类似 MySQL 的主机、端口、用户名、密码、数据库布局。
- 新建默认主机 `127.0.0.1`，端口 `5000`，数据库留空，默认参数 `TDS=5.0;charset=cp936`。
- 提供可选 JDBC URL。手填 URL 时，相应结构化目标字段禁用，URL 中的协议和字符集优先。
- 保存或测试时生成完整 JDBC URL，使旧插件仍能使用。
- 在 `external_config.sybase_form` 保存表单模式和参数，重新编辑时还原用户选择；旧版完整 URL 配置继续按 URL 模式处理。
- 校验主机、端口范围和数据库名，并处理 IPv6 主机形式。
- Sybase 表单隐藏驱动类、JAR 和 classpath 控件；其他 JDBC 连接通过抽出的 `JdbcDriverFields.vue` 保留这些配置。
- 补充简体中文、繁体中文、英文文案，以及 TDS、charset 参数说明。

主要代码：[ConnectionDialog.vue](apps/desktop/src/components/connection/ConnectionDialog.vue)、[sybaseConnectionForm.ts](apps/desktop/src/lib/database/sybaseConnectionForm.ts)、[JdbcDriverFields.vue](apps/desktop/src/components/connection/JdbcDriverFields.vue)、[connectionParameterCatalog.ts](apps/desktop/src/lib/connection/connectionParameterCatalog.ts)。

维护约束：不能把结构化参数默认值强行覆盖到手填 URL；不能因界面隐藏驱动字段而破坏旧配置中的本地驱动路径。

### 3.3 JDBC 连接前检查及 Java 准备

- JDBC 产品运行时和 JDBCX 就绪检查传入 `jdbcPluginStatus(false)`，只检查本地插件安装及协议兼容状态，避免连接前等待外部版本服务器。
- 桌面命令支持 `checkUpdates`，Web 状态接口支持 `check_updates=false`。
- 驱动管理和显式更新检查仍可读取远端版本信息；这里没有将所有网络请求禁用。
- 定制桌面包在 JDBC 使用前准备 Java。已有兼容运行时则复用，没有时下载托管 Java 21；显式系统/自定义 Java 设置得到尊重。
- Sybase 在开始前端连接超时计时之前准备运行时，准备完成后再次检查连接是否已被取消。
- Web 的 `ensureBundledJdbcRuntime` 是空实现，不使用桌面安装包资源。

主要代码：[jdbcProductProfile.ts](apps/desktop/src/lib/database/jdbcProductProfile.ts)、[jdbcxBuiltinDriver.ts](apps/desktop/src/lib/database/jdbcxBuiltinDriver.ts)、[公共 JDBC 状态读取](crates/dbx-core/src/connection/jdbc.rs)、[桌面命令](src-tauri/src/commands/plugins.rs)、[Web 接口](crates/dbx-web/src/routes/jdbc.rs)、[connectionStore.ts](apps/desktop/src/stores/connectionStore.ts)、[bundled_jdbc.rs](src-tauri/src/bundled_jdbc.rs)。

### 3.4 官方更新保护

统一开关位于 [officialUpdatePolicy.ts](apps/desktop/src/lib/updates/officialUpdatePolicy.ts)：

```ts
export const OFFICIAL_UPDATE_POLICY = {
  app: false,
  jdbc: false,
} as const;
```

具体行为：

- 客户端更新器停用官方更新流程。
- 工具栏隐藏客户端更新入口；设置隐藏客户端、JDBC 更新项，设置 → 外观 → 工具栏 → 右侧工具栏及设置搜索同步隐藏 `checkUpdates`（仍由 `OFFICIAL_UPDATE_POLICY.app` 门控，保留上游配置 schema 与已有键）。
- 更新中心隐藏客户端页签、官方历史版本回退入口和 JDBC 更新页签。
- JDBC 更新不计入提示数量，批量更新跳过 JDBC，驱动管理器阻止已安装 JDBC 插件被官方安装路径覆盖。
- 其他驱动、MCP 和市场插件继续使用各自的更新能力。

涉及文件：[useAppUpdater.ts](apps/desktop/src/composables/useAppUpdater.ts)、[useComponentUpdates.ts](apps/desktop/src/composables/useComponentUpdates.ts)、[DriverStoreDialog.vue](apps/desktop/src/components/config/DriverStoreDialog.vue)、[UpdateDialog.vue](apps/desktop/src/components/layout/UpdateDialog.vue)、[EditorSettingsDialog.vue](apps/desktop/src/components/editor/EditorSettingsDialog.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue)、[settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts)。

这是应用正常更新流程的保护策略，不应描述为后端安装接口的安全隔离机制。若将来启用更新，先建立能够分发定制客户端和定制插件的发布流程，再重新评估开关。

### 3.5 界面精简

- 删除工具栏 GitHub 按钮、折叠菜单入口及相关事件绑定。
- 删除工具栏可见性设置中的 GitHub 选项。
- 删除设置中的 QQ、Discord、微信、飞书、GitHub、官方文档卡片。
- 删除设置页嵌入的 `ChangelogPanel`；更新中心仍保留 changelog 页签。

主要代码：[App.vue](apps/desktop/src/App.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue)、[EditorSettingsDialog.vue](apps/desktop/src/components/editor/EditorSettingsDialog.vue)、[settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts)。

范围仅为这些界面入口，不代表整个项目的品牌、许可证、文档或外部链接被统一移除。

### 3.6 连接树缓存转圈修复

问题：树节点缓存可能携带 `isLoading: true`，重新载入后出现表已经显示但加载动画持续转动。

处理：`stripTreeNodeExpansionState` 在生成缓存副本时清除 `isExpanded` 和 `isLoading`，递归处理子节点；不直接修改当前树上的真实请求状态。

主要代码：[connectionStore.ts](apps/desktop/src/stores/connectionStore.ts)。回归测试：[connectionStore.metadataLoading.spec.ts](apps/desktop/src/stores/__tests__/connectionStore.metadataLoading.spec.ts)。

维护时同时检查保存和恢复缓存的行为，不能通过清空活动树的加载状态来掩盖问题。

### 3.7 Windows 精简安装包与资源初始化

精简包包含定制 JDBC 插件、jTDS 1.3.1 和许可说明。不包含 Java 镜像、JDK/JRE 或离线 WebView2 安装器；缺少这些运行时的电脑仍可能需要联网下载。

启动时在插件会话建立前导入 `custom-jdbc/jdbc-offline.zip`，使用 `runtime.json` 校验 SHA-256。已有文件一致则保留，缺失或损坏则恢复。Maven 驱动清单使用目标电脑上的路径，不携带开发机保存的连接或凭据。

主要代码：[bundled_jdbc.rs](src-tauri/src/bundled_jdbc.rs)、[lib.rs](src-tauri/src/lib.rs)、[main.rs](src-tauri/src/main.rs)、[connection.rs](src-tauri/src/commands/connection.rs)。

验证入口 `--verify-bundled-jdbc` 使用临时驱动目录，可验证初次部署、路径可迁移、重复初始化和损坏驱动修复。它不连接真实数据库，也不替代 GUI 安装测试。

### 3.8 构建、依赖准备与缓存优化

| 文件 | 责任 |
| --- | --- |
| [prepare-windows-runtime.ps1](scripts/prepare-windows-runtime.ps1) | 准备并校验完整发布输入，包括插件、jTDS、Java、离线 WebView2、许可和文件清单 |
| [windows-runtime.lock.json](scripts/windows-runtime.lock.json) | 锁定 Java 要求、JDBC 插件版本、下载地址及 SHA-256 |
| [build-windows-minimal.ps1](scripts/build-windows-minimal.ps1) | 从已校验输入筛选精简资源，生成 Tauri 配置并可执行 NSIS 打包 |
| [verify-windows-minimal.ps1](scripts/verify-windows-minimal.ps1) | 用 7-Zip 解开实际安装包并执行内置验证，检查精简包没有 Java 和离线 WebView2 |
| [build-desktop-preserve.mjs](scripts/build-desktop-preserve.mjs) | 前端构建到临时目录后同步到 dist，保留相同文件时间戳、更新变化文件并移除过期文件 |

构建优化包括：固定 Visual Studio x64 环境；稳定资源路径 `target/custom-runtime/windows-minimal-resources/`；ZIP 顺序和时间戳确定化；资源及元数据不变时不重写。这样可以减少 Tauri 嵌入资源和 OpenSSL 等依赖的无效重编译。

完整运行时准备目录可以包含 Java；最终精简安装包不包含 Java。这两个阶段必须分开描述和验证。不要在同一 checkout 并发构建多个安装包，因为输出配置引用共享的当前资源目录。

### 3.9 Windows Sybase `dsedit` 工具

- **入口与平台限制**：仅在 Windows 桌面端（Tauri）显示并启用；Web 端与非 Windows 桌面端隐藏，Web 配置导出同步排除 `dsedit`。位于顶部工具栏“更多工具”下拉菜单（`ServerCog` 图标），默认显示，并接入设置 → 外观 → 工具栏的显示开关、排序及固定到主工具栏。
- **弹窗交互**：标题固定为 `dsedit`（多语言不翻译）；提供「IP」与「端口」两行输入（无 placeholder），打开时自动聚焦 IP，`Enter` 保存，`Esc`/取消关闭不写入；校验或读写失败在弹窗内联提示，保存成功后关闭并弹 Toast。
- **文件读写规则**：固定读写 `C:\sybase\client\ini\sql.ini` 的 `[pos_server]` 节和 `TCP` 协议，严格匹配（区分大小写、不忽略前后空格）。
  - 读取：优先精确匹配 `master=TCP,<ip>,<port>`，仅在 `master=` 缺失时回退 `query=`；文件/节/有效项缺失时返回空 IP 和默认端口 `5000`。
  - 写入：同步写入 `master=TCP,<ip>,<port>` 和 `query=TCP,<ip>,<port>`。目录、文件或 `[pos_server]` 节缺失时自动创建；已有文件按原始字节保留其他节、其他键、GBK/ANSI 注释和原换行符，并去重重复的 `master=`/`query=` 行。写入失败不做 UAC 提权，保留弹窗并提示错误。
- **校验与边界**：IP 必填且不能含逗号或空白；端口必填且须为 `1–65535` 整数（清空端口触发校验错误，不静默回退 `5000`）。该工具仅维护本机 Sybase Open Client 的 `sql.ini`，与 DBX 自身保存的 Sybase 连接配置完全解耦。

主要代码：[dsedit.rs](src-tauri/src/commands/dsedit.rs)、[DseditDialog.vue](apps/desktop/src/components/layout/DseditDialog.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue)、[toolbarCustomization.ts](apps/desktop/src/lib/settings/toolbarCustomization.ts)、[settingsStore.ts](apps/desktop/src/stores/settingsStore.ts)、[settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts)、[tauri.ts](apps/desktop/src/lib/backend/tauri.ts)、[http.ts](apps/desktop/src/lib/backend/http.ts)、[api.ts](apps/desktop/src/lib/backend/api.ts)。回归测试：[DseditDialog.spec.ts](apps/desktop/src/components/layout/__tests__/DseditDialog.spec.ts)、[AppToolbar.dseditEntry.spec.ts](apps/desktop/src/components/layout/__tests__/AppToolbar.dseditEntry.spec.ts)、[settingsSearch.spec.ts](apps/desktop/src/lib/settings/__tests__/settingsSearch.spec.ts)、[settingsTransfer.spec.ts](apps/desktop/src/lib/settings/__tests__/settingsTransfer.spec.ts)。

## 4. 关键版本与提交

当前核对的插件版本为 `0.1.57`（随上游合并提升，含 Sybase 定制），jTDS 为 `1.3.1`；运行时锁要求 Windows x64 Eclipse Temurin `21.0.13+9-LTS`。这些是当前仓库值，不是永远固定的版本要求。

| 提交 | 内容 |
| --- | --- |
| `fa2ef454f` | ASE 12 基础查询、更新保护及相关定制 |
| `2a66f2743` | Sybase 表单简化、统一 MySQL 风格布局 |
| `021b0693d` | Windows 精简安装包与内置 JDBC 运行时 |
| `837719159` | 合并上游并保留 Sybase 和 Windows 定制 |
| `1cc2588ce` | 合并上游并修复持久化 schema 加载状态 |
| `7a9a5988a` | Windows 安装包编译缓存复用 |
| `8890f64fa` | 合并上游 `a9c497363`，同步插件版本与运行时锁到 0.1.57 |
| `d43bccc30` | 提交信息规范化后的 dev 末端（最近一次安装包构建来源） |
| `cf2168e26` | 新增 Windows Sybase `dsedit` 工具，并在工具栏设置与搜索中隐藏 `checkUpdates` |

版本联动检查至少覆盖 `plugins/jdbc/build.gradle`、`plugins/jdbc/manifest.json`、`scripts/windows-runtime.lock.json` 和 `docs/windows-custom-runtime.md`。无 Git 文本冲突不代表版本和行为一致。

### 4.1 提交历史规范化（2026-12-01）

用 `git filter-branch --msg-filter` 重写了 `origin/main..dev` 的 12 个提交信息：统一英文 conventional commits，合并提交统一为 `merge: sync upstream main (<旧版本> -> <新版本>)`。改写前后代码树完全一致（`git diff` 为空），作者与提交日期保留。

| 项目 | 值 |
| --- | --- |
| 改写前末端 | `5602305bc`（在已推送的 `62df77fa3` 之上又加了 gitattributes 修复与 skill 门禁两个提交） |
| 改写后末端 | `d43bccc30` |
| 旧历史归档 | tag `archive/dev-20261201` → `5602305bc`，已推送 |
| 发布标记 | tag `v0.6.76-custom.1` |

旧提交只能通过 `archive/dev-20261201` 追溯。2026-11-30 首次构建的安装包内嵌 `sourceCommit=4a0da6ef9`，属于该归档历史；2026-12-01 重建的安装包改为 `sourceCommit=d43bccc30`。

影响：远端 `dev` 已被 force push 替换，其他克隆需要 `git fetch && git reset --hard origin/dev`。

## 5. 构建操作说明

以下命令是交接操作指引，本次没有执行。PowerShell 工作目录默认是项目根目录。

### 5.1 准备依赖

```powershell
pnpm install --frozen-lockfile
```

先确认 Node、pnpm、Rust、Java 21、Visual Studio x64 工具链、Perl 和 7-Zip 可用。安装依赖或运行生成脚本后检查 Git 差异，避免将生成噪声误当作业务改动。

### 5.2 完整运行时输入

```powershell
.\scripts\prepare-windows-runtime.ps1 -JdkHome 'C:\tools\temurin-21'
.\scripts\prepare-windows-runtime.ps1 -VerifyOnly
```

示例 JDK 路径需替换为实际路径，并满足锁文件要求。默认输出为 `target/custom-runtime/windows-x64/`，下载缓存为 `target/custom-runtime-cache/`。准备流程生成源码摘要、文件 SHA-256 和 smoke-check 结果。

注意：当前准备脚本直接调用 JDBC Gradle wrapper，wrapper 指向 Gradle 9.9.2。此前本机工作约定使用已缓存的 Gradle 9.8.2，避免再次下载 9.9.2；该本机约定不是当前脚本自动实现的功能。复用该流程时，先确认缓存，再将准备流程中的 Gradle 调用适配到已确认的本地可执行文件，不能直接宣称上面命令会自动使用 9.8.2。

源码或锁文件变化后使用新的准备目录，不能继续把旧输入认作当前构建输入：

```powershell
.\scripts\prepare-windows-runtime.ps1 -JdkHome 'C:\tools\temurin-21' -OutputDirectory .\target\custom-runtime\candidate-2
.\scripts\prepare-windows-runtime.ps1 -VerifyOnly -OutputDirectory .\target\custom-runtime\candidate-2
```

### 5.3 生成精简安装包

```powershell
.\scripts\build-windows-minimal.ps1 -Build
```

指定输入及 Perl 路径的示例：

```powershell
.\scripts\build-windows-minimal.ps1 -RuntimeDirectory .\target\custom-runtime\candidate-2 -PerlDirectory 'D:\devtools\strawberry-perl\perl\bin' -Build
```

目录需按本机环境调整。省略 `-Build` 只准备打包配置与资源。安装包输出位于 `target/release/bundle/nsis/`；不要将文档中的旧版本 EXE 名称当成本次构建结果。重复构建可复用输出目录；必要时加 `-Verbose` 查看构建诊断。

缓存复用要点：2026-12-01 重建使用 `runtime-d43bccc30` 输入。若直接调用 `pnpm exec tauri build --bundles nsis --config target/custom-runtime/windows-minimal/tauri-minimal.conf.json`，必须保持 `VCINSTALLDIR`、`VSCMD_ARG_TGT_ARCH` 与已有 release 指纹一致，并提供 VS 的 `LIB`/`INCLUDE`；否则要么重跑 `openssl-sys`，要么在链接阶段报找不到 `kernel32.lib`。

### 5.4 验证实际安装包

```powershell
.\scripts\verify-windows-minimal.ps1 -InstallerPath 'D:\code\dbx\target\release\bundle\nsis\DBX_<实际版本>_x64-setup.exe'
```

替换实际文件名。脚本默认使用 `%ProgramFiles%\7-Zip\7z.exe`，可通过 `-SevenZip` 指定。显式指定 `-OutputDirectory` 时必须选择尚不存在的目录。

资源检查通过后，仍需独立完成干净 Windows 安装、覆盖升级、首次 Java 准备和实际数据库连接验证。

## 6. 测试入口和验收清单

### 6.1 自动化检查

定制前端的关键测试可按以下范围运行：

```powershell
pnpm exec vitest run apps/desktop/src/lib/__tests__/database/sybaseConnection.spec.ts apps/desktop/src/lib/__tests__/database/sybaseConnectionForm.spec.ts apps/desktop/src/lib/__tests__/database/jdbcProductProfile.spec.ts apps/desktop/src/lib/__tests__/database/jdbcxBuiltinDriver.spec.ts apps/desktop/src/lib/__tests__/database/managedJdbcDrivers.spec.ts
pnpm exec vitest run apps/desktop/src/lib/backend/__tests__/jdbcPluginStatus.spec.ts apps/desktop/src/lib/connection/connectionParameterCatalog.spec.ts apps/desktop/src/stores/__tests__/connectionStore.metadataLoading.spec.ts apps/desktop/src/stores/__tests__/connectionStore.timeout.spec.ts
pnpm exec vitest run apps/desktop/src/composables/__tests__/useAppUpdater.spec.ts apps/desktop/src/composables/__tests__/useComponentUpdates.spec.ts apps/desktop/src/components/layout/UpdateDialog.spec.ts apps/desktop/src/components/layout/__tests__/AppToolbar.updateEntry.spec.ts
pnpm exec vitest run apps/desktop/src/components/layout/__tests__/DseditDialog.spec.ts apps/desktop/src/components/layout/__tests__/AppToolbar.dseditEntry.spec.ts apps/desktop/src/lib/settings/__tests__/settingsSearch.spec.ts apps/desktop/src/lib/settings/__tests__/settingsTransfer.spec.ts
node --test scripts/build-desktop-preserve.test.mjs
cargo test -p dbx-core --no-default-features --features sqlite-bundled local_plugin_status_validates_installation_without_release_metadata
```

更完整的前端覆盖还应包括 `ConnectionDialog.hostTrim.spec.ts`、`AppToolbar.webBranding.spec.ts`、`queryStore.tableDataRefresh.spec.ts`。完整质量检查遵循仓库 `pnpm check`、Rust 检查及测试指南。

JDBC 定制测试位于 `plugins/jdbc/src/test/java/app/dbx/jdbc/`，重点为 `SybaseDriverQuirksTest` 和 `DbxJdbcPluginTest`。若已确认本机缓存 Gradle 路径，可使用：

```powershell
$jdbcGradle = 'C:\实际缓存路径\gradle-9.8.2\bin\gradle.bat'
& $jdbcGradle -p plugins/jdbc --offline test --tests app.dbx.jdbc.SybaseDriverQuirksTest --tests app.dbx.jdbc.DbxJdbcPluginTest
```

这是路径模板；离线模式要求相关依赖已经缓存。不要将 agents 工程的测试结果当作 plugins/jdbc 定制测试结果。

### 6.2 真实 ASE 验收

- [ ] 结构化字段连接与手填 URL 连接均成功；旧连接编辑后不丢失设置。
- [ ] 指定数据库、切换数据库、dbo 及其他所有者对象读取正确。
- [ ] 中文查询结果显示正常，确认实际服务器字符集与 cp936 设置匹配。
- [ ] 带稳定排序的连续分页没有重复或遗漏；大表第一页关闭没有异常长等待。
- [ ] 查询取消、断开和重连行为正常。
- [ ] 如业务需要写入、事务、DDL 或存储过程编辑，分别验证，不用只读测试代替。

可用于基础只读检查的示例：

```sql
select @@version as ase_version,
       db_name() as current_db,
       '中文测试' as chinese_text,
       datalength('中文测试') as text_bytes
```

### 6.3 Windows 和界面验收

- [ ] 验证实际 EXE 内置的是本次定制插件，且精简包不含 Java 与离线 WebView2。
- [ ] 首次部署、重复启动、缺失/损坏驱动恢复通过。
- [ ] 有兼容系统 Java、没有 Java、用户指定 Java 三种场景分别验证。
- [ ] Java 准备期间取消连接，完成下载后不自动连接。
- [ ] 干净 Windows 环境安装、缺少 WebView2 场景、旧版本覆盖安装分别验证。
- [ ] 客户端和 JDBC 官方更新入口隐藏（含设置 → 外观 → 工具栏 → 右侧工具栏中的「检查更新」）；其他驱动、MCP、插件更新正常。
- [ ] Windows 桌面端“更多工具”中可见 `dsedit`，可读写 `C:\sybase\client\ini\sql.ini` 的 `[pos_server]` 且不破坏已有节与 GBK/ANSI 注释；支持在设置中开关、排序与固定到主工具栏；Web 端隐藏。
- [ ] 连接树缓存恢复后没有残留加载动画。
- [ ] 未改动内容的重复打包能够复用缓存；修改前端后安装包确实包含新内容。

### 6.4 验证状态说明

**2026-11-30 首次构建验证**：

- 定制前端回归 16 个 spec、410 个用例通过；`scripts/build-desktop-preserve.test.mjs` 通过；`pnpm typecheck` 通过。
- JDBC 插件 `SybaseDriverQuirksTest`、`DbxJdbcPluginTest`：Gradle BUILD SUCCESSFUL（3 分 09 秒）。
- `cargo test -p dbx-core ... local_plugin_status_validates_installation_without_release_metadata` 通过（debug 冷编译 15 分 56 秒）。
- 首个 `DBX_0.6.76_x64-setup.exe`（46,004,415 字节，SHA-256 `97afeb72dff2c251918a8a5c0b2c6724c08f8402ce87a7d6d7f280c81eaeae13`）通过解包验证；release 编译 10 分 33 秒，未重编 openssl-sys。

**2026-12-01 提交历史规范化后重建**：

- 门禁：`sync-connection-types --check`、`oxfmt --check`、`pnpm lint`（60 warnings / 阈值 61）、`node --test scripts/build-desktop-preserve.test.mjs`、`pnpm typecheck` 全部通过。按策略未跑 vitest、JDBC Gradle 与 cargo。
- 新安装包 `DBX_0.6.76_x64-setup.exe`（45,991,665 字节，SHA-256 `2b0b6d9afa5aa9f3eb77859d3d0091f8afac8039489120deb4a0e7907edaa2e4`）构建成功，`verify-windows-minimal.ps1` PASS（6 项检查全过）。
- 本次为整链重编（release 39 分 02 秒）：首次构建因 bash 的 `LIB` 缺少 Windows SDK 路径而在 `libsqlite3-hotbundle` 链接失败，补齐后 `libsqlite3-hotbundle` → `dbx-core` → `dbx` 全链重编。日志中未出现 `Compiling openssl-sys`。

**2026-12-04 `dsedit` 工具与工具栏设置隐藏 `checkUpdates`（提交 `cf2168e26`）**：

- 前端自动化：`DseditDialog.spec.ts`、`AppToolbar.dseditEntry.spec.ts`、`settingsSearch.spec.ts`、`settingsTransfer.spec.ts` 等 6 个 spec 共 166 用例通过；`sync-connection-types --check`、`oxfmt --check`（4285 文件）、`pnpm lint`（0 error / 60 warnings）、`vue-tsc --noEmit`（`NODE_OPTIONS=--max-old-space-size=8192`）全部通过。
- Rust 自动化：`rustfmt --edition 2021 --check` 通过；`cargo check --manifest-path src-tauri/Cargo.toml --no-default-features --features sqlite-bundled --tests` 通过；`dsedit.rs` 8 个单元测试通过。
- 本机桌面开发态：`pnpm dev:tauri`（搭配 `$env:CARGO_PROFILE_DEV_DEBUG='line-tables-only'`）编译链接并成功启动桌面端供人工验证。
- 未执行：尚未针对 `cf2168e26` 重新构建与解包验证 NSIS 精简安装包（当前最新成品安装包仍来自 `d43bccc30`）。

以上自动化与解包验证不等于真实 ASE 连接、GUI 安装或覆盖升级已验收；6.2 和 6.3 中的人工复验项仍需在目标环境执行。

## 7. 合并上游时的维护要求

1. 先检查当前分支和用户未提交改动；保留用户现场修改。
2. 确认本次使用的上游基线，不能使用落后的本地 main 统计全部定制。
3. 预览冲突后再执行实际合并，保留兼容的上游新增功能。
4. 重点检查更新策略调用点（含 `settingsSearch.ts` 的 `officialAppUpdateOnly`）、Sybase 方言识别、JDBC 插件 SELECT 行数限制、catalog 切换、连接表单模式、Java 准备顺序、树缓存清理、Windows 资源初始化，以及 Windows 专属 `dsedit` 工具栏入口与 Tauri 命令注册。
5. JDBC 插件版本更新时同步检查构建版本、manifest、运行时锁和文档，并重新准备带当前源码摘要的运行时输入。
6. 构建缓存优化不能跳过最新前端构建，也不能使变更后的插件继续使用旧 payload。
7. 完成相关自动化测试后，按实际变更决定真实数据库和安装包复验范围，分别报告结果。

只读定位命令：

```powershell
git status --short
git branch -vv
git log --oneline origin/main..dev
git diff --stat origin/main dev
git diff --name-only origin/main dev
git merge-base origin/main dev
```

需要预览指定两条分支的合并冲突时，可用 `git merge-tree --write-tree --name-only dev main`，但必须先确认 main 已是希望合入的版本。该命令不替代业务兼容检查。

## 8. 已知边界和后续优先事项

| 项目 | 状态和下一步 |
| --- | --- |
| ASE 基础适配 | 代码已实现；发布时对目标服务器复验连接、中文、元数据、分页和取消 |
| 高级 ASE 能力 | 未建立完整验收结论；按实际需求补充 DDL、过程和事务测试 |
| 官方更新保护 | 当前禁用；未来自建更新源后再设计启用和迁移流程 |
| Gradle 本地流程 | wrapper 9.9.2 已在 `~/.gradle` 缓存，`prepare-windows-runtime.ps1` 可直接使用，无需回退 9.8.2 |
| Windows 完整离线安装 | 当前精简包不提供缺失 Java/WebView2 时的完全离线能力 |
| Windows 覆盖升级 | 需要真实安装验证；检查脚本或解包成功不足以证明升级过程无问题 |
| 重复打包缓存 | 已实现稳定输入；工具链、特性、依赖、源码变化仍可能正常触发长时间编译 |
| 现有开发文档 | `docs/sybase-ase-development.md` 含较早的开发安装叙述；精简包是否内置 jTDS 以当前打包脚本及 windows-custom-runtime.md 为准 |
| 原有工作区标记 | 合并前确认两个文件仅有换行标记，已清除 |

推荐接手顺序：先检查 Git 状态和基线，再阅读本文件第 3 节相关模块，随后运行对应测试，最后按发布目标完成真实 ASE 与实际安装包验证。

## 9. 补充资料

- [仓库开发指南](AGENTS.md)
- [Sybase 开发说明](docs/sybase-ase-development.md)
- [Windows 定制运行时与打包说明](docs/windows-custom-runtime.md)
- [运行时版本与校验锁](scripts/windows-runtime.lock.json)
