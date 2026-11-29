# 制度方程 v1：冻结 T1 实验

本轮只实施一次事前冻结的 T1 配置。`config.json` 是运行前记录的配置，`summary.csv` 与各 `*_last20.csv` 是运行结果。每个种子执行 20,000 个 tick，末 4,000 个 tick（20%）取均值；每个 tick 用 `i128` 原始货币单位断言全系统净金融资产严格等于 0。下表百分比由 CSV 原始小数乘 100 得到，未作校准或筛选。

## 方程、接线和参数

- **货币**：`MonetaryPolicyRule::Taylor1993` 给本 tick 的有效年利率 `max(0, 0.035 + π + 1.5(π − 0.02) + 0.5 ln(Y/Y*))`。`π = 12 × (本期 CPI / 上期 CPI − 1)`，`Y* = benchmark_gdp × max(当前资本存量 / 参考资本存量, 1e-6)`；这是现有产出缺口代理。0.035 是本任务规定的固定基数，不声称是 Taylor 原文估计的中性真实利率。规则和 `NominalAnchor::InflationTarget` 同开时只计算这一条利率反应，不将已产生的名义利率再次叠加通胀；与其他利率闭合同开时 Taylor 取代当期利率闭合结果。货币总量锚若启用，仍能独立约束信贷数量。`PolicyPrimitives` 输入不改写，计算出的有效利率进入既有贷款利息和金融通道。默认 `None` 维持旧路径。
- **财政**：目标政府债务/年化 GDP 为 0.60，反馈系数 `φ = 0.075`（实验事前选值；默认 0 禁用）。月度初级余额目标增加量 `ΔPB_month = φ × (B_lag / (12 Y_lag,month) − 0.60) × Y_lag,month`，等价于以年化 GDP 计的年度调整除以 12。`B_lag` 是期初政府债券负债，`Y_lag,month` 是既有滞后名义 GDP 月流量。正值先削减当月政府购买，再削减福利，均不低于 0；负值增加购买。行政工资、公共投资等原支出继续叠加，实际收付仍走现有 `Money` 账本。
- **劳动**：UI 为 `replacement_rate × 当期名义工资 × (劳动力 − 就业人数)`。T1 的 replacement rate 为 0.50；`null` 保留旧 GDP 比例福利，显式 `0` 代表零 UI。新设定名义工资的下界是上期名义工资的 0.95；默认 0 关闭。谈判覆盖 0.80 只乘既有实际工资规范调整权重，默认 1。0.50、0.95、0.80 是可说明的制度情景值，均待校准；本轮未逐 tick 输出工资地板实际触发次数。
- **基础配置**：`reality_anchored`，即 `KeynesianSfc` 加四个既有覆盖：罢工劳动损失 0.10、工资份额目标 0.55、调整权重 0.20、企业信贷/GDP 上限 1.00。保留信用需求锚 `On` 与目标杠杆 0.30，`PolicyPrimitives::default()`，`AblationConfig::default()`。T1 再加通胀目标、Taylor、财政、UI、工资地板及覆盖；完整值见 `config.json`。

Taylor 的系数结构参考 [Taylor (1993), *Discretion versus policy rules in practice*](https://web.stanford.edu/~johntayl/Papers/Discretion.PDF)。债务反馈的方向与跨期预算思路参考 [Bohn (1998), *The Behavior of U.S. Public Debt and Deficits*](https://academic.oup.com/qje/article-abstract/113/3/949/1851153)；这里的 0.075 是实验设定，并非从该论文估计。劳动参数是本轮情景假设，并非文献估计。

## 八门观测

五个数值门均要求三个 T1 种子分别通过：失业 3.5–7.5%，工资份额 57–60%，CPI 年化 1–3%，私人债务/年化 GDP 60–90%，主周期 36–96 月且频带峰值/中位功率至少 2。末 20% 平均：

| seed | 失业 % | 工资份额 % | CPI 年化 % | 私债/GDP % | 周期（月；峰/中位） | 逐门结果 |
|---:|---:|---:|---:|---:|---:|---|
| 42 | 5.947331628118566 | 55.98785576838277 | 0 | 100.7234632666602 | 88；8.24159908206901 | 失业、周期通过；其余失败 |
| 1 | 5.942274229279666 | 55.98956880020102 | 0 | 100.68564220915392 | 87；5.808912166045169 | 失业、周期通过；其余失败 |
| 2 | 5.944807680771386 | 55.98861362963914 | 0 | 100.76659537263128 | 75；3.7325156142734848 | 失业、周期通过；其余失败 |

1. **SFC 严格守恒：通过**。T1 三种子共 60,000 tick，逐 tick 原始 `i128` 残差均为 0。另两条基线各 20,000 tick 也逐 tick 为 0，不计入 T1 的 60,000。
2. **失业率：通过**。三种子均落在区间。
3. **劳动份额：失败**。三种子均约 55.99%，低于 57%。
4. **CPI 年化：失败**。三种子末窗口均精确输出 `0`，不是两位小数舍入。
5. **私人债务/GDP：失败**。三种子约 100.7%，高于 90%。
6. **主周期：筛选通过，判别有限**。`real_gdp` 末 4,000 月，用中心 120 月移动平均（边缘截断）去趋势，残差为 `GDP/trend − 1`；对 36 到 96 月每个整数周期算未加窗正余弦功率，取峰值及其对 61 个频段功率中位数之比。三个峰为 88、87、75 月。此法只是在预定频段发现可辨峰，不是置信区间、显著性检验或周期机制识别；边缘趋势和相邻频率泄漏仍可能影响峰位。算法在 example 第 24 行，配置写在 `config.json`。
7. **4SE：未测**。本轮没有对 T1 执行 4SE，不能计为通过。
8. **全套工作量：未完成**。本轮仅执行 T1 的 60,000/660,000 tick，差额 600,000；没有执行 33 格全套，也不以基线或旧轨迹补数。

## 复现与实际执行

建议环境 Windows PowerShell、仓库根目录：

```powershell
$env:VSLANG='1033'
cargo test -p sim-core --lib --offline -j1
$env:SOCIO_RUN_INSTITUTIONAL_V1='1'
cargo test -p sim-core --lib --offline -j1 frozen_experiment_when_requested -- --nocapture
Remove-Item Env:SOCIO_RUN_INSTITUTIONAL_V1
```

第二条测试命令会重新生成 `summary.csv` 和五个末窗口 CSV；experiment example 亦可通过 `cargo run -p sim-core --example institutional_v1 --offline` 执行。实际本环境隔离 `CARGO_TARGET_DIR=target/round11_a` 的 `cargo test -p sim-core --offline` 与 `-j1` 重试都退出 1：依赖 `zerocopy`、`num-traits` 的 Windows build script 子进程报 `0xc0000142`。默认 target 的完整 `cargo test -p sim-core --offline -j1` 在新增 example 后退出 1：example 编译读取了陈旧的 sim-core rlib，提示新字段不存在；这并非当前源码单元测试结果。当前源码的 `cargo test -p sim-core --lib --offline -j1` 退出 0，**60 passed**（先前 58 项为新增测试之前，不能拿来替代这次结果）。实验由同一当前源码 lib-test 的环境门运行，退出 0，三条 T1 与两条基线全部产出。前端在 `frontend/` 运行一次 `npx tsc --noEmit`，退出 0；未构建 dist。

基线历史 FNV-1a 64 口径：`TickReport` 去掉新增诊断字段后序列化的 JSON，加原始 SFC 整数字符串和换行逐字节哈希。20,000 tick 的 Legacy seed42 为 `7ae558af6628b605`，KeynesianSfc seed42 为 `9bee46bca6c4a8a2`，均等于期望值。T1 各自哈希见 `summary.csv`。这些哈希验证默认关路径及轨迹稳定，不代表 T1 的数值目标通过。
