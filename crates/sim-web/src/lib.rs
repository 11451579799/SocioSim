use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sim_ai::run_detailed_arena_from_world;
use sim_core::exogenous::ExternalShockProcess;
use sim_core::{
    AblationConfig, ChaosRequest, EconomicSchool, ExogenousShock, InstitutionalCosts,
    InstitutionalRules, IrfRequest, NUM_SECTORS, NationalProfileId, PendingPolicySummary,
    PhysicsPreset, PolicyPrimitives, PresetSuite, SectorId, SimulationEngine, TickReport,
    WorldPhysics, build_national_engine, compute_institutional_costs, run_irf, run_irf_suite,
};
use sim_data::{DataLakeStore, query_parquet_table_preview};
use sim_pomdp::{PilotExperimentReport, PolicyPatch, PomdpEnvironment, PublicObservation};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

mod debug_bundle;
mod narrator;
mod provider;
mod streaming;
pub use streaming::router;

const DEFAULT_SUITE_ID: &str = "reality_policy_candidate";

fn default_suite() -> PresetSuite {
    PresetSuite::by_id(DEFAULT_SUITE_ID).expect("the web default suite is registered")
}

fn configured_engines(
    seed: u64,
    ablation: AblationConfig,
    physics: &WorldPhysics,
    institutions: InstitutionalRules,
) -> Result<(SimulationEngine, PomdpEnvironment), String> {
    let mut engine = SimulationEngine::new(seed, ablation);
    let mut pomdp = PomdpEnvironment::new(seed, ablation);
    engine.set_world_physics(physics.clone())?;
    pomdp.set_world_physics(physics.clone())?;
    engine.set_institutional_rules(institutions)?;
    pomdp.set_institutional_rules(institutions)?;
    Ok((engine, pomdp))
}

#[derive(Debug, Clone)]
pub struct HttpReply {
    pub status: StatusCode,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShockOptionDto {
    pub id: ExogenousShock,
    pub label_zh: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SectorSnapshotDto {
    pub index: usize,
    pub name_zh: &'static str,
    pub department: &'static str,
    pub is_necessity: bool,
    pub price: f64,
    pub output: f64,
    pub demand: f64,
    pub inventory: f64,
    pub capital_stock: f64,
    pub firm_deposits: f64,
    pub bank_loans: f64,
    pub labor_value: f64,
    pub direct_labor: f64,
    pub capital_coeff: f64,
    pub tfp: f64,
    pub tobin_q: f64,
    pub efp: f64,
    pub admin_price_weight: f64,
    pub rationing_weight: f64,
    pub bailout_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LedgerSummaryDto {
    pub hh_low_mpc_deposits: f64,
    pub hh_high_mpc_deposits: f64,
    pub gov_deposits: f64,
    pub gov_bonds_liab: f64,
    pub bank_reserves: f64,
    pub bank_loans_total: f64,
    pub bank_gov_bonds: f64,
    pub cb_gov_bonds: f64,
    pub bank_deposits_liab: f64,
    pub private_money_supply_m1: f64,
    pub treasury_tga: f64,
    pub bank_equity: f64,
    pub bank_total_assets: f64,
    pub bank_tier1_leverage_ratio: f64,
    pub bank_car: f64,
    pub bank_lcr: f64,
    pub cumulative_npl_writeoffs: f64,
    pub net_financial_assets_raw: String,
    pub exact_conservation_ok: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegionDto {
    pub index: usize,
    pub id: String,
    pub name_zh: String,
    pub specialization: String,
    pub lon: f64,
    pub lat: f64,
    pub land_rent_index: f64,
    pub population_share: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorridorDto {
    pub from_idx: usize,
    pub to_idx: usize,
    pub from_name: String,
    pub to_name: String,
    pub capacity: f64,
    pub current_load: f64,
    pub load_ratio: f64,
    pub freight_cost_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateSnapshotDto<History = Vec<TickReport>> {
    pub tick: u64,
    pub world_seed: u64,
    pub active_shock: ExogenousShock,
    pub shock_ticks_remaining: u64,
    pub shock_recovering: bool,
    pub smart_shock_enabled: bool,
    pub shock_options: Vec<ShockOptionDto>,
    pub policy: PolicyPrimitives,
    pub effective_policy: PolicyPrimitives,
    pub pending_policies: Vec<PendingPolicySummary>,
    pub world_physics: WorldPhysics,
    pub institutions: InstitutionalRules,
    pub active_policy_anchor: Option<&'static str>,
    pub physics_presets: [PhysicsPreset; PhysicsPreset::ALL.len()],
    pub economic_schools: Vec<EconomicSchoolDto>,
    pub active_economic_school: Option<EconomicSchool>,
    pub physics_suites: Vec<PhysicsSuiteDto>,
    pub active_suite: Option<&'static str>,
    pub physics_warnings: Vec<String>,
    pub ablation: AblationConfig,
    pub costs: InstitutionalCosts,
    pub sectors: Vec<SectorSnapshotDto>,
    pub a_matrix: [[f64; NUM_SECTORS]; NUM_SECTORS],
    pub ledger: LedgerSummaryDto,
    pub latest_report: Option<TickReport>,
    pub history_cursor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_start: Option<usize>,
    pub report_history: History,
    pub latest_obs: Option<PublicObservation>,
    pub regions: Vec<RegionDto>,
    pub corridors: Vec<CorridorDto>,
    pub audit_history: Vec<String>,
    pub last_pilot: Option<PilotExperimentReport>,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EconomicSchoolDto {
    pub id: EconomicSchool,
    pub label_zh: &'static str,
    pub mechanism_zh: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhysicsSuiteDto {
    pub id: &'static str,
    pub label_zh: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveSlotSummary {
    pub id: String,
    pub label: String,
    pub auto: bool,
    pub tick: u64,
    pub world_seed: u64,
    pub real_gdp: f64,
    pub exact_conservation_ok: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct CreateSaveReq {
    label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct SaveIdReq {
    id: String,
}

#[derive(Debug, Clone)]
struct ScheduledScenarioShock {
    at_tick: u64,
    shock: ExogenousShock,
    duration: u64,
}

fn default_scenario_shock_duration() -> u64 {
    6
}

#[derive(Debug, Clone, Deserialize)]
struct ScenarioShockSpec {
    shock: ExogenousShock,
    #[serde(default = "default_scenario_shock_duration")]
    duration: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct ScheduledShockSpec {
    #[serde(default)]
    at_tick: Option<u64>,
    #[serde(default)]
    offset_ticks: Option<u64>,
    shock: ExogenousShock,
    #[serde(default = "default_scenario_shock_duration")]
    duration: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct ScenarioImportReq {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    warmup_ticks: Option<usize>,
    #[serde(default)]
    suite: Option<String>,
    #[serde(default)]
    calibration_profile: Option<NationalProfileId>,
    #[serde(default)]
    physics_preset: Option<PhysicsPreset>,
    #[serde(default)]
    school: Option<EconomicSchool>,
    #[serde(default)]
    physics: Option<WorldPhysics>,
    #[serde(default)]
    institutions: Option<InstitutionalRules>,
    #[serde(default)]
    ablation: Option<AblationConfig>,
    #[serde(default)]
    policy: Option<PolicyPrimitives>,
    #[serde(default)]
    policy_patch: Option<PolicyPatch>,
    #[serde(default)]
    smart_shock_enabled: Option<bool>,
    #[serde(default)]
    initial_shock: Option<ScenarioShockSpec>,
    #[serde(default)]
    scheduled_shocks: Vec<ScheduledShockSpec>,
}

pub struct SaveSlot {
    pub id: String,
    pub label: String,
    pub auto: bool,
    pub tick: u64,
    pub world_seed: u64,
    pub real_gdp: f64,
    pub exact_conservation_ok: bool,
    pub engine: SimulationEngine,
    pub pomdp: PomdpEnvironment,
    pub draft_policy: PolicyPrimitives,
    // A save refers to a prefix of the append-only live history. Once we
    // leave that timeline its saves share a single immutable backing vector.
    history_len: usize,
    frozen_history: Option<Arc<Vec<TickReport>>>,
    pub latest_obs: Option<PublicObservation>,
    pub audit_history: Vec<String>,
    pub last_pilot: Option<PilotExperimentReport>,
    smart_shock_enabled: bool,
    external_shocks: ExternalShockProcess,
    active_scenario_name: Option<String>,
    scheduled_shocks: Vec<ScheduledScenarioShock>,
}

impl SaveSlot {
    fn summary(&self) -> SaveSlotSummary {
        SaveSlotSummary {
            id: self.id.clone(),
            label: self.label.clone(),
            auto: self.auto,
            tick: self.tick,
            world_seed: self.world_seed,
            real_gdp: self.real_gdp,
            exact_conservation_ok: self.exact_conservation_ok,
        }
    }
}

pub struct WebAppState {
    pub engine: SimulationEngine,
    pub pomdp: PomdpEnvironment,
    pub draft_policy: PolicyPrimitives,
    pub report_history: Vec<TickReport>,
    pub latest_obs: Option<PublicObservation>,
    pub audit_history: Vec<String>,
    pub last_pilot: Option<PilotExperimentReport>,
    pub status_message: String,
    pub web_root: PathBuf,
    session_id: u128,
    revision: u64,
    takeover_lock: Arc<Mutex<()>>,
    provider: provider::ProviderConfig,
    smart_shock_enabled: bool,
    external_shocks: ExternalShockProcess,
    active_scenario_name: Option<String>,
    scheduled_shocks: Vec<ScheduledScenarioShock>,
    pub saves: Vec<SaveSlot>,
    next_save_seq: u64,
    debug_logging_enabled: bool,
}

impl WebAppState {
    pub fn new(seed: u64, warmup_ticks: usize, web_root: PathBuf) -> Self {
        let ablation = AblationConfig::default();
        let debug_logging_enabled = std::env::var("SOCIO_SIM_DEBUG_LOG").is_ok_and(|value| value == "1");
        let suite = default_suite();
        let (mut engine, mut pomdp) = configured_engines(seed, ablation, &suite.physics, InstitutionalRules::default())
            .expect("the web default suite has valid physics");
        engine.seed_policy(suite.policy.clone());
        pomdp.seed_policy(suite.policy.clone());
        engine.set_debug_log_capacity(if debug_logging_enabled { 4096 } else { 0 });
        let mut st = Self {
            engine,
            pomdp,
            draft_policy: suite.policy,
            report_history: Vec::with_capacity(256),
            latest_obs: None,
            audit_history: Vec::new(),
            last_pilot: None,
            status_message: "就绪 · 严格 i128 SFC 零误差守恒已验证".into(),
            web_root,
            session_id: rand::random(),
            revision: 0,
            takeover_lock: Arc::new(Mutex::new(())),
            provider: provider::ProviderConfig::default(),
            smart_shock_enabled: false,
            external_shocks: ExternalShockProcess::default(),
            active_scenario_name: None,
            scheduled_shocks: Vec::new(),
            saves: Vec::new(),
            next_save_seq: 1,
            debug_logging_enabled,
        };
        st.advance_and_save(warmup_ticks, Some("初始基线"));
        st
    }

    pub fn capture_save(&mut self, label: String, auto: bool) -> SaveSlotSummary {
        let id = format!("save-{:04}", self.next_save_seq);
        self.next_save_seq += 1;
        let real_gdp = self.report_history.last().map(|r| r.real_gdp).unwrap_or(0.0);
        let exact_conservation_ok = matches!(self.engine.state.ledger.net_financial_assets_raw(), Ok(0));
        let slot = SaveSlot {
            id,
            label,
            auto,
            tick: self.engine.state.tick,
            world_seed: self.engine.state.world_seed,
            real_gdp,
            exact_conservation_ok,
            engine: self.engine.fork(),
            pomdp: self.pomdp.fork(),
            draft_policy: self.draft_policy.clone(),
            history_len: self.report_history.len(),
            frozen_history: None,
            latest_obs: self.latest_obs.clone(),
            audit_history: self.audit_history.clone(),
            last_pilot: self.last_pilot.clone(),
            smart_shock_enabled: self.smart_shock_enabled,
            external_shocks: self.external_shocks,
            active_scenario_name: self.active_scenario_name.clone(),
            scheduled_shocks: self.scheduled_shocks.clone(),
        };
        let summary = slot.summary();
        self.saves.push(slot);
        let auto_count = self.saves.iter().filter(|s| s.auto).count();
        if auto_count > 24 {
            if let Some(pos) = self.saves.iter().position(|s| s.auto) {
                self.saves.remove(pos);
            }
        }
        summary
    }

    pub fn list_saves(&self) -> Vec<SaveSlotSummary> {
        self.saves.iter().rev().map(SaveSlot::summary).collect()
    }

    /// Read the reports for `self.saves[index]` without copying or restoring it.
    pub fn saved_report_history(&self, index: usize) -> Option<&[TickReport]> {
        let save = self.saves.get(index)?;
        save.frozen_history
            .as_deref()
            .unwrap_or(&self.report_history)
            .get(..save.history_len)
    }

    fn freeze_history(&mut self) {
        let reports = Arc::new(std::mem::take(&mut self.report_history));
        for save in &mut self.saves {
            if save.frozen_history.is_none() {
                save.frozen_history = Some(Arc::clone(&reports));
            }
        }
    }

    pub fn restore_save(&mut self, id: &str) -> Result<StateSnapshotDto, String> {
        let index = self.saves.iter().position(|s| s.id == id)
            .ok_or_else(|| format!("未找到存档 {id}"))?;
        let reports = self.saved_report_history(index)
            .ok_or_else(|| format!("存档历史记录不完整 {id}"))?
            .to_vec();
        self.freeze_history();
        self.report_history = reports;
        let saved = &self.saves[index];
        self.engine = saved.engine.fork();
        self.engine.set_debug_log_capacity(if self.debug_logging_enabled { 4096 } else { 0 });
        self.pomdp = saved.pomdp.fork();
        self.draft_policy = saved.draft_policy.clone();
        self.latest_obs = saved.latest_obs.clone();
        self.audit_history = saved.audit_history.clone();
        self.last_pilot = saved.last_pilot.clone();
        self.smart_shock_enabled = saved.smart_shock_enabled;
        self.external_shocks = saved.external_shocks;
        self.active_scenario_name = saved.active_scenario_name.clone();
        self.scheduled_shocks = saved.scheduled_shocks.clone();
        self.revision += 1;
        self.status_message = format!(
            "已回溯至存档 [{}] · T{} · SFC ≡ 0_i128",
            saved.label, self.engine.state.tick
        );
        Ok(self.snapshot())
    }

    pub fn step_ticks(&mut self, count: usize) {
        self.advance_and_save(count, None);
    }

    fn apply_shock(&mut self, shock: ExogenousShock, duration: u64) {
        self.engine.trigger_shock_with_recovery(shock, duration);
        self.pomdp.trigger_shock_with_recovery(shock, duration);
        self.revision += 1;
    }

    fn advance_external_shocks(&self) -> (ExternalShockProcess, Option<(ExogenousShock, u64)>) {
        let mut process = self.external_shocks;
        let state = &self.engine.state;
        let mut event = process.advance(state.world_seed, state.tick + 1);
        if !self.smart_shock_enabled || state.active_shock != ExogenousShock::None {
            event = None;
        }
        (process, event)
    }

    fn take_scheduled_shock(&mut self, next_tick: u64) -> Option<(ExogenousShock, u64)> {
        let pos = self
            .scheduled_shocks
            .iter()
            .position(|ev| ev.at_tick == next_tick)?;
        let ev = self.scheduled_shocks.remove(pos);
        Some((ev.shock, ev.duration))
    }

    fn advance_and_save(&mut self, count: usize, label: Option<&str>) {
        self.revision += 1;
        let n = count.clamp(1, 240);
        let mut last_scheduled_shock: Option<(ExogenousShock, u64, bool)> = None;
        for _ in 0..n {
            let next_tick = self.engine.state.tick + 1;
            let scripted = self.take_scheduled_shock(next_tick);
            let (external_shocks, auto_event) = self.advance_external_shocks();
            if let Some((shock, duration)) = scripted {
                self.apply_shock(shock, duration);
                last_scheduled_shock = Some((shock, next_tick, true));
            } else if let Some((shock, duration)) = auto_event {
                self.apply_shock(shock, duration);
                last_scheduled_shock = Some((shock, next_tick, false));
            }
            match self.engine.step(self.draft_policy.clone()) {
                Ok(rep) => {
                    self.external_shocks = external_shocks;
                    self.report_history.push(rep);
                }
                Err(e) => {
                    self.status_message = format!("SFC 守恒校验中断: {e}");
                    return;
                }
            }
            if let Ok(obs) = self.pomdp.step_and_observe(self.draft_policy.clone()) {
                self.latest_obs = Some(obs);
            }
        }
        self.status_message = format!(
            "Tick {} · 情景[{}] · SFC 净金融资产 ≡ 0_i128",
            self.engine.state.tick,
            self.engine.state.active_shock.label_zh()
        );
        if let Some((shock, tick, is_scripted)) = last_scheduled_shock {
            if is_scripted {
                let name = self.active_scenario_name.as_deref().unwrap_or("导入剧本");
                self.status_message
                    .push_str(&format!(" · 剧本「{name}」在 T{tick} 触发「{}」", shock.label_zh()));
            } else {
                self.status_message
                    .push_str(&format!(" · 智能仿真在 T{tick} 触发「{}」", shock.label_zh()));
            }
        }
        let label = label.map(str::to_owned).unwrap_or_else(|| format!("自动 · T{}", self.engine.state.tick));
        self.capture_save(label, true);
    }

    pub fn reset(&mut self, seed: u64, warmup_ticks: usize) {
        self.reset_world(seed, warmup_ticks, None, None)
            .expect("active world settings are valid");
    }

    fn reset_world(
        &mut self,
        seed: u64,
        warmup_ticks: usize,
        suite: Option<PresetSuite>,
        calibration_profile: Option<NationalProfileId>,
    ) -> Result<(), String> {
        let (mut engine, mut pomdp, policy, label) = if let Some(profile) = calibration_profile {
            let (base_engine, mut cal_policy, _ras) =
                build_national_engine(profile, seed, self.engine.ablation)?;
            if let Some(s) = suite {
                let mut e = base_engine;
                e.set_world_physics(s.physics.clone())?;
                cal_policy = s.policy;
                let mut p = PomdpEnvironment::from_engine(e.fork());
                p.set_world_physics(s.physics)?;
                (e, p, cal_policy, format!("{} · {}", profile.label_zh(), s.name_zh))
            } else {
                let p = PomdpEnvironment::from_engine(base_engine.fork());
                (base_engine, p, cal_policy, profile.label_zh().to_string())
            }
        } else {
            let (physics, policy, institutions, label) = match suite {
                Some(suite) => (
                    suite.physics,
                    suite.policy,
                    InstitutionalRules::default(),
                    suite.name_zh.to_string(),
                ),
                None => (
                    self.engine.state.world_physics.clone(),
                    self.draft_policy.clone(),
                    self.engine.institutional_rules(),
                    "沿用当前经济结构、制度与政策".to_string(),
                ),
            };
            let (e, p) = configured_engines(seed, self.engine.ablation, &physics, institutions)?;
            (e, p, policy, label)
        };
        engine.seed_policy(policy.clone());
        pomdp.seed_policy(policy.clone());
        self.capture_save(
            format!("新建前 · #{} · T{}", self.engine.state.world_seed, self.engine.state.tick),
            true,
        );
        self.engine = engine;
        self.engine.set_debug_log_capacity(if self.debug_logging_enabled { 4096 } else { 0 });
        self.pomdp = pomdp;
        self.draft_policy = policy;
        self.freeze_history();
        self.latest_obs = None;
        self.audit_history.clear();
        self.last_pilot = None;
        self.smart_shock_enabled = false;
        self.external_shocks = ExternalShockProcess::default();
        self.active_scenario_name = None;
        self.scheduled_shocks.clear();
        let warmup = warmup_ticks.clamp(1, 60);
        self.step_ticks(warmup);
        if self.report_history.len() == warmup {
            self.status_message = format!("已新建 #{seed} · {label}");
        }
        Ok(())
    }

    fn import_scenario(&mut self, req: ScenarioImportReq) -> Result<(), String> {
        let scenario_name = req
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("自定义剧本")
            .to_string();
        let seed = req.seed.unwrap_or(self.engine.state.world_seed);
        let warmup = req.warmup_ticks.unwrap_or(24).clamp(1, 120);
        let suite = match req.suite.as_deref() {
            Some(id) => Some(
                PresetSuite::by_id(id)
                    .ok_or_else(|| format!("未知经济套件：{id}"))?,
            ),
            None => None,
        };
        let ablation = req.ablation.unwrap_or(self.engine.ablation);
        let institutions = req.institutions.unwrap_or_else(|| self.engine.institutional_rules());

        // Validate and assemble base engine/pomdp before mutating live state.
        let (mut engine, mut pomdp, mut policy) = if let Some(profile) = req.calibration_profile {
            let (mut base_engine, mut cal_policy, _ras) =
                build_national_engine(profile, seed, ablation)?;
            if let Some(s) = suite {
                base_engine.set_world_physics(s.physics.clone())?;
                cal_policy = s.policy;
            }
            let mut p = PomdpEnvironment::from_engine(base_engine.fork());
            p.set_institutional_rules(institutions)?;
            base_engine.set_institutional_rules(institutions)?;
            (base_engine, p, cal_policy)
        } else {
            let (base_physics, base_policy) = match suite {
                Some(s) => (s.physics, s.policy),
                None => {
                    let s = default_suite();
                    (s.physics, s.policy)
                }
            };
            let (e, p) = configured_engines(seed, ablation, &base_physics, institutions)?;
            (e, p, base_policy)
        };

        if let Some(preset) = req.physics_preset {
            let ph = preset.physics();
            engine.set_world_physics(ph.clone())?;
            pomdp.set_world_physics(ph)?;
        }
        if let Some(school) = req.school {
            let mut ph = engine.state.world_physics.clone();
            school.configure(&mut ph);
            engine.set_world_physics(ph.clone())?;
            pomdp.set_world_physics(ph)?;
        }
        if let Some(ph) = req.physics {
            engine.set_world_physics(ph.clone())?;
            pomdp.set_world_physics(ph)?;
        }
        if let Some(full_policy) = req.policy {
            policy = full_policy;
        }
        if let Some(patch) = &req.policy_patch {
            policy = patch
                .apply_to(&policy)
                .map_err(|e| format!("剧本政策补丁校验失败：{e}"))?;
        }

        // Pre-validate scheduled shocks before mutating state.
        let base_tick = warmup as u64;
        let mut scheduled = Vec::with_capacity(req.scheduled_shocks.len());
        for (idx, item) in req.scheduled_shocks.into_iter().enumerate() {
            if item.shock == ExogenousShock::None {
                return Err(format!("scheduled_shocks[{idx}] 的 shock 不能为 None"));
            }
            let at_tick = match (item.at_tick, item.offset_ticks) {
                (Some(t), _) => t,
                (None, Some(off)) => base_tick.saturating_add(off.max(1)),
                (None, None) => {
                    return Err(format!(
                        "scheduled_shocks[{idx}] 必须提供 at_tick 或 offset_ticks"
                    ));
                }
            };
            scheduled.push(ScheduledScenarioShock {
                at_tick,
                shock: item.shock,
                duration: item.duration.clamp(1, 120),
            });
        }
        scheduled.sort_by_key(|ev| ev.at_tick);

        engine.seed_policy(policy.clone());
        pomdp.seed_policy(policy.clone());

        self.capture_save(
            format!(
                "导入剧本前 · #{} · T{}",
                self.engine.state.world_seed, self.engine.state.tick
            ),
            true,
        );

        self.engine = engine;
        self.engine
            .set_debug_log_capacity(if self.debug_logging_enabled { 4096 } else { 0 });
        self.pomdp = pomdp;
        self.draft_policy = policy;
        self.freeze_history();
        self.latest_obs = None;
        self.audit_history.clear();
        self.last_pilot = None;
        self.smart_shock_enabled = false;
        self.external_shocks = ExternalShockProcess::default();
        self.active_scenario_name = None;
        self.scheduled_shocks.clear();

        // Warm up cleanly under scenario's initial physics & policy before arming shocks.
        self.advance_and_save(warmup, Some(&format!("剧本 · {scenario_name}")));

        self.smart_shock_enabled = req.smart_shock_enabled.unwrap_or(false);
        self.active_scenario_name = Some(scenario_name.clone());
        self.scheduled_shocks = scheduled;

        let mut summary_parts = Vec::new();
        if let Some(init) = req.initial_shock {
            if init.shock != ExogenousShock::None {
                let dur = init.duration.clamp(1, 120);
                self.apply_shock(init.shock, dur);
                summary_parts.push(format!("初始冲击「{}」({dur}月)", init.shock.label_zh()));
            }
        }
        if !self.scheduled_shocks.is_empty() {
            summary_parts.push(format!("已排程 {} 个后续事件", self.scheduled_shocks.len()));
        }
        if let Some(desc) = req.description.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let short_desc: String = desc.chars().take(48).collect();
            summary_parts.push(short_desc);
        }

        let extra = if summary_parts.is_empty() {
            String::new()
        } else {
            format!(" · {}", summary_parts.join(" · "))
        };
        self.status_message = format!(
            "已导入剧本「{scenario_name}」 · #{seed} · T{}{} · SFC ≡ 0_i128",
            self.engine.state.tick, extra
        );
        self.revision += 1;
        Ok(())
    }

    fn commit_ai_tick(&mut self, policy: PolicyPrimitives) -> Result<(), String> {
        let mut engine = self.engine.fork();
        let mut pomdp = self.pomdp.fork();
        let next_tick = self.engine.state.tick + 1;
        let scripted_pos = self
            .scheduled_shocks
            .iter()
            .position(|ev| ev.at_tick == next_tick);
        let scripted_event = scripted_pos.map(|idx| {
            let ev = &self.scheduled_shocks[idx];
            (ev.shock, ev.duration)
        });
        let (external_shocks, auto_event) = self.advance_external_shocks();
        let triggered = if let Some((shock, duration)) = scripted_event {
            engine.trigger_shock_with_recovery(shock, duration);
            pomdp.trigger_shock_with_recovery(shock, duration);
            Some((shock, true))
        } else if let Some((shock, duration)) = auto_event {
            engine.trigger_shock_with_recovery(shock, duration);
            pomdp.trigger_shock_with_recovery(shock, duration);
            Some((shock, false))
        } else {
            None
        };
        let report = engine
            .step(policy.clone())
            .map_err(|error| error.to_string())?;
        let observation = pomdp
            .step_and_observe(policy.clone())
            .map_err(|error| error.to_string())?;
        if let Some(idx) = scripted_pos {
            self.scheduled_shocks.remove(idx);
        }
        self.engine = engine;
        self.pomdp = pomdp;
        self.draft_policy = policy;
        self.external_shocks = external_shocks;
        self.report_history.push(report);
        self.latest_obs = Some(observation);
        self.revision += 1;
        self.status_message = format!("AI 接管 · Tick {} · 精确守恒", self.engine.state.tick);
        if let Some((shock, is_scripted)) = triggered {
            if is_scripted {
                let name = self.active_scenario_name.as_deref().unwrap_or("导入剧本");
                self.status_message
                    .push_str(&format!(" · 剧本「{name}」触发「{}」", shock.label_zh()));
            } else {
                self.status_message
                    .push_str(&format!(" · 智能仿真触发「{}」", shock.label_zh()));
            }
        }
        Ok(())
    }

    pub fn snapshot(&self) -> StateSnapshotDto {
        self.snapshot_with_history(self.report_history.clone(), None)
    }

    fn snapshot_reply(&self) -> HttpReply {
        self.snapshot_reply_from(None)
    }

    // Revisions also change on restore, reset and scenario import. The session
    // ID prevents a cursor surviving a server restart at the same revision.
    fn history_cursor(&self) -> String {
        format!("{:032x}-{}", self.session_id, self.revision)
    }

    fn snapshot_reply_from(&self, start: Option<usize>) -> HttpReply {
        let snapshot = self.snapshot_with_history(&self.report_history[start.unwrap_or(0)..], start);
        json_response(StatusCode::OK, &snapshot)
    }

    fn snapshot_with_history<History>(
        &self,
        report_history: History,
        history_start: Option<usize>,
    ) -> StateSnapshotDto<History> {
        let latest = self.report_history.last();
        let labor_vals = latest
            .map(|r| r.marxian.labor_values)
            .unwrap_or_else(|| self.engine.state.tech.vertically_integrated_labor_values());
        let costs = compute_institutional_costs(
            &self.engine.state.policy,
            &self.draft_policy,
            self.engine.ablation.enable_reform_costs,
        );
        let st = &self.engine.state;
        let ldg = &st.ledger;
        let net_assets = ldg.net_financial_assets_raw();
        let exact_ok = ldg.assert_exact_conservation().is_ok();

        let sectors = (0..NUM_SECTORS)
            .map(|s| {
                let sec = SectorId::ALL[s];
                SectorSnapshotDto {
                    index: s,
                    name_zh: sec.name_zh(),
                    department: match sec.department() {
                        sim_core::Department::DeptI => "DeptI",
                        sim_core::Department::DeptII => "DeptII",
                    },
                    is_necessity: sec.is_necessity(),
                    price: st.prices[s],
                    output: st.outputs[s],
                    demand: st.demand[s],
                    inventory: st.inventories[s],
                    capital_stock: ldg.firm_capital_stock[s],
                    firm_deposits: ldg.firm_deposits[s].to_f64(),
                    bank_loans: ldg.bank_loans[s].to_f64(),
                    labor_value: labor_vals[s],
                    direct_labor: st.tech.direct_labor[s],
                    capital_coeff: st.tech.capital_coeff[s],
                    tfp: st.tech.tfp[s],
                    tobin_q: st.finance.sector_tobin_q[s],
                    efp: st.finance.sector_efp[s],
                    admin_price_weight: self.draft_policy.admin_price_weight[s],
                    rationing_weight: self.draft_policy.rationing_weight[s],
                    bailout_rate: self.draft_policy.bailout_rate[s],
                }
            })
            .collect();

        let freight = latest.map(|r| r.physical_freight_index).unwrap_or(24.0);
        let mean_util = self.engine.spatial.mean_corridor_utilization(freight);
        let frag_mult = 1.0 + 0.22 * (1.0 - self.draft_policy.centralization_degree).powi(2);

        let regions = self
            .engine
            .spatial
            .indices
            .iter()
            .enumerate()
            .filter_map(|(idx, &ni)| {
                self.engine
                    .spatial
                    .graph
                    .node_weight(ni)
                    .map(|n| RegionDto {
                        index: idx,
                        id: n.id.clone(),
                        name_zh: n.name_zh.clone(),
                        specialization: n.specialization.clone(),
                        lon: n.lon,
                        lat: n.lat,
                        land_rent_index: n.land_rent_index,
                        population_share: n.population_share,
                    })
            })
            .collect();

        let corridors = self
            .engine
            .spatial
            .graph
            .edge_indices()
            .filter_map(|ei| {
                let (a, b) = self.engine.spatial.graph.edge_endpoints(ei)?;
                let na = self.engine.spatial.graph.node_weight(a)?;
                let nb = self.engine.spatial.graph.node_weight(b)?;
                let edge = self.engine.spatial.graph.edge_weight(ei)?;
                let from_idx = self
                    .engine
                    .spatial
                    .indices
                    .iter()
                    .position(|&ni| ni == a)
                    .unwrap_or(0);
                let to_idx = self
                    .engine
                    .spatial
                    .indices
                    .iter()
                    .position(|&ni| ni == b)
                    .unwrap_or(0);
                let ratio = (edge.current_load / edge.capacity.max(1.0))
                    .max(mean_util * (120.0 / edge.capacity.max(1.0)) * frag_mult * 0.85)
                    .clamp(0.05, 1.0);
                Some(CorridorDto {
                    from_idx,
                    to_idx,
                    from_name: na.name_zh.clone(),
                    to_name: nb.name_zh.clone(),
                    capacity: edge.capacity,
                    current_load: edge.current_load,
                    load_ratio: ratio,
                    freight_cost_rate: edge.freight_cost_rate * frag_mult,
                })
            })
            .collect();

        let shock_options = ExogenousShock::ALL
            .iter()
            .map(|&id| ShockOptionDto {
                id,
                label_zh: id.label_zh(),
            })
            .collect();

        let suites = PresetSuite::all();
        let active_suite = suites.iter().find(|suite| {
            suite.physics == st.world_physics && suite.policy == self.draft_policy
        }).map(|suite| suite.id);
        let physics_suites = suites.iter().map(|suite| PhysicsSuiteDto {
            id: suite.id,
            label_zh: suite.name_zh,
        }).collect();
        let pending_policies = st
            .world_physics
            .policy_lag
            .map(|lag| st.policy_pipeline.summaries(st.tick, &lag))
            .unwrap_or_default();

        StateSnapshotDto {
            tick: st.tick,
            world_seed: st.world_seed,
            active_shock: st.active_shock,
            shock_ticks_remaining: st.shock_ticks_remaining,
            shock_recovering: st.shock_recovering(),
            smart_shock_enabled: self.smart_shock_enabled,
            shock_options,
            policy: self.draft_policy.clone(),
            effective_policy: st.policy.clone(),
            pending_policies,
            world_physics: st.world_physics.clone(),
            institutions: self.engine.institutional_rules(),
            active_policy_anchor: ["market", "keynesian", "ogas", "angang"].into_iter()
                .find(|id| anchor_policy(id).is_some_and(|policy| policy == self.draft_policy)),
            physics_presets: PhysicsPreset::ALL,
            economic_schools: EconomicSchool::ALL.into_iter().map(|id| EconomicSchoolDto {
                id, label_zh: id.label_zh(), mechanism_zh: id.mechanism_zh(),
            }).collect(),
            active_economic_school: EconomicSchool::matching(&st.world_physics),
            physics_suites,
            active_suite,
            physics_warnings: st
                .world_physics
                .validate_physics()
                .unwrap_or_else(|e| vec![e]),
            ablation: self.engine.ablation,
            costs,
            sectors,
            a_matrix: st.tech.a_matrix,
            ledger: LedgerSummaryDto {
                hh_low_mpc_deposits: ldg.hh_low_mpc_deposits.to_f64(),
                hh_high_mpc_deposits: ldg.hh_high_mpc_deposits.to_f64(),
                gov_deposits: ldg.gov_deposits.to_f64(),
                gov_bonds_liab: ldg.gov_bonds_liab.to_f64(),
                bank_reserves: ldg.bank_reserves.to_f64(),
                bank_loans_total: ldg.total_loans().to_f64(),
                bank_gov_bonds: ldg.bank_gov_bonds.to_f64(),
                cb_gov_bonds: ldg.cb_gov_bonds.to_f64(),
                bank_deposits_liab: ldg.bank_deposits_liab.to_f64(),
                private_money_supply_m1: ldg.private_money_supply_m1().to_f64(),
                treasury_tga: ldg.treasury_tga().to_f64(),
                bank_equity: ldg.bank_equity().to_f64(),
                bank_total_assets: ldg.bank_total_assets().to_f64(),
                bank_tier1_leverage_ratio: ldg.bank_leverage_ratio(),
                bank_car: ldg.bank_car(),
                bank_lcr: ldg.bank_lcr(),
                cumulative_npl_writeoffs: ldg.cumulative_npl_writeoffs.to_f64(),
                net_financial_assets_raw: net_assets
                    .map(|amount| amount.to_string())
                    .unwrap_or_else(|_| "ERR".into()),
                exact_conservation_ok: exact_ok,
            },
            // Delta clients recover the latest report from the merged tail.
            latest_report: if history_start.is_none() { latest.cloned() } else { None },
            history_cursor: self.history_cursor(),
            history_start,
            report_history,
            latest_obs: self.latest_obs.clone(),
            regions,
            corridors,
            audit_history: self.audit_history.clone(),
            last_pilot: self.last_pilot.clone(),
            status_message: self.status_message.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct DebugLogsDto {
    enabled: bool,
    rows: Vec<sim_core::DebugLogRow>,
}

#[derive(Deserialize)]
struct DebugLoggingReq { enabled: bool }

#[derive(Deserialize)]
struct StepReq {
    ticks: Option<usize>,
    history_cursor: Option<String>,
}

#[derive(Deserialize)]
struct PolicyReq {
    policy: PolicyPrimitives,
}

#[derive(Deserialize)]
struct PhysicsReq {
    physics: WorldPhysics,
}

#[derive(Deserialize)]
struct InstitutionsReq {
    institutions: InstitutionalRules,
}

#[derive(Deserialize)]
struct PhysicsPresetReq {
    preset: PhysicsPreset,
}

#[derive(Deserialize)]
struct PhysicsSuiteReq {
    suite: String,
}

#[derive(Deserialize)]
struct EconomicSchoolReq {
    school: EconomicSchool,
}

#[derive(Deserialize)]
struct AnchorReq {
    anchor: String,
}

#[derive(Deserialize)]
struct ShockReq {
    shock: ExogenousShock,
    duration: Option<u64>,
}

#[derive(Deserialize)]
struct SmartShockReq {
    enabled: bool,
}

#[derive(Deserialize)]
struct AblationReq {
    ablation: AblationConfig,
}

#[derive(Deserialize)]
struct AuditReq {
    sector_index: usize,
    intensity: Option<f64>,
}

#[derive(Deserialize)]
struct GuidanceReq {
    monthly_inflation_target: f64,
}

#[derive(Deserialize)]
struct MemoReq {
    note: String,
}

#[derive(Deserialize)]
struct PilotReq {
    sector_index: usize,
    horizon_ticks: Option<u64>,
    admin_price_override: Option<f64>,
    telemetry_override: Option<f64>,
}

#[derive(Deserialize)]
struct ArenaReq {
    ticks: Option<u64>,
    shock: Option<ExogenousShock>,
}

#[derive(Deserialize)]
struct SqlReq {
    sql: String,
}

#[derive(Deserialize)]
struct ResetReq {
    seed: Option<u64>,
    warmup_ticks: Option<usize>,
    suite: Option<String>,
    calibration_profile: Option<NationalProfileId>,
}

#[derive(Deserialize)]
struct IrfSuiteReq {
    horizon_months: Option<u64>,
    shock_duration_months: Option<u64>,
    disable_policy_lag: Option<bool>,
    calibration_profile: Option<String>,
}

fn json_response<T: Serialize>(status: StatusCode, payload: &T) -> HttpReply {
    let body = serde_json::to_vec(payload)
        .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}").into_bytes());
    HttpReply {
        status,
        content_type: "application/json; charset=utf-8",
        body,
    }
}

fn err_response(status: StatusCode, msg: impl Into<String>) -> HttpReply {
    let m = msg.into();
    json_response(status, &serde_json::json!({ "error": m }))
}

async fn apply_physics(
    shared: &RwLock<WebAppState>,
    physics: WorldPhysics,
    suite_policy: Option<(PolicyPrimitives, &'static str)>,
) -> HttpReply {
    let mut guard = shared.write().await;
    apply_physics_locked(&mut guard, physics, suite_policy)
}

fn apply_physics_locked(
    guard: &mut WebAppState,
    physics: WorldPhysics,
    suite_policy: Option<(PolicyPrimitives, &'static str)>,
) -> HttpReply {
    if let Err(e) = guard.pomdp.set_world_physics(physics.clone()) {
        return err_response(StatusCode::BAD_REQUEST, e);
    }
    // Both simulators receive exactly the same validated configuration.
    if let Err(e) = guard.engine.set_world_physics(physics) {
        return err_response(StatusCode::BAD_REQUEST, e);
    }
    guard.revision += 1;
    guard.status_message = if let Some((policy, label)) = suite_policy {
        guard.draft_policy = policy;
        format!("已应用 {label} 的物理与政策，将在下一期推演生效")
    } else {
        "已更新世界物理规则，将在下一期推演应用".into()
    };
    guard.snapshot_reply()
}

fn set_institutions(guard: &mut WebAppState, rules: InstitutionalRules) -> Result<(), String> {
    guard.pomdp.set_institutional_rules(rules)?;
    guard.engine.set_institutional_rules(rules)
}

fn anchor_policy(anchor: &str) -> Option<PolicyPrimitives> {
    let mut p = PolicyPrimitives::default();
    match anchor {
        "keynesian" => {
            p.public_investment_share = 0.24;
            p.welfare_transfer_share = 0.11;
            p.income_tax_progressivity = 0.24;
            p.policy_interest_rate = 0.025;
            p.stock_market_openness = 0.78;
            p.centralization_degree = 0.42;
        }
        "ogas" => {
            p.admin_price_weight = [0.68; NUM_SECTORS];
            p.rationing_weight = [0.58; NUM_SECTORS];
            p.centralization_degree = 0.76;
            p.stock_market_openness = 0.08;
            p.telemetry_investment = 0.045;
            p.audit_probability = 0.50;
            p.ratchet_coefficient = 0.04;
            p.share_capital = 0.10;
            p.share_labor = 0.25;
            p.share_state = 0.65;
        }
        "angang" | "social_democracy" => {
            p.admin_price_weight = [0.28; NUM_SECTORS];
            p.rationing_weight = [0.18; NUM_SECTORS];
            p.workplace_democracy = 0.90;
            p.share_capital = 0.15;
            p.share_labor = 0.55;
            p.share_state = 0.30;
            p.centralization_degree = 0.32;
            p.telemetry_investment = 0.025;
            p.stock_market_openness = 0.35;
            p.welfare_transfer_share = 0.10;
        }
        "market" => {}
        _ => return None,
    }
    p.sanitize();
    Some(p)
}

fn mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

async fn serve_static(web_root: &Path, req_path: &str) -> HttpReply {
    let clean = req_path
        .split('?')
        .next()
        .unwrap_or(req_path)
        .trim_start_matches('/');
    let rel = if clean.is_empty() {
        "index.html"
    } else {
        clean
    };
    if rel.contains("..") || rel.contains('\\') {
        return err_response(StatusCode::BAD_REQUEST, "Invalid path");
    }
    let candidate = web_root.join(rel);
    match tokio::fs::read(&candidate).await {
        Ok(bytes) => HttpReply {
            status: StatusCode::OK,
            content_type: mime_for_path(&candidate),
            body: bytes,
        },
        Err(_) => err_response(
            StatusCode::NOT_FOUND,
            format!("Static asset not found: {rel}"),
        ),
    }
}

pub async fn handle_route(
    method: &str,
    raw_path: &str,
    body_bytes: &[u8],
    shared: Arc<RwLock<WebAppState>>,
) -> HttpReply {
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    if method == "OPTIONS" {
        return HttpReply {
            status: StatusCode::NO_CONTENT,
            content_type: "text/plain",
            body: Vec::new(),
        };
    }

    if method == "GET" && !path.starts_with("/api/") {
        let root = shared.read().await.web_root.clone();
        return serve_static(&root, path).await;
    }

    if method == "GET" && path == "/api/state" {
        let guard = shared.read().await;
        return guard.snapshot_reply();
    }

    if method == "GET" && path == "/api/debug/logs" {
        let guard = shared.read().await;
        return json_response(StatusCode::OK, &DebugLogsDto {
            enabled: guard.debug_logging_enabled,
            rows: guard.engine.debug_log().to_vec(),
        });
    }

    match (method, path) {
        ("POST", "/api/debug/logging") => match serde_json::from_slice::<DebugLoggingReq>(body_bytes) {
            Ok(req) => {
                let mut guard = shared.write().await;
                guard.debug_logging_enabled = req.enabled;
                guard.engine.set_debug_log_capacity(if req.enabled { 4096 } else { 0 });
                json_response(StatusCode::OK, &DebugLogsDto {
                    enabled: req.enabled,
                    rows: guard.engine.debug_log().to_vec(),
                })
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid debug logging JSON: {e}")),
        },
        ("POST", "/api/step") => {
            let parsed: StepReq = match serde_json::from_slice(body_bytes) {
                Ok(request) => request,
                Err(error) => return err_response(StatusCode::BAD_REQUEST, format!("Invalid step JSON: {error}")),
            };
            let mut guard = shared.write().await;
            let start = parsed.history_cursor
                .filter(|cursor| *cursor == guard.history_cursor())
                .map(|_| guard.report_history.len());
            guard.step_ticks(parsed.ticks.unwrap_or(1));
            guard.snapshot_reply_from(start)
        }
        ("POST", "/api/policy") => match serde_json::from_slice::<PolicyReq>(body_bytes) {
            Ok(mut req_p) => {
                req_p.policy.sanitize();
                let mut guard = shared.write().await;
                guard.draft_policy = req_p.policy;
                guard.revision += 1;
                guard.status_message = "已更新 24D 连续政策向量 (待推演生效)".into();
                guard.snapshot_reply()
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid policy JSON: {e}")),
        },
        ("POST", "/api/physics") => match serde_json::from_slice::<PhysicsReq>(body_bytes) {
            Ok(req) => apply_physics(&shared, req.physics, None).await,
            Err(e) => err_response(
                StatusCode::BAD_REQUEST,
                format!("Invalid physics JSON: {e}"),
            ),
        },
        ("POST", "/api/physics/preset") => {
            match serde_json::from_slice::<PhysicsPresetReq>(body_bytes) {
                Ok(req) => apply_physics(&shared, req.preset.physics(), None).await,
                Err(e) => err_response(
                    StatusCode::BAD_REQUEST,
                    format!("Invalid physics preset JSON: {e}"),
                ),
            }
        }
        ("POST", "/api/physics/school") => match serde_json::from_slice::<EconomicSchoolReq>(body_bytes) {
            Ok(req) => {
                let mut guard = shared.write().await;
                let mut physics = guard.engine.state.world_physics.clone();
                req.school.configure(&mut physics);
                apply_physics_locked(&mut guard, physics, None)
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("无效的经济流派配置：{e}")),
        },
        ("POST", "/api/physics/suite") => match serde_json::from_slice::<PhysicsSuiteReq>(body_bytes) {
            Ok(req) => match PresetSuite::by_id(&req.suite) {
                Some(suite) => apply_physics(&shared, suite.physics, Some((suite.policy, suite.name_zh))).await,
                None => err_response(StatusCode::BAD_REQUEST, format!("未知经济套件 {}", req.suite)),
            },
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid physics suite JSON: {e}")),
        },
        ("POST", "/api/chaos/run") => {
            let req = match serde_json::from_slice::<ChaosRequest>(body_bytes) {
                Ok(req) => req,
                Err(e) => {
                    return err_response(
                        StatusCode::BAD_REQUEST,
                        format!("Invalid chaos JSON: {e}"),
                    );
                }
            };
            let engine = shared.read().await.engine.fork();
            match tokio::task::spawn_blocking(move || {
                sim_core::chaos::run_chaos_experiment_with_engine(req, Some(&engine))
            })
            .await
            {
                Ok(Ok(result)) => json_response(StatusCode::OK, &result),
                Ok(Err(e)) => err_response(StatusCode::BAD_REQUEST, e),
                Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        ("POST", "/api/meso/run") => {
            let req = match serde_json::from_slice::<sim_core::MesoRequest>(body_bytes) {
                Ok(req) => req,
                Err(e) => {
                    return err_response(
                        StatusCode::BAD_REQUEST,
                        format!("Invalid meso JSON: {e}"),
                    );
                }
            };
            let context = streaming::meso_context(&shared, &req).await;
            match tokio::task::spawn_blocking(move || {
                sim_core::meso::run_meso_experiment_with_context(&req, context.as_ref(), |_| true)
            })
            .await
            {
                Ok(Ok(result)) => json_response(StatusCode::OK, &result),
                Ok(Err(e)) => err_response(StatusCode::BAD_REQUEST, e),
                Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        ("POST", "/api/institutions") => match serde_json::from_slice::<InstitutionsReq>(body_bytes) {
            Ok(req) => {
                let mut guard = shared.write().await;
                if let Err(error) = set_institutions(&mut guard, req.institutions) {
                    return err_response(StatusCode::BAD_REQUEST, error);
                }
                guard.revision += 1;
                guard.status_message = "已更新治理制度，将在下一期结算生效".into();
                guard.snapshot_reply()
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("无效的制度配置：{e}")),
        },
        ("POST", "/api/anchor") => match serde_json::from_slice::<AnchorReq>(body_bytes) {
            Ok(a) => {
                let Some(policy) = anchor_policy(&a.anchor) else {
                    return err_response(StatusCode::BAD_REQUEST, format!("未知政策锚点 {}", a.anchor));
                };
                let mut guard = shared.write().await;
                guard.draft_policy = policy;
                guard.revision += 1;
                guard.status_message = format!("已平滑映射 24D 连续原语至锚点 [{}]", a.anchor);
                guard.snapshot_reply()
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid anchor JSON: {e}")),
        },
        ("POST", "/api/shock") => match serde_json::from_slice::<ShockReq>(body_bytes) {
            Ok(s) => {
                let mut guard = shared.write().await;
                let dur = if s.shock == ExogenousShock::None {
                    0
                } else {
                    s.duration.unwrap_or(10).clamp(1, 60)
                };
                guard.apply_shock(s.shock, dur);
                guard.status_message = if dur == 0 {
                    "已清除外部冲击，恢复常态演化".into()
                } else {
                    format!("已注入「{}」{dur} 月，随后逐步恢复 {} 月", s.shock.label_zh(), s.shock.recovery_months())
                };
                guard.snapshot_reply()
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid shock JSON: {e}")),
        },
        ("POST", "/api/shock/auto") => match serde_json::from_slice::<SmartShockReq>(body_bytes) {
            Ok(request) => {
                let mut guard = shared.write().await;
                if request.enabled != guard.smart_shock_enabled {
                    guard.smart_shock_enabled = request.enabled;
                    guard.revision += 1;
                }
                guard.status_message = if request.enabled {
                    "智能仿真冲击已开启".into()
                } else {
                    "智能仿真冲击已关闭".into()
                };
                guard.snapshot_reply()
            }
            Err(error) => err_response(StatusCode::BAD_REQUEST, format!("无效的智能冲击设置：{error}")),
        },
        ("POST", "/api/ablation") => match serde_json::from_slice::<AblationReq>(body_bytes) {
            Ok(a) => {
                let mut guard = shared.write().await;
                guard.engine.ablation = a.ablation;
                guard.pomdp.set_ablation(a.ablation);
                guard.revision += 1;
                guard.status_message = "已更新科学消融机制开关".into();
                guard.snapshot_reply()
            }
            Err(e) => err_response(
                StatusCode::BAD_REQUEST,
                format!("Invalid ablation JSON: {e}"),
            ),
        },
        ("POST", "/api/audit") => match serde_json::from_slice::<AuditReq>(body_bytes) {
            Ok(a) => {
                let mut guard = shared.write().await;
                let report = guard
                    .pomdp
                    .dispatch_audit(a.sector_index, a.intensity.unwrap_or(0.8));
                guard.revision += 1;
                guard.audit_history.insert(0, report.clone());
                guard.audit_history.truncate(20);
                guard.status_message = report.clone();
                let snap = guard.snapshot();
                json_response(
                    StatusCode::OK,
                    &serde_json::json!({ "report": report, "state": snap }),
                )
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid audit JSON: {e}")),
        },
        ("GET", "/api/saves") => {
            let guard = shared.read().await;
            json_response(StatusCode::OK, &guard.list_saves())
        }
        ("POST", "/api/saves") => {
            let req = serde_json::from_slice::<CreateSaveReq>(body_bytes).unwrap_or(CreateSaveReq { label: None });
            let mut guard = shared.write().await;
            let label = req
                .label
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("手动存档 · T{}", guard.engine.state.tick));
            let saved = guard.capture_save(label, false);
            let saves = guard.list_saves();
            json_response(StatusCode::OK, &serde_json::json!({ "saved": saved, "saves": saves }))
        }
        ("POST", "/api/saves/restore") => match serde_json::from_slice::<SaveIdReq>(body_bytes) {
            Ok(req) => {
                let mut guard = shared.write().await;
                match guard.restore_save(&req.id) {
                    Ok(snap) => json_response(StatusCode::OK, &snap),
                    Err(e) => err_response(StatusCode::NOT_FOUND, e),
                }
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid save id JSON: {e}")),
        },
        ("POST", "/api/saves/delete") => match serde_json::from_slice::<SaveIdReq>(body_bytes) {
            Ok(req) => {
                let mut guard = shared.write().await;
                guard.saves.retain(|s| s.id != req.id);
                json_response(StatusCode::OK, &guard.list_saves())
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid save id JSON: {e}")),
        },
        ("POST", "/api/guidance") => match serde_json::from_slice::<GuidanceReq>(body_bytes) {
            Ok(g) => {
                let mut guard = shared.write().await;
                guard
                    .engine
                    .issue_forward_guidance(g.monthly_inflation_target);
                guard
                    .pomdp
                    .issue_forward_guidance(g.monthly_inflation_target);
                guard.revision += 1;
                guard.status_message = format!(
                    "已发布央行前瞻指引: 承诺月度通胀目标 {:+.2}%",
                    g.monthly_inflation_target * 100.0
                );
                guard.snapshot_reply()
            }
            Err(e) => err_response(
                StatusCode::BAD_REQUEST,
                format!("Invalid guidance JSON: {e}"),
            ),
        },
        ("POST", "/api/memo") => match serde_json::from_slice::<MemoReq>(body_bytes) {
            Ok(m) => {
                let mut guard = shared.write().await;
                guard.pomdp.write_memo(m.note.clone());
                guard.revision += 1;
                if let Some(obs) = guard.latest_obs.as_mut() {
                    if obs.agent_memos.len() >= 12 {
                        obs.agent_memos.remove(0);
                    }
                    obs.agent_memos.push(m.note);
                }
                guard.status_message = "已写入 POMDP 跨期战略备忘录".into();
                guard.snapshot_reply()
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid memo JSON: {e}")),
        },
        ("POST", "/api/pilot" | "/api/pilot/compare") => match serde_json::from_slice::<PilotReq>(body_bytes) {
            Ok(p_req) => {
                let mut guard = shared.write().await;
                let mut pol = guard.draft_policy.clone();
                let idx = p_req.sector_index.min(NUM_SECTORS - 1);
                if let Some(a) = p_req.admin_price_override {
                    pol.admin_price_weight[idx] = a.clamp(0.0, 1.0);
                }
                if let Some(t) = p_req.telemetry_override {
                    pol.telemetry_investment = t.clamp(0.0, 0.08);
                }
                let horizon = p_req.horizon_ticks.unwrap_or(6);
                match guard.pomdp.launch_pilot_experiment(idx, pol.clone(), horizon) {
                    Ok(pilot) => {
                        let baseline = if path != "/api/pilot/compare" {
                            None
                        } else if pol == guard.draft_policy {
                            Some(pilot.clone())
                        } else {
                            match guard.pomdp.launch_pilot_experiment(idx, guard.draft_policy.clone(), horizon) {
                                Ok(report) => Some(report),
                                Err(error) => return err_response(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
                            }
                        };
                        guard.status_message = format!(
                            "试点 [{}] {} 期均值 GDP {:.2} · 短缺 {:.2}%",
                            pilot.sector_name_zh,
                            pilot.horizon_ticks,
                            pilot.mean_observed_gdp,
                            pilot.mean_observed_shortage * 100.0
                        );
                        guard.last_pilot = Some(pilot.clone());
                        let snap = guard.snapshot();
                        match baseline {
                            Some(baseline) => json_response(StatusCode::OK, &serde_json::json!({ "baseline": baseline, "intervention": pilot, "state": snap })),
                            None => json_response(StatusCode::OK, &serde_json::json!({ "pilot": pilot, "state": snap })),
                        }
                    }
                    Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
                }
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid pilot JSON: {e}")),
        },
        ("POST", "/api/arena") => {
            let parsed: ArenaReq = match serde_json::from_slice(body_bytes) {
                Ok(value) => value,
                Err(e) => return err_response(StatusCode::BAD_REQUEST, format!("无效的竞技场配置：{e}")),
            };
            let (opening, baseline) = {
                let guard = shared.read().await;
                (guard.engine.fork(), guard.draft_policy.clone())
            };
            let horizon = parsed.ticks.unwrap_or(120).clamp(12, 240);
            match tokio::task::spawn_blocking(move || {
                run_detailed_arena_from_world(opening, baseline, horizon, parsed.shock)
            })
            .await
            {
                Ok(Ok(res)) => json_response(StatusCode::OK, &res),
                Ok(Err(e)) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e),
                Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        ("POST", "/api/irf/run") => {
            let parsed: IrfRequest = match serde_json::from_slice(body_bytes) {
                Ok(value) => value,
                Err(e) => return err_response(StatusCode::BAD_REQUEST, format!("无效的 IRF 请求：{e}")),
            };
            let (opening, baseline) = {
                let guard = shared.read().await;
                (guard.engine.fork(), guard.draft_policy.clone())
            };
            match tokio::task::spawn_blocking(move || run_irf(&opening, &baseline, &parsed)).await {
                Ok(Ok(res)) => json_response(StatusCode::OK, &res),
                Ok(Err(e)) => err_response(StatusCode::BAD_REQUEST, e),
                Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        ("POST", "/api/irf/suite") => {
            let parsed: IrfSuiteReq = match serde_json::from_slice(body_bytes) {
                Ok(value) => value,
                Err(e) => return err_response(StatusCode::BAD_REQUEST, format!("无效的 IRF 基准套件请求：{e}")),
            };
            let (opening, baseline) = {
                let guard = shared.read().await;
                (guard.engine.fork(), guard.draft_policy.clone())
            };
            match tokio::task::spawn_blocking(move || {
                run_irf_suite(
                    &opening,
                    &baseline,
                    parsed.horizon_months,
                    parsed.shock_duration_months,
                    parsed.disable_policy_lag,
                    parsed.calibration_profile,
                )
            })
            .await
            {
                Ok(Ok(res)) => json_response(StatusCode::OK, &res),
                Ok(Err(e)) => err_response(StatusCode::BAD_REQUEST, e),
                Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        ("POST", "/api/sql") => match serde_json::from_slice::<SqlReq>(body_bytes) {
            Ok(sql_req) => {
                let (reports, tick, seed) = {
                    let guard = shared.read().await;
                    (
                        guard.report_history.clone(),
                        guard.engine.state.tick,
                        guard.engine.state.world_seed,
                    )
                };
                let run_id = format!("web_t{tick}_s{seed}");
                let write_res = tokio::task::spawn_blocking(move || {
                    let store = open_web_lake_store()?;
                    let path = store
                        .write_run_parquet(&run_id, "WebWorkbench", seed, &reports)
                        .map_err(|e| e.to_string())?;
                    Ok::<_, String>((run_id, path))
                })
                .await;

                match write_res {
                    Ok(Ok((_run_id, pq_path))) => {
                        match query_parquet_table_preview(&pq_path, &sql_req.sql, 32).await {
                            Ok((headers, rows)) => json_response(
                                StatusCode::OK,
                                &serde_json::json!({
                                    "parquet_path": pq_path.to_string_lossy(),
                                    "headers": headers,
                                    "rows": rows
                                }),
                            ),
                            Err(e) => {
                                err_response(StatusCode::BAD_REQUEST, format!("SQL error: {e}"))
                            }
                        }
                    }
                    Ok(Err(e)) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e),
                    Err(e) => err_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
                }
            }
            Err(e) => err_response(StatusCode::BAD_REQUEST, format!("Invalid sql JSON: {e}")),
        },
        ("POST", "/api/reset") => {
            let r: ResetReq = match serde_json::from_slice(body_bytes) {
                Ok(value) => value,
                Err(e) => return err_response(StatusCode::BAD_REQUEST, format!("无效的新建世界配置：{e}")),
            };
            let suite = match r.suite {
                Some(id) => match PresetSuite::by_id(&id) {
                    Some(suite) => Some(suite),
                    None => return err_response(StatusCode::BAD_REQUEST, format!("未知经济套件 {id}")),
                },
                None => None,
            };
            let mut guard = shared.write().await;
            if let Err(e) = guard.reset_world(
                r.seed.unwrap_or(42),
                r.warmup_ticks.unwrap_or(24),
                suite,
                r.calibration_profile,
            ) {
                return err_response(StatusCode::BAD_REQUEST, e);
            }
            guard.snapshot_reply()
        }
        ("POST", "/api/scenario/import") => {
            let req: ScenarioImportReq = match serde_json::from_slice(body_bytes) {
                Ok(value) => value,
                Err(e) => return err_response(StatusCode::BAD_REQUEST, format!("无效的剧本 JSON：{e}")),
            };
            let mut guard = shared.write().await;
            if let Err(e) = guard.import_scenario(req) {
                return err_response(StatusCode::BAD_REQUEST, e);
            }
            guard.snapshot_reply()
        }
        _ => err_response(StatusCode::NOT_FOUND, "Unknown endpoint"),
    }
}

fn open_web_lake_store() -> Result<DataLakeStore, String> {
    let candidates = [
        std::env::var_os("SOCIO_SIM_LAKE_DIR").map(PathBuf::from),
        std::env::current_dir()
            .ok()
            .map(|d| d.join("target").join("socio_sim_lake")),
        Some(std::env::temp_dir().join("socio_sim_lake")),
    ];
    let mut last_err = String::from("No writable DataLake directory available");
    for dir in candidates.into_iter().flatten() {
        match DataLakeStore::open(&dir) {
            Ok(store) => return Ok(store),
            Err(e) => last_err = format!("{} ({})", e, dir.display()),
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn smart_shock_toggle_and_save_replay_the_same_event_month() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 2, PathBuf::from("web"))));
        let initial = shared.read().await.snapshot();
        assert!(!initial.smart_shock_enabled);

        let reply = handle_route(
            "POST",
            "/api/shock/auto",
            br#"{"enabled":true}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(body["smart_shock_enabled"], true);
        let updated = shared.read().await.snapshot();
        assert_eq!(updated.active_shock, ExogenousShock::None);
        assert_eq!(updated.tick, initial.tick);

        let (save_id, shock, duration) = {
            let mut world = shared.write().await;
            let mut process = world.external_shocks;
            let (month, (shock, duration)) = (initial.tick + 1..=initial.tick + 1200)
                .find_map(|month| process.advance(initial.world_seed, month).map(|event| (month, event)))
                .unwrap();
            for chunk in (initial.tick + 1..month).collect::<Vec<_>>().chunks(240) {
                world.step_ticks(chunk.len());
            }
            assert_eq!(world.engine.state.tick, month - 1);
            assert!(world.report_history[initial.report_history.len()..]
                .iter().all(|report| report.active_shock == ExogenousShock::None));
            let saved = world.capture_save("智能冲击已开启".into(), false);
            let policy = world.draft_policy.clone();
            world.commit_ai_tick(policy).unwrap();
            assert_eq!(world.engine.state.active_shock, shock);
            assert_eq!(world.engine.state.shock_ticks_remaining, duration + shock.recovery_months() - 1);
            assert!(world.snapshot().ledger.exact_conservation_ok);
            assert!(world.restore_save(&saved.id).unwrap().smart_shock_enabled);
            world.step_ticks(1);
            assert_eq!(world.engine.state.active_shock, shock);
            assert!(world.restore_save(&saved.id).unwrap().smart_shock_enabled);
            (saved.id, shock, duration)
        };

        let disabled = handle_route(
            "POST",
            "/api/shock/auto",
            br#"{"enabled":false}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(disabled.status, StatusCode::OK);
        let mut world = shared.write().await;
        assert!(!world.snapshot().smart_shock_enabled);
        world.step_ticks(1);
        assert_eq!(world.report_history.last().unwrap().active_shock, ExogenousShock::None);
        assert!(world.restore_save(&save_id).unwrap().smart_shock_enabled);
        world.step_ticks(duration as usize);
        assert_eq!(world.engine.state.active_shock, shock);
        assert!(world.snapshot().shock_recovering);
        assert_eq!(world.engine.state.shock_ticks_remaining, shock.recovery_months());
    }

    #[tokio::test]
    async fn physics_routes_validate_and_preserve_the_current_tick_and_policy() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 2, PathBuf::from("web"))));
        let initial = handle_route("GET", "/api/state", b"", shared.clone()).await;
        let initial: serde_json::Value = serde_json::from_slice(&initial.body).unwrap();
        assert_eq!(initial["physics_presets"].as_array().unwrap().len(), 6);
        assert_eq!(initial["world_physics"]["schema_version"], 1);
        assert_eq!(initial["active_suite"], "reality_policy_candidate");
        assert_eq!(
            initial["world_physics"]["labor_market_matching"]["job_adjustment"]["rules"],
            "research"
        );

        let reply = handle_route(
            "POST",
            "/api/physics/preset",
            br#"{"preset":"ogas"}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        let revised: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(revised["tick"], initial["tick"]);
        assert_eq!(revised["policy"], initial["policy"]);
        assert_eq!(revised["ledger"], initial["ledger"]);
        assert_eq!(revised["world_physics"]["price_regime"], "administered");
        assert_eq!(revised["ledger"]["net_financial_assets_raw"], "0");

        let mut invalid = revised["world_physics"].clone();
        invalid["phillips_slope"] = serde_json::json!(2.0);
        let body = serde_json::to_vec(&serde_json::json!({"physics": invalid})).unwrap();
        let rejected = handle_route("POST", "/api/physics", &body, shared.clone()).await;
        assert_eq!(rejected.status, StatusCode::BAD_REQUEST);
        assert_eq!(
            shared.read().await.engine.state.world_physics,
            PhysicsPreset::Ogas.physics()
        );

        let body =
            serde_json::to_vec(&serde_json::json!({"physics": WorldPhysics::legacy()})).unwrap();
        let accepted = handle_route("POST", "/api/physics", &body, shared.clone()).await;
        assert_eq!(accepted.status, StatusCode::OK);
        assert_eq!(
            shared.read().await.engine.state.world_physics,
            WorldPhysics::legacy()
        );
    }

    #[tokio::test]
    async fn chaos_route_runs_without_mutating_the_world() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 2, PathBuf::from("web"))));
        let reply = handle_route(
            "POST",
            "/api/chaos/run",
            br#"{"model":"brock_hommes_asset","steps":2048,
                 "params":{"chartist_trend":-1.6,"choice_intensity":1000},
                 "sweep_param":"chartist_trend","sweep_min":-1.6,"sweep_max":-1.3,"sweep_steps":3}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(body["trajectory"].as_array().unwrap().len(), 2048);
        assert!(body["lyapunov_lambda"].as_f64().unwrap() > 0.0);
        assert_eq!(body["bifurcation"].as_array().unwrap().len(), 3);
        assert_eq!(shared.read().await.engine.state.tick, 2);

        let invalid = handle_route(
            "POST",
            "/api/chaos/run",
            br#"{"model":"brock_hommes_asset","steps":99999999}"#,
            shared,
        )
        .await;
        assert_eq!(invalid.status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn web_state_and_router_preserve_exact_i128_conservation() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 24, PathBuf::from("web"))));
        let r1 = handle_route("GET", "/api/state", b"", shared.clone()).await;
        assert_eq!(r1.status, StatusCode::OK);

        let r2 = handle_route(
            "POST",
            "/api/anchor",
            br#"{"anchor":"ogas"}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(r2.status, StatusCode::OK);

        let r3 = handle_route("POST", "/api/step", br#"{"ticks":6}"#, shared.clone()).await;
        assert_eq!(r3.status, StatusCode::OK);

        let snap = shared.read().await.snapshot();
        assert_eq!(snap.tick, 30);
        assert!(snap.ledger.exact_conservation_ok);
        assert_eq!(snap.sectors.len(), NUM_SECTORS);
        assert!(!snap.pending_policies.is_empty());
        assert_ne!(snap.effective_policy, snap.policy);

        let r4 = handle_route(
            "POST",
            "/api/sql",
            br#"{"sql":"SELECT tick, real_gdp FROM ticks ORDER BY tick DESC LIMIT 5"}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(r4.status, StatusCode::OK);
        let preview: serde_json::Value = serde_json::from_slice(&r4.body).unwrap();
        assert_eq!(preview["headers"], serde_json::json!(["tick", "real_gdp"]));
        let rows = preview["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0][0], "30");

        let bounded = handle_route(
            "POST",
            "/api/sql",
            br#"{"sql":"SELECT a.tick FROM ticks a CROSS JOIN ticks b ORDER BY a.tick DESC"}"#,
            shared,
        )
        .await;
        assert_eq!(bounded.status, StatusCode::OK);
        let bounded: serde_json::Value = serde_json::from_slice(&bounded.body).unwrap();
        assert_eq!(bounded["rows"].as_array().unwrap().len(), 32);
    }

    #[tokio::test]
    async fn step_delta_reconstructs_full_snapshot_and_stale_cursors_resync() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 24, PathBuf::new())));
        let initial = handle_route("GET", "/api/state", b"", shared.clone()).await;
        let initial: serde_json::Value = serde_json::from_slice(&initial.body).unwrap();
        let body = serde_json::to_vec(&serde_json::json!({
            "ticks": 3, "history_cursor": initial["history_cursor"]
        })).unwrap();
        let reply = handle_route("POST", "/api/step", &body, shared.clone()).await;
        assert_eq!(reply.status, StatusCode::OK);
        let mut delta: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(delta["history_start"], 24);
        assert_eq!(delta["report_history"].as_array().unwrap().len(), 3);
        let mut reports = initial["report_history"].as_array().unwrap().clone();
        reports.append(delta["report_history"].as_array_mut().unwrap());
        assert!(delta["latest_report"].is_null());
        delta["latest_report"] = reports.last().unwrap().clone();
        delta["report_history"] = reports.into();
        delta.as_object_mut().unwrap().remove("history_start");
        let full = handle_route("GET", "/api/state", b"", shared.clone()).await;
        assert_eq!(delta, serde_json::from_slice::<serde_json::Value>(&full.body).unwrap());

        // A second tab can submit the old cursor. Restoring the same seed
        // and tick also invalidates it, even when the prefix length matches.
        for expected in [30, 27] {
            if expected == 27 {
                let mut state = shared.write().await;
                let id = state.saves[0].id.clone();
                state.restore_save(&id).unwrap();
            }
            let reply = handle_route("POST", "/api/step", &body, shared.clone()).await;
            let snapshot: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
            assert!(snapshot.get("history_start").is_none());
            assert_eq!(snapshot["report_history"].as_array().unwrap().len(), expected);
        }
    }

    #[test]
    fn saved_prefixes_survive_divergent_branches_reset_and_import() {
        let mut world = WebAppState::new(42, 3, PathBuf::new());
        let base = world.capture_save("base".into(), false);
        world.step_ticks(4);
        let future = world.capture_save("future".into(), false);
        let original = serde_json::to_vec(&world.report_history).unwrap();
        assert!(world.saves.iter().all(|save| save.frozen_history.is_none()));
        world.restore_save(&base.id).unwrap();
        assert_eq!(world.report_history.len(), 3);
        let first = world.saves[0].frozen_history.as_ref().unwrap();
        assert!(world.saves.iter().all(|save| {
            Arc::ptr_eq(first, save.frozen_history.as_ref().unwrap())
        }));
        world.draft_policy.vat_rate = 0.31;
        world.step_ticks(4);
        let branch = world.capture_save("branch".into(), false);
        let alternative = serde_json::to_vec(&world.report_history).unwrap();
        assert_ne!(alternative, original);
        world.reset(77, 2);
        let reset = world.capture_save("reset".into(), false);
        let restarted = serde_json::to_vec(&world.report_history).unwrap();
        world.import_scenario(serde_json::from_str(r#"{"seed":9,"warmup_ticks":2}"#).unwrap()).unwrap();
        for (save, expected) in [(future, original), (branch, alternative), (reset, restarted)] {
            let restored = world.restore_save(&save.id).unwrap();
            assert_eq!(serde_json::to_vec(&restored.report_history).unwrap(), expected);
            assert!(restored.ledger.exact_conservation_ok);
        }
    }

    #[tokio::test]
    async fn save_and_restore_rewinds_live_world_with_exact_conservation() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 24, PathBuf::from("web"))));
        let created = handle_route("POST", "/api/saves", "{\"label\":\"T24 checkpoint\"}".as_bytes(), shared.clone()).await;
        assert_eq!(created.status, StatusCode::OK);
        let created_json: serde_json::Value = serde_json::from_slice(&created.body).unwrap();
        let save_id = created_json["saved"]["id"].as_str().unwrap().to_string();

        let stepped = handle_route("POST", "/api/step", br#"{"ticks":8}"#, shared.clone()).await;
        assert_eq!(stepped.status, StatusCode::OK);
        assert_eq!(shared.read().await.engine.state.tick, 32);

        let restore_body = serde_json::json!({ "id": save_id }).to_string();
        let restored = handle_route("POST", "/api/saves/restore", restore_body.as_bytes(), shared.clone()).await;
        assert_eq!(restored.status, StatusCode::OK);
        let snap = shared.read().await.snapshot();
        assert_eq!(snap.tick, 24);
        assert!(snap.ledger.exact_conservation_ok);
    }

    #[tokio::test]
    async fn irf_endpoints_and_national_reset_preserve_exact_sfc_and_split_m1_tga() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 24, PathBuf::from("web"))));

        let state_res = handle_route("GET", "/api/state", b"", shared.clone()).await;
        assert_eq!(state_res.status, StatusCode::OK);
        let state_json: serde_json::Value = serde_json::from_slice(&state_res.body).unwrap();
        let priv_m1 = state_json["ledger"]["private_money_supply_m1"].as_f64().unwrap();
        let tga = state_json["ledger"]["treasury_tga"].as_f64().unwrap();
        assert!(priv_m1 > 0.0 && tga > 0.0);

        let irf_single = handle_route(
            "POST",
            "/api/irf/run",
            br#"{"scenario":"fiscal_expansion","horizon_months":18,"shock_duration_months":6}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(irf_single.status, StatusCode::OK);
        let irf_json: serde_json::Value = serde_json::from_slice(&irf_single.body).unwrap();
        assert_eq!(irf_json["exact_conservation_ok"], true);
        assert_eq!(irf_json["points"].as_array().unwrap().len(), 18);

        let irf_suite = handle_route(
            "POST",
            "/api/irf/suite",
            br#"{"horizon_months":12,"shock_duration_months":6,"calibration_profile":"us_bea_z1"}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(irf_suite.status, StatusCode::OK);
        let suite_json: serde_json::Value = serde_json::from_slice(&irf_suite.body).unwrap();
        assert_eq!(suite_json["scenarios"].as_array().unwrap().len(), 4);
        assert_eq!(suite_json["calibration_profile"], "us_bea_z1");

        let reset_cn = handle_route(
            "POST",
            "/api/reset",
            br#"{"seed":42,"warmup_ticks":12,"calibration_profile":"cn_nbs_fof"}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(reset_cn.status, StatusCode::OK);
        let cn_json: serde_json::Value = serde_json::from_slice(&reset_cn.body).unwrap();
        assert_eq!(cn_json["ledger"]["exact_conservation_ok"], true);
        assert_eq!(cn_json["ledger"]["net_financial_assets_raw"], "0");
    }

    #[tokio::test]
    async fn scenario_import_applies_patch_and_scheduled_shocks_with_exact_sfc() {
        let shared = Arc::new(RwLock::new(WebAppState::new(42, 6, PathBuf::from("web"))));
        let payload = serde_json::json!({
            "name": "1973 滞胀测试剧本",
            "seed": 77,
            "warmup_ticks": 6,
            "policy_patch": {
                "policy_interest_rate": 0.08,
                "public_investment_share": 0.24
            },
            "initial_shock": {
                "shock": "EnergyEmbargo",
                "duration": 2
            },
            "scheduled_shocks": [
                {
                    "offset_ticks": 3,
                    "shock": "FinancialPanic",
                    "duration": 4
                }
            ]
        })
        .to_string();

        let imported = handle_route(
            "POST",
            "/api/scenario/import",
            payload.as_bytes(),
            shared.clone(),
        )
        .await;
        assert_eq!(imported.status, StatusCode::OK);
        let snap: serde_json::Value = serde_json::from_slice(&imported.body).unwrap();
        assert_eq!(snap["world_seed"], 77);
        assert_eq!(snap["tick"], 6);
        assert_eq!(snap["active_shock"], "EnergyEmbargo");
        assert_eq!(snap["ledger"]["exact_conservation_ok"], true);
        assert_eq!(snap["ledger"]["net_financial_assets_raw"], "0");
        assert!((snap["policy"]["policy_interest_rate"].as_f64().unwrap() - 0.08).abs() < 1e-9);

        // Advance 3 ticks so T9 fires the scheduled FinancialPanic shock.
        let stepped = handle_route("POST", "/api/step", br#"{"ticks":3}"#, shared.clone()).await;
        assert_eq!(stepped.status, StatusCode::OK);
        let snap_after: serde_json::Value = serde_json::from_slice(&stepped.body).unwrap();
        assert_eq!(snap_after["tick"], 9);
        assert_eq!(snap_after["active_shock"], "FinancialPanic");
        assert_eq!(snap_after["ledger"]["exact_conservation_ok"], true);
        assert_eq!(snap_after["ledger"]["net_financial_assets_raw"], "0");

        // Invalid JSON must fail with 400 without corrupting live world.
        let bad = handle_route(
            "POST",
            "/api/scenario/import",
            br#"{"scheduled_shocks":[{"shock":"None"}]}"#,
            shared.clone(),
        )
        .await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST);
        assert_eq!(shared.read().await.engine.state.tick, 9);
    }
}
