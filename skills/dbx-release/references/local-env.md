# 本机环境（默认值，可覆盖）

| 项 | 路径 |
| --- | --- |
| 项目根目录 | `D:/code/dbx` |
| Node 22.23.3 | `C:/Users/Administrator/AppData/Local/nvm/v22.23.3` |
| pnpm | `C:/nvm4w/nodejs` |
| JDK 21 | `D:/devtools/jdk-21` |
| Strawberry Perl | `D:/devtools/strawberry-perl/perl/bin` |
| Gradle 缓存 | `C:/Users/Administrator/.gradle` |
| 7-Zip | `C:/Program Files/7-Zip/7z.exe` |
| VS BuildTools | `C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools` |

注意：

- 默认 `java` 是 8，所有 Gradle 调用必须显式 `JAVA_HOME=D:/devtools/jdk-21`。
- bash 中 `LIB` 可能继承自其他工具（曾指向 Sybase 目录），构建前必须 source VS 环境文件覆盖。
- 换机时只改本文件；其他 skill 文件不写死路径。
