---
name: dbx-release
description: 同步上游 main 到 dev 并保留定制，完成本地门禁检查（生成物、格式、lint、缓存回归、类型）后构建、验证 Windows 最小安装包，最后更新 handoff.md 并推送。用于"同步上游/合并 main/打最小包/出安装包"等发布任务。
allowed-tools: Read, Write, Edit, Bash, PowerShell, Grep, Glob
---

# DBX 定制版发布工作流

这份技能只管发布顺序、门禁条件和常见踩坑。当前版本号、最新提交和上次验证结论都以仓库根目录的 [handoff.md](../../handoff.md) 为准，这里不重复抄状态。

所有细节拆成两份手册，按阶段翻阅即可。

- 上游同步、版本联动、定制核对和提交规范看 [上游合并手册](references/merge.md)。
- 本机环境路径、门禁检查、运行时准备、打包、7-Zip 验证和清理看 [发布构建与门禁手册](references/build.md)。

## 判断走哪条路线

先看用户这次要做什么。如果要求同步上游、合并 `main` 或发布新版本，走完整发布，从阶段 0 一直走到阶段 8。如果只是基于当前 `dev` 重新打安装包，走只出包路线，跳过阶段 1，仍然必须做阶段 0 预检和阶段 2 门禁，再从阶段 3 往下走。两条路线都要求工作区干净。

## 阶段顺序

### 阶段 0 预检

确认当前分支是 `dev` 且 `git status --porcelain` 为空。只要还有未提交改动就先停下，请用户自己提交或暂存，不要代为提交。接着读一遍 `handoff.md`，掌握当前应用版本、JDBC 插件版本、上次发布基线和已知边界。

### 阶段 1 合并上游（完整发布）

按 [上游合并手册](references/merge.md) 同步 `origin/main` 并合并到 `dev`，联动核对 JDBC 插件版本、应用版本和锁文件（含 `Cargo.lock`），再逐条检查全部定制点有没有被上游覆盖，包括 Sybase 适配与表单、内置 `bundled_jdbc` 接线、官方更新保护（含工具栏设置隐藏）、连接树缓存清理、界面精简以及 Windows `dsedit` 工具。确认无误后打本地合并提交 `M1`，此时先不推送，也不改 `handoff.md`。

### 阶段 2 打包前门禁

按 [发布构建与门禁手册](references/build.md) 的“打包前门禁检查”从便宜到贵跑完六项默认检查，依次覆盖依赖锁定、生成物同步、代码格式、lint、前端缓存保留脚本测试和 TypeScript 类型检查。六项全绿才能进下一阶段。按照既定策略，这一步不跑 Vitest、JDBC Gradle 和 Cargo 套件，也不拿全量 Vitest 当门禁。

### 阶段 3 准备运行时与精简配置

按 [发布构建与门禁手册](references/build.md) 准备 `target/custom-runtime/runtime-<短SHA>`（精简包模式传 `-SkipJre` 跳过无用的 `jlink` JRE 构建）并跑通 `-VerifyOnly`，再执行不含 `-Build` 的 `build-windows-minimal.ps1` 生成精简配置与资源。准备目录必须尚不存在；如果是只出包路线，而且 `runtime-<HEAD短SHA>` 已存在且其 `runtime-manifest.json` 里的 `sourceCommit` 等于当前 `HEAD`，跑一次 `-VerifyOnly` 通过后可以直接复用。

### 阶段 4 构建安装包

切到 Git Bash，导入 VS x64 链接环境与本机工具路径，设置 `NODE_OPTIONS` 和缓存指纹变量后执行 `pnpm exec tauri build --bundles nsis`，命令超时按 60 分钟申请。具体脚本与缓存避坑见 [发布构建与门禁手册](references/build.md)。

不要直接调用 PowerShell 脚本的 `-Build` 分支，PowerShell 工具 10 分钟的硬超时会把冷编译中途杀掉；也不要挂 Monitor，万一中途中断，用原命令重跑就能复用 Cargo 中间产物。

### 阶段 5 解包验证

用 `scripts/verify-windows-minimal.ps1` 对新生成的 NSIS 安装包做 7-Zip 解包自检，输出目录必须不存在。全部检查 PASS 后，记下安装包文件名、字节大小和 SHA-256。

### 阶段 6 更新交接文档并提交

先跑一次 `git status --porcelain`，确认工作区没有构建过程意外留下的脏文件（如 `Cargo.lock` 改动或 `sweep.timestamp`）；若有，先排查处理干净再继续。接着把本次发布的新事实补进 `handoff.md`，包括最新功能或合并提交 `M1`、上游基线、应用与插件版本、安装包路径与大小、SHA-256、验证结果、测试套件按策略跳过说明以及运行时 `sourceCommit`。最后按英文 conventional commits 规范提交文档改动 `M2`，例如下面这条命令。

```powershell
git add handoff.md
git commit -m "docs: record <version> merge and minimal installer verification"
```

### 阶段 7 推送到远端

推送前先确认本地 `dev` 没有落后于远端。

```powershell
git fetch origin dev
git rev-list --left-right --count origin/dev...dev
git push origin dev
```

第二条命令输出的左侧数字必须为 `0`。只要远端多出了新提交就停下汇报，绝不 force push。

### 阶段 8 清理临时产物与缓存维护

照 [发布构建与门禁手册](references/build.md) 末尾的清理清单删掉构建日志、残留 `sweep.timestamp`、`package-check-*`、过期 `runtime-*` 和临时目录，保留最新安装包（旧版可归档到 D 盘）、当前 `runtime-<短SHA>`、`windows-minimal-resources/`、`custom-runtime-cache/` 和 `target/release`，并按需对 `target/release` 执行一次 WOF 离线压缩及清理 `.cargo/registry/cache`（保留 `src/`）。如果要删 `target/debug`，先报占用空间，等用户确认再动。

## 失败处理与硬规矩

任何阶段报错都立刻停下，汇报清楚卡在哪一步和错误摘要，不写 `handoff.md`，不提交 `M2`，也不推送。已经生成的本地合并提交 `M1` 留在本地，问题修好后从失败的阶段继续。

整个过程守住四条底线。不把 `handoff.md` 里的动态状态抄进 skill 文档；不 force push，也不改写已推送历史；不跳过阶段 2 的任何一项默认门禁，尤其不要省掉保护编译缓存的 `node --test`；定制点核对一律查真实代码，不拿“文本合并没冲突”当结论。
