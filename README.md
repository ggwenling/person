# 冥想入口

无需登录的 Windows 桌面应用，使用 Tauri 2、Rust、SQLite、React 和 Vite。每次启动先显示「今天的状态」。当天尚未完成时，点击「开启冥想」选择 5 到 10 分钟，完成并保存后从完成页进入应用。当天再次启动会显示 1 次，从启动页点击「进入应用」即可打开工作台。

## 开发与构建

在 Windows x64 上安装 Node.js 24（或 22.13 及以上的 22.x 版本）、Rust MSVC 工具链、Visual Studio C++ Build Tools 和 Microsoft Edge WebView2 Runtime。开发与打包首次下载依赖时需要网络。

```powershell
npm.cmd ci
npm.cmd run dev
npm.cmd run typecheck
npm.cmd run lint
npm.cmd test
npm.cmd run test:rust
npm.cmd run build
```

- `dev` 启动 Vite 和真实桌面窗口。只运行 `dev:web` 可启动 Vite，原生计时和窗口操作需要 Tauri。
- `build` 只构建 React 前端，产物位于 `dist/renderer/`。
- 需要 Windows 安装包时，再单独运行 `npm.cmd run dist:win`。产物为 `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/冥想入口_0.1.0_x64-setup.exe`，按当前用户安装。
- 已安装程序使用系统 WebView2，运行冥想功能无需网络、Node.js 或开发服务器。缺少 WebView2 时，安装程序会尝试联网下载运行时。

## 计时规则

- Rust 使用单调时钟累计有效时间并校验工作台进入资格。暂停、最小化、锁屏和休眠期间不累计。恢复窗口或系统后，点击「继续冥想」才能继续。普通失焦继续计时。
- 计时中重载或从渲染器崩溃中恢复会暂停并保留本次进度。已进入工作台时重载界面，仍保留该进程内的进入状态。
- 「结束冥想」先暂停，确认后清空进度并返回时长选择。「重置」会在确认后重新开始相同时长。关闭确认框则保持暂停。任意阶段都能直接关闭窗口。
- 人像和粒子纹理使用静态本地背景。开始冥想和确认结束返回时，页面以约 0.8 秒淡入淡出。呼吸环按吸气 4 秒、停留 4 秒、呼气 6 秒循环。开启系统减少动态后，页面直接切换，光环保持静止。
- 正在进行的会话保存在内存，彻底退出会丢弃未完成的进度。完成记录保存在当前 Windows 用户的 `%LOCALAPPDATA%\local.meditation.gate\meditation.sqlite3`。每天只保存一条记录，包括完成日期和 UTC 毫秒时间戳。写入失败可在当前进程内点击「重试保存」。
- 日期取自本机系统时钟，按固定东八区换日，跨日冥想归入完成日。工作台跨过午夜时可继续显示。调用受保护功能时，Rust 检查操作当天是否已有记录。调回历史上已完成的日期，会使用该日记录。

## 接入工作台功能

新增内部命令时，先校验调用窗口，再通过 `Meditation::update` 在原生状态锁内调用 `Session::require_today_completion`，传入由 Rust 取得的当前 UTC 时间。校验成功后才读取业务数据或执行写入。缺少当天记录时返回 `meditation-required`，发布锁定快照并回到「今天的状态」。后端通过 `DAILY_READY` 表示启动时读到了当天的一条完成记录，通过 `HOME` 表示已进入工作台。

## 已知限制

本轮验证目标为 Windows x64。安装包未签名，依赖系统 WebView2。Windows 锁屏、实际休眠与整机断网的验证范围见 [验证记录](docs/verification.md)。
