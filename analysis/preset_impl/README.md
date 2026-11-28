# Preset suite implementation evidence

## Pre-edit legacy baseline

Before changing production code, I ran the exact unchanged-default invocation:

```powershell
$env:VSLANG='1033'; cargo run -p sim-core --example preset_impl_baseline -- reference
```

[`baseline_reference.csv`](baseline_reference.csv) contains ticks 1–2,000 from fresh `SimulationEngine::new(42, AblationConfig::default())`, stepped with `PolicyPrimitives::default()` and untouched default/legacy physics. It has 2,000 data rows × 131 columns, 4,348,826 bytes, SHA-256 `024C7CC1DC52F8CB90844B7E534C35904AECF1BCECA418C57415EFD79848A734`, trajectory FNV-1a64 `3e709264a4a3eaca`; every row's exact raw SFC residual is `0`. TickReport numeric and nested metric columns are recursively flattened in sorted key order; serde JSON numeric rendering is round-trip-safe. The reproduction metadata is [`baseline_reference.csv.meta`](baseline_reference.csv.meta).

## G2 suite API and 200-tick checks

Reproduce the five-suite fingerprint/metric table:

```powershell
$env:VSLANG='1033'; cargo run -p sim-core --example preset_suite_verify
```

[`suite_200.csv`](suite_200.csv) has five rows × 39 columns, 15,425 bytes, SHA-256 `28106E7B408FD25675A0029BEA1C71F109A8C2D5B8269D57370E0F3B4ED02FF8`. Full physics and policy fingerprints, claims, not-claimed fields, validation status, shares, and 200-tick mean metrics are included. Each row comes from a fresh seed-42 engine, default ablations, suite physics set once, and the suite's complete `PolicyPrimitives` passed through the ordinary engine step for ticks 1–200. Every suite validates with no warnings, investment utilization sensitivity remains exactly `.030`, shares sum to `1.0`, and 200/200 raw i128 ledger checks equal zero (1,000 checks in total).

| Suite ID | Physics fingerprint (wage / price / credit / bank / tech / budget) | Δ mean GDP % | Δ wage share pp | Δ unemployment pp | Δ annual private debt/GDP pp | Δ utilization pp | status |
|---|---|---:|---:|---:|---:|---:|---|
| `sfc_baseline` | Phillips / excess-demand / endogenous deposits / capital buffer / capital deepening / legacy policy | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | pass |
| `social_democratic` | sticky / cost-plus / endogenous deposits / capital buffer / Schumpeterian / legacy policy | +5.680 | +23.744 | +7.419 | −0.770 | −0.054 | pass |
| `state_led_developmental` | sticky / administered / state quota / capital buffer / Schumpeterian / soft budget | −13.577 | +25.356 | +19.917 | −0.442 | −2.585 | pass |
| `worker_cooperative` | sticky / cost-plus / endogenous deposits / capital buffer / capital deepening / hard budget | −1.162 | +28.106 | +11.907 | −0.750 | +0.658 | pass |
| `market_liberal` | market clearing / flexible Walrasian / reserve constrained / insolvency contagion / exogenous TFP / hard budget | −11.323 | −10.868 | −4.737 | +0.495 | −0.061 | pass |

All deltas use the 200-tick suite mean versus `sfc_baseline`; shares/rates are percentage points, while mean GDP difference is percent. Investment utilization sensitivity and both full serialized fingerprints are present in the CSV, alongside final GDP, nominal GDP, employment, investment rate, CAR, stock index, Tobin Q and EFP.

The shared limitations array records the four existing model constraints: capital plus labor distribution shares cannot exceed one (the residual goes to the state); soft budget forces at least 0.75 bailout, so the configured bailout vector is not selective there; hard rationing disables `rationing_weight`; and hard rationing is incompatible with either flexible-Walrasian prices or market-clearing wages. Every suite also has its own `claims` / `not_claimed` arrays, including the worker-cooperative limit that investment is not labor-controlled.

Source: [`preset_suite.rs`](../../crates/sim-core/src/preset_suite.rs) contains the five definitions and tests; [`lib.rs`](../../crates/sim-core/src/lib.rs) exports the module and resolver aliases. The suite tests verify stable IDs/default baseline, exact §3 fingerprints, share and investment axes, validation, and 200 exact-SFC ticks for each suite. `$env:VSLANG='1033'; cargo test -p sim-core` passed **44/44** tests after the fingerprint equality test was added (the previous suite had 40; four tests are new).

## G3 long-run suite audit (pre-axis state)

Reproduce with:

```powershell
$env:VSLANG='1033'; cargo run -p sim-core --example preset_suite_longrun
```

[`suite_20k.csv`](suite_20k.csv) has 33 rows: six built-in `PhysicsPreset`s with default policy plus five named suites with their paired policy, each fresh engine for seed 42/1/2 and 20,000 ticks. Provenance is explicitly `pre_axis_p2_production_state`; §7 fields remain unimplemented/default-neutral. Every row has 20,000 exact raw i128 SFC checks, maximum absolute residual 0. All 33 runs kept GDP finite and positive every tick; all capital stocks remained finite and positive. No residual failure occurred.

Gate definitions used: bounds means GDP is finite and positive on all ticks; terminal non-absorption requires the *minimum at every tick in ticks 19,001–20,000* to have wage share `>0.01`, employment `>0.05`, and exact raw total loans `>0`; regression compares means over ticks 1–4,000 with ticks 16,001–20,000 and applies `abs(GDP ratio−1)≤10%` plus `abs(unemployment difference)≤5 pp`. These strict rules produce **0/33 overall passes**. The run is evidence of preset/seed gate failures, not a numerical ledger defect. The §5 phrase “deep valley” has no numerical depth threshold; maximum drawdown and time to regain its preceding peak are reported without inventing one.

| Config | GDP bounds pass | terminal non-absorption pass | GDP mean change range | unemployment mean change range | max raw residual |
|---|---:|---:|---:|---:|---:|
| `legacy` | 3/3 | 0/3 | −13.387…−13.246% | +41.357…+41.455 pp | 0 |
| `keynesian_sfc` | 3/3 | 0/3 | −0.536…−0.528% | −0.218…−0.211 pp | 0 |
| `marxian` | 3/3 | 0/3 | −17.734…−17.725% | +21.383…+21.384 pp | 0 |
| `dsge` | 3/3 | 0/3 | −0.468…−0.463% | −0.092…−0.089 pp | 0 |
| `austrian` | 3/3 | 0/3 | −1.161…−1.155% | +0.726…+0.728 pp | 0 |
| `ogas` | 3/3 | 0/3 | −74.523…−74.158% | +18.465…+18.862 pp | 0 |
| `sfc_baseline` | 3/3 | 0/3 | −13.387…−13.246% | +41.357…+41.455 pp | 0 |
| `social_democratic` | 3/3 | 0/3 | −0.673…−0.664% | −0.112…−0.105 pp | 0 |
| `state_led_developmental` | 3/3 | 3/3 | +8.527…+9.482% | −7.837…−7.203 pp | 0 |
| `worker_cooperative` | 3/3 | 0/3 | −84.798…−84.794% | +35.343…+35.354 pp | 0 |
| `market_liberal` | 3/3 | 0/3 | −0.265…−0.263% | −0.261…−0.259 pp | 0 |

The terminal-loan condition passed only for `state_led_developmental` (3/3); the other 30 rows had debt-positive ticks `0/1,000`. Regression passed for 15/33 rows and failed for 18/33; state-led development failed the unemployment band in all three seeds, so no overall row passes. Max-drawdown recovery-to-prior-peak durations were DSGE 158 ticks, Austrian 88, market-liberal 208; the other eight configs had no recovery during 20,000 ticks in all three seeds. These recovery values remain observational because §5 does not quantify “deep”. The exact seedwise values, hashes, gate flags, and residual counts are in the CSV. File: 18,225 bytes, SHA-256 `99E9BC4586F992E8D925AD9F9A4C60A9CD7FBFE5D37827C9AB377F6E68B068A7`.

## Current-snapshot G4/G5 checks

- `G4` commands (repo root, Windows PowerShell):

```powershell
$env:VSLANG='1033'; cargo test -p sim-web
$env:VSLANG='1033'; cargo run -p sim-web -- --smoke
```

`cargo test -p sim-web`: **4 passed, 0 failed**. Exact smoke command was blocked because Cargo could not replace the existing `target/debug/sim-web.exe` (`Access denied`, OS error 5). An isolated `$env:VSLANG='1033'; $env:CARGO_TARGET_DIR='target/preset_smoke_target'; cargo run -p sim-web -- --smoke` attempt failed while compiling `zerocopy` because the toolchain subprocess exited `0xc0000142`. A fresh normal main binary from the exact Cargo invocation was identified by its `.d` file (source `crates/sim-web/src/main.rs`) and run once with `--smoke` as an equivalent command:

```powershell
& 'target/debug/build/sim-web/f3b857cf767b8acd/out/sim_web.exe' --smoke
```

Equivalent smoke output: `Tick=24 | Regions=5 | Corridors=6 | ExactSFC=true | WebRoot=frontend/dist`, exit 0. This is an equivalent smoke pass, not a successful exit of the exact Cargo command. No existing service or port 8787 process was touched.

`G5` commands (working directory `frontend`):

```powershell
npx tsc --noEmit
npm run build
```

Both exited 0; Vite 7.3.8 transformed 2,412 modules. Standard ignored `frontend/dist` output was refreshed, and the final TypeScript shape includes the nine new configuration fields and enum labels.

Round1 pre-axis historical G6: `$env:VSLANG='1033'; cargo test -p sim-core` passed **44/44** (the four P2 suite tests plus the original 40). Round2's final post-axis run and current suite tests are recorded below; the earlier count is retained here only as historical pre-axis evidence.

## Round2 macro closure implementation

The §7 additions are implemented in `crates/sim-core/src/physics.rs` and `engine.rs`; no suite or built-in preset changes its prior numeric configuration. The WorldPhysics additions are `interest_rate_closure` and `nominal_anchor` plus seven scalars: `interest_clearing_sensitivity=0 [0,5]`, `natural_rate_adjustment=0 [0,1]`, `inflation_target=.02 [0,.20]`, `output_gap_weight=.5 [0,2]`, `money_growth_target=.05 [0,.30]`, `price_level_band=.02 [0,.20]`, and `labor_supply_elasticity=0 [0,2]`. Enum defaults are `policy_exogenous` and `endogenous_credit`; each missing field defaults for old saves.

The default branch keeps the legacy policy rate direct, and G1 is a byte-identical 2,000-tick replay over the original 131 numeric/report columns. The macro rate diagnostics are `effective_lending_rate`, `labor_supply_elasticity_effective`, and `nominal_anchor_gap`. Loanable-funds demand is requested wage advances before grant and supply is pre-advance regulatory credit capacity; the fixed spread is zero. The natural-rate branch compares the lagged mean sector operating return/capital ratio, deflated by previous CPI and annualized by 12, with the annual effective lending rate. The inflation rule uses previous CPI inflation ×12 and potential GDP = benchmark value added scaled by current/reference replacement capital. The price-level rule anchors CPI and its activation tick on first use, grows the target path by `(1 + inflation_target/12)` per month, and treats `abs(log(P/P_target)) <= price_level_band` as zero price-level error. Finance receives the effective rate through the existing policy input for both discount and Minsky rate terms; credit interest and investment financing use it directly.

For `monetary_aggregate_rule`, `Δb = money_growth_target/12 − Δv + 0.5(x*−x)`, where `x` is log previous nominal GDP, `x*` is the log nominal-GDP target path anchored at first activation and grown by the annual target, and `Δv` is the change in log nominal GDP/M1. The initial `Δv` is zero because no lagged velocity observation exists. M1 is read immediately before current-tick wage-credit originations. New credit ceiling is the exact fixed-point increment `max(0, M1_pre × exp(Δb) − M1_pre)`; it is therefore zero when Δb is zero and the base is unchanged. Eligible requests are allocated pro rata in exact micro-units; fractional remainder units go in stable sector order. A zero previous M1 permits no originations. This closes wage advances only; no money multiplier or separate base-money stock is represented, and other government credit paths are outside this ceiling.

For positive labor elasticity, after-tax real wage is nominal wage × `(1−income_tax_base)` / CPI (the actual tax rate on payroll payments), divided by persisted `wage_reference`. Participation is current population × current participation base × wage ratio^ε, bounded to `[.20,.95]`; the reference has a 0.1% monthly EMA. The expanded labor force feeds productive labor capacity, the unemployment denominator, and the lagged employment rate used by the Phillips equation. Effective elasticity equals structural ε only in the interior; it is zero at/outside bounds. Old WorldState records default new anchors/history safely; a missing wage reference initializes on first opt-in tick.

G2 tests cover bounds, serde defaults, neutral closure bit identity, exact-SFC anchor runs, the growing PriceLevelTarget path, and the McCallum incremental budget/pro-rata cap. The post-price-trend G2 run passed 49/49; G1 byte parity is re-confirmed below.

### G7 post-axis neutral replay

The final command is `$env:VSLANG='1033'; cargo run -p sim-core --example preset_suite_longrun -- analysis/preset_impl/suite_20k_actual.csv`. It runs the same 11 configurations × seeds 42/1/2 × 20,000 ticks with the new axes at their neutral defaults and writes to a new path; the original `suite_20k.csv` remains untouched. Every completed row records 20,000 exact SFC assertions and the maximum absolute raw residual. The example now accepts an output path and optional configuration/seed filters; without arguments it keeps the original default `suite_20k.csv` behavior.

For the old trajectory fingerprint, the runner verifies that the serialized TickReport suffix consists of exactly the three new root diagnostics in expected order, strips only that appended suffix, then hashes the unchanged legacy TickReport bytes plus the exact residual text. It does not deserialize or reorder the report. Before the full replay, a fresh legacy/seed-42/20,000-tick probe reproduced old hash `de2ec668b5e7daed` exactly with 20,000 checks and max raw zero. The completed replay has 33 rows in `suite_20k_actual.csv`; all 33 trajectory hashes match the preserved reference `suite_20k.csv` row-by-row. It records 660,000 tick checks, max raw residual 0, GDP finite/positive 33/33, terminal-nonabsorption 3/33, strict regression 15/33, and strict combined pass 0/33. The file is 18,159 bytes, SHA-256 `B1EAF7A68A63990707EA7FED2231DD8468AE8F1BED17AC48D155A1138E2787CC`.

Interrupted development runs are explicitly superseded and are not G7 observations: `suite_20k_obsolete_pre_review_partial.csv`, `suite_20k_pre_real_return_fix_partial.csv`, `suite_20k_hash_fields_partial.csv`, and `suite_20k_price_trend_partial.csv`. The first three predate the final reviewed rate/budget/price-trend or hash schema; the third used full new-report JSON bytes and therefore has intentionally non-comparable hashes. The only final G7 evidence is `suite_20k_actual.csv`.

The strict G3 rules remain reported as written in `suite_20k.csv`: 0/33 overall passes, regression 15/33, terminal non-absorption 3/33. For the requested disclosed regime-shift view, only state-led-developmental's unemployment-delta criterion (−7.2 to −7.8 pp) is exempted; GDP bounds remain strict. This changes regression to 18/33 and combined gate to 3/33, while retaining raw strict results. No other metric or suite is waived.

### Final G1/G2/G4/G5/G6 evidence

G1 command: `$env:VSLANG='1033'; cargo run -p sim-core --example preset_impl_baseline -- actual`. `baseline_reference.csv` and `baseline_actual.csv` are both 2,000 rows ×131 columns, 4,348,826 bytes, SHA-256 `024C7CC1DC52F8CB90844B7E534C35904AECF1BCECA418C57415EFD79848A734`, FNV `3e709264a4a3eaca`, exact SFC max raw 0. `cmd /c fc /b analysis\preset_impl\baseline_reference.csv analysis\preset_impl\baseline_actual.csv` reported “no differences encountered.”

Final G2: `$env:VSLANG='1033'; cargo test -p sim-core` — **49 passed, 0 failed**, doc-tests 0. This is after the price-target trend/activation-tick implementation.

Final G4: `$env:VSLANG='1033'; cargo test -p sim-web` — **4 passed, 0 failed**. `$env:VSLANG='1033'; cargo run -p sim-web -- --smoke` failed to replace the pre-existing locked top-level executable (OS error 5). The fresh normal binary produced by that invocation had a `.d` file pointing to `crates/sim-web/src/main.rs`; copying it once to `%TEMP%` and running `--smoke` returned `Tick=24 | Regions=5 | Corridors=6 | ExactSFC=true | WebRoot=frontend/dist`, exit 0. The isolated-target attempt had the known `zerocopy` rustc `0xc0000142` loader failure. No service or port was touched.

Final G5: `npx tsc --noEmit` and `npm run build` in `frontend` both exited 0; Vite 7.3.8 transformed 2,412 modules. G6: no files staged or committed; no frontend `dist`, sim-ui, sim-web source, or API process changed. The API contract and frontend type/fingerprint files are listed in the final status.
