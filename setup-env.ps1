# ============================================================
# setup-env.ps1 - 加载 MSVC 工具链环境（INCLUDE/LIB/PATH）
#
# 用途：Rust MSVC 工具链链接时需要 link.exe 及 Windows SDK 头文件/库，
#       部分环境（非开发者命令行启动的终端）无法自动定位，先跑本脚本。
# 用法：powershell -ExecutionPolicy Bypass -File setup-env.ps1
#       然后在同一终端里执行 cargo build / npm run tauri build
# ============================================================

$ErrorActionPreference = "Stop"

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) {
    Write-Error "未找到 vswhere.exe，请先安装 Visual Studio 或 Build Tools（勾选『使用 C++ 的桌面开发』工作负载）"
    exit 1
}

$installPath = & $vswhere -latest -products * `
    -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -property installationPath

if (-not $installPath) {
    Write-Error "未找到含 MSVC x64 工具链的 VS 安装"
    exit 1
}

$vcvars = Join-Path $installPath "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) {
    Write-Error "未找到 vcvars64.bat: $vcvars"
    exit 1
}

# 在 cmd 子进程里执行 vcvars64.bat，把产生的环境变量注入当前 PowerShell 会话
cmd /c "`"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') {
        [Environment]::SetEnvironmentVariable($matches[1], $matches[2], "Process")
    }
}

Write-Host ""
Write-Host "MSVC 环境已加载 (来源: $installPath)" -ForegroundColor Green
Write-Host "INCLUDE = $env:INCLUDE" -ForegroundColor DarkGray
Write-Host "LIB     = $env:LIB" -ForegroundColor DarkGray
Write-Host ""
Write-Host "现在可以执行: cargo build / npm run tauri dev / npm run tauri build"
