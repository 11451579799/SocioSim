export type ExogenousShock = 'None' | 'AgriDrought' | 'EnergyEmbargo' | 'FinancialPanic' | 'AiAutomationSurge' | 'GlobalRecession' | 'GlobalSupplyChainShock'
export type PolicyAnchor = 'market' | 'keynesian' | 'ogas' | 'angang'
export type PhysicsPreset = 'legacy' | 'keynesian_sfc' | 'marxian' | 'dsge' | 'austrian' | 'ogas'

export interface PhysicsSuite {
  id: string
  label_zh: string
}

export interface EconomicSchool {
  id: string
  label_zh: string
  mechanism_zh: string
}

export interface WorldPhysics {
  schema_version: 1
  wage_regime: 'phillips_curve' | 'rigid_sticky' | 'market_clearing' | 'marxian_reserve_army'
  price_regime: 'excess_demand_tatonnement' | 'cost_plus_markup' | 'labor_value_anchored' | 'flexible_walrasian' | 'administered' | 'brock_hommes'
  credit_regime: 'endogenous_deposit_creation' | 'reserve_constrained_loanable_funds' | 'state_quota_priority'
  bank_resolution_regime: 'capital_buffer_cap' | 'insolvency_write_off_with_contagion'
  tech_regime: 'capital_deepening_trpf' | 'schumpeterian_endogenous' | 'exogenous_tfp'
  budget_constraint: 'legacy_policy_driven' | 'hard_budget' | 'soft_budget_with_monetary_backstop'
  phillips_slope: number
  target_employment: number
  lagged_labor_market_denominator?: boolean
  sticky_wage_raise_adjustment?: boolean
  price_adjustment_speed: number
  labor_value_weight: number
  brock_hommes_beta: number
  inventory_lag: number
  input_substitution_elasticity?: number
  cost_markup?: number
  inventory_markup_discount?: number
  wage_inflation_indexation?: number
  external_finance_elasticity?: number
  grievance_diffusion?: number
  government_consumption_share?: number
  normal_capacity_utilization?: number
  investment_utilization_sensitivity?: number
  investment_profit_sensitivity?: number
  investment_q_sensitivity?: number
  investment_adjustment_speed?: number
  demographic_regime?: 'stationary' | 'aging'
  interest_rate_closure?: 'policy_exogenous' | 'loanable_funds_clearing' | 'natural_rate_gap'
  nominal_anchor?: 'endogenous_credit' | 'inflation_target' | 'monetary_aggregate_rule' | 'price_level_target'
  monetary_policy_rule?: 'none' | 'taylor1993'
  bohn_fiscal_feedback?: number
  government_debt_target?: number
  unemployment_insurance_replacement_rate?: number | null
  wage_floor_fraction?: number
  bargaining_coverage?: number
  interest_clearing_sensitivity?: number
  natural_rate_adjustment?: number
  inflation_target?: number
  target_inflation_expectations?: boolean
  replacement_cost_accounting?: boolean
  output_gap_weight?: number
  money_growth_target?: number
  price_level_band?: number
  labor_supply_elasticity?: number
  market_volatility_scale?: number
  market_news_jump_intensity?: number
  market_volatility_clustering?: number
  credit_demand_anchor?: 'off' | 'on'
  credit_target_gearing?: number
  task_reinstatement_feedback?: number
  real_wage_norm_adjustment?: number
  marxian_value_price_wage_adjustment?: number
  labor_dispute_labor_loss_scale?: number
  wage_share_target?: number
  wage_share_adjustment?: number
  firm_credit_to_gdp_limit?: number
  payroll_loan_maturity_months?: number
  credit_refinancing?: {
    panic_collateral_haircut: number
    overdue_writeoff_months: number
  } | null
  asset_based_payroll_credit?: boolean
  payroll_inventory_advance_rate?: number | null
  revolving_payroll_credit?: boolean
  startup_credit_wage_transition?: {
    months: number
    initial_firm_credit_to_gdp_limit: number
    initial_wage_share_target: number
  } | null
  interfirm_cash_pool_share?: number
  monetary_helicopter_rate?: number
  inflation_expectation_weight?: number
  price_inflation_indexation?: number
}

export interface PolicyPrimitives {
  admin_price_weight: number[]
  guided_price: number[]
  rationing_weight: number[]
  bailout_rate: number[]
  price_band_limit: number
  bankruptcy_equity_threshold: number
  policy_credit_quota: number
  share_capital: number
  share_labor: number
  share_state: number
  workplace_democracy: number
  income_tax_base: number
  income_tax_progressivity: number
  corp_tax_rate: number
  vat_rate: number
  carbon_tax_rate: number
  welfare_transfer_share: number
  public_investment_share: number
  policy_interest_rate: number
  reserve_requirement: number
  car_minimum: number
  lcr_minimum: number
  stock_market_openness: number
  lolr_facility_cap: number
  centralization_degree: number
  telemetry_investment: number
  audit_probability: number
  audit_penalty_mult: number
  ratchet_coefficient: number
  whistleblower_bounty: number
}

export interface AblationConfig {
  enable_reform_costs: boolean
  enable_downward_wage_rigidity: boolean
  enable_endogenous_bank_credit: boolean
  enable_workplace_democracy_tfp: boolean
  enable_capital_deepening_trpf: boolean
  enable_financial_accelerator: boolean
  enable_demographics: boolean
  enable_ecology: boolean
  enable_politics: boolean
}

export interface InstitutionalCosts {
  reform_fiscal_cost_share: number
  disorganization_multiplier: number
  admin_labor_share: number
  market_transaction_drag: number
  local_fragmentation_drag: number
  ogas_energy_overhead: number
}

export interface TickReport {
  tick: number
  nominal_gdp: number
  gross_output?: number
  intermediate_consumption?: number
  corporate_tax_paid?: number
  real_gdp: number
  cpi?: number
  inflation_monthly: number
  unemployment_rate: number
  nominal_wage: number
  negotiated_worker_distributions?: number
  shortage_ratio: number
  supply_chain_bottleneck: number
  necessity_budget_share: number
  active_shock: ExogenousShock
  money_supply_m1: number
  private_money_supply_m1?: number
  treasury_tga?: number
  net_gov_bond_issuance?: number
  gov_debt_to_gdp_annual: number
  private_debt_to_gdp_annual?: number
  /** Exact raw Money i128 decimal string (micro-money); present only while the anchor is On. */
  credit_target_stock?: string
  /** Target debt divided by annualized nominal GDP, same denominator as private_debt_to_gdp_annual. */
  credit_target_debt_gdp?: number
  /** Target debt divided by lagged nominal replacement capital. */
  credit_target_gearing?: number
  /** Signed opening debt minus target, exact raw Money i128 decimal string (micro-money). */
  credit_gap_to_target?: string
  /** Aggregate MonetaryAggregateRule cap reduction only, exact raw Money i128 decimal string. */
  rationed_demand?: string
  payroll_credit?: {
    bank_originations_raw: string
    bank_payroll_originations_raw: string
    bank_principal_repayments_raw: string
    payroll_credit_demand_raw: string
    panic_credit_withheld_raw: string
    unfunded_payroll_raw: string
    bank_origination_capacity_raw: string
    working_capital_headroom_raw: string
    bank_capital_buffer: number
    payroll_rationed_labor: number
  }
  bank_car: number
  car_numerator?: number
  car_rwa?: number
  bank_tier1_leverage_ratio?: number
  bank_total_assets?: number
  capacity_utilization?: number
  gross_investment_rate?: number
  market_equity_real?: number
  replacement_capital_real?: number
  listed_equity_float_share?: number
  tobin_q_legacy_fallback?: boolean
  melt?: number
  sector_labor_values?: number[]
  bank_lcr: number
  corridor_utilization: number
  costs: InstitutionalCosts
  marxian: {
    labor_values: number[]
    price_value_deviation: number
    dept_i_share: number
    dept_ii_share: number
    reproduction_imbalance: number
    organic_composition_occ: number
    surplus_value_rate: number
    general_profit_rate: number
    wage_share: number
    employment_rate: number
  }
  physical_electricity_index: number
  physical_freight_index: number
  finance: {
    stock_index: number
    stock_open?: number
    stock_high?: number
    stock_low?: number
    fundamental_value: number
    order_flow?: number
    turnover?: number
    fundamentalist_order?: number
    chartist_order?: number
    price_log_change?: number
    chartist_share: number
    mean_tobin_q: number
    mean_efp: number
    financial_stress_index: number
    minsky_ponzi_share: number
    npl_ratio: number
    hhi_concentration: number
  }
  demographics: {
    total_population: number
    effective_labor_force: number
    dependency_ratio: number
    skill_mismatch_index: number
    skill_productivity_mult: number
    retraining_rate_monthly: number
  }
  ecology: {
    monthly_emissions: number
    carbon_stock: number
    temperature_anomaly_c: number
    climate_damage_mult: number
    disaster_shock_loss: number
    ecology_tfp_mult: number
    fossil_reserve_ratio: number
    agri_yield_health: number
  }
  politics: {
    grievance: number
    strike_labor_loss: number
    execution_fidelity: number
    social_stability_index: number
    policy_credibility: number
    narrative_hoarding: number
    narrative_bank_run: number
    elite_overproduction: number
  }
  spatial: {
    corridor_utilization: number
    congestion_drag: number
    urban_rent_pressure: number
    regional_dispersion_index: number
    migration_flow_rate: number
  }
  tech: {
    automation_frontier: number
    new_task_frontier: number
    net_displacement_pressure: number
    mean_tfp: number
  }
  external_trade?: ExternalTradeMetrics
}

export interface ExternalTradeMetrics {
  exports: number
  imports: number
  trade_balance: number
  fx_reserves: number
  exchange_rate: number
  import_price_index: number
  real_exchange_rate?: number
  effective_import_share?: number
}

export interface PublicObservation {
  tick: number
  reported_nominal_gdp: number
  reported_unemployment_rate: number
  reported_inflation_monthly: number
  reported_shortage_ratio: number
  gov_debt_to_gdp_annual: number
  bank_car: number
  bank_lcr: number
  corridor_utilization: number
  telemetry_electricity_index: number
  telemetry_freight_index: number
  stock_index: number
  policy_credibility: number
  black_market_premium: number
  physical_forensic_gap: number
  supply_chain_bottleneck: number
  weak_signal_briefs: string[]
  agent_memos: string[]
}

export interface SectorSnapshotDto {
  index: number
  name_zh: string
  department: 'DeptI' | 'DeptII'
  is_necessity: boolean
  price: number
  output: number
  demand: number
  inventory: number
  capital_stock: number
  firm_deposits: number
  bank_loans: number
  labor_value: number
  direct_labor: number
  capital_coeff: number
  tfp: number
  tobin_q: number
  efp: number
  admin_price_weight: number
  rationing_weight: number
  bailout_rate: number
}

export interface LedgerSummaryDto {
  hh_low_mpc_deposits: number
  hh_high_mpc_deposits: number
  gov_deposits: number
  private_money_supply_m1?: number
  treasury_tga?: number
  gov_bonds_liab: number
  bank_reserves: number
  bank_loans_total: number
  bank_gov_bonds: number
  cb_gov_bonds?: number
  bank_deposits_liab: number
  bank_equity: number
  bank_tier1_leverage_ratio?: number
  bank_total_assets?: number
  bank_car: number
  bank_lcr: number
  cumulative_npl_writeoffs: number
  net_financial_assets_raw: string
  exact_conservation_ok: boolean
}

export interface DebugLogRow {
  tick: number
  real_gdp: number
  nominal_gdp: number
  cpi: number
  capital_stock: number
  depreciation: number
  net_investment: number
  climate_damage_mult: number
  car_numerator: number
  car_rwa: number
  car: number
  melt: number
  fundamental_value: number
  stock_index: number
  chartist_share: number
  order_flow: number
  turnover: number
  mean_efp: number
  ponzi_share: number
  net_financial_assets_raw: string
}

export interface DebugLogsDto { enabled: boolean; rows: DebugLogRow[] }

export interface RegionDto {
  index: number
  id: string
  name_zh: string
  specialization: string
  lon: number
  lat: number
  land_rent_index: number
  population_share: number
}

export interface CorridorDto {
  from_idx: number
  to_idx: number
  from_name: string
  to_name: string
  capacity: number
  current_load: number
  load_ratio: number
  freight_cost_rate: number
}

export interface PilotExperimentReport {
  sector_index: number
  sector_name_zh: string
  horizon_ticks: number
  mean_observed_gdp: number
  mean_observed_shortage: number
  mean_observed_inflation: number
}

export interface StateSnapshotDto {
  tick: number
  world_seed: number
  active_shock: ExogenousShock
  shock_ticks_remaining: number
  shock_recovering: boolean
  smart_shock_enabled: boolean
  shock_options: { id: ExogenousShock; label_zh: string }[]
  policy: PolicyPrimitives
  world_physics: WorldPhysics
  physics_presets: PhysicsPreset[]
  physics_suites?: PhysicsSuite[]
  active_suite?: string | null
  economic_schools?: EconomicSchool[]
  active_economic_school?: string | null
  active_policy_anchor?: PolicyAnchor | null
  institutions?: Institutions
  physics_warnings: string[]
  ablation: AblationConfig
  costs: InstitutionalCosts
  sectors: SectorSnapshotDto[]
  a_matrix: number[][]
  ledger: LedgerSummaryDto
  latest_report: TickReport | null
  history_cursor?: string
  report_history: TickReport[]
  latest_obs: PublicObservation | null
  regions: RegionDto[]
  corridors: CorridorDto[]
  audit_history: string[]
  last_pilot: PilotExperimentReport | null
  status_message: string
}

export interface PilotRequest {
  sector_index: number
  horizon_ticks: number
  admin_price_override?: number
  telemetry_override?: number
}

export type FailureMode = 'CobwebOverSteering' | 'NaiveGullibility' | 'GoodhartExploitation' | 'InstitutionalMismatch'
export interface DiagnosticFinding {
  mode: FailureMode
  mode_zh: string
  severity: number
  summary_zh: string
}

export interface BenchmarkScorecard {
  label: string
  world_seed: number
  ticks: number
  mean_real_gdp: number
  mean_unemployment: number
  inflation_volatility: number
  mean_shortage_ratio: number
  mean_profit_rate: number
  mean_price_value_deviation: number
  mean_stability: number
  ecology_health: number
  collapsed: boolean
  diagnostics: DiagnosticFinding[]
}

export interface Institutions {
  collective_rent_sharing: number
}

export interface ArenaContext {
  world_seed: number
  start_tick: number
  world_physics: WorldPhysics
  economic_school: string | null
  institutions: Institutions
  shock: string
  shock_start_tick: number | null
  shock_duration: number
}

export interface AiProviderProfile {
  id: string
  name: string
  base_url: string
  model: string
  has_api_key: boolean
  configured: boolean
  models: string[]
}

export interface AiProviderStatus {
  base_url: string
  model: string
  has_api_key: boolean
  configured: boolean
  active_id: string | null
  profiles: AiProviderProfile[]
}

export interface ArenaResult {
  context?: ArenaContext
  market: BenchmarkScorecard
  ogas: BenchmarkScorecard
  angang: BenchmarkScorecard
  market_reports: TickReport[]
  ogas_reports: TickReport[]
  angang_reports: TickReport[]
}

export interface SqlResult {
  parquet_path: string
  headers: string[]
  rows: string[][]
}

export type ChaosModel = 'keen_goodwin_minsky' | 'brock_hommes_asset' | 'cobweb_lagged_inventory' | 'live_world'
export type ChaosRegime = 'convergent_fixed_point' | 'limit_cycle' | 'chaotic_attractor' | 'divergent_breakdown' | 'observed_trajectory'
export type ChaosRequest = {
  model: ChaosModel
  steps?: number
  params?: Record<string, number>
  physics?: WorldPhysics
  basin?: boolean
} & (
  | { sweep_param?: never; sweep_min?: never; sweep_max?: never; sweep_steps?: never }
  | { sweep_param: string; sweep_min: number; sweep_max: number; sweep_steps: number
      sweep_y_param?: string; sweep_y_min?: number; sweep_y_max?: number; sweep_y_steps?: number }
)

export interface BifurcationPoint {
  parameter: number
  parameter_y?: number
  min: number | null
  max: number | null
  samples: number[]
  lyapunov_lambda?: number | null
}

export interface LyapunovBasin {
  width: number
  height: number
  x_min: number
  x_max: number
  z_min: number
  z_max: number
  lambda: (number | null)[]
  backend: 'rayon' | 'wgpu'
}

export interface ChaosResult {
  trajectory: [number, number, number][]
  lyapunov_lambda: number | null
  regime: ChaosRegime
  bifurcation: BifurcationPoint[]
  steps_completed: number
  state_labels: [string, string, string]
  lyapunov_time_unit: 'model_time' | 'tick' | 'month'
  resolved_params?: Record<string, number>
  sweep_backend?: 'rayon' | 'wgpu'
  basin?: LyapunovBasin | null
}

export type MesoMode = 'cash_only' | 'trade_credit' | 'emergency_credit'
export type MesoLayer = 'supply' | 'trade_credit' | 'bank_credit' | 'interbank'
export type MesoStatus = 'healthy' | 'illiquid' | 'insolvent' | 'distressed' | 'resolved'
export type MesoEventType = 'SupplierDisrupted' | 'OrderPlaced' | 'ShipmentDelivered' | 'InvoiceCreated' |
  'InvoiceMatured' | 'InvoiceSettled' | 'PaymentOverdue' | 'InvoiceDefaulted' | 'BankImpaired' |
  'CreditTightened' | 'EmergencyLoanIssued' | 'BankResolved' | 'FirmIlliquid' | 'FirmInsolvent' |
  'ShipmentShortfall' | 'CashSettled' | 'BankProvisionReleased' | 'EmergencyLoanRepaid' | 'BankDistressed' |
  'HouseholdWagesPaid' | 'HouseholdPurchase' | 'InterbankSettled' | 'InterbankFunded' | 'InterbankRepaid' |
  'InterbankDefaulted' | 'BankLoanWrittenOff' | 'BankLoanRecovered'

export interface MesoRequest {
  seed: number
  shock_supplier_id?: string
  shock_region?: string
  shock_sector?: string
  shock_severity: number
  mode: MesoMode
  steps: number
  compare_all_modes?: boolean
  use_world_context?: boolean
}

export interface MesoNode {
  id: string
  label: string
  type: 'firm' | 'household' | 'bank'
  region: string | null
  sector: string | null
}

// Rust signed i128 values serialized as base-10 integers at conservation.scale.
export type MesoAmount = string

export interface MesoEdge {
  id: string
  layer: MesoLayer
  source: string
  target: string
  amount: MesoAmount
}

export interface MesoPosting {
  node_id: string
  account: string
  amount: MesoAmount
}

export interface MesoEvent {
  id: string
  step: number
  timestamp: string
  type: MesoEventType
  source: string
  target: string
  amount: MesoAmount
  edge_id: string | null
  root_cause_event_id: string | null
  parent_event_id: string | null
  invoice_id: string | null
  postings: MesoPosting[]
  description: string
}

export interface MesoNodeBalance {
  id: string
  cash: MesoAmount
  inventory: MesoAmount
  receivables: MesoAmount
  payables: MesoAmount
  bank_debt: MesoAmount
  capital: MesoAmount
  status: MesoStatus
}

export interface MesoSnapshot {
  step: number
  timestamp: string
  edges: MesoEdge[]
  nodes: MesoNodeBalance[]
  conservation: {
    net_financial_assets: MesoAmount
    expected_net_financial_assets: MesoAmount
    balanced: boolean
  }
}

export interface MesoSummary {
  mode: MesoMode
  production: MesoAmount
  unfilled_orders: MesoAmount
  trade_credit_outstanding: MesoAmount
  overdue: MesoAmount
  defaults: MesoAmount
  bank_losses: MesoAmount
  emergency_credit: MesoAmount
  illiquid_firms: number
  insolvent_firms: number
  distressed_banks: number
}

export interface MesoResult {
  seed: number
  mode: MesoMode
  steps: number
  shock: { supplier_id: string | null; region: string | null; sector: string | null; severity: number }
  nodes: MesoNode[]
  edges: MesoEdge[]
  events: MesoEvent[]
  snapshots: MesoSnapshot[]
  comparison: MesoSummary[]
  conservation: {
    scale: number
    initial_net_financial_assets: MesoAmount
    final_net_financial_assets: MesoAmount
    balanced: boolean
  }
}

export interface SaveSlotSummary {
  id: string
  label: string
  auto: boolean
  tick: number
  world_seed: number
  real_gdp: number
  exact_conservation_ok: boolean
}

export interface MesoProgress {
  mode: MesoMode
  tick: number
  ticks: number
  phase: string
  firms: number
  households: number
  banks: number
}

export interface TakeoverUsage {
  tick: number
  competitor_index?: number
  competitor_label?: string
  attempt: number
  valid_action: boolean
  finish_reason: string | null
  prompt_tokens: number | null
  cached_tokens: number | null
  completion_tokens: number | null
  cache_hit_rate: number | null
}

export interface TakeoverPolicyChange { field: string; before: unknown; after: unknown }

interface PilotMeasures {
  mean_observed_gdp: number
  mean_observed_unemployment?: number
  mean_observed_shortage: number
  mean_observed_inflation: number
  mean_observed_stability?: number
  mean_observed_ecology?: number
}

export interface TakeoverPilot {
  tick: number
  competitor_index?: number
  competitor_label?: string
  attempt: number
  sector_index: number
  sector_name_zh: string
  horizon_ticks: number
  control: PilotMeasures
  treatment: PilotMeasures
  delta: PilotMeasures
}

export interface TakeoverMemo {
  tick: number
  competitor_index?: number
  competitor_label?: string
  attempt: number
  note: string
}

export type ArenaCompetitorKind = 'llm' | 'ogas' | 'market' | 'angang'

export type ArenaCompetitorSpec =
  | { kind: 'llm'; provider_id?: string; model?: string; label?: string }
  | { kind: 'ogas'; label?: string }
  | { kind: 'market'; label?: string }
  | { kind: 'angang'; label?: string }

export interface ArenaCompetitorResult {
  id: string
  kind: ArenaCompetitorKind
  name: string
  scorecard: BenchmarkScorecard
  reports: TickReport[]
}

export interface AiArenaBenchmark {
  competitors?: ArenaCompetitorResult[]
  ai?: BenchmarkScorecard
  ogas?: BenchmarkScorecard
  market?: BenchmarkScorecard
  ai_reports?: TickReport[]
  ogas_reports?: TickReport[]
  market_reports?: TickReport[]
  ogas_highs_ticks: number
  ogas_relaxed_ticks: number
}

export interface McpTakeoverOptions {
  ticks: number
  model?: string
  call_interval?: number
  temperature?: number
  max_tokens?: number
  max_retries?: number
  allow_pilot?: boolean
  allow_memo?: boolean
  shock?: ExogenousShock
  competitors?: ArenaCompetitorSpec[]
}

export interface TakeoverResult {
  model: string
  ticks: number
  completed_ticks: number
  valid_actions: number
  call_interval?: number
  attempts: number
  prompt_tokens: number | null
  cached_tokens: number | null
  cache_hit_rate: number | null
}

export interface TakeoverEvents {
  started: { model: string; ticks: number }
  thinking: { tick: number; competitor_index?: number; competitor_label?: string; attempt: number; text: string }
  retry: { tick: number; competitor_index?: number; competitor_label?: string; attempt: number; error: string }
  tool_call: { tick: number; competitor_index?: number; competitor_label?: string; tool: string; args: unknown }
  policy: { tick: number; world_tick?: number; competitor_index?: number; competitor_label?: string; called_model?: boolean; changes: TakeoverPolicyChange[]; policy: PolicyPrimitives; observation: unknown; snapshot?: StateSnapshotDto }
  pilot: TakeoverPilot
  memo: TakeoverMemo
  usage: TakeoverUsage
  result: TakeoverResult
}

export interface AiArenaResult extends TakeoverResult { benchmark: AiArenaBenchmark }
export type AiArenaEvents = Omit<TakeoverEvents, 'result'> & { result: AiArenaResult }

export type NationalProfileId = 'stylized' | 'us_bea_z1' | 'cn_nbs_fof'

export type IrfScenario =
  | 'rate_hike'
  | 'tax_cut'
  | 'fiscal_expansion'
  | 'transfer_expansion'
  | 'external_demand_shock'
  | 'custom_policy_delta'

export interface CustomPolicyDelta {
  policy_interest_rate_delta?: number
  income_tax_base_delta?: number
  vat_rate_delta?: number
  corp_tax_rate_delta?: number
  public_investment_share_delta?: number
  welfare_transfer_share_delta?: number
  export_demand_scale?: number
}

export interface IrfRequest {
  scenario: IrfScenario
  horizon_months?: number
  shock_duration_months?: number
  magnitude?: number
  disable_policy_lag?: boolean
  custom_policy_delta?: CustomPolicyDelta
  calibration_profile?: string
}

export interface IrfLevelSnapshot {
  real_gdp: number
  nominal_gdp: number
  cpi: number
  unemployment_rate: number
  effective_lending_rate: number
  private_money_supply_m1: number
  treasury_tga: number
  gov_debt_to_gdp_annual: number
  trade_balance: number
  exchange_rate: number
  capacity_utilization: number
  stock_index: number
}

export interface IrfPoint {
  horizon: number
  tick: number
  real_gdp_pct: number
  nominal_gdp_pct: number
  cpi_pct: number
  inflation_ann_pp: number
  unemployment_pp: number
  effective_lending_rate_pp: number
  private_m1_pct: number
  treasury_tga_delta: number
  gov_debt_gdp_pp: number
  net_gov_bond_issuance_delta: number
  trade_balance_delta: number
  exchange_rate_pct: number
  real_exchange_rate_pct: number
  effective_import_share_pp: number
  capacity_utilization_pp: number
  investment_rate_pp: number
  wage_share_pp: number
  stock_index_pct: number
  baseline: IrfLevelSnapshot
  counterfactual: IrfLevelSnapshot
}

export interface IrfSanityCheck {
  metric: string
  observed: number
  expected_band: string
  status: 'pass' | 'warn' | 'fail'
  note_zh: string
}

export interface IrfMultipliers {
  peak_real_gdp_pct: number
  peak_real_gdp_horizon: number
  peak_unemployment_pp: number
  peak_cpi_pct: number
  peak_lending_rate_pp: number
  end_private_m1_pct: number
  end_treasury_tga_delta: number
  cumulative_real_gdp_delta: number
  multiplier_12m?: number | null
  multiplier_24m?: number | null
  multiplier_cumulative?: number | null
  rate_gdp_elasticity_per_100bp?: number | null
  trade_balance_trough: number
  trade_balance_recovery_share?: number | null
  sanity_checks: IrfSanityCheck[]
}

export interface IrfResult {
  scenario: IrfScenario
  scenario_label_zh: string
  calibration_profile: string
  start_tick: number
  horizon_months: number
  shock_duration_months: number
  magnitude: number
  policy_lag_active: boolean
  exact_conservation_ok: boolean
  points: IrfPoint[]
  multipliers: IrfMultipliers
}

export interface IrfSuiteResult {
  calibration_profile: string
  start_tick: number
  horizon_months: number
  shock_duration_months: number
  policy_lag_active: boolean
  scenarios: IrfResult[]
}

export type NarrativeStyle =
  | 'academic_paper'
  | 'economic_history_doc'
  | 'macro_news'
  | 'hybrid_switch'

export type NarrativeTriggerKind = 'annual' | 'major_event' | 'manual'

export interface NarrativeMetricsSummary {
  real_gdp_start: number
  real_gdp_end: number
  real_gdp_pct: number
  mean_inflation_monthly: number
  unemployment_end: number
  unemployment_delta_pp: number
  shortage_end: number
  financial_stress_end: number
  stock_pct: number
}

export interface PriorNarrativeTurn {
  from_tick: number
  to_tick: number
  sim_year: number
  effective_style: NarrativeStyle
  events?: string[]
  content: string
}

export interface NarrateRequest {
  style: NarrativeStyle
  trigger: NarrativeTriggerKind
  provider_id?: string
  model?: string
  from_tick?: number
  to_tick?: number
  events: string[]
  previous_summary?: string
  prior_narratives?: PriorNarrativeTurn[]
}

export interface NarrateFollowUpRequest {
  provider_id?: string
  model?: string
  style: NarrativeStyle
  from_tick?: number
  to_tick?: number
  events: string[]
  initial_content: string
  history: { role: 'user' | 'assistant'; content: string }[]
  question: string
}

export type NarrateFollowUpEvents = {
  started: { model: string }
  thinking: { text: string }
  delta: { text: string }
  result: { model: string; content: string }
}

export interface NarrativeFollowUp {
  id: string
  question: string
  answer: string
  reasoning: string
  model: string
  status: 'streaming' | 'done' | 'error'
  error?: string
}

export interface NarrateStartedEvent {
  model: string
  from_tick: number
  to_tick: number
  sim_year: number
  requested_style: NarrativeStyle
  effective_style: NarrativeStyle
  trigger: NarrativeTriggerKind
  events: string[]
  metrics: NarrativeMetricsSummary
}

export interface NarrateResultEvent extends NarrateStartedEvent {
  content: string
  usage?: {
    prompt_tokens: number | null
    cached_tokens: number | null
    completion_tokens: number | null
  }
  finish_reason?: string | null
}

export type NarrateEvents = {
  started: NarrateStartedEvent
  thinking: { text: string }
  delta: { text: string }
  result: NarrateResultEvent
}

export interface NarrativeEntry {
  id: string
  createdAt: string
  worldSeed: number
  fromTick: number
  toTick: number
  simYear: number
  requestedStyle: NarrativeStyle
  effectiveStyle: NarrativeStyle
  trigger: NarrativeTriggerKind
  model: string
  events: string[]
  metrics?: NarrativeMetricsSummary
  content: string
  reasoning: string
  status: 'streaming' | 'done' | 'error'
  error?: string
  followUps: NarrativeFollowUp[]
}
