use crate::physics::WorldPhysics;
use crate::policy::PolicyPrimitives;
use crate::policy_lag::PolicyAnnouncementSignal;
use crate::sectors::NUM_SECTORS;
use crate::sfc::SfcLedger;
use serde::{Deserialize, Serialize};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

const fn unit_variance() -> f64 { 1.0 }

fn standard_normal(rng: &mut ChaCha8Rng) -> f64 {
    let u1 = rng.random::<f64>().max(f64::MIN_POSITIVE);
    let u2 = rng.random::<f64>();
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FinanceStepMetrics {
    pub stock_index: f64,
    #[serde(default)]
    pub stock_open: f64,
    #[serde(default)]
    pub stock_high: f64,
    #[serde(default)]
    pub stock_low: f64,
    pub fundamental_value: f64,
    pub chartist_share: f64,
    pub mean_tobin_q: f64,
    pub mean_efp: f64,
    pub financial_stress_index: f64,
    pub minsky_ponzi_share: f64,
    pub npl_ratio: f64,
    pub hhi_concentration: f64,
    pub order_flow: f64,
    pub turnover: f64,
    pub fundamentalist_order: f64,
    pub chartist_order: f64,
    pub price_log_change: f64,
}

/// Brock-Hommes (1998) heterogeneous-beliefs equity market +
/// Bernanke-Gertler-Gilchrist (1999) financial accelerator + Minsky fragility.
/// Continuously modulated by `PolicyPrimitives::stock_market_openness` (no regime switches).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceState {
    pub stock_index: f64,
    #[serde(default = "unit_variance")]
    pub market_variance: f64,
    #[serde(skip)]
    pub last_news_jump: bool,
    pub prev_stock_index: f64,
    pub fundamental_value: f64,
    pub chartist_share: f64,
    pub fundamentalist_profit: f64,
    pub chartist_profit: f64,
    pub sector_tobin_q: [f64; NUM_SECTORS],
    pub sector_efp: [f64; NUM_SECTORS],
    pub sector_invest_boost: [f64; NUM_SECTORS],
    pub minsky_ponzi_share: f64,
    pub hhi_concentration: f64,
    #[serde(default)]
    pub order_flow: f64,
    #[serde(default)]
    pub turnover: f64,
    #[serde(default)]
    pub fundamentalist_order: f64,
    #[serde(default)]
    pub chartist_order: f64,
    #[serde(default)]
    pub price_log_change: f64,
}

impl Default for FinanceState {
    fn default() -> Self {
        Self {
            stock_index: 100.0,
            market_variance: 1.0,
            last_news_jump: false,
            prev_stock_index: 100.0,
            fundamental_value: 100.0,
            chartist_share: 0.35,
            fundamentalist_profit: 0.0,
            chartist_profit: 0.0,
            sector_tobin_q: [1.0; NUM_SECTORS],
            sector_efp: [0.015; NUM_SECTORS],
            sector_invest_boost: [0.0; NUM_SECTORS],
            minsky_ponzi_share: 0.12,
            hhi_concentration: 0.18,
            order_flow: 0.0,
            turnover: 0.0,
            fundamentalist_order: 0.0,
            chartist_order: 0.0,
            price_log_change: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FinanceStepInput<'a> {
    pub policy: &'a PolicyPrimitives,
    pub ledger: &'a SfcLedger,
    pub nominal_gdp: f64,
    pub real_gdp: f64,
    pub cpi: f64,
    pub total_net_surplus: f64,
    pub panic_shock_intensity: f64,
    pub npl_ratio: f64,
    pub enabled: bool,
}

impl FinanceState {
    pub fn step(&mut self, input: FinanceStepInput<'_>) -> FinanceStepMetrics {
        self.step_with_physics(input, &WorldPhysics::legacy(), 176.0, 0, 0)
    }

    pub(crate) fn step_with_physics(
        &mut self,
        input: FinanceStepInput<'_>,
        physics: &WorldPhysics,
        benchmark_gdp: f64,
        world_seed: u64,
        tick: u64,
    ) -> FinanceStepMetrics {
        self.step_with_physics_and_announcement(
            input,
            physics,
            benchmark_gdp,
            world_seed,
            tick,
            PolicyAnnouncementSignal::default(),
        )
    }

    pub(crate) fn step_with_physics_and_announcement(
        &mut self,
        input: FinanceStepInput<'_>,
        physics: &WorldPhysics,
        benchmark_gdp: f64,
        world_seed: u64,
        tick: u64,
        announcement: PolicyAnnouncementSignal,
    ) -> FinanceStepMetrics {
        let FinanceStepInput {
            policy,
            ledger,
            nominal_gdp: _,
            real_gdp,
            cpi,
            total_net_surplus,
            panic_shock_intensity,
            npl_ratio,
            enabled,
        } = input;
        let openness = policy.stock_market_openness.clamp(0.0, 1.0);
        if !enabled {
            self.sector_tobin_q = [1.0; NUM_SECTORS];
            self.sector_efp = [0.015; NUM_SECTORS];
            self.sector_invest_boost = [0.0; NUM_SECTORS];
            return FinanceStepMetrics {
                stock_index: self.stock_index,
                stock_open: self.stock_index,
                stock_high: self.stock_index,
                stock_low: self.stock_index,
                fundamental_value: self.fundamental_value,
                chartist_share: self.chartist_share,
                mean_tobin_q: 1.0,
                mean_efp: 0.015,
                financial_stress_index: 0.0,
                minsky_ponzi_share: self.minsky_ponzi_share,
                npl_ratio,
                hhi_concentration: self.hhi_concentration,
                order_flow: 0.0,
                turnover: 0.0,
                fundamentalist_order: 0.0,
                chartist_order: 0.0,
                price_log_change: 0.0,
            };
        }

        // 1. Fundamental anchor is measured in base-period currency. CPI converts
        // nominal operating surplus back to real units; real GDP supplies the
        // comparable activity anchor directly. Equity valuation capitalizes the
        // after-tax share of residual cash flows accruing to capital owners,
        // normalized to 1.0 at the default policy benchmark (share_capital=0.65, corp_tax=0.22).
        const BASE_CAPITAL_CLAIM: f64 = 0.65 * (1.0 - 0.22);
        let capital_claim = policy.share_capital * (1.0 - policy.corp_tax_rate);
        let equity_claim_mult = (0.35 + 0.65 * (capital_claim / BASE_CAPITAL_CLAIM)).clamp(0.35, 1.55);
        let (rate_discount, gdp_anchor) = if announcement == PolicyAnnouncementSignal::default() {
            let rate_discount =
                1.0 / (1.0 + (policy.policy_interest_rate - 0.035) * 2.5).max(0.5);
            let gdp_anchor = 100.0
                * (real_gdp / benchmark_gdp.max(1.0)).clamp(0.2, 8.0)
                * rate_discount
                * equity_claim_mult;
            (rate_discount, gdp_anchor)
        } else {
            let fwd_rate =
                (policy.policy_interest_rate + announcement.expected_rate_delta).clamp(0.0, 0.25);
            let fwd_earnings_mult = (1.0 - 0.5 * announcement.expected_corp_tax_delta
                + 0.6 * announcement.fiscal_impulse_signal)
                .clamp(0.75, 1.35);
            let rate_discount = 1.0 / (1.0 + (fwd_rate - 0.035) * 2.5).max(0.5);
            let gdp_anchor = 100.0
                * (real_gdp / benchmark_gdp.max(1.0)).clamp(0.2, 8.0)
                * rate_discount
                * equity_claim_mult
                * fwd_earnings_mult;
            (rate_discount, gdp_anchor)
        };
        let _ = rate_discount;
        let surplus_anchor =
            ((total_net_surplus / cpi.max(0.1)) / 100.0 * equity_claim_mult).clamp(-15.0, 30.0);
        self.fundamental_value = (0.94 * self.fundamental_value
            + 0.06 * (gdp_anchor + surplus_anchor))
            .clamp(10.0, 2000.0);

        // 2. Brock-Hommes (1998) heterogeneous expectations & logistic belief switching
        let last_return = ((self.stock_index - self.prev_stock_index)
            / self.prev_stock_index.max(1.0))
        .clamp(-0.20, 0.20);
        let exp_fundamental = self.stock_index + 0.25 * (self.fundamental_value - self.stock_index);
        let panic_drag = -0.14 * panic_shock_intensity.clamp(0.0, 1.0);
        let exp_chartist = self.stock_index * (1.0 + 1.35 * last_return + panic_drag);

        // Intensity of choice scales with stock_market_openness
        let beta = 4.0 * physics.brock_hommes_beta * openness;
        let diff = (self.chartist_profit - self.fundamentalist_profit).clamp(-5.0, 5.0);
        self.chartist_share = (1.0 / (1.0 + (-beta * diff).exp())).clamp(0.05, 0.95);

        // The two trader populations submit signed demands relative to the
        // current price. Net flow moves price; gross demand records turnover.
        let fundamental_demand = (exp_fundamental - self.stock_index) / self.stock_index.max(1.0);
        let chartist_demand = (exp_chartist - self.stock_index) / self.stock_index.max(1.0);
        self.fundamentalist_order = fundamental_demand.clamp(-0.50, 0.50);
        self.chartist_order = chartist_demand.clamp(-0.50, 0.50);
        self.order_flow = ((1.0 - self.chartist_share) * self.fundamentalist_order
            + self.chartist_share * self.chartist_order)
            .clamp(-0.50, 0.50);
        self.turnover = ((1.0 - self.chartist_share) * fundamental_demand.abs()
            + self.chartist_share * chartist_demand.abs())
        .clamp(0.0, 0.50);
        // BH98-style market-maker clearing: log-price changes are proportional
        // to signed excess demand. The fundamentalist forecast is one trader
        // signal; market capitalization is never booked as a cash flow.
        const PRICE_IMPACT_LAMBDA: f64 = 0.20;
        self.price_log_change =
            (PRICE_IMPACT_LAMBDA * openness * self.order_flow).clamp(-0.10, 0.10);
        let stock_open = self.stock_index;
        let mut stochastic_return = 0.0;
        let mut bridge_rng = None;
        self.last_news_jump = false;
        if physics.market_volatility_scale > 0.0 {
            // Dedicated tick stream: the engine RNG and all other markets are untouched.
            let seed = world_seed ^ tick.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xC3A5_C85C_97CB_3127;
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let sigma = 0.020 * physics.market_volatility_scale * self.market_variance.sqrt();
            let z = standard_normal(&mut rng);
            stochastic_return = sigma * z;
            // Bernoulli form of a Poisson arrival with monthly intensity lambda.
            let lambda = 0.025 * physics.market_news_jump_intensity;
            if rng.random::<f64>() < -(-lambda).exp_m1() {
                self.last_news_jump = true;
                let u = rng.random::<f64>() - 0.5;
                stochastic_return += -0.045 * physics.market_volatility_scale
                    * u.signum() * (1.0 - 2.0 * u.abs()).ln();
            }
            let persistence = physics.market_volatility_clustering;
            self.market_variance = ((1.0 - persistence) + persistence * (0.92 * self.market_variance + 0.08 * z * z))
                .clamp(0.25, 4.0);
            bridge_rng = Some(rng);
        }
        self.price_log_change += stochastic_return;
        let next_index = (self.stock_index * self.price_log_change.exp()).clamp(10.0, 2000.0);
        let (stock_high, stock_low) = if let Some(mut rng) = bridge_rng {
            // Twenty-four conditional Brownian-bridge points approximate the
            // intra-month extremes between the actual monthly endpoints.
            let start = stock_open.ln();
            let end = next_index.ln();
            let bridge_sigma = 0.020 * physics.market_volatility_scale * self.market_variance.sqrt();
            let mut high = stock_open.max(next_index);
            let mut low = stock_open.min(next_index);
            for i in 1..=24 {
                let t = i as f64 / 25.0;
                let sampled = ((1.0 - t) * start + t * end
                    + bridge_sigma * (t * (1.0 - t)).sqrt() * standard_normal(&mut rng)).exp()
                    .clamp(10.0, 2000.0);
                high = high.max(sampled);
                low = low.min(sampled);
            }
            (high, low)
        } else { (next_index, next_index) };

        let realized_gain = (next_index - self.stock_index) / self.stock_index.max(1.0);
        let f_err = ((exp_fundamental - next_index) / self.stock_index.max(1.0)).abs();
        let c_err = ((exp_chartist - next_index) / self.stock_index.max(1.0)).abs();
        self.fundamentalist_profit =
            0.85 * self.fundamentalist_profit + (realized_gain - 0.5 * f_err);
        self.chartist_profit = 0.85 * self.chartist_profit + (realized_gain - 0.5 * c_err - 0.002);

        self.prev_stock_index = self.stock_index;
        self.stock_index = next_index;

        // 3. BGG (1999) Financial Accelerator: Tobin's Q -> Net Worth -> External Finance Premium
        let market_q = (self.stock_index / self.fundamental_value.max(1.0)).clamp(0.45, 2.2);
        let mut sum_q = 0.0;
        let mut sum_efp = 0.0;
        let mut sum_lev = 0.0;
        // Above the normal fragility range, lenders charge more for rollover risk.
        let fragility_spread = 0.10 * (self.minsky_ponzi_share - 0.30).max(0.0);

        for s in 0..NUM_SECTORS {
            let q_s = (1.0 + openness * (market_q - 1.0)).clamp(0.5, 2.0);
            self.sector_tobin_q[s] = q_s;

            let k_val = ledger.firm_capital_stock[s] * q_s;
            let net_worth =
                (k_val + ledger.firm_deposits[s].to_f64() - ledger.bank_loans[s].to_f64()).max(1.0);
            let leverage = (ledger.bank_loans[s].to_f64() / net_worth).clamp(0.0, 5.0);
            sum_lev += leverage;

            // BGG log-linear schedule around full self-finance: the gross
            // premium rises with required external funds relative to net worth.
            let balance_sheet_spread =
                (physics.external_finance_elasticity * leverage.ln_1p()).exp_m1();
            let efp = (0.005
                + 0.025 * balance_sheet_spread * (0.4 + 0.6 * openness)
                + 0.35 * npl_ratio
                + fragility_spread
                + 0.045 * panic_shock_intensity.clamp(0.0, 1.0))
            .clamp(0.002, 0.28);
            self.sector_efp[s] = efp;
            self.sector_invest_boost[s] =
                (0.004 * (q_s - 1.0) - 0.08 * (efp - 0.015)).clamp(-0.006, 0.008);

            sum_q += q_s;
            sum_efp += efp;
        }

        let mean_tobin_q = sum_q / NUM_SECTORS as f64;
        let mean_efp = sum_efp / NUM_SECTORS as f64;
        let mean_lev = sum_lev / NUM_SECTORS as f64;

        // 4. Minsky Ponzi Fragility (low rates + high leverage drift into speculative/Ponzi)
        let target_ponzi = ((mean_lev * 0.28)
            + (0.06 - policy.policy_interest_rate).max(0.0) * 1.5
            + 0.20 * self.chartist_share)
            .clamp(0.04, 0.75);
        self.minsky_ponzi_share =
            (0.92 * self.minsky_ponzi_share + 0.08 * target_ponzi).clamp(0.04, 0.75);

        // Ratcheting capital concentration (HHI) under downturns / hard liquidation
        let financial_stress_index =
            ((mean_efp - 0.015) * 10.0 + (1.0 - mean_tobin_q).max(0.0) + npl_ratio * 6.0)
                .clamp(0.0, 2.0);
        let mkt_concentration_drift =
            (0.0008 * financial_stress_index * (1.0 - policy.share_state)).max(0.0);
        self.hhi_concentration =
            (self.hhi_concentration + mkt_concentration_drift).clamp(0.15, 0.85);

        FinanceStepMetrics {
            stock_index: self.stock_index,
            stock_open: if physics.market_volatility_scale > 0.0 { stock_open } else { self.stock_index },
            stock_high,
            stock_low,
            fundamental_value: self.fundamental_value,
            chartist_share: self.chartist_share,
            mean_tobin_q,
            mean_efp,
            financial_stress_index,
            minsky_ponzi_share: self.minsky_ponzi_share,
            npl_ratio,
            hhi_concentration: self.hhi_concentration,
            order_flow: self.order_flow,
            turnover: self.turnover,
            fundamentalist_order: self.fundamentalist_order,
            chartist_order: self.chartist_order,
            price_log_change: self.price_log_change,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixed::Money;
    use crate::sfc::Account;

    #[test]
    fn equity_price_blends_mean_reversion_and_momentum_then_updates_fitness() {
        let ledger = SfcLedger::new_balanced([50.0; NUM_SECTORS]);
        let mut finance = FinanceState {
            stock_index: 110.0,
            prev_stock_index: 100.0,
            ..FinanceState::default()
        };
        let mut closed = finance.clone();
        let mut calm = finance.clone();
        let policy = PolicyPrimitives {
            stock_market_openness: 1.0,
            ..Default::default()
        };
        let closed_policy = PolicyPrimitives {
            stock_market_openness: 0.0,
            ..policy.clone()
        };
        let input = FinanceStepInput {
            policy: &policy,
            ledger: &ledger,
            nominal_gdp: 176.0,
            real_gdp: 176.0,
            cpi: 1.0,
            total_net_surplus: 0.0,
            panic_shock_intensity: 0.0,
            npl_ratio: 0.0,
            enabled: true,
        };
        let open_report = finance.step(input);
        let closed_report = closed.step(FinanceStepInput {
            policy: &closed_policy,
            ..input
        });
        let panic_input = FinanceStepInput {
            panic_shock_intensity: 1.0,
            ..input
        };
        let panic_report = calm.step(panic_input);
        let open_stock_index = 110.0 * (0.20 * open_report.order_flow).exp();
        assert!((open_report.stock_index - open_stock_index).abs() < 1e-10);
        assert!((open_report.price_log_change - 0.20 * open_report.order_flow).abs() < 1e-10);
        assert_eq!(closed_report.stock_index, 110.0);
        assert!(panic_report.stock_index.is_finite());
        let price_return = (open_stock_index - 110.0) / 110.0;
        let fundamental_error =
            (110.0 * (1.0 + open_report.fundamentalist_order) - open_stock_index).abs() / 110.0;
        let chartist_error =
            (110.0 * (1.0 + open_report.chartist_order) - open_stock_index).abs() / 110.0;
        assert!(
            (finance.fundamentalist_profit - (price_return - 0.5 * fundamental_error)).abs()
                < 1e-10
        );
        assert!(
            (finance.chartist_profit - (price_return - 0.5 * chartist_error - 0.002)).abs() < 1e-10
        );

        let mut low_chartist = FinanceState {
            stock_index: 110.0,
            prev_stock_index: 100.0,
            chartist_profit: -0.5,
            ..FinanceState::default()
        };
        let low_chartist_report = low_chartist.step(input);
        assert!(low_chartist_report.chartist_share < open_report.chartist_share);
        assert!(low_chartist_report.stock_index < open_report.stock_index);
        eprintln!(
            "equity forecast fixture: closed={:.3}, open momentum={:.3}, open panic={:.3}, low-chartist momentum={:.3} at chartist share {:.6}",
            closed_report.stock_index, open_report.stock_index, panic_report.stock_index,
            low_chartist_report.stock_index, low_chartist_report.chartist_share
        );
    }

    #[test]
    fn stock_market_openness_modulates_tobin_q_and_efp_continuously() {
        let ledger = SfcLedger::new_balanced([50.0; NUM_SECTORS]);
        let mut closed_fin = FinanceState::default();
        let mut open_fin = FinanceState::default();

        let p_closed = PolicyPrimitives {
            stock_market_openness: 0.0,
            ..Default::default()
        };
        let p_open = PolicyPrimitives {
            stock_market_openness: 1.0,
            ..Default::default()
        };

        let m_closed = closed_fin.step(FinanceStepInput {
            policy: &p_closed,
            ledger: &ledger,
            nominal_gdp: 360.0,
            real_gdp: 360.0,
            cpi: 1.0,
            total_net_surplus: 40.0,
            panic_shock_intensity: 0.0,
            npl_ratio: 0.0,
            enabled: true,
        });
        let m_open = open_fin.step(FinanceStepInput {
            policy: &p_open,
            ledger: &ledger,
            nominal_gdp: 360.0,
            real_gdp: 360.0,
            cpi: 1.0,
            total_net_surplus: 40.0,
            panic_shock_intensity: 0.0,
            npl_ratio: 0.0,
            enabled: true,
        });

        assert!((m_closed.mean_tobin_q - 1.0).abs() < 1e-9);
        assert!(m_open.mean_efp > m_closed.mean_efp);
        assert!(m_open.stock_index.is_finite() && m_closed.stock_index.is_finite());
    }

    #[test]
    fn depleted_net_worth_raises_sector_efp_and_lowers_investment() {
        let policy = PolicyPrimitives::default();
        let calm_ledger = SfcLedger::new_balanced([50.0; NUM_SECTORS]);
        let mut distressed_ledger = calm_ledger.clone();
        let new_debt = Money::from_f64(60.0);
        distressed_ledger.post_loan(0, new_debt).unwrap();
        distressed_ledger.transfer_deposits(Account::Firm(0), Account::Government, new_debt);
        let input = FinanceStepInput {
            policy: &policy,
            ledger: &calm_ledger,
            nominal_gdp: 176.0,
            real_gdp: 176.0,
            cpi: 1.0,
            total_net_surplus: 0.0,
            panic_shock_intensity: 0.0,
            npl_ratio: 0.0,
            enabled: true,
        };
        let mut calm = FinanceState::default();
        let mut distressed = calm.clone();
        let calm_report = calm.step(input);
        let distressed_report = distressed.step(FinanceStepInput {
            ledger: &distressed_ledger,
            ..input
        });
        assert_eq!(calm_report.mean_tobin_q, distressed_report.mean_tobin_q);
        assert!(distressed.sector_efp[0] > calm.sector_efp[0]);
        assert_eq!(distressed.sector_efp[1], calm.sector_efp[1]);
        assert!(distressed.sector_invest_boost[0] < calm.sector_invest_boost[0]);
        assert!(distressed_report.minsky_ponzi_share > calm_report.minsky_ponzi_share);
        assert_eq!(distressed_ledger.net_financial_assets_raw().unwrap(), 0);
    }
}
