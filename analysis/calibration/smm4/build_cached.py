"""Compile frozen HEAD sources against already cached locked Cargo artifacts."""
import json, os, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "target/round11_b/source"
BUILD = ROOT / "target/round11_b/rustc"
CACHE = ROOT / "target/debug/build"
FP = CACHE / "sim-core/281a69cf3c0b2172/fingerprint/lib-sim_core.json"

def artifact(crate, dep_hash):
    encoded = dep_hash.to_bytes(8, "little").hex()
    package = CACHE / crate
    if not package.is_dir(): package = CACHE / crate.replace("_", "-")
    matches = [p.parent.parent for p in package.glob(f"*/fingerprint/lib-{crate}") if p.read_text().strip() == encoded]
    if len(matches) != 1: raise RuntimeError(f"{crate} expected 1 fingerprint match, got {matches}")
    unit = matches[0]
    path = unit / "out" / f"lib{crate}-{unit.name}.rlib"
    if not path.exists(): raise FileNotFoundError(path)
    return path

def main():
    BUILD.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, VSLANG="1033", TMP=str(BUILD), TEMP=str(BUILD))
    compiler = subprocess.check_output(["rustup", "which", "rustc"], env=env, text=True).strip()
    deps = json.loads(FP.read_text())["deps"]
    exts = {crate: artifact(crate, h) for _, crate, _, h in deps}
    # Cargo stores locked build artifacts and transitive proc-macro/dependency units
    # under many package-specific out folders in this workspace cache.
    links = sorted({p.parent for p in exts.values()} | {p for p in CACHE.glob("*/*/out") if p.is_dir()})
    search = [arg for p in links for arg in ("-L", f"dependency={p}")]
    # Cargo's prior Windows build-script output points at this pinned import library.
    # The rustc fallback expects the conventional unversioned name in a private copy.
    winlib_source = Path.home() / ".cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib/windows.0.52.0.lib"
    winlib_dir = BUILD / "native"
    winlib_dir.mkdir(exist_ok=True)
    winlib = winlib_dir / "windows.lib"
    if not winlib.exists():
        import shutil
        shutil.copyfile(winlib_source, winlib)
    search += ["-L", f"native={winlib_dir}"]
    common = ["--edition=2024", *search]
    extern = [arg for name, path in exts.items() for arg in ("--extern", f"{name}={path}")]
    core = BUILD / "libsim_core.rlib"
    def compile(args, label):
        rsp = BUILD / f"{label}.rsp"
        rsp.write_text("\n".join(args) + "\n", encoding="utf-8")
        subprocess.run([compiler, f"@{rsp}"], cwd=SOURCE, env=env, check=True)
    compile([*common, "--crate-name", "sim_core", "--crate-type", "rlib", "--cfg", 'feature="default"', "-C", "metadata=smm4_head49c8cc3", *extern, str(SOURCE / "crates/sim-core/src/lib.rs"), "-o", str(core)], "sim_core")
    exts2 = ["--extern", f"sim_core={core}", "--extern", f"rand={exts['rand']}", "--extern", f"rand_chacha={exts['rand_chacha']}"]
    for name in ("calibration_moments", "smm_calibrate"):
        compile([*common, "--crate-name", name, *exts2, str(SOURCE / f"crates/sim-core/examples/{name}.rs"), "-o", str(BUILD / f"{name}.exe")], name)
    print(BUILD)

if __name__ == "__main__": main()
