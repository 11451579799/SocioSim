"""Recompile both archive sources with Cargo's existing locked dependency artifacts."""

import argparse
import json
import os
from pathlib import Path
import subprocess


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]


def build(source, destination, temp):
    if source.parent != (REPO / "target").resolve() or not source.name.startswith("strike_wedge_source"):
        raise SystemExit("Expected the archived source tree under target.")
    for path in (destination, temp):
        if path.parent != (REPO / "target").resolve() or not path.name.startswith("strike_wedge_"):
            raise SystemExit("Build and temporary outputs must have isolated target paths.")
        path.mkdir(exist_ok=True)
    env = dict(os.environ, VSLANG="1033", TMP=str(temp), TEMP=str(temp), CARGO_TARGET_DIR=str(destination))
    compiler = subprocess.check_output(["rustup", "which", "rustc"], env=env, text=True).strip()

    # The recognized, successful prior Cargo dev dependency graph is read-only.
    # Only the third-party dependency artifacts may be reused.
    prior_inputs = REPO / "analysis/credit_demand_anchor/v2/rustc_link_inputs.txt"
    inputs = [line.split("=", 1) for line in prior_inputs.read_text().splitlines()]
    cache = REPO / "target/debug/build"
    search_args = []
    for kind, value in inputs:
        path = Path(value)
        if kind == "dependency_search_path":
            relative = path.parent.parent.name, path.parent.name, path.name
            if relative[0] != "sim-core":
                search_args += ["-L", f"dependency={cache.joinpath(*relative)}"]
        if kind == "native_search_path":
            search_args += ["-L", f"native={path}"]
    fingerprint = cache / "sim-core/281a69cf3c0b2172/fingerprint/lib-sim_core.json"
    externs = {}
    for _, crate, _, dependency_hash in json.loads(fingerprint.read_text())["deps"]:
        encoded = dependency_hash.to_bytes(8, "little").hex()
        package = cache / crate
        if not package.is_dir():
            package = cache / crate.replace("_", "-")
        matches = [
            flag.parent.parent
            for flag in package.glob(f"*/fingerprint/lib-{crate}")
            if flag.read_text().strip() == encoded
        ]
        if len(matches) != 1:
            raise SystemExit(f"Expected unique locked Cargo dependency for {crate}: {matches}")
        unit = matches[0]
        artifact = unit / "out" / f"lib{crate}-{unit.name}.rlib"
        if not artifact.is_file():
            raise SystemExit(f"Missing linkable Cargo dependency {artifact}")
        externs[crate] = artifact

    args = [compiler, "--edition=2024", *search_args]
    for name, artifact in externs.items():
        print(f"{name}={artifact}", flush=True)
    core = destination / "libsim_core.rlib"
    core_externs = [part for name, path in externs.items() for part in ("--extern", f"{name}={path}")]
    subprocess.run(
        [*args, "--crate-name", "sim_core", "--crate-type", "rlib", "--cfg", 'feature="default"',
         "-C", "metadata=strike_wedge_round9", *core_externs,
         str(source / "crates/sim-core/src/lib.rs"), "-o", str(core)],
        env=env, cwd=source, check=True,
    )
    subprocess.run(
        [*args, "--crate-name", "strike_wedge_probe", "--extern", f"sim_core={core}",
         "--extern", f"serde_json={externs['serde_json']}",
         str(source / "crates/sim-core/examples/strike_wedge_probe.rs"),
         "-o", str(destination / "strike_wedge_probe.exe")],
        env=env, cwd=source, check=True,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("build", type=Path)
    parser.add_argument("temp", type=Path)
    args = parser.parse_args()
    build(args.archive.resolve(), args.build.resolve(), args.temp.resolve())
