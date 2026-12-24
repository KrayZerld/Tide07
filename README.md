# `tauri-swiss-template`

**KrayZerld & Geminyan & Whispyrm Tauri V2 瑞士极简编号套件 — 标准化脚手架模板（示范代号：`DEMO / 00`）**

本仓库采用 **Copy-on-scaffold（独立模板实例化）** 策略，将桌面应用拆分为清晰隔离的 **固定壳层区（`shell/`）** 与 **项目独立业务区（`features/` + `domain/`）**，用于快速孵化新项目并保持全系一致的视觉、交互与工程安全基线。

> 新建项目请按 [TEMPLATE_CHECKLIST.md](./TEMPLATE_CHECKLIST.md) 逐项替换身份卡、信号色、端口与图标。

---

## 目录分层约定

```text
tauri-swiss-template/
├── TEMPLATE_CHECKLIST.md          # 新项目实例化逐项检查清单
├── package.json / vite.config.ts  # React 19 + Tailwind v4 + Vite 6 + Vitest 3 + pnpm 守卫
├── src/
│   ├── app.meta.ts                # [项目身份卡] name / brandWord / code / subtitle / surfacePreset
│   ├── shell/                     # [固定壳层区] 零业务耦合，跨项目可定向同步
│   │   ├── assets/about-avatar.webp
│   │   ├── styles/tokens.css      # 唯一 --swiss-* 语义 Token + 3/4/6px 圆角 + --ease-swiss 动效
│   │   ├── components/            # BrandLockup / ThemeToggleButton / WindowControls / TooltipLayer / ToastViewport / ModalShell / ColophonModal / CommandPalette
│   │   └── lib/                   # tauriRuntime / clipboard / overlayStack / useTheme / useToastStore / useWindowDrag / useWindowMaximized / useNativeTrafficLights
│   ├── api/                       # [项目业务区] 本项目 Tauri IPC 封装
│   ├── store/                     # [项目业务区] 本项目 Zustand 状态
│   ├── features/                  # [项目业务区] 核心业务模块（示范：demo/）
│   └── types/                     # [项目业务区] 本项目类型定义
└── src-tauri/
    ├── Cargo.toml / tauri.conf.json / tauri.macos.conf.json / capabilities/default.json
    └── src/
        ├── shell/                 # [固定壳层区]
        │   ├── error.rs           # 统一 { code, message } 错误序列化契约
        │   ├── config.rs          # app_data_dir 原子 JSON 读写与损坏备份
        │   ├── window_geometry.rs # 多屏混合 DPI 安全 WindowGeometry 记忆与边界钳制
        │   ├── taskbar_theme.rs   # Windows 任务栏明暗注册表监听（独立 FFI 边界）
        │   └── tray.rs            # 默认常驻托盘 + Headless 销毁重建
        ├── commands.rs            # [项目业务区] Tauri Commands 导出
        └── domain/                # [项目业务区] 核心 Rust 引擎
```

---

## 本地自检与预览

```powershell
# 安装前端依赖（请使用 pnpm）
pnpm install

# 浏览器预览壳层 UI（无 Rust 后端）
pnpm dev

# 启动完整 Tauri V2 桌面开发态（端口 1400，含自适应托盘）
pnpm tauri:dev

# 类型检查、前端单测、前端构建
pnpm type-check
pnpm test
pnpm build

# Rust 后端编译检查与单测
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## 壳层维护纪律

1. **`src/shell/` 与 `src-tauri/src/shell/` 保持零业务依赖**：业务逻辑统一写在 `src/features/`、`src/api/`、`src/store/` 与 `src-tauri/src/domain/`。
2. **通用修复及时回流**：若在某业务项目中修复了 `shell/` 层的兼容性问题（如 WebView2 缩放、Tooltip 避障、托盘注册表监听），在发版收尾时同步回本模板。
3. **最小权限基线**：模板默认关闭 `withGlobalTauri` 且仅声明主窗口基础权限；新增插件或放宽 CSP 须在具体项目中按需显式声明。
