use std::collections::BTreeMap;
use std::error::Error;

const NFCI_BEFORE_2020: &str = include_str!(
    "../../../../analysis/calibration/reality_anchors/v1/chicago_nfci_monthly_1989-12_2019-12.csv"
);
const NFCI_AFTER_2019: &str = include_str!(
    "../../../../analysis/calibration/historical_transmission/chicago_nfci_monthly_2019-10_2022-12.csv"
);
const NFCI_P80: f64 = -0.075;
const NFCI_P95: f64 = 0.74275;

#[derive(Clone, Copy)]
pub enum HistoricalEvent {
    FinancialCrisis2008,
    FinancialStress2020,
}

pub struct ShockMonth {
    pub year: i32,
    pub month: u32,
    pub lagged_nfci: f64,
    pub intensity: f64,
}

impl HistoricalEvent {
    pub fn id(self) -> &'static str {
        match self {
            Self::FinancialCrisis2008 => "2008",
            Self::FinancialStress2020 => "2020",
        }
    }

    pub fn onset(self) -> (i32, u32) {
        match self {
            Self::FinancialCrisis2008 => (2008, 9),
            Self::FinancialStress2020 => (2020, 3),
        }
    }

    pub fn shock_path(self) -> Result<Vec<ShockMonth>, Box<dyn Error>> {
        let (year, month) = self.onset();
        let (data, shock_end_year, final_year) = match self {
            Self::FinancialCrisis2008 => (NFCI_BEFORE_2020, 2010, 2015),
            Self::FinancialStress2020 => (NFCI_AFTER_2019, 2022, 2022),
        };
        let observations = data
            .lines()
            .skip(1)
            .map(|line| {
                let (date, cells) = line.split_once(',').ok_or("missing NFCI date")?;
                let (value, _) = cells
                    .split_once(',')
                    .ok_or("missing NFCI observation count")?;
                Ok((date, value.parse::<f64>()?))
            })
            .collect::<Result<BTreeMap<_, _>, Box<dyn Error>>>()?;
        (year * 12 + month as i32 - 1..(final_year + 1) * 12)
            .map(|ordinal| {
                let lag = ordinal - 1;
                let date = format!("{}-{:02}", lag / 12, lag % 12 + 1);
                let lagged_nfci = *observations
                    .get(date.as_str())
                    .ok_or_else(|| format!("missing lagged NFCI for {date}"))?;
                Ok(ShockMonth {
                    year: ordinal / 12,
                    month: (ordinal % 12 + 1) as u32,
                    lagged_nfci,
                    intensity: if ordinal / 12 <= shock_end_year {
                        ((lagged_nfci - NFCI_P80) / (NFCI_P95 - NFCI_P80)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                })
            })
            .collect()
    }
}
