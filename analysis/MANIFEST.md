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

## 为什么 G1 的哈希三份相同

`baseline_reference.csv`（信贷锚落地前）、`baseline_actual.csv`（三轴落地后）、`baseline_actual_credit_anchor.csv`（信贷锚落地后）三者逐字节相同，即 `024c7cc1…`。这同时证明三件事：三条新轴在默认值下中性、信贷锚默认 Off 时不改变任何既有轨迹、前端镜像与序列化路径没有改动载荷。
