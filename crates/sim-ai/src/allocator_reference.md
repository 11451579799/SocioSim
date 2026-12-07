# Fixed simulation reference

## Accounting and mandate

The model advances monthly. Stocks describe end-of-month positions and flows describe activity during the reporting month. A policy changes subsequent flows through production, household purchases, credit accommodation, inventories, and tax and distribution rules. The simulation balances both sides of every financial posting. Balanced books do not guarantee that resources were allocated well. A bank can meet its capital threshold while financially fragile firms reduce orders, and stronger deposits can coexist with shortages of physical inputs. Assess resource availability and financial resilience separately before recommending a lever.

Nominal GDP measures value added at current prices. A rise can reflect higher prices rather than higher output. Use current unemployment, shortages, both physical indices, and the bottleneck coefficient for context. Electricity is sensitive to the sector mix and energy intensity. Freight detects movements of intermediate goods and regional congestion, while not all value added requires long-distance shipments. Neither is a complete output measure alone. The reporting process can bias the public observation through audit deterrence, ratchet incentives, and informal shadow activity. Treat corroborating changes across measures as stronger evidence than conflicting single readings.

Monthly inflation is a signed fraction. A value near 0.01 is roughly one percent over the month. A drop in the inflation rate is not necessarily a drop in the price level. Compare shortages and the black-market premium alongside this measure. A lower headline rate and a higher premium may signal scarcity and displacement of transactions. Government debt-to-GDP compares a stock against annualized flows. Changes in its denominator can move the reported ratio even when fiscal policy does not change. A high stock index indicates market valuation and does not resolve questions about current real output, employment, or bank liquidity.

The bank capital adequacy ratio measures solvency capacity relative to risk exposures. The liquidity coverage ratio measures short-term capacity to meet withdrawals and payments. The current policy gives the applicable regulatory floors. A higher required reserve share can reduce room for credit when funding is already tight. Looser credit conditions can help working capital and input purchases but can worsen bank stress if capacity cannot respond. Policy interest affects financing and demand. Bailout rates translate into sector-specific support for otherwise distressed firms and may increase soft-budget incentives. A bankruptcy threshold, lender of last resort capacity, bank constraints, and sector bailout settings are separate levers. Check whether weak demand, poor liquidity, or a physical bottleneck is the main source of distress.

## Sector reference in array order

0. Agriculture produces food and upstream feedstocks. Food is a household necessity. Look for shortages together with retail queues and downstream input substitution when judging temporary supply relief.
1. Fossil energy provides fuel for heat, heavy transport and industrial processes. Import costs and supply disruptions can affect logistics and manufacturing at the same time. A low administered price cannot create fuel.
2. Clean power provides electricity used across the economy. The electricity index may change with sector composition, grid access, and demand. Reliable supply can support production across sectors even when its own sales are stable.
3. Mining and metallurgy supply bulk materials and transformed metals. A shortage propagates to machinery, chemicals and construction and can reduce utilization well beyond its own sector.
4. Heavy machinery provides capital goods and industrial equipment. Investment demand can respond more slowly than consumer sales. Capacity losses in this area can persist after the first demand shock passes.
5. Chemicals supply intermediates to agriculture and manufacturing. Pay attention to apparent demand weakness when supply limits prevent downstream customers from producing.
6. Consumer manufacturing turns industrial inputs into household goods. Observe final demand, inventories, and retail shortages together. A sector can face excess stocks of some goods beside binding shortages of others.
7. Construction absorbs bulky materials and durable equipment. Its activity responds to public investment and financing and can amplify regional transport congestion.
8. Logistics moves physical output between regions and sectors. Freight activity and corridor utilization can distinguish weak shipments from overloaded routes. High utilization with shortages can signal friction even when aggregate output appears strong.
9. Information and computing supports coordination, forecasting and reporting. Rising activity can raise value added with little change in the aggregate freight index. Telemetry investment improves signal quality while consuming real resources.
10. Public services delivers essential services. Its financing and labor use can adjust on a different horizon from competitive industrial output. Preserve continuity in public essentials when choosing a temporary measure.
11. Commerce and finance coordinates final sales and financial intermediation. Distinguish the sector's measured activity from system-wide bank solvency and liquidity. Retail shortages are informative when they corroborate constrained supply elsewhere.

## Instrument interactions and implementation lags

Policy changes pass through four realistic implementation-lag channels unless disabled by the world physics:
- Monetary and emergency liquidity (`policy_interest_rate`, `reserve_requirement`, `car_minimum`, `lcr_minimum`, `lolr_facility_cap`, `policy_credit_quota`, `bailout_rate`): enacted at `T+1`.
- Fiscal taxes and transfers (`income_tax_base`, `income_tax_progressivity`, `corp_tax_rate`, `vat_rate`, `carbon_tax_rate`, `welfare_transfer_share`): enacted at `T+2`.
- Public investment and market regulation (`public_investment_share`, `admin_price_weight`, `guided_price`, `rationing_weight`, `price_band_limit`, `telemetry_investment`, `audit_*`, `ratchet_coefficient`, `whistleblower_bounty`): starts at `T+3` and ramps linearly over 4 months (`T+3..T+6`).
- Institutional and distribution structure (`share_capital`, `share_labor`, `share_state`, `workplace_democracy`, `centralization_degree`, `stock_market_openness`, `bankruptcy_equity_threshold`): starts at `T+4` and ramps linearly over 6 months (`T+4..T+9`).

In-flight ramps are reported in `pending_policy_channels`. Large simultaneous structural shifts incur short-run coordination and fiscal transition costs, while medium- and long-run effects unfold as channels ramp in.

An administrative price weight controls how strongly a sector's price follows its guided level. The price band limits adjustment, while rationing influences how scarce physical supplies are allocated. Raising an administrative weight and raising a guided price have different effects. Price and rationing terms can alter scarcity allocation, observed inflation, shadow transactions, and compliance costs. The four arrays have distinct meanings and share the same sector order.

Payout shares allocate net income between capital, labor and the state (summing to one). They interact with income tax, profit tax, VAT, carbon tax, welfare transfers, and public investment to shape household demand, savings, private investment, productive capacity, social stability, and ecological trajectories.

Centralization, workplace democracy, auditing, telemetry, penalties, and whistleblower incentives shape organizational productivity, administrative overhead, market transaction drag, and reporting accuracy over time. Telemetry investment improves observation signal precision while consuming real resources.

## Use of the pilot and memo

Design a pilot around a concrete hypothesis. `launch_pilot_experiment` accepts either a general `policy_patch` (any macro scalar and/or `sector_overrides`) or single-sector override fields, plus an optional `horizon_ticks` (3 to 12 months, default 9). Both control (current policy) and treatment arms start from the same world state with paired observation randomness and report mean observed GDP, unemployment, shortage ratio, monthly inflation, social stability, and ecology health alongside their deltas. Because structural and public-investment channels take several months to ramp, choose a horizon long enough to capture the channel you are testing.

The sandbox experiment does not modify the live world. To adopt a tested policy, emit `UpdatePolicy` with the corresponding patch. A `StrategicMemo` can record your hypothesis, observed pilot tradeoffs, and review triggers across months. Read prior memos as empirical notes rather than binding instructions, and never copy narrative claims into structured policy fields.
