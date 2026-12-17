# Desktop Template — 基础技术架构说明

> 目标：任何一台新机器拿到本目录后，按「环境依赖 → 从零启动」两节操作即可跑起来。
> 日常使用 / 裁剪指引见 [README.md](./README.md)。

## 1. 技术栈总览

| 层 | 技术 | 版本基准（已验证） |
|---|---|---|
| 前端 UI | React + TypeScript + Vite | React 19 / TS 5 / Vite 6 |
| 桌面壳 | Tauri（WebView2 渲染） | tauri 2.12 / tauri-build 2.7 |
| 后端 | Rust（edition 2021） | rustc 1.98 / cargo 1.98 |
| Windows 原生 | windows crate（截图/枚举/MAC） | 0.58（独立于 tauri 内部的 0.62，两版本共存） |
| 激活 HTTP | ureq（阻塞式，超时 6s/8s） | 2.x |
| 图像处理 | image（png/jpg/ico/bmp/gif/webp） | 0.25 |
| 任务脚本 | Python（任务逻辑默认用 Python 写，不用 Rust） | ≥ 3.8（PATH `python` / `py -3` / 便携包自带 `python\`） |

**一句话架构**：React 页面通过 Tauri IPC（`invoke` command + `listen` 事件）驱动 Rust 六大模块，Rust 侧经 windows crate 直接操作 Win32/WinRT，抓帧与图片以 PNG base64 过 IPC，文件操作（图标库）在 Rust 侧完成。

## 2. 架构分层

```
┌─────────────────────────── WebView (React + TS) ───────────────────────────┐
│  HomePage(主页:窗口/截图方式/交互方式/预览)  TasksPage(任务+记录)           │
│  IconsPage(图标库)  LogsPage(日志)  SettingsPage                           │
│  Header(激活码+开始/F9)  Sidebar  Toast                                    │
│  状态: activation(激活) / records / logs / config（localStorage 持久化）    │
└───────────────┬────────────────────────────────────────────┬───────────────┘
                │ invoke("command", args) → Result<T, String>│ listen("event")
┌───────────────▼────────────────────────────────────────────▼───────────────┐
│                            Rust (tauri Builder)                            │
│  task.rs          任务调度壳：按轮启动 python scripts/tasks/*.py + AtomicBool stop + 事件│
│  activation.rs    激活码：MAC 绑定 / 解绑 / 查询（HTTP → 激活服务）          │
│  windows_enum.rs  EnumWindows + EnumProcesses（前台/后台窗口与进程）        │
│  capture.rs       截图调度（Wgc 失败自动降级 BitBlt）+ BGRA→PNG→base64      │
│  wgc.rs           Windows Graphics Capture：D3D11 帧池 + staging 回读       │
│  icon_library.rs  图片收集入库 / 内容哈希去重 / 缩略图与原图 base64          │
└───────────────┬────────────────────────────────────────────────────────────┘
                │ windows 0.58
┌───────────────▼────────────────────────────────────────────────────────────┐
│  Win32/WinRT：EnumWindows · GDI(BitBlt) · D3D11/WGC · GetAdaptersInfo      │
└────────────────────────────────────────────────────────────────────────────┘
```

## 3. IPC 接口清单

### Commands（前端 → Rust）

| command | 参数 | 返回 | 模块 |
|---|---|---|---|
| `task_start` | `mode: String, count: u32`（mode → `scripts/tasks/*.py`） | `Result<(), String>` | task |
| `task_stop` | — | `()` | task |
| `activation_bind` | `code, prevCode` | `ActivationInfo {remaining, mac}` | activation |
| `activation_unbind` | `code` | `Result<(), String>` | activation |
| `activation_query` | `code` | `ActivationInfo` | activation |
| `windows_refresh` | — | `WindowInfo[]` | windows_enum |
| `capture_now` | `hwnd: number \| null, method: "Wgc" \| "BitBltRenderFull" \| "BitBlt"` | `CapturePayload {width, height, png_base64}` | capture |
| `icons_list` | — | `{dir, entries: IconEntry[]}` | icon_library |
| `icons_import` | `source: String` | `ImportReport` | icon_library |
| `icons_dedupe` | — | `DedupeReport` | icon_library |
| `icons_delete` | `rels: Vec<String>` | `DeleteReport {removed, failed, bytes, errors}`（只删库内图片，拒绝越界路径，删后清理空目录） | icon_library |
| `icon_thumb` | `path` | `{width, height, data_url}`（≤128 缩略） | icon_library |
| `icon_full` | `path` | `{width, height, data_url}`（≤1600） | icon_library |
| `icons_reveal` | `path: String \| null` | `()`（explorer /select） | icon_library |

### Events（Rust → 前端）

| event | payload | 时机 |
|---|---|---|
| `backend-ready` | `string` | setup 完成时 |
| `task-started` | `string`（mode） | 后台任务线程启动 |
| `task-progress` | `{mode, current, total}` | 每轮脚本成功结束 |
| `task-log` | `{mode, level: info\|warn, text}` | Python 脚本 stdout/stderr 每行 |
| `task-record` | `{mode, status: success\|interrupted\|failed, message}` | 任务结束（终态，同时复位 running） |

**新增 command 三步**：Rust 写 `#[tauri::command]` → `lib.rs` 的 `generate_handler!` 注册 → 前端 `types.ts` 加 DTO。对齐类型问题多了可上 tauri-specta 自动生成绑定。

### 任务脚本协议（Python，默认不用 Rust 写脚本）

| 模式 | 脚本 |
|---|---|
| 任务A | `scripts/tasks/task_a.py` |
| 任务B | `scripts/tasks/task_b.py` |
| 一键执行 | `scripts/tasks/all.py`（依次 subprocess 调用 task_a.py / task_b.py） |

- 调用：`python <script> <轮次,1起> <总轮数>`，cwd 为脚本目录；另有环境变量 `TASK_MODE / TASK_ROUND / TASK_TOTAL / TASK_SCRIPTS_DIR`
- 退出码 0 = 成功（继续下一轮）；非 0 = 失败（`task-record` 记 `failed`，后续轮次不跑）
- stdout 每行 → `task-log`(info)；stderr 每行 → `task-log`(warn)
- 停止 = `taskkill /PID <pid> /T /F`，记录 `interrupted`
- 脚本查找：环境变量 `TASK_SCRIPTS_DIR` → exe 所在目录及上级 6 层内的 `scripts/tasks/` → 当前目录 / 上级目录
- Python 查找：环境变量 `PYTHON` → exe 同级 `python\python.exe` / `runtime\python.exe`（便携包自带）→ PATH `python` → `py -3`
- 新增任务：加 `scripts/tasks/xxx.py` + `task.rs` 的 `script_for_mode` 映射 + 前端模式名

## 3.5 便携包（免安装）

完整步骤见根目录 [便携包打包.md](便携包打包.md)。要点：

- `lib.rs` 的 `setup_portable_webview2()`：启动时若 exe 同级存在 `WebView2\msedgewebview2.exe`，设 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向它（走 WebView2 固定版本运行时，不依赖系统 WebView2）；否则回退系统运行时
- `task.rs` 的 `portable_python_paths()`：优先用 exe 同级 `python\python.exe`（嵌入式 Python），免装 Python

## 4. 目录结构

```
desktop-template/
├── src/                    # React 前端（全 TS）
│   ├── App.tsx             # 布局路由 + 激活状态机 + 全局事件订阅 + F9
│   ├── components/         # Sidebar / Header(激活区) / ModeTabs / Toast
│   ├── pages/              # HomePage / TasksPage / IconsPage / LogsPage / SettingsPage
│   ├── hooks/useTauriEvent.ts
│   └── types.ts            # 全部 DTO 与 Rust serde 结构一一对应
├── src-tauri/
│   ├── src/                # 六大模块（见架构分层）
│   ├── capabilities/       # Tauri 权限模型
│   ├── tauri.conf.json     # 窗口/打包/WebView2 安装模式
│   └── icons/              # 全套应用图标
├── scripts/
│   ├── make_placeholder_icon.py   # 生成白底黑字 Z 图标（icon.png + public/favicon.png，需 Pillow）
│   └── tasks/              # Python 任务脚本（task_a.py / task_b.py / all.py）
├── setup-env.ps1           # MSVC 环境注入
├── ARCHITECTURE.md         # 本文件
└── README.md               # 使用说明与固化约定
```

## 5. 环境依赖（新机器 checklist）

| 依赖 | 版本要求 | 说明 |
|---|---|---|
| Node.js | ≥ 20（验证过 22 / 24） | 官网安装即可 |
| Rust 工具链 | stable（验证过 1.98） | rustup 安装，默认 msvc target |
| **MSVC Build Tools** | VS2022 或 Build Tools，勾选「使用 C++ 的桌面开发」 | 链接 link.exe；非开发者终端启动的会话需先跑 `setup-env.ps1` 注入 INCLUDE/LIB |
| WebView2 Runtime | Win11 自带；Win10 若缺装 Evergreen Runtime | 打包模式见 `tauri.conf.json` → `bundle.windows.webviewInstallMode`；便携包可带 `WebView2\` 固定版本运行时（见 3.5） |
| Windows 版本 | ≥ Win10 1803（WGC 要求） | 不满足时截图方式选 BitBlt 仍可用 |
| Python | ≥ 3.8 | 任务脚本运行环境；便携包用自带 `python\`（嵌入式）；否则 PATH `python` / `py -3`，或环境变量 `PYTHON` |

前端依赖在 `package.json`（npm install 自动解析），Rust 依赖在 `src-tauri/Cargo.toml`（cargo 自动解析），无需手工固定版本。

## 6. 从零启动（新机器）

```powershell
# 0. 按「环境依赖」清单装好 Node / Rust / MSVC

# 1. 进入模板目录
cd desktop-template

# 2. 前端依赖
npm install

# 3.（非开发者命令行启动的终端）注入 MSVC 环境
powershell -ExecutionPolicy Bypass -File setup-env.ps1

# 4. 开发模式（首次 Rust 全量编译约 2-5 分钟，之后增量秒级）
npm run tauri dev

# 5. 发布构建（体积优化已配置：lto + opt-level=s + strip）
npm run tauri build
```

产物位置：`src-tauri/target/debug/desktop-template.exe`（dev）/ `target/release/desktop-template.exe`（release）。
图标库目录在 **exe 同级** `icon_library/`，首次使用「图标库」页时自动创建。

## 7. 已知环境坑（踩坑沉淀，勿删对应修复）

1. **schemars/indexmap E0107**：indexmap 1.9.3 是 no_std crate 且无默认 feature，`has_std` 由 build.rs 探测 sysroot 得出，部分机器探测会失败。修复已内置：`Cargo.toml` 的 `[dependencies]` 与 `[build-dependencies]` 各有一条 `indexmap = { version = "1.9", features = ["std"] }`，**删除会导致编译失败**。
2. **`link.exe not found` / LNK 类错误**：MSVC 环境未注入，跑 `setup-env.ps1`（或改用「x64 Native Tools Command Prompt」）。
3. **窗口白屏**：debug 构建加载 vite dev server（5173），dev server 没起来就白屏；`npm run tauri dev` 会自动拉起，手动分步时先 `npm run dev` 再 `cargo run`。
4. **WGC 黑帧/超时**：目标窗口最小化或停止渲染时 TryGetNextFrame 等待 1.2s 超时——换 BitBlt 方式或还原窗口。
5. **sandbox/杀软拦截子进程**：若 npm postinstall（esbuild）报 EBUSY / spawnSync 失败，换系统 Node 或审批 install-scripts。

## 8. 激活服务对接

- 服务地址常量：`src-tauri/src/activation.rs` 顶部 `BASE`，替换为自己的部署即可
- 接口约定（与游戏 API 项目的 token 模块兼容）：
  - `POST /tokens/{code}/bind`，body `{"mac": "XX:XX:..."}`（409 = 已绑定其他机器，客户端自动解绑旧码重试一次）
  - `POST /tokens/{code}/unbind`（404 视为已解绑）
  - `GET  /tokens/{code}/remaining` → `{"remaining_seconds": <u32>}`（0 视为过期锁定）
- MAC 取第一个非环回网卡的 `XX:XX:XX:XX:XX:XX`（GetAdaptersInfo）
- 客户端行为：启动时读 localStorage 自动绑定 → 未通过则锁定截图/任务入口（toast 拦截）；「激活/解除激活」按输入是否等于已存码自动切换
