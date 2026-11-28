use serde::Serialize;
use sim_core::{AblationConfig, PresetSuite, SimulationEngine, TickReport};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};

const SEED: u64 = 42;
const TICKS: usize = 200;

#[derive(Clone, Default)]
struct Stats {
    real_gdp: f64,
    nominal_gdp: f64,
    unemployment: f64,
    wage_share: f64,
    employment: f64,
    private_debt_gdp: f64,
    utilization: f64,
    investment_rate: f64,
    bank_car: f64,
    stock_index: f64,
    mean_q: f64,
    mean_efp: f64,
    final_gdp: f64,
}

impl Stats {
    fn add(&mut self, r: &TickReport) {
        self.real_gdp += r.real_gdp;
        self.nominal_gdp += r.nominal_gdp;
        self.unemployment += r.unemployment_rate;
        self.wage_share += r.marxian.wage_share;
        self.employment += r.marxian.employment_rate;
        self.private_debt_gdp += r.private_debt_to_gdp_annual;
        self.utilization += r.capacity_utilization;
        self.investment_rate += r.gross_investment_rate;
        self.bank_car += r.bank_car;
        self.stock_index += r.finance.stock_index;
        self.mean_q += r.finance.mean_tobin_q;
        self.mean_efp += r.finance.mean_efp;
        self.final_gdp = r.real_gdp;
    }
    fn mean(&mut self) {
        let n = TICKS as f64;
        self.real_gdp /= n;
        self.nominal_gdp /= n;
        self.unemployment /= n;
        self.wage_share /= n;
        self.employment /= n;
        self.private_debt_gdp /= n;
        self.utilization /= n;
        self.investment_rate /= n;
        self.bank_car /= n;
        self.stock_index /= n;
        self.mean_q /= n;
        self.mean_efp /= n;
    }
}

fn csv(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() }
}
fn json<T: Serialize>(v: &T) -> Result<String, serde_json::Error> { serde_json::to_string(v) }
fn percentage_delta(v: f64, base: f64) -> f64 { (v / base - 1.0) * 100.0 }
fn pp_delta(v: f64, base: f64) -> f64 { (v - base) * 100.0 }

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = "analysis/preset_impl";
    fs::create_dir_all(out_dir)?;
    let mut rows = Vec::new();
    for suite in PresetSuite::all() {
        let validation = suite.physics.validate_physics()?;
        let shares = suite.policy.share_capital + suite.policy.share_labor + suite.policy.share_state;
        let mut engine = SimulationEngine::new(SEED, AblationConfig::default());
        suite.apply_physics(&mut engine)?;
        let mut stats = Stats::default();
        let mut sfc_checks = 0usize;
        let mut max_abs_residual = 0_i128;
        for tick in 1..=TICKS {
            let report = suite.step(&mut engine)?;
            if report.tick != tick as u64 { return Err(format!("{} unexpected tick {} != {tick}", suite.id, report.tick).into()); }
            let residual = engine.state.ledger.net_financial_assets_raw()?;
            sfc_checks += 1;
            let abs = if residual < 0 { residual.checked_neg().unwrap_or(i128::MAX) } else { residual };
            max_abs_residual = max_abs_residual.max(abs);
            if residual != 0_i128 {
                fs::write(format!("{out_dir}/suite_failure.txt"), format!("preset={} seed={SEED} tick={} raw={residual}\n", suite.id, report.tick))?;
                return Err(format!("exact SFC failed preset={} seed={SEED} tick={} raw={residual}", suite.id, report.tick).into());
            }
            if !report.real_gdp.is_finite() || report.real_gdp <= 0.0
                || !report.unemployment_rate.is_finite() || !report.marxian.wage_share.is_finite()
                || !report.capacity_utilization.is_finite() || !report.finance.stock_index.is_finite()
            { return Err(format!("non-finite/nonpositive diagnostic preset={} tick={}", suite.id, report.tick).into()); }
            if engine.state.policy != suite.policy { return Err(format!("suite policy not active after step: {} tick={}", suite.id, report.tick).into()); }
            stats.add(&report);
        }
        stats.mean();
        rows.push((suite, validation.len(), shares, stats, sfc_checks, max_abs_residual));
        println!("G2 suite={} seed={SEED} ticks={TICKS} validate=ok sfc_checks={sfc_checks} residual_raw_max={max_abs_residual}", rows.last().unwrap().0.id);
    }

    let base = rows[0].3.clone();
    let path = format!("{out_dir}/suite_200.csv");
    let mut w = BufWriter::new(File::create(&path)?);
    writeln!(w, "id,name_zh,wage_regime,price_regime,credit_regime,bank_resolution_regime,tech_regime,budget_constraint,hard_rationing,investment_utilization_sensitivity,physics_fingerprint_json,policy_fingerprint_json,claims_json,not_claimed_json,shared_limitations_json,physics_validation,share_total,sfc_checks,max_abs_sfc_residual_raw,mean_real_gdp,mean_real_gdp_delta_pct,final_real_gdp,mean_nominal_gdp,mean_unemployment_pct,mean_unemployment_delta_pp,mean_wage_share_pct,mean_wage_share_delta_pp,mean_employment_pct,mean_private_debt_gdp_pct,mean_private_debt_gdp_delta_pp,mean_utilization_pct,mean_utilization_delta_pp,mean_gross_investment_rate_pct,mean_investment_delta_pp,mean_bank_car_pct,mean_stock_index,mean_stock_index_delta_pct,mean_tobin_q,mean_efp")?;
    for (suite, validation_count, shares, s, sfc_checks, max_abs_residual) in rows {
        let physics_json = json(&suite.physics)?;
        let policy_json = json(&suite.policy)?;
        let claims_json = json(&suite.claims)?;
        let not_claimed_json = json(&suite.not_claimed)?;
        let limits_json = json(&suite.implementation_limitations)?;
        let validation = if validation_count == 0 { "pass" } else { "warnings" };
        let fields = vec![
            suite.id.to_owned(), suite.name_zh.to_owned(),
            format!("{:?}", suite.physics.wage_regime), format!("{:?}", suite.physics.price_regime),
            format!("{:?}", suite.physics.credit_regime), format!("{:?}", suite.physics.bank_resolution_regime),
            format!("{:?}", suite.physics.tech_regime), format!("{:?}", suite.physics.budget_constraint),
            suite.physics.hard_rationing.to_string(), suite.physics.investment_utilization_sensitivity.to_string(),
            physics_json, policy_json, claims_json, not_claimed_json, limits_json, validation.to_owned(),
            shares.to_string(), sfc_checks.to_string(), max_abs_residual.to_string(),
            s.real_gdp.to_string(), percentage_delta(s.real_gdp, base.real_gdp).to_string(), s.final_gdp.to_string(),
            s.nominal_gdp.to_string(), (s.unemployment * 100.0).to_string(), pp_delta(s.unemployment, base.unemployment).to_string(),
            (s.wage_share * 100.0).to_string(), pp_delta(s.wage_share, base.wage_share).to_string(),
            (s.employment * 100.0).to_string(), (s.private_debt_gdp * 100.0).to_string(), pp_delta(s.private_debt_gdp, base.private_debt_gdp).to_string(),
            (s.utilization * 100.0).to_string(), pp_delta(s.utilization, base.utilization).to_string(),
            (s.investment_rate * 100.0).to_string(), pp_delta(s.investment_rate, base.investment_rate).to_string(),
            (s.bank_car * 100.0).to_string(), s.stock_index.to_string(), percentage_delta(s.stock_index, base.stock_index).to_string(),
            s.mean_q.to_string(), s.mean_efp.to_string(),
        ];
        writeln!(w, "{}", fields.iter().map(|x| csv(x)).collect::<Vec<_>>().join(","))?;
    }
    w.flush()?;
    println!("output={path} suites=5 rows=5 ticks_per_suite={TICKS}");
    Ok(())
}
