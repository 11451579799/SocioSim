use crate::sectors::{Department, KlemsTechnology, NUM_SECTORS, SectorId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarxianMetrics {
    pub labor_values: [f64; NUM_SECTORS],
    pub price_value_deviation: f64,
    pub dept_i_share: f64,
    pub dept_ii_share: f64,
    pub reproduction_imbalance: f64,
    pub organic_composition_occ: f64,
    pub surplus_value_rate: f64,
    pub general_profit_rate: f64,
    pub wage_share: f64,
    pub employment_rate: f64,
}

pub fn compute_marxian_metrics(
    tech: &KlemsTechnology,
    prices: &[f64; NUM_SECTORS],
    outputs: &[f64; NUM_SECTORS],
    capital_stock: &[f64; NUM_SECTORS],
    total_wages_v: f64,
    total_net_surplus_s: f64,
    employment_rate: f64,
) -> MarxianMetrics {
    let labor_values = tech.vertically_integrated_labor_values();
    let mut sum_v = 0.0;
    let mut sum_p = 0.0;
    let mut dept_i_out = 0.0;
    let mut dept_ii_out = 0.0;
    let mut constant_capital_c = 0.0;

    let mach_idx = SectorId::HeavyMachinery as usize;
    let bldg_idx = SectorId::Construction as usize;
    let mut dept_i_required = 0.0;
    for s in 0..NUM_SECTORS {
        sum_v += labor_values[s] * outputs[s];
        sum_p += prices[s] * outputs[s];
        // Value fixed constant capital at capital-goods replacement price (machinery & structures),
        // rather than each sector's own output price.
        let mach_w = tech.dep_matrix[mach_idx][s];
        let bldg_w = tech.dep_matrix[bldg_idx][s];
        let w_sum = mach_w + bldg_w;
        let k_price = if w_sum > 1e-9 {
            (mach_w * prices[mach_idx] + bldg_w * prices[bldg_idx]) / w_sum
        } else {
            prices[s]
        };
        constant_capital_c += capital_stock[s] * k_price;
        match SectorId::ALL[s].department() {
            Department::DeptI => {
                dept_i_out += prices[s] * outputs[s];
                let mut replacement_demand = 0.0;
                for j in 0..NUM_SECTORS {
                    replacement_demand += (tech.a_matrix[s][j] + tech.dep_matrix[s][j]) * outputs[j];
                }
                dept_i_required += prices[s] * replacement_demand;
            }
            Department::DeptII => dept_ii_out += prices[s] * outputs[s],
        }
    }

    let scale = if sum_v > 1e-9 { sum_p / sum_v } else { 1.0 };
    let mut abs_dev = 0.0;
    for s in 0..NUM_SECTORS {
        let direct_price = labor_values[s] * scale;
        if direct_price > 1e-9 {
            abs_dev += ((prices[s] - direct_price).abs() / direct_price) / NUM_SECTORS as f64;
        }
    }

    let total_out = (dept_i_out + dept_ii_out).max(1e-9);
    let dept_i_share = dept_i_out / total_out;
    let dept_ii_share = dept_ii_out / total_out;

    let v_safe = total_wages_v.max(1e-6);
    let occ = constant_capital_c / v_safe;
    let e_rate = total_net_surplus_s / v_safe;
    let general_profit_rate = total_net_surplus_s / (constant_capital_c + v_safe).max(1e-6);
    let net_va = (total_wages_v + total_net_surplus_s.max(0.0)).max(1e-6);
    let wage_share = (total_wages_v / net_va).clamp(0.0, 1.0);

    // Marx Vol. II Ch. 21 Expanded Reproduction condition:
    // Dept I must supply intermediate + depreciation replacement across both departments
    // plus the constant-capital share (C / (C + v)) of accumulated surplus value.
    let constant_capital_share = constant_capital_c / (constant_capital_c + v_safe).max(1e-6);
    let accumulated_constant_capital = 0.50 * constant_capital_share * total_net_surplus_s.max(0.0);
    let target_dept_i_share =
        ((dept_i_required + accumulated_constant_capital) / total_out).clamp(0.25, 0.75);
    let reproduction_imbalance = (dept_i_share - target_dept_i_share).abs();

    MarxianMetrics {
        labor_values,
        price_value_deviation: abs_dev,
        dept_i_share,
        dept_ii_share,
        reproduction_imbalance,
        organic_composition_occ: occ,
        surplus_value_rate: e_rate,
        general_profit_rate,
        wage_share,
        employment_rate,
    }
}
