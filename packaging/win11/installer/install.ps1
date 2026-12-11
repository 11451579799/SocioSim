#Requires -Version 5.1
<#
  SocioSim · Windows 11 原生测试版安装器（零 Docker 依赖）
  流程：系统侦察 → VC++运行库按需在线获取 → 载荷校验/解包 → 节点注册 → 点火上线
#>
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'SocioSim'),
    [int]$Port = 8787,
    [string]$PayloadUrl = '',     # 覆盖 manifest 中的在线载荷地址（超薄模式可用）
    [string]$VcRedistUrl = '',    # 自定义 VC++ 运行库镜像地址
    [switch]$NoFx
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $Here 'fx.ps1')
if ($NoFx) { $script:FxOn = $false }
try { $Host.UI.RawUI.WindowTitle = 'SocioSim // Deployment Console' } catch {}

$Manifest = Get-Content -LiteralPath (Join-Path $Here 'manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$Version  = $Manifest.version
$LogFile  = Join-Path $env:TEMP ('sociosim-install-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date))
New-Item -ItemType File -Path $LogFile -Force | Out-Null
function Log([string]$m) { Add-Content -LiteralPath $LogFile -Value ('[{0:HH:mm:ss}] {1}' -f (Get-Date), $m) -Encoding UTF8 }

# 中国大陆可直连的 VC++ 2015-2022 (x64) 候选源
$VcMirrors = @(
    @{ Name = 'MS CDN (aka.ms)'; Url = 'https://aka.ms/vs/17/release/vc_redist.x64.exe' }
    @{ Name = 'MS VisualStudio'; Url = 'https://download.visualstudio.microsoft.com/download/pr/vc_redist.x64.exe' }
)
# 在线载荷（若为 GitHub 链接）中国大陆加速代理候选
$GhProxies = @(
    @{ Name = 'gh-proxy.com'; Prefix = 'https://gh-proxy.com/' }
    @{ Name = 'ghfast.top';   Prefix = 'https://ghfast.top/' }
    @{ Name = 'ghproxy.net';  Prefix = 'https://ghproxy.net/' }
    @{ Name = '直连源站';     Prefix = '' }
)

# 镜像测速雷达（继承自上版，适用于任意候选 URL 列表）
function Invoke-MirrorRadar($Candidates) {
    $rows = @()
    foreach ($c in $Candidates) {
        $hostName = try { ([Uri]$c.Url).Host } catch { $c.Url }
        Out ("     $Dim◌ {0,-15} {1,-32} scanning…$R" -f $c.Name, $hostName)
        $ms = Probe-Url $c.Url 3000
        $rows += [pscustomobject]@{ Name = $c.Name; Host = $hostName; Url = $c.Url; Ms = $ms }
        Out "`r$E[2K"
        if ($ms -ge 0) {
            $q = [Math]::Max(0.05, 1 - [Math]::Min($ms, 3000) / 3000.0)
            Ln ("     $Lime◉$R {0,-15} $Dim{1,-32}$R $(Bar $q 16) $White{2,5} ms$R" -f $c.Name, $hostName, $ms)
        } else {
            Ln ("     $Red◎$R {0,-15} $Dim{1,-32}$R $(Bar 0 16) $Red  OFFLINE$R" -f $c.Name, $hostName)
        }
    }
    @($rows | Where-Object { $_.Ms -ge 0 } | Sort-Object Ms) + @($rows | Where-Object { $_.Ms -lt 0 })
}

# ─────────────────────────────────────────────────────────────────────────────
function Invoke-Recon {
    Phase 1 '系统侦察' 'SYSTEM RECON'
    $os = Get-CimInstance Win32_OperatingSystem
    $build = [int]$os.BuildNumber
    if ($build -lt 22000) { throw "需要 Windows 11（build ≥ 22000），当前 build $build" }
    Report '操作系统' ("{0} · build {1}" -f ($os.Caption -replace 'Microsoft ', ''), $build) 'ok'
    if (-not [Environment]::Is64BitOperatingSystem) { throw '需要 64 位系统' }
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    Report '处理器' ("{0} 核 / {1} 线程" -f $cpu.NumberOfCores, $cpu.NumberOfLogicalProcessors) 'ok'
    $ramGb = [Math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
    Report '内存' "$ramGb GB" $(if ($ramGb -ge 8) { 'ok' } else { 'warn' })
    $free = [Math]::Round((Get-PSDrive -Name ($env:SystemDrive.TrimEnd(':'))).Free / 1GB, 1)
    Report '系统盘剩余' "$free GB" $(if ($free -ge 1) { 'ok' } else { 'warn' })
    $tar = Get-Command tar.exe -ErrorAction SilentlyContinue
    if (-not $tar) { throw '未找到 Win11 原生 tar.exe' }
    Report '原生解包引擎' 'Win11 bsdtar (liblzma)' 'ok'
}

function Test-VcRedistInstalled {
    $reg = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue
    $dll = Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vcruntime140_1.dll')
    return (($reg -and $reg.Installed -eq 1) -and $dll)
}

function Invoke-RuntimeUplink {
    Phase 2 '运行库链路' 'NATIVE RUNTIME UPLINK'
    if (Test-VcRedistInstalled) {
        $reg = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue
        $ver = if ($reg.Version) { $reg.Version } else { '14.x' }
        Report 'VC++ 2015-2022 x64' "ONLINE ($ver)" 'ok'
        return
    }
    Report 'VC++ 2015-2022 x64' 'NOT FOUND · 触发在线补齐' 'warn'

    # 优先尝试 winget（国内直连）或镜像测速直下
    $list = @()
    if ($VcRedistUrl) { $list += @{ Name = '自定义镜像'; Url = $VcRedistUrl } }
    $list += $VcMirrors
    Ln "     $Cyan▸ 探测 VC++ 运行库节点$R"
    $ranked = Invoke-MirrorRadar $list

    $dst = Join-Path $env:TEMP 'vc_redist.x64.exe'
    $ok = $false
    foreach ($m in $ranked) {
        if (Receive-File $m.Url $dst "VC++ Runtime ⇐ $($m.Name)") { $ok = $true; break }
    }
    if ($ok) {
        Ln "     $Cyan▸ 静默安装 VC++ 运行库（可能需要 UAC 授权）…$R"
        $p = Start-Process -FilePath $dst -ArgumentList '/install /quiet /norestart' -Verb RunAs -Wait -PassThru
        Remove-Item -LiteralPath $dst -Force -ErrorAction SilentlyContinue
        if ($p.ExitCode -notin 0, 1638, 3010) { throw "VC++ 运行库安装失败 (exit $($p.ExitCode))" }
        Report 'VC++ 2015-2022 x64' 'INSTALLED' 'ok'
    } elseif (Get-Command winget.exe -ErrorAction SilentlyContinue) {
        $code = Invoke-Hyper 'winget · Microsoft.VCRedist.2015+.x64' 'winget.exe' `
            'install -e --id Microsoft.VCRedist.2015+.x64 --accept-package-agreements --accept-source-agreements --disable-interactivity' $LogFile
        if ($code -ne 0) { throw "winget 安装 VC++ 运行库失败 (exit $code)" }
        Report 'VC++ 2015-2022 x64' 'INSTALLED (winget)' 'ok'
    } else {
        throw '无法在线获取 VC++ 运行库，请手动安装 Microsoft VC++ 2015-2022 Redistributable (x64) 后重试'
    }
}

function Resolve-PayloadArchive {
    $local = Join-Path $Here $Manifest.payload
    if (Test-Path -LiteralPath $local) {
        Report '载荷来源' '内置压缩载荷 (LOCAL)' 'ok'
        return $local
    }
    $url = if ($PayloadUrl) { $PayloadUrl } elseif ($Manifest.PSObject.Properties['payloadUrl']) { $Manifest.payloadUrl } else { '' }
    if (-not $url) { throw "缺少载荷文件 $($Manifest.payload)，且未配置在线地址" }

    Ln "     $Cyan▸ 在线载荷镜像测速$R"
    $cands = @()
    if ($url -match '^https://github\.com/') {
        foreach ($g in $GhProxies) { $cands += @{ Name = $g.Name; Url = ($g.Prefix + $url) } }
    } else {
        $cands += @{ Name = '主节点'; Url = $url }
    }
    if ($Manifest.PSObject.Properties['payloadMirrors'] -and $Manifest.payloadMirrors) {
        foreach ($extra in $Manifest.payloadMirrors) { $cands += @{ Name = '备用镜像'; Url = $extra } }
    }
    $ranked = Invoke-MirrorRadar $cands
    $dst = Join-Path $env:TEMP $Manifest.payload
    foreach ($m in $ranked) {
        if (Receive-File $m.Url $dst "拉取载荷 ⇐ $($m.Name)") { return $dst }
        Ln "     $Amber↻ 节点失效，切换下一节点…$R"
    }
    throw '所有在线载荷节点均拉取失败，可用 -PayloadUrl <直链> 手动指定'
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

function Invoke-Payload {
    Phase 3 '载荷解密与解包' 'PAYLOAD DECRYPT & UNPACK'
    $archive = Resolve-PayloadArchive
    $hash = Get-Sha256Hex $archive
    Show-HashLock 'SHA-256' $hash
    if ($Manifest.payloadSha256 -and $hash -ne $Manifest.payloadSha256.ToLower()) {
        throw "载荷 SHA-256 校验不匹配：$hash"
    }
    Report 'SHA-256' ($hash.Substring(0, 16) + '…' + $hash.Substring(56)) 'ok'

    # 若旧实例正在运行，先优雅停机，避免覆盖 sim-web.exe 锁文件
    Stop-SocioSimEngine $InstallDir
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Remove-Item -LiteralPath (Join-Path $InstallDir 'www') -Recurse -Force -ErrorAction SilentlyContinue

    $code = Invoke-Hyper '解包核心载荷 (tar.xz)' 'tar.exe' "-xJf `"$archive`" -C `"$InstallDir`"" $LogFile
    if ($code -ne 0) { throw "载荷解包失败 (exit $code)" }
    if (-not (Test-Path -LiteralPath (Join-Path $InstallDir 'bin\sim-web.exe'))) { throw '载荷异常：未找到 bin\sim-web.exe' }
    Report '部署目录' $InstallDir 'ok'
}

function Invoke-Deploy {
    Phase 4 '节点注册' 'NEURAL SHELL REGISTRATION'
    foreach ($f in 'fx.ps1', 'sociosim.ps1', 'sociosim.cmd', 'manifest.json') {
        Copy-Item -LiteralPath (Join-Path $Here $f) -Destination (Join-Path $InstallDir $f) -Force
    }
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $mgr = Join-Path $InstallDir 'sociosim.ps1'
    $ws = New-Object -ComObject WScript.Shell
    $menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'SocioSim'
    New-Item -ItemType Directory -Path $menu -Force | Out-Null
    $links = @(
        @{ Path = (Join-Path $menu 'SocioSim 工作台.lnk'); Args = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$mgr`" open"; Icon = 'imageres.dll,-1027' }
        @{ Path = (Join-Path $menu 'SocioSim 控制台.lnk'); Args = "-NoProfile -ExecutionPolicy Bypass -File `"$mgr`""; Icon = 'imageres.dll,-5323' }
        @{ Path = (Join-Path $menu '卸载 SocioSim.lnk'); Args = "-NoProfile -ExecutionPolicy Bypass -File `"$mgr`" uninstall"; Icon = 'imageres.dll,-5305' }
        @{ Path = (Join-Path ([Environment]::GetFolderPath('Desktop')) 'SocioSim 工作台.lnk'); Args = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$mgr`" open"; Icon = 'imageres.dll,-1027' }
    )
    foreach ($l in $links) {
        $s = $ws.CreateShortcut($l.Path)
        $s.TargetPath = $ps; $s.Arguments = $l.Args; $s.WorkingDirectory = $InstallDir
        $s.IconLocation = "$env:SystemRoot\System32\$($l.Icon)"; $s.Save()
    }
    Report '快捷方式' '开始菜单 + 桌面' 'ok'

    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SocioSim'
    New-Item -Path $key -Force | Out-Null
    $kb = [int]((Get-ChildItem -LiteralPath $InstallDir -Recurse -File | Measure-Object Length -Sum).Sum / 1KB)
    $props = @{
        DisplayName     = 'SocioSim Workbench (Win11 测试版)'
        DisplayVersion  = $Version
        Publisher       = 'SocioSim Lab'
        InstallLocation = $InstallDir
        DisplayIcon     = "$env:SystemRoot\System32\imageres.dll,-1027"
        UninstallString = "`"$ps`" -NoProfile -ExecutionPolicy Bypass -File `"$mgr`" uninstall"
    }
    foreach ($k in $props.Keys) { New-ItemProperty -Path $key -Name $k -Value $props[$k] -PropertyType String -Force | Out-Null }
    foreach ($k in 'NoModify', 'NoRepair') { New-ItemProperty -Path $key -Name $k -Value 1 -PropertyType DWord -Force | Out-Null }
    New-ItemProperty -Path $key -Name EstimatedSize -Value $kb -PropertyType DWord -Force | Out-Null
    Report '程序与功能' '已注册卸载入口' 'ok'
}

function Invoke-Ignition {
    Phase 5 '点火' 'IGNITION SEQUENCE'
    $p = $Port
    while (-not (Test-PortFree $p)) { Report "端口 $p" '已被占用，自动顺延' 'warn'; $p++ }
    $script:Cfg = [ordered]@{
        version     = $Version
        port        = $p
        installDir  = $InstallDir
        installedAt = (Get-Date).ToString('s')
    }
    $script:Cfg | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $InstallDir 'config.json') -Encoding UTF8

    $proc = Start-SocioSimEngine $InstallDir ([pscustomobject]$script:Cfg)
    Report '引擎进程' "sim-web.exe · PID $($proc.Id)" 'ok'

    $script:Url = "http://127.0.0.1:$p/"
    if (-not (Wait-Http $script:Url 30)) {
        throw "服务未在 30 秒内响应：$($script:Url)（日志见 $InstallDir\runtime\sim-web.err.log）"
    }
    Report '工作台链路' $script:Url 'ok'
}

function Show-Finale {
    Show-Hyperspace
    Ln
    $w = Win-Width; $pad = ' ' * [Math]::Max(2, [int](($w - 48) / 2))
    foreach ($l in $script:OnlineArt) { Ln ($pad + (Paint-Gradient $l)); Nap 38 }
    Ln
    $box = @(
        ('ACCESS POINT  :: ' + $script:Url),
        ('ENGINE MODE   :: Win11 Native (Zero Docker)'),
        ('DATA LAKE     :: ' + (Join-Path $InstallDir 'data\lake')),
        ('CONTROL DECK  :: ' + (Join-Path $InstallDir 'sociosim.cmd'))
    )
    $bw = ($box | Measure-Object Length -Maximum).Maximum + 4
    Ln "  $Cyan╭$('─' * $bw)╮$R"
    foreach ($b in $box) { Ln ("  $Cyan│$R  $White" + $b.PadRight($bw - 2) + "$Cyan│$R") }
    Ln "  $Cyan╰$('─' * $bw)╯$R"
    Ln
    Ln "  $Dim开始菜单 / 桌面 → $R「SocioSim 工作台」$Dim 随时唤醒；「SocioSim 控制台」管理启停、日志与卸载。$R"
    Ln "  $Dim安装日志：$LogFile$R"
}

# ═════════════════════════════════════════════════════════════════════════════
$exitCode = 0
try {
    Show-Intro "NEURAL ECONOMY SIMULATION ENGINE  ::  WIN11 DEPLOYMENT CONSOLE  v$Version"
    Show-Banner $Version
    Out "  $Dim> boot sequence "; foreach ($k in 1..24) { Out "$(Grad ($k / 24.0))▮"; Nap 14 }; Ln "$R $Lime READY$R"
    Log "SocioSim Win11 installer v$Version · dir=$InstallDir"
    Invoke-Recon
    Invoke-RuntimeUplink
    Invoke-Payload
    Invoke-Deploy
    Invoke-Ignition
    Show-Finale
    Start-Process $script:Url
} catch {
    $exitCode = 1
    Log "ABORT: $_`n$($_.ScriptStackTrace)"
    Show-Aborted "$($_.Exception.Message)" $LogFile
} finally {
    Wait-AnyKey
    if ($Here -like (Join-Path $env:TEMP 'SocioSim-Setup-*')) {
        Set-Location $env:TEMP
        Remove-Item -LiteralPath $Here -Recurse -Force -ErrorAction SilentlyContinue
    }
}
exit $exitCode
