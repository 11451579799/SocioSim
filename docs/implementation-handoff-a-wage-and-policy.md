# 会话 A　工资修复、利率诊断与合并验收

接手仓库 `D:/DevEnvironment/project/socio-sim-native`。实现基准 `5ba2027`，复现套件 `reality_policy_candidate`（`KeynesianSfc`）。初始状态为待实现。与处理库存和结算的会话 B 并行，从共同基准使用独立工作树。若已有本路补丁和验证记录，先接续未完成的一项。默认中档思考，先读下方代码入口附近的函数和相关测试。 [套件定义](../crates/sim-core/src/preset_suite.rs#L172) · [冻结配置](../analysis/calibration/labor_cycle_v1/candidate_config.json)

## 先修工资份额

工资反馈用上月就业人数乘名义工资估算上月工资，缩班时会偏离实付。复用上月工资结算结果，与同期 GDP 配对。先核对份额目标是否含行政工资。需要跨月保存实付值时，覆盖旧存档首次步进。 [份额反馈](../crates/sim-core/src/engine.rs#L1493) · [实付结算](../crates/sim-core/src/engine.rs#L2235) · [劳动报酬](../crates/sim-core/src/engine.rs#L3321)

验收时固定上月人数、工资率和 GDP，只改变实付工时，检查次月反馈按实付工资变化。另验未缩班和旧状态首月。用 `cargo test --locked --offline -p sim-core --lib <测试名>` 跑本项测试。

## 再查降息和未付利息

- **降息执行。** 旧结果中，原价格锚下贷款利率差为零，重设锚后约为 −100 基点。先复用现有输出，分别用触及零下限和有降息空间的配对场景，检查请求幅度、政策利率、贷款定价和截断原因。约束解释得通时交付证据即可。有空间仍无法传到贷款定价时做最小修复。价格锚和自然利率属于模型假设，沿用基准。 [政策结果](../analysis/calibration/policy_robustness/results.md)
- **未付利息。** 只负责复现和查规则。用同笔贷款覆盖零、部分、足额付息，检查应计、实际支付、扣税、还本预估和次月余额。把复现位置、合同和税基依据、需要修的点交给 B。证据无法确定应计、现金结清或豁免时，把这个决定记为待定。 [还本预估](../crates/sim-core/src/engine.rs#L2770) · [利息入账和税](../crates/sim-core/src/engine.rs#L2815)

## 汇总两路结果

各项前后配对固定套件、参数、种子、初始状态、政策和冲击。匹配同一基准和口径的旧证据可复用。按项交付**状态、实现位置、关键断言与结果、日志路径、待定决定**。日志留在本路 `target/`，只交换短摘要。收到 B 的工作分支、提交或补丁后，在独立集成分支合并并处理 `engine.rs` 的交叉改动。B 尚在执行时，先交付 A 的结果并标注集成待续。

合并者统一跑 `cargo test --locked --offline -p sim-core --lib`。按影响加跑对应的就业或资本例程。影响历史传导或政策排序时，先做一组固定输入的配对，再集中跑相应事件或政策矩阵。同一版本同输入应可复现，涉及的逐月账本原始残差应为零。汇报原始指标和口径变化。 [就业入口](../analysis/calibration/labor_cycle_v1/README.md) · [资本入口](../analysis/calibration/capital_cycle_v1/README.md) · [事件入口](../analysis/calibration/historical_transmission/README.md) · [政策矩阵](../analysis/calibration/policy_robustness/README.md)

1990–2009 年是原拟合窗，2008 年、2010–2019 年和已查看的 2020–2022 年结果可用于回归。新版样本外验证需要先登记未使用过的新事件、指标和判定规则，冻结版本后再跑。本轮修复以机制验收为准。
