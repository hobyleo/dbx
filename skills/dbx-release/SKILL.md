---
name: dbx-release
description: 同步上游 main 到 dev 并保留定制，完成本地门禁检查（生成物、格式、lint、缓存回归、类型）后构建、验证 Windows 最小安装包，最后更新 handoff.md 并推送。用于"同步上游/合并 main/打最小包/出安装包"等发布任务。
allowed-tools: Read, Write, Edit, Bash, PowerShell, Grep, Glob
---

# DBX 发布流程

本 skill 只写顺序、门禁和踩坑；当前版本号、提交与验证结论以 `handoff.md` 为准，不要复制到这里。

## 入口判断

- **完整发布**（默认）：用户要求同步上游 / 合并 main / 发布新版本 → 从阶段 0 开始。
- **只出包**：用户只要求重新打安装包 → 仍执行阶段 0 预检与阶段 2 检查，跳过阶段 1，从阶段 3 开始；工作区必须干净。

## 阶段 0：预检

1. `git branch --show-current` 必须是 `dev`；不是则停下确认。
2. `git status --porcelain` 必须为空。有改动时停下，让用户先提交或暂存；不要替用户提交。
3. 读 `handoff.md`，确认当前版本、插件版本、上次发布的提交与已知边界。

## 阶段 1：合并上游

按 [references/merge.md](references/merge.md) 执行，产出合并提交 M1（尚未推送）。要点：

- 合并前先 `git update-index --refresh`；只有 stat 标记的文件用 `git checkout --` 清除，不覆盖真实改动。
- `git fetch origin main` 后快进本地 `main`，再 `git merge --no-ff --no-commit origin/main`。
- 合并后把 JDBC 插件版本同步到 `scripts/windows-runtime.lock.json` 与 `docs/windows-custom-runtime.md`。
- 按清单核对定制点（Sybase、更新保护、树缓存、界面精简），然后提交 M1。
- 此时**不推送**，也不更新 handoff。

## 阶段 2：检查

按 [references/test-gates.md](references/test-gates.md) 执行，必须全部通过。按成本从低到高排列，先跑便宜的：

```bash
pnpm install --frozen-lockfile
node scripts/sync-connection-types.mjs --check
pnpm exec oxfmt --check "apps/desktop/src/**/*.{ts,vue}"
pnpm lint
node --test scripts/build-desktop-preserve.test.mjs
pnpm typecheck
```

`sync-connection-types` 即时、`lint` 不到 1 秒、`node --test` 约 5 秒、`oxfmt` 约 14 秒，`typecheck` 约 2 分钟。不跑 vitest、JDBC Gradle 测试与 cargo 测试。不要用全量套件作为门禁——这台机器上它有 39 个环境性失败。

## 阶段 3：准备运行时

按 [references/build.md](references/build.md) 执行：

```powershell
./scripts/prepare-windows-runtime.ps1 -JdkHome <JDK21> -OutputDirectory ./target/custom-runtime/runtime-<M1短SHA>
./scripts/prepare-windows-runtime.ps1 -VerifyOnly -OutputDirectory ./target/custom-runtime/runtime-<M1短SHA>
./scripts/build-windows-minimal.ps1 -RuntimeDirectory ./target/custom-runtime/runtime-<M1短SHA> -PerlDirectory <Perl>
```

第三条命令**不要带 `-Build`**，只生成配置与资源。输出目录必须不存在；已存在说明输入过期，换新目录。

只出包入口的复用规则：若 `runtime-<HEAD短SHA>` 已存在且 `runtime-manifest.json` 的 `sourceCommit` 等于 `HEAD`，跑一次 `-VerifyOnly` 后直接复用；否则新建。

## 阶段 4：构建

在 bash 中执行，超时设 3600000：

```bash
source target/custom-runtime/vs-env.sh
export PATH="<Node>:/c/nvm4w/nodejs:<Perl>:$PATH"
export NODE_OPTIONS=--max-old-space-size=12288
export VCINSTALLDIR='C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\'
export VSCMD_ARG_TGT_ARCH=x64
pnpm exec tauri build --bundles nsis --config target/custom-runtime/windows-minimal/tauri-minimal.conf.json
```

- 不要用 PowerShell 的 `-Build` 分支：PowerShell 工具超时硬顶 10 分钟，冷编译必被杀。
- 不要用 Monitor；中断就用同一条命令重跑，cargo 会复用中间产物。
- 保持 `VCINSTALLDIR` / `VSCMD_ARG_TGT_ARCH` 与已有 release 指纹一致，并提供 VS 的 `LIB`/`INCLUDE`；否则要么重编 openssl-sys，要么链接报缺 `kernel32.lib`。

## 阶段 5：验证

```powershell
./scripts/verify-windows-minimal.ps1 -InstallerPath ./target/release/bundle/nsis/DBX_<版本>_x64-setup.exe -OutputDirectory ./target/custom-runtime/package-check-<时间戳>
```

必须 PASS；记录安装包大小与 SHA-256。输出目录必须不存在。

## 阶段 6：文档提交

更新 `handoff.md`：当前提交 M1、上游基线、版本与插件版本、安装包路径/大小/SHA-256、验证结论、"测试套件按策略跳过"、运行时 `sourceCommit`。提交 M2：

```bash
git add handoff.md
git commit -m "docs: 记录 main 合并与 <版本> 最小包验证"
```

## 阶段 7：推送

```bash
git fetch origin dev
git rev-list --left-right --count origin/dev...dev   # 左侧必须为 0
git push origin dev
```

远端有新提交时停下报告，不要 force push。

## 阶段 8：清理

按 [references/build.md](references/build.md) 的保留清单执行：

- 删除：构建日志、`package-check-*`、旧 `runtime-*`、临时配置目录。
- 保留：安装包、当前 `runtime-<M1短SHA>`、`windows-minimal-resources/`、`custom-runtime-cache/`、`target/release`。
- `target/debug` 先报占用，用户确认后才删。

## 失败处理

任何阶段失败：停下，输出错误摘要；不写 handoff、不提交 M2、不推送。M1 留在本地，修复后从失败阶段继续。

## 原则

- 不复制 handoff 的状态；skill 只维护流程与门禁。
- 不 force push，不改写已推送的历史。
- 不跳过阶段 2 的两项检查；`node --test` 保护的是编译缓存复用。
- 定制点核对以实际代码为准，不信任"文本合并无冲突"。
