#Requires -Version 5.1
<#
  SocioSim Win11 控制台 —— 启停 / 状态遥测 / 实时日志 / 卸载
  用法：sociosim.cmd [open|start|stop|restart|status|logs|uninstall]
#>
param([ValidateSet('menu', 'open', 'start', 'stop', 'restart', 'status', 'logs', 'uninstall')][string]$Action = 'menu')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'fx.ps1')
try { $Host.UI.RawUI.WindowTitle = 'SocioSim // Control Deck' } catch {}

$CfgPath = Join-Path $PSScriptRoot 'config.json'
if (-not (Test-Path -LiteralPath $CfgPath)) { Ln "$Red未找到 config.json，请重新运行安装器。$R"; exit 1 }
$Cfg = Get-Content -LiteralPath $CfgPath -Raw -Encoding UTF8 | ConvertFrom-Json
$Url = "http://127.0.0.1:$($Cfg.port)/"

function Start-App {
    $p = Get-SocioSimProcess $PSScriptRoot
    if ($p) { return }
    $p = Start-SocioSimEngine $PSScriptRoot $Cfg
    if (-not (Wait-Http $Url 30)) { throw "服务无响应：$Url（见 runtime\sim-web.err.log）" }
}

function Stop-App {
    $p = Get-SocioSimProcess $PSScriptRoot
    if ($p) {
        Stop-SocioSimEngine $PSScriptRoot
        Ln "  $Amber■$R 引擎进程已停机 $Dim(PID $($p.Id))$R"
    }
}

function Show-Status {
    $p = Get-SocioSimProcess $PSScriptRoot
    $state = if ($p) { 'ONLINE' } else { 'OFFLINE' }
    $color = if ($p) { $Lime } else { $Amber }
    Ln
    Ln "  $Cyan┌─[ TELEMETRY ]──────────────────────────────────────────$R"
    Ln "  $Cyan│$R  STATUS     $color● $state$R"
    Ln "  $Cyan│$R  ENDPOINT   $White$Url$R"
    Ln "  $Cyan│$R  RUNTIME    $DimWin11 Native · sim-web.exe$R"
    if ($p) {
        $memMb = [Math]::Round($p.WorkingSet64 / 1MB, 1)
        $up = '{0:hh\:mm\:ss}' -f ((Get-Date) - $p.StartTime)
        Ln "  $Cyan│$R  PID / UP   $White$($p.Id)$R  $Dim($up)$R"
        Ln "  $Cyan│$R  MEMORY     $(Bar ([Math]::Min(1, $memMb / 1024.0)) 20) $White$memMb MB$R"
    }
    Ln "  $Cyan└────────────────────────────────────────────────────────$R"
}

function Show-Logs {
    $outLog = Join-Path $PSScriptRoot 'runtime\sim-web.out.log'
    $errLog = Join-Path $PSScriptRoot 'runtime\sim-web.err.log'
    Ln "  $Dim(Ctrl+C 返回)$R"
    if (Test-Path -LiteralPath $errLog) {
        $err = Get-Content -LiteralPath $errLog -Tail 20 -ErrorAction SilentlyContinue
        if ($err) { Ln "  $Amber── stderr ──$R"; $err | ForEach-Object { Ln "  $Red$_$R" } }
    }
    if (Test-Path -LiteralPath $outLog) {
        Ln "  $Cyan── stdout (live) ──$R"
        try { Get-Content -LiteralPath $outLog -Tail 40 -Wait } catch {}
    } else {
        Ln "  $Dim暂无日志文件。$R"
        Wait-AnyKey '按任意键返回'
    }
}

function Uninstall-App {
    Ln
    Ln "  $Red▓▓ DECOMMISSION PROTOCOL ▓▓$R  即将移除 SocioSim 引擎、快捷方式与卸载注册项。"
    Out "  $Amber确认卸载？[y/N] $R"; if ((Read-Host) -notmatch '^[yY]') { return }
    Out "  $Amber同时清除本地模拟数据目录 (data/)？[y/N] $R"; $wipeData = (Read-Host) -match '^[yY]'

    Stop-SocioSimEngine $PSScriptRoot
    Remove-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath('Programs')) 'SocioSim') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath('Desktop')) 'SocioSim 工作台.lnk') -Force -ErrorAction SilentlyContinue
    Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SocioSim' -Recurse -Force -ErrorAction SilentlyContinue

    if ($wipeData) {
        Start-Process cmd.exe -ArgumentList "/c timeout /t 2 >nul & rmdir /s /q `"$PSScriptRoot`"" -WindowStyle Hidden
        Ln "  $Lime✔ SocioSim 及数据目录已彻底移除。$R"
    } else {
        foreach ($sub in 'bin', 'www', 'runtime') {
            Remove-Item -LiteralPath (Join-Path $PSScriptRoot $sub) -Recurse -Force -ErrorAction SilentlyContinue
        }
        $cleanCmd = "timeout /t 2 >nul & del /f /q `"$PSScriptRoot\*.ps1`" `"$PSScriptRoot\*.cmd`" `"$PSScriptRoot\*.json`""
        Start-Process cmd.exe -ArgumentList "/c $cleanCmd" -WindowStyle Hidden
        Ln "  $Lime✔ SocioSim 已卸载；模拟数据保留在 $PSScriptRoot\data$R"
    }
    Wait-AnyKey
    exit 0
}

function Show-Menu {
    while ($true) {
        Clear-Host
        Ln
        foreach ($l in $script:Logo) { Ln ("  " + (Paint-Gradient $l)) }
        Ln "  $Dim$('─' * 59)$R"
        Ln "  $Cyan◢◤ CONTROL DECK$R  $Dim:: v$($Cfg.version) :: $Url$R"
        Show-Status
        Ln
        Ln "   $Cyan[1]$R 打开工作台   $Cyan[2]$R 启动   $Cyan[3]$R 停止   $Cyan[4]$R 重启"
        Ln "   $Cyan[5]$R 实时日志     $Cyan[9]$R 卸载   $Cyan[0]$R 退出"
        Out "`n  $Magenta▸ $R"
        $k = (Read-Host).Trim()
        try {
            switch ($k) {
                '1' { Start-App; Start-Process $Url }
                '2' { Start-App }
                '3' { Stop-App }
                '4' { Stop-App; Start-App }
                '5' { Show-Logs }
                '9' { Uninstall-App }
                '0' { return }
            }
        } catch { Ln "  $Red✖ $($_.Exception.Message)$R"; Wait-AnyKey '按任意键继续' }
    }
}

try {
    switch ($Action) {
        'menu'      { Show-Menu }
        'open'      { Start-App; Start-Process $Url }
        'start'     { Start-App; Ln "  $Lime✔ ONLINE$R $Url" }
        'stop'      { Stop-App }
        'restart'   { Stop-App; Start-App }
        'status'    { Show-Status }
        'logs'      { Show-Logs }
        'uninstall' { Uninstall-App }
    }
} catch {
    Show-Aborted $_.Exception.Message $null
    if ($Action -eq 'open') {
        Add-Type -AssemblyName PresentationFramework
        [void][System.Windows.MessageBox]::Show("SocioSim 启动失败：$($_.Exception.Message)", 'SocioSim')
    }
    exit 1
}
