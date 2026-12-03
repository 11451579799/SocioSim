# ═════════════════════════════════════════════════════════════════════════════
#  fx.ps1 — SocioSim Win11 终端科幻特效与底层辅助库（安装器 / 控制台共用）
#  兼容 PowerShell 5.1+；依托 Windows 11 终端原生 24-bit VT 转义序列
# ═════════════════════════════════════════════════════════════════════════════
$script:E    = [char]27
$script:R    = "$([char]27)[0m"
$script:FxOn = $true
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {}
try { if ([Console]::IsOutputRedirected) { $script:FxOn = $false } } catch {}

function C([int]$r, [int]$g, [int]$b) { "$E[38;2;${r};${g};${b}m" }
function Out([string]$s) { [Console]::Write($s) }
function Ln([string]$s = '') { [Console]::WriteLine($s) }
function Hide-Cursor { if ($script:FxOn) { Out "$E[?25l" } }
function Show-Cursor { if ($script:FxOn) { Out "$E[?25h" } }
function Nap([int]$ms) { if ($script:FxOn) { Start-Sleep -Milliseconds $ms } }

$script:Cyan    = C 0 240 255
$script:Magenta = C 255 60 210
$script:Lime    = C 120 255 140
$script:Amber   = C 255 190 60
$script:Red     = C 255 70 90
$script:Dim     = C 90 100 130
$script:White   = C 235 245 255

function Win-Width  { try { [Math]::Max(60, [Console]::WindowWidth - 1) } catch { 100 } }
function Win-Height { try { [Math]::Max(20, [Console]::WindowHeight) }    catch { 30 } }

# 显示宽度（CJK 宽字符记 2 列）
function DW([string]$s) {
    $n = 0
    foreach ($ch in $s.ToCharArray()) { if ([int]$ch -ge 0x2E80) { $n += 2 } else { $n += 1 } }
    $n
}

# 青 → 品红 24-bit 霓虹渐变
function Grad([double]$t) {
    if ($t -lt 0) { $t = 0 }; if ($t -gt 1) { $t = 1 }
    C ([int](0 + 255 * $t)) ([int](240 - 180 * $t)) ([int](255 - 45 * $t))
}

function Paint-Gradient([string]$line, [int]$offset = 0, [int]$span = 0) {
    if ($span -le 0) { $span = [Math]::Max(1, $line.Length) }
    $sb = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $line.Length; $i++) {
        $ch = $line[$i]
        if ($ch -eq ' ') { [void]$sb.Append(' ') }
        else { [void]$sb.Append((Grad (($i + $offset) / $span))).Append($ch) }
    }
    [void]$sb.Append($R)
    $sb.ToString()
}

$script:Logo = @(
    '███████╗ ██████╗  ██████╗██╗ ██████╗ ███████╗██╗███╗   ███╗'
    '██╔════╝██╔═══██╗██╔════╝██║██╔═══██╗██╔════╝██║████╗ ████║'
    '███████╗██║   ██║██║     ██║██║   ██║███████╗██║██╔████╔██║'
    '╚════██║██║   ██║██║     ██║██║   ██║╚════██║██║██║╚██╔╝██║'
    '███████║╚██████╔╝╚██████╗██║╚██████╔╝███████║██║██║ ╚═╝ ██║'
    '╚══════╝ ╚═════╝  ╚═════╝╚═╝ ╚═════╝ ╚══════╝╚═╝╚═╝     ╚═╝'
)
$script:OnlineArt = @(
    ' ██████╗ ███╗   ██╗██╗     ██╗███╗   ██╗███████╗'
    '██╔═══██╗████╗  ██║██║     ██║████╗  ██║██╔════╝'
    '██║   ██║██╔██╗ ██║██║     ██║██╔██╗ ██║█████╗  '
    '██║   ██║██║╚██╗██║██║     ██║██║╚██╗██║██╔══╝  '
    '╚██████╔╝██║ ╚████║███████╗██║██║ ╚████║███████╗'
    ' ╚═════╝ ╚═╝  ╚═══╝╚══════╝╚═╝╚═╝  ╚═══╝╚══════╝'
)

# ── 数字雨 ───────────────────────────────────────────────────────────────────
function Show-MatrixRain([int]$Frames = 38) {
    if (-not $script:FxOn) { return }
    $w = Win-Width; $h = [Math]::Min((Win-Height), 38)
    $glyphs = '01<>/\|=+*#$%&@ABCDEFXYZ{}[]:;'.ToCharArray()
    $drops = New-Object int[] ($w + 1)
    $speed = New-Object int[] ($w + 1)
    for ($x = 0; $x -le $w; $x++) {
        $drops[$x] = Get-Random -Minimum (-$h) -Maximum 0
        $speed[$x] = Get-Random -Minimum 1 -Maximum 3
    }
    $headC = C 220 255 230; $midC = C 40 230 110; $lowC = C 0 110 60
    for ($f = 0; $f -lt $Frames; $f++) {
        $sb = New-Object Text.StringBuilder
        for ($x = 0; $x -lt $w; $x += 2) {
            for ($s = 0; $s -lt $speed[$x]; $s++) {
                $y = $drops[$x]
                if ($y -ge 0 -and $y -lt $h) { [void]$sb.Append("$E[$($y + 1);$($x + 1)H$headC$($glyphs[(Get-Random -Maximum $glyphs.Length)])") }
                $y1 = $y - 1; if ($y1 -ge 0 -and $y1 -lt $h) { [void]$sb.Append("$E[$($y1 + 1);$($x + 1)H$midC$($glyphs[(Get-Random -Maximum $glyphs.Length)])") }
                $y5 = $y - 5; if ($y5 -ge 0 -and $y5 -lt $h) { [void]$sb.Append("$E[$($y5 + 1);$($x + 1)H$lowC$($glyphs[(Get-Random -Maximum $glyphs.Length)])") }
                $yz = $y - 11; if ($yz -ge 0 -and $yz -lt $h) { [void]$sb.Append("$E[$($yz + 1);$($x + 1)H ") }
                $drops[$x]++
                if ($drops[$x] - 12 -gt $h) { $drops[$x] = Get-Random -Minimum (-8) -Maximum 0 }
            }
        }
        Out $sb.ToString()
        Start-Sleep -Milliseconds 26
    }
}

# ── 乱码解码式 Logo 浮现 ─────────────────────────────────────────────────────
function Show-LogoDecode([int]$Top, [int]$Left, [string[]]$Art = $script:Logo, [int]$Steps = 16) {
    $noise = '#%&@$*+=<>/\|01░▒▓'.ToCharArray()
    $span = $Art[0].Length
    for ($k = 1; $k -le $Steps; $k++) {
        $p = $k / $Steps
        $sb = New-Object Text.StringBuilder
        for ($r = 0; $r -lt $Art.Count; $r++) {
            [void]$sb.Append("$E[$($Top + $r);$($Left)H")
            $line = $Art[$r]
            for ($i = 0; $i -lt $line.Length; $i++) {
                $ch = $line[$i]
                if ($ch -eq ' ') { [void]$sb.Append(' '); continue }
                if ((Get-Random -Maximum 1000) / 1000.0 -lt $p) { [void]$sb.Append((Grad ($i / $span))).Append($ch) }
                else { [void]$sb.Append($Dim).Append($noise[(Get-Random -Maximum $noise.Length)]) }
            }
        }
        [void]$sb.Append($R)
        Out $sb.ToString()
        Start-Sleep -Milliseconds 42
    }
}

function Type-Out([string]$Text, [string]$Color = $script:White, [int]$Delay = 7) {
    Out $Color
    if (-not $script:FxOn) { Out $Text }
    else { foreach ($ch in $Text.ToCharArray()) { Out $ch; Start-Sleep -Milliseconds $Delay } }
    Out $R
}

# ── 开场序列（备用屏幕，结束后回到主屏） ─────────────────────────────────────
function Show-Intro([string]$Subtitle) {
    if (-not $script:FxOn) { return }
    Out "$E[?1049h$E[2J"; Hide-Cursor
    try {
        Show-MatrixRain 36
        $w = Win-Width; $h = Win-Height
        $top = [Math]::Max(2, [int]($h / 2) - 5)
        $left = [Math]::Max(1, [int](($w - 59) / 2))
        for ($r = $top - 2; $r -le $top + 9; $r++) { Out "$E[$r;1H$E[2K" }
        Show-LogoDecode $top $left
        Out "$E[$($top + 7);$([Math]::Max(1, [int](($w - $Subtitle.Length) / 2)))H"
        Type-Out $Subtitle $script:Cyan 9
        Start-Sleep -Milliseconds 650
    } finally {
        Out "$E[?1049l"; Show-Cursor
    }
}

function Show-Banner([string]$Version) {
    Ln
    foreach ($l in $script:Logo) { Ln ("  " + (Paint-Gradient $l)) }
    Ln ("  $Dim" + ('─' * 59) + $R)
    Ln ("  $Cyan◢◤ NEURAL ECONOMY SIMULATION ENGINE$R  $Dim::  v$Version  ::  win11 native$R")
    Ln
}

# ── 阶段标题与状态行 ─────────────────────────────────────────────────────────
function Phase([int]$N, [string]$Title, [string]$Sub) {
    Ln
    $bar = '━' * [Math]::Max(10, (Win-Width) - 26)
    Ln ("  $Magenta◢◤ PHASE 0x{0:X2} $Dim$bar$R" -f $N)
    Out "     "; Type-Out $Title $script:White 4; Ln "  $Dim// $Sub$R"
}

function Report([string]$Label, [string]$Detail, [ValidateSet('ok', 'warn', 'fail', 'info')][string]$Kind = 'ok') {
    $tag = switch ($Kind) {
        'ok'   { "$Lime[  OK  ]" }
        'warn' { "$Amber[ WARN ]" }
        'fail' { "$Red[ FAIL ]" }
        default { "$Cyan[ INFO ]" }
    }
    $pad = [Math]::Max(2, 24 - (DW $Label))
    Ln ("     $Dim├─$R $Label $Dim$('·' * $pad)$R $White$Detail$R  $tag$R")
}

# 哈希逐位锁定动画
function Show-HashLock([string]$Label, [string]$Hash) {
    $hex = '0123456789abcdef'.ToCharArray()
    if ($script:FxOn) {
        Hide-Cursor
        for ($k = 0; $k -le $Hash.Length; $k += 4) {
            $left = $Hash.Length - $k
            $rand = if ($left -gt 0) { -join (1..$left | ForEach-Object { $hex[(Get-Random -Maximum 16)] }) } else { '' }
            Out ("`r     $Dim├─$R $Label  $Lime" + $Hash.Substring(0, $k) + "$Dim$rand$R")
            Start-Sleep -Milliseconds 16
        }
        Show-Cursor
    }
    Out "`r$E[2K"
}

# 进度条：▰▰▰▰▱▱▱
function Bar([double]$Ratio, [int]$Width = 30) {
    if ($Ratio -lt 0) { $Ratio = 0 }; if ($Ratio -gt 1) { $Ratio = 1 }
    $full = [int][Math]::Round($Ratio * $Width)
    $sb = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $Width; $i++) {
        if ($i -lt $full) { [void]$sb.Append((Grad ($i / $Width))).Append('▰') }
        else { [void]$sb.Append($Dim).Append('▱') }
    }
    [void]$sb.Append($R); $sb.ToString()
}

# ── 后台任务 + 旋转器 + 实时日志尾巴 ─────────────────────────────────────────
$script:SpinFrames = '⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏'.ToCharArray()
function Invoke-Hyper {
    param([string]$Label, [string]$Exe, [string]$Arguments, [string]$LogFile, [int]$TimeoutSec = 1800)
    $out = [IO.Path]::GetTempFileName(); $err = [IO.Path]::GetTempFileName()
    if ($LogFile) { Add-Content -LiteralPath $LogFile -Value ">> $Exe $Arguments" -Encoding UTF8 }
    $p = Start-Process -FilePath $Exe -ArgumentList $Arguments -NoNewWindow -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError $err
    $null = $p.Handle
    $sw = [Diagnostics.Stopwatch]::StartNew(); $i = 0; $tail = ''
    Hide-Cursor
    try {
        while (-not $p.HasExited) {
            if ($i % 4 -eq 0) {
                try {
                    $t = @(Get-Content -LiteralPath $err -Tail 1 -ErrorAction SilentlyContinue) +
                         @(Get-Content -LiteralPath $out -Tail 1 -ErrorAction SilentlyContinue) |
                         Where-Object { $_ -and $_.Trim() } | Select-Object -Last 1
                    if ($t) { $tail = ($t -replace '[\x00-\x1f]', ' ').Trim() }
                } catch {}
            }
            $max = [Math]::Max(10, (Win-Width) - (DW $Label) - 22)
            $shown = if ($tail.Length -gt $max) { $tail.Substring(0, $max - 1) + '…' } else { $tail }
            $spin = $script:SpinFrames[$i % $script:SpinFrames.Length]
            $el = '{0:mm\:ss}' -f $sw.Elapsed
            Out ("`r$E[2K     $(Grad (($i % 20) / 20.0))$spin$R $White$Label$R $Dim[$el] $shown$R")
            Start-Sleep -Milliseconds 85; $i++
            if ($sw.Elapsed.TotalSeconds -gt $TimeoutSec) { try { $p.Kill() } catch {}; break }
        }
        $p.WaitForExit()
        $code = $p.ExitCode
    } finally { Show-Cursor }
    if ($LogFile) {
        Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue | Add-Content -LiteralPath $LogFile -Encoding UTF8
        Add-Content -LiteralPath $LogFile -Value "<< exit $code" -Encoding UTF8
    }
    $el = '{0:mm\:ss}' -f $sw.Elapsed
    Out "`r$E[2K"
    if ($code -eq 0) { Ln "     $Lime✔$R $Label $Dim[$el]$R" }
    else {
        Ln "     $Red✖ $Label (exit $code) [$el]$R"
        Get-Content -LiteralPath $err, $out -Tail 8 -ErrorAction SilentlyContinue | ForEach-Object { Ln "       $Dim│ $_$R" }
    }
    Remove-Item -LiteralPath $out, $err -ErrorAction SilentlyContinue
    return $code
}

# HTTP 测速探测（任何 HTTP 响应均算可达，返回毫秒；超时或失败返回 -1）
function Probe-Url([string]$Url, [int]$TimeoutMs = 3000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try {
        $req = [Net.HttpWebRequest]::Create($Url)
        $req.Method = 'HEAD'; $req.Timeout = $TimeoutMs; $req.ReadWriteTimeout = $TimeoutMs
        $req.AllowAutoRedirect = $true; $req.UserAgent = 'SocioSim-Installer/1.0'
        $resp = $req.GetResponse(); $resp.Close()
        return [int]$sw.ElapsedMilliseconds
    } catch {
        $ex = $_.Exception
        while ($ex -and -not ($ex -is [Net.WebException])) { $ex = $ex.InnerException }
        if ($ex -and $ex.Response) {
            $code = [int]$ex.Response.StatusCode
            $ex.Response.Close()
            if ($code -lt 500) { return [int]$sw.ElapsedMilliseconds }
        }
        return -1
    }
}

# BITS 异步下载 + 科幻能量进度条（失败自动回退 WebClient）
function Receive-File([string]$Url, [string]$Dst, [string]$Label) {
    $parent = Split-Path -Parent $Dst
    if ($parent) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try {
        Import-Module BitsTransfer -ErrorAction Stop
        $job = Start-BitsTransfer -Source $Url -Destination $Dst -Asynchronous -DisplayName $Label -Priority Foreground -ErrorAction Stop
        Hide-Cursor
        try {
            while ($job.JobState -in 'Connecting', 'Transferring', 'Queued', 'TransientError') {
                $tot = [double]$job.BytesTotal; $got = [double]$job.BytesTransferred
                $ratio = if ($tot -gt 0 -and $tot -lt [double]::MaxValue / 2) { $got / $tot } else { 0 }
                $mbps = if ($sw.Elapsed.TotalSeconds -gt 0) { $got / 1MB / $sw.Elapsed.TotalSeconds } else { 0 }
                Out ("`r$E[2K     ⇣ $(Bar $ratio 30) $White{0,5:P0}$R $Dim{1,6:N1} MB · {2,4:N1} MB/s$R" -f $ratio, ($got / 1MB), $mbps)
                Start-Sleep -Milliseconds 180
            }
        } finally { Show-Cursor }
        Out "`r$E[2K"
        if ($job.JobState -eq 'Transferred') {
            Complete-BitsTransfer $job
            Ln ("     $Lime✔$R $Label $Dim({0:N2} MB · {1:mm\:ss})$R" -f ((Get-Item $Dst).Length / 1MB), $sw.Elapsed)
            return $true
        }
        Remove-BitsTransfer $job -ErrorAction SilentlyContinue
    } catch {}

    # 回退：HttpWebRequest 流式下载
    try {
        $req = [Net.HttpWebRequest]::Create($Url)
        $req.Timeout = 15000; $req.ReadWriteTimeout = 30000; $req.UserAgent = 'SocioSim-Installer/1.0'
        $resp = $req.GetResponse()
        $tot = [double]$resp.ContentLength
        $inStream = $resp.GetResponseStream()
        $outStream = [IO.File]::Create($Dst)
        $buf = New-Object byte[] 65536; $got = 0.0
        Hide-Cursor
        try {
            while (($n = $inStream.Read($buf, 0, $buf.Length)) -gt 0) {
                $outStream.Write($buf, 0, $n); $got += $n
                $ratio = if ($tot -gt 0) { $got / $tot } else { 0 }
                $mbps = if ($sw.Elapsed.TotalSeconds -gt 0) { $got / 1MB / $sw.Elapsed.TotalSeconds } else { 0 }
                Out ("`r$E[2K     ⇣ $(Bar $ratio 30) $White{0,5:P0}$R $Dim{1,6:N1} MB · {2,4:N1} MB/s$R" -f $ratio, ($got / 1MB), $mbps)
            }
        } finally {
            $outStream.Close(); $inStream.Close(); $resp.Close(); Show-Cursor
        }
        Out "`r$E[2K"
        Ln ("     $Lime✔$R $Label $Dim({0:N2} MB · {1:mm\:ss})$R" -f ((Get-Item $Dst).Length / 1MB), $sw.Elapsed)
        return $true
    } catch {
        Out "`r$E[2K"
        Ln "     $Red✖ 下载失败：$($_.Exception.Message)$R"
        return $false
    }
}

# ── 超空间跃迁结尾动画 ───────────────────────────────────────────────────────
function Show-Hyperspace([int]$Frames = 36, [int]$Stars = 70) {
    if (-not $script:FxOn) { return }
    Out "$E[?1049h$E[2J"; Hide-Cursor
    try {
        $w = Win-Width; $h = Win-Height; $cx = $w / 2.0; $cy = $h / 2.0
        $st = @()
        for ($i = 0; $i -lt $Stars; $i++) {
            $a = (Get-Random -Maximum 6283) / 1000.0
            $st += [pscustomobject]@{
                dx = [Math]::Cos($a) * 2.0; dy = [Math]::Sin($a)
                d = (Get-Random -Minimum 1 -Maximum 12) / 1.0; px = -1; py = -1
            }
        }
        for ($f = 0; $f -lt $Frames; $f++) {
            $sb = New-Object Text.StringBuilder
            foreach ($s in $st) {
                if ($s.px -ge 1) { [void]$sb.Append("$E[$($s.py);$($s.px)H ") }
                $s.d = $s.d * (1.10 + $f * 0.004)
                $x = [int]($cx + $s.dx * $s.d); $y = [int]($cy + $s.dy * $s.d)
                if ($x -lt 1 -or $x -ge $w -or $y -lt 1 -or $y -gt $h) {
                    $s.d = (Get-Random -Minimum 1 -Maximum 4) / 1.0; $s.px = -1; continue
                }
                $ax = [Math]::Abs($s.dx); $ay = [Math]::Abs($s.dy * 2)
                $ch = if ($ax -gt 2 * $ay) { '─' } elseif ($ay -gt 2 * $ax) { '│' } elseif ($s.dx * $s.dy -gt 0) { '╲' } else { '╱' }
                if ($s.d -lt 6) { $ch = '·' }
                $lum = [int][Math]::Min(255, 60 + $s.d * 6)
                [void]$sb.Append("$E[$y;$($x)H$(C ([int]($lum * 0.7)) $lum 255)$ch")
                $s.px = $x; $s.py = $y
            }
            Out $sb.ToString()
            Start-Sleep -Milliseconds 28
        }
        Out "$E[48;2;230;250;255m$E[2J"; Start-Sleep -Milliseconds 55
        Out "$E[0m$E[2J"
    } finally { Out "$E[0m$E[?1049l"; Show-Cursor }
}

function Show-Aborted([string]$Message, [string]$LogFile) {
    Ln
    Ln "  $Red▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓$R"
    Ln "  $Red▓$R   $White░▒▓ MISSION ABORTED ▓▒░$R   $Dim安装序列已中止$R"
    Ln "  $Red▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓$R"
    Ln "     $Amber原因：$R$Message"
    if ($LogFile) { Ln "     $Dim黑匣子日志：$LogFile$R" }
}

function Wait-AnyKey([string]$Prompt = '按任意键退出 · PRESS ANY KEY') {
    Ln; Out "  $Dim$Prompt$R"
    try { [void][Console]::ReadKey($true) } catch { Read-Host | Out-Null }
    Ln
}

# ═════════════════════════════════════════════════════════════════════════════
#  原生进程与网络辅助（无任何 Docker 依赖）
# ═════════════════════════════════════════════════════════════════════════════
function Test-PortFree([int]$Port) {
    -not (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue)
}

function Wait-Http([string]$Url, [int]$TimeoutSec = 30) {
    $sw = [Diagnostics.Stopwatch]::StartNew(); $i = 0
    Hide-Cursor
    try {
        while ($sw.Elapsed.TotalSeconds -lt $TimeoutSec) {
            if ((Probe-Url $Url 1200) -ge 0) { Out "`r$E[2K"; return $true }
            for ($k = 0; $k -lt 5; $k++) {
                $spin = $script:SpinFrames[$i % $script:SpinFrames.Length]; $i++
                Out ("`r$E[2K     $Magenta$spin$R 神经链路握手 $Dim→$R $Url $Dim[{0:mm\:ss}]$R" -f $sw.Elapsed)
                Start-Sleep -Milliseconds 80
            }
        }
    } finally { Show-Cursor }
    Out "`r$E[2K"
    return $false
}

function Get-SocioSimProcess([string]$InstallDir) {
    $pidFile = Join-Path $InstallDir 'runtime\sim-web.pid'
    if (Test-Path -LiteralPath $pidFile) {
        $savedPid = (Get-Content -LiteralPath $pidFile -ErrorAction SilentlyContinue | Select-Object -First 1) -as [int]
        if ($savedPid) {
            $p = Get-Process -Id $savedPid -ErrorAction SilentlyContinue
            if ($p -and $p.ProcessName -eq 'sim-web') { return $p }
        }
    }
    $exePath = Join-Path $InstallDir 'bin\sim-web.exe'
    Get-Process -Name 'sim-web' -ErrorAction SilentlyContinue |
        Where-Object { try { $_.Path -eq $exePath } catch { $false } } |
        Select-Object -First 1
}

function Start-SocioSimEngine([string]$InstallDir, $Cfg) {
    $existing = Get-SocioSimProcess $InstallDir
    if ($existing) { return $existing }

    $exe     = Join-Path $InstallDir 'bin\sim-web.exe'
    $www     = Join-Path $InstallDir 'www'
    $lake    = Join-Path $InstallDir 'data\lake'
    $rtDir   = Join-Path $InstallDir 'runtime'
    $outLog  = Join-Path $rtDir 'sim-web.out.log'
    $errLog  = Join-Path $rtDir 'sim-web.err.log'
    $pidFile = Join-Path $rtDir 'sim-web.pid'
    New-Item -ItemType Directory -Path $lake, $rtDir -Force | Out-Null

    $env:SOCIO_SIM_WEB_BIND = '127.0.0.1'
    $env:SOCIO_SIM_WEB_PORT = "$($Cfg.port)"
    $env:SOCIO_SIM_WEB_ROOT = $www
    $env:SOCIO_SIM_LAKE_DIR = $lake

    $proc = Start-Process -FilePath $exe -WorkingDirectory $InstallDir `
        -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput $outLog -RedirectStandardError $errLog
    Set-Content -LiteralPath $pidFile -Value $proc.Id -Encoding ASCII
    return $proc
}

function Stop-SocioSimEngine([string]$InstallDir) {
    $p = Get-SocioSimProcess $InstallDir
    if ($p) {
        try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
    }
    Remove-Item -LiteralPath (Join-Path $InstallDir 'runtime\sim-web.pid') -Force -ErrorAction SilentlyContinue
}
