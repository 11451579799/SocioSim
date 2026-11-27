param(
    [int]$Port = 8787,
    [switch]$Rebuild,
    [switch]$Restart,
    [switch]$NoBrowser,
    [switch]$Native,
    [string]$SiliconFlowKey = ""
)

$ErrorActionPreference = "Stop"
Set-Location -LiteralPath $PSScriptRoot

# 防止中文 MSVC 输出 GBK 导致 Rust 构建依赖 panic
$env:VSLANG = "1033"
$env:SOCIO_SIM_WEB_PORT = "$Port"

if ($SiliconFlowKey) {
    $env:SILICONFLOW_API_KEY = $SiliconFlowKey
}

if ($Native) {
    Write-Host "[SocioSim] 启动原生桌面端 (GPUI Kit · sim-ui)..." -ForegroundColor Cyan
    cargo run -p sim-ui
    exit $LASTEXITCODE
}

$url = "http://127.0.0.1:$Port/"

function Test-ServerAlive {
    try {
        $resp = Invoke-WebRequest -Uri ($url + "api/state") -UseBasicParsing -TimeoutSec 2
        return $resp.StatusCode -eq 200
    } catch {
        return $false
    }
}

if ($Rebuild -or $Restart -or $SiliconFlowKey) {
    Get-Process sim-web -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 300
} elseif (Test-ServerAlive) {
    Write-Host "[SocioSim] 检测到服务已在 $url 运行，直接打开界面..." -ForegroundColor Green
    if (-not $NoBrowser) { Start-Process $url }
    exit 0
}

# 1. 确保前端产物 frontend/dist 存在
$distIndex = Join-Path $PSScriptRoot "frontend\dist\index.html"
if ($Rebuild -or -not (Test-Path -LiteralPath $distIndex)) {
    Write-Host "[SocioSim] 构建前端工作台 (frontend/dist)..." -ForegroundColor Yellow
    Push-Location (Join-Path $PSScriptRoot "frontend")
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "前端构建失败 (exit $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

# 2. 确保服务端可执行文件存在（优先 debug 现有增量产物，其次 release）
$exePath = Join-Path $PSScriptRoot "target\debug\sim-web.exe"
$releaseExe = Join-Path $PSScriptRoot "target\release\sim-web.exe"
if (-not $Rebuild -and (Test-Path -LiteralPath $releaseExe)) {
    $exePath = $releaseExe
}

if ($Rebuild -or -not (Test-Path -LiteralPath $exePath)) {
    Write-Host "[SocioSim] 编译 Rust 仿真与 Web 服务 (sim-web)..." -ForegroundColor Yellow
    cargo build -p sim-web
    if ($LASTEXITCODE -ne 0) { throw "Rust 编译失败 (exit $LASTEXITCODE)" }
    $exePath = Join-Path $PSScriptRoot "target\debug\sim-web.exe"
}

# 3. 启动 sim-web 进程并在就绪后打开浏览器（Ctrl+C 自动清理）
Write-Host "[SocioSim] 启动引擎服务: $exePath -> $url" -ForegroundColor Cyan
$proc = Start-Process -FilePath $exePath -WorkingDirectory $PSScriptRoot -NoNewWindow -PassThru
try {
    $ready = $false
    for ($i = 0; $i -lt 30; $i++) {
        if ($proc.HasExited) {
            throw "sim-web 提前退出 (exit $($proc.ExitCode))"
        }
        if (Test-ServerAlive) {
            $ready = $true
            break
        }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ready) {
        throw "等待 $url 就绪超时"
    }

    Write-Host "[SocioSim] 已就绪（按 Ctrl+C 可优雅停止服务）: $url" -ForegroundColor Green
    if (-not $NoBrowser) {
        Start-Process $url
    }
    $proc.WaitForExit()
} finally {
    if ($proc -and -not $proc.HasExited) {
        Write-Host "`n[SocioSim] 正在停止后台服务..." -ForegroundColor DarkGray
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
}
