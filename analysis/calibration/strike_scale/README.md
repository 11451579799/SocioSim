# Reality-scale dispute wedge and wage-share correction probe

Status: exploratory calibration evidence, not a promoted preset. The three new
`WorldPhysics` fields used here are neutral by default
(`labor_dispute_labor_loss_scale = 1.0`, `wage_share_target = 0.55`,
`wage_share_adjustment = 0.0`), so no shipped trajectory changes.

## Why

Round 9 showed the political strike wedge `politics.strike_labor_loss` is applied
at face value to monthly labor supply (about 0.199 of the labor force every month in
the KeynesianSfc case) and accounts for 19.6 pp of terminal unemployment. A
reality-scale mechanism must let the same grievance state withdraw a realistic share
of workhours instead of a fifth of the workforce.

The engine now computes
`realized_dispute_loss = (strike_labor_loss * labor_dispute_labor_loss_scale).clamp(0, 0.95)`
and uses `1 - realized_dispute_loss` in the productive-labor cap. Optionally a
lagged wage-bill error correction
`clamp(-wage_share_adjustment * ln(lagged_labor_share / max(wage_share_target, 0.01)), -0.05, 0.05)`
is added to baseline Phillips wage growth.

## Grid

`grid_scale_wageanchor.csv`, 24 rows: 2 presets (Legacy, KeynesianSfc) x 3 scales
(1.0, 0.20, 0.10) x 4 adjustments (0.0, 0.05, 0.10, 0.20). Each row is 20,000 ticks,
seed 42, default policy and ablation, credit demand anchor On with gearing 0.30.
Terminal means are over the last 4,000 ticks. Every row passed 20,000 exact per-tick
SFC checks; `sfc_max_abs` is zero everywhere.

Key rows (unemployment %, wage share %, debt/GDP, peak-to-trough GDP drawdown %):

| preset | scale | adjust | unemp | wage share | debt/GDP | drawdown |
|---|---|---:|---:|---:|---:|---:|
| keynesian_sfc | 1.00 | 0.00 | 23.07 | 52.64 | 0.07 | 25.04 |
| keynesian_sfc | 0.20 | 0.00 | 38.57 | 88.85 | 418.0 | 47.85 |
| keynesian_sfc | 0.20 | 0.20 | 3.87 | 57.18 | 29.51 | 22.03 |
| keynesian_sfc | 0.10 | 0.00 | 38.56 | 88.84 | 418.3 | 48.00 |
| keynesian_sfc | 0.10 | 0.20 | 1.87 | 57.63 | 30.14 | 22.03 |
| legacy | 1.00 | 0.00 | 22.99 | 34.11 | 0.17 | 34.84 |
| legacy | 0.10 | 0.20 | 24.02 | 52.57 | 76.04 | 36.34 |

Reading: shrinking the wedge alone makes wage growth outrun productivity (labor share
88.8% at scale 0.10 or 0.20 with no correction) and debt explodes once the correction
is switched on. The combination keeps unemployment at 1.9-3.9% and the labor share near
57%, but private debt is 30-76x annual GDP, so the binding constraint moves from the
labor market to firm credit and debt service. Legacy unemployment does not respond to
the wedge scale, which confirms the wedge is not its binding constraint.

This is a one-seed, one-window screen. It does not establish that these coefficients
are identified; nothing here is promoted to a preset default.

## Reproduction

`probe.rs` was built and run as `crates/sim-core/examples/strike_scale_probe.rs`
with `VSLANG=1033 cargo run --release -p sim-core --example strike_scale_probe`.
It is kept here because a stale example artifact made `cargo test -p sim-core`
and `cargo build --example strike_scale_probe` disagree about the
`WorldPhysics` field set. To rerun, copy it back into `crates/sim-core/examples/`
(and remove it again afterwards); the analysis directory is not a cargo target.
