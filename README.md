# SocioSim

SocioSim 同时是大模型跨期宏观治理评测场（**SocioSim-Bench**），也是计划、市场与算法配置在同一物理和信息条件下的对照实验台。

最初动念头写这个东西，是因为看多了把宏观部门拆开单独算、或者用浮点数跑几十期就出现账面漏水的玩具模型。于是干脆把生产、工资、信贷、税收、空间物流和政治反馈全塞进同一个按月结算的时间步里——底层全部用 `i128` 定点账本（Stock-Flow Consistent），每一笔跨部门支付、贷款发放与分配在账面上必须严格守恒，少一分钱都能抓出来。

整体上是 Rust 仿真后端 + React 浏览器工作台的组合。

## 先跑起来看看

### 方式 A：Windows 11 安装包（免装编译环境）

从 [Releases](https://github.com/11451579799/SocioSim/releases) 下载 `SocioSim-Setup-<ver>.exe`（单文件离线版）或 `SocioSim-Setup-<ver>-Thin.exe`（<80 KB 超薄在线版），双击即可完成安装并打开工作台，无需 Docker 或 Rust/Node 环境。构建细节见 [packaging/win11/README.md](packaging/win11/README.md)。

### 方式 B：从源码启动

依赖环境：
- Rust 工具链（`edition = "2024"`）；Windows 下需安装 MSVC C++ Build Tools
- Node.js 20+ 和 npm

**Windows (PowerShell)**：

```powershell
npm ci --prefix frontend
.\start_sociosim.ps1
```

`start_sociosim.ps1` 会自动加载 MSVC 环境、构建 `frontend/dist` 与 `sim-web`，就绪后自动打开 `http://127.0.0.1:8787/`。常用参数：
- `-Port 9000`：换端口启动
- `-NoBrowser`：只起后端，不自动弹浏览器
- `-Rebuild` / `-Restart`：强制重编或重启已有实例

**Linux / macOS**：

```bash
npm ci --prefix frontend
./start_sociosim.sh
```

支持 `--port 9000`、`--no-browser`、`--rebuild`、`--restart`。

> Windows 开发者若自己在终端直接敲 `cargo test` / `cargo run`，有时会遇到 `cc-rs` 找不到 `cl.exe`，或中文系统下 MSVC 输出 GBK 导致构建脚本异常。参照 `start_sociosim.ps1` 先执行一次 `vcvars64.bat` 并设置 `$env:VSLANG = "1033"` 即可；同时建议把 `target/` 加入 Windows 安全中心排除项，避免实时扫描锁定 `.a` 静态库。

平时改前端页面时，可以开着后端服务，另起一个终端跑 Vite 热更新（API 请求会自动代理到本机 `8787` 端口）：

```powershell
npm --prefix frontend run dev
```

## 工作台里有什么

进页面后，顶部可以在六个视图之间切换，对应从宏观操控到中观传染的不同观察切面：

- **政经指挥（Cockpit）**：主控台。调税率、信贷和分配参数，手动注入外生冲击，旁边实时盯着国民经济账本是否严格配平。
- **宏观行情（Terminal）**：按月跟踪宏观指数和基本面估值，对照十二个产业部门的价格走势与劳动价值。
- **空间与消融（Spatial）**：查看六条运输走廊的物流负荷、部门间投入产出关系，以及关掉某些机制后的消融对照。
- **竞技与回溯（Arena）**：
  - 把不同分配制度放在同一套物理和信息条件下跑对照；
  - 内置 DataFusion SQL 面板检索 Parquet 历史月报，支持接外部大模型做实时政策接管；
  - **Benchmark 天梯与历史验证**：导入 `bench_suite` 生成的 `summary.json` 或 Phase A 历史验证 `quarters_*.csv`，直接查看多模型天梯榜、政策倾向四象限散点图（Policy Fingerprint）、多模型轨迹叠加、思维链决策日志及历史现实数据曲线对照。
- **混沌实验室（Chaos）**：把非线性子模型从完整账本里抽出来，单独调世界公理参数，观察轨迹稳定性与分岔点。
- **中观传染（Contagion）**：在供应冲击下对比不同信用政策，顺着双边账款网络追查逾期发票和银行减值的逐层扩散。

若要接入大模型跑实时接管，在「竞技与回溯」的 **AI 提供方** 里填入兼容 OpenAI 格式的 Base URL、模型 ID 与密钥即可。密钥仅驻留当前服务进程内存，不写盘。接口约定见 [web/API_CONTRACT.md](web/API_CONTRACT.md)。

## 历史情景验证与反过拟合检验

使用冻结参数套件 `reality_policy_candidate`（3 种子 `[1, 2, 42]`、全场景零参数重调、共 **5,508** 次 `i128` SFC 守恒校验全部 **`0` 误差**），引擎复现了以下宏观传导机制（完整报告与 CSV 见 [analysis/calibration/phase_a_verification/REPORT.md](analysis/calibration/phase_a_verification/REPORT.md)）：

| 场景 | 对比轨道 | 就业最大降幅 (pp) | 实际 GDP 最大降幅 (%) | 关键形态 / 机制 |
| --- | --- | ---: | ---: | --- |
| **2008 金融危机**（仅输入滞后 NFCI） | 历史真实 (BEA/BLS) | -4.60 (`2009Q4`) | -3.98 (`2009Q2`) | 恢复：就业 `2014Q2` / GDP `2010Q3` |
| 2008 金融危机 | 模型：冻结政策 (3种子均值) | -3.29 (`2009Q4`) | -5.24 (`2009Q2`) | 谷底季度精确命中；恢复 `2013Q4` / `2011Q1` |
| **2020 留出事件**（反过拟合机制拆解） | 仅滞后 NFCI 金融冲击 | -0.50 | -0.66 | 金融冲击未强行拟合疫情暴跌（无过拟合） |
| 2020 留出事件 | 3 个月全球需求衰退 / 供应链中断 | -1.25 / -1.29 | -4.84 / -1.16 | 外需冲击主导 GDP 下行；断链推动滞后 CPI `+6.47%` |
| **1970s 风格化能源滞胀**（12m 能源禁运） | 模型：冻结政策 / Taylor1993 | -1.59 / -1.89 | -2.54 / -6.86 | 产出下行同时 CPI `+12.74%`、进口价 `+52.29%` |

一键复现全部验证报告与 CSV：

```powershell
cargo run --release --locked -p sim-core --example phase_a_verification
```

## SocioSim-Bench v1：多模型并发治理评测

[crates/sim-ai/examples/bench_suite.rs](crates/sim-ai/examples/bench_suite.rs) 提供统一的多模型跨期宏观治理评测套件：

- **4 个压力场景**：`financial_crisis`（金融危机）、`stagflation`（能源滞胀）、`ai_automation`（AI 自动化转型）、`noisy_fog`（观测噪声迷雾）
- **3 个确定性基线**：无为而治（政策冻结 `0.00` 分锚点）、经典规则（Taylor + 反周期财政）、OGAS 算法计划
- **4 轴政策倾向指纹（Policy Fingerprint）**：市场↔管制、鹰派紧缩↔鸽派刺激、再分配倾向、调节强度
- **工程特性**：双层 Tokio 并发限流、单任务原子落盘与断点续跑、支持 `reasoning_effort` 与厂商 `extra_body` 思考开关对照、解析失败修复重试与合格率门槛（DNF），以及 **零 API 密钥离线精确复现**（逐 tick 校验 `0_i128` SFC 守恒）

```powershell
# 1. 本地零 API 演示并生成 summary.json + leaderboard.md
cargo run --locked -p sim-ai --example bench_suite -- --mock-demo --out target/bench-demo

# 2. 对任意历史评测目录做零 API 离线精确回放与 SFC 守恒验证
cargo run --locked -p sim-ai --example bench_suite -- --replay-dir target/bench-demo

# 3. 接真实多模型并发评测（参照 analysis/benchmarks/bench_config.example.json 配置）
cargo run --release --locked -p sim-ai --example bench_suite -- --config analysis/benchmarks/bench_config.example.json --out target/bench-live
```

生成的 `summary.json` 可直接拖入工作台 **竞技与回溯 → Benchmark 天梯与历史验证** 面板进行交互式对比。

## 目录结构

| 目录 | 说明 |
| --- | --- |
| `crates/sim-core` | 核心引擎：12 部门生产、SFC `i128` 定点账本、空间物流、政策时滞、政治反馈、IRF 与 OGAS 求解 |
| `crates/sim-pomdp` | 带观测噪声的公共统计报告、政策试点封装与工具调用校验 |
| `crates/sim-ai` | OpenAI 兼容模型适配、流式决策、`reasoning_effort`/`extra_body` 思考控制与 SocioSim-Bench 评测套件 |
| `crates/sim-data` | Arrow / Parquet 轨迹记录、DataFusion SQL 查询与 SQLite 元数据 |
| `crates/sim-web` | Axum 本地 HTTP / SSE 服务，驱动引擎并托管前端静态资源 |
| `crates/sim-py` | PyO3 扩展，方便在 Python 脚本里做基线推演与制度对照 |
| `frontend` | React + Vite + TypeScript 工作台（ECharts / Lightweight Charts / Three.js） |
| `analysis` | 校准报告、Phase A 历史验证产物、Benchmark 示例配置与复现清单 |
| `docs` | 学派映射、校准协议与设计参考文档 |
| `packaging/win11` | Windows 11 原生单文件 / 超薄在线安装包构建脚本 |

## 测试、校准与打包

改完代码后建议先跑基础体检：

```powershell
cargo test --locked -p sim-core -p sim-pomdp -p sim-ai -p sim-data -p sim-web --lib
npm --prefix frontend run build
cargo run --locked -p sim-web -- --smoke
```

进阶校准与基准：

```powershell
# 锚定现实数据的 SMM 校准
cargo run --release --locked -p sim-core --example smm_calibrate -- --suite reality_anchored

# 带 HiGHS 线性规划求解器的测试
cargo test -p sim-core --features highs-lp

# 性能基准
cargo bench -p sim-core

# 工作台连续推演（Node.js 22.18+，Linux / macOS 去掉 .exe）
cargo build --release --locked -p sim-web
node frontend/bench-step.mjs target/release/sim-web.exe

# 本地构建 Windows 11 原生单文件安装包（产物在 packaging/win11/out/）
.\packaging\win11\build-installer.ps1
```

推演基准会在独立的本地端口启动两个会话。默认对比同一版本的全量和增量响应，也可将旧版可执行文件路径作为第二个参数。两边从相同种子出发，分别在第 24、240、960 月后连续单步 51 次。脚本检查每步账本守恒和每组结束时的完整快照，报告包含本地 HTTP、JSON 解析与历史合并的中位耗时和平均响应字节数。计时不含图表渲染。

常规运行和测试可直接使用仓库内的数据。如需 V5 工资探针、历史基线或企业间资金池的 12 份逐月原始 CSV，在项目根目录运行 `tar -xkf analysis/trajectories.tar.xz` 即可恢复原路径。校验方法和其他实验的重跑命令见 [analysis/MANIFEST.md](analysis/MANIFEST.md)。

## 模型范围与已知边界

- **单国小开放经济体近似**：外部冲击通过进口价格、外需与金融条件外生注入，当前尚未包含多国博弈与内生汇率套利联动。
- **中观分层主体建模**：生产层为 12 产业部门 + 6 条空间运输走廊 + 账款信用网络，居民层采用收入分层代表性主体，而非百万级个体微观 ABM。
- **机制对照而非投资预测**：历史情景验证用于检验宏观传导链、谷底节奏与政策反事实方向，不构成对现实金融市场或资产价格的预测。

## 开源协议

[MIT](LICENSE)
