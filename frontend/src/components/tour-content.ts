import type { Workbench } from '../lib/store'

export type TourChapter = {
  id: string
  title: string
  summary: string
  principles: readonly { title: string; body: string }[]
  formula?: string
  sources: readonly { path: string; note: string }[]
  targets: readonly { tab: Workbench; label: string }[]
}

export const TOUR_CHAPTERS: readonly TourChapter[] = [
  {
    id: 'purpose',
    title: '设计目标：双重基准',
    summary: 'SocioSim 同时是大模型跨期治理的评测场，也是计划、市场与算法配置在同一物理和信息条件下的对照实验台。',
    principles: [
      {
        title: '无体制开关',
        body: '不写 if regime == …，治理方式由 30 维连续政策原语 PolicyPrimitives 平滑表达。价格管制权重、配给、救助、税率、利率、分配份额、集中度、审计等都是连续量。',
      },
      {
        title: '同底层公平对照',
        body: '市场基准、OGAS 线性规划、职工参与方案与大模型决策者共用同一引擎、同一种子、同一冲击。差异只能来自决策本身。',
      },
      {
        title: '可复现优先',
        body: 'ChaCha8 确定性随机流按世界种子和月份派生。同版本、同输入、同种子会逐位复现同一轨迹，所以结果可审计、可回放。',
      },
    ],
    sources: [
      { path: 'crates/sim-core/src/policy.rs', note: 'PolicyPrimitives 与 InstitutionalRules' },
      { path: 'crates/sim-core/src/engine.rs', note: '月度主循环' },
    ],
    targets: [
      { tab: 'cockpit', label: '打开政经指挥' },
    ],
  },
  {
    id: 'axioms',
    title: '公理闭合：i128 存量流量一致账本',
    summary: '每笔交易在金融资产和负债两边同时记账。世界推进前，Rust 固定点账本逐项核对余额。',
    principles: [
      {
        title: '定点货币',
        body: 'Money(i128)，1 单位 = 1,000,000 微单位，全程不用浮点记账，避免舍入漂移。',
      },
      {
        title: '复式 SFC',
        body: '沿用 Godley–Lavoie 部门资产负债表，每笔支付同时记入一方资产和另一方负债。家庭、企业、银行、政府、央行与国外部门的净金融资产之和恒为零。',
      },
      {
        title: '每月硬断言',
        body: '结算后核对净金融资产、存款恒等式与交易流量平衡。任一不为零即报错中止，不允许“差不多平衡”。',
      },
    ],
    formula: 'Σ 部门净金融资产 ≡ 0_i128　·　ΔM1 = Σ 跨边界存款净流',
    sources: [
      { path: 'crates/sim-core/src/fixed.rs', note: '定点 Money(i128) 与微单位运算' },
      { path: 'crates/sim-core/src/sfc.rs', note: '复式 SFC 账本与三项硬断言' },
    ],
    targets: [
      { tab: 'cockpit', label: '打开国家账本' },
    ],
  },
  {
    id: 'production',
    title: '生产与价值：12 部门 KLEMS 投入产出',
    summary: '十二个行业通过中间投入矩阵相互咬合，垂直整合劳动价值与货币表达（MELT）将物理生产和市场定价放到同一尺度下比较。',
    principles: [
      {
        title: '投入产出矩阵',
        body: '12 个行业按 OECD 口径校准直接消耗系数 A，产出需要上游原料实际交付，缺货沿供应链传导。',
      },
      {
        title: '两大部类',
        body: '行业分为生产资料（第 I 部类）和消费资料（第 II 部类），再生产比例失衡作为诊断指标输出。',
      },
      {
        title: '劳动价值与 MELT',
        body: '用 v = l(I − A)⁻¹ 计算垂直整合劳动价值，经货币劳动时间表示（MELT）换算成与市场价格同单位的量。由此可直接比较价格对价值的偏离、一般利润率和工资份额。',
      },
    ],
    formula: 'v = l · (I − A)⁻¹　·　r = S / (C + V)',
    sources: [
      { path: 'crates/sim-core/src/sectors.rs', note: '12 部门 KLEMS 投入产出矩阵' },
      { path: 'crates/sim-core/src/marxian.rs', note: '两大部类与劳动价值指标' },
      { path: 'crates/sim-core/src/calibration.rs', note: '中美 IO/资金流量校准基座' },
    ],
    targets: [
      { tab: 'spatial', label: '打开投入关系与消融' },
      { tab: 'terminal', label: '打开价格与价值对照' },
    ],
  },
  {
    id: 'closures',
    title: '结构闭合与学派：可切换但不夸大',
    summary: '不同经济学流派的核心分歧体现在工资、价格、信用与预算约束方程上，系统允许在同个世界内显式切换并明确声明理论边界。',
    principles: [
      {
        title: '世界公理 WorldPhysics',
        body: '工资形成、价格形成、信用供给、银行处置、技术演进、预算约束各有若干规则，可组合成不同闭合；其中冲突组合会被校验拒绝。',
      },
      {
        title: '四组经济方程',
        body: '后凯恩斯 SFC、政治经济学、新古典灵活价格、行为金融异质预期。只替换工资、价格、信用、技术方程，财政、货币、资产负债表和世界时间继承当前世界。',
      },
      {
        title: '标签诚实',
        body: '每个套件都写明 claims 与 not_claimed，学派映射按 L1 可运行配置、L2 局部机制、L3 未实现区分，不把参数名当成理论覆盖。默认套件为 reality_policy_candidate。',
      },
    ],
    sources: [
      { path: 'crates/sim-core/src/physics.rs', note: 'WorldPhysics 与四组经济方程' },
      { path: 'crates/sim-core/src/preset_suite.rs', note: '9 个具名制度套件与 claims 边界' },
      { path: 'docs/schools-mapping.md', note: 'L1 / L2 / L3 学派证据映射表' },
    ],
    targets: [
      { tab: 'chaos', label: '打开世界公理' },
    ],
  },
  {
    id: 'macro',
    title: '宏观口径与名义层',
    summary: 'SNA 从名义增加值和实际产出的变化刻画增长。用鼠标滚轮缩放 BH98-EQI 季度 K 线，移动十字光标读取行情和月度指标。',
    principles: [
      {
        title: 'SNA 口径',
        body: '名义 GDP = 总产出 − 中间消耗。实际 GDP 按基期价格双平减，CPI 用固定家庭消费篮子。',
      },
      {
        title: '名义锚',
        body: '可选内生信用、通胀目标、货币总量规则或价格水平目标。现实套件把年化 2% 的价格路径锚定为月度预期，并传到工资和成本加成报价。',
      },
      {
        title: '资产价格',
        body: 'Brock–Hommes 异质预期中，基本面派与趋势派按历史预测误差竞争份额，由净订单推动指数，Tobin’s Q 反馈投资。用鼠标滚轮缩放季度 K 线可比较指数与估值。',
      },
    ],
    sources: [
      { path: 'crates/sim-core/src/engine.rs', note: 'SNA 核算、双平减与名义锚' },
      { path: 'crates/sim-core/src/finance.rs', note: 'Brock–Hommes 定价与 Tobin’s Q' },
    ],
    targets: [
      { tab: 'terminal', label: '打开宏观行情' },
    ],
  },
  {
    id: 'labor-credit',
    title: '就业、信贷与资本结算',
    summary: '劳动力市场搜寻匹配、银行营运授信约束与固定资本实物交割共同决定真实产出和投资形成，杜绝虚增资本与无资金需求。',
    principles: [
      {
        title: '搜寻匹配',
        body: '离职与空缺经有界匹配函数形成招聘。企业按订单、现金缓冲与信贷决定排班、冻结、裁撤、召回与新聘，留任工时与市场招聘分开核算。',
      },
      {
        title: '信贷即约束',
        body: '工资营运贷款按批次记录期限，逾期核销及时入账。岗位发布受期初现金与可用授信约束，融资缺口直接表现为少招人和少生产。',
      },
      {
        title: '资本按实付结算',
        body: '固定资本订单要经过真实交割和付款才形成资本存量，可由定期贷款融资，不以库存代理虚增投资。',
      },
    ],
    sources: [
      { path: 'crates/sim-core/src/labor.rs', note: 'DMP 搜寻匹配与空缺结转' },
      { path: 'crates/sim-core/src/labor/firms.rs', note: '企业工时、召回与裁撤规则' },
      { path: 'crates/sim-core/src/working_credit.rs', note: '工资营运贷款批次与核销' },
      { path: 'crates/sim-core/src/capital.rs', note: '固定资本交割与定期贷款结算' },
    ],
    targets: [
      { tab: 'cockpit', label: '打开信贷与账本' },
    ],
  },
  {
    id: 'spatial',
    title: '空间物流与中观传染',
    summary: '五区之间的运输走廊限制实物交付。中观传染实验用万级企业节点追查供货中断、发票逾期与银行减值。',
    principles: [
      {
        title: '五区走廊',
        body: '区域节点与运输走廊构成图网络，走廊运力限制实物交付，负荷率推高运费和瓶颈。',
      },
      {
        title: '万级主体',
        body: '中观实验用 2,500 家企业、7,500 户家庭和 15 家银行，追踪订单、交付、应收账款、商业信用、同业清算与破产。',
      },
      {
        title: '因果可追溯',
        body: '每次逾期与银行减值都能回溯到最初的供货中断，并保持 i128 精确守恒。',
      },
    ],
    sources: [
      { path: 'crates/sim-core/src/spatial.rs', note: '五区拓扑网络与运力约束' },
      { path: 'crates/sim-core/src/meso.rs', note: '2,500 企业双边供应链与银行清算' },
    ],
    targets: [
      { tab: 'spatial', label: '打开空间与消融' },
      { tab: 'contagion', label: '打开中观传染' },
    ],
  },
  {
    id: 'fog',
    title: '信息迷雾与政策时滞',
    summary: '治理者面对的不是上帝视角，而是带有汇报失真、滞后取证和实施摩擦的不完全可观测世界。',
    principles: [
      {
        title: '编译期隔离',
        body: 'PomdpEnvironment 私有封装引擎，外部决策者只能看到公共报表，看不到隐藏弹性、产能或冲击种子。',
      },
      {
        title: '策略性谎报',
        body: '报表含观测噪声、Weitzman 棘轮式低报与滞后取证缺口。电力、货运遥测与舆情弱信号可交叉印证，审计与遥测投入可以降低偏差，但要付出真实资源。',
      },
      {
        title: '政策时滞',
        body: '政策分货币流动性、财政税收转移、公共投资、制度改革四个通道，各有宣布、起效和满效时滞，可信度加权的公告效应会提前影响预期。剧烈改制还要承担调整成本。',
      },
    ],
    sources: [
      { path: 'crates/sim-pomdp/src/lib.rs', note: 'POMDP 观测隔离与棘轮失真' },
      { path: 'crates/sim-core/src/policy_lag.rs', note: '四通道政策时滞与公告信号' },
      { path: 'crates/sim-core/src/politics.rs', note: '政策可信度、怨恨与执行衰减' },
    ],
    targets: [
      { tab: 'arena', label: '打开竞技与回溯' },
    ],
  },
  {
    id: 'governance',
    title: 'AI 治理与反事实对照',
    summary: '已配置的 AI 模型根据可见的经济观测调用政策与审计工具。可将模型治理轨迹与 HiGHS OGAS、市场基准的隔离推演并排比较，也能直接测算孪生脉冲响应。',
    principles: [
      {
        title: '工具调用',
        body: '模型读取 POMDP 观测，只能通过 JSON Schema 校验过的工具调用提出政策、审计、试点或备忘录。非法输出会被拒绝并重试，不会直接改写世界。',
      },
      {
        title: '隔离对照',
        body: '三方竞技从同一世界分叉出市场基准、OGAS 与职工参与三条路径，在相同起点注入相同冲击。结果冻结开局上下文，并按蛛网过调、轻信、古德哈特和制度错配等失效模式诊断。',
      },
      {
        title: '脉冲响应',
        body: 'IRF 基准把当前世界复制为基线和反事实两个孪生世界，共享随机流，只施加一次临时冲击，输出乘数、弹性与合理性检查。',
      },
    ],
    sources: [
      { path: 'crates/sim-ai/src/lib.rs', note: '三方竞技与失效模式诊断' },
      { path: 'crates/sim-ai/src/openai_compatible.rs', note: 'OpenAI 兼容接口与工具重试' },
      { path: 'crates/sim-core/src/irf.rs', note: '孪生世界脉冲响应与乘数计算' },
      { path: 'crates/sim-web/src/streaming.rs', note: 'SSE 流式接管与对照推演路由' },
    ],
    targets: [
      { tab: 'arena', label: '打开竞技与回溯' },
    ],
  },
  {
    id: 'limits',
    title: '可证伪与边界',
    summary: '所有实证检验严格区分样本内、回归窗口与预登记留出期，明确记录未通过项与模型当前不声称的结论。',
    principles: [
      {
        title: '先登记再拟合',
        body: '模拟矩匹配预先冻结矩、权重、拟合期 1990–2009 与留出期 2010–2019。未通过 4 倍标准误判据就如实记为失败，不悄悄调参。',
      },
      {
        title: '历史回放只用于回归',
        body: '2008 金融危机和 2020–2022 窗口已在开发中看过。新的样本外检验要登记未使用的事件和判定规则，冻结版本后再跑。',
      },
      {
        title: '明确不声称',
        body: '参数尚未结构识别，各学派标签不代表完整理论。结论定位为“机制比较实验”，不是“水平预测”。',
      },
    ],
    sources: [
      { path: 'docs/calibration-protocol.md', note: 'SMM 预登记矩匹配协议' },
      { path: 'docs/calibration-report.md', note: '实证矩校准报告与未通过项' },
      { path: 'docs/simulation-gap-analysis.md', note: '机制实验室与预测边界分析' },
      { path: 'analysis/MANIFEST.md', note: '历史实验输入与可复现哈希清单' },
    ],
    targets: [],
  },
]
