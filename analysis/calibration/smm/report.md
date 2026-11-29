# W1 simulated moment matching

## Search and data

The calibration uses `PhysicsPreset::Legacy`, CreditDemandAnchor On, default policy/ablations, simulation seed 42, 240 burn-in months and 360 sampling months (120 quarters). The preset uses wage indexation 0.25, external finance elasticity 0.9, task reinstatement feedback 0.005 and real-wage norm adjustment 0.02. The four quarters immediately before sampling supply lag context for the wage growth rate. Both empirical windows evaluate the same model moments from all 120 sampling quarters. Selection uses the fit window alone. The holdout is a stationary-moment comparison across a separate historical window.

Search seed 42 generates 200 uniform draws using ChaCha8. Three coordinate rounds use fractional steps of [0.1, 0.05, 0.025] of each parameter range. The sensitivity runs perturb one parameter at a time by up to 1% of its search range. Profile results are diagnostic.

The frozen local FRED inputs and their hashes are recorded in [the calibration report](../../../docs/calibration-report.md). All levels are fractions. Full-window empirical labor share was 58.84% on average and ranged from 56.09% to 61.46%. First-month pairing gives the reference benchmark of 58.59% (55.80% to 61.36%). Labor compensation and proprietors' income in the frozen inputs are monthly annual rates; the primary quarterly target averages each flow over the three months before forming a ratio with quarterly GDI. Monthly TCU and UNRATE also require all three months. The ECI level starts at 2001Q1 and first usable YoY growth is 2002Q1.

The unemployment AR(1) is OLS with an intercept and both quarters in the window. The nominal wage regression uses an intercept and one-quarter-lagged unemployment. Subtracting a fixed unemployment reference from the predictor leaves the slope unchanged. YoY growth is `index[t] / index[t−4] − 1`. The holdout wage regression uses observed pre-holdout quarters for lags. Mean HAC scores are centered observations. Regression scores are `centered_x × residual / Var(x)`. The Bartlett kernel uses lag four. All fourteen empirical HAC SE are available. The diagonal objective sums `((model − data) / SE)^2`. The score correlations below are diagnostic and the objective uses the diagonal weights.

### Data and model proxies

| Moment | Empirical series | Model observable |
|---|---|---|
| Labor share | `W209RC1/(GDI−A041RC1)`, employee compensation net of proprietors’ income in the denominator | GDP-weighted model wage share within each quarter. This is a wage bill including administrative wages over model GDP, using the engine’s reported share. Coverage differs for employer benefits and proprietors. |
| Investment/GDP | `GPDI/GDP`, including fixed investment and inventory investment | Quarterly sum of `gross_investment_rate × opening replacement capital × opening CPI` over quarterly nominal GDP. CPI gives an explicit nominal valuation of modeled replacement capital formation. Coverage excludes BEA inventory investment and uses household CPI as a price proxy. The engine’s gross investment flow is signed. |
| Credit/GDP | `QUSPAM770A`, BIS percentage divided by 100 | Quarter-end model bank loans divided by the actual trailing 12 monthly nominal GDP flows. The BIS series includes household, non-profit and non-financial corporate credit from all lenders. The model mostly lends to firms through its banking sector. |
| Capacity utilization | Quarterly average of monthly Fed `TCU` | Quarterly average of the reported utilization, an arithmetic mean over the model's 12 production sectors. Fed coverage is industrial production. |
| Unemployment AR(1) | Quarterly average of monthly CPS `UNRATE` | Quarterly average of the model's unemployment measure with its internal labor force and production/administrative employment. |
| Wage-growth slope | `ECIALLCIV`, all civilian total compensation | Quarterly average nominal model wage, with the same nominal YoY growth regression. The frozen inputs omit the protocol's separate price series, so both slopes omit the lagged inflation control. ECI coverage differs from private wages and salaries and the model wage. |
| Profit/GDP | `CP/GDP`, corporate profits after tax without IVA/CCAdj | Sum of monthly operating surplus divided by summed nominal GDP. Operating surplus is reconstructed from `surplus_value_rate × employed_labor × nominal_wage`, with small differences from rounding of the engine’s wage bill. Model surplus deducts inputs, wages, depreciation and product taxes, and is measured before interest and corporate income tax. GDP is the agreed proxy denominator because the protocol's private nonresidential current-cost capital stock is unavailable in the frozen files. |

## Weighted objective moments

### 1990Q1-2009Q4

Objective 34068.7379 → 5216.6716 (-84.69%).

| Moment | Data | HAC SE | Observations | Baseline | Baseline z | Best | Best z |
|---|---:|---:|---:|---:|---:|---:|---:|
| labor_share_mean | 0.597189 | 0.002441 | 80 | 0.313618 | -116.19 | 0.642654 | +18.63 |
| investment_gdp_mean | 0.176493 | 0.003850 | 80 | 0.069823 | -27.71 | 0.038922 | -35.73 |
| private_credit_gdp_mean | 1.388688 | 0.044404 | 80 | 0.140091 | -28.12 | 0.437047 | -21.43 |
| capacity_utilization_mean | 0.799488 | 0.008710 | 80 | 0.481052 | -36.56 | 0.743971 | -6.37 |
| unemployment_ar1 | 1.051260 | 0.048497 | 79 | 1.001842 | -1.02 | 1.028729 | -0.46 |
| wage_growth_unemployment_slope | -0.375321 | 0.097975 | 32 | -2.757203 | -24.31 | -0.305365 | +0.71 |
| profit_gdp_mean | 0.068589 | 0.004337 | 80 | 0.635395 | +130.69 | 0.309750 | +55.61 |

### 2010Q1-2019Q4

Objective 152204.5908 → 25052.6426 (-83.54%).

| Moment | Data | HAC SE | Observations | Baseline | Baseline z | Best | Best z |
|---|---:|---:|---:|---:|---:|---:|---:|
| labor_share_mean | 0.570806 | 0.001160 | 40 | 0.313618 | -221.66 | 0.642654 | +61.92 |
| investment_gdp_mean | 0.168924 | 0.004175 | 40 | 0.069823 | -23.73 | 0.038922 | -31.14 |
| private_credit_gdp_mean | 1.538050 | 0.011852 | 40 | 0.140091 | -117.95 | 0.437047 | -92.89 |
| capacity_utilization_mean | 0.766691 | 0.004919 | 40 | 0.481052 | -58.07 | 0.743971 | -4.62 |
| unemployment_ar1 | 0.978046 | 0.008730 | 39 | 1.001842 | +2.73 | 1.028729 | +5.81 |
| wage_growth_unemployment_slope | -0.134599 | 0.028847 | 40 | -2.757203 | -90.91 | -0.305365 | -5.92 |
| profit_gdp_mean | 0.104096 | 0.001915 | 40 | 0.635395 | +277.40 | 0.309750 | +107.38 |

## Unweighted companion summaries

GDP growth is the within-window change in log nominal GDP. Annual labor shares are averages of four consecutive quarterly shares. Quarterly investment/GDP log changes require positive ratios in adjacent quarters. The companion employment rate is the complement of the reported unemployment measure.

| Moment | Data fit | Data holdout | Baseline model | Best model |
|---|---:|---:|---:|---:|
| Labor share, quarterly min | 0.572588 | 0.560864 | 0.303865 | 0.546268 |
| Labor share, quarterly max | 0.614629 | 0.577073 | 0.337740 | 0.672830 |
| Labor share, SD of quarterly change | 0.003572 | 0.003184 | 0.000546 | 0.001203 |
| Labor share, SD of annual change | 0.006680 | 0.002967 | 0.002194 | 0.004662 |
| Investment/GDP, SD | 0.016854 | 0.013000 | 0.015227 | 0.002223 |
| Investment/GDP, SD of quarterly log change | 0.028434 | 0.017683 | 0.008869 | 0.024757 |
| Investment/GDP, covariance with GDP log growth | 0.000049 | 0.000004 | -0.000033 | 0.000002 |
| Credit/GDP, covariance with GDP log growth | -0.000443 | 0.000018 | -0.000174 | -0.000344 |
| Capacity utilization, SD | 0.038953 | 0.017229 | 0.100746 | 0.026178 |
| Capacity utilization, AR(1) | 1.011737 | 0.788667 | 0.994730 | 0.946248 |
| Unemployment, mean | 0.056521 | 0.062208 | 0.203029 | 0.261401 |
| Unemployment, SD | 0.012666 | 0.020764 | 0.005543 | 0.023373 |
| Employment, mean | 0.943479 | 0.937792 | 0.796971 | 0.738599 |
| Unemployment ≤4%, longest run (quarters) | 3.000000 | 7.000000 | 0.000000 | 0.000000 |
| Unemployment ≥7%, longest run (quarters) | 7.000000 | 15.000000 | 120.000000 | 120.000000 |
| Profit/GDP, SD | 0.018534 | 0.006645 | 0.009366 | 0.030965 |

### Simulation window stability

These diagnostics split the same 120 sampling quarters into two 60-quarter blocks. Values from the full sampling period enter the objective.

| Moment | Baseline first half | Baseline second half | Best first half | Best second half |
|---|---:|---:|---:|---:|
| labor_share_mean | 0.312061 | 0.315175 | 0.619444 | 0.665865 |
| investment_gdp_mean | 0.057017 | 0.082630 | 0.040317 | 0.037526 |
| private_credit_gdp_mean | 0.113317 | 0.166865 | 0.220790 | 0.653303 |
| capacity_utilization_mean | 0.570812 | 0.391293 | 0.725024 | 0.762917 |
| unemployment_ar1 | 0.982231 | 1.007767 | 0.708467 | 1.033007 |
| wage_growth_unemployment_slope | -0.256113 | -4.773900 | -1.910957 | -0.065495 |
| profit_gdp_mean | 0.636242 | 0.634549 | 0.332153 | 0.287346 |

## Search result and timing

The baseline is draw #1, trajectory fingerprint `bafe309331777fe3`. The selected point is draw #245, trajectory fingerprint `9023adce0f452ee1`. Each successful draw passed 240 burn-in and 360 sampled monthly exact ledger checks. Its residual was zero at every check. A fingerprint uses FNV-1a over little-endian bytes of the tick, audited observables in source order, and exact ledger residual at every step. The search records failures with a tick and reason in `draws.csv`. It flags nonfinite or invalid nonpositive GDP, replacement capital, CPI or wage and undefined objective slopes. Existing engine bounds remain in effect.

Evaluations 259/265, of which 258 succeeded and 1 failed. Total wall time 207.565 s. Per-evaluation wall time averaged 0.8011 s, with median 0.7878 s, p95 1.0579 s and maximum 1.5023 s. The evaluation deadline is checked between monthly ticks.

16 search points were within 1% of the selected fit loss. The ranges are descriptive and reflect the finite search. The boundary count uses exact endpoint hits across all evaluations. Local trial cells show `parameter / fit loss`. Missing cells indicate a search bound or failed local run.

| Parameter | Search bounds | Baseline | Selected search point | Within 1% sampled range | Boundary hits | Local − trial | Local + trial |
|---|---|---:|---:|---|---:|---|---|
| `phillips_slope` | [0.000, 0.200] | 0.080000 | 0.000000 | [0.000000, 0.000000] | 54 | — | 0.002000 / 5439.779 |
| `target_employment` | [0.850, 0.990] | 0.940000 | 0.876794 | [0.869794, 0.876794] | 1 | 0.875394 / 5217.625 | 0.878194 / 5215.732 |
| `normal_capacity_utilization` | [0.700, 0.950] | 0.820000 | 0.950000 | [0.950000, 0.950000] | 50 | 0.947500 / 5215.151 | — |
| `investment_utilization_sensitivity` | [0.000, 0.120] | 0.030000 | 0.114504 | [0.108504, 0.114504] | 0 | 0.113304 / 5215.399 | 0.115704 / 5219.267 |
| `investment_profit_sensitivity` | [0.000, 0.080] | 0.020000 | 0.025476 | [0.025476, 0.025476] | 0 | 0.024676 / 5232.079 | 0.026276 / 5218.455 |
| `investment_q_sensitivity` | [0.000, 0.050] | 0.010000 | 0.009440 | [0.008190, 0.011940] | 0 | 0.008940 / 5215.856 | 0.009940 / 5218.646 |
| `investment_adjustment_speed` | [0.060, 0.540] | 0.180000 | 0.427902 | [0.427902, 0.487902] | 0 | 0.423102 / 5216.640 | 0.432702 / 5216.703 |
| `credit_target_gearing` | [0.200, 0.450] | 0.300000 | 0.348200 | [0.316950, 0.348200] | 0 | 0.345700 / 5218.702 | 0.350700 / 5214.664 |

The lowest diagnostic profile loss was 5214.6642. The selected point uses the random and coordinate search stages.

## Local diagnostics

The finite-difference Jacobian divides moment changes by fit HAC SE and parameter moves by their search-range widths. At a bound or failed perturbation, the available trial and selected point give a one-sided difference. Reported singular values diagnose local sensitivity in these normalized units. This fit has seven weighted moments and eight parameters, so the Jacobian has at least one null direction even at maximum row rank. Local trials are along coordinate axes. The fit defines no structural parameter standard errors or confidence regions.

Numerical rank 7 at a relative cutoff of `1e−6`. Singular values 1.11452e3, 1.14537e2, 6.73944e0, 2.32183e0, 7.21790e-1, 5.02565e-1, 7.33446e-2.

| Moment | `phillips_slope` | `target_employment` | `normal_capacity_utilization` | `investment_utilization_sensitivity` | `investment_profit_sensitivity` | `investment_q_sensitivity` | `investment_adjustment_speed` | `credit_target_gearing` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| labor_share_mean | -388.973 | 3.453 | 4.377 | 2.184 | 5.969 | -10.919 | -0.090 | 1.655 |
| investment_gdp_mean | 28.995 | -0.525 | -8.311 | -6.549 | 23.614 | -1.094 | -0.017 | -0.147 |
| private_credit_gdp_mean | -97.762 | 1.288 | 9.320 | 7.233 | -24.860 | 2.746 | 0.014 | 4.504 |
| capacity_utilization_mean | -56.484 | 0.071 | 14.305 | 12.333 | -42.629 | 2.276 | -0.009 | 0.366 |
| unemployment_ar1 | -79.515 | 0.209 | 1.316 | -0.063 | -0.150 | -2.353 | -0.001 | 0.032 |
| wage_growth_unemployment_slope | -986.598 | 2.517 | 88.321 | 58.249 | -225.817 | -16.558 | 0.001 | 0.697 |
| profit_gdp_mean | 210.505 | -1.871 | -0.596 | 0.335 | -8.528 | 5.728 | 0.052 | -0.695 |

### Empirical score correlations (1990Q1-2009Q4)

Pearson correlations use the quarters common to each pair of linearized scores. These are unweighted diagnostics for dependence among targets.

| Moment | labor_share_mean | investment_gdp_mean | private_credit_gdp_mean | capacity_utilization_mean | unemployment_ar1 | wage_growth_unemployment_slope | profit_gdp_mean |
|---|---:|---:|---:|---:|---:|---:|---:|
| labor_share_mean | 1.000 | -0.102 | -0.590 | 0.107 | -0.396 | 0.112 | -0.898 |
| investment_gdp_mean | -0.102 | 1.000 | 0.039 | 0.477 | -0.264 | 0.863 | 0.213 |
| private_credit_gdp_mean | -0.590 | 0.039 | 1.000 | -0.642 | 0.343 | -0.254 | 0.763 |
| capacity_utilization_mean | 0.107 | 0.477 | -0.642 | 1.000 | -0.434 | 0.874 | -0.208 |
| unemployment_ar1 | -0.396 | -0.264 | 0.343 | -0.434 | 1.000 | -0.620 | 0.241 |
| wage_growth_unemployment_slope | 0.112 | 0.863 | -0.254 | 0.874 | -0.620 | 1.000 | 0.090 |
| profit_gdp_mean | -0.898 | 0.213 | 0.763 | -0.208 | 0.241 | 0.090 | 1.000 |

## Labor frequency sensitivity

The recorded run used the first-month labor benchmark during selection. After checking the source frequencies, the same stored model moments were rescored using quarter-averaged labor flows. Every recorded successful optimization draw was checked in order. The updated scores preserve every incumbent choice, every coordinate center, and selected draw #245. The weighted tables and local diagnostics above use the quarterly labor target. Model companion and split-period values are retained from the original recorded run. This correction ran no additional trajectories.

| Labor data convention | Fit baseline | Fit best | Holdout baseline | Holdout best |
|---|---:|---:|---:|---:|
| First month | 34856.8268 | 5288.8663 | 147491.3938 | 24943.8963 |
| Quarterly flow averages | 34068.7379 | 5216.6716 | 152204.5908 | 25052.6426 |
