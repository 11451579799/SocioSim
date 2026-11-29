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

## P1 state-led default-On audit (v4, 2026-11-28)

- Diagnostic summary: `analysis/preset_impl/v4/state_led_credit_audit.csv`, SHA-256 `955262434b28cfa6856cae8926297cf53b284bf4b447d2587563236232edd984`.
- Selected exact raw traces: `analysis/preset_impl/v4/state_led_trace_snapshots.txt`, SHA-256 `8477e1ec4290815a7adaabfb5e6d19f02d9446419b8d801aec2a87cbb15a25d9`.
- The three seed runs reproduced the prior v3 trajectory hashes; each had 20,000 exact SFC checks and max raw residual 0. Full tick-level temporary traces were used to derive the compact summary; only the summary and selected snapshot rows are retained.
- Repro command for the finalized 33-row On audit: set `VSLANG=1033` and `SOCIO_RUN_PROVENANCE=credit_anchor_default_on_v4_stateled_limited`, then `cargo run -p sim-core --example preset_suite_longrun -- analysis/preset_impl/v4/suite_20k_v4.csv`. This writes a separate v4 file and leaves v3 references unchanged.
- Explicit Off legacy test: `$env:VSLANG='1033'; cargo test -p sim-core explicit_credit_anchor_off_reproduces_legacy_131_column_trajectory`; expected 2,000 exact-SFC ticks and historical FNV `3e709264a4a3eaca`.

- `suite_20k_v4.csv` SHA-256: `67f76e61e4af7126a1a9c82d6a0f604c3e28edbb1a05e4518753c0ff441f5f18`; 33 unique config/seed rows, 660,000 exact SFC tick checks, maximum absolute raw residual 0. All 33 trajectory FNV hashes match the v3 row with the same preset and seed. Runner command: `$env:VSLANG='1033'; $env:SOCIO_RUN_PROVENANCE='credit_anchor_default_on_v4_stateled_limited'; cargo run -p sim-core --example preset_suite_longrun -- analysis/preset_impl/v4/suite_20k_v4.csv`.
- The unmodified G3 gates report GDP finite-positive 33/33, terminal nonabsorbing 18/33, regression band 15/33, overall 15/33. State-led seed 42/1/2 each passes terminal nonabsorbing but fails the regression band; the model limitation and exact sector accounting evidence are in `analysis/preset_impl/v4/README.md` and docs §11.5.3.
- Exact off-compatibility regression: `$env:VSLANG='1033'; cargo test -p sim-core explicit_credit_anchor_off_reproduces_legacy_131_column_trajectory` asserts the historical 2,000-row, 131-column FNV `3e709264a4a3eaca`; full suite `$env:VSLANG='1033'; cargo test -p sim-core` passed 53/53.
- The selected trace artifact `analysis/preset_impl/v4/state_led_trace_snapshots.txt` SHA-256 is `8477e1ec4290815a7adaabfb5e6d19f02d9446419b8d801aec2a87cbb15a25d9`; the large temporary trace logs were removed after extracting auditable rows. No engine business code or default/serde values changed in this P1 round; `engine.rs` changed only to add the explicit-Off compatibility regression.

## V5 targeted labour-mechanism rebaseline (2026-11-29)

- Fixed trials: `task_reinstatement_feedback=.005`, `real_wage_norm_adjustment=.02`; seed-42 pilot plus Legacy seeds 1 and 2 passed the unchanged strict G3 row criteria. The full 33-row shadow audit then used the pair only for `legacy` and `sfc_baseline`.
- `analysis/preset_impl/wage_task2/v5_candidates/trial_20k.csv` SHA256 `E1C12A74B64D44740C0262CD1E2E9A5A6DFEB82D55873D81BF84CFC5405939B4`; `v5_candidate_seeds12/trial_20k.csv` SHA256 `F8C3162619AF66AC873AEC4BFE5C75B94214DBFB2C9C9F2C5E1EFE2EF87F1394`.
- Shadow suite `analysis/preset_impl/wage_task2/v5_shadow_suite/suite_20k_shadow.csv` SHA256 `CA4953618A861622E319B5AFD34BBD812498D2ECAE96591DCA30C9069B294BA9`; 33 rows, 660,000 exact-SFC tick checks, max absolute raw residual 0. Six target rows pass; 27/27 other trajectory hashes match v4 by preset/seed. Overall strict result is 21/33, not a global pass. `hash_audit.csv` SHA256 `F24DD65E2D6D4D20B97F0D7A5057D080723626255CEC06FD37365E3714D9B71E`.
- New G1 outputs under `analysis/preset_impl/wage_task2/v5_baselines/` preserve all prior references. `baseline_on_zero_task_axes.csv` SHA256 `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25`, FNV `a4592aef49b922db`; `baseline_off_post_promotion.csv` SHA256 `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`, FNV `3e709264a4a3eaca`; both are 2,000 ticks × 131 columns with max exact-SFC raw residual 0. Promoted `baseline_legacy_promoted.csv` SHA256 `e176e07c406815eb890c1e189e200fa20c680b0cf97e5e637e0d81d60917c73e`, FNV `5c8405167eb5ba00`.
- The five full 2,000-row CSVs under `v5_baselines/` exceed the repository's 2 MB raw-dump limit and remain untracked: `baseline_legacy_promoted.csv` (4,332,028 bytes, SHA256 above), `baseline_off_actual.csv` (4,348,826 bytes, SHA256 `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`), `baseline_off_post_promotion.csv` (4,348,826 bytes, same SHA), `baseline_on_actual.csv` (4,379,720 bytes, SHA256 `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25`), and `baseline_on_zero_task_axes.csv` (4,379,720 bytes, same SHA). Their small `.meta` files preserve row count, schema, FNV, and exact residual evidence. The duplicate files are retained locally for provenance; historical committed reference files remain untouched.
- Repro commands and interpretation are in `analysis/preset_impl/wage_task2/v5_candidates/README.md` and `v5_shadow_suite/README.md`. Historical G1 reference files and earlier v3/v4 evidence are unchanged.

## V5 diagnostic harness provenance (2026-11-29)

- Diagnostic probe outputs under `analysis/preset_impl/v5/` (six 20,000-tick CSVs, ~48 MB) exceed the 2 MB raw-dump limit and remain untracked; regenerate with `cargo run -p sim-core --example wage_share_probe -- <out.csv> <ticks> <preset|legacy> [seed] [overrides]` (committed alongside this note). That probe asserts the exact SFC residual is zero on every tick.
- `analysis/preset_impl/wage_task2/engine_diagnostic_freeze.patch` and `analysis/preset_impl/wage_task2/wage_task2_factorial.rs` are the debug-only technology-freeze hooks used for the 2×2 discrimination; the production source was restored byte-for-byte afterwards (see `analysis/preset_impl/wage_task2/README.md`).
- `crates/sim-core/examples/wage_share_probe.rs` is the committed diagnostic that produced the pre-repair wage-share series (legacy 20,000-tick probe, six regime/indexation variants).

## V5 labor sensitivity and design sources (2026-11-29)

- `analysis/preset_impl/wage_task2/sensitivity_v5/sensitivity.csv` — ten seed-42 rows covering five distinct one-at-a-time coefficient points for Legacy and its trajectory-identical SFC baseline; each row records 20,000 exact-SFC checks. SHA-256 `DB773819B815523085B690517100535BFFC659141E01A6EB2CD72EF6EFEBB352` (2673 bytes). Regenerate by following `analysis/preset_impl/wage_task2/sensitivity_v5/README.md`: from the repository root set `$env:VSLANG='1033'`, build `cargo build -p sim-core --example wage_task2_shadow_suite`, run `target/debug/examples/wage_task2_shadow_suite.exe <output.csv> <legacy|sfc_baseline> 42 task=<task coefficient> wage=<wage coefficient>` for each of the five coefficient pairs and both presets, then merge the ten one-row outputs with one header into `sensitivity.csv`. The README gives the exact pairs and the reuse/hash checks for the shared point.
- `analysis/preset_impl/wage_task2/sensitivity_v5/README.md` — experiment design, observed values, accounting limits, source of recovered late-share metrics, and exact regeneration procedure. SHA-256 `B4CD45928F90A84FE055E89D2498288972180CAE8ED03147F9A6B745E456AB33` (5725 bytes); regenerate from the same runner commands above, then update the documentation from the resulting CSV and archived matching-hash evidence.
- `docs/calibration-protocol.md` — protocol and external-moment definitions, including the distinction between BEA's labor-share measure and the model wage-bill ratio; it also records the current Legacy/sfc_baseline coefficients. SHA-256 `632E0093AD4EF857768F8C5B630E9CAD52E1D46AC463383905B9A736013CF512` (12142 bytes). This is a maintained design document, not generated by the sensitivity runner; update manually when the protocol, field values, or source definitions change.
- `docs/schools-mapping.md` — maps implemented mechanisms to bounded school/method claims, including task-reallocation and labor-mechanism limits. SHA-256 `E6320D8EF9FD55D6AB91A65FB422EC1393808785948C7D968C8208869F930F0D` (9462 bytes). This is a maintained design document, not generated by the sensitivity runner; update manually when implementation or claim boundaries change.

Interpretation: in these five points the late-20% wage share ranges 15.618%–48.353%; at task feedback `.005`, raising wage norm adjustment `.01→.02→.04` gives 15.618%→34.107%→48.353%, while task feedback and GDP stability are non-monotone. The 34.11% observation is neither a structural constant nor a calibration target. BEA 2023's 57% (employee compensation / GDI less proprietors' income) and BLS 2026Q2's 52.8% nonfarm-business measure have different coverage from model nominal wage bills / model nominal GDP; both are scale references only. Full definitions are in the sensitivity README.

## V6 calibration data and political-economy diagnostics (2026-11-29)

- `analysis/calibration/data/raw/fred_*.csv` — twelve raw FRED CSV copies pulled 2026-11-29 with `curl` over 1990-01-01..2019-12-31 (`ECIALLCIV` starts 2001Q1, `CES0500000003` starts 2006-03 and was not used). Series: `W209RC1` (monthly compensation), `GDI` (quarterly), `A041RC1` (monthly proprietors' income), `GPDI`, `GDP`, `QUSPAM770A` (BIS credit-to-GDP), `TCU`, `UNRATE`, `ECIALLCIV`, `CP`, plus `PRS85006173` (2012=100 index, retained but not used as a share). These are external inputs, not generated by repository code; re-pull from the same FRED endpoints if the revision vintage matters.
- `analysis/calibration/smm/targets.csv` — seven data moments for the fit window 1990Q1–2009Q4 and the 2010Q1–2019Q4 holdout, with Bartlett (lag 4) standard errors. SHA-256 `4ab11b84669edc441dbfed1fd4a88c4a2776b56edc5366c84f6b72904361dd94` (1,075 bytes). Regenerate with `cargo run -p sim-core --example calibration_moments` after setting `VSLANG=1033`.
- `analysis/calibration/smm/draws.csv` — 259 evaluated parameter points (258 completed, one tick-boundary exit) with fit objective, moment values, trajectory hash, and exact SFC residual; SHA-256 `a330f098504792c7344c6d40016b084886e5da1e4cfc9fcf8206d9595e6b4d61` (91,917 bytes). Regenerate with `cargo run -p sim-core --example smm_calibrate`.
- `analysis/calibration/smm/best_moments.csv` — target vs Legacy baseline vs best-point moments for both windows; SHA-256 `c8f4511fb87cc0aff8b67dc2e8f86b4950f392988f3284a81ffa07d27bb5301a` (2,093 bytes).
- `analysis/calibration/smm/report.md` — full calibration report including the month-vs-quarter frequency sensitivity and moment definitions; SHA-256 `6eff4b6c14f267c60a2402dad20f7ee31de66d791144426174b44ab426e3b1c0` (15,082 bytes).
- `docs/calibration-report.md` — reviewer-facing summary of the same run; conclusion level is directional support only, not moment matching. SHA-256 `761417dd6c0ea07fcdd713d52f45279f717bebf876e2116d3fe5ee31f01ac0a7` (10,617 bytes).
- `analysis/preset_impl/wage_task2/v6_marxian_matrix.csv` (SHA-256 `c0b7293ed1234cd6f1e666606438ddce319588036e2e69b3685545246febec0b`, 1,513 bytes) and the nine `v6_marxian_value_gap_*.csv` files (1,540–1,553 bytes each) are the seed-42 political-economy (wire id `marxian`) mechanism trials. Regenerate with the committed `wage_share_probe` example using `preset=marxian` and the `value_gap=` / `task=` overrides; each run asserts the exact SFC residual is zero on every tick. The experimental coefficient `marxian_value_price_wage_adjustment` stays at its zero default for every preset.
- Review flags still open at this commit: the `profit_gdp_mean` data moment uses net corporate profits while the model reports a gross capital-income share; the `unemployment_ar1` data target exceeds one (non-stationary window); and the report's stated best point `#245` is not the global minimum in `draws.csv` (`#259`, objective 5,214.66 vs 5,216.67). These are recorded for the next calibration pass rather than silently adjusted.
