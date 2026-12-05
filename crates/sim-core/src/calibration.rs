//! National Input-Output (SUT/RAS) and Flow-of-Funds calibration profiles.
//!
//! Provides semi-structured empirical benchmarks for:
//! - `Stylized`: SocioSim 12-sector OECD-convention reference benchmark
//! - `UsBeaZ1`: BEA 2023 Summary Use Table + Federal Reserve Z.1 2023Q4 Flow of Funds
//! - `CnNbsFof`: NBS 2020 42-sector National IO Table + PBOC/NBS Flow of Funds

use crate::engine::{
    AblationConfig, CalibrationTable, HouseholdBasket, RasDiagnostics, SimulationEngine,
    TradeProfile,
};
use crate::physics::WorldPhysics;
use crate::policy::PolicyPrimitives;
use crate::preset_suite::PresetSuite;
use crate::sectors::{KlemsTechnology, NUM_SECTORS};
use crate::sfc::FlowOfFundsProfile;
use serde::{Deserialize, Serialize};

const TARGET_MONTHLY_VALUE_ADDED: f64 = 180.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NationalProfileId {
    Stylized,
    UsBeaZ1,
    CnNbsFof,
}

impl NationalProfileId {
    pub const ALL: [NationalProfileId; 3] = [
        NationalProfileId::Stylized,
        NationalProfileId::UsBeaZ1,
        NationalProfileId::CnNbsFof,
    ];

    /// Resolve a profile identifier string (`"stylized"`, `"us_bea_z1"`, `"cn_nbs_fof"`).
    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "stylized" => Some(Self::Stylized),
            "us_bea_z1" => Some(Self::UsBeaZ1),
            "cn_nbs_fof" => Some(Self::CnNbsFof),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Stylized => "stylized",
            Self::UsBeaZ1 => "us_bea_z1",
            Self::CnNbsFof => "cn_nbs_fof",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Stylized => "OECD 风格化基准",
            Self::UsBeaZ1 => "美国 BEA IO + Fed Z.1 资金流量",
            Self::CnNbsFof => "中国 NBS IO + PBOC 资金流量",
        }
    }
}

/// Target empirical macro ratios used for semi-structured moment calibration.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NationalCalibrationTargets {
    pub wage_share: f64,
    pub gross_investment_gdp: f64,
    pub private_debt_gdp: f64,
    pub capacity_utilization: f64,
    pub unemployment_rate: f64,
    pub private_m1_gdp: f64,
    pub treasury_tga_gdp: f64,
    pub trade_balance_gdp: f64,
    pub intermediate_share_of_gross_output: f64,
}

/// Complete national benchmark bundle combining IO/SUT tables, Flow-of-Funds stocks,
/// factor intensities, structural closure physics, policy vector, and target moments.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NationalCalibrationProfile {
    pub id: NationalProfileId,
    pub label_zh: &'static str,
    pub provenance: &'static str,
    pub io_table: CalibrationTable,
    pub fof: FlowOfFundsProfile,
    pub direct_labor_weights: [f64; NUM_SECTORS],
    pub capital_coeff: [f64; NUM_SECTORS],
    pub physics: WorldPhysics,
    pub policy: PolicyPrimitives,
    pub targets: NationalCalibrationTargets,
}

struct SutBlueprint<'a> {
    provenance: &'a str,
    va_shares: [f64; NUM_SECTORS],
    ic_shares: [f64; NUM_SECTORS],
    target_ic_go_ratio: f64,
    export_weights: [f64; NUM_SECTORS],
    import_weights: [f64; NUM_SECTORS],
    target_exports_gdp: f64,
    target_imports_gdp: f64,
    household_basket: HouseholdBasket,
}

/// Solve a scalar shift on sectoral intermediate ratios so aggregate `IC / GO` matches
/// `target_ic_go_ratio` while staying strictly below 1.0 in every sector.
fn calibrate_ic_shares(
    value_added: &[f64; NUM_SECTORS],
    base_ic_shares: &[f64; NUM_SECTORS],
    target_ic_go_ratio: f64,
) -> [f64; NUM_SECTORS] {
    let total_va: f64 = value_added.iter().sum();
    let eval = |shift: f64| {
        let shares = base_ic_shares.map(|c| (c + shift).clamp(0.15, 0.80));
        let total_go: f64 = value_added
            .iter()
            .zip(shares)
            .map(|(va, c)| va / (1.0 - c))
            .sum();
        ((total_go - total_va) / total_go, shares)
    };
    let mut lo = -0.35;
    let mut hi = 0.35;
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        if eval(mid).0 < target_ic_go_ratio {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    eval(0.5 * (lo + hi)).1
}

/// Project `seed_row_sums` onto box bounds `[min_pm, max_pm]` so the sum equals `target_total`.
fn project_product_margins(
    seed_row_sums: &[f64; NUM_SECTORS],
    min_pm: &[f64; NUM_SECTORS],
    max_pm: &[f64; NUM_SECTORS],
    target_total: f64,
) -> [f64; NUM_SECTORS] {
    let mut lo = -1_000.0;
    let mut hi = 1_000.0;
    for _ in 0..96 {
        let lam = 0.5 * (lo + hi);
        let sum: f64 = (0..NUM_SECTORS)
            .map(|s| (seed_row_sums[s] + lam).clamp(min_pm[s], max_pm[s]))
            .sum();
        if sum < target_total {
            lo = lam;
        } else {
            hi = lam;
        }
    }
    let lam = 0.5 * (lo + hi);
    let mut pm: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| (seed_row_sums[s] + lam).clamp(min_pm[s], max_pm[s]));
    let residual = target_total - pm.iter().sum::<f64>();
    if let Some((best_idx, _)) = (0..NUM_SECTORS)
        .filter_map(|s| {
            let slack = (max_pm[s] - pm[s]).min(pm[s] - min_pm[s]);
            (slack > residual.abs()).then_some((s, slack))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
    {
        pm[best_idx] += residual;
    }
    pm
}

/// Build an exact-margin 12-sector SUT `CalibrationTable` seeded with OECD `a_matrix` support.
fn build_sut_table(spec: SutBlueprint<'_>) -> CalibrationTable {
    let va_sum: f64 = spec.va_shares.iter().sum();
    let value_added = std::array::from_fn(|s| {
        TARGET_MONTHLY_VALUE_ADDED * spec.va_shares[s] / va_sum
    });
    let total_va: f64 = value_added.iter().sum();
    let ic_shares = calibrate_ic_shares(&value_added, &spec.ic_shares, spec.target_ic_go_ratio);
    let gross_output = std::array::from_fn(|s| value_added[s] / (1.0 - ic_shares[s]));
    let industry_margin: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| gross_output[s] - value_added[s]);
    let total_ic: f64 = industry_margin.iter().sum();

    let oecd_a = KlemsTechnology::oecd_calibrated_default().a_matrix;
    let intermediate_use: [[f64; NUM_SECTORS]; NUM_SECTORS] =
        std::array::from_fn(|r| std::array::from_fn(|c| oecd_a[r][c] * gross_output[c]));
    let col_sums: [f64; NUM_SECTORS] =
        std::array::from_fn(|c| (0..NUM_SECTORS).map(|r| intermediate_use[r][c]).sum());
    let seed_row_sums: [f64; NUM_SECTORS] = std::array::from_fn(|r| {
        (0..NUM_SECTORS)
            .map(|c| intermediate_use[r][c] * industry_margin[c] / col_sums[c])
            .sum()
    });

    let exp_raw: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| spec.export_weights[s] * gross_output[s]);
    let exp_raw_sum: f64 = exp_raw.iter().sum();
    let exports: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| exp_raw[s] * (spec.target_exports_gdp * total_va) / exp_raw_sum);

    let imp_raw: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| spec.import_weights[s] * seed_row_sums[s]);
    let imp_raw_sum: f64 = imp_raw.iter().sum();
    let imports: [f64; NUM_SECTORS] =
        std::array::from_fn(|s| imp_raw[s] * (spec.target_imports_gdp * total_va) / imp_raw_sum);

    let min_pm: [f64; NUM_SECTORS] = std::array::from_fn(|s| (imports[s] / 0.85).max(1e-3));
    let max_pm: [f64; NUM_SECTORS] = std::array::from_fn(|s| {
        (gross_output[s] + imports[s] - exports[s] - 0.02 * gross_output[s]).max(min_pm[s])
    });
    let product_margin = project_product_margins(&seed_row_sums, &min_pm, &max_pm, total_ic);
    let domestic_final_use = std::array::from_fn(|s| {
        (gross_output[s] + imports[s] - exports[s] - product_margin[s]).max(0.0)
    });

    CalibrationTable {
        provenance: spec.provenance.into(),
        gross_output,
        intermediate_use,
        imports,
        exports,
        domestic_final_use,
        value_added,
        household_basket: spec.household_basket,
    }
}

/// Normalize raw basket weights to sum strictly to 1.0.
fn normalized_basket(raw: [f64; NUM_SECTORS]) -> [f64; NUM_SECTORS] {
    let sum: f64 = raw.iter().sum();
    let mut out = raw.map(|v| v / sum);
    let residual = 1.0 - out.iter().sum::<f64>();
    if let Some((idx, _)) = out
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
    {
        out[idx] += residual;
    }
    out
}

fn stylized_profile() -> NationalCalibrationProfile {
    let suite = PresetSuite::by_id("reality_policy_candidate")
        .expect("reality_policy_candidate suite must exist");
    let io_table = CalibrationTable::benchmark();
    let tech = KlemsTechnology::oecd_calibrated_default();
    let total_ic: f64 = io_table
        .gross_output
        .iter()
        .zip(io_table.value_added)
        .map(|(go, va)| go - va)
        .sum();
    let total_go: f64 = io_table.gross_output.iter().sum();
    let total_va: f64 = io_table.value_added.iter().sum();
    let trade_bal: f64 = io_table
        .exports
        .iter()
        .zip(io_table.imports)
        .map(|(e, m)| e - m)
        .sum();

    NationalCalibrationProfile {
        id: NationalProfileId::Stylized,
        label_zh: NationalProfileId::Stylized.label_zh(),
        provenance: "SocioSim 12-sector OECD-convention stylized benchmark (reality_policy_candidate)",
        io_table,
        fof: FlowOfFundsProfile {
            hh_low_deposits_gdp: 0.15,
            hh_high_deposits_gdp: 0.083,
            firm_deposits_gdp: 0.071,
            treasury_tga_gdp: 0.037,
            firm_loans_gdp: 0.10,
            gov_bonds_gdp: 0.30,
            cb_gov_bond_share: 0.25,
            bank_reserve_ratio: 0.15,
            fx_reserves_gdp: 0.08,
            listed_equity_capital_ratio: 0.10,
        },
        direct_labor_weights: tech.direct_labor,
        capital_coeff: tech.capital_coeff,
        physics: suite.physics,
        policy: suite.policy,
        targets: NationalCalibrationTargets {
            wage_share: 0.58,
            gross_investment_gdp: 0.18,
            private_debt_gdp: 0.75,
            capacity_utilization: 0.82,
            unemployment_rate: 0.060,
            private_m1_gdp: 0.50,
            treasury_tga_gdp: 0.037,
            trade_balance_gdp: trade_bal / total_va,
            intermediate_share_of_gross_output: total_ic / total_go,
        },
    }
}

fn us_bea_z1_profile() -> NationalCalibrationProfile {
    let suite = PresetSuite::by_id("reality_policy_candidate")
        .expect("reality_policy_candidate suite must exist");
    let provenance = concat!(
        "BEA 2023 Summary Input-Output Use Table (12-sector SocioSim concordance) + ",
        "Federal Reserve Z.1 Financial Accounts 2023Q4 + BLS CPI Relative Importance. ",
        "Monthly Value Added normalized to 180.0 (annualized GDP = 2,160.0)."
    );

    let io_table = build_sut_table(SutBlueprint {
        provenance,
        // BEA 2023 VA shares: service-heavy (CommerceFinance 35%, PublicServices 21.6%, InfoCompute 11.2%)
        va_shares: [
            0.011, 0.022, 0.016, 0.024, 0.048, 0.035, 0.078, 0.046, 0.042, 0.112, 0.216, 0.350,
        ],
        ic_shares: [
            0.55, 0.48, 0.45, 0.58, 0.56, 0.62, 0.60, 0.52, 0.48, 0.38, 0.34, 0.36,
        ],
        target_ic_go_ratio: 0.440,
        export_weights: [
            0.16, 0.12, 0.02, 0.14, 0.22, 0.20, 0.14, 0.01, 0.14, 0.16, 0.02, 0.09,
        ],
        import_weights: [
            0.08, 0.32, 0.03, 0.28, 0.30, 0.28, 0.35, 0.02, 0.14, 0.20, 0.01, 0.08,
        ],
        target_exports_gdp: 0.115,
        target_imports_gdp: 0.142,
        household_basket: HouseholdBasket {
            cpi_weights: normalized_basket([
                0.075, 0.028, 0.015, 0.005, 0.022, 0.035, 0.140, 0.060, 0.045, 0.075, 0.210, 0.290,
            ]),
            high_mpc_weights: normalized_basket([
                0.110, 0.035, 0.015, 0.004, 0.015, 0.035, 0.156, 0.080, 0.050, 0.060, 0.240, 0.200,
            ]),
            low_mpc_weights: normalized_basket([
                0.045, 0.020, 0.015, 0.005, 0.030, 0.035, 0.130, 0.045, 0.040, 0.095, 0.180, 0.360,
            ]),
        },
    });

    let fof = FlowOfFundsProfile {
        hh_low_deposits_gdp: 0.44,
        hh_high_deposits_gdp: 0.24,
        firm_deposits_gdp: 0.18,
        treasury_tga_gdp: 0.032,
        firm_loans_gdp: 0.78,
        gov_bonds_gdp: 0.95,
        cb_gov_bond_share: 0.22,
        bank_reserve_ratio: 0.16,
        fx_reserves_gdp: 0.04,
        listed_equity_capital_ratio: 0.15,
    };

    let mut physics = suite.physics;
    physics.startup_credit_wage_transition = None;
    physics.firm_credit_to_gdp_limit = fof.firm_loans_gdp;
    physics.wage_share_target = 0.499880;
    physics.target_employment = 0.960;
    physics.normal_capacity_utilization = 0.79;
    physics.government_debt_target = fof.gov_bonds_gdp;
    physics.cost_markup = 0.231881;
    physics.investment_adjustment_speed = 0.427894;
    physics.credit_target_gearing = 0.375498;
    physics.external_finance_elasticity = 1.983340;
    physics.government_consumption_share = 0.143729;

    let mut policy = suite.policy;
    policy.admin_price_weight = [0.02; NUM_SECTORS];
    policy.policy_credit_quota = 0.05;
    policy.share_capital = 0.72;
    policy.share_labor = 0.20;
    policy.share_state = 0.08;
    policy.workplace_democracy = 0.18;
    policy.income_tax_base = 0.18;
    policy.income_tax_progressivity = 0.20;
    policy.corp_tax_rate = 0.21;
    policy.vat_rate = 0.04;
    policy.welfare_transfer_share = 0.08;
    policy.public_investment_share = 0.12;
    policy.policy_interest_rate = 0.045;
    policy.reserve_requirement = 0.10;
    policy.stock_market_openness = 0.95;
    policy.centralization_degree = 0.25;
    policy.sanitize();

    NationalCalibrationProfile {
        id: NationalProfileId::UsBeaZ1,
        label_zh: NationalProfileId::UsBeaZ1.label_zh(),
        provenance,
        io_table,
        fof,
        direct_labor_weights: [
            0.18, 0.10, 0.12, 0.16, 0.22, 0.15, 0.24, 0.30, 0.26, 0.20, 0.44, 0.25,
        ],
        capital_coeff: [
            7.0, 14.0, 16.0, 13.0, 11.0, 12.0, 8.0, 9.0, 12.5, 10.0, 6.0, 5.5,
        ],
        physics,
        policy,
        targets: NationalCalibrationTargets {
            wage_share: 0.57,
            gross_investment_gdp: 0.21,
            private_debt_gdp: 0.78,
            capacity_utilization: 0.79,
            unemployment_rate: 0.040,
            private_m1_gdp: 0.66,
            treasury_tga_gdp: 0.032,
            trade_balance_gdp: -0.027,
            intermediate_share_of_gross_output: 0.44,
        },
    }
}

fn cn_nbs_fof_profile() -> NationalCalibrationProfile {
    let suite = PresetSuite::by_id("reality_policy_candidate")
        .expect("reality_policy_candidate suite must exist");
    let provenance = concat!(
        "NBS 2020 National 42-Sector Input-Output Table (12-sector SocioSim concordance) + ",
        "PBOC/NBS Flow of Funds Accounts + NBS CPI Weights. ",
        "Monthly Value Added normalized to 180.0 (annualized GDP = 2,160.0)."
    );

    let io_table = build_sut_table(SutBlueprint {
        provenance,
        // NBS 2020 VA shares: manufacturing/industrial-heavy
        va_shares: [
            0.077, 0.031, 0.026, 0.068, 0.095, 0.065, 0.122, 0.073, 0.048, 0.068, 0.135, 0.192,
        ],
        ic_shares: [
            0.42, 0.58, 0.66, 0.74, 0.73, 0.75, 0.71, 0.72, 0.56, 0.50, 0.40, 0.42,
        ],
        target_ic_go_ratio: 0.620,
        export_weights: [
            0.03, 0.03, 0.01, 0.10, 0.26, 0.14, 0.30, 0.02, 0.12, 0.22, 0.01, 0.06,
        ],
        import_weights: [
            0.10, 0.45, 0.02, 0.35, 0.24, 0.25, 0.14, 0.02, 0.10, 0.28, 0.01, 0.07,
        ],
        target_exports_gdp: 0.190,
        target_imports_gdp: 0.165,
        household_basket: HouseholdBasket {
            cpi_weights: normalized_basket([
                0.180, 0.025, 0.018, 0.005, 0.025, 0.042, 0.210, 0.065, 0.055, 0.065, 0.145, 0.165,
            ]),
            high_mpc_weights: normalized_basket([
                0.240, 0.030, 0.018, 0.004, 0.018, 0.040, 0.200, 0.080, 0.055, 0.050, 0.155, 0.110,
            ]),
            low_mpc_weights: normalized_basket([
                0.120, 0.020, 0.018, 0.006, 0.032, 0.044, 0.220, 0.050, 0.055, 0.080, 0.135, 0.220,
            ]),
        },
    });

    let fof = FlowOfFundsProfile {
        hh_low_deposits_gdp: 0.56,
        hh_high_deposits_gdp: 0.36,
        firm_deposits_gdp: 0.52,
        treasury_tga_gdp: 0.045,
        firm_loans_gdp: 1.12,
        gov_bonds_gdp: 0.58,
        cb_gov_bond_share: 0.12,
        bank_reserve_ratio: 0.10,
        fx_reserves_gdp: 0.18,
        listed_equity_capital_ratio: 0.08,
    };

    let mut physics = suite.physics;
    physics.startup_credit_wage_transition = None;
    physics.firm_credit_to_gdp_limit = fof.firm_loans_gdp;
    physics.wage_share_target = 0.420000;
    physics.target_employment = 0.948;
    physics.normal_capacity_utilization = 0.76;
    physics.government_debt_target = fof.gov_bonds_gdp;
    physics.cost_markup = 0.271945;
    physics.investment_adjustment_speed = 0.334701;
    physics.credit_target_gearing = 0.286214;
    physics.external_finance_elasticity = 1.072420;
    physics.government_consumption_share = 0.202746;

    let mut policy = suite.policy;
    policy.admin_price_weight = [0.12; NUM_SECTORS];
    policy.policy_credit_quota = 0.22;
    policy.share_capital = 0.52;
    policy.share_labor = 0.22;
    policy.share_state = 0.26;
    policy.workplace_democracy = 0.25;
    policy.income_tax_base = 0.12;
    policy.income_tax_progressivity = 0.12;
    policy.corp_tax_rate = 0.25;
    policy.vat_rate = 0.12;
    policy.welfare_transfer_share = 0.05;
    policy.public_investment_share = 0.28;
    policy.policy_interest_rate = 0.028;
    policy.reserve_requirement = 0.08;
    policy.stock_market_openness = 0.55;
    policy.centralization_degree = 0.65;
    policy.sanitize();

    NationalCalibrationProfile {
        id: NationalProfileId::CnNbsFof,
        label_zh: NationalProfileId::CnNbsFof.label_zh(),
        provenance,
        io_table,
        fof,
        direct_labor_weights: [
            0.52, 0.16, 0.14, 0.24, 0.30, 0.22, 0.36, 0.38, 0.30, 0.22, 0.42, 0.22,
        ],
        capital_coeff: [
            9.8, 19.6, 22.4, 18.2, 15.4, 16.8, 11.2, 12.6, 17.5, 14.0, 8.4, 7.7,
        ],
        physics,
        policy,
        targets: NationalCalibrationTargets {
            wage_share: 0.52,
            gross_investment_gdp: 0.42,
            private_debt_gdp: 1.12,
            capacity_utilization: 0.76,
            unemployment_rate: 0.052,
            private_m1_gdp: 0.85,
            treasury_tga_gdp: 0.045,
            trade_balance_gdp: 0.025,
            intermediate_share_of_gross_output: 0.62,
        },
    }
}

/// Return the full empirical/stylized benchmark profile for the selected national economy.
pub fn profile_for(id: NationalProfileId) -> NationalCalibrationProfile {
    match id {
        NationalProfileId::Stylized => stylized_profile(),
        NationalProfileId::UsBeaZ1 => us_bea_z1_profile(),
        NationalProfileId::CnNbsFof => cn_nbs_fof_profile(),
    }
}

/// Construct a calibrated `SimulationEngine`, matching `PolicyPrimitives`, and `RasDiagnostics`.
pub fn build_engine(
    id: NationalProfileId,
    seed: u64,
    ablation: AblationConfig,
) -> Result<(SimulationEngine, PolicyPrimitives, RasDiagnostics), String> {
    let mut profile = profile_for(id);
    if id == NationalProfileId::Stylized {
        let ras_diag = profile.io_table.balance_ras()?;
        let mut engine = SimulationEngine::new(seed, ablation);
        engine.set_world_physics(profile.physics)?;
        return Ok((engine, profile.policy, ras_diag));
    }

    let ras_diag = profile.io_table.balance_ras()?;
    let mut tech = KlemsTechnology::oecd_calibrated_default();
    for (supplier, row) in profile.io_table.intermediate_use.iter().enumerate() {
        for (user, &use_value) in row.iter().enumerate() {
            tech.a_matrix[supplier][user] = use_value / profile.io_table.gross_output[user];
        }
    }
    tech.direct_labor = profile.direct_labor_weights;
    tech.capital_coeff = profile.capital_coeff;

    for s in 0..NUM_SECTORS {
        let a_col: f64 = tech.a_matrix.iter().map(|row| row[s]).sum();
        let dep_col: f64 = tech.dep_matrix.iter().map(|row| row[s]).sum();
        if a_col + dep_col >= 1.0 && dep_col > 0.0 {
            let max_dep = (0.98 - a_col).max(0.0);
            let scale = max_dep / dep_col;
            for row in &mut tech.dep_matrix {
                row[s] *= scale;
            }
        }
    }
    if (0..NUM_SECTORS).any(|s| {
        tech.a_matrix
            .iter()
            .zip(&tech.dep_matrix)
            .map(|(material, replacement)| material[s] + replacement[s])
            .sum::<f64>()
            >= 1.0
    }) {
        return Err("industry material and replacement coefficients must sum to less than one".into());
    }

    let trade_profile = TradeProfile {
        import_share: std::array::from_fn(|s| {
            let intermediate_row_sum: f64 = profile.io_table.intermediate_use[s].iter().sum();
            if intermediate_row_sum > 0.0 {
                (profile.io_table.imports[s] / intermediate_row_sum).clamp(0.0, 0.90)
            } else {
                0.0
            }
        }),
        export_share: std::array::from_fn(|s| {
            (profile.io_table.exports[s] / profile.io_table.gross_output[s]).clamp(0.0, 0.90)
        }),
    };

    let mut engine = SimulationEngine::with_national_benchmark(
        seed,
        ablation,
        tech,
        profile.io_table.gross_output,
        profile.io_table.household_basket,
        trade_profile,
        &profile.fof,
    )?;
    engine.set_world_physics(profile.physics)?;
    Ok((engine, profile.policy, ras_diag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_ids_roundtrip_and_cover_all_variants() {
        assert_eq!(NationalProfileId::ALL.len(), 3);
        for id in NationalProfileId::ALL {
            assert_eq!(NationalProfileId::from_str_opt(id.id()), Some(id));
            assert!(!id.label_zh().is_empty());
        }
        assert_eq!(NationalProfileId::from_str_opt("unknown"), None);
    }

    #[test]
    fn national_io_tables_satisfy_sut_and_converge_under_ras() {
        for (id, expected_ic_go, expected_exp_gdp, expected_imp_gdp) in [
            (NationalProfileId::UsBeaZ1, 0.440, 0.115, 0.142),
            (NationalProfileId::CnNbsFof, 0.620, 0.190, 0.165),
        ] {
            let mut profile = profile_for(id);
            let diag = profile.io_table.balance_ras().expect("RAS must succeed");
            assert!(
                diag.iterations < 30,
                "{:?} took {} iterations",
                id,
                diag.iterations
            );
            assert!(
                diag.max_margin_error <= diag.tolerance,
                "{:?} error={} > tol={}",
                id,
                diag.max_margin_error,
                diag.tolerance
            );

            let total_va: f64 = profile.io_table.value_added.iter().sum();
            let total_go: f64 = profile.io_table.gross_output.iter().sum();
            let total_exp: f64 = profile.io_table.exports.iter().sum();
            let total_imp: f64 = profile.io_table.imports.iter().sum();
            assert!((total_va - TARGET_MONTHLY_VALUE_ADDED).abs() < 1e-9);
            assert!(((total_go - total_va) / total_go - expected_ic_go).abs() < 1e-4);
            assert!((total_exp / total_va - expected_exp_gdp).abs() < 1e-6);
            assert!((total_imp / total_va - expected_imp_gdp).abs() < 1e-6);

            for s in 0..NUM_SECTORS {
                let row_sum: f64 = profile.io_table.intermediate_use[s].iter().sum();
                assert!(row_sum > profile.io_table.imports[s]);
                assert!(profile.io_table.domestic_final_use[s] > 0.0);
            }
        }
    }

    #[test]
    fn all_profiles_build_engine_and_preserve_exact_sfc_over_120_ticks() {
        for id in NationalProfileId::ALL {
            let (mut engine, policy, ras) =
                build_engine(id, 42, AblationConfig::default()).expect("build_engine must succeed");
            assert!(ras.max_margin_error <= ras.tolerance);
            assert_eq!(engine.state.ledger.net_financial_assets_raw().unwrap(), 0_i128);

            for tick in 1..=120 {
                let (report, flows) = engine
                    .step_with_calibration_flows(policy.clone())
                    .expect("step must succeed");
                assert_eq!(report.tick, tick);
                let residual = engine
                    .state
                    .ledger
                    .net_financial_assets_raw()
                    .expect("SFC check must succeed");
                assert_eq!(
                    residual, 0_i128,
                    "profile={:?} tick={tick} nonzero SFC residual={residual}",
                    id
                );
                assert!(report.nominal_gdp.is_finite() && report.nominal_gdp > 0.0);
                assert!(report.gross_output.is_finite() && report.gross_output > 0.0);
                assert!(report.intermediate_consumption.is_finite());
                assert!(report.real_gdp.is_finite() && report.real_gdp > 0.0);
                assert!(report.unemployment_rate.is_finite());
                assert!(report.capacity_utilization.is_finite());
                assert!(report.gross_investment_rate.is_finite());
                assert!(flows.gross_fixed_formation_estimate.is_finite());
                assert!(report.private_debt_to_gdp_annual.is_finite());
                assert!(report.gov_debt_to_gdp_annual.is_finite());
                assert!(report.private_money_supply_m1.is_finite());
                assert!(report.treasury_tga.is_finite());
                assert!(report.external_trade.trade_balance.is_finite());
                assert!(report.marxian.wage_share.is_finite());
                assert!(report.inflation_monthly.is_finite());
            }
        }
    }
}
