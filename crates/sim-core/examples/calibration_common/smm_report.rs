use crate::calibration_common::data::{Empirical, Targets};
use crate::calibration_common::{DATA_WINDOWS, MOMENTS, Quarter, avg};
use crate::simulation::{BURN_IN, PARAMETERS, SAMPLE, SEED, MODEL_WINDOWS};
use crate::{Candidate, Draw, Profile, RANDOM_DRAWS, SEARCH_SEED};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

pub struct ModelSummaries;

pub fn summarize(_: &Candidate, _: &Candidate) -> ModelSummaries { ModelSummaries }

fn mean(data: &[Quarter], f: fn(&Quarter) -> f64) -> f64 {
    avg(data.iter().map(f))
}

fn unemployment_ar1(data: &[Quarter]) -> f64 {
    let pairs = data.windows(2).map(|w| (w[0].unemployment, w[1].unemployment)).collect::<Vec<_>>();
    let xbar = avg(pairs.iter().map(|p| p.0));
    let ybar = avg(pairs.iter().map(|p| p.1));
    let covariance = avg(pairs.iter().map(|p| (p.0 - xbar) * (p.1 - ybar)));
    let variance = avg(pairs.iter().map(|p| (p.0 - xbar).powi(2)));
    covariance / variance
}

fn diagnostic_means(data: &[Quarter]) -> (f64, f64, f64) {
    (
        mean(data, |q| q.labor_share),
        mean(data, |q| q.profit_share),
        unemployment_ar1(data),
    )
}

pub(crate) fn write(
    path: &Path,
    targets: &[Targets; 2],
    empirical: &Empirical,
    baseline: &Candidate,
    best: &Candidate,
    draws: &[Draw],
    profiles: &[Profile],
    _: &ModelSummaries,
    elapsed: f64,
    historical: bool,
) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    let successes = draws.iter().filter(|draw| draw.fit_loss.is_some()).count();
    let failures = draws.len() - successes;
    let completed_months = draws.iter().map(|draw| draw.ticks_completed).sum::<usize>();
    let full_evaluations = draws
        .iter()
        .filter(|draw| draw.ticks_completed == BURN_IN + SAMPLE)
        .count();
    let measured_evaluation_seconds = draws.iter().map(|draw| draw.seconds).sum::<f64>();
    let all_fit = targets[0].deviations(&best.simulation.moments[0]).iter().all(|z| z.abs() <= 4.0);
    let all_holdout = targets[1].deviations(&best.simulation.moments[1]).iter().all(|z| z.abs() <= 4.0);
    let title = if historical { "SMM3 原工资样本口径" } else { "固定六百月的矩匹配搜索（工资样本对齐）" };
    writeln!(out, "# {title}\n")?;
    writeln!(out, "## 预登记口径与运行\n")?;
    writeln!(out, "冻结输入为 `analysis/calibration/data/raw/fred_*.csv` 中已有的 FRED 文件，不重新下载或改变 vintage。估计使用 `PhysicsPreset::Legacy`、CreditDemandAnchor On、seed {SEED}、default policy/ablation；每次评估先烧入 {BURN_IN} 月，再采样 {SAMPLE} 月。月度模拟观测按现有时间对齐聚成 120 个季度：样本模型季度 1–80 与 1990Q1–2009Q4 拟合期比较，模型季度 81–120 与 2010Q1–2019Q4 留出期比较。模型每 tick 检查 `net_financial_assets_raw() == 0_i128`。\n")?;
    let wage_support = if historical {
        "原口径的工资斜率使用 32 个 FRED 拟合季度和全部 80 个模拟拟合季度。"
    } else {
        "工资同比回归要求当季和四季前均有 ECI 数据。数据与模拟使用相同季度，拟合期仅取 2002Q1–2009Q4（32 季），留出期取 2010Q1–2019Q4（40 季）。留出期初的同比基数可取拟合期末。"
    };
    writeln!(out, "{wage_support}\n")?;
    writeln!(out, "预登记的 7 个加权矩为：`{}`。目标来自现有 W209RC1、A041RC1、GDI、GPDI、GDP、QUSPAM770A、TCU、UNRATE、ECIALLCIV、CP 原始 CSV；窗口与矩的 SE 写在同目录 `targets.csv`。权重固定为各窗口 Bartlett/Newey–West HAC 标准误平方的倒数（滞后 4 季），即对角加权平方距离；没有用矩间协方差重加权。基线、随机搜索（seed {SEARCH_SEED}，{RANDOM_DRAWS} 个 ChaCha8 均匀抽样）、三轮坐标搜索及 profile 扰动的所有已完成 scored draws 都参与全局最小值选择。Profile 本身不改变拟合目标或权重。每次评估都运行完整固定 {BURN_IN}+{SAMPLE}={}; 实际耗时仅作诊断，不会取消或截断评估。\n", MOMENTS.join("`, `"), BURN_IN + SAMPLE)?;
    writeln!(out, "**预登记通过规则**：拟合与留出窗口的每个加权矩均须满足 `|model − data| / HAC_SE ≤ 4`，且所有引擎账本检查为精确零；仅全部满足才称“矩匹配通过”。超出门槛只报告失败/方向性，不删矩、不调权重、不以诊断指标替代目标。\n")?;

    writeln!(out, "## 目标矩结果\n")?;
    writeln!(out, "| 窗口 | 矩 | 数据值 | HAC SE | N | 基线 | 基线 z | 候选 | 候选 z | 4SE |\n|---|---|---:|---:|---:|---:|---:|---:|---:|---|")?;
    for (window_index, (window, _)) in DATA_WINDOWS.iter().enumerate() {
        let baseline_z = targets[window_index].deviations(&baseline.simulation.moments[window_index]);
        let best_z = targets[window_index].deviations(&best.simulation.moments[window_index]);
        for (i, moment) in MOMENTS.iter().enumerate() {
            writeln!(out, "| {window} | `{moment}` | {:.9} | {:.9} | {} | {:.9} | {:+.3} | {:.9} | {:+.3} | {} |",
                targets[window_index].values[i], targets[window_index].errors[i], targets[window_index].observations[i],
                baseline.simulation.moments[window_index][i], baseline_z[i], best.simulation.moments[window_index][i], best_z[i],
                if best_z[i].abs() <= 4.0 { "通过" } else { "失败" })?;
        }
        writeln!(out, "| {window} | **窗口目标函数** |  |  |  | {:.6} |  | {:.6} |  |  |",
            targets[window_index].objective(&baseline.simulation.moments[window_index]),
            targets[window_index].objective(&best.simulation.moments[window_index]))?;
    }
    writeln!(out, "\n拟合窗口所有矩 4SE：**{}**；留出窗口所有矩 4SE：**{}**；全部 exact SFC tick residual：搜索成功评估均为 0（{} 次成功评估，共 {} 次 tick 检查）。总评估 {}，成功 {}，失败 {}；profile 周边评估 {}；耗时 {:.3}s。结论：**{}**。\n",
        if all_fit { "通过" } else { "失败" }, if all_holdout { "通过" } else { "失败" }, successes, successes * (BURN_IN + SAMPLE), draws.len(), successes, failures, profiles.len() * 2, elapsed,
        if all_fit && all_holdout && failures == 0 { "矩匹配通过" } else { "未通过预登记矩匹配门槛；结果仅供方向/诊断解释" })?;
    writeln!(out, "\nEvaluation integrity: {full_evaluations}/{} evaluations completed all {} months; {completed_months} total completed monthly steps. `seconds` is diagnostic timing only; no elapsed-time cutoff or time-based censoring is used. Sum of measured evaluation durations: {measured_evaluation_seconds:.3}s. Failed rows, if any, record the actual failure tick and reason in `draws.csv`.\n", draws.len(), BURN_IN + SAMPLE)?;

    writeln!(out, "## 最小目标候选\n")?;
    writeln!(out, "| 评估 ID | 阶段 | 拟合目标 | 轨迹指纹 | 参数 |\n|---:|---|---:|---|---|")?;
    writeln!(out, "| {} | {} | {:.12} | `{:016x}` | {} |", best.id, best.phase, best.loss, best.simulation.trajectory_hash,
        PARAMETERS.iter().enumerate().map(|(i, (name, _, _))| format!("`{name}={:.8}`", best.values[i])).collect::<Vec<_>>().join(", "))?;
    writeln!(out, "\n最小候选是所有成功评估行中 `fit_objective` 的全局最小值，不以报告先前选择或局部 profile 标签优先。基线指纹 `{:016x}`；候选指纹 `{:016x}`。\n",
        baseline.simulation.trajectory_hash, best.simulation.trajectory_hash)?;

    writeln!(out, "## 未加权诊断（不进入目标函数）\n")?;
    writeln!(out, "| 窗口 | 数据劳工份额（诊断） | 模型劳工份额（诊断） | 数据净企业利润/GDP（诊断） | 模型营业盈余/GDP（诊断） | 数据失业 AR(1)（诊断） | 模型失业 AR(1)（诊断） |\n|---|---:|---:|---:|---:|---:|---:|")?;
    for (i, (window, range)) in DATA_WINDOWS.iter().enumerate() {
        let (data_labor, data_profit, data_ar1) = diagnostic_means(&empirical.quarters[range.clone()]);
        let model_range = MODEL_WINDOWS[i].clone();
        let (model_labor, model_profit, model_ar1) = diagnostic_means(&best.simulation.quarters[model_range]);
        writeln!(out, "| {window} | {:.6} | {:.6} | {:.6} | {:.6} | {:.6} | {:.6} |", data_labor, model_labor, data_profit, model_profit, data_ar1, model_ar1)?;
    }
    writeln!(out, "\n数据劳动份额定义为 `W209RC1/(GDI−A041RC1)`；被评分的 `gross_capital_share_mean` 在数据和模型两侧分别严格由 `1−labor_share` 与 `1−marxian.wage_share` 得到，两个互补份额不重复计分。`profit_gdp_mean` 不再参与目标函数：`CP/GDP` 是净企业利润口径，而引擎利润代理是总营业盈余，定义不一致，故仅列作诊断。失业 AR(1) 也仅诊断；本轮评分失业水平均值与样本标准差。\n")?;
    writeln!(out, "## 来源与边界\n")?;
    writeln!(out, "原始序列均沿用此前冻结的本地 CSV；时间/单位/口径说明见 `docs/calibration-report.md` 与 `analysis/MANIFEST.md`。矩间目标拟合不构成因果识别、结构参数置信区间或跨预设外推；profile 是局部诊断。单路径、有限窗口、参数边界命中和矩间替代都限制识别。\n")?;
    out.flush()
}
