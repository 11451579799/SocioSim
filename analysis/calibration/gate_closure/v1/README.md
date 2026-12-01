# T1 四门标定：不改机制，只调既有旋钮

## 结论

在 `reality_anchored` 基座上，把 `firm_credit_to_gdp_limit` 从 1.00 降到 0.75、`wage_share_target` 从 0.55 提到 0.58，末 4,000 月（20,000 tick × seed 42/1/2）四门中三门通过：

| seed | 失业率（3.5–7.5%） | 工资份额（57–60%） | 私债/GDP（60–90%） | CPI 年化（1–3%） | 最大回撤 |
|---:|---:|---:|---:|---:|---:|
| 42 | 6.997% | 58.195% | 75.74% | 0% | 17.03% |
| 1 | 6.990% | 58.182% | 75.73% | 0% | 18.12% |
| 2 | 6.995% | 58.183% | 75.74% | 0% | 17.99% |

换 seed 后三位有效数字稳定；逐 tick SFC 残差 3 × 20,000 次全 0，无 NaN/溢出。CPI 门不是标定问题：第 13 轮（T1b）已证伪「期望通胀 + 价格指数化 + 直升机投放」机制族，价格水平无自持漂移，本轮不重复该结论。

## 为什么这比再加机制更划算

前一版参数（limit 1.00 / target 0.55）两门不过（份额 55.66%、债务 100.98%）。第 14 轮 §13 跨企业现金池把工资缺口从银行信贷转到企业间应付，SFC 精确但私债/GDP 反而升到 481%，方向上不可能降低私债/年化 GDP，因为池子记账本身就是私债。四门里的债务门因此只能靠银行信贷存量上限与工资份额目标两条既有通道调节，不需要新机制。

## 复现

```bat
set VSLANG=1033
cargo run --release -q -p sim-core --example gate_closure_sweep --offline -- analysis/calibration/gate_closure/v1/summary.csv 42
cargo run --release -q -p sim-core --example gate_closure_sweep --offline -- analysis/calibration/gate_closure/v1/summary_seed1.csv 1
cargo run --release -q -p sim-core --example gate_closure_sweep --offline -- analysis/calibration/gate_closure/v1/summary_seed2.csv 2
```

示例源码 `crates/sim-core/examples/gate_closure_sweep.rs`，六个配置：baseline(1.00/0.55/0.20)、0.75/0.55、0.75/0.58/0.20、0.75/0.58/0.40、0.60/0.58/0.40、0.90/0.60/0.40。种子三份 CSV 各含全部六行。

## G3 信贷单改点

要区分信贷上限和工资份额目标对前 4,000 月的影响，单独运行 `0.75 / 0.55 / 0.20`，种子固定为 42。

```powershell
$env:VSLANG = '1033'
cargo run --release --offline --locked -p sim-core --example gate_closure_sweep -- --credit-only-g3
```

CSV 默认保存到 `target/gate_closure_sweep/credit_only_g3_seed42.csv`。重复运行时可在 `--credit-only-g3` 后给出新的 CSV 路径。结果包含第 1–4,000 月和第 16,001–20,000 月，以及首窗四个连续的 1,000 月分段。各窗记录实际 GDP、失业率、每月平均银行贷款发放额和信贷需求锚发生限额配给的月份数。终端输出首末窗实际 GDP 变化率、失业率百分点差及原 G3 回归带结果。

与同种子的旧点（首末窗 10.081% → 6.767%）及双改点（12.266% → 6.997%）比较。单改点的首窗若接近双改点，优先辨别额度与就业变化是否同步。若接近旧点，再辨别工资份额目标及其与额度的交互。若较晚分段仍持续偏高，首窗差异不能全归为启动阶段。[旧点](../../../preset_impl/v8_reality_anchored.csv) · [双改点](../../../preset_impl/v9_reality_anchored_seed42.csv)

## 不声称

- 四系数仍是可行点而非结构估计，未做 4SE 与 SMM 重估，也未做 320k 长跑。
- 工资份额 58.2% 落在 BEA 口径 57–60% 区间内，但引擎的份额定义与 GDI 补偿份额不完全同口径（见 SMM4 口径复核）。
- 债务 75.7% 由 `firm_credit_to_gdp_limit=0.75` 直接决定，属标定选择，不是内生均衡结果；该参数量纲是「企业贷款存量 ≤ 0.75 × 年化名义 GDP」，是上限不是目标。
- CPI 门仍未过，需要名义动态机制（本轮不做）。
- 该点尚未写入任何具名套件，默认值不变。
