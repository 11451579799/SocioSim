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

`reality_policy_candidate` 选择 `job_adjustment.rules = "research"`。

- **Giupponi 与 Landais（2023）**研究短工时补贴下的雇佣关系留存。模拟把实付工时和在岗人数分开。订单或供给走弱时，若现金能覆盖按正常排班折算的工时缺口，且上月仍是全班，企业组可在缩班的同时保留岗位。恢复时先排留任员工的工时。模型沿用现金融资约束，论文中的财政补助和福利估计各有单独的政策和数据口径。 [论文](https://doi.org/10.1093/restud/rdac069)
- **Mortensen 与 Pissarides（1994）**提供内生岗位销毁和有摩擦的岗位创造框架。默认用已可融资的排班判断存续和缺岗，持续弱排班会缩减岗位，零资金无法生产时可停业，产能和支付能力回来后可试开工。市场招聘继续使用已有的 Cobb–Douglas 接触函数和工资结算。企业组现金与订单是项目对岗位存续价值的代理。 [论文](https://doi.org/10.2307/2297896)
- **Davis、Faberman 与 Haltiwanger（2013）**发现招聘强度随招聘需求变化。候选用该文第 V 节常报酬示例中的 `0.82` 作弹性，以预期外部招聘缺口率代理论文中的招聘率。强度按空缺加权归一，保留市场接触函数的规模，把接触分配给不同企业组。外部空缺月末存量、市场填补和总招聘分别报告。 [论文](https://doi.org/10.1093/qje/qjt002)
- **Fujita 与 Moscarini（2017）**为已离职工人保留回原雇主的选择。实现按原企业组记录上月仍失业的可召回人数。工资预算允许补岗时，先结算留任工时，再召回原组工人，再结算外部匹配。市场就业会按同质求职池的匹配率消减旧召回池，退出关闭该组的召回选择。该近似识别的是代表性企业组，报告将其与留任员工补工时、企业复工和市场招聘分别计量。 [论文](https://doi.org/10.1257/aer.20131496)

## 项目修正和旧存档

研究路径的期初现金和授信按原有岗位组份额分配，随后各组继承自己的已结算现金。行业回款按普通订单对应的实付工时分摊。采购按实付工时分摊，现金不足的采购份额由可付的余额按比例分担。项目记录行业实际交付和回款，只有拟转单的工时可细分到组。三组现金逐行业与原账本对齐。

可在研究路径单独启用 `hiring_sensitivity`、`layoff_sensitivity`、订单或信用压力的消退期以及 `reopening_months`。例如以下设置启用六个月最短停业等待、原始现金偏置和连续三个月低于 55% 工资预算才退出的修正。

```json
{
  "rules": "research",
  "reopening_months": 6,
  "project_corrections": {
    "opening_cash_shares": [0.16, 0.50, 0.34],
    "minimum_payroll_coverage": 0.55,
    "distress_months": 3
  }
}
```

`project_corrections` 还接受 `credit_shares`、`max_shift_reduction` 和 `max_order_expansion`。期初现金份额用于首次为企业组分配现金。省略 `rules` 的历史配置继续执行原规则并保留历史参数，旧存档的已观察现金和就业随步进延续。历史拟合网格继续复现旧规则。候选只为 Davis 等的招聘强度弹性使用论文数值，其他参数保持市场原设定或来自上述可选修正。

## 复现

```powershell
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- fit
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- evaluate
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- demand-recovery
cargo run --locked --offline -p sim-core --example labor_cycle_calibrate -- demand-recovery target/issue2-research/legacy target/issue2/before
cargo run --locked --offline -p sim-core --example labor_cycle_calibrate -- demand-recovery target/issue2-research/research target/issue2/before --use-suite-job-adjustment
```

输出位于 `target/calibration/labor-cycle`。命令末尾可指定输出目录。候选和对照逐月检查精确 SFC，候选的历史路径还检查岗位和空缺的库存流量对账。`demand-recovery` 将同一个预热状态分叉，给一条路径施加六个月的外需和购买倾向冲击，两条路径各记录 48 个月。可提供含 `opening-11.json`、`opening-37.json`、`opening-42.json` 的目录复用同一开局。默认按开局存档所带的用工规则运行。指定 `--use-suite-job-adjustment` 时只替换企业用工规则，可从同一开局对照新旧机制。输出附行业交付和原始账本残差、企业组现金、岗位和召回逐月明细。
