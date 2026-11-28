$ErrorActionPreference = 'Continue'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$target = Join-Path $repo 'target/credit_demand_anchor_calibration'
New-Item -ItemType Directory -Force -Path $target | Out-Null
$log = Join-Path $target 'rustc_invocation.log'
$env:VSLANG = '1033'
cargo rustc -p sim-core --example preset_impl_baseline -vv -- --emit=metadata *> $log
$buildExit = $LASTEXITCODE
if ($buildExit -ne 0) { throw "workspace metadata build failed with exit $buildExit; see $log" }
$raw = Get-Content -LiteralPath $log -Raw
$command = $raw.Replace("`r`n", '').Replace("`n", '').Replace("`r", '')
$compilerMatch = [regex]::Match($command, '([A-Za-z]:\\[^ ]*rustc\.exe) --crate-name preset_impl_baseline')
$coreMatch = [regex]::Match($command, '--extern sim_core=([^\s`]+)')
$depMatches = [regex]::Matches($command, '-L dependency=([^\s`]+)')
$nativeMatches = [regex]::Matches($command, '-L native=([^\s`]+)')
if (!$compilerMatch.Success -or !$coreMatch.Success -or $depMatches.Count -eq 0) { throw "could not extract compiler/link inputs from $log" }
$probe = Join-Path $PSScriptRoot 'calibration_probe.rs'
$exe = Join-Path $target 'calibration_probe.exe'
$outDir = $PSScriptRoot
$args = [System.Collections.Generic.List[string]]::new()
$args.Add('--edition=2024'); $args.Add($probe); $args.Add('-o'); $args.Add($exe)
$args.Add('--extern'); $args.Add("sim_core=$($coreMatch.Groups[1].Value)")
foreach ($match in $depMatches) { $args.Add('-L'); $args.Add("dependency=$($match.Groups[1].Value)") }
foreach ($match in $nativeMatches) { $args.Add('-L'); $args.Add("native=$($match.Groups[1].Value)") }
& $compilerMatch.Groups[1].Value @args
if ($LASTEXITCODE -ne 0) { throw "probe compilation failed with exit $LASTEXITCODE" }
& $exe $outDir
if ($LASTEXITCODE -ne 0) { throw "calibration probe failed with exit $LASTEXITCODE" }
Get-FileHash (Join-Path $outDir 'calibration.csv') -Algorithm SHA256
Get-FileHash (Join-Path $outDir 'calibration_summary.txt') -Algorithm SHA256
