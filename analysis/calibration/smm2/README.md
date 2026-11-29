# SMM2 preregistration and provenance

This file freezes the scored moments, weights, windows, and acceptance rule before the single SMM2 search. The archived `analysis/calibration/smm/` files remain untouched and represent the superseded W1 objective.

## Frozen empirical input

Use only the already archived `analysis/calibration/data/raw/fred_*.csv` snapshot, pulled 2026-11-29 and documented in `analysis/MANIFEST.md`; do not redownload or silently update the vintage. Windows are 1990Q1–2009Q4 for fitting and 2010Q1–2019Q4 for holdout. Quarterly compensation and proprietors' income use the average of the three monthly annual-rate observations, then form the BEA gross-income ratio. `ECIALLCIV` begins in 2001Q1; its YoY wage growth becomes available in 2002Q1. The fit and holdout targets have their own HAC standard errors.

## Scored moments, weights, and gates

Exactly seven moments are scored, separately in each window:

1. `gross_capital_share_mean = 1 - labor_share`. Data: `1 - W209RC1/(GDI - A041RC1)`. Model: `1 - marxian.wage_share`. The labor share and its capital-share complement are not both scored.
2. `investment_gdp_mean = GPDI/GDP` versus model quarterly nominal gross investment / nominal GDP.
3. `private_credit_gdp_mean = QUSPAM770A/100` versus quarter-end model loans / trailing-12-month nominal GDP.
4. `capacity_utilization_mean = TCU/100` versus the mean of model sector utilization.
5. `unemployment_mean = UNRATE/100` versus model unemployment.
6. `unemployment_sd`, using the population standard deviation in both data and model windows. Its HAC influence score is `((u - mean)^2 - sd^2)/(2 sd)`; when sd is exactly zero, score entries are zero.
7. `wage_growth_unemployment_slope`: OLS slope of ECI YoY growth on previous-quarter unemployment, with intercept, matching the existing archived series and window lag context.

`CP/GDP` (net corporate profits) and model operating-surplus/GDP are diagnostic only because their profit definitions differ. Labor-share mean and unemployment AR(1) are also diagnostic only. HAC standard errors use a Bartlett/Newey–West kernel with lag 4 quarters. The objective is the sum of squared deviations divided by those SEs squared (diagonal weights, no re-estimated cross-moment covariance).

The engine uses seed 42, `PhysicsPreset::Legacy`, default policy/ablation, CreditDemandAnchor On, 240 burn-in months, and 360 sample months. Of the aligned 120 simulated quarterly observations, the first 80 are matched against the fit window and the last 40 against holdout. Each 600-month evaluation checks exact SFC at every tick; nonzero residual or a simulation failure makes that draw invalid.

Acceptance is fixed: every scored moment in both windows must be within 4 HAC standard errors, and all tick-level exact SFC checks must be zero. If any moment exceeds 4 SE, the result is not “矩匹配通过”; report failed moments and, only if useful, directional agreement. Unscored diagnostics do not alter weights or acceptance.

## Search protocol and selection

Reuse `crates/sim-core/examples/smm_calibrate.rs` and its `calibration_common` modules. Search seed is 42 (ChaCha8); run the baseline, 200 uniform random draws, three coordinate passes at 10%, 5%, and 2.5% of each parameter range, then ±1% range profile probes around the best coordinate-search candidate. A 1.5-second per-evaluation deadline and the original eight parameter ranges/sample path are retained. Expected total is roughly 250–265 evaluations depending on bounds/failures.

The selected point is the minimum `fit_objective` among **all completed scored rows**, including `profile_minus` and `profile_plus`, with the fit-window objective. Profile is not selected by label. The original report said draw #245 was best, but archived `draws.csv` actually contains a better completed profile row #259: objective falls from `5216.671641933440` to `5214.664183758642` (−`2.007458174798`); the only parameter difference is `credit_target_gearing: 0.34820016584910463 → 0.35070016584910463` (+`0.0025`). SMM2 includes profile rows in its global-min selection.

## Reproduction and artifacts

Before the search, generate only new targets from the frozen local files:

```powershell
$env:VSLANG = '1033'
cargo run -p sim-core --example calibration_moments --offline
```

Then run the one pre-registered search:

```powershell
$env:VSLANG = '1033'
cargo run -p sim-core --example smm_calibrate --offline
```

All outputs go to this `smm2/` directory: `targets.csv`, `draws.csv`, `best_moments.csv`, and `report.md`. `draws.csv` contains status, exact residual, tick failure if any, trajectory fingerprint, parameters, and each fit/holdout scored moment for every evaluation. Do not overwrite the archived W1 output. Record SHA-256, evaluation counts, maximum absolute raw residual, and the exact commands in the final report and `analysis/MANIFEST.md`.

## Single search outcome

Target generation: `$env:VSLANG='1033'; cargo run -p sim-core --example calibration_moments --offline`; target SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541` (14 moment/window rows). Search: `$env:VSLANG='1033'; cargo run -p sim-core --example smm_calibrate --offline`; completed once in 370.455 s. Outputs: `draws.csv` SHA-256 `3752079B31DD7E280E074C88C7B73FBDE85A3380C8D37E391AA8D4AC8FED0057`, `best_moments.csv` `5D9F031B5842BBDF1B4BF5BCAD48D52D9A2A4476CB57D8098475A863D7BFACB8`, `report.md` `B27D878DD6FE38CA946F107475B62E550C617534EB587E133A5FA577BC932355`.

The search wrote 261 evaluation rows: 178 completed and 83 exited at the existing 1.5-second per-evaluation deadline (at ticks 515–599). All 178 completed rows had exact SFC residual 0 after every tick: 106,800 checks total, maximum absolute raw residual 0. No nonzero accounting failure occurred. The winning completed row is #253 `profile_plus`, objective 7,394.422817991372 and fingerprint `8aa64f313ba63f65`; baseline fit objective is 19,012.777783. Holdout objective is 17,462.196310 versus baseline 92,114.568632.

Selected parameters: `phillips_slope=0`, `target_employment=.85`, `normal_capacity_utilization=.76469661807092393`, `investment_utilization_sensitivity=.11558005657292718`, `investment_profit_sensitivity=.03457236798132956`, `investment_q_sensitivity=.03935321541817946`, `investment_adjustment_speed=.41048536090858467`, `credit_target_gearing=.41027227114699633`. This is a search point, **not an estimated or accepted calibration**. Only 1/7 fit moments and 0/7 holdout moments are within the preregistered 4-HAC-SE gate, so the result fails the matrix-matching acceptance rule.

Investment/GDP data means are `.176493` fit and `.168924` holdout; baseline `.063236`/`.082997`; selected point `.049324`/`.045546`. The full objective improves while investment/GDP residuals worsen. No weight or parameter was changed after seeing this result.

The archived W1 search selection discrepancy is resolved in the report: #245 was not its true minimum; completed profile row #259 reduced the old objective by `2.007458174798` with only `credit_target_gearing` increased by `.0025`. That old objective is not comparable to SMM2 because the scored moments changed.
