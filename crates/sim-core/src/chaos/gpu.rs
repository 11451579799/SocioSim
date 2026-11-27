use super::{BifurcationPoint, Dynamics, SWEEP_TAIL, SweepJob};
use std::mem::size_of;
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;
use wgpu::util::DeviceExt;

struct Compute {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
}

impl Compute {
    async fn initialize() -> Option<Self> {
        let adapter = wgpu::Instance::default()
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .ok()?;
        if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            return None;
        }
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .ok()?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Chaos grid WGSL"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Chaos parameter grid"),
            layout: None,
            module: &shader,
            entry_point: Some("evaluate"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(error) = scope.pop().await {
            eprintln!("Chaos GPU initialization: {error}");
            return None;
        }
        Some(Self {
            device,
            queue,
            pipeline,
        })
    }

    fn dispatch(&self, jobs: &[SweepJob], steps: usize) -> Option<Vec<BifurcationPoint>> {
        let device = &self.device;
        let input = jobs.iter().map(pack_job).collect::<Vec<_>>();
        let settings = [
            jobs.len() as u32,
            steps as u32,
            (steps - (steps / 2).min(SWEEP_TAIL)) as u32,
            0,
        ];
        let result_size = (jobs.len() * size_of::<[f32; 4]>()) as u64;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let input_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Chaos orbit parameters"),
            contents: bytemuck::cast_slice(&input),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Chaos run settings"),
            contents: bytemuck::cast_slice(&settings),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Chaos grid summaries"),
            size: result_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Chaos grid readback"),
            size: result_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Chaos grid buffers"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: input_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: output.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups((jobs.len() as u32).div_ceil(64), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, result_size);
        let submission = self.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (send, receive) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        let completion = device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(12)),
        });
        let validation = scope.pop();
        completion.ok()?;
        if let Some(error) = pollster::block_on(validation) {
            eprintln!("Chaos GPU dispatch: {error}");
            return None;
        }
        receive.recv_timeout(Duration::from_secs(1)).ok()?.ok()?;
        let mapped = slice.get_mapped_range().ok()?;
        let summaries: &[[f32; 4]] = bytemuck::try_cast_slice(&mapped).ok()?;
        Some(
            jobs.iter()
                .zip(summaries)
                .map(|(job, summary)| {
                    let bounds_valid =
                        summary[3] > 0.0 && summary[..2].iter().all(|x| x.is_finite());
                    BifurcationPoint {
                        parameter: job.x,
                        parameter_y: job.y,
                        samples: Vec::new(),
                        min: bounds_valid.then(|| f64::from(summary[0])),
                        max: bounds_valid.then(|| f64::from(summary[1])),
                        lyapunov_lambda: (bounds_valid
                            && summary[3] > 1.0
                            && summary[2].is_finite())
                        .then(|| f64::from(summary[2])),
                    }
                })
                .collect(),
        )
    }
}

fn pack_job(job: &SweepJob) -> [[f32; 4]; 4] {
    let [a, b, c] = job.initial.map(|value| value as f32);
    match job.model {
        Dynamics::Keen(model) => [
            [a, b, c, 0.0],
            [
                model.productivity_growth,
                model.population_growth,
                model.depreciation,
                model.capital_output_ratio,
            ]
            .map(|value| value as f32),
            [
                model.interest_rate,
                model.phillips_slope,
                model.employment_target,
                model.investment_floor,
            ]
            .map(|value| value as f32),
            [
                model.investment_scale,
                model.investment_sensitivity,
                model.investment_center,
                model.dt,
            ]
            .map(|value| value as f32),
        ],
        Dynamics::BrockHommes(model) => [
            [a, b, c, 1.0],
            [model.trend, model.bias, model.intensity, model.gross_return]
                .map(|value| value as f32),
            [0.0; 4],
            [0.0; 4],
        ],
        Dynamics::Cobweb(model) => [
            [a, b, c, 2.0],
            [
                model.supply_elasticity,
                model.demand_elasticity,
                model.inventory_retention,
                model.price_adjustment,
            ]
            .map(|value| value as f32),
            [0.0; 4],
            [0.0; 4],
        ],
    }
}

pub(super) fn run(jobs: &[SweepJob], steps: usize) -> Option<Vec<BifurcationPoint>> {
    static COMPUTE: OnceLock<Option<Mutex<Compute>>> = OnceLock::new();
    COMPUTE
        .get_or_init(|| pollster::block_on(Compute::initialize()).map(Mutex::new))
        .as_ref()?
        .lock()
        .ok()?
        .dispatch(jobs, steps)
}
