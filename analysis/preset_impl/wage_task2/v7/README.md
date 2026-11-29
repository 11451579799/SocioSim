# V7 labor-demand hypotheses (preregistered)

This experiment tests five opt-in, zero-default channels only when `wage_regime == marxian_reserve_army`. It does not change the wage equation or any default/preset. Each single-cell comparison is fresh seed 42, default policy/ablation, credit anchor On at gearing .30, 20,000 monthly ticks, with exact `net_financial_assets_raw() == 0_i128` after each tick. A matched baseline is required.

| ID | Mechanism | Candidate strength | Operation |
|---|---|---:|---|
| H1 `output_orders` | Employment shortfall raises planned market output orders | .10 | multiplier `1 + β max(0, target_employment - lagged_employment)` before productive-capacity truncation |
| H2 `labor_intensity` | Employment shortfall raises labor requested per planned unit | .25 | multiplier on desired labor after baseline direct-labor calculation |
| H3 `labor_retention` | Firms retain labor demand associated with last tick's output | .25 | adds lagged output × current direct-labor coefficient × shortfall × β to desired labor |
| H4 `direct_labor_floor` | Technology change cannot reduce direct labor below a lagged shortfall-dependent floor | .15 | floor `.05 + β × shortfall`, applied after the ordinary technology update for use next tick |
| H5 `public_jobs` | Employment shortfall raises paid administrative/public labor demand | .05 | additive to the existing admin labor share before calculating productive labor capacity and payroll |

All strengths are fixed before outcomes. H1–H3/H5 use the preceding completed tick's employment rate and the configured target. H4 is applied after the technology update, so it first affects production on the next tick. Only the Marxian wage regime activates them. All requests flow through existing labor allocation and Money payroll; H3 is labor hoarding with output unchanged by the extra request, and may therefore reduce realized output if the common labor cap binds. H5 is paid through the existing government administrative wage bill.

Selection is preregistered: among the five single channels, rank by number of strict original G3 checks passed; break ties by the largest minimum signed margin across the five checks after normalizing GDP/unemployment limits by their thresholds and terminal wage/employment/debt checks by baseline margins; remaining ties use H1→H5 order. Test the top two together once at their fixed strengths, seeds 42/1/2. Promotion is only considered if both selected single seed-42 rows and all three combined rows pass every original strict G3 condition. No parameter tuning follows results. The unchanged Marxian baseline is always reported. If no candidates qualify, retain all new coefficients at zero in production presets and report failure without a full-suite rebaseline.

The runner must record first/last-20% GDP and unemployment, late-20% wage share, terminal-1000 wage-share/employment minima and positive-debt ticks, trajectory FNV, exact-SFC checks, and per-gate results. This is a one-seed mechanism screen, not evidence of general stability or calibration.

## V7 first-pass results (single candidates and selected pair)

The pilot command was `$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_candidates -- analysis/preset_impl/wage_task2/v7/singles candidates=marxian_f2_off,marxian_h1_output_orders,marxian_h2_labor_intensity,marxian_h3_labor_retention,marxian_h4_direct_labor_floor,marxian_h5_public_jobs`. It produced six seed-42 20,000-tick rows; exact SFC checks were 20,000/row, maximum raw residual 0. Baseline FNV `e786a3252f904e15` exactly matches v4.

| Candidate | GDP change | Unemployment change | Late-20% wage share | Terminal min wage share | Terminal min employment | Positive-debt ticks | G3 failures |
|---|---:|---:|---:|---:|---:|---:|---|
| Baseline | -18.866% | +20.112pp | .003601 | .003534 | .05456 | 1000 | GDP, unemployment, wage share |
| H1 output orders (.10) | -18.868% | +20.113pp | .003601 | .003534 | .05456 | 1000 | GDP, unemployment, wage share |
| H2 labor intensity (.25) | -19.342% | +22.641pp | .004176 | .004098 | .06309 | 1000 | GDP, unemployment, wage share |
| H3 labor retention (.25) | -19.342% | +22.642pp | .004176 | .004069 | .06397 | 1000 | GDP, unemployment, wage share |
| H4 direct-labor floor (.15) | -18.278% | +11.790pp | .009792 | .009588 | .14735 | 1000 | GDP, unemployment, wage share |
| H5 public jobs (.05) | -19.841% | +19.638pp | .006188 | .006083 | .09682 | 1000 | GDP, unemployment, wage share |

The preregistered ranking selected H4+H5. Reproduction: `$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_candidates -- analysis/preset_impl/wage_task2/v7/combination seeds=42,1,2 candidates=marxian_combo_h4_h5`. All three rows completed 20,000 exact-SFC checks with max raw residual 0. GDP drift is -19.337/-19.317/-19.324%; unemployment changes +11.912/+11.912/+11.907pp. Late-20% wage shares are .011827/.011828/.011827; terminal minimum wage shares .011671/.011674/.011689 and minimum employment .18145/.18181/.18233; debt is positive all terminal 1000 ticks. Strict G3 therefore fails GDP and unemployment in every seed, while terminal wage share, employment, debt and boundedness pass. No promotion is eligible.

G1 compatibility anchors, run with `preset_impl_baseline -- actual <target path>`, `$env:SOCIO_LABOR_MECHANISMS_OFF='1'` for On-zero and additionally `$env:SOCIO_ANCHOR_OFF='1'` for Off-zero: On zero axes is 2,000x131, FNV `a4592aef49b922db`, SHA-256 `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25`; Off is 2,000x131, FNV `3e709264a4a3eaca`, SHA-256 `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`. Both have exact residual zero. Files are emitted under ignored `target/wage_task2_v7/` and do not duplicate large CSVs into analysis.

`cargo test -p sim-core`: 57 passed, 0 failed. The added targeted test exercises each of five channels under a deterministic lagged employment shortfall, verifies exact SFC, and confirms the parameters are inert in Legacy. Runner trace summaries live in `singles/trial_trace.csv` and `combination/trial_trace.csv`; full raw time series were not emitted.

## Neutral default-suite invariant audit

After the candidate screens failed strict G3, the current constructors were audited with all five new channels at their production zero values. Exact command template (same compiled runner, unique output file per ID): `$env:SOCIO_RUN_PROVENANCE='wage_task2_v7_neutral'; target/debug/examples/preset_suite_longrun.exe target/wage_task2_v7/g3/<id>.csv <id>` for `legacy`, `keynesian_sfc`, `marxian`, `dsge`, `austrian`, `ogas`, `sfc_baseline`, `social_democratic`, `state_led_developmental`, `worker_cooperative`, and `market_liberal`. The 11 files were deterministically merged to `suite_20k_v7.csv` (33 unique preset/seed rows). Every row completed 20,000 exact checks; total 660,000, max absolute raw residual 0. By-key trajectory FNV matched the authoritative reference in 33/33 rows: v5 shadow reference for `legacy`/`sfc_baseline`, v4 reference for the other nine configurations. The rowwise comparison is `hash_audit_v7.csv` (SHA-256 `7DF7C75430233D41F272DF4B38FC8C78475556ED0DC6BF21DC912F6A10A66B36`). Strict G3 outcome remains 21/33 pass and 12/33 fail, unchanged from the prior v5 suite; no threshold or preset was changed.
