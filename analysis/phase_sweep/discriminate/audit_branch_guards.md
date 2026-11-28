# Explicit guard and saturation checks

These counters are a focused diagnostic companion to `audit_bounds.md`, not exhaustive instrumentation of every `if` in the crate. Command: `cargo run -p sim-core --example phase_sweep -- discriminate_guards` with `VSLANG=1033`. Each of two independent seed-42 KeynesianSfc runs (.075/.078, speed .18) executes 2,000 ticks, verifies exact ledger conservation and raw SFC zero each tick, then matches its pre-instrumentation trajectory hash. The branch wrapper evaluates the original boolean once, records it, and returns that same boolean. The exact per-site counters/raw values are in `branch_guards_0.0750.csv` and `branch_guards_0.0780.csv`.

| Guard / source site | .075 evaluations; taken | .078 evaluations; taken | First taken / threshold evidence | Interpretation |
|---|---:|---:|---|---|
| Aggregate labor cap, engine.rs:1020 | 2,000; 222 | 2,000; 0 | .075 tick 1778, desired labor 69.8186 > cap 69.8020 | Late in the better path, absent on the collapsing path. |
| Government funding gap, engine.rs:1169 | 2,000; 6 | 2,000; 6 | Both first tick 10, deposits 56.7458 < bill 59.2741 | Common transfers; no divergence in activation count. |
| Inventory shortage, engine.rs:1276 | 24,000; 23,088 | 24,000; 23,650 | Both tick 1, demand 53.3183 > available 49.2768 | Common from initialization; later shortage counts differ with state. |
| Positive operating surplus, engine.rs:1439 | 24,000; 23,999 | 24,000; 23,999 | Both have one negative department at tick 1, −2.062532 currency | Same single nonpositive department; no unique early distress branch. |
| Capital-buffer resolution, engine.rs:1495 | 1; 0 | 1; 0 | Evaluated once on the negative-surplus department; equity 48.4444 vs threshold (not crossed) | No write-off trigger in either path. Other resolution regime guard is dormant under preset. |
| Bank LCR shortfall, engine.rs:1585 | 2,000; 0 | 2,000; 0 | LCR minimum stayed below observed LCR range | No LCR intervention. |
| Positive shortage denominator, engine.rs:1671 | 2,000; 2,000 | 2,000; 2,000 | First tick demand units 429.202 > 1e−9 | Ratio guard always active. |
| Positive finite MELT gate, engine.rs:36 | 2,000; 2,000 | 2,000; 2,000 | Current living labor positive from tick 1 | Zero-labor fallback not entered. |
| Shock timer, engine.rs:765 | 2,000; 0 | 2,000; 0 | No scheduled shock; timer remains zero | Confirms no exogenous shock branch. |
| i128 saturating Money add/add-assign/sub/sub-assign, fixed.rs:97,104,112,119 | 2,601,488 calls; 0 overflow | 2,601,488 calls; 0 overflow | Every checked operation fit i128 | Counters track exact checked overflow booleans; raw operands in CSV are approximate f64 representations of raw micro-Money units and are not used to classify overflow. |

The wrapper does not count unrelated explicit control flow throughout politics, meso, spatial, ecology, demographic regime selection, or all credit/quota branches. Those are source-enumerated but remain outside the focused runtime set. `engine.rs` exact ledger conservation assertions ran 2,000 times per trajectory and never failed; the scan and guard audit also checked `net_financial_assets_raw() == 0_i128` each tick. This focused data adds evidence against a unique early hard guard initiating the GDP split; it cannot rule out every component interaction or identify the later amplifier.
