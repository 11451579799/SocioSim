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

## Private-sector labor flows

`bls_jolts_private_2000-12_2019-12.csv` freezes the 229 available months through the end of the original historical comparison. Each rate is seasonally adjusted, in percent, from the BLS Job Openings and Labor Turnover Survey. Openings are a stock on the last business day divided by employment plus openings. Hires and layoffs/discharges are monthly flows divided by employment. The simulation's matches include only the pool available to the modeled private sector. Its monthly posted vacancies include positions filled before month-end. The CSV is used for separate comparisons of closing vacancy stock and normalized flow changes.

- [BLS concepts and rate denominators](https://www.bls.gov/help/one_screen/jt.htm)
- [Job openings, JTS1000JOR](https://fred.stlouisfed.org/data/JTS1000JOR), [Hires, JTS1000HIR](https://fred.stlouisfed.org/data/JTS1000HIR), [Layoffs and discharges, JTS1000LDR](https://fred.stlouisfed.org/data/JTS1000LDR)
- Retrieved on 2026-12-04 from the FRED tables. SHA-256 `4006BF793CA8F5EF746855520F542598008B20AF3D27357ED977B932267C63BB`.

## Investment and credit perimeter

- `us_investment_credit_perimeter_1990Q1_2019Q4.csv` adds equipment and intellectual property investment from the BEA national accounts, in current billions of US dollars SAAR, and corporate and noncorporate depository institution loans N.e.c. from the Federal Reserve Financial Accounts, in current billions of US dollars at quarter end. SHA-256 `08F106009C6C3FC33D51A8D3EBD1611E83BAD34ABAE1DD67409F6BB1E2B6F6E9`. [BEA nonresidential equipment](https://fred.stlouisfed.org/series/Y033RC1Q027SBEA) · [BEA intellectual property products](https://fred.stlouisfed.org/series/Y001RC1Q027SBEA) · [Federal Reserve credit definitions](https://fred.stlouisfed.org/data/BOGZ1FL143168005Q)
- `us_tangible_capital_stock_1990_2019.csv` adds annual level observations from the BEA Fixed Assets Accounts, private nonresidential equipment and structures at current cost. Stock is measured at year end. Depreciation is the annual flow. The annual ratios use BEA nominal GDP. SHA-256 `61610B430E6A147B06831FFA8B0BDC0E241C25C6D2875964CBC721F8A913243A`. [BEA Fixed Assets Accounts](https://www.bea.gov/itable/fixed-assets)

## Investment and business credit coverage

`us_investment_credit_perimeter_1990Q1_2019Q4.csv` freezes 120 quarters as displayed by FRED on 2026-12-04. The equipment and intellectual-property series are BEA nominal SAAR flows in USD billions. Structures are the remainder after subtracting both from PNFI. The Z.1 loan series are quarter-end nominal stocks in USD billions. The original series report stocks in millions. Their sum reconciles to the frozen aggregate within source rounding. [BEA investment by type](https://fred.stlouisfed.org/release/tables?eid=8128&rid=53) · [Federal Reserve Financial Accounts definitions](https://www.federalreserve.gov/releases/z1/preview/html/table_descriptions.htm)

| Column | Official series |
| --- | --- |
| `ipp_bn_usd_saar` | [BEA Y001RC1Q027SBEA](https://fred.stlouisfed.org/data/Y001RC1Q027SBEA) |
| `equipment_bn_usd_saar` | [BEA Y033RC1Q027SBEA](https://fred.stlouisfed.org/data/Y033RC1Q027SBEA) |
| `corporate_depository_loans_bn_usd_eop` | [Z.1 FL103168005 / FRED BLNECLBSNNCB](https://fred.stlouisfed.org/data/BLNECLBSNNCB) |
| `noncorporate_depository_loans_bn_usd_eop` | [Z.1 FL113168005 / FRED NNBDILNECL](https://fred.stlouisfed.org/data/NNBDILNECL) |

SHA-256 `08F106009C6C3FC33D51A8D3EBD1611E83BAD34ABAE1DD67409F6BB1E2B6F6E9`.

`us_tangible_capital_stock_1990_2019.csv` contains current-cost year-end net stocks of private nonresidential equipment and structures and annual consumption of fixed capital for those categories. All four columns are USD billions, converted from the source USD millions. The observations were retrieved from the FRED BEA tables on 2026-12-04. These annual figures are descriptive benchmarks. [BEA definitions](https://www.bea.gov/resources/learning-center/definitions-and-introduction-fixed-assets) · [Equipment stock](https://fred.stlouisfed.org/data/K1NTOTL1EQ000) · [Structures stock](https://fred.stlouisfed.org/data/K1NTOTL1ST000) · [Equipment depreciation](https://fred.stlouisfed.org/data/M1NTOTL1EQ000) · [Structures depreciation](https://fred.stlouisfed.org/data/M1NTOTL1ST000)

SHA-256 `61610B430E6A147B06831FFA8B0BDC0E241C25C6D2875964CBC721F8A913243A`.

