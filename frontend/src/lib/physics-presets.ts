import type { PhysicsPreset, WorldPhysics } from './types'

// Configuration fingerprints from PhysicsPreset::physics. Used only to label a server snapshot.
const legacy: WorldPhysics = {
  schema_version: 1,
  wage_regime: 'phillips_curve',
  price_regime: 'excess_demand_tatonnement',
  credit_regime: 'endogenous_deposit_creation',
  bank_resolution_regime: 'capital_buffer_cap',
  tech_regime: 'capital_deepening_trpf',
  budget_constraint: 'legacy_policy_driven',
  phillips_slope: 0.08,
  target_employment: 0.94,
  price_adjustment_speed: 0.12,
  labor_value_weight: 0,
  brock_hommes_beta: 1,
  market_volatility_scale: 0,
  market_news_jump_intensity: 0,
  market_volatility_clustering: 0,
  inventory_lag: 0.25,
  hard_rationing: false,
  input_substitution_elasticity: 0,
  cost_markup: .18,
  wage_inflation_indexation: .25,
  external_finance_elasticity: .9,
  grievance_diffusion: .12,
  government_consumption_share: .14,
  normal_capacity_utilization: .82,
  investment_utilization_sensitivity: .03,
  investment_profit_sensitivity: .02,
  investment_q_sensitivity: .01,
  investment_adjustment_speed: .18,
  demographic_regime: 'stationary',
  interest_rate_closure: 'policy_exogenous',
  nominal_anchor: 'endogenous_credit',
  monetary_policy_rule: 'none',
  bohn_fiscal_feedback: 0,
  government_debt_target: .60,
  unemployment_insurance_replacement_rate: null,
  wage_floor_fraction: 0,
  bargaining_coverage: 1,
  interest_clearing_sensitivity: 0,
  natural_rate_adjustment: 0,
  inflation_target: .02,
  output_gap_weight: .5,
  money_growth_target: .05,
  price_level_band: .02,
  labor_supply_elasticity: 0,
  credit_demand_anchor: 'on',
  credit_target_gearing: .30,
  task_reinstatement_feedback: .005,
  real_wage_norm_adjustment: .02,
  marxian_value_price_wage_adjustment: 0,
  labor_dispute_labor_loss_scale: 1,
  wage_share_target: .55,
  wage_share_adjustment: 0,
  firm_credit_to_gdp_limit: 0,
  interfirm_cash_pool_share: 0,
  monetary_helicopter_rate: 0,
  inflation_expectation_weight: 0,
  price_inflation_indexation: 0,
}

export const INTEREST_RATE_CLOSURE_LABELS = {
  policy_exogenous: '外生政策利率',
  loanable_funds_clearing: '可贷资金价格反馈',
  natural_rate_gap: '自然利率缺口',
} as const

export const NOMINAL_ANCHOR_LABELS = {
  endogenous_credit: '内生信用',
  inflation_target: '通胀目标利率规则',
  monetary_aggregate_rule: '货币总量信贷上限',
  price_level_target: '价格水平目标',
} as const

const presets: Record<PhysicsPreset, WorldPhysics> = {
  legacy,
  keynesian_sfc: {
    ...legacy, wage_regime: 'rigid_sticky', price_regime: 'cost_plus_markup',
    tech_regime: 'schumpeterian_endogenous', budget_constraint: 'soft_budget_with_monetary_backstop',
    task_reinstatement_feedback: 0, real_wage_norm_adjustment: 0,
    marxian_value_price_wage_adjustment: 0,
    input_substitution_elasticity: .35, wage_inflation_indexation: .45,
  },
  marxian: {
    ...legacy, wage_regime: 'marxian_reserve_army', price_regime: 'labor_value_anchored',
    bank_resolution_regime: 'insolvency_write_off_with_contagion', budget_constraint: 'hard_budget', labor_value_weight: 0.65,
    task_reinstatement_feedback: 0, real_wage_norm_adjustment: 0,
    marxian_value_price_wage_adjustment: 0,
    wage_inflation_indexation: .5, grievance_diffusion: .25,
  },
  dsge: {
    ...legacy, wage_regime: 'market_clearing', price_regime: 'flexible_walrasian',
    credit_regime: 'reserve_constrained_loanable_funds', tech_regime: 'exogenous_tfp',
    budget_constraint: 'hard_budget', price_adjustment_speed: 0.45,
    task_reinstatement_feedback: 0, real_wage_norm_adjustment: 0,
    marxian_value_price_wage_adjustment: 0,
    input_substitution_elasticity: 1.2, external_finance_elasticity: .25, government_consumption_share: .10,
  },
  austrian: {
    ...legacy, wage_regime: 'market_clearing', price_regime: 'brock_hommes',
    credit_regime: 'reserve_constrained_loanable_funds', bank_resolution_regime: 'insolvency_write_off_with_contagion',
    tech_regime: 'schumpeterian_endogenous', budget_constraint: 'hard_budget',
    task_reinstatement_feedback: 0, real_wage_norm_adjustment: 0,
    marxian_value_price_wage_adjustment: 0,
    price_adjustment_speed: 0.30, brock_hommes_beta: 4,
    input_substitution_elasticity: .8, external_finance_elasticity: 1.3,
  },
  ogas: {
    ...legacy, wage_regime: 'rigid_sticky', price_regime: 'administered', credit_regime: 'state_quota_priority',
    budget_constraint: 'soft_budget_with_monetary_backstop', hard_rationing: true,
    task_reinstatement_feedback: 0, real_wage_norm_adjustment: 0,
    marxian_value_price_wage_adjustment: 0,
    government_consumption_share: .18,
  },
}

const fields = Object.keys(legacy) as (keyof WorldPhysics)[]

export function resolvePhysicsPreset(physics: WorldPhysics, supported: PhysicsPreset[]): PhysicsPreset | 'custom' {
  return supported.find((preset) => presets[preset] && fields.every((field) => physics[field] === undefined || physics[field] === presets[preset][field])) ?? 'custom'
}
