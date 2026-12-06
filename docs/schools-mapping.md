# 学派与方法映射

## 阅读规则

仓库没有一份规范化的“十二学派”清单，也没有现成 L1/L2/L3 定义。为避免把产品标签当成理论覆盖，本表自行采用以下证据等级：

- **L1：可运行配置。** 当前 `PhysicsPreset` 或 `PresetSuite` 可以实例化。L1 只说明代码中存在该组合，不表示完整代表一个学派。
- **L2：局部方法/机制。** 存在可辨认的规则或机制，但缺少形成完整学派模型所需的闭合、行为基础或制度结构。
- **L3：理论主张未实现。** 该学派常见的核心机制在当前代码中没有相应闭合；相近名称、参数或通道不构成实现证据。

用户可以在当前世界切换四组经济方程。下面十二张历史映射卡记录传统和实现的关系，第六个具名套件 `reality_anchored` 的当前版本与历史记录另见[套件设计 §14](preset-suite-design.md#14-reality_anchored-正式套件)。

## 切换结构、治理和政策

| 入口 | 设置 | 作用 |
|---|---|---|
| `POST /api/physics/school` | `post_keynesian_sfc`、`marxian_distribution`、`flexible_price_neoclassical`、`heterogeneous_expectations` | 切换工资、价格、信贷、技术方程以及对应的替代、调价、劳动价值和预期参数。财政与货币工具、治理规则、资产负债表和世界时间由现有世界继承。 |
| `POST /api/institutions` | `{"institutions":{"collective_rent_sharing":0.4}}` | 设置企业现金分配时的劳动者议价制度，范围为 0 至 1。 |
| `POST /api/anchor` | `market`、`keynesian`、`ogas`、`angang` | 只更新下一期政策草案。快照根据草案识别当前参考锚点，手工混合配置可显示为自定义。 |

四组结构依次选用成本加成与黏性工资、劳动价值参考与后备军工资、灵活工资价格与准备金约束、基于预测绩效的市场预期。后两组借用相关文献的局部机制。新古典对照仍由现有引擎决定产出；异质预期文献研究资产价格，引擎将该信号扩展到了部门报价。当前正式现实套件的价格、工资与信用组合归入后凯恩斯 SFC。调整财政、治理或通胀目标后仍可归入同一经济流派。[Godley 与 Lavoie 原始论文](https://www.levyinstitute.org/publications/kaleckian-models-of-growth-in-a-stock-flow-monetary-framework/) · [Brock 与 Hommes 原始论文](https://www.sciencedirect.com/science/article/pii/S0165188998000116)

新建默认世界从现实套件开始。在已有世界中，`/api/reset` 省略套件时沿用当前经济结构、制度与政策，只重建初始状态。显式提供 `suite` 可重放历史联合套件。`/api/physics/preset` 与 `/api/physics/suite` 继续接受历史完整配置。历史硬配给与市场出清不相容时，学派切换会退回错误，当前世界设置继续生效。

三方竞技场从启动时的世界与政策草案复制出三条路径。基准沿用草案，OGAS 每期求解政策，职工参与方案覆盖分配、职工治理和遥测工具。省略竞技场冲击会沿用现有冲击剩余期数；显式场景在共同起点之后的相同期注入。结果中的 `context` 保存起始月份、种子、经济结构与有效冲击期间，只读比较不会推进实时世界。历史独立播种基准仍从第零期开始。

## 十二张卡

| # | 学派/方法 | 级别与现有入口 | 已有实现能支持的说法 | 不能据此声称 |
|---:|---|---|---|---|
| 1 | **SFC / 需求驱动混合基线** | L1：`PhysicsPreset::Legacy`、`PresetSuite::sfc_baseline`（同一组合） | 账本按部门核算并保持金融资产负债平衡；内生存款信贷、需求决定产出、Phillips 型工资。可与 Godley–Lavoie 的部门资产负债表和流量—存量一致方法作理论参照。[原始著作](https://doi.org/10.1057/9780230626546) | 不是一个单一“后凯恩斯主义模型”；没有自动推出特定货币理论、成本加成定价或古典出清。基线共享大部分机制，不能与 Legacy 当成两个独立学派样本。Godley–Lavoie 参照并不意味着本项目完整复现其模型。 |
| 2 | **凯恩斯式需求协调** | L1：`PhysicsPreset::KeynesianSfc` | 粘性工资、成本加成价格、内生创新技术、软预算/货币后盾和较高投入替代弹性构成显式需求协调组合；可与 SFC 基线逐项比较。 | 不含完整 IS-LM/新凯恩斯 DSGE 识别、理性预期均衡或一般化财政乘数定理。成本加成是当前价格闭合，不代表所有凯恩斯理论。 |
| 3 | **政治经济学** | L1：`PhysicsPreset::Marxian`（wire id 保持 `marxian`；显示名“政治经济学 · 就业与分配”） | 工资制度为 `MarxianReserveArmy`（按正常后备军规模归一化的 Goodwin–Desai 议价曲线与通胀指数化），价格分支使用垂直整合劳动价值并以总产出口径 MELT（Shaikh/Foley 直接价格 $p_s^* = \mathrm{MELT}_{\text{gross}}\,v_s$，权重 0.65）锚定；投资按重置成本计算实体利润率并提高利润敏感度（0.060），辅以产业后备军滞后诱导的任务恢复（`task_reinstatement_feedback = 0.020`）；银行破产处置有传染，部门价值偏离、一般利润率与工资份额可作为输出诊断。[Goodwin 1967](https://www.icts.res.in/sites/default/files/Goodwin_growth_cycle_1967.pdf) · [Foley 1982](https://doi.org/10.1177/048661348201400204) · [Shaikh 1998/2016](https://doi.org/10.1093/acprof:oso/9780199390632.001.0001) · [Foley & Michl 1999](https://www.hup.harvard.edu/books/9780674363700) | 不自动实现劳动者阶级、资本家决策、阶级冲突与积累危机的完整理论。劳动价值价格分支带权重并与超额需求调价并用，不是所有价格都按纯劳动价值结算；`MarxianReserveArmy` 与 `task_reinstatement_feedback` 仍嵌入现有月度模拟引擎的闭合中，不等同于连续时间 Goodwin 常微分方程或完整 Kennedy/Acemoglu–Restrepo 内生研发模型。 |
| 4 | **DSGE / RBC 比较原型** | L1：`PhysicsPreset::Dsge` | 具有市场出清工资、Flexible Walrasian 价格、外生 TFP、硬预算、准备金约束等可比较规则。可作为“更灵活价格/硬约束”的工程对照。 | 名称 `Dsge` 不证明存在代表性家庭/企业的优化问题、理性预期、显式随机技术冲击、均衡求解或 RBC 参数化；不能称为已估计的 DSGE/RBC。 |
| 5 | **奥地利周期/异质预期原型** | L1：`PhysicsPreset::Austrian` | 有储备约束信贷、破产传染和 Brock–Hommes 型股票价格预期权重；`brock_hommes_beta` 调整基于历史盈利表现的预测者份额反应。Brock–Hommes 的原文研究异质预测规则和资产价格动力学。[原文](https://doi.org/10.1016/S0165-1889(98)00011-6) | 这不是 Hayek/Mises 资本结构理论的完整实现：没有按生产阶段的异质资本品、跨期生产结构与货币利率扭曲形成的完整机制。Brock–Hommes 价格分支不等于奥地利理论；异质预期不能替代奥地利资本理论。 |
| 6 | **OGAS / 国家信贷配额与管制价格** | L1：`PhysicsPreset::Ogas` | `StateQuotaPriority` 信贷额度、`Administered` 价格、硬配给和软预算货币后盾使国家配额成为可运行机制。 | 不含完整中央计划算法、投入产出计划求解、信息聚合或计算社会主义机制；行政价格也不等同于真实计划经济。 |
| 7 | **国家主导发展型政策套件** | L1：`PresetSuite::state_led_developmental` | 在 Legacy/Ogas 相近闭合上组合定向信贷配额、部门行政价、公共投资份额、集中度和软预算。`claims` 与 `not_claimed` 在套件定义中给出了边界。 | 它不是额外的 `PhysicsPreset`，也不是独立发展经济学理论。现有实测有严重长程债务健康限制；不能声称该套件普遍实现可持续发展或健康杠杆。 |
| 8 | **社会民主制度组合** | L1：`PresetSuite::social_democratic` | 税收/转移、公共投资、工资指数化与救助等政策向量可以组合比较。另有独立于学派 preset 的共同议价分红旋钮 `collective_rent_sharing`，可与任一制度配置搭配；它默认关闭。 | 不能声称劳动供给弹性、劳动者共同决定投资或完整福利国家；`workplace_democracy` 不进入投资选择函数。分红旋钮不代表现有社会民主套件默认已经启用集体议价。 |
| 9 | **工人合作型企业分配** | L1：`PresetSuite::worker_cooperative` | 较高 `share_labor`、高 workplace-democracy 强度、硬预算及低加成组合，可作为分配/治理原语实验。 | 企业投资不由劳动者控制；政策中的 `share_state` 余额进入国家账户，不能同时讲成合作基金；治理指数也不是企业内部投票/控制权模型。 |
| 10 | **市场自由 / Walrasian 价格对照** | L1：`PresetSuite::market_liberal`；L3：完整古典/竞争均衡主张 | 市场出清工资与 Walrasian 价格分支、硬预算、低救助及准备金约束形成“少救助、灵活价格”对照。套件明确不宣称古典学派代表或可贷资金利率出清。 | 不能声称完整古典一般均衡、Say 定律、商品本位或市场利率出清；价格/工资的局部规则不替代全系统个体优化与市场清算。 |
| 11 | **博弈论与适应性预期方法** | L2：Brock–Hommes 风格的资产价格预测者选择；不是独立 preset | 资产定价用 chartist/fundamentalist 过去表现差异计算份额，份额随适应性权重变化；适合称为异质预测/适应性市场方法的一部分。 | 这不是完整博弈论模型：没有多阶段策略集合、收益矩阵、纳什/子博弈均衡，也没有部门企业间的战略产量或政策博弈。项目的 `brock_hommes_beta` 只在对应价格分支起作用。 |
| 12 | **演化创新与任务再配置** | L2：`TechRegime::SchumpeterianEndogenous` 及 Legacy 的任务恢复参数 | 内生技术更新和显式的劳动节约/任务恢复通道能用于研究技术变化对生产率与就业方向的条件效应。任务替代与新任务恢复的互相抵消是 Acemoglu–Restrepo 框架的核心洞见之一。[论文，JEP 33(2), 3–30](https://doi.org/10.1257/jep.33.2.3) | 当前规则不是企业进入/退出、研发选择、专利竞赛或行业创新扩散模型；一个零默认劳动需求反馈不能称为通用“技术创造就业”。文献框架不能替代模型验证。 |

## 横向制度维度：发展部门与结构转型

12 个生产部门、投入产出关系、替代弹性、部门信贷配额、行政定价、公共投资和部门劳动/资本生产率是**横向机制**，会与不同制度指纹组合。`state_led_developmental` 是其中一个政策组合，不应把“发展部门”拆成第二个发展学派卡，也不应因为存在多个部门就声称已实现结构转型理论。要作结构转型主张，还需要明确行业迁移、部门需求/生产率差异、就业转移与政策目标，并检验它们是否在当前模型中构成可识别的机制。

## 三条闭合轴的含义与学派边界

- **利率闭合**：`PolicyExogenous` 是默认外生政策率；`LoanableFundsClearing` 用被观察到的贷款需求与银行 `credit_capacity` 供给代理，经 `interest_clearing_sensitivity` 调整并限制名义利率。默认敏感度为 0 时不会产生利率反馈；开启后仍是贷款/准备金供需代理，不是实际可贷资金市场均衡，也不证明资本市场出清。`NaturalRateGap` 用上一期各部门实际资本回报均值调整有效利率，不是经估计的理论“自然利率”。
- **名义锚**：`EndogenousCredit` 保留内生存款创造；`InflationTarget` 依据当期年化 CPI 通胀、通胀目标与相对潜在产出的缺口调整利率；`PriceLevelTarget` 以激活时保存的 CPI 水平和 tick 为锚；`MonetaryAggregateRule` 用模型可观测信贷/货币代理限制贷款增量。它们是若干货币规则原语，不包括货币乘数、基础货币需求、完整中央银行资产负债表或金本位商品兑换。
- **劳动供给弹性**：`labor_supply_elasticity` 只有大于零时才让参与率对税后实际工资比率作幂函数响应并受边界限制；默认 0 表示没有该供给弹性。它不会单独形成完整供给侧学派。

## 阅读依据

本表的“已实现”判断以 `crates/sim-core/src/physics.rs`、`policy.rs`、`preset_suite.rs`、`engine.rs` 的实际枚举和可达分支为准；单看名字不作判断。理论语境来源包括：Kydland 与 Prescott 的动态一般均衡周期原型 [“Time to Build and Aggregate Fluctuations,” *Econometrica* 50(6), 1345–1370](https://www.minneapolisfed.org/~/media/files/research/prescott/papers/timetobuild.pdf)；Godley 与 Lavoie 的 SFC 著作 [*Monetary Economics*](https://doi.org/10.1057/9780230626546)；Goodwin 的分配—就业增长周期 [“A Growth Cycle” (1967), pp. 54–58](https://www.icts.res.in/sites/default/files/Goodwin_growth_cycle_1967.pdf) 与 Desai 对其引入货币通胀和经验检验的扩展 [“Growth Cycles and Inflation in a Model of the Class Struggle,” *Journal of Economic Theory* 6(6), 527–545 (1973)](https://doi.org/10.1016/0022-0531(73)90073-2)；Foley 的货币劳动时间表达（MELT）与价值—价格体系 [“The Value of Money, the Value of Labor Power and the Marxian Transformation Problem,” *RRPE* 14(2), 37–47 (1982)](https://doi.org/10.1177/048661348201400204)；Shaikh 的垂直整合劳动价值与竞争利润率理论（1998；[*Capitalism* (2016)](https://doi.org/10.1093/acprof:oso/9780199390632.001.0001)）；Foley 与 Michl 的经典增长、技术进步与利润率演化 [*Growth and Distribution* (1999)](https://www.hup.harvard.edu/books/9780674363700) 以及 Kennedy (1964)/Foley (2003) 的诱导技术偏倚框架；Brock 与 Hommes 的异质预期资产定价模型 [“Heterogeneous Beliefs and Routes to Chaos in a Simple Asset Pricing Model” (1998)](https://doi.org/10.1016/S0165-1889(98)00011-6)；以及 Abowd 与 Lemieux 对产品市场冲击、准租与集体议价工资结果的实证研究 [NBER Working Paper 3808 (1991)](https://www.nber.org/papers/w3808)，后发表于 *Quarterly Journal of Economics* 108(4), 983–1014 (1993), [DOI](https://doi.org/10.2307/2118457)。这些研究界定可借用的理论语境，不验证本项目标签或参数；不同实现范围见下文。

## 跨学派议价分红：`collective_rent_sharing`

`institutions.collective_rent_sharing` 保存在世界治理设置中，默认 `0`，有效范围为 `[0,1]`。本期有可分配现金且 `taxable_profit > 0` 时才计算议价转移。旧档沿用曾保存在 `world_physics.collective_rent_sharing` 的数值，显式更新治理或结构后转入独立制度字段。

实现顺序是：企业先完成当期经营结算和适用的贷款偿付；从高于既有目标现金缓冲的企业存款余额中，按现有 30% 分配规则计算可分配款，再按 `share_capital`、`share_labor` 与国家余额切分。议价转移从原本给 `HouseholdLowMpc` 的资本方份额 `to_cap` 中划出，记为 `negotiated = min(to_cap, after-tax taxable_profit) × collective_rent_sharing × workplace_democracy × politics.execution_fidelity`，并再次以 `to_cap` 为上限；该款改付到 `HouseholdHighMpc`。因此它重分配已有的现金分配，不新增股息、不借款，也不改企业投资决定。`TickReport.negotiated_worker_distributions` 在旋钮开启时给出这笔转移金额。

Abowd–Lemieux 的研究识别产品市场准租与工会谈判工资结果之间的关系；这里采用的是更窄的、按现有分红现金重分配的代理机制，不是集体谈判工资方程、工会覆盖模型或准租系数的经验估计。Goodwin 的经典模型把工资份额和就业率共同纳入增长循环；本项目的份额报告与后备军工资规则并未复现 Goodwin 的投资—增长—就业动力系统。SFC 方面，复式账本守恒与 Godley–Lavoie 传统相呼应，但不应据此声称完整复现其部门模型。
