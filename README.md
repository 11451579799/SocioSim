# SocioSim

SocioSim 同时是大模型跨期治理的评测场，也是计划、市场与算法配置在同一物理和信息条件下的对照实验台。

最初动念头写这个东西，是因为看多了把宏观部门拆开单独算、或者用浮点数跑几十期就出现账面漏水的玩具模型。于是干脆把生产、工资、信贷、税收、空间物流和政治反馈全塞进同一个按月结算的时间步里——底层全部用 `i128` 定点账本（Stock-Flow Consistent），每一笔跨部门支付、贷款发放与分配在账面上必须严格守恒，少一分钱都能抓出来。

整体上是 Rust 仿真后端 + React 浏览器工作台的组合。

## 先跑起来看看

项目主要在 Windows 11 下开发和测试，依赖这两样环境：
- Rust 工具链（`edition = "2024"`）与 MSVC C++ Build Tools
- Node.js 和 npm

在仓库根目录执行：

```powershell
npm ci --prefix frontend
.\start_sociosim.ps1
```

`start_sociosim.ps1` 会把前端静态资源（`frontend/dist`）和 `sim-web` 服务一起编出来，就绪后自动打开 `http://127.0.0.1:8787/`。脚本留了两个顺手的参数：
- `-Port 9000`：换个端口起服务
- `-NoBrowser`：只起后端，不自动弹浏览器

> 如果你习惯自己在终端里直接敲 `cargo test` 或 `cargo run`，有时会遇到 `cc-rs` 找不到 `cl.exe`，或者中文系统下编译脚本被报错信息里的中文字符搞 panic。照着 `start_sociosim.ps1` 里的做法，先调一次 `vcvars64.bat` 再把 `$env:VSLANG = "1033"` 设上就行了。

平时改前端页面时，可以开着后端服务，另起一个终端跑 Vite 热更新（API 请求会自动代理到本机 `8787` 端口）：

```powershell
npm --prefix frontend run dev
```

## 工作台里有什么

进页面后，顶部可以在六个视图之间切，大致对应从宏观操控到微观传染的几种看盘方式：

- **政经指挥（Cockpit）**：主控台。调税率、信贷和分配参数，手动注入外生冲击，旁边实时盯着国民经济账本有没有配平。
- **宏观行情（Terminal）**：按月跟踪宏观指数和基本面估值，对照十二个产业部门的价格走势与劳动价值。
- **空间与消融（Spatial）**：看六条运输走廊的物流负荷、部门间投入产出关系，以及关掉某些机制后的消融对照。
- **竞技与回溯（Arena）**：把不同分配制度放在同一套物理和信息条件下跑对照；内置了 DataFusion SQL 面板可以翻历史月报，也能接外部大模型进来做实时接管。
- **混沌实验室（Chaos）**：把非线性子模型从完整账本里抽出来，单独调世界公理参数，看轨迹稳不稳定、在哪儿分岔。
- **中观传染（Contagion）**：在供应冲击下对比不同信用政策，顺着双边账款网络追查逾期发票和银行减值是怎么一层层传出去的。

如果要接大模型跑政策接管或策略评测，在「竞技与回溯」的 **AI 提供方** 里填好兼容 OpenAI 格式的 Base URL、模型 ID 和密钥就行。密钥只留在当前服务进程的内存里，不会写盘。接口字段约定见 [web/API_CONTRACT.md](web/API_CONTRACT.md)。

## 目录结构

早期的原生桌面端和老版纯 JS 页面已经清掉了，现在仓库里留下的东西比较集中：

| 目录 | 干什么的 |
| --- | --- |
| `crates/sim-core` | 核心引擎：12 部门生产、SFC 定点账本、空间物流、政策时滞、政治反馈、IRF 与 OGAS 求解 |
| `crates/sim-pomdp` | 带观测噪声的公共统计报告、政策试点封装与工具调用校验 |
| `crates/sim-ai` | OpenAI 兼容模型适配、流式决策与策略评测基准 |
| `crates/sim-data` | Arrow / Parquet 轨迹记录、DataFusion SQL 查询与 SQLite 元数据 |
| `crates/sim-web` | Axum 本地 HTTP / SSE 服务，驱动引擎并托管前端静态资源 |
| `crates/sim-py` | PyO3 扩展，方便在 Python 脚本里做基线推演与制度对照 |
| `frontend` | React + Vite + TypeScript 工作台（ECharts / Lightweight Charts / Three.js） |
| `analysis` | 校准报告、机制分析笔记、验证集产物与复现清单 |
| `docs` | 学派映射、校准协议与设计参考文档 |
| `packaging` | Windows 11 安装包构建脚本 |

## 测试、校准与离线基准

平时改完代码，一般先跑这三条做一轮基础体检：

```powershell
cargo test --locked -p sim-core -p sim-pomdp -p sim-ai -p sim-data -p sim-web --lib
npm --prefix frontend run build
cargo run --locked -p sim-web -- --smoke
```

想跑更重的实验或校准，可以用下面几条：

```powershell
# 锚定现实数据的 SMM 校准
cargo run --release --locked -p sim-core --example smm_calibrate -- --suite reality_anchored

# 带 HiGHS 线性规划求解器的测试
cargo test -p sim-core --features highs-lp

# 性能基准
cargo bench -p sim-core

# 用本地模拟响应生成策略评测记录并回放（--out 需要指定尚不存在的路径）
cargo run --locked -p sim-ai --example policy_benchmark -- --mock --out target/policy-benchmark-mock.json
cargo run --locked -p sim-ai --example policy_benchmark -- --replay target/policy-benchmark-mock.json
```

`analysis/` 下超过 2 MB 的原始实验 CSV 都没有放进 Git，对应的 SHA-256 校验值和重跑命令都记在 [analysis/MANIFEST.md](analysis/MANIFEST.md) 里，有需要可以按文档自己再跑一遍。

## 开源协议

[MIT](LICENSE)
