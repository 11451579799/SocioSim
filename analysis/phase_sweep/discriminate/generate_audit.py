import csv
import glob
import os
import re

base = "analysis/phase_sweep/discriminate"
files = {os.path.basename(p).split("_")[-1].replace(".csv", ""): p for p in glob.glob(base + "/bounds_util_*.csv")}
data = {u: {r["site"]: r for r in csv.DictReader(open(p, encoding="utf-8"))} for u, p in files.items()}
keys = sorted(set.intersection(*(set(rows) for rows in data.values())))
out = [
    "# Runtime bound audit", "",
    "Diagnostic-only wrappers covered every nonempty method-style min/max/clamp call in sim-core source. They call the same primitive operation on the same receiver and arguments in the same order. Exact SFC residual remained zero each tick; all seven trajectory hashes match the uninstrumented scan. No wrapper remains after audit.", "",
    "## Reachable path and coverage", "",
    "SimulationEngine::step reaches policy normalization, trade/FX, demographics, politics, ecology, spatial, production/material coefficients, SFC settlement, consumption/inventory clearing, capital/credit, prices, equity/Q/EFP, and metrics. CSVs cover 261 distinct dynamic call-site/operation keys per 2,000-tick trajectory; each run evaluated 3,292,906 calls, strictly rewrote 203,162–229,780 inputs, and saw 148,604–150,506 exact ties. The scanned source has 393 statically wrapped expressions; 132 were not dynamically evaluated in these engine-step runs (tests, dormant regimes, or helpers). Zero-argument iterator min()/max() selectors were skipped. saturating_*, explicit if, epsilon/denominator guards not expressed as min/max/clamp, assertions, input validation, and foreign calls are not counted. This is complete runtime coverage only for reachable nonempty method-style min/max/clamp calls, not all control-flow boundaries.", "",
    "Counters include repeated sector/site access. strict_changes counts returned value different from receiver; equal_to_bound counts exact receiver-bound ties separately. first_tick/raw/bound is first strict rewrite only (tick 0 means none); min_raw/max_raw are input extrema. For min/max, the expression identifies candidate and threshold; clamp has both. Only first strict threshold is stored when the limit varies. Money values are displayed in currency units.", "",
    "| source | op | expression | evals .075/.078 | changed .075/.078 | ties .075/.078 | first changed .075 | first changed .078 | raw range .075/.078 |",
    "|---|---|---|---:|---:|---:|---|---|---|",
]
for key in keys:
    loc, op = key.split("|")
    path, line = loc.rsplit(":", 1)
    path = path.replace("\\", "/")
    line = int(line)
    source_lines = open(path, encoding="utf-8").read().splitlines()
    # Runtime sites include a temporary BoundAudit import at line 1; map back
    # to the restored production source by subtracting that one line.
    expression = source_lines[line - 2].strip() if 1 < line <= len(source_lines) + 1 else ""
    expression = re.sub(r"\.audit_(clamp|min|max)\(", r".\1(", expression).replace(", file!(), line!()", "")
    a, b = data["0.0750"][key], data["0.0780"][key]
    def first(row):
        if int(row["first_tick"]) == 0:
            return "never"
        return f"{row['first_tick']}: {float(row['first_raw']):.5g} -> {float(row['first_bound']):.5g}"
    out.append(f"| {path}:{line-1} | {op} | {expression.replace('|', chr(92)+'|')} | {a['evaluations']}/{b['evaluations']} | {a['strict_changes']}/{b['strict_changes']} | {a['equal_to_bound']}/{b['equal_to_bound']} | {first(a)} | {first(b)} | {a['min_raw']}..{a['max_raw']} / {b['min_raw']}..{b['max_raw']} |")
out += [
    "", "## Explicit branches and guards not wrapped", "",
    "Examples of separate control-flow boundaries: engine.rs shock timer/saturating interval (746–765); productive labor cap and employment rate (886–889); embargo bottleneck (990); labor rationing (1020–1021); unemployment ratio (1035); government deposit funding (1169); inventory sold/shortage and zero-demand (1276–1283); surplus, bailout, bankruptcy and resolution (1439–1499); LCR intervention (1585); shortage-ratio zero guard (1671–1673); Tobin Q fallback/replacement denominator (1761–1769). sfc.rs postings, reserve/CAR/LCR headroom and zero guards occur around 393–484, 517–610, 657–673, 719–747. fixed.rs i128 saturating arithmetic is at 97,104,112,119. Ecology reserve floor and transition limits are ecology.rs:83,102–134. These branches/epsilon/assertion events are statically inventoried, not dynamically counted by the wrappers.", "",
    "## Causal timing limits", "",
    "Investment target clamp at engine.rs:1531–1532 had zero strict rewrites in the adjacent .075/.078 mechanism probe; actual smoothed investment can be negative. Labor rationing at engine.rs:1020 activates only late on .075 and never on .078, so it cannot initiate the worse path. Runtime wrapper engine.rs:943 (inventory readiness max(1)) first strictly rewrites at tick 521 for .075 (raw .999714) and tick 379 for .078 (raw .982484): after the first GDP numerical difference at tick 2 and after the GDP gap exceeds 1% at tick 182, so it is not the initial divergence. The initiating perturbation is the changed utilization coefficient; later amplified mechanism remains unresolved.", "",
]
open(base + "/audit_bounds.md", "w", encoding="utf-8", newline="").write("\n".join(out))
print(f"wrote {len(keys)} dynamic call-site rows")
