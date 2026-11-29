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

## 不声称

- 四系数仍是可行点而非结构估计，未做 4SE 与 SMM 重估，也未做 320k 长跑。
- 工资份额 58.2% 落在 BEA 口径 57–60% 区间内，但引擎的份额定义与 GDI 补偿份额不完全同口径（见 SMM4 口径复核）。
- 债务 75.7% 由 `firm_credit_to_gdp_limit=0.75` 直接决定，属标定选择，不是内生均衡结果；该参数量纲是「企业贷款存量 ≤ 0.75 × 年化名义 GDP」，是上限不是目标。
- CPI 门仍未过，需要名义动态机制（本轮不做）。
- 该点尚未写入任何具名套件，默认值不变。
