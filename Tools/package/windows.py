#!/usr/bin/env python3
"""Stage a standalone Windows x64 release from a clean Overdone checkout."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from check_content import ROOT, MOD, copy_overlay, require_public_renderer
from notices import common_notices

HERE = Path(__file__).resolve().parent
# The Visual Studio output can also contain optional vendor runtimes and
# developer files. Only take the executable itself from that directory.
DLLS = (
    "SDL2-2.0.20/lib/x64/SDL2.dll",
    "SDL2_net-2.0.1/lib/x64/SDL2_net.dll",
    "openal-soft-1.18.2-bin/bin/x64/OpenAL32.dll",
    "GameNetworkingSockets-1.4.0/win64_bin/GameNetworkingSockets.dll",
    "openssl/win64_bin/libcrypto-1_1-x64.dll",
    "protobuf/win64_bin/libprotobuf.dll",
)
NOTICES = {
    "SDL2": "SDL2-2.0.20/COPYING.txt",
    "SDL2_net": "SDL2_net-2.0.1/COPYING.txt",
    "OpenAL-soft": "openal-soft-1.18.2-bin/COPYING",
    "OculusSDK": "ovr_sdk_win_1.12.0_public/OculusSDK/LICENSE.txt",
}
RUNTIME = (
    "glslang.dll", "glslang-default-resource-limits.dll",
    "zlib.dll", "ogg.dll", "libvorbis.dll", "libvorbisfile.dll",
)
RUNTIME_NOTICES = (
    "glslang-copyright.txt", "OpenSSL.txt", "Protobuf.txt", "GameNetworkingSockets.txt",
    "openal-soft-1.18.2.tar.gz", "zlib.txt", "libogg.txt", "libvorbis.txt",
    "MinGW-w64.txt", "GCC-runtime.txt",
)
SYSTEM = set("""advapi32.dll comdlg32.dll dbghelp.dll gdi32.dll imm32.dll iphlpapi.dll
d3d11.dll d3d12.dll d3dcompiler_47.dll dxgi.dll bcrypt.dll bcryptprimitives.dll
ntdll.dll userenv.dll combase.dll rpcrt4.dll
kernel32.dll msvcrt.dll ole32.dll oleaut32.dll setupapi.dll shell32.dll user32.dll
version.dll winmm.dll ws2_32.dll msvcp140.dll vcruntime140.dll vcruntime140_1.dll""".split())


def text(*args):
    return subprocess.check_output(args, text=True, errors="replace").strip()


def verify_imports(out):
    binaries = [out / "Overdone.exe", *out.glob("*.dll")]
    available = SYSTEM | {p.name.lower() for p in binaries}
    tool = shutil.which("x86_64-w64-mingw32-objdump") or "objdump"
    for path in binaries:
        table = text(tool, "-p", path)
        if "file format pei-x86-64" not in table:
            raise ValueError(f"Expected x64 PE file at {path}")
        imports = re.findall(r"dll name:\s*(\S+)", table.lower())
        if not imports:
            raise ValueError(f"Could not read imports for {path}")
        for name in imports:
            if name not in available and not name.startswith("api-ms-win-"):
                raise ValueError(f"Review unbundled dependency {name} in {path.name}")


def copy_file(source, dest):
    if not source.is_file() or source.is_symlink():
        raise ValueError(f"Expected a regular file at {source}")
    shutil.copy2(source, dest)


def stage(exe, runtime, out):
    git = ("git", "-C", ROOT)
    if text(*git, "status", "--porcelain", "--untracked-files=no"):
        raise ValueError("Commit the source and rebuild before staging")
    revision = text(*git, "rev-parse", "HEAD")
    version = (ROOT / "VERSION").read_text().strip()
    image = exe.read_bytes()
    require_public_renderer(image)
    for field in (revision, version):
        if field.encode("ascii") + b"\0" not in image:
            raise ValueError("The executable must be built from the current commit")
    copy_overlay(out, out / MOD)
    copy_file(exe, out / "Overdone.exe")
    copy_file(HERE / "PLAY-WINDOWS.md", out / "PLAY.md")
    for name in ("VERSION", "LICENSE"):
        copy_file(ROOT / name, out / name)
    (out / "REVISION").write_text(revision + "\n")
    for path in DLLS:
        copy_file(ROOT / "Libraries" / path, out)
    for name in RUNTIME:
        copy_file(runtime / name, out)
    verify_imports(out)
    notices = out / "licenses"
    notices.mkdir()
    common_notices(notices)
    copy_file(ROOT / "Source/Graphics/Direct3D/THIRD_PARTY.txt", notices / "Direct3D.txt")
    for name, path in NOTICES.items():
        copy_file(ROOT / "Libraries" / path, notices / (name + ".txt"))
    for name in RUNTIME_NOTICES:
        copy_file(runtime / name, notices)
    with (notices / "THIRD_PARTY.txt").open("a", encoding="utf-8") as f:
        f.write("""
This product includes software developed by the OpenSSL Project
for use in the OpenSSL Toolkit (https://www.openssl.org/).
This product includes cryptographic software written by Eric Young
(eay@cryptsoft.com) and software written by Tim Hudson (tjh@cryptsoft.com).

OpenAL Soft 1.18.2 is dynamically linked. Its source is included in
openal-soft-1.18.2.tar.gz. A compatible replacement can be used as OpenAL32.dll.
The MinGW builds of libogg 1.3.6, libvorbis 1.3.7, zlib 1.3.2 and glslang
16.2.0 are described in Tools/package/windows_runtime.sh in the source.
""")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    if out.exists() or args.output.is_symlink():
        parser.error("Choose a new output directory")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        stage(args.exe, args.runtime, Path(tmp))
        Path(tmp).chmod(0o755)
        Path(tmp).rename(out)
    print("Staged", out)


if __name__ == "__main__":
    main()
