# Credit anchor P1 / v4 evidence

## Scope and conclusion

The production default remains CreditDemandAnchor::On, g=0.30. This P1 pass did not change engine credit or repayment behavior, WorldPhysics defaults, or preset numeric settings. The traced StateQuotaPriority case is explicitly documented as a preset-level limitation in PresetSuite::not_claimed and §11.5.3; it does not claim a healthy debt ratio under the default-On pairing.

All diagnostic Money values ending in _raw are exact Money(i128) micro-money; divide by 1,000,000 for model currency. No raw ledger values were converted through f64 in the audit counters.

## Focused state-led trace

The original v3 state-led values are reproduced exactly for seeds 42, 1, 2. The matched 20,000-tick hashes are 42=6187ef6e6525eb39, 1=8288540c32e421ce, 2=41c5ec99825bdeca; each run asserted exact SFC after every step, 20,000/20,000 checks, max raw residual 0.

| Seed | terminal debt/GDP | L/L* | B requested raw | grants raw | over-B ticks | R_sched raw | R_alloc raw | R realized raw | allocated to zero-debt raw | unrealized ticks |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 42 | 23.455324 | 301.085× | 79,985,060,121 | 40,015,759,820 | 0 | 411,122,344,753 | 364,820,773,522 | 498,670,235 | 364,321,641,319 | 18,098 |
| 1 | 23.133091 | 296.453× | 79,110,151,966 | 39,585,441,163 | 0 | 444,475,590,816 | 396,368,576,676 | 402,363,466 | 395,965,714,619 | 18,643 |
| 2 | 23.070537 | 295.821× | 78,900,958,007 | 39,481,700,114 | 0 | 443,075,232,732 | 395,361,245,512 | 406,384,937 | 394,954,139,620 | 18,669 |

Across all 60,000 audited ticks there were zero total-grant-over-B ticks, zero per-sector allocation overruns, zero sector-capacity overruns, zero reserved-quota overruns, zero ordinary-pool overruns, and zero extra-grant-over-ΔLd ticks. The detailed three-row counter output is state_led_credit_audit.csv; selected raw trace rows are in state_led_trace_snapshots.txt.

The first observed L/L* crossing above 100× occurs at tick 9,361 / 8,545 / 8,590 for seed 42 / 1 / 2. At seed42 tick 9,363: L_open=13,038.328736, L*=130.402260, B_inv=5.026078, ΔLd=0, B=5.026078, actual payroll grants=2.513039. PublicServices (sector 10) alone has 13,040.841775 debt and zero surplus; the other sectors have positive aggregate repayment surpluses but zero outstanding debt. R_sched=22.499210 and R_alloc=22.499210, while same-sector repayment realizes 0.

At tick20,000 seed42, lagged capital is 429.155231, CPI=1.0, target loan stock=128.746569, actual loan stock=38,761.233845. Real GDP=134.946682, nominal GDP=137.721559, target debt/GDP=.077903, actual debt/GDP=23.455324. Thus the scale difference comes from L/L*≈301, not a CPI/nominal-GDP denominator blowup.

Code path: engine.rs computes the target and B at lines 873–882 and 1233–1266; it computes aggregate R_sched and distributes it by sector surplus at 1738–1768, then executes same-sector repayment at 1813–1848. sfc.rs:515–525 caps repayment to that same sector's loan and deposits. sectors.rs:58–63 identifies PublicServices as a necessity sector, and engine.rs:1304–1319 grants it its own capacity while non-necessity sectors share ordinary capacity. The trace shows no grant cap violation; repayment cash is allocated to sectors with no loan to repay. The implementation retains the preset unchanged and marks the limitation rather than introducing undocumented cross-firm repayment transfers or a hard debt ceiling.

## Reproduction

Windows PowerShell commands, CPU/default features:

~~~powershell
$env:VSLANG='1033'
$env:SOCIO_TRACE_CREDIT='1'
cargo run -p sim-core --example preset_suite_longrun -- analysis/preset_impl/v4/trace_state_seed42.csv state_led_developmental 42 > analysis/preset_impl/v4/trace_seed42_stdout.log
# Repeat with output trace_state_seed1.csv and seed 1, then trace_state_seed2.csv and seed 2.
~~~

The trace was emitted by temporary environment-gated diagnostic-only probes in engine.rs. Those hooks have been removed; the saved summary and selected snapshots remain under v4. Each captured run’s summary CSV reproduces the corresponding v3 FNV.

The explicit Off regression is a Rust test, engine::tests::explicit_credit_anchor_off_reproduces_legacy_131_column_trajectory. It uses seed42, default policy/ablation, sets anchor Off, performs 2,000 exact-SFC ticks, hashes the historical 131-column row schema (129 flattened report fields after excluding the three previously diagnosed fields), and asserts FNV 3e709264a4a3eaca.

The complete v4 default-On 33-row long-run audit is written to suite_20k_v4.csv with provenance credit_anchor_default_on_v4_stateled_limited; each row runs 20,000 exact-SFC-checked ticks. All 33 same-key trajectory hashes match v3, including the three state-led rows. See the final status below.

## Final checks

- Targeted explicit-Off regression: passed, 1 test.
- Full `$env:VSLANG='1033'; cargo test -p sim-core`: 53 passed, 0 failed.
- Full v4 run completed: 33 rows / 660,000 tick checks, max exact raw residual 0; same-key FNV hashes match v3 for 33/33 rows. CSV SHA-256 `67f76e61e4af7126a1a9c82d6a0f604c3e28edbb1a05e4518753c0ff441f5f18`.

### Final full-suite result

The uninstrumented run completed all 11 presets × seeds 42/1/2 (33 unique rows; 660,000 exact tick assertions). Every row has `max_abs_sfc_residual_raw=0`, and each `(preset_id, seed)` trajectory FNV equals its v3 counterpart (33/33), because the P1 choice documented here changed metadata only and left model behavior unchanged. The output is `suite_20k_v4.csv` (SHA-256 `67f76e61e4af7126a1a9c82d6a0f604c3e28edbb1a05e4518753c0ff441f5f18`).

The runner's unmodified G3 strict gates report GDP finite-positive 33/33, terminal nonabsorbing 18/33, regression band 15/33, and overall 15/33. State-led seeds 42/1/2 all pass terminal nonabsorbing but fail the unchanged GDP-regression band: 91.402963%, 13.378068%, and 15.788559%; their terminal annual debt/GDP values are 23.455324, 23.133091, and 23.070537, wage shares are .507550/.505614/.505621, and unemployment is .252066/.252139/.252146. These failures are reported as model outcomes, not repaired by a debt ceiling or cross-firm repayment.

Money scaling: 364,321,641,319 raw micro-money equals 364,321.641319 model currency (364.322 thousand), not millions. Similarly 395,965,714,619 and 394,954,139,620 raw equal 395,965.714619 and 394,954.139620 model currency. The targeted Off regression and full test command are recorded above; no temporary production tracing remains.
