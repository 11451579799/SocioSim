use crate::policy::PolicyPrimitives;
use crate::sectors::{NUM_SECTORS, SectorId};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EcologyMetrics {
    pub monthly_emissions: f64,
    pub carbon_stock: f64,
    pub temperature_anomaly_c: f64,
    pub climate_damage_mult: f64,
    pub disaster_shock_loss: f64,
    pub ecology_tfp_mult: f64,
    pub fossil_reserve_ratio: f64,
    pub agri_yield_health: f64,
}

/// Sectoral carbon intensities (FossilEnergy, Mining, HeavyMachinery, Chemicals, Logistics highest).
pub const SECTOR_CARBON_INTENSITY: [f64; NUM_SECTORS] = [
    0.08, // Agriculture
    0.48, // FossilEnergy
    0.02, // CleanPower
    0.22, // MiningMetallurgy
    0.16, // HeavyMachinery
    0.24, // Chemicals
    0.10, // ConsumerMfg
    0.14, // Construction
    0.18, // Logistics
    0.04, // InfoCompute
    0.03, // PublicServices
    0.02, // CommerceFinance
];

/// Abatement factor induced by a Pigouvian carbon tax rate.
pub fn carbon_tax_abatement(carbon_tax_rate: f64) -> f64 {
    1.0 / (1.0 + 1.8 * carbon_tax_rate.max(0.0))
}

/// DSK (Dystopian Schumpeter meeting Keynes) carbon-climate damage +
/// finite resource depletion + deterministic Poisson natural disaster shocks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcologyState {
    pub carbon_stock: f64,
    pub temperature_anomaly_c: f64,
    pub fossil_reserves: f64,
    pub initial_fossil_reserves: f64,
    pub agri_yield_health: f64,
    seed: u64,
    step_count: u64,
}

impl EcologyState {
    pub fn new(world_seed: u64) -> Self {
        Self {
            carbon_stock: 420.0,
            temperature_anomaly_c: 1.15,
            fossil_reserves: 12000.0,
            initial_fossil_reserves: 12000.0,
            agri_yield_health: 1.0,
            seed: world_seed ^ 0xEC01_061C,
            step_count: 0,
        }
    }

    pub fn step(
        &mut self,
        policy: &PolicyPrimitives,
        outputs: &[f64; NUM_SECTORS],
        drought_shock_intensity: f64,
        enabled: bool,
    ) -> EcologyMetrics {
        if !enabled {
            return EcologyMetrics {
                monthly_emissions: 0.0,
                carbon_stock: self.carbon_stock,
                temperature_anomaly_c: self.temperature_anomaly_c,
                climate_damage_mult: 1.0,
                disaster_shock_loss: 0.0,
                ecology_tfp_mult: 1.0,
                fossil_reserve_ratio: 1.0,
                agri_yield_health: 1.0,
            };
        }

        // Fossil depletion & renewable agricultural regeneration (DSK loop)
        let fossil_extract = outputs[SectorId::FossilEnergy as usize] * 0.25;
        self.fossil_reserves = (self.fossil_reserves - fossil_extract).max(1200.0);
        let fossil_reserve_ratio =
            (self.fossil_reserves / self.initial_fossil_reserves).clamp(0.1, 1.0);

        // Carbon tax continuously induces abatement
        let tax_abatement = carbon_tax_abatement(policy.carbon_tax_rate);
        let mut monthly_emissions = 0.0;
        for s in 0..NUM_SECTORS {
            let clean_bonus = if s == SectorId::CleanPower as usize {
                1.0
            } else {
                tax_abatement
            };
            monthly_emissions += outputs[s] * SECTOR_CARBON_INTENSITY[s] * clean_bonus;
        }

        // Carbon stock & temperature anomaly evolution (monthly timescale)
        let sink_absorption = 0.0025 * (self.carbon_stock - 280.0).max(0.0);
        self.carbon_stock =
            (self.carbon_stock + 0.015 * monthly_emissions - sink_absorption).clamp(280.0, 1500.0);
        let target_temp = 1.15 + 0.0045 * (self.carbon_stock - 420.0);
        self.temperature_anomaly_c =
            (0.98 * self.temperature_anomaly_c + 0.02 * target_temp).clamp(0.8, 5.0);

        // DSK convex climate damage function
        let excess_t = (self.temperature_anomaly_c - 1.0).max(0.0);
        let climate_damage_mult = (1.0 / (1.0 + 0.018 * excess_t.powi(2))).clamp(0.60, 1.0);

        // Logistic renewable soil/agri regeneration minus over-extraction & exogenous drought
        let target_agri = (1.0 - 0.04 * excess_t - 0.35 * drought_shock_intensity.clamp(0.0, 1.0))
            .clamp(0.50, 1.02);
        self.agri_yield_health =
            (0.88 * self.agri_yield_health + 0.12 * target_agri).clamp(0.45, 1.02);

        // Deterministic Poisson disaster arrival: monthly hazard rises with temperature
        self.step_count += 1;
        let mut rng = ChaCha8Rng::seed_from_u64(
            self.seed ^ self.step_count.wrapping_mul(0x9E37_79B9_7F4A_7C15),
        );
        let lambda = (0.012 + 0.025 * excess_t).clamp(0.005, 0.25);
        let u: f64 = rng.random();
        let poisson_loss = if u < lambda {
            rng.random_range(0.025..0.095)
        } else {
            0.0
        };
        let disaster_shock_loss =
            (poisson_loss + 0.12 * drought_shock_intensity.clamp(0.0, 1.0)).clamp(0.0, 0.35);

        let depletion_drag = (0.94 + 0.06 * fossil_reserve_ratio).clamp(0.85, 1.0);
        let ecology_tfp_mult =
            (climate_damage_mult * (1.0 - disaster_shock_loss) * depletion_drag).clamp(0.45, 1.0);

        EcologyMetrics {
            monthly_emissions,
            carbon_stock: self.carbon_stock,
            temperature_anomaly_c: self.temperature_anomaly_c,
            climate_damage_mult,
            disaster_shock_loss,
            ecology_tfp_mult,
            fossil_reserve_ratio,
            agri_yield_health: self.agri_yield_health,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carbon_tax_reduces_emissions_and_poisson_shocks_are_deterministic() {
        let mut e1 = EcologyState::new(42);
        let mut e2 = EcologyState::new(42);
        let p_low = PolicyPrimitives {
            carbon_tax_rate: 0.0,
            ..Default::default()
        };
        let p_high = PolicyPrimitives {
            carbon_tax_rate: 0.25,
            ..Default::default()
        };

        let outputs = [25.0; NUM_SECTORS];
        let m_low = e1.step(&p_low, &outputs, 0.0, true);
        let m_high = e2.step(&p_high, &outputs, 0.0, true);

        assert!(m_high.monthly_emissions < m_low.monthly_emissions);
        assert!((m_low.disaster_shock_loss - m_high.disaster_shock_loss).abs() < 1e-12);
    }
}
