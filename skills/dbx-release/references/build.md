# 运行时准备与最小包构建

## 1. 准备运行时

```powershell
$env:JAVA_HOME = 'D:/devtools/jdk-21'
./scripts/prepare-windows-runtime.ps1 -JdkHome 'D:/devtools/jdk-21' -OutputDirectory ./target/custom-runtime/runtime-<短SHA>
./scripts/prepare-windows-runtime.ps1 -VerifyOnly -OutputDirectory ./target/custom-runtime/runtime-<短SHA>
```

- 输出目录必须不存在；脚本拒绝写入已存在目录，输入过期就换新目录。
- 复用缓存：`target/custom-runtime-cache/` 保存已下载的 Temurin、WebView2、jTDS；不要清空。
- JDBC 插件由 wrapper 指定的 Gradle 构建；首次会下载对应发行包，之后命中 `~/.gradle`。
- 完成后核对 `runtime-manifest.json` 的 `jdbcPluginVersion` 与 `sourceCommit`。

## 2. 生成配置与资源

```powershell
./scripts/build-windows-minimal.ps1 -RuntimeDirectory ./target/custom-runtime/runtime-<短SHA> -PerlDirectory 'D:/devtools/strawberry-perl/perl/bin'
```

不要带 `-Build`。它只生成 `target/custom-runtime/windows-minimal/tauri-minimal.conf.json` 与 `windows-minimal-resources/`。

## 3. 导出 VS 链接环境

PowerShell 中执行：

```powershell
& 'C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/Common7/Tools/Launch-VsDevShell.ps1' -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
$norm = { param($v) [regex]::Replace($v, '\\{2,}', '\') }
$lines = @(
  "export LIB='$(& $norm $env:LIB)'",
  "export INCLUDE='$(& $norm $env:INCLUDE)'",
  "export VCINSTALLDIR='$(& $norm $env:VCINSTALLDIR)'",
  "export VSCMD_ARG_TGT_ARCH='$($env:VSCMD_ARG_TGT_ARCH)'"
)
$lines | Out-File -FilePath target/custom-runtime/vs-env.sh -Encoding ascii
```

必须做双反斜杠归一化，否则 bash 里路径会坏。

## 4. 构建（bash）

```bash
cd /d/code/dbx
source target/custom-runtime/vs-env.sh
export PATH="/c/Users/Administrator/AppData/Local/nvm/v22.23.3:/c/nvm4w/nodejs:/d/devtools/strawberry-perl/perl/bin:$PATH"
export NODE_OPTIONS=--max-old-space-size=12288
export VCINSTALLDIR='C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\'
export VSCMD_ARG_TGT_ARCH=x64
pnpm exec tauri build --bundles nsis --config target/custom-runtime/windows-minimal/tauri-minimal.conf.json
```

- 超时申请 3600000（`BASH_MAX_TIMEOUT_MS` 已调到 60 分钟）。
- 不要用 PowerShell `-Build`：PowerShell 工具 schema 硬顶 600000，冷编译必被杀。
- 不要用 Monitor；中断后用同一条命令重跑，cargo 复用中间产物。
- 期望看到第三方依赖命中缓存、没有 `Compiling openssl-sys`；只有第一方 crate 重编。

## 5. 缓存指纹

- `VCINSTALLDIR`、`VSCMD_ARG_TGT_ARCH` 必须与已有 release 指纹一致；不一致会让 `openssl-sys` 重编。
- 缺少 `LIB`/`INCLUDE` 时，编译能过但链接报 `could not open 'kernel32.lib'`。
- 构建前确认 `target/release` 存在；不要 `cargo clean`。

## 6. 验证

```powershell
./scripts/verify-windows-minimal.ps1 -InstallerPath ./target/release/bundle/nsis/DBX_<版本>_x64-setup.exe -OutputDirectory ./target/custom-runtime/package-check-<时间戳>
```

`-OutputDirectory` 必须不存在。检查项：干净安装、Maven 路径可迁移、重复初始化、损坏驱动修复、无 `java.exe` 与离线 WebView2、损坏 payload 拒绝。记录 `verification.json` 与安装包 SHA-256。

## 7. 清理保留清单

删除：构建日志、`package-check-*`、旧 `runtime-*`、临时配置目录、辅助脚本。
保留：`DBX_<版本>_x64-setup.exe`、当前 `runtime-<短SHA>`、`windows-minimal-resources/`、`custom-runtime-cache/`、`target/release`、`target/frontend-build`。
`target/debug` 先报占用，用户确认后再删。