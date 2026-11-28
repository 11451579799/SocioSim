# Credit-demand anchor calibration checkpoint

## Result

The guard failed, so no production implementation or later acceptance gate was run. The source observations are in [`calibration.csv`](calibration.csv), and the probe is [`calibration_probe.rs`](calibration_probe.rs).

| Quantity | Result |
|---|---:|
| Preset / seed | `keynesian_sfc` / `42` |
| Completed paired observations | 200 |
| Exact SFC checks / max absolute raw residual | 200 / `0` |
| `mean(K_real,t × CPI_t / (12 × nominal_GDP_t))` | 0.35048547801253216 |
| Fixed `ν_K` | 0.05 |
| `ν_Y = 0.75 − 0.05 × mean` | 0.73247572609937339 |
| `abs(ν_Y − 0.40)` | 0.33247572609937337 |
| Guard `0 < ν_Y < 1` | pass |
| Guard `abs(ν_Y − 0.40) <= 0.15` | **fail** |

At each completed tick `t`, the probe samples the same observation instant: summed real replacement capital `K_real,t` from the 12-sector `firm_capital_stock`, engine CPI `P_t`, and `TickReport.nominal_gdp_t`. It computes nominal replacement capital `K_real,t × P_t` and annual nominal GDP `12 × nominal_GDP_t`; the ratio is dimensionless. These paired observations are lagged inputs to the next tick's target debt calculation. Accounting remains exact `Money(i128)`; every tick asserted raw SFC residual `0_i128`.

## Reproduction

From the repository root in Windows PowerShell:

```powershell
$env:VSLANG='1033'
powershell -NoProfile -ExecutionPolicy Bypass -File analysis/credit_demand_anchor/run_calibration.ps1
```

The script builds metadata for the existing baseline example to obtain the current workspace's exact default-feature `sim_core` rlib and native/dependency search paths, then compiles and runs the standalone probe without modifying example or production source. The equivalent preparation command is:

```powershell
$env:VSLANG='1033'
cargo rustc -p sim-core --example preset_impl_baseline -vv -- --emit=metadata
```

The standalone manifest attempts were not used: an external manifest attempted crates.io access, and an isolated-target offline build hit the known `zerocopy` rustc loader failure. The recorded result came from a successful manual direct-rustc compile against the workspace rlib and its actual compiler search paths (`target/debug/build/sim-core/281a69cf3c0b2172/out/libsim_core-281a69cf3c0b2172.rlib`, 141 dependency search paths, and one native search path). The first invocation of the convenience script stopped on Cargo's read-only last-use database warning before compiling/running; its error handling was corrected afterward, but it was not rerun after the calibration guard failed. The hashes below identify the successful manual run's data and probe source.

## Artifact hashes

- `calibration.csv` — 201 lines including header; SHA-256 `7eb5bbc24e18118c533a637c253eb88a725f940ecc0e9c9817f63897b5237a56`.
- `calibration_probe.rs` — SHA-256 `7782a38ae43ab88ae07be4f34d8a3d113290185c608522d41ee5fbc7b04a862f`.
- `calibration_summary.txt` — SHA-256 `edb7fed0cce35a53d3eec529bc307775eed4b7f5f417d1502581b2e16990a437`.

The measurement and stop condition are recorded in §11.5 of `docs/preset-suite-design.md`. No G1/G7 or On-versus-Off run was started.
