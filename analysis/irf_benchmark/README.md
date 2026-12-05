# Policy Multiplier & IRF Validation Benchmark

- Suite: `reality_policy_candidate` (warmup = 120 ticks, seeds = [42, 1, 2])
- IRF horizon = 36 months, shock duration = 12 months
- Exact SFC conservation across all 36 runs (`net_financial_assets_raw == 0` every tick): `PASS`

## 1. Standard 4-Scenario Suite (3-Seed Mean: Policy Lag ON vs OFF)

| Scenario | Lag | Peak Real GDP (%) | Peak Horizon (m) | Peak Unemp (pp) | Peak CPI (%) | Peak Rate (pp) | Mult 12m | Mult Cum | TB Trough | TB Recovery |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `rate_hike` | ON | -0.001 | 29.3 | -0.000 | -0.000 | +0.000 | - | - | -0.000 | 0.000 |
| `rate_hike` | OFF | +0.000 | 0.0 | +0.000 | +0.000 | +0.000 | - | - | +0.000 | - |
| `tax_cut` | ON | +1.341 | 14.0 | +0.107 | +0.352 | +0.000 | 0.479 | 1.209 | -0.218 | 1.210 |
| `tax_cut` | OFF | +1.339 | 12.0 | +0.107 | +0.345 | +0.000 | 0.531 | 1.237 | -0.218 | 1.087 |
| `fiscal_expansion` | ON | +1.219 | 15.0 | +0.088 | +0.274 | +0.000 | 0.414 | 0.867 | -0.207 | 1.218 |
| `fiscal_expansion` | OFF | +1.299 | 12.0 | +0.099 | +0.312 | +0.000 | 0.482 | 0.920 | -0.211 | 0.980 |
| `external_demand_shock` | ON | +1.505 | 15.7 | -0.020 | +0.876 | +0.000 | - | - | -3.147 | 0.666 |
| `external_demand_shock` | OFF | +1.505 | 15.7 | -0.020 | +0.876 | +0.000 | - | - | -3.147 | 0.666 |

## 2. RateHike Nominal Anchor Comparison (`PriceLevelTarget` vs `EndogenousCredit`)

| Nominal Anchor | Lag | Peak Real GDP (%) | Peak Horizon (m) | Peak Rate (pp) | Elasticity (%/100bp) | Peak CPI (%) | End Private M1 (%) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `PriceLevelTarget` | ON | -0.001 | 29.3 | +0.000 | - | -0.000 | -0.003 |
| `EndogenousCredit` | ON | -0.039 | 17.0 | +1.000 | -0.039 | -0.004 | -0.057 |
| `PriceLevelTarget` | OFF | +0.000 | 0.0 | +0.000 | - | +0.000 | +0.000 |
| `EndogenousCredit` | OFF | -0.038 | 16.0 | +1.000 | -0.038 | -0.004 | -0.054 |

## 3. Structural Findings & Bottleneck Diagnostics

- **Fiscal Expansion (`public_investment_share` +2pp)**: Lagged peak horizon = 15.0m vs unlagged = 12.0m (3-month pipeline + 4-month linear ramp); 3-seed mean cumulative multiplier (lagged) = 0.867.
- **Tax Cut (`income_tax_base` -3pp)**: 3-seed mean cumulative multiplier (lagged) = 1.209; unlagged peak real GDP = +1.339%.
- **Monetary Rate Hike (+100bp, lag OFF)**: Under `PriceLevelTarget`, realized peak rate = +0.000 pp and peak real GDP = +0.000%; under `EndogenousCredit`, realized peak rate = +1.000 pp and peak real GDP = -0.038%. Divergence highlights `PriceLevelTarget`'s `pi_ann + 0.5 * nominal_anchor_gap` feedback and interest-income transfer channels.
- **Open-Economy External Demand Shock (-20% exports)**: 3-seed mean trade balance trough = -3.147, recovery share = 0.666, terminal FX depreciation = -5.650%, terminal import share shift = +0.431 pp.
