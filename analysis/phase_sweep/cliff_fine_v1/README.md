# Fine sweep of the investment-utilization cliff, 0.0750–0.0780 (20k and 60k ticks, 3 seeds)

Clears the second outstanding P1 item: the 0.075–0.078 refinement of the
`investment_utilization_sensitivity` cliff. The earlier 2,000-tick sweep identified the
trough/no-trough split at 0.0765 vs 0.0770; a single 60k run at 0.0770 collapsed. This sweep
fills the interval, adds two more seeds and repeats the full grid to 60,000 ticks.

## Tool and configuration

- Runner: `crates/sim-core/examples/cliff_fine_sweep.rs` (release build).
  `cliff_fine_sweep <out.csv> [seed] [ticks]`, defaults `seed=42`, `ticks=20000`.
- Base: built-in `PhysicsPreset::KeynesianSfc.physics()` with `PolicyPrimitives::default()`,
  default ablation. Only `investment_utilization_sensitivity` is overridden. The credit
  demand anchor is at its default (On, g = 0.30).
- Grid: 0.0750, 0.0756, 0.0762, 0.0768, 0.0769, 0.0771, 0.0772, 0.0774, 0.0780.
  (The 20k pass used the six-point grid 0.0750/0.0756/0.0762/0.0768/0.0774/0.0780.)
- Seeds: 42, 1, 2. Ticks: 20,000 for the first grid, 60,000 for the refined grid.
- Per tick the runner asserts `ledger.net_financial_assets_raw() == 0`; every run reports
  `max_abs_sfc_residual_raw = 0` (1.98M checked ticks in total across both passes:
  360k + 1.62M).
- The hash column is FNV-1a 64 over `TickReport::legacy_market_bytes()` (hash payload
  without the monthly candle extremes).

## Result at 20,000 ticks (six-point grid)

| sensitivity | seed 42 terminal GDP | seed 1 | seed 2 | branch |
|---|---|---|---|---|
| 0.0750 | 135.9407 | 135.9425 | 135.9464 | stable |
| 0.0756 | 135.9363 | 135.9391 | 135.9436 | stable |
| 0.0762 | 135.9319 | 135.9358 | 135.9410 | stable |
| 0.0768 | 135.9279 | 135.9323 | 135.9384 | stable |
| 0.0774 | 28.8040 | 28.8099 | 28.8179 | collapsed |
| 0.0780 | 28.5882 | 28.5939 | 28.6016 | collapsed |

At 20k the two branches differ in terminal GDP by a factor of about 4.7 (135.93 vs 28.8),
in terminal unemployment (22.99% vs 85.62%) and in wage share (52.65% vs 46.40%), but they
are almost identical in the mid-run trough: `min_gdp` 12.4–12.6 and max drawdown 92.4–92.6%
on both sides, and `first_breach_half_tick` moves smoothly from 743 to 620 across the grid.
The branch is a recovery vs no-recovery distinction, not a difference in depth of the
initial contraction.

## Result at 60,000 ticks (refined grid)

| sensitivity | seed 42 terminal GDP | seed 1 | seed 2 | branch |
|---|---|---|---|---|
| 0.0750 | 135.9470 | 135.9449 | 135.9463 | stable |
| 0.0756 | 135.9443 | 135.9424 | 135.9435 | stable |
| 0.0762 | 135.9415 | 135.9398 | 135.9410 | stable |
| 0.0768 | 135.9391 | 135.9367 | 135.9384 | stable |
| 0.0769 | 135.9387 | 135.9363 | 135.9380 | stable |
| 0.0771 | 28.8606 | 28.8648 | 28.8670 | collapsed |
| 0.0772 | 28.8244 | 28.8284 | 28.8308 | collapsed |
| 0.0774 | 28.7520 | 28.7564 | 28.7585 | collapsed |
| 0.0780 | 28.5378 | 28.5418 | 28.5438 | collapsed |

The branch boundary is bracketed to (0.0769, 0.0771]: all three seeds are on the stable branch
at 0.0769 (terminal GDP 135.936–135.939) and on the collapsed branch at 0.0771 (terminal GDP
28.861–28.867). The collapsed branch stays collapsed from 20k to 60k (28.80 at 20k, 28.75–28.87
at 60k) and the stable branch stays stable (135.93 vs 135.94), so neither is a finite-time
transient over this window.

## Observations

- The cliff is a genuine two-attractor split in the deterministic dynamics: the same seed,
  same policy and same all other parameters, with a 0.0002 change in one coefficient, lands on
  two different long-run states, reproducibly across three seeds. This is the "real phase
  transition rather than monotone divergence" evidence that was owed.
- Within each branch the response is smooth and monotone: stable-branch terminal GDP falls
  slightly and collapsed-branch terminal GDP falls slightly with higher sensitivity; the
  discontinuity is at the branch boundary, not in the middle of a branch.
- Terminal-state diagnostics are required to classify the branch. `min_gdp`,
  `max_drawdown` and `first_breach_half_tick` are nearly identical on both sides at 20k and
  would misclassify if used alone.
- The built-in default `investment_utilization_sensitivity` is 0.030
  (`crates/sim-core/src/physics.rs:273`), far below the cliff, so this cliff does not affect the
  submitted suite baselines; it constrains how far the parameter may be raised. The 0.075–0.078
  range is where the earlier phase-sweep pilots placed the parameter, not a default.

## Reproduction

```powershell
$env:VSLANG = 1033
cargo build --release -q -p sim-core --example cliff_fine_sweep
# 20k pass (six points)
./target/release/examples/cliff_fine_sweep.exe analysis/phase_sweep/cliff_fine_v1/summary_seed42.csv 42 20000
# 60k pass (nine points)
./target/release/examples/cliff_fine_sweep.exe analysis/phase_sweep/cliff_fine_v1/ticks60k/summary_seed42.csv 42 60000
```

## What this does not claim

- The bracket is (0.0769, 0.0771] on this grid and resolution; a further refinement and a
  bifurcation analysis (eigenvalues / continuation methods) were not attempted.
- Only the built-in KeynesianSfc base with default policy is swept; the cliff location under
  other presets or with the reality_anchored parameter overrides is not measured.
- 60k ticks is a finite horizon; "no recovery" is established for 60k ticks, not proven
  asymptotically.
