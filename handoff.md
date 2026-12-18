# DBX 定制版交接手册

这份手册面向接手 `C:\Users\Administrator\code\dbx` 定制分支 `dev` 的人，按最新代码和 Git 记录整理。读完它，你应该能弄清三件事，这个分支相对上游改了什么、平时怎么开发与验收、哪些地方还没在真实环境走通。

## 当前状态与基线

| 项目 | 当前值 |
| --- | --- |
| 工作分支 | `dev` |
| 最新提交 | `a66a3e0fd`（合并上游 `0.6.77` 到 `0.6.83`，本次文档更新前） |
| 最近一次安装包构建来源 | `a66a3e0fd`（运行时 `sourceCommit` 为 `a66a3e0fdd36c37088e9b8dc3f6205f1298b2a48`） |
| 上游对比基线 | `origin/main`，提交 `66b089cb0`（2026-12-18 已同步，本地 `main` 已快进） |
| 远程仓库 | `origin` 指向 `https://github.com/hobyleo/dbx.git` |
| 应用与组件版本 | DBX `0.6.83`、定制 JDBC 插件 `0.1.58`、jTDS `1.3.1`、锁定的 JDK `21.0.13+9-LTS` |
| 定制差异规模 | 相对 `origin/main` 改动 68 个文件，新增 3217 行，删除 326 行（不含本次文档更新） |

说明一下口径。文中写到“已实现”，只代表代码里有对应逻辑，不代表所有真实环境都验收过。随上游合进来的能力也不算在本分支的定制清单里。

2026-12-01 我们对 `origin/main..dev` 当时独有的 12 个提交统一改写过提交信息，旧历史留在标签 `archive/dev-20261201`，对应旧末端 `5602305bc`，发布标签 `v0.6.76-custom.1` 指向改写后的 `d43bccc30`。如果另一台机器上有早于那天的克隆，需要先执行 `git fetch` 和 `git reset --hard origin/dev`。

## 定制改动清单

这一版围绕 Windows 下的 Sybase ASE 12 使用场景做了八项改动。每项只交代来龙去脉、关键代码和维护时容易踩坑的地方。

### Sybase ASE 12 适配与连接表单

在 SQL 数据库分类里新增了 `Sybase ASE (jTDS)`（内部标识 `sybase-ase`），底层走通用 JDBC 连接和托管驱动 `net.sourceforge.jtds:jtds:1.3.1`，驱动类为 `net.sourceforge.jtds.jdbc.Driver`。如果老配置里手动指过本地 jTDS JAR，依然按本地路径优先，不会把原来跑通的环境冲掉。

jTDS 同时支持 SQL Server 和 Sybase，代码里专门把两者拆开，避免 Sybase URL 误走 SQL Server 的元数据逻辑。针对 ASE 12 不支持现代分页语法的特点，定制 JDBC 插件做了三件事。读取 schema 前先切换 catalog，让旧版 `getSchemas()` 从目标库里读出所有者；分页走结果集跳行，并对匹配的 `SELECT` 设上限为“偏移量加页大小加 1”，多取那一行用来判断有没有下一页，顺手防止关闭结果集时还把后面未读数据全拖完；行数上限严格只加在匹配的 `SELECT` 上，因为 jTDS 的 `ROWCOUNT` 会影响写语句，以后改插件时千万别放开到所有 SQL。

新建和编辑连接时，表单改成类似 MySQL 的结构化布局，默认主机 `127.0.0.1`、端口 `5000`、数据库留空、参数默认 `TDS=5.0;charset=cp936`。界面隐藏了驱动类、JAR 和 classpath 输入框，其他 JDBC 数据库通过抽出来的 [JdbcDriverFields.vue](apps/desktop/src/components/connection/JdbcDriverFields.vue) 继续保留这些控件。如果用户自己填了完整 JDBC URL，结构化字段会自动禁用，以手填 URL 为准。表单模式和参数存在 `external_config.sybase_form`，重新编辑时原样恢复；老的完整 URL 配置继续按 URL 模式打开。

实现细节和实库只读检查 SQL 单独写在 [Sybase ASE 12 定制说明](docs/sybase-ase-development.md)。主要涉及文件包括 [sybaseConnection.ts](apps/desktop/src/lib/database/sybaseConnection.ts)、[sybaseConnectionForm.ts](apps/desktop/src/lib/database/sybaseConnectionForm.ts)、[jdbcProductProfiles.ts](apps/desktop/src/lib/database/jdbcProductProfiles.ts)、[managedJdbcDrivers.ts](apps/desktop/src/lib/database/managedJdbcDrivers.ts)、[jdbcDialect.ts](apps/desktop/src/lib/database/jdbcDialect.ts)、[ConnectionDialog.vue](apps/desktop/src/components/connection/ConnectionDialog.vue) 和 [DbxJdbcPlugin.java](plugins/jdbc/src/main/java/app/dbx/jdbc/DbxJdbcPlugin.java)。

### JDBC 就绪检查与 Java 准备

连数据库之前，JDBC 产品和 JDBCX 就绪检查改为传入 `jdbcPluginStatus(false)`，只检查本地插件有没有装好、协议版本对不对，不再为了等远端版本接口而卡住连接。桌面命令和 Web 接口分别增加了 `checkUpdates` 和 `check_updates=false` 参数；驱动管理和显式检查更新依然允许访问远端。

桌面端首次使用 JDBC 时，如果本地已经有兼容的 Java 就直接复用，用户手动指定了系统或自定义 Java 也会照用；都没有时再下载托管 Java 21。Sybase 连接把准备 Java 的动作提前到前端连接超时计时之前，下载中途取消连接的话，下载完也不会偷偷继续连。Web 端的 `ensureBundledJdbcRuntime` 是空实现，不碰桌面打包资源。

主要代码在 [jdbcProductProfile.ts](apps/desktop/src/lib/database/jdbcProductProfile.ts)、[jdbcxBuiltinDriver.ts](apps/desktop/src/lib/database/jdbcxBuiltinDriver.ts)、[jdbc.rs](crates/dbx-core/src/connection/jdbc.rs)、[plugins.rs](src-tauri/src/commands/plugins.rs)、[jdbc.rs](crates/dbx-web/src/routes/jdbc.rs)、[connectionStore.ts](apps/desktop/src/stores/connectionStore.ts) 和 [bundled_jdbc.rs](src-tauri/src/bundled_jdbc.rs)。

### 官方更新保护

定制客户端和定制 JDBC 插件都不能直接走上游官方更新，否则一升级就把 Sybase 改动盖没了。总开关放在 [officialUpdatePolicy.ts](apps/desktop/src/lib/updates/officialUpdatePolicy.ts)，目前 `app` 和 `jdbc` 都设为 `false`。

关掉这两个开关后，客户端更新器停止自动拉取官方更新，顶部工具栏隐藏客户端更新入口，设置页隐藏客户端与 JDBC 更新项，“设置 / 外观 / 工具栏 / 右侧工具栏”以及设置搜索同步隐藏 `checkUpdates`（上游配置结构和已有配置键仍保留，合并时少冲突）。更新中心隐藏客户端页签、官方历史版本回退入口和 JDBC 页签；JDBC 不计入待更新红点，批量更新跳过 JDBC，驱动管理器也拦住用官方安装包覆盖本地 JDBC 插件。其他数据库驱动、MCP 和市场插件的更新照常工作。

这套策略管的是界面与正常更新流程，算不上后端安全隔离。将来如果自己搭了定制发布源，再评估放开开关。相关文件有 [useAppUpdater.ts](apps/desktop/src/composables/useAppUpdater.ts)、[useComponentUpdates.ts](apps/desktop/src/composables/useComponentUpdates.ts)、[DriverStoreDialog.vue](apps/desktop/src/components/config/DriverStoreDialog.vue)、[UpdateDialog.vue](apps/desktop/src/components/layout/UpdateDialog.vue)、[EditorSettingsDialog.vue](apps/desktop/src/components/editor/EditorSettingsDialog.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue) 和 [settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts)。

### 界面精简

面向内部交付时去掉了几处社区和外链入口。顶部工具栏删掉了 GitHub 按钮、折叠菜单项、对应事件绑定以及工具栏可见性设置里的 GitHub 开关；设置页删掉了 QQ、Discord、微信、飞书、GitHub、官方文档卡片，也移除了设置页里嵌入的 `ChangelogPanel`（更新中心里的 changelog 页签还在）。其他地方的开源许可、品牌和文档没有动。

主要代码在 [App.vue](apps/desktop/src/App.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue)、[EditorSettingsDialog.vue](apps/desktop/src/components/editor/EditorSettingsDialog.vue) 和 [settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts)。

### 连接树缓存转圈修复

之前碰到过一个烦人的现象，连接树节点缓存把 `isLoading: true` 也存了下来，下次打开表已经列出来了，旁边的加载转圈却停不下来。我们在 [connectionStore.ts](apps/desktop/src/stores/connectionStore.ts) 的 `stripTreeNodeExpansionState` 里，生成缓存副本时递归把 `isExpanded` 和 `isLoading` 清掉，不动当前活动树上正在请求的真实状态（上游原 `connectionStore.metadataLoading.spec.ts` 已在 `0.6.83` 随上游测试套件精简移除）。

### Windows Sybase `dsedit` 工具

很多老业务程序依赖本机 Sybase Open Client 的 `C:\sybase\ini\sql.ini` 和 `C:\sybase\client\ini\sql.ini`。我们在 Windows 桌面端（Tauri）的顶部工具栏“更多工具”下拉菜单里加了一个 `dsedit` 入口（`ServerCog` 图标，默认显示），并在设置里的工具栏定制中支持开关、排序和固定到主工具栏。Web 端和非 Windows 系统看不到这个入口，Web 配置导出也会自动排除 `dsedit`。

点开弹窗后标题固定叫 `dsedit`，无论中英文界面都不翻译，界面里只有 IP 和端口两行输入框，没有占位文字。打开时自动聚焦 IP，按 `Enter` 保存，按 `Esc` 或点取消直接关闭不写文件。读写规则走严格匹配，区分大小写也不裁剪行首尾空格，只处理 `[pos_server]` 节下的 `TCP` 协议项。读的时候按 `C:\sybase\ini\sql.ini` -> `C:\sybase\client\ini\sql.ini` 顺序回退，节内优先取 `master=TCP,<ip>,<port>`，缺少 `master=` 才回退 `query=`，文件、节或有效项缺失时填默认空 IP 和端口 `5000`。写的时候复用同一套逻辑同时更新两个 `sql.ini`，把 `master=` 和 `query=` 一起写成 `TCP,<ip>,<port>`，目录、文件或 `[pos_server]` 节不存在就自动补出来；已有文件按原始字节保留其他节、其他键、GBK/ANSI 注释和原有换行符，清理节里重复的 `master=`/`query=` 行，并保证不同节之间以及文件末尾恰好保留一行空白行。

IP 必填且不能有逗号和空白，端口必填且必须在 `1` 到 `65535` 之间，清空端口会直接报错，不会静默填回 `5000`。写文件遇到权限问题不做 UAC 提权，留在弹窗里直接提示错误。这个工具只管本机 `sql.ini`，和 DBX 自己保存的 Sybase 连接互不干扰。

主要代码在 [dsedit.rs](src-tauri/src/commands/dsedit.rs)、[DseditDialog.vue](apps/desktop/src/components/layout/DseditDialog.vue)、[AppToolbar.vue](apps/desktop/src/components/layout/AppToolbar.vue)、[toolbarCustomization.ts](apps/desktop/src/lib/settings/toolbarCustomization.ts)、[settingsStore.ts](apps/desktop/src/stores/settingsStore.ts)、[settingsSearch.ts](apps/desktop/src/lib/settings/settingsSearch.ts) 以及 `apps/desktop/src/lib/backend/` 下的三个适配文件。测试在 [DseditDialog.spec.ts](apps/desktop/src/components/layout/__tests__/DseditDialog.spec.ts)、[AppToolbar.dseditEntry.spec.ts](apps/desktop/src/components/layout/__tests__/AppToolbar.dseditEntry.spec.ts)、[settingsSearch.spec.ts](apps/desktop/src/lib/settings/__tests__/settingsSearch.spec.ts) 和 [settingsTransfer.spec.ts](apps/desktop/src/lib/settings/__tests__/settingsTransfer.spec.ts)。

### Windows 精简安装包与编译缓存复用

定制安装包走精简方案，只内置定制 JDBC 插件、jTDS 1.3.1 和对应许可文件，不打包 Java 运行时，也不打包离线 WebView2 安装器。应用启动建立插件会话前，[bundled_jdbc.rs](src-tauri/src/bundled_jdbc.rs) 会根据 `custom-jdbc/runtime.json` 里的 SHA-256 把 `jdbc-offline.zip` 导入到目标机器的驱动目录，文件一致就跳过，缺失或损坏就重新恢复，并把 Maven 清单里的路径改写成目标机本地路径。

为了兼顾重复打包速度和 C 盘 SSD 空间，发布流程做了几处缓存保护与瘦身。准备阶段精简包默认加 `-SkipJre` 跳过未使用的 `jlink` JRE 构建；资源固定输出到 `target/custom-runtime/windows-minimal-resources/`，ZIP 条目按固定顺序和时间戳写入，内容没变就不重写；前端通过 [build-desktop-preserve.mjs](scripts/build-desktop-preserve.mjs) 先编到临时目录再同步到 `dist/`，未变化的文件保住时间戳，防止 Rust 重嵌静态资源导致整包重编；打包时通过 `vs-env.sh` 统一 Visual Studio x64 环境变量、以 `CARGO_PROFILE_RELEASE_LTO=off` 与 `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` 减少 `.rlib` 体积并加速编译，并在构建成功后用 `cargo sweep` 清理旧哈希残留。完整的两阶段打包机制和校验方式看 [Windows 定制运行时与精简安装包说明](docs/windows-custom-runtime.md)，日常发版直接照 [发布工作流](skills/dbx-release/SKILL.md) 走。

## 开发环境与常用命令

仓库根目录 [`.nvmrc`](.nvmrc) 固定 Node.js `22.23.3`，项目要求 pnpm `10.34.7`、Rust `1.88` 及以上，JDBC 插件需要 Java 21，Windows 原生编译还需要 Visual Studio 2022 x64 C++ 工具链、Perl 和 7-Zip。

目录分工上，前端代码在 `apps/desktop/src/`，Tauri 桌面壳在 `src-tauri/`，公共数据库逻辑在 `crates/dbx-core/`，Web 后端在 `crates/dbx-web/`，我们改动的 JDBC 插件在 `plugins/jdbc/`（注意别和 `agents/` 下其他数据库代理搞混），定制打包脚本都在 `scripts/`。

在 Windows 上启动桌面调试版有个曾踩过的坑。早期完整 debug 配置下，`dbx-core` 编出来的 `.rlib` 会涨到 4 GB 以上，直接撞上 Windows COFF 归档上限导致 `rust-lld` 链接失败。目前根目录 [Cargo.toml](Cargo.toml) 的 `[profile.dev]` 已默认设为 `debug = "line-tables-only"`，启动前加载本地开发环境即可正常编过并复用外部依赖缓存。

```powershell
. .\.dbx-dev\Enter-Dev.ps1
pnpm dev:tauri
```

Web 端分别运行 `pnpm dev:web` 和 `pnpm dev:backend`。前端类型检查如果碰到 Node 默认 4 GB 堆内存爆掉，给 `NODE_OPTIONS` 加大到 `--max-old-space-size=8192` 或 `12288` 再跑。

## 关键提交记录

只留理解定制脉络用得上的节点，更早的归档历史可通过 `archive/dev-20261201` 查看。

| 提交 | 内容 |
| --- | --- |
| `fa2ef454f` | Sybase ASE 12 基础查询、官方更新保护与界面精简 |
| `2a66f2743` | Sybase 结构化连接表单 |
| `021b0693d` | Windows 精简安装包与内置 JDBC 运行时初始化 |
| `1cc2588ce` | 合并上游并修复连接树缓存转圈残留 |
| `7a9a5988a` | Windows 安装包编译缓存复用 |
| `8890f64fa` | 合并上游 `a9c497363`，同步应用到 `0.6.76`、JDBC 插件到 `0.1.57` |
| `d43bccc30` | 规范提交历史并补齐发版门禁，也是最近一次构建安装包的基线 |
| `cf2168e26` | 新增 Windows Sybase `dsedit` 工具，并在工具栏设置与搜索中隐藏 `checkUpdates` |
| `04f911160` | 重写并精简定制交接文档与发布技能手册 |
| `c28e5ed04` | 合并上游 `2561a92eb`（125 个提交），同步应用到 `0.6.77`、JDBC 插件与运行时锁到 `0.1.58` |
| `4ada81953` | 运行时准备增加 `-SkipJre` 选项并优化构建缓存与瘦身流程 |
| `e75cffa81` | `dsedit` 同步写入两处 Sybase `sql.ini` 并规范化空行 |
| `a66a3e0fd` | 合并上游 `66b089cb0`（470 个提交），同步应用到 `0.6.83`（JDBC 插件维持 `0.1.58`） |

每次同步上游时，如果 JDBC 插件版本变了，至少要联动核对 `plugins/jdbc/build.gradle`、`plugins/jdbc/manifest.json` 和 `scripts/windows-runtime.lock.json` 三处，文本合并没冲突不代表版本和行为没飘。

## 验证现状与人工验收清单

### 已经跑过的检查

- **2026-12-18（`a66a3e0fd`，合并上游 `0.6.83` 并构建最小安装包）**。通过发版默认六项门禁，包括 `pnpm install --frozen-lockfile`、`sync-connection-types --check`（89 个连接类型，112 个配置档）、全量 `oxfmt --check`（3432 个文件）、`pnpm lint`（0 错误，46 警告，上限 61）、`build-desktop-preserve.test.mjs`（1/1）和 `pnpm typecheck`。`runtime-a66a3e0fd`（`-SkipJre`，12 个文件，JDBC 插件 `0.1.58`，`sourceCommit` 为 `a66a3e0fdd36c37088e9b8dc3f6205f1298b2a48`）通过 `-VerifyOnly`。打出的 `target/release/bundle/nsis/DBX_0.6.83_x64-setup.exe`（54,840,915 字节，SHA-256 `e114c583333b7f8b4326756d175c12782d7672beb0d0a26016f598da052d571b`）通过 `verify-windows-minimal.ps1` 全部 6 项解包检查。因上游合并引起依赖变化，构建触发了 `openssl-sys v0.9.117` 重编，总耗时 34 分 32 秒（Rust release 编译 33 分 15 秒）。测试套件按策略跳过（未重跑 Vitest、JDBC Gradle 测试和 Cargo 套件）。
- **2026-12-04（`c28e5ed04`，合并上游 `0.6.77` 并构建最小安装包）**。通过发版默认六项门禁，包括 `pnpm install --frozen-lockfile`、`sync-connection-types --check`（89 个连接类型，111 个配置档）、全量 `oxfmt --check`（4339 个文件）、`pnpm lint`（0 错误，59 警告，上限 61）、`build-desktop-preserve.test.mjs`（1/1）和 `pnpm typecheck`。`runtime-c28e5ed04`（418 个文件，JDBC 插件 `0.1.58`，`sourceCommit` 为 `c28e5ed04313717ce8964f6e976b1cfbfd4cb140`）通过 `-VerifyOnly`。打出的 `target/release/bundle/nsis/DBX_0.6.77_x64-setup.exe`（46,470,452 字节，SHA-256 `6f6bb0ff8198403737f2af3f0aefee5ec5481c8ab5eb66afca72de18a46bcbc9`）通过 `verify-windows-minimal.ps1` 全部 6 项解包检查。因上游合并引起依赖变化，构建触发了 `openssl-sys` 重编，总耗时 39 分 00 秒（Rust release 编译 37 分 34 秒）。测试套件按策略跳过（未重跑 Vitest、JDBC Gradle 测试和 Cargo 套件）。
- **2026-12-04（`cf2168e26`，`dsedit` 与工具栏更新项隐藏）**。跑过 `DseditDialog.spec.ts`、`AppToolbar.dseditEntry.spec.ts`、`settingsSearch.spec.ts`、`settingsTransfer.spec.ts` 等 6 个前端 spec，166 个用例全过；跑过 `sync-connection-types --check`、全量 `oxfmt --check`（4285 个文件）、`pnpm lint`（0 错误，60 警告，上游阈值 61）和 `vue-tsc --noEmit`；Rust 侧通过 `rustfmt --check`、`cargo check --tests` 和 `dsedit.rs` 8 个单元测试；本机用 `pnpm dev:tauri` 编译启动了桌面端。
- **2026-12-01（`d43bccc30`，规范历史后重建安装包）**。通过发版默认门禁，打出的 `DBX_0.6.76_x64-setup.exe`（45,991,665 字节，SHA-256 `2b0b6d9afa5aa9f3eb77859d3d0091f8afac8039489120deb4a0e7907edaa2e4`）通过 `verify-windows-minimal.ps1` 全部 6 项解包检查。测试套件按策略跳过。

日常回归常用命令整理在 [发布构建与门禁手册](skills/dbx-release/references/build.md)。如果是改了 Sybase 或 `dsedit` 代码，顺手跑一下对应的 Vitest spec 即可，这台机器上全量 Vitest 有 39 个环境相关失败，不要拿全量结果当门禁。

```powershell
pnpm exec vitest run apps/desktop/src/components/layout/__tests__/DseditDialog.spec.ts apps/desktop/src/components/layout/__tests__/AppToolbar.dseditEntry.spec.ts apps/desktop/src/lib/settings/__tests__/settingsSearch.spec.ts apps/desktop/src/lib/settings/__tests__/settingsTransfer.spec.ts
```

### 仍需人工在目标环境验收的项目

自动化测试和 7-Zip 解包都不连真库，也不替代干净 Windows 机器上的真实安装体验。发给业务方之前，下面这些项还得按改动范围挑着实测。

- [ ] 真实 ASE 12 服务器验证结构化连接、手填 URL 连接、切库、读 `dbo` 及其他所有者对象、中文 cp936 读写、带排序的连续分页、查询取消与重连。如果业务要用写语句、事务、DDL 或存储过程编辑，单独测，别拿只读验证顶替。
- [ ] 干净 Windows 机器测试全新安装、旧版覆盖升级、缺 Java 与缺 WebView2 的联网下载过程，以及下载 Java 中途取消连接的行为。
- [ ] 核对界面里客户端和 JDBC 官方更新入口都已隐藏（包括工具栏设置里的「检查更新」），而其他驱动、MCP 和插件更新还能正常用。
- [ ] 在 Windows 桌面端验证 `dsedit` 弹窗同时读写 `C:\sybase\ini\sql.ini` 与 `C:\sybase\client\ini\sql.ini` 的 `[pos_server]`，确认不破坏已有节和 GBK/ANSI 注释、节间与文件末尾恰好保留一行空白行，且可在工具栏设置中开关、排序和固定；同时确认 Web 端不显示该入口。
- [ ] 连接树缓存恢复后没有残留转圈动画。

## 合并上游与已知边界

合并上游 `main` 的完整步骤和定制点核对命令都在 [上游合并手册](skills/dbx-release/references/merge.md)。动手前记住两条规矩，先确认本地 `dev` 工作区干净，本地 `main` 也已拉到最新 `origin/main`；合并后别光看 Git 没报冲突就放心，必须逐项检查更新开关、Sybase 方言与分页、树缓存清理、Windows 资源初始化、`dsedit` 入口注册以及上游自己新增的功能是否都完整保留。

几个明确存在的边界先记在这里，省得踩坑。

- ASE 12 目前定位在基础连接、对象浏览和查询，深分页依然偏慢，查询大表时最好加筛选条件和稳定排序；高级 DDL 编辑和存储过程脚本还没有系统验收过。
- 精简安装包不包含 Java 和离线 WebView2，完全断网且没有这两个运行时的目标机装完后需要额外补运行时。
- 同一份代码目录不要并发跑多个安装包构建，因为精简配置共用 `target/custom-runtime/windows-minimal-resources/`。
- `plugins/jdbc` 的 Gradle wrapper 指向 `9.9.2`，本机 `~/.gradle` 已经有缓存，跑 `prepare-windows-runtime.ps1` 直接用即可，不再需要以前临时回退 9.8.2 的做法。

## 相关文档

- [仓库开发指南](AGENTS.md)
- [Sybase ASE 12 定制说明](docs/sybase-ase-development.md)
- [Windows 定制运行时与精简安装包说明](docs/windows-custom-runtime.md)
- [DBX 发布工作流](skills/dbx-release/SKILL.md)
- [运行时版本与校验锁](scripts/windows-runtime.lock.json)
