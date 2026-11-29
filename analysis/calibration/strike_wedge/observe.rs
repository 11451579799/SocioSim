use serde::Serialize;

#[derive(Clone, Copy, Default, Serialize)]
pub(super) struct SectorObservation {
    pub opening_demand: f64,
    pub opening_output: f64,
    pub opening_inventory: f64,
    pub market_target: f64,
    pub quota_target: f64,
    pub rationing_weight: f64,
    pub stock_blended: f64,
    pub blended: f64,
    pub cap_ceiling: f64,
    pub productive_capacity: f64,
    pub upstream_multiplier: f64,
    pub embargo_multiplier: f64,
    pub adjusted_bottleneck: f64,
    pub shock_multiplier: f64,
    pub import_exposure: f64,
    pub import_share: f64,
    pub import_financing_open: f64,
    pub planned_output: f64,
    pub direct_labor: f64,
    pub desired_labor: f64,
    pub first_limit: &'static str,
    pub floor_raises_blended: bool,
    pub floor_raises_plan: bool,
    pub goods_available: f64,
    pub interfirm_order: f64,
    pub export_order: f64,
    pub order_qty: f64,
    pub sold_qty: f64,
    pub closing_inventory: f64,
    pub high_order_raw: i128,
    pub low_order_raw: i128,
    pub operating_order_raw: i128,
    pub public_capital_order_raw: i128,
    pub high_paid_raw: i128,
    pub low_paid_raw: i128,
    pub government_paid_raw: i128,
    pub government_operating_attributed_raw: i128,
    pub export_paid_raw: i128,
    pub import_order_raw: i128,
    pub import_paid_raw: i128,
    pub product_tax_raw: i128,
    pub replacement_value: f64,
    pub actual_labor: f64,
    pub output: f64,
    pub transaction_price: f64,
    pub closing_price: f64,
    pub input_fill: f64,
    pub input_expense: f64,
    pub inventory_change_value: f64,
    pub wage_bill_raw: i128,
    pub firm_wages_paid_raw: i128,
    pub import_financing_close: f64,
}

#[derive(Serialize)]
pub(super) struct TickObservation {
    pub tick: u64,
    pub nominal_gdp: f64,
    pub real_gdp: f64,
    pub opening_cpi: f64,
    pub closing_cpi: f64,
    pub wage: f64,
    pub effort: f64,
    pub systemic_efficiency: f64,
    pub labor_force: f64,
    pub productive_labor_cap: f64,
    pub desired_productive_labor: f64,
    pub actual_productive_labor: f64,
    pub labor_scale: f64,
    pub admin_labor: f64,
    pub strike_labor_loss: f64,
    pub applied_strike_labor_loss: f64,
    pub employed_labor: f64,
    pub unemployment: f64,
    pub grievance: f64,
    pub hardship: f64,
    pub deterrence: f64,
    pub grievance_threshold: f64,
    pub lagged_unemployment_for_politics: f64,
    pub lagged_inflation: f64,
    pub lagged_shortage: f64,
    pub shortage: f64,
    pub legitimacy_buffer: f64,
    pub elite_overproduction: f64,
    pub regional_grievance: Option<[f64; 5]>,
    pub social_stability: f64,
    pub policy_credibility: f64,
    pub capacity_utilization: f64,
    pub report_wage_share: f64,
    pub configured_markup: f64,
    pub high_mpc: f64,
    pub low_mpc: f64,
    pub thrift_drag: f64,
    pub welfare_raw: i128,
    pub admin_pay_raw: i128,
    pub goods_exports_raw: i128,
    pub goods_imports_raw: i128,
    pub private_debt_gdp_annual: f64,
    pub private_debt_raw: i128,
    pub public_debt_raw: i128,
    pub sfc_residual_raw: i128,
    pub import_supply_ratio: f64,
    pub meso_capacity_multiplier: f64,
    pub market_transaction_drag: f64,
    pub first_productive_capacity: usize,
    pub first_temporary_derating: usize,
    pub first_demand: usize,
    pub first_floor: usize,
    pub first_tie: usize,
    pub floor_raises_blended: usize,
    pub floor_raises_plan: usize,
    pub opening_inventory_value: f64,
    pub closing_inventory_value: f64,
    pub inventory_change_value: f64,
    pub total_closing_capital: f64,
}

impl SectorObservation {
    pub fn classify(blended: f64, ceiling: f64, capacity: f64) -> &'static str {
        if blended.min(ceiling) < 1.0 {
            "floor"
        } else if blended == ceiling {
            "tie"
        } else if blended < ceiling {
            "demand"
        } else if capacity <= blended {
            "productive_capacity"
        } else {
            "temporary_derating"
        }
    }
}

#[derive(Serialize)]
pub(super) struct SectorTape<'a> {
    #[serde(flatten)]
    pub tick: &'a TickObservation,
    pub sectors: &'a [SectorObservation],
}
