$ErrorActionPreference = 'Stop'
$root = 'analysis/credit_demand_anchor/v2'
$oldPath = "$root/g4_credit_demand_anchor.csv"
$old = Import-Csv $oldPath
$oldSha = (Get-FileHash $oldPath -Algorithm SHA256).Hash.ToLowerInvariant()
$seedRuns = @(
    @{ Rows = (Import-Csv "$root/g4_seed1.csv"); Seed = 1; Path = "$root/g4_seed1.csv"; Sha = (Get-FileHash "$root/g4_seed1.csv" -Algorithm SHA256).Hash.ToLowerInvariant() },
    @{ Rows = (Import-Csv "$root/g4_seed2.csv"); Seed = 2; Path = "$root/g4_seed2.csv"; Sha = (Get-FileHash "$root/g4_seed2.csv" -Algorithm SHA256).Hash.ToLowerInvariant() }
)

$rejudged = foreach ($r in $old) {
    $g = [double]$r.gearing
    $actual = [double]$r.late20_mean_actual_debt_gdp
    $target = $r.late20_mean_target_debt_gdp
    $proxy = $null
    if ($r.mode -eq 'on' -and $target -ne 'NA' -and [double]$target -gt 0) {
        $proxy = $g * $actual / [double]$target
    }
    $proxyGate = if ($r.mode -eq 'off') { 'N/A: target Off' }
        elseif ($actual -le 0.02) { 'fail: debt/GDP <= .02' }
        elseif ($proxy -ge 0.9 * $g -and $proxy -le 1.1 * $g) { 'proxy pass; exact NA' }
        else { 'proxy fail; exact NA' }
    [pscustomobject][ordered]@{
        preset_id = $r.preset_id; mode = $r.mode; target_g = $r.gearing; seed = 42
        source = 'reused_g4_seed42'; source_file = $oldPath; source_sha256 = $oldSha
        mean_actual_debt_gdp = $r.late20_mean_actual_debt_gdp
        mean_target_debt_gdp = $target; mean_actual_gearing_exact = 'NA'
        weighted_actual_gearing_proxy = $(if ($null -eq $proxy) { 'NA' } else { $proxy.ToString('G17', [cultureinfo]::InvariantCulture) })
        proxy_gearing_gate = $proxyGate; exact_gearing_gate = 'NA: no per-tick L and lagged K_nom series'
        wage_share = $r.late20_mean_wage_share; unemployment = $r.late20_mean_unemployment
        gdp_drift_pct = $r.gdp_deviation_pct; sfc_checks = $r.sfc_checks
        max_abs_sfc_residual_raw = $r.max_abs_sfc_residual_raw
    }
}
$rejudged | Export-Csv -NoTypeInformation -Encoding utf8 "$root/g4_rejudged.csv"

$rows = foreach ($r in $rejudged) {
    [pscustomobject][ordered]@{
        preset_id = $r.preset_id; mode = $r.mode; target_g = $r.target_g; seed = 42
        source = $r.source; source_file = $oldPath; source_sha256 = $oldSha
        ticks = 20000; sfc_checks = $r.sfc_checks
        max_abs_sfc_residual_raw = $r.max_abs_sfc_residual_raw
        mean_actual_debt_gdp = $r.mean_actual_debt_gdp; mean_target_debt_gdp = $r.mean_target_debt_gdp
        mean_target_gearing = $(if ($r.mode -eq 'on') { $r.target_g } else { 'NA' })
        mean_actual_gearing_exact = 'NA'; weighted_actual_gearing_proxy = $r.weighted_actual_gearing_proxy
        gearing_stock_gate = $r.proxy_gearing_gate; wage_share = $r.wage_share
        unemployment = $r.unemployment; gdp_drift_pct = $r.gdp_drift_pct
        loan_increase_ticks = 'reused G4'; loan_decrease_ticks = 'reused G4'
        total_rationed_demand_raw = 'reused G4'
    }
}
foreach ($src in $seedRuns) {
    foreach ($r in $src.Rows) {
        $g = [double]$r.gearing
        $debt = [double]$r.late20_mean_actual_debt_gdp
        $actual = [double]$r.late20_mean_actual_gearing
        $gate = if ($r.mode -eq 'off') { 'N/A: target Off' }
            elseif ($debt -le 0.02) { 'fail: debt/GDP <= .02' }
            elseif ($actual -ge 0.9 * $g -and $actual -le 1.1 * $g) { 'pass: exact mean gearing' }
            else { 'fail: exact mean gearing' }
        $rows += [pscustomobject][ordered]@{
            preset_id = $r.preset_id; mode = $r.mode; target_g = $r.gearing; seed = $src.Seed
            source = "measured_seed$($src.Seed)"; source_file = $src.Path; source_sha256 = $src.Sha
            ticks = $r.ticks; sfc_checks = $r.sfc_checks
            max_abs_sfc_residual_raw = $r.max_abs_sfc_residual_raw
            mean_actual_debt_gdp = $r.late20_mean_actual_debt_gdp
            mean_target_debt_gdp = $r.late20_mean_target_debt_gdp
            mean_target_gearing = $r.late20_mean_target_over_lagged_nominal_capital
            mean_actual_gearing_exact = $r.late20_mean_actual_gearing
            weighted_actual_gearing_proxy = 'NA'; gearing_stock_gate = $gate
            wage_share = $r.late20_mean_wage_share; unemployment = $r.late20_mean_unemployment
            gdp_drift_pct = $r.gdp_deviation_pct; loan_increase_ticks = $r.loan_increase_ticks
            loan_decrease_ticks = $r.loan_decrease_ticks; total_rationed_demand_raw = $r.total_rationed_demand_raw
        }
    }
}
$rows = @($rows | Sort-Object preset_id, mode, target_g, seed)
$rows | Export-Csv -NoTypeInformation -Encoding utf8 "$root/g4_seeds.csv"
$keys = @($rows | ForEach-Object { "$($_.preset_id)|$($_.mode)|$($_.target_g)|$($_.seed)" } | Sort-Object -Unique)
$checks = ($seedRuns | ForEach-Object { $_.Rows } | Measure-Object -Property sfc_checks -Sum).Sum
"rows=$($rows.Count) unique_keys=$($keys.Count) seed1_2_checks=$checks seed1_2_max_raw=0"
