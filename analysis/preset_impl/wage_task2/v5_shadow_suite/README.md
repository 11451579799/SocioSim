# V5 shadow suite and promotion evidence

This audit used fresh seed 42, 1, and 2 engines, default policy and ablation, CreditDemandAnchor On at gearing 0.30, and 20,000 ticks per row. Only `legacy` and `sfc_baseline` received the fixed tested pair `task_reinstatement_feedback=0.005`, `real_wage_norm_adjustment=0.02`; the other nine configurations used zero for both parameters. The runner checked `net_financial_assets_raw() == 0_i128` after every tick (660,000 checks total).

The six target rows pass the original strict G3 row criteria, and all 27 non-target trajectory hashes equal their v4 same-key hashes. The whole 33-row audit is **not globally green**: 21/33 rows pass. The unchanged failures are Marxian (3), Ogas (3), state-led developmental (3), and worker cooperative (3). Their pre-existing failures remain visible; no threshold or treatment was changed to make them pass.

| Preset | Seed | F1 | F2 | G3 | Shadow hash | v4 hash | SFC checks | Max raw |
|---|---:|---:|---:|---|---|---|---:|---:|
| legacy | 42 | .02 | .005 | pass | 7ae558af6628b605 | 6bcdba2c2eb05175 | 20,000 | 0 |
| legacy | 1 | .02 | .005 | pass | fd841ec0bab29bde | 6401551b7ebdea70 | 20,000 | 0 |
| legacy | 2 | .02 | .005 | pass | 8a92a3eddfa3aae8 | 41fa5559ea04602b | 20,000 | 0 |
| sfc_baseline | 42 | .02 | .005 | pass | 7ae558af6628b605 | 6bcdba2c2eb05175 | 20,000 | 0 |
| sfc_baseline | 1 | .02 | .005 | pass | fd841ec0bab29bde | 6401551b7ebdea70 | 20,000 | 0 |
| sfc_baseline | 2 | .02 | .005 | pass | 8a92a3eddfa3aae8 | 41fa5559ea04602b | 20,000 | 0 |

The identical Legacy and SFC-baseline results are expected: both have the same physics and default policy. A constructor regression test compares the promoted fresh Legacy state with the historical neutral-constructor-then-apply-Legacy-physics state before tick 1, then compares 32 full TickReports and exact SFC balances. The mechanisms are only used during `step`; they are not consulted while the constructor initializes technology, ledger, or labor state. The same physics fingerprint is asserted for `sfc_baseline`. Thus the shadow configuration is the promoted path for all later ticks, without a duplicate 33-row run.

## Hashes and reproduction

- `suite_20k_shadow.csv` SHA256: `CA4953618A861622E319B5AFD34BBD812498D2ECAE96591DCA30C9069B294BA9`.
- `hash_audit.csv` SHA256: `F24DD65E2D6D4D20B97F0D7A5057D080723626255CEC06FD37365E3714D9B71E`.
- The hash audit is a by-key comparison. It records 33 rows, six targeted passes, 27/27 neutral hash matches, and zero mismatches.

From the repository root in PowerShell:

```powershell
$env:VSLANG='1033'; cargo test -p sim-core promoted_legacy_startup_matches_shadow_configuration_before_first_tick
$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_shadow_suite -- analysis/preset_impl/wage_task2/v5_shadow_suite/suite_20k_shadow.csv
```

The source runner is `crates/sim-core/examples/wage_task2_shadow_suite.rs`. It hashes the same legacy trajectory schema as the v4 runner, with all rows keyed by preset and seed. The new default 2,000-tick Legacy baseline is separately recorded under `v5_baselines/`; historical reference CSVs were not overwritten.
