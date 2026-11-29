# T1b 名义动态层

名义动态层为 T1 制度配置提供三个独立的可选通道。参数以月频执行，基线默认值为零。

| 参数 | 范围 | 默认 | 方程或作用 |
|---|---:|---:|---|
| `monetary_helicopter_rate` μ | [0, 0.5] | 0 | 月度转移 `H_t = μ/12 × M1_{t−1}` |
| `inflation_expectation_weight` λ | [0, 1] | 0 | λ > 0 时 `πᵉ_t = λπ_{t−1} + (1−λ)πᵉ_{t−1}`，λ = 0 时直接取 `π_{t−1}` |
| `price_inflation_indexation` κₚ | [0, 1] | 0 | 月度目标报价乘 `1 + κₚπᵉ_t` |

## 模型与账本

- 月初捕获 M1，政府常规支出前按现有 `issue_gov_bonds(amount, 1.0)` 发债，由央行全额购买。随后从政府存款向两类家庭转账，使用现有劳动与资本收入份额归一化权重，分别对应高、低 MPC 家庭。两项权重皆为零时等分，尾差归低 MPC 家庭。
- 央行持债与政府负债同增，银行准备金与央行准备金负债同增，政府存款经转账变为家庭存款。金额保存在 `Money(i128)`，引擎保留逐月精确 SFC 断言。
- 当 λ > 0 时，工资指数化使用当月预期，保留原工资指数化系数。`WorldState` 在本月 CPI 计算后存入当月预期，旧存档缺省值为 0。`TickReport` 保留旧载荷。
- 价格指数化作用于超额需求试探定价、管制定价、成本加成和 Brock–Hommes。管制定价指数化其实际使用的指导报价，活跃报价仍受原价格带约束。Walras 清算与劳动价值定价沿用各自规则。
- 既有 Taylor 方程含 `π_ann + 1.5(π_ann − 0.02)` 两项。在同一产出缺口且零下限未绑定时，年化 CPI 增加 2 个百分点，政策反应贡献 3 个百分点，Fisher 项贡献 2 个百分点。

## 标定

冻结基座为 `reality_anchored` 和 T1 参数文件 `analysis/calibration/institutional_v1/config.json`。使用 36 格、每格 8,000 月的粗扫筛选 CPI，接着跑三格 20,000 月和所选点的另外两个种子。参数区间待校准。结果与复现命令见 [实验记录](../analysis/calibration/nominal_dynamics/v1/README.md)。

最接近 CPI 目标的长跑点为 μ=0.03、λ=0.50、κₚ=0.60。以下为末 4,000 月均值。

| 种子 | 年化 CPI 通胀 | 失业率 | 工资份额 | 私债/年化 GDP |
|---:|---:|---:|---:|---:|
| 42 | 0.000863% | 10.261% | 54.410% | 101.778% |
| 1 | 0.000000% | 10.259% | 54.410% | 101.642% |
| 2 | 约 0% | 10.259% | 54.410% | 101.701% |

全部长跑候选的年化通胀均低于 1%。指数化只反馈滞后通胀。在现有定价规则下，转移使 CPI 水平变动，末段通胀仍趋近零。工资份额与失业率未达标，私债率贴近冻结配置的工资融资上限尺度 100%。本轮三条方程保留原工资份额目标与信贷规则。

μ=0.12 的九格均在第 6,787 月触发 `i128` 账本溢出。按 M1 存量持续投放可以复合扩大名义账本。已完成月份的检查均为精确零残差，溢出月份没有可报告的残差。

## 文献与估计范围

- Cagan (1956)，收录于 Friedman 编 *Studies in the Quantity Theory of Money*，University of Chicago Press。Friedman (1968)，*American Economic Review* 58(1)。Phelps (1967)，*Economica* 34(135)。
- Christiano、Eichenbaum 与 Evans (2005)，*Journal of Political Economy* 113(1)。Smets 与 Wouters (2003)，*Journal of the European Economic Association* 1(5)。
- Godley 与 Lavoie (2007)，*Monetary Economics*。

参数筛选属于模拟矩量级对照。结构识别与 1970 年代历史复现在本实验范围之外。
