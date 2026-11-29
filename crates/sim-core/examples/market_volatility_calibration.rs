use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, SimulationEngine, TickReport};
use std::{error::Error, fs::{self, File}, io::{BufWriter, Write}};

const TICKS: usize = 20_000;
const CLUSTERING: f64 = 0.6;
const OFFSET: u64 = 0xcbf29ce484222325;
const PRIME: u64 = 0x100000001b3;

#[derive(Clone, Copy)]
struct Candle { open: f64, high: f64, low: f64, close: f64 }

fn quantile(values: &mut [f64], p: f64) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[((values.len() - 1) as f64 * p).round() as usize]
}

fn moments(returns: &[f64], candles: &[Candle], jumps: usize) -> String {
    let mut abs: Vec<_> = returns.iter().map(|x| x.abs()).collect();
    let p50 = quantile(&mut abs, 0.50);
    let p95 = quantile(&mut abs, 0.95);
    let max = *abs.last().unwrap_or(&0.0);
    let n = returns.len() as f64;
    let mean = returns.iter().sum::<f64>() / n;
    let m2 = returns.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    let m4 = returns.iter().map(|x| (x - mean).powi(4)).sum::<f64>() / n;
    let kurtosis = if m2 > 0.0 { m4 / m2.powi(2) } else { 0.0 };
    let squares: Vec<_> = returns.iter().map(|x| x * x).collect();
    let sq_mean = squares.iter().sum::<f64>() / n;
    let variance = squares.iter().map(|x| (x - sq_mean).powi(2)).sum::<f64>();
    let acf = if variance > 0.0 { squares.windows(2).map(|pair| (pair[0] - sq_mean) * (pair[1] - sq_mean)).sum::<f64>() / variance } else { 0.0 };
    let mut upper = 0; let mut lower = 0; let mut both = 0;
    for c in candles {
        let up = c.high > c.open.max(c.close) + 1e-12;
        let down = c.low < c.open.min(c.close) - 1e-12;
        upper += usize::from(up); lower += usize::from(down); both += usize::from(up && down);
    }
    let count = candles.len() as f64;
    format!("{p50:.9},{p95:.9},{max:.9},{:.6},{:.6},{:.6},{kurtosis:.6},{:.6},{acf:.6}",
        upper as f64 / count, lower as f64 / count, both as f64 / count, jumps as f64 / n)
}

fn full_quarters(monthly: &[Candle]) -> Vec<Candle> {
    monthly.chunks_exact(3).map(|months| Candle {
        open: months[0].open,
        high: months.iter().map(|m| m.high).fold(f64::NEG_INFINITY, f64::max),
        low: months.iter().map(|m| m.low).fold(f64::INFINITY, f64::min),
        close: months[2].close,
    }).collect()
}

fn all_quarters(monthly: &[Candle]) -> Vec<Candle> {
    monthly.chunks(3).map(|months| Candle {
        open: months[0].open,
        high: months.iter().map(|m| m.high).fold(f64::NEG_INFINITY, f64::max),
        low: months.iter().map(|m| m.low).fold(f64::INFINITY, f64::min),
        close: months.last().unwrap().close,
    }).collect()
}

fn old_report_bytes(report: &TickReport) -> Vec<u8> {
    let mut bytes = report.legacy_market_bytes();
    let marker = b",\"effective_lending_rate\":";
    let at = bytes.windows(marker.len()).position(|w| w == marker).expect("diagnostic suffix");
    bytes.truncate(at);
    bytes.push(b'}');
    bytes
}

fn run(preset: PhysicsPreset, scale: f64, intensity: f64, writer: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let mut physics = preset.physics();
    physics.market_volatility_scale = scale;
    physics.market_news_jump_intensity = intensity;
    physics.market_volatility_clustering = CLUSTERING;
    let mut engine = SimulationEngine::new(42, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let mut hash = OFFSET;
    let mut monthly = Vec::with_capacity(TICKS);
    let mut returns = Vec::with_capacity(TICKS);
    let mut jumps = 0;
    let mut first_jumps = 0;
    let mut prior_close: Option<f64> = None;
    for tick in 1..=TICKS {
        let r = engine.step(PolicyPrimitives::default())?;
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        assert_eq!(raw, 0_i128, "{preset:?} scale={scale} jump={intensity} tick={tick}");
        for b in old_report_bytes(&r).iter().chain(raw.to_string().as_bytes()).chain([b'\n'].iter()) {
            hash ^= u64::from(*b); hash = hash.wrapping_mul(PRIME);
        }
        if let Some(previous) = prior_close { returns.push((r.finance.stock_index / previous).ln()); }
        prior_close = Some(r.finance.stock_index);
        jumps += usize::from(engine.state.finance.last_news_jump);
        if tick <= 2_000 { first_jumps += usize::from(engine.state.finance.last_news_jump); }
        monthly.push(Candle { open: r.finance.stock_open, high: r.finance.stock_high,
            low: r.finance.stock_low, close: r.finance.stock_index });
    }
    let name = match preset { PhysicsPreset::Legacy => "legacy", PhysicsPreset::KeynesianSfc => "keynesian_sfc", _ => unreachable!() };
    let windows = [("20k_full", &monthly[..], &returns[..], jumps, full_quarters(&monthly)),
        ("2k_all", &monthly[..2_000], &returns[..1_999], first_jumps, all_quarters(&monthly[..2_000]))];
    for (window, months, rs, jump_count, bars) in windows {
        writeln!(writer, "{name},42,{scale},{intensity},{CLUSTERING},{window},{},{},{:016x},{}",
            months.len(), bars.len(), hash, moments(rs, &bars, jump_count))?;
    }
    println!("{name} scale={scale} intensity={intensity} hash={hash:016x} sfc={TICKS}");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = concat!(env!("CARGO_MANIFEST_DIR"), "/../../analysis/calibration/market_volatility");
    fs::create_dir_all(out)?;
    let mut csv = BufWriter::new(File::create(format!("{out}/sweep.csv"))?);
    writeln!(csv, "preset,seed,scale,jump_intensity,clustering,window,months,quarter_bars,trajectory_fnv1a64,abs_log_return_p50,abs_log_return_p95,abs_log_return_max,upper_wick_share,lower_wick_share,both_wick_share,kurtosis,jump_event_share,squared_return_lag1_acf")?;
    for preset in [PhysicsPreset::Legacy, PhysicsPreset::KeynesianSfc] { run(preset, 0.0, 0.0, &mut csv)?; }
    for scale in [0.5, 1.0, 2.0, 4.0] {
        for intensity in [0.0, 0.2, 0.5] { run(PhysicsPreset::KeynesianSfc, scale, intensity, &mut csv)?; }
    }
    Ok(())
}
