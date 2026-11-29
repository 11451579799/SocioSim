# Seed 42 steady-state diagnostic protocol

This protocol was set before running any trajectories. Input is commit `10b5ebe`, `SimulationEngine::new(42, AblationConfig::default())`, `PhysicsPreset::{Legacy,KeynesianSfc}.physics()`, and `PolicyPrimitives::default()` every tick. Both presets must start with `CreditDemandAnchor::On` and `credit_target_gearing = 0.30`. Run ticks 1–20,000 once per preset/scenario, using at most two T1 workers. Check exact ledger residual on every tick and abort the case at the first nonzero raw residual or step error. Compare baseline trajectory signatures against matching seed-42 V7 rows using their historical hash definition.

| Case | Intervention from tick 1 |
|---|---|
| `baseline` | Selected preset and default policy |
| `government_018` | Set only `WorldPhysics.government_consumption_share` from 0.14 to 0.18. This sets the operating order budget relative to benchmark value added, indexed to CPI and population |
| `labor_150` | Multiply the direct-labor coefficient used by the planned direct hiring equation by 1.5, in that equation alone. Retain the stock technology, its updates and the pricing equations |

Both intervention magnitudes are fixed. The requested last 20% of the trajectory comprises ticks 16,001–20,000 inclusive. The first capture mistakenly saved 20 ticks (19,981–20,000) and is retained as a snapshot. The correction replays the same inputs, changes only the observer window, and verifies each full trajectory against the first-pass hash. Use the ratio of terminal sums for expenditure shares, arithmetic means for per-tick rates, and counts for binding events. Collect the same data for both presets and all three cases. Report terminal unemployment, nominal and real GDP, capacity utilization, report wage share, actual paid wage share and private/public debt relative to annualized GDP. Mark a threshold crossing only if the mean terminal unemployment is below 0.10 and report the terminal range. Explain inventory flows, expenditure residual and the distinction between planned output and first binding constraint. Show ordered/paid consumption, intermediate inputs, external trade and government budget categories separately.

The endogenous capital addition at `engine.rs:1998` updates a real capital stock with no goods purchase for that addition. Separate replacement orders already enter the goods market. Use their observed fulfilled quantities and transaction prices to report measured replacement and leave total market-priced private GFCF unobserved. No separate investment or effort intervention is registered.
