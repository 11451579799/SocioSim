# 迷雾上报 D5 复核

本轮修复弱信号简报的短缺率旁路，并补齐 `PublicObservation` 的观测回归。

## 可复现验证

在仓库根目录运行以下命令。

```text
cargo test -p sim-pomdp --lib --offline --locked
```

测试覆盖以下情形。

- 同 seed、同策略序列的 200 tick 观测逐字节相同；
- fork 后从 tick 38 到 200 的观测逐字节相同（含 RNG 与两 tick forensic 历史）；
- 5,000 样本的三条命名噪声流两两相关性与标准差门槛；
- 短缺上报的负偏和非负值域。真实短缺率为 8.1%、报告值低于 8% 时简报不触发；真实短缺率为 40% 且报告值跨过阈值时，简报显示报告百分比；
- forensic gap 的两 tick 滞后/四档量化/审计精确读数；
- telemetry 投资归一化后的 26 倍噪声衰减。

简报中的黑市溢价引用公共观测字段 `black_market_premium`。
