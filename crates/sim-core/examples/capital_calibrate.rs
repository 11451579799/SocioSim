//! Capital and bank-credit comparison on the existing US quarterly anchors.
#![allow(dead_code)]
mod calibration_common;

use calibration_common::reality::{DATASET, FinancialConditions};
use rayon::prelude::*;
use sim_core::{AblationConfig, Money, NUM_SECTORS, PresetSuite, SectorId, SimulationEngine};
use std::error::Error;

const BURN_IN: usize = 1440;
const FIT_MONTHS: usize = 240;
const CHECK_MONTHS: usize = 120;
const PERIMETER: &str = include_str!("../../../analysis/calibration/reality_anchors/v1/us_investment_credit_perimeter_1990Q1_2019Q4.csv");
const ASSET_STOCK: &str = include_str!("../../../analysis/calibration/reality_anchors/v1/us_tangible_capital_stock_1990_2019.csv");

/// Annual measures use nominal calendar-year GDP and the December closing stock.
fn assets(suite: &PresetSuite) -> Result<(), Box<dyn Error>> {
    let dataset = std::fs::read_to_string(DATASET)?;
    let mut history = [[0.0; 5]; 2];
    let mut stock = ASSET_STOCK.lines().skip(1);
    let mut main_rows = dataset.lines().skip(1);
    let mut perimeter_rows = PERIMETER.lines().skip(1);
    let years = (CHECK_MONTHS / 12) as f64;
    for year in 1990..=2019 {
        let mut annual = [0.0; 3];
        for q in 1..=4 {
            let main: Vec<_> = main_rows.next().ok_or("missing GDP quarter")?.split(',').collect();
            let parts: Vec<_> = perimeter_rows.next().ok_or("missing investment quarter")?.split(',').collect();
            if main[0] != format!("{year}Q{q}") || main[0] != parts[0] {
                return Err(format!("quarter alignment failed for {year}Q{q}").into());
            }
            let gdp = main[2].parse::<f64>()?;
            let pnfi = main[1].parse::<f64>()?;
            let ipp = parts[1].parse::<f64>()?;
            let equipment = parts[2].parse::<f64>()?;
            annual[0] += gdp / 4.0;
            annual[1] += equipment / 4.0;
            annual[2] += (pnfi - ipp - equipment) / 4.0;
        }
        let row: Vec<_> = stock.next().ok_or("missing annual asset stock")?.split(',').collect();
        if row[0].parse::<u32>()? != year || annual[0] <= 0.0 {
            return Err(format!("year alignment failed for {year}").into());
        }
        if year < 2010 { continue; }
        for (asset, values) in history.iter_mut().enumerate() {
            let net_stock = row[1 + asset].parse::<f64>()?;
            let depreciation = row[3 + asset].parse::<f64>()?;
            let gross_investment = annual[1 + asset];
            for (total, level) in values.iter_mut().zip([
                net_stock, depreciation, gross_investment, depreciation, gross_investment - depreciation,
            ]) {
                *total += level / annual[0] / years;
            }
        }
    }
    let nfci = FinancialConditions::load(80)?;
    println!("seed,window,asset,bea_stock_gdp,bea_depreciation_gdp,bea_gross_investment_gdp,bea_replacement_proxy_gdp,bea_net_investment_gdp,model_stock_gdp,model_depreciation_gdp,model_replacement_ordered_gdp,model_replacement_available_gdp,model_replacement_paid_gdp,model_replacement_delivered_goods_per_year,model_replacement_installed_per_year,model_expansion_ordered_gdp,model_expansion_available_gdp,model_expansion_paid_gdp,model_expansion_delivered_goods_per_year,model_expansion_installed_per_year");
    for seed in [1, 2, 42] {
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        let mut annual_gdp = 0.0;
        let mut annual = [[0.0; 12]; 2];
        let mut means = annual;
        for tick in 0..BURN_IN + FIT_MONTHS + CHECK_MONTHS {
            if tick >= BURN_IN {
                engine.trigger_intense_financial_panic(nfci.intensity(tick - BURN_IN), 1)?;
            }
            let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone())?;
            if tick < BURN_IN + FIT_MONTHS { continue; }
            let capital = flows.capital_settlement.ok_or("asset comparison requires capital settlement")?;
            let stages = capital.by_asset.iter().flat_map(|asset| [asset.replacement, asset.expansion]);
            let (ordered, available, paid, installed) = stages.fold(
                (Money::ZERO, Money::ZERO, Money::ZERO, 0.0),
                |(ordered, available, paid, installed), stage| {
                    (ordered + stage.ordered, available + stage.available, paid + stage.paid, installed + stage.installed)
                },
            );
            if ordered != capital.ordered || available != capital.deliverable || paid != capital.paid
                || (installed - capital.installed_capital).abs() > 1e-9
                || (capital.by_asset.iter().map(|asset| asset.opening_stock_value).sum::<f64>()
                    - capital.opening_replacement_cost).abs() > 1e-9
                || (capital.by_asset.iter().map(|asset| asset.depreciation_value).sum::<f64>()
                    - capital.replacement_cost_depreciation).abs() > 1e-9
            {
                return Err(format!("unreconciled capital stages at seed {seed}, month {}", tick + 1).into());
            }
            annual_gdp += report.nominal_gdp;
            for (totals, asset) in annual.iter_mut().zip(capital.by_asset) {
                totals[0] = asset.closing_stock_value;
                totals[1] += asset.depreciation_value;
                for (sums, stage) in totals[2..].chunks_exact_mut(5).zip([asset.replacement, asset.expansion]) {
                    for (sum, level) in sums.iter_mut().zip([
                        stage.ordered.to_f64(), stage.available.to_f64(), stage.paid.to_f64(),
                        stage.delivered_goods, stage.installed,
                    ]) { *sum += level; }
                }
            }
            if (tick + 1 - BURN_IN).is_multiple_of(12) {
                for (totals, values) in means.iter_mut().zip(annual) {
                    for (i, (sum, value)) in totals.iter_mut().zip(values).enumerate() {
                        let denominator = if [5, 6, 10, 11].contains(&i) { 1.0 } else { annual_gdp };
                        *sum += value / denominator / years;
                    }
                }
                annual_gdp = 0.0;
                annual = [[0.0; 12]; 2];
            }
        }
        for ((asset, historical), model) in ["equipment_bundle", "structures_proxy"].into_iter().zip(history).zip(means) {
            let values = historical.into_iter().chain(model).map(|value| format!("{value:.9}")).collect::<Vec<_>>().join(",");
            println!("{seed},2010-2019,{asset},{values}");
        }
    }
    Ok(())
}

fn order_drivers(suite: &PresetSuite) -> Result<(), Box<dyn Error>> {
    let nfci = FinancialConditions::load(80)?;
    println!("seed,sector,months,below_replacement_months,ordered_gdp,available_gdp,paid_gdp,opening_rate,replacement_rate,utilization_signal,operating_return_signal,borrowing_cost_signal,equity_valuation_signal,external_finance_signal,desired_rate,next_order_rate");
    for seed in [1, 2, 42] {
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        let mut totals = [[0.0; 12]; NUM_SECTORS];
        let mut below_replacement = [0; NUM_SECTORS];
        let mut gdp = 0.0;
        for tick in 0..BURN_IN + FIT_MONTHS + CHECK_MONTHS {
            if tick >= BURN_IN {
                engine.trigger_intense_financial_panic(nfci.intensity(tick - BURN_IN), 1)?;
            }
            let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone())?;
            if tick < BURN_IN + FIT_MONTHS { continue; }
            let capital = flows.capital_settlement.ok_or("order diagnosis requires capital settlement")?;
            let decisions = flows.investment_decisions.ok_or("missing order decisions")?;
            gdp += report.nominal_gdp;
            for (s, (decision, borrower)) in decisions.into_iter().zip(capital.by_borrower).enumerate() {
                below_replacement[s] += usize::from(decision.opening_rate < decision.replacement_rate);
                for (sum, observation) in totals[s].iter_mut().zip([
                    borrower.ordered.to_f64(), borrower.available.to_f64(), borrower.paid.to_f64(),
                    decision.opening_rate, decision.replacement_rate, decision.utilization_signal,
                    decision.operating_return_signal, decision.borrowing_cost_signal,
                    decision.equity_valuation_signal, decision.external_finance_signal,
                    decision.desired_rate, decision.next_order_rate,
                ]) { *sum += observation; }
            }
        }
        for ((sector, months), values) in SectorId::ALL.into_iter().zip(below_replacement).zip(totals) {
            let values = values.into_iter().enumerate().map(|(i, value)| {
                let denominator = if i < 3 { gdp } else { CHECK_MONTHS as f64 };
                format!("{:.9}", value / denominator)
            }).collect::<Vec<_>>().join(",");
            println!("{seed},{sector:?},{CHECK_MONTHS},{months},{values}");
        }
    }
    Ok(())
}

fn credit_trace(suite: &PresetSuite) -> Result<(), Box<dyn Error>> {
    if !suite.physics.asset_based_payroll_credit {
        return Err("credit trace requires asset-based payroll credit".into());
    }
    let refinancing = suite.physics.credit_refinancing.ok_or("missing credit refinancing")?;
    println!("seed,arm,month,borrower,collateral_multiplier,opening_principal_raw,payroll_base_raw,payroll_application_raw,payroll_approved_raw,payroll_drawn_raw,opening_payroll_arrears_raw,payroll_matured_raw,payroll_prepaid_raw,renewal_application_raw,renewed_raw,renewal_denied_raw,payroll_recovered_after_sales_raw,overdue_payroll_written_off_raw,closing_payroll_arrears_raw,term_ordered_raw,term_available_raw,term_paid_raw,term_delivered_goods,term_installed_units,term_application_raw,term_collateral_headroom_raw,term_cash_flow_headroom_raw,term_offer_before_panic_raw,term_approved_raw,term_drawn_raw,opening_term_principal_raw,term_matured_raw,term_installment_raw,term_recovered_raw,term_written_off_raw,closing_matured_term_principal_raw,closing_term_principal_raw,all_principal_recovered_raw,all_principal_written_off_raw,closing_principal_raw,wages_paid_raw,inputs_paid_raw,distributions_paid_raw,bank_opening_capacity_raw,bank_originations_raw,bank_equity_raw,bank_losses_raw");
    for seed in [1, 2, 42] {
        let mut opening = SimulationEngine::new(seed, AblationConfig::default());
        suite.apply_physics(&mut opening)?;
        for _ in 0..BURN_IN { suite.step(&mut opening)?; }
        for (arm, panic, haircut) in [
            ("control", false, refinancing.panic_collateral_haircut),
            ("panic_without_haircut", true, 0.0),
            ("panic", true, refinancing.panic_collateral_haircut),
        ] {
            let mut engine = opening.fork();
            let mut physics = suite.physics.clone();
            physics.credit_refinancing.as_mut().unwrap().panic_collateral_haircut = haircut;
            engine.set_world_physics(physics)?;
            if panic { engine.trigger_intense_financial_panic(1.0, 12)?; }
            for month in 1..=36 {
                let prior_losses = engine.state.ledger.cumulative_npl_writeoffs;
                let (report, flows) = engine.step_with_calibration_flows(suite.policy.clone())?;
                let refinance = flows.refinancing.ok_or("missing refinancing flows")?;
                let capital = flows.capital_settlement.ok_or("missing capital settlement")?;
                let credit = report.payroll_credit.ok_or("missing bank allotments")?;
                let bank = &engine.state.ledger;
                let losses = bank.cumulative_npl_writeoffs - prior_losses;
                if bank.net_financial_assets_raw()? != 0 || bank.tick_flow_imbalance != Money::ZERO
                    || refinance.by_borrower.iter().fold(Money::ZERO, |loss, firm| loss + firm.bank_principal_written_off) != losses
                {
                    return Err(format!("unreconciled bank at seed {seed}, {arm}, month {month}").into());
                }
                for ((sector, firm), term) in SectorId::ALL.into_iter().zip(refinance.by_borrower).zip(capital.by_borrower) {
                    if firm.opening_principal + firm.payroll_drawn + term.credit_drawn != firm.closing_principal
                        + firm.bank_principal_recovered + firm.bank_principal_written_off
                        || firm.opening_arrears + firm.matured != firm.prepaid_from_cash + firm.renewed
                            + firm.recovered_after_sales + firm.overdue_payroll_written_off + firm.closing_arrears
                        || firm.renewal_application != firm.renewed + firm.renewal_denied
                        || term.opening_principal + term.credit_drawn != term.closing_principal
                            + term.principal_recovered + term.written_off
                        || firm.payroll_drawn > firm.payroll_approved || firm.payroll_approved > firm.payroll_application
                        || term.credit_drawn > term.credit_approved || term.credit_approved > term.offer_before_panic
                        || term.offer_before_panic > term.credit_application
                    {
                        return Err(format!("unreconciled borrower {sector:?} at seed {seed}, {arm}, month {month}").into());
                    }
                    let amounts = [firm.opening_principal, firm.payroll_borrowing_base, firm.payroll_application,
                        firm.payroll_approved, firm.payroll_drawn, firm.opening_arrears, firm.matured, firm.prepaid_from_cash,
                        firm.renewal_application, firm.renewed, firm.renewal_denied, firm.recovered_after_sales,
                        firm.overdue_payroll_written_off, firm.closing_arrears, term.ordered, term.available, term.paid];
                    let amounts = amounts.map(|amount| amount.raw().to_string()).join(",");
                    let debt = [term.credit_application, term.collateral_headroom, term.cash_flow_headroom, term.offer_before_panic, term.credit_approved,
                        term.credit_drawn, term.opening_principal, term.matured_principal, term.installment_due,
                        term.principal_recovered, term.written_off, term.closing_matured_principal, term.closing_principal,
                        firm.bank_principal_recovered, firm.bank_principal_written_off, firm.closing_principal,
                        firm.wages_paid, firm.inputs_paid, firm.distributions_paid];
                    let debt = debt.map(|amount| amount.raw().to_string()).join(",");
                    let collateral = if panic && month <= 12 { 1.0 - haircut } else { 1.0 };
                    println!("{seed},{arm},{month},{sector:?},{collateral:.6},{amounts},{:.9},{:.9},{debt},{},{},{},{}",
                        term.delivered_goods, term.installed, credit.bank_origination_capacity_raw, credit.bank_originations_raw,
                        bank.bank_equity().raw(), losses.raw());
                }
            }
        }
    }
    Ok(())
}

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
    match mode.as_str() {
        "stress" => return stress(&suite),
        "assets" => return assets(&suite),
        "order-drivers" => return order_drivers(&suite),
        "credit-trace" => return credit_trace(&suite),
        _ => {}
    }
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
        _ => return Err("usage: capital_calibrate [grid|compare|stress|assets|order-drivers|credit-trace] [suite_id]".into()),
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
