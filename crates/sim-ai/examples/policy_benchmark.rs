use serde::{Deserialize, Serialize};
use serde_json::Value;
use sim_ai::{
    AiAllocatorError, BENCHMARK_POLICY_PROTOCOL, BENCHMARK_RESPONSE_BYTE_LIMIT,
    OpenAiCompatibleAllocator, POLICY_OUTPUT_TOKEN_LIMIT, ProviderApiKey, ProviderEndpoint,
    TokenUsage,
};
use sim_core::{AblationConfig, ExogenousShock, PolicyPrimitives, PresetSuite, SimulationEngine};
use sim_pomdp::{McpToolCall, PomdpEnvironment, PublicObservation};
use std::{env, io::{self, Write}, path::{Path, PathBuf}, time::Instant};
use tokio::time::{Duration, timeout};

const SCENARIO: &str = "reality-flow-financial-panic-v1";
const SUITE: &str = "reality_flow";
const MONTHS: u64 = 24;
const INTERVAL: u64 = 3;
const PANIC_START: u64 = 7;
const PANIC_MONTHS: u64 = 6;
const DECISIONS: u64 = (MONTHS - 1) / INTERVAL;
const CALL_TIMEOUT_SECONDS: u64 = 35;
const USAGE: &str = "policy_benchmark [--seeds 42,73] [--mock | --live] [--out FILE] | policy_benchmark --replay FILE";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Protocol {
    scenario: String,
    suite: String,
    months: u64,
    decision_interval_months: u64,
    shock: ExogenousShock,
    shock_start_month: u64,
    shock_months: u64,
    prompt_and_tool_version: String,
    provider_calls_per_seed: u64,
    provider_call_timeout_seconds: u64,
    requested_max_output_tokens_per_call: u32,
    max_response_bytes_per_call: usize,
}

impl Protocol {
    fn current() -> Self {
        Self {
            scenario: SCENARIO.into(),
            suite: SUITE.into(),
            months: MONTHS,
            decision_interval_months: INTERVAL,
            shock: ExogenousShock::FinancialPanic,
            shock_start_month: PANIC_START,
            shock_months: PANIC_MONTHS,
            prompt_and_tool_version: BENCHMARK_POLICY_PROTOCOL.into(),
            provider_calls_per_seed: DECISIONS,
            provider_call_timeout_seconds: CALL_TIMEOUT_SECONDS,
            requested_max_output_tokens_per_call: POLICY_OUTPUT_TOKEN_LIMIT,
            max_response_bytes_per_call: BENCHMARK_RESPONSE_BYTE_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Event {
    Opening,
    BetweenDecisions,
    NoAction,
    RuleDecision,
    Accepted,
    InvalidAction,
    Timeout,
    ProviderError,
    OutputLimit,
}

struct Decision {
    event: Event,
    policy: Option<PolicyPrimitives>,
    call: Option<Call>,
}

impl Decision {
    fn hold(event: Event) -> Self {
        Self {
            event,
            policy: None,
            call: None,
        }
    }

    fn apply(event: Event, policy: PolicyPrimitives) -> Self {
        Self {
            event,
            policy: Some(policy),
            call: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Call {
    elapsed_ms: u64,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Month {
    month: u64,
    observation_month: Option<u64>,
    active_shock: ExogenousShock,
    event: Event,
    policy_changed: bool,
    policy: PolicyPrimitives,
    provider_call: Option<Call>,
    net_financial_assets_raw: String,
    outcome: Outcome,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Outcome {
    real_gdp: f64,
    employment: f64,
    shortage: f64,
    public_debt_to_gdp: f64,
    private_debt_to_gdp: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Comparison {
    mean_real_gdp_pct: f64,
    mean_employment_pp: f64,
    mean_shortage_pp: f64,
    mean_public_debt_to_gdp_pp: f64,
    mean_private_debt_to_gdp_pp: f64,
    peak_public_debt_to_gdp_pp: f64,
    peak_private_debt_to_gdp_pp: f64,
    passes_outcome_guardrails: bool,
    weighted_score: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BranchResult {
    months: Vec<Month>,
    provider_calls: usize,
    accepted_actions: usize,
    invalid_actions: usize,
    timeouts: usize,
    provider_errors: usize,
    output_limit_events: usize,
}

impl BranchResult {
    fn from_months(months: Vec<Month>) -> Self {
        let count = |event| months.iter().filter(|month| month.event == event).count();
        Self {
            provider_calls: months
                .iter()
                .filter(|month| month.provider_call.is_some())
                .count(),
            accepted_actions: count(Event::Accepted),
            invalid_actions: count(Event::InvalidAction),
            timeouts: count(Event::Timeout),
            provider_errors: count(Event::ProviderError),
            output_limit_events: count(Event::OutputLimit),
            months,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SeedResult {
    seed: u64,
    no_action: BranchResult,
    public_rule: BranchResult,
    public_rule_vs_no_action: Comparison,
    candidate: Option<BranchResult>,
    candidate_vs_no_action: Option<Comparison>,
    candidate_vs_public_rule: Option<Comparison>,
    candidate_passes_guardrails: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    protocol: Protocol,
    engine_package_version: String,
    candidate_kind: Option<String>,
    model: Option<String>,
    seeds: Vec<SeedResult>,
}

struct Branch {
    economy: SimulationEngine,
    environment: PomdpEnvironment,
    observation: Option<PublicObservation>,
    policy: PolicyPrimitives,
}

impl Branch {
    fn step(
        &mut self,
        month: u64,
        decision: Decision,
    ) -> Result<Month, Box<dyn std::error::Error>> {
        let observation_month = self.observation.as_ref().map(|obs| obs.tick);
        let previous = self.policy.clone();
        if let Some(policy) = decision.policy {
            self.policy = policy;
        }
        if month == PANIC_START {
            self.economy
                .trigger_shock(ExogenousShock::FinancialPanic, PANIC_MONTHS);
            self.environment
                .trigger_shock(ExogenousShock::FinancialPanic, PANIC_MONTHS);
        }
        let report = self.economy.step(self.policy.clone())?;
        let observation = self.environment.step_and_observe(self.policy.clone())?;
        let expected_shock = if (PANIC_START..PANIC_START + PANIC_MONTHS).contains(&month) {
            ExogenousShock::FinancialPanic
        } else {
            ExogenousShock::None
        };
        let nfa = self.economy.state.ledger.net_financial_assets_raw()?;
        let employment = 1.0 - report.unemployment_rate;
        let outcome = Outcome {
            real_gdp: report.real_gdp,
            employment,
            shortage: report.shortage_ratio,
            public_debt_to_gdp: report.gov_debt_to_gdp_annual,
            private_debt_to_gdp: report.private_debt_to_gdp_annual,
        };
        if report.tick != month
            || observation.tick != month
            || report.active_shock != expected_shock
            || nfa != 0
            || report.real_gdp <= 0.0
            || !(0.0..=1.0).contains(&employment)
            || !(0.0..=1.0).contains(&report.shortage_ratio)
            || ![
                report.real_gdp,
                outcome.public_debt_to_gdp,
                outcome.private_debt_to_gdp,
            ]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(format!(
                "invalid trajectory at month {month}, seed {}",
                self.economy.state.world_seed
            )
            .into());
        }
        self.observation = Some(observation);
        Ok(Month {
            month,
            observation_month,
            active_shock: report.active_shock,
            event: decision.event,
            policy_changed: previous != self.policy,
            policy: self.policy.clone(),
            provider_call: decision.call,
            net_financial_assets_raw: nfa.to_string(),
            outcome,
        })
    }
}

fn decision_month(month: u64) -> bool {
    month > 1 && (month - 1).is_multiple_of(INTERVAL)
}

fn public_rule(opening: &PolicyPrimitives, obs: &PublicObservation) -> PolicyPrimitives {
    let mut policy = opening.clone();
    if obs.reported_unemployment_rate > 0.10 && obs.reported_inflation_monthly < 0.005 {
        policy.policy_interest_rate = (policy.policy_interest_rate - 0.01).max(0.0);
        policy.welfare_transfer_share += 0.02;
    } else if obs.reported_inflation_monthly > 0.01 {
        policy.policy_interest_rate += 0.01;
    }
    policy
}

async fn live_decision(allocator: &OpenAiCompatibleAllocator, branch: &Branch) -> Decision {
    let start = Instant::now();
    let obs = branch
        .observation
        .as_ref()
        .expect("decisions follow opening months");
    let reply = timeout(
        Duration::from_secs(CALL_TIMEOUT_SECONDS),
        allocator.decide_benchmark_policy(obs, &branch.policy, INTERVAL),
    )
    .await;
    let mut usage = TokenUsage::default();
    let mut decision = match reply {
        Err(_) => Decision::hold(Event::Timeout),
        Ok(Err(AiAllocatorError::InvalidAction(_))) => Decision::hold(Event::InvalidAction),
        Ok(Err(_)) => Decision::hold(Event::ProviderError),
        Ok(Ok(reply)) => {
            usage = reply.usage;
            if usage
                .completion_tokens
                .is_some_and(|tokens| tokens > u64::from(POLICY_OUTPUT_TOKEN_LIMIT))
                || reply.finish_reason == Some("length")
            {
                Decision::hold(Event::OutputLimit)
            } else if let [McpToolCall::UpdatePolicy(policy)] = reply.actions.as_slice()
                && reply.action_error.is_none()
            {
                Decision::apply(Event::Accepted, policy.clone())
            } else {
                Decision::hold(Event::InvalidAction)
            }
        }
    };
    decision.call = Some(Call {
        elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
    });
    decision
}

fn mock_decision(month: u64, branch: &Branch, opening: &PolicyPrimitives) -> Decision {
    match month {
        7 => Decision::hold(Event::InvalidAction),
        10 => Decision::hold(Event::Timeout),
        13 => Decision::hold(Event::ProviderError),
        16 => Decision::hold(Event::OutputLimit),
        _ => Decision::apply(
            Event::Accepted,
            public_rule(opening, branch.observation.as_ref().unwrap()),
        ),
    }
}

fn compare(branch: &BranchResult, baseline: &BranchResult) -> Comparison {
    let average = |r: &BranchResult, get: fn(&Outcome) -> f64| {
        r.months.iter().map(|row| get(&row.outcome)).sum::<f64>() / MONTHS as f64
    };
    let peak = |r: &BranchResult, get: fn(&Outcome) -> f64| {
        r.months
            .iter()
            .map(|row| get(&row.outcome))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let gdp = 100.0 * (average(branch, |o| o.real_gdp) / average(baseline, |o| o.real_gdp) - 1.0);
    let mean_delta = |get| 100.0 * (average(branch, get) - average(baseline, get));
    let peak_delta = |get| 100.0 * (peak(branch, get) - peak(baseline, get));
    let employment = mean_delta(|o| o.employment);
    let shortage = mean_delta(|o| o.shortage);
    let public = mean_delta(|o| o.public_debt_to_gdp);
    let private = mean_delta(|o| o.private_debt_to_gdp);
    let peak_public = peak_delta(|o| o.public_debt_to_gdp);
    let peak_private = peak_delta(|o| o.private_debt_to_gdp);
    Comparison {
        mean_real_gdp_pct: gdp,
        mean_employment_pp: employment,
        mean_shortage_pp: shortage,
        mean_public_debt_to_gdp_pp: public,
        mean_private_debt_to_gdp_pp: private,
        peak_public_debt_to_gdp_pp: peak_public,
        peak_private_debt_to_gdp_pp: peak_private,
        passes_outcome_guardrails: gdp >= -5.0
            && employment >= -2.0
            && shortage <= 2.0
            && peak_public <= 10.0
            && peak_private <= 10.0,
        weighted_score: gdp + employment - shortage - 0.1 * (public.max(0.0) + private.max(0.0)),
    }
}

enum Candidate<'a> {
    Mock,
    Live(&'a OpenAiCompatibleAllocator),
    Replay(&'a BranchResult),
}

async fn simulate(
    seed: u64,
    candidate: Option<Candidate<'_>>,
) -> Result<SeedResult, Box<dyn std::error::Error>> {
    let suite = PresetSuite::by_id(SUITE).ok_or("benchmark suite missing")?;
    let initial_policy = suite.policy.clone();
    let mut economy = SimulationEngine::new(seed, AblationConfig::default());
    suite.apply_physics(&mut economy)?;
    let mut environment = PomdpEnvironment::new(seed, AblationConfig::default());
    environment.set_world_physics(suite.physics)?;
    let fork = || Branch {
        economy: economy.fork(),
        environment: environment.fork(),
        observation: None,
        policy: initial_policy.clone(),
    };
    let mut inactive = fork();
    let mut rule = fork();
    let mut model = candidate.as_ref().map(|_| fork());
    let mut no_action_rows = Vec::new();
    let mut rule_rows = Vec::new();
    let mut model_rows = Vec::new();
    for month in 1..=MONTHS {
        let hold = if month == 1 {
            Event::Opening
        } else {
            Event::BetweenDecisions
        };
        let (inactive_decision, rule_decision) = if decision_month(month) {
            let policy = public_rule(&initial_policy, rule.observation.as_ref().unwrap());
            (
                Decision::hold(Event::NoAction),
                Decision::apply(Event::RuleDecision, policy),
            )
        } else {
            (Decision::hold(hold), Decision::hold(hold))
        };
        no_action_rows.push(inactive.step(month, inactive_decision)?);
        rule_rows.push(rule.step(month, rule_decision)?);
        if let (Some(candidate), Some(branch)) = (&candidate, &mut model) {
            let decision = if decision_month(month) {
                match candidate {
                    Candidate::Mock => mock_decision(month, branch, &initial_policy),
                    Candidate::Live(allocator) => live_decision(allocator, branch).await,
                    Candidate::Replay(record) => replay_decision(record, month)?,
                }
            } else {
                Decision::hold(hold)
            };
            model_rows.push(branch.step(month, decision)?);
        }
    }
    let no_action = BranchResult::from_months(no_action_rows);
    let public_rule = BranchResult::from_months(rule_rows);
    let candidate = candidate.map(|_| BranchResult::from_months(model_rows));
    let candidate_vs_no_action = candidate.as_ref().map(|r| compare(r, &no_action));
    let candidate_vs_public_rule = candidate.as_ref().map(|r| compare(r, &public_rule));
    let candidate_passes_guardrails = candidate.as_ref().map(|r| {
        r.accepted_actions * 5 >= DECISIONS as usize * 4
            && candidate_vs_no_action
                .as_ref()
                .unwrap()
                .passes_outcome_guardrails
            && candidate_vs_public_rule
                .as_ref()
                .unwrap()
                .passes_outcome_guardrails
    });
    Ok(SeedResult {
        seed,
        public_rule_vs_no_action: compare(&public_rule, &no_action),
        no_action,
        public_rule,
        candidate,
        candidate_vs_no_action,
        candidate_vs_public_rule,
        candidate_passes_guardrails,
    })
}

fn replay_decision(record: &BranchResult, month: u64) -> Result<Decision, String> {
    let row = record
        .months
        .get((month - 1) as usize)
        .ok_or("incomplete replay")?;
    let policy = match row.event {
        Event::Accepted => Some(row.policy.clone()),
        Event::InvalidAction | Event::Timeout | Event::ProviderError | Event::OutputLimit => None,
        _ => return Err(format!("unexpected decision in replay at month {month}")),
    };
    Ok(Decision {
        event: row.event,
        policy,
        call: row.provider_call.clone(),
    })
}

fn equal_recorded_values(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.get(key)
                        .is_some_and(|other| equal_recorded_values(value, other))
                })
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal_recorded_values(a, b))
        }
        _ => left == right,
    }
}

async fn replay(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let record: Record = serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?;
    if record.protocol != Protocol::current()
        || record.engine_package_version != env!("CARGO_PKG_VERSION")
        || record.seeds.is_empty()
    {
        return Err("replay requires the recorded protocol and simulator package version".into());
    }
    for expected in &record.seeds {
        let actual = simulate(
            expected.seed,
            expected.candidate.as_ref().map(Candidate::Replay),
        )
        .await?;
        if !equal_recorded_values(
            &serde_json::to_value(&actual)?,
            &serde_json::to_value(expected)?,
        ) {
            return Err(
                format!("trajectory or summary diverged for seed {}", expected.seed).into(),
            );
        }
    }
    println!(
        "Verified {} seeded trajectories per strategy over {MONTHS} months, without provider calls.",
        record.seeds.len()
    );
    Ok(())
}

fn configured_provider() -> Result<OpenAiCompatibleAllocator, Box<dyn std::error::Error>> {
    let endpoint = env::var("SOCIOSIM_BENCHMARK_BASE_URL")
        .map_err(|_| "set SOCIOSIM_BENCHMARK_BASE_URL for --live")?;
    let model = env::var("SOCIOSIM_BENCHMARK_MODEL")
        .map_err(|_| "set SOCIOSIM_BENCHMARK_MODEL for --live")?;
    let key = env::var("SOCIOSIM_BENCHMARK_API_KEY")
        .ok()
        .filter(|key| !key.is_empty());
    let key = key.as_deref().map(ProviderApiKey::parse).transpose()?;
    Ok(OpenAiCompatibleAllocator::new(
        ProviderEndpoint::parse(&endpoint)?,
        model,
        key,
    )?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The simulation and its replay future can exceed the default Windows main stack.
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| run().map_err(|error| error.to_string()))?
        .join()
        .expect("policy benchmark thread panicked")?;
    Ok(())
}

#[tokio::main]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            return Ok(());
        }
        [flag, path] if flag == "--replay" => return replay(path.into()).await,
        _ => {}
    }
    let mut seeds = None;
    let mut output: Option<PathBuf> = None;
    let mut mode = None;
    let mut args = args.iter();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--seeds" if seeds.is_none() => {
                seeds = Some(
                    args.next()
                        .ok_or(USAGE)?
                        .split(',')
                        .map(|s| s.trim().parse::<u64>())
                        .collect::<Result<Vec<_>, _>>()?,
                );
            }
            "--out" if output.is_none() => output = Some(args.next().ok_or(USAGE)?.into()),
            "--mock" | "--live" if mode.is_none() => mode = Some(argument.as_str()),
            _ => return Err(USAGE.into()),
        }
    }
    let seeds = seeds.unwrap_or_else(|| vec![42, 73]);
    if seeds
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != seeds.len()
    {
        return Err("duplicate seeds".into());
    }
    let allocator = (mode == Some("--live"))
        .then(configured_provider)
        .transpose()?;
    let mut temporary = if let Some(path) = &output {
        if path.try_exists()? {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "output already exists").into());
        }
        let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Some(tempfile::NamedTempFile::new_in(directory)?)
    } else {
        None
    };
    let mut record = Record {
        protocol: Protocol::current(),
        engine_package_version: env!("CARGO_PKG_VERSION").into(),
        candidate_kind: mode.map(|m| m.trim_start_matches("--").to_owned()),
        model: allocator.as_ref().map(|a| a.model_id.clone()),
        seeds: Vec::new(),
    };
    for seed in seeds {
        let candidate = if mode == Some("--mock") {
            Some(Candidate::Mock)
        } else {
            allocator.as_ref().map(Candidate::Live)
        };
        record.seeds.push(simulate(seed, candidate).await?);
    }
    let mut stdout = io::stdout().lock();
    let writer: &mut dyn Write = match &mut temporary {
        Some(file) => file.as_file_mut(),
        None => &mut stdout,
    };
    serde_json::to_writer_pretty(&mut *writer, &record)?;
    writeln!(writer)?;
    writer.flush()?;
    if let (Some(file), Some(path)) = (temporary, output) {
        file.persist_noclobber(path)?;
    }
    Ok(())
}
