# Tide07

> 面向 Windows 桌面端的极简、零 UAC、绿色便携代理客户端 — **暗房瑞士编号套件 `TIDE / 07`（潮汐蓝）**。
>
> 基于 **Tauri V2 + Rust + React 19 + TypeScript + Concord Rust 代理内核 Sidecar** 构建，坚持“即开即用、功能克制、退出即干净归还系统代理”的设计原则。

## 核心特性

### 1. 暗房五频道瑞士工作台与 4K 宽屏适配

* **五频道编号导航**：采用 `TIDE / 07` 暗房刊头与 `01 CONSOLE` / `02 PROXIES` / `03 PROFILES` / `04 CONNECTIONS` / `05 CONFIGS` 英文编号 Tab（支持 `Ctrl+1`~`Ctrl+5`、`Ctrl+,` 快捷切换与 `Ctrl+K` 全局命令面板），默认紧凑横向尺寸 `960 × 640`，并针对 2K / 4K 宽屏统一放宽版心（`1600px`）与弹性多列网格。
* **01 控制台、IP 纯净度与服务连通性**：
  * 一键启停系统代理、三段模式热切换（`RULE` / `GLOBAL` / `DIRECT`，在聚合模式下 `GLOBAL` 自动派生绑定至 `PROXY` 策略组）、1Hz 上下行速率与 36 槽示波条；
  * 主卡 Hero 实时展示当前 IP（未开启系统代理时严格直连 `no_proxy()` 探测本机 ISP IP，开启后经本地代理端口探测出口 IP）、网络类型（住宅/机房/VPN/代理）、基于证据的纯净度分级（极佳/良好/一般/高风险/数据不足）与归属地/ASN，点击 IP 即可随时重测；
  * 独立 `SERVICE CONNECTIVITY` 卡片按 `05 CONFIGS` 中勾选的内置 HTTPS 预设（10 选 1–8，默认 **Google / GitHub / Gemini / ChatGPT / Muse**，可扩展 **Claude / YouTube / X / Steam / Telegram**）并发检测入口可达性并识别 Cloudflare 人机验证（`cf-mitigated: challenge`），底部 `RESOURCES` 卡片支持一键在线更新离线路由库。
* **02 代理节点网格与收藏置顶**：左侧 `200px` 策略组列表（聚合模式精简为 `PROXY` / `AI` / `STEAM` / `AUTO` 四组）+ 右侧自适应节点网格（默认 2 列，宽屏/4K 自动展开 3–4 列），支持星标收藏置顶（按规范名持久化）与 `★` 仅看收藏胶囊、常驻国家快速筛选胶囊 + `MORE ▾` 展开、关键词检索（支持清空与原名匹配）、原序/延迟升序切换、单节点重测与 3 路微并发测速（外显实时进度、2500ms 超时、随时中止）；**未开启系统代理时亦可预载浏览并离线测速**。
* **03 多订阅、增强预设分流与聚合节点池（POOL）**：支持多条 Clash YAML 订阅管理、单击卡片启停、原地二次点击防误删、剩余流量/到期时间可视化与 12H 后台静默刷新；订阅拉取内置 4-UA 梯队降级、超时/403 代理回退、30s/6 次总预算、禁止 HTTPS 降级重定向与无 `Referer` 凭据保护。聚合模式自动收敛 DNS 为 `redir-host` 防 `fake-ip` 污染，合成六层高准确度离线规则（私网/虚拟组网/NCSI 直连 → `AI` 独立出口 → `STEAM` 独立出口且 `steam.exe`/`steamwebhelper.exe` 访问 `api.steampowered.com` 与游戏下载 CDN 强制直连 → 明确海外优先拦截 → 大厂国内镜像与国内直连 → 兜底代理），并配套增强版 Windows 系统代理 Bypass 预设。
* **04 实时连接与运行日志**：默认展示 `CONNECTIONS` 实时活跃连接视图（按需订阅 Concord `connection.watch`，支持 `ALL / PROXY / DIRECT` 筛选、域名/规则/进程过滤、暂停、单条/全部断开与一键复制，切走即退订零后台开销），顶栏可无闪屏切换至 `LOGS` 查看内核与宿主日志流。
* **05 系统配置与动态托盘**：支持零 UAC 开机静默启动（仅写当前用户 `HKCU\...\Run` + 便携路径漂移检测 + 外部代理并发保护）、纯手动 GitHub Releases 一键检查更新（严格 SemVer 2.0.0 与官方外链白名单）、10 项服务检测预设勾选、离线路由资源（`Country.mmdb` + `GeoSite.dat`）一键在线更新与文件锁冷启自动补写，以及便携目录一键复制；系统托盘右键菜单实时同步连接状态、当前节点与规则/全局/直连三态切换。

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
| | **Vitest / `cargo test` / `clippy`** | 前端单元测试（24 项）与 Rust 单元/集成测试（69 项）及零警告静态检查。 |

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
        ├── shell/                        # 固定桌面壳层（错误契约、原子配置、窗口几何、开机静默启动、自适应托盘）
        ├── commands.rs                   # 异步 Tauri IPC 命令注册与事件广播
        └── domain/                       # 核心业务领域（controller / profiles / ruleset / sidecar / ipc / subscription / geo_updater / diagnostics / win_proxy / portable）
```

## 快速使用（Windows 绿色便携版）

1. 下载发布包 `Tide07-v0.6.0-windows-x64-portable.zip`（Android 端下载 `Tide07-v0.6.0-android-arm64.apk`）；
2. 解压至**任意可写目录**（请勿放在 `Program Files` 等只读受保护目录），双击运行 `Tide07.exe` 即可使用（无需管理员权限，卸载直接删除整个目录即可）；
3. 进入 `03 PROFILES` 点击右上角 `+` 添加一条或多条 Clash YAML 订阅（默认汇入聚合节点池），随后在 `01 CONSOLE` 打开连接开关即可接管系统代理；
4. **系统要求**：Windows 10 / 11 (x64)，需具备系统自带的 Microsoft Edge WebView2 Runtime。

> 可通过同批次发布的 `SHA256SUMS.txt` 校验压缩包完整性：
>
> ```powershell
> Get-FileHash .\Tide07-v0.6.0-windows-x64-portable.zip -Algorithm SHA256
> ```

## 快捷键一览

| 快捷键 / 操作 | 功能说明 |
| :--- | :--- |
| `Ctrl + 1` ~ `Ctrl + 5` | 快速切换 `01 CONSOLE` / `02 PROXIES` / `03 PROFILES` / `04 CONNECTIONS` / `05 CONFIGS` |
| `Ctrl + ,` | 快速打开 `05 CONFIGS` 系统配置页 |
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
* 开发联调需将 `concord.exe`（`concord-net/concord` `v0.1.1+3`）置于 `target/debug/bin/concord.exe`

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

* **v0.6.0**
  * **Android 原生客户端首个正式版**：与 Windows 桌面端共享 Rust 核心（`tide07-core` + `tide07-android-jni`）并同步升至 `0.6.0`，提供独立 Kotlin / Jetpack Compose 原生客户端（`arm64-v8a`、`16 KB` 页对齐）。
  * **潮汐视觉与自适应配色**：落地全新方案 A 潮汐波浪 `~` + 信号圆点自适应/通知栏/快捷磁贴矢量图标；支持跟随系统 / 浅色 / 深色双品牌色板与 Android 12+ 可选壁纸动态取色（Material You），控制台回归平滑潮汐流量波形与零抖动 IP/节点卡片。
  * **Android 连接归属、流畅交互与生命周期加固**：启用 `find-process-mode: always` 配合有界 TTL/异步 IO 缓存精准识别连接来源应用；升级 `HorizontalPager` 平滑切页、固定回弹下拉刷新、串行队列订阅更新、通知栏实时节点同步与 Kotlin/Rust 联合 VPN 停止优先门控。
  * **出口 IP 诊断加固**：优化多数据源特征识别、强制 `IpAddr` 校验、HTTPS 优先与 JSON `null` 过滤，统一双端出口 IP 类型与纯净度分类。
* **v0.5.1**
  * **修复聚合模式 DNS 阻塞问题**：移除默认兜底 DNS 中大陆直连易超时的海外 `fallback`（`1.1.1.1` / `dns.google`），不再强补 `fallback-filter`，并显式配置国内 DoH `proxy-server-nameserver` 专职解析代理节点域名，解决聚合模式下 AnyTLS 等境外域名节点加载图片长时间等待响应的问题。
* **v0.5.0**
  * **连接增强与 Smart 智能选路**：静默内置 `tcp-concurrent`、`unified-delay`、30s/15s Keep-Alive、DNS ARC 缓存与缺失 DoH/CN `fallback-filter` 补齐；`AUTO` 策略组升级为 Concord 原生 `type: smart` 智能容错选路；新增 `05 CONFIGS` IPv6 开关（默认关闭）。
  * **个人分流白名单与活跃连接置顶**：支持在 `05 CONFIGS` 两栏编辑或在 `04 CONNECTIONS` 一键加入始终直连/代理（自动识别后缀、`=` 精确域名与 IP/CIDR 并按特异性排序）；`04 CONNECTIONS` 按实时速率置顶活跃连接并展示瞬时速率；切主出口节点后 500ms 防抖自动重测 `01 CONSOLE` IP 与服务连通性。
* **v0.4.1**
  * **瑞典杂志暗房重塑**：全站 01–05 频道与关于页统一暖炭纸色温、去卡片化 `1px` 细线跨页排版与无框单线潮汐曲线，保持模板规范字重。
  * **内核与事务加固**：新增 Sidecar 退出独立监听并自动归还系统代理；Geo 双文件升级为带 SHA-256 与格式校验的完整事务；修复 IPC 首批事件与测速取消/切配置竞态。
* **v0.4.0**
  * **四组六层分流与活跃连接视图**：聚合模式收敛为 `redir-host` + `PROXY`/`AI`/`STEAM`/`AUTO` 四策略组；`04 CONNECTIONS` 支持实时连接追踪与单条/全量断开；新增节点星标收藏、手动更新检查与可勾选服务检测预设。
* **v0.3.0**
  * **控制台诊断与自启运维**：支持本机直连/代理出口 IP 与常用服务并发检测、聚合模式三态切换与动态托盘菜单、Geo 一键在线更新、零 UAC 开机静默启动及 `05 CONFIGS` 五频道收口。
* **v0.2.0**
  * **多订阅聚合节点池**：新增 `data/profiles.json` 多订阅聚合与 12H 静默刷新、`02 PROXIES` 国家快筛与 Standby 离线测速。
* **v0.1.0**
  * **首个便携版**：完成暗房四频道工作台、Concord Sidecar 安全握手、WinINet 系统代理保护与全目录绿色便携存储。
