# SocioSim

这是一个按月推进的社会经济模拟器，目前由 Rust 仿真后端和 React 浏览器工作台组成。

写这个项目的初衷，是想把宏观经济里的几套账本真正串在一张能跑的桌面上：生产、工资、信贷、税收、空间物流和政治反馈都在同一个时间步里结算。为了不让浮点数累积误差把长期推演跑歪，核心引擎底层全部使用 `i128` 定点账本（Stock-Flow Consistent），每一笔跨部门支付、贷款发放与分配在账面上必须严格守恒。

## 先跑起来看看

项目主要在 Windows 11 下开发和测试。环境上需要：
- Rust 工具链（`edition = "2024"`）与 MSVC C++ Build Tools
- Node.js 和 npm

在仓库根目录执行：

```powershell
npm ci --prefix frontend
.\start_sociosim.ps1
```

`start_sociosim.ps1` 会构建前端静态资源（`frontend/dist`）和 `sim-web` 服务，并在一切就绪后自动打开 `http://127.0.0.1:8787/`。启动脚本自带两个小参数比较常用：
- `-Port 9000`：换个端口启动
- `-NoBrowser`：只起后端服务，不自动弹浏览器

> 如果你平时直接在终端里手动敲 `cargo test` 或 `cargo run` 遇到 `cc-rs` 找不到 `cl.exe` 或者编译脚本因为中文报错信息 panic，可以直接用 `start_sociosim.ps1` 里同样的思路：先拉起一次 `vcvars64.bat`，并把 `$env:VSLANG = "1033"` 设上。

做前端界面改动时，可以一边跑着后端服务，一边单独开 Vite 热更新（API 请求会自动代理到本机 `8787` 端口）：

```powershell
npm --prefix frontend run dev
```

## 工作台里有什么

打开浏览器后，顶部可以在六个视图之间切换，分别对应不同颗粒度的观察和实验：

- **政经指挥（Cockpit）**：主控台。可以改税率、信贷和分配参数，手动注入外生冲击，并实时核对国民经济账本是否守恒。
- **宏观行情（Terminal）**：按月跟踪宏观指数和基本面估值，对照十二个产业部门的价格走势与劳动价值。
- **空间与消融（Spatial）**：看六条运输走廊的物流负荷、部门间的投入产出关系，以及关闭某些机制后的隔离消融对比。
- **竞技与回溯（Arena）**：把不同分配制度放在同一起跑线上跑对照；内置了 DataFusion SQL 查询面板可以翻历史月报，也可以接外部 AI 模型进来做实时接管。
- **混沌实验室（Chaos）**：脱离完整国民账本，单独把非线性子模型拎出来调世界公理参数，观察轨迹稳定性与分岔点。
- **中观传染（Contagion）**：在供应冲击下对比不同信用政策，顺着双边账款网络追查逾期发票和银行减值是怎么一层层传出去的。

如果要接大模型来做政策接管或跑策略评测，去「竞技与回溯」里的 **AI 提供方** 设置填好兼容 OpenAI 格式的 Base URL、模型 ID 和可选密钥就行。密钥只保存在当前服务进程的内存里，不会落盘。接口字段约定见 [web/API_CONTRACT.md](web/API_CONTRACT.md)。

## 目录结构

之前早期的原生桌面 UI 和老版纯 JS 页面已经清理掉了，现在整个仓库的结构比较干净：

| 目录 | 说明 |
| --- | --- |
| `crates/sim-core` | 核心引擎：12 部门生产、SFC 定点账本、空间物流、政策时滞、政治反馈、IRF 与 OGAS 求解 |
| `crates/sim-pomdp` | 带观测噪声的公共统计报告、政策试点封装与工具调用校验 |
| `crates/sim-ai` | OpenAI 兼容模型适配、流式决策与策略评测基准 |
| `crates/sim-data` | Arrow / Parquet 轨迹记录、DataFusion SQL 查询与 SQLite 元数据 |
| `crates/sim-web` | Axum 本地 HTTP / SSE 服务，负责驱动引擎并托管前端静态资源 |
| `crates/sim-py` | PyO3 扩展，方便在 Python 脚本里做基线推演与制度对照 |
| `frontend` | React + Vite + TypeScript 工作台（ECharts / Lightweight Charts / Three.js） |
| `analysis` | 校准报告、机制分析笔记、验证集产物与复现清单 |
| `docs` | 学派映射与设计参考文档 |
| `packaging` | Windows 11 安装包构建脚本 |

## 测试、校准与离线基准

日常改完代码后，常用下面这几条命令做一轮基础验证：

```powershell
cargo test --locked -p sim-core -p sim-pomdp -p sim-ai -p sim-data -p sim-web --lib
npm --prefix frontend run build
cargo run --locked -p sim-web -- --smoke
```

如果想跑更完整的实验或校准：

```powershell
# 锚定现实数据的 SMM 校准
cargo run --release --locked -p sim-core --example smm_calibrate -- --suite reality_anchored

# 带 HiGHS 线性规划求解器的测试
cargo test -p sim-core --features highs-lp

# 性能基准
cargo bench -p sim-core

# 本地模拟响应生成策略评测记录并回放（--out 需指定尚不存在的路径）
cargo run --locked -p sim-ai --example policy_benchmark -- --mock --out target/policy-benchmark-mock.json
cargo run --locked -p sim-ai --example policy_benchmark -- --replay target/policy-benchmark-mock.json
```

`analysis/` 下超过 2 MB 的原始实验 CSV 都没有放进 Git，对应的 SHA-256 校验值和重跑命令都记在 [analysis/MANIFEST.md](analysis/MANIFEST.md) 里，有需要可以按文档里的命令自己再跑一遍。

## 开源协议

[MIT](Cargo.toml)
