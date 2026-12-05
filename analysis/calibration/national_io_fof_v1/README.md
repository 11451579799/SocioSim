# National IO + Flow-of-Funds Calibration (v1)

Semi-structured moment calibration over `60M` burn-in + `60M` evaluation window (`seed = 42`).
Every accepted trajectory enforces exact `i128` SFC conservation (`net_financial_assets_raw() == 0`).

## `us_bea_z1` — 美国 BEA IO + Fed Z.1 资金流量

- Provenance: BEA 2023 Summary Input-Output Use Table (12-sector SocioSim concordance) + Federal Reserve Z.1 Financial Accounts 2023Q4 + BLS CPI Relative Importance. Monthly Value Added normalized to 180.0 (annualized GDP = 2,160.0).
- Evaluations: `217` (0.27s), Loss: `0.173284` -> `0.151570`, Max `|SFC residual|`: `0`

### Fitted Parameter Vector

| Parameter | Unadjusted | Calibrated |
| --- | ---: | ---: |
| `wage_share_target` | 0.570000 | 0.499880 |
| `cost_markup` | 0.180000 | 0.231881 |
| `investment_adjustment_speed` | 0.180000 | 0.427894 |
| `credit_target_gearing` | 0.300000 | 0.375498 |
| `external_finance_elasticity` | 0.900000 | 1.983340 |
| `government_consumption_share` | 0.150000 | 0.143729 |

### Moment Comparison

| Moment | Unadjusted | Calibrated | Target |
| --- | ---: | ---: | ---: |
| `wage_share` | 0.57292 | 0.51680 | 0.57000 |
| `gross_investment_gdp` | 0.16808 | 0.19529 | 0.21000 |
| `private_debt_gdp` | 0.43871 | 0.46499 | 0.78000 |
| `capacity_utilization` | 0.95132 | 0.92373 | 0.79000 |
| `unemployment_rate` | 0.05092 | 0.04056 | 0.04000 |
| `private_m1_gdp` | 0.37208 | 0.40692 | 0.66000 |
| `treasury_tga_gdp` | 0.01787 | 0.01788 | 0.03200 |
| `trade_balance_gdp` | -0.00073 | -0.00060 | -0.02700 |
| `intermediate_share_of_gross_output` | 0.33201 | 0.34945 | 0.44000 |
| `annual_inflation_diag` | 0.00514 | 0.00276 | - |

## `cn_nbs_fof` — 中国 NBS IO + PBOC 资金流量

- Provenance: NBS 2020 National 42-Sector Input-Output Table (12-sector SocioSim concordance) + PBOC/NBS Flow of Funds Accounts + NBS CPI Weights. Monthly Value Added normalized to 180.0 (annualized GDP = 2,160.0).
- Evaluations: `208` (0.29s), Loss: `0.969554` -> `0.178582`, Max `|SFC residual|`: `0`

### Fitted Parameter Vector

| Parameter | Unadjusted | Calibrated |
| --- | ---: | ---: |
| `wage_share_target` | 0.520000 | 0.420000 |
| `cost_markup` | 0.180000 | 0.271945 |
| `investment_adjustment_speed` | 0.220000 | 0.334701 |
| `credit_target_gearing` | 0.350000 | 0.286214 |
| `external_finance_elasticity` | 0.750000 | 1.072420 |
| `government_consumption_share` | 0.170000 | 0.202746 |

### Moment Comparison

| Moment | Unadjusted | Calibrated | Target |
| --- | ---: | ---: | ---: |
| `wage_share` | 0.49995 | 0.42061 | 0.52000 |
| `gross_investment_gdp` | 0.22897 | 0.26964 | 0.42000 |
| `private_debt_gdp` | 0.56338 | 0.57617 | 1.12000 |
| `capacity_utilization` | 0.99973 | 0.99776 | 0.76000 |
| `unemployment_rate` | 0.19005 | 0.05537 | 0.05200 |
| `private_m1_gdp` | 0.56871 | 0.54624 | 0.85000 |
| `treasury_tga_gdp` | 0.03254 | 0.03333 | 0.04500 |
| `trade_balance_gdp` | -0.00057 | -0.00051 | 0.02500 |
| `intermediate_share_of_gross_output` | 0.33575 | 0.35199 | 0.62000 |
| `annual_inflation_diag` | 0.00259 | 0.00448 | - |

