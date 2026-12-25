# Tide07

> 面向 Windows 桌面端的极简、零 UAC、绿色便携代理客户端 — **暗房瑞士编号套件 `TIDE / 07`（潮汐蓝）**。
>
> 基于 **Tauri V2 + Rust + React 19 + TypeScript + Concord Rust 代理内核 Sidecar** 构建，坚持“即开即用、功能克制、退出即干净归还系统代理”的设计原则。

## 核心特性

### 1. 暗房四频道瑞士工作台

* **四频道编号导航**：采用 `TIDE / 07` 暗房刊头与 `01 CONSOLE` / `02 PROXIES` / `03 PROFILES` / `04 LOGS` 英文编号 Tab（支持 `Ctrl+1`~`Ctrl+4` 快捷切换、`Ctrl+,` 独立设置页与 `Ctrl+K` 全局命令面板），默认紧凑横向尺寸 `960 × 640`。
* **01 控制台与实时示波**：一键启停系统代理、三段模式热切换（`RULE` / `GLOBAL` / `DIRECT`）、1Hz 上下行速率与累计流量统计，以及 36 槽轻量实时速率波形条。
* **02 代理节点网格**：左侧 `200px` 策略组列表 + 右侧可用节点双列网格，支持国家/地区快速筛选胶囊（常驻高频地区 + `MORE ▾` 展开）、关键词检索（同时匹配原始节点名）、原序/延迟升序切换、点击单节点延迟重测与 3 路微并发测速（2500ms 超时、随时可中止）；**未开启系统代理时亦可预载浏览并离线测速**。
* **03 多订阅与聚合节点池（POOL）**：支持多条 Clash YAML 订阅管理、单击卡片启停、剩余流量/到期时间可视化与 12H 后台静默刷新；默认开启**聚合模式（POOL）**，将已启用订阅节点统一规范化为 `[订阅名] XX 01` 并合成克制双策略组（`PROXY` + `AUTO`）与 5 条离线 Geo 分流规则，同时按选中节点自动热切换对应原订阅的 `dns`/`sniffer` 并安全收敛跨订阅 `hosts`。
* **04 实时运行日志**：直连 Concord 原生 `log.watch` 流式日志与宿主关键事件，支持 `ALL / INFO / WARN / ERROR` 级别过滤、关键词搜索、暂停滚动与清空。

### 2. 安全、事务化与零残留设计

* **受控 Sidecar 生命周期**：宿主预建私有 DACL Windows Named Pipe，通过 `STARTUPINFOEXW` 句柄白名单与 Job Object（`KILL_ON_JOB_CLOSE`）托管 `concord.exe`，执行 3 步 HMAC-SHA256 双向握手与 Release 态 SHA-256 完整性校验。
* **事务式订阅准入与回滚**：纯 Rust `yaml-rust2` 自动规范化冲突监听字段并强制拦截未授权扩展（`listeners`、`tunnels`、`mitm`、`mesh.tailscale` 等）；所有涉及配置重载的订阅切换、聚合更新与跨订阅切节点均经 `staging/candidate.yaml` 预校验，失败自动回滚至 `staging/active.yaml` 与旧策略组选择。
* **Windows 系统代理安全网**：启动前经 `GetExtendedTcpTable` 核验本地 Mixed Port（`7890..=7910` 自动回退）进程归属后再接管 WinINet，配合 `owner_sid + machine_id` 崩溃恢复状态机，避免误覆盖外部代理或异常退出后断网。
* **真绿色便携与低内存驻留**：全部运行数据（配置、WebView2 缓存、恢复快照、内核数据）严格收敛于同级 `data/` 目录；内置 `bin/Country.mmdb` 与 `bin/GeoSite.dat` 离线种子自动引导与零字节修复；关闭主窗口自动销毁 WebView2 并停止流量/日志流，仅保留低开销自适应系统托盘。

## 技术栈

| 层级 | 组件 / 工具 | 核心用途 |
| :--- | :--- | :--- |
| **桌面框架** | **Tauri V2** | 基于系统原生 WebView2 的轻量级桌面框架，负责前后端 IPC、无边框窗口、自适应托盘与最小权限隔离。 |
| **后端核心** | **Rust** | 承担 Sidecar 进程托管、Named Pipe 帧协议、事务配置切换、WinINet 系统代理与便携存储逻辑。 |
| | **`concord.exe` (Concord)** | `concord-net/concord` 开源 Rust 代理内核（v0.1.1+3），提供规则路由、节点切换、并发测速、流量与日志流。 |
| | **`tokio` / `tokio-util`** | 异步运行时、超时控制、流式反压信用调度与可取消任务令牌。 |
| | **`reqwest` / `yaml-rust2`** | 基于 `rustls` 的有界订阅下载（16 MiB 上限）与纯 Rust Clash YAML 解析/规范化。 |
| | **`windows-sys`** | 原生调用 Named Pipe DACL、Job Object、`MoveFileExW`、`GetExtendedTcpTable` 与 WinINet 注册表通知。 |
| **前端界面** | **React 19** | 暗房四频道组件化界面与无底栏全画布舞台。 |
| | **TypeScript 5.7** | 前后端共享数据结构与强类型 Tauri IPC 契约校验。 |
| | **Tailwind CSS v4** | 统一瑞士暗房设计 Token、精密微圆角（`3px`/`4px`/`6px`）与 `1px hairline` 结构线。 |
| | **Zustand 5** | 集中管理频道导航历史、控制器快照、实时流量、测速结果与日志环形缓冲。 |
| | **Lucide Icons / Fontsource** | 线性矢量图标与离线内置 `Inter Variable` + `JetBrains Mono Variable` 字体栈。 |
| **构建与测试** | **Vite 6 / pnpm** | 毫秒级 HMR 前端开发服务器、生产构建与包管理。 |
| | **Vitest / `cargo test` / `clippy`** | 前端单元测试（24 项）与 Rust 单元/集成测试（60 项）及零警告静态检查。 |

## 目录结构

```text
Tide07/
├── index.html
├── package.json
├── vite.config.ts
├── tsconfig.json
├── LICENSE                               # GNU GPL-3.0-or-later
├── src/                                  # 前端源码目录
│   ├── app.meta.ts                       # 产品身份卡（TIDE / 07 · Darkroom）
│   ├── App.tsx                           # 主框架、全局快捷键与四频道舞台
│   ├── index.css                         # 样式入口
│   ├── shell/                            # 固定桌面壳层（tokens / ChannelMasthead / ColophonPage 等）
│   ├── api/                              # 强类型 Tauri IPC 通信封装
│   ├── store/                            # Zustand 全局状态与事件流桥接
│   ├── types/                            # 前后端共享类型定义
│   └── features/tide/                    # 业务视图（TideMasthead / Console / Proxies / Profiles / Logs / Settings）
└── src-tauri/                            # Rust 原生后端目录
    ├── Cargo.toml
    ├── tauri.conf.json                   # 应用元数据、960×640 窗口配置与 CSP 策略
    ├── capabilities/                     # Tauri V2 最小权限声明
    └── src/
        ├── main.rs / lib.rs              # 应用入口、单实例守卫、Geo 离线种子引导与托盘生命周期
        ├── shell/                        # 固定桌面壳层（错误契约、原子配置、窗口几何、自适应托盘）
        ├── commands.rs                   # 异步 Tauri IPC 命令注册与事件广播
        └── domain/                       # 核心业务领域（controller / profiles / ruleset / sidecar / ipc / subscription / win_proxy / portable）
```

## 快速使用（Windows 绿色便携版）

1. 下载发布包 `Tide07-v0.2.0-windows-x64-portable.zip`；
2. 解压至**任意可写目录**（请勿放在 `Program Files` 等只读受保护目录），双击运行 `Tide07.exe` 即可使用（无需管理员权限，卸载直接删除整个目录即可）；
3. 进入 `03 PROFILES` 点击右上角 `+` 添加一条或多条 Clash YAML 订阅（默认汇入聚合节点池），随后在 `01 CONSOLE` 打开连接开关即可接管系统代理；
4. **系统要求**：Windows 10 / 11 (x64)，需具备系统自带的 Microsoft Edge WebView2 Runtime。

> 可通过同批次发布的 `SHA256SUMS.txt` 校验压缩包完整性：
>
> ```powershell
> Get-FileHash .\Tide07-v0.2.0-windows-x64-portable.zip -Algorithm SHA256
> ```

## 快捷键一览

| 快捷键 / 操作 | 功能说明 |
| :--- | :--- |
| `Ctrl + 1` ~ `Ctrl + 4` | 快速切换 `01 CONSOLE` / `02 PROXIES` / `03 PROFILES` / `04 LOGS` |
| `Ctrl + ,` | 打开便携存储设置页 |
| `Ctrl + K` | 打开 / 关闭全局命令面板 |
| `Alt + ←` / `Alt + →` | 在频道访问历史中后退 / 前进 |
| `Esc` | 关闭当前浮层或清空命令面板检索 |
| 点击左上角 `TIDE / 07` | 打开独立 Colophon 关于页 |
| 点击窗口关闭按钮 `×` | 销毁 WebView2 并最小化驻留至系统托盘（右键托盘可彻底退出） |

## 便携数据目录结构

运行后所有文件严格保存在 `Tide07.exe` 同级目录，不写入 `%APPDATA%` 或系统目录：

| 路径 | 功能说明 |
| :--- | :--- |
| `bin/concord.exe` | 随包附带的 Concord Rust 代理内核（Release 版强校验 SHA-256） |
| `bin/Country.mmdb` | 离线 GeoIP 种子数据库（首次启动自动拷贝至 `data/concord-home/`） |
| `bin/GeoSite.dat` | 离线 GeoSite 种子数据库（供聚合模式离线分流规则使用） |
| `data/config.json` | 原子落盘的宿主配置（窗口几何、缩放比例与代理模式，不含订阅凭据） |
| `data/profiles.json` | 原子落盘的多订阅索引（含聚合开关、静默刷新配置与策略组已选节点记忆） |
| `data/concord-home/profiles/<id>.yaml` | 各条订阅经安全准入规范化后的独立本地缓存 |
| `data/concord-home/staging/active.yaml` | 当前生效配置快照（含聚合合成产物，用于事务失败回滚） |
| `data/recovery/proxy_backup.json` | 绑定当前用户 SID 与机器 ID 的 WinINet 系统代理恢复快照 |
| `data/webview2/` | 便携隔离的 WebView2 用户数据目录 |

## 本地开发与构建

### 环境前置

* [Node.js](https://nodejs.org/) >= 20 & [pnpm](https://pnpm.io/) >= 9
* [Rust](https://www.rust-lang.org/)（stable toolchain）
* Windows 需安装 **Visual Studio 2022 Build Tools**（勾选「使用 C++ 的桌面开发」）与 WebView2 Runtime
* 开发联调需将 `concord.exe`（`concord-net/concord` `v0.1.1+3`）置于 `src-tauri/target/debug/bin/concord.exe`

### 常用命令

```bash
# 1. 安装前端依赖
pnpm install

# 2. 启动开发环境（前端热更新 + Rust 后端）
pnpm tauri:dev

# 3. 前端类型检查与单元测试
pnpm type-check
pnpm test

# 4. Rust 静态检查与单元测试
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test

# 5. 构建 Windows 绿色便携版 Release 可执行文件（Release 强制校验 TIDE07_CONCORD_SHA256）
cd ..
$env:TIDE07_CONCORD_SHA256 = "f1f4bdc92fa0b06cf4cd639998fe8493a400c2288c431529c981d642d58d674b"
pnpm tauri:build
```

### 明确的非目标边界

为保证核心代理体验的极致克制与稳定，Tide07 刻意不做以下特性：

* 不支持 TUN / Wintun 虚拟网卡与 UAC 提权后台服务；
* 不支持复杂 JS/覆写脚本、可视化规则编辑器或 MITM 抓包；
* 不支持外部 Dashboard 控制端口与局域网共享入站；
* 不在后台自动读取系统剪贴板。

## 安全与隐私说明

* **凭据最小暴露**：完整订阅链接（含 token）仅保存在用户本地便携 `data/profiles.json`，绝不随 `AppConfig` 或 `ProfileSummary` 透传给前端 WebView；网络报错经 `err.without_url()` 脱敏，不在 UI 中回显原始订阅地址或 token。
* **最小权限与零遥测**：`tauri.conf.json` 配置严格 CSP（仅允许 `self` 与本地 IPC），`capabilities/default.json` 仅开放最小窗口与事件权限；应用无任何内置遥测或埋点。

## 免责声明

* 本项目仅供个人学习交流与桌面端工程实践，**不提供任何代理节点、订阅服务或网络加速资源**。
* 使用者应严格遵守所在国家与地区的法律法规。本项目基于 **GPL-3.0-or-later** 开源，内嵌的 `concord.exe` 源自 [concord-net/concord](https://github.com/concord-net/concord)，离线 `Country.mmdb` 与 `GeoSite.dat` 源自 [MetaCubeX/meta-rules-dat](https://github.com/MetaCubeX/meta-rules-dat)。

## 版本演进

* **v0.2.0**
  * **多订阅与聚合节点池（POOL）**：新增独立原子存储 `data/profiles.json`，支持多条订阅管理、单击卡片启停、剩余流量/到期时间展示与 12H 后台静默刷新；聚合模式下自动过滤非地区信息节点、规范化命名为 `[订阅名] XX 01`、合成 `PROXY`/`AUTO` 策略组与 5 条离线 Geo 分流规则，并按选中节点热切换对应原订阅的 `dns`/`sniffer` 且安全收敛跨订阅 `hosts`。
  * **代理节点工作台升级**：`02 PROXIES` 拆分为左侧策略组 + 右侧双列节点网格，新增常驻国家快速筛选胶囊与 `MORE ▾` 浮层、原名检索/悬停提示、点击单节点测速与 3 路微并发 2500ms 测速队列；未开启系统代理时支持 Standby 预载浏览、切节点记忆与离线测速。
  * **暗房界面精简与独立设置页**：移除顶栏状态胶囊，新增右上角齿轮 `Settings` 便携存储独立页；收紧事务提交与回滚、Sidecar 异常退出自动归还代理、`delay.run` 代次隔离及 `GeoSite.dat` 离线种子引导。
* **v0.1.0**
  * **暗房四频道工作台**：完成 `TIDE / 07` 暗房视觉定稿，`01 CONSOLE` / `02 PROXIES` / `03 PROFILES` / `04 LOGS` 四频道与独立 `ColophonPage`。
  * **Concord Sidecar 与安全闭环**：实现 Named Pipe DACL 托管、HMAC-SHA256 双向握手、Release SHA-256 校验、单订阅事务准入/回滚、WinINet 系统代理归属保护与崩溃恢复。
  * **绿色便携与离线冷启动**：全量数据收敛至 `data/`，内置 `Country.mmdb` 离线种子自动引导，支持订阅与模式持久化恢复及自适应无框系统托盘。
