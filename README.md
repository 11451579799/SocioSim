# SocioSim

SocioSim 是一个按月推进的社会经济模拟器。Rust 引擎用 `i128` 定点账本记录部门间的支付、贷款与分配。浏览器工作台和原生桌面端共用引擎，支持政策试点和策略对照。

## 启动工作台

Windows 上先安装 Rust 工具链、MSVC C++ Build Tools、Node.js 和 npm。在仓库根目录运行：

```powershell
npm ci --prefix frontend
.\start_sociosim.ps1
```

启动器构建 React 前端和 Rust 服务，默认打开 [本地工作台](http://127.0.0.1:8787/)。`-Port` 可以更换端口，`-NoBrowser` 只启动服务。前端开发时可单独运行 `npm --prefix frontend run dev`，Vite 将 API 请求代理到本机 8787 端口。

在竞技场的「AI 提供方」设置兼容服务的 Base URL、模型 ID 和可选密钥，即可使用 AI 决策、实时接管和隔离对照。密钥保存在当前服务进程内存中。请求格式见 [Web API 契约](web/API_CONTRACT.md)。

## 项目结构

| 目录 | 职责 |
| --- | --- |
| `crates/sim-core` | 十二行业生产、存量流量一致账本、空间物流、政策规则和 OGAS 求解 |
| `crates/sim-pomdp` | 带观测噪声的公共报告、政策试点和模型工具调用校验 |
| `crates/sim-ai` | 模型适配、流式决策和策略评测 |
| `crates/sim-data` | Arrow/Parquet 轨迹、DataFusion SQL 查询和 SQLite 元数据 |
| `crates/sim-web`、`frontend` | 本地 HTTP/SSE 服务和 React 工作台；服务优先加载 `frontend/dist`，也支持 `web/` 静态版 |
| `crates/sim-ui` | GPUI 原生桌面端和 wgpu 渲染 |
| `crates/sim-py` | PyO3 扩展，提供基线推演和市场与 OGAS 的对照结果 |

## 测试与校准

```sh
cargo test --locked -p sim-core -p sim-pomdp -p sim-ai -p sim-data -p sim-web --lib
npm --prefix frontend run build
cargo run --locked -p sim-web -- --smoke
cargo run --locked -p sim-ui -- --smoke
cargo run --release --locked -p sim-core --example smm_calibrate -- --suite reality_anchored
```

运行 `cargo run -p sim-ui` 打开原生窗口。可选的 HiGHS 求解器通过 `cargo test -p sim-core --features highs-lp` 验证，性能基准通过 `cargo bench -p sim-core` 运行。校准输入和历史结果见 [实验清单](analysis/MANIFEST.md)。

策略基准可在本地用模拟响应生成记录并回放。在 `--out` 中指定尚不存在的路径。

```sh
cargo run --locked -p sim-ai --example policy_benchmark -- --mock --out target/policy-benchmark-mock.json
cargo run --locked -p sim-ai --example policy_benchmark -- --replay target/policy-benchmark-mock.json
```
