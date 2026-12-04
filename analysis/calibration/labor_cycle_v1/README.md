# 企业分化与周期性岗位调整

## 评估设计

用 `reality_policy_candidate` 在真实市场步进中运行。`reality_settled` 作为原配置对照，两者都先预热 1,440 个月。条件情景只读上月 NFCI，使用 1990–2009 年冻结的 P80/P95，所有模拟产出、价格、失业和岗位流量由引擎生成。另跑候选的无外部金融冲击路径，检查市场与企业反馈自行产生的波动。2010–2019 年已在此前开发轮次中反复查看，本轮只作时间后段复核。真正的新事件样本使用独立的历史事件协议。

`fit` 在 1990Q1–2009Q4 用 seed 1、2、42，遍历以下 216 个组合。分数为两项失业矩相对历史值的 4 阶 Bartlett HAC 标准误距离平方之和，再在三个种子上取平均。每项模型矩先在种子内计算，保留种子结果。`evaluate` 用相同的起始日和 seed 11、37、42，输出失业均值、季度标准差和相对历史的误差，逐月记录实际招聘、裁撤、冻结、空缺结转、缩班、退出与复工。同一财务配置下另跑原部门匹配，衡量企业组用工机制的作用。种子只检查模拟对初值和随机流的敏感度。两个矩用于五轴筛选，结果属于工作配置。

| 轴 | 网格 |
| --- | --- |
| 匹配效率 | 0.56、0.72、0.90、1.00 |
| 月内基线离职率 | 1.0%、1.5%、2.0% |
| 压力对发布和保留空缺的敏感度 | 2、5 |
| 压力对排班的敏感度 | 0.05、0.15、0.25 |
| 压力消退和退出后最短等待时间参数 | 6、12、24 月 |

按三个同口径诊断检查就业机制。季度失业波动应较原条件路径更接近历史。把 JOLTS 私人部门月末空缺、月内招聘、裁员/解雇率分别与模型相关流量比率对齐，比较 2007 全年与 2008Q4–2009Q2 的变化方向和幅度。模型月内填补比例为匹配数除以期间有效发布数，必须单列。JOLTS 月末库存与月内招聘使用不同分母和测量时点。[冻结数据与口径](../reality_anchors/v1/README.md#private-sector-labor-flows)

## 结构依据

- 岗位创造和销毁借鉴 Mortensen 与 Pissarides 的搜索匹配框架。劳动市场搜索摩擦是两位作者获得 2010 年诺贝尔经济学奖的贡献之一。Davis、Faberman 与 Haltiwanger 用雇主层面的 JOLTS 数据检验了空缺、招聘努力与岗位填补。候选用劳动者池和 Cobb–Douglas 接触率求招聘概率，泊松公式计入对同一空缺的重复接触，每个空缺最多填一次。[诺贝尔奖科学背景](https://www.nobelprize.org/uploads/2018/06/advanced-economicsciences2010.pdf) · [Mortensen 与 Pissarides，Review of Economic Studies，1994](https://doi.org/10.2307/2297896) · [Davis、Faberman 与 Haltiwanger，Quarterly Journal of Economics，2013](https://doi.org/10.1093/qje/qjt002)
- 有现金缓冲的企业可以先缩短工时，再随订单预期恶化裁撤。连续三个月无法融资到基本排班水平的企业可以退出。Hopenhayn 的异质企业进入退出模型和 Giupponi 与 Landais 对缩短工时政策的实证提供机制依据。这里每部门三个代表性企业组，分配部门已入账现金和可用信贷，允许将部分订单转给有剩余资金及产能的同行。工人经同一个求职池重新匹配。现金份额、复工等待和转单上限是实现假设，企业组退出与贷款核销分别记录。[Hopenhayn，Econometrica，1992](https://www.gsb.stanford.edu/faculty-research/working-papers/entry-exit-firm-dynamics-long-run-equilibrium) · [Giupponi 与 Landais，Review of Economic Studies，2023](https://academic.oup.com/restud/article/90/4/1963/6767833)
- 企业以过去 24 个月时间常数更新典型订单，订单下滑和续贷风险分别形成压力。压力在坏消息出现时上调，随恢复参数消退。可付工资与可实现订单共同限制工时，实际结算不足再扣除岗位和工时。现有供给网络继续按上游库存、实际配送和进口资金约束产出。状态随存档与引擎分叉延续。
- 报价沿用成本加成。当未售库存按当月订单规模计增加时，下个月的报价加成会打折。这个规则借鉴清仓定价研究，系数用于检验价格通道的实际表现。[Lazear，American Economic Review，1986](https://www.nber.org/papers/w1446)

## 复现

```powershell
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- fit
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- evaluate
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- demand-recovery
```

输出位于 `target/calibration/labor-cycle`。命令末尾可指定输出目录。候选和对照逐月检查精确 SFC，候选的历史路径还检查岗位和空缺的库存流量对账。`demand-recovery` 将同一个预热状态分叉，给一条路径施加六个月的外需和购买倾向冲击，再观察 42 个月由模型产生的订单、库存和就业变化。
