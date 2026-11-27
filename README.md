# SocioSim Native — 2026 Full Native Rust Workspace

严格遵循 **2026 Full Native Stack** 定案的纯 Rust 2024 桌面仿真与大模型评测工作区（零 Electron / 零 WebView / 零 JS 桥接）：

- **`crates/sim-core`**: `i128` 定点数 + `rust_decimal` 绝对零误差 SFC 复式账本（`net_financial_assets == 0_i128`）、`faer 0.24` 12 行业 OECD KLEMS 投入产出、`petgraph + geo + rstar` 5 区域空间物流图、`HiGHS 2.4` 可选 OGAS 求解器、马克思主义实证规律、`proptest` 随机政策守恒属性测试与 `Criterion` 性能基准。
- **`crates/sim-pomdp`**: 编译期 POMDP 观测隔离层、`schemars + jsonschema 0.63` 强参数校验与 `rmcp 3.11` MCP Tool 协议封装。
- **`crates/sim-ai`**: `genai 0.7.5 + Tokio 1.54` 统一异步多模型调度（Gemini / GPT / DeepSeek）与多目标帕累托竞技场。
- **`crates/sim-data`**: `Arrow/Parquet 60` 列式轨迹写入、`DataFusion 56` SQL 历史回溯引擎与 `rusqlite 0.43` 实验元数据索引。
- **`crates/sim-ui`**: `GPUI Kit 0.11.0 + GPUI Fast 0.1.19` 零拷贝原生桌面壳层（暗墨 `#131518` / 温棉 `#F1EEE7` 主题）+ `wgpu 30.0.2 + WGSL` 空间通道渲染器（含优雅回退探针）。
- **`crates/sim-py`**: `PyO3 0.30 + maturin` 绑定，供 Python 3.15 + NumPy 2.5 + SciPy 1.18 运行特征事实与敏感性校验。

## 本地运行与测试

```bash
# 运行 nextest / proptest 验证 i128 绝对守恒
cargo nextest run -p sim-core -p sim-pomdp

# 启用 HiGHS 2.4 求解器
cargo test -p sim-core --features highs-lp

# 运行 Criterion 240 期吞吐性能基准
cargo bench -p sim-core

# 启动原生桌面壳层烟雾测试
cargo run -p sim-ui
```
