# 检查与推送门禁

## 默认检查（必须全过）

按成本从低到高排列，便宜的先跑：

```bash
pnpm install --frozen-lockfile
node scripts/sync-connection-types.mjs --check
pnpm exec oxfmt --check "apps/desktop/src/**/*.{ts,vue}"
pnpm lint
node --test scripts/build-desktop-preserve.test.mjs
pnpm typecheck
```

| 检查 | 实测成本 | 挡住什么 |
| --- | --- | --- |
| `sync-connection-types --check` | 即时 | 生成物 `database-drivers.manifest.json`、`databaseTypes.ts`、`connectionProfiles.ts` 与 `plugins/connection-types`、`plugins/dialects` 漂移 |
| `oxfmt --check` | 4282 文件 / 14.1s | 格式漂移；不约束会在下次上游合并时放大冲突面 |
| `pnpm lint` | 4282 文件 / 0.5s | lint 错误；展开为 `oxlint --vue-plugin apps/desktop/src --max-warnings=61` |
| `node --test` | 约 5s | `build-desktop-preserve.mjs` 的 mtime 保留逻辑失效，导致 Rust 主程序重嵌前端资产、白丢编译缓存 |
| `pnpm typecheck` | 约 2 分钟 | 类型错误；`tauri build` 的 `beforeBuildCommand` 只跑 `vite build`，不做类型检查 |

注意：

- `sync-connection-types --check` 用字符串全等比较源码与生成物。`.gitattributes` 必须保留 `crates/dbx-core/assets/database-drivers.manifest.json text eol=lf`；缺少时 Windows 的 CRLF 工作区会永久误报 out of date，与代码是否真的过期无关。
- `pnpm lint` 的警告阈值 61 来自上游；2026-12-01 实测 60，余量只剩 1。变红时先判断是不是本次改动新增的警告，不要靠调阈值绕过。

## 跳过项（按策略）

| 项 | 状态 | 原因 |
| --- | --- | --- |
| 定制 vitest（16 spec / 410 用例） | 不跑 | 用户要求静默跳过 |
| 全量 vitest | 不跑 | 实测 2388 文件 / 34,734 用例 / 560.67s，且有 39 个环境性失败（如 `redisDeleteGroupExecution.spec.ts` 依赖外部进程），这台机器上不是绿的 |
| JDBC Gradle 测试 | 不跑 | 用户要求跳过；插件 JAR 仍会在运行时准备阶段构建 |
| cargo 定向测试 | 不跑 | 用户明确要求完全删除；冷编约 15m56s |

handoff 中记录一句"测试套件按策略跳过"，不要写成"测试通过"。

## 门禁

1. 默认检查全部通过。
2. 运行时准备与 `-VerifyOnly` 通过。
3. 安装包构建成功，`verify-windows-minimal.ps1` PASS。
4. `git fetch origin dev` 后 `origin/dev..dev` 为空。
5. 以上全满足才推送 M1 + M2。

任何一项失败：停下报告，不写 handoff、不提交 M2、不推送。
