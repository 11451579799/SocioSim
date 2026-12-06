use crate::policy::PolicyPrimitives;
use crate::sectors::NUM_SECTORS;
use serde::{Deserialize, Serialize};

/// Implementation-lag channels grouping the 30 `PolicyPrimitives` instruments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyLagChannel {
    MonetaryLiquidity,
    FiscalTaxTransfer,
    PublicInvestment,
    InstitutionalReform,
}

impl PolicyLagChannel {
    pub const ALL: [Self; 4] = [
        Self::MonetaryLiquidity,
        Self::FiscalTaxTransfer,
        Self::PublicInvestment,
        Self::InstitutionalReform,
    ];

    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::MonetaryLiquidity => "货币与应急流动性",
            Self::FiscalTaxTransfer => "财税与转移支付",
            Self::PublicInvestment => "公共投资与市场监管",
            Self::InstitutionalReform => "体制与分配结构",
        }
    }
}

/// Delay before enactment starts (`delay_months`) and linear ramp duration (`ramp_months`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelLagSpec {
    pub delay_months: u8,
    pub ramp_months: u8,
}

impl Default for ChannelLagSpec {
    fn default() -> Self {
        Self {
            delay_months: 0,
            ramp_months: 1,
        }
    }
}

impl ChannelLagSpec {
    pub fn validate(self, name: &str) -> Result<(), String> {
        if self.delay_months > 24 {
            return Err(format!("policy_lag.{name}.delay_months must be in [0, 24]"));
        }
        if self.ramp_months > 24 {
            return Err(format!("policy_lag.{name}.ramp_months must be in [0, 24]"));
        }
        Ok(())
    }
}

/// Distributed-lag and credibility-weighted announcement parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyLagProfile {
    pub monetary_liquidity: ChannelLagSpec,
    pub fiscal_tax_transfer: ChannelLagSpec,
    pub public_investment: ChannelLagSpec,
    pub institutional_reform: ChannelLagSpec,
    pub announcement_effect: bool,
}

impl Default for PolicyLagProfile {
    fn default() -> Self {
        Self::realistic()
    }
}

impl PolicyLagProfile {
    /// Standard realistic implementation lags:
    /// - Monetary/liquidity: enacted 1 month after announcement (`T+1`)
    /// - Fiscal taxes/transfers: 2-month legislative/collection delay (`T+2`)
    /// - Public investment & regulation: 3-month pipeline + 4-month linear ramp (`T+3..T+6`)
    /// - Institutional/distribution reform: 4-month pipeline + 6-month linear ramp (`T+4..T+9`)
    pub const fn realistic() -> Self {
        Self {
            monetary_liquidity: ChannelLagSpec {
                delay_months: 1,
                ramp_months: 1,
            },
            fiscal_tax_transfer: ChannelLagSpec {
                delay_months: 2,
                ramp_months: 1,
            },
            public_investment: ChannelLagSpec {
                delay_months: 3,
                ramp_months: 4,
            },
            institutional_reform: ChannelLagSpec {
                delay_months: 4,
                ramp_months: 6,
            },
            announcement_effect: true,
        }
    }

    pub const fn spec_for(&self, channel: PolicyLagChannel) -> ChannelLagSpec {
        match channel {
            PolicyLagChannel::MonetaryLiquidity => self.monetary_liquidity,
            PolicyLagChannel::FiscalTaxTransfer => self.fiscal_tax_transfer,
            PolicyLagChannel::PublicInvestment => self.public_investment,
            PolicyLagChannel::InstitutionalReform => self.institutional_reform,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        self.monetary_liquidity.validate("monetary_liquidity")?;
        self.fiscal_tax_transfer.validate("fiscal_tax_transfer")?;
        self.public_investment.validate("public_investment")?;
        self.institutional_reform.validate("institutional_reform")?;
        Ok(())
    }
}

/// A single active or queued policy transition for one channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingPolicyChange {
    pub channel: PolicyLagChannel,
    pub announced_tick: u64,
    pub start_tick: u64,
    pub full_tick: u64,
    pub start_policy: PolicyPrimitives,
    pub target_policy: PolicyPrimitives,
}

/// Read-only progress summary exposed in API snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingPolicySummary {
    pub channel: PolicyLagChannel,
    pub label_zh: &'static str,
    pub announced_tick: u64,
    pub start_tick: u64,
    pub full_tick: u64,
    pub remaining_months: u64,
    pub progress_ratio: f64,
}

/// Credibility-weighted forward signals extracted from pending policy announcements.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PolicyAnnouncementSignal {
    pub inflation_expectation_delta: f64,
    pub expected_rate_delta: f64,
    pub expected_corp_tax_delta: f64,
    pub fiscal_impulse_signal: f64,
}

/// Stateful queue tracking commanded policies, active ramps, and completion ticks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyPipelineState {
    pub commanded_policy: Option<PolicyPrimitives>,
    pub pending: Vec<PendingPolicyChange>,
}

impl PolicyPipelineState {
    /// Synchronizes commanded and effective policies immediately with no lag (used at world setup/reset).
    pub fn seed_policy(&mut self, policy: &PolicyPrimitives) {
        self.commanded_policy = Some(policy.clone());
        self.pending.clear();
    }

    /// Enqueues newly commanded channel changes (updating pending targets in place without
    /// starving scheduled enactment), advances active ramps for `next_tick`, and returns
    /// the effective policy for this step.
    pub fn resolve_step(
        &mut self,
        next_tick: u64,
        current_effective: &PolicyPrimitives,
        commanded: &PolicyPrimitives,
        profile: &PolicyLagProfile,
    ) -> PolicyPrimitives {
        let Some(prev_commanded) = self.commanded_policy.as_ref() else {
            // First step of a fresh engine without explicit `seed_policy`:
            // adopt the opening regime immediately so initial setup is not lagged.
            self.commanded_policy = Some(commanded.clone());
            return commanded.clone();
        };
        if self.pending.is_empty() && prev_commanded == commanded {
            self.commanded_policy = Some(commanded.clone());
            return commanded.clone();
        }

        let mut requeue_channels = Vec::new();
        for channel in PolicyLagChannel::ALL {
            if !channel_differs(channel, prev_commanded, commanded) {
                continue;
            }
            if !channel_differs(channel, current_effective, commanded) {
                self.pending.retain(|entry| entry.channel != channel);
                continue;
            }
            if let Some(entry) = self.pending.iter_mut().find(|entry| entry.channel == channel) {
                if next_tick >= entry.full_tick {
                    requeue_channels.push(channel);
                } else {
                    entry.target_policy = commanded.clone();
                }
            } else {
                let spec = profile.spec_for(channel);
                let start_tick = next_tick + u64::from(spec.delay_months);
                let full_tick = start_tick + u64::from(spec.ramp_months.saturating_sub(1));
                self.pending.push(PendingPolicyChange {
                    channel,
                    announced_tick: next_tick,
                    start_tick,
                    full_tick,
                    start_policy: current_effective.clone(),
                    target_policy: commanded.clone(),
                });
            }
        }

        let mut effective = current_effective.clone();
        for entry in &self.pending {
            let spec = profile.spec_for(entry.channel);
            let progress = progress_at_tick(next_tick, entry.start_tick, entry.full_tick, spec.ramp_months);
            apply_channel_blend(
                entry.channel,
                &entry.start_policy,
                &entry.target_policy,
                progress,
                &mut effective,
            );
        }

        self.pending.retain(|entry| next_tick < entry.full_tick);

        for channel in requeue_channels {
            if !channel_differs(channel, &effective, commanded) {
                continue;
            }
            let spec = profile.spec_for(channel);
            let start_tick = next_tick + u64::from(spec.delay_months);
            let full_tick = start_tick + u64::from(spec.ramp_months.saturating_sub(1));
            let entry = PendingPolicyChange {
                channel,
                announced_tick: next_tick,
                start_tick,
                full_tick,
                start_policy: effective.clone(),
                target_policy: commanded.clone(),
            };
            if spec.delay_months == 0 {
                let progress = progress_at_tick(next_tick, start_tick, full_tick, spec.ramp_months);
                apply_channel_blend(
                    channel,
                    &entry.start_policy,
                    &entry.target_policy,
                    progress,
                    &mut effective,
                );
                if next_tick < entry.full_tick {
                    self.pending.push(entry);
                }
            } else {
                self.pending.push(entry);
            }
        }

        self.commanded_policy = Some(commanded.clone());
        effective.sanitize();
        effective
    }

    /// Computes credibility-discounted expectation signals from uncompleted policy announcements.
    pub fn announcement_signal(
        &self,
        next_tick: u64,
        effective: &PolicyPrimitives,
        credibility: f64,
        profile: &PolicyLagProfile,
    ) -> PolicyAnnouncementSignal {
        if !profile.announcement_effect || self.pending.is_empty() {
            return PolicyAnnouncementSignal::default();
        }
        let cred = credibility.clamp(0.0, 1.0);
        let mut signal = PolicyAnnouncementSignal::default();
        for change in &self.pending {
            let remaining = change.full_tick.saturating_sub(next_tick) as f64;
            let weight = cred * (-remaining / 6.0).exp();
            match change.channel {
                PolicyLagChannel::MonetaryLiquidity => {
                    let d_rate = change.target_policy.policy_interest_rate - effective.policy_interest_rate;
                    signal.expected_rate_delta += weight * d_rate;
                    signal.inflation_expectation_delta += -weight * 0.03 * d_rate;
                }
                PolicyLagChannel::FiscalTaxTransfer => {
                    let d_corp = change.target_policy.corp_tax_rate - effective.corp_tax_rate;
                    let d_vat = change.target_policy.vat_rate - effective.vat_rate;
                    let d_welfare =
                        change.target_policy.welfare_transfer_share - effective.welfare_transfer_share;
                    signal.expected_corp_tax_delta += weight * d_corp;
                    signal.inflation_expectation_delta += weight * (0.04 * d_vat + 0.02 * d_welfare);
                }
                PolicyLagChannel::PublicInvestment => {
                    let d_pub =
                        change.target_policy.public_investment_share - effective.public_investment_share;
                    signal.fiscal_impulse_signal += weight * d_pub;
                    signal.inflation_expectation_delta += weight * 0.025 * d_pub;
                }
                PolicyLagChannel::InstitutionalReform => {}
            }
        }
        signal.inflation_expectation_delta = signal.inflation_expectation_delta.clamp(-0.005, 0.005);
        signal.expected_rate_delta = signal.expected_rate_delta.clamp(-0.10, 0.10);
        signal.expected_corp_tax_delta = signal.expected_corp_tax_delta.clamp(-0.30, 0.30);
        signal.fiscal_impulse_signal = signal.fiscal_impulse_signal.clamp(-0.20, 0.20);
        signal
    }

    /// Formats pending/active policy ramps for UI/API inspection as of `current_tick`.
    pub fn summaries(&self, current_tick: u64, profile: &PolicyLagProfile) -> Vec<PendingPolicySummary> {
        self.pending
            .iter()
            .map(|entry| {
                let spec = profile.spec_for(entry.channel);
                let progress_ratio = progress_at_tick(
                    current_tick,
                    entry.start_tick,
                    entry.full_tick,
                    spec.ramp_months,
                );
                PendingPolicySummary {
                    channel: entry.channel,
                    label_zh: entry.channel.label_zh(),
                    announced_tick: entry.announced_tick,
                    start_tick: entry.start_tick,
                    full_tick: entry.full_tick,
                    remaining_months: entry.full_tick.saturating_sub(current_tick),
                    progress_ratio,
                }
            })
            .collect()
    }
}

fn progress_at_tick(tick: u64, start_tick: u64, full_tick: u64, ramp_months: u8) -> f64 {
    if tick < start_tick {
        0.0
    } else if ramp_months <= 1 || tick >= full_tick {
        1.0
    } else {
        ((tick - start_tick + 1) as f64 / f64::from(ramp_months)).clamp(0.0, 1.0)
    }
}

const EPS: f64 = 1e-12;

fn slice_differs(a: &[f64; NUM_SECTORS], b: &[f64; NUM_SECTORS]) -> bool {
    a.iter().zip(b.iter()).any(|(x, y)| (x - y).abs() > EPS)
}

fn channel_differs(channel: PolicyLagChannel, a: &PolicyPrimitives, b: &PolicyPrimitives) -> bool {
    match channel {
        PolicyLagChannel::MonetaryLiquidity => {
            (a.policy_interest_rate - b.policy_interest_rate).abs() > EPS
                || (a.reserve_requirement - b.reserve_requirement).abs() > EPS
                || (a.lolr_facility_cap - b.lolr_facility_cap).abs() > EPS
                || slice_differs(&a.bailout_rate, &b.bailout_rate)
                || (a.policy_credit_quota - b.policy_credit_quota).abs() > EPS
        }
        PolicyLagChannel::FiscalTaxTransfer => {
            (a.income_tax_base - b.income_tax_base).abs() > EPS
                || (a.income_tax_progressivity - b.income_tax_progressivity).abs() > EPS
                || (a.corp_tax_rate - b.corp_tax_rate).abs() > EPS
                || (a.vat_rate - b.vat_rate).abs() > EPS
                || (a.carbon_tax_rate - b.carbon_tax_rate).abs() > EPS
                || (a.welfare_transfer_share - b.welfare_transfer_share).abs() > EPS
        }
        PolicyLagChannel::PublicInvestment => {
            (a.public_investment_share - b.public_investment_share).abs() > EPS
                || (a.telemetry_investment - b.telemetry_investment).abs() > EPS
                || (a.car_minimum - b.car_minimum).abs() > EPS
                || (a.lcr_minimum - b.lcr_minimum).abs() > EPS
                || (a.bankruptcy_equity_threshold - b.bankruptcy_equity_threshold).abs() > EPS
                || (a.stock_market_openness - b.stock_market_openness).abs() > EPS
                || slice_differs(&a.admin_price_weight, &b.admin_price_weight)
                || slice_differs(&a.guided_price, &b.guided_price)
                || slice_differs(&a.rationing_weight, &b.rationing_weight)
                || (a.price_band_limit - b.price_band_limit).abs() > EPS
        }
        PolicyLagChannel::InstitutionalReform => {
            (a.share_capital - b.share_capital).abs() > EPS
                || (a.share_labor - b.share_labor).abs() > EPS
                || (a.share_state - b.share_state).abs() > EPS
                || (a.workplace_democracy - b.workplace_democracy).abs() > EPS
                || (a.centralization_degree - b.centralization_degree).abs() > EPS
                || (a.audit_probability - b.audit_probability).abs() > EPS
                || (a.audit_penalty_mult - b.audit_penalty_mult).abs() > EPS
                || (a.ratchet_coefficient - b.ratchet_coefficient).abs() > EPS
                || (a.whistleblower_bounty - b.whistleblower_bounty).abs() > EPS
        }
    }
}

fn blend_scalar(start: f64, target: f64, progress: f64) -> f64 {
    start + progress * (target - start)
}

fn blend_array(
    start: &[f64; NUM_SECTORS],
    target: &[f64; NUM_SECTORS],
    progress: f64,
) -> [f64; NUM_SECTORS] {
    std::array::from_fn(|s| blend_scalar(start[s], target[s], progress))
}

fn apply_channel_blend(
    channel: PolicyLagChannel,
    start: &PolicyPrimitives,
    target: &PolicyPrimitives,
    progress: f64,
    out: &mut PolicyPrimitives,
) {
    match channel {
        PolicyLagChannel::MonetaryLiquidity => {
            out.policy_interest_rate =
                blend_scalar(start.policy_interest_rate, target.policy_interest_rate, progress);
            out.reserve_requirement =
                blend_scalar(start.reserve_requirement, target.reserve_requirement, progress);
            out.lolr_facility_cap =
                blend_scalar(start.lolr_facility_cap, target.lolr_facility_cap, progress);
            out.bailout_rate = blend_array(&start.bailout_rate, &target.bailout_rate, progress);
            out.policy_credit_quota =
                blend_scalar(start.policy_credit_quota, target.policy_credit_quota, progress);
        }
        PolicyLagChannel::FiscalTaxTransfer => {
            out.income_tax_base =
                blend_scalar(start.income_tax_base, target.income_tax_base, progress);
            out.income_tax_progressivity = blend_scalar(
                start.income_tax_progressivity,
                target.income_tax_progressivity,
                progress,
            );
            out.corp_tax_rate = blend_scalar(start.corp_tax_rate, target.corp_tax_rate, progress);
            out.vat_rate = blend_scalar(start.vat_rate, target.vat_rate, progress);
            out.carbon_tax_rate =
                blend_scalar(start.carbon_tax_rate, target.carbon_tax_rate, progress);
            out.welfare_transfer_share = blend_scalar(
                start.welfare_transfer_share,
                target.welfare_transfer_share,
                progress,
            );
        }
        PolicyLagChannel::PublicInvestment => {
            out.public_investment_share = blend_scalar(
                start.public_investment_share,
                target.public_investment_share,
                progress,
            );
            out.telemetry_investment = blend_scalar(
                start.telemetry_investment,
                target.telemetry_investment,
                progress,
            );
            out.car_minimum = blend_scalar(start.car_minimum, target.car_minimum, progress);
            out.lcr_minimum = blend_scalar(start.lcr_minimum, target.lcr_minimum, progress);
            out.bankruptcy_equity_threshold = blend_scalar(
                start.bankruptcy_equity_threshold,
                target.bankruptcy_equity_threshold,
                progress,
            );
            out.stock_market_openness = blend_scalar(
                start.stock_market_openness,
                target.stock_market_openness,
                progress,
            );
            out.admin_price_weight =
                blend_array(&start.admin_price_weight, &target.admin_price_weight, progress);
            out.guided_price = blend_array(&start.guided_price, &target.guided_price, progress);
            out.rationing_weight =
                blend_array(&start.rationing_weight, &target.rationing_weight, progress);
            out.price_band_limit =
                blend_scalar(start.price_band_limit, target.price_band_limit, progress);
        }
        PolicyLagChannel::InstitutionalReform => {
            let cap = blend_scalar(start.share_capital, target.share_capital, progress).max(0.0);
            let lab = blend_scalar(start.share_labor, target.share_labor, progress).max(0.0);
            let st = blend_scalar(start.share_state, target.share_state, progress).max(0.0);
            let sum = cap + lab + st;
            if sum > 1e-12 {
                out.share_capital = cap / sum;
                out.share_labor = lab / sum;
                out.share_state = st / sum;
            }
            out.workplace_democracy =
                blend_scalar(start.workplace_democracy, target.workplace_democracy, progress);
            out.centralization_degree = blend_scalar(
                start.centralization_degree,
                target.centralization_degree,
                progress,
            );
            out.audit_probability =
                blend_scalar(start.audit_probability, target.audit_probability, progress);
            out.audit_penalty_mult =
                blend_scalar(start.audit_penalty_mult, target.audit_penalty_mult, progress);
            out.ratchet_coefficient =
                blend_scalar(start.ratchet_coefficient, target.ratchet_coefficient, progress);
            out.whistleblower_bounty =
                blend_scalar(start.whistleblower_bounty, target.whistleblower_bounty, progress);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AblationConfig, OgasPlanner, PresetSuite, SimulationEngine};

    #[test]
    fn continuous_monthly_monetary_updates_enact_without_starvation() {
        let mut pipeline = PolicyPipelineState::default();
        let profile = PolicyLagProfile::realistic();
        let base = PolicyPrimitives::default();
        pipeline.seed_policy(&base);

        let mut eff = base.clone();
        let rates = [0.04, 0.05, 0.06, 0.06];
        let mut observed = Vec::new();
        for (i, rate) in rates.into_iter().enumerate() {
            let mut cmd = base.clone();
            cmd.policy_interest_rate = rate;
            eff = pipeline.resolve_step((i + 1) as u64, &eff, &cmd, &profile);
            observed.push(eff.policy_interest_rate);
        }

        assert!((observed[0] - base.policy_interest_rate).abs() < 1e-12);
        assert!((observed[1] - 0.04).abs() < 1e-12);
        assert!((observed[2] - 0.05).abs() < 1e-12);
        assert!((observed[3] - 0.06).abs() < 1e-12);
        assert!(pipeline.pending.is_empty());
    }

    #[test]
    fn continuous_monthly_public_investment_updates_begin_ramping_at_delay_boundary() {
        let mut pipeline = PolicyPipelineState::default();
        let profile = PolicyLagProfile::realistic();
        let base = PolicyPrimitives::default();
        pipeline.seed_policy(&base);

        let mut eff = base.clone();
        let mut observed = Vec::new();
        for tick in 1..=5_u64 {
            let mut cmd = base.clone();
            cmd.admin_price_weight[0] = (base.admin_price_weight[0] + 0.05 * tick as f64).min(1.0);
            eff = pipeline.resolve_step(tick, &eff, &cmd, &profile);
            observed.push(eff.admin_price_weight[0]);
        }

        assert!((observed[0] - base.admin_price_weight[0]).abs() < 1e-12);
        assert!((observed[1] - base.admin_price_weight[0]).abs() < 1e-12);
        assert!((observed[2] - base.admin_price_weight[0]).abs() < 1e-12);
        // At tick 4 (T+3): 25% of ramp toward tick-4 commanded value (0.05 + 0.20 = 0.25) -> 0.10.
        assert!((observed[3] - 0.10).abs() < 1e-12);
        assert!(observed[4] > observed[3]);
    }

    #[test]
    fn ogas_planner_diverges_from_constant_market_within_five_ticks_under_realistic_lag() {
        let suite = PresetSuite::by_id("reality_policy_candidate").unwrap();
        let mut market = SimulationEngine::new(42, AblationConfig::default());
        suite.apply_physics(&mut market).unwrap();
        market.seed_policy(suite.policy.clone());

        let mut ogas = market.fork();
        let opening_policy = suite.policy.clone();
        let mut ogas_policy = opening_policy.clone();
        let planner = OgasPlanner::default();

        let mut market_gdps = Vec::new();
        let mut ogas_gdps = Vec::new();
        for _ in 0..5 {
            market_gdps.push(market.step(opening_policy.clone()).unwrap().real_gdp);
            let ceilings = std::array::from_fn(|s| {
                ogas.state.ledger.firm_capital_stock[s] / ogas.state.tech.capital_coeff[s]
            });
            let plan = planner.compute_plan(
                &ogas.state.tech,
                &ogas.state.demand,
                &ceilings,
                ogas.state.total_labor_force * 0.92,
                &ogas_policy,
            );
            ogas_policy = plan.policy;
            ogas_gdps.push(ogas.step(ogas_policy.clone()).unwrap().real_gdp);
        }

        assert_ne!(ogas.state.policy, market.state.policy);
        assert!((ogas_gdps[4] - market_gdps[4]).abs() > 1e-6);
    }
}
