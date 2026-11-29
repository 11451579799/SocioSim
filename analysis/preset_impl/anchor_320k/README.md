# reality_anchored 320,000-tick three-seed long run (G5 evidence)

Clears the long-outstanding P1 item `G5 五字段 3 seed 320k 对照`: the five credit-anchor
diagnostics exposed by `TickReport` (frontend already wired) are now tracked over
320,000 ticks per seed, with a per-tick SFC assertion, so the 20,000-tick baselines can be
checked for horizon drift.

## Tool and configuration

- Runner: `crates/sim-core/examples/anchor_320k.rs` (release build).
  `anchor_320k <out_dir> [seed] [ticks]`, defaults `seed=42`, `ticks=320000`.
- Configuration: `PresetSuite::by_id("reality_anchored")` — the sixth named suite
  (KeynesianSfc physics, dispute labor-loss scale 0.10, wage-share target 0.55 /
  adjustment 0.20, payroll credit ceiling 1.00) with the suite policy, default ablation,
  credit demand anchor On with g = 0.30.
- Each tick asserts `ledger.net_financial_assets_raw() == 0`; the run aborts on any nonzero
  residual. Max observed residual: 0 raw for all three seeds (960,000 checked ticks).
- Every 1,000 ticks writes `samples_seed<seed>.csv` with the five diagnostics plus macro;
  at the end writes `summary_seed<seed>.csv` and one console line with the trajectory hash
  (FNV-1a 64 over `TickReport::legacy_market_bytes()`, i.e. the hash payload without the
  monthly candle extremes).

## Results (terminal tick; all three seeds)

| seed | terminal GDP | unemployment | wage share | private debt / GDP | max drawdown | hash |
|---|---|---|---|---|---|---|
| 42 | 162.607505 | 6.796699% | 55.653719% | 101.186% | 21.741% | `6f9f0467c2e0352f` |
| 1  | 162.479763 | 6.751633% | 55.660695% | 100.277% | 22.293% | `16ee3ca934f7b564` |
| 2  | 162.603746 | 6.798880% | 55.651301% | 100.421% | 21.953% | `12b1162bc5a94ab3` |

Five credit-anchor diagnostics (sampled every 1,000 ticks):

| seed | max abs rationed demand (raw) | max credit_target_debt_gdp | credit_target_gearing | months with gap > 0 | months with rationing > 0 |
|---|---|---|---|---|---|
| 42 | 5,429,254 | 10.133% | 0.3 (min = max) | 319 / 320 | 313 / 320 |
| 1  | 5,427,019 | 10.136% | 0.3 (min = max) | 319 / 320 | 314 / 320 |
| 2  | 5,431,487 | 10.136% | 0.3 (min = max) | 319 / 320 | 314 / 320 |

`MONEY_SCALE = 1_000_000`, so max rationed demand ≈ 5.43 currency per month, about 3.2% of
monthly nominal GDP (≈169 currency at this price level).

## No horizon drift: last 100,000 ticks vs the 20,000-tick baseline

| metric | 20k baseline (seed 42, `analysis/preset_impl/v8_reality_anchored.csv`) | 320k last 100k mean (seed 42) |
|---|---|---|
| real GDP | 162.620 (last tick) | 162.568 |
| unemployment | 6.796% | 6.817% |
| wage share | 55.650% | 55.653% |
| private debt / GDP | 100.768% | 101.002% |

The 20k window is representative of the long-horizon stationary state on these five metrics;
there is no slow drift, no debt explosion and no regime flip between 20k and 320k ticks.

## Interpretation of the five diagnostics

- `credit_target_gearing` sits exactly at g = 0.30 (min = max over all 320 sampled months),
  as the target definition L* = g·K_nom implies.
- `credit_target_debt_gdp` stays in 7.8–10.13% and ends near 8.0%: the anchor's target stock is
  small relative to the observed private-debt/GDP of about 100%.
- `credit_gap_to_target` is positive in 319/320 sampled months: actual loans sit above target,
  so the anchor is not the binding financing channel most of the time.
- `rationed_demand` is nonzero in 313–314/320 sampled months, with a maximum of about 3.2% of
  monthly GDP: the anchor rations a little demand almost every month, but this is a small
  flow. This is consistent with round 10's attribution (the loan stock is built from
  wage-gap financing, not from anchor loans).

## Determinism

The parallel first pass and the serial rerun produced identical summary hashes for all three
seeds (`6f9f0467c2e0352f`, `16ee3ca934f7b564`, `12b1162bc5a94ab3`), i.e. the run is
bit-reproducible. Console lines are in `rerun_seed<seed>.log`.

## Reproduction

```powershell
$env:VSLANG = 1033
cargo build --release -q -p sim-core --example anchor_320k
./target/release/examples/anchor_320k.exe analysis/preset_impl/anchor_320k 42 320000
```

## What this does not claim

- Only the default `reality_anchored` configuration is measured; no counterfactual
  anchor-Off or parameter sweep at 320k.
- The diagnostics are model-internal accounting quantities; they are not validated against
  external credit-register data.
- 320,000 ticks is a stationarity check, not historical validation and not evidence that the
  calibrated parameters are structurally identified.
