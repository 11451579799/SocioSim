"""Capture the live sim-core source and add read-only measurements in an isolated copy."""

import argparse
import importlib.util
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


REPO = Path(__file__).resolve().parents[3]


def replace(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"Expected one attribution anchor: {old}")
    return source.replace(old, new)


def capture(destination, frozen):
    assert destination.parent == REPO / "target"
    assert destination.name.startswith("strike_wedge_source_debt_channel_")
    destination.mkdir()
    crate = destination / "crates/sim-core"
    if frozen:
        archive = destination / "base.tar"
        with archive.open("wb") as stream:
            subprocess.run(
                ["git", "archive", "78cc1ceb0faa08d3a8ea5b7c015465dd1d606abe", "crates/sim-core/src"],
                cwd=REPO, stdout=stream, check=True,
            )
        subprocess.run(["tar", "-xf", archive, "-C", destination], cwd=REPO, check=True)
        subprocess.run(
            ["git", "apply", f"--directory={destination.relative_to(REPO).as_posix()}",
             "analysis/calibration/debt_channel/pre_worktree.patch"],
            cwd=REPO, check=True,
        )
    else:
        shutil.copytree(REPO / "crates/sim-core/src", crate / "src")
    (crate / "examples").mkdir()
    shutil.copyfile(
        REPO / "analysis/calibration/debt_channel/probe.rs",
        crate / "examples/strike_wedge_probe.rs",
    )
    return crate


def instrument(crate):
    probe = crate / "examples/strike_wedge_probe.rs"
    source = probe.read_text(encoding="utf-8")
    source = source.replace("#[cfg(debt_attribution)]", "#[cfg(all())]")
    source = source.replace("#[cfg(not(debt_attribution))]", "#[cfg(any())]")
    probe.write_text(source, encoding="utf-8")
    path = crate / "src/engine.rs"
    source = path.read_text(encoding="utf-8")
    old = "    pub fn step(&mut self, mut next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {"
    source = replace(source, old, """    pub fn step(&mut self, next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {
        self.step_with_debt_probe(next_policy, None)
    }

    pub fn step_with_debt_probe(
        &mut self, mut next_policy: PolicyPrimitives, out: Option<&mut dyn std::io::Write>,
    ) -> Result<TickReport, LedgerError> {
        let mut desired_anchor_delta = 0_i128;
        let mut extra_requested_raw = 0_i128;
        let mut wage_issued = 0_i128;
        let mut extra_issued = 0_i128;
        let mut repayments = 0_i128;
        let mut accrued = 0_i128;
        let mut paid_interest = 0_i128;
        let opening_nominal_capital = out.as_ref().map(|_| {
            self.state.ledger.firm_capital_stock.iter().sum::<f64>() * self.state.cpi
        });
        let opening_deposits = out.as_ref().map(|_| {
            self.state.ledger.firm_deposits.iter().map(|v| v.raw()).sum::<i128>()
        });
    """)
    source = replace(
        source, "            let total_requested = wage_gap_total.max(delta_demand);",
        """            desired_anchor_delta = delta_demand.raw();
            let total_requested = wage_gap_total.max(delta_demand);
            extra_requested_raw = total_requested.raw() - wage_gap_total.raw();""",
    )
    old = "                let extra_granted = self.state.ledger.post_loan(s, extra_request)?;"
    source = replace(source, old, old + """
                wage_issued += wage_granted.raw();
                extra_issued += extra_granted.raw();""")
    old = "            let interest = interest_accrued.min(self.state.ledger.firm_deposits[s].max_zero());"
    source = replace(source, old, old + """
            accrued += interest_accrued.raw();
            paid_interest += interest.raw();""")
    source = replace(
        source, "                let _ = self.state.ledger.repay_loan(s, repayment);",
        "                repayments += self.state.ledger.repay_loan(s, repayment).raw();",
    )
    old = "        let admin_wages = Money::from_f64("
    source = replace(source, old, """        let after_origination = out.as_ref().map(|_| self.state.ledger.total_loans().raw());

""" + old)
    old = "        Ok(TickReport {"
    source = replace(source, old, """        if let Some(out) = out {
            let opening = credit_anchor_opening_loans.unwrap().raw();
            let after_origination = after_origination.unwrap();
            let closing = self.state.ledger.total_loans().raw();
            let other_principal = 0_i128; // Both posting sites are classified for Anchor On.
            let capitalized_interest = 0_i128; // Interest transfers deposits only.
            let writeoffs = total_tick_writeoff.raw();
            let stock_residual = closing - (
                opening + wage_issued + extra_issued + capitalized_interest
                + other_principal - repayments - writeoffs
            );
            assert_eq!(after_origination, opening + wage_issued + extra_issued, "tick {next_tick}");
            assert_eq!(stock_residual, 0, "tick {next_tick}");
            let raw_sfc = self.state.ledger.net_financial_assets_raw()?;
            assert_eq!(raw_sfc, 0, "tick {next_tick}");
            let target = credit_anchor_target.unwrap().raw();
            let wage_request = anchor_wage_gaps.iter().map(|v| v.raw()).sum::<i128>();
            let wage_bill = wage_bills.iter().map(|v| v.raw()).sum::<i128>();
            let closing_deposits = self.state.ledger.firm_deposits.iter().map(|v| v.raw()).sum::<i128>();
            let opening_nominal_capital = opening_nominal_capital.unwrap();
            let opening_deposits = opening_deposits.unwrap();
            let paid_wages = total_firm_wages.raw();
            let admin_wages = admin_wages.raw();
            let annual_denominator = (nominal_gdp * 12.0).max(1.0);
            writeln!(out, "{next_tick},{opening},{after_origination},{closing},{target},{wage_request},{wage_issued},{desired_anchor_delta},{extra_requested_raw},{extra_issued},{other_principal},{repayments},{writeoffs},{accrued},{paid_interest},{capitalized_interest},{opening_deposits},{closing_deposits},{nominal_gdp:.17e},{annual_denominator:.17e},{opening_nominal_capital:.17e},{wage_bill},{paid_wages},{admin_wages},{stock_residual},{raw_sfc}")
                .expect("write debt attribution");
        }
""" + old)
    path.write_text(source, encoding="utf-8")


def run(phase, output, tag, frozen):
    target = REPO / "target"
    if not tag.isascii() or not tag.isalnum():
        raise ValueError("Use an alphanumeric archive tag.")
    suffix = f"debt_channel_{phase}_{tag}"
    source = target / f"strike_wedge_source_{suffix}"
    build = target / f"strike_wedge_build_{suffix}"
    temp = target / f"strike_wedge_tmp_{suffix}"
    crate = capture(source, frozen)
    if phase == "pre":
        instrument(crate)
    cached_builder = REPO / "analysis/calibration/strike_wedge/build_cached.py"
    spec = importlib.util.spec_from_file_location("build_cached", cached_builder)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    module.build(source, build, temp)
    runs = [("default", "42"), ("default", "1")]
    if phase == "pre":
        runs.append(("attribution", "42"))
    else:
        runs.extend(
            (f"pilot_{scale}_{limit}", seed)
            for scale in ("0.10", "0.20")
            for limit in ("0.60", "1.00", "1.40")
            for seed in ("42", "1")
        )
    output.mkdir(parents=True, exist_ok=True)
    executable = build / "strike_wedge_probe.exe"
    def launch(run):
        scenario, seed = run
        result = subprocess.run([executable, phase, scenario, seed, output], cwd=REPO)
        return scenario, seed, result.returncode

    with ThreadPoolExecutor(max_workers=4) as workers:
        exits = list(workers.map(launch, runs))
    print(f"{phase} run exits {exits}", flush=True)
    return any(code for _, _, code in exits)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=["pre", "post"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--tag", default="a")
    parser.add_argument("--frozen-pre", action="store_true")
    args = parser.parse_args()
    if args.frozen_pre and args.phase != "pre":
        parser.error("--frozen-pre requires phase pre")
    raise SystemExit(run(args.phase, args.output.resolve(), args.tag, args.frozen_pre))
