# SocioSim Web API Contract

The Rust service (`crates/sim-web`) serves the React workbench from `frontend/dist/` and exposes JSON and SSE endpoints under `/api/`. When no frontend build is available it serves the standalone client in `web/`. Set `SOCIO_SIM_WEB_ROOT` to use a different asset directory. Both clients use the Rust simulation for economic results.

## Exact Endpoints & Shapes
- `GET /api/state` -> returns `StateSnapshotDto`:
  - `{ tick, world_seed, active_shock, shock_ticks_remaining, shock_options: [{id, label_zh}], policy: PolicyPrimitives, ablation: AblationConfig, costs: { reform_fiscal_cost_share, disorganization_multiplier, admin_labor_share, market_transaction_drag, local_fragmentation_drag, ogas_energy_overhead }, sectors: [{ index, name_zh, department, is_necessity, price, output, demand, inventory, capital_stock, firm_deposits, bank_loans, labor_value, direct_labor, capital_coeff, tfp, tobin_q, efp, admin_price_weight, rationing_weight, bailout_rate }], a_matrix: number[12][12], ledger: { hh_low_mpc_deposits, hh_high_mpc_deposits, gov_deposits, gov_bonds_liab, bank_reserves, bank_loans_total, bank_gov_bonds, bank_deposits_liab, bank_equity, bank_total_assets, bank_tier1_leverage_ratio, bank_car, bank_lcr, cumulative_npl_writeoffs, net_financial_assets_raw, exact_conservation_ok }, latest_report, report_history: TickReport[], latest_obs: PublicObservation, regions: [{ index, id, name_zh, specialization, lon, lat, land_rent_index, population_share }], corridors: [{ from_idx, to_idx, from_name, to_name, capacity, current_load, load_ratio, freight_cost_rate }], audit_history: string[], last_pilot, status_message }`
- Exact `TickReport` fields (nested per tick in `report_history`):
  `tick, nominal_gdp, real_gdp, inflation_monthly, unemployment_rate, nominal_wage, shortage_ratio, supply_chain_bottleneck, necessity_budget_share, active_shock, money_supply_m1, gov_debt_to_gdp_annual, bank_car, bank_tier1_leverage_ratio, bank_total_assets, capacity_utilization, gross_investment_rate, market_equity_real, replacement_capital_real, listed_equity_float_share, tobin_q_legacy_fallback, bank_lcr, corridor_utilization, costs, marxian: { labor_values, price_value_deviation, dept_i_share, dept_ii_share, reproduction_imbalance, organic_composition_occ, surplus_value_rate, general_profit_rate, wage_share, employment_rate }, physical_electricity_index, physical_freight_index, finance: { stock_index, stock_open, stock_high, stock_low, fundamental_value, order_flow, turnover, fundamentalist_order, chartist_order, price_log_change, chartist_share, mean_tobin_q, mean_efp, financial_stress_index, minsky_ponzi_share, npl_ratio, hhi_concentration }, demographics: { total_population, effective_labor_force, dependency_ratio, skill_mismatch_index, skill_productivity_mult, retraining_rate_monthly }, ecology: { monthly_emissions, carbon_stock, temperature_anomaly_c, climate_damage_mult, disaster_shock_loss, ecology_tfp_mult, fossil_reserve_ratio, agri_yield_health }, politics: { grievance, strike_labor_loss, execution_fidelity, social_stability_index, policy_credibility, narrative_hoarding, narrative_bank_run, elite_overproduction }, spatial: { corridor_utilization, congestion_drag, urban_rent_pressure, regional_dispersion_index, migration_flow_rate }, tech: { automation_frontier, new_task_frontier, net_displacement_pressure, mean_tfp }`
- Milestone 3 adds `gross_output`, `intermediate_consumption`, `cpi`, `corporate_tax_paid` and `private_debt_to_gdp_annual` to `TickReport`. `nominal_gdp` is gross output less intermediate consumption. `real_gdp` values the same production and inputs at benchmark prices. `cpi` values the benchmark household basket at current and benchmark prices.
- Macro closure diagnostics add root-level `effective_lending_rate`, `labor_supply_elasticity_effective`, and `nominal_anchor_gap` to `TickReport`; the first is an annual fraction, the second is the realized wage elasticity (zero at participation bounds), and the last is the active log real-output gap, log CPI-level gap, or log nominal-GDP target gap (zero for branches without a nominal target).
- When `world_physics.credit_demand_anchor` is `on`, `TickReport` adds `credit_target_stock` and signed `credit_gap_to_target` as base-10 strings containing exact raw `Money(i128)` micro-units (1 currency unit = 1,000,000 raw units); `credit_target_debt_gdp` is target debt divided by annualized nominal GDP, `credit_target_gearing` is target debt divided by lagged nominal replacement capital, and `rationed_demand` is the exact raw-money amount removed only by the `MonetaryAggregateRule` aggregate lending cap. When the anchor is `off`, all five fields are omitted, not emitted as zero. Client code must keep the two money fields and `rationed_demand` as strings and must not convert them to JavaScript numbers.
- Crisis dynamics diagnostics add `capacity_utilization`, `gross_investment_rate`, `bank_total_assets`, and `bank_tier1_leverage_ratio` to `TickReport`; the bank fields are also exposed in `ledger`. `bank_tier1_leverage_ratio` is unweighted equity / total assets (percent display is ratio × 100 once). `bank_car` remains risk-weighted CAR, and `car_rwa` remains risk-weighted assets; do not substitute the unweighted ratio for CAR. `market_equity_real` and `replacement_capital_real` expose the real market capitalization and real replacement cost behind aggregate Tobin's Q; `listed_equity_float_share` is the listed fraction. `tobin_q_legacy_fallback` marks old saves that lack matched equity claims and therefore use a stock-index/fundamental-value proxy. Finance also reports `fundamentalist_order`, `chartist_order`, and `price_log_change` (Δln P); existing `order_flow` remains signed weighted forecast demand and `turnover` remains weighted gross absolute forecast demand. Effective price-impact coefficient is `0.20 × stock_market_openness`; each strategy demand and signed net flow are bounded to `[-0.5, 0.5]`, with `price_log_change` bounded to `[-0.10, 0.10]`. Final stock price is bounded to `[10, 2000]`, so that terminal price floor/ceiling can make its realized log change differ from the pre-bound impact. Tobin's Q follows real market capitalization / real replacement capital; the 10% listed float and investment coefficients are model calibration choices.
- Optional market volatility physics: `market_volatility_scale` in `[0,10]` (default 0), `market_news_jump_intensity` in `[0,1]` (default 0), and `market_volatility_clustering` in `[0,1]` (default 0). When scale is positive, monthly log return adds `0.020 × scale × sqrt(variance) × N(0,1)` to the existing order-flow impact. A news jump arrives with Poisson probability `1−exp(−0.025 × intensity)` per month and has symmetric Laplace size with scale `0.045 × market_volatility_scale`. Conditional variance updates as `(1−clustering) + clustering × (0.92 × old_variance + 0.08 × N²)`, bounded to `[0.25,4]`. A separate deterministic ChaCha8 stream, derived from world seed and tick, drives the market and twenty-four conditional bridge samples. `finance.stock_open/high/low` contain the monthly open and sampled extrema including endpoints; `stock_index` is the close. At scale zero all three candle fields equal the close, and the old price formula and engine RNG path remain unchanged. Historical trajectory hashes exclude these three candle fields while the hosted API serializes them in TickReport. The enabled `price_log_change` includes the stochastic term and can exceed the old `[-0.10,0.10]` order-flow-only bound before the final stock-price clamp.
- Exact `PublicObservation` fields (`latest_obs`):
  `tick, reported_nominal_gdp, reported_unemployment_rate, reported_inflation_monthly, reported_shortage_ratio, gov_debt_to_gdp_annual, bank_car, bank_lcr, corridor_utilization, telemetry_electricity_index, telemetry_freight_index, stock_index, policy_credibility, black_market_premium, physical_forensic_gap, supply_chain_bottleneck, weak_signal_briefs, agent_memos`
- Exact `PolicyPrimitives` fields (`policy`):
  `admin_price_weight: number[12], guided_price: number[12], rationing_weight: number[12], price_band_limit, bailout_rate: number[12], bankruptcy_equity_threshold, policy_credit_quota, share_capital, share_labor, share_state, workplace_democracy, income_tax_base, income_tax_progressivity, corp_tax_rate, vat_rate, carbon_tax_rate, welfare_transfer_share, public_investment_share, policy_interest_rate, reserve_requirement, car_minimum, lcr_minimum, stock_market_openness, lolr_facility_cap, centralization_degree, telemetry_investment, audit_probability, audit_penalty_mult, ratchet_coefficient, whistleblower_bounty`
- `POST /api/step`: body `{ ticks: number }` -> `StateSnapshotDto`
- `POST /api/policy`: body `{ policy: PolicyPrimitives }` -> `StateSnapshotDto`
- `POST /api/anchor`: body `{ anchor: "market" | "keynesian" | "ogas" | "angang" }` -> `StateSnapshotDto`
- `POST /api/shock`: body `{ shock: "None" | "AgriDrought" | "EnergyEmbargo" | "FinancialPanic" | "AiAutomationSurge", duration: number }` -> `StateSnapshotDto`
- `POST /api/ablation`: body `{ ablation: AblationConfig }` -> `StateSnapshotDto`
- `POST /api/audit`: body `{ sector_index: number, intensity: number }` -> `{ report, state }`
- `POST /api/guidance`: body `{ monthly_inflation_target: number }` -> `StateSnapshotDto`
- `POST /api/memo`: body `{ note: string }` -> `StateSnapshotDto`
- `POST /api/pilot`: body `{ sector_index: number, horizon_ticks: number, admin_price_override?: number, telemetry_override?: number }` -> `{ pilot, state }`
- `POST /api/pilot/compare` accepts the same body and returns `{ baseline, intervention, state }`. Both reports start at the same world tick with the same observation noise. The main world stays at its opening tick and records the intervention as its latest pilot.
- `POST /api/arena`: body `{ ticks: number, shock?: ExogenousShock }` -> `{ market, ogas, angang, market_reports, ogas_reports, angang_reports }` (where each scorecard has `{ label, world_seed, ticks, mean_real_gdp, mean_unemployment, inflation_volatility, mean_shortage_ratio, mean_profit_rate, mean_price_value_deviation, mean_stability, ecology_health, collapsed, diagnostics: [{ mode, mode_zh, severity, summary_zh }] }`)
- `POST /api/llm/decide` accepts `{ model_id?: string, apply?: boolean }` and returns `{ ok, tool_call, message, state }`. It uses the configured model when the request omits `model_id`.
- `POST /api/sql`: body `{ sql: string }` -> `{ parquet_path, headers: string[], rows: string[][] }`
- `POST /api/reset`: body `{ seed: number, warmup_ticks: number, suite?: string }` -> `StateSnapshotDto`. Omitting the suite keeps the active physics, institutions, and policy. Reset automatically saves the previous world before initializing and warming up the new one. The backup counts toward the 24 automatic saves. Manual saves are exempt from automatic pruning.

### Structural diagnostics and debug trace

- `POST /api/debug/logging` accepts `{ "enabled": boolean }` and returns `{ enabled, rows }`. Enabling starts a bounded in-memory trace (up to 4096 ticks); disabling clears it. Logging is off by default. Set `SOCIO_SIM_DEBUG_LOG=1` to opt in at server startup.
- `GET /api/debug/logs` returns `{ enabled, rows: DebugLogRow[] }`. Each row contains `tick, real_gdp, nominal_gdp, cpi, capital_stock, depreciation, net_investment, climate_damage_mult, car_numerator, car_rwa, car, melt, fundamental_value, stock_index, chartist_share, order_flow, turnover, mean_efp, ponzi_share, net_financial_assets_raw`.
- `GET /api/debug/bundle?months=24` downloads `sociosim-monthly-m1-v1.json` with schema `sociosim.monthly_m1.v1`. It returns the latest months from the current world's opt-in debug ring in chronological order. The default is 24 months and the supported limit is 1–240. When collection is disabled, or before the first collected tick, `months` is empty. Use the existing debug logging switch, then step the world to collect months.
- Each month reports actual GDP, CPI, employment, unemployment, shortages, and the active shock. `realized_output_by_sector` reports actual production. The existing `final_demand_by_sector` field reports total demand before rationing in the tagged sector order. It includes household and government demand, exports, and interfirm intermediate demand.
- `reconciliation` includes `opening_raw`, `closing_raw`, `change_raw`, `sources_raw`, and `unexplained_residual_raw`. Model M1 is household, domestic firm, and government deposits. Loan originations, repaid principal, bank and central bank government-bond purchases, separately tagged helicopter financing, settled exports and imports, and bank, central bank, and foreign deposit transfers reflect posted changes at the M1 boundary. `commercial_bank_interest_and_fees` records actual interest settlements separately from other commercial-bank transfers. Transfers within M1, loan write-offs, and reserve-only operations contribute zero. Exact values are signed base-10 strings in micros of model currency. The unexplained residual is the observed change minus the sum of posted sources. A `null` result means the relevant arithmetic could not be represented exactly. The single file contains simulation diagnostics and can be shared manually.
- `bank_car` is risk-weighted equity / risk-weighted assets, where RWA is `max(max(total_loans, 0) + 0.20 × max(bank_gov_bonds, 0), 1e-6)`; reserves have zero weight. It is a ratio in the API. Frontends display it as a percentage once (`ratio × 100`) and preserve negative or above-100% finite values; non-finite values display as an em dash. `bank_tier1_leverage_ratio` is signed book equity / `max(total_bank_assets, 1e-6)`. Both are simplified model diagnostics.
- `melt` is the monetary expression of labor time. Sector labor value is exposed in the same monetary units as market `P_s` as `v_s × MELT`; `order_flow` and `turnover` expose BH98 real order flow and speculative turnover. Exact signed `i128` ledger values use base-10 JSON strings (`net_financial_assets_raw`) to avoid JavaScript precision loss.
- Tick reports now carry `car_numerator`, `car_rwa`, `melt`, and `sector_labor_values`; finance reports carry `order_flow` and `turnover`. `sector_labor_values[s] = v_s × MELT`, allowing direct comparison against `sectors[s].price` without comparing unlike units.
- The Arena debug panel supports enabling/disabling capture, searching displayed rows, refreshing and downloading the full retained trace as JSON.

## Milestone 1 additions

`GET /api/state` and other `StateSnapshotDto` responses include `world_physics: WorldPhysics`, `physics_presets: PhysicsPreset[]`, `physics_suites: { id: string, label_zh: string }[]`, `active_suite: string | null`, and `physics_warnings: string[]`. `active_suite` identifies a registered suite when its physics and policy both match the snapshot. A manual change to either can make the configuration custom. Web startup and default reset resolve `reality_anchored` from the core suite registry and apply its physics and policy before warmup.

- `POST /api/physics` accepts `{ physics: WorldPhysics }` and returns `StateSnapshotDto`. A validation conflict returns HTTP 400 with `{ error: string }`.
- `POST /api/physics/preset` accepts `{ preset: PhysicsPreset }` and returns `StateSnapshotDto`. Preset IDs are `legacy`, `keynesian_sfc`, `marxian`, `dsge`, `austrian`, and `ogas`.
- `POST /api/physics/suite` accepts `{ suite: string }` from `physics_suites` and returns `StateSnapshotDto`. It applies the suite to both the main and POMDP engines and sets its policy for the next step, keeping the current tick, balances, and report history. Unknown suite IDs return HTTP 400. Save restore uses the saved engines and policy.
- With asset-based payroll credit active, `latest_report` and each new `report_history` row include `payroll_credit`. Amounts ending in `_raw` are signed base-10 strings of model micro-money (`10⁶` raw units per model currency unit). `payroll_rationed_labor` is the planned labor lost to the payroll funding shortfall; `unemployment_rate` is the overall labor-market rate. Older reports may omit `payroll_credit`.
- `POST /api/chaos/run` accepts `{ model, steps?, sweep_param?, sweep_min?, sweep_max?, sweep_steps?, params?, physics? }`. It forks the current world and returns `{ trajectory, lyapunov_lambda, regime, bifurcation, steps_completed, state_labels, lyapunov_time_unit, resolved_params?, sweep_backend? }`. Invalid experiment requests return HTTP 400 with `{ error: string }`.

### `WorldPhysics` v1

Send all fields when submitting a custom configuration. The `world_physics` value in a snapshot is the editable base for a subsequent submission.

| Field | Values |
| --- | --- |
| `schema_version` | `1` |
| `wage_regime` | `phillips_curve`, `rigid_sticky`, `market_clearing`, `marxian_reserve_army` |
| `price_regime` | `excess_demand_tatonnement`, `cost_plus_markup`, `labor_value_anchored`, `flexible_walrasian`, `administered`, `brock_hommes` |
| `credit_regime` | `endogenous_deposit_creation`, `reserve_constrained_loanable_funds`, `state_quota_priority` |
| `bank_resolution_regime` | `capital_buffer_cap`, `insolvency_write_off_with_contagion` |
| `tech_regime` | `capital_deepening_trpf`, `schumpeterian_endogenous`, `exogenous_tfp` |
| `budget_constraint` | `legacy_policy_driven`, `hard_budget`, `soft_budget_with_monetary_backstop` |
| `phillips_slope`, `target_employment`, `price_adjustment_speed`, `labor_value_weight`, `inventory_lag` | Finite numbers in `[0, 1]` |
| `brock_hommes_beta` | Finite number in `[0, 40]` |
| `hard_rationing` | Boolean. Incompatible with `market_clearing` wages or `flexible_walrasian` prices. |
| `input_substitution_elasticity` | `[0, 2]`. Zero selects Leontief input coefficients. |
| `cost_markup`, `wage_inflation_indexation`, `grievance_diffusion` | Finite numbers in `[0, 1]`. |
| `external_finance_elasticity` | Finite number in `[0, 4]`. |
| `government_consumption_share` | Finite number in `[0, 0.4]`. |
| `normal_capacity_utilization` | `[0, 1]`, default `0.82`. |
| `investment_utilization_sensitivity`, `investment_profit_sensitivity`, `investment_q_sensitivity` | Each `[0, 0.2]`; default `0.030`, `0.020`, `0.010` respectively. |
| `investment_adjustment_speed` | `[0, 1]`, default `0.18`. |
| `demographic_regime` | `stationary` (default) or `aging`. |
| `interest_rate_closure` | `policy_exogenous` (default), `loanable_funds_clearing`, or `natural_rate_gap`. |
| `nominal_anchor` | `endogenous_credit` (default), `inflation_target`, `monetary_aggregate_rule`, or `price_level_target`. |
| `interest_clearing_sensitivity` | `[0, 5]`, default `0`; coefficient on the dimensionless loan-demand/supply gap. |
| `natural_rate_adjustment` | `[0, 1]`, default `0`; monthly adjustment speed. |
| `inflation_target` | `[0, 0.20]`, default `0.02` annual fraction. |
| `output_gap_weight` | `[0, 2]`, default `0.5`. |
| `money_growth_target` | `[0, 0.30]`, default `0.05` annual fraction. |
| `price_level_band` | `[0, 0.20]`, default `0.02` log-price deadband. |
| `labor_supply_elasticity` | `[0, 2]`, default `0`; participation elasticity to after-tax real wages. |
| `labor_dispute_labor_loss_scale` | `[0, 1]`, default `1`; multiplier on the political strike wedge's withdrawn labor hours. `1` keeps the full wedge, `0.1` keeps a tenth of it. The engine clamps the realized loss to `[0, 0.95]`. |
| `wage_share_target` | `[0, 1]`, default `0.55`; target for the lagged wage-bill share correction. |
| `monetary_helicopter_rate` | `[0, 0.5]`, default `0`. Each month issues central-bank-held government bonds equal to this annual rate divided by 12 times opening M1, then transfers the proceeds to households using normalized `share_labor` (high MPC) and `share_capital` (low MPC). Zero disables the posting. |
| `inflation_expectation_weight` | `[0, 1]`, default `0`. A positive value weights last month's CPI inflation in the monthly expectation used by wage indexation and enabled price indexation. At zero the standard path uses lagged CPI inflation. With target-anchored expectations active, zero uses the monthly target. The expectation is saved as state and is outside `TickReport` and its trajectory hash. |
| `price_inflation_indexation` | `[0, 1]`, default `0`. Multiplies tatonnement, administered, cost-plus and Brock–Hommes price targets by `1 + indexation × expected monthly inflation` subject to the existing price band. Walrasian and labor-value targets retain their original equations. |
| `target_inflation_expectations` | Optional boolean, default `false`. When active with `nominal_anchor=price_level_target`, the monthly target supplies the expectation at zero lagged-CPI weight. In the named `reality_anchored` suite, rigid-sticky wages use full indexation, cost-plus prices respond to the resulting unit costs, and CPI uses the resulting sector quotes and the household basket. This mode scales the price ceiling to `20 ×` the CPI before the price update and bounds the price-level-target annual rate to `[0, 0.25]`. |
| `wage_share_adjustment` | `[0, 0.5]`, default `0`. Phillips and rigid-sticky wages use `clamp(-adjustment × ln(lagged_wage_share / max(effective_target, 0.01)), -0.05, 0.05)` when both prior nominal GDP and the lagged wage share are positive. The lagged share is lagged employed labor times nominal wage divided by prior nominal GDP, clamped to `[0, 1]`. The correction enters wage growth before the wage regime's growth clamp. |
| `firm_credit_to_gdp_limit` | `[0, 10]`, default `0`. With asset-based payroll credit, it is the reference ratio of firm credit to annualized nominal GDP for the bank capital buffer. Otherwise a positive value caps new credit at `max(0, Money(limit × 12 × opening monthly nominal GDP estimate) − opening total firm loans)`. Zero disables the corresponding reference or cap. An active startup transition requires a positive long-run value. |
| `asset_based_payroll_credit` | Optional boolean, default `false`. Uses qualifying inventory and observed cash flows to determine firm-level eligible payroll credit, subject to bank capacity. |
| `payroll_inventory_advance_rate` | Optional `[0, 0.65]`. `null` and omission both resolve to `0.65` for the inventory advance in the asset-based mode. |
| `revolving_payroll_credit` | Optional boolean, default `false`. Settles eligible cash-backed principal before determining room for new payroll loans. |
| `startup_credit_wage_transition` | An omitted value or `null` applies the configured cap and target immediately. An object takes a positive unsigned integer `months`, a finite `initial_firm_credit_to_gdp_limit` in `(0, 10]`, and a finite `initial_wage_share_target` in `[0, 1]`. The ending `firm_credit_to_gdp_limit` must be in `(0, 10]`. An active transition uses completed world months to interpolate both values, with weight `3p² − 2p³` for `p = clamp(completed_months / months, 0, 1)`. |
| `interfirm_cash_pool_share` | `[0, 1]`, default `0`. Before bank payroll financing, repay existing interfirm loans from opening deposits above payroll, then allocate up to this share of remaining payroll surpluses pro rata across payroll gaps. Interfirm loans carry zero interest and no maturity. At zero, the pool makes no advances or repayments. |
| `credit_demand_anchor` | `off` or `on`; default `on` since 2026-11-28 (the anchor is the default closure). Requests that omit the field parse as `on`; send `"off"` explicitly to reproduce pre-2026-11-28 trajectories. |
| `credit_target_gearing` | `[0.20, 0.45]`; default `0.30`. |
| `task_reinstatement_feedback` | `[0, 1]`, default `0`; coefficient on the lagged positive employment shortfall in the effective new-task speed used **only** for the direct-labor-saving term. The adjustment is subject to the existing `[0.0001, 0.008]` new-task-speed clamp; frontier and TFP updates keep their original speed. |
| `real_wage_norm_adjustment` | `[0, 1]`, default `0`; monthly Phillips-regime response to `ln(target_real_wage / lagged_CPI_real_wage)`. The target is first valid CPI-real wage times lagged actual real GDP per employed worker relative to its first valid positive reference; output per worker includes the engine's employed-labor measure (production plus administration). It enters before the existing Phillips clamp and is inactive in other wage regimes. |
| `marxian_value_price_wage_adjustment` | `[0, 1]`, default `0`; experimental monthly `MarxianReserveArmy` response to `ln(CPI / labor_value_price_index)`, where the labor-value index uses the nominal wage times vertically integrated labor values, weighted by the household CPI basket. Active only with `LaborValueAnchored`; enters the existing reserve-army wage growth before its existing clamp. No preset enables it by default because tested coefficients either leave the wage-floor endpoint unchanged or fail the unchanged G3 regression gate. |

Older saved configurations can omit the v1 fields. The server deserializes omitted fields to their defaults and returns resolved values in snapshots. `WorldPhysics::legacy()` has `wage_share_adjustment=0`, `wage_share_target=0.55`, and `firm_credit_to_gdp_limit=0`. The built-in `PhysicsPreset::Legacy` and named `sfc_baseline` use task reinstatement `0.005` and Phillips real-wage norm `0.02`. The Marxian value-price response defaults to zero. The named `reality_anchored` suite uses the `KeynesianSfc` physics base plus its registered mechanisms and paired policy. [Current suite configuration](../docs/preset-suite-design.md#14-reality_anchored-正式套件)

`interest_rate_closure` changes the effective annual lending rate used for loan interest, investment financing, and finance-module rate feedback. `loanable_funds_clearing` uses `policy_rate + κ × (L_d − L_s) / max(L_s, 1)`, clamped to `[0, 0.25]`; `L_d` is the current aggregate requested wage-advance gap before credit is granted, and `L_s` is pre-advance regulatory credit capacity in model Money units. No additional fixed spread is used. `natural_rate_gap` adjusts the previous effective rate toward the mean prior-period sector operating-profit/capital ratio, deflated by prior CPI and annualized by 12, with the configured monthly speed and the same clamp. The default branch passes through the policy rate directly.

`inflation_target` interprets `policy_interest_rate` as `r_star` and applies `max(0, r_star + π_ann + 0.5 × (π_ann − π*) + w × ln(Y/Y_potential))`; `π_ann` is previous monthly CPI inflation annualized, and potential GDP is benchmark value added scaled by current/reference replacement capital. For `r_star=0.015`, target/current inflation `0.02`, and a zero output gap the rule implies nominal `0.035`; the existing `0.035` policy input yields about `0.055` under the same inflation conditions.

Optional institutional physics fields (all serde defaults preserve the old path): `monetary_policy_rule: none|taylor1993` (default `none`), `bohn_fiscal_feedback: [0,1]` (default 0), `government_debt_target: [0,2]` (default 0.60), `unemployment_insurance_replacement_rate: null|[0,1]` (default `null`), `wage_floor_fraction: [0,1]` (default 0), and `bargaining_coverage: [0,1]` (default 1). `taylor1993` sets the effective annual rate to `max(0, .035 + π_ann + 1.5(π_ann−.02) + .5 ln(Y/Y_potential))`, using the existing real GDP/potential GDP proxy. It overrides the rate from `interest_rate_closure` and any nominal-anchor rate reaction; `inflation_target` plus Taylor is one reaction, not two. A monetary aggregate anchor still applies its credit quantity cap. The rule does not mutate `PolicyPrimitives` and the effective rate enters existing loan-interest and finance paths. The Bohn-style rule changes the monthly primary balance by `φ(B_lag/Y_lag,annual − target) × Y_lag,annual/12`, using lagged debt and GDP. Positive adjustments first reduce government purchases, then welfare (both floored at zero); negative adjustments add purchases. `Some(0)` UI means zero transfer, while `null` preserves GDP-share welfare. UI when enabled equals replacement rate × current nominal wage × unemployed labor force; the floor applies only to a newly set nominal wage, relative to the previous wage. Coverage multiplies only the existing real-wage norm adjustment.

`price_level_target` anchors CPI on its first active tick, then advances the target path by `(1 + inflation_target/12)` each month. It applies `r_star + π_ann + 0.5 × log(P/P_target)` outside the configured log-price deadband (zero price-level gap inside it). Both the anchor and activation tick are persisted in `WorldState`. This credit-model interest rule does not promise commodity or gold convertibility.

`monetary_aggregate_rule` leaves the policy rate unchanged and uses the McCallum-style monthly signal `Δb = money_growth_target/12 − Δv + 0.5(x*−x)`: `x` is log previous nominal GDP, `x*` is a nominal GDP path anchored at the first active tick and grown at the target, and `Δv` is the change in log nominal GDP/M1. Before wage-credit postings, the exact incremental `Money` ceiling is `max(0, M1_pre × exp(Δb) − M1_pre)`; a zero signal with unchanged M1 therefore authorizes zero new credit. If total eligible requests exceed the ceiling, allocations are pro rata in exact raw micro-units with any sub-sector remainder distributed in stable sector order. A zero M1 at the start of the rule yields no origination budget; repayments reduce deposits through their existing path and are not counted as new origination. This is an approximate nominal-credit ceiling with no money multiplier or separate base-money stock; unfunded wage gaps follow the existing unpaid-wage path. All postings remain exact `Money(i128)` entries.

For positive `labor_supply_elasticity`, labor supply is population times the current participation base times `(after_tax_real_wage / wage_reference)^ε`, with participation clamped to `[0.20, 0.95]`. The reference starts at the opening after-tax real wage and follows a 0.1% monthly EMA. This affects labor rationing and the unemployment denominator. `labor_supply_elasticity_effective` in `TickReport` equals configured ε while participation is interior and zero at/outside a bound.

### Chaos experiments

`model` is required. The theoretical models accept `steps` in `[32, 20000]`, defaulting to `2048`. They derive selected defaults from the active `WorldPhysics` or the supplied `physics`, then apply any explicit `params`. The table shows parameter names and standalone defaults. The response includes the applied values in `resolved_params`.

| `model` | `state_labels` in trajectory coordinate order | `params` |
| --- | --- | --- |
| `keen_goodwin_minsky` | `wage_share`, `employment_rate`, `debt_ratio` | `productivity_growth=0.02`, `population_growth=0.01`, `depreciation=0.04`, `capital_output_ratio=3`, `interest_rate=0.05`, `phillips_slope=0.5`, `employment_target=0.9`, `investment_floor=0.01`, `investment_scale=0.22`, `investment_sensitivity=8`, `investment_center=0.2`, `dt=0.05`, `initial_wage_share=0.75`, `initial_employment=0.88`, `initial_debt_ratio=0.3` |
| `brock_hommes_asset` | `price_deviation`, `lagged_price_deviation`, `twice_lagged_price_deviation` | `chartist_trend=1.2`, `chartist_bias=0.2`, `choice_intensity=10`, `gross_return=1.01`, `initial_deviation=0.1` |
| `cobweb_lagged_inventory` | `log_price`, `lagged_log_price`, `inventory_deviation` | `supply_elasticity=0.75`, `demand_elasticity=1`, `inventory_retention=0.35`, `price_adjustment=0.8`, `initial_log_price=0.2`, `initial_inventory=0` |

Parameter ranges are inclusive.

- Keen accepts `productivity_growth` and `population_growth` in `[0, 0.25]`, `depreciation`, `interest_rate` and `investment_floor` in `[0, 0.5]`, `capital_output_ratio` in `[0.5, 20]`, `phillips_slope` in `[0, 5]`, `employment_target` in `[0, 1]`, `investment_scale` in `[0.001, 1]`, `investment_sensitivity` in `[0, 30]`, `investment_center` in `[-1, 1]`, `dt` in `[0.001, 0.25]`, `initial_wage_share` and `initial_employment` in `[0.001, 0.999]`, and `initial_debt_ratio` in `[-5, 10]`.
- Brock–Hommes accepts `chartist_trend` in `[-6, 6]`, `chartist_bias` in `[-2, 2]`, `choice_intensity` in `[0, 5000]`, `gross_return` in `[1, 2]`, and `initial_deviation` in `[-10, 10]`.
- Cobweb accepts `supply_elasticity` and `demand_elasticity` in `[0.01, 20]`, `price_adjustment` in `[0, 20]`, `inventory_retention` in `[0, 0.99]`, `initial_log_price` in `[-20, 20]`, and `initial_inventory` in `[-10, 10]`.

Send all four sweep fields together. `sweep_param` is a parameter name from the chosen model, `sweep_min < sweep_max` defines an inclusive range, and `sweep_steps` is an integer in `[2, 128]`. `bifurcation` is empty with no sweep. Each point is `{ parameter: number, min: number | null, max: number | null, samples: number[] }`. Extrema and up to 32 plotted samples come from the tail of the first trajectory coordinate. A breakdown at a sweep point returns null extrema and no samples.

`trajectory` is an array of numeric triples, one per completed transition. `steps_completed` is its length and can be shorter than requested on breakdown. `lyapunov_lambda` is the estimated largest finite-time exponent, or `null` when the orbit does not yield an estimate. `lyapunov_time_unit` is `model_time` for Keen and `tick` for both maps. `regime` is `convergent_fixed_point`, `limit_cycle`, `chaotic_attractor`, or `divergent_breakdown`. `limit_cycle` is provisional for bounded orbits without clear evidence of convergence or a positive exponent.

For a dense grid, send `sweep_y_param`, `sweep_y_min`, `sweep_y_max` and `sweep_y_steps` alongside the first axis. A grid supports up to 256 points per axis and 160 million total trajectory steps. Two-axis rows add `parameter_y` and may add `lyapunov_lambda`. `sweep_backend` reports `rayon` or `wgpu`. Enable GPU support with `cargo build -p sim-web --features sim-core/chaos-gpu`. The experiment can fall back to Rayon if a compute adapter is unavailable.

`live_world` accepts `steps` in `[1, 2400]`, defaulting to `240`, and optionally accepts `physics`. It advances the forked world using its current policy. The trajectory is `[wage_share, employment_rate, debt_ratio]` where the last coordinate divides private bank loans by annualized nominal value-added GDP. It reports `regime: "observed_trajectory"`, `lyapunov_lambda: null`, `lyapunov_time_unit: "month"`, and an empty `bifurcation`. The current workbench state is unaffected.

### Milestone 3 streams

Send JSON with `POST` and consume `text/event-stream` with streaming `fetch`. Each named SSE message contains JSON in its `data` field. Keep-alive comments may appear between events. Requests with invalid JSON return HTTP 400 and `{ error }`. An accepted stream closes after `result` or `error`.

#### Meso clearing

`POST /api/meso/stream` accepts the same body as `POST /api/meso/run`:

```ts
{
  seed: number
  mode: 'cash_only' | 'trade_credit' | 'emergency_credit'
  steps: number // 1–60
  shock_severity: number // 0–1
  shock_supplier_id?: string
  shock_region?: string
  shock_sector?: string
  compare_all_modes?: boolean
  use_world_context?: boolean
}
```

`use_world_context` uses the current seed, relative sector prices and inventory lag. If the request omits explicit shock selectors and the world has an active shock, its corresponding sector and remaining duration seed the meso shock. `shock_severity` controls the size. The JSON endpoint returns the same result directly.

| Event | Data |
| --- | --- |
| `progress` | `{ mode, tick, ticks, phase, firms, households, banks }`. Phases are `opening`, `clearing`, `comparison`, `complete`. |
| `result` | `{ seed, mode, steps, shock, nodes, edges, events, snapshots, comparison, conservation, trace }`. |
| `error` | `{ error }`. |

Opening and closing snapshots contain all 2,500 firms, 7,500 households and 15 banks (`full_balances: true`). Intermediate snapshots contain focused firms, non-healthy firms and banks, with conservation evaluated for the entire economy on every tick in every mode. Ledger amounts are signed decimal strings of micro-units. `net_financial_assets` is `"0"` in a balanced snapshot, including the clearinghouse reserve liability and matched interbank claims. `nodes[].type` is `firm`, `household` or `bank`. Edges have `supply`, `trade_credit`, `bank_credit` or `interbank` layers. The event log contains a bounded causal trace around shock-connected firms and the banks. `trace` reports `{ total_events, recorded_events, focus_firms }`.

#### Model provider and live takeover

`GET /api/ai/provider` returns `{ base_url, model, has_api_key, configured }`. `POST /api/ai/provider` sets `{ base_url: string, model: string, api_key?: string | null }` and returns the same public state. An omitted or blank key is retained when the normalized Base URL is unchanged. Changing that URL clears the previous key unless the request provides a new one. Submit `null` to clear the key explicitly. The workbench process holds the key in memory until it exits. Both model routes use the latest saved settings when starting a request. The Base URL may be a custom HTTP(S) address or API prefix. A host-only URL uses `/v1`. The client appends `/chat/completions` to the prefix and disables redirects.

`POST /api/ai/takeover/stream` accepts `{ ticks?: number, model?: string }`. It defaults to four ticks and the configured model. One takeover can run at a time with a limit of 24 ticks. Missing model configuration returns HTTP 503, a non-local browser origin returns HTTP 403, and an already active takeover returns HTTP 409. The noisy `PublicObservation` with free-text memos removed and the current policy accompany the stable tool and system prefix. Each valid `UpdatePolicy` commits one tick to the main simulation and POMDP. A concurrent world mutation ends the stream before a stale decision can be applied.

| Event | Data |
| --- | --- |
| `started` | `{ model, ticks, world_tick }` |
| `pilot` | Paired pilot measurements with `tick`, `attempt`, `control`, `treatment`, and `delta`. |
| `memo` | `{ tick, attempt, note }` when the model records a strategic memo. |
| `thinking` | `{ tick, attempt, text }`, emitted when the provider exposes a reasoning delta. |
| `tool_call` | `{ tick, tool: "UpdatePolicy", args }` after schema validation. |
| `policy` | `{ tick, changes: [{ field, before, after }], policy, observation, snapshot }` after successful application. |
| `usage` | `{ tick, attempt, prompt_tokens, cached_tokens, completion_tokens, cache_hit_rate, valid_action, finish_reason }` for each completed provider response. |
| `retry` | `{ tick, attempt, error }` when validation rejects an answer and another attempt starts. The workbench stays on the same world tick. |
| `result` | `{ model, ticks, completed_ticks, valid_actions, attempts, prompt_tokens, cached_tokens, completion_tokens, cache_hit_rate }`. |
| `error` | `{ error }`. Previously applied ticks remain in the world. |

`POST /api/ai/arena/stream` uses the same request, origin checks, and run lock. It forks the simulation and observation stream. Its policy events carry the branch's `world_tick` and omit the live snapshot. The final result adds `benchmark` with AI, OGAS and market scorecards, trajectories and solver counts. Ending or cancelling the comparison leaves the live world untouched.

Cache hit rate divides provider-reported cached tokens by prompt tokens. The final event uses the ratio of totals, including rejected attempts. Missing provider measurements are `null`.
