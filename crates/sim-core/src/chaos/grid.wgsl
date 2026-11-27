struct Job {
    initial_and_kind: vec4<f32>,
    p: vec4<f32>,
    q: vec4<f32>,
    r: vec4<f32>,
}

struct Settings {
    count: u32,
    steps: u32,
    burn_in: u32,
    padding: u32,
}

@group(0) @binding(0) var<storage, read> inputs: array<Job>;
// x/y = observed bounds, z = exponent, w = validity (0 breakdown, 1 bounds, 2 all).
@group(0) @binding(1) var<storage, read_write> summaries: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> settings: Settings;

fn logistic(x: f32) -> f32 {
    let tail = exp(-abs(x));
    return select(tail, 1.0, x >= 0.0) / (1.0 + tail);
}

fn keen_derivative(job: Job, state: vec3<f32>) -> vec3<f32> {
    let profit = 1.0 - state.x - job.q.x * state.z;
    let investment = job.q.w + job.r.x * exp(job.r.y * (profit - job.r.z));
    let growth = investment / job.p.w - job.p.z;
    return vec3(
        state.x * job.q.y * (state.y - job.q.z),
        state.y * (growth - job.p.x - job.p.y),
        investment - profit - state.z * growth,
    );
}

fn next_state(job: Job, state: vec3<f32>) -> vec3<f32> {
    switch u32(job.initial_and_kind.w) {
        case 0u: {
            let dt = job.r.w;
            let k1 = keen_derivative(job, state);
            let k2 = keen_derivative(job, state + 0.5 * dt * k1);
            let k3 = keen_derivative(job, state + 0.5 * dt * k2);
            let k4 = keen_derivative(job, state + dt * k3);
            return state + (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        }
        case 1u: {
            let fitness = (state.x - job.p.w * state.y) * (job.p.x * state.z + job.p.y);
            let chartists = logistic(job.p.z * fitness);
            return vec3(chartists * (job.p.x * state.x + job.p.y) / job.p.w, state.xy);
        }
        default: {
            let supply = 2.0 * logistic(job.p.x * state.y);
            let demand = 2.0 * logistic(-job.p.y * state.x);
            let inventory = job.p.z * state.z + supply - demand;
            return vec3(state.x - job.p.w * inventory, state.x, inventory);
        }
    }
}

fn valid(job: Job, state: vec3<f32>) -> bool {
    if !all(abs(state) <= vec3(1.0e6)) {
        return false;
    }
    return job.initial_and_kind.w != 0.0 || (all(state.xy > vec2(0.0)) && all(state.xy <= vec2(1.0)));
}

@compute @workgroup_size(64)
fn evaluate(@builtin(global_invocation_id) index: vec3<u32>) {
    if index.x >= settings.count {
        return;
    }
    let job = inputs[index.x];
    var state = job.initial_and_kind.xyz;
    const initial_direction = vec3<f32>(1.0, 0.0, 0.0);
    var direction = initial_direction;
    var low = 1.0e6;
    var high = -1.0e6;
    var log_stretch = 0.0;
    var stretches = 0u;
    for (var step = 0u; step < settings.steps; step++) {
        let next = next_state(job, state);
        if !valid(job, next) {
            summaries[index.x] = vec4(0.0);
            return;
        }
        if step >= settings.burn_in {
            low = min(low, next.x);
            high = max(high, next.x);
            let magnitude = max(max(abs(state.x), abs(state.y)), max(abs(state.z), 1.0));
            let epsilon = 0.0001 * magnitude;
            let twin = next_state(job, state + epsilon * direction);
            if valid(job, twin) {
                let difference = twin - next;
                let distance = length(difference);
                log_stretch += log(max(distance, 1.0e-12) / epsilon);
                stretches++;
                if distance > 1.0e-12 {
                    direction = difference / distance;
                } else {
                    direction = initial_direction;
                }
            }
        }
        state = next;
    }
    let duration = select(1.0, job.r.w, job.initial_and_kind.w == 0.0);
    let exponent = log_stretch / (f32(max(1u, stretches)) * duration);
    summaries[index.x] = vec4(low, high, exponent, select(1.0, 2.0, stretches > 0u));
}
