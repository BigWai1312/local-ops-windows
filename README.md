# Local Ops Lite · 本地运维台

Windows 10 / 11 x64 的本地服务启动台与端口监控工具。Rust + Win32 原生窗口，支持托盘常驻。无需安装 .NET、Python 或 WebView2，不启动本地 HTTP 管理服务。

**[下载安装版](https://github.com/BigWai1312/local-ops-windows/releases/latest/download/LocalOpsLite-Setup.exe)** · [下载便携版](https://github.com/BigWai1312/local-ops-windows/releases/latest/download/LocalOpsLite-portable.zip) · [所有发行文件与 SHA-256](https://github.com/BigWai1312/local-ops-windows/releases) · [使用与构建说明](rust/README.md)

![项目启动台，示例数据](rust/assets/launchpad.png)

## 选择版本

- 日常使用推荐安装版。可选登录后启动至托盘，自动检查新版，下载和安装都需要确认。
- 便携版完整解压即可运行。不会自动检查更新，也不会注册登录自启。可在设置中手动检查。
- 两版只允许运行一个实例。单击、双击托盘图标或重新启动程序即可恢复主窗口。右键可打开主窗口、检查更新或退出。
- 从早期 C# 版迁移时，在新目录安装，通过设置手动导入旧版的 `data/config.json`。原有运行身份和日志不会自动迁移。只导入和执行自己信任的命令。

## 功能与边界

- 管理服务和任务，查看日志、退出结果和端口冲突。支持 IPv4 与 IPv6，显示监听地址、进程 CPU 和工作集。
- 通过 Windows Job Object 管理自己启动的进程树。处理外部端口占用时，需核实目标、确认风险并重新验证进程身份。
- 关闭窗口到托盘后暂停界面轮询。**退出程序会结束 Lite 受管的进程树**。项目命令所需的解释器、容器引擎等需自行准备。
- 预览版程序没有数字签名。安装程序及便携包使用相同的主程序。请核对下载来源和摘要。
- 本地项目、命令、图标、缓存和日志不会随发行包分发。反馈问题时请先移除敏感信息。

## 源码与来源

Windows 客户端、测试和打包脚本都位于 [rust/](rust/)。使用 Windows x64 MSVC Rust 和 Windows SDK，在该目录运行 `cargo test --locked`。使用 PowerShell 7 和 Inno Setup 运行 `./package.ps1` 可以生成两种发行包。

本仓库是 [laogou717/local-ops](https://github.com/laogou717/local-ops) 的 Windows 二次开发，沿用 [MIT 许可证](LICENSE)。感谢上游 Windows 方案 [#2](https://github.com/laogou717/local-ops/pull/2)、[#3](https://github.com/laogou717/local-ops/pull/3) 和 [#4](https://github.com/laogou717/local-ops/pull/4)。详见 [NOTICE.md](NOTICE.md)。

根目录保留上游 macOS 实现及其文档，未打入 Windows 发行包。可查阅[原版使用说明](https://github.com/laogou717/local-ops/blob/0f73ceedb8eaebbb785478870258afcedfe5ebaa/README.md)。旧版 C# 发布记录保留在 Releases，Rust 版只跟随 `lite-v` 正式标签。
