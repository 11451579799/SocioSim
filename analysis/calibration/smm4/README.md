# SMM4 analysis and reproducibility

This directory records a frozen-input comparability review and the Round 11 attempt to repeat the SMM3 fixed-horizon schedule. It does not replace SMM, SMM2, or SMM3. All data analysis reads only `analysis/calibration/data/raw/fred_*.csv`; `diagnostics.py` writes `frozen_diagnostics.csv` and SHA-256 inventory `input_sha256.csv`.

## Comparability findings

### Capital share and profits

`crates/sim-core/examples/calibration_common/data.rs:94-115` constructs labor share as quarterly-mean compensation divided by `GDI - A041RC1`, and its exact gross-capital-share complement `1 - labor_share`; `crates/sim-core/examples/calibration_common/simulation.rs:172-195` does the same for model wage share.

### Unemployment AR(1)

The local data path converts UNRATE percent to a ratio and averages all three months in each calendar quarter (`crates/sim-core/examples/calibration_common/data.rs:108-112`); model unemployment is summed at each monthly tick and divided by three (`crates/sim-core/examples/calibration_common/simulation.rs:172-195`). The AR(1) diagnostic uses data windows `0..80` and `80..120` (`calibration_common/mod.rs:16`) and model windows `4..84` and `84..124` (`calibration_common/simulation.rs:9`): each fit/holdout slice has 80/40 quarters, but the model slices are indexed separately and shifted four simulated quarters. At `smm_report.rs:91-94`, each side is evaluated on its own slice; `smm_report.rs:17-23` fits OLS slope with intercept over adjacent within-slice quarterly observations (79/39 pairs), with implied intercept `ybar - phi*xbar`. Frozen data yield fit phi 1.0512598593904143, intercept -0.002282972803935135, and holdout phi 0.9780463279741584, intercept -0.00021783619577677577. AR(1) remains unweighted; the objective scores level mean and population SD.

### Search selection and profiles

SMM2 `draws.csv` has 261 evaluated rows, including timing-censored attempts. Its completed-row minimum is one-based ID #253 `profile_plus`, objective 7394.422817991372; #245 `coordinate_3` is 7398.922147376297, 4.499329384925 higher. SMM2 #259 is censored at tick 590 and has no objective. The value 5214.664183758642 belongs to the superseded W1 target/report version, not SMM2. Profile labels describe local probe directions, not selection rules or confirmation; probes at a parameter bound are one-sided and cannot establish an interior optimum.

### Investment / GDP

Frozen `GPDI/GDP` is gross private domestic investment divided by GDP, using two quarterly annual-rate current-dollar BEA series sampled at the first month of each quarter in `crates/sim-core/examples/calibration_common/data.rs:80-115`; frozen means are 0.17649344777373266 (fit, 80 quarters) and 0.1689242369063811 (holdout, 40). The model proxy is monthly gross-investment rate * opening firm capital * opening CPI (`crates/sim-core/examples/calibration_common/simulation.rs:127-129`); its desired rate has fixed-capital depreciation as the baseline plus adjustment terms (`crates/sim-core/src/engine.rs:2088-2105`). It includes replacement investment in that baseline and is not net of depreciation: depreciation is subtracted separately in the capital-stock update, while adjustments can push gross investment below replacement depreciation or below zero. The quarterly gross flow is divided by model nominal GDP. This is CPI-valued versus current-dollar GPDI. GPDI covers private residential and inventory investment; the modeled firm flow excludes those components and government fixed investment. Frozen inputs have no isolated series matching model firm fixed-capital formation and its price basis, so strict GFCF equivalence is not established. This broad GPDI/GDP proxy still enters the existing seven-moment objective; it was not removed or replaced.

## Build and run status

The pristine `49c8cc3` archive was unpacked under ignored `target/round11_b/source`. Cargo with `VSLANG=1033`, `--locked --offline -j1`, and isolated `CARGO_TARGET_DIR` hit a rustc subprocess launch failure. `build_cached.py` then compiled the frozen `sim-core` and both examples successfully with direct rustc using cached read-only `.rlib`s and UTF-8 response files. All build outputs and the temporary `windows.lib` compatibility copy stayed under ignored `target/round11_b`; no production source or dependency was changed.

Reproduce from the repository root:

```powershell
$env:VSLANG = '1033'
python -B analysis/calibration/smm4/build_cached.py
Push-Location target/round11_b/source
../rustc/calibration_moments.exe
../rustc/smm_calibrate.exe
Pop-Location
python -B analysis/calibration/smm4/diagnostics.py
```

The runner executes the SMM3 deterministic schedule (Legacy, seed 42, default policy/ablation, credit anchor On at .30, 240 burn-in + 360 sampled months, 200 ChaCha8 random draws, three coordinate passes, plus/minus 1% profiles). The recorded fixed-horizon run evaluated and completed 259 candidates, with zero failed candidates. It performed 155,400 exact ledger checks across all monthly ticks; maximum residual was zero. See `report.md` for objective values, hashes, boundary profiles, and moment gates. Runtime is diagnostic only.

## Source references (frozen HEAD `49c8cc3`)

- `crates/sim-core/examples/calibration_common/data.rs:78-115`: series loading, quarterly compensation/proprietors' income and utilization/unemployment monthly averages, gross-capital-share complement, first-month GPDI/GDP and CP/GDP.
- `crates/sim-core/examples/calibration_common/simulation.rs:127-145,172-195`: replacement-capital investment flow valued at opening CPI and quarterly aggregation; unemployment is the mean of three monthly ticks.
- `crates/sim-core/examples/calibration_common/smm_report.rs:17-23,97`: intercept OLS AR(1) slope over adjacent within-window quarters and explicit unscored CP/AR(1) diagnostics. The AR(1) intercept is recovered by `ybar - phi*xbar`; its slope uses covariance and variance over 79/39 adjacent pairs.

SMM2's archived winner is #253 `profile_plus` (7394.422817991372); #245 `coordinate_3` is 7398.922147376297. SMM2 #259 is censored at tick 590 and is not an eligible scored row. The 5214.664183758642 value belongs to the superseded W1 target/report version, not SMM2. SMM3 and SMM4 share the same completed global minimum, #248 `profile_minus`, 7163.567848118225.
