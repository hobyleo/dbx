# 检查与推送门禁

## 默认检查（必须全过）

```bash
pnpm install --frozen-lockfile
pnpm typecheck
node --test scripts/build-desktop-preserve.test.mjs
```

- `pnpm typecheck` 约 2 分钟；`tauri build` 的 `beforeBuildCommand` 只跑 `vite build`，不做类型检查，所以这一步不能省。
- `node --test` 约 5 秒，保护 `build-desktop-preserve.mjs` 的 mtime 保留逻辑；它失效会导致 Rust 主程序重新嵌入前端资产、白丢编译缓存。

## 跳过项（按策略）

| 项 | 状态 | 原因 |
| --- | --- | --- |
| 定制 vitest（16 spec / 410 用例） | 不跑 | 用户要求静默跳过 |
| 全量 vitest | 不跑 | 实测 2388 文件 / 34,734 用例 / 560.67s，且有 39 个环境性失败（如 `redisDeleteGroupExecution.spec.ts` 依赖外部进程），这台机器上不是绿的 |
| JDBC Gradle 测试 | 不跑 | 用户要求跳过；插件 JAR 仍会在运行时准备阶段构建 |
| cargo 定向测试 | 不跑 | 用户明确要求完全删除；冷编约 15m56s |

handoff 中记录一句"测试套件按策略跳过"，不要写成"测试通过"。

## 门禁

1. 三项检查全过。
2. 运行时准备与 `-VerifyOnly` 通过。
3. 安装包构建成功，`verify-windows-minimal.ps1` PASS。
4. `git fetch origin dev` 后 `origin/dev..dev` 为空。
5. 以上全满足才推送 M1 + M2。

任何一项失败：停下报告，不写 handoff、不提交 M2、不推送。
