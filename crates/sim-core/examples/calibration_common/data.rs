use super::{DATA_WINDOWS, MOMENTS, MomentVector, Quarter, estimates};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

type Date = (usize, usize);

struct Series {
    id: &'static str,
    values: BTreeMap<Date, f64>,
}

impl Series {
    fn load(id: &'static str) -> Result<Self, Box<dyn Error>> {
        let path = format!("analysis/calibration/data/raw/fred_{id}.csv");
        let raw = fs::read_to_string(&path)?;
        let mut lines = raw.lines();
        if lines.next() != Some(format!("observation_date,{id}").as_str()) {
            return Err(format!("unexpected header in {path}").into());
        }
        let mut values = BTreeMap::new();
        for line in lines.filter(|line| !line.is_empty()) {
            let (date, value) = line
                .split_once(',')
                .ok_or_else(|| format!("invalid row in {path}: {line}"))?;
            if value.is_empty() || value == "." {
                continue;
            }
            let (year, month) = date
                .split_once('-')
                .ok_or_else(|| format!("invalid date in {path}: {date}"))?;
            let (month, day) = month
                .split_once('-')
                .ok_or_else(|| format!("invalid date in {path}: {date}"))?;
            let date_key = (year.parse()?, month.parse()?);
            let value: f64 = value.parse()?;
            if day != "01"
                || !(1..=12).contains(&date_key.1)
                || !value.is_finite()
                || values.insert(date_key, value).is_some()
            {
                return Err(format!("invalid/duplicate observation in {path}: {line}").into());
            }
        }
        Ok(Self { id, values })
    }

    fn observation(&self, year: usize, month: usize) -> Result<f64, Box<dyn Error>> {
        self.values.get(&(year, month)).copied().ok_or_else(|| {
            format!(
                "missing mandatory {} observation for {year}-{month:02}",
                self.id
            )
            .into()
        })
    }

    fn quarterly_monthly_average(
        &self,
        year: usize,
        first_month: usize,
    ) -> Result<f64, Box<dyn Error>> {
        let sum = self.observation(year, first_month)?
            + self.observation(year, first_month + 1)?
            + self.observation(year, first_month + 2)?;
        Ok(sum / 3.0)
    }
}

pub struct Empirical {
    pub quarters: Vec<Quarter>,
    pub first_month_labor: Vec<f64>,
}

pub fn load() -> Result<Empirical, Box<dyn Error>> {
    let compensation = Series::load("W209RC1")?;
    let gdi = Series::load("GDI")?;
    let proprietors_income = Series::load("A041RC1")?;
    let investment = Series::load("GPDI")?;
    let gdp = Series::load("GDP")?;
    let credit_gdp = Series::load("QUSPAM770A")?;
    let utilization = Series::load("TCU")?;
    let unemployment = Series::load("UNRATE")?;
    let wages = Series::load("ECIALLCIV")?;
    let profits = Series::load("CP")?;

    let mut data = Vec::with_capacity(120);
    let mut first_month_labor = Vec::with_capacity(120);
    for year in 1990..=2019 {
        for month in [1, 4, 7, 10] {
            let nominal_gdp = gdp.observation(year, month)?;
            let gdi = gdi.observation(year, month)?;
            let quarterly_compensation = compensation.quarterly_monthly_average(year, month)?;
            let quarterly_proprietors = proprietors_income.quarterly_monthly_average(year, month)?;
            let labor_share = quarterly_compensation / (gdi - quarterly_proprietors);
            let wage_index = (year >= 2001)
                .then(|| wages.observation(year, month))
                .transpose()?;
            first_month_labor.push(
                compensation.observation(year, month)?
                    / (gdi - proprietors_income.observation(year, month)?),
            );
            data.push(Quarter {
                // The monthly BEA income flows are already stated at annual rates.
                labor_share,
                gross_capital_share: 1.0 - labor_share,
                investment_share: investment.observation(year, month)? / nominal_gdp,
                credit_share: credit_gdp.observation(year, month)? / 100.0,
                utilization: utilization.quarterly_monthly_average(year, month)? / 100.0,
                unemployment: unemployment.quarterly_monthly_average(year, month)? / 100.0,
                wage_index,
                profit_share: profits.observation(year, month)? / nominal_gdp,
                nominal_gdp,
            });
        }
    }
    Ok(Empirical {
        quarters: data,
        first_month_labor,
    })
}

pub fn write_targets(path: &Path, data: &[Quarter]) -> Result<(), Box<dyn Error>> {
    use std::io::Write;
    let mut file = std::io::BufWriter::new(fs::File::create(path)?);
    writeln!(file, "moment,window,value,se,n_obs")?;
    for (window, range) in DATA_WINDOWS {
        let results = estimates(data, range);
        for (name, result) in MOMENTS.into_iter().zip(results) {
            if let Some(estimate) = result {
                let se = estimate
                    .se
                    .map_or(String::new(), |value| format!("{value:.15}"));
                writeln!(
                    file,
                    "{name},{window},{:.15},{se},{}",
                    estimate.value,
                    estimate.scores.len()
                )?;
            } else {
                writeln!(file, "{name},{window},,,0")?;
            }
        }
    }
    file.flush()?;
    Ok(())
}

#[derive(Default)]
pub struct Targets {
    pub values: MomentVector,
    pub errors: MomentVector,
    pub observations: [usize; MOMENTS.len()],
}

impl Targets {
    pub fn deviations(&self, simulated: &MomentVector) -> MomentVector {
        std::array::from_fn(|i| (simulated[i] - self.values[i]) / self.errors[i])
    }

    pub fn objective(&self, simulated: &MomentVector) -> f64 {
        self.deviations(simulated)
            .iter()
            .map(|value| value * value)
            .sum()
    }
}

pub fn read_targets(path: &Path) -> Result<[Targets; 2], Box<dyn Error>> {
    let raw = fs::read_to_string(path)?;
    let mut lines = raw.lines();
    if lines.next() != Some("moment,window,value,se,n_obs") {
        return Err(format!("unexpected target CSV header: {}", path.display()).into());
    }
    let mut arrays = [Targets::default(), Targets::default()];
    for ((window, _), targets) in DATA_WINDOWS.into_iter().zip(&mut arrays) {
        for (i, name) in MOMENTS.into_iter().enumerate() {
            let expected = format!("{name},{window},");
            let values = lines
                .next()
                .and_then(|line| line.strip_prefix(&expected))
                .ok_or_else(|| format!("missing target for {name} / {window}"))?;
            let [value, se, n_obs]: [&str; 3] = values
                .split(',')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| format!("invalid target row for {name} / {window}"))?;
            targets.values[i] = value
                .parse()
                .map_err(|_| format!("unavailable value for {name} / {window}"))?;
            targets.errors[i] = se
                .parse()
                .map_err(|_| format!("unavailable HAC SE for {name} / {window}"))?;
            targets.observations[i] = n_obs.parse()?;
            if !targets.values[i].is_finite()
                || !targets.errors[i].is_finite()
                || targets.errors[i] <= 0.0
            {
                return Err(format!("unusable HAC weighting for {name} / {window}").into());
            }
        }
    }
    if lines.next().is_some() {
        return Err("unexpected trailing target rows".into());
    }
    Ok(arrays)
}
