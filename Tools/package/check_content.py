"""Review the tracked game overlay before copying it. Never walk an install tree."""
from pathlib import Path
import os
import shutil
import subprocess
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
MOD = Path("mod/overgrowth-online")
MODULES = {"ctf", "deathmatch", "survival", "progression", "scaling"}
ROOT_FILES = {"core_reference_manifest.xml", "defaults.txt", "gamecontrollerdb.txt",
              "overhaul_online.txt", "preload.xml", "shader_preload.xml", "weapon_categories.xml"}
SHADERS = {".glsl", ".frag", ".vert", ".geom", ".comp", ".tess_ctrl", ".tess_eval"}
ART = {"ctf/ctf-marker.png", "ctf/ctf.jpg", "deathmatch/deathmatch.jpg",
       "survival/og-online-survival.jpg", "survival/survival-neutral.png",
       "scaling/og-online-scaling.jpg", "progression/og-online-progression.jpg"}


def require_public_renderer(executable):
    # NGX is statically linked on both platforms. A DLL allowlist alone
    # cannot distinguish our local SDK build. This is the project ID used
    # exclusively in vk_ngx.cpp and the optional DirectX/OpenGL bridge.
    if b"6d1f3a92-5c4e-4b8a-9e07-2f6b8c1d4a53" in executable:
        raise ValueError("Local DLSS build. Use -DOVERDONE_FETCH_DLSS=OFF -DDLSS_SDK:PATH= for a public package.")


def allowed(path):
    """Only scripts, selectors, reference descriptors and reviewed UI images."""
    if path.is_relative_to(MOD):
        name = path.relative_to(MOD)
        return (str(name) in {"mod.xml", "NOTICE.txt"} or
                name.as_posix() == "Data/Images/overdone-overhaul.png" or
                name.parent == Path("Data/Scripts") and name.suffix == ".as" or
                name.parent == Path("Data/Objects/overhaul/battle") and name.suffix == ".xml")
    if path.parent == Path("Data"):
        return path.name in ROOT_FILES
    if path.is_relative_to("Data/GLSL"):
        return path.suffix in SHADERS
    if path.is_relative_to("Data/Scripts"):
        return path.suffix == ".as" or path.name in {
            "arena_level_paths.xml", "multi_arena_paths.xml",
            "CREDIT TO ELEGARO.txt", "CREDIT TO HALZOID.txt", "CREDIT TO THOMASON.txt"}
    if path.as_posix() == "Data/Items/heavenly_blade.xml":
        return True
    if path.parent == Path("Data/Objects/pvp"):
        return path.name in {"planted.xml", "plinth.xml", "powerup.xml", "ring.xml", "zone.xml"}
    if not path.is_relative_to("Data/Mods") or len(path.parts) < 4:
        return False
    folder = path.parts[2]
    mode = folder.removeprefix("og-online-")
    if mode not in MODULES or folder != "og-online-" + mode:
        return False
    entry = Path(*path.parts[3:])
    return (entry == Path("mod.xml") or
            mode == "deathmatch" and entry == Path("Data/PvP/layouts.txt") or
            entry.is_relative_to("Data/Scripts") and entry.suffix == ".as" or
            entry.parent == Path("Data/Images") and f"{mode}/{entry.name}" in ART or
            mode == "ctf" and entry.parent == Path("Data/Objects/ctf") and entry.name in {
                "base.xml", "capture.xml", "combined.xml", "pedestal.xml",
                "pennant.xml", "scoring_ring.xml", "staff.xml"})


def check_file(root, path):
    src = root / path
    if not allowed(path) or not src.is_file() or src.resolve() != src:
        raise ValueError(f"Unreviewed or linked game content: {path}")
    if path.suffix != ".xml":
        return
    data = src.read_bytes()
    if any(tag in data for tag in (b"<Terrain>", b"<ActorObjects>", b"<EnvObjects>",
                                    b"<VariantOf>", b"<Type>saved</Type>")):
        raise ValueError(f"Level data in overlay: {path}")
    if path.is_relative_to(MOD / "Data/Objects"):
        actor = ET.fromstring(data)
        if (actor.tag != "Actor" or [node.tag for node in actor] != ["Character", "ControlScript"]
                or any(len(node) for node in actor) or not actor.findtext("Character", "").startswith("Data/Characters/")):
            raise ValueError(f"Expected an actor reference: {path}")
    if path.name == "heavenly_blade.xml":
        item = ET.fromstring(data)
        if item.get("base_item") != "Bastard" or any(n.tag not in {"label", "points", "lines", "physics"} for n in item):
            raise ValueError("Only the objective blade's gameplay overrides belong here")


def reviewed_files(root=ROOT):
    root = root.resolve()
    output = subprocess.check_output(["git", "-C", root, "ls-files", "-z", "--", "Data", "mod"])
    paths = set()
    for name in output.split(b"\0"):
        if not name:
            continue
        path = Path(os.fsdecode(name))
        if path.is_relative_to("Data/BlenderScript"):
            if path.suffix.lower() in {".blend", ".anm", ".obj", ".fbx"} or "working rigs" in path.parts:
                raise ValueError(f"Local rig in source: {path}")
            continue
        check_file(root, path)
        paths.add(path)
    required = {MOD / "mod.xml", MOD / "NOTICE.txt", MOD / "Data/Images/overdone-overhaul.png",
                Path("Data/Items/heavenly_blade.xml"), Path("Data/weapon_categories.xml")}
    if required - paths:
        raise ValueError(f"Missing overlay files: {required - paths}")
    return sorted(paths)


def copy_overlay(online, optional):
    for path in reviewed_files():
        dest = (optional / path.relative_to(MOD) if path.is_relative_to(MOD) else online / path)
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / path, dest)
    shutil.copy2(ROOT / "LICENSE", optional / "LICENSE")


if __name__ == "__main__":
    paths = reviewed_files()
    print(f"Checked {len(paths)} game files including {sum(p.is_relative_to(MOD) for p in paths)} optional Overhaul files")
