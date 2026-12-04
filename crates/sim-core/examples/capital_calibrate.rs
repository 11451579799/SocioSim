//! Capital and bank-credit comparison on the existing US quarterly anchors.
#![allow(dead_code)]
mod calibration_common;

use calibration_common::reality::{DATASET, FinancialConditions};
use rayon::prelude::*;
use sim_core::{AblationConfig, PresetSuite, SectorId, SimulationEngine};
use std::error::Error;

const BURN_IN: usize = 1440;
const FIT_MONTHS: usize = 240;
const CHECK_MONTHS: usize = 120;
const PERIMETER: &str = include_str!("../../../analysis/calibration/reality_anchors/v1/us_investment_credit_perimeter_1990Q1_2019Q4.csv");

#[derive(Default, Clone, Copy)]
struct Totals {
    ordered: f64,
    deliverable: f64,
    paid: f64,
    capex_credit: f64,
    capital_value: f64,
    depreciation: f64,
    bank_principal_gdp: f64,
    capital_principal_gdp: f64,
    mixed_sector_principal_gdp: f64,
    unemployment: f64,
}

fn run(suite: PresetSuite, seed: u64, months: usize, nfci: &FinancialConditions) -> Result<[Totals; 2], String> {
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    suite.apply_physics(&mut engine)?;
    let mut windows = [Totals::default(); 2];
    let mut quarter_gdp = 0.0;
    let mut quarter = Totals::default();
    let mut opening_principal = 0;
    for tick in 0..BURN_IN + months {
        if tick >= BURN_IN {
            engine.trigger_intense_financial_panic(nfci.intensity(tick - BURN_IN), 1).map_err(|e| e.to_string())?;
        }
        let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone()).map_err(|e| e.to_string())?;
        let ledger = &engine.state.ledger;
        let capital = flows.capital_settlement.ok_or("capital settlement required")?;
        let expected_principal = opening_principal + capital.loan_originations.raw()
            - capital.principal_repaid.raw() - capital.principal_written_off.raw();
        if ledger.net_financial_assets_raw().map_err(|e| e.to_string())? != 0
            || capital.self_funded + capital.loan_originations != capital.paid
            || capital.ordered < capital.deliverable || capital.deliverable < capital.paid
            || expected_principal != capital.outstanding_principal.raw()
        {
            return Err(format!("inconsistent settlement at tick {}", tick + 1));
        }
        opening_principal = expected_principal;
        if tick < BURN_IN { continue; }
        let month = tick - BURN_IN;
        let totals = &mut windows[usize::from(month >= FIT_MONTHS)];
        quarter.ordered += capital.ordered.to_f64();
        quarter.deliverable += capital.deliverable.to_f64();
        quarter.paid += capital.paid.to_f64();
        quarter.capex_credit += capital.loan_originations.to_f64();
        quarter.capital_value += capital.opening_replacement_cost;
        quarter.depreciation += capital.replacement_cost_depreciation;
        totals.unemployment += report.unemployment_rate;
        quarter_gdp += report.nominal_gdp;
        if month % 3 == 2 {
            let gdp_saar = quarter_gdp * 4.0;
            totals.ordered += quarter.ordered / quarter_gdp;
            totals.deliverable += quarter.deliverable / quarter_gdp;
            totals.paid += quarter.paid / quarter_gdp;
            totals.capex_credit += quarter.capex_credit / quarter_gdp;
            totals.capital_value += quarter.capital_value / (3.0 * gdp_saar);
            totals.depreciation += quarter.depreciation / quarter_gdp;
            totals.bank_principal_gdp += ledger.total_loans().to_f64() / gdp_saar;
            totals.capital_principal_gdp += capital.outstanding_principal.to_f64() / gdp_saar;
            totals.mixed_sector_principal_gdp += (ledger.bank_loans[SectorId::CommerceFinance as usize]
                + ledger.bank_loans[SectorId::PublicServices as usize]).to_f64() / gdp_saar;
            quarter_gdp = 0.0;
            quarter = Totals::default();
        }
    }
    Ok(windows)
}

fn historical_targets(quarters: usize) -> Result<[[f64; 7]; 2], Box<dyn Error>> {
    let dataset = std::fs::read_to_string(DATASET)?;
    let mut passed = [[0.0; 7]; 2];
    for (i, (main, parts)) in dataset.lines().skip(1).zip(PERIMETER.lines().skip(1)).take(quarters).enumerate() {
        let main: Vec<_> = main.split(',').collect();
        let parts: Vec<_> = parts.split(',').collect();
        if main[0] != parts[0] { return Err(format!("asset series quarter mismatch at {i}").into()); }
        let pnfi: f64 = main[1].parse()?;
        let gdp: f64 = main[2].parse()?;
        let total_loans: f64 = main[4].parse()?;
        let ipp: f64 = parts[1].parse()?;
        let equipment: f64 = parts[2].parse()?;
        let corporate: f64 = parts[3].parse()?;
        let noncorporate: f64 = parts[4].parse()?;
        if (corporate + noncorporate - total_loans).abs() > 0.002 {
            return Err(format!("Z.1 perimeter does not reconcile in {}", main[0]).into());
        }
        let window = usize::from(i >= FIT_MONTHS / 3);
        let n = if window == 0 { FIT_MONTHS / 3 } else { CHECK_MONTHS / 3 };
        for (sum, value) in passed[window].iter_mut().zip([pnfi, ipp, equipment, pnfi - ipp - equipment, total_loans, corporate, noncorporate]) {
            *sum += value / gdp / n as f64;
        }
    }
    Ok(passed)
}

fn stress(suite: &PresetSuite) -> Result<(), Box<dyn Error>> {
    let terms = suite.physics.credit_refinancing.ok_or("stress comparison requires refinancing")?;
    println!("seed,arm,month,collateral_multiplier,matured_raw,opening_arrears_raw,prepaid_raw,renewed_raw,denied_raw,after_sales_principal_raw,payroll_losses_raw,closing_arrears_raw,capital_principal_scheduled_raw,capital_principal_paid_raw,bank_losses_raw,bank_equity_raw,bank_opening_capacity_raw,bank_originations_raw,payroll_originations_raw,capital_formation_raw,firm_payroll,firm_input_payments_raw,distributions_raw,unemployment,real_gdp,sfc_residual_raw");
    for seed in [1, 2, 42] {
        for (arm, panic, haircut) in [
            ("control", false, terms.panic_collateral_haircut),
            ("panic", true, terms.panic_collateral_haircut),
            ("panic_without_haircut", true, 0.0),
        ] {
            let mut engine = SimulationEngine::new(seed, AblationConfig::default());
            suite.apply_physics(&mut engine)?;
            for tick in 1..=BURN_IN + 36 {
                let month = tick as i32 - BURN_IN as i32;
                if month == 1 && panic {
                    let mut physics = suite.physics.clone();
                    physics.credit_refinancing.as_mut().unwrap().panic_collateral_haircut = haircut;
                    engine.set_world_physics(physics)?;
                    engine.trigger_intense_financial_panic(1.0, 12)?;
                }
                let prior_losses = engine.state.ledger.cumulative_npl_writeoffs;
                let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone())?;
                let refinance = flows.refinancing.ok_or("missing refinancing flows")?;
                let residual = engine.state.ledger.net_financial_assets_raw()?;
                if residual != 0
                    || refinance.opening_arrears + refinance.matured != refinance.prepaid_from_cash
                        + refinance.renewed + refinance.paid_after_sales + refinance.written_off + refinance.closing_arrears
                    || refinance.renewal_denied > refinance.matured
                {
                    return Err(format!("unreconciled loan at seed {seed}, {arm}, month {month}").into());
                }
                if month < -2 { continue; }
                let capital = flows.capital_settlement.ok_or("missing capital settlement")?;
                let credit = report.payroll_credit.ok_or("missing bank allotments")?;
                let collateral = if panic && (1..=12).contains(&month) { 1.0 - haircut } else { 1.0 };
                let bank = &engine.state.ledger;
                let losses = bank.cumulative_npl_writeoffs - prior_losses;
                let amounts = [refinance.matured, refinance.opening_arrears, refinance.prepaid_from_cash,
                    refinance.renewed, refinance.renewal_denied, refinance.paid_after_sales, refinance.written_off,
                    refinance.closing_arrears, capital.principal_scheduled, capital.principal_repaid, losses, bank.bank_equity()];
                let amounts = amounts.map(|amount| amount.raw().to_string()).join(",");
                println!("{seed},{arm},{month},{collateral:.6},{amounts},{},{},{},{},{:.9},{},{},{:.9},{:.9},{residual}",
                    credit.bank_origination_capacity_raw, credit.bank_originations_raw, credit.bank_payroll_originations_raw,
                    capital.paid.raw(), flows.firm_cash_wages_paid, refinance.input_payments.raw(),
                    refinance.residual_distributions.raw(), report.unemployment_rate, report.real_gdp);
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "compare".into());
    let suite_id = args.next().unwrap_or_else(|| "reality_policy_candidate".into());
    let suite = PresetSuite::by_id(&suite_id).ok_or("unknown suite")?;
    if mode == "stress" { return stress(&suite); }
    let seeds = [1, 2, 42];
    let nfci = FinancialConditions::load(80)?;
    let (months, settings) = match mode.as_str() {
        "grid" => (FIT_MONTHS, vec![
            (None, 60, 0.35, None), (Some(1.0), 60, 0.35, None),
            (Some(1.0), 60, 0.35, Some(0.60)), (Some(1.0), 84, 0.35, Some(0.60)),
            (Some(1.0), 120, 0.35, Some(0.60)), (Some(1.05), 84, 0.35, Some(0.60)),
            (Some(1.75), 60, 0.35, None), (Some(2.6), 60, 0.35, None), (Some(3.4), 60, 0.35, None),
            (Some(1.15), 84, 0.35, None), (Some(1.30), 84, 0.35, None), (Some(1.45), 84, 0.35, None),
            (Some(1.15), 84, 0.35, Some(0.40)), (Some(1.30), 84, 0.35, Some(0.40)), (Some(1.45), 84, 0.35, Some(0.40)),
            (Some(1.15), 84, 0.35, Some(0.60)), (Some(1.30), 84, 0.35, Some(0.60)), (Some(1.45), 84, 0.35, Some(0.60)),
            (Some(1.15), 60, 0.35, Some(0.60)), (Some(1.30), 60, 0.35, Some(0.60)), (Some(1.45), 60, 0.35, Some(0.60)),
            (Some(1.15), 84, 0.50, Some(0.60)), (Some(1.30), 84, 0.50, Some(0.60)), (Some(1.45), 84, 0.50, Some(0.60)),
        ]),
        "compare" => {
            let terms = suite.physics.capital_settlement.ok_or("capital settlement required")?;
            (FIT_MONTHS + CHECK_MONTHS, vec![(terms.goods_per_installed_unit, terms.term_months, terms.debt_service_cash_share, terms.target_financed_share)])
        }
        _ => return Err("usage: capital_calibrate [grid|compare|stress] [suite_id]".into()),
    };
    let targets = historical_targets(months / 3)?;
    let jobs: Vec<_> = settings.into_iter().flat_map(|setting| seeds.map(|seed| (seed, setting))).collect();
    let results: Vec<_> = jobs.par_iter().map(|(seed, (goods, term, service_share, finance_share))| {
        let mut configured = suite.clone();
        if mode == "grid" && suite_id == "reality_policy_candidate" {
            configured.physics.credit_refinancing = Some(sim_core::working_credit::CreditRefinancingPolicy {
                panic_collateral_haircut: 0.35,
                overdue_writeoff_months: 3,
            });
        }
        let terms = configured.physics.capital_settlement.as_mut().ok_or("capital settlement required")?;
        terms.goods_per_installed_unit = *goods;
        terms.term_months = *term;
        terms.debt_service_cash_share = *service_share;
        terms.target_financed_share = *finance_share;
        run(configured, *seed, months, &nfci)
    }).collect();
    println!("suite,window,seed,goods_per_installed_unit,term_months,debt_service_cash_share,target_financed_share,history_pnfi_gdp,history_ipp_gdp,history_equipment_gdp,history_structures_gdp,history_z1_loan_gdp,history_z1_corporate_gdp,history_z1_noncorporate_gdp,model_ordered_gdp,model_deliverable_gdp,model_paid_gdp,model_term_origination_gdp,model_replacement_stock_gdp_saar,model_replacement_gdp,model_bank_principal_gdp_saar,model_term_principal_gdp_saar,model_other_bank_principal_gdp_saar,model_mixed_sector_bank_principal_gdp_saar,model_unemployment,sfc_checks");
    for ((seed, (goods, term, service_share, finance_share)), result) in jobs.into_iter().zip(results) {
        for (i, totals) in result?.into_iter().enumerate().take(months.div_ceil(FIT_MONTHS)) {
            let (window, count) = if i == 0 { ("1990Q1-2009Q4", FIT_MONTHS) } else { ("2010Q1-2019Q4", CHECK_MONTHS) };
            let [pnfi, ipp, equipment, structures, z1, corporate, noncorporate] = targets[i];
            let quarters = (count / 3) as f64;
            println!("{suite_id},{window},{seed},{},{term},{service_share},{},{pnfi:.9},{ipp:.9},{equipment:.9},{structures:.9},{z1:.9},{corporate:.9},{noncorporate:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{}",
                goods.map_or_else(|| "none".into(), |n| n.to_string()),
                finance_share.map_or_else(|| "none".into(), |n| n.to_string()),
                totals.ordered / quarters, totals.deliverable / quarters, totals.paid / quarters, totals.capex_credit / quarters,
                totals.capital_value / quarters, totals.depreciation / quarters,
                totals.bank_principal_gdp / quarters, totals.capital_principal_gdp / quarters,
                (totals.bank_principal_gdp - totals.capital_principal_gdp) / quarters,
                totals.mixed_sector_principal_gdp / quarters,
                totals.unemployment / count as f64, BURN_IN + months);
        }
    }
    Ok(())
}
