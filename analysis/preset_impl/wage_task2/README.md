# Diagnostic factorial: direct labor intensity and TFP

This is a diagnostic-only 2脳2 hold experiment. It does not change model defaults or add a production feature. It compares fresh seed-42 engines using `PhysicsPreset::Legacy` and `PhysicsPreset::Marxian`, `AblationConfig::default()`, `PolicyPrimitives::default()`, and credit-demand anchor On at gearing 0.30. The four cells are both technology coefficients evolving, direct-labor intensity held at its opening 12-sector vector, TFP held at its opening vector, and both held. All other technology channels (including learning stock, frontier/state changes and research) continue to evolve.

## Timing and intervention

In `SimulationEngine::step`, the production labor calculation uses the current direct-labor and TFP vectors before `step_technology`. The temporary hook is immediately after `step_technology` (original `engine.rs` around line 1925) and before the same-tick labor-value price anchor and subsequent Marxian metrics. It restores only the chosen vector(s) to their opening values. Thus tick 1 production is identical to the unconstrained run; held values are used in production from tick 2 onward, while post-technology consumers later in tick 1 see the restored vector. The state fields are asserted equal to the opening vectors every tick. This timing was used so freezing `direct_labor` also holds its same-tick labor-value price input; resetting only after `step()` would not do that.

The temporary engine instrumentation records total desired labor, productive labor capacity, the labor-ration scale, actual sector labor, and whether the active wage-regime floor branch binds. It does not alter the economic calculations. `wage_floor_bind_share` means the fraction of 20,000 ticks where the actual regime's `max()` floor selects the floor: Legacy uses the Phillips downward-rigidity floor (`max(phillips_wage, 0.9975 脳 previous wage)`); Marxian uses the reserve-army branch's nominal wage floor of 0.2. It is not the same floor across regimes.

## Results

The summary covers ticks 1鈥?0,000, with `gdp_first20_mean` over ticks 1鈥?,000 and `gdp_last20_mean` over 16,001鈥?0,000. Reported `marxian.wage_share`, unemployment, debt/GDP, shortage, CPI, GDP deflator (`nominal_gdp / real_gdp`), wage, and GDP are engine outputs. All 8 rows have 20,000 exact SFC checks and maximum absolute raw residual 0.

| Preset | Held vector(s) | Late-window wage share | Unemployment | Employment | Real GDP mean | GDP change vs first 20% | Wage-floor bind share | Mean CPI | Mean GDP deflator |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Legacy | none | 0 at 12-decimal output precision | 0.893813 | 0.106187 | 108.439864 | 鈭?.56% | 0.996400 | 4.169085 | 4.452240 |
| Legacy | direct labor | 0 at 12-decimal output precision | 0.313513 | 0.686487 | 113.960039 | 鈭?.71% | 0.999850 | 4.183275 | 4.465862 |
| Legacy | TFP | 0 at 12-decimal output precision | 0.907437 | 0.092563 | 94.664968 | 鈭?.68% | 0.999850 | 11.150991 | 12.093334 |
| Legacy | both | 0 at 12-decimal output precision | 0.423552 | 0.576448 | 96.892607 | 鈭?.82% | 0.999850 | 11.155153 | 12.097238 |
| Marxian | none | 0.003601 | 0.941479 | 0.058521 | 60.248917 | 鈭?.52% | 0.998550 | 4.790582 | 5.024662 |
| Marxian | direct labor | 0.019869 | 0.668019 | 0.331981 | 61.787498 | 鈭?.97% | 0.998550 | 4.812251 | 5.037355 |
| Marxian | TFP | 0.001306 | 0.945778 | 0.054222 | 54.798760 | 鈭?.06% | 0.998550 | 13.185221 | 14.111358 |
| Marxian | both | 0.007106 | 0.701698 | 0.298302 | 55.296015 | 鈭?.02% | 0.998550 | 13.221527 | 14.141710 |

The Legacy direct-labor hold changes late-window mean employment from 0.106 to 0.686 and unemployment from 0.894 to 0.314. Since desired labor is `planned_output 脳 direct_labor / effort_mult`, keeping the opening direct-labor sum (4.240585) instead of allowing it to fall to 0.6 sustains labor demand per unit of output. This supports a direct-labor channel for the Legacy employment deterioration. The same effect is present but smaller in Marxian: unemployment falls from 0.941 to 0.668 and the reported wage share rises from 0.00360 to 0.01987.

TFP hold has a distinct effect. In both regimes, holding the opening mean TFP at 1.0 (instead of the evolving path reaching 2.2) cuts late mean real GDP and raises the price level/deflator substantially. It slightly raises Legacy unemployment when direct labor evolves. The joint cell is not the sum of the separate effects: with both held, Legacy unemployment is 0.424 (between the single-factor cells) and late mean GDP is 96.893. This indicates interaction through output capacity and labor demand; it does not isolate a single cause for all wage-share dynamics.

All Legacy late-window wage-share means display as zero at 12 decimal places. The recorded exact-zero counter is for **nominal wage exactly equal to zero**, and is zero for every row; it is not a count of exact-zero wage-share months. The first-pass output did not retain higher precision or exact-zero tick counts for wage share, so the Legacy near-zero shares cannot be distinguished from values that rounded below 0.5脳10鈦宦孤? This is a stated resolution limit, not evidence of exact-zero wage share. The nominal wage itself also prints as zero at 12 places in Legacy while the exact-equality counter shows it remains positive.

The short trace records t1鈥?2 and periodic late observations. At t1鈥? for Legacy both-evolve, report wage share falls from 0.696492 to 0.530993, unemployment rises from 0.054216 to 0.257933, while direct-labor sum changes only from 4.240585 to 4.235935 and mean TFP from 1.000341 to 1.001367. The steep early labor deterioration therefore precedes material movement in either technology measure; the late factorial establishes that technology evolution compounds or changes the later path, but not that it initiates the first labor shock. The observed wage-floor bind share is high in all cells. In Legacy it still allows monthly nominal wage declines up to 0.25%, so it is not a constant real-wage floor. This distinction is consistent with the general role of real-wage setting rigidities in labor-market fluctuations, but the model's specific nominal rule is not the mechanism in Blanchard and Gal铆's New Keynesian setup ([NBER working paper 11806](https://www.nber.org/papers/w11806)).

## Hash and reproducibility

The both-evolve seed-42 hashes exactly match the archived v4 trajectory hashes using the same legacy report serialization: Legacy `6bcdba2c2eb05175`; Marxian `e786a3252f904e15`. This verifies the temporary hook did not alter either control path. Each factorial trajectory has 20,000 per-tick exact `net_financial_assets_raw() == 0_i128` checks; the CSV records `max_abs_sfc_raw=0`.

Artifacts:

- `factorial_20k.csv`: eight summary rows, exact SFC counts and trajectory hashes. `exact_zero_nominal_wage_tick_share` is the share of ticks with nominal wage exactly zero (zero in all rows).
- `trace_selected.csv`: t1鈥?2, every 1,000 ticks, and selected technology/floor event ticks; selected trace values use fixed 12-decimal formatting.
- `wage_task2_factorial.rs`: temporary-runner source.
- `engine_diagnostic_freeze.patch`: reversible, debug-build-only engine instrumentation and freeze hook. The production source has been restored; current `engine.rs` SHA256 is `F97EB4EEB47E473AB6B70B8B410F6AEEA1E7FAA836B11BA72335FC5299AFCCE1`.

To reproduce in PowerShell from the repository root, apply the diagnostic patch, copy the runner into the examples directory, and run:

```powershell
$env:VSLANG='1033'
git apply analysis/preset_impl/wage_task2/engine_diagnostic_freeze.patch
Copy-Item analysis/preset_impl/wage_task2/wage_task2_factorial.rs crates/sim-core/examples/wage_task2_factorial.rs
$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_factorial -- analysis/preset_impl/wage_task2
```

Afterward, reverse the patch and remove the temporary example with `git apply -R analysis/preset_impl/wage_task2/engine_diagnostic_freeze.patch` and `Remove-Item crates/sim-core/examples/wage_task2_factorial.rs`. The captured run used that Cargo command; the temporary diagnostic example compiled successfully before the 8 runs. No production-source change remains.
