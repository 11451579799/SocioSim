# Round 11 fixed-horizon SMM4

## Run and accounting

The source was independently archived from HEAD `49c8cc3` into ignored `target/round11_b/source`. Cargo offline compilation hit the Windows `rustc` build-script launch failure. The direct fallback succeeded using `analysis/calibration/smm4/build_cached.py`: it resolved dependencies from the read-only fingerprint and cached `.rlib`s, wrote long rustc arguments to UTF-8 response files, and supplied the locally cached `windows.0.52.0.lib` under its expected linker name in a private `target/round11_b` folder. The script compiled the frozen sim-core and the two calibration examples; it did not read live production source at build time. No dependency/cache content was modified.

From `target/round11_b/source`, the commands were:

```powershell
$env:VSLANG = '1033'
../rustc/calibration_moments.exe
../rustc/smm_calibrate.exe
```

The targets SHA-256 is `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`, byte-identical to SMM2/SMM3 targets. The fixed schedule evaluated 259 candidates (baseline, 200 random, coordinate passes, and 16 profile probes). All 259 completed all 600 months; failed/partial evaluations: 0. Every monthly tick, including burn-in, asserted `net_financial_assets_raw() == 0_i128`: 155,400 checks, maximum absolute residual 0. Search elapsed 96.419 seconds; runtime did not censor or select any candidate.

## Scored result

The best completed row by fit objective across all phases is ID **248**, phase `profile_minus`, fit objective **7163.567848118225**, holdout objective **19119.659193**. Baseline objectives are 19012.777783 (fit) and 92114.568632 (holdout). The new run's parameter vector and FNV-1a trajectory hashes are:

| Parameter | Value |
|---|---:|
| `phillips_slope` | 0 |
| `target_employment` | 0.84999999999999998 |
| `normal_capacity_utilization` | 0.91172842861339121 |
| `investment_utilization_sensitivity` | 0.10250422572084601 |
| `investment_profit_sensitivity` | 0.03347563843162714 |
| `investment_q_sensitivity` | 0.02569015824983935 |
| `investment_adjustment_speed` | 0.49990203312719506 |
| `credit_target_gearing` | 0.34820016584910463 |

Best trajectory hash: `2096513fa35df8b4`; baseline hash: `bafe309331777fe3`. `phillips_slope` and `target_employment` are at their lower parameter bounds, so evidence is one-sided in those dimensions. `profile_minus` is a local probe label, not confirmation or a confidence interval. Other profile endpoints and their scores are in `draws.csv`.

| Moment | Fit z | Fit ≤4SE | Holdout z | Holdout ≤4SE |
|---|---:|---|---:|---|
| Gross capital share | -0.179 | pass | -77.794 | fail |
| Investment/GDP proxy | -34.782 | fail | -30.221 | fail |
| Private credit/GDP | -25.965 | fail | -74.257 | fail |
| Capacity utilization | -18.787 | fail | -15.401 | fail |
| Unemployment mean | +65.878 | fail | +27.116 | fail |
| Unemployment SD | -1.899 | pass | -7.471 | fail |
| Wage-growth / lagged-unemployment slope | -24.147 | fail | +74.914 | fail |

Gate result: **2/7 fit moments and 0/7 holdout moments pass 4 HAC-SE; matrix match fails.** SMM4 and SMM3 use identical frozen targets and scored moments. Their global winner is the same trajectory and has the same objective and parameters. The target objective was not changed by this comparability audit; no new target was invented for unavailable exact investment data.

## SMM2 and older-search index reconciliation

Use one-based `draws.csv` IDs, not a zero-based source row number. In SMM2's archive, ID **245** is `coordinate_3` at **7398.922147376297**; ID **253** is `profile_plus` at **7394.422817991372**, lower by 4.499329384925. Thus within the SMM2 target specification, #253 beats #245, but both are far above the fixed-horizon SMM3/SMM4 minimum. SMM2's winner is not #259 under the seven-moment SMM2 score: archived ID 259 is timing-censored at tick 590. A separate old W1 report's #245 and 5216.67 belong to its superseded labor-share/profit/AR(1) target definition and cannot be compared numerically with SMM2's score. SMM2-to-SMM4 objective values are also not direct performance comparisons because SMM2's 1.5-second cutoff omitted 83 candidate paths; the SMM4 result is the minimum among fully completed fixed-horizon paths.

## Measurement comparability

The scored capital-share moment is gross capital share, exactly `1 - labor_share` on both model and data sides. It is not corporate profit. Data CP/GDP is net corporate profits; the model diagnostic is operating surplus before interest and corporate income tax. They remain separately named, unweighted diagnostics and are not presented as comparable definitions.

The unemployment diagnostic uses data windows `0..80` and `80..120`, and model windows `4..84` and `84..124` (`calibration_common/mod.rs:16`, `simulation.rs:9`). Each side therefore uses 80/40 observations, but model windows are independently indexed and shifted four simulated quarters. At `smm_report.rs:91-94`, data and model diagnostics are calculated on their respective slices; AR(1) is intercept OLS over adjacent within-slice lags (79/39 pairs; `smm_report.rs:17-23`). Frozen data produce phi 1.0512598593904143 (fit) and 0.9780463279741584 (holdout), with intercepts -0.002282972803935135 and -0.00021783619577677577. The fit estimate exceeds one; AR(1) remains an unweighted diagnostic while unemployment mean and population SD are scored.

Data investment is `GPDI/GDP` (gross private domestic investment / GDP), using first-month observations of quarterly annual-rate current-dollar flows; means are 0.17649344777373266 and 0.1689242369063811 (fit/holdout). Model investment in `simulation.rs:127-129,172-195` is monthly gross-investment rate * opening firm capital * opening CPI, summed for the quarter and divided by model nominal GDP. Its desired rate uses fixed-capital depreciation as the baseline (`engine.rs:2088-2105`), so the flow includes replacement investment and is not net of depreciation; depreciation is subtracted separately in the capital-stock update. Adjustments can push the gross rate below replacement depreciation or below zero. The model flow is CPI-valued whereas GPDI is current-dollar. GPDI includes private residential and inventory investment; the modeled firm flow excludes those components and government fixed investment. Frozen inputs lack a matching firm fixed-capital formation series and price basis, so strict GFCF equivalence is not established. This broad proxy still enters the same seven-moment objective; it was not excluded from scoring. Model fit/holdout proxy values are in `best_moments.csv`.

## Artifacts and hashes

- `targets.csv`: SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`
- `draws.csv`: SHA-256 `D9BE349F360EC830AF7B78144481F57E76D062408755ABBC701E0646C6BB1266`
- `best_moments.csv`: SHA-256 `A85F48983CF17465E8F9948B4193688565ECFE38C162FDC0E14FF390742E57A5`
- `runner_report.md`: generated SMM3-format report, SHA-256 `62B36D7B73BCAF3F38F946D26D52C5421E838453CF00C1E97F95E87D7BC214EC`

Frozen series checksums are in `input_sha256.csv`. Recompute data diagnostics with `python -B analysis/calibration/smm4/diagnostics.py`. Rebuild the archived HEAD source and examples with `python -B analysis/calibration/smm4/build_cached.py`, then run the commands above from the isolated source directory. No SMM2/SMM3 search or raw-series download was performed in this run.
