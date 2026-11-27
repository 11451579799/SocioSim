use serde::{Deserialize, Deserializer};
use sim_core::{ChaosModel, ChaosResult, MesoMode, MesoRequest, WorldPhysics};
use std::collections::HashMap;

pub struct ChaosLab {
    pub physics_draft: WorldPhysics,
    pub model: ChaosModel,
    pub result: Option<(ChaosModel, WorldPhysics, ChaosResult)>,
    pub running: bool,
    pub error: Option<String>,
}

impl Default for ChaosLab {
    fn default() -> Self {
        Self {
            physics_draft: WorldPhysics::default(),
            model: ChaosModel::default(),
            result: None,
            running: false,
            error: None,
        }
    }
}

pub struct PhysicsSlider {
    pub label: &'static str,
    pub max: f32,
    pub step: f32,
    pub field: fn(&mut WorldPhysics) -> &mut f64,
}

macro_rules! physics_slider {
    ($field:ident, $label:literal, $max:literal, $step:literal) => {
        PhysicsSlider {
            label: $label,
            max: $max,
            step: $step,
            field: |physics| &mut physics.$field,
        }
    };
}

pub const PHYSICS_SLIDERS: [PhysicsSlider; 12] = [
    physics_slider!(phillips_slope, "菲利普斯曲线斜率", 1.0, 0.01),
    physics_slider!(target_employment, "目标就业率", 1.0, 0.01),
    physics_slider!(price_adjustment_speed, "价格调整速度", 1.0, 0.01),
    physics_slider!(labor_value_weight, "劳动价值权重", 1.0, 0.01),
    physics_slider!(brock_hommes_beta, "Brock–Hommes β", 40.0, 0.25),
    physics_slider!(inventory_lag, "库存调整滞后", 1.0, 0.01),
    physics_slider!(input_substitution_elasticity, "中间投入替代弹性", 2.0, 0.01),
    physics_slider!(cost_markup, "成本加成", 1.0, 0.01),
    physics_slider!(wage_inflation_indexation, "工资通胀指数化", 1.0, 0.01),
    physics_slider!(external_finance_elasticity, "外部融资利差弹性", 4.0, 0.05),
    physics_slider!(grievance_diffusion, "不满情绪扩散", 1.0, 0.01),
    physics_slider!(government_consumption_share, "政府消费占比", 0.4, 0.01),
];

pub struct MesoLab {
    pub request: MesoRequest,
    pub running: bool,
    pub error: Option<String>,
    pub result: Option<MesoReport>,
    pub selected_event: usize,
    pub event_page: usize,
}

impl Default for MesoLab {
    fn default() -> Self {
        Self {
            request: MesoRequest {
                seed: 42,
                shock_supplier_id: None,
                shock_region: None,
                shock_sector: None,
                shock_severity: 0.75,
                mode: MesoMode::TradeCredit,
                steps: 18,
                compare_all_modes: true,
                use_world_context: false,
            },
            running: false,
            error: None,
            result: None,
            selected_event: 0,
            event_page: 0,
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct ExactAmount(#[serde(deserialize_with = "parse_i128")] pub i128);

fn parse_i128<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i128, D::Error> {
    let raw = String::deserialize(deserializer)?;
    raw.parse().map_err(serde::de::Error::custom)
}

#[derive(Deserialize)]
pub struct Conservation {
    pub scale: i128,
    pub initial_net_financial_assets: ExactAmount,
    pub final_net_financial_assets: ExactAmount,
    pub balanced: bool,
}

impl Conservation {
    pub fn delta(&self) -> Option<i128> {
        self.final_net_financial_assets
            .0
            .checked_sub(self.initial_net_financial_assets.0)
    }

    pub fn is_exact(&self) -> bool {
        self.balanced && self.delta() == Some(0)
    }
}

#[derive(Deserialize)]
pub struct MesoComparison {
    pub mode: MesoMode,
    pub production: ExactAmount,
    pub unfilled_orders: ExactAmount,
    pub defaults: ExactAmount,
    pub bank_losses: ExactAmount,
    pub emergency_credit: ExactAmount,
    pub illiquid_firms: usize,
    pub insolvent_firms: usize,
    pub conservation: Conservation,
}

#[derive(Deserialize)]
pub struct MesoShock {
    pub supplier_id: Option<String>,
    pub region: Option<String>,
    pub sector: Option<String>,
    pub severity: f64,
    pub duration: usize,
}

#[derive(Deserialize)]
pub struct MesoEvent {
    pub id: String,
    pub step: usize,
    pub timestamp: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub source: String,
    pub target: String,
    pub amount: ExactAmount,
    pub root_cause_event_id: String,
    pub parent_event_id: Option<String>,
    pub invoice_id: Option<String>,
    pub description: String,
    pub postings: Vec<MesoPosting>,
}

#[derive(Deserialize)]
pub struct MesoPosting {
    pub node_id: String,
    pub account: String,
    pub amount: ExactAmount,
}

#[derive(Deserialize)]
pub struct MesoSnapshot {
    pub step: usize,
    pub conservation: StepConservation,
}

#[derive(Deserialize)]
pub struct StepConservation {
    pub net_financial_assets: ExactAmount,
    pub expected_net_financial_assets: ExactAmount,
    pub balanced: bool,
}

#[derive(Deserialize)]
pub struct TraceSummary {
    pub total_events: usize,
}

// The core exposes its detailed meso results through serde. Decode the UI fields once
// on the worker and keep financial quantities as integers throughout.
#[derive(Deserialize)]
pub struct MesoReport {
    pub seed: u64,
    pub mode: MesoMode,
    pub steps: usize,
    pub shock: MesoShock,
    pub comparison: Vec<MesoComparison>,
    pub events: Vec<MesoEvent>,
    pub snapshots: Vec<MesoSnapshot>,
    pub conservation: Conservation,
    pub trace: TraceSummary,
    #[serde(skip)]
    event_indices: HashMap<String, usize>,
}

impl MesoReport {
    pub fn from_result(result: sim_core::MesoResult) -> Result<Self, String> {
        let bytes = serde_json::to_vec(&result).map_err(|error| error.to_string())?;
        let mut report: Self = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        report.event_indices = report
            .events
            .iter()
            .enumerate()
            .map(|(index, event)| (event.id.clone(), index))
            .collect();
        Ok(report)
    }

    pub fn causal_trail(&self, selected_index: usize) -> (Vec<&MesoEvent>, bool) {
        let Some(mut event) = self.events.get(selected_index) else {
            return (Vec::new(), false);
        };
        let mut trail = vec![event];
        let mut index = selected_index;
        while let Some(parent_id) = &event.parent_event_id {
            // Core events are emitted in causal order. Missing links can occur in a sampled trace.
            let Some(&parent_index) = self
                .event_indices
                .get(parent_id)
                .filter(|&&parent| parent < index)
            else {
                trail.reverse();
                return (trail, false);
            };
            index = parent_index;
            event = &self.events[index];
            trail.push(event);
        }
        let reaches_root = self.events[selected_index].root_cause_event_id == event.id;
        trail.reverse();
        (trail, reaches_root)
    }
}

pub const MESO_EVENT_PAGE_SIZE: usize = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meso_projection_preserves_comparison_balances_and_causal_links() {
        let mut request = MesoLab::default().request;
        request.steps = 6;
        let result = sim_core::run_meso_experiment(&request).unwrap();
        let report = MesoReport::from_result(result).unwrap();

        assert_eq!(
            report
                .comparison
                .iter()
                .map(|row| row.mode)
                .collect::<Vec<_>>(),
            [
                MesoMode::CashOnly,
                MesoMode::TradeCredit,
                MesoMode::EmergencyCredit
            ]
        );
        assert!(report.conservation.is_exact());
        assert!(
            report
                .comparison
                .iter()
                .all(|row| row.conservation.is_exact())
        );
        assert_eq!(report.snapshots.len(), request.steps + 1);
        assert!(report.snapshots.iter().all(|snapshot| {
            let ledger = &snapshot.conservation;
            ledger.balanced && ledger.net_financial_assets == ledger.expected_net_financial_assets
        }));
        let linked_event = report
            .events
            .iter()
            .position(|event| event.parent_event_id.as_ref() == Some(&event.root_cause_event_id))
            .unwrap();
        let (trail, complete) = report.causal_trail(linked_event);
        assert!(complete);
        assert_eq!(trail.len(), 2);
        assert_eq!(trail[0].id, trail[1].root_cause_event_id);
    }

    #[test]
    fn meso_json_retains_i128_precision() {
        let exact: ExactAmount =
            serde_json::from_str("\"-170141183460469231731687303715884105728\"").unwrap();
        assert_eq!(exact.0, i128::MIN);
    }
}
