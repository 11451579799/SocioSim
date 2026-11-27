# Milestone 3 verification report

## Simulation and streaming

- `WorldPhysics` configures CES material substitution with a fixed-proportions Leontief limit, Kaleckian markup and Walrasian price adjustment, expectations-augmented Phillips and Goodwin reserve-army wages, a BGG credit spread, and Epstein-style grievance diffusion across five regions. These are stylized calibrations. [Phillips](https://www.aeaweb.org/aer/top20/58.1.1-17.pdf) · [Goodwin–Keen](https://keenomics.s3.amazonaws.com/debtdeflation_media/papers/Keen1995FinanceEconomicBreakdown_JPKE_OCRed.pdf) · [BGG](https://www.nber.org/papers/w6455) · [Epstein](https://pubmed.ncbi.nlm.nih.gov/11997450/)
- Nominal GDP deducts delivered intermediate consumption from gross output. Real GDP double-deflates production and materials at benchmark prices, CPI uses a fixed household basket, and corporate tax uses accrual profit. Reference labor was calibrated to 94% utilization, with public operating purchases at 14% of benchmark value added by default. All six presets passed 240 ticks with exact financial conservation. Baseline month 240 recorded 174.56 real and 283.63 nominal value added. [UN SNA](https://unstats.un.org/unsd/nationalaccount/docs/SNA2008.pdf) · [IMF CPI manual](https://www.elibrary.imf.org/display/book/9781484354841/ch08.xml)
- The seeded meso model runs 2,500 firms, 7,500 households, and 15 banks through order, delivery, receivable, trade-credit, interbank settlement, and insolvency stages. Three 18-tick replay modes preserved exact `i128` conservation. The optional macro-context seed and Axum SSE hooks feed a 10,015-instance Three.js scene with focused causal paths.
- All six presets change each theoretical Chaos trajectory. Live World projects the active engine’s wage share, employment, and private debt/GDP from a fork. A 50,176-trajectory Lyapunov sweep passed on both hardware `wgpu` 30.0.1 and Rayon. GPU summaries use `f32` and CPU summaries use `f64`.

## Frontend verification

1. Fixed stacking and label placement across the splash, hero, overlays, tooltips, and scene captions.
2. Kept charts and canvases mounted through Auto-Play updates and excluded periodic ticks from view transitions.
3. Added animated KLEMS 12×12 row and column highlighting with pointer and keyboard focus.
4. Reframed the five-region logistics map with clearer corridors, pillars, and label rails.
5. Added Pareto radar strategy toggles and isolation, axis inspection, pinning, and animated highlights.

One headless production Edge pass sampled 460 frames. It observed zero console errors, canvas clears, canvas swaps, view-transition starts, or text occlusions in the sampled views. Auto-Play advanced 2, 3, and 5 ticks at 1×, 2×, and 4×. The pass also checked 23 of 144 KLEMS cells highlighted by a keyboard crosshair, radar isolation and pinning, Chaos preset changes and live axes, and meso SSE to 10,015 scene instances. `npx tsc --noEmit` and the production build passed after the retry UI change. The browser pass preceded that UI change. Vite flagged a 536.66 kB Three.js chunk.

## Live SiliconFlow takeover

`deepseek-ai/DeepSeek-V4-Flash` autonomously advanced an isolated in-memory world and POMDP from tick 24 through 28 in **64.486 seconds**. All four committed native `UpdatePolicy` calls validated, each tick preserved `0_i128` net financial assets, and the policy diffs changed 3, 0, 9, and 6 fields. The initial run stopped on malformed output after two commits. The final run recovered from an empty tick-26 response via one automatic same-tick retry. Axum SSE reports provider-visible reasoning, tool calls, policy diffs, and per-attempt cache usage. It carried 3,742 reasoning deltas, with 2,979 from committed attempts. [SiliconFlow chat completions](https://docs.siliconflow.cn/docs/api/chat-completions-post)

| World tick | Attempt | Cached / prompt tokens | Outcome |
|---|---:|---:|---|
| 25 | 1 | 2,560 / 2,672 | Committed |
| 26 | 1 | 0 / 2,671 | Rejected, empty response |
| 26 | 2 | 2,560 / 2,721 | Committed |
| 27 | 1 | 0 / 2,671 | Committed |
| 28 | 1 | 0 / 2,671 | Committed |

Cache hit rate was **38.19%** across all attempts (5,120 / 13,406), and **47.69%** across committed attempts (5,120 / 10,735). The system and tool prefix stayed stable. SiliconFlow reported 7,343 completion tokens across all attempts. These rates describe one model and one run.

`cargo test -p sim-core -p sim-web` passed 27 tests. After the provider retry fix, all three targeted web tests and `cargo build -p sim-web` passed.
