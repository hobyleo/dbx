# Sybase ASE 12 定制说明

这份文档讲清楚 DBX 定制版里和 Sybase ASE 12 相关的两部分内容，一个是数据库连接与查询适配，另一个是 Windows 桌面端附带的本机 `dsedit` 工具。如果需要打包或准备 Windows 定制运行时，看 [Windows 定制运行时与精简安装包说明](windows-custom-runtime.md)。

## 驱动与运行前提

定制版在 SQL 分类下注册了 `Sybase ASE (jTDS)`，使用通用 JDBC 连接和托管驱动 `net.sourceforge.jtds:jtds:1.3.1`，驱动类为 `net.sourceforge.jtds.jdbc.Driver`。jTDS 是纯 Java 网络驱动，连 32 位 ASE 12 服务器不需要配 32 位 DBX 或 32 位 JVM，只要给 JDBC 插件准备好 Java 21 即可。

在 Windows 精简安装包里，定制 JDBC 插件和 `jtds-1.3.1.jar` 已经随包内置，启动应用时会自动导入驱动目录并把本地清单路径改写成目标机器路径，不需要像早期开发阶段那样手动从 `.dbx-dev` 导入压缩包。在源码开发环境下，如果驱动目录里还没有定制插件，运行 `plugins/jdbc/gradlew.bat -p plugins/jdbc shadowJar` 或直接执行 `scripts/prepare-windows-runtime.ps1` 就能编出最新插件。如果目标机已经有现成验证过的 `jtds-*.jar`，在驱动路径里显式指定本地 JAR 时，本地文件优先于托管驱动。

连库之前的就绪检查只读取本地插件清单，不等待外部版本服务器。如果本机还没有托管 Java 21，桌面端会先复用兼容的系统 Java，或者尊重用户手动指定的 Java 路径；都没有时才自动联网下载，下载完成前不开始计算前端连接超时，中途取消也不会在下载完后继续连。

## 连接表单与参数规则

新建 `Sybase ASE (jTDS)` 连接时，界面提供类似 MySQL 的结构化表单，默认主机 `127.0.0.1`、端口 `5000`、数据库留空，默认连接参数为 `TDS=5.0;charset=cp936`。实际字符集按目标 ASE 服务器配置在参数里调整即可，驱动类、JAR 和 classpath 控件在 Sybase 表单中默认隐藏，以免误改。

表单同时保留了可选的完整 JDBC URL 输入框，方便迁移 DataGrip 等工具里现成的连接串。

```text
jdbc:jtds:sybase://localhost:5000/master;TDS=5.0;charset=cp936
```

只要填了完整 URL，结构化主机、端口、数据库和对应参数就会禁用，以手填 URL 为准，账号和密码仍填在独立输入框里。清空 URL 就会切回结构化模式，不会改动已保存的凭据。表单模式和结构化参数保存在 `external_config.sybase_form`，旧版纯 URL 配置重新打开时继续按 URL 模式处理，不会被默认值覆盖。

## ASE 12 兼容性处理与边界

jTDS 同时用于 SQL Server 和 Sybase，定制插件按连接 URL 区分两者，不让 Sybase 走 SQL Server 专属元数据查询。对象浏览沿用通用 JDBC 方言，读取 schema 前会先切换 JDBC catalog，确保旧版 jTDS 的 `getSchemas()` 从当前数据库读出 `dbo` 及其他所有者。

ASE 12 不支持 `LIMIT`、`OFFSET` 或 `ROW_NUMBER` 分页，表数据浏览靠结果集跳行实现。大表翻第一页后如果直接关闭结果集，驱动可能还在后台继续把后面的数据全读完。为了挡住这种浪费，插件只给匹配的 `SELECT` 加上“偏移量加页大小加 1”的行数上限，多取一行专门判断有没有下一页。jTDS 的 `ROWCOUNT` 会影响写语句，这个限制不能放开到非查询语句上。

这套适配目前解决的是基础连接、对象浏览和常规查询。深分页在大表上仍然偏慢，翻页前尽量加筛选条件和稳定排序；高级 DDL 编辑、存储过程脚本和复杂事务还没有做完备的实库验收，业务依赖这些能力时要单独测试。

## 本机 `dsedit` 工具

除了在 DBX 里直连数据库，Windows 桌面版还在顶部工具栏的“更多工具”菜单里加了一个 `dsedit` 工具，用来同步修改本机 Sybase Open Client 的 `C:\sybase\ini\sql.ini` 与 `C:\sybase\client\ini\sql.ini`。它和 DBX 自身保存的连接完全解耦。

读写只认 `[pos_server]` 节和 `TCP` 协议，严格区分大小写，也不忽略前后空格。读取时优先读 `C:\sybase\ini\sql.ini`，未解析到有效主机时再回退读 `C:\sybase\client\ini\sql.ini`；节内优先解析 `master=TCP,<ip>,<port>`，找不到 `master=` 才回退看 `query=`；文件、节或有效条目缺失时，界面默认显示空 IP 和端口 `5000`。保存时会同时更新两个 `sql.ini` 文件，写入 `master=TCP,<ip>,<port>` 和 `query=TCP,<ip>,<port>`，目录、文件或节不存在就直接创建；对已有文件按原始字节保留无关节、其他键、GBK/ANSI 注释和原换行符，只替换并去重当前节里的 `master=` 和 `query=`，并规范化各节首尾及文件末尾恰好保留一行空白行。

IP 必填，不能含逗号或空白。端口必须是 `1` 到 `65535` 的整数，清空端口会直接报错，不会暗自回退成 `5000`。目录没有写权限时，工具不做 UAC 提权，而是把错误提示直接显示在弹窗里。该入口只在 Windows 桌面端出现，Web 端和非 Windows 系统隐藏。

## 真实数据库验收参考

自动化测试只覆盖了默认参数、驱动路由、方言判断、本地 JAR 优先级和 `dsedit` 文件解析，没有连真实的 ASE 服务器。交付前拿目标环境跑一遍基础只读检查，确认版本、当前库、中文字符集和字节长度都对得上，再测对象树切库、带排序的连续分页以及查询取消。

```sql
select @@version as ase_version,
       db_name() as current_db,
       '中文测试' as chinese_text,
       datalength('中文测试') as text_bytes
```

jTDS 连接属性细节可参考 [jTDS 官方 FAQ](https://jtds.sourceforge.net/faq.html)。
