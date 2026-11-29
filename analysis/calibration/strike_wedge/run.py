"""Run the five fixed seed-42 cases once, with a single active simulation."""

import argparse
from pathlib import Path
import subprocess


CASES = (
    ("legacy", "baseline"),
    ("legacy", "strike_off"),
    ("keynesian_sfc", "baseline"),
    ("keynesian_sfc", "strike_off"),
    ("legacy", "low_strike_utilization_plan"),
)


def run(executable, directory):
    directory.mkdir(parents=True, exist_ok=False)
    for preset, scenario in CASES:
        prefix = f"{preset}_{scenario}"
        with (directory / f"{prefix}.log").open("xb") as log:
            process = subprocess.run(
                [str(executable), preset, scenario, str(directory)],
                stdout=log, stderr=log,
            )
        print((directory / f"{prefix}.log").read_text(), end="", flush=True)
        process.check_returncode()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    run(args.executable.resolve(), args.output_directory.resolve())
