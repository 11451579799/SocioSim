# SocioSim 低成本复核交接 · 2026-11-30

本轮继续完成 D1 和 D2 的模型接线。下方保留原交接的代码位置、历史证据和当前套件入口。

## 现场位置

- 暂停时分支为 `master`，HEAD 为 `25813e7`。本轮多数草稿在 stash **`1b34a4ba53c3c6b221c8688686aa937ae62756a3`**，标题为 `P0 round16 partial (aborted)`。它混有并行开发的名义机制和套件草稿，不能整体视为已验收成果。只读查看清单可用 `git stash show --include-untracked --name-only 1b34a4b`。
- 暂停时工作树仍有对 `crates/sim-core/examples/market_volatility_calibration.rs`、`frontend/src/views/Chaos.tsx` 的修改，以及两个以 `-tree` 和 `how --stat` 开头的未跟踪文件，来源未核实。启动器、套件默认值和 benchmark 草稿应在上述 stash 查找。
- [seed 42 名义诊断结果](../target/nominal_diagnostic_seed42.csv) 位于忽略跟踪的 target 目录。对应源码 `analysis/calibration/nominal_dynamics/diagnostic.rs` 在 stash 中。清理 target 会丢失本地结果。

## 八项判断与交付状态

| 项 | 代码与证据支持的判断 | 接手位置与状态 |
|---|---|---|
| D1 通胀 | `reality_anchored` 把价格水平目标的年化 `0.02` 换算为月度通胀预期，经刚性工资的全额指数化传至单位成本，再由成本加成规则更新部门报价。CPI 由实际报价和家庭消费篮子计算。 | 冻结 T1 和第 15 轮基座的历史 seed 42 对照中，末 4,000 月 CPI 分别恒为 1.006917 和 1.108684。当前套件入口输出新价格机制的末段通胀。[传导机制](preset-suite-design.md#14-reality_anchored-正式套件) |
| D2 套件 | `reality_anchored` 新世界使用 1.00 的信贷上限和 0.55 的工资份额目标起步，按世界月数平滑过渡。第 1201 月起使用长期值 0.75 和 0.58，份额修正系数全程为 0.20。 | 旧固定参数套件的 seed 42 记录中，SFC 残差为零，首末 20% 的失业率均值变化 −5.269 个百分点，超出 G3 的回归带；该记录早于启动过渡和新价格传导。[当前套件与历史记录](preset-suite-design.md#14-reality_anchored-正式套件) |
| D3 工资 | κ 是对滞后工资份额误差的修正。现有谈判覆盖度乘在实际工资规范调整项上，而 KeynesianSfc 基座该项默认系数为零。直接调覆盖度无法检验新的谈判方程。 | 工资谈判和价格传导应在同一实验设计中分别开关。维持同一信贷上限，核对工资成本是否先动、价格是否跟随，以及工资份额和债务能否同时守门。替代方程尚未验收。 |
| D4 波动 | 已有 20k、seed 42、jump 0.2、clustering 0.6 的月度绝对对数收益 p95，从 scale 1 的 4.010% 升至 scale 2 的 8.027%。按用户给定的 8–9% 工作区间，已有候选可用。 | 窄扫入口有工作树草稿。历史 CSV 没有月收益标准差；本轮未完成美股样本的同口径估计。全局默认仍关闭。[已有扫描](../analysis/calibration/market_volatility/sweep.csv) |
| D5 迷雾 | 观测噪声分流、短缺低报、两月滞后的分档取证缺口、遥测衰减及简报旁路修复已落地。 | 人工验收只跑 cargo test -p sim-pomdp --lib --offline --locked；通过看末尾 test result: ok，并确认 shortage_brief_uses_filtered_value_for_threshold_and_text ... ok。该行为断言要求 8.1% 真值被报告到 8% 以下时不触发简报，触发时文案只显示报告值。[实现与范围](../crates/sim-pomdp/src/lib.rs) · [结果口径](preset-suite-design.md#12-迷雾上报机制四修-step-1-实现与-d5-复核) |
| D6 可玩性 | 月频与策略是否被支配是两个问题。用相同种子、相同冲击比较政策，可以先回答哪些政策在给定场景中有可辨效果。 | stash 有 `analysis/benchmark/v0/scenarios.json` 与 `crates/sim-core/examples/scenario_benchmark.rs`。草稿未获最终验收。最小检查是一组 200 月配对，并保留失败的具体指标；新闻层与频度调整均未交付。 |
| D7 证据 | 旧 33 行是 11 个配置 × 3 seed，共 660,000 tick，已包含在原计划 36 行里。具名套件的变更只要求解释受影响的行，旧配置仍有历史价值。 | stash 有 longrun 末窗口指标和冻结旧配置的输入读取代码。一键重跑脚本、v9 manifest 和新默认的完整哈希清单尚未交付。 |
| D8 工程 | 启动器更新判断与保险 null/0 控件区分已落地。 | 真实端口尚未验收。启动 ./start_sociosim.ps1 -NoBrowser，确认输出“已就绪”；在 Chaos 面板分别保存 legacy 与替代率 0，每次用 Invoke-RestMethod http://127.0.0.1:8787/api/state 查看字段，必须分别保持 null 与 0。[接口口径](../web/API_CONTRACT.md) |

## 最简人工入口

在仓库根目录运行对应命令。

- D1/D2 当前套件。运行 `cargo run --release --locked -p sim-core --example preset_suite_longrun -- --late-moments target/manual_reality_anchored_seed42.csv reality_anchored 42`。终端汇总 `G3 result config=reality_anchored seed=42` 给出 G3 判定和 SFC 最大绝对残差。CSV 的 `late20_mean_cpi_annualized` 给出末 4,000 月的平均年化通胀，目标为 `0.01` 至 `0.03`。
- D5 迷雾：cargo test -p sim-pomdp --lib --offline --locked。只看 test result: ok 和 shortage_brief_uses_filtered_value_for_threshold_and_text ... ok；没有通过就不验收。
- D8 启动器/前端：./start_sociosim.ps1 -NoBrowser，看到“已就绪”后在 / 打开 Chaos 面板。分别保存 legacy 与替代率 0，每次用 PowerShell 查询 (Invoke-RestMethod http://127.0.0.1:8787/api/state).world_physics.unemployment_insurance_replacement_rate；结果必须分别是 null 与 0。真实端口验收目前未完成。

