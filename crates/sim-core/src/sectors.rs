use faer::Mat;
use faer::linalg::solvers::Solve;
use serde::{Deserialize, Serialize};

pub const NUM_SECTORS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Department {
    DeptI,
    DeptII,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectorId {
    Agriculture = 0,
    FossilEnergy = 1,
    CleanPower = 2,
    MiningMetallurgy = 3,
    HeavyMachinery = 4,
    Chemicals = 5,
    ConsumerMfg = 6,
    Construction = 7,
    Logistics = 8,
    InfoCompute = 9,
    PublicServices = 10,
    CommerceFinance = 11,
}

impl SectorId {
    pub const ALL: [SectorId; NUM_SECTORS] = [
        SectorId::Agriculture,
        SectorId::FossilEnergy,
        SectorId::CleanPower,
        SectorId::MiningMetallurgy,
        SectorId::HeavyMachinery,
        SectorId::Chemicals,
        SectorId::ConsumerMfg,
        SectorId::Construction,
        SectorId::Logistics,
        SectorId::InfoCompute,
        SectorId::PublicServices,
        SectorId::CommerceFinance,
    ];

    pub fn department(self) -> Department {
        match self {
            SectorId::FossilEnergy
            | SectorId::CleanPower
            | SectorId::MiningMetallurgy
            | SectorId::HeavyMachinery
            | SectorId::Chemicals
            | SectorId::Logistics
            | SectorId::InfoCompute => Department::DeptI,
            _ => Department::DeptII,
        }
    }

    pub fn is_necessity(self) -> bool {
        matches!(
            self,
            SectorId::Agriculture | SectorId::Construction | SectorId::PublicServices
        )
    }

    pub fn name_zh(self) -> &'static str {
        match self {
            SectorId::Agriculture => "农业粮食",
            SectorId::FossilEnergy => "化石能源",
            SectorId::CleanPower => "清洁电力",
            SectorId::MiningMetallurgy => "采矿冶金",
            SectorId::HeavyMachinery => "重型机械",
            SectorId::Chemicals => "化工材料",
            SectorId::ConsumerMfg => "消费品制造",
            SectorId::Construction => "建筑地产",
            SectorId::Logistics => "物流运输",
            SectorId::InfoCompute => "信息与算力",
            SectorId::PublicServices => "公共服务",
            SectorId::CommerceFinance => "商业金融",
        }
    }
}

/// 12-sector OECD ICIO-calibrated KLEMS technical structure backed by `faer 0.24` linear algebra.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KlemsTechnology {
    pub a_matrix: [[f64; NUM_SECTORS]; NUM_SECTORS],
    pub dep_matrix: [[f64; NUM_SECTORS]; NUM_SECTORS],
    pub direct_labor: [f64; NUM_SECTORS],
    pub capital_coeff: [f64; NUM_SECTORS],
    pub tfp: [f64; NUM_SECTORS],
    pub automation_frontier: f64,
    pub new_task_frontier: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TechStepMetrics {
    pub automation_frontier: f64,
    pub new_task_frontier: f64,
    pub net_displacement_pressure: f64,
    pub mean_tfp: f64,
}

impl KlemsTechnology {
    /// Material demands from the CES unit-expenditure function, normalized to the
    /// input-output table at unit prices. Rows are suppliers, columns are users.
    pub(crate) fn material_coefficients(
        &self,
        prices: &[f64; NUM_SECTORS],
        elasticity: f64,
    ) -> [[f64; NUM_SECTORS]; NUM_SECTORS] {
        if elasticity == 0.0 {
            return self.a_matrix;
        }
        let mut coefficients = self.a_matrix;
        let dual_power = 1.0 - elasticity;
        let log_prices = prices.map(f64::ln);
        let powered_prices = log_prices.map(|price| (dual_power * price).exp_m1());
        for user in 0..NUM_SECTORS {
            let share_sum: f64 = self.a_matrix.iter().map(|row| row[user]).sum();
            if share_sum <= 0.0 {
                continue;
            }
            let unit_log_price = if dual_power.abs() < 1e-6 {
                self.a_matrix
                    .iter()
                    .zip(log_prices)
                    .map(|(row, price)| row[user] * price)
                    .sum::<f64>()
                    / share_sum
            } else {
                let relative_cost = self
                    .a_matrix
                    .iter()
                    .zip(powered_prices)
                    .map(|(row, price)| row[user] * price)
                    .sum::<f64>()
                    / share_sum;
                relative_cost.ln_1p() / dual_power
            };
            for (supplier, row) in coefficients.iter_mut().enumerate() {
                row[user] *= (elasticity * (unit_log_price - log_prices[supplier])).exp();
            }
        }
        coefficients
    }

    /// CES composite of upstream material availability. At zero elasticity the
    /// scarcest material determines the Leontief capacity multiplier.
    pub(crate) fn upstream_capacity(
        &self,
        user: usize,
        availability: &[f64; NUM_SECTORS],
        elasticity: f64,
    ) -> f64 {
        let power = (elasticity - 1.0) / elasticity.max(1e-6);
        let mut minimum = 1.0_f64;
        let mut moments = 0.0;
        let mut share_sum = 0.0;
        for (supplier, readiness) in availability.iter().copied().enumerate() {
            let share = self.a_matrix[supplier][user];
            if supplier == user || share <= 0.02 {
                continue;
            }
            minimum = minimum.min(readiness);
            if elasticity > 0.0 {
                // Normalize by the smallest readiness when rho is negative to
                // keep the CES -> Leontief limit finite for tiny elasticities.
                share_sum += share;
            }
        }
        if elasticity == 0.0 || share_sum == 0.0 || minimum == 1.0 {
            return minimum;
        }
        for (supplier, readiness) in availability.iter().copied().enumerate() {
            let share = self.a_matrix[supplier][user];
            if supplier != user && share > 0.02 {
                let log_ratio = (readiness / minimum).ln();
                moments += share
                    * if power.abs() < 1e-6 {
                        log_ratio
                    } else {
                        (log_ratio * power).exp()
                    };
            }
        }
        let moment = moments / share_sum;
        let log_capacity = if power.abs() < 1e-6 {
            moment
        } else {
            moment.ln() / power
        };
        (minimum * log_capacity.exp()).clamp(minimum, 1.0)
    }

    pub fn oecd_calibrated_default() -> Self {
        #[rustfmt::skip]
        let a_matrix: [[f64; NUM_SECTORS]; NUM_SECTORS] = [
            [0.14, 0.00, 0.00, 0.00, 0.00, 0.02, 0.12, 0.01, 0.00, 0.00, 0.02, 0.00],
            [0.05, 0.12, 0.10, 0.09, 0.03, 0.14, 0.04, 0.04, 0.16, 0.02, 0.02, 0.01],
            [0.02, 0.04, 0.06, 0.07, 0.04, 0.06, 0.04, 0.03, 0.03, 0.10, 0.04, 0.03],
            [0.01, 0.03, 0.03, 0.18, 0.16, 0.06, 0.05, 0.12, 0.02, 0.03, 0.01, 0.00],
            [0.03, 0.05, 0.06, 0.06, 0.12, 0.04, 0.05, 0.06, 0.05, 0.06, 0.02, 0.01],
            [0.07, 0.03, 0.02, 0.04, 0.05, 0.16, 0.09, 0.07, 0.02, 0.03, 0.04, 0.01],
            [0.02, 0.01, 0.01, 0.01, 0.02, 0.02, 0.10, 0.03, 0.02, 0.02, 0.05, 0.02],
            [0.01, 0.02, 0.03, 0.02, 0.01, 0.01, 0.01, 0.05, 0.02, 0.02, 0.03, 0.02],
            [0.05, 0.06, 0.03, 0.07, 0.05, 0.05, 0.06, 0.06, 0.08, 0.02, 0.02, 0.02],
            [0.01, 0.02, 0.03, 0.02, 0.04, 0.02, 0.03, 0.02, 0.04, 0.10, 0.04, 0.07],
            [0.01, 0.01, 0.01, 0.01, 0.01, 0.01, 0.01, 0.01, 0.01, 0.02, 0.04, 0.02],
            [0.03, 0.04, 0.04, 0.03, 0.04, 0.04, 0.04, 0.05, 0.04, 0.05, 0.03, 0.12],
        ];

        let mut dep_matrix = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        let mach_wear = [
            0.025, 0.045, 0.055, 0.045, 0.040, 0.040, 0.030, 0.025, 0.040, 0.050, 0.015, 0.015,
        ];
        let bldg_wear = [
            0.010, 0.015, 0.020, 0.015, 0.015, 0.015, 0.010, 0.010, 0.015, 0.010, 0.015, 0.015,
        ];
        dep_matrix[SectorId::HeavyMachinery as usize].copy_from_slice(&mach_wear);
        dep_matrix[SectorId::Construction as usize].copy_from_slice(&bldg_wear);

        Self {
            a_matrix,
            dep_matrix,
            direct_labor: [
                0.38, 0.14, 0.16, 0.22, 0.28, 0.20, 0.32, 0.34, 0.30, 0.24, 0.48, 0.26,
            ],
            capital_coeff: [1.4, 2.8, 3.2, 2.6, 2.2, 2.4, 1.6, 1.8, 2.5, 2.0, 1.2, 1.1],
            tfp: [1.0; NUM_SECTORS],
            automation_frontier: 0.18,
            new_task_frontier: 0.18,
        }
    }

    /// Dual-track K+S R&D & Angang democracy imitation + Acemoglu-Restrepo (2018) automation race.
    pub fn step_technology(
        &mut self,
        policy: &crate::policy::PolicyPrimitives,
        mean_tobin_q: f64,
        ai_surge_intensity: f64,
        enable_trpf: bool,
        task_reinstatement_speed_adjustment: f64,
    ) -> TechStepMetrics {
        if enable_trpf {
            // 1. Acemoglu-Restrepo Task Automation vs New Task Creation
            let auto_speed = (0.0004
                + 0.0005 * policy.stock_market_openness * (mean_tobin_q - 0.8).max(0.0)
                + 0.004 * ai_surge_intensity.clamp(0.0, 1.0))
            .clamp(0.0001, 0.015);
            let dem = policy.workplace_democracy;
            let new_task_speed = (0.0003
                + 0.0010 * policy.public_investment_share
                + 0.00025 * dem * (1.0 - 0.5 * dem))
                .clamp(0.0001, 0.008);
            // This optional lagged-labor feedback affects only labor saving;
            // frontier progression and the TFP term retain their original rate.
            let labor_save_new_task_speed = if task_reinstatement_speed_adjustment == 0.0 {
                new_task_speed
            } else {
                (new_task_speed + task_reinstatement_speed_adjustment).clamp(0.0001, 0.008)
            };

            self.automation_frontier = (self.automation_frontier + auto_speed).clamp(0.05, 0.95);
            self.new_task_frontier = (self.new_task_frontier + new_task_speed).clamp(0.05, 0.95);

            // 2. Marx-biased technical change (Foley & Michl 1999): labor-saving & capital-using
            // mechanization competes with countervailing R&D and bounded shop-floor learning.
            let dem_imitation = (0.00025 * dem * policy.share_labor - 0.00020 * dem * dem).max(0.0);
            let rd_spillover = 0.00035 * policy.public_investment_share;
            for s in 0..NUM_SECTORS {
                let labor_save =
                    (0.0003 + 0.6 * auto_speed - 0.35 * labor_save_new_task_speed).clamp(-0.0005, 0.006);
                self.direct_labor[s] =
                    (self.direct_labor[s] * (1.0 - labor_save)).clamp(0.05, 0.65);
                self.capital_coeff[s] =
                    (self.capital_coeff[s] * (1.0 + 0.00045 + 0.55 * auto_speed)).clamp(0.9, 6.0);
                let tfp_gain = dem_imitation + rd_spillover + 0.10 * new_task_speed;
                self.tfp[s] = (self.tfp[s] * (1.0 + tfp_gain)).clamp(0.85, 2.20);
            }
        }

        let mean_tfp = self.tfp.iter().sum::<f64>() / NUM_SECTORS as f64;
        TechStepMetrics {
            automation_frontier: self.automation_frontier,
            new_task_frontier: self.new_task_frontier,
            net_displacement_pressure: (self.automation_frontier - self.new_task_frontier)
                .clamp(-0.5, 0.5),
            mean_tfp,
        }
    }

    /// Solves `(I - A - D)^T * v = l` using `faer 0.24` full-pivoting LU decomposition
    /// to obtain vertically integrated socially necessary labor values (Shaikh 1998).
    pub fn vertically_integrated_labor_values(&self) -> [f64; NUM_SECTORS] {
        let m_t = Mat::<f64>::from_fn(NUM_SECTORS, NUM_SECTORS, |r, c| {
            let entry = self.a_matrix[c][r] + self.dep_matrix[c][r];
            if r == c { 1.0 - entry } else { -entry }
        });
        let rhs = Mat::<f64>::from_fn(NUM_SECTORS, 1, |r, _| self.direct_labor[r]);
        let sol = m_t.full_piv_lu().solve(&rhs);

        let mut out = [0.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            out[s] = sol[(s, 0)].max(1e-6);
        }
        out
    }

    /// Solves `(I - A - D) * x = y` using `faer 0.24` for OGAS Leontief gross-output planning.
    pub fn solve_leontief_gross_output(
        &self,
        final_demand: &[f64; NUM_SECTORS],
    ) -> [f64; NUM_SECTORS] {
        let m = Mat::<f64>::from_fn(NUM_SECTORS, NUM_SECTORS, |r, c| {
            let entry = self.a_matrix[r][c] + self.dep_matrix[r][c];
            if r == c { 1.0 - entry } else { -entry }
        });
        let rhs = Mat::<f64>::from_fn(NUM_SECTORS, 1, |r, _| final_demand[r]);
        let sol = m.full_piv_lu().solve(&rhs);

        let mut out = [0.0; NUM_SECTORS];
        for s in 0..NUM_SECTORS {
            out[s] = sol[(s, 0)].max(0.5);
        }
        out
    }
}

#[cfg(test)]
mod reinstatement_feedback_tests {
    use super::*;
    use crate::policy::PolicyPrimitives;

    #[test]
    fn reinstatement_feedback_changes_only_labor_saving_component() {
        let policy = PolicyPrimitives::default();
        let mut neutral = KlemsTechnology::oecd_calibrated_default();
        let mut active = neutral.clone();
        let neutral_metrics = neutral.step_technology(&policy, 1.0, 0.0, true, 0.0);
        let active_metrics = active.step_technology(&policy, 1.0, 0.0, true, 0.002);
        assert_eq!(neutral.automation_frontier, active.automation_frontier);
        assert_eq!(neutral.new_task_frontier, active.new_task_frontier);
        assert_eq!(neutral.capital_coeff, active.capital_coeff);
        assert_eq!(neutral.tfp, active.tfp);
        assert_eq!(neutral_metrics.automation_frontier, active_metrics.automation_frontier);
        assert_eq!(neutral_metrics.new_task_frontier, active_metrics.new_task_frontier);
        assert_eq!(neutral_metrics.net_displacement_pressure, active_metrics.net_displacement_pressure);
        assert_eq!(neutral_metrics.mean_tfp, active_metrics.mean_tfp);
        assert_ne!(neutral.direct_labor, active.direct_labor);
    }
}
