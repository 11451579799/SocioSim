//! Named policy-and-closure bundles layered over the unchanged built-in physics presets.

use crate::engine::{SimulationEngine, TickReport};
use crate::physics::{
    BankResolutionRegime, BudgetConstraint, NominalAnchor, PhysicsPreset, PriceRegime,
    StartupCreditWageTransition, TechRegime, WageRegime, WorldPhysics,
};
use crate::policy::{CreditRegime, PolicyPrimitives};
use crate::sectors::NUM_SECTORS;
use crate::sfc::LedgerError;

/// Shared hard constraints from the model's existing budget/rationing mechanics.
pub const SHARED_IMPLEMENTATION_LIMITATIONS: [&str; 4] = [
    "share_capital + share_labor must be <= 1; the residual distribution is assigned to the state",
    "SoftBudgetWithMonetaryBackstop imposes a bailout floor of 0.75, so bailout_rate is not selective there",
    "hard_rationing makes rationing_weight inactive",
    "hard_rationing conflicts with FlexibleWalrasian prices or MarketClearing wages",
];

/// A transparent, reproducible institutional signature. The policy is complete:
/// unspecified policy fields inherit `PolicyPrimitives::default()`.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetSuite {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub physics: WorldPhysics,
    pub policy: PolicyPrimitives,
    pub claims: &'static [&'static str],
    pub not_claimed: &'static [&'static str],
    pub implementation_limitations: &'static [&'static str],
}

impl PresetSuite {
    /// Construct the suites in stable documentation order.
    pub fn all() -> Vec<Self> {
        let legacy = WorldPhysics::legacy();

        let baseline = Self {
            id: "sfc_baseline",
            name_zh: "SFC 基线（默认；混合基线）",
            physics: PhysicsPreset::Legacy.physics(),
            policy: PolicyPrimitives::default(),
            claims: &["完整 SFC 账本闭合", "需求决定产出", "内生货币", "菲利普斯工资"],
            not_claimed: &["成本加成价格", "古典出清", "任何单一学派代表"],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut social_physics = legacy.clone();
        social_physics.wage_regime = WageRegime::RigidSticky;
        social_physics.price_regime = PriceRegime::CostPlusMarkup;
        social_physics.tech_regime = TechRegime::SchumpeterianEndogenous;
        social_physics.budget_constraint = BudgetConstraint::LegacyPolicyDriven;
        social_physics.cost_markup = 0.20;
        social_physics.wage_inflation_indexation = 0.50;
        social_physics.government_consumption_share = 0.20;
        social_physics.grievance_diffusion = 0.15;
        let mut social_policy = PolicyPrimitives::default();
        social_policy.share_capital = 0.55;
        social_policy.share_labor = 0.35;
        social_policy.share_state = 0.10;
        social_policy.welfare_transfer_share = 0.12;
        social_policy.income_tax_base = 0.25;
        social_policy.income_tax_progressivity = 0.20;
        social_policy.public_investment_share = 0.20;
        social_policy.workplace_democracy = 0.40;
        social_policy.lolr_facility_cap = 0.35;
        social_policy.bailout_rate = [0.15; NUM_SECTORS];
        social_policy.car_minimum = 0.10;
        let social = Self {
            id: "social_democratic",
            name_zh: "社会民主协调型",
            physics: social_physics,
            policy: social_policy,
            claims: &["劳动谈判", "再分配", "公共投资", "最后贷款人"],
            not_claimed: &["劳动供给弹性", "劳动者决定投资"],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut developmental_physics = legacy.clone();
        developmental_physics.wage_regime = WageRegime::RigidSticky;
        developmental_physics.price_regime = PriceRegime::Administered;
        developmental_physics.credit_regime = CreditRegime::StateQuotaPriority;
        developmental_physics.budget_constraint = BudgetConstraint::SoftBudgetWithMonetaryBackstop;
        developmental_physics.tech_regime = TechRegime::SchumpeterianEndogenous;
        developmental_physics.hard_rationing = true;
        developmental_physics.government_consumption_share = 0.22;
        developmental_physics.input_substitution_elasticity = 0.20;
        developmental_physics.inventory_lag = 0.30;
        let mut developmental_policy = PolicyPrimitives::default();
        developmental_policy.policy_credit_quota = 0.35;
        developmental_policy.admin_price_weight = [0.35; NUM_SECTORS];
        developmental_policy.public_investment_share = 0.30;
        developmental_policy.centralization_degree = 0.70;
        developmental_policy.policy_interest_rate = 0.020;
        developmental_policy.share_capital = 0.45;
        developmental_policy.share_labor = 0.25;
        developmental_policy.share_state = 0.30;
        developmental_policy.workplace_democracy = 0.15;
        developmental_policy.income_tax_base = 0.20;
        let developmental = Self {
            id: "state_led_developmental",
            name_zh: "发展型国家 / Ogas 强化",
            physics: developmental_physics,
            policy: developmental_policy,
            claims: &["信贷配额", "管制价格", "全额配额目标", "货币化软预算"],
            not_claimed: &["市场出清", "边际成本定价", "部门差异化配给", "CreditDemandAnchor default On (g=0.30) has terminal debt/GDP 23.455/23.133/23.071 for seeds 42/1/2 at 20k ticks; this suite does not claim a healthy debt ratio"],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut cooperative_physics = legacy.clone();
        cooperative_physics.wage_regime = WageRegime::RigidSticky;
        cooperative_physics.price_regime = PriceRegime::CostPlusMarkup;
        cooperative_physics.credit_regime = CreditRegime::EndogenousDepositCreation;
        cooperative_physics.bank_resolution_regime = BankResolutionRegime::CapitalBufferCap;
        cooperative_physics.tech_regime = TechRegime::CapitalDeepeningTrpf;
        cooperative_physics.budget_constraint = BudgetConstraint::HardBudget;
        cooperative_physics.hard_rationing = false;
        cooperative_physics.cost_markup = 0.12;
        cooperative_physics.wage_inflation_indexation = 0.45;
        cooperative_physics.grievance_diffusion = 0.20;
        let mut cooperative_policy = PolicyPrimitives::default();
        cooperative_policy.share_capital = 0.30;
        cooperative_policy.share_labor = 0.50;
        cooperative_policy.share_state = 0.20;
        cooperative_policy.workplace_democracy = 0.85;
        cooperative_policy.income_tax_base = 0.18;
        cooperative_policy.corp_tax_rate = 0.15;
        cooperative_policy.bailout_rate = [0.0; NUM_SECTORS];
        cooperative_policy.car_minimum = 0.10;
        let cooperative = Self {
            id: "worker_cooperative",
            name_zh: "工人合作型",
            physics: cooperative_physics,
            policy: cooperative_policy,
            claims: &["民主治理的努力乘子", "高劳动分红份额", "硬预算约束", "低加成"],
            not_claimed: &["投资由劳动者决定", "share_state 是合作基金"],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut liberal_physics = legacy;
        liberal_physics.wage_regime = WageRegime::MarketClearing;
        liberal_physics.price_regime = PriceRegime::FlexibleWalrasian;
        liberal_physics.credit_regime = CreditRegime::ReserveConstrainedLoanableFunds;
        liberal_physics.bank_resolution_regime = BankResolutionRegime::InsolvencyWriteOffWithContagion;
        liberal_physics.tech_regime = TechRegime::ExogenousTfp;
        liberal_physics.budget_constraint = BudgetConstraint::HardBudget;
        liberal_physics.price_adjustment_speed = 0.45;
        liberal_physics.external_finance_elasticity = 0.30;
        liberal_physics.government_consumption_share = 0.08;
        liberal_physics.inventory_lag = 0.15;
        let mut liberal_policy = PolicyPrimitives::default();
        liberal_policy.lolr_facility_cap = 0.0;
        liberal_policy.bailout_rate = [0.0; NUM_SECTORS];
        liberal_policy.car_minimum = 0.12;
        liberal_policy.welfare_transfer_share = 0.02;
        liberal_policy.share_capital = 0.75;
        liberal_policy.share_labor = 0.15;
        liberal_policy.share_state = 0.10;
        liberal_policy.workplace_democracy = 0.05;
        liberal_policy.income_tax_base = 0.12;
        liberal_policy.policy_credit_quota = 0.0;
        let liberal = Self {
            id: "market_liberal",
            name_zh: "市场自由 / 无最后贷款人",
            physics: liberal_physics,
            policy: liberal_policy,
            claims: &["市场出清", "硬预算", "无救助", "破产传染"],
            not_claimed: &["古典学派代表", "可贷资金利率出清", "商品本位"],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut anchored_physics = PhysicsPreset::KeynesianSfc.physics();
        anchored_physics.labor_dispute_labor_loss_scale = 0.10;
        anchored_physics.wage_share_target = 0.58;
        anchored_physics.wage_share_adjustment = 0.20;
        anchored_physics.firm_credit_to_gdp_limit = 0.75;
        anchored_physics.revolving_payroll_credit = true;
        anchored_physics.asset_based_payroll_credit = true;
        anchored_physics.payroll_inventory_advance_rate = Some(0.65);
        anchored_physics.startup_credit_wage_transition = Some(StartupCreditWageTransition {
            months: 1_200,
            initial_firm_credit_to_gdp_limit: 1.00,
            initial_wage_share_target: 0.55,
        });
        anchored_physics.nominal_anchor = NominalAnchor::PriceLevelTarget;
        anchored_physics.inflation_target = 0.02;
        anchored_physics.inflation_expectation_weight = 0.0;
        anchored_physics.target_inflation_expectations = true;
        anchored_physics.wage_inflation_indexation = 1.0;
        anchored_physics.replacement_cost_accounting = true;
        anchored_physics.lagged_labor_market_denominator = true;
        let anchored = Self {
            id: "reality_anchored",
            name_zh: "现实锚定 SFC（现实工时损失 + 工资份额锚 + 工资融资上限）",
            physics: anchored_physics,
            policy: PolicyPrimitives::default(),
            claims: &[
                "现实量级的罢工工时损失（缩放 0.10）",
                "工资份额误差修正（长期目标 0.58、系数 0.20）",
                "企业信贷相对年化名义 GDP 的参考值调节银行资本缓冲",
                "启动期平滑过渡工资份额目标与信贷缓冲参考值",
                "按可回收库存或已实现营业现金审核工资融资，实际还本恢复可用额度",
                "年化 2% 的价格路径锚定月度预期，并向工资与成本加成报价传导",
                "以期初替换成本估值折旧与投资回报",
                "资本存量信贷参考（g=0.30）仅用于诊断",
            ],
            not_claimed: &[
                "系数已结构识别或通过留出验证",
                "任何单一学派代表",
                "债务比处于健康区间",
                "该组合是默认值（它是显式覆盖，默认仍为中性）",
            ],
            implementation_limitations: &SHARED_IMPLEMENTATION_LIMITATIONS,
        };

        let mut flow = anchored.clone();
        flow.id = "reality_flow";
        flow.name_zh = "现实流量 SFC（招聘匹配 + 营运贷款期限）";
        flow.physics.labor_market_matching = Some(crate::labor::LaborMarketMatching {
            separation_rate: 0.02,
            matching_efficiency: 0.60,
            unemployment_elasticity: 0.50,
            finance_constrained_vacancies: false,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
        });
        flow.physics.payroll_loan_maturity_months = 3;
        flow.claims = &[
            "按真实付费岗位结转就业，离职与空缺通过有界匹配形成招聘",
            "生产与工资支付受实际匹配和融资共同约束",
            "工资营运贷款逐批记录三个月自动还本期限，核销及时入账",
            "继承 reality_anchored 的价格、工资、现金流和精确 SFC 闭合",
        ];
        flow.not_claimed = &[
            "参数已实证估计或通过留出验证",
            "完整 DMP 自由进入和纳什工资均衡",
            "三个月是企业贷款的普遍实测期限",
            "包含独立固定资本项目贷款或应收账款账龄模型",
        ];

        let mut settled = flow.clone();
        settled.id = "reality_settled";
        settled.name_zh = "现实结算 SFC（资本购置结算 + 固定资本贷款 + 融资约束招聘）";
        settled.physics.capital_settlement = Some(crate::capital::CapitalSettlementPolicy {
            term_months: 60,
            collateral_advance_rate: 0.50,
            debt_service_cash_share: 0.35,
            goods_per_installed_unit: None,
            target_financed_share: None,
        });
        settled.physics.labor_market_matching = Some(crate::labor::LaborMarketMatching {
            separation_rate: 0.02,
            matching_efficiency: 0.60,
            unemployment_elasticity: 0.50,
            finance_constrained_vacancies: true,
            vacancy_posting_rate: 1.0,
            recruiting_intensity_sensitivity: 0.0,
            job_adjustment: None,
        });
        settled.claims = &[
            "跨部门固定资本购置按市场出清供给、企业自有现金与固定资本定期贷款逐笔结算",
            "固定资本新增受真实交割与付款约束，不以库存代理虚增资本形成",
            "岗位空缺发布受期初现金与可用营运信贷约束，未填补空缺跨月结转或撤回",
            "工资与资本贷款均纳入精确 i128 SFC 账本与逐月本金对账",
        ];
        settled.not_claimed = &[
            "参数已实证估计或通过留出验证",
            "固定资本投资率的完整前瞻最优化",
            "包含同部门自建资本贷款或应收账款账龄模型",
        ];

        let mut policy_candidate = settled.clone();
        policy_candidate.id = "reality_policy_candidate";
        policy_candidate.name_zh = "政策评估候选（企业分化与周期性岗位调整）";
        let capital = policy_candidate.physics.capital_settlement.as_mut().unwrap();
        capital.goods_per_installed_unit = Some(1.15);
        capital.term_months = 84;
        capital.target_financed_share = Some(0.60);
        policy_candidate.physics.inventory_markup_discount = 0.40;
        policy_candidate.physics.credit_refinancing = Some(crate::working_credit::CreditRefinancingPolicy {
            panic_collateral_haircut: 0.35,
            overdue_writeoff_months: 3,
        });
        let matching = policy_candidate.physics.labor_market_matching.as_mut().unwrap();
        matching.separation_rate = 0.010;
        matching.matching_efficiency = 1.0;
        matching.job_adjustment = Some(crate::labor::FirmJobAdjustment {
            rules: crate::labor::FirmJobRules::Research,
            ..Default::default()
        });
        policy_candidate.claims = &[
            "企业按订单、现金缓冲和信贷供给决定工时、裁撤、冻结与新聘",
            "留任工时、原企业组召回和市场招聘分别核算",
            "项目的现金份额、压力阈值和复工等待期可选",
            "四通道政策实施时滞与可信度加权公告效应",
            "保留历史条件、历史事件和政策反事实的检验入口",
        ];
        policy_candidate.not_claimed = &[
            "参数已结构识别或政策效果已经通过外部验证",
            "各类代表企业有独立完整的资产负债表",
        ];

        vec![baseline, social, developmental, cooperative, liberal, anchored, flow, settled, policy_candidate]
    }

    /// Resolve a stable suite identifier; unknown identifiers return `None`.
    pub fn by_id(id: &str) -> Option<Self> {
        Self::all().into_iter().find(|suite| suite.id == id)
    }

    /// Apply the structural closure. Pass `suite.policy.clone()` to every engine
    /// step to apply its institutional vector through the normal policy lifecycle.
    pub fn apply_physics(&self, engine: &mut SimulationEngine) -> Result<Vec<String>, String> {
        engine.set_world_physics(self.physics.clone())
    }

    /// Apply this suite's closure and run one normal policy step.
    pub fn step(&self, engine: &mut SimulationEngine) -> Result<TickReport, LedgerError> {
        engine.step(self.policy.clone())
    }
}

/// Stable documentation order for the named institution bundles.
pub fn all() -> Vec<PresetSuite> {
    PresetSuite::all()
}

/// Resolve a stable suite identifier.
pub fn by_id(id: &str) -> Option<PresetSuite> {
    PresetSuite::by_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::AblationConfig;
    use crate::physics::PhysicsPreset;

    #[test]
    fn suites_match_documented_ids_and_legacy_anchor() {
        let suites = all();
        assert_eq!(
            suites.iter().map(|suite| suite.id).collect::<Vec<_>>(),
            ["sfc_baseline", "social_democratic", "state_led_developmental", "worker_cooperative", "market_liberal", "reality_anchored", "reality_flow", "reality_settled", "reality_policy_candidate"]
        );
        assert_eq!(by_id("not_a_suite"), None);
        assert_eq!(suites[0].physics, PhysicsPreset::Legacy.physics());
        assert_eq!(suites[0].policy, PolicyPrimitives::default());
    }

    #[test]
    fn every_suite_validates_and_keeps_safe_distribution_and_investment_axes() {
        for suite in all() {
            assert!(suite.physics.validate_physics().unwrap().is_empty(), "{}", suite.id);
            assert_eq!(suite.physics.investment_utilization_sensitivity, 0.030, "{}", suite.id);
            let shares = suite.policy.share_capital + suite.policy.share_labor + suite.policy.share_state;
            assert!(shares <= 1.0 + 1e-12, "{} shares={shares}", suite.id);
            assert!((shares - 1.0).abs() <= 1e-12, "{} shares={shares}", suite.id);
            assert!(!suite.claims.is_empty(), "{}", suite.id);
            assert!(!suite.not_claimed.is_empty(), "{}", suite.id);
            assert_eq!(suite.implementation_limitations, &SHARED_IMPLEMENTATION_LIMITATIONS);
        }
    }

    #[test]
    fn suite_fingerprints_match_documented_physics_and_policy_overrides() {
        let social = by_id("social_democratic").unwrap();
        assert_eq!(social.physics.wage_regime, WageRegime::RigidSticky);
        assert_eq!(social.physics.price_regime, PriceRegime::CostPlusMarkup);
        assert_eq!(social.physics.tech_regime, TechRegime::SchumpeterianEndogenous);
        assert_eq!(social.physics.budget_constraint, BudgetConstraint::LegacyPolicyDriven);
        assert_eq!((social.physics.cost_markup, social.physics.wage_inflation_indexation,
            social.physics.government_consumption_share, social.physics.grievance_diffusion), (0.20, 0.50, 0.20, 0.15));
        assert_eq!((social.policy.share_capital, social.policy.share_labor, social.policy.share_state), (0.55, 0.35, 0.10));
        assert_eq!((social.policy.welfare_transfer_share, social.policy.income_tax_base,
            social.policy.income_tax_progressivity, social.policy.public_investment_share,
            social.policy.workplace_democracy, social.policy.lolr_facility_cap, social.policy.car_minimum),
            (0.12, 0.25, 0.20, 0.20, 0.40, 0.35, 0.10));
        assert_eq!(social.policy.bailout_rate, [0.15; NUM_SECTORS]);

        let state = by_id("state_led_developmental").unwrap();
        assert_eq!(state.physics.wage_regime, WageRegime::RigidSticky);
        assert_eq!(state.physics.price_regime, PriceRegime::Administered);
        assert_eq!(state.physics.credit_regime, CreditRegime::StateQuotaPriority);
        assert_eq!(state.physics.budget_constraint, BudgetConstraint::SoftBudgetWithMonetaryBackstop);
        assert_eq!(state.physics.tech_regime, TechRegime::SchumpeterianEndogenous);
        assert!(state.physics.hard_rationing);
        assert_eq!((state.physics.government_consumption_share, state.physics.input_substitution_elasticity,
            state.physics.inventory_lag), (0.22, 0.20, 0.30));
        assert_eq!((state.policy.policy_credit_quota, state.policy.admin_price_weight[0],
            state.policy.public_investment_share, state.policy.centralization_degree,
            state.policy.policy_interest_rate, state.policy.share_capital, state.policy.share_labor,
            state.policy.share_state, state.policy.workplace_democracy, state.policy.income_tax_base),
            (0.35, 0.35, 0.30, 0.70, 0.020, 0.45, 0.25, 0.30, 0.15, 0.20));
        assert_eq!(state.policy.admin_price_weight, [0.35; NUM_SECTORS]);

        let cooperative = by_id("worker_cooperative").unwrap();
        assert_eq!(cooperative.physics.wage_regime, WageRegime::RigidSticky);
        assert_eq!(cooperative.physics.price_regime, PriceRegime::CostPlusMarkup);
        assert_eq!(cooperative.physics.budget_constraint, BudgetConstraint::HardBudget);
        assert!(!cooperative.physics.hard_rationing);
        assert_eq!((cooperative.physics.cost_markup, cooperative.physics.wage_inflation_indexation,
            cooperative.physics.grievance_diffusion), (0.12, 0.45, 0.20));
        assert_eq!((cooperative.policy.share_capital, cooperative.policy.share_labor,
            cooperative.policy.share_state, cooperative.policy.workplace_democracy,
            cooperative.policy.income_tax_base, cooperative.policy.corp_tax_rate, cooperative.policy.car_minimum),
            (0.30, 0.50, 0.20, 0.85, 0.18, 0.15, 0.10));
        assert_eq!(cooperative.policy.bailout_rate, [0.0; NUM_SECTORS]);

        let liberal = by_id("market_liberal").unwrap();
        assert_eq!(liberal.physics.wage_regime, WageRegime::MarketClearing);
        assert_eq!(liberal.physics.price_regime, PriceRegime::FlexibleWalrasian);
        assert_eq!(liberal.physics.credit_regime, CreditRegime::ReserveConstrainedLoanableFunds);
        assert_eq!(liberal.physics.bank_resolution_regime, BankResolutionRegime::InsolvencyWriteOffWithContagion);
        assert_eq!(liberal.physics.tech_regime, TechRegime::ExogenousTfp);
        assert_eq!(liberal.physics.budget_constraint, BudgetConstraint::HardBudget);
        assert_eq!((liberal.physics.price_adjustment_speed, liberal.physics.external_finance_elasticity,
            liberal.physics.government_consumption_share, liberal.physics.inventory_lag), (0.45, 0.30, 0.08, 0.15));
        assert_eq!((liberal.policy.lolr_facility_cap, liberal.policy.car_minimum,
            liberal.policy.welfare_transfer_share, liberal.policy.share_capital,
            liberal.policy.share_labor, liberal.policy.share_state, liberal.policy.workplace_democracy,
            liberal.policy.income_tax_base, liberal.policy.policy_credit_quota),
            (0.0, 0.12, 0.02, 0.75, 0.15, 0.10, 0.05, 0.12, 0.0));
        assert_eq!(liberal.policy.bailout_rate, [0.0; NUM_SECTORS]);

        let anchored = by_id("reality_anchored").unwrap();
        assert_eq!(anchored.physics, {
            let mut expected = PhysicsPreset::KeynesianSfc.physics();
            expected.labor_dispute_labor_loss_scale = 0.10;
            expected.wage_share_target = 0.58;
            expected.wage_share_adjustment = 0.20;
            expected.firm_credit_to_gdp_limit = 0.75;
            expected.revolving_payroll_credit = true;
            expected.asset_based_payroll_credit = true;
            expected.payroll_inventory_advance_rate = Some(0.65);
            expected.startup_credit_wage_transition = Some(StartupCreditWageTransition {
                months: 1_200,
                initial_firm_credit_to_gdp_limit: 1.00,
                initial_wage_share_target: 0.55,
            });
            expected.nominal_anchor = NominalAnchor::PriceLevelTarget;
            expected.inflation_target = 0.02;
            expected.inflation_expectation_weight = 0.0;
            expected.target_inflation_expectations = true;
            expected.wage_inflation_indexation = 1.0;
            expected.replacement_cost_accounting = true;
            expected.lagged_labor_market_denominator = true;
            expected
        });
        assert_eq!(anchored.policy, PolicyPrimitives::default());
        assert_eq!(anchored.physics.labor_dispute_labor_loss_scale, 0.10);
        assert_eq!(anchored.physics.wage_share_adjustment, 0.20);
        assert_eq!(anchored.physics.firm_credit_to_gdp_limit, 0.75);
    }

    #[test]
    fn suite_policy_is_applied_through_the_engine_step_with_exact_sfc() {
        for suite in all() {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            suite.apply_physics(&mut engine).unwrap();
            assert_eq!(engine.state.world_physics, suite.physics, "{}", suite.id);
            for tick in 1..=200 {
                let report = suite.step(&mut engine).unwrap();
                assert_eq!(report.tick, tick, "{}", suite.id);
                let residual = engine.state.ledger.net_financial_assets_raw().unwrap();
                assert_eq!(residual, 0_i128, "preset={} seed=42 tick={} raw={residual}", suite.id, report.tick);
            }
        }
    }
}
