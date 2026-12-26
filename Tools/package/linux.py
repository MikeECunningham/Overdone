#!/usr/bin/env python3
"""Stage the standalone Ubuntu x86-64 build from a clean Overdone checkout."""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

from check_content import ROOT, MOD, copy_overlay, require_public_renderer
from notices import common_notices

HERE = Path(__file__).resolve().parent
CLIENT = "OvergrowthOnline.bin.x86_64"
# Keep ABI-specific libraries beside the game. SDL, OpenAL, GTK, crypto and
# the graphics driver remain system packages so their security updates apply.
RUNTIME = {
    "libprotobuf.so.32": "libprotobuf32t64",
    "libSDL2_net-2.0.so.0": "libsdl2-net-2.0-0",
}


def text(*args):
    return subprocess.check_output(args, text=True).strip()


def config(build):
    settings = {}
    for line in (build / "CMakeCache.txt").read_text().splitlines():
        if line and not line.startswith(("//", "#")) and "=" in line:
            key, value = line.split("=", 1)
            settings[key.split(":")[0]] = value
    for key, expected in {
        "CMAKE_BUILD_TYPE": "Release", "AUX_DATA": "",
        "ENABLE_STEAMWORKS": "OFF", "ENABLE_GAMENETWORKINGSOCKETS": "ON",
        "NRD_SDK": "", "DLSS_SDK": "", "OVERDONE_FETCH_DLSS": "OFF", "FIDELITYFX_SDK": "",
    }.items():
        if settings.get(key, "").upper() != expected.upper():
            raise ValueError(f"Build with -D{key}={expected} for standalone Linux packages")
    if Path(settings["CMAKE_HOME_DIRECTORY"]).resolve() != ROOT / "Projects":
        raise ValueError("Run the packager from the checkout used for the build")
    return settings


def stage(build, out):
    settings = config(build)
    require_public_renderer((build / CLIENT).read_bytes())
    git = ("git", "-C", ROOT)
    if text(*git, "status", "--porcelain", "--untracked-files=no"):
        raise ValueError("Commit the source and rebuild before staging")
    revision = text(*git, "rev-parse", "HEAD")
    version = (ROOT / "VERSION").read_text().strip()
    if f"{version}+git.{revision[:12]}" not in text(build / CLIENT, "--version"):
        raise ValueError("The executable must be built from the current commit")

    copy_overlay(out, out / MOD)
    for name in ("overdone", "PLAY.md"):
        shutil.copy2(HERE / name, out / name)
    for name in ("VERSION", "LICENSE"):
        shutil.copy2(ROOT / name, out / name)
    (out / "REVISION").write_text(revision + "\n")
    exe = out / CLIENT
    subprocess.run(["strip", "--strip-unneeded", "-o", exe, build / CLIENT], check=True)
    subprocess.run(["patchelf", "--set-rpath", "$ORIGIN/lib64", exe], check=True)
    libs = out / "lib64"
    notices = out / "licenses"
    libs.mkdir()
    notices.mkdir()
    for soname, package in RUNTIME.items():
        shutil.copy2(Path("/usr/lib/x86_64-linux-gnu") / soname, libs / soname)
        shutil.copy2(Path("/usr/share/doc") / package / "copyright", notices / (package + ".txt"))
    for name in ("libglslang.so", "libglslang-default-resource-limits.so"):
        shutil.copy2(build / name, out / name)
    shutil.copy2(build / "glslang-copyright.txt", notices / "glslang.txt")
    gns = settings.get("OVERGROWTH_GNS_SOURCE_DIR") or build / "_deps/overgrowth_gns-src"
    shutil.copy2(Path(gns) / "LICENSE", notices / "GameNetworkingSockets.txt")
    common_notices(notices)
    needed = text("patchelf", "--print-needed", exe).splitlines()
    if not set(RUNTIME).issubset(needed):
        raise ValueError("Shared library requirements changed. Review bundled libraries.")
    subprocess.run([exe, "--version"], check=True, cwd=out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    if out.exists() or args.output.is_symlink():
        parser.error("Choose a new directory")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        stage(args.build.resolve(), Path(tmp))
        Path(tmp).chmod(0o755)
        Path(tmp).rename(out)
    print("Staged", out)


if __name__ == "__main__":
    main()
