import type { WorldPhysics } from '../lib/types'

export const regimes = [
  ['wage_regime', '工资形成', [
    ['phillips_curve', '菲利普斯曲线'], ['rigid_sticky', '刚性与黏性'],
    ['market_clearing', '市场出清'], ['marxian_reserve_army', '产业后备军'],
  ]],
  ['price_regime', '价格形成', [
    ['excess_demand_tatonnement', '超额需求试探'], ['cost_plus_markup', '成本加成'],
    ['labor_value_anchored', '劳动价值锚定'], ['flexible_walrasian', '瓦尔拉斯出清'],
    ['administered', '行政定价'], ['brock_hommes', 'Brock–Hommes'],
  ]],
  ['credit_regime', '信用供给', [
    ['endogenous_deposit_creation', '内生存款创造'], ['reserve_constrained_loanable_funds', '准备金约束可贷资金'],
    ['state_quota_priority', '国家配额优先'],
  ]],
  ['bank_resolution_regime', '银行处置', [
    ['capital_buffer_cap', '资本缓冲上限'], ['insolvency_write_off_with_contagion', '破产核销与传染'],
  ]],
  ['tech_regime', '技术演进', [
    ['capital_deepening_trpf', '资本深化与利润率下降'], ['schumpeterian_endogenous', '熊彼特式内生创新'],
    ['exogenous_tfp', '外生全要素生产率'],
  ]],
  ['budget_constraint', '预算约束', [
    ['legacy_policy_driven', '经典政策驱动'], ['hard_budget', '硬预算'],
    ['soft_budget_with_monetary_backstop', '货币后盾软预算'],
  ]],
  ['demographic_regime', '人口结构', [
    ['stationary', '稳定年龄结构'], ['aging', '人口老龄化'],
  ]],
  ['nominal_anchor', '名义锚', [
    ['endogenous_credit', '内生信用'], ['inflation_target', '通胀目标利率规则'],
    ['monetary_aggregate_rule', '货币总量信贷上限'], ['price_level_target', '价格水平目标'],
  ], 'endogenous_credit'],
  ['monetary_policy_rule', '货币政策规则', [
    ['none', '无额外规则'], ['taylor1993', 'Taylor 1993'],
  ], 'none'],
  ['interest_rate_closure', '利率闭合', [
    ['policy_exogenous', '政策外生利率'], ['loanable_funds_clearing', '可贷资金出清'],
    ['natural_rate_gap', '自然利率缺口'],
  ], 'policy_exogenous'],
  ['credit_demand_anchor', '企业信贷存量目标', [
    ['on', '开启'], ['off', '关闭'],
  ], 'on'],
] as const satisfies readonly [keyof WorldPhysics, string, readonly (readonly [string, string])[], string?][]

type Coefficient = readonly [key: keyof WorldPhysics, label: string, max: number, fallback?: number, step?: number, min?: number]

const coefficients = [
  ['phillips_slope', '菲利普斯曲线斜率', 1],
  ['target_employment', '目标就业率', 1],
  ['price_adjustment_speed', '价格调整速度', 1],
  ['labor_value_weight', '劳动价值权重', 1],
  ['brock_hommes_beta', 'Brock–Hommes 选择强度 β', 40],
  ['inventory_lag', '库存滞后', 1],
  ['input_substitution_elasticity', '中间投入替代弹性', 2, 0],
  ['cost_markup', '成本加成率', 1, .18],
  ['inventory_markup_discount', '未售库存加成折扣', 1, 0],
  ['wage_inflation_indexation', '工资通胀指数化', 1, .25],
  ['external_finance_elasticity', '外部融资溢价弹性', 4, .9],
  ['grievance_diffusion', '相邻地区不满扩散', 1, .12],
  ['government_consumption_share', '政府最终消费占比', .4, .14],
  ['normal_capacity_utilization', '正常产能利用率', 1, .82],
  ['investment_utilization_sensitivity', '投资·产能利用敏感度', .2, .03],
  ['investment_profit_sensitivity', '投资·利润率敏感度', .2, .02],
  ['investment_q_sensitivity', '投资·Tobin Q 敏感度', .2, .01],
  ['investment_adjustment_speed', '投资调整速度', 1, .18],
  ['market_volatility_scale', '市场波动强度', 10, 0],
  ['market_news_jump_intensity', '市场跳跃强度', 1, 0],
  ['market_volatility_clustering', '波动聚集程度', 1, 0],
] as const satisfies readonly Coefficient[]

export const coefficientGroups = [
  ['行为系数', coefficients],
  ['财政、货币与劳动制度', [
    ['inflation_target', '年化通胀目标', .20, .02],
    ['output_gap_weight', '产出缺口权重', 2, .5],
    ['money_growth_target', '货币增长目标', .30, .05],
    ['price_level_band', '价格水平容忍带', .20, .02],
    ['interest_clearing_sensitivity', '可贷资金利率敏感度', 5, 0],
    ['natural_rate_adjustment', '自然利率调整速度', 1, 0],
    ['bohn_fiscal_feedback', 'Bohn 财政反馈系数', 1, 0, .001],
    ['government_debt_target', '政府债务／年化 GDP 目标', 2, .60],
    ['labor_supply_elasticity', '劳动供给弹性', 2, 0],
    ['wage_floor_fraction', '工资地板（上期名义工资比例）', 1, 0],
    ['bargaining_coverage', '工资谈判覆盖比例', 1, 1],
  ]],
  ['现实锚定参数', [
    ['credit_target_gearing', '信贷目标杠杆率', .45, .30, .01, .20],
    ['interfirm_cash_pool_share', '企业间现金池比例', 1, 0],
    ['labor_dispute_labor_loss_scale', '罢工工时损失缩放', 1, 1],
    ['wage_share_target', '工资份额目标', 1, .55],
    ['wage_share_adjustment', '工资份额月度调整系数', .5, 0],
  ]],
] as const satisfies readonly (readonly [string, readonly Coefficient[]])[]

export type Parameter = readonly [key: string, label: string, initial: number, min: number, max: number]

export const models = {
  keen_goodwin_minsky: {
    name: 'Keen–Goodwin–Minsky',
    description: '连续时间模型，考察工资份额、就业率与债务比率的耦合。',
    sweep: 'investment_sensitivity',
    params: [
      ['productivity_growth', '生产率增长', 0.02, 0, 0.25],
      ['population_growth', '人口增长', 0.01, 0, 0.25],
      ['depreciation', '折旧率', 0.04, 0, 0.5],
      ['capital_output_ratio', '资本产出比', 3, 0.5, 20],
      ['interest_rate', '利率', 0.05, 0, 0.5],
      ['phillips_slope', '菲利普斯曲线斜率', 0.5, 0.001, 5],
      ['employment_target', '目标就业率', 0.9, 0.05, 0.99],
      ['investment_floor', '投资下限', 0.01, 0, 0.5],
      ['investment_scale', '投资规模', 0.22, 0.001, 1],
      ['investment_sensitivity', '投资敏感度', 8, 0, 30],
      ['investment_center', '投资函数中心', 0.2, -1, 1],
      ['dt', '积分步长', 0.05, 0.001, 0.25],
      ['initial_wage_share', '初始工资份额', 0.75, 0.001, 0.999],
      ['initial_employment', '初始就业率', 0.88, 0.001, 0.999],
      ['initial_debt_ratio', '初始债务比率', 0.3, -5, 10],
    ],
  },
  brock_hommes_asset: {
    name: 'Brock–Hommes',
    description: '离散资产定价模型，考察交易者策略切换与价格偏离。',
    sweep: 'chartist_trend',
    params: [
      ['chartist_trend', '趋势追随系数', 1.2, -6, 6],
      ['chartist_bias', '趋势策略偏置', 0.2, -2, 2],
      ['choice_intensity', '策略选择强度', 10, 0, 5000],
      ['gross_return', '总回报因子', 1.01, 1, 2],
      ['initial_deviation', '初始价格偏离', 0.1, -10, 10],
    ],
  },
  cobweb_lagged_inventory: {
    name: 'Cobweb · 滞后库存',
    description: '离散蛛网模型，考察滞后供给、库存与价格调整。',
    sweep: 'price_adjustment',
    params: [
      ['supply_elasticity', '供给弹性', 0.75, 0.01, 20],
      ['demand_elasticity', '需求弹性', 1, 0.01, 20],
      ['inventory_retention', '库存保留比例', 0.35, 0, 0.99],
      ['price_adjustment', '价格调整系数', 0.8, 0.01, 20],
      ['initial_log_price', '初始对数价格', 0.2, -20, 20],
      ['initial_inventory', '初始库存', 0, -10, 10],
    ],
  },
  live_world: {
    name: '真实宏观相空间 (Live World 3D Trajectory)',
    description: '从当前世界快照推演工资份额、就业率和私人银行债务占年化 GDP 的比例。实验使用当前规则、政策和冲击。',
    sweep: '',
    params: [],
  },
} satisfies Record<string, {name: string; description: string; sweep: string; params: Parameter[]}>

export type Model = keyof typeof models
export const stateNames: Record<string, string> = {
  wage_share: '工资份额', employment_rate: '就业率', debt_ratio: '债务比率',
  price_deviation: '价格偏离', lagged_price_deviation: '滞后一期价格偏离',
  twice_lagged_price_deviation: '滞后两期价格偏离', log_price: '对数价格',
  lagged_log_price: '滞后一期对数价格', inventory_deviation: '库存偏离',
}

