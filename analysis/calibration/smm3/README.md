# SMM3 fixed-horizon search

SMM3 repeats the SMM2 specification and search once, changing only evaluation completion semantics: each candidate must run all 600 months (240 burn-in + 360 sample). Wall-clock seconds remain a diagnostic column and are never a validity cutoff, censoring rule, or selection criterion. The goal is to remove SMM2's 83 elapsed-time-censored candidates while keeping the frozen targets, model, moments, seed, and search schedule unchanged.

## Frozen inputs and moments

Use only `analysis/calibration/data/raw/fred_*.csv` already archived at the 2026-11-29 vintage. Do not download or refresh inputs. Generate targets from the same fixed input code; expected target CSV SHA-256 is `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541` (14 moment/window rows), equal to SMM2.

The seven scored moments, in order, are `gross_capital_share_mean`, `investment_gdp_mean`, `private_credit_gdp_mean`, `capacity_utilization_mean`, `unemployment_mean`, `unemployment_sd`, and `wage_growth_unemployment_slope`. Use the same formulas, HAC(4) Bartlett/Newey–West standard errors, diagonal inverse-SE-squared weights, and independent 4-SE fit and holdout requirements documented in `analysis/calibration/smm2/README.md` and `targets.csv`. Fit window is 1990Q1–2009Q4; holdout is 2010Q1–2019Q4. Gross capital share is the exact complement of labor share on data and model boundaries; labor share is not separately scored. Profit/GDP and unemployment AR(1) remain diagnostics only.

Each run is fresh `SimulationEngine` with `PhysicsPreset::Legacy`, seed 42, default policy/ablation, `CreditDemandAnchor::On`, and gearing .30. Monthly observations use the same aggregation and window mapping as SMM2: model quarters 1–80 fit, 81–120 holdout. Every model month asserts exact `net_financial_assets_raw() == 0_i128`.

## Search and selection

Use the existing `smm_calibrate` schedule: baseline; 200 ChaCha8 uniform draws with seed 42; three coordinate passes at 10%, 5%, and 2.5% of each of the original eight parameter ranges; then plus/minus 1% range profile probes around the best coordinate candidate. With the baseline and adaptive coordinate/profile passes, expected evaluation count is approximately 250–300 (SMM2 attempted 261). No extra draws or reruns are authorized. The winner is the minimum fit-window objective among all fully completed, valid rows; elapsed time is reported only. A failed model/SFC evaluation remains invalid for its actual simulation reason, with failure tick and completed-month count recorded. No partial evaluation can enter candidate selection.

SMM2's only censoring was an approximately 1.5-second cutoff: 83/261 evaluations stopped at ticks 515–599 and 178 completed. SMM3 removes only that time cutoff, allowing runtime to reveal completion rather than deciding validity. Prior SMM2 runtime was 370.455s for 261 attempts; expected SMM3 elapsed time is below 20 minutes on the same shell, with one search only.

## Reproduction

Generate SMM3 targets:

```powershell
$env:VSLANG = '1033'
cargo run -p sim-core --example calibration_moments --offline
```

Run the single search:

```powershell
$env:VSLANG = '1033'
cargo run -p sim-core --example smm_calibrate --offline
```

This writes only `targets.csv`, `draws.csv`, `best_moments.csv`, and `report.md` in this directory. The draw ledger records elapsed seconds, months completed, status, exact SFC residual, actual failure tick/reason if any, trajectory hash, fit/holdout moment values, and fit objective. The final report includes evaluated/completed/failed counts, monthly SFC checks and maximum exact residual, fit/holdout 4-SE counts, baseline and best objective, parameters, trajectory hashes, and elapsed time. Preserve historical `analysis/calibration/smm/` and `smm2/` outputs.

## Single SMM3 search result

Targets were generated once with `$env:VSLANG='1033'; cargo run -p sim-core --example calibration_moments --offline` and match SMM2 byte-for-byte (SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`). The one search command was `$env:VSLANG='1033'; cargo run -p sim-core --example smm_calibrate --offline`; wall elapsed was 174.150s. It executed 259 adaptive-schedule draws: baseline, 200 random, coordinate passes, and 16 profile probes. **All 259 completed all 600 months**; 155,400 monthly exact-SFC checks had maximum absolute raw residual 0. There were zero failed/partial rows. `seconds` remains a diagnostic timing column and had no effect on validity, path progression, or selection. The run produced no missing evaluations due to runtime censoring.

The global minimum is draw #248, `profile_minus`, fit objective `7163.567848118225` and trajectory hash `2096513fa35df8b4`; baseline fit loss is `19012.777783`. Holdout objective is `19119.659193` vs baseline `92114.568632`. The SMM2 winner #253 had fit loss `7394.422817991372` and holdout `17462.196310`: SMM3's fit objective is lower, but holdout objective is higher. This remains a diagnostic search result, not an accepted calibration.

Best parameter vector in the existing runner order: `phillips_slope=0`; `target_employment=0.84999999999999998`; `normal_capacity_utilization=0.91172842861339121`; `investment_utilization_sensitivity=0.10250422572084601`; `investment_profit_sensitivity=0.03347563843162714`; `investment_q_sensitivity=0.02569015824983935`; `investment_adjustment_speed=0.49990203312719506`; `credit_target_gearing=0.34820016584910463`.

| Moment | Fit z | Fit 4SE | Holdout z | Holdout 4SE |
|---|---:|---|---:|---|
| gross capital share | -0.179 | pass | -77.794 | fail |
| investment/GDP | -34.782 | fail | -30.221 | fail |
| private credit/GDP | -25.965 | fail | -74.257 | fail |
| capacity utilization | -18.787 | fail | -15.401 | fail |
| unemployment mean | +65.878 | fail | +27.116 | fail |
| unemployment SD | -1.899 | pass | -7.471 | fail |
| wage-growth/unemployment slope | -24.147 | fail | +74.914 | fail |

Thus SMM3 passes 2/7 fit moments and 0/7 holdout moments within 4 HAC SE. The preregistered moment-match acceptance fails. It is not appropriate to interpret the objective decrease as empirical calibration success.

Artifacts: `draws.csv` (126,136 bytes; SHA-256 `94CEC315B23D99BB6B761DCF64CDC26E2C78E4BD34956335A3A8BC26BBB022E2`), `best_moments.csv` (2,099 bytes; `A85F48983CF17465E8F9948B4193688565ECFE38C162FDC0E14FF390742E57A5`), `report.md` (6,680 bytes; `87DE5B7E9A364006B839A893AFE647159C319B944474EDF5396AE97C1BF1386B`). No raw file exceeds 2 MB. Historical SMM and SMM2 outputs were left unchanged.
