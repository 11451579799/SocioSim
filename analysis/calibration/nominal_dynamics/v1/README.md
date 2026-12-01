# T1b 名义动态实验

实验直接读取 [冻结 T1 配置](../../institutional_v1/config.json)。每格从新的模拟引擎起跑，政策与消融配置使用默认值，每月以 `i128` 断言净金融资产为零。CPI 指标取窗口内 `12 × 月通胀率` 的算术均值，失业率、工资份额、私债/年化 GDP 和实际 GDP 使用同一窗口。

先跑 seed 42 的 36 格粗扫，每格 8,000 月。按 CPI 到 [1%, 3%] 的距离、到 2% 的距离、到扫描先验中点 `(.06, .50, .30)` 的归一化距离依次排序。取前三格复跑 20,000 月，按同一规则选点，再跑 seed 1 和 2。所有阶段取末 4,000 月。先验范围和参数均待校准。

## 复现

```powershell
$env:VSLANG = '1033'
$env:SOCIO_RUN_PROVENANCE = 'round13_nominal_dynamics_neutral'
cargo test -p sim-core --offline -j1
cargo run --release -p sim-core --offline --example preset_suite_longrun -- analysis/calibration/nominal_dynamics/v1/baseline_legacy.csv legacy 42
cargo run --release -p sim-core --offline --example preset_suite_longrun -- analysis/calibration/nominal_dynamics/v1/baseline_keynesian.csv keynesian_sfc 42
cargo run --release -p sim-core --offline --example nominal_dynamics_v1 -- grid analysis/calibration/nominal_dynamics/v1
Get-FileHash analysis/calibration/nominal_dynamics/v1/*.csv -Algorithm SHA256
```

单格入口为 `nominal_dynamics_v1 -- case <mu> <lambda> <kappa_p> <seed> <ticks>`。如某格出现账本错误，CSV 保留该格和出错时点，汇总指标留空。

## 当前 D2 CPI / 总量信贷 cap 快速诊断

在仓库根目录运行：

```powershell
cargo run --release --locked --offline -p sim-core --example nominal_dynamics_v1 -- diagnose
```

同一 `reality_anchored` 配置和 seed 42 比较只含 0.75 存量 cap 与叠加 `MonetaryAggregateRule` 两组。先看命令末尾摘要：总量 cap 小于存量 headroom 的月份数、其中实际触发限流的月份数、末 4,000 月两组实际银行放贷/名义工资/CPI 均值；逐月同 tick 数据写到 `target/nominal_credit_cap_diagnostic_seed42.csv`。可用 `diagnose <output.csv> [seed]` 指定新输出文件和种子。只诊断信贷可达性与 CPI 传导，不更改现有参数、门槛或模型逻辑。

## 实测结果

| Seed 42 默认配置 | 月数 | 轨迹 FNV-1a 64 | 最大绝对 SFC 残差 |
|---|---:|---|---:|
| `legacy` | 20,000 | `7ae558af6628b605` | 0 |
| `keynesian_sfc` | 20,000 | `9bee46bca6c4a8a2` | 0 |

粗扫 27/36 完成。完成格的最高年化通胀为 0.003948059%（μ=0.03、λ=0.90、κₚ=0.60）。μ=0.12 的九格均完成 6,786 次零残差检查，下一月返回 `EXACT i128 SFC accounting overflow`。该月没有可用残差，九格不参与后续排序。

| 阶段 | μ | λ | κₚ | Seed | 年化通胀 | 失业率 | 工资份额 | 私债/年化 GDP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 精跑 | .03 | .90 | .60 | 42 | 0.000000% | 10.266% | 54.415% | 101.638% |
| 精跑 | .03 | .00 | .60 | 42 | 约 0% | 10.264% | 54.411% | 101.735% |
| 精跑，最接近 CPI 门 | .03 | .50 | .60 | 42 | 0.000863% | 10.261% | 54.410% | 101.778% |
| 种子复核 | .03 | .50 | .60 | 1 | 0.000000% | 10.259% | 54.410% | 101.642% |
| 种子复核 | .03 | .50 | .60 | 2 | 约 0% | 10.259% | 54.410% | 101.701% |

五条长跑均完成。粗扫与长跑累计 377,074 次精确检查，已检查的最大绝对残差为 `0_i128`。含两条默认基线共 417,074 次。CPI 门以及所选点三个种子的失业率、工资份额和私债率门均未达到。`cargo test -p sim-core --offline -j1` 为 63/63，`npx.cmd --no-install tsc --noEmit` 退出码为 0。

## SHA-256

| 文件 | SHA-256 |
|---|---|
| `baseline_legacy.csv` | `aa56137406034dc34ed101006ae9bd40c353607ec0333436dbcec104f072fa07` |
| `baseline_keynesian.csv` | `bc709c33d279e517237a9883de8bbabb42de79deb84516d691f40fd36eff3c8b` |
| `scan.csv` | `982ddd7bf9e45a23085f4b274f49c05d59761b8b894a148ef63e0a35dbcdd92e` |
| `summary.csv` | `57f072dabecf6238e4ada4a8535750167a23928763a9c7dab17bc9799603176f` |
