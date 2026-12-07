# Design System: SocioSim · 政经沙盘指挥台

## 1. Award-Winning Visual Direction (Anodized Atelier — Braun × Leica × FT Visual Vocabulary)
- **Dark Mode (`Anodized Atelier`):** Cool anodized gunmetal slate surfaces (`#121417` chassis → `#171A1F` canvas → `#1E2228` matte aluminum panel → `#13161B` recessed well) with crisp solid machined hairlines (`#2B313B` / `#3E4654`), contrasted against warm Braun silk-screen chalk ink (`#EAE6DC`), cool titanium silver metadata (`#9099A4`), Braun Signal Vermilion (`#D46233`), Oxidized Verdigris (`#4AA68B`), and Aged Brass (`#C9A461`). Eliminates generic Tailwind zinc/spotlight AI-template clichés.
- **Light Mode (`FT × Monocle Archival Paper`):** Warm stone frame (`#E4DFD5`) → uncoated cotton paper (`#F3EFE6`) → archival card stock (`#FAF8F3`), paired with deep slate ink (`#1C2126`), Signal Vermilion (`#C44820`), and FT Signature Deep Teal (`#0F766E`).
- **Strict Concentric Geometry:** `12px` framed canvas & modals → `9px` panels → `6px` controls & buttons → `4px` keycaps & badges. Balanced `56px` topbar with `34px` controls.

## 2. Brand Emblem: Sculptural Möbius-S Monogram (`mark.svg` & `SocioSimLogo.tsx`)
- **Geometry:** Pure, uncluttered 180°-symmetric interlocking dual ribbons forming an unmistakable architectural **S** and Stock-Flow zero-sum conservation aperture (`SFC ≡ 0`). Crisp at `16×16` favicon scale and sculptural at large sizes.
- **Kinetic Craft:** Cursor-tracked real-time metallic gradient light vector steering, optical aperture bloom on hover, and continuous caustic flow + orbital live ring while simulation playback is active.

## 3. Fluid Morphism & Live Playback Transitions (`motion/react` + `src/lib/morph.ts` + `src/styles/morph.css`)
- **Linear-Inspired Collapsible Left Rail (`220px ↔ 60px`):** Smooth spring width morph (`Alt+H`), Framer Motion `layoutId="sidebar-active-surface"` shared-element indicator, integrated `⌘K` search trigger, and bottom `SFC ≡ 0` + theme iris footer.
- **Silky Playback Transition Choreography:**
  1. Play/Pause button smoothly morphs icon (`Play ↔ Pause` scale+blur cross-morph), label, and surface tone (Burnished Amber → translucent Live Sage).
  2. `tick-morph-pill` expands in-place via Framer Motion `layout` spring from a calm `T{tick}` readout into a live `[waveform] T{tick} · {speed}×` kinetic capsule, smoothly gliding adjacent transport controls with zero layout jump.
  3. A 2px **Live Horizon Beam** unfurls from the center across the top of the workspace frame (`scaleX: 0 → 1`) with a specular light pulse whose sweep tempo adapts to simulation speed.
  4. The Möbius-S Logo transitions seamlessly into continuous caustic flow.
- **Directional View Transitions & Theme Iris Wipe:** Forward/backward spatial continuity when switching workbenches, and circular iris-wipe theme morph radiating from the theme toggle coordinates.
- **Presence-Aware Modals & Trays:** Framer Motion `<AnimatePresence>` spring transitions across `CommandPalette`, `SaveDrawer`, `NarratorDrawer`, and the collapsible `Cockpit` Shock Deck.
