use geo_types::Point;
use petgraph::Undirected;
use petgraph::graph::{Graph, NodeIndex};
use rstar::{AABB, RTree, RTreeObject};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionNode {
    pub id: String,
    pub name_zh: String,
    pub lon: f64,
    pub lat: f64,
    pub specialization: String,
    pub land_rent_index: f64,
    pub population_share: f64,
}

impl RTreeObject for RegionNode {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_point([self.lon, self.lat])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportCorridor {
    pub capacity: f64,
    pub freight_cost_rate: f64,
    pub current_load: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpatialStepMetrics {
    pub corridor_utilization: f64,
    pub congestion_drag: f64,
    pub urban_rent_pressure: f64,
    pub regional_dispersion_index: f64,
    pub migration_flow_rate: f64,
}

/// 5-Region Spatial Economy Graph powered by `petgraph` + `geo` + `rstar`.
/// Eliminates "spaceless point economy" distortion and grounds M-form vs U-form trade-offs.
#[derive(Clone)]
pub struct SpatialEconomyGraph {
    pub graph: Graph<RegionNode, TransportCorridor, Undirected>,
    pub rtree: RTree<RegionNode>,
    pub indices: Vec<NodeIndex>,
}

impl SpatialEconomyGraph {
    pub(crate) fn regional_activity(outputs: &[f64; crate::sectors::NUM_SECTORS]) -> [f64; 5] {
        use crate::sectors::SectorId;
        [
            outputs[SectorId::FossilEnergy as usize]
                + 0.8 * outputs[SectorId::MiningMetallurgy as usize],
            outputs[SectorId::HeavyMachinery as usize]
                + 0.7 * outputs[SectorId::Chemicals as usize],
            outputs[SectorId::Agriculture as usize]
                + 0.5 * outputs[SectorId::PublicServices as usize],
            outputs[SectorId::ConsumerMfg as usize] + 0.8 * outputs[SectorId::Logistics as usize],
            outputs[SectorId::InfoCompute as usize] + outputs[SectorId::CommerceFinance as usize],
        ]
    }

    pub fn default_five_region_network() -> Self {
        let nodes = vec![
            RegionNode {
                id: "nw_res".into(),
                name_zh: "西北能源矿产区".into(),
                lon: 103.8,
                lat: 36.1,
                specialization: "化石能源 / 采矿冶金".into(),
                land_rent_index: 0.72,
                population_share: 0.14,
            },
            RegionNode {
                id: "ne_heavy".into(),
                name_zh: "东北重工业基地".into(),
                lon: 123.4,
                lat: 41.8,
                specialization: "重型机械 / 劳资共决试点".into(),
                land_rent_index: 0.85,
                population_share: 0.18,
            },
            RegionNode {
                id: "mid_agri".into(),
                name_zh: "中部主粮农业区".into(),
                lon: 113.6,
                lat: 34.7,
                specialization: "农业粮食 / 劳动力蓄水池".into(),
                land_rent_index: 0.78,
                population_share: 0.28,
            },
            RegionNode {
                id: "se_coast".into(),
                name_zh: "东南沿海制造贸易区".into(),
                lon: 118.8,
                lat: 30.2,
                specialization: "消费品制造 / 外贸港口".into(),
                land_rent_index: 1.35,
                population_share: 0.24,
            },
            RegionNode {
                id: "core_hub".into(),
                name_zh: "核心金融科技都市".into(),
                lon: 121.5,
                lat: 31.2,
                specialization: "信息算力 / 商业金融".into(),
                land_rent_index: 1.85,
                population_share: 0.16,
            },
        ];

        let mut graph = Graph::<RegionNode, TransportCorridor, Undirected>::new_undirected();
        let mut indices = Vec::with_capacity(nodes.len());
        for n in &nodes {
            indices.push(graph.add_node(n.clone()));
        }

        let edges = [
            (0, 1, 100.0, 0.03),
            (0, 2, 120.0, 0.025),
            (1, 2, 140.0, 0.02),
            (1, 4, 110.0, 0.028),
            (2, 3, 180.0, 0.018),
            (3, 4, 220.0, 0.012),
        ];
        for (a, b, capacity, freight_cost_rate) in edges {
            graph.add_edge(
                indices[a],
                indices[b],
                TransportCorridor {
                    capacity,
                    freight_cost_rate,
                    current_load: 0.55 * capacity,
                },
            );
        }

        let rtree = RTree::bulk_load(nodes);
        Self {
            graph,
            rtree,
            indices,
        }
    }

    pub fn mean_corridor_utilization(&self, freight_demand_index: f64) -> f64 {
        let total_cap: f64 = self.graph.edge_weights().map(|e| e.capacity).sum();
        if total_cap <= 1e-6 {
            return 0.0;
        }
        ((freight_demand_index * 18.0) / total_cap).clamp(0.05, 1.0)
    }

    pub fn region_geo_point(&self, idx: usize) -> Option<Point<f64>> {
        self.indices
            .get(idx)
            .and_then(|&ni| self.graph.node_weight(ni))
            .map(|n| Point::new(n.lon, n.lat))
    }

    /// Updates regional population share, land-rent pressure, and logistics corridor loads
    /// continuously as sectoral output shifts and centralization / migration friction evolves.
    pub fn step_spatial(
        &mut self,
        outputs: &[f64; crate::sectors::NUM_SECTORS],
        nominal_wage: f64,
        centralization: f64,
    ) -> SpatialStepMetrics {
        use crate::sectors::SectorId;

        // Regional output weights aligned with each region's specialization
        let region_activity = Self::regional_activity(outputs);
        let mean_act = (region_activity.iter().sum::<f64>() / 5.0).max(1.0);

        // Administrative migration mobility decreases slightly when centralization is ultra-rigid,
        // while high coastal/urban land rents discourage overcrowding.
        let mobility = 0.015 * (1.15 - 0.5 * centralization.clamp(0.0, 1.0));
        let mut migration_flow = 0.0;
        let mut rent_sum = 0.0;

        let mut target_shares = [0.2; 5];
        for (i, &ni) in self.indices.iter().enumerate() {
            if let Some(node) = self.graph.node_weight_mut(ni) {
                let pull =
                    (region_activity[i] / mean_act) * (0.85 + 0.15 * nominal_wage.clamp(0.5, 2.5));
                let target_rent = (0.65
                    + 0.75 * node.population_share * 5.0 * (region_activity[i] / mean_act))
                    .clamp(0.55, 2.80);
                node.land_rent_index =
                    (0.90 * node.land_rent_index + 0.10 * target_rent).clamp(0.55, 2.80);
                rent_sum += node.land_rent_index;

                let net_attract = (pull / node.land_rent_index.max(0.5)).clamp(0.5, 2.0);
                target_shares[i] =
                    (node.population_share * (1.0 + mobility * (net_attract - 1.0))).max(0.06);
            }
        }
        let sum_sh: f64 = target_shares.iter().sum();
        let mut hhi_reg = 0.0;
        for (i, &ni) in self.indices.iter().enumerate() {
            if let Some(node) = self.graph.node_weight_mut(ni) {
                let next_sh = target_shares[i] / sum_sh.max(1e-6);
                migration_flow += (next_sh - node.population_share).abs();
                node.population_share = next_sh;
                hhi_reg += next_sh * next_sh;
            }
        }

        // Update physical corridor loads
        let freight = outputs[SectorId::Logistics as usize];
        let frag_mult = 1.0 + 0.22 * (1.0 - centralization.clamp(0.0, 1.0)).powi(2);
        let mut load_sum = 0.0;
        let mut edge_cnt = 0usize;
        for ei in self.graph.edge_indices() {
            if let Some(edge) = self.graph.edge_weight_mut(ei) {
                let raw_load = (freight * 0.75 * frag_mult).clamp(5.0, edge.capacity * 1.15);
                edge.current_load = 0.85 * edge.current_load + 0.15 * raw_load;
                load_sum += (edge.current_load / edge.capacity.max(1.0)).clamp(0.05, 1.25);
                edge_cnt += 1;
            }
        }
        let corridor_utilization = if edge_cnt > 0 {
            (load_sum / edge_cnt as f64).clamp(0.05, 1.0)
        } else {
            self.mean_corridor_utilization(freight)
        };
        let congestion_drag = ((corridor_utilization - 0.78).max(0.0) * 0.22).clamp(0.0, 0.12);

        SpatialStepMetrics {
            corridor_utilization,
            congestion_drag,
            urban_rent_pressure: rent_sum / 5.0,
            regional_dispersion_index: (1.0 - hhi_reg).clamp(0.0, 1.0),
            migration_flow_rate: migration_flow,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::{AblationConfig, SimulationEngine};

    #[test]
    fn live_fork_keeps_current_spatial_state_and_runs_independently() {
        let mut engine = SimulationEngine::new(17, AblationConfig::default());
        let policy = engine.state.policy.clone();
        engine.step(policy.clone()).unwrap();
        engine.spatial.indices.reverse();
        let idx = engine.spatial.indices[0];
        engine.spatial.graph[idx].land_rent_index = 1.77;
        engine
            .spatial
            .graph
            .edge_weights_mut()
            .next()
            .unwrap()
            .current_load = 42.0;
        let mut extra_indexed_region = engine.spatial.graph[idx].clone();
        extra_indexed_region.lon = 178.0;
        engine.spatial.rtree.insert(extra_indexed_region);

        let mut fork = engine.fork();
        assert_eq!(fork.state.tick, engine.state.tick);
        assert_eq!(fork.spatial.indices, engine.spatial.indices);
        assert_eq!(fork.spatial.graph[idx].land_rent_index, 1.77);
        assert_eq!(
            fork.spatial
                .graph
                .edge_weights()
                .next()
                .unwrap()
                .current_load,
            42.0
        );
        assert_eq!(fork.spatial.rtree.size(), engine.spatial.rtree.size());

        let from_fork = fork.step(policy.clone()).unwrap();
        assert_eq!(engine.state.tick + 1, fork.state.tick);
        assert_eq!(
            engine
                .spatial
                .graph
                .edge_weights()
                .next()
                .unwrap()
                .current_load,
            42.0
        );
        let from_original = engine.step(policy).unwrap();
        assert_eq!(
            serde_json::to_value(from_fork).unwrap(),
            serde_json::to_value(from_original).unwrap()
        );
    }
}
