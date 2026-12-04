# 发布构建与门禁手册

这份手册覆盖发布流程的阶段 2 到阶段 5 以及阶段 8，把本机路径约定、打包前门禁、运行时准备、最小包构建、解包验证和产物清理收在一条流水线里。换机器构建时，只需改下面第一节的路径表，正文里的命令全部引用变量。

## 本机默认路径

| 变量 | 本机路径（Windows） | Git Bash 路径 |
| --- | --- | --- |
| `REPO_ROOT` | `D:/code/dbx` | `/d/code/dbx` |
| `NODE_DIR` | `C:/Users/Administrator/AppData/Local/nvm/v22.23.3` | `/c/Users/Administrator/AppData/Local/nvm/v22.23.3` |
| `PNPM_DIR` | `C:/nvm4w/nodejs` | `/c/nvm4w/nodejs` |
| `JDK_HOME` | `D:/devtools/jdk-21` | `/d/devtools/jdk-21` |
| `PERL_DIR` | `D:/devtools/strawberry-perl/perl/bin` | `/d/devtools/strawberry-perl/perl/bin` |
| `GRADLE_CACHE` | `C:/Users/Administrator/.gradle` | `/c/Users/Administrator/.gradle` |
| `SEVEN_ZIP` | `C:/Program Files/7-Zip/7z.exe` | `/c/Program Files/7-Zip/7z.exe` |
| `VS_ROOT` | `C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools` | `/c/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools` |

本机有两个环境细节要先留意。默认系统 `java` 是 Java 8，调用 Gradle 和准备运行时之前必须显式把 `JAVA_HOME` 指到上面的 JDK 21；Git Bash 里的 `LIB` 环境变量有时会继承 Sybase 等其他工具的目录，编译打包前必须导入 VS 链接环境把它盖掉。

## 打包前门禁检查（阶段 2）

按耗时从短到长依次跑完下面六条命令，全部通过才能进下一阶段。

```powershell
pnpm install --frozen-lockfile
node scripts/sync-connection-types.mjs --check
pnpm exec oxfmt --check "apps/desktop/src/**/*.{ts,vue}"
pnpm lint
node --test scripts/build-desktop-preserve.test.mjs
$env:NODE_OPTIONS = '--max-old-space-size=12288'
pnpm typecheck
```

每条检查卡住的问题和大致耗时如下。

| 检查 | 实测耗时 | 拦住的问题 |
| --- | --- | --- |
| `sync-connection-types --check` | 即时 | 生成物 `database-drivers.manifest.json`、`databaseTypes.ts`、`connectionProfiles.ts` 与描述文件漂移 |
| `oxfmt --check` | 约 9 到 14 秒（4285 文件） | 格式漂移，避免下次合并上游把冲突面放大 |
| `pnpm lint` | 不到 1 秒 | 展开为 `oxlint --vue-plugin apps/desktop/src --max-warnings=61`，当前基线已有 60 个警告，余量只剩 1 |
| `node --test` | 约 5 秒 | `build-desktop-preserve.mjs` 保留 mtime 失效，导致 Rust 重嵌前端、白丢编译缓存 |
| `pnpm typecheck` | 约 2 分钟 | 前端类型错误，`tauri build` 默认只跑 `vite build` 不做类型检查 |

踩过两个小坑顺手记一下。`.gitattributes` 必须保留 `crates/dbx-core/assets/database-drivers.manifest.json text eol=lf`，否则在 Windows CRLF 工作区下 `sync-connection-types --check` 会永久误报过期；`pnpm lint` 如果变红，先看是不是本次改动新添了警告，不要调大 `--max-warnings` 绕过去。

按既定发版策略，这一阶段跳过四类重型套件，分别是定制前端 Vitest、全量 Vitest（本机 2388 个文件跑将近十分钟，且有 39 个环境相关失败）、JDBC Gradle 测试（运行时准备阶段仍会编译插件 JAR）以及 Cargo 定向测试（冷编约 16 分钟）。写 `handoff.md` 时照实记作“测试套件按策略跳过”，不要写成测试全过。

## 准备运行时与精简配置（阶段 3）

在 PowerShell 里先把本机变量设好，再跑完整运行时准备、校验和精简配置生成。

```powershell
$JdkHome = 'D:/devtools/jdk-21'
$PerlDir = 'D:/devtools/strawberry-perl/perl/bin'
$ShortSha = git rev-parse --short HEAD
$RuntimeDir = "./target/custom-runtime/runtime-$ShortSha"

$env:JAVA_HOME = $JdkHome
./scripts/prepare-windows-runtime.ps1 -JdkHome $JdkHome -OutputDirectory $RuntimeDir
./scripts/prepare-windows-runtime.ps1 -VerifyOnly -OutputDirectory $RuntimeDir
./scripts/build-windows-minimal.ps1 -RuntimeDirectory $RuntimeDir -PerlDirectory $PerlDir
```

注意三件事。`prepare-windows-runtime.ps1` 拒绝写入已存在的目录，输入过期就换新目录；第三条命令不带 `-Build`，它只生成 `target/custom-runtime/windows-minimal/tauri-minimal.conf.json` 和 `windows-minimal-resources/`；下载缓存留在 `target/custom-runtime-cache/`，平时别删。完成后核对一下 `$RuntimeDir/runtime-manifest.json` 里的 `jdbcPluginVersion` 和 `sourceCommit`。

如果是只出包路线，而且对应当前 `HEAD` 的 `runtime-<短SHA>` 已经存在、里面的 `sourceCommit` 也和 `HEAD` 一致，直接补跑一次 `-VerifyOnly` 通过就能复用，不必重新准备。

## 导出 VS 环境并构建安装包（阶段 4）

先在 PowerShell 里导出一次干净的 VS x64 链接环境到 `target/custom-runtime/vs-env.sh`，这里必须把路径里的双反斜杠归成单反斜杠，否则进 Git Bash 会坏掉。

```powershell
$VsRoot = 'C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools'
& "$VsRoot/Common7/Tools/Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
$norm = { param($v) [regex]::Replace($v, '\\{2,}', '\') }
@(
  "export LIB='$(& $norm $env:LIB)'"
  "export INCLUDE='$(& $norm $env:INCLUDE)'"
  "export VCINSTALLDIR='$(& $norm $env:VCINSTALLDIR)'"
  "export VSCMD_ARG_TGT_ARCH='$($env:VSCMD_ARG_TGT_ARCH)'"
) | Out-File -FilePath target/custom-runtime/vs-env.sh -Encoding ascii
```

再切到 Git Bash 执行 Tauri 打包，超时按 60 分钟（`3600000` 毫秒）申请，避免 PowerShell 工具 10 分钟硬超时把冷编译中途掐断。

```bash
REPO_ROOT="/d/code/dbx"
NODE_DIR="/c/Users/Administrator/AppData/Local/nvm/v22.23.3"
PNPM_DIR="/c/nvm4w/nodejs"
PERL_DIR="/d/devtools/strawberry-perl/perl/bin"

cd "$REPO_ROOT"
source target/custom-runtime/vs-env.sh
export PATH="$NODE_DIR:$PNPM_DIR:$PERL_DIR:$PATH"
export NODE_OPTIONS=--max-old-space-size=12288
export VCINSTALLDIR='C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\'
export VSCMD_ARG_TGT_ARCH=x64
pnpm exec tauri build --bundles nsis --config target/custom-runtime/windows-minimal/tauri-minimal.conf.json
```

缓存复用看两条底线。第一，构建前确认 `target/release` 还在，不要顺手 `cargo clean`；第二，`VCINSTALLDIR` 和 `VSCMD_ARG_TGT_ARCH` 必须与已有 release 指纹一致，且 `LIB`/`INCLUDE` 指向 VS 与 Windows SDK，不然要么把 `openssl-sys` 拖进重编，要么链接时报错找不到 `kernel32.lib`。正常命中缓存时，日志里不应该出现 `Compiling openssl-sys`，只会重编第一方 crate。万一构建中断，直接用同一条命令重跑即可，Cargo 会接着用中间产物。

## 解包验证（阶段 5）

回到 PowerShell，把 `<版本>` 和 `<时间戳>` 换成实际值运行校验脚本，输出目录必须尚不存在。

```powershell
./scripts/verify-windows-minimal.ps1 `
  -InstallerPath ./target/release/bundle/nsis/DBX_<版本>_x64-setup.exe `
  -OutputDirectory ./target/custom-runtime/package-check-<时间戳>
```

脚本会用 7-Zip 解开安装包并执行内置检查，依次验证干净部署、Maven 路径可迁移、重复初始化幂等、损坏驱动恢复、包内不含 `java.exe` 与离线 WebView2，以及主动破坏载荷后程序能拒绝启动。全部 PASS 后，记录输出目录里的 `verification.json` 和安装包大小、SHA-256，供阶段 6 写进 `handoff.md`。

## 产物清理清单（阶段 8）

发布推送完成后清掉临时垃圾，保住下一次复用的缓存。

- **删除**，构建日志、`target/custom-runtime/package-check-*`、过期的 `runtime-*`、临时配置目录和一次性辅助脚本。
- **保留**，新打出的 `DBX_<版本>_x64-setup.exe`、当前 `runtime-<短SHA>`、`target/custom-runtime/windows-minimal-resources/`、`target/custom-runtime-cache/`、`target/release` 以及 `target/frontend-build`。
- **先问再删**，`target/debug` 占用较大，汇报体积并等用户确认后再决定删不删。
