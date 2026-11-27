use criterion::{Criterion, criterion_group, criterion_main};
use sim_core::{AblationConfig, PolicyPrimitives, SimulationEngine};

fn bench_240_tick_run(c: &mut Criterion) {
    c.bench_function("sim_core_240_ticks_exact_i128", |b| {
        b.iter(|| {
            let mut engine = SimulationEngine::new(42, AblationConfig::default());
            let policy = PolicyPrimitives::default();
            for _ in 0..240 {
                let _ = engine.step(policy.clone()).unwrap();
            }
        });
    });
}

criterion_group!(benches, bench_240_tick_run);
criterion_main!(benches);
