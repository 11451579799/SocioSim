# 分析产物清单（大文件不入库）

超过 2 MB 的原始 dump 不提交到 git（可用下列命令重跑再生）。它们的 SHA-256 记录在此，作为已验证证据的锚点；正文分析与结论均在已提交的 README / CSV 中。

## 已排除的 bulk dump

| 文件 | 大小 | SHA-256 | 再生方式 |
|---|---:|---|---|
| `analysis/phase_sweep/refined2_mechanism.csv` | 38.1 MB | `4154bde1a041d812ddd230f1b17a29222b8db2b4ae9e62cd890a9a398b534b9d` | `cargo run -p sim-core --example phase_sweep -- --mechanism-audit` |
| `analysis/phase_sweep/tick_audit.csv` | 7.4 MB | `abca02224654fb07bb72618d36c133cc8eff0bab88f1ca9a4093352e4643e2aa` | `cargo run -p sim-core --example phase_sweep` |
| `analysis/preset_impl/baseline_reference.csv` | 4.1 MB | `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` | `cargo run -p sim-core --example preset_impl_baseline` |
| `analysis/preset_impl/baseline_actual.csv` | 4.1 MB | `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` | 同上（G1 字节相等判据的两份输入） |
| `analysis/preset_impl/baseline_actual_credit_anchor.csv` | 4.1 MB | `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` | 信贷锚落地后重跑，仍然逐字节相同（锚默认 Off） |
| `analysis/credit_demand_anchor/v2/rustc_link_inputs.txt` | <1 MB | — | 链接器临时文件，无分析价值 |
| `analysis/preset_impl/baseline_off_explicit.csv` | 4.1 MB | `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` | `SOCIO_ANCHOR_OFF=1 cargo run -p sim-core --example preset_impl_baseline`（默认翻 On 后复查 Off 逐字节不变） |
| `analysis/preset_impl/v3/baseline_on_2000.csv` | 4.1 MB | `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25` | `cargo run -p sim-core --example preset_impl_baseline`（默认 On 的新 2,000 tick 基线） |

## 为什么 G1 的哈希三份相同

`baseline_reference.csv`（信贷锚落地前）、`baseline_actual.csv`（三轴落地后）、`baseline_actual_credit_anchor.csv`（信贷锚落地后）三者逐字节相同，即 `024c7cc1…`。这同时证明三件事：三条新轴在默认值下中性、信贷锚默认 Off 时不改变任何既有轨迹、前端镜像与序列化路径没有改动载荷。

## 默认闭合翻转后的哈希不变量（2026-11-28）

`credit_demand_anchor` 从默认 `off` 翻为默认 `on`（g=0.30）。翻转后的可复验要点：

| 路径 | 证据 |
|---|---|
| 显式 Off，2,000 tick | CSV SHA-256 `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`，`trajectory_fnv1a64 = 3e709264a4a3eaca` — 与翻默认前逐字节相同（`SOCIO_ANCHOR_OFF=1`） |
| 默认 On，2,000 tick | `trajectory_fnv1a64 = a4592aef49b922db`，CSV SHA-256 `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25` |
| On 基线 33 配置 × 3 seed × 20k | `analysis/preset_impl/v3/suite_20k_v3.csv`，SHA-256 `bca2498fc08bc0be5d5bb73aa066524cd7183b283d62bed21f37f42266e36d70`，660,000 tick，逐 tick exact SFC 残差 0 |
| On 四 alpha 20k | `analysis/phase_sweep/v3/longrun_v3_summary.csv`，SHA-256 `fc8ada4070bb6d4c0e7b4e21e46d79539d7fbc95b3f0648b3096ac3bddff8f18` |
| On 0.0770 × 60k | `analysis/phase_sweep/v3/longrun_v3_tail_summary.csv`，SHA-256 `9fc2084cd8924d5d6e83123e400dc8b7ffa628d3e8e4cc5e3875b2205cd7881e`；末值 GDP 28.898、失业 85.58%、回撤 92.48% |

**规则**：`trajectory_fnv1a64` 只在同一 provenance 内可比。所有 `analysis/phase_sweep/refined*.csv`、`discriminate2/` 与 §10 的 20k 表都是 `credit_anchor_default_off`；与上面任何一个 On 哈希比较都会“不等”，那不是回归。
