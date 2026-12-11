# Design System: SocioSim · 政经沙盘指挥台

## 1. Visual Direction: Dead-Matte Carbon & Swiss Architectural Grid
Inspired by **Teenage Engineering Field × Vercel Geist × Leica Dead-Matte × Swiss Archival Print**. Zero specular plastic rims, zero puffy card shadows, pure neutral achromatic carbon and uncoated gallery paper, governed by a strict **Physical Elevation Logic** (in both themes: recessed tracks are darker; lifted/active controls and content sheets are brighter).

### Surface & Elevation Token Ladder (`frontend/src/styles.css`)
| Role | Token | Dark (`Matte Carbon`) | Light (`Uncoated Swiss Paper`) | Usage |
|---|---|---|---|---|
| Sidebar / Frame | `--shell` | `#0a0a0a` | `#eae7df` | Full-bleed sidebar rail & base canvas |
| Recessed Well | `--inset` | `#0c0c0b` | `#e4e0d6` | Subtab tracks, switches, meter tracks |
| Stage Ground | `--page` | `#0f0f0e` | `#f0eee8` | Main workbench background & 56px topbar |
| Primary Panel | `--surface` | `#151514` | `#f7f6f2` | Workbench panels & structural containers |
| Subtle Cell | `--surface-subtle` | `#191917` | `#efece4` | Inactive anchor cards, secondary metric tiles |
| Content Sheet | `--sheet` | `#1a1a18` | `#ffffff` | Lifted inner canvases (Godley–Lavoie ledger, Terminal chart, Narrator cards) |
| Editable Field | `--field` | `#10100f` | `#ffffff` | Inputs, selects, textareas, sidebar search trigger |
| Lifted / Active | `--raised` | `#242421` | `#ffffff` | Active tab pills (`.morph-pill`), active anchor card, active sidebar nav |
| Floating Popover | `--elevated` | `#282824` | `#ffffff` | Floating popovers & custom speed drawer (`--shadow-popover`) |
| Interactive Hover | `--hover` | `rgba(255,255,255,0.06)` | `rgba(20,20,18,0.055)` | Decoupled hover tint for buttons, table rows & nav items |

### Ink, Hairlines & Calibrated Signals
- **Typography & Ink:** `Geist` / `Noto Sans SC` + `Geist Mono` (`tabular-nums`). Dark `--ink: #efede8`, `--muted: #8a8881`; Light `--ink: #141412`, `--muted: #6c6a64`.
- **Hairlines:** `1px` crisp translucent structural dividers (`--line` / `--line-strong`).
- **Signals:** Dead-matte Vermilion (`#d95d2b` / `#cc4a1e`, reserved for Play actuator, primary `.button--primary` execution CTAs & live markers), Dry Verdigris (`#3fa682` / `#128070`), Matte Crimson (`#d94f47` / `#bd352a`), Blueprint Blue (`#5a8ec2` / `#2b6599`), Brushed Brass (`#c7a258` / `#946820`). All segmented controls across every workbench use uniform dead-matte lifted pills (`--raised` + `1px solid var(--line-strong)`), reserving ink-inversion exclusively for the topbar speed selector (`1×`).
- **Micro-Chamfer Geometry:** Full-bleed edge-to-edge workspace (`0px` outer shell), `--radius-xs: 2px`, `--radius-sm: 3px`, `--radius-md: 4px`, `--radius-lg: 6px`, fixed `56px` topbar seamlessly aligned with sidebar header hairline.

## 2. Brand Emblem: Sculptural Möbius-S Monogram (`frontend/mark.svg` & `SocioSimLogo.tsx`)
- 180°-symmetric interlocking dual ribbons forming an architectural **S** and Stock-Flow zero-sum conservation aperture (`SFC ≡ 0`), legible from `16×16` favicon to splash hero.
- Real-time cursor-steered gradient vector, subtle hover bloom, and continuous caustic flow + orbital live ring during playback.

## 3. Shell, Motion & Performance Craft (`src/lib/morph.ts` + `src/styles/morph.css`)
- **Three-State Sidebar (`expanded` / `compact` / `hidden`):** Mouse drag-resizable (`168–336px`, double-click resets to `216px`), `Alt+H` compact rail (`56px`), `Esc` full hide with topbar mini-logo restore, `layoutId="sidebar-active-surface"` indicator.
- **Two-Block Topbar Console:** Dead-matte Vermilion Play actuator + unified `1px`-divided console (`T{tick} | 1× 2× 4× | +1月 +12月 | #seed`). High-contrast ink-inversion speed selector (`--ink` on `--shell`) with a **zero-shift floating custom speed popover** anchored below (`maxShift = 0px`, `140ms` hover-intent delay + pointer bridge).
- **Emil Kowalski Motion Standards:** `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)`, tactile `:active { transform: scale(0.97) }`, origin-aware popovers & modals scaling from `0.96+`, zero `transition: all`, full `prefers-reduced-motion: reduce` support.
- **60fps Telemetry & Chart Smoothness:** Zero-re-render rAF SVG DOM mutation in `FluidSparkline`; incremental `series.update()` and cadence-matched continuous panning in `TerminalChart`; directional View Transitions + circular iris-wipe theme morph.
