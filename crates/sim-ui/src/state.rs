use crate::experiments::{ChaosLab, MesoLab};
use crate::gpu_map::WgpuProbeResult;
use crate::theme::ThemeMode;
use sim_ai::DetailedArenaResult;
use sim_core::{
    AblationConfig, ChaosModel, ExogenousShock, MesoMode, NUM_SECTORS, PhysicsPreset,
    PolicyPrimitives, SimulationEngine, TickReport, WorldPhysics,
};
use sim_pomdp::{PilotExperimentReport, PomdpEnvironment, PublicObservation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    GrandCockpit,  // 政经沙盘推演 (HOI4 + Victoria 3)
    MacroTerminal, // 宏观行情与盘口 (OKX / Zerodha Kite / 同花顺)
    SpatialLab,    // 空间战略地图与消融实验 (GPUI Canvas + Apple Settings)
    ArenaReplay,   // AI 竞技与列式回溯 (Pareto Radar + DataFusion 56 SQL)
    ChaosLab,
    MesoContagion,
}

impl WorkspaceTab {
    pub const ALL: [WorkspaceTab; 6] = [
        WorkspaceTab::GrandCockpit,
        WorkspaceTab::MacroTerminal,
        WorkspaceTab::SpatialLab,
        WorkspaceTab::ArenaReplay,
        WorkspaceTab::ChaosLab,
        WorkspaceTab::MesoContagion,
    ];

    pub fn index(self) -> usize {
        match self {
            WorkspaceTab::GrandCockpit => 0,
            WorkspaceTab::MacroTerminal => 1,
            WorkspaceTab::SpatialLab => 2,
            WorkspaceTab::ArenaReplay => 3,
            WorkspaceTab::ChaosLab => 4,
            WorkspaceTab::MesoContagion => 5,
        }
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL
            .get(ix)
            .copied()
            .unwrap_or(WorkspaceTab::GrandCockpit)
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            WorkspaceTab::GrandCockpit => "政经沙盘指挥台",
            WorkspaceTab::MacroTerminal => "宏观行情盘口",
            WorkspaceTab::SpatialLab => "空间地图与消融",
            WorkspaceTab::ArenaReplay => "竞技评测与回溯",
            WorkspaceTab::ChaosLab => "混沌与世界物理",
            WorkspaceTab::MesoContagion => "中观传染",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerCategory {
    PricingRationing,
    GovernanceClaims,
    FiscalEcology,
    MonetaryTelemetry,
}

impl DrawerCategory {
    pub const ALL: [DrawerCategory; 4] = [
        DrawerCategory::PricingRationing,
        DrawerCategory::GovernanceClaims,
        DrawerCategory::FiscalEcology,
        DrawerCategory::MonetaryTelemetry,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            DrawerCategory::PricingRationing => "定价与配给",
            DrawerCategory::GovernanceClaims => "治理与民主",
            DrawerCategory::FiscalEcology => "财税与生态",
            DrawerCategory::MonetaryTelemetry => "金融与遥测",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerTab {
    SfcMarxian,
    DemographicsEco,
    PomdpForensics,
}

impl LedgerTab {
    pub const ALL: [LedgerTab; 3] = [
        LedgerTab::SfcMarxian,
        LedgerTab::DemographicsEco,
        LedgerTab::PomdpForensics,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            LedgerTab::SfcMarxian => "国家账本 SFC",
            LedgerTab::DemographicsEco => "人口与生态",
            LedgerTab::PomdpForensics => "迷雾与稽查",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timeframe {
    M24,
    M60,
    M120,
    All,
}

impl Timeframe {
    pub const ALL: [Timeframe; 4] = [
        Timeframe::M24,
        Timeframe::M60,
        Timeframe::M120,
        Timeframe::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Timeframe::M24 => "24M",
            Timeframe::M60 => "60M",
            Timeframe::M120 => "120M",
            Timeframe::All => "ALL",
        }
    }

    pub fn window_len(self) -> usize {
        match self {
            Timeframe::M24 => 24,
            Timeframe::M60 => 60,
            Timeframe::M120 => 120,
            Timeframe::All => usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryChartMode {
    Candles,
    BubbleSpread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscillatorKind {
    GdpAndM1,
    ProfitVsOcc,
    CpiAndWage,
    StabilityAndTemp,
}

impl OscillatorKind {
    pub const ALL: [OscillatorKind; 4] = [
        OscillatorKind::GdpAndM1,
        OscillatorKind::ProfitVsOcc,
        OscillatorKind::CpiAndWage,
        OscillatorKind::StabilityAndTemp,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            OscillatorKind::GdpAndM1 => "GDP / M1",
            OscillatorKind::ProfitVsOcc => "利润率 / OCC",
            OscillatorKind::CpiAndWage => "CPI / 工资",
            OscillatorKind::StabilityAndTemp => "稳定度 / 温升",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyAnchor {
    BalancedMixed,
    KeynesianStabilizer,
    OgasCybernetic,
    AngangParticipatory,
}

impl PolicyAnchor {
    pub const ALL: [PolicyAnchor; 4] = [
        PolicyAnchor::BalancedMixed,
        PolicyAnchor::KeynesianStabilizer,
        PolicyAnchor::OgasCybernetic,
        PolicyAnchor::AngangParticipatory,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            PolicyAnchor::BalancedMixed => "均衡市场锚",
            PolicyAnchor::KeynesianStabilizer => "凯恩斯逆周期",
            PolicyAnchor::OgasCybernetic => "OGAS 遥测计划",
            PolicyAnchor::AngangParticipatory => "社会民主共决",
        }
    }

    /// Maps a qualitative historical coordinate cleanly into the 24D continuous `PolicyPrimitives`
    /// without ANY hardcoded regime switch branches.
    pub fn build_policy(self) -> PolicyPrimitives {
        let mut p = PolicyPrimitives::default();
        match self {
            PolicyAnchor::BalancedMixed => {}
            PolicyAnchor::KeynesianStabilizer => {
                p.public_investment_share = 0.24;
                p.welfare_transfer_share = 0.11;
                p.income_tax_progressivity = 0.24;
                p.policy_interest_rate = 0.025;
                p.stock_market_openness = 0.78;
                p.centralization_degree = 0.42;
            }
            PolicyAnchor::OgasCybernetic => {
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
            PolicyAnchor::AngangParticipatory => {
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
        }
        p.sanitize();
        p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlPreset {
    SummaryMetrics,
    CrisisStressTicks,
    ProfitMarginDecline,
    BottleneckPeriods,
}

impl SqlPreset {
    pub const ALL: [SqlPreset; 4] = [
        SqlPreset::SummaryMetrics,
        SqlPreset::CrisisStressTicks,
        SqlPreset::ProfitMarginDecline,
        SqlPreset::BottleneckPeriods,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            SqlPreset::SummaryMetrics => "全期宏观聚合",
            SqlPreset::CrisisStressTicks => "高短缺与通胀期",
            SqlPreset::ProfitMarginDecline => "TRPF 利润下行期",
            SqlPreset::BottleneckPeriods => "供应链卡脖子期",
        }
    }

    pub fn sql(self) -> &'static str {
        match self {
            SqlPreset::SummaryMetrics => {
                "SELECT COUNT(*) AS ticks, ROUND(AVG(real_gdp), 2) AS avg_gdp, ROUND(AVG(unemployment_rate)*100, 2) AS unemp_pct, ROUND(AVG(general_profit_rate)*100, 2) AS trpf_pct FROM ticks"
            }
            SqlPreset::CrisisStressTicks => {
                "SELECT tick, ROUND(real_gdp, 1) AS gdp, ROUND(shortage_ratio*100, 2) AS shortage_pct, ROUND(inflation_monthly*100, 2) AS cpi_pct, ROUND(social_stability*100, 1) AS stability_pct FROM ticks ORDER BY shortage_ratio DESC LIMIT 8"
            }
            SqlPreset::ProfitMarginDecline => {
                "SELECT tick, ROUND(general_profit_rate*100, 2) AS trpf_pct, ROUND(occ, 2) AS occ, ROUND(stock_index, 1) AS stock FROM ticks ORDER BY general_profit_rate ASC LIMIT 8"
            }
            SqlPreset::BottleneckPeriods => {
                "SELECT tick, ROUND(bottleneck*100, 1) AS supply_ok_pct, ROUND(real_gdp, 1) AS gdp, ROUND(carbon_temp, 2) AS temp_c FROM ticks ORDER BY bottleneck ASC LIMIT 8"
            }
        }
    }
}

pub enum UiAction {
    SelectTab(WorkspaceTab),
    TogglePlay,
    ToggleSpeed,
    StepOne,
    StepTwelve,
    ResetWorld(u64),
    TriggerShock(ExogenousShock),
    ApplyAnchor(PolicyAnchor),
    SelectDrawer(DrawerCategory),
    SelectLedgerTab(LedgerTab),
    SelectSector(usize),
    SelectRegion(usize),
    SelectTimeframe(Timeframe),
    SelectChartMode(PrimaryChartMode),
    SelectOscillator(OscillatorKind),
    DispatchAuditSelected,
    IssueGuidance(f64),
    WriteStrategicMemo,
    ToggleAblation(&'static str),
    RunPilotSandbox,
    SetArenaHorizon(u64),
    RunDetailedArena,
    SelectLlmModel(&'static str),
    ProbeLlmDecision,
    SelectSqlPreset(SqlPreset),
    ExportAndRunSql,
    LoadPhysicsPreset(PhysicsPreset),
    EditPhysics(Box<dyn FnOnce(&mut WorldPhysics)>),
    ApplyPhysics,
    SelectChaosModel(ChaosModel),
    RunChaos,
    SelectMesoMode(MesoMode),
    ToggleMesoContext,
    RunMeso,
    SelectMesoEvent(usize),
    SetMesoEventPage(usize),
    ToggleTheme,
}

pub struct AppState {
    pub active_tab: WorkspaceTab,
    pub theme: ThemeMode,
    pub drawer_category: DrawerCategory,
    pub ledger_tab: LedgerTab,
    pub timeframe: Timeframe,
    pub chart_mode: PrimaryChartMode,
    pub oscillator: OscillatorKind,

    pub is_playing: bool,
    pub play_speed: usize,
    pub world_seed: u64,
    pub selected_sector: usize,
    pub selected_region: usize,

    pub draft_policy: PolicyPrimitives,
    pub engine: SimulationEngine,
    pub pomdp: PomdpEnvironment,
    pub latest_obs: Option<PublicObservation>,
    pub report_history: Vec<TickReport>,

    pub last_audit_msg: Option<String>,
    pub last_pilot: Option<PilotExperimentReport>,
    pub gpu_probe: WgpuProbeResult,
    pub chaos: ChaosLab,
    pub meso: MesoLab,

    pub arena_horizon: u64,
    pub arena_result: Option<DetailedArenaResult>,
    pub is_busy_arena: bool,

    pub llm_model_id: &'static str,
    pub llm_log: String,
    pub is_busy_llm: bool,

    pub replay_tick_idx: usize,
    pub sql_preset: SqlPreset,
    pub sql_preview: Option<(Vec<String>, Vec<Vec<String>>)>,
    pub status_banner: String,
}

impl AppState {
    pub fn new(gpu_probe: WgpuProbeResult) -> Self {
        let mut st = Self {
            active_tab: WorkspaceTab::GrandCockpit,
            theme: ThemeMode::ObsidianCommand,
            drawer_category: DrawerCategory::PricingRationing,
            ledger_tab: LedgerTab::SfcMarxian,
            timeframe: Timeframe::M60,
            chart_mode: PrimaryChartMode::Candles,
            oscillator: OscillatorKind::GdpAndM1,
            is_playing: false,
            play_speed: 1,
            world_seed: 42,
            selected_sector: 0,
            selected_region: 4,
            draft_policy: PolicyPrimitives::default(),
            engine: SimulationEngine::new(42, AblationConfig::default()),
            pomdp: PomdpEnvironment::new(42, AblationConfig::default()),
            latest_obs: None,
            report_history: Vec::with_capacity(256),
            last_audit_msg: None,
            last_pilot: None,
            gpu_probe,
            chaos: ChaosLab::default(),
            meso: MesoLab::default(),
            arena_horizon: 120,
            arena_result: None,
            is_busy_arena: false,
            llm_model_id: "gemini-2.5-pro",
            llm_log: "选择上方模型并点击“实时推演 1 步”，将把当前 POMDP 脱敏简报 JSON 发送至 genai 异步调度器。".into(),
            is_busy_llm: false,
            replay_tick_idx: 23,
            sql_preset: SqlPreset::SummaryMetrics,
            sql_preview: None,
            status_banner: "已预热 24 期稳态基线 · 严格 i128 SFC 零误差守恒 (net_financial_assets == 0_i128)".into(),
        };
        // Pre-run 24 baseline ticks so candlesticks, trend lines & replay scrubber start populated
        st.step_ticks(24);
        st.replay_tick_idx = st.report_history.len().saturating_sub(1);
        st
    }

    pub fn step_ticks(&mut self, count: usize) {
        let follow_tail = self.replay_tick_idx + 1 >= self.report_history.len();
        for _ in 0..count {
            match self.engine.step(self.draft_policy.clone()) {
                Ok(rep) => self.report_history.push(rep),
                Err(e) => {
                    self.status_banner = format!("SFC 守恒中断: {e}");
                    self.is_playing = false;
                    return;
                }
            }
            if let Ok(obs) = self.pomdp.step_and_observe(self.draft_policy.clone()) {
                self.latest_obs = Some(obs);
            }
        }
        if follow_tail && !self.report_history.is_empty() {
            self.replay_tick_idx = self.report_history.len() - 1;
        }
        let shock_label = self.engine.state.active_shock.label_zh();
        self.status_banner = format!(
            "Tick {} · 情景[{}] · SFC 净金融资产 ≡ 0_i128",
            self.engine.state.tick, shock_label
        );
    }

    pub fn reset_world(&mut self, seed: u64) {
        let ab = self.engine.ablation;
        let physics = self.engine.state.world_physics.clone();
        self.world_seed = seed;
        self.is_playing = false;
        self.engine = SimulationEngine::new(seed, ab);
        self.pomdp = PomdpEnvironment::new(seed, ab);
        self.report_history.clear();
        self.last_audit_msg = None;
        self.last_pilot = None;
        if let Err(error) = self.set_world_physics(physics) {
            self.status_banner = format!("恢复世界物理失败 · {error}");
            return;
        }
        self.step_ticks(24);
        self.replay_tick_idx = self.report_history.len().saturating_sub(1);
        self.status_banner = format!("已切换世界种子 #{seed} 并预推演 24 期基线");
    }

    pub fn set_world_physics(&mut self, physics: WorldPhysics) -> Result<Vec<String>, String> {
        self.pomdp.set_world_physics(physics.clone())?;
        self.engine.set_world_physics(physics)
    }
}
