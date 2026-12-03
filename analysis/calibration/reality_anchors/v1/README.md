# U.S. historical anchors v1

This frozen file covers 120 U.S. quarters from 1990Q1 through 2019Q4. The quarterly series were retrieved from FRED on 2026-12-03. SAAR means seasonally adjusted annual rate.

| Column | Official series and units |
| --- | --- |
| `pnfi_bn_usd_saar` | [BEA PNFI](https://fred.stlouisfed.org/data/PNFI), private nonresidential fixed investment, current USD billions SAAR |
| `gdp_bn_usd_saar` | [BEA GDP](https://fred.stlouisfed.org/data/GDP), nominal GDP, current USD billions SAAR |
| `private_wage_disbursements_bn_usd_saar` | [BEA A132RC1Q027SBEA](https://fred.stlouisfed.org/data/A132RC1Q027SBEA), wages and salaries in private industries, current USD billions SAAR |
| `z1_nf_business_depository_loans_bn_usd_eop` | [Federal Reserve Z.1 BOGZ1FL143168005Q](https://fred.stlouisfed.org/data/BOGZ1FL143168005Q), nonfinancial business liabilities for depository institution loans N.e.c., quarter-end, not seasonally adjusted. Source USD millions divided by 1,000 |
| `eciwag_private_wages_index_sa` | [BLS ECIWAG](https://fred.stlouisfed.org/data/ECIWAG), private industry wages and salaries index, seasonally adjusted, December 2005 = 100. Blank before the series begins in 2001Q1 |
| `tcu_pct_qmean` | [Federal Reserve TCU](https://fred.stlouisfed.org/data/TCU), industrial capacity utilization, seasonally adjusted percent |
| `unrate_pct_qmean` | [BLS UNRATE](https://fred.stlouisfed.org/data/UNRATE), civilian unemployment rate, seasonally adjusted percent |

TCU and UNRATE are arithmetic means of three monthly observations from the repository's frozen [TCU](../../data/raw/fred_TCU.csv) and [UNRATE](../../data/raw/fred_UNRATE.csv) files. TCU is rounded to four decimals and UNRATE to up to eight. The investment, payroll, credit, utilization, and wage-growth series are historical proxies whose coverage still differs from the corresponding simulation measures.
# Independent financial conditions input

`chicago_nfci_monthly_1989-12_2019-12.csv` freezes 361 calendar-month averages of the Chicago Fed National Financial Conditions Index (NFCI), based on the Federal Reserve Bank of Chicago series distributed through FRED. The weekly observations are assigned by observation date and averaged with equal weights. The last column records the number of observations used. The index is unitless and a higher reading denotes tighter conditions. The file preserves the downloaded revised vintage (2026-12-03), so the comparison is retrospective.

- [FRED series and data](https://fred.stlouisfed.org/series/NFCI)
- [Federal Reserve Bank of Chicago methodology](https://www.chicagofed.org/research/data/nfci/about)
- SHA-256 `803035E7A13A18426E858BCC25CA6D79028474445D151287FAF73590CBD66DFB`

The historical simulation reads the preceding calendar month. December 1989 supplies the first lag and December 2019 is retained for documentation. The 1990–2009 modeled months fix the thresholds from lagged NFCI inputs before applying the same thresholds to 2010–2019. Target unemployment and GDP remain scoring inputs only.

