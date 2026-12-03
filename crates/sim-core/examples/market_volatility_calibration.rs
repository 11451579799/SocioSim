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

fn wick_shares(candles: &[Candle]) -> Option<[f64; 3]> {
    if candles.is_empty() {
        return None;
    }
    let mut spans = [0; 3];
    for c in candles {
        let up = c.high > c.open.max(c.close) + 1e-12;
        let down = c.low < c.open.min(c.close) - 1e-12;
        spans[0] += usize::from(up);
        spans[1] += usize::from(down);
        spans[2] += usize::from(up && down);
    }
    Some(spans.map(|count| count as f64 / candles.len() as f64))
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
    let [upper, lower, both] = wick_shares(candles).expect("legacy windows contain quarter bars");
    format!("{p50:.9},{p95:.9},{max:.9},{upper:.6},{lower:.6},{both:.6},{kurtosis:.6},{:.6},{acf:.6}", jumps as f64 / n)
}

fn full_quarters(monthly: &[Candle]) -> Vec<Candle> {
    all_quarters(&monthly[..monthly.len() - monthly.len() % 3])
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

struct MarketSample {
    monthly: Vec<Candle>,
    returns: Vec<f64>,
    news_jumps: Vec<bool>,
    max_abs_sfc: u128,
    hash: u64,
}

fn sample(
    preset: PhysicsPreset,
    scale: f64,
    intensity: f64,
    seed: u64,
    ticks: usize,
) -> Result<MarketSample, Box<dyn Error>> {
    let mut physics = preset.physics();
    physics.market_volatility_scale = scale;
    physics.market_news_jump_intensity = intensity;
    physics.market_volatility_clustering = CLUSTERING;
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let mut sample = MarketSample {
        monthly: Vec::with_capacity(ticks),
        returns: Vec::with_capacity(ticks.saturating_sub(1)),
        news_jumps: Vec::with_capacity(ticks),
        max_abs_sfc: 0,
        hash: OFFSET,
    };
    let mut prior_close: Option<f64> = None;
    for tick in 1..=ticks {
        let report = engine.step(PolicyPrimitives::default())?;
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        sample.max_abs_sfc = sample.max_abs_sfc.max(raw.unsigned_abs());
        assert_eq!(raw, 0_i128, "{preset:?} scale={scale} jump={intensity} seed={seed} tick={tick}");
        for byte in old_report_bytes(&report).iter().chain(raw.to_string().as_bytes()).chain([b'\n'].iter()) {
            sample.hash ^= u64::from(*byte);
            sample.hash = sample.hash.wrapping_mul(PRIME);
        }
        if let Some(previous) = prior_close {
            sample.returns.push((report.finance.stock_index / previous).ln());
        }
        prior_close = Some(report.finance.stock_index);
        sample.monthly.push(Candle {
            open: report.finance.stock_open,
            high: report.finance.stock_high,
            low: report.finance.stock_low,
            close: report.finance.stock_index,
        });
        sample.news_jumps.push(engine.state.finance.last_news_jump);
    }
    Ok(sample)
}

fn run(preset: PhysicsPreset, scale: f64, intensity: f64, writer: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let seed = 42;
    let MarketSample { monthly, returns, news_jumps, hash, .. } = sample(preset, scale, intensity, seed, TICKS)?;
    let count_jumps = |ticks| news_jumps.iter().take(ticks).filter(|&&jump| jump).count();
    let name = match preset { PhysicsPreset::Legacy => "legacy", PhysicsPreset::KeynesianSfc => "keynesian_sfc", _ => unreachable!() };
    let windows = [("20k_full", &monthly[..], &returns[..], count_jumps(TICKS), full_quarters(&monthly)),
        ("2k_all", &monthly[..2_000], &returns[..1_999], count_jumps(2_000), all_quarters(&monthly[..2_000]))];
    for (window, months, rs, jump_count, bars) in windows {
        writeln!(writer, "{name},{seed},{scale},{intensity},{CLUSTERING},{window},{},{},{:016x},{}",
            months.len(), bars.len(), hash, moments(rs, &bars, jump_count))?;
    }
    println!("{name} scale={scale} intensity={intensity} hash={hash:016x} sfc={TICKS}");
    Ok(())
}

fn run_narrow_v2(
    scale: f64,
    intensity: f64,
    seed: u64,
    ticks: usize,
    writer: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let MarketSample { monthly, returns, max_abs_sfc, hash, .. } =
        sample(PhysicsPreset::KeynesianSfc, scale, intensity, seed, ticks)?;
    let mut abs_returns: Vec<f64> = returns.iter().map(|value| value.abs()).collect();
    let abs_p95 = quantile(&mut abs_returns, 0.95);
    let sigma = if returns.len() >= 2 {
        let n = returns.len() as f64;
        let mean = returns.iter().sum::<f64>() / n;
        let variance = returns.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / n;
        Some(variance.sqrt())
    } else {
        None
    };
    let quarters = full_quarters(&monthly);
    // No complete quarter means wick shares have no support. Two months give
    // one return, enough for an empirical quantile but not dispersion.
    let sigma_csv = sigma.map_or_else(String::new, |value| format!("{value:.9}"));
    let [upper, lower, both] = wick_shares(&quarters)
        .map_or_else(|| std::array::from_fn(|_| String::new()), |values| values.map(|value| format!("{value:.6}")));
    writeln!(
        writer,
        "keynesian_sfc,{seed},{scale},{intensity},{CLUSTERING},{ticks},{},{},{sigma_csv},{abs_p95:.9},{upper},{lower},{both},{max_abs_sfc},{hash:016x}",
        monthly.len(),
        quarters.len(),
    )?;
    println!(
        "narrow-v2 seed={seed} scale={scale} ticks={ticks} sigma={} abs_p95={abs_p95:.6} sfc={max_abs_sfc}",
        sigma.map_or_else(|| "N/A".to_owned(), |value| format!("{value:.6}")),
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).and_then(|arg| arg.to_str()) == Some("--narrow-v2") {
        let out = args
            .get(2)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../analysis/calibration/market_volatility/v2"
                ))
            });
        if args.len() > 4 {
            return Err("usage: market_volatility_calibration --narrow-v2 [output-dir] [ticks]".into());
        }
        let ticks = match args.get(3) {
            Some(arg) => arg.to_str().ok_or("invalid ticks")?.parse::<usize>()?,
            None => TICKS,
        };
        if ticks < 2 {
            return Err("narrow-v2 ticks must be at least 2".into());
        }
        fs::create_dir_all(&out)?;
        let mut csv = BufWriter::new(File::create(out.join("sweep.csv"))?);
        writeln!(csv, "preset,seed,scale,jump_intensity,clustering,ticks,months,quarter_bars,monthly_log_return_sigma,abs_log_return_p95,upper_wick_share,lower_wick_share,both_wick_share,max_abs_sfc_residual_raw,trajectory_fnv1a64")?;
        for seed in [42, 1, 2] {
            for scale in [2.0, 2.1, 2.2] {
                run_narrow_v2(scale, 0.2, seed, ticks, &mut csv)?;
            }
        }
        return Ok(());
    }
    if args.len() > 1 {
        return Err("usage: market_volatility_calibration [--narrow-v2 [output-dir] [ticks]]".into());
    }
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
