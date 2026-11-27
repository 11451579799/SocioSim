use sim_core::SpatialEconomyGraph;

/// Custom `wgpu 30.0.1` + WGSL spatial heatmap & `petgraph` corridor renderer.
/// Performs graceful GPU adapter probing & WGSL shader compilation validation with CPU/GPUI vector rendering.
pub const CORRIDOR_SHADER_WGSL: &str = r#"
struct Uniforms {
    load_ratio: f32,
    centralization: f32,
    _pad0: f32,
    _pad1: f32,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0)
    );
    return vec4<f32>(pos[idx], 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let teal = vec3<f32>(0.294, 0.722, 0.690);
    let amber = vec3<f32>(0.851, 0.608, 0.306);
    let col = mix(teal, amber, clamp(u.load_ratio, 0.0, 1.0));
    return vec4<f32>(col * 0.25, 1.0);
}
"#;

#[derive(Debug, Clone)]
pub struct WgpuProbeResult {
    pub available: bool,
    pub shader_validated: bool,
    pub adapter_name: String,
    pub backend_label: String,
}

#[derive(Debug, Clone)]
pub struct CorridorDisplay {
    pub from_idx: usize,
    pub to_idx: usize,
    pub from_name: String,
    pub to_name: String,
    pub from_xy: (f32, f32),
    pub to_xy: (f32, f32),
    pub capacity: f64,
    pub load_ratio: f64,
    pub freight_cost_rate: f64,
}

#[derive(Debug, Clone)]
pub struct RegionDisplay {
    pub index: usize,
    pub id: String,
    pub name_zh: String,
    pub specialization: String,
    pub lon: f64,
    pub lat: f64,
    /// Normalized [0.12..0.88] canvas coordinates so nodes never clip edges
    pub norm_x: f32,
    pub norm_y: f32,
    pub land_rent_index: f64,
    pub population_share: f64,
}

#[inline]
fn project_lon_lat(lon: f64, lat: f64) -> (f32, f32) {
    // Map geographic span (100°E..126°E, 28°N..44°N) with comfortable inset margins
    let nx = ((lon - 101.5) / 24.5).clamp(0.10, 0.90) as f32;
    let ny = (1.0 - (lat - 28.0) / 16.5).clamp(0.12, 0.88) as f32;
    (nx, ny)
}

pub fn snapshot_spatial_topology(
    spatial: &SpatialEconomyGraph,
    freight_index: f64,
    centralization: f64,
) -> (Vec<RegionDisplay>, Vec<CorridorDisplay>) {
    let mut regions = Vec::with_capacity(spatial.indices.len());
    for (idx, &ni) in spatial.indices.iter().enumerate() {
        if let Some(n) = spatial.graph.node_weight(ni) {
            let (norm_x, norm_y) = project_lon_lat(n.lon, n.lat);
            regions.push(RegionDisplay {
                index: idx,
                id: n.id.clone(),
                name_zh: n.name_zh.clone(),
                specialization: n.specialization.clone(),
                lon: n.lon,
                lat: n.lat,
                norm_x,
                norm_y,
                land_rent_index: n.land_rent_index,
                population_share: n.population_share,
            });
        }
    }

    let mean_util = spatial.mean_corridor_utilization(freight_index);
    let frag_mult = 1.0 + 0.22 * (1.0 - centralization).powi(2);

    let corridors = spatial
        .graph
        .edge_indices()
        .filter_map(|ei| {
            let (a, b) = spatial.graph.edge_endpoints(ei)?;
            let na = spatial.graph.node_weight(a)?;
            let nb = spatial.graph.node_weight(b)?;
            let edge = spatial.graph.edge_weight(ei)?;
            let from_idx = spatial.indices.iter().position(|&ni| ni == a).unwrap_or(0);
            let to_idx = spatial.indices.iter().position(|&ni| ni == b).unwrap_or(0);
            let from_xy = project_lon_lat(na.lon, na.lat);
            let to_xy = project_lon_lat(nb.lon, nb.lat);
            let dynamic_ratio = (edge.current_load / edge.capacity.max(1.0))
                .max(mean_util * (120.0 / edge.capacity.max(1.0)) * frag_mult * 0.85)
                .clamp(0.05, 1.0);
            Some(CorridorDisplay {
                from_idx,
                to_idx,
                from_name: na.name_zh.clone(),
                to_name: nb.name_zh.clone(),
                from_xy,
                to_xy,
                capacity: edge.capacity,
                load_ratio: dynamic_ratio,
                freight_cost_rate: edge.freight_cost_rate * frag_mult,
            })
        })
        .collect();

    (regions, corridors)
}

/// Probes native `wgpu 30` hardware adapter asynchronously and validates the WGSL corridor shader;
/// falls back cleanly to GPUI vector canvas on headless or restricted environments.
pub async fn probe_wgpu_adapter() -> WgpuProbeResult {
    let instance = wgpu::Instance::default();
    match instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
    {
        Ok(adapter) => {
            let info = adapter.get_info();
            let shader_validated = match adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("SocioSim Corridor Probe"),
                    ..Default::default()
                })
                .await
            {
                Ok((device, _queue)) => {
                    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
                    let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("CorridorWGSL"),
                        source: wgpu::ShaderSource::Wgsl(CORRIDOR_SHADER_WGSL.into()),
                    });
                    validation.pop().await.is_none()
                }
                Err(_) => false,
            };
            WgpuProbeResult {
                available: true,
                shader_validated,
                adapter_name: info.name,
                backend_label: format!("{:?}", info.backend),
            }
        }
        Err(_) => WgpuProbeResult {
            available: false,
            shader_validated: false,
            adapter_name: "GPUI Native Vector Fallback".into(),
            backend_label: "Fallback".into(),
        },
    }
}
