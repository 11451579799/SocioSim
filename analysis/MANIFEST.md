# 分析产物清单

## 恢复已归档的原始 CSV

[trajectories.tar.xz](trajectories.tar.xz) 无损保存 6 份 V5 工资探针、5 份 V5 基线和 1 份企业间资金池审计表。所有文件的原路径与 SHA-256 见 [trajectories.sha256](trajectories.sha256)。从项目根目录执行下列命令，`-k` 会保留已有文件。只需单表时可在命令末尾追加清单中的相对路径。

```sh
tar -xkf analysis/trajectories.tar.xz
sha256sum -c analysis/trajectories.sha256
```

Windows 也可用系统自带的 `tar` 解包，然后在 PowerShell 中校验。

```powershell
foreach ($line in Get-Content analysis/trajectories.sha256) {
    $hash, $path = $line -split '  ', 2
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256 -ErrorAction Stop).Hash -ne $hash) { throw $path }
}
```

以下单独列出的早期实验文件只保留哈希与再生方式。正文分析与汇总表可直接阅读。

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
- The archive retains all five full 2,000-row CSVs under `v5_baselines/`, including the two pairs of identical references. Their small `.meta` files preserve row count, schema, FNV, and exact residual evidence.
- Repro commands and interpretation are in `analysis/preset_impl/wage_task2/v5_candidates/README.md` and `v5_shadow_suite/README.md`. Historical G1 reference files and earlier v3/v4 evidence are unchanged.

## V5 diagnostic harness provenance (2026-11-29)

- The archive preserves six 20,000-tick diagnostic CSVs under `analysis/preset_impl/v5/`. Run new probes with `cargo run -p sim-core --example wage_share_probe -- <out.csv> <ticks> <preset|legacy> [seed] [overrides]`. The probe asserts that the exact SFC residual is zero on every tick.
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

## SMM2 moment correction and single search (2026-11-29)

- New preregistration and output directory: `analysis/calibration/smm2/README.md` (7,205 bytes, SHA-256 `515DEE4332CD5988BC46E1407BBECEF2027C06DCCB83B61E65F2FF096CBAF8DB`). It freezes seven moments, HAC(4) diagonal weights, the 1990Q1–2009Q4 fit/2010Q1–2019Q4 holdout, 4-SE acceptance, and Legacy/seed42/sample timing before the search. The prior `analysis/calibration/smm/` results remain unchanged.
- Input vintage reused without download: the existing local FRED snapshot pulled 2026-11-29. Target-relevant archived file hashes are `fred_W209RC1.csv` `0EA7E1889E8FF5ADDC4B972FEDE9AF3D1BF41F08EA85462AEC70761D48E92232`; `fred_A041RC1.csv` `EA914EBD97A4DB4220038B9DFA43D29263F1DC1624DB4C983A8CD5BEB5CF3449`; `fred_GDI.csv` `D1033AE83ED445077F1D87779B3200082E609A1EF1184BCA33D5C6E831A6E4D9`; `fred_GPDI.csv` `746F8FAAC6DB403CDB6AB6BDCBE803CC4A5FD9B75DF6C56E52B037DB1DEEB746`; `fred_GDP.csv` `A75986C4A4D1BB60858FCA029C13F0782F407E0FEC5917E9BB6FE07530AE4234`; `fred_QUSPAM770A.csv` `ED06703C46EEB3231E3D7FB56C7C07B717CFDD0CEEE4B1B66DB7ADD360445D9F`; `fred_TCU.csv` `3BA5BFA45B4B0BD34EE4E406B52919538A2DEC0F9C51D3C66D054446CFC8A713`; `fred_UNRATE.csv` `5B3C0F328B09B1C75EA037994040893961779D8FE9F533864CB00AD557CC9757`; `fred_ECIALLCIV.csv` `83D4CBBAB07A8A9FA2E1F3398CC2736B5FFC91FFC92D486C66365BC3B8B7ABCC`; `fred_CP.csv` `75026215A299222DFE124DB5149C25B1341AE208891F834050048A0D9EF168F9`.
- Targets are generated only from that archived data with `$env:VSLANG='1033'; cargo run -p sim-core --example calibration_moments --offline`. `targets.csv` (1,093 bytes) SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`; 14 window/moment rows. Scored capital share is exactly the complement of the existing BEA/model labor-share definitions; labor share is not also scored. `CP/GDP` and unemployment AR(1) are diagnostics only; unemployment level mean and population SD replace nonstationary AR(1) as scores.
- One completed SMM2 search command: `$env:VSLANG='1033'; cargo run -p sim-core --example smm_calibrate --offline`; 261 rows, 178 complete and 83 time-budget exits at ticks 515–599. The successful runs each completed 600 monthly exact-SFC checks, total 106,800, max absolute raw residual 0. Best global scored row #253 (`profile_plus`) fit objective 7,394.422817991372; baseline 19,012.777783; holdout 17,462.196310 vs baseline 92,114.568632. Fit/holdout 4-SE counts are 1/7 and 0/7. This is a failed preregistered match, not an accepted calibration.
- SMM2 artifacts: `targets.csv` (1,093 bytes, SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`) and `draws.csv` (106,113 bytes, SHA-256 `3752079B31DD7E280E074C88C7B73FBDE85A3380C8D37E391AA8D4AC8FED0057`), `best_moments.csv` (2,099 bytes, `5D9F031B5842BBDF1B4BF5BCAD48D52D9A2A4476CB57D8098475A863D7BFACB8`), and `report.md` (6,238 bytes, `B27D878DD6FE38CA946F107475B62E550C617534EB587E133A5FA577BC932355`). The report flags each moment/window against 4 HAC SE. No large output was generated.
- `docs/calibration-report.md` appends the SMM2 specification/result and retains historical W1 notes; updated SHA-256 `E9AAEDE0AB4DFE1642275D5C23BF8F438F727772AA0B377676C4A37E5BC194F6`. The global-min error in W1 is quantified: #259 `profile_plus` beats reported #245 by `2.007458174798` and changes only `credit_target_gearing` by `+0.0025`. SMM2 is not directly comparable because the scored moments changed.

## V7 Marxian labor-demand screen (2026-11-29)

- Added five zero-default, serde-defaulted, Marxian-only controls in `crates/sim-core/src/physics.rs` and the lagged-shortfall realization paths in `crates/sim-core/src/engine.rs`: planned-output orders, labor intensity, labor retention, post-technology direct-labor floor, and paid administrative/public jobs. Added `marxian_employment_shortfall_channels_are_opt_in_exact_and_regime_scoped`; `cargo test -p sim-core` completed 57/57. Defaults and the six physics presets were not promoted or tuned.
- Preregistration, results and reproduction: `analysis/preset_impl/wage_task2/v7/README.md` (7,338 bytes, SHA-256 `F61DDA48530650081B7C64778D282E9529ABC3274EFC724E161EBA29F15DFA30`). Five single candidates plus seed-42 baseline: `singles/trial_20k.csv` (2,103 bytes, SHA `60CBCF7D5F52C53C1066E8E291D3DA39B5B3EBDA524C3D560252A7836FE2817D`) and sampled trace `singles/trial_trace.csv` (35,395 bytes, SHA `C4594E8A56E6DFC579F588F876E31FA13230CB8B9335D6A39FAD200AB8BE87C8`). Each row has 20,000 exact-SFC checks, raw residual zero; all five channels fail strict G3.
- Preregistered ranking selected direct-labor floor `.15` plus public jobs `.05`. Three-seed combination: `combination/trial_20k.csv` (1,248 bytes, SHA `76DCA2B7C276F05B3016D480139B9D0613A90F6E11FD9E7844F524841EF82D39`), sampled trace `combination/trial_trace.csv` (17,252 bytes, SHA `8C0F86F185997A247620A8DECBCE6856EA52CCF9B449B7A574229049BBD2D0BA`). All 60,000 per-tick checks have raw residual zero; the combination raises terminal wage share above 1% and employment, but all three rows fail the original GDP ±10% and unemployment ±5pp drift gates. No preset default promotion.
- Neutral-default invariant recheck: `suite_20k_v7.csv` (33 rows, 18,841 bytes, SHA-256 `A7187E6DE27A9BA3BE2B9708F619E0751AF3AE6F263EA4B0E9B773BA758021C7`) covers 11 configurations × seeds 42/1/2, 660,000 exact-SFC checks, max raw residual zero. All 33 hashes match by key: v5 shadow for Legacy and `sfc_baseline`, v4 for the other nine; original G3 remains 21/33, no gate was relaxed.
- `hash_audit_v7.csv` (33 by-key FNV comparisons and SFC rows, SHA-256 `7DF7C75430233D41F272DF4B38FC8C78475556ED0DC6BF21DC912F6A10A66B36`) makes the reference source and each match explicit.
- Explicit-zero G1 outputs are emitted under ignored `target/wage_task2_v7/`: On legacy mechanisms forced to zero is 2,000×131, SHA-256 `8EE9C0034335FD607463A9013B9ECD7F6CACD42BFD108647E8BC1DD6EDDCCA25`, FNV `a4592aef49b922db`; CreditDemandAnchor Off is 2,000×131, SHA-256 `024C7CC1DC52F8CB90844B7E534C35904AECF1BCECA418C57415EFD79848A734`, FNV `3e709264a4a3eaca`. Both retain exact zero ledger residuals. Large output remains in ignored target; no prior reference CSV was overwritten.

## SMM3 fixed-horizon search (2026-11-29)

- `analysis/calibration/smm3/` contains the preregistration/run protocol (`README.md`, 6,585 bytes, SHA-256 `51DBC5635EE1BB581B6C152F8C56DDF9DE4308CD9C7D6B720E2920033556C5F6`), frozen targets (`targets.csv`, 1,093 bytes, SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`), one search ledger (`draws.csv`, 126,136 bytes, SHA-256 `94CEC315B23D99BB6B761DCF64CDC26E2C78E4BD34956335A3A8BC26BBB022E2`), best-moment table (`best_moments.csv`, 2,099 bytes, SHA-256 `A85F48983CF17465E8F9948B4193688565ECFE38C162FDC0E14FF390742E57A5`), and report (`report.md`, 6,680 bytes, SHA-256 `87DE5B7E9A364006B839A893AFE647159C319B944474EDF5396AE97C1BF1386B`). No artifact exceeds 2 MB.
- Commands, each run once: `$env:VSLANG='1033'; cargo run -p sim-core --example calibration_moments --offline` and `$env:VSLANG='1033'; cargo run -p sim-core --example smm_calibrate --offline`. Target bytes match SMM2. The SMM3 search completed 259/259 candidates × 600 months = 155,400 monthly exact-SFC checks, max absolute raw residual 0; elapsed 174.150 s, with no wall-clock censoring. Best fit objective 7,163.567848118225; holdout objective 19,119.659193. The preregistered 4-SE rule fails (fit 2/7, holdout 0/7); this is a diagnostic search, not a successful moment match. Details and parameter vector are in `analysis/calibration/smm3/report.md`.

## Steady-state employment diagnostic (2026-11-29)

- Observer-only diagnostic for stock commit `10b5ebe`, performed from an isolated `git archive` source copy; no production engine changes were left in the worktree. Fixed seed 42/default policy and ablation, CreditDemandAnchor On=.30, Legacy and KeynesianSfc, 20,000 ticks per case; each preset has baseline plus government-consumption `.14→.18` and planned direct-labor `×1.5` one-factor cases. Every one of six trajectory fingerprints matches the V7 seed-42 reference; each pass has 120,000 exact per-tick SFC checks, raw residual 0. The corrected 4,000-tick window is ticks 16,001–20,000; the initial terminal-20 snapshots remain under `terminal20_snapshot/` and are clearly separated in the README.
- Reproduction protocol: `analysis/calibration/steady_state/README.md` (21,532 bytes, SHA-256 `D77CCA85082C0CDDCA94EA624A2C5EE61087D4492F3D4351541E1F08BE70182A`) and `PROTOCOL.md` (2,602 bytes, SHA-256 `D5B0BDE67C09CA39D9671AD2050DA2F590F377B7FE472D1A6783B9F93861E90D`). The isolated command chain is recorded in the README: archive commit `10b5ebe`, instrument only `target/steady_state_probe_source`, build `$env:VSLANG='1033'; cargo build --offline --locked -j 2 -p sim-core --example steady_state_probe --manifest-path target/steady_state_probe_source/Cargo.toml --target-dir target`, then run `run_probe.py` into `target/steady_state_last20percent_run` and `summarize.py` into `analysis/calibration/steady_state`. Six raw NDJSON tapes (~51 MB each) remain ignored under target; checksums and byte lengths are in `raw_archive_index.csv` (782 bytes, SHA-256 `D9EB8C3AD4EFDAF694138F4804A7A9EC94E8EF8DDE7EC68A6DD4CAB41CD730CB`), and are reproducible without committing raw dumps.
- Corrected all-tick outputs: `summary.csv` (16,150 bytes, SHA-256 `A921766B972697D7009D4D05DBD5374307BA24851F0F25EBC699E75EC87F6D50`), `sector_summary.csv` (33,229, `DC09E81864A0A5ED524D438F222AED9F25B2F379A9F8B5D776AB78E668283523`), sampled macro tape (149,684, `130BCED750379FB75258AAC615C6AF031E65EE8CD76F8EB6896B605F6308C642`), and sampled sector tape (874,142, `F9341CB163F4A764CA90B76721C01CFCDC1BC18D26BBB15F50C4D5C4361408FE`). Sample tapes retain every 200th tick; summaries cover all 4,000 ticks per case. Across both 20-tick snapshot and corrected replay, there are 240,000 zero-residual SFC checks.
- Corrected 4,000-tick unemployment means: Legacy 22.9870%, KeynesianSfc 23.0738%. In the terminal window, Legacy productive-capacity limit bound 2,354/4,000 ticks; the unemployment decomposition attributes 19.615 pp to the strike wedge and 3.372 pp to unused productive capacity. KeynesianSfc capacity bound 4,000/4,000 ticks, with a 23.074 pp strike wedge. Both registered one-factor interventions increased unemployment in both presets; neither produced a terminal tick below 10%. The measurement is a bounded diagnostic and does not identify a causal equilibrium effect.

## `reality_anchored` 第 15 轮参数的正常入口回放（v9）

- `analysis/preset_impl/v9_reality_anchored_seed42.csv` 记录正常套件入口的 seed 42 数据。20,000 月逐次 SFC 检查最大绝对残差为 0。轨迹 FNV 为 `0449657b25ef7c23`，CSV SHA-256 为 `49FA4D6B4B2112A54D23422FEE98546A72B2EB546580BC8B249812EC2A1E1DC1`。末 4,000 月失业率 6.99658%、工资份额 58.19458%、私债/年化名义 GDP 75.73699%、年化 CPI 通胀 0%，与第 15 轮同种子显式覆盖结果相同。
- G3 的有限正 GDP 与终态非吸收项通过。首末 20% 实际 GDP 均值变化 +5.27432%，失业率变化 −5.26938 个百分点，超过 ±5 个百分点的阈值，G3 回归带及综合判定未通过。此回放实际 GDP 最大回撤为 20.33945%。第 15 轮记录的名义 GDP 最大回撤为 17.02563%。[第 15 轮证据](calibration/gate_closure/v1/README.md)
- 回放旧固定参数套件的 v9 记录时，设置 `VSLANG=1033` 和 `SOCIO_RUN_PROVENANCE=reality_anchored_round15_promoted_seed42`，运行 `cargo run --release --offline --locked -p sim-core --example preset_suite_longrun -- --anchored-v9 --late-moments target/preset_suite_longrun/v9_seed42.csv reality_anchored 42`。`--anchored-v1` 选择更早的 v8 配置。v9 记录来自启动过渡和新价格传导接入前的单 seed 回放。

## `reality_anchored` 第六个具名套件（2026-11-29）

- 新增 `PresetSuite` 条目 `reality_anchored`（`crates/sim-core/src/preset_suite.rs`）：物理基线 `PhysicsPreset::KeynesianSfc`，政策向量默认；四个显式覆盖 `labor_dispute_labor_loss_scale=0.10`、`wage_share_target=0.55`、`wage_share_adjustment=0.20`、`firm_credit_to_gdp_limit=1.00`。不新增 `PhysicsPreset` 枚举值，任何内置预设默认值不变。
- 证据 `analysis/preset_impl/v8_reality_anchored.csv`（2,508 B，SHA-256 `2238EEF1C8CF05250973C8C7E6BD17FAD7AC89CB9648DFD1A0621D363112C825`）：`reality_anchored` 分别在 seed 42/1/2 跑满 20,000 tick，每行 20,000 次 exact-SFC 检查、最大绝对残差 0；末 tick 失业 6.796%/6.793%/6.801%、工资份额 55.650%/55.654%/55.652%、债务/GDP 1.0077/1.0054/1.0072、最大回撤 21.74%/22.29%/21.95%，G3 的 GDP、终态非吸收、回归带与综合四门三 seed 全 pass；轨迹指纹 `6ae85352605d02db`/`92e66e1af3a51d0d`/`e5ac16a571b50eb7`。
- 复现原始套件用 `$env:VSLANG='1033'; cargo run -p sim-core --example preset_suite_longrun -- --anchored-v1 target/preset_suite_longrun/v8_reality_anchored.csv reality_anchored`。当时 `PresetSuite::all()` 增加一条，`preset_suite_longrun` 全量运行的配置数从 11 增至 12、行数从 33 增至 36。第 8 轮的回放只跑新增条目。
- 同步更新 `web/API_CONTRACT.md`（说明它是具名套件而非内置预设）与 `docs/preset-suite-design.md` §14；`cargo test -p sim-core` 58/58 通过（含套件 id 列表与指纹断言），前端 `tsc --noEmit` exit 0。
- 不声称：四个值是第 9–10 轮单 seed、单窗口筛选出的可行点，不是结构识别；未做留出验证、320k G5 长跑与全 36 行重跑；债务/GDP≈1.0 不是健康区间；该套件不代表任何单一学派。


## 罢工楔子诊断、计划用工分解与罢工重设计（第 9 轮，2026-11-29）

- 三份报告：`analysis/calibration/strike_wedge/README.md`（15,210 B，SHA-256 `61DD40DEA68703BF227C71B92AE252E663E15302653C388B89AC0E28AAF322C6`）、`analysis/calibration/planned_labor/README.md`（14,539 B，SHA-256 `57DAEA55C1F5F13429542E39696E854670F688734FBEB6F1DC47113A6FA42519`）、`analysis/calibration/strike_design/README.md`（11,708 B，SHA-256 `43ADA43C59ABD426BF7960744172EE5CE986DBE006738B9A810FCDFE9B133872`）。
- 实验口径：基线提交 `78cc1ce` 的隔离 `git archive` 副本，seed 42、20,000 tick、默认 ablation 与政策、信贷锚 On g=0.30；五条轨迹共 100,000 次逐 tick SFC 检查，最大绝对残差 0；对照指纹 Legacy `7ae558af6628b605`、KeynesianSfc `9bee46bca6c4a8a2` 与既有基线精确匹配。
- T1（strike_wedge）：Legacy 对照回撤 34.84434%（峰/谷第 4,390/10,479 月），末段失业 22.987%、真实 GDP 165.122、工资份额 0.34107；Legacy `strike_off`（只把已施加工人罢工扣减置零）回撤扩大到 84.69110%，第 550/675/1,000 月失业率 1.407%/19.571%/64.397%，资本 1,226.42→345.67。KeynesianSfc `strike_off` 仍有 1,045 个月失业率高于 10%（首次第 1 月、末次第 3,708 月）。动态 `strike_off` 是政治、订单、产出与资产负债表共同演化的内生崩塌，不能读作纯罢工作用的因果估计。
- T2（planned_labor）：预注册不做新的 20,000 tick 运行；源码中没有活跃 Legacy 标量能隔离并量化“计划用工缺口”，只做对照/消融快照分解与 G3 原始阈值复核。末段政府运营订单 176.283 vs 154.518、实付采购 295.417 vs 148.052，绝对流量比比例更可信。
- T3（strike_design）：给出三种候选设计（连续扣减缩小、按月发生率与持续期、按部门暴露度分配）与预注册低楔子诊断。静态算术：0.82×369.89=303.310 是部门总产出计划量而非净最终 GDP，乘劳动强度 0.2655–0.2792 得生产岗位 80.529–84.684，加行政 1.440 后总就业 81.969–86.124，对应失业 11.994%–7.532%。结论是保留默认值、不启用新罢工机制；该结论随后由下面的现实量级楔子参数化替代。

## 现实量级罢工楔子与工资份额修正（2026-11-29）

- 新增三个默认中性的 `WorldPhysics` 字段（均为 `serde(default)`）：`labor_dispute_labor_loss_scale`（默认 1.0，界 [0,1]，把政治罢工指标缩放成实际每月工时损失比例，引擎把实现损失 clamp 到 [0,0.95]）、`wage_share_target`（默认 0.55）、`wage_share_adjustment`（默认 0，界 [0,0.5]，Phillips 工资增长中的滞后工资份额误差修正，clamp ±0.05）。前端 `physics-presets.ts`、`types.ts` 与 `web/API_CONTRACT.md` 已镜像。
- 证据：`analysis/calibration/strike_scale/README.md`（3,244 B，SHA-256 `5A2C79780806C415BBA58DAFB5FB6991512C893678E5E7AB2414A4DF69D5D5CF`）与 `grid_scale_wageanchor.csv`（2,976 B，SHA-256 `68EE49BBC79126019216C5F872F78604FEEC43F83300B79837731500ABB137B5`），24 行 = 2 预设 × 3 scale × 4 adjustment，每行 20,000 tick、seed 42、逐 tick SFC 精确 0。
- 关键结果（末 4,000 月均值，失业/工资份额/债务-GDP/最大回撤）：KeynesianSfc 1.00/0 为 23.07%/52.64%/0.07/25.04%；0.20/0 为 38.57%/88.85%/418.0/47.85%；0.20/0.20 为 3.87%/57.18%/29.51/22.03%；0.10/0.20 为 1.87%/57.63%/30.14/22.03%；Legacy 1.00/0 为 22.99%/34.11%/0.17/34.84%；Legacy 0.10/0.20 为 24.02%/52.57%/76.04/36.34%。缩小楔子后工资份额失控或债务爆炸，Legacy 失业率对楔子缩放不敏感，说明约束已从劳动市场转到企业信贷与偿债。单 seed、单窗口筛选，不声称系数已识别，也不提升为预设默认。
- 探针源码保留在 `analysis/calibration/strike_scale/probe.rs`（原本是 `crates/sim-core/examples/strike_scale_probe.rs`，移出以避免陈旧 example 产物让 `cargo test` 与 `cargo build --example` 对字段集判断不一致）；复现需临时放回 examples 再删除。

## 债务通道：工资融资上限（第 10 轮，2026-11-29）

- 新增默认中性的 `WorldPhysics::firm_credit_to_gdp_limit`（默认 0 = 关闭，界 [0,10]）：正值把本期新增企业贷款限制在 `max(0, Money(limit × 12 × 上期名义 GDP) − 期初企业贷款)`；工资缺口融资优先于锚额外贷款；工资实付低于应付时，本期实际就业与产出按实付/应付比例缩减。机制依据与不声称见 `docs/debt-channel-investment-anchor.md`（10,669 B，SHA-256 `263990838815EDBFCDF97B3045A939794E97F1BC529FE6323D3545B525C77383`），归因与标定见 `analysis/calibration/debt_channel/README.md`（7,082 B，SHA-256 `07BE21B290D5A5BBC3EFBD4196F7D64A7991A72302CACA6F4C9B0C9139A879C5`）。
- 归因（20,000 期每期贷款存量恒等式与 SFC 残差精确为 0）：期末本金 69,642,991,748 = 期初 219,100,000 + 工资贷款 71,375,370,750（102.488%）+ 锚额外贷款 27,622,735（0.040%）− 还款 628,590,826（0.903%）− 核销 1,350,510,911（1.939%）；应计利息 6,795,535,503,392 vs 实付 243,885,861,463。债务主要是工资缺口融资滚存，因此放弃债务偿付反馈与投资锚两个候选。
- 标定试点（`grid.csv`，12 行，每行 20k tick、seed 42/1，SFC 全 0）：scale 0.10 × limit 0.60/1.00/1.40 三档失业 6.77%、工资份额 55.66%、债务 0.606/1.010/1.412、回撤 22.3/21.7%，joint_pass 全真；scale 0.20 三档失业约 8.62%，失业门失败。默认未推广。
## 第 11 轮：制度方程 v1（T1）与 SMM4 口径复核（2026-11-29）

### T1 冻结实验 `analysis/calibration/institutional_v1/`
- 新增默认中性字段（全部 serde default，进入 `validate_physics` 有界表与 schema_one 移除键列表）：`monetary_policy_rule`（none|taylor1993，默认 none）、`bohn_fiscal_feedback`（[0,1]，默认 0）、`government_debt_target`（[0,2]，默认 0.60）、`unemployment_insurance_replacement_rate`（null|[0,1]，默认 null）、`wage_floor_fraction`（[0,1]，默认 0）、`bargaining_coverage`（[0,1]，默认 1）。接线：Taylor 只决定本期有效利率、不改写 `PolicyPrimitives`（与 inflation_target 同开只算一次反应）；Bohn 规则用期初债务与滞后名义 GDP；UI＝替代率×当期名义工资×失业人数；工资地板只约束新设名义工资；覆盖度只乘既有实际工资规范调整权重。
- 冻结配置 `config.json`（1,085 B，SHA-256 `D4D8E06C70732D778D58BD608DA27FFFC2E5FD64C4140CAB44817874A36BE9D3`）：`reality_anchored` 基座 + inflation_target + Taylor + φ=0.075 + UI 0.50 + 工资地板 0.95 + 覆盖度 0.80，seed 42/1/2，20,000 tick，末 4,000 月均值。
- 结果 `summary.csv`（1,029 B，SHA-256 `8198F6B95EE65735EB18F2F1A189A78B12AA1D56130D2C56D21109F0378E8F7A`）：失业 5.947/5.942/5.945%、工资份额 55.988/55.990/55.989%、CPI 年化 0、私债/GDP 100.72/100.69/100.77%、主周期 88/87/75 月（峰/中位 8.24/5.81/3.73）。八门：SFC（60,000 tick 逐 tick 残差 0）以及失业、主周期通过；劳动份额（<57%）、CPI（末窗 CPI 恒为 1.0069171872486014，年化恒 0）、私债/GDP（>90%）未过；4SE 与 660k 全套本轮未测。
- 未解决：T1 下末 4,000 tick CPI 逐位恒定，说明超额需求 tatonnement 收敛后价格水平不再漂移，通胀门在当前机制下结构性不可达，Taylor 的 π 项随之失效。下一步应在名义动态层（通胀预期/指数化/货币增长）补机制，而不是继续调制度参数。
- 默认中性：`legacy` seed42 FNV `7AE558AF6628B605`、`keynesian_sfc` seed42 FNV `9BEE46BCA6C4A8A2`，与 v3 基线一致。`cargo test -p sim-core --offline -j1` 59/59（先 `cargo clean -p sim-core` 清掉 Codex 直编 rustc 留下的陈旧 rlib 后，example 亦正常编译）、`npx tsc --noEmit` exit 0。`crates/sim-core/examples/institutional_v1.rs` 可用 `cargo run -p sim-core --example institutional_v1` 复跑；本地复跑生成的 summary.csv 与 Codex 原跑逐字节相同。
- 末窗轨迹 CSV：`t1_seed42_last20.csv`（422,257 B，SHA-256 `D92AA58B02A2CCA6C85A1A852AC953531B4C556A1FBB05AB8F57D3FE42B82350`）、`t1_seed1_last20.csv`（SHA-256 `9CE547F77EC364DBA8AEDF98FBA0872A792449C0C3C8E4B19AD3621FAB5F0168`）、`t1_seed2_last20.csv`（SHA-256 `E030266FE7FAF102FA7BE221A2DC9A79494F5F853AB99669A16322718B14EF0E`）；基线 `legacy_seed42_last20.csv`（SHA-256 `C29D1D4DD73C04C604A72EFC4735BE6D5BD0E6E9438A8615291BA8E7F8B13F36`）、`keynesian_sfc_seed42_last20.csv`（SHA-256 `8AC304896E643F659B6872353E6ED773DA94DFE4054C927D3D29303DC29CAE01`）；机制与文献见 `README.md`（6,888 B，SHA-256 `FEA535D643AFA7C964EADC10D7EC16BC0FFED5DDD0AB0EC5817647366E187AE1`）。

### SMM4 口径复核 `analysis/calibration/smm4/`
- 冻结目标 `targets.csv`（SHA-256 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`）与 SMM2/SMM3 逐字节一致；固定日程 259 个候选全部完成 600 月（失败 0），155,400 次逐月 SFC 检查最大绝对残差 0，搜索 96.4 秒。最优点 #248（`profile_minus`）fit 7163.567848118225 / holdout 19119.659193，轨迹 FNV `2096513FA35DF8B4`（基线 `BAFE309331777FE3`）；拟合窗 2/7、留出窗 0/7 项落在 4 HAC-SE 内，phillips_slope 与 target_employment 取下界，证据单侧。
- 四处口径结论：①评分资本份额两侧都是 `1 − 劳动份额`（数据侧 GDI 口径补偿份额），CP/GDP 净利润与引擎总营业盈余不可比，保持独立未加权诊断；②失业 AR(1) 两侧各 80/40 季、79/39 相邻对，拟合窗 φ=1.0512598593904143>1，仍只作诊断不计分；③SMM2 一基最优点为 #253 `profile_plus` 7394.422817991372，#245 `coordinate_3` 7398.922147376297（高 4.499329384925），#259 在 590 月被时间截断无目标值；④投资/GDP 仍用 GPDI/GDP 宽代理，模型侧是 CPI 计价的替换资本形成（含折旧、不含住宅/库存/政府投资），严格 GFCF 等价未成立，不作虚假对齐。
- 文件：`report.md`（7,423 B，SHA-256 `506B80862E22205F75F748C07C783045A4BB1F60A60E7D6147DE438E3DEF243B`）、`README.md`（6,341 B，SHA-256 `617FC5F8CFB6E88CEFD81580C02C311FF508210B412F09A6988F6292CBA05C86`）、`runner_report.md`（SHA-256 `62B36D7B73BCAF3F38F946D26D52C5421E838453CF00C1E97F95E87D7BC214EC`）、`draws.csv`（126,136 B，SHA-256 `D9BE349F360EC830AF7B78144481F57E76D062408755ABBC701E0646C6BB1266`）、`best_moments.csv`（SHA-256 `A85F48983CF17465E8F9948B4193688565ECFE38C162FDC0E14FF390742E57A5`）、`frozen_diagnostics.csv`（SHA-256 `665AB9877C2D20374E534F37D9D847F06E9E0594D59F8E50336C78182B265D8A`）、`input_sha256.csv`（SHA-256 `A8FCE22990EB0C4B525653275F0CE642FD7E13C518CD87C50F4966E97629A0C9`）、`build_cached.py`（SHA-256 `F14463C583EC3FE4FAB5A253044626F5F906D9DF915897BAC94697276546B4DB`）、`diagnostics.py`（SHA-256 `F01F46AF47E8BEE5E73329A7F4132A10BA4D9020083948B8776D4180287065CC`）。

- 默认中性验证：`analysis/calibration/debt_channel/verify_default.csv`（1,408 B，SHA-256 `EC3FDC557C0505A58CA365932CFD0A4A22B7F9348B64593996D19C22D9D39FE7`，seed 42）与 `verify_default_seed1.csv`（1,411 B，SHA-256 `8D06D531C2BE9FAEA2F9C56B4376B9015946B28AD30AC6E135F8DB6F2D7B0FAA`，seed 1）均为 20,000 tick、逐 tick SFC 残差 0，轨迹指纹分别为 `9bee46bca6c4a8a2` 与 `9a6328782dc21bd8`，与 v3 基线一致，即默认值下逐位中性。`cargo test -p sim-core` 58/58 通过。

## 第 12 轮：市场波动与 K 线真实化（2026-11-29）
- 新增默认中性字段（serde default + `validate_physics` 有界 + schema_one 移除键）：`market_volatility_scale`（[0,10]，默认 0）、`market_news_jump_intensity`（[0,1]，默认 0）、`market_volatility_clustering`（[0,1]，默认 0）。
- 机制：`sigma = 0.020 × scale × sqrt(variance)`；新闻跳跃 Poisson 到达概率 `1−exp(−0.025 × intensity)`，Laplace 幅度尺度 `0.045 × scale`；条件方差 `(1−p)+p×(0.92v+0.08z²)` clamped [0.25,4]；ChaCha8 独立流由 `world_seed ^ tick×0x9E3779B97F4A7C15 ^ 0xC3A5C85C97CB3127` 派生；月内路径以月初收盘为 open、月末为 close，24 个布朗桥点取极值作为 `finance.stock_high/stock_low`，收盘仍由原过程决定。
- 诊断载荷排除：`TickReport::legacy_market_bytes()` 在历史 FNV 前移除 `stock_open/stock_high/stock_low`；默认关闭时 legacy `7AE558AF6628B605`、keynesian_sfc `9BEE46BCA6C4A8A2` 逐位不变，20,000 tick 逐 tick SFC 残差 0。
- 标定（`analysis/calibration/market_volatility/sweep.csv`，4,481 B，SHA-256 `0945F4370C0894A7A629431AED50AE2ED22F4B892C96EBFD0CCC1EECCB78C732`；20,000 tick、seed 42、14 组，含 2k/20k 双窗口）：推荐点 scale 1.0 / jump 0.2 / clustering 0.6 → 月度 |log 收益| p50 1.341%、p95 4.010%、峰度 4.21、跳跃占比 0.51%、收益平方 1 阶自相关 0.049；季度 K 上影线 98.41%、下影线 98.30%、上下都有 96.73%（旧默认关闭时上影线仅 1.23%）。scale 1 / jump 0 → p95 3.97%，scale 2 / jump 0.2 → p95 8.03%。
- 前端：`TerminalChart.tsx` 的季度聚合优先使用 `stock_open/high/low`，缺字段时回落 3 点口径；`types.ts`、`physics-presets.ts`、`web/API_CONTRACT.md` 同步。标定 example `crates/sim-core/examples/market_volatility_calibration.rs`（5,969 B，117 行，SHA-256 `2E9CB3190615764C4AE1F3F16E2E184B469EEE9555A2E160715EF4EDC0090D8D`）；机制与标定说明 `analysis/calibration/market_volatility/README.md`（3,401 B，SHA-256 `5AA56B6A14EAE8959C5DF685C4259448E4517D0B12A3DCC3CBC314F07903B427`）。
- 复现：`VSLANG=1033 cargo run --release -p sim-core --example market_volatility_calibration --offline`；`cargo test -p sim-core --offline -j1` 59/59；`npx tsc --noEmit` exit 0。
- 流程记录：Codex 本轮于 22:11 撞额度上限（重置 23:13）中断，worker A 代码已落盘、worker B 的 0.075–0.078 悬崖细扫未执行；lead 本地接管编译、测试、标定与证据，并把月内桥点从 4 提高到 24 以满足影线验收门。
- 不声称：新闻跳跃强度是按目标峰度/尾部的经验标定，不对应真实事件类别；月内 high/low 是模拟路径非观测日内极值；默认参数仍为 0，可玩场景要看到真实 K 线需显式启用（翻默认会改变所有已提交证据的轨迹哈希）。悬崖细扫 0.075–0.078 与 G5 320k 对照仍未清算。

## 第 13 轮：T1b 名义动态层（2026-11-29，参数化路线证伪并归档）

- 目的：验证「期望通胀 + 价格指数化 + 直升机投放」三参数（全默认 0）能否把 CPI 年化拉进 1–3% 并同时满足失业/份额/债务门。结论：**参数化路线证伪**，G3/G4 未过。
- 实现：`crates/sim-core/src/physics.rs` 新增 `monetary_helicopter_rate`（[0,0.5]）、`inflation_expectation_weight`（[0,1]）、`price_inflation_indexation`（[0,1]），全 `serde(default)`；`crates/sim-core/src/engine.rs` 新增 `WorldState.expected_inflation`（不进 TickReport / 轨迹哈希载荷）、`post_helicopter_transfer`（`issue_gov_bonds(amount,1.0)` + 两次 `transfer_deposits` 按高/低 MPC 家庭分配）；价格指数化只作用于 ExcessDemandTatonnement / Administered / CostPlusMarkup / BrockHommes，仍受 `price_band_limit` clamp；前端 `types.ts`、`physics-presets.ts` 与 `web/API_CONTRACT.md` 同步镜像。
- 默认中性：seed 42 的 20,000 tick 轨迹 FNV Legacy `7ae558af6628b605`、KeynesianSfc `9bee46bca6c4a8a2`，与参考值一致（`baseline_legacy.csv` / `baseline_keynesian.csv`）。
- 结果（36 格 8,000 tick 粗扫 + 3 格 20,000 tick × 3 seed，末 4,000 月）：G1 过；G2 共 417,074 次 exact-SFC 检查最大残差 0，但 μ=0.12 的 9 格在第 6,787 月撞 `i128` 溢出中断；G3 未过（粗扫最高 0.0039%，精跑最高 0.00086%）；G4 未过（失业 10.26%、工资份额 54.4%、私债/年化 GDP 101.6%）；G5 过（通胀 +2% 时 Taylor 名义利率合计 +5pp）；G6 过（`cargo test -p sim-core --offline -j1` 63/63、`npx tsc --noEmit` 退出 0）。
- 机制结论：一次性货币投放只产生价格水平效应（cpi_final 2.19）不产生持续通胀；超额需求 tatonnement 收敛 + 指数化只反馈滞后通胀，本机制族无法产生自持名义漂移。要过 G3 需换机制（名义 GDP / 货币增长目标，或当期通胀自持预期），不是继续调这三个参数。
- 文件与 SHA-256：`summary.csv` 986 B `57f072dabecf6238…`、`scan.csv` 5,197 B `982ddd7bf9e45a23…`、`README.md` 3,328 B `124944437c72e8dc…`、`baseline_legacy.csv` 1,410 B `aa56137406034dc3…`、`baseline_keynesian.csv` 1,413 B `bc709c33d279e517…`、`docs/nominal-dynamics-layer.md` 3,565 B `f2575b2e5818972d…`、`crates/sim-core/examples/nominal_dynamics_v1.rs` 8,612 B `0ff687f5c12fa399…`。
- 不声称：三参数为先验区间内的扫描点而非估计；G3「不可达」只针对本机制族；未做 4SE 与 320k 长跑；i128 溢出是高投放率下的已知长跑限制。

## 第 14 轮：§13 跨企业现金池 v1（2026-11-30，机制可用、标定门未过）
- 新增默认中性字段 `interfirm_cash_pool_share`（[0,1]，默认 0）；`SfcLedger` 新增 `interfirm_loans[lender][borrower]` 精确 i128 矩阵，应收计入借出方资产、应付计入借入方负债，逐笔相等并接入 `net_financial_assets_raw()`。
- 机制：每月先以上月借入方盈余存款归还本金，再按 `surplus = max(0, deposits − wages)`/`gap = max(0, wages − deposits)` 计算池子，`pool = min(floor(share×Σsurplus), Σgap)` 按缺口占比划转，剩余缺口才走银行信贷；零利息、无到期日。
- 验证：`cargo test -p sim-core --offline -j1` 67/67；`npx tsc --noEmit` 0；默认档 FNV `legacy=7ae558af6628b605`、`keynesian_sfc=9bee46bca6c4a8a2` 与参考一致；三档（share 0/0.5/1，reality_anchored，seed 42，20k tick）各 20,000 次逐 tick SFC 与池账检查，最大绝对残差 0。
- 结果：share=0.5 与 1.0 均把工资缺口 18,709 个月全部覆盖（银行新增替代 100%，累计银行新增比关闭档降 98.79%），但末 4,000 月失业率 1.6891%（目标 3.5–7.5%）、私债/GDP 481.4%（池子存量 473.8% 计入私债）、工资份额 56.19%。G4/G5 未过：两档饱和后无差异，剩余银行新增来自信贷锚额外融资。
- 结论：机制与 SFC 记账成立，但「无限期滚动、无利率、无额度上限」使池子存量按 GDP 计膨胀到 4.7 倍并完全替代银行信贷，失业率跌破合理区间；标定需增加还款优先级/池子存量上限/利率，属下一轮工作，本轮不改默认（share=0）。
- 文件：`analysis/calibration/interfirm_pool/v1/{summary.csv,pool_ledger_audit.csv,README.md}`、`crates/sim-core/examples/interfirm_pool_v1.rs`；docs 未新增（结论写在本节与 README）。
- 环境记录：该轮独立 debug/release build 在 `zerocopy` 构建脚本启动编译器时报 `0xc0000142`，release example 可编过并按 G5 判定退出 1；`cargo test` 与既有 example 正常。

## 第 15 轮：T1 四门标定（2026-11-30，纯标定，三门通过）
- 结论：不改机制，仅调既有旋钮 `firm_credit_to_gdp_limit` 1.00→0.75、`wage_share_target` 0.55→0.58（`wage_share_adjustment` 保持 0.20），在 `reality_anchored` 基座、20,000 tick、seed 42/1/2 的末 4,000 月：失业 6.997/6.990/6.995%（门 3.5–7.5 过）、工资份额 58.195/58.182/58.183%（门 57–60 过）、私债/年化 GDP 75.74/75.73/75.74%（门 60–90 过）、最大回撤 17.03/18.12/17.99%（门 <40 过）；CPI 年化 0%（门 1–3 未过，第 13 轮已证伪该机制族）。
- 记账：3 × 20,000 次逐 tick `net_financial_assets_raw()==0`，最大绝对残差 0，无 NaN/溢出。
- 方法说明：第 14 轮 §13 池子把工资缺口转为企业间应付，私债口径下方向上抬升而非下降（481%），因此债务门只能走银行信贷存量上限；本轮据此做了 6 配置单 seed + 2 配置补 seed 的标定扫描，未新增任何代码路径（只新增 example）。
- 文件：`analysis/calibration/gate_closure/v1/{summary.csv,summary_seed1.csv,summary_seed2.csv,README.md}`、`crates/sim-core/examples/gate_closure_sweep.rs`。
- 不声称：系数为可行点非估计；未做 4SE/SMM 重估与 320k；债务比由上限参数直接决定；该点未写入具名套件、默认值未变。

## 逾期证据清算：320k 五字段长跑与悬崖细扫（2026-11-30，DSH 本地执行）
- 目的：结清两条逾期 P1 欠账——「G5 五字段 3 seed × 320k 对照」与「悬崖 0.075–0.078 分化补证」。
- 320k：新增 example `crates/sim-core/examples/anchor_320k.rs`（args = out_dir [seed] [ticks]，默认 320,000），跑 `PresetSuite::by_id("reality_anchored")` 默认配置 × seed 42/1/2。96 万 tick 逐 tick `net_financial_assets_raw()==0`，最大残差 0。末 tick GDP 162.6075/162.4798/162.6037、失业 6.7967/6.7516/6.7989%、工资份额 55.6537/55.6607/55.6513%、私债/年化 GDP 101.186/100.277/100.421%；轨迹哈希 `6f9f0467c2e0352f`/`16ee3ca934f7b564`/`12b1162bc5a94ab3`，并行首跑与串行重跑完全一致（位级可复现）。与 20k 基线对比无地平线漂移（seed42 后 10 万 tick 均值 GDP 162.568、失业 6.817%、份额 55.653%、债务 101.00%）。五字段：gearing 恒 0.3（min=max）、credit_target_debt_gdp 7.8–10.13%、gap>0 在 319/320 采样月、rationed_demand 峰值 5.43 货币单位≈月 GDP 3.2%、非零 313–314/320 采样月。
- 悬崖：新增 example `crates/sim-core/examples/cliff_fine_sweep.rs`（args = out.csv [seed] [ticks]），基座 `PhysicsPreset::KeynesianSfc` + 默认政策，只覆盖 `investment_utilization_sensitivity`。20k 六点网格（0.0750/0.0756/0.0762/0.0768/0.0774/0.0780）与 60k 九点网格（加 0.0769/0.0771/0.0772）各 × seed 42/1/2，共 198 万 tick，逐 tick SFC 残差 0。结论：60k 下 0.0769 三 seed 全在稳定支（末 GDP 135.936–135.939），0.0771 三 seed 全崩（28.861–28.867）→ 悬崖夹在 (0.0769, 0.0771]；两支从 20k 到 60k 均保持（稳定 135.93→135.94，崩塌 28.80→28.54–28.87），不是有限时间暂态。方法结论：min_gdp（12.4–12.6）与最大回撤（92.4–92.6%）在两支几乎相同，必须用末态/恢复判支。默认 `investment_utilization_sensitivity = 0.030`（physics.rs:273）远在崖下，已提交基线不受影响。
- 文件：`analysis/preset_impl/anchor_320k/{summary_seed42.csv(SHA 9E4182997EB3B3D4B3228CB96D0C212EE2D1E0ED74D1DAB5B15C9BD7DF56D2D2),summary_seed1.csv(1744CD685FEC9CD2D8AC9160DD17521E1F5E37022E0AE049475A62A1E548D7AC),summary_seed2.csv(8E96573A55B480F078FB3D0F413A202A491E2C2B8C8F51DBA6BC398D3BF865DE),README.md(B36CBEE920D988F077BC65E693735953366A5A532850C7C42295BF90558CC32C),samples_seed{42,1,2}.csv,rerun_seed{42,1,2}.log}`；`analysis/phase_sweep/cliff_fine_v1/{summary_seed42.csv(A2F9303F47FBB58DB7FD4D603BAB563F119BFE15F42C94D584E5EDC1B1C67C56),summary_seed1.csv(FDC5EC7FEF65B565B5AC3ED4A64DEB1E49E6C336A73AE2F2273BED1A69ED43BB),summary_seed2.csv(08568946F618B422D15031439A459E94BFFA5BE06EA411D54C641F8706505B6A),README.md(4840695742905E91038172E0A79A6EDF8F8A89279981292ED98D22E2B46F2691),ticks60k/summary_seed{42,1,2}.csv,run.log}`；example SHA：cliff_fine_sweep.rs 35C6C7B0C20BF04A27746FE313FAF0C56FBCDE433916A07FA2343349D60C5BF7、anchor_320k.rs F0CED854890B7C12A9A051D06EF49ACB5660A509C0C648D4FF5A65179E8F49CD。
- 不声称：320k 只跑默认套件、无 anchor-Off 反事实；五字段是模型内会计量、未对照外部信贷登记数据；320k 是平稳性检查而非历史验证；悬崖夹逼受网格与 60k 视界限制，未做分岔分析；仅 KeynesianSfc 基座。

## v14 历史验证

- 2026-12-03 使用当前工作树的 `reality_anchored_v14` 与 seed 42 完成现实锚点 v1、冻结 SMM3 复核和危机配对，三份结果均在重跑时逐字节复现。 [v14 结论与运行口径](../docs/calibration-report.md#v14-历史验证)
- `analysis/calibration/reality_anchors/v1/reality_anchors_1990Q1_2019Q4.csv` 有 120 个季度、8,004 字节，SHA-256 为 `0A45EFC135E4BAF69D364FE1A2B313EE9B7F05784E10E227CACFAB2BB92BA930`。 [数据来源与聚合](calibration/reality_anchors/v1/README.md)
- `analysis/calibration/reality_anchored_v14/reality_anchors_v1_moments_seed42.csv` 有 14 行逐矩结果、3,347 字节，SHA-256 为 `5CCDB87CC6600366074021F1372F20325280A59CD68DF5C6517F6D3DA1591BEA`。运行 `cargo run --release --locked --offline -p sim-core --example smm_calibrate -- --suite reality_anchored --reality-data-v1`，输出到 `target/calibration/smm-reality-anchors-v1/moments.csv`。冻结文件存在时，默认命令生成同一结果。
- 冻结输入的 SHA-256 为 `smm3/targets.csv` 的 `F7C6573BD093864DFC735CBAD317616FF1987DC1A4993B9FD9C0F934A313E541`，`financial_crisis_2008/fred_2007Q1_2010Q4.csv` 的 `D760CF744A8D3EA81529CBB48B3EA71E9F54005C5BECC9DBF161690ADDC2E69A`，以及 `data/raw/fred_UNRATE.csv` 的 `5B3C0F328B09B1C75EA037994040893961779D8FE9F533864CB00AD557CC9757`。三个路径均相对于 `analysis/calibration/`。
- `analysis/calibration/reality_anchored_v14/moments_seed42.csv` 有 14 行冻结 SMM3 对照结果、2,946 字节，SHA-256 为 `FE88EB171F6F3DD5AB9A9957C2538F4E297FD40C38D6D696D657B259F3FC0441`。运行 `cargo run --release --locked --offline -p sim-core --example smm_calibrate -- --suite reality_anchored --legacy-proxy`，输出到 `target/calibration/smm-reality-anchored-v14/moments.csv`。
- `analysis/calibration/reality_anchored_v14/financial_crisis_2008_seed42.csv` 有 16 个历史季度，其中 10 个有模型配对观测，共 5,266 字节，SHA-256 为 `9AEE040A8417CF3933BEA3795EBFE3474ADEBCDE18FBC3C4A3DA6C2FAF62BBD1`。运行 `cargo run --release --locked --offline -p sim-core --example financial_crisis_2008`，输出到 `target/financial_crisis_2008_v14_seed42.csv`。





