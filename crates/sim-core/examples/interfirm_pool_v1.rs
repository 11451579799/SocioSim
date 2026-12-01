#[path = "support/anchored_v1.rs"]
mod anchored_v1;

use sim_core::engine::{AblationConfig, SimulationEngine};
use sim_core::fixed::Money;
use sim_core::preset_suite::PresetSuite;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const SEED: u64 = 42;
const TICKS: u64 = 20_000;
const WINDOW: u64 = 4_000;
const SHARES: [f64; 3] = [0.0, 0.5, 1.0];
const AUDIT_HEADER: &str = "share,seed,tick,opening_stock_raw,issued_raw,deposit_transferred_raw,repaid_raw,closing_stock_raw,receivables_raw,payables_raw,stock_flow_residual_raw,transfer_residual_raw,receivables_residual_raw,payables_residual_raw,sfc_residual_raw,bank_originations_raw,available_pool_raw,payroll_gap_before_pool_raw";
const SUMMARY_HEADER: &str = "share,seed,ticks,window,sfc_checks,max_abs_sfc_residual_raw,ledger_checks,max_abs_ledger_residual_raw,bank_originations_raw,bank_origination_reduction_vs_zero,closing_pool_stock_raw,unemployment_rate,wage_share,cpi_annualized,private_debt_gdp_annual,bank_loans_gdp_annual,pool_stock_gdp_annual,bank_substitution_share,substitution_window_months,pool_gap_months,pool_full_coverage_months";

struct Run {
    share: f64,
    suite: PresetSuite,
    engine: SimulationEngine,
    stock: Money,
    bank_originations: Money,
    max_abs_sfc: u128,
    max_abs_audit: u128,
    window_sums: [f64; 6],
    substitution_sum: f64,
    substitution_months: u64,
    gap_months: u64,
    full_coverage_months: u64,
}

impl Run {
    fn new(share: f64) -> Result<Self, Box<dyn Error>> {
        let mut suite = PresetSuite::by_id("reality_anchored").expect("reality_anchored suite");
        suite.physics = anchored_v1::physics(false)?;
        suite.physics.interfirm_cash_pool_share = share;
        let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        Ok(Self {
            share,
            suite,
            engine,
            stock: Money::ZERO,
            bank_originations: Money::ZERO,
            max_abs_sfc: 0,
            max_abs_audit: 0,
            window_sums: [0.0; 6],
            substitution_sum: 0.0,
            substitution_months: 0,
            gap_months: 0,
            full_coverage_months: 0,
        })
    }

    fn month(
        &mut self,
        tick: u64,
        audit: &mut impl Write,
        baseline: Option<Money>,
    ) -> Result<Money, Box<dyn Error>> {
        let share = self.share;
        let (report, flows) = self
            .engine
            .step_with_payroll_credit_audit(self.suite.policy.clone())
            .map_err(|err| format!("share={share} seed={SEED} tick={tick}: {err}"))?;
        assert_eq!(report.tick, tick);
        let ledger = &self.engine.state.ledger;
        let sfc = ledger.net_financial_assets_raw()?;
        self.max_abs_sfc = self.max_abs_sfc.max(sfc.unsigned_abs());
        assert_eq!(sfc, 0, "SFC share={share} tick={tick}");

        let opening = self.stock.raw();
        let mut closing = 0_i128;
        for (lender, row) in ledger.interfirm_loans.iter().enumerate() {
            assert_eq!(
                row[lender],
                Money::ZERO,
                "self lending share={share} tick={tick}"
            );
            for amount in row {
                assert!(
                    amount.raw() >= 0,
                    "negative principal share={share} tick={tick}"
                );
                closing = closing
                    .checked_add(amount.raw())
                    .ok_or("matrix sum overflow")?;
            }
        }
        let (receivables, payables) = ledger.interfirm_claims()?;
        let issued = flows.interfirm_issued.raw();
        let available = flows.interfirm_pool_available.raw();
        let payroll_gap = flows.interfirm_payroll_gap.raw();
        assert_eq!(
            issued,
            available.min(payroll_gap),
            "pool allocation share={share} tick={tick}"
        );
        if payroll_gap > 0 {
            self.gap_months += 1;
            self.full_coverage_months += u64::from(available >= payroll_gap);
        }
        let transferred = flows.interfirm_transferred.raw();
        let repaid = flows.interfirm_repaid.raw();
        let new_bank = flows.bank_originations.raw();
        assert!(
            (0..=opening).contains(&repaid),
            "repayment share={share} tick={tick}"
        );
        assert!(
            issued >= 0 && new_bank >= 0,
            "negative origination share={share} tick={tick}"
        );
        let expected = opening
            .checked_sub(repaid)
            .and_then(|remaining| remaining.checked_add(issued))
            .ok_or("stock-flow overflow")?;
        let stock_flow = closing
            .checked_sub(expected)
            .ok_or("stock-flow residual overflow")?;
        let transfer = issued
            .checked_sub(transferred)
            .ok_or("transfer residual overflow")?;
        let claims = closing
            .checked_sub(receivables.raw())
            .ok_or("receivables residual overflow")?;
        let liabilities = closing
            .checked_sub(payables.raw())
            .ok_or("payables residual overflow")?;
        for residual in [stock_flow, transfer, claims, liabilities] {
            self.max_abs_audit = self.max_abs_audit.max(residual.unsigned_abs());
            assert_eq!(residual, 0, "interfirm ledger share={share} tick={tick}");
        }
        writeln!(
            audit,
            "{share},{SEED},{tick},{opening},{issued},{transferred},{repaid},{closing},{},{},{stock_flow},{transfer},{claims},{liabilities},{sfc},{new_bank},{available},{payroll_gap}",
            receivables.raw(),
            payables.raw()
        )?;
        self.stock = Money(closing);
        self.bank_originations = self
            .bank_originations
            .checked_add(flows.bank_originations)
            .ok_or("cumulative bank originations overflow")?;

        let bank_loans = ledger.total_loans();
        let private_debt = bank_loans
            .checked_add(self.stock)
            .ok_or("private debt overflow")?;
        let annual_gdp = report.nominal_gdp * 12.0;
        let values = [
            report.unemployment_rate,
            report.marxian.wage_share,
            report.inflation_monthly * 12.0,
            private_debt.to_f64() / annual_gdp,
            bank_loans.to_f64() / annual_gdp,
            self.stock.to_f64() / annual_gdp,
        ];
        assert!(
            annual_gdp.is_finite() && annual_gdp > 0.0,
            "nominal GDP share={share} tick={tick}"
        );
        assert!(
            values.into_iter().all(f64::is_finite),
            "nonfinite metric share={share} tick={tick}"
        );
        if tick > TICKS - WINDOW {
            for (sum, value) in self.window_sums.iter_mut().zip(values) {
                *sum += value;
            }
            let control = baseline.unwrap_or(flows.bank_originations);
            if control > Money::ZERO {
                let replaced = control
                    .checked_sub(flows.bank_originations)
                    .ok_or("monthly substitution overflow")?;
                self.substitution_sum += replaced.to_f64() / control.to_f64();
                self.substitution_months += 1;
            }
        }
        Ok(flows.bank_originations)
    }

    fn write_summary(&self, out: &mut impl Write, baseline: Money) -> Result<(), Box<dyn Error>> {
        let replaced = baseline
            .checked_sub(self.bank_originations)
            .ok_or("cumulative substitution overflow")?;
        let reduction = replaced.to_f64() / baseline.to_f64();
        let [unemployment, wages, cpi, debt, bank, pool] =
            self.window_sums.map(|sum| sum / WINDOW as f64);
        let substitution = if self.substitution_months == 0 {
            String::new()
        } else {
            (self.substitution_sum / self.substitution_months as f64).to_string()
        };
        writeln!(
            out,
            "{},{SEED},{TICKS},{WINDOW},{TICKS},{},{TICKS},{},{},{reduction},{},{unemployment},{wages},{cpi},{debt},{bank},{pool},{substitution},{},{},{}",
            self.share,
            self.max_abs_sfc,
            self.max_abs_audit,
            self.bank_originations.raw(),
            self.stock.raw(),
            self.substitution_months,
            self.gap_months,
            self.full_coverage_months
        )?;
        println!(
            "share={} exact_checks={TICKS} max_sfc={} max_ledger={} bank_originations_raw={} bank_reduction={reduction:.8} pool_stock_gdp={pool:.8}",
            self.share,
            self.max_abs_sfc,
            self.max_abs_audit,
            self.bank_originations.raw()
        );
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("analysis/calibration/interfirm_pool/v1"),
        PathBuf::from,
    );
    fs::create_dir_all(&out_dir)?;
    let mut audit = BufWriter::new(File::create(out_dir.join("pool_ledger_audit.csv"))?);
    writeln!(audit, "{AUDIT_HEADER}")?;
    let [off, half, full] = SHARES;
    let mut runs = [Run::new(off)?, Run::new(half)?, Run::new(full)?];
    for tick in 1..=TICKS {
        let baseline = runs[0].month(tick, &mut audit, None)?;
        for run in &mut runs[1..] {
            run.month(tick, &mut audit, Some(baseline))?;
        }
        if tick % 4_000 == 0 {
            println!("checked {tick}/{TICKS} months per share");
        }
    }
    audit.flush()?;

    let baseline = runs[0].bank_originations;
    assert!(baseline > Money::ZERO);
    let mut summary = BufWriter::new(File::create(out_dir.join("summary.csv"))?);
    writeln!(summary, "{SUMMARY_HEADER}")?;
    for run in &runs {
        run.write_summary(&mut summary, baseline)?;
    }
    summary.flush()?;

    let banks = runs.each_ref().map(|run| run.bank_originations);
    let pools = runs.each_ref().map(|run| run.window_sums[5]);
    let stocks = runs.each_ref().map(|run| run.stock);
    let reduction = baseline
        .checked_sub(banks[2])
        .ok_or("bank reduction overflow")?;
    let decreasing_banks = banks[0] > banks[1] && banks[1] > banks[2];
    let increasing_pool = pools[0] < pools[1]
        && pools[1] < pools[2]
        && stocks[0] < stocks[1]
        && stocks[1] < stocks[2];
    let one_percent = baseline.raw() / 100 + i128::from(baseline.raw() % 100 != 0);
    let at_least_one_percent = reduction.raw() >= one_percent;
    if !(decreasing_banks && increasing_pool && at_least_one_percent) {
        return Err(format!("G5: decreasing_banks={decreasing_banks}, increasing_pool={increasing_pool}, at_least_one_percent={at_least_one_percent}").into());
    }
    Ok(())
}
