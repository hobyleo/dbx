# Windows 定制运行时与精简安装包说明

定制版打包分成两个阶段，先把所有可再分发依赖准备并校验成一份完整的运行时输入，再从中筛出最小必要资源打进 Windows x64 安装包。两件事各管各的，准备阶段不会编译桌面程序，也不会往本机装任何东西。日常发版的完整操作顺序和本机路径约定见 [发布构建与门禁手册](../skills/dbx-release/references/build.md)。

## 为什么做精简安装包

精简版安装包只内置定制 JDBC 插件、jTDS 1.3.1 驱动和对应的开源许可，不打包 Java 运行时，也不打包离线 WebView2 安装器，安装包体积在默认 LTO 下约 46 MB（本地发布流通过 `CARGO_PROFILE_RELEASE_LTO=off` 关闭 Fat LTO 加速构建时约 52~60 MB）。相对地，如果目标机器既没有兼容的 Java 21 也没有 WebView2，首次使用时仍需要联网下载缺失的运行时。

应用启动建立插件会话前，桌面端会把安装目录旁边的 `custom-jdbc/jdbc-offline.zip` 导入到当前驱动目录，并用 `custom-jdbc/runtime.json` 核对 SHA-256。已有文件校验一致就不重复覆盖，缺失或损坏会自动恢复；jTDS 的 Maven 清单会在导入时改写成目标机本地路径，打包产物里不带开发机路径、已保存连接或凭据。

首次使用 JDBC 时，若本地托管运行时不存在，应用先尝试复用兼容的系统 Java，用户显式配过系统或自定义 Java 也会照用，都没有时再下载托管 Java 21。Sybase 连接把准备 Java 的步骤放在前端连接超时计时之前，下载中途取消连接就不会在下载完后再连上去。

## 第一阶段 准备完整运行时输入

这一步由 [prepare-windows-runtime.ps1](../scripts/prepare-windows-runtime.ps1) 完成，需要本机提供符合 [windows-runtime.lock.json](../scripts/windows-runtime.lock.json) 要求的 Windows x64 Eclipse Temurin JDK 21，可以通过 `-JdkHome` 传入，也可以直接读 `JAVA_HOME`。

```powershell
.\scripts\prepare-windows-runtime.ps1 -JdkHome 'C:\tools\temurin-21'
.\scripts\prepare-windows-runtime.ps1 -VerifyOnly
```

如果只构建精简安装包（不打包离线 JRE），可以加 `-SkipJre` 跳过 `jlink` 生成 `jre/` 目录与 `Temurin-NOTICE`，本地探针改为直接用锁定的 JDK 21 执行，清单里的 `jreIncluded` 会记录为 `false`，其余校验保持不变。

首次运行需要联网拉取 Gradle 依赖和锁文件里登记的组件，下载缓存留在 `target/custom-runtime-cache/`，下次复用。所有下载件都必须匹配锁文件里的 SHA-256，脚本不会全局安装 Java，也不会改写注册表。

默认输出在 `target/custom-runtime/windows-x64/`，里面包含这些文件。

- `jdbc-plugin.zip` 与 `jdbc/`，从当前代码重新编译出的定制 JDBC 插件，版本号与 `plugins/jdbc/manifest.json` 和锁文件保持一致，清单里同时记录源码哈希以区分定制构建。
- `drivers/jtds-1.3.1.jar`，与开发验证一致的 jTDS 驱动。
- `jre/`，用 `jlink` 生成的独立 Java 运行时，保留全部模块，含 cp936 字符集、TLS、命名和动态 JDBC 加载能力。
- `webview2/`，微软 x64 Evergreen 离线安装器，校验固定 SHA-256 与微软 Authenticode 签名，准备阶段不会执行它。
- `notices/`，jTDS 源码包、LGPL 许可与 Temurin 声明，Java 模块许可留在 `jre/legal`。
- `runtime-lock.json` 与 `runtime-manifest.json`，前者备份本次使用的锁文件，后者记录全部文件大小与哈希、源码提交、JDBC 源码哈希以及本地探针结果。

准备脚本结尾会直接调用刚生成的 `jre/` 跑一次本地探针，检查 Java 版本、中文 cp936 往返编码、jTDS URL 解析以及定制分页方法是否存在，整个过程不连数据库。`-VerifyOnly` 会重新核对全部文件哈希、是否混入多余文件、锁文件是否变化以及当前 JDBC 源码哈希。

脚本绝不覆盖已有输出目录。只要改了 JDBC 源码、锁文件，或者上次准备中途失败没有生成完整清单，都要换一个全新的 `-OutputDirectory`。

```powershell
.\scripts\prepare-windows-runtime.ps1 -JdkHome $env:JAVA_HOME -OutputDirectory .\target\custom-runtime\candidate-2
.\scripts\prepare-windows-runtime.ps1 -VerifyOnly -OutputDirectory .\target\custom-runtime\candidate-2
```

微软 Evergreen 离线安装器的下载地址内容偶尔会更新。只要下载字节和锁文件对不上，脚本就会直接报错停下，确认新文件签名和校验和无误后再改锁文件，手头验过的缓存文件尽量留着。

## 第二阶段 生成精简包与缓存复用

拿到通过 `-VerifyOnly` 的完整运行时输入后，用 [build-windows-minimal.ps1](../scripts/build-windows-minimal.ps1) 生成精简配置和资源；加上 `-Build` 会直接调用 Tauri 打出 NSIS 安装包，输出在 `target/release/bundle/nsis/`。

```powershell
.\scripts\build-windows-minimal.ps1 -Build
```

如果 Perl 不在 `PATH` 里，通过 `-PerlDirectory` 指定。在自动化或受超时限制的环境下，一般只用它生成配置和资源，再单独调用 `tauri build`，具体命令和环境陷阱看 [发布构建与门禁手册](../skills/dbx-release/references/build.md)。

生成的配置放在 `target/custom-runtime/windows-minimal/`，关闭了上游更新签名产物，WebView2 走在线引导，只打入 `custom-jdbc/jdbc-offline.zip` 和 `custom-jdbc/runtime.json`。这个脚本可以重复跑在已有输出目录上，为了尽量保住 Cargo 编译缓存，做了三处处理。

- 资源始终写入固定路径 `target/custom-runtime/windows-minimal-resources/`，ZIP 条目顺序和时间戳确定化，内容没变就不重写磁盘文件。也因为共用这份目录，不要在同一个代码目录里并发打两个包。
- 精简配置里的前端构建改为跑 [build-desktop-preserve.mjs](../scripts/build-desktop-preserve.mjs)，Vite 每次都把最新前端编进临时目录，再同步到 `dist/`，内容一致的文件保留原时间戳，变化文件替换，过期文件删除，这样既不会夹带旧前端，也不会无故让 Rust 重嵌资源。常规 `pnpm build` 行为不变。
- 带 `-Build` 时自动初始化统一的 Visual Studio x64 环境，防止普通终端和开发者终端混用导致 `openssl-sys` 缓存失效。想排查 Cargo 为什么判定某个 crate 为 `Dirty`，加 `-Verbose` 运行即可。

## 打包后验证

打包出的 `dbx.exe` 内置了无界面自检参数 `--verify-bundled-jdbc`，运行时只操作临时驱动目录，不碰用户数据，也不连数据库，依次检查初次导入、路径可迁移、重复启动幂等以及损坏驱动自动恢复。

```powershell
$check = Start-Process -FilePath .\dbx.exe -ArgumentList '--verify-bundled-jdbc', 'C:\temp\jdbc-check.json' -WindowStyle Hidden -Wait -PassThru
Get-Content C:\temp\jdbc-check.json
```

验证 NSIS 安装包本身时，用 [verify-windows-minimal.ps1](../scripts/verify-windows-minimal.ps1) 配合 7-Zip 解开安装包直接测里面的 `dbx.exe`，不会污染当前系统。把下面示例里的 `<版本>` 换成实际生成的版本号。

```powershell
.\scripts\verify-windows-minimal.ps1 -InstallerPath .\target\release\bundle\nsis\DBX_<版本>_x64-setup.exe
```

脚本除了跑通 `--verify-bundled-jdbc`，还会确认安装包里没有混进 `java.exe` 和离线 WebView2，并故意破坏解压副本里的 `jdbc-offline.zip`，验证程序能拒绝损坏载荷。这项检查证明的是打包资源和引导逻辑可靠，不能替代在干净 Windows 虚拟机里跑完整安装界面和覆盖升级。
