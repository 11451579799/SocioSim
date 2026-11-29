use crate::calibration_common::data::{Empirical, Targets};
use crate::calibration_common::{
    COMPANION_COUNT, DATA_WINDOWS, FIT, MOMENTS, Quarter, avg, companion, estimates, mean_min_max,
    score_correlation,
};
use crate::simulation::{BURN_IN, PARAMETERS, SAMPLE, SEED, WINDOW};
use crate::{
    COORDINATE_FRACTIONS, Candidate, Draw, PROFILE_FRACTION, Profile, RANDOM_DRAWS, SEARCH_SEED,
};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

pub(crate) struct ModelSummaries {
    pub companion: [[f64; COMPANION_COUNT]; 2],
    pub halves: [[f64; 4]; MOMENTS.len()],
}

pub(crate) fn summarize(baseline: &Candidate, best: &Candidate) -> ModelSummaries {
    let midpoint = (WINDOW.start + WINDOW.end) / 2;
    let baseline = &baseline.simulation.quarters;
    let best = &best.simulation.quarters;
    let windows = [
        estimates(baseline, WINDOW.start..midpoint),
        estimates(baseline, midpoint..WINDOW.end),
        estimates(best, WINDOW.start..midpoint),
        estimates(best, midpoint..WINDOW.end),
    ];
    ModelSummaries {
        companion: [baseline, best]
            .map(|quarters| companion(quarters, WINDOW).map(|(_, value)| value)),
        halves: std::array::from_fn(|i| {
            windows.each_ref().map(|stats| {
                stats[i]
                    .as_ref()
                    .map_or(f64::NAN, |estimate| estimate.value)
            })
        }),
    }
}

pub(crate) fn write(
    path: &Path,
    targets: &[Targets; 2],
    empirical: &Empirical,
    baseline: &Candidate,
    best: &Candidate,
    draws: &[Draw],
    profiles: &[Profile],
    model: &ModelSummaries,
    elapsed: f64,
) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    let data = &empirical.quarters;
    let (labor_mean, labor_min, labor_max) = mean_min_max(data.iter().map(|q| q.labor_share));
    let (lead_mean, lead_min, lead_max) = mean_min_max(empirical.first_month_labor.iter().copied());

    writeln!(out, "# W1 simulated moment matching\n")?;
    writeln!(out, "## Search and data\n")?;
    writeln!(
        out,
        "The calibration uses `PhysicsPreset::Legacy`, CreditDemandAnchor On, default policy/ablations, simulation seed {SEED}, {BURN_IN} burn-in months and {SAMPLE} sampling months (120 quarters). The preset uses wage indexation 0.25, external finance elasticity 0.9, task reinstatement feedback 0.005 and real-wage norm adjustment 0.02. The four quarters immediately before sampling supply lag context for the wage growth rate. Both empirical windows evaluate the same model moments from all 120 sampling quarters. Selection uses the fit window alone. The holdout is a stationary-moment comparison across a separate historical window.\n"
    )?;
    writeln!(
        out,
        "Search seed {SEARCH_SEED} generates {RANDOM_DRAWS} uniform draws using ChaCha8. Three coordinate rounds use fractional steps of {COORDINATE_FRACTIONS:?} of each parameter range. The sensitivity runs perturb one parameter at a time by up to {:.0}% of its search range. Profile results are diagnostic.\n",
        PROFILE_FRACTION * 100.0
    )?;
    writeln!(
        out,
        "The frozen local FRED inputs and their hashes are recorded in [the calibration report](../../../docs/calibration-report.md). All levels are fractions. Full-window empirical labor share was {:.2}% on average and ranged from {:.2}% to {:.2}%. First-month pairing gives the reference benchmark of {:.2}% ({:.2}% to {:.2}%). Labor compensation and proprietors' income in the frozen inputs are monthly annual rates; the primary quarterly target averages each flow over the three months before forming a ratio with quarterly GDI. Monthly TCU and UNRATE also require all three months. The ECI level starts at 2001Q1 and first usable YoY growth is 2002Q1.\n",
        100.0 * labor_mean,
        100.0 * labor_min,
        100.0 * labor_max,
        100.0 * lead_mean,
        100.0 * lead_min,
        100.0 * lead_max,
    )?;
    writeln!(
        out,
        "The unemployment AR(1) is OLS with an intercept and both quarters in the window. The nominal wage regression uses an intercept and one-quarter-lagged unemployment. Subtracting a fixed unemployment reference from the predictor leaves the slope unchanged. YoY growth is `index[t] / index[t−4] − 1`. The holdout wage regression uses observed pre-holdout quarters for lags. Mean HAC scores are centered observations. Regression scores are `centered_x × residual / Var(x)`. The Bartlett kernel uses lag four. All fourteen empirical HAC SE are available. The diagonal objective sums `((model − data) / SE)^2`. The score correlations below are diagnostic and the objective uses the diagonal weights.\n"
    )?;

    writeln!(out, "### Data and model proxies\n")?;
    writeln!(
        out,
        "| Moment | Empirical series | Model observable |\n|---|---|---|"
    )?;
    writeln!(
        out,
        "| Labor share | `W209RC1/(GDI−A041RC1)`, employee compensation net of proprietors’ income in the denominator | GDP-weighted model wage share within each quarter. This is a wage bill including administrative wages over model GDP, using the engine’s reported share. Coverage differs for employer benefits and proprietors. |"
    )?;
    writeln!(
        out,
        "| Investment/GDP | `GPDI/GDP`, including fixed investment and inventory investment | Quarterly sum of `gross_investment_rate × opening replacement capital × opening CPI` over quarterly nominal GDP. CPI gives an explicit nominal valuation of modeled replacement capital formation. Coverage excludes BEA inventory investment and uses household CPI as a price proxy. The engine’s gross investment flow is signed. |"
    )?;
    writeln!(
        out,
        "| Credit/GDP | `QUSPAM770A`, BIS percentage divided by 100 | Quarter-end model bank loans divided by the actual trailing 12 monthly nominal GDP flows. The BIS series includes household, non-profit and non-financial corporate credit from all lenders. The model mostly lends to firms through its banking sector. |"
    )?;
    writeln!(
        out,
        "| Capacity utilization | Quarterly average of monthly Fed `TCU` | Quarterly average of the reported utilization, an arithmetic mean over the model's 12 production sectors. Fed coverage is industrial production. |"
    )?;
    writeln!(
        out,
        "| Unemployment AR(1) | Quarterly average of monthly CPS `UNRATE` | Quarterly average of the model's unemployment measure with its internal labor force and production/administrative employment. |"
    )?;
    writeln!(
        out,
        "| Wage-growth slope | `ECIALLCIV`, all civilian total compensation | Quarterly average nominal model wage, with the same nominal YoY growth regression. The frozen inputs omit the protocol's separate price series, so both slopes omit the lagged inflation control. ECI coverage differs from private wages and salaries and the model wage. |"
    )?;
    writeln!(
        out,
        "| Profit/GDP | `CP/GDP`, corporate profits after tax without IVA/CCAdj | Sum of monthly operating surplus divided by summed nominal GDP. Operating surplus is reconstructed from `surplus_value_rate × employed_labor × nominal_wage`, with small differences from rounding of the engine’s wage bill. Model surplus deducts inputs, wages, depreciation and product taxes, and is measured before interest and corporate income tax. GDP is the agreed proxy denominator because the protocol's private nonresidential current-cost capital stock is unavailable in the frozen files. |\n"
    )?;

    writeln!(out, "## Weighted objective moments\n")?;
    for ((label, _), target) in DATA_WINDOWS.into_iter().zip(targets) {
        let base_z = target.deviations(&baseline.simulation.moments);
        let best_z = target.deviations(&best.simulation.moments);
        let base_q = target.objective(&baseline.simulation.moments);
        let best_q = target.objective(&best.simulation.moments);
        writeln!(
            out,
            "### {label}\n\nObjective {:.4} → {:.4} ({:+.2}%).\n",
            base_q,
            best_q,
            100.0 * (best_q / base_q - 1.0)
        )?;
        writeln!(
            out,
            "| Moment | Data | HAC SE | Observations | Baseline | Baseline z | Best | Best z |\n|---|---:|---:|---:|---:|---:|---:|---:|"
        )?;
        for (i, name) in MOMENTS.into_iter().enumerate() {
            writeln!(
                out,
                "| {name} | {:.6} | {:.6} | {} | {:.6} | {:+.2} | {:.6} | {:+.2} |",
                target.values[i],
                target.errors[i],
                target.observations[i],
                baseline.simulation.moments[i],
                base_z[i],
                best.simulation.moments[i],
                best_z[i]
            )?;
        }
        writeln!(out)?;
    }

    writeln!(out, "## Unweighted companion summaries\n")?;
    writeln!(
        out,
        "GDP growth is the within-window change in log nominal GDP. Annual labor shares are averages of four consecutive quarterly shares. Quarterly investment/GDP log changes require positive ratios in adjacent quarters. The companion employment rate is the complement of the reported unemployment measure.\n"
    )?;
    writeln!(
        out,
        "| Moment | Data fit | Data holdout | Baseline model | Best model |\n|---|---:|---:|---:|---:|"
    )?;
    let data_fit = companion(data, DATA_WINDOWS[0].1.clone());
    let data_holdout = companion(data, DATA_WINDOWS[1].1.clone());
    for (i, (name, fit)) in data_fit.into_iter().enumerate() {
        writeln!(
            out,
            "| {name} | {} | {} | {} | {} |",
            fmt(fit, 6),
            fmt(data_holdout[i].1, 6),
            fmt(model.companion[0][i], 6),
            fmt(model.companion[1][i], 6)
        )?;
    }

    writeln!(out, "\n### Simulation window stability\n")?;
    writeln!(
        out,
        "These diagnostics split the same 120 sampling quarters into two 60-quarter blocks. Values from the full sampling period enter the objective.\n"
    )?;
    writeln!(
        out,
        "| Moment | Baseline first half | Baseline second half | Best first half | Best second half |\n|---|---:|---:|---:|---:|"
    )?;
    for (i, name) in MOMENTS.into_iter().enumerate() {
        let columns = model.halves[i];
        writeln!(
            out,
            "| {name} | {} | {} | {} | {} |",
            fmt(columns[0], 6),
            fmt(columns[1], 6),
            fmt(columns[2], 6),
            fmt(columns[3], 6)
        )?;
    }

    write_search(&mut out, baseline, best, draws, profiles, elapsed)?;
    write_sensitivity(&mut out, data, profiles)?;
    out.flush()
}

fn write_search(
    out: &mut impl Write,
    baseline: &Candidate,
    best: &Candidate,
    draws: &[Draw],
    profiles: &[Profile],
    elapsed: f64,
) -> io::Result<()> {
    let mut durations = draws.iter().map(|draw| draw.seconds).collect::<Vec<_>>();
    durations.sort_by(f64::total_cmp);
    let valid = draws.iter().filter(|draw| draw.fit_loss.is_some()).count();
    let near = draws
        .iter()
        .filter(|draw| {
            !draw.phase.starts_with("profile_")
                && draw.fit_loss.is_some_and(|value| value <= 1.01 * best.loss)
        })
        .collect::<Vec<_>>();
    writeln!(out, "\n## Search result and timing\n")?;
    writeln!(
        out,
        "The baseline is draw #{}, trajectory fingerprint `{:016x}`. The selected point is draw #{}, trajectory fingerprint `{:016x}`. Each successful draw passed {BURN_IN} burn-in and {SAMPLE} sampled monthly exact ledger checks. Its residual was zero at every check. A fingerprint uses FNV-1a over little-endian bytes of the tick, audited observables in source order, and exact ledger residual at every step. The search records failures with a tick and reason in `draws.csv`. It flags nonfinite or invalid nonpositive GDP, replacement capital, CPI or wage and undefined objective slopes. Existing engine bounds remain in effect.\n",
        baseline.id, baseline.simulation.trajectory_hash, best.id, best.simulation.trajectory_hash
    )?;
    writeln!(
        out,
        "Evaluations {}/{}, of which {} succeeded and {} failed. Total wall time {:.3} s. Per-evaluation wall time averaged {:.4} s, with median {:.4} s, p95 {:.4} s and maximum {:.4} s. The evaluation deadline is checked between monthly ticks.\n",
        draws.len(),
        1 + RANDOM_DRAWS + 2 * PARAMETERS.len() * (COORDINATE_FRACTIONS.len() + 1),
        valid,
        draws.len() - valid,
        elapsed,
        avg(durations.iter().copied()),
        durations[durations.len() / 2],
        durations[(durations.len() as f64 * 0.95).ceil() as usize - 1],
        durations[durations.len() - 1]
    )?;
    writeln!(
        out,
        "{} search points were within 1% of the selected fit loss. The ranges are descriptive and reflect the finite search. The boundary count uses exact endpoint hits across all evaluations. Local trial cells show `parameter / fit loss`. Missing cells indicate a search bound or failed local run.\n",
        near.len()
    )?;
    writeln!(
        out,
        "| Parameter | Search bounds | Baseline | Selected search point | Within 1% sampled range | Boundary hits | Local − trial | Local + trial |\n|---|---|---:|---:|---|---:|---|---|"
    )?;
    for (i, (name, low, high)) in PARAMETERS.into_iter().enumerate() {
        let min = near
            .iter()
            .map(|draw| draw.values[i])
            .fold(f64::INFINITY, f64::min);
        let max = near
            .iter()
            .map(|draw| draw.values[i])
            .fold(f64::NEG_INFINITY, f64::max);
        let boundaries = draws
            .iter()
            .filter(|draw| [low, high].contains(&draw.values[i]))
            .count();
        let trial = |point: Option<(f64, f64)>| {
            point.map_or_else(
                || "—".to_owned(),
                |(value, loss)| format!("{value:.6} / {loss:.3}"),
            )
        };
        writeln!(
            out,
            "| `{name}` | [{low:.3}, {high:.3}] | {:.6} | {:.6} | [{min:.6}, {max:.6}] | {boundaries} | {} | {} |",
            baseline.values[i],
            best.values[i],
            trial(profiles[i].lower),
            trial(profiles[i].upper)
        )?;
    }
    if let Some(loss) = draws
        .iter()
        .filter(|draw| draw.phase.starts_with("profile_"))
        .filter_map(|draw| draw.fit_loss)
        .min_by(f64::total_cmp)
    {
        writeln!(
            out,
            "\nThe lowest diagnostic profile loss was {loss:.4}. The selected point uses the random and coordinate search stages."
        )?;
    }
    Ok(())
}

fn write_sensitivity(
    out: &mut impl Write,
    data: &[Quarter],
    profiles: &[Profile],
) -> io::Result<()> {
    writeln!(out, "\n## Local diagnostics\n")?;
    writeln!(
        out,
        "The finite-difference Jacobian divides moment changes by fit HAC SE and parameter moves by their search-range widths. At a bound or failed perturbation, the available trial and selected point give a one-sided difference. Reported singular values diagnose local sensitivity in these normalized units. This fit has seven weighted moments and eight parameters, so the Jacobian has at least one null direction even at maximum row rank. Local trials are along coordinate axes. The fit defines no structural parameter standard errors or confidence regions.\n"
    )?;
    if profiles
        .iter()
        .all(|profile| profile.deviations_per_range.is_some())
    {
        let jacobian = faer::Mat::from_fn(MOMENTS.len(), PARAMETERS.len(), |row, col| {
            profiles[col]
                .deviations_per_range
                .expect("checked complete Jacobian")[row]
        });
        match jacobian.singular_values() {
            Ok(singular) => {
                let cutoff = singular[0] * 1e-6;
                let rank = singular.iter().filter(|&&value| value > cutoff).count();
                let displayed = singular
                    .iter()
                    .map(|&value| format!("{value:.5e}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    out,
                    "Numerical rank {rank} at a relative cutoff of `1e−6`. Singular values {displayed}.\n"
                )?;
            }
            Err(_) => writeln!(out, "The local Jacobian SVD failed. Rank is unavailable.\n")?,
        }
    } else {
        writeln!(
            out,
            "Several local differences are incomplete. Jacobian rank and singular values are unavailable.\n"
        )?;
    }
    write!(out, "| Moment")?;
    for (name, _, _) in PARAMETERS {
        write!(out, " | `{name}`")?;
    }
    write!(out, " |\n|---|")?;
    for _ in PARAMETERS {
        write!(out, "---:|")?;
    }
    writeln!(out)?;
    for (i, name) in MOMENTS.into_iter().enumerate() {
        write!(out, "| {name} |")?;
        for profile in profiles {
            let value = profile
                .deviations_per_range
                .map_or(f64::NAN, |column| column[i]);
            write!(out, " {} |", fmt(value, 3))?;
        }
        writeln!(out)?;
    }

    writeln!(out, "\n### Empirical score correlations ({FIT})\n")?;
    writeln!(
        out,
        "Pearson correlations use the quarters common to each pair of linearized scores. These are unweighted diagnostics for dependence among targets.\n"
    )?;
    write!(out, "| Moment")?;
    for name in MOMENTS {
        write!(out, " | {name}")?;
    }
    write!(out, " |\n|---|")?;
    for _ in MOMENTS {
        write!(out, "---:|")?;
    }
    writeln!(out)?;
    let results = estimates(data, DATA_WINDOWS[0].1.clone());
    for (name, result) in MOMENTS.into_iter().zip(&results) {
        write!(out, "| {name} |")?;
        for right in &results {
            let corr = result
                .as_ref()
                .zip(right.as_ref())
                .map_or(f64::NAN, |(l, r)| score_correlation(l, r));
            write!(out, " {} |", fmt(corr, 3))?;
        }
        writeln!(out)?;
    }
    Ok(())
}

fn fmt(value: f64, digits: usize) -> String {
    if value.is_finite() {
        format!("{value:.digits$}")
    } else {
        "—".to_owned()
    }
}
