# 市场波动与 K 线真实化（Round 12 / Worker A）

## 1 问题
旧价格过程（finance.rs 的 chartist/fundamental 组合）是自稳定负反馈：月度 |log 收益| p95 ≈ 0.003%，
季度 K 线由 3 个月度收盘聚合，high/low 只是 3 个点的极值，实测 99.4% 的季度 K 线上影线为空。
真实股票月度 |log 收益| p95 约 4–5%，季度 K 线绝大多数同时有上下影线。

## 2 机制（全部 opt-in，默认零）
新增三个 WorldPhysics 字段，默认 0 时价格路径逐位不变：

| 字段 | 默认 | 区间 | 含义 |
|---|---|---|---|
| `market_volatility_scale` | 0 | [0,10] | 月频随机收益缩放；0 = 关闭 |
| `market_news_jump_intensity` | 0 | [0,1] | Poisson 新闻跳跃强度（厚尾 Laplace 幅度，方向随机） |
| `market_volatility_clustering` | 0 | [0,1] | 条件方差持续性（GARCH 式 EWMA 方差状态） |

实现要点：
- 随机流：`seed = world_seed ^ tick*0x9E3779B97F4A7C15 ^ 0xC3A5C85C97CB3127`，ChaCha8 独立流，不触碰引擎主 RNG。
- 月收益：`sigma = 0.020 * scale * sqrt(variance)`，`z ~ N(0,1)`，跳跃到达概率 `1-exp(-0.025*intensity)`。
- 方差状态：`v' = (1-p) + p*(0.92*v + 0.08*z^2)`，clamp [0.25, 4]。
- 月内路径：以月初收盘为 open、月末为 close，在 [0,1] 上采 24 个布朗桥点（`t=i/25`）取极值作为
  `stock_high/stock_low`，闭合价由原过程决定（因此不影响任何既有哈希）。
- 报告字段 `finance.stock_open/stock_high/stock_low` 为诊断载荷：`TickReport::legacy_market_bytes()`
  在计算历史 FNV 前移除，默认关闭时两条既有轨迹哈希逐位不变。

## 3 标定（analysis/calibration/market_volatility/sweep.csv，20,000 tick，seed 42）
14 组：2 条默认关闭基线 + `scale ∈ {0.5,1,2,4}` × `jump ∈ {0,0.2,0.5}`，clustering 固定 0.6。

推荐标定点 **scale=1.0, jump=0.2, clustering=0.6**：

| 指标 | 目标 | 实测 |
|---|---|---|
| 月度 abs(log return) p95 | 4–5% | 4.010% |
| 月度 abs(log return) p50 | — | 1.341% |
| 季度上影线占比 | >80% | 98.41% |
| 季度下影线占比 | >80% | 98.30% |
| 上下影线都有 | — | 96.73% |
| 收益峰度 | >3 | 4.21 |
| 跳跃事件占比 | — | 0.51% |
| 收益平方 1 阶自相关 | >0 | 0.049 |

对照：scale=1、jump=0 → p95 3.97%、峰度 3.05；scale=2、jump=0.2 → p95 8.03%（过冲）。
默认关闭基线：legacy `7ae558af6628b605`、keynesian_sfc `9bee46bca6c4a8a2`，与 v3 基线一致；
20,000 tick 逐 tick SFC 残差 0（example 内断言）。

## 4 复现
```
VSLANG=1033 cargo run --release -p sim-core --example market_volatility_calibration --offline
```
输出覆盖 `analysis/calibration/market_volatility/sweep.csv`（14 × 2 窗口，含轨迹哈希）。

## 5 不声称
- 新闻跳跃强度是按目标峰度/尾部的经验标定，不对应任何真实新闻事件类别，未做历史事件校准。
- 方差聚集（squared-return ACF 0.049）弱于真实日频数据；月频引擎没有日内数据可校准。
- 月内 high/low 是**模拟路径**而非观测到的日内极值，用于让图表和波动统计不再虚假平滑。
- 默认参数仍为 0：要改变可玩场景的 K 线，需显式启用该机制（或由用户拍板翻默认 / 写入预设套件）。
  翻默认会改变所有已提交证据的轨迹哈希，必须一并重跑基线。
