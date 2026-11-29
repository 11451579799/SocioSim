// Both examples share definitions for the empirical and model moments.
#[allow(dead_code)]
mod calibration_common;

use calibration_common::{OUTPUT, data, mean_min_max};
use std::error::Error;
use std::{fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let data = data::load()?;
    let (mean, low, high) = mean_min_max(data.quarters.iter().map(|q| q.labor_share));
    let (lead_mean, lead_low, lead_high) = mean_min_max(data.first_month_labor.iter().copied());
    fs::create_dir_all(OUTPUT)?;
    let path = Path::new(OUTPUT).join("targets.csv");
    calibration_common::data::write_targets(&path, &data.quarters)?;
    println!(
        "1990Q1–2019Q4 labor share: {:.2}% mean, {:.2}–{:.2}% range",
        100.0 * mean,
        100.0 * low,
        100.0 * high
    );
    println!(
        "First-month pairing benchmark: {:.2}% mean, {:.2}–{:.2}% range",
        100.0 * lead_mean,
        100.0 * lead_low,
        100.0 * lead_high
    );
    println!(
        "Wrote {}. The shorter wage series starts at 2001Q1; YoY starts at 2002Q1.",
        path.display()
    );
    Ok(())
}
