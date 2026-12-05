param(
    [ValidateRange(1, 65535)]
    [int]$Port = 8787,
    [switch]$Rebuild,
    [switch]$Restart,
    [switch]$NoBrowser,
    [switch]$Native
)

$ErrorActionPreference = "Stop"
Set-Location -LiteralPath $PSScriptRoot

# 防止中文 MSVC 输出 GBK 导致 Rust 构建依赖 panic
$env:VSLANG = "1033"
$env:SOCIO_SIM_WEB_PORT = "$Port"

function Import-MsvcEnv {
    if ($env:INCLUDE -and $env:LIB -and (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
        return
    }
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vcvars = $null
    if (Test-Path -LiteralPath $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1
        if ($installPath) {
            $candidate = Join-Path $installPath 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path -LiteralPath $candidate) { $vcvars = $candidate }
        }
    }
    if (-not $vcvars) {
        $vcvars = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Microsoft Visual Studio", "${env:ProgramFiles}\Microsoft Visual Studio" -Filter 'vcvars64.bat' -Recurse -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $vcvars) { return }
    $envLines = cmd.exe /d /s /c "call `"$vcvars`" >nul && set"
    if ($LASTEXITCODE -ne 0) { return }
    foreach ($line in $envLines) {
        $idx = $line.IndexOf('=')
        if ($idx -gt 0) {
            $name = $line.Substring(0, $idx)
            $val = $line.Substring($idx + 1)
            [System.Environment]::SetEnvironmentVariable($name, $val, 'Process')
        }
    }
    $env:VSLANG = "1033"
}

if ($Native) {
    Import-MsvcEnv
    Write-Host "[SocioSim] 启动原生桌面端 (GPUI Kit · sim-ui)..." -ForegroundColor Cyan
    cargo run -p sim-ui
    exit $LASTEXITCODE
}

$url = "http://127.0.0.1:$Port/"
$workspace = [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\')
$localTarget = Join-Path $workspace 'target'
$launchDir = Join-Path $localTarget "sociosim-launch\$Port"
$launchExe = Join-Path $launchDir 'sim-web.exe'

function Get-PortOwners {
    $connections = netstat.exe -ano
    if ($LASTEXITCODE -ne 0) { throw "无法检查端口 $Port 的监听进程" }
    foreach ($line in $connections) {
        # A listening TCP row has a wildcard remote endpoint with port zero.
        if ($line -match "^\s*TCP\s+(?:127\.0\.0\.1|0\.0\.0\.0|\[::\]|\[::ffff:127\.0\.0\.1\]):$Port\s+(?:0\.0\.0\.0|\[::\]):0\s+\S+\s+(\d+)\s*$") {
            [int]$Matches[1]
        }
    }
}

function Test-ServerAlive {
    try {
        $resp = Invoke-WebRequest -Uri ($url + "api/state") -UseBasicParsing -TimeoutSec 2
        return $resp.StatusCode -eq 200
    } catch {
        return $false
    }
}

function Get-LatestWriteTime($inputs) {
    $latest = [datetime]::MinValue
    foreach ($item in $inputs) {
        if ($item.LastWriteTimeUtc -gt $latest) { $latest = $item.LastWriteTimeUtc }
    }
    return $latest
}

$metadata = cargo metadata --format-version 1 --no-deps
if ($LASTEXITCODE -ne 0) { throw "无法读取 Cargo 工作区配置 (exit $LASTEXITCODE)" }
$cargoWorkspace = $metadata | ConvertFrom-Json
$cargoTarget = [IO.Path]::GetFullPath($cargoWorkspace.target_directory).TrimEnd('\')
$ownedTargets = @($localTarget)
if ($cargoTarget.StartsWith("$workspace\", [StringComparison]::OrdinalIgnoreCase)) {
    $ownedTargets += $cargoTarget
}

function Get-WorkspaceListener {
    $owners = @(Get-PortOwners | Sort-Object -Unique)
    if ($owners.Count -eq 0) { return }
    if ($owners.Count -eq 1) {
        $listener = Get-Process -Id $owners[0] -ErrorAction SilentlyContinue
        if ($listener.Path -ieq $launchExe) { return $listener }
        if ($listener.Path -and [IO.Path]::GetFileName($listener.Path) -ieq 'sim-web.exe') {
            foreach ($root in $ownedTargets) {
                if ($listener.Path.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase) -and
                    $listener.Path.Substring($root.Length + 1) -match '^(?:[^\\]+\\)?(?:debug|release)\\sim-web\.exe$') {
                    return $listener
                }
            }
        }
    }
    throw "端口 $Port 已被占用，无法确认监听者是此工作区的 sim-web（PID $($owners -join ', ')）"
}

function Stop-WorkspaceListener($listener) {
    if ($listener.HasExited) { return }
    $current = Get-WorkspaceListener
    if ($current -and $current.Id -eq $listener.Id -and $current.StartTime -eq $listener.StartTime) {
        Stop-Process -InputObject $listener -Force
        if (-not $listener.WaitForExit(5000)) { throw "端口 $Port 的 sim-web 未能及时退出" }
    }
}

$listener = Get-WorkspaceListener

# Check frontend inputs even if the HTTP endpoint already answers.
$frontend = Join-Path $workspace 'frontend'
$distIndex = Join-Path $frontend 'dist\index.html'
$frontendInputs = @(
    Get-Item -LiteralPath $frontend
    foreach ($item in Get-ChildItem -LiteralPath $frontend -Force) {
        if ($item.Name -in @('dist', 'node_modules')) { continue }
        $item
        if ($item.PSIsContainer) { Get-ChildItem -LiteralPath $item.FullName -Recurse -Force }
    }
)
$dist = Get-Item -LiteralPath $distIndex -ErrorAction SilentlyContinue
$buildFrontend = $Rebuild -or -not $dist -or $dist.LastWriteTimeUtc -lt (Get-LatestWriteTime $frontendInputs)
if ($buildFrontend) {
    Write-Host "[SocioSim] 构建前端工作台 (frontend/dist)..." -ForegroundColor Yellow
    Push-Location -LiteralPath $frontend
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "前端构建失败 (exit $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
    $dist = Get-Item -LiteralPath $distIndex
}

# Pick the newest current product for ordinary builds. When building, use Cargo's
# reported executable so custom target directories and target triples work.
$rustInputs = @(
    Get-Item -LiteralPath Cargo.toml,Cargo.lock,.cargo/config,.cargo/config.toml,rust-toolchain,rust-toolchain.toml -ErrorAction SilentlyContinue
    foreach ($package in $cargoWorkspace.packages) {
        $crate = Split-Path -Parent $package.manifest_path
        Get-Item -LiteralPath $package.manifest_path,(Join-Path $crate 'build.rs'),(Join-Path $crate 'src') -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath (Join-Path $crate 'src') -Recurse -Force -ErrorAction SilentlyContinue
    }
)
$latestRust = Get-LatestWriteTime $rustInputs
$exe = $null
if (-not $Rebuild -and $cargoTarget -in $ownedTargets -and -not $env:CARGO_BUILD_TARGET -and
    -not (Test-Path .cargo/config) -and -not (Test-Path .cargo/config.toml)) {
    $exe = Get-Item -LiteralPath (Join-Path $cargoTarget 'debug\sim-web.exe'),(Join-Path $cargoTarget 'release\sim-web.exe') -ErrorAction SilentlyContinue |
        Where-Object { -not $_.PSIsContainer -and $_.LastWriteTimeUtc -ge $latestRust } |
        Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
}

if (-not $exe) {
    # Older launchers run directly from Cargo's cache, which Windows locks while in use.
    if ($listener -and $listener.Path -ine $launchExe -and
        ($Rebuild -or $Restart -or (Get-Item -LiteralPath $listener.Path).LastWriteTimeUtc -lt $latestRust)) {
        Stop-WorkspaceListener $listener
        $listener = $null
    }
    Import-MsvcEnv
    Write-Host "[SocioSim] 编译 Rust 仿真与 Web 服务 (sim-web)..." -ForegroundColor Yellow
    $build = cargo build -p sim-web --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw "Rust 编译失败 (exit $LASTEXITCODE)" }
    $artifact = $build | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'sim-web' -and $_.executable
    } | Select-Object -Last 1
    if (-not $artifact) { throw "Cargo 未报告 sim-web 可执行文件" }
    $exe = Get-Item -LiteralPath $artifact.executable
}

if ($listener) {
    $started = $listener.StartTime.ToUniversalTime()
    $currentExe = Get-Item -LiteralPath $listener.Path
    $needsRestart = $Restart -or $Rebuild -or $buildFrontend -or
        $currentExe.LastWriteTimeUtc -ne $exe.LastWriteTimeUtc -or $started -lt $exe.LastWriteTimeUtc -or
        $started -lt $dist.LastWriteTimeUtc -or $started -lt $latestRust
    if (-not $needsRestart -and (Test-ServerAlive)) {
        Write-Host "[SocioSim] 检测到服务已在 $url 运行，直接打开界面..." -ForegroundColor Green
        if (-not $NoBrowser) { Start-Process $url }
        exit 0
    }
    Stop-WorkspaceListener $listener
}

if (Get-WorkspaceListener) { throw "端口 $Port 的 sim-web 正在由另一个启动器运行" }
# Keep each port's running executable separate from Cargo's writable products.
New-Item -ItemType Directory -Path $launchDir -Force | Out-Null
Copy-Item -LiteralPath $exe.FullName -Destination $launchExe -Force
Write-Host "[SocioSim] 启动引擎服务: $($exe.FullName) -> $url" -ForegroundColor Cyan
$proc = Start-Process -FilePath $launchExe -WorkingDirectory $workspace -NoNewWindow -PassThru
try {
    $ready = $false
    for ($i = 0; $i -lt 30; $i++) {
        if ($proc.HasExited) {
            throw "sim-web 提前退出 (exit $($proc.ExitCode))"
        }
        if ((Test-ServerAlive) -and ($proc.Id -in @(Get-PortOwners))) {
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
        Stop-Process -InputObject $proc -Force -ErrorAction SilentlyContinue
    }
}
