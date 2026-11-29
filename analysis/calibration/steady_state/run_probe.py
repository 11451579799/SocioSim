"""Run the six preregistered cases once, with at most two active case processes."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess


PRESETS = ("legacy", "keynesian_sfc")
SCENARIOS = ("baseline", "government_018", "labor_150")


def run_one(executable, output, preset, scenario):
    prefix = f"{preset}_{scenario}"
    with (output / f"{prefix}.log").open("xb") as log:
        subprocess.run([str(executable), preset, scenario, str(output)], stdout=log, stderr=log, check=True)
    print(f"{prefix}: 20,000 ticks complete", flush=True)


def run(executable, output):
    output.mkdir(parents=True, exist_ok=False)
    with ThreadPoolExecutor(max_workers=2) as workers:
        for scenario in SCENARIOS:
            pair = [workers.submit(run_one, executable, output, preset, scenario) for preset in PRESETS]
            for result in pair:
                result.result()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    run(args.executable.resolve(), args.output_directory.resolve())
