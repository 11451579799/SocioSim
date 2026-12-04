# 2008 financial crisis comparison inputs

The three-seed historical transmission run measures employment, real GDP and prices through the 2008 recovery and in the 2020 holdout. [Protocol, data and results](../historical_transmission/README.md)

Frozen official U.S. series for the narrow 2007Q1–2010Q4 window:

- `GDPC1`: real GDP, quarterly seasonally adjusted annual rate, billions of chained 2017 dollars. BEA series surfaced by FRED: <https://fred.stlouisfed.org/data/GDPC1>.
- `CPIAUCSL`: CPI for all urban consumers, all items, monthly seasonally adjusted index (1982–84=100), surfaced by FRED: <https://fred.stlouisfed.org/data/CPIAUCSL>. The CSV stores the arithmetic mean of the three monthly observations in each calendar quarter.
- `UNRATE` is reused directly from `../data/raw/fred_UNRATE.csv`; it is the frozen monthly seasonally adjusted unemployment-rate series in percent. The example averages its three monthly observations into each calendar quarter. No financial-credit series is used as a substitute for firm credit.

The GDP and CPI observations were read from FRED's series data tables on 2026-12-01. The source pages identify BEA as the GDP source and BLS as the CPI source. FRED values are revisable; this checked-in excerpt freezes the vintage used for this comparison.

Historical real GDP and CPI paths are each normalized to their 2008Q2 values (2008Q2=100); unemployment is reported in percent and as a percentage-point difference from 2008Q2. Model output starts from a synthetic `reality_anchored` world after 1,440 warm-up months and is not initialized from the U.S. economy. Its treatment-minus-control response is a separate, internal model comparison. The `FinancialPanic` event is a six-month full-intensity model assumption beginning in 2008-09, not a historically estimated shock size. These series and output do not establish a causal equivalence or fit of the model to 2008–2010.
## Frozen v12 paired comparison (seed 42)

The archived seed-42 run prewarmed the named suite for 1,440 months, forked once at the synthetic August 2008 month-end, and applied full-intensity `FinancialPanic` for six months (September 2008–February 2009) in the treatment branch only. The CSV reports FRED histories relative to 2008Q2 and model treatment-minus-control effects separately; model levels are not initialized to U.S. data. This is a frozen v12 observation; the current entry defaults to v14.

For the frozen history, real GDP reached 96.0212 (2008Q2=100) in 2009Q2; monthly UNRATE peaked at 10.0% in 2009-10, while its highest quarterly mean was 9.9333% in 2009Q4. The quarterly mean CPI index reached 98.5339 (2008Q2=100) in 2009Q1. In the paired model, treatment real GDP was 2.4404% below control in 2008Q4 and 0.5809% above control in 2009Q2; treatment CPI was unchanged during the six-month shock and 0.0720% above control by 2010Q4. The unemployment difference peaked at only +0.0125 percentage points in 2010Q2. Exact SFC residual was zero throughout.

The intended new-credit path did not bind in this run: bank originations and `panic_credit_withheld` were both zero during all six shock months, although the payroll-gap audit was nonzero (5,788,546 raw units in month one; 34,651,815 over six months). Therefore the observed paired output change does not demonstrate a new-bank-credit contraction channel. These one-seed results are a bounded mechanism probe, not a fitted or validated 2008 crisis reproduction.
## Frozen v13 revolving-credit follow-up (seed 42)

The later paired run is saved as `outputs/financial-crisis-2008-revolving-credit.csv` in the Codex session workspace. It uses the same 1,440-month warm-up, August 2008 fork, and six-month September 2008–February 2009 `FinancialPanic` treatment, with the v13 revolving payroll-credit setting enabled. The CSV contains all 16 quarters from 2007Q1 through 2010Q4.

This run still does not demonstrate a lending-to-employment channel. Across the six shock months, control and treatment bank payroll originations, treatment principal repayments, and `panic_credit_withheld` were all zero. Payroll-credit demand remained positive (about 17.1 million raw units in the first shock month); reported stock headroom was zero and unfunded payroll equaled the demand. The other reported regulatory origination capacity was large, so the binding constraint was the payroll stock limit. No shock-month revolving loan was created or withheld.

The model treatment-minus-control employment-rate difference was −0.0180 percentage points in 2008Q4 and +0.0122 points in 2009Q1; the GDP difference was −2.4368% in 2008Q4 and +0.5800% in 2009Q2. These movements are not evidence of the new credit channel because audited payroll originations and repayments remained zero. The run checks the exact SFC residual after every paired tick and aborts before writing output if it is nonzero; the complete CSV was written, so the paired-window residual was zero. This v13 observation is retained unchanged.

## v14 paired comparison (seed 42)

From the repository root, run the default command to evaluate `reality_anchored_v14` and write `target/financial_crisis_2008_v14_seed42.csv`.

```powershell
$env:VSLANG = '1033'
cargo run --quiet --release --locked --offline -p sim-core --example financial_crisis_2008
```

Pass `--anchored-v13` to exercise the v13 stock-cap mechanism on the current build. The default destination for that replay is `target/financial_crisis_2008_v13_seed42.csv`. Supply a positional path after any flag to select another destination.

Across the six shock months, v14 payroll originations fell by 32.51% relative to the same-seed control. The treatment approval audit recorded 3,647,904 raw units of withheld credit. All 1,496 monthly SFC checks had zero raw residual. [Calibration report](../../../docs/calibration-report.md#v14-历史验证) · [Archived quarterly CSV](../reality_anchored_v14/financial_crisis_2008_seed42.csv)

The CSV records `credit_channel_active` when payroll originations or withheld payroll credit are positive in the observation window. Model fields are empty before 2008Q3, and the v14 stock-cap fields are empty because borrower working-capital limits apply. Model unemployment levels are fractions and `treatment_unemployment_delta_pp` is in percentage points. The console summary gives totals for the six shock months, whose endpoints fall inside calendar quarters.
