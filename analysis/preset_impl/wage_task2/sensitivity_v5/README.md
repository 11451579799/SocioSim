# V5 one-at-a-time labor-parameter sensitivity

## Design and accounting

This is a seed-42, 20,000-month OAT readout for the pair already used in the V5 Legacy repair. All runs use fresh engines, default policy and ablation, CreditDemandAnchor On at `g=0.30`, and otherwise unchanged configuration. Five distinct points cover the requested axes; the shared `.005/.02` point is recorded once for each of the two identical configurations (`legacy` and `sfc_baseline`), giving ten rows.

| Point | `task_reinstatement_feedback` | `real_wage_norm_adjustment` | Preset rows |
|---|---:|---:|---|
| T-low | .0025 | .02 | legacy, sfc_baseline |
| T-center | .005 | .02 | legacy, sfc_baseline |
| T-high | .010 | .02 | legacy, sfc_baseline |
| W-low | .005 | .01 | legacy, sfc_baseline |
| W-high | .005 | .04 | legacy, sfc_baseline |

Each measured row has 20,000 exact `net_financial_assets_raw() == 0_i128` checks. Paired Legacy and SFC-baseline rows have identical trajectory hashes at every point, so the missing late-20% wage-share metric was recovered for only one configuration per unique point. For `.005/.02`, it was reused from the existing V5 candidate summary with the same trajectory hash; for the other four points, a Legacy-only readout was compared against and matched to its archived first-pass hash. No parameter point or outcome was substituted.

The runner is `crates/sim-core/examples/wage_task2_shadow_suite.rs`; it has optional `task=<f64>` and `wage=<f64>` overrides for the two targeted configurations. Build once, then run each preset/point from the repository root, for example:

```powershell
$env:VSLANG='1033'; cargo build -p sim-core --example wage_task2_shadow_suite
target/debug/examples/wage_task2_shadow_suite.exe target/oat/legacy_t00025_w002.csv legacy 42 task=0.0025 wage=0.02
target/debug/examples/wage_task2_shadow_suite.exe target/oat/sfc_t00025_w002.csv sfc_baseline 42 task=0.0025 wage=0.02
```

Repeat for the five rows above, changing the two values and output names. Merge the ten one-row outputs, retaining one header, to create `sensitivity.csv`. For this recorded run, first-pass rows are in the ignored `target/oat_sensitivity_v5/`; the four supplemental late-share outputs were also in that directory. The `.005/.02` late-share value came from `analysis/preset_impl/wage_task2/v5_candidates/trial_20k.csv`.

## Observed results

Each paired row is identical in values and hash, so the table reports the unique trajectory once.

| Task feedback | Wage norm | Late-20% wage share | Late-20% unemployment | Late vs early GDP mean | Running-peak max drawdown | Trajectory FNV |
|---:|---:|---:|---:|---:|---:|---|
| .0025 | .02 | 16.236% | 42.046% | −14.968% | 46.350% | `4001f589328bc487` |
| .005 | .01 | 15.618% | 24.003% | −6.167% | 32.145% | `befad9608e7c89bb` |
| .005 | .02 | 34.107% | 22.987% | +6.248% | 34.844% | `7ae558af6628b605` |
| .005 | .04 | 48.353% | 24.037% | +7.737% | 32.683% | `b32a3d32be902f84` |
| .010 | .02 | 30.039% | 25.033% | −22.211% | 52.226% | `fcca5c0b212497e0` |

Across the tested points, the late wage share ranges from 15.618% to 48.353%. Raising the real-wage response from `.01` to `.02` to `.04` at task feedback `.005` raises the share from 15.618% to 34.107% to 48.353%, but the highest measured value remains below 57%. Task feedback is not monotone: at wage response `.02`, the share is 16.236%, 34.107%, then 30.039% as task feedback increases from `.0025` to `.005` to `.010`. These one-seed, five-point comparisons show substantial parameter sensitivity; they do not establish a universal target or justify extrapolating beyond the tested range. In particular, the often-cited 34% result at `.005/.02` is not a structural constant of the model.

## U.S. comparison and measure limits

BEA reports labor's share as 57% in 2023, defined as employee compensation divided by gross domestic income **excluding proprietors' income**, because proprietors' income mixes labor and capital income. The BEA page identifies NIPA Table 1.10 and provides the definition and 1947–2023 series: [BEA labor and capital shares](https://apps.bea.gov/well-being/). This is one accounting convention, not a universal 57–60% target.

As a separate denominator/coverage check, BLS reported a 52.8% nonfarm-business labor share for 2026 Q2; that measure is labor compensation divided by current-dollar nonfarm-business output and includes wages, benefits, pensions, employer social-insurance contributions, and other earnings ([BLS definition and release](https://www.bls.gov/opub/ted/2026/labor-share-at-its-lowest-level-52-8-percent-in-second-quarter-2026.htm)). It differs from the BEA GDI-excluding-proprietors measure in sector boundary and denominator.

The model's `marxian.wage_share` is overwritten with current nominal wage bills plus administration wages divided by current nominal GDP (`engine.rs` near line 2114). It does not add employer benefits or impute proprietors' labor income; its denominator covers the model's full sectoral nominal GDP. Thus the U.S. ratios are a scale comparison, not a direct calibration target. The rise from 15.6% to 48.4% under these tested coefficient changes demonstrates that the outcome is behaviorally tunable; neither the baseline 34.1% nor the higher value should be presented as an invariant structural labor share.

## Artifact

`sensitivity.csv` has 10 rows (one per preset and distinct parameter point), with coefficients, 20,000 exact-SFC checks, maximum raw residual, first/last-window GDP means and change, late-20% wage share and unemployment, max drawdown, hash, row gate, and the source of the wage-share readout. SHA256: `DB773819B815523085B690517100535BFFC659141E01A6EB2CD72EF6EFEBB352`.
