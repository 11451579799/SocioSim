//! Sweep existing calibrated knobs for the T1 G4 gate set (no new mechanism).
#[path = "support/anchored_v1.rs"]
mod anchored_v1;

use sim_core::engine::{AblationConfig, PayrollCreditAudit, SimulationEngine, TickReport};
use sim_core::preset_suite::PresetSuite;
use std::error::Error;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const DEFAULT_SEED: u64 = 42;
const TICKS: u64 = 20_000;
const WINDOW: u64 = 4_000;
const HEADER: &str = "limit,target,adjustment,seed,ticks,window,sfc_checks,max_abs_sfc_residual_raw,unemployment_rate,wage_share,cpi_annualized,private_debt_gdp_annual,bank_loans_gdp_annual,max_drawdown";

#[derive(Clone, Copy)]
struct Point { limit: f64, target: f64, adjustment: f64 }

const CREDIT_ONLY: Point = Point { limit: 0.75, target: 0.55, adjustment: 0.20 };
const EARLY_BLOCKS: usize = 4;
const BLOCK_TICKS: u64 = WINDOW / EARLY_BLOCKS as u64;

#[derive(Default)]
struct G3Window {
    real_gdp: f64,
    unemployment: f64,
    bank_originations: f64,
    credit_anchor_rationed_months: u64,
}

impl G3Window {
    fn observe(&mut self, report: &TickReport, audit: &PayrollCreditAudit) {
        self.real_gdp += report.real_gdp;
        self.unemployment += report.unemployment_rate;
        self.bank_originations += audit.bank_originations.to_f64();
        if report.rationed_demand.as_deref().is_some_and(|raw| raw != "0") {
            self.credit_anchor_rationed_months += 1;
        }
    }

    fn write(
        &self,
        out: &mut impl Write,
        window: &str,
        first_tick: u64,
        last_tick: u64,
    ) -> std::io::Result<()> {
        let ticks = (last_tick - first_tick + 1) as f64;
        writeln!(
            out,
            "{window},{first_tick},{last_tick},{},{},{},{}",
            self.real_gdp / ticks,
            self.unemployment / ticks,
            self.bank_originations / ticks,
            self.credit_anchor_rationed_months,
        )
    }
}

#[derive(Default)]
struct G3Windows {
    early: G3Window,
    late: G3Window,
    early_blocks: [G3Window; EARLY_BLOCKS],
}

impl G3Windows {
    fn observe(&mut self, report: &TickReport, audit: &PayrollCreditAudit) {
        if report.tick <= WINDOW {
            self.early.observe(report, audit);
            let block = ((report.tick - 1) / BLOCK_TICKS) as usize;
            self.early_blocks[block].observe(report, audit);
        } else if report.tick > TICKS - WINDOW {
            self.late.observe(report, audit);
        }
    }

    fn write(&self, path: &std::path::Path, max_abs_sfc: u128) -> std::io::Result<()> {
        let mut out = BufWriter::new(File::create_new(path)?);
        writeln!(out, "window,first_tick,last_tick,mean_real_gdp,mean_unemployment_rate,mean_bank_originations,credit_anchor_rationed_months")?;
        self.early.write(&mut out, "early20", 1, WINDOW)?;
        for (index, block) in self.early_blocks.iter().enumerate() {
            let first_tick = index as u64 * BLOCK_TICKS + 1;
            block.write(&mut out, "early_block", first_tick, first_tick + BLOCK_TICKS - 1)?;
        }
        self.late.write(&mut out, "late20", TICKS - WINDOW + 1, TICKS)?;
        out.flush()?;

        let early_gdp = self.early.real_gdp / WINDOW as f64;
        let late_gdp = self.late.real_gdp / WINDOW as f64;
        let early_unemployment = self.early.unemployment / WINDOW as f64;
        let late_unemployment = self.late.unemployment / WINDOW as f64;
        let gdp_change_pct = (late_gdp / early_gdp - 1.0) * 100.0;
        let unemployment_change_pp = (late_unemployment - early_unemployment) * 100.0;
        let regression_ok = gdp_change_pct.abs() <= 10.0 && unemployment_change_pp.abs() <= 5.0;
        let gate = if regression_ok { "pass" } else { "fail" };
        println!(
            "seed={DEFAULT_SEED} limit={} target={} adjustment={} exact_ticks={TICKS} residual_max={max_abs_sfc} gdp_mean_deviation_pct={gdp_change_pct:.6} unemployment_mean_delta_pp={unemployment_change_pp:.6} gate_regression_band={gate}",
            CREDIT_ONLY.limit, CREDIT_ONLY.target, CREDIT_ONLY.adjustment,
        );
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let credit_only_g3 = first.as_deref() == Some(OsStr::new("--credit-only-g3"));
    let (path, seed) = if credit_only_g3 {
        let path = args.next().map_or_else(
            || PathBuf::from("target/gate_closure_sweep/credit_only_g3_seed42.csv"),
            PathBuf::from,
        );
        if args.next().is_some() {
            return Err("usage: --credit-only-g3 [new-output.csv]; seed is fixed to 42".into());
        }
        (path, DEFAULT_SEED)
    } else {
        let path = first.map_or_else(
            || PathBuf::from("analysis/calibration/gate_closure/v1/summary.csv"),
            PathBuf::from,
        );
        let seed = args.next()
            .and_then(|arg| arg.to_str().and_then(|text| text.parse().ok()))
            .unwrap_or(DEFAULT_SEED);
        (path, seed)
    };
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let points = [
        Point { limit: 1.00, target: 0.55, adjustment: 0.20 },
        CREDIT_ONLY,
        Point { limit: 0.75, target: 0.58, adjustment: 0.20 },
        Point { limit: 0.75, target: 0.58, adjustment: 0.40 },
        Point { limit: 0.60, target: 0.58, adjustment: 0.40 },
        Point { limit: 0.90, target: 0.60, adjustment: 0.40 },
    ];
    let points = if credit_only_g3 { std::slice::from_ref(&CREDIT_ONLY) } else { &points };
    let mut sweep_out = if credit_only_g3 {
        None
    } else {
        let mut out = BufWriter::new(File::create(&path)?);
        writeln!(out, "{HEADER}")?;
        Some(out)
    };
    let base = anchored_v1::physics(false)?;
    for point in points {
        let mut suite = PresetSuite::by_id("reality_anchored").expect("reality_anchored suite");
        suite.physics = base.clone();
        suite.physics.firm_credit_to_gdp_limit = point.limit;
        suite.physics.wage_share_target = point.target;
        suite.physics.wage_share_adjustment = point.adjustment;
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        let mut sums = [0.0_f64; 5];
        let mut max_abs_sfc = 0_u128;
        let mut peak = f64::NEG_INFINITY;
        let mut max_drawdown = 0.0_f64;
        let mut g3 = credit_only_g3.then(G3Windows::default);
        for tick in 1..=TICKS {
            let (report, flows) = engine
                .step_with_payroll_credit_audit(suite.policy.clone())
                .map_err(|err| format!("limit={} tick={tick}: {err}", point.limit))?;
            assert_eq!(report.tick, tick);
            let residual = engine.state.ledger.net_financial_assets_raw()?;
            max_abs_sfc = max_abs_sfc.max(residual.unsigned_abs());
            assert_eq!(residual, 0, "SFC limit={} tick={tick}", point.limit);
            if let Some(windows) = &mut g3 {
                windows.observe(&report, &flows);
            }
            let gdp = report.nominal_gdp;
            if gdp > peak { peak = gdp; }
            if peak > 0.0 { max_drawdown = max_drawdown.max(1.0 - gdp / peak); }
            if tick > TICKS - WINDOW {
                let annual_gdp = gdp * 12.0;
                let loans = engine.state.ledger.total_loans().to_f64() / annual_gdp;
                let values = [
                    report.unemployment_rate,
                    report.marxian.wage_share,
                    report.inflation_monthly * 12.0,
                    loans,
                    loans,
                ];
                assert!(values.into_iter().all(f64::is_finite));
                for (sum, value) in sums.iter_mut().zip(values) { *sum += value; }
            }
        }
        if let Some(g3) = g3 {
            g3.write(&path, max_abs_sfc)?;
            return Ok(());
        }
        let out = sweep_out.as_mut().expect("the sweep opens its output before the first point");
        let [unemployment, wages, cpi, debt, bank] = sums.map(|sum| sum / WINDOW as f64);
        writeln!(out, "{},{},{},{seed},{TICKS},{WINDOW},{TICKS},{max_abs_sfc},{unemployment},{wages},{cpi},{debt},{bank},{max_drawdown}",
            point.limit, point.target, point.adjustment)?;
        println!("seed={seed} limit={} target={} adjustment={} unemployment={unemployment:.6} wages={wages:.6} cpi={cpi:.8} debt={debt:.6} dd={max_drawdown:.6}",
            point.limit, point.target, point.adjustment);
    }
    if let Some(mut out) = sweep_out {
        out.flush()?;
    }
    Ok(())
}
