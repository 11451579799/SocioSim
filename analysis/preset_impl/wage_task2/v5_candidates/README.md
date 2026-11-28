# Task mechanism candidate runs (V5)

Each row is a fresh seed-42 engine with default ablation/policy, Legacy or Marxian physics, and CreditDemandAnchor On at gearing 0.30. The one fixed candidate pair is `task_reinstatement_feedback=0.005` and `real_wage_norm_adjustment=0.02` (per month); no rate was tuned after observing outcomes. The six trial rows each ran 20,000 months with `net_financial_assets_raw() == 0_i128` after every step.

`real_wage_norm_adjustment` is active only for the Phillips wage regime. At the beginning of each eligible step, the engine uses lagged CPI-deflated nominal wage and lagged realized real GDP per employed worker. It anchors the real wage at its first valid positive opening observation and anchors output per worker at the first valid positive lagged realization. The target is `w_ref_real × (lagged real GDP / lagged employed labor) / initial lagged real GDP per employed labor`. The adjustment `coefficient × ln(target / observed real wage)` is added to existing log wage growth before its unchanged clamps. The denominator uses the engine's employed labor, including production and administration. Older worlds missing the reference fields deserialize to `None`; reference state only starts when the new positive coefficient is active.

`task_reinstatement_feedback` uses the positive lagged employment shortfall from target to increase effective new-task speed only in the direct-labor-saving term. The adjusted speed uses the existing `[0.0001, 0.008]` clamp; task-frontier progression and TFP retain the original, unadjusted speed. At coefficient zero the previous labor-saving expression is used in its original order.

## Fixed seed-42 candidate grid

| Candidate | GDP change, last vs first 20% | Unemployment change (pp) | Late-20% wage share | Terminal-1000 min employment | Debt-positive ticks | G3 row |
|---|---:|---:|---:|---:|---:|---|
| Legacy F1=0, F2=0 | −15.556% | +38.133 | 0 at report precision | 0.097772 | 1,000 | fail |
| Legacy F1=.02, F2=0 | −24.484% | +44.842 | 0.02522 | 0.107405 | 1,000 | fail |
| Legacy F1=0, F2=.005 | −12.786% | −0.779 | 0 at report precision | 0.690744 | 1,000 | fail |
| Legacy F1=.02, F2=.005 | +6.248% | +3.050 | 0.34107 | 0.757940 | 1,000 | pass |
| Marxian F2=0 | −18.866% | +20.112 | 0.003601 | 0.054558 | 1,000 | fail |
| Marxian F2=.005 | −20.763% | −1.304 | 0.03680 | 0.580387 | 1,000 | fail |

G3 remains the unchanged strict row test: finite positive real GDP throughout; last-1,000-month minimum wage share `>0.01`, employment `>0.05`, and debt positive in all 1,000 months; absolute first/last-20% mean GDP deviation `≤10%`; unemployment mean delta `≤5pp`. The lone seed-42 Legacy combined candidate passed all these tests, so it was checked at seeds 1 and 2 before any promotion decision. Both additional rows also passed:

| Seed | GDP change | Unemployment delta | Late-20% wage share | Terminal min wage share | Terminal min employment | Debt-positive ticks | G3 row |
|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | +6.468% | +2.939pp | 0.34271 | 0.320751 | 0.752367 | 1,000 | pass |
| 2 | +6.315% | +3.004pp | 0.34175 | 0.314253 | 0.744622 | 1,000 | pass |

The corresponding unchanged v4 default-axis seed hashes are Legacy `6bcdba2c2eb05175`, `6401551b7ebdea70`, `41fa5559ea04602b` for seeds 42/1/2. The combined candidate trajectories are recorded separately as `7ae558af6628b605`, `fd841ec0bab29bde`, `8a92a3eddfa3aae8`. Other Legacy treatments and the Marxian F2 treatment failed at least one strict G3 row criterion; none is promoted.

## Artifacts and reproducibility

- `trial_20k.csv`: all six seed-42 cells, first/last-20% GDP and unemployment, late wage share/debt, terminal G3 minima, exact SFC counts, per-row trajectory hash and gates. SHA256 `E1C12A74B64D44740C0262CD1E2E9A5A6DFEB82D55873D81BF84CFC5405939B4`.
- `trial_trace.csv`: t1–12 and periodic 1,000-tick readout with wage, share, employment, unemployment, GDP, CPI, debt/GDP, shortage and raw exact-SFC residual. SHA256 `00EF0041A070DB13A3E1A662D6B00D627F9123D7C5D2BAA6F05A9C280514D7A3`.
- `../v5_candidate_seeds12/trial_20k.csv`: seed-1 and seed-2 Legacy combined rows. SHA256 `F8C3162619AF66AC873AEC4BFE5C75B94214DBFB2C9C9F2C5E1EFE2EF87F1394`.

Commands from repo root (PowerShell):

```powershell
$env:VSLANG='1033'; cargo check -p sim-core --example wage_task2_candidates
$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_candidates -- analysis/preset_impl/wage_task2/v5_candidates
$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_candidates -- analysis/preset_impl/wage_task2/v5_candidate_seeds12 seeds=1,2 candidates=legacy_f1_002_f2_0005
```

The trajectory FNV reproduces the existing v4 serializer: it removes only the known appended eight diagnostic keys, verifies their names/order, then hashes the preserved report bytes, exact SFC residual string, and newline. Both candidate runner and trial exports are diagnostic evidence; they are not a second model implementation. The strict 33-row shadow audit and promotion scope are documented beside its output in `../v5_shadow_suite/README.md`.

Literature describes mechanisms, not these calibration values: Acemoglu and Restrepo distinguish task displacement from task reinstatement in “Automation and New Tasks,” *Journal of Economic Perspectives* 33(2), 2019, 3–30. Blanchard and Galí’s real-wage-rigidity formulation is “Real Wage Rigidities and the New Keynesian Model,” *Journal of Money, Credit and Banking* 39(S1), 2007, 35–65, DOI `10.1111/j.1538-4616.2007.00015.x`; this model’s productivity-linked wage norm is a simplified additional behavioral rule, not theirs.
