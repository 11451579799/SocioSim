#[allow(dead_code)]
#[path = "calibration_common/historical_events.rs"]
mod historical_events;

use historical_events::HistoricalEvent;
use sim_core::physics::MonetaryPolicyRule;
use sim_core::{AblationConfig, ExogenousShock, PresetSuite, SimulationEngine};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const SEEDS: [u64; 3] = [1, 2, 42];
const WARMUP_MONTHS: usize = 1_440;
const SUITE_ID: &str = "reality_policy_candidate";

const HISTORY_2008: &str =
    include_str!("../../../analysis/calibration/financial_crisis_2008/fred_2007Q1_2010Q4.csv");
const RECOVERY_2008: &str =
    include_str!("../../../analysis/calibration/historical_transmission/fred_2011Q1_2015Q4.csv");
const UNRATE_2008: &str = include_str!("../../../analysis/calibration/data/raw/fred_UNRATE.csv");
const HISTORY_2020: &str =
    include_str!("../../../analysis/calibration/historical_transmission/fred_2019Q4_2022Q4.csv");

type Levels = [f64; 3]; // [employment_rate_pct, real_gdp, cpi]

fn quarter(year: i32, month: u32) -> i32 {
    year * 4 + (month as i32 - 1) / 3
}

fn quarter_label(ordinal: i32) -> String {
    format!("{}Q{}", ordinal / 4, ordinal % 4 + 1)
}

fn history(event: HistoricalEvent) -> Result<Vec<Levels>, Box<dyn Error>> {
    let mut unemployment = BTreeMap::<i32, Vec<f64>>::new();
    if matches!(event, HistoricalEvent::FinancialCrisis2008) {
        for line in UNRATE_2008.lines().skip(1) {
            let (date, value) = line.split_once(',').ok_or("missing UNRATE observation")?;
            let year = date[..4].parse()?;
            if (2008..=2015).contains(&year) {
                let month = date[5..7].parse()?;
                unemployment
                    .entry(quarter(year, month))
                    .or_default()
                    .push(value.parse()?);
            }
        }
    }
    let (data, extension, first, last) = match event {
        HistoricalEvent::FinancialCrisis2008 => (
            HISTORY_2008,
            RECOVERY_2008,
            quarter(2008, 4),
            quarter(2015, 12),
        ),
        HistoricalEvent::FinancialStress2020 => {
            (HISTORY_2020, "", quarter(2019, 10), quarter(2022, 12))
        }
    };
    let mut rows = Vec::new();
    for line in data.lines().skip(1).chain(extension.lines().skip(1)) {
        let mut cells = line.split(',');
        let label = cells.next().ok_or("missing historical quarter")?;
        let (year, number) = label.split_once('Q').ok_or("invalid historical quarter")?;
        let ordinal = year.parse::<i32>()? * 4 + number.parse::<i32>()? - 1;
        if ordinal < first {
            continue;
        }
        if ordinal != first + rows.len() as i32 || ordinal > last {
            return Err(format!("unexpected historical quarter {label}").into());
        }
        let gdp = cells.next().ok_or("missing historical real GDP")?.parse()?;
        let cpi = cells.next().ok_or("missing historical CPI")?.parse()?;
        let unrate = if let Some(value) = cells.next() {
            value.parse()?
        } else {
            let rates = unemployment
                .get(&ordinal)
                .ok_or("missing historical UNRATE quarter")?;
            rates.iter().sum::<f64>() / 3.0
        };
        rows.push([100.0 - unrate, gdp, cpi]);
    }
    Ok(rows)
}

fn check_sfc(engine: &SimulationEngine, counter: &mut usize) -> Result<(), Box<dyn Error>> {
    let residual = engine.state.ledger.net_financial_assets_raw()?;
    if residual != 0 {
        return Err(format!("tick {}: exact SFC residual {residual}", engine.state.tick).into());
    }
    *counter += 1;
    Ok(())
}

fn step_levels(
    engine: &mut SimulationEngine,
    suite: &PresetSuite,
    sfc_checks: &mut usize,
) -> Result<(Levels, f64, f64), Box<dyn Error>> {
    let rep = suite.step(engine)?;
    check_sfc(engine, sfc_checks)?;
    Ok((
        [(1.0 - rep.unemployment_rate) * 100.0, rep.real_gdp, rep.cpi],
        rep.external_trade.import_price_index,
        rep.effective_lending_rate,
    ))
}

fn quarterly_levels(months: &[Levels]) -> Vec<Levels> {
    months
        .chunks_exact(3)
        .map(|w| std::array::from_fn(|m| (w[0][m] + w[1][m] + w[2][m]) / 3.0))
        .collect()
}

fn change(value: f64, baseline: f64, is_pp: bool) -> f64 {
    if is_pp {
        value - baseline
    } else {
        100.0 * (value / baseline - 1.0)
    }
}

struct TrackMetrics {
    min_emp_pp: f64,
    emp_trough_q: String,
    emp_recovery_q: String,
    min_gdp_pct: f64,
    gdp_trough_q: String,
    gdp_recovery_q: String,
    min_cpi_pct: f64,
    max_cpi_pct: f64,
}

fn summarize_quarterly(levels: &[Levels], base_ordinal: i32) -> TrackMetrics {
    let emp: Vec<f64> = levels.iter().map(|q| change(q[0], levels[0][0], true)).collect();
    let gdp: Vec<f64> = levels.iter().map(|q| change(q[1], levels[0][1], false)).collect();
    let cpi: Vec<f64> = levels.iter().map(|q| change(q[2], levels[0][2], false)).collect();

    let find_trough_rec = |series: &[f64], floor: f64| -> (f64, String, String) {
        let (idx_after, &min_val) = series[1..]
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap();
        let trough_idx = idx_after + 1;
        if min_val > -floor {
            return (min_val, "none".into(), "none".into());
        }
        let rec = series[trough_idx + 1..]
            .windows(2)
            .position(|w| w.iter().all(|v| *v >= 0.25 * min_val))
            .map(|off| quarter_label(base_ordinal + (trough_idx + 1 + off) as i32))
            .unwrap_or_else(|| "censored".into());
        (min_val, quarter_label(base_ordinal + trough_idx as i32), rec)
    };

    let (min_emp_pp, emp_trough_q, emp_recovery_q) = find_trough_rec(&emp, 0.05);
    let (min_gdp_pct, gdp_trough_q, gdp_recovery_q) = find_trough_rec(&gdp, 0.10);
    let min_cpi_pct = cpi[1..].iter().copied().fold(f64::INFINITY, f64::min);
    let max_cpi_pct = cpi[1..].iter().copied().fold(f64::NEG_INFINITY, f64::max);
    TrackMetrics {
        min_emp_pp,
        emp_trough_q,
        emp_recovery_q,
        min_gdp_pct,
        gdp_trough_q,
        gdp_recovery_q,
        min_cpi_pct,
        max_cpi_pct,
    }
}

fn step_with_policy(
    engine: &mut SimulationEngine,
    policy: sim_core::PolicyPrimitives,
    sfc_checks: &mut usize,
) -> Result<(Levels, f64, f64), Box<dyn Error>> {
    let rep = engine.step(policy)?;
    check_sfc(engine, sfc_checks)?;
    Ok((
        [(1.0 - rep.unemployment_rate) * 100.0, rep.real_gdp, rep.cpi],
        rep.external_trade.import_price_index,
        rep.effective_lending_rate,
    ))
}

fn enable_taylor_only(engine: &mut SimulationEngine) -> Result<(), String> {
    let mut physics = engine.state.world_physics.clone();
    physics.monetary_policy_rule = MonetaryPolicyRule::Taylor1993;
    engine.set_world_physics(physics)?;
    Ok(())
}

fn mean(vals: &[f64]) -> f64 {
    vals.iter().sum::<f64>() / vals.len().max(1) as f64
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir_arg = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "analysis/calibration/phase_a_verification".into());
    let out_dir = Path::new(&out_dir_arg);
    fs::create_dir_all(out_dir)?;

    let suite = PresetSuite::by_id(SUITE_ID).ok_or("missing reality_policy_candidate suite")?;
    let ablation = AblationConfig::default();

    let hist_2008 = history(HistoricalEvent::FinancialCrisis2008)?;
    let hist_2020 = history(HistoricalEvent::FinancialStress2020)?;
    let shock_2008 = HistoricalEvent::FinancialCrisis2008.shock_path()?;
    let shock_2020 = HistoricalEvent::FinancialStress2020.shock_path()?;

    let mut sfc_checks = 0usize;

    let mut q2008_file = BufWriter::new(File::create(out_dir.join("quarters_2008.csv"))?);
    writeln!(
        q2008_file,
        "seed,track,quarter,emp_change_pp,gdp_change_pct,cpi_change_pct"
    )?;
    let mut q2020_file = BufWriter::new(File::create(out_dir.join("quarters_2020.csv"))?);
    writeln!(
        q2020_file,
        "seed,track,quarter,emp_change_pp,gdp_change_pct,cpi_change_pct"
    )?;
    let mut stag_file = BufWriter::new(File::create(out_dir.join("months_stagflation.csv"))?);
    writeln!(
        stag_file,
        "seed,track,month,emp_diff_pp,gdp_diff_pct,cpi_diff_pct,import_price_diff_pct,lending_rate_pct"
    )?;
    let mut summary_file = BufWriter::new(File::create(out_dir.join("summary.csv"))?);
    writeln!(
        summary_file,
        "experiment,track,seed,min_emp_pp,emp_trough,emp_recovery,min_gdp_pct,gdp_trough,gdp_recovery,min_cpi_pct,max_cpi_pct"
    )?;

    // Historical summary rows
    let base_2008 = quarter(2008, 9) - 1;
    let base_2020 = quarter(2020, 3) - 1;
    let hm_2008 = summarize_quarterly(&hist_2008, base_2008);
    let hm_2020 = summarize_quarterly(&hist_2020, base_2020);
    writeln!(
        summary_file,
        "2008,historical,0,{:.4},{},{},{:.4},{},{},{:.4},{:.4}",
        hm_2008.min_emp_pp,
        hm_2008.emp_trough_q,
        hm_2008.emp_recovery_q,
        hm_2008.min_gdp_pct,
        hm_2008.gdp_trough_q,
        hm_2008.gdp_recovery_q,
        hm_2008.min_cpi_pct,
        hm_2008.max_cpi_pct
    )?;
    writeln!(
        summary_file,
        "2020,historical,0,{:.4},{},{},{:.4},{},{},{:.4},{:.4}",
        hm_2020.min_emp_pp,
        hm_2020.emp_trough_q,
        hm_2020.emp_recovery_q,
        hm_2020.min_gdp_pct,
        hm_2020.gdp_trough_q,
        hm_2020.gdp_recovery_q,
        hm_2020.min_cpi_pct,
        hm_2020.max_cpi_pct
    )?;
    for (i, q) in hist_2008.iter().enumerate() {
        writeln!(
            q2008_file,
            "0,historical,{},{:.6},{:.6},{:.6}",
            quarter_label(base_2008 + i as i32),
            change(q[0], hist_2008[0][0], true),
            change(q[1], hist_2008[0][1], false),
            change(q[2], hist_2008[0][2], false),
        )?;
    }
    for (i, q) in hist_2020.iter().enumerate() {
        writeln!(
            q2020_file,
            "0,historical,{},{:.6},{:.6},{:.6}",
            quarter_label(base_2020 + i as i32),
            change(q[0], hist_2020[0][0], true),
            change(q[1], hist_2020[0][1], false),
            change(q[2], hist_2020[0][2], false),
        )?;
    }

    // Aggregators for markdown report
    let mut agg_2008_frozen = Vec::new();
    let mut agg_2008_rule = Vec::new();
    let mut agg_2020_nfci = Vec::new();
    let mut agg_2020_supply = Vec::new();
    let mut agg_2020_recession = Vec::new();
    let mut agg_stag_frozen = Vec::new();
    let mut agg_stag_taylor = Vec::new();

    for seed in SEEDS {
        let mut warm = SimulationEngine::new(seed, ablation);
        suite.apply_physics(&mut warm)?;
        for _ in 0..WARMUP_MONTHS {
            suite.step(&mut warm)?;
            check_sfc(&warm, &mut sfc_checks)?;
        }

        // --- Experiment 1: 2008 Financial Crisis (Frozen vs Generic Countercyclical Fiscal Stabilizer) ---
        let common_2008 = 3 + ((9 - 1) % 3); // 5 months: 2008-04..2008-08
        let mut opening_2008 = warm.fork();
        let mut base_months_2008 = Vec::new();
        for _ in 0..common_2008 {
            base_months_2008.push(step_levels(&mut opening_2008, &suite, &mut sfc_checks)?.0);
        }
        let baseline_unemp = 1.0 - base_months_2008[0][0] / 100.0;

        let mut frozen_2008 = opening_2008.fork();
        let mut rule_2008 = opening_2008.fork();
        let mut frozen_m = base_months_2008.clone();
        let mut rule_m = base_months_2008.clone();
        for input in &shock_2008 {
            frozen_2008.trigger_intense_financial_panic(input.intensity, 1)?;
            rule_2008.trigger_intense_financial_panic(input.intensity, 1)?;
            frozen_m.push(step_levels(&mut frozen_2008, &suite, &mut sfc_checks)?.0);

            // Generic countercyclical fiscal stabilizer (no crisis dates hardcoded):
            // raises welfare transfer share proportionally when unemployment exceeds baseline by >0.5pp.
            let prev_unemp = 1.0 - rule_m.last().unwrap()[0] / 100.0;
            let excess_unemp = (prev_unemp - baseline_unemp - 0.005).max(0.0);
            let mut adaptive_policy = suite.policy.clone();
            adaptive_policy.welfare_transfer_share =
                (adaptive_policy.welfare_transfer_share + 1.5 * excess_unemp).clamp(0.0, 0.18);
            rule_m.push(step_with_policy(&mut rule_2008, adaptive_policy, &mut sfc_checks)?.0);
        }
        for (track_name, months, bucket) in [
            ("frozen_policy", &frozen_m, &mut agg_2008_frozen),
            ("countercyclical_fiscal", &rule_m, &mut agg_2008_rule),
        ] {
            let q = quarterly_levels(months);
            let m = summarize_quarterly(&q, base_2008);
            writeln!(
                summary_file,
                "2008,{track_name},{seed},{:.4},{},{},{:.4},{},{},{:.4},{:.4}",
                m.min_emp_pp,
                m.emp_trough_q,
                m.emp_recovery_q,
                m.min_gdp_pct,
                m.gdp_trough_q,
                m.gdp_recovery_q,
                m.min_cpi_pct,
                m.max_cpi_pct
            )?;
            for (i, row) in q.iter().enumerate() {
                writeln!(
                    q2008_file,
                    "{seed},{track_name},{},{:.6},{:.6},{:.6}",
                    quarter_label(base_2008 + i as i32),
                    change(row[0], q[0][0], true),
                    change(row[1], q[0][1], false),
                    change(row[2], q[0][2], false),
                )?;
            }
            bucket.push(m);
        }

        // --- Experiment 2: 2020 Holdout Mechanism Decomposition ---
        let common_2020 = 3 + ((3 - 1) % 3); // 5 months: 2019-10..2020-02
        let mut opening_2020 = warm.fork();
        let mut base_months_2020 = Vec::new();
        for _ in 0..common_2020 {
            base_months_2020.push(step_levels(&mut opening_2020, &suite, &mut sfc_checks)?.0);
        }

        let mut nfci_2020 = opening_2020.fork();
        let mut supply_2020 = opening_2020.fork();
        let mut rec_2020 = opening_2020.fork();
        supply_2020.trigger_shock_with_recovery(ExogenousShock::GlobalSupplyChainShock, 3);
        rec_2020.trigger_shock_with_recovery(ExogenousShock::GlobalRecession, 3);

        let mut nfci_m = base_months_2020.clone();
        let mut supply_m = base_months_2020.clone();
        let mut rec_m = base_months_2020.clone();
        for input in &shock_2020 {
            nfci_2020.trigger_intense_financial_panic(input.intensity, 1)?;
            nfci_m.push(step_levels(&mut nfci_2020, &suite, &mut sfc_checks)?.0);
            supply_m.push(step_levels(&mut supply_2020, &suite, &mut sfc_checks)?.0);
            rec_m.push(step_levels(&mut rec_2020, &suite, &mut sfc_checks)?.0);
        }
        for (track_name, months, bucket) in [
            ("nfci_only", &nfci_m, &mut agg_2020_nfci),
            ("supply_chain_3m", &supply_m, &mut agg_2020_supply),
            ("global_recession_3m", &rec_m, &mut agg_2020_recession),
        ] {
            let q = quarterly_levels(months);
            let m = summarize_quarterly(&q, base_2020);
            writeln!(
                summary_file,
                "2020,{track_name},{seed},{:.4},{},{},{:.4},{},{},{:.4},{:.4}",
                m.min_emp_pp,
                m.emp_trough_q,
                m.emp_recovery_q,
                m.min_gdp_pct,
                m.gdp_trough_q,
                m.gdp_recovery_q,
                m.min_cpi_pct,
                m.max_cpi_pct
            )?;
            for (i, row) in q.iter().enumerate() {
                writeln!(
                    q2020_file,
                    "{seed},{track_name},{},{:.6},{:.6},{:.6}",
                    quarter_label(base_2020 + i as i32),
                    change(row[0], q[0][0], true),
                    change(row[1], q[0][1], false),
                    change(row[2], q[0][2], false),
                )?;
            }
            bucket.push(m);
        }

        // --- Experiment 3: 1970s-style Energy Embargo Stagflation (12m + 4m taper, 36m window) ---
        let mut ctrl = warm.fork();
        let mut stag_frozen = warm.fork();
        let mut stag_taylor = warm.fork();
        enable_taylor_only(&mut stag_taylor)?;
        stag_frozen.trigger_shock_with_recovery(ExogenousShock::EnergyEmbargo, 12);
        stag_taylor.trigger_shock_with_recovery(ExogenousShock::EnergyEmbargo, 12);

        let mut sf = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64); // (min_emp_pp, min_gdp_pct, max_cpi_pct, max_imp_pct, max_rate_pct)
        let mut st = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);

        for month in 1..=36 {
            let (cl, c_imp, _) = step_levels(&mut ctrl, &suite, &mut sfc_checks)?;
            let (fl, f_imp, f_rate) = step_levels(&mut stag_frozen, &suite, &mut sfc_checks)?;
            let (tl, t_imp, t_rate) = step_levels(&mut stag_taylor, &suite, &mut sfc_checks)?;

            for (track_name, lv, imp, rate, acc) in [
                ("frozen_policy", fl, f_imp, f_rate, &mut sf),
                ("taylor_hawk", tl, t_imp, t_rate, &mut st),
            ] {
                let emp_diff = lv[0] - cl[0];
                let gdp_diff = 100.0 * (lv[1] / cl[1] - 1.0);
                let cpi_diff = 100.0 * (lv[2] / cl[2] - 1.0);
                let imp_diff = 100.0 * (imp / c_imp - 1.0);
                let rate_pct = rate * 100.0;
                acc.0 = acc.0.min(emp_diff);
                acc.1 = acc.1.min(gdp_diff);
                acc.2 = acc.2.max(cpi_diff);
                acc.3 = acc.3.max(imp_diff);
                acc.4 = acc.4.max(rate_pct);
                writeln!(
                    stag_file,
                    "{seed},{track_name},{month},{emp_diff:.6},{gdp_diff:.6},{cpi_diff:.6},{imp_diff:.6},{rate_pct:.6}"
                )?;
            }
        }
        agg_stag_frozen.push(sf);
        agg_stag_taylor.push(st);
        for (track_name, acc) in [("frozen_policy", sf), ("taylor_hawk", st)] {
            writeln!(
                summary_file,
                "stagflation_12m,{track_name},{seed},{:.4},m1..36,n/a,{:.4},m1..36,n/a,0.0000,{:.4}",
                acc.0, acc.1, acc.2
            )?;
        }
    }

    q2008_file.flush()?;
    q2020_file.flush()?;
    stag_file.flush()?;
    summary_file.flush()?;

    // Write concise, human-readable Markdown report
    let mut report = String::new();
    report.push_str("# Phase A 历史数据情景推演与滞胀机制验证报告\n\n");
    report.push_str(&format!(
        "- **冻结套件**：`{SUITE_ID}`（全场景零参数重调）\n- **种子集**：`{SEEDS:?}`（每种子预热 `{WARMUP_MONTHS}` 月）\n- **严格 `i128` SFC 账本校验**：共 **{sfc_checks}** 次，最大绝对残差 **`0`**\n\n"
    ));

    report.push_str("## 1. 2008 年金融危机（样本内机制验证：仅输入滞后芝加哥联储 NFCI）\n\n");
    report.push_str("| 轨道 | 就业最大降幅 (pp) | 就业触底 / 恢复 | 实际 GDP 最大降幅 (%) | GDP 触底 / 恢复 | CPI 最低 (%) |\n");
    report.push_str("| --- | ---: | --- | ---: | --- | ---: |\n");
    report.push_str(&format!(
        "| **历史真实 (BEA/BLS)** | {:.2} | {} / {} | {:.2} | {} / {} | {:.2} |\n",
        hm_2008.min_emp_pp,
        hm_2008.emp_trough_q,
        hm_2008.emp_recovery_q,
        hm_2008.min_gdp_pct,
        hm_2008.gdp_trough_q,
        hm_2008.gdp_recovery_q,
        hm_2008.min_cpi_pct
    ));
    for (label, rows) in [
        ("模型：冻结政策 (3种子均值)", &agg_2008_frozen),
        ("模型：通用反周期财政稳定器 (3种子均值)", &agg_2008_rule),
    ] {
        let emps: Vec<f64> = rows.iter().map(|r| r.min_emp_pp).collect();
        let gdps: Vec<f64> = rows.iter().map(|r| r.min_gdp_pct).collect();
        let cpis: Vec<f64> = rows.iter().map(|r| r.min_cpi_pct).collect();
        report.push_str(&format!(
            "| {label} | {:.2} | {} / {} | {:.2} | {} / {} | {:.2} |\n",
            mean(&emps),
            rows[2].emp_trough_q,
            rows[2].emp_recovery_q,
            mean(&gdps),
            rows[2].gdp_trough_q,
            rows[2].gdp_recovery_q,
            mean(&cpis)
        ));
    }

    report.push_str("\n## 2. 2020 年留出事件（反过拟合机制分解：零参数重调）\n\n");
    report.push_str("| 轨道 | 就业最大降幅 (pp) | 就业触底 | 实际 GDP 最大降幅 (%) | GDP 触底 | CPI 最低 / 最高 (%) |\n");
    report.push_str("| --- | ---: | --- | ---: | --- | --- |\n");
    report.push_str(&format!(
        "| **历史真实 (BEA/BLS)** | {:.2} | {} | {:.2} | {} | {:.2} / {:.2} |\n",
        hm_2020.min_emp_pp,
        hm_2020.emp_trough_q,
        hm_2020.min_gdp_pct,
        hm_2020.gdp_trough_q,
        hm_2020.min_cpi_pct,
        hm_2020.max_cpi_pct
    ));
    for (label, rows) in [
        ("模型：仅滞后 NFCI 金融冲击 (独立金融通道)", &agg_2020_nfci),
        ("模型：3 个月全球供应链中断 (独立物理断链通道)", &agg_2020_supply),
        ("模型：3 个月全球需求衰退 (独立外需通道)", &agg_2020_recession),
    ] {
        let emps: Vec<f64> = rows.iter().map(|r| r.min_emp_pp).collect();
        let gdps: Vec<f64> = rows.iter().map(|r| r.min_gdp_pct).collect();
        let cpi_min: Vec<f64> = rows.iter().map(|r| r.min_cpi_pct).collect();
        let cpi_max: Vec<f64> = rows.iter().map(|r| r.max_cpi_pct).collect();
        report.push_str(&format!(
            "| {label} | {:.2} | {} | {:.2} | {} | {:.2} / {:.2} |\n",
            mean(&emps),
            rows[2].emp_trough_q,
            mean(&gdps),
            rows[2].gdp_trough_q,
            mean(&cpi_min),
            mean(&cpi_max)
        ));
    }

    report.push_str("\n## 3. 1970s 风格化能源滞胀机制验证（12 个月能源禁运 + 4 个月渐退）\n\n");
    report.push_str("| 轨道 | 就业最大降幅 (pp) | 实际 GDP 最大降幅 (%) | CPI 峰值涨幅 (%) | 进口价格峰值涨幅 (%) | 贷款利率峰值 (%) |\n");
    report.push_str("| --- | ---: | ---: | ---: | ---: | ---: |\n");
    for (label, rows) in [
        ("模型：冻结政策 (3种子均值)", &agg_stag_frozen),
        ("模型：Taylor1993 鹰派利率规则 (3种子均值)", &agg_stag_taylor),
    ] {
        let e: Vec<f64> = rows.iter().map(|r| r.0).collect();
        let g: Vec<f64> = rows.iter().map(|r| r.1).collect();
        let c: Vec<f64> = rows.iter().map(|r| r.2).collect();
        let i: Vec<f64> = rows.iter().map(|r| r.3).collect();
        let r: Vec<f64> = rows.iter().map(|r| r.4).collect();
        report.push_str(&format!(
            "| {label} | {:.2} | {:.2} | +{:.2} | +{:.2} | {:.2} |\n",
            mean(&e),
            mean(&g),
            mean(&c),
            mean(&i),
            mean(&r)
        ));
    }

    report.push_str("\n## 复现命令\n\n```powershell\ncargo run --release --locked --offline -p sim-core --example phase_a_verification\n```\n");
    fs::write(out_dir.join("REPORT.md"), &report)?;

    println!("{report}");
    Ok(())
}
