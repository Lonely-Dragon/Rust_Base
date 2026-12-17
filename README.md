# Desktop Template

Tauri v2 + React 19 + TypeScript 桌面应用模板。开箱即用的能力与固化约定见下。

## 能力清单

- **任务面板**（txgxgj 风格暗色 UI）：子页签 + 一键执行 + 执行记录三态（成功/中断/失败）；**任务逻辑一律写 Python 脚本**（`scripts/tasks/*.py`），Rust 侧 `task.rs` 只做调度：按轮次启动 `python` 子进程 + stop flag + task-started/progress/log/record 事件回报；F9 全局热键
- **截图方式**（移植自 txgxgj）：窗口/进程枚举（前台+后台）→ 固定 WGC 抓客户区（失败自动降级 BitBlt）→ PNG base64 前端预览；`windows_enum.rs` / `capture.rs` / `wgc.rs`
- **交互方式**：只保留 `PostMessage`（后台消息）和 `PyDirect`（前台点击，默认）；Genshin / ForegroundPostMessage / OK / PyInput 已删除（`HomePage.tsx` → `INTERACTION_METHODS`，localStorage 里旧值自动纠回默认 PyDirect）
- **图标库**（移植自 txgxgj，去掉 Unity 解包）：扫描来源目录图片入库（内容哈希去重）→ 缩略图网格（IntersectionObserver 懒加载）→ 大图浮层 → 打开文件位置；**单击多选 / Shift 连选 / Ctrl+A 全选，右键菜单（查看大图、打开文件位置、删除），Delete 键删除所选**（删除带确认框，Rust 侧 `icons_delete` 只删库目录内图片，拒绝 `..`/绝对路径/库外符号链接，删后清理空目录，逐个返回失败原因）；`icon_library.rs`（库目录 = exe 旁 `icon_library/`）
- **激活码体系**（移植自 txgxgj）：MAC 绑定 + 剩余时长校验 + 409 冲突自动换绑 + 启动自动激活 + 未激活锁定截图/任务；`activation.rs`（服务地址常量 `BASE` 在文件顶部，自行部署后端后修改）；激活码持久化在前端 localStorage
- **即关即退**：关闭窗口 = 进程退出（全部后台线程随进程回收）；`RunEvent::Exit` 挂点预留优雅清理
- **不弹控制台窗口**：`src-tauri/src/main.rs` 用 `#![windows_subsystem = "windows"]`（debug 构建同样生效，启动只出 GUI；debug 的 println!/eprintln! 不再有窗口显示，日志看前端「日志」页）
- **capabilities 权限模型**：插件权限统一在 `src-tauri/capabilities/default.json` 追加
- **发布优化**：`[profile.release]` 已配 lto / opt-level="s" / strip，体积优先

## Rust 模块地图

| 模块 | 职责 | 关键依赖 |
|---|---|---|
| `task.rs` | Python 任务脚本调度器（按轮启动 python 子进程 + 事件回报） | std::process |
| `activation.rs` | 激活码 bind/unbind/query + MAC | ureq, windows(IpHelper) |
| `windows_enum.rs` | 窗口/进程枚举 | windows(ProcessStatus) |
| `capture.rs` | 截图调度 + BitBlt + PNG 编码 | image, base64 |
| `wgc.rs` | Windows Graphics Capture 抓帧 | windows(D3D11/WinRT) |
| `icon_library.rs` | 图片资源收集/去重/缩略图 | image |

## 快速开始

```powershell
# 1. 前端依赖
npm install

# 2. MSVC 环境（非开发者命令行启动的终端需要）
powershell -ExecutionPolicy Bypass -File setup-env.ps1

# 3. 开发模式
npm run tauri dev

# 4. 发布构建
npm run tauri build
```

## 固化约定（踩坑沉淀）

### 1. MSVC 链接失败先跑 setup-env.ps1

报 `link.exe not found` / `LNK...` 类错误，优先确认 MSVC 环境已注入（INCLUDE/LIB）。

### 2. WebView2 打包模式（`src-tauri/tauri.conf.json` → `bundle.windows.webviewInstallMode`）

| type | 行为 | 适用 |
|---|---|---|
| `downloadBootstrapper`（当前默认） | 安装时在线下载 WebView2 | 普通安装包分发 |
| `embedBootstrapper` | 安装包内嵌引导器（约 +2MB） | 安装环境可能无网 |
| `offlineInstaller` | 内嵌完整离线安装包（约 +127MB） | 完全离线安装 |
| `skip` | 不处理 | 目标机保证已有 WebView2 |

**真便携**（免安装且目标机无 WebView2 也能跑）：用 `fixedRuntime` 模式，将
`Microsoft.WebView2.FixedVersionRuntime` 解压到 exe 旁并在配置中指定，代价约 +150MB。

### 3. 管理员权限（可选）

默认不开。需要时启用 `src-tauri/build.rs` 中注释掉的 `requireAdministrator` manifest 方案。
注意：替换默认 manifest 会丢 DPI 兼容声明，按注释合并保留。

### 4. 版本检查点

重大改动前打 tag 便于回退：

```bash
git tag pre-<功能名>-<日期>   # 例: pre-cleanup-20260910
```

分支名不要带 `/`（`.git/refs/heads/` 下无法建子目录，含 `/` 的分支名会静默失败，用扁平名如 `tauri-client`）。

### 5. Rust 改动必须重编 / UI 改动可热更

Rust 侧代码（含 `include_str!` 内嵌资源）改动后必须重新编译；仅前端 UI 改动在 dev 模式下 Vite 热更新即可。

### 6. 任务脚本用 Python（默认不用 Rust 写脚本）

- 任务逻辑一律放 `scripts/tasks/*.py`：`任务A → task_a.py`、`任务B → task_b.py`、`一键执行 → all.py`（内部依次调用子任务脚本）
- 调用约定：`python <script> <轮次,1起> <总轮数>`，cwd = 脚本目录；环境变量 `TASK_MODE / TASK_ROUND / TASK_TOTAL / TASK_SCRIPTS_DIR`
- 退出码 0 = 成功；非 0 = 失败（执行记录记 `failed`，后续轮次不再执行）
- `print` 每行 → 日志页 info；`stderr` 每行 → 日志页 warn
- Python 查找顺序：环境变量 `PYTHON` → exe 同级 `python\python.exe`（便携包自带）→ `runtime\python.exe` → PATH 中 `python` → `py -3`；脚本目录查找：环境变量 `TASK_SCRIPTS_DIR` → exe 所在目录及上级 6 层内的 `scripts/tasks/` → 当前目录
- 「一键执行」的勾选默认**全不勾**（`App.tsx` 的 `DEFAULT_CONFIG.checks`）；一个都没勾时开始运行会提示「请先勾选至少一个任务」
- 停止运行：`taskkill /PID <pid> /T /F` 立即终止子进程
- 加新任务：写 `scripts/tasks/xxx.py` → `task.rs` 的 `script_for_mode` 加一条映射 → 前端模式名对齐
- **便携包**（免安装、自带 WebView2 固定版本运行时 + Python 嵌入式运行时）的打包步骤见 [便携包打包.md](便携包打包.md)

## 模板裁剪指引

| 不需要 | 移除方式 |
|---|---|
| 退出清理挂点 | `lib.rs` 改回一步式 `.run(tauri::generate_context!())`，删 `RunEvent::Exit` 回调 |
| opener 插件 | 删 `Cargo.toml`/`lib.rs`/`package.json` 中 opener 相关及 capabilities 里的 `opener:default` |

| 需要加回 | 方式 |
|---|---|
| 托盘常驻 | ① `Cargo.toml` 的 tauri 加 `features = ["tray-icon"]` ② 新建 `tray.rs`（菜单/事件参考官方示例 <https://v2.tauri.app/learn/system-tray/>）③ `lib.rs` 的 setup 里调用 ④ 如需「关闭=隐藏到托盘」，在 `on_window_event` 拦截 `CloseRequested` 并 `api.prevent_close()` |

## 目录结构

```
desktop-template/
├── src/                    # React 前端
│   ├── App.tsx             # 主界面（invoke + 事件示例）
│   ├── hooks/useTauriEvent.ts
│   └── styles.css
├── src-tauri/              # Rust 后端
│   ├── src/lib.rs          # 入口 + command + 事件 + 退出清理挂点
│   ├── capabilities/       # 权限模型
│   ├── tauri.conf.json     # 应用配置（窗口/打包/WebView2）
│   └── icons/              # 应用图标
├── scripts/                # 辅助脚本
│   └── tasks/              # Python 任务脚本（task_a.py / task_b.py / all.py）
├── setup-env.ps1           # MSVC 环境注入
├── 便携包打包.md           # 便携包（自带 WebView2 + Python）打包步骤
└── package.json
```

## 换图标

当前应用图标是白底黑字的大写 Z（`src-tauri/icons/` 全套 + 顶栏 logo + `public/favicon.png` 均统一为此样式）。

1. 重新生成默认 Z 图标：`python scripts/make_placeholder_icon.py`（需 Pillow；会写 `src-tauri/icons/icon.png` 与 `public/favicon.png`）
2. 换成别的图标：拿 1024x1024 PNG 覆盖 `src-tauri/icons/icon.png`，再 `npm run tauri icon src-tauri/icons/icon.png` 生成全套 ico/icns/png
3. exe 内嵌图标走 Windows 资源编译，改完图标需 `cargo clean -p desktop-template` 再 `npx tauri build --debug --no-bundle` 才会刷新任务栏/标题栏图标
