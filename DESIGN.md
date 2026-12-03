# Design System: SocioSim · 政经沙盘指挥台

## 1. Visual Theme & Atmosphere
- **Mood:** Quantitative political-economy command instrument rooted in SocioSim's signature warm Obsidian & Archival Porcelain palette — high-density, sharp-edged, clinical yet tactile, free of decorative clutter.
- **Density:** Cockpit Dense (8/10) — tight tabular alignment, crisp 1px borders, compact single-line collapsed heading state.
- **Variance:** Offset Asymmetric (6/10) — weighted lead KPI cell, 1.45fr/1fr/1fr command strip, asymmetric policy-to-ledger split.
- **Motion:** Fluid CSS (5/10) — snappy state transitions (`cubic-bezier(0.22, 1, 0.36, 1)`), height-safe grid-row collapses, strict `prefers-reduced-motion` compliance.

## 2. Color Palette & Roles

### Dark Mode (`obsidian`, Default)
- **Warm Obsidian Canvas (`#141210`)** — Primary viewport background (`--page`)
- **Instrument Surface (`#1C1915`)** — Panel and container surface (`--surface`)
- **Recessed Well (`#13110E`)** — Inset inputs, tables, chart canvases, and telemetry wells (`--inset`)
- **Elevated Control (`#26211B` / `#312B23`)** — Interactive buttons, hover states, and raised controls (`--raised`, `--elevated`)
- **Hairline Border (`#302A22`)** — Structural 1px dividers and card borders (`--line`)
- **Strong Border (`#4A4034`)** — Emphasized instrument frames and input outlines (`--line-strong`)
- **Archival Parchment Ink (`#F5EBDA`)** — Primary headings and high-contrast numerical readouts (`--ink`)
- **Muted Warm Taupe (`#BFB19D`)** — Secondary labels, metadata, and axis ticks (`--muted`)
- **Copper Amber (`#F09A60`)** — Single primary accent for CTAs, active indicators, and focus rings (`--accent`; ink `#22150C`, soft `#2D2118`, line `#7A553C`, glow `rgba(240, 154, 96, 0.22)`)
- **Semantic & Series Tokens:** Brass (`#E5BC74`), Positive Sage (`#83C6AC`), Negative Coral (`#FF9586`), Signal Blue (`#82AEDD`), Signal Violet (`#B8A4EC`)

### Light Mode (`daylight`, Archival Porcelain)
- **Archival Porcelain (`#F0E9DC`)** — Primary viewport background (`--page`)
- **Warm Ivory Surface (`#FCF8F0`)** — Panel and container surface (`--surface`)
- **Recessed Parchment (`#EBE3D4`)** — Inset inputs, tables, chart canvases, and telemetry wells (`--inset`)
- **Elevated Control (`#E5DBC9` / `#DDD0BA`)** — Interactive buttons and hover states (`--raised`, `--elevated`)
- **Hairline Border (`#CFC1AE`)** — Structural 1px dividers and card borders (`--line`)
- **Strong Border (`#AC9B85`)** — Emphasized instrument frames and input outlines (`--line-strong`)
- **Espresso Ink (`#251E18`)** — Primary headings and high-contrast numerical readouts (`--ink`)
- **Muted Umber (`#63574A`)** — Secondary labels, metadata, and axis ticks (`--muted`)
- **Terracotta Rust (`#9E4627`)** — Single primary accent for CTAs, active indicators, and focus rings (`--accent`; ink `#FFF9EB`, soft `#F2E1D1`, line `#BE8D73`)
- **Semantic & Series Tokens:** Brass (`#8F5E1E`), Positive (`#216650`), Negative (`#A23729`), Signal Blue (`#315D92`), Signal Violet (`#654A91`)

## 3. Typography Rules
- **Display & UI Sans:** `'Geist', 'Noto Sans SC', 'PingFang SC', 'Microsoft YaHei UI', system-ui, sans-serif` — Tight tracking (`-0.025em` to `-0.045em` on headlines), weight-driven hierarchy (`600`–`700`).
- **Mono / Numerical Readouts:** `'Geist Mono', 'JetBrains Mono', 'Cascadia Code', Consolas, monospace` with `font-variant-numeric: tabular-nums` on every KPI figure, table cell, ticker, and axis readout.
- **Body:** `15px` base, `1.56` line-height, `65ch` max prose measure.
- **Banned:** `Inter`, serif dashboard KPI numbers, decorative all-caps eyebrows.

## 4. Component Stylings
- **Buttons:** Crisp `4px` (`--radius-sm`) corners, flat fill, tactile `1px` downward press on `:active`, zero neon outer glows.
- **Panels & Cards:** `6px` (`--radius-md`) corners, `1px solid var(--line)` borders, subtle top-edge bezel highlight, zero decorative corner brackets.
- **Telemetry Ribbon:** Asymmetric 5-column strip with weighted lead KPI (`1.42fr`) marked by a `3px solid var(--accent)` left bar and flat `var(--accent-soft)` tint.
- **Command Strip:** Asymmetric 3-slot grid (`1.45fr 1fr 1fr`) leading with the directly actionable Exogenous Shock drawer, collapsing cleanly to 1 column below `768px`.
- **Collapsible Workbench Heading:** Automatically folds on downward scroll inside `.workbench-stage` into a sleek ~38px single-line telemetry bar, stays collapsed on mid-page upward scrolls, and automatically expands when scrolling up at the very top.
- **Loaders:** Skeletal shimmer matching layout dimensions (`Skeleton`) alongside the topographic `StageLoader`.

## 5. Layout Principles
- CSS Grid architecture with `1720px` max container width, `100dvh` instrument shell, isolated `.workbench-stage` scroll container, and strict single-column collapse below `768px`.
- Zero overlapping elements; spatial separation enforced across all panels and 3D instrument viewports.

## 6. Motion & Interaction
- Animate via `transform`, `opacity`, and controlled `grid-template-rows` height collapses with a shared settling lock (`360ms`) preventing scroll-reflow oscillation.
- Respect `prefers-reduced-motion: reduce` globally and keep View Transitions scoped to workbench switching and theme changes.

## 7. Anti-Patterns (Banned)
- No pure black (`#000000`)
- No `Inter` font or serif dashboard KPI numbers
- No AI purple/blue neon glows or gradient washes behind cards
- No decorative corner bracket pseudo-elements (`.panel::after`)
- No 3-equal-column card rows when hierarchy differs
- No fabricated metrics, emojis, or AI copywriting clichés
