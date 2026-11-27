//! Standalone, paired supply-chain and wholesale credit experiment.

use crate::fixed::{MONEY_SCALE, Money};
use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId};
use crate::spatial::SpatialEconomyGraph;
use crate::{ExogenousShock, LedgerError, WorldState};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize, Serializer};

const BANK_COUNT: usize = 15;
const REGION_COUNT: usize = 5;
const FIRMS_PER_REGION: usize = 500;
const FIRM_COUNT: usize = REGION_COUNT * FIRMS_PER_REGION;
const HOUSEHOLD_COUNT: usize = 7_500;
const FIRST_BANK: usize = FIRM_COUNT + HOUSEHOLD_COUNT;
const INPUT_COUNT: usize = 2;
const SHOCK_STEPS: usize = 6;
const MAX_STEPS: usize = 60;
const INVOICE_GRACE: usize = 3;
const FOCUS_FIRMS: usize = 64;
const MAX_TRACE_EVENTS: usize = 18_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MesoMode {
    CashOnly,
    TradeCredit,
    EmergencyCredit,
}

impl MesoMode {
    const ALL: [Self; 3] = [Self::CashOnly, Self::TradeCredit, Self::EmergencyCredit];
}

#[derive(Debug, Clone, Deserialize)]
pub struct MesoRequest {
    pub seed: u64,
    pub shock_supplier_id: Option<String>,
    pub shock_region: Option<String>,
    pub shock_sector: Option<String>,
    pub shock_severity: f64,
    pub mode: MesoMode,
    pub steps: usize,
    #[serde(default)]
    pub compare_all_modes: bool,
    #[serde(default)]
    pub use_world_context: bool,
}

pub struct MesoContext {
    seed: u64,
    sector_prices: [f64; NUM_SECTORS],
    inventory_lag: f64,
    active_shock: ExogenousShock,
    shock_ticks_remaining: u64,
    macro_conditions: Option<([f64; NUM_SECTORS], [f64; NUM_SECTORS])>,
}

impl From<&WorldState> for MesoContext {
    fn from(world: &WorldState) -> Self {
        Self {
            seed: world.world_seed,
            sector_prices: world.prices,
            inventory_lag: world.world_physics.inventory_lag,
            active_shock: world.active_shock,
            shock_ticks_remaining: world.shock_ticks_remaining,
            macro_conditions: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MesoFeedbackConfig {
    /// Refresh the traced stress measures every N macro months.
    pub interval_ticks: u64,
    pub replay_steps: usize,
    pub shock_severity: f64,
    pub capacity_weight: f64,
    /// Annualized spread added at full meso stress, in fractional units.
    pub spread_weight: f64,
}

impl Default for MesoFeedbackConfig {
    fn default() -> Self {
        Self {
            interval_ticks: 3,
            replay_steps: 8,
            shock_severity: 0.75,
            capacity_weight: 0.35,
            spread_weight: 0.10,
        }
    }
}

impl MesoFeedbackConfig {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !(1..=120).contains(&self.interval_ticks)
            || !(3..=MAX_STEPS).contains(&self.replay_steps)
            || !(0.0..=1.0).contains(&self.shock_severity)
            || !(0.0..=0.9).contains(&self.capacity_weight)
            || !(0.0..=0.5).contains(&self.spread_weight)
        {
            return Err("invalid meso feedback configuration".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MesoStress {
    pub measured_tick: u64,
    pub firm_default_rate: f64,
    pub trade_credit_freeze: f64,
    pub bank_impairment_share: f64,
}

impl MesoStress {
    pub(crate) fn intensity(self) -> f64 {
        (0.45 * self.firm_default_rate
            + 0.35 * self.trade_credit_freeze
            + 0.20 * self.bank_impairment_share)
            .clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct MesoProgress {
    pub mode: MesoMode,
    pub tick: usize,
    pub ticks: usize,
    pub phase: &'static str,
    pub firms: usize,
    pub households: usize,
    pub banks: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Exact(Money);

impl Serialize for Exact {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0.raw())
    }
}

fn units(amount: i64) -> Money {
    Money(i128::from(amount) * MONEY_SCALE)
}

fn times(amount: Money, quantity: i64) -> Money {
    Money(amount.raw() * i128::from(quantity))
}

fn ratio(amount: Money, numerator: i128, denominator: i128) -> Money {
    Money(amount.raw() * numerator / denominator)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MesoResult {
    pub seed: u64,
    pub mode: MesoMode,
    pub steps: usize,
    shock: Shock,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    events: Vec<Event>,
    snapshots: Vec<Snapshot>,
    comparison: Vec<Comparison>,
    conservation: Conservation,
    trace: TraceSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct TraceSummary {
    total_events: usize,
    recorded_events: usize,
    focus_firms: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Shock {
    supplier_id: Option<String>,
    region: Option<String>,
    sector: Option<String>,
    severity: f64,
    duration: usize,
    source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Node {
    id: String,
    label: String,
    #[serde(rename = "type")]
    kind: &'static str,
    region: Option<String>,
    sector: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Layer {
    Supply,
    TradeCredit,
    BankCredit,
    Interbank,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Edge {
    id: String,
    layer: Layer,
    source: String,
    target: String,
    amount: Exact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum EventType {
    SupplierDisrupted,
    OrderPlaced,
    ShipmentDelivered,
    ShipmentShortfall,
    InvoiceCreated,
    InvoiceMatured,
    InvoiceSettled,
    CashSettled,
    PaymentOverdue,
    InvoiceDefaulted,
    BankImpaired,
    BankProvisionReleased,
    CreditTightened,
    EmergencyLoanIssued,
    EmergencyLoanRepaid,
    BankDistressed,
    BankResolved,
    FirmIlliquid,
    FirmInsolvent,
    HouseholdWagesPaid,
    HouseholdPurchase,
    InterbankSettled,
    InterbankFunded,
    InterbankRepaid,
    InterbankDefaulted,
    BankLoanWrittenOff,
    BankLoanRecovered,
}

impl EventType {
    fn description(self) -> &'static str {
        match self {
            Self::SupplierDisrupted => "供应商产能受冲击",
            Self::OrderPlaced => "买方提交投入品订单",
            Self::ShipmentDelivered => "供应商交付投入品",
            Self::ShipmentShortfall => "投入品订单未完全交付",
            Self::InvoiceCreated => "开立赊购发票及对应应收、应付",
            Self::InvoiceMatured => "赊购发票到期",
            Self::InvoiceSettled => "以存款结清发票",
            Self::CashSettled => "交货时支付货款",
            Self::PaymentOverdue => "到期发票未能全额支付",
            Self::InvoiceDefaulted => "付款宽限期结束，注销剩余贸易债权及对应债务",
            Self::BankImpaired => "债权企业的银行对贷款风险计提减值准备",
            Self::BankProvisionReleased => "发票结清后转回银行减值准备",
            Self::CreditTightened => "银行因减值准备收紧新增授信额度",
            Self::EmergencyLoanIssued => "银行为待付款项发放应急流动性贷款",
            Self::EmergencyLoanRepaid => "使用超出流动性缓冲的存款归还应急贷款",
            Self::BankDistressed => "银行资本缓冲跌破压力阈值",
            Self::BankResolved => "暂停银行新增授信，现有账户进入处置管理",
            Self::FirmIlliquid => "企业有可偿付的净资产，但缺少可用存款",
            Self::FirmInsolvent => "企业可变现资产低于负债，停止承接新订单",
            Self::HouseholdWagesPaid => "企业向家庭支付当期工资",
            Self::HouseholdPurchase => "家庭以存款购买终端消费品",
            Self::InterbankSettled => "银行对净额结算，更新双方清算准备金",
            Self::InterbankFunded => "交易对手银行提供短期结算资金",
            Self::InterbankRepaid => "银行以清算准备金归还短期资金",
            Self::InterbankDefaulted => "银行进入处置，注销交易对手银行的未偿债权",
            Self::BankLoanWrittenOff => "企业破产后注销无法回收的贷款本金",
            Self::BankLoanRecovered => "企业清算时银行回收可支付的贷款本金",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Event {
    id: String,
    step: usize,
    timestamp: String,
    #[serde(rename = "type")]
    kind: EventType,
    source: String,
    target: String,
    amount: Exact,
    edge_id: Option<String>,
    root_cause_event_id: String,
    parent_event_id: Option<String>,
    invoice_id: Option<String>,
    description: &'static str,
    postings: Vec<EventPosting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct EventPosting {
    node_id: String,
    account: Account,
    amount: Exact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Healthy,
    Illiquid,
    Insolvent,
    Distressed,
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct NodeBalance {
    id: String,
    cash: Exact,
    inventory: Exact,
    receivables: Exact,
    payables: Exact,
    bank_debt: Exact,
    capital: Exact,
    deposits: Exact,
    loan_assets: Exact,
    loan_loss_allowance: Exact,
    settlement_balance: Exact,
    interbank_assets: Exact,
    interbank_debt: Exact,
    status: Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Snapshot {
    step: usize,
    timestamp: String,
    full_balances: bool,
    edges: Vec<Edge>,
    nodes: Vec<NodeBalance>,
    conservation: StepConservation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct StepConservation {
    net_financial_assets: Exact,
    expected_net_financial_assets: Exact,
    balanced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Conservation {
    scale: i128,
    initial_net_financial_assets: Exact,
    final_net_financial_assets: Exact,
    balanced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Comparison {
    mode: MesoMode,
    production: Exact,
    unfilled_orders: Exact,
    trade_credit_outstanding: Exact,
    overdue: Exact,
    defaults: Exact,
    bank_losses: Exact,
    emergency_credit: Exact,
    illiquid_firms: usize,
    insolvent_firms: usize,
    distressed_banks: usize,
    resolved_banks: usize,
    conservation: Conservation,
}

#[derive(Debug, Clone, Copy)]
struct Cause {
    root: usize,
    event: usize,
    recorded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Account {
    Cash,
    Receivables,
    Payables,
    BankDebt,
    Deposits,
    LoanAssets,
    LoanLossAllowance,
    SettlementBalance,
    InterbankAssets,
    InterbankDebt,
    Capital,
}

impl Account {
    fn asset_sign(self) -> i128 {
        match self {
            Self::Cash
            | Self::Receivables
            | Self::LoanAssets
            | Self::SettlementBalance
            | Self::InterbankAssets => 1,
            Self::Payables | Self::BankDebt | Self::Deposits | Self::InterbankDebt => -1,
            Self::LoanLossAllowance | Self::Capital => 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Posting(usize, Account, Money);

#[derive(Debug, Clone)]
struct Firm {
    cash: Money,
    receivables: Money,
    payables: Money,
    bank_debt: Money,
    emergency_debt: Money,
    fixed_capital: Money,
    price: Money,
    bank: usize,
    capacity: i64,
    input_yield: i64,
    output_inventory: i64,
    input_inventory: [i64; INPUT_COUNT],
    input_links: [usize; INPUT_COUNT],
    status: Status,
    shock_cause: Option<Cause>,
    stress_cause: Option<Cause>,
    emergency_cause: Option<Cause>,
}

#[derive(Debug, Clone)]
struct Bank {
    deposits: Money,
    loan_assets: Money,
    allowance: Money,
    settlement_balance: Money,
    opening_reserves: Money,
    interbank_assets: Money,
    interbank_debt: Money,
    emergency_outstanding: Money,
    capital: Money,
    opening_capital: Money,
    first_distress_step: Option<usize>,
    status: Status,
    credit_cause: Option<Cause>,
}

#[derive(Debug, Clone)]
struct Household {
    cash: Money,
    employer: usize,
    outlet: usize,
    bank: usize,
    wage: Money,
    spending_pct: i128,
}

impl Bank {
    fn credit_headroom(&self) -> Money {
        if matches!(self.status, Status::Distressed | Status::Resolved) {
            return Money::ZERO;
        }
        // Loss recognition consumes incremental risk capacity even above the distress threshold.
        ratio(self.capital - ratio(self.opening_capital, 2, 5), 2, 1).max_zero()
    }
}

#[derive(Debug, Clone, Copy)]
struct SupplyLink {
    supplier: usize,
    buyer: usize,
    input: usize,
    desired: i64,
    price: Money,
}

#[derive(Debug, Clone)]
struct OpeningEconomy {
    nodes: Vec<Node>,
    firms: Vec<Firm>,
    households: Vec<Household>,
    banks: Vec<Bank>,
    links: Vec<SupplyLink>,
    default_supplier: usize,
    reserve_issuance: Money,
}

fn sector_name(sector: SectorId) -> &'static str {
    match sector {
        SectorId::Agriculture => "agriculture",
        SectorId::FossilEnergy => "fossil_energy",
        SectorId::CleanPower => "clean_power",
        SectorId::MiningMetallurgy => "mining_metallurgy",
        SectorId::HeavyMachinery => "heavy_machinery",
        SectorId::Chemicals => "chemicals",
        SectorId::ConsumerMfg => "consumer_mfg",
        SectorId::Construction => "construction",
        SectorId::Logistics => "logistics",
        SectorId::InfoCompute => "info_compute",
        SectorId::PublicServices => "public_services",
        SectorId::CommerceFinance => "commerce_finance",
    }
}

impl OpeningEconomy {
    fn from_seed(seed: u64, context: Option<&MesoContext>) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let spatial = SpatialEconomyGraph::default_five_region_network();
        let klems = KlemsTechnology::oecd_calibrated_default();
        let mut nodes = Vec::with_capacity(FIRST_BANK + BANK_COUNT);
        let mut firms = Vec::with_capacity(FIRM_COUNT);
        let mut households = Vec::with_capacity(HOUSEHOLD_COUNT);
        let mut banks = Vec::with_capacity(BANK_COUNT);
        let banks_per_region = BANK_COUNT / REGION_COUNT;

        for region in 0..REGION_COUNT {
            let location = &spatial.graph[spatial.indices[region]];
            for local in 0..FIRMS_PER_REGION {
                let sector = SectorId::ALL[local % NUM_SECTORS];
                let firm = firms.len();
                let bank = region * banks_per_region + rng.random_range(0..banks_per_region);
                let (liquidity, throughput) = context
                    .and_then(|world| world.macro_conditions.as_ref())
                    .map_or((1.0, 1.0), |(liquidity, throughput)| {
                        (liquidity[sector as usize], throughput[sector as usize])
                    });
                let cash = units(rng.random_range(23..63)).mul_rate(liquidity);
                let debt = cash + units(rng.random_range(4..10));
                let price_index = context.map_or(1.0, |world| {
                    world.sector_prices[local % NUM_SECTORS].clamp(0.5, 2.0)
                });
                nodes.push(Node {
                    id: format!("firm-{firm:03}"),
                    label: format!(
                        "{} · {} {:02}",
                        location.name_zh,
                        sector.name_zh(),
                        local / NUM_SECTORS + 1
                    ),
                    kind: "firm",
                    region: Some(location.id.clone()),
                    sector: Some(sector_name(sector)),
                });
                firms.push(Firm {
                    cash,
                    receivables: Money::ZERO,
                    payables: Money::ZERO,
                    bank_debt: debt,
                    emergency_debt: Money::ZERO,
                    fixed_capital: units(rng.random_range(19..52)),
                    price: units(rng.random_range(3..8)).mul_rate(price_index),
                    bank,
                    capacity: (f64::from(rng.random_range(11..21)) * throughput).round() as i64,
                    input_yield: rng.random_range(3..8),
                    output_inventory: 0,
                    input_inventory: [0; INPUT_COUNT],
                    input_links: [0; INPUT_COUNT],
                    status: Status::Healthy,
                    shock_cause: None,
                    stress_cause: None,
                    emergency_cause: None,
                });
            }
        }

        let retail_sectors = [
            SectorId::Agriculture,
            SectorId::ConsumerMfg,
            SectorId::CommerceFinance,
        ];
        for household in 0..HOUSEHOLD_COUNT {
            let employer = household % FIRM_COUNT;
            let region = employer / FIRMS_PER_REGION;
            let location = &spatial.graph[spatial.indices[region]];
            let sector = retail_sectors[rng.random_range(0..retail_sectors.len())];
            let cohort = rng.random_range(0..FIRMS_PER_REGION / NUM_SECTORS);
            let outlet = region * FIRMS_PER_REGION + cohort * NUM_SECTORS + sector as usize;
            nodes.push(Node {
                id: format!("household-{household:04}"),
                label: format!("{} · 家庭 {:04}", location.name_zh, household + 1),
                kind: "household",
                region: Some(location.id.clone()),
                sector: None,
            });
            households.push(Household {
                cash: units(rng.random_range(7..30)),
                employer,
                outlet,
                bank: region * banks_per_region + rng.random_range(0..banks_per_region),
                wage: units(rng.random_range(2..7)),
                spending_pct: rng.random_range(15..45),
            });
        }

        for bank in 0..BANK_COUNT {
            let location = &spatial.graph[spatial.indices[bank / banks_per_region]];
            let (firm_deposits, loan_assets) = firms
                .iter()
                .filter(|firm| firm.bank == bank)
                .fold((Money::ZERO, Money::ZERO), |(cash, loans), firm| {
                    (cash + firm.cash, loans + firm.bank_debt)
                });
            let household_deposits = households
                .iter()
                .filter(|household| household.bank == bank)
                .fold(Money::ZERO, |cash, household| cash + household.cash);
            let deposits = firm_deposits + household_deposits;
            let settlement_balance = household_deposits + ratio(firm_deposits, 1, 8);
            let capital = loan_assets + settlement_balance - deposits;
            nodes.push(Node {
                id: format!("bank-{bank:02}"),
                label: format!(
                    "{} · 地区银行 {}",
                    location.name_zh,
                    bank % banks_per_region + 1
                ),
                kind: "bank",
                region: Some(location.id.clone()),
                sector: None,
            });
            banks.push(Bank {
                deposits,
                loan_assets,
                allowance: Money::ZERO,
                settlement_balance,
                opening_reserves: settlement_balance,
                interbank_assets: Money::ZERO,
                interbank_debt: Money::ZERO,
                emergency_outstanding: Money::ZERO,
                capital,
                opening_capital: capital,
                first_distress_step: None,
                status: Status::Healthy,
                credit_cause: None,
            });
        }

        let preferred_regions: [usize; NUM_SECTORS] =
            std::array::from_fn(|_| rng.random_range(0..REGION_COUNT));
        let mut links = Vec::with_capacity(FIRM_COUNT * INPUT_COUNT);
        let mut out_degree = [0; FIRM_COUNT];
        let mut demand = [0; FIRM_COUNT];
        for buyer in 0..FIRM_COUNT {
            let sector = buyer % FIRMS_PER_REGION % NUM_SECTORS;
            let region = buyer / FIRMS_PER_REGION;
            let mut candidates: Vec<_> = (0..NUM_SECTORS).filter(|&s| s != sector).collect();
            candidates.sort_by(|&left, &right| {
                klems.a_matrix[right][sector].total_cmp(&klems.a_matrix[left][sector])
            });
            for input in 0..INPUT_COUNT {
                let upstream = candidates[input];
                let preferred_hub = input == 0 && rng.random_range(0..10) < 2;
                let source_region = if preferred_hub {
                    preferred_regions[upstream]
                } else {
                    (region + rng.random_range(0..3)) % REGION_COUNT
                };
                let cohort = rng.random_range(
                    0..if preferred_hub {
                        5
                    } else {
                        FIRMS_PER_REGION / NUM_SECTORS
                    },
                );
                let supplier = source_region * FIRMS_PER_REGION + cohort * NUM_SECTORS + upstream;
                let desired = rng.random_range(1..4);
                let price = firms[supplier].price;
                let initial_lag =
                    context.map_or(1, |world| (world.inventory_lag * 4.0).round() as i64);
                firms[buyer].input_inventory[input] =
                    desired * (initial_lag + rng.random_range(1..4));
                firms[buyer].input_links[input] = links.len();
                demand[supplier] += desired;
                out_degree[supplier] += 1;
                links.push(SupplyLink {
                    supplier,
                    buyer,
                    input,
                    desired,
                    price,
                });
            }
        }
        for (firm, &sales) in firms.iter_mut().zip(&demand) {
            firm.capacity = firm.capacity.max(sales + 2);
            firm.output_inventory = firm.capacity / 2;
        }
        let default_supplier = (0..FIRM_COUNT)
            .max_by_key(|&firm| (out_degree[firm], demand[firm]))
            .expect("the fixed economy contains firms");
        let reserve_issuance = banks
            .iter()
            .fold(Money::ZERO, |balance, bank| balance + bank.opening_reserves);

        Self {
            nodes,
            firms,
            households,
            banks,
            links,
            default_supplier,
            reserve_issuance,
        }
    }

    fn shock(&self, request: &MesoRequest, context: Option<&MesoContext>) -> Result<Shock, String> {
        let mut shock = Shock {
            supplier_id: request.shock_supplier_id.clone(),
            region: request.shock_region.clone(),
            sector: request.shock_sector.clone(),
            severity: request.shock_severity,
            duration: SHOCK_STEPS,
            source: "meso_request",
        };
        if !(0.0..=1.0).contains(&shock.severity) {
            return Err("shock_severity must be finite and between 0 and 1".into());
        }
        if shock
            .supplier_id
            .as_ref()
            .is_some_and(|id| !self.nodes[..FIRM_COUNT].iter().any(|node| &node.id == id))
        {
            return Err("shock_supplier_id must identify a firm in this seeded network".into());
        }
        if shock.region.as_ref().is_some_and(|id| {
            !self.nodes[..FIRM_COUNT]
                .iter()
                .any(|node| node.region.as_ref() == Some(id))
        }) {
            return Err("shock_region must be one of the five region IDs".into());
        }
        if shock.sector.as_deref().is_some_and(|id| {
            !SectorId::ALL
                .into_iter()
                .any(|sector| sector_name(sector) == id)
        }) {
            return Err("shock_sector must be one of the twelve KLEMS sector IDs".into());
        }
        if shock.supplier_id.is_none() && shock.region.is_none() && shock.sector.is_none() {
            let world_sector = context.and_then(|world| {
                let sector = match world.active_shock {
                    ExogenousShock::None => return None,
                    ExogenousShock::AgriDrought => SectorId::Agriculture,
                    ExogenousShock::EnergyEmbargo => SectorId::FossilEnergy,
                    ExogenousShock::FinancialPanic => SectorId::CommerceFinance,
                    ExogenousShock::AiAutomationSurge => SectorId::InfoCompute,
                    ExogenousShock::GlobalRecession => SectorId::ConsumerMfg,
                    ExogenousShock::GlobalSupplyChainShock => SectorId::Logistics,
                };
                Some((sector, world.shock_ticks_remaining))
            });
            if let Some((sector, ticks)) = world_sector {
                shock.sector = Some(sector_name(sector).to_owned());
                shock.duration = ticks.clamp(1, MAX_STEPS as u64) as usize;
                shock.source = "active_world";
            } else {
                shock.supplier_id = Some(self.nodes[self.default_supplier].id.clone());
            }
        }
        Ok(shock)
    }

    fn firm_is_shocked(&self, firm: usize, shock: &Shock) -> bool {
        let node = &self.nodes[firm];
        shock.supplier_id.as_ref() == Some(&node.id)
            || shock
                .region
                .as_ref()
                .is_some_and(|id| node.region.as_ref() == Some(id))
            || shock
                .sector
                .as_deref()
                .is_some_and(|id| node.sector == Some(id))
    }

    fn focus(&self, shock: &Shock) -> Vec<bool> {
        let mut focus = vec![false; FIRM_COUNT];
        let mut queue: Vec<_> = (0..FIRM_COUNT)
            .filter(|&firm| self.firm_is_shocked(firm, shock))
            .take(FOCUS_FIRMS)
            .collect();
        for &firm in &queue {
            focus[firm] = true;
        }
        let mut cursor = 0;
        while cursor < queue.len() && queue.len() < FOCUS_FIRMS {
            let firm = queue[cursor];
            cursor += 1;
            for candidate in self.links.iter().filter_map(|link| {
                if link.supplier == firm {
                    Some(link.buyer)
                } else if link.buyer == firm {
                    Some(link.supplier)
                } else {
                    None
                }
            }) {
                if !focus[candidate] {
                    focus[candidate] = true;
                    queue.push(candidate);
                }
                if queue.len() == FOCUS_FIRMS {
                    break;
                }
            }
        }
        focus
    }
}

#[derive(Debug, Clone, Copy)]
struct Invoice {
    id: usize,
    link: usize,
    outstanding: Money,
    due: usize,
    provision: Money,
    cause: Cause,
    overdue_cause: Option<Cause>,
}

#[derive(Default)]
struct Totals {
    production: Money,
    unfilled_orders: Money,
    defaults: Money,
    emergency_credit: Money,
    realized_losses: Money,
    eligible_trade_credit: Money,
    frozen_trade_credit: Money,
}

struct Replay<'a> {
    opening: &'a OpeningEconomy,
    mode: MesoMode,
    firms: Vec<Firm>,
    households: Vec<Household>,
    banks: Vec<Bank>,
    invoices: Vec<Invoice>,
    next_invoice: usize,
    events: Vec<Event>,
    event_count: usize,
    snapshots: Vec<Snapshot>,
    record: bool,
    focus: &'a [bool],
    step: usize,
    severity_ppm: i64,
    settlement_due: [[Money; BANK_COUNT]; BANK_COUNT],
    settlement_cause: [[Option<Cause>; BANK_COUNT]; BANK_COUNT],
    settlement_volume: [[Money; BANK_COUNT]; BANK_COUNT],
    interbank_loans: [[Money; BANK_COUNT]; BANK_COUNT],
    shipment_values: Vec<Money>,
    total_shipments: Vec<Money>,
    totals: Totals,
    initial_net: Money,
}

fn timestamp(step: usize) -> String {
    // Fixed virtual daily clock, independent of wall time and run order.
    let (month, day) = match step {
        0..=30 => (1, step + 1),
        31..=58 => (2, step - 30),
        _ => (3, step - 58),
    };
    format!("2001-{month:02}-{day:02}T00:00:00Z")
}

fn event_id(event: usize) -> String {
    format!("event-{event:06}")
}

#[derive(Clone, Copy)]
enum Route {
    SelfNode(usize),
    Supply(usize),
    Trade(usize),
    Bank(usize),
    Household(usize, usize),
    Wages(usize, usize),
    Interbank(usize, usize),
}

impl Route {
    fn edge_id(self) -> Option<String> {
        match self {
            Self::SelfNode(_) => None,
            Self::Supply(index) => Some(format!("supply-{index:03}")),
            Self::Trade(index) => Some(format!("trade-{index:03}")),
            Self::Bank(index) => Some(format!("bank-credit-{index:03}")),
            Self::Household(household, _) => Some(format!("retail-{household:04}")),
            Self::Wages(household, _) => Some(format!("wages-{household:04}")),
            Self::Interbank(source, target) => Some(format!("interbank-{source:02}-{target:02}")),
        }
    }
}

impl<'a> Replay<'a> {
    fn new(
        opening: &'a OpeningEconomy,
        shock: &Shock,
        mode: MesoMode,
        record: bool,
        focus: &'a [bool],
    ) -> Self {
        let mut r = Self {
            opening,
            mode,
            firms: opening.firms.clone(),
            households: opening.households.clone(),
            banks: opening.banks.clone(),
            invoices: Vec::new(),
            next_invoice: 0,
            events: Vec::new(),
            event_count: 0,
            snapshots: Vec::new(),
            record,
            focus,
            step: 0,
            severity_ppm: (shock.severity * MONEY_SCALE as f64).round() as i64,
            settlement_due: [[Money::ZERO; BANK_COUNT]; BANK_COUNT],
            settlement_cause: [[None; BANK_COUNT]; BANK_COUNT],
            settlement_volume: [[Money::ZERO; BANK_COUNT]; BANK_COUNT],
            interbank_loans: [[Money::ZERO; BANK_COUNT]; BANK_COUNT],
            shipment_values: vec![Money::ZERO; opening.links.len()],
            total_shipments: vec![Money::ZERO; opening.links.len()],
            totals: Totals::default(),
            initial_net: Money::ZERO,
        };
        r.initial_net = r.net_financial_assets();
        r
    }

    fn endpoints(&self, route: Route) -> (usize, usize) {
        match route {
            Route::SelfNode(node) => (node, node),
            Route::Supply(index) | Route::Trade(index) => {
                let link = self.opening.links[index];
                (link.supplier, link.buyer)
            }
            Route::Bank(firm) => (FIRST_BANK + self.firms[firm].bank, firm),
            Route::Household(household, firm) => (FIRM_COUNT + household, firm),
            Route::Wages(household, firm) => (firm, FIRM_COUNT + household),
            Route::Interbank(source, target) => (FIRST_BANK + source, FIRST_BANK + target),
        }
    }

    fn is_focused(&self, route: Route) -> bool {
        match route {
            Route::SelfNode(node) if node >= FIRST_BANK => true,
            Route::SelfNode(node) => self.focus.get(node).copied().unwrap_or(false),
            Route::Bank(firm) | Route::Household(_, firm) | Route::Wages(_, firm) => {
                self.focus[firm]
            }
            Route::Supply(link) | Route::Trade(link) => {
                let link = &self.opening.links[link];
                self.focus[link.supplier] || self.focus[link.buyer]
            }
            Route::Interbank(_, _) => true,
        }
    }

    fn edge(&self, route: Route, layer: Layer, amount: Money) -> Edge {
        let (source, target) = self.endpoints(route);
        Edge {
            id: route.edge_id().expect("edge route"),
            layer,
            source: self.opening.nodes[source].id.clone(),
            target: self.opening.nodes[target].id.clone(),
            amount: Exact(amount),
        }
    }

    fn event(
        &mut self,
        kind: EventType,
        route: Route,
        amount: Money,
        parent: Option<Cause>,
        invoice: Option<usize>,
        postings: &[Posting],
    ) -> Cause {
        self.post(postings);
        let event = self.event_count;
        self.event_count += 1;
        let root = parent.map_or(event, |cause| cause.root);
        let recorded =
            self.record && self.events.len() < MAX_TRACE_EVENTS && self.is_focused(route);
        if recorded {
            let (source, target) = self.endpoints(route);
            let display_parent = parent.filter(|cause| cause.recorded);
            let display_root = display_parent.map_or(event, |cause| cause.root);
            self.events.push(Event {
                id: event_id(event),
                step: self.step,
                timestamp: timestamp(self.step),
                kind,
                source: self.opening.nodes[source].id.clone(),
                target: self.opening.nodes[target].id.clone(),
                amount: Exact(amount),
                edge_id: route.edge_id(),
                root_cause_event_id: event_id(display_root),
                parent_event_id: display_parent.map(|cause| event_id(cause.event)),
                invoice_id: invoice.map(|id| format!("invoice-{id:06}")),
                description: kind.description(),
                postings: postings
                    .iter()
                    .map(|&Posting(node, account, amount)| EventPosting {
                        node_id: self.opening.nodes[node].id.clone(),
                        account,
                        amount: Exact(amount),
                    })
                    .collect(),
            });
        }
        Cause {
            root: if recorded {
                parent
                    .filter(|cause| cause.recorded)
                    .map_or(event, |cause| cause.root)
            } else {
                root
            },
            event,
            recorded,
        }
    }

    fn post(&mut self, postings: &[Posting]) {
        assert_eq!(
            postings
                .iter()
                .map(|Posting(_, account, amount)| account.asset_sign() * amount.raw())
                .sum::<i128>(),
            0,
            "financial voucher is unbalanced at clearing step {}",
            self.step
        );
        for &Posting(node, account, amount) in postings {
            let balance = match account {
                Account::Cash if node < FIRM_COUNT => &mut self.firms[node].cash,
                Account::Cash => &mut self.households[node - FIRM_COUNT].cash,
                Account::Receivables => &mut self.firms[node].receivables,
                Account::Payables => &mut self.firms[node].payables,
                Account::BankDebt => &mut self.firms[node].bank_debt,
                Account::Deposits => &mut self.banks[node - FIRST_BANK].deposits,
                Account::LoanAssets => &mut self.banks[node - FIRST_BANK].loan_assets,
                Account::LoanLossAllowance => &mut self.banks[node - FIRST_BANK].allowance,
                Account::SettlementBalance => &mut self.banks[node - FIRST_BANK].settlement_balance,
                Account::InterbankAssets => &mut self.banks[node - FIRST_BANK].interbank_assets,
                Account::InterbankDebt => &mut self.banks[node - FIRST_BANK].interbank_debt,
                Account::Capital => &mut self.banks[node - FIRST_BANK].capital,
            };
            *balance = balance.checked_add(amount).expect("bounded meso balance");
        }
    }

    fn bank_of(&self, customer: usize) -> usize {
        if customer < FIRM_COUNT {
            self.firms[customer].bank
        } else {
            self.households[customer - FIRM_COUNT].bank
        }
    }

    fn transfer_postings(
        &mut self,
        payer: usize,
        payee: usize,
        amount: Money,
        cause: Option<Cause>,
    ) -> Vec<Posting> {
        let mut postings = vec![
            Posting(payer, Account::Cash, -amount),
            Posting(payee, Account::Cash, amount),
        ];
        let payer_bank = self.bank_of(payer);
        let payee_bank = self.bank_of(payee);
        if payer_bank != payee_bank {
            self.settlement_due[payer_bank][payee_bank] += amount;
            if self.settlement_cause[payer_bank][payee_bank].is_none()
                && cause.is_some_and(|parent| parent.recorded)
            {
                self.settlement_cause[payer_bank][payee_bank] = cause;
            }
            postings.extend([
                Posting(FIRST_BANK + payer_bank, Account::Deposits, -amount),
                Posting(FIRST_BANK + payee_bank, Account::Deposits, amount),
            ]);
        }
        postings
    }

    fn clear_interbank(&mut self) {
        self.settlement_volume = [[Money::ZERO; BANK_COUNT]; BANK_COUNT];
        for source in 0..BANK_COUNT {
            for target in 0..BANK_COUNT {
                let net = self.settlement_due[source][target] - self.settlement_due[target][source];
                if net <= Money::ZERO {
                    continue;
                }
                let cause = self.event(
                    EventType::InterbankSettled,
                    Route::Interbank(source, target),
                    net,
                    self.settlement_cause[source][target],
                    None,
                    &[
                        Posting(FIRST_BANK + source, Account::SettlementBalance, -net),
                        Posting(FIRST_BANK + target, Account::SettlementBalance, net),
                    ],
                );
                self.settlement_volume[source][target] = net;
                if self.banks[source].settlement_balance < Money::ZERO {
                    self.banks[source].credit_cause.get_or_insert(cause);
                }
            }
        }
        self.settlement_due = [[Money::ZERO; BANK_COUNT]; BANK_COUNT];
        self.settlement_cause = [[None; BANK_COUNT]; BANK_COUNT];
        for borrower in 0..BANK_COUNT {
            let liquidity_floor = ratio(self.banks[borrower].opening_reserves, 1, 8);
            for lender in 0..BANK_COUNT {
                let repay = (self.banks[borrower].settlement_balance - liquidity_floor)
                    .max_zero()
                    .min(self.interbank_loans[lender][borrower]);
                if repay > Money::ZERO {
                    self.interbank_loans[lender][borrower] -= repay;
                    self.event(
                        EventType::InterbankRepaid,
                        Route::Interbank(lender, borrower),
                        repay,
                        self.banks[borrower].credit_cause,
                        None,
                        &Self::wholesale_postings(lender, borrower, -repay),
                    );
                }
            }
            if self.banks[borrower].status == Status::Resolved {
                continue;
            }
            // Neighboring lenders offer bounded overnight funding after net settlement.
            for distance in [1, BANK_COUNT - 1, 3, BANK_COUNT - 3] {
                let lender = (borrower + distance) % BANK_COUNT;
                let lender_bank = &self.banks[lender];
                let available = (lender_bank.settlement_balance
                    - ratio(lender_bank.opening_reserves, 1, 2))
                .min(ratio(lender_bank.opening_capital, 1, 3) - lender_bank.interbank_assets);
                let gap = (liquidity_floor - self.banks[borrower].settlement_balance).max_zero();
                let lent = gap.min(available);
                if lent > Money::ZERO && lender_bank.status == Status::Healthy {
                    self.interbank_loans[lender][borrower] += lent;
                    self.event(
                        EventType::InterbankFunded,
                        Route::Interbank(lender, borrower),
                        lent,
                        self.banks[borrower].credit_cause,
                        None,
                        &Self::wholesale_postings(lender, borrower, lent),
                    );
                }
            }
        }
    }

    fn wholesale_postings(lender: usize, borrower: usize, principal: Money) -> [Posting; 4] {
        [
            Posting(FIRST_BANK + lender, Account::SettlementBalance, -principal),
            Posting(FIRST_BANK + borrower, Account::SettlementBalance, principal),
            Posting(FIRST_BANK + lender, Account::InterbankAssets, principal),
            Posting(FIRST_BANK + borrower, Account::InterbankDebt, principal),
        ]
    }

    fn loan_postings(&self, firm: usize, amount: Money) -> [Posting; 4] {
        let bank = FIRST_BANK + self.firms[firm].bank;
        [
            Posting(firm, Account::Cash, amount),
            Posting(firm, Account::BankDebt, amount),
            Posting(bank, Account::Deposits, amount),
            Posting(bank, Account::LoanAssets, amount),
        ]
    }

    fn inventory_value(&self, firm: usize) -> Money {
        let state = &self.firms[firm];
        let mut value = times(state.price, state.output_inventory);
        for (slot, &link) in state.input_links.iter().enumerate() {
            value += times(self.opening.links[link].price, state.input_inventory[slot]);
        }
        value
    }

    fn firm_equity(&self, firm: usize) -> Money {
        let state = &self.firms[firm];
        state.cash
            + state.receivables
            + state.fixed_capital
            + ratio(self.inventory_value(firm), 1, 4)
            - state.payables
            - state.bank_debt
    }

    fn start_shock(&mut self, shock: &Shock) {
        if self.severity_ppm == 0 {
            return;
        }
        for firm in 0..FIRM_COUNT {
            if self.opening.firm_is_shocked(firm, shock) {
                let state = &mut self.firms[firm];
                let damage = state.output_inventory * self.severity_ppm / MONEY_SCALE as i64;
                state.output_inventory -= damage;
                let lost_capacity = state.capacity * self.severity_ppm / MONEY_SCALE as i64;
                let amount = times(state.price, lost_capacity);
                let cause = self.event(
                    EventType::SupplierDisrupted,
                    Route::SelfNode(firm),
                    amount,
                    None,
                    None,
                    &[],
                );
                self.firms[firm].shock_cause = Some(cause);
            }
        }
    }

    fn household_market(&mut self) {
        for index in 0..HOUSEHOLD_COUNT {
            let customer = FIRM_COUNT + index;
            let Household {
                employer,
                outlet,
                wage,
                spending_pct,
                ..
            } = self.households[index];
            let employer_state = &self.firms[employer];
            let payment = wage.min(ratio(employer_state.cash, 1, 5));
            if employer_state.status != Status::Insolvent && payment > Money::ZERO {
                let cause = employer_state.stress_cause.or(employer_state.shock_cause);
                let postings = self.transfer_postings(employer, customer, payment, cause);
                self.event(
                    EventType::HouseholdWagesPaid,
                    Route::Wages(index, employer),
                    payment,
                    cause,
                    None,
                    &postings,
                );
            }
            let retailer = &self.firms[outlet];
            let budget = ratio(self.households[index].cash, spending_pct, 100);
            let quantity = (budget.raw() / retailer.price.raw()) as i64;
            let bought = quantity.min(retailer.output_inventory).max(0);
            if bought > 0 {
                let amount = times(retailer.price, bought);
                let cause = retailer.shock_cause.or(retailer.stress_cause);
                self.firms[outlet].output_inventory -= bought;
                let postings = self.transfer_postings(customer, outlet, amount, cause);
                self.event(
                    EventType::HouseholdPurchase,
                    Route::Household(index, outlet),
                    amount,
                    cause,
                    None,
                    &postings,
                );
            }
        }
    }

    fn attempt_emergency_loan(
        &mut self,
        firm: usize,
        needed: Money,
        parent: Cause,
        invoice: Option<usize>,
    ) {
        if self.mode != MesoMode::EmergencyCredit || needed <= Money::ZERO {
            return;
        }
        let state = &self.firms[firm];
        let bank = &self.banks[state.bank];
        let bank_idx = state.bank;
        let unused_bank_funding = bank.credit_headroom() - bank.emergency_outstanding;
        let borrower_headroom =
            ratio(self.firm_equity(firm), 3, 4).min(units(35) - state.emergency_debt);
        let amount = needed
            .min(borrower_headroom)
            .min(unused_bank_funding)
            .max_zero();
        if amount > Money::ZERO {
            let cause = self.event(
                EventType::EmergencyLoanIssued,
                Route::Bank(firm),
                amount,
                Some(parent),
                invoice,
                &self.loan_postings(firm, amount),
            );
            self.firms[firm].emergency_debt += amount;
            self.banks[bank_idx].emergency_outstanding += amount;
            self.firms[firm].emergency_cause = Some(cause);
            self.totals.emergency_credit += amount;
        }
    }

    fn net_financial_assets(&self) -> Money {
        let firm_sum: i128 = self
            .firms
            .iter()
            .map(|f| f.cash.raw() + f.receivables.raw() - f.payables.raw() - f.bank_debt.raw())
            .sum();
        let household_sum: i128 = self
            .households
            .iter()
            .map(|household| household.cash.raw())
            .sum();
        let bank_sum: i128 = self
            .banks
            .iter()
            .map(|b| {
                b.loan_assets.raw() + b.settlement_balance.raw() + b.interbank_assets.raw()
                    - b.interbank_debt.raw()
                    - b.deposits.raw()
            })
            .sum();
        // Gross instruments are paired at face value. Bank equity and impairment allowances
        // describe residual capital; neither creates an additional cross-sector debt claim.
        Money(firm_sum + household_sum + bank_sum - self.opening.reserve_issuance.raw())
    }

    fn current_edges(&self) -> Vec<Edge> {
        let mut edges = Vec::new();
        for (idx, &val) in self.shipment_values.iter().enumerate() {
            if val > Money::ZERO && self.is_focused(Route::Supply(idx)) {
                edges.push(self.edge(Route::Supply(idx), Layer::Supply, val));
            }
        }
        let mut trade_by_link = vec![Money::ZERO; self.opening.links.len()];
        for inv in &self.invoices {
            if inv.outstanding > Money::ZERO {
                trade_by_link[inv.link] += inv.outstanding;
            }
        }
        for (idx, &val) in trade_by_link.iter().enumerate() {
            if val > Money::ZERO && self.is_focused(Route::Trade(idx)) {
                edges.push(self.edge(Route::Trade(idx), Layer::TradeCredit, val));
            }
        }
        for (firm, state) in self.firms.iter().enumerate() {
            if state.bank_debt > Money::ZERO && self.focus[firm] {
                edges.push(self.edge(Route::Bank(firm), Layer::BankCredit, state.bank_debt));
            }
        }
        for source in 0..BANK_COUNT {
            for target in 0..BANK_COUNT {
                let amount =
                    self.settlement_volume[source][target] + self.interbank_loans[source][target];
                if amount > Money::ZERO {
                    edges.push(self.edge(
                        Route::Interbank(source, target),
                        Layer::Interbank,
                        amount,
                    ));
                }
            }
        }
        edges
    }

    fn record_snapshot(&mut self, full: bool) -> Result<(), String> {
        let net = self.net_financial_assets();
        if net != Money::ZERO {
            return Err(format!(
                "Meso net financial assets diverged by {} at step {}",
                net.raw(),
                self.step
            ));
        }
        if !self.record {
            return Ok(());
        }
        let mut nodes = Vec::with_capacity(if full {
            FIRST_BANK + BANK_COUNT
        } else {
            FOCUS_FIRMS + BANK_COUNT
        });
        for (idx, f) in self.firms.iter().enumerate() {
            if !full && !self.focus[idx] && f.status == Status::Healthy {
                continue;
            }
            nodes.push(NodeBalance {
                id: self.opening.nodes[idx].id.clone(),
                cash: Exact(f.cash),
                inventory: Exact(self.inventory_value(idx)),
                receivables: Exact(f.receivables),
                payables: Exact(f.payables),
                bank_debt: Exact(f.bank_debt),
                capital: Exact(self.firm_equity(idx)),
                deposits: Exact(Money::ZERO),
                loan_assets: Exact(Money::ZERO),
                loan_loss_allowance: Exact(Money::ZERO),
                settlement_balance: Exact(Money::ZERO),
                interbank_assets: Exact(Money::ZERO),
                interbank_debt: Exact(Money::ZERO),
                status: f.status,
            });
        }
        if full {
            for (idx, household) in self.households.iter().enumerate() {
                nodes.push(NodeBalance {
                    id: self.opening.nodes[FIRM_COUNT + idx].id.clone(),
                    cash: Exact(household.cash),
                    inventory: Exact(Money::ZERO),
                    receivables: Exact(Money::ZERO),
                    payables: Exact(Money::ZERO),
                    bank_debt: Exact(Money::ZERO),
                    capital: Exact(Money::ZERO),
                    deposits: Exact(Money::ZERO),
                    loan_assets: Exact(Money::ZERO),
                    loan_loss_allowance: Exact(Money::ZERO),
                    settlement_balance: Exact(Money::ZERO),
                    interbank_assets: Exact(Money::ZERO),
                    interbank_debt: Exact(Money::ZERO),
                    status: Status::Healthy,
                });
            }
        }
        for (b_idx, b) in self.banks.iter().enumerate() {
            nodes.push(NodeBalance {
                id: self.opening.nodes[FIRST_BANK + b_idx].id.clone(),
                cash: Exact(Money::ZERO),
                inventory: Exact(Money::ZERO),
                receivables: Exact(Money::ZERO),
                payables: Exact(Money::ZERO),
                bank_debt: Exact(Money::ZERO),
                capital: Exact(b.capital),
                deposits: Exact(b.deposits),
                loan_assets: Exact(b.loan_assets),
                loan_loss_allowance: Exact(b.allowance),
                settlement_balance: Exact(b.settlement_balance),
                interbank_assets: Exact(b.interbank_assets),
                interbank_debt: Exact(b.interbank_debt),
                status: b.status,
            });
        }
        self.snapshots.push(Snapshot {
            step: self.step,
            timestamp: timestamp(self.step),
            full_balances: full,
            edges: self.current_edges(),
            nodes,
            conservation: StepConservation {
                net_financial_assets: Exact(net),
                expected_net_financial_assets: Exact(self.initial_net),
                balanced: net == self.initial_net,
            },
        });
        Ok(())
    }

    fn update_statuses(&mut self) {
        for firm in 0..FIRM_COUNT {
            let equity = self.firm_equity(firm);
            let cash = self.firms[firm].cash;
            let prev = self.firms[firm].status;
            if prev == Status::Insolvent {
                continue;
            }
            let next = if equity < Money::ZERO {
                Status::Insolvent
            } else if cash <= units(1)
                && (self.firms[firm].payables > cash || self.firms[firm].stress_cause.is_some())
            {
                Status::Illiquid
            } else {
                Status::Healthy
            };
            if next != prev {
                self.firms[firm].status = next;
                let parent = self.firms[firm]
                    .stress_cause
                    .or(self.firms[firm].shock_cause);
                match next {
                    Status::Illiquid => {
                        let c = self.event(
                            EventType::FirmIlliquid,
                            Route::SelfNode(firm),
                            cash,
                            parent,
                            None,
                            &[],
                        );
                        self.firms[firm].stress_cause.get_or_insert(c);
                    }
                    Status::Insolvent => {
                        let c = self.event(
                            EventType::FirmInsolvent,
                            Route::SelfNode(firm),
                            equity,
                            parent,
                            None,
                            &[],
                        );
                        self.firms[firm].stress_cause = Some(c);
                        self.liquidate_firm_debt(firm, c);
                    }
                    _ => {}
                }
            }
        }
        self.resolve_banks();
    }

    fn liquidate_firm_debt(&mut self, firm: usize, cause: Cause) {
        let bank = self.firms[firm].bank;
        let recovered = self.firms[firm].cash.min(self.firms[firm].bank_debt);
        if recovered > Money::ZERO {
            self.event(
                EventType::BankLoanRecovered,
                Route::Bank(firm),
                recovered,
                Some(cause),
                None,
                &self.loan_postings(firm, -recovered),
            );
        }
        let loss = self.firms[firm].bank_debt;
        if loss > Money::ZERO {
            let writeoff = self.event(
                EventType::BankLoanWrittenOff,
                Route::Bank(firm),
                loss,
                Some(cause),
                None,
                &[
                    Posting(firm, Account::BankDebt, -loss),
                    Posting(FIRST_BANK + bank, Account::LoanAssets, -loss),
                    Posting(FIRST_BANK + bank, Account::Capital, -loss),
                ],
            );
            self.banks[bank].credit_cause = Some(writeoff);
            self.totals.realized_losses += loss;
        }
        self.banks[bank].emergency_outstanding -= self.firms[firm].emergency_debt;
        self.firms[firm].emergency_debt = Money::ZERO;
    }

    fn resolve_banks(&mut self) {
        for _ in 0..BANK_COUNT {
            let mut cascade = false;
            for bank in 0..BANK_COUNT {
                let state = &self.banks[bank];
                if state.status == Status::Resolved {
                    continue;
                }
                let capital = state.capital;
                let parent = state.credit_cause;
                let liquidity = state.settlement_balance;
                let next = if capital <= ratio(state.opening_capital, 1, 5)
                    || liquidity < -ratio(state.opening_reserves, 1, 8)
                {
                    Status::Resolved
                } else if capital < ratio(state.opening_capital, 3, 5) || liquidity < Money::ZERO {
                    Status::Distressed
                } else {
                    Status::Healthy
                };
                if next == state.status {
                    continue;
                }
                self.banks[bank].status = next;
                if next == Status::Healthy {
                    continue;
                }
                self.banks[bank]
                    .first_distress_step
                    .get_or_insert(self.step);
                let kind = if next == Status::Resolved {
                    EventType::BankResolved
                } else {
                    EventType::BankDistressed
                };
                let cause = self.event(
                    kind,
                    Route::SelfNode(FIRST_BANK + bank),
                    capital,
                    parent,
                    None,
                    &[],
                );
                if next != Status::Resolved {
                    continue;
                }
                cascade = true;
                for lender in 0..BANK_COUNT {
                    let loss = std::mem::take(&mut self.interbank_loans[lender][bank]);
                    if loss <= Money::ZERO {
                        continue;
                    }
                    let default = self.event(
                        EventType::InterbankDefaulted,
                        Route::Interbank(lender, bank),
                        loss,
                        Some(cause),
                        None,
                        &[
                            Posting(FIRST_BANK + lender, Account::InterbankAssets, -loss),
                            Posting(FIRST_BANK + bank, Account::InterbankDebt, -loss),
                            Posting(FIRST_BANK + lender, Account::Capital, -loss),
                            Posting(FIRST_BANK + bank, Account::Capital, loss),
                        ],
                    );
                    self.banks[lender].credit_cause = Some(default);
                    self.totals.realized_losses += loss;
                }
            }
            if !cascade {
                break;
            }
        }
    }

    fn settle_invoices(&mut self) {
        let mut active = std::mem::take(&mut self.invoices);
        let mut remaining = Vec::with_capacity(active.len());
        for mut inv in active.drain(..) {
            if inv.outstanding <= Money::ZERO {
                continue;
            }
            let link = self.opening.links[inv.link];
            let buyer = link.buyer;
            let supplier = link.supplier;
            if self.step >= inv.due && inv.overdue_cause.is_none() {
                let matured = self.event(
                    EventType::InvoiceMatured,
                    Route::Trade(inv.link),
                    inv.outstanding,
                    Some(inv.cause),
                    Some(inv.id),
                    &[],
                );
                let cash_avail = self.firms[buyer].cash.max_zero();
                if cash_avail < inv.outstanding && self.mode == MesoMode::EmergencyCredit {
                    let shortfall = inv.outstanding - cash_avail;
                    self.attempt_emergency_loan(buyer, shortfall, matured, Some(inv.id));
                }
                let payable_now = inv.outstanding.min(self.firms[buyer].cash.max_zero());
                if payable_now > Money::ZERO {
                    let mut p = self.transfer_postings(buyer, supplier, payable_now, Some(matured));
                    p.extend([
                        Posting(supplier, Account::Receivables, -payable_now),
                        Posting(buyer, Account::Payables, -payable_now),
                    ]);
                    self.event(
                        EventType::InvoiceSettled,
                        Route::Trade(inv.link),
                        payable_now,
                        Some(matured),
                        Some(inv.id),
                        &p,
                    );
                    inv.outstanding -= payable_now;
                }
                if inv.outstanding > Money::ZERO {
                    let overdue = self.event(
                        EventType::PaymentOverdue,
                        Route::Trade(inv.link),
                        inv.outstanding,
                        Some(matured),
                        Some(inv.id),
                        &[],
                    );
                    inv.overdue_cause = Some(overdue);
                    self.firms[buyer].stress_cause.get_or_insert(overdue);
                    let sup_bank = self.firms[supplier].bank;
                    let prov = ratio(inv.outstanding, 1, 2);
                    if prov > Money::ZERO {
                        let impaired = self.event(
                            EventType::BankImpaired,
                            Route::Bank(supplier),
                            prov,
                            Some(overdue),
                            Some(inv.id),
                            &[
                                Posting(FIRST_BANK + sup_bank, Account::LoanLossAllowance, prov),
                                Posting(FIRST_BANK + sup_bank, Account::Capital, -prov),
                            ],
                        );
                        inv.provision += prov;
                        if self.banks[sup_bank].credit_cause.is_none() {
                            self.banks[sup_bank].credit_cause = Some(impaired);
                            self.event(
                                EventType::CreditTightened,
                                Route::Bank(supplier),
                                prov,
                                Some(impaired),
                                Some(inv.id),
                                &[],
                            );
                        }
                    }
                }
            } else if inv.overdue_cause.is_some() {
                let payable_now = inv.outstanding.min(self.firms[buyer].cash.max_zero());
                if payable_now > Money::ZERO {
                    let parent = inv.overdue_cause.unwrap_or(inv.cause);
                    let mut p = self.transfer_postings(buyer, supplier, payable_now, Some(parent));
                    p.extend([
                        Posting(supplier, Account::Receivables, -payable_now),
                        Posting(buyer, Account::Payables, -payable_now),
                    ]);
                    let settled = self.event(
                        EventType::InvoiceSettled,
                        Route::Trade(inv.link),
                        payable_now,
                        Some(parent),
                        Some(inv.id),
                        &p,
                    );
                    inv.outstanding -= payable_now;
                    if inv.outstanding == Money::ZERO && inv.provision > Money::ZERO {
                        let sup_bank = self.firms[supplier].bank;
                        let rel = inv.provision;
                        self.event(
                            EventType::BankProvisionReleased,
                            Route::Bank(supplier),
                            rel,
                            Some(settled),
                            Some(inv.id),
                            &[
                                Posting(FIRST_BANK + sup_bank, Account::LoanLossAllowance, -rel),
                                Posting(FIRST_BANK + sup_bank, Account::Capital, rel),
                            ],
                        );
                        inv.provision = Money::ZERO;
                    }
                }
                if inv.outstanding > Money::ZERO && self.step >= inv.due + INVOICE_GRACE {
                    let rem = inv.outstanding;
                    let parent = inv.overdue_cause.unwrap_or(inv.cause);
                    self.event(
                        EventType::InvoiceDefaulted,
                        Route::Trade(inv.link),
                        rem,
                        Some(parent),
                        Some(inv.id),
                        &[
                            Posting(supplier, Account::Receivables, -rem),
                            Posting(buyer, Account::Payables, -rem),
                        ],
                    );
                    self.totals.defaults += rem;
                    let sup_bank = self.firms[supplier].bank;
                    let extra_loss = (rem - inv.provision).max_zero();
                    if extra_loss > Money::ZERO {
                        self.event(
                            EventType::BankImpaired,
                            Route::Bank(supplier),
                            extra_loss,
                            Some(parent),
                            Some(inv.id),
                            &[
                                Posting(
                                    FIRST_BANK + sup_bank,
                                    Account::LoanLossAllowance,
                                    extra_loss,
                                ),
                                Posting(FIRST_BANK + sup_bank, Account::Capital, -extra_loss),
                            ],
                        );
                        inv.provision += extra_loss;
                    }
                    inv.outstanding = Money::ZERO;
                }
            }
            if inv.outstanding > Money::ZERO {
                remaining.push(inv);
            }
        }
        self.invoices = remaining;
    }

    fn run_step(&mut self, shock: &Shock) {
        self.shipment_values.fill(Money::ZERO);
        if self.step == 1 {
            self.start_shock(shock);
        }
        self.settle_invoices();

        // Production using available capacity & input inventories
        for firm in 0..FIRM_COUNT {
            if self.firms[firm].status == Status::Insolvent {
                continue;
            }
            let cap_eff = if self.step <= shock.duration && self.firms[firm].shock_cause.is_some() {
                (self.firms[firm].capacity * (MONEY_SCALE as i64 - self.severity_ppm)
                    / MONEY_SCALE as i64)
                    .max(0)
            } else {
                self.firms[firm].capacity
            };
            let state = &self.firms[firm];
            let input_cap = state.input_inventory[0].min(state.input_inventory[1]);
            let inventory_headroom = (state.capacity * 2 - state.output_inventory).max(0);
            let produced = cap_eff
                .min(input_cap * state.input_yield)
                .min(inventory_headroom);
            if produced > 0 {
                let consumed = (produced + state.input_yield - 1) / state.input_yield;
                self.firms[firm].input_inventory[0] -= consumed;
                self.firms[firm].input_inventory[1] -= consumed;
                self.firms[firm].output_inventory += produced;
                self.totals.production += times(self.firms[firm].price, produced);
            }
        }

        // Bilateral supply orders & shipments
        for (link_idx, link) in self.opening.links.iter().enumerate() {
            if self.firms[link.buyer].status == Status::Insolvent {
                continue;
            }
            let buyer = &self.firms[link.buyer];
            let desired =
                (link.desired * 4 - buyer.input_inventory[link.input]).clamp(0, link.desired);
            if desired == 0 {
                continue;
            }
            let desired_val = times(link.price, desired);
            let supplier = &self.firms[link.supplier];
            let cause_base = supplier
                .shock_cause
                .or(supplier.stress_cause)
                .or(buyer.stress_cause);
            let supplier_bank = &self.banks[supplier.bank];
            let customer_pays_cash = self.mode == MesoMode::CashOnly
                || (matches!(supplier_bank.status, Status::Distressed | Status::Resolved)
                    && buyer.payables > buyer.cash);
            let order_evt = self.event(
                EventType::OrderPlaced,
                Route::Supply(link_idx),
                desired_val,
                cause_base,
                None,
                &[],
            );
            let avail_goods = self.firms[link.supplier].output_inventory.max(0);
            let mut ship_qty = desired.min(avail_goods);
            let potential_shipment = ship_qty;
            if customer_pays_cash {
                let max_affordable =
                    (self.firms[link.buyer].cash.max_zero().raw() / link.price.raw().max(1)) as i64;
                ship_qty = ship_qty.min(max_affordable);
            }
            if self.mode != MesoMode::CashOnly {
                self.totals.eligible_trade_credit += times(link.price, potential_shipment);
                self.totals.frozen_trade_credit += times(link.price, potential_shipment - ship_qty);
            }
            if ship_qty < desired {
                let short_val = times(link.price, desired - ship_qty);
                self.totals.unfilled_orders += short_val;
                let short_evt = self.event(
                    EventType::ShipmentShortfall,
                    Route::Supply(link_idx),
                    short_val,
                    Some(order_evt),
                    None,
                    &[],
                );
                self.firms[link.buyer].stress_cause.get_or_insert(short_evt);
            }
            if ship_qty > 0 {
                let ship_val = times(link.price, ship_qty);
                self.firms[link.supplier].output_inventory -= ship_qty;
                self.firms[link.buyer].input_inventory[link.input] += ship_qty;
                self.shipment_values[link_idx] += ship_val;
                self.total_shipments[link_idx] += ship_val;
                let ship_evt = self.event(
                    EventType::ShipmentDelivered,
                    Route::Supply(link_idx),
                    ship_val,
                    Some(order_evt),
                    None,
                    &[],
                );
                if customer_pays_cash {
                    let p =
                        self.transfer_postings(link.buyer, link.supplier, ship_val, Some(ship_evt));
                    self.event(
                        EventType::CashSettled,
                        Route::Supply(link_idx),
                        ship_val,
                        Some(ship_evt),
                        None,
                        &p,
                    );
                } else {
                    let inv_id = self.next_invoice;
                    self.next_invoice += 1;
                    let inv_evt = self.event(
                        EventType::InvoiceCreated,
                        Route::Trade(link_idx),
                        ship_val,
                        Some(ship_evt),
                        Some(inv_id),
                        &[
                            Posting(link.supplier, Account::Receivables, ship_val),
                            Posting(link.buyer, Account::Payables, ship_val),
                        ],
                    );
                    self.invoices.push(Invoice {
                        id: inv_id,
                        link: link_idx,
                        outstanding: ship_val,
                        due: self.step + 2,
                        provision: Money::ZERO,
                        cause: inv_evt,
                        overdue_cause: None,
                    });
                }
            }
        }

        self.household_market();
        self.clear_interbank();

        // Repay emergency loans from excess liquidity
        if self.mode == MesoMode::EmergencyCredit {
            for firm in 0..FIRM_COUNT {
                if self.firms[firm].emergency_debt > Money::ZERO
                    && self.firms[firm].cash > units(12)
                {
                    let repay =
                        (self.firms[firm].cash - units(12)).min(self.firms[firm].emergency_debt);
                    if repay > Money::ZERO {
                        let bank_idx = self.firms[firm].bank;
                        let bank = FIRST_BANK + bank_idx;
                        let parent = self.firms[firm].emergency_cause;
                        self.event(
                            EventType::EmergencyLoanRepaid,
                            Route::Bank(firm),
                            repay,
                            parent,
                            None,
                            &[
                                Posting(firm, Account::Cash, -repay),
                                Posting(firm, Account::BankDebt, -repay),
                                Posting(bank, Account::Deposits, -repay),
                                Posting(bank, Account::LoanAssets, -repay),
                            ],
                        );
                        self.firms[firm].emergency_debt -= repay;
                        self.banks[bank_idx].emergency_outstanding -= repay;
                    }
                }
            }
        }

        self.update_statuses();
    }

    fn summary(&self) -> Comparison {
        let trade_out: Money = self
            .invoices
            .iter()
            .fold(Money::ZERO, |acc, inv| acc + inv.outstanding);
        let overdue: Money = self
            .invoices
            .iter()
            .filter(|inv| inv.overdue_cause.is_some())
            .fold(Money::ZERO, |acc, inv| acc + inv.outstanding);
        let bank_losses: Money = self
            .banks
            .iter()
            .fold(Money::ZERO, |acc, b| acc + b.allowance);
        let net = self.net_financial_assets();
        Comparison {
            mode: self.mode,
            production: Exact(self.totals.production),
            unfilled_orders: Exact(self.totals.unfilled_orders),
            trade_credit_outstanding: Exact(trade_out),
            overdue: Exact(overdue),
            defaults: Exact(self.totals.defaults),
            bank_losses: Exact(bank_losses + self.totals.realized_losses),
            emergency_credit: Exact(self.totals.emergency_credit),
            illiquid_firms: self
                .firms
                .iter()
                .filter(|f| f.status == Status::Illiquid)
                .count(),
            insolvent_firms: self
                .firms
                .iter()
                .filter(|f| f.status == Status::Insolvent)
                .count(),
            distressed_banks: self
                .banks
                .iter()
                .filter(|b| b.status == Status::Distressed)
                .count(),
            resolved_banks: self
                .banks
                .iter()
                .filter(|b| b.status == Status::Resolved)
                .count(),
            conservation: Conservation {
                scale: MONEY_SCALE,
                initial_net_financial_assets: Exact(self.initial_net),
                final_net_financial_assets: Exact(net),
                balanced: net == self.initial_net,
            },
        }
    }
}

pub(crate) fn replay_macro_stress(
    world: &WorldState,
    reference_output: &[f64; NUM_SECTORS],
    config: MesoFeedbackConfig,
) -> Result<MesoStress, LedgerError> {
    let mut context = MesoContext::from(world);
    let liquidity = std::array::from_fn(|s| {
        (1.0 - 2.5 * world.finance.sector_efp[s]).clamp(0.30, 1.0)
    });
    let throughput = std::array::from_fn(|s| {
        (world.outputs[s] / reference_output[s]).clamp(0.35, 1.3)
    });
    context.macro_conditions = Some((liquidity, throughput));
    let opening = OpeningEconomy::from_seed(world.world_seed, Some(&context));
    let request = MesoRequest {
        seed: world.world_seed,
        shock_supplier_id: None,
        shock_region: None,
        shock_sector: None,
        shock_severity: if world.active_shock == ExogenousShock::None {
            0.0
        } else {
            config.shock_severity
        },
        mode: MesoMode::TradeCredit,
        steps: config.replay_steps,
        compare_all_modes: false,
        use_world_context: true,
    };
    let shock = opening.shock(&request, Some(&context))
        .map_err(LedgerError::MesoFeedback)?;
    let mut replay = Replay::new(&opening, &shock, request.mode, false, &[]);
    for step in 1..=request.steps {
        replay.step = step;
        replay.run_step(&shock);
        let net = replay.net_financial_assets().raw();
        if net != 0 {
            return Err(LedgerError::BalanceSheetViolation { net_raw: net });
        }
    }
    let impaired_capital: f64 = replay.banks.iter()
        .map(|b| (b.opening_capital - b.capital).max_zero().to_f64())
        .sum();
    let opening_capital: f64 = replay.banks.iter()
        .map(|b| b.opening_capital.to_f64())
        .sum();
    let insolvent = replay.firms.iter().filter(|f| f.status == Status::Insolvent).count();
    Ok(MesoStress {
        measured_tick: world.tick,
        firm_default_rate: insolvent as f64 / FIRM_COUNT as f64,
        trade_credit_freeze: (replay.totals.frozen_trade_credit.to_f64()
            / replay.totals.eligible_trade_credit.to_f64().max(1e-6)).clamp(0.0, 1.0),
        bank_impairment_share: (impaired_capital / opening_capital.max(1e-6)).clamp(0.0, 1.0),
    })
}

pub fn run_meso_experiment(request: &MesoRequest) -> Result<MesoResult, String> {
    run_meso_experiment_with_context(request, None, |_| true)
}

pub fn run_meso_experiment_with_context(
    request: &MesoRequest,
    context: Option<&MesoContext>,
    mut progress: impl FnMut(MesoProgress) -> bool,
) -> Result<MesoResult, String> {
    if request.steps == 0 || request.steps > MAX_STEPS {
        return Err(format!("steps must be between 1 and {MAX_STEPS}"));
    }
    let mut advance = |mode, tick, phase| {
        progress(MesoProgress {
            mode,
            tick,
            ticks: request.steps,
            phase,
            firms: FIRM_COUNT,
            households: HOUSEHOLD_COUNT,
            banks: BANK_COUNT,
        })
        .then_some(())
        .ok_or_else(|| "Meso clearing cancelled".to_owned())
    };
    let seed = context.map_or(request.seed, |world| world.seed);
    advance(request.mode, 0, "opening")?;
    let opening = OpeningEconomy::from_seed(seed, context);
    let shock = opening.shock(request, context)?;
    let focus = opening.focus(&shock);

    let mut primary = Replay::new(&opening, &shock, request.mode, true, &focus);
    primary.record_snapshot(true)?;
    for step in 1..=request.steps {
        primary.step = step;
        primary.run_step(&shock);
        primary.record_snapshot(step == request.steps)?;
        advance(request.mode, step, "clearing")?;
    }

    let mut comparison = Vec::new();
    if request.compare_all_modes {
        for mode in MesoMode::ALL {
            if mode == request.mode {
                comparison.push(primary.summary());
            } else {
                let mut other = Replay::new(&opening, &shock, mode, false, &focus);
                for step in 1..=request.steps {
                    other.step = step;
                    other.run_step(&shock);
                    other.record_snapshot(false)?;
                    advance(mode, step, "comparison")?;
                }
                comparison.push(other.summary());
            }
        }
    } else {
        comparison.push(primary.summary());
    }

    let final_net = primary.net_financial_assets();
    let mut edges: Vec<_> = primary
        .total_shipments
        .iter()
        .enumerate()
        .filter(|(_, val)| **val > Money::ZERO)
        .map(|(idx, val)| primary.edge(Route::Supply(idx), Layer::Supply, *val))
        .collect();
    edges.extend(
        primary
            .current_edges()
            .into_iter()
            .filter(|edge| edge.layer != Layer::Supply),
    );
    let nodes = opening.nodes.clone();
    let trace = TraceSummary {
        total_events: primary.event_count,
        recorded_events: primary.events.len(),
        focus_firms: focus.iter().filter(|&&focused| focused).count(),
    };
    advance(request.mode, request.steps, "complete")?;

    Ok(MesoResult {
        seed,
        mode: request.mode,
        steps: request.steps,
        shock,
        nodes,
        edges,
        events: primary.events,
        snapshots: primary.snapshots,
        comparison,
        conservation: Conservation {
            scale: MONEY_SCALE,
            initial_net_financial_assets: Exact(primary.initial_net),
            final_net_financial_assets: Exact(final_net),
            balanced: final_net == primary.initial_net,
        },
        trace,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meso_modes_preserve_exact_i128_conservation_and_trace_causes() {
        let res = run_meso_experiment(&MesoRequest {
            seed: 42,
            shock_supplier_id: None,
            shock_region: None,
            shock_sector: None,
            shock_severity: 0.75,
            mode: MesoMode::TradeCredit,
            steps: 18,
            compare_all_modes: true,
            use_world_context: false,
        })
        .expect("meso experiment");
        assert!(res.conservation.balanced);
        assert_eq!(
            res.conservation.final_net_financial_assets,
            Exact(Money::ZERO)
        );
        assert_eq!(
            res.nodes.iter().filter(|node| node.kind == "firm").count(),
            FIRM_COUNT
        );
        assert_eq!(
            res.nodes
                .iter()
                .filter(|node| node.kind == "household")
                .count(),
            HOUSEHOLD_COUNT
        );
        assert_eq!(
            res.nodes.iter().filter(|node| node.kind == "bank").count(),
            BANK_COUNT
        );
        assert_eq!(
            res.conservation.final_net_financial_assets,
            res.conservation.initial_net_financial_assets
        );
        assert_eq!(res.comparison.len(), 3);
        assert!(res.comparison.iter().all(|c| c.conservation.balanced));
        assert!(res.snapshots.iter().all(|s| s.conservation.balanced));
        assert!(!res.events.is_empty());
        assert!(
            res.events
                .iter()
                .any(|event| event.kind == EventType::SupplierDisrupted)
        );
        assert!(
            res.events
                .iter()
                .any(|event| event.kind == EventType::InterbankSettled)
        );
        let ids: std::collections::HashSet<_> = res.events.iter().map(|event| &event.id).collect();
        assert!(res.events.iter().all(|event| {
            ids.contains(&event.root_cause_event_id)
                && event
                    .parent_event_id
                    .as_ref()
                    .is_none_or(|parent| ids.contains(parent))
        }));
    }
}
