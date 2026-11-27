# SocioSim Native — Antigravity Agent 交接文档

> **交接目标**：让接手 Agent（Antigravity）在 30 秒内完整掌握项目愿景、锁定技术栈、本地踩坑记录、当前精确构建状态、不可违背的架构红线与下一步执行顺序，实现零上下文损耗无缝续接。

---

## 1. 项目定位与核心设计原则

本项目（**SocioSim Native**）是一个高拟真社会经济模拟系统，兼具双重目标：
1. **主流大模型评测基准**：接入 Gemini、GPT、DeepSeek 等通用大模型作为社会资源分配者，考核其在部分可观测（POMDP）与非平稳冲击下的跨期治理能力。
2. **OGAS 控制论计划可行性验证**：在相同物理底层与信息摩擦条件下，将纯算法线性规划（Kantorovich / HiGHS OGAS）、大模型微操与市场/凯恩斯/鞍钢参与制进行公平横向对照。

### 核心建模公理（严禁偏离）
- **无预设体制开关**：不存在 `enum Regime` 或 `if regime == ...` 分支；一切治理模式均由 **24 维连续政策原语向量（`PolicyPrimitives`）**平滑驱动。
- **改革与运行硬成本**：单期剧烈改制触发非对称二次凸调整成本与 Blanchard–Kremer 组织协同断层（休克疗法 vs. 渐进双轨）；不同模式各自承担常驻物理成本（中央计划的行政编制与 OGAS 算力能耗、自由市场的交易与金融中介抽水、M 型地方分权的重复建设与割据外部性）。
- **物理与会计绝对守恒**：12 行业 OECD ICIO 校准动态 KLEMS 投入产出矩阵 + Godley–Lavoie 复式存量—流量一致（SFC）账本，采用 **`Money(i128)` 定点数（`1.0 == 1_000_000`）**，每期强制断言 **`net_financial_assets == 0_i128`**。
- **经实证检验的马克思主义客观规律**：垂直整合劳动价值锚 $v_t = l_t(I - A_t - D_t)^{-1}$、两大部类（Dept I / Dept II）再生产平衡、资本有机构成深化与一般利润率趋向下降（TRPF）及反作用因素、产业后备军古德温周期、资本集中垄断。
- **编译期 POMDP 观测隔离**：`PomdpEnvironment` 私有封装 `SimulationEngine`，向外部大模型仅暴露含策略性谎报（Weitzman 棘轮效应 + Kornai 软预算约束）的宏观报表、工业用电/货运物理遥测与非结构化舆情弱信号。

---

## 2. 锁定技术栈（2026 Full Native Rust Stack）

**严禁引入 Electron、Tauri、WebView2、Node.js 或任何 JS/React 前端。**

| 层级 | 锁定选型 | 关键说明 |
|---|---|---|
| 核心语言 & 并行 | Rust 1.100.0 + Edition 2024；Rayon 1.12 + Tokio 1.54 | 确定性演化（`ChaCha8Rng`），禁止阻塞渲染线程 |
| 会计精度 | `i128` Fixed Point (`Money`) + `rust_decimal` | 绝对零误差整数守恒 `== 0_i128` |
| 数学 & 优化 | `faer 0.24`（关闭默认特性，仅 `std` + `rayon`）；`HiGHS 2.4`（`--features highs-lp`） | `faer` 求解器 Trait 为 `faer::linalg::solvers::Solve` |
| 空间与图网络 | `petgraph` + `geo` + `rstar` | 5 区域空间物流拓扑与运力约束 |
| AI 与隔离协议 | `genai 0.7.5` + `rmcp 3.11` + `schemars` + `jsonschema 0.63` | 强 Schema 校验 + MCP Tool Server |
| 数据与持久化 | `DataFusion 56` + `Arrow/Parquet 60` + `rusqlite 0.43` | 列式历史回溯与 SQL 切片分析 |
| 原生桌面 UI | `GPUI Kit 0.11.0` + `GPUI Fast 0.1.19` + `wgpu = "=30.0.1"` + WGSL | 暗墨 `#131518` / 温棉 `#F1EEE7` 双主题；`wgpu` 需优雅回退 |
| 科研与测试 | `PyO3 0.30` + `maturin`；`nextest` + `proptest` + `Criterion`；`cargo-dist` | Python 3.15 + NumPy 2.5 + SciPy 1.18 验证 |

---

## 3. 本地环境、目录结构与当前精确状态

- **本地项目根目录**：`D:\DevEnvironment\project\socio-sim-native`
- **工作区 6 个 Crate（单向依赖，严禁打破）**：
  - `crates/sim-core`：核心仿真、i128 SFC、faer KLEMS、petgraph 空间图、HiGHS OGAS、马克思主义指标、proptest & Criterion。
  - `crates/sim-pomdp`：编译期观测隔离、策略性谎报、`schemars`/`jsonschema` 校验与 `rmcp` 工具协议。
  - `crates/sim-ai`：`genai` 异步多模型分配器（Gemini/GPT/DeepSeek）+ 帕累托竞技场。
  - `crates/sim-data`：Arrow/Parquet 60 + DataFusion 56 + SQLite 0.43。
  - `crates/sim-ui`：GPUI Kit 原生桌面壳层 + `wgpu` 空间通道渲染器。
  - `crates/sim-py`：PyO3 0.30 科研扩展绑定。

### 已踩并定位的 3 个本地环境坑（请勿重踩）
1. **`wgpu` 版本冲突（已解决）**：`gpui-fast-wgpu 0.1.19` 锁死 `wgpu = "=30.0.1"`，根 `Cargo.toml` 必须保持 `wgpu = "=30.0.1"`。
2. **`faer 0.24.4` 特性与 Trait（已解决）**：根 `Cargo.toml` 必须保持 `faer = { version = "0.24", default-features = false, features = ["std", "rayon"] }`（关闭默认的 `npy` 特性，避免拉入 `stacker`）；`crates/sim-core/src/sectors.rs` 第 1 行需为 `use faer::linalg::solvers::Solve;`。
3. **Windows 中文 MSVC 触发 `cc 1.11.3` 非 UTF-8 Panic（环境级待确认）**：
   - 现象：编译带 C 源码的依赖（`stacker`、`aws-lc-sys`、`rusqlite`）时，`cc-1.11.3` 因中文 `cl.exe` 输出 GBK 字节而在控制台模式 panic（`Windows stdio in console mode does not support writing non-UTF-8 byte sequences`）。
   - **解决方式**：确保 Visual Studio 2026 (v18) BuildTools 安装了 **英语 (English) 语言包** + **Windows 11 SDK**，并在 Developer PowerShell 中设置 `$env:VSLANG = "1033"`（或改用 `$env:CC = "clang-cl"`）。

### 当前精确测试状态
- `sim-core` 已成功编译，且 **`proptest_exact_i128_conservation_under_arbitrary_policies` 已 PASS（0.875s）**。
- `exact_i128_sfc_conservation_over_240_ticks` 上次运行触发 `assert!(rep.real_gdp > 40.0)`（有效需求系数偏低导致长期萎缩，账本守恒未报错），需在 `crates/sim-core/src/engine.rs` 应用以下 3 行稳态校准并重跑验证：
  - `public_inv_bill` 系数由 `* 0.25` 改为 `* 0.45`
  - `c_high` 改为 `.mul_rate(0.65)`
  - `c_low` 改为 `.mul_rate(0.14)`
- 其余 5 个 Crate（`sim-pomdp`, `sim-ai`, `sim-data`, `sim-ui`, `sim-py`）尚未在英语 `VSLANG=1033` 环境下跑通 `cargo check` / `cargo nextest`。

---

## 4. 不可违背的 6 条工程红线（与 `AGENTS.md` 一致）

1. **绝不降级 `Money(i128)` 为 `f64`**，绝不放宽 `assert_exact_conservation() == 0_i128`。
2. **绝不击穿 `PomdpEnvironment` 私有封装**，禁止向 LLM / MCP 暴露隐藏弹性、产能或未来冲击种子。
3. **绝不写 `if regime == ...` 硬编码体制分支**，一切通过 `PolicyPrimitives` 连续响应。
4. **严格确定性演化**：禁止 `thread_rng()` 与无序 `HashMap` 迭代影响数值；Rayon 并行必须按 `agent_id` 派生确定性子种子并顺序归约。
5. **不盲猜前沿 Crate API**：遇到编译报错先读 `~/.cargo/registry/src/` 真实源码或 `cargo doc`。
6. **每次提交前门禁**：`cargo fmt --all -- --check` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo nextest run -p sim-core -p sim-pomdp`。

---

## 5. 接手后的执行路线（M0 → M5）

- **立即执行（M0 收尾）**：
  1. 清理根 `Cargo.toml` 3 条未使用字段/依赖警告（移除未用的 `geojson` 或按需使用、`rust-version`/`authors` 警告，以及 `sim-core/Cargo.toml` 暂未使用的 `ndarray`）。
  2. 确认 `crates/sim-core/src/engine.rs` 稳态需求校准已应用，跑通 `cargo nextest run -p sim-core` 全绿。
  3. 在 `$env:VSLANG = "1033"`（或 `clang-cl`）环境下依次跑通 `sim-pomdp`、`sim-ai`、`sim-data`、`sim-ui`、`sim-py` 的 `cargo check` 与单元测试，查阅本地 registry 源码修齐 2026 前沿 Crate 的精确 API 签名。
- **M1**：在 `sim-core` 新增 `finance.rs`（Brock–Hommes 异质信念股市 + BGG 金融加速器 + `stock_market_openness` 连续开关）。
- **M2**：在 `sim-core` 新增 `demographics.rs`（Leslie 年龄转移矩阵 + 4 档离散技能错配与再培训滞后）。
- **M3**：在 `sim-core` 新增 `ecology.rs`（DSK 碳损伤与泊松灾害）+ `politics.rs`（Epstein 怨恨罢工 + Peters 官僚执行衰减）。
- **M4**：完善 `sim-pomdp` 局部试点探针 `launch_pilot_experiment` + `rmcp` MCP Server + `sim-ai` 120 期异步多模型竞技评测与 Parquet/DataFusion 落盘。
- **M5**：完善 `sim-ui` GPUI Kit 六大原生工作台（社会治理控制台、经济数据工作台、区域动态地图、LLM 竞技评测、历史回溯系统、实验参数编辑器）与 `wgpu` 空间渲染回退。

---

## 6. 给反重力（Antigravity）的开场启动 Prompt（直接复制）

> 请先完整阅读当前仓库 `D:\DevEnvironment\project\socio-sim-native` 下的 `HANDOFF_ANTIGRAVITY.md` 和 `AGENTS.md`，严格遵守全部 6 条架构红线与 2026 Full Native Rust 技术栈（禁止引入任何 WebView/JS）。
>
> 请直接从 **M0 收尾** 开始：
> 1. 检查并应用 `crates/sim-core/src/engine.rs` 的 3 行稳态需求校准，运行 `cargo nextest run -p sim-core` 确认 `exact_i128_sfc_conservation_over_240_ticks` 与 `proptest` 全部通过。
> 2. 清理 `Cargo.toml` 的 manifest 警告。
> 3. 在 `$env:VSLANG = "1033"` 环境下依次跑 `cargo check` 扫平 `sim-pomdp`、`sim-ai`、`sim-data`、`sim-ui` 的前沿 Crate API 差异（必须查阅本地 `~/.cargo/registry/src/` 真实源码，不得盲猜），完成后汇报全工作区测试结果，等待我指令再进入 M1。
