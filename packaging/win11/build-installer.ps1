#Requires -Version 5.1
<#
  SocioSim Win11 原生安装包构建脚本（零 Docker 依赖，直接在本机运行）
  流程：编译前端 + 极小化编译 sim-web.exe → Win11 原生 tar.exe 压成 .tar.xz → IExpress 打成单文件 exe

  用法：
    .\packaging\win11\build-installer.ps1                           # 标准单文件版（内置 tar.xz）
    .\packaging\win11\build-installer.ps1 -SkipCompile              # 复用已有编译产物，仅重新打包
    .\packaging\win11\build-installer.ps1 -Thin -PayloadUrl <URL>   # 超薄在线版（exe < 80KB，载荷在线拉取）
#>
param(
    [string]$NpmRegistry = 'https://registry.npmmirror.com',
    [string]$CargoMirror = 'sparse+https://rsproxy.cn/index/',
    [switch]$OfficialMirrors,
    [switch]$SkipCompile,
    [switch]$Thin,
    [string]$PayloadUrl = '',
    [string[]]$PayloadMirrors = @()
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root        = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Out         = Join-Path $PSScriptRoot 'out'
$PayloadTree = Join-Path $Out 'payload_tree'
$Stage       = Join-Path $Out 'stage'
$PayloadName = 'sociosim-payload.tar.xz'
$PayloadFile = Join-Path $Out $PayloadName

if ($Thin -and -not $PayloadUrl) { throw '超薄模式 (-Thin) 需要指定 -PayloadUrl <载荷直链>' }

$Version = ([regex]::Match((Get-Content (Join-Path $Root 'Cargo.toml') -Raw), '(?ms)\[workspace\.package\].*?version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $Version) { throw '无法从 Cargo.toml 读取版本号' }
Write-Host "== SocioSim Win11 Native Installer Build v$Version ==" -ForegroundColor Cyan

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
            $k = $line.Substring(0, $idx)
            if ($k -ieq 'PSModulePath') { continue }
            [System.Environment]::SetEnvironmentVariable($k, $line.Substring($idx + 1), 'Process')
        }
    }
    $env:VSLANG = '1033'
}

function Get-Sha256Hex([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $fs = [System.IO.File]::OpenRead($Path)
    try {
        return ([System.BitConverter]::ToString($sha.ComputeHash($fs)) -replace '-', '').ToLowerInvariant()
    } finally {
        $fs.Dispose()
        $sha.Dispose()
    }
}

# 1) 编译前端与 Rust 引擎（默认走国内镜像 + 极致瘦身编译参数）
if (-not $SkipCompile) {
    Import-MsvcEnv
    $env:VSLANG = '1033'  # 避免中文 MSVC 输出 GBK 导致构建依赖报错
    $frontendDir = Join-Path $Root 'frontend'
    Write-Host '[1/4] 构建前端 (Vite)...' -ForegroundColor Cyan
    Push-Location $frontendDir
    try {
        if (-not (Test-Path 'node_modules')) {
            if ($OfficialMirrors) { & npm ci --no-audit --no-fund }
            else { & npm ci --registry=$NpmRegistry --no-audit --no-fund }
            if ($LASTEXITCODE -ne 0) { throw "npm ci 失败 ($LASTEXITCODE)" }
        }
        & npm run build
        if ($LASTEXITCODE -ne 0) { throw "npm run build 失败 ($LASTEXITCODE)" }
    } finally { Pop-Location }

    Write-Host '[2/4] 编译引擎 (sim-web · dist + strip + opt-level=s)...' -ForegroundColor Cyan
    $env:CARGO_PROFILE_DIST_STRIP     = 'symbols'
    $env:CARGO_PROFILE_DIST_OPT_LEVEL = 's'
    $env:CARGO_PROFILE_DIST_PANIC     = 'abort'
    $env:CARGO_PROFILE_DIST_DEBUG     = '0'

    $cargoArgs = @('build', '--locked', '--profile', 'dist', '-p', 'sim-web')
    $mirrorCfg = $null
    if (-not $OfficialMirrors -and $CargoMirror) {
        New-Item -ItemType Directory $Out -Force | Out-Null
        $mirrorCfg = Join-Path $Out 'cargo-mirror.toml'
        $toml = "[source.crates-io]`nreplace-with = `"cn`"`n`n[source.cn]`nregistry = `"$CargoMirror`"`n"
        [IO.File]::WriteAllText($mirrorCfg, $toml, (New-Object Text.UTF8Encoding $false))
        $cargoArgs += @('--config', $mirrorCfg)
    }
    Push-Location $Root
    try {
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo build 失败 ($LASTEXITCODE)" }
    } finally {
        Pop-Location
        if ($mirrorCfg) { Remove-Item -LiteralPath $mirrorCfg -Force -ErrorAction SilentlyContinue }
    }
}

# 定位编译产物（只取二进制和前端 dist，绝不混入源码/设计稿）
$distExe    = Join-Path $Root 'target\dist\sim-web.exe'
$releaseExe = Join-Path $Root 'target\release\sim-web.exe'
$simWebExe  = if (Test-Path $distExe) { $distExe } elseif (Test-Path $releaseExe) { $releaseExe } else { throw '未找到 sim-web.exe，请先不带 -SkipCompile 运行一次' }
$wwwDir     = Join-Path $Root 'frontend\dist'
if (-not (Test-Path (Join-Path $wwwDir 'index.html'))) { throw '未找到 frontend\dist\index.html' }

# 2) 用 Win11 原生 tar.exe (liblzma) 压出极小 .tar.xz 载荷
Write-Host '[3/4] 压缩核心载荷 (tar.xz level 9)...' -ForegroundColor Cyan
Remove-Item $PayloadTree -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory (Join-Path $PayloadTree 'bin'), (Join-Path $PayloadTree 'www') -Force | Out-Null
Copy-Item -LiteralPath $simWebExe -Destination (Join-Path $PayloadTree 'bin\sim-web.exe') -Force
Copy-Item -Path (Join-Path $wwwDir '*') -Destination (Join-Path $PayloadTree 'www') -Recurse -Force

New-Item -ItemType Directory $Out -Force | Out-Null
Remove-Item $PayloadFile -Force -ErrorAction SilentlyContinue
& tar.exe --xz --options 'xz:compression-level=9' -cf $PayloadFile -C $PayloadTree .
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $PayloadFile)) { throw "tar.exe 压缩失败 ($LASTEXITCODE)" }

$sha256 = Get-Sha256Hex $PayloadFile
$payloadBytes = (Get-Item $PayloadFile).Length
Write-Host ("      sim-web.exe: {0:N2} MB -> tar.xz: {1:N2} MB" -f ((Get-Item $simWebExe).Length / 1MB), ($payloadBytes / 1MB)) -ForegroundColor DarkGray

# 3) 组装扁平 stage（IExpress 不支持子目录）
Write-Host '[4/4] 封装单文件安装包 (Native SFX EXE + ZIP)...' -ForegroundColor Cyan
Remove-Item $Stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $Stage -Force | Out-Null

$bom   = New-Object Text.UTF8Encoding $true
$noBom = New-Object Text.UTF8Encoding $false
Get-ChildItem (Join-Path $PSScriptRoot 'installer') -File | ForEach-Object {
    $text = (Get-Content -LiteralPath $_.FullName -Raw -Encoding UTF8) -replace "`r?`n", "`r`n"
    $dst = Join-Path $Stage $_.Name
    if ($_.Extension -eq '.ps1') { [IO.File]::WriteAllText($dst, $text, $bom) }
    else { [IO.File]::WriteAllText($dst, $text, $noBom) }
}
if (-not $Thin) {
    Copy-Item -LiteralPath $PayloadFile -Destination (Join-Path $Stage $PayloadName) -Force
}

$manifestObj = [ordered]@{
    name           = 'SocioSim Workbench'
    version        = $Version
    mode           = $(if ($Thin) { 'thin-online' } else { 'standalone' })
    payload        = $PayloadName
    payloadSha256  = $sha256
    payloadBytes   = $payloadBytes
    payloadUrl     = $PayloadUrl
    payloadMirrors = $PayloadMirrors
    builtAt        = (Get-Date).ToString('s')
}
[IO.File]::WriteAllText((Join-Path $Stage 'manifest.json'), ($manifestObj | ConvertTo-Json -Depth 4), $noBom)

# 4) 用 Win11 内置 .NET Framework csc.exe 编译零依赖 64 位单文件自解压 exe
#    直接把 stage 里的文件作为 /resource 嵌入，避免二次压缩且支持透传命令行参数
$suffix = if ($Thin) { '-Thin' } else { '' }
$Exe = Join-Path $Out "SocioSim-Setup-$Version$suffix.exe"
$csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path $csc)) { throw "未找到系统内置编译器：$csc" }

$stubCs = Join-Path $Out 'stub.cs'
$stubCode = @"
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;

[assembly: AssemblyTitle("SocioSim $Version Win11 Installer")]
[assembly: AssemblyProduct("SocioSim Workbench")]
[assembly: AssemblyVersion("$Version.0")]

static class Bootloader {
    static int Main(string[] args) {
        string stage = Path.Combine(Path.GetTempPath(), "SocioSim-Setup-" + Guid.NewGuid().ToString("N").Substring(0, 8));
        Directory.CreateDirectory(stage);
        var asm = Assembly.GetExecutingAssembly();
        foreach (var name in asm.GetManifestResourceNames()) {
            using (var src = asm.GetManifestResourceStream(name))
            using (var dst = File.Create(Path.Combine(stage, name))) {
                src.CopyTo(dst);
            }
        }
        string script = Path.Combine(stage, "install.ps1");
        string extra = args.Length > 0 ? " " + string.Join(" ", Array.ConvertAll(args, a => a.Contains(" ") ? "\"" + a + "\"" : a)) : "";
        string psArgs = "-NoLogo -NoProfile -ExecutionPolicy Bypass -File \"" + script + "\"" + extra;
        try {
            Process.Start(new ProcessStartInfo("wt.exe", "-w new --title \"SocioSim Installer\" powershell.exe " + psArgs) { UseShellExecute = true });
        } catch {
            Process.Start(new ProcessStartInfo("powershell.exe", psArgs) { UseShellExecute = true });
        }
        return 0;
    }
}
"@
[IO.File]::WriteAllText($stubCs, $stubCode, $noBom)

$cscArgs = @('/nologo', '/optimize+', '/platform:x64', '/target:winexe', "/out:$Exe")
foreach ($f in (Get-ChildItem $Stage -File)) {
    $cscArgs += "/resource:$($f.FullName),$($f.Name)"
}
$cscArgs += $stubCs

Remove-Item $Exe -Force -ErrorAction SilentlyContinue
& $csc @cscArgs
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Exe)) { throw "单文件 exe 编译失败 (csc exit $LASTEXITCODE)" }
Remove-Item $stubCs -Force -ErrorAction SilentlyContinue

# 5) 备用 zip
$Zip = Join-Path $Out "SocioSim-Setup-$Version$suffix.zip"
Remove-Item $Zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $Zip -CompressionLevel Optimal

Write-Host ''
foreach ($f in @($Exe, $Zip, $PayloadFile) | Where-Object { Test-Path $_ }) {
    Write-Host ("  {0,-42} {1,8:N2} MB" -f (Split-Path $f -Leaf), ((Get-Item $f).Length / 1MB)) -ForegroundColor Green
}
if ($Thin) {
    Write-Host "`n  [提示] 超薄模式：请将 $PayloadName 上传到 $PayloadUrl，然后仅分发 exe/zip 即可。" -ForegroundColor Cyan
}
