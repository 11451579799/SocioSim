# 长时程与多种子判别

所有运行均为 `keynesian_sfc` fresh engine、default ablations、seed/参数见表、无计划冲击；每 tick 精确核对 `net_financial_assets_raw() == 0_i128`。CSV 的 `NA` 表示观察窗内没有命中阈值，是右删失记录；它不表示在观察窗末发生了命中。

## 实验 1：seed 42 长观察窗

复现命令（Windows PowerShell；每条 Cargo 命令前设置语言环境）：

```powershell
$env:VSLANG='1033'; cargo run -p sim-core --example phase_sweep -- longrun_first
$env:VSLANG='1033'; cargo run -p sim-core --example phase_sweep -- longrun_four
```

来源：[`longrun_summary.csv`](longrun_summary.csv)、四组 `_ticks_20000_gdp10.csv` 与 `_ticks_20000_local_peaks.csv`。定义初值为 tick 1 的 GDP `155.304615161461`；半线为 `77.6523075807305`；`t_c` 是首次严格低于该半线的 tick。

| util sensitivity | `t_c` | 观察状态 | GDP@20,000 | 最大 running-peak 回撤 |
|---:|---:|---|---:|---:|
| .0700 | NA | 右删失：20,000 tick 内未跌破 | 135.8853 | 44.2682% |
| .0750 | NA | 右删失：20,000 tick 内未跌破 | 135.8640 | 49.6142% |
| .0765 | NA | 右删失：20,000 tick 内未跌破 | 135.8573 | 52.5857% |
| .0770 | 1,047 | 观察到跌破；后续在采样轨迹中恢复 | 135.8551 | 91.2456% |

两种候选等待时间关系均不拟合。对 `t_c = A + B·log(1/(p*−p))`，未知的 `p*` 和系数 `A,B` 至少需要多个未删失事件；本表只有 `.0770` 一个事件，另外三点是观察窗末仍未命中的右删失，不能用 `20,000` 冒充事件时点。对 `t_c = C/(p−p0)^a`，`p0`、`a`、尺度 `C` 同样无法由一个事件识别，右删失只约束其未观察到命中。两条式子的参数、有效域和拟合误差都不可识别，故不做有限样本拟合或幂律解释。

`.0770` 的 10-tick GDP 序列在 tick 1,590 达到采样低谷 `14.5536`。tick 1,050 的 GDP `81.5010` 是首次跌破后的短暂越线；之后又跌回半线以下，不作为持久恢复。最后一个低于半线的采样点是 tick 4,690（GDP `76.0832`），其后的首个采样点 tick 4,700 为 `81.9032`，且之后至 tick 20,000 的采样均未再低于半线。tick 15,000–20,000 的 GDP 采样范围为 `135.7115–135.8574`。因此该单条 seed 42 路径支持**有限时间暂态**，不构成对独立长期吸引子或跨种子机制的证明。

修复期限文件名冲突后，`.0765`、`.0770` 各有一次独立 20,000 tick 重跑，记录于 [`longrun_repair_summary.csv`](longrun_repair_summary.csv)。其 hash 分别为 `13e2afc4bd7642dc`、`d373eca04232de67`，与 [`longrun_summary.csv`](longrun_summary.csv) 对应行完全一致。四个长跑共 80,000 个逐 tick exact SFC 检查，全部 residual 为 `0`。

## 实验 2：多种子 2,000 tick 窗口

复现命令：

```powershell
$env:VSLANG='1033'; cargo run -p sim-core --example phase_sweep -- seeds16
```

来源：[`seeds16_summary.csv`](seeds16_summary.csv) 以及 16 对 `_ticks_2000_gdp10.csv` / `_ticks_2000_local_peaks.csv`。两个利用率参数各用 seed `{42,1,2,3,5,8,13,21}`，speed `.18`，每 tick exact SFC residual 均为 `0`，合计 32,000 次检查。

| util sensitivity | 2,000 tick 首次半线跌破 | GDP 末值范围 | 判读 |
|---:|---:|---:|---|
| .0765 | 0/8；8/8 为右删失 | 134.3534–134.6867 | 该窗口内未跌破 |
| .0770 | 8/8；tick 1,007–1,144 | 16.3031–16.4486 | 该窗口内全部跌破 |

这些运行显示此窗口下的参数分离对所选 seed 稳健，但两组 seed 不是独立外生冲击，也没有回答 20,000 tick 后的路径。对此“原因是否为结构性失稳”的结论是**证据仍不足**。不能把 2,000 tick 观察窗内的跌破当成长期失稳；seed 42 的 `.0770` 长跑在 tick 4,700 后的已采样轨迹持续回到半线以上。

## 实验 3：全状态 Benettin 指数

结论：本轮所要求的全状态、每 10 tick 沿同一全向量方向重标定**不可做**，不输出伪装成最大 Lyapunov 指数的替代值，也不重用先前的单坐标投影率。障碍可在现有类型定义中核验：[`engine.rs`](../../../crates/sim-core/src/engine.rs) 的 `WorldState`（约第 359 行）可 Clone/Serialize，但 `SimulationEngine`（约第 518–526 行）没有 Clone/Serialize 实现，并持有私有 `ChaCha8Rng` 及空间图；[`spatial.rs`](../../../crates/sim-core/src/spatial.rs) 的 `SpatialEconomyGraph`（约第 44 行）仅派生 Clone、未实现 Serialize。[`sfc.rs`](../../../crates/sim-core/src/sfc.rs) 的 `SfcLedger`（约第 220 行）持有 exact ledger，而 [`fixed.rs`](../../../crates/sim-core/src/fixed.rs) 的 `Money(pub i128)`（第 13 行）是逐 tick 守恒的整数账本，不存在可保持 exact SFC 的通用浮点方向加法和重标定映射。现有代码也未定义跨 f64、整数、离散状态、空间状态及 RNG 的全态范数/投影与账本守恒回拉操作。仅 Clone 可观测的 `WorldState` 或扰动单个 f64 都不满足所要求的完整状态 Benettin 过程，故没有启动该实验。

## 输出与检查计数

期限在文件名中明确区分：seed 42 的 20,000 tick 长跑使用 `_ticks_20000_`，16 个 2,000 tick seed 文件使用 `_ticks_2000_`；其中 seed 42 的两种期限各自独立保存。新命名下没有无期限标记的 GDP/局部峰文件。原四条 20,000 tick 轨迹共检查 80,000 tick，`.0765/.0770` 重跑再检查 40,000 tick，16 条短跑检查 32,000 tick；本组产物合计执行 152,000 次逐 tick exact SFC 检查，均为 raw residual `0_i128`。没有修改生产模拟路径。
