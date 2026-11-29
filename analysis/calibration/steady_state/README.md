# Steady-state employment in Legacy and Keynesian SFC

## Results, ticks 16,001–20,000

Mean employment is **77.013% in Legacy** and **76.926% in KeynesianSfc**. Legacy continues to fluctuate, with unemployment ranging from **18.421% to 41.886%** and ending at **18.792%**. KeynesianSfc is tightly clustered at **23.073% to 23.082%** unemployment, ending at **23.076%**. The difference between Legacy's endpoint and window average makes the last 20% important. [Macro summary](summary.csv) · [Final-20-tick snapshot](terminal20_snapshot/summary.csv)

| Baseline labor accounting | Legacy | KeynesianSfc |
|---|---:|---:|
| Labor force / administrative employment | 93.140 / 1.440 | 93.140 / 1.440 |
| Sum of sector productive capacity / adjusted ceilings | 369.888 / 282.626 | 368.799 / 281.794 |
| Sum of planned output | 282.626 | 276.410 |
| Planned-output-weighted underlying direct coefficient / effort | 0.27919 / 1.05048 | 0.36484 / 1.05048 |
| Desired productive labor / productive cap | 75.031 / 73.430 | 95.998 / 70.209 |
| Mean labor scale / ticks below one | 0.94343 / 2,354 | 0.73139 / 4,000 |
| Actual productive labor / total employed | 70.290 / 71.730 | 70.209 / 71.649 |
| Strike share of post-admin labor / workers barred by strikes | 19.923% / 18.269 | 23.436% / 21.491 |
| Unused productive labor | 3.141 | ≈0 |
| Mean unemployment contribution, strike / unused productive cap | 19.615 / 3.372 pp | 23.074 / ≈0 pp |
| First limit, productive-capacity sector-ticks | 48,000 | 32,070 |
| First limit, temporary-derating sector-ticks | 0 | 11,930 |
| First limit, demand-target sector-ticks | 0 | 4,000 |
| Max absolute employment arithmetic residual, workers | 2.85e−14 | 2.85e−14 |

Each first-limit count has 48,000 sector-ticks as its denominator. Both baselines have zero floor and tie observations. KeynesianSfc's demand-target sector is ConsumerMfg. Most temporary derating is in MiningMetallurgy (3,994 of 4,000), Logistics (3,936), and CommerceFinance (4,000). The maximum direct hiring identity residual is exactly zero over the window. Legacy's mean unemployment has a 19.615 percentage-point strike wedge and a further 3.372 points of unused productive labor. KeynesianSfc exhausts the productive cap every tick, so the strike wedge accounts for measured unemployment. [Sector and first-limit detail](sector_summary.csv)

Two frozen-plan arithmetic bounds help locate the margins. Apply the current strike cap after lifting sector ceilings at the observed demand targets, and unemployment averages **19.615% / 23.074%** (Legacy / KeynesianSfc). Apply the observed output plans after removing only the strike deduction from available labor, and it averages **17.896% / 0.019%**. These calculations hold orders, technology and the other observed tick inputs fixed. The persistent Legacy output-plan limit and the KeynesianSfc labor-cap limit imply different margins even though the unemployment means are close. [Counterfactual arithmetic in macro summary](summary.csv)

### Expenditure and wage feedback

Flows are model nominal units per month, except percentages of nominal GDP. Shares use sums over the 4,000-tick window.

| Baseline measurement | Legacy | KeynesianSfc | Supplied U.S. value |
|---|---:|---:|---:|
| Gross output less intermediate inputs | 2,076.616 − 641.460 | 197.886 − 60.483 | |
| Nominal GDP | 1,435.156 | 137.403 | |
| Settled household C/GDP | 66.826% | 73.219% | ≈68% |
| High-MPC / low-MPC C/GDP | 44.682% / 22.144% | 56.831% / 16.388% | |
| Ordered high-MPC / low-MPC C/GDP | 61.613% / 30.394% | 99.596% / 26.721% | |
| Combined G goods purchases/GDP | 20.584% | 19.083% | ≈18%, broader government final consumption and gross investment |
| Operating / public capital budget purchases/GDP | 8.939% / 11.645% | 9.291% / 9.792% | |
| Welfare transfer / admin payroll/GDP | 5.999% / 0.707% | 6.000% / 1.058% | |
| Telemetry transfer to firms / reform outlays/GDP | 0.500% / 0% | 0.500% / 0% | |
| Domestic private replacement delivered/GDP | 5.434% | 4.304% | |
| Inventory change/GDP | +0.000688% | −0.000000134% | |
| Total market-price private GFCF | NA | NA | ≈17.6% for private domestic gross investment including inventories |
| Gross capital-stock update × opening CPI / GDP | 5.794% | 2.396% | |
| Settled exports / imports as % of GDP | 7.983% / 0.827% | 9.958% / 6.564% | |
| Settled net exports/GDP | +7.156% | +3.394% | ≈−3% |
| GDP less covered final uses, nominal units | +2.28e−8 | +5.03e−8 | |

Household spending is near the supplied C share for Legacy and 5.22 points higher for KeynesianSfc. Both open-economy simulations run trade surpluses, reversing the sign of the supplied U.S. figure. The totals for G display a settled-goods component of the broader U.S. definition, and the investment rows show an observable replacement component and a separately valued model proxy. Mean absolute bridge discrepancies after allowing for physical versus settled exports are small enough to be explained by fixed-point settlement rounding; the maximum absolute unexplained tick discrepancy across the six cases is 6.81e−6 nominal units. [Exact raw purchase totals and bridge](summary.csv) · [Per-tick financial audit](macro_tape.csv)

Legacy's window-average nominal wage and CPI are 7.04074 and 8.14150, with mean per-tick wage/CPI 0.82484. The corresponding KeynesianSfc readings are 1.00941, 1.00979 and 0.99962. Aggregate scheduled unit labor cost is 1.86735 vs 0.35057 in nominal units per realized output unit. Mean high/low MPC inputs are 0.61795/0.11278 and 0.65478/0.11230, and thrift drag is about 0.0742/0.0746 in the two presets. Paid C in nominal units is 641.249 high-MPC and 317.806 low-MPC in Legacy, and 78.087 and 22.517 in KeynesianSfc. In both cases orders exceed cash payments because of quantity fills. Legacy has no explicit markup target in its price equation, while KeynesianSfc has a configured 18% markup and additional price dynamics. The observed Agriculture markup proxies are 85.8% and 42.8% on realized booked input plus scheduled labor costs. The sector tape shows the same proxy for each industry. [Macro and sector cost measures](summary.csv) · [Sector summary](sector_summary.csv)

### Paired diagnostics

Each row covers the full last 20% of a 20,000-tick path. Debt entries are stock/annualized nominal GDP ratios. The two interventions each change one input, with endogenous adjustment of the other measured variables.

| Preset / case | Unemployment mean (range) | Nominal / real GDP | Capacity utilization | Report / paid wage share | Private / public debt ratio |
|---|---:|---:|---:|---:|---:|
| Legacy baseline | 22.987% (18.421–41.886%) | 1,435.156 / 165.122 | 72.086% | 34.107% / 34.107% | 0.1701 / 0.0513 |
| Legacy operating share 0.18 | 25.720% (18.414–43.372%) | 1,450.844 / 185.204 | 73.724% | 31.773% / 31.773% | 0.1690 / 0.0638 |
| Legacy planned direct coefficient ×1.5 | 25.458% (25.442–25.459%) | 1,619.038 / 74.825 | 41.535% | 43.485% / 43.160% | 8.8273 / 0.0444 |
| KeynesianSfc baseline | 23.074% (23.073–23.082%) | 137.403 / 135.767 | 54.998% | 52.636% / 52.636% | 0.0749 / 0.4169 |
| KeynesianSfc operating share 0.18 | 23.875% (23.874–23.881%) | 139.079 / 137.525 | 54.088% | 51.467% / 51.467% | 0.0743 / 0.4250 |
| KeynesianSfc planned direct coefficient ×1.5 | 25.790% (25.788–25.791%) | 97.069 / 95.765 | 61.119% | 73.477% / 64.696% | 111.6304 / 114.6204 |

The operating-share increase raises realized G goods purchases by 1.374 and 1.047 points of GDP, and raises real GDP by 12.16% and 1.29% (Legacy / KeynesianSfc). Unemployment rises by 2.733 and 0.802 points. Legacy's aggregate adjusted sector ceiling rises from 282.63 to 310.63 and its planned-output-weighted direct coefficient falls from 0.2792 to 0.2395 as the activity mix and technical path adjust. Desired labor falls by 4.333 workers, the first sector capacity limit applies all 48,000 times, and unused productive labor rises from 3.141 to 5.293 workers. KeynesianSfc desired labor rises by 0.736 worker and physical capacity binding increases to 36,047 sector-ticks, while strike losses rise by 0.747 worker and absorb the gain in desired labor. Mean labor rationing remains on in every KeynesianSfc tick. [Counterfactual labor and expenditure results](summary.csv)

The direct coefficient increase changes only the planned hiring calculation. It raises mean desired labor from 75.031 to 112.628 in Legacy and shifts 16,673 sector observations onto demand and 7,327 onto temporary derating. In KeynesianSfc the endogenous contraction of plans brings desired labor down from 95.998 to 84.505 despite the higher coefficient. All 4,000 ticks in both cases are productive-labor capped and output is scaled down. The strike wedge increases and real GDP falls in both. The wage share increases alongside substantially higher private debt relative to output, and in KeynesianSfc the actual paid wage share lags the scheduled share by 8.78 percentage points. [Counterfactual macro results](summary.csv) · [Sector first limits](sector_summary.csv)

No observed tick in any diagnostic window falls below 10% unemployment. The employment gap is directly accounted for by the model's strike-adjusted labor supply plus the quantity constraints of the production plan. The governing parameter and production mix matter to the magnitude. The observed demand expansion moves real GDP and nominal spending without reaching the employment threshold, and the hiring-coefficient change largely works against a binding labor cap. These paths identify the local accounting constraints and the responses to the two tested changes for seed 42. A different long-run political or expenditure closure would require its own counterfactual. [Protocol](PROTOCOL.md)

## Accounting and measurement

Both presets use `SimulationEngine::new(42, AblationConfig::default())`, selected `PhysicsPreset` defaults and `PolicyPrimitives::default()`, with CreditDemandAnchor On at gearing 0.30. The selected Legacy preset activates `task_reinstatement_feedback=0.005` and `real_wage_norm_adjustment=0.02`. KeynesianSfc uses sticky wages, cost-plus pricing, Schumpeterian technology, a monetary backstop and input substitution 0.35. The baseline shares the model version with SMM2, whose estimated draw #253 used fitted parameters, gearing 0.41027 and 600 ticks (240 warm-up, 360 sample). Its 23.49% unemployment and 4.93% investment-proxy fit means belong to that short fitted path. [Preset definitions](../../../crates/sim-core/src/physics.rs#L369) · [SMM2 results](../smm2/report.md)

The model uses a monthly production-side nominal GDP denominator: opening transaction prices × realized output, less delivered domestic intermediate inputs and paid imported intermediate inputs. It double-deflates output and inputs at fixed base prices to report real GDP. The expenditure bridge adds settled household and government goods payments, domestic inventory change at current transaction prices, fulfilled domestic replacement orders at those prices, and settled net exports. Domestic input deliveries have already been removed on the production side. `gdp_expenditure_residual` preserves the difference between nominal GDP and these covered final uses. The difference between physical export deliveries valued at transaction prices and their financial settlement, plus fixed-point rounding of other purchases, explains the bridge discrepancy in the tape. [Market clearing and GDP](../../../crates/sim-core/src/engine.rs#L1629) · [Trade settlement](../../../crates/sim-core/src/sfc.rs#L371)

The household columns are the two realized buyer-group payments `paid_h`, `paid_l`. `*_order_raw` preserves requested budgets by group. Government goods purchases are the exact `paid_g` transfer. The separate operating and public capital budget lines are attributed from their equal within-sector fill rate. The operating allocation rounds to the nearest micro-unit and is capped at total G paid, and the difference exactly exhausts the original payment as public capital. The public investment budget is distributed across all sectors in the code. Its allocation is tagged public capital by the budget source. Welfare and admin payroll go to households. Telemetry and reform outlays go to firms through separate transfers without matching goods orders, so they sit outside the goods-payment bridge. [Budget and transfer posts](../../../crates/sim-core/src/engine.rs#L1517) · [Government procurement and both household payments](../../../crates/sim-core/src/engine.rs#L1618)

`delivered_private_replacement_value` measures quantities `dep_matrix[supplier][user] × realized_output[user] × fill[supplier]` at the supplier's opening transaction price. The replacement term is present in physical clearing even for own-sector use or underfunded combined material and replacement settlement. The capital accumulation equation separately computes `Σ opening_capital[s] × investment_rate[s]` in model real capital units and updates the capital stock after depreciation. Its extra capital additions have no associated purchases on the goods market. `capital_gross_opening_cpi_proxy` multiplies that real flow by opening CPI to produce a nominal-model-unit proxy, avoiding a false monthly `I/Y` interpretation of the reported `I/K`. It is a separate stock-update indication, so adding it to measured replacement would mix valuations and potentially double-count replacement. Full market-price GFCF is `NA`. The supplied U.S. `I/Y ≈ 17.6%` is gross private domestic investment including inventories, so the closest measured subset here is firm replacement plus firm inventory change. [Replacement orders and delivery](../../../crates/sim-core/src/engine.rs#L1480) · [Input/replacement quantities](../../../crates/sim-core/src/engine.rs#L1689) · [Capital update](../../../crates/sim-core/src/engine.rs#L1979)

Raw money is `i128` at one million micro-units per model nominal unit. The summaries use ratios of sums for expenditure shares. Multiply monthly GDP by 12 when comparing debt stocks with annual GDP. `report_wage_share` uses the engine's scheduled wage bills plus admin payroll, while `paid_wage_share` uses actual firm and admin pay. Aggregate cash-flow categories are retained as raw integers in the per-tick tape and terminal-sum fields. [Money units](../../../crates/sim-core/src/fixed.rs#L5) · [Wage report](../../../crates/sim-core/src/engine.rs#L2159) · [Debt denominators](../../../crates/sim-core/src/engine.rs#L2327)

## Employment and first limits

For sector `s`, the engine blends lagged demand with inventory adjustment and the quota target, then sets `planned[s] = max(1, min(blended[s], ceiling[s]))`. Both baseline policies have zero quota weight. The ceiling equals productive capacity times the upstream/import/meso multiplier and any sector shock multiplier. Productive capacity is opening `K/capital_coeff × TFP × effort × systemic_efficiency`, before those deratings. The sector CSVs retain both ceiling measures, demand and quota targets, upstream and combined multipliers, and the binding tick counts. The count called `productive_capacity` means the adjusted ceiling binds and even unadjusted productive capacity is at or below the target. `temporary_derating` means only the adjusted ceiling binds. Demand, floor and exact tie are the other mutually exclusive counts. [Output plan and capacity](../../../crates/sim-core/src/engine.rs#L1187)

The observed direct labor formula is `desired[s] = planned[s] × direct_labor[s] × diagnostic_factor / effort`. Workers are apportioned with the common `labor_scale = min(1, productive_labor_cap / Σ desired[s])`. `actual[s] = desired[s] × labor_scale`, realized output applies the same scale with a floor of 0.5, and total employment adds `admin_labor = force × admin_share`. The cap is `force × (1 − admin_share) × (1 − strike_labor_loss)`. Setting `A = admin_labor` and `F = force` gives the exact decomposition `F − employed = (F − A) × strike_labor_loss + (productive_labor_cap − Σ actual[s])` in these runs. The term on the left is measured unemployment headcount. The terms on the right are the strike wedge and unused productive labor. [Labor cap](../../../crates/sim-core/src/engine.rs#L1045) · [Hiring and employment](../../../crates/sim-core/src/engine.rs#L1249)

With politics enabled in `AblationConfig::default`, the strike wedge is an active part of both configurations. Hardship is `1.6 × lagged_u + 2.2 × |lagged_monthly_inflation| + 2.5 × lagged_shortage`. Welfare, worker democracy and credibility buffer illegitimacy, audit probability and centralization enter deterrence, and regional grievances track lagged local output contraction and diffusion. The regional response is `0.28 × (1 − exp(−2.4 × max(grievance − 0.32 − deterrence + 0.10 × elite_overproduction, 0)))` and the sector labor pool uses its population-weighted average. The measured decomposition identifies the proximate cap and shows how the nonlinear labor-market coupling can sustain high measured unemployment. The pair of interventions supports this accounting result with the feedback active. Estimating the independent effects of upstream grievance drivers or the equilibrium after changing politics would require a separate design. [Default ablations](../../../crates/sim-core/src/engine.rs#L342) · [Lagged inputs](../../../crates/sim-core/src/engine.rs#L1018) · [Hardship and strike response](../../../crates/sim-core/src/politics.rs#L141)

The wage-demand hypothesis has several direct paths: paid wages fund high-MPC household deposits, unemployment adds `0.45 × max(u − 0.065, 0)` to the thrift drag, and shortages/inflation influence the hoarding modifier. High- and low-MPC budgets come from each group's own liquid deposits. Output demand feeds next tick's production target, while sector price adjustment follows the selected regime. Legacy uses the previous employment gap, indexed inflation, its real-wage norm and downward rigidity. KeynesianSfc clips negative nominal wage growth under sticky wages and targets cost plus 18% markup using effective inputs and direct wage cost. The tape's actual payroll unit cost is scheduled firm wage cost per realized output, and its sector markup proxy divides transaction price by realized intermediate plus scheduled direct labor costs and subtracts one. This delivered-input proxy differs from the pricing rule's unit replacement costs and from the configured markup. [Wage closures](../../../crates/sim-core/src/engine.rs#L1063) · [Deposits and MPCs](../../../crates/sim-core/src/engine.rs#L1562) · [Pricing and lagged order target](../../../crates/sim-core/src/engine.rs#L2077)

## Reproduction

The observer is installed in a detached source copy made with `git archive`. The stock engine and stock example targets were untouched. A release-profile dependency probe on an abbreviated workspace changed dependency resolution and hit a Windows build-script compiler error. The committed lock and full workspace below build successfully in the dev profile. From repo root in PowerShell, use a fresh ignored source and output directory.

```powershell
$env:VSLANG = '1033'
$evidence = 'analysis/calibration/steady_state'
$source = 'target/steady_state_probe_source'
$raw = 'target/steady_state_last20percent_run'
New-Item -ItemType Directory -Force $source | Out-Null
git archive --format=tar -o "$source/base.tar" 10b5ebe Cargo.toml Cargo.lock crates
tar -xf "$source/base.tar" -C $source
python -B "$evidence/instrument.py" $source
cargo build --offline --locked -j 2 -p sim-core --example steady_state_probe --manifest-path "$source/Cargo.toml" --target-dir target
python -B "$evidence/run_probe.py" target/debug/examples/steady_state_probe.exe $raw
python -B "$evidence/summarize.py" $raw $evidence
```

The first pass preserved exact final-20-tick snapshots under [`terminal20_snapshot/`](terminal20_snapshot/) because the observation window was interpreted as 20 ticks. The corrected pass collects the requested last 20%, ticks 16,001–20,000, with identical trajectories. The two passes total 240,000 raw SFC residual checks and all six matching trajectory fingerprints. `summary.csv` and `sector_summary.csv` use every tick in the 4,000-tick window for every case. For review, `macro_tape.csv` and `sector_tape.csv` show every 200th tick (16,200, 16,400, …, 20,000). The full 24,000 macro / 288,000 sector observation rows are reproducible from six NDJSON files, indexed by byte length and SHA-256 in `raw_archive_index.csv`, and remain under the ignored target directory. [Protocol](PROTOCOL.md) · [Macro summary](summary.csv) · [Sector summary](sector_summary.csv) · [Macro sample tape](macro_tape.csv) · [Sector sample tape](sector_tape.csv) · [Raw archive index](raw_archive_index.csv)

The two baseline fingerprints are `7ae558af6628b605` and `9bee46bca6c4a8a2` in Legacy and KeynesianSfc order. Both match the seed-42 V7 rows, whose full-window unemployment (`0.22987014225116048`, `0.23073768004609713`) and real GDP (`165.12186517237453`, `135.7673602745137`) agree within 1e−10 absolute. The archived 33-case V7 audit records 660,000 exact ledger checks and 33 matching reference hashes. That broader audit was verified from the archive. Two of its 33 configurations were re-executed within the current probe. [V7 suite](../../preset_impl/wage_task2/v7/suite_20k_v7.csv) · [V7 hash audit](../../preset_impl/wage_task2/v7/hash_audit_v7.csv)
