# CreditDemandAnchor v2 calibration

## Tick 0 to tick 1 check

This is a shadow-target calculation: the anchor is Off and the legacy engine path was not modified. A fresh seed-42 engine used `AblationConfig::default()`, `PolicyPrimitives::default()`, and `PhysicsPreset::KeynesianSfc.physics()` before any step. The probe snapshots tick 0 after setting physics, then performs 200 ticks with an exact raw SFC assertion after every step.

| Quantity | Measurement |
|---|---:|
| Tick 0 real capital `K0` | 626.0000000000001 |
| Tick 0 CPI `P0` | 1.0 |
| Tick 0 nominal capital `K0 × P0` | 626.0000000000001 |
| Tick 0 loans `L0` | 219.10 (raw `219100000`) |
| Target `L*1 = .30 × K0 × P0` | 187.80000000000004 |
| Actual tick 1 loans `L1` | 187.131707 (raw `187131707`) |
| `abs(L*1−L1)/abs(L1)` | 0.00357124407570350 = **0.3571244%** |
| Target check `<2%` | pass |
| Stop check `>5%` | pass; continue to implementation review |
| Tick checks / max absolute raw SFC residual | 200 / `0` |

The earlier supplied financing-structure comparison `186.37/630.27 ≈ 0.2957` is a rounded reference. This fresh tick-aligned run measures `L1/(K0×P0) = 0.29893243929712454`; the `.30` shadow target is within 0.36% using the required lagged capital and CPI basis. The v1 comparison `0.75/0.3505 ≈ 2.14` times capital is retained in §11 as historical context for why that target did not match the baseline financing structure.

The 200 rows contain tick-lagged `K_real`, CPI and loan stock; nominal capital; target debt; post-step actual loans; signed gap; relative deviation; current capital, CPI and reported nominal GDP; and exact raw residual. Later legacy rows have zero debt, so the per-row relative-deviation field is `inf` when its actual-debt denominator is zero. This does not change the tick-1 calibration gate.

## Reproduction

From the repository root in Windows PowerShell:

```powershell
$env:VSLANG='1033'
cargo rustc -p sim-core --example preset_impl_baseline -vv -- --emit=metadata -C metadata=credit_anchor_probe
```

The successful metadata build emitted the current default-feature workspace rlib, Rust compiler path, 141 dependency search paths and one native search path. These exact inputs are preserved in [`rustc_link_inputs.txt`](rustc_link_inputs.txt). The probe was compiled outside the production source tree with that compiler and rlib, then run as:

```powershell
target/credit_demand_anchor_calibration/v2_calibration_probe.exe analysis/credit_demand_anchor/v2
```

The direct `rustc` input was `analysis/credit_demand_anchor/v2/calibration_probe.rs`; it uses `--edition=2024`, `--extern sim_core=<sim_core_rlib>` and every `-L dependency=<dependency_search_path>` plus `-L native=<native_search_path>` listed in `rustc_link_inputs.txt`. The successful executable output was `K0_real=626.00000000000011369 P0=1.00000000000000000 K0_nominal=626.00000000000011369 L0_raw=219100000 Lstar1=187.80000000000003979 L1_raw=187131707 L1_nominal=187.13170700000000579 deviation=0.00357124407570350 under2=true guard5=true ticks=200 checks=200 max_abs_raw=0`.

## Artifacts

- `calibration.csv`: 200 observations plus header; SHA-256 `257dd785fda35a946efe28407ae48fa1e0f5eeeb1d1ce839d1f5aa8437268d22`.
- `calibration_summary.txt`: SHA-256 `30629049ae7771da2313651ff9f5f7635aa02c97a511fda94de38fe51d248f57`.
- `calibration_probe.rs`: SHA-256 `befd0bb76434f3d347d791bbac2c138e165a493d8f3c780e4a6385e334e76b3b`.
- `rustc_link_inputs.txt`: SHA-256 `0963a0cbde40508347e1062445cfaafa98a85c55febc97a6ce280df3c613464d1`.

The v1 directory and its failed calibration outputs remain unchanged. This v2 calibration passes the pre-implementation stop check; it does not substitute for G1, G7, or active-anchor long-run results.

## Ordered implementation gates

### G1: byte-identical legacy report

Command (Windows PowerShell):

```powershell
$env:VSLANG='1033'
cargo run -p sim-core --example preset_impl_baseline -- actual analysis/preset_impl/baseline_actual_credit_anchor.csv
```

The preserved `analysis/preset_impl/baseline_reference.csv` and new output are byte-identical (4,348,826 bytes, 2,001 lines, 131 columns). Both SHA-256 values are `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`; trajectory FNV-1a is `3e709264a4a3eaca`; 2,000/2,000 ticks had exact raw SFC residual 0. The actual output uses a separate filename and does not replace the reference or prior `baseline_actual.csv`.

### G7: all Off trajectories

Command:

```powershell
$env:VSLANG='1033'
cargo run -p sim-core --example preset_suite_longrun -- analysis/preset_impl/suite_20k_credit_anchor_off.csv
```

The runner completed 11 configurations × 3 seeds × 20,000 ticks (660,000 exact checks). By `(preset_id, seed)`, all 33 trajectory FNV-1a hashes match the preserved `analysis/preset_impl/suite_20k.csv`; mismatches: 0; maximum exact residual: 0. New CSV SHA-256: `b1eaf7a68a63990707ea7fed2231dd8468ae8f1bed17ac48d155a1138e2787cc`. The runner's separate historical preset health summary is still `overall=fail` (0/33 under its strict §5 criteria); this does not alter the Off hash-parity result.

### Historical G4 readout (before the stock-gate correction)

Command:

```powershell
$env:VSLANG='1033'
cargo run -p sim-core --example credit_demand_anchor_longrun -- analysis/credit_demand_anchor/v2/g4_credit_demand_anchor.csv
```

Fresh seed-42 engines used default ablation and policy, no scheduled shocks. The two Off controls and six On cases each ran 20,000 ticks with 20,000/20,000 raw SFC checks and max absolute raw residual 0. Columns are last-20% mean actual annual debt/GDP, target debt/GDP, target/lagged nominal capital, wage share, unemployment, and whole-horizon GDP mean drift versus the first 20%. A target ratio is `NA` for Off because no active target is serialized. The table below preserves the original readout; its first health classification used the now-superseded debt/GDP `[0.4,1.2]` band and is historical, not the current v2 stock judgement.

| Preset | Mode / g | Actual debt/GDP | Target debt/GDP | Target / lagged nominal K | Wage share | Unemployment | GDP drift | G4 health bands |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| legacy | Off | 0.00000 | — | — | 0.00000 | 0.88059 | −13.3871% | fail |
| keynesian_sfc | Off | 0.00000 | — | — | 0.52539 | 0.23134 | −0.5283% | fail: debt |
| legacy | On / .20 | 0.11227 | 0.11235 | 0.20000 | 0.00000 | 0.88501 | −12.6800% | fail: debt, wage share, unemployment |
| legacy | On / .30 | 0.16413 | 0.16429 | 0.30000 | 0.00000 | 0.89381 | −15.5563% | fail: debt, wage share, unemployment, output drift |
| legacy | On / .45 | 0.24607 | 0.24635 | 0.45000 | 0.00000 | 0.89801 | −13.2369% | fail: debt, wage share, unemployment |
| keynesian_sfc | On / .20 | 0.05012 | 0.05012 | 0.20000 | 0.52598 | 0.23090 | −0.4878% | fail: debt |
| keynesian_sfc | On / .30 | 0.07487 | 0.07488 | 0.30000 | 0.52636 | 0.23074 | −0.3984% | fail: debt |
| keynesian_sfc | On / .45 | 0.11160 | 0.11162 | 0.45000 | 0.52693 | 0.23042 | +0.1698% | fail: debt |

This first interpretation applied the obsolete `.4–1.2` debt/GDP band, and incorrectly classified all cases as debt-band failures. The v2 stock rule was subsequently corrected; see the current rejudgment below. The raw debt/GDP observations remain unchanged. The accelerator had loan increases and decreases throughout; the report showed zero `rationed_demand` because neither tested preset activates `MonetaryAggregateRule`.

The seed-42 G4 file has 8 data rows and SHA-256 `2a0150ee74e412b508578dee19bddeadc90e8fd72e03820733c6d16bf6b7c266`. Exact per-run loan increase/decrease tick counts and full-precision metrics are in that CSV.

### Current v2 stock-gate rejudgment and three-seed evidence

The current §11 stock test is the last-20%-window arithmetic mean of **actual** monthly `L_t / K^nom_t` in `[0.9g,1.1g]`, with mean annual actual debt/GDP `>0.02`. Here `K^nom_t` is the pre-step lagged real firm capital stock times pre-step CPI; the denominator is not a contemporaneous or aggregate ratio. The target `g` and target debt/GDP remain diagnostics and do not substitute for actual gearing.

The original seed-42 G4 CSV has no per-tick `K^nom` or debt series, so it cannot recover exact mean actual gearing. Its only permitted estimate is the **weighted proxy** `g × mean(actual debt/GDP) / mean(target debt/GDP)`, which weights per-tick gearing by `K^nom / annual nominal GDP`. The CSV records exact mean gearing as `NA` for seed 42 and labels this proxy separately. It must not be read as an exact arithmetic mean or exact stock-gate result. The proxy is within `[0.9g,1.1g]` for all six On cases, and seed-42 mean debt/GDP exceeds `.02`; exact stock status for those six reused rows remains unverified.

Fresh seed 1 and 2 runs capture pre-step lagged nominal capital and post-step exact loan stock each tick, then average each monthly ratio over ticks 16,001–20,000. Each new row has 20,000 exact SFC checks and maximum absolute raw residual 0. Seed-42 rows are reused unchanged, not rerun. Thus the merged 24-key table represents 320,000 new exact ticks plus 160,000 reused seed-42 checks = 480,000 total provenance ticks.

| Preset / target g | Exact mean actual gearing, seeds 1–2 | Seed-42 weighted proxy (exact NA) | Actual debt/GDP range, 3 seeds | Target debt/GDP range, 3 seeds | Wage-share range | Unemployment range | GDP drift range (%) | Exact SFC |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| legacy / .20 | .199825–.199849 | .199861 | .112273–.112278 | .112351–.112376 | .000000 | .885012–.885039 | −12.7551–−12.6800 | 0 |
| legacy / .30 | .299678–.299702 | .299718 | .164131–.164140 | .164285–.164316 | .000000 | .893809–.893815 | −15.5750–−15.5563 | 0 |
| legacy / .45 | .449464–.449495 | .449497 | .246075–.246092 | .246350–.246383 | .000000 | .898006–.898010 | −13.2412–−13.2369 | 0 |
| keynesian_sfc / .20 | .199959–.199966 | .199969 | .050116–.050119 | .050124–.050129 | .525974–.525975 | .230902–.230904 | −.4979–−.4878 | 0 |
| keynesian_sfc / .30 | .299938–.299949 | .299953 | .074870–.074875 | .074882–.074891 | .526361–.526362 | .230738–.230739 | −.4121–−.3984 | 0 |
| keynesian_sfc / .45 | .449907–.449924 | .449930 | .111604–.111612 | .111622–.111635 | .526929–.526930 | .230421–.230423 | +.1470–+.1698 | 0 |

The six exact gearing ranges (seed 1 and 2) pass `[0.9g,1.1g]`; the six seed-42 proxies are also inside that band, but remain approximate. Mean debt/GDP is `>0.02` in all 18 On rows. Wage share and unemployment each pass in all 9 Keynesian On rows and fail in all 9 Legacy On rows; GDP drift passes 15/18 rows and fails in all 3 Legacy `.30` rows. All 18 On rows pass exact SFC. Off rows have target fields `NA`; the two seed-42 Off controls have mean debt/GDP zero, and the new seed-1/2 Off controls have exact mean actual gearing zero.

Across these tested cases the target keeps the measured gearing near `g` and debt/GDP above `.02`, but does not remove the Legacy downturn: its wage share remains zero, unemployment about 88.5–89.8%, and GDP drifts downward about 12.7–15.6%. **本机制不消除明斯基衰退，只保证 gearing 不归零** is the observed scope for the seed-1/2 runs; seed 42 supports that only through the explicitly labeled weighted proxy, not an exact monthly-gearing archive. No universal stability claim follows.

Reproduction commands for the two new seed files and deterministic merge:

```powershell
$env:VSLANG='1033'
cargo run -p sim-core --example credit_demand_anchor_seed_sweep -- analysis/credit_demand_anchor/v2/g4_seed1.csv 1
$env:VSLANG='1033'
cargo run -p sim-core --example credit_demand_anchor_seed_sweep -- analysis/credit_demand_anchor/v2/g4_seed2.csv 2
Get-Content -LiteralPath analysis/credit_demand_anchor/v2/merge_g4_seeds.ps1 -Raw -Encoding utf8 | Invoke-Expression
```

The merge produces `g4_rejudged.csv` (8 preserved seed-42 rows) and `g4_seeds.csv` (24 unique rows with provenance). SHA-256: `g4_seed1.csv` `7dc05dd3dc635f0dffd8908195d04075be70f6d98a6eaf3cf20e8710ce216e51`; `g4_seed2.csv` `185a8b508b015aa11d091cfa7a08fa194809b208aab55edd697641e87292be79`; `g4_rejudged.csv` `2670c12d452da4e49be5b7eb67ef13c4e72b9ff9982b8f7c8bab5e6f30c736f3`; `g4_seeds.csv` `15c41adf8b800d42c03e43283483598620f6573b238e32629febe962feae744d`.

### Gate status and API contract scope

G1 and G7 legacy-neutral checks pass; production Rust and serde were not changed in this finishing pass. G5 is now completed under the explicit follow-up authorization, despite the remaining Legacy wage-share/unemployment failures. `API_CONTRACT.md` and `frontend/src/lib/types.ts` describe `credit_target_stock`, `credit_target_debt_gdp`, `credit_target_gearing`, `credit_gap_to_target`, and `rationed_demand`; exact Money fields remain strings in raw micro-units and are omitted while Off. `physics-presets.ts` includes the canonical Off/.30 mirror fields. No existing frontend debt curve was present, so no new chart or visual component was added. TypeScript and the isolated Vite build results are recorded below.

G5 verification from `frontend/`:

```powershell
npx tsc --noEmit
npm run build -- --outDir ../target/credit_demand_anchor_frontend_verify
```

Both commands exited 0. TypeScript reported no errors; Vite 7.3.8 built 2,412 modules in 12.60 seconds. The build emitted to `target/credit_demand_anchor_frontend_verify`; `frontend/dist` was not used. No debt time-series component existed in the frontend, so the requested no-new-chart condition was followed. Only the existing physics preset fingerprints were extended with `credit_demand_anchor: 'off'` and `credit_target_gearing: 0.30`; there were no layout changes.
