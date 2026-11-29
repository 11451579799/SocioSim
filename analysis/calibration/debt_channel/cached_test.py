"""Build and run current sim-core unit tests against Cargo's locked local dependencies."""

import json
import os
from pathlib import Path
import subprocess


REPO = Path(__file__).resolve().parents[3]
CACHE = REPO / "target/debug/build"
FINGERPRINT = CACHE / "sim-core/87eb77b9811de1a8/fingerprint/test-lib-sim_core.json"


def main():
    output = REPO / "target/debt_channel_test"
    output.mkdir(exist_ok=True)
    env = dict(os.environ, VSLANG="1033", TMP=str(output), TEMP=str(output))
    compiler = subprocess.check_output(["rustup", "which", "rustc"], env=env, text=True).strip()
    args = [
        compiler, "--edition=2024", "--test", "--crate-name", "sim_core",
        "--cfg", 'feature="default"', "-C", "metadata=debt_channel_tests",
    ]
    recorded_inputs = REPO / "analysis/credit_demand_anchor/v2/rustc_link_inputs.txt"
    for line in recorded_inputs.read_text().splitlines():
        kind, value = line.split("=", 1)
        path = Path(value)
        if kind == "dependency_search_path" and path.parent.parent.name != "sim-core":
            args += ["-L", f"dependency={CACHE.joinpath(*path.parts[-3:])}"]
        elif kind == "native_search_path":
            args += ["-L", f"native={path}"]

    for _, crate, _, dependency_hash in json.loads(FINGERPRINT.read_text())["deps"]:
        encoded = dependency_hash.to_bytes(8, "little").hex()
        package = CACHE / crate
        if not package.is_dir():
            package = CACHE / crate.replace("_", "-")
        matches = [
            flag.parent.parent
            for flag in package.glob(f"*/fingerprint/lib-{crate}")
            if flag.read_text().strip() == encoded
        ]
        if len(matches) != 1:
            raise ValueError(f"Expected a unique locked Cargo dependency for {crate}: {matches}")
        unit = matches[0]
        artifact = unit / "out" / f"lib{crate}-{unit.name}.rlib"
        if not artifact.is_file():
            raise FileNotFoundError(artifact)
        args += ["-L", f"dependency={artifact.parent}", "--extern", f"{crate}={artifact}"]

    binary = output / "sim_core_tests.exe"
    args += [str(REPO / "crates/sim-core/src/lib.rs"), "-o", str(binary)]
    subprocess.run(args, env=env, cwd=REPO, check=True)
    return subprocess.run([binary], env=env, cwd=REPO).returncode


if __name__ == "__main__":
    raise SystemExit(main())
