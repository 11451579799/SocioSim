pub mod data;
pub mod reality;

use std::ops::Range;

pub const MOMENTS: [&str; 7] = [
    "gross_capital_share_mean",
    "investment_gdp_mean",
    "private_credit_gdp_mean",
    "capacity_utilization_mean",
    "unemployment_mean",
    "unemployment_sd",
    "wage_growth_unemployment_slope",
];
// Keep the legacy target rows visible while excluding mismatched constructs
// from any strict empirical pass count. Unemployment levels/dispersion are the
// closest same-frequency concepts; their population universes still differ.
pub const COMPARABILITY_STATUS: [&str; MOMENTS.len()] = [
    "proxy_only",
    "proxy_only",
    "proxy_only",
    "proxy_only",
    "comparable",
    "comparable",
    "proxy_only",
];
pub const FIT: &str = "1990Q1-2009Q4";
pub const HOLDOUT: &str = "2010Q1-2019Q4";
pub const DATA_WINDOWS: [(&str, Range<usize>); 2] = [(FIT, 0..80), (HOLDOUT, 80..120)];
pub const OUTPUT: &str = "target/calibration/smm-aligned-wage";
pub const HISTORICAL_OUTPUT: &str = "target/calibration/smm3-historical-wage";
pub const FROZEN_TARGETS: &str = "analysis/calibration/smm3/targets.csv";
const HAC_LAG: usize = 4;

pub type MomentVector = [f64; MOMENTS.len()];

#[derive(Clone, Copy)]
pub struct Quarter {
    pub labor_share: f64,
    pub gross_capital_share: f64,
    pub investment_share: f64,
    pub credit_share: f64,
    pub utilization: f64,
    pub unemployment: f64,
    pub wage_index: Option<f64>,
    pub profit_share: f64,
    pub nominal_gdp: f64,
}

pub struct Estimate {
    pub value: f64,
    pub se: Option<f64>,
    pub scores: Vec<(usize, f64)>,
}

fn hac_se(scores: &[(usize, f64)]) -> Option<f64> {
    if scores.len() <= HAC_LAG {
        return None;
    }
    let n = scores.len() as f64;
    let mut variance: f64 = scores.iter().map(|(_, score)| score * score).sum();
    for (i, &(quarter, score)) in scores.iter().enumerate() {
        for &(prev_quarter, prev_score) in scores[..i].iter().rev() {
            let lag = quarter - prev_quarter;
            if lag > HAC_LAG {
                break;
            }
            let weight = 1.0 - lag as f64 / (HAC_LAG + 1) as f64;
            variance += 2.0 * weight * score * prev_score;
        }
    }
    (variance.is_finite() && variance > 0.0).then(|| variance.sqrt() / n)
}

fn mean_estimate(data: &[Quarter], window: Range<usize>, field: fn(&Quarter) -> f64) -> Estimate {
    let value = avg(data[window.clone()].iter().map(field));
    let scores: Vec<_> = window.map(|i| (i, field(&data[i]) - value)).collect();
    let se = hac_se(&scores);
    Estimate { value, se, scores }
}

// For intercept+slope OLS, the slope's linearized score is (x - x̄) * residual / Var(x).
fn slope(points: Vec<(usize, f64, f64)>) -> Option<Estimate> {
    let x_mean = avg(points.iter().map(|(_, x, _)| *x));
    let y_mean = avg(points.iter().map(|(_, _, y)| *y));
    let x_var = avg(points.iter().map(|(_, x, _)| (x - x_mean).powi(2)));
    let xy_cov = avg(points.iter().map(|(_, x, y)| (x - x_mean) * (y - y_mean)));
    let value = xy_cov / x_var;
    if points.len() < 3 || !value.is_finite() {
        return None;
    }
    let scores: Vec<_> = points
        .into_iter()
        .map(|(i, x, y)| {
            let residual = y - y_mean - value * (x - x_mean);
            (i, (x - x_mean) * residual / x_var)
        })
        .collect();
    let se = hac_se(&scores);
    Some(Estimate { value, se, scores })
}

pub fn estimates(data: &[Quarter], window: Range<usize>) -> [Option<Estimate>; MOMENTS.len()] {
    let wage = (window.start.max(4)..window.end)
        .filter_map(|i| {
            let growth = data[i].wage_index? / data[i - 4].wage_index? - 1.0;
            Some((i, data[i - 1].unemployment, growth))
        })
        .collect();
    [
        Some(mean_estimate(data, window.clone(), |q| q.gross_capital_share)),
        Some(mean_estimate(data, window.clone(), |q| q.investment_share)),
        Some(mean_estimate(data, window.clone(), |q| q.credit_share)),
        Some(mean_estimate(data, window.clone(), |q| q.utilization)),
        Some(mean_estimate(data, window.clone(), |q| q.unemployment)),
        Some(sd_estimate(data, window.clone(), |q| q.unemployment)),
        slope(wage),
    ]
}

fn sd_estimate(data: &[Quarter], window: Range<usize>, field: fn(&Quarter) -> f64) -> Estimate {
    let values = &data[window.clone()];
    let mean = avg(values.iter().map(field));
    let variance = values.iter().map(|q| (field(q) - mean).powi(2)).sum::<f64>()
        / values.len() as f64;
    let value = variance.sqrt();
    let scores = window
        .map(|i| {
            let centered = field(&data[i]) - mean;
            (i, if value > 0.0 { (centered.powi(2) - variance) / (2.0 * value) } else { 0.0 })
        })
        .collect::<Vec<_>>();
    let se = hac_se(&scores);
    Estimate { value, se, scores }
}

pub fn avg(values: impl IntoIterator<Item = f64>) -> f64 {
    let (sum, count) = values
        .into_iter()
        .fold((0.0, 0), |(sum, count), val| (sum + val, count + 1));
    sum / count as f64
}

pub fn mean_min_max(values: impl Iterator<Item = f64> + Clone) -> (f64, f64, f64) {
    (
        avg(values.clone()),
        values.clone().fold(f64::INFINITY, f64::min),
        values.fold(f64::NEG_INFINITY, f64::max),
    )
}

fn sample_sd(values: &[f64]) -> f64 {
    let center = avg(values.iter().copied());
    (values
        .iter()
        .map(|value| (value - center).powi(2))
        .sum::<f64>()
        / (values.len() - 1) as f64)
        .sqrt()
}

fn covariance(pairs: &[(f64, f64)]) -> f64 {
    let x_center = avg(pairs.iter().map(|(x, _)| *x));
    let y_center = avg(pairs.iter().map(|(_, y)| *y));
    pairs
        .iter()
        .map(|(x, y)| (x - x_center) * (y - y_center))
        .sum::<f64>()
        / (pairs.len() - 1) as f64
}

fn longest_run(values: &[f64], condition: impl Fn(&f64) -> bool) -> f64 {
    let mut longest = 0;
    let mut current = 0;
    for value in values {
        current = if condition(value) { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    longest as f64
}

pub const COMPANION_COUNT: usize = 16;

pub fn companion(data: &[Quarter], window: Range<usize>) -> [(&'static str, f64); COMPANION_COUNT] {
    let selected = &data[window.clone()];
    let labor = selected.iter().map(|q| q.labor_share).collect::<Vec<_>>();
    let investment = selected
        .iter()
        .map(|q| q.investment_share)
        .collect::<Vec<_>>();
    let utilization = selected.iter().map(|q| q.utilization).collect::<Vec<_>>();
    let u = selected.iter().map(|q| q.unemployment).collect::<Vec<_>>();
    let profit = selected.iter().map(|q| q.profit_share).collect::<Vec<_>>();
    let investment_growth = investment
        .windows(2)
        .filter(|pair| pair[0] > 0.0 && pair[1] > 0.0)
        .map(|pair| (pair[1] / pair[0]).ln())
        .collect::<Vec<_>>();
    let investment_growth_sd = if investment_growth.len() + 1 == investment.len() {
        sample_sd(&investment_growth)
    } else {
        f64::NAN
    };
    let growth_pairs = (window.start + 1..window.end)
        .map(|i| {
            let growth = (data[i].nominal_gdp / data[i - 1].nominal_gdp).ln();
            (data[i].investment_share, data[i].credit_share, growth)
        })
        .collect::<Vec<_>>();
    let utilization_ar = (window.start + 1..window.end)
        .map(|i| (i, data[i - 1].utilization, data[i].utilization))
        .collect();
    let labor_annual = labor
        .windows(4)
        .step_by(4)
        .map(|quarters| avg(quarters.iter().copied()))
        .collect::<Vec<_>>();
    let labor_ann_change = labor_annual.windows(2).map(|pair| pair[1] - pair[0]);
    [
        (
            "Labor share, quarterly min",
            labor.iter().copied().fold(f64::INFINITY, f64::min),
        ),
        (
            "Labor share, quarterly max",
            labor.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ),
        (
            "Labor share, SD of quarterly change",
            sample_sd(
                &labor
                    .windows(2)
                    .map(|pair| pair[1] - pair[0])
                    .collect::<Vec<_>>(),
            ),
        ),
        (
            "Labor share, SD of annual change",
            sample_sd(&labor_ann_change.collect::<Vec<_>>()),
        ),
        ("Investment/GDP, SD", sample_sd(&investment)),
        (
            "Investment/GDP, SD of quarterly log change",
            investment_growth_sd,
        ),
        (
            "Investment/GDP, covariance with GDP log growth",
            covariance(
                &growth_pairs
                    .iter()
                    .map(|&(i, _, g)| (i, g))
                    .collect::<Vec<_>>(),
            ),
        ),
        (
            "Credit/GDP, covariance with GDP log growth",
            covariance(
                &growth_pairs
                    .iter()
                    .map(|&(_, c, g)| (c, g))
                    .collect::<Vec<_>>(),
            ),
        ),
        ("Capacity utilization, SD", sample_sd(&utilization)),
        (
            "Capacity utilization, AR(1)",
            slope(utilization_ar).map_or(f64::NAN, |ar| ar.value),
        ),
        ("Unemployment, mean", avg(u.iter().copied())),
        ("Unemployment, SD", sample_sd(&u)),
        ("Employment, mean", 1.0 - avg(u.iter().copied())),
        (
            "Unemployment ≤4%, longest run (quarters)",
            longest_run(&u, |x| *x <= 0.04),
        ),
        (
            "Unemployment ≥7%, longest run (quarters)",
            longest_run(&u, |x| *x >= 0.07),
        ),
        ("Profit/GDP, SD", sample_sd(&profit)),
    ]
}

pub fn score_correlation(left: &Estimate, right: &Estimate) -> f64 {
    let pairs = left
        .scores
        .iter()
        .filter_map(|&(quarter, score)| {
            let i = right
                .scores
                .binary_search_by_key(&quarter, |&(i, _)| i)
                .ok()?;
            Some((score, right.scores[i].1))
        })
        .collect::<Vec<_>>();
    let left = pairs.iter().map(|(x, _)| *x).collect::<Vec<_>>();
    let right = pairs.iter().map(|(_, y)| *y).collect::<Vec<_>>();
    covariance(&pairs) / (sample_sd(&left) * sample_sd(&right))
}
