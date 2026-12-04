# 历史金融冲击检验

## 预先固定的检验

| 事件 | 回放开始 | 基准季度 | 评分季度 | 用途 |
| --- | --- | --- | --- | --- |
| 2008 年金融危机 | 2008 年 9 月 | 2008Q2 | 2008Q3–2015Q4 | 已用于开发的历史检验 |
| 2020 年金融压力 | 2020 年 3 月 | 2019Q4 | 2020Q1–2022Q4 | 新增事件留出 |

2020 年留出取此前 1990–2019 年校准和既有 2008 年场景以外的季度。NBER 将 2019Q4 定为季度高点，2020Q2 定为季度低点。固定基准、样本和判定后只评估已冻结的候选套件，2020 年结果不参与选择参数。该事件的历史路径还包含疫情停摆、防疫、消费结构以及货币与财政应对。回放只有金融条件输入，测试金融机制跨事件的覆盖程度。 [NBER 美国经济周期日期](https://www.nber.org/research/data/us-business-cycle-expansions-and-contractions) · [芝加哥联储对 2020 年 3 月 NFCI 的回顾](https://www.chicagofed.org/publications/chicago-fed-insights/2024/nfci-future-economic-growth)

每个事件使用同一个具名套件和种子 1、2、42。每个种子先运行 1,440 个月，再从基准季度首月起推进共同路径，到回放开始前一月的月末复制状态。两个分支都采用套件的政策。处理分支从指定开始月按既有的 1990–2009 年滞后 NFCI 规则注入强度，对照分支继续无冲击。2008 年的输入沿用原场景截止于 2010 年 12 月，之后沿两支无新增冲击的路径观察就业恢复，延长至 2015Q4。2020 年的输入截止于 2022 年 12 月。前一日历月周五观测等权平均为月度 NFCI，将其在 P80（−0.075）到 P95（0.74275）之间线性映射至 0–1。2020 年 3 月使用 2 月数据，首个有正强度的月份取决于这条固定规则。NFCI 使用修订历史值。 [既有条件路径与阈值](../reality_anchors/v1/README.md#independent-financial-conditions-input)

## 幅度、触底和恢复

就业用季度平均劳动力就业率，历史定义为 100% 减去 BLS 季调失业率，变化以百分点计。实际 GDP 和 CPI 的变化以百分比计，模型用三个模拟月等权平均，历史用 BEA 实际 GDP 季调年率及 BLS 季调 CPI 月平均。GDP 在事件内按比例比较，年化因子自动抵消。

1. 历史与模拟处理路径各自相对冲击前基准季度计算变化。对照路径的同期变化、处理与对照的同期差额分别列出。历史变化包含同期其他因素，对照差额给出模型内的金融冲击效应。
2. 评分期最低值是最大降幅。有并列时取最早季度。就业降幅至少为 0.05 个百分点，产出或 CPI 降幅至少为 0.10%，才记触底。触底时滞从事件开始所在季度计，起始季度为 0。
3. 恢复定义为触底后连续两个季度收回至少 75% 的降幅，记连续两季中的首季。报告从事件起始季度及从触底季度到恢复季度的时滞。在窗口内无法确认连续两季时记右删失，并保留最大降幅和触底日期。
4. 处理路径与历史在每项指标上均须满足四项门槛。两者均有降幅，降幅之差不超过历史降幅的 50%，触底日期最多相差两季，两者均在观察期内确认恢复且恢复日期最多相差两季。这些是项目的定量筛查门槛。配对响应独立输出同样的最低值和恢复度量。
5. 单独核对有正强度的月份里，处理分支新增银行贷款合计低于对照分支且银行记录了正的恐慌扣减。每个模拟月核对精确账本剩余为 0。只有两个事件的 3 个种子在三项指标和信贷通道上全部通过，才算通过该历史筛查。

## 冻结的输入

- 2008 年实际 GDP 与 CPI 沿用既有季度档案，追加 2011Q1–2015Q4 数据以覆盖就业恢复期。两条追加序列使用 `cosd=2011-01-01&coed=2015-12-31`，检索于 2026-12-04。失业率与金融压力分别沿用既有月度档案。 [原 GDP 和 CPI 档案](../financial_crisis_2008/fred_2007Q1_2010Q4.csv) · [追加季度档案](fred_2011Q1_2015Q4.csv) · [失业率](../data/raw/fred_UNRATE.csv) · [NFCI](../reality_anchors/v1/chicago_nfci_monthly_1989-12_2019-12.csv)
- 2020 年档案保存 2019Q4–2022Q4 真实产出、CPI 与失业率。FRED 的四条 CSV 下载查询固定为 `cosd=2019-10-01&coed=2022-12-31`，检索于 2026-12-03。季调实际 GDP 以 2017 年链式美元十亿计。CPI 月度季调指数以 1982–84 年为 100。失业率用季调百分数。两个 BLS 序列各季都包含三个观测。 [BEA GDPC1](https://fred.stlouisfed.org/series/GDPC1) · [BLS CPIAUCSL](https://fred.stlouisfed.org/series/CPIAUCSL) · [BLS UNRATE](https://fred.stlouisfed.org/series/UNRATE)
- 2020 年的 NFCI 月度输入以周末日期所属日历月分组，列出均值与每月观测数。数据来自同一次 FRED 下载，输入只读取评分月之前的日历月。 [芝加哥联储 NFCI](https://fred.stlouisfed.org/series/NFCI)

| 冻结文件 | SHA-256 |
| --- | --- |
| `fred_2011Q1_2015Q4.csv` | `9F338D735099C571A07EEE0DB2B2EB60C06FA24DE3B08BE00B3F84F476E303F5` |
| `fred_2019Q4_2022Q4.csv` | `A222966BFF83A28FB925ABA9E7F83F0A98FFFD7907280C8F8623688244C7A567` |
| `chicago_nfci_monthly_2019-10_2022-12.csv` | `B133958400A3F2D6B738AB700D22560108EB2889C732AA98A60683DA1DD284C7` |

## 重现

```powershell
cargo run --release --locked --offline -p sim-core --example historical_transmission -- reality_policy_candidate target/historical-transmission both
cargo test --locked --offline -p sim-core --example historical_transmission
```

在命令末尾选择 `2008` 可只运行已用于开发的事件。输出包含每次运行的配置快照，以及季度路径、幅度时滞与判定、月度贷款审计和运行摘要。 `paired_at_historical_trough` 对齐历史触底日期以查看同一时点的配对效应。
