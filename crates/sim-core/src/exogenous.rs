use crate::engine::ExogenousShock;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, Default)]
pub struct ExternalShockProcess {
    elevated_global_stress: bool,
}

struct ShockRule {
    shock: ExogenousShock,
    annual_rates: [f64; 2],
    duration_months: (u64, u64),
}

// Scenario assumptions for economy-wide events. Rates are annual arrivals in
// calm and elevated global stress. Global recessions are on a decadal scale,
// with durations of roughly 2–5 quarters (World Bank Global Monthly, Dec. 2022).
const RULES: [ShockRule; 6] = [
    ShockRule {
        shock: ExogenousShock::AgriDrought,
        annual_rates: [0.014, 0.014],
        duration_months: (4, 10),
    },
    ShockRule {
        shock: ExogenousShock::EnergyEmbargo,
        annual_rates: [0.010, 0.036],
        duration_months: (3, 12),
    },
    ShockRule {
        shock: ExogenousShock::FinancialPanic,
        annual_rates: [0.016, 0.055],
        duration_months: (2, 7),
    },
    ShockRule {
        shock: ExogenousShock::AiAutomationSurge,
        annual_rates: [0.010, 0.010],
        duration_months: (12, 24),
    },
    ShockRule {
        shock: ExogenousShock::GlobalRecession,
        annual_rates: [0.060, 0.320],
        duration_months: (6, 15),
    },
    ShockRule {
        shock: ExogenousShock::GlobalSupplyChainShock,
        annual_rates: [0.008, 0.030],
        duration_months: (3, 9),
    },
];

impl ExternalShockProcess {
    /// Draws the external event for one simulated month. Advance even when
    /// automatic application is disabled so the external regime follows the clock.
    pub fn advance(&mut self, world_seed: u64, month: u64) -> Option<(ExogenousShock, u64)> {
        let mut rng = ChaCha8Rng::seed_from_u64(world_seed ^ 0xB7E1_5162_8AED_2A6B);
        rng.set_stream(month);

        // The two regimes average 10 years and 15 months respectively.
        let switch_probability = if self.elevated_global_stress {
            1.0 / 15.0
        } else {
            1.0 / 120.0
        };
        if rng.random::<f64>() < switch_probability {
            self.elevated_global_stress = !self.elevated_global_stress;
        }

        let regime = usize::from(self.elevated_global_stress);
        let annual_rate: f64 = RULES.iter().map(|rule| rule.annual_rates[regime]).sum();
        let monthly_probability = -(-annual_rate / 12.0).exp_m1();
        if rng.random::<f64>() >= monthly_probability {
            return None;
        }

        let mut draw = rng.random::<f64>() * annual_rate;
        for rule in &RULES {
            draw -= rule.annual_rates[regime];
            if draw < 0.0 {
                let (min, max) = rule.duration_months;
                return Some((rule.shock, rng.random_range(min..=max)));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AblationConfig, PolicyPrimitives, SimulationEngine};

    #[test]
    fn world_scale_shocks_are_rare_and_more_likely_under_global_stress() {
        const WORLDS: u64 = 128;
        const MONTHS: u64 = 1200;
        let mut months_by_regime = [0_u64; 2];
        let mut events_by_regime = [0_u64; 2];
        let mut recessions = 0;
        let mut quiet_decades = 0;
        for seed in 0..WORLDS {
            let mut process = ExternalShockProcess::default();
            let mut busy_through = 0;
            let mut first_event = None;
            for month in 1..=MONTHS {
                let event = process.advance(seed, month);
                let regime = usize::from(process.elevated_global_stress);
                months_by_regime[regime] += 1;
                if let Some((shock, duration)) = event
                    && month > busy_through
                {
                    events_by_regime[regime] += 1;
                    recessions += u64::from(shock == ExogenousShock::GlobalRecession);
                    first_event.get_or_insert(month);
                    busy_through = month + duration + shock.recovery_months() - 1;
                }
            }
            if first_event.is_none_or(|month| month > 120) {
                quiet_decades += 1;
            }
        }
        let total_years = (WORLDS * MONTHS) as f64 / 12.0;
        let years_per_event = total_years / events_by_regime.iter().sum::<u64>() as f64;
        let years_per_recession = total_years / recessions as f64;
        let calm_rate = events_by_regime[0] as f64 / months_by_regime[0] as f64;
        let elevated_rate = events_by_regime[1] as f64 / months_by_regime[1] as f64;
        println!("{years_per_event:.2} years per shock, {years_per_recession:.2} per recession, {quiet_decades}/{WORLDS} quiet first decades; elevated rate {:.2}× calm", elevated_rate / calm_rate);
        assert!((5.0..9.0).contains(&years_per_event));
        assert!((9.0..16.0).contains(&years_per_recession));
        assert!((12..48).contains(&quiet_decades));
        assert!(elevated_rate > 2.0 * calm_rate);
    }

    #[test]
    fn taper_reduces_the_gdp_jump_when_an_energy_embargo_ends() {
        let policy = PolicyPrimitives::default();
        let mut opening = SimulationEngine::new(42, AblationConfig::default());
        for _ in 0..24 {
            opening.step(policy.clone()).unwrap();
        }
        let mut abrupt = opening.fork();
        let mut tapered = opening.fork();
        let shock = ExogenousShock::EnergyEmbargo;
        abrupt.trigger_shock(shock, 6);
        tapered.trigger_shock_with_recovery(shock, 6);
        let mut last_full_gdp = 0.0;
        for _ in 0..6 {
            last_full_gdp = abrupt.step(policy.clone()).unwrap().real_gdp;
            assert_eq!(last_full_gdp, tapered.step(policy.clone()).unwrap().real_gdp);
        }
        let immediate_gdp = abrupt.step(policy.clone()).unwrap().real_gdp;
        assert!(tapered.state.shock_recovering());
        let first_recovery = tapered.step(policy.clone()).unwrap();
        let abrupt_jump = (immediate_gdp - last_full_gdp).abs();
        let tapered_jump = (first_recovery.real_gdp - last_full_gdp).abs();
        println!("First GDP move after full embargo: {abrupt_jump:.3} abrupt vs {tapered_jump:.3} tapered");
        assert_eq!(first_recovery.active_shock, shock);
        assert!(tapered_jump < abrupt_jump);
        for _ in 1..shock.recovery_months() {
            tapered.step(policy.clone()).unwrap();
        }
        assert_eq!(tapered.state.active_shock, ExogenousShock::None);
        assert_eq!(tapered.state.ledger.net_financial_assets_raw().unwrap(), 0);
    }
}
