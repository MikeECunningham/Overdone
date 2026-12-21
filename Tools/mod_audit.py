#!/usr/bin/env python3
"""Inspect local Overgrowth mod folders without enabling or executing anything.

Pass one or more mod sources, or individual folders containing mod.xml. Use
--game for the Overgrowth install root and --json for per-file evidence.
Paths are matched case-insensitively, as in the game's asset lookup. A link
to an installed provider is a dependency candidate, never an activation rule.
"""

import argparse
from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET


ENGINE = Path(__file__).resolve().parents[1]
CALLS = {
    "random": r"rand|RangedRandomFloat|RangedRandomInt|randf|RandomInt|RandomFloat|LichRandom",
    "timeline": r"Lich(?:InTick|Tick|Random|RegisterAccumulator|Accumulate|Accumulator)",
    "timer": r"ImGui_GetTime|StartStopwatch|StopAndReportStopwatch",
    "save": r"GetSavedLevel|GetGlobalSave|GetSave|GetCampaignSave|WriteInPlace",
    "config": r"(?:Get|Set)ConfigValue\w+|SaveConfig",
    "objects": r"(?:Create|Delete|QueueDelete|Spawn)Object\w*",
    "transition": r"LoadLevel\w*|LoadCampaign\w*|SendCallback|SetCampaignID",
    "input": r"GetInput\w*|GetKeyboard\w*|GetMouse\w*|GetGamepad\w*",
    "raw_input": r"GetRaw(?:Controller|Mouse|Keyboard)Inputs",
    "files": r"LoadFile|WriteFile|ReadFile|GetFileModifiedTime",
    "network": r"Online_\w*|Register\w*State|Send\w*State|IsMultiplayer",
    "session": r"Session\w*|BeforeSessionSave",
}
SIGNALS = {kind: re.compile(r"\b(?:" + names + r")\s*\(") for kind, names in CALLS.items()}
COMMENTS = re.compile(r'("(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\')|//[^\n]*|/\*.*?\*/', re.S)
SAVED_NAME = re.compile(r'\bGetSavedLevel\s*\(\s*"([^"\r\n]*)"\s*\)')
LEVEL_SCRIPT = re.compile(r"<(Script|PCScript|NPCScript)>\s*([^<>\r\n]+\.as)\s*</\1>", re.I)
INCLUDE = re.compile(r'^\s*#\s*include\s+"([^"\r\n]+\.as)"', re.M | re.I)
SHADER = re.compile(r"<ShaderName>\s*([A-Za-z0-9_./-]+)(?=[\s<])", re.I)
REFERENCES = re.compile(
    r"""(?:["'>])\s*(Data[/\\][^<>"'\r\n]+\.(?:xml|as|obj|anm|phxbn|fzx|json|ogg|tga|png|jpg|dds|crn))\s*(?=["'<])""",
    re.I,
)
ENTRY_POINTS = {"aschar.as", "enemycontrol.as", "playercontrol.as", "level.as",
                "mainmenu.as", "menu_common.as", "arena.as", "arena_level.as",
                "multi_arena.as", "versus.as", "versusmode.as"}


def folders(root):
    if (root / "mod.xml").is_file():
        return [root]
    return sorted(p for p in root.iterdir() if (p / "mod.xml").is_file())


def manifest(folder):
    text = (folder / "mod.xml").read_text(encoding="utf-8-sig").strip()
    # The legacy TinyXML parser accepts these non-standard spellings.
    text = re.sub(r"^<\?\s*xml[^>]*\?>", "", text)
    text = re.sub(r'\bis_linear=(true|false)\b', r'is_linear="\1"', text)
    if "<!DOCTYPE" in text:
        raise ValueError("Unsupported DOCTYPE in mod.xml")
    xml = ET.fromstring(text)
    if xml.tag != "Mod" or not xml.findtext("Id", "").strip():
        raise ValueError("Expected a Mod with an Id in mod.xml")
    return xml


def assets(root):
    base = root / "Data"
    result = {}
    for parent, directories, names in os.walk(base):
        directory = Path(parent)
        if directory == base:
            directories[:] = [d for d in directories if d.casefold() != "mods"]
        for name in names:
            path = directory / name
            if path.is_file():
                key = path.relative_to(root).as_posix().casefold()
                result[key] = path
                # FindImagePath accepts a converted-only mod. The source
                # image named in the level need never have been shipped.
                if key.endswith(("_converted.dds", "_converted.crn")):
                    result.setdefault(key[:-len("_converted.dds")], path)
    return result


def levels(xml):
    for item in xml.iter("Level"):
        name = (item.get("path", item.text) or "").strip().replace("\\", "/")
        name = re.sub(r"[\t\r\n]+(?=\.xml$)", "", name)
        if name:
            yield name if name.casefold().startswith("data/") else "Data/Levels/" + name


def replay_inputs(folder, files):
    """Describe the extra fields a level asks to record. Never open a save."""
    result = {}
    for key, path in sorted(files.items()):
        if not key.endswith(".replay.json"):
            continue
        name = path.relative_to(folder).as_posix()
        if key[:-len(".replay.json")] + ".xml" not in files:
            result[name] = {"warning": "No adjacent level XML"}
            continue
        try:
            if path.is_symlink() or path.stat().st_size > 8192:
                raise ValueError
            data = json.loads(path.read_text(encoding="utf-8"))
            fields = data["strings"]
            if (set(data) != {"strings"} or not isinstance(fields, list)
                    or not 1 <= len(fields) <= 32):
                raise ValueError
            selected = set()
            for field in fields:
                if (not isinstance(field, dict) or set(field) != {"record", "key"}
                        or any(not isinstance(s, str) or not s.strip() or len(s.encode()) > 128
                               or re.search(r"[\x00-\x1f\x7f-\x9f]", s) for s in field.values())):
                    raise ValueError
                selected.add((field["record"], field["key"]))
            if len(selected) != len(fields):
                raise ValueError
            result[name] = {"strings": fields}
        except (ValueError, OSError, KeyError, TypeError, RecursionError):
            result[name] = {"warning": "Check replay input declaration"}
    return result


def inspect(folder, files):
    xml = manifest(folder)
    calls = Counter()
    sites = defaultdict(list)
    references = {}
    graph = {}
    named_saves = set()
    script_levels = set()
    declared_levels = list(levels(xml))
    named_maps = {s.casefold() for s in declared_levels}
    for key, file in files.items():
        if not key.endswith((".xml", ".as")):
            continue
        text = file.read_text(encoding="utf-8-sig", errors="replace")
        edges = set()
        if key.endswith(".as"):
            text = COMMENTS.sub(lambda m: m[1] or " ", text)
            scripts = INCLUDE.findall(text)
            named_saves.update(SAVED_NAME.findall(text))
            code = COMMENTS.sub(" ", text)
            for kind, pattern in SIGNALS.items():
                count = len(pattern.findall(code))
                if count:
                    calls[kind] += count
                    sites[kind].append(file.relative_to(folder).as_posix())
        else:
            text = re.sub("<!--.*?-->", "", text, flags=re.S)
            scripts = [name for _, name in LEVEL_SCRIPT.findall(text)]
            for shader in SHADER.findall(text):
                if shader in ("cubemap", "cubemapobj", "cubemapobjchar", "cubemapobjitem"):
                    continue  # Legacy material aliases resolved by the engine.
                for ext in ("vert", "frag"):
                    ref = f"Data/GLSL/{shader}.{ext}"
                    references.setdefault(ref.casefold(), ref)
                    edges.add(ref.casefold())
        # Level::FindScript also tries the script directory. Resolve literal
        # includes so a mode's transitive dependencies appear under its map.
        for script in scripts:
            script = script.strip().replace("\\", "/")
            if not script.casefold().startswith("data/"):
                script = "Data/Scripts/" + script
            edges.add(script.casefold())
            references.setdefault(script.casefold(), script)
        for ref in REFERENCES.findall(text):
            ref = ref.replace("\\", "/")
            references.setdefault(ref.casefold(), ref)
            edges.add(ref.casefold())
            path = ref.casefold()
            if (key.endswith(".as") and path.startswith("data/levels/") and path.endswith(".xml")
                    and path in files and path not in named_maps):
                script_levels.add(files[path].relative_to(folder).as_posix())
        if edges:
            graph[key] = edges
    session = xml.find("Session")
    info = {
        "folder": folder.name,
        "id": xml.findtext("Id", "").strip(),
        "name": xml.findtext("Name", folder.name).strip(),
        "version": xml.findtext("Version", "").strip(),
        "levels": declared_levels,
        "script_levels": sorted(script_levels),
        "other_level_xml": sorted(
            file.relative_to(folder).as_posix() for key, file in files.items()
            if key.startswith("data/levels/") and key.endswith(".xml") and key not in named_maps
            and not key.endswith((".nav.xml", "_linfo.xml"))
        ),
        "named_saves": sorted(named_saves),
        "replay_inputs": replay_inputs(folder, files),
        "hooks": [node.text.strip() for node in xml.iter("LevelHookFile")
                  if node.text and node.text.strip()],
        "online": xml.findtext("SupportsOnline", "").strip().lower() == "true",
        "session": dict(session.attrib) if session is not None else None,
        "requires": [{"id": item.findtext("Id", "").strip(),
                      "version": item.findtext("Version", "").strip()}
                     for item in xml.findall("ModDependency")],
        "scripts": sum(key.endswith(".as") for key in files),
        "shaders": sum(key.startswith("data/glsl/") for key in files),
        "calls": dict(sorted(calls.items())),
        "sites": {k: sorted(v) for k, v in sorted(sites.items())},
    }
    return info, references, graph


def level_candidates(level, folder, stock, providers, graphs, mods):
    """Follow literal references from one level, including asset XML.

    If several packs supply a path there is no unique branch to follow.
    List each candidate and stop there. Never guess which pack to mount.
    """
    pending = [(folder, level.casefold())]
    visited = set()
    found = {}
    while pending:
        owner, asset = pending.pop()
        if (owner, asset) in visited:
            continue
        visited.add((owner, asset))
        _, refs, files = mods[owner]
        for key in sorted(graphs[owner].get(asset, ())):
            if key in files:
                pending.append((owner, key))
            elif key in mods[folder][2]:
                pending.append((folder, key))
            elif key not in stock and key in providers:
                targets = providers[key]
                found[refs[key]] = sorted(mods[p][0]["id"] for p in targets)
                if len(targets) == 1:
                    pending.append((targets[0], key))
    return dict(sorted(found.items()))


def audit(sources, engine=ENGINE, game=None):
    stock, adapters = set(), defaultdict(list)
    warnings = []
    for root in (engine, game):
        if root is None:
            continue
        stock.update(assets(root))
        bundles = root / "Data" / "Mods"
        if not bundles.is_dir():
            continue
        for pack in folders(bundles):
            stock.update(assets(pack))
            try:
                xml = manifest(pack)
            except (OSError, ET.ParseError, ValueError) as error:
                warnings.append(f"{pack.name}/mod.xml: {error}")
                continue
            for item in xml.findall("./Session/OnlineAdapter"):
                pair = (item.get("mod"), item.get("version"))
                adapters[pair].append(xml.findtext("Id", pack.name).strip())

    paths = {}
    for root in sources:
        try:
            paths.update(dict.fromkeys(folder.resolve() for folder in folders(root)))
        except OSError as error:
            warnings.append(f"{root}: {error}")
    mods, providers, graphs = {}, defaultdict(list), {}
    for folder in paths:
        try:
            files = assets(folder)
            info, refs, graphs[folder] = inspect(folder, files)
        except (OSError, ET.ParseError, ValueError) as error:
            warnings.append(f"{folder.name}: {error}")
            continue
        info["adapters"] = sorted(set(adapters[info["id"], info["version"]]))
        info["overrides"] = sorted({files[k].relative_to(folder).as_posix()
                                    for k in files.keys() & stock})
        info["entry_points"] = [path for path in info["overrides"]
                                if Path(path).name.casefold() in ENTRY_POINTS]
        mods[folder] = info, refs, files
        for key in files:
            providers[key].append(folder)

    for folder, (info, refs, files) in mods.items():
        def others(key):
            return sorted(mods[p][0]["id"] for p in providers.get(key, []) if p != folder)

        info["conflicts"] = {
            files[k].relative_to(folder).as_posix(): others(k)
            for k in sorted(files) if len(providers[k]) > 1 and k.endswith((".as", ".frag", ".vert", ".glsl"))
        }
        external = sorted(refs.keys() - stock - files.keys())
        info["candidates"] = {refs[k]: others(k) for k in external if k in providers}
        info["unresolved"] = [refs[k] for k in external if k not in providers]
        # Old levels can contain an author's local folder layout. Matching
        # filenames in that same pack give useful leads for the author, but
        # basenames alone must never decide where the engine loads a file.
        missing = defaultdict(list)
        for ref in info["unresolved"]:
            missing[ref.casefold().rsplit("/", 1)[-1]].append(ref)
        relocated = defaultdict(set)
        for key, file in files.items():
            for ref in missing.get(key.rsplit("/", 1)[-1], ()):
                relocated[ref].add(file.relative_to(folder).as_posix())
        info["other_locations"] = {key: sorted(values) for key, values in sorted(relocated.items())}
        info["level_candidates"] = {
            name: paths for name in info["levels"] + info["script_levels"]
            if (paths := level_candidates(name, folder, stock, providers, graphs, mods))
        }
    ids = Counter(info["id"] for info, _, _ in mods.values())
    warnings.extend(f"Multiple folders provide {name}" for name, count in ids.items() if count > 1)
    return {"mods": [info for info, _, _ in mods.values()], "warnings": warnings}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", type=Path, nargs="+")
    parser.add_argument("--engine", type=Path, default=ENGINE)
    parser.add_argument("--game", type=Path)
    parser.add_argument("--maps", action="store_true", help="show possible providers by map")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    for root in (args.engine, args.game):
        if root and not (root / "Data").is_dir():
            parser.error(f"No Data folder under {root}")
    result = audit(args.sources, args.engine, args.game)
    if args.json:
        print(json.dumps(result, indent=2, ensure_ascii=False))
    else:
        for item in result["mods"]:
            online = ("declared" if item["online"] else "adapter available"
                      if item["adapters"] else "no declaration")
            print(f"{item['name']} {item['version']}   |   {len(item['levels'])} maps   |   "
                  f"{item['scripts']} scripts   |   online {online}")
            if item["entry_points"]:
                print("  Replaces " + ", ".join(item["entry_points"]))
            if item["hooks"]:
                print("  Adds level hooks " + ", ".join(item["hooks"]))
            if item["calls"]:
                print("  Script references include " + ", ".join(item["calls"]))
            if item["named_saves"]:
                print("  Reads named level records " + ", ".join(item["named_saves"]))
            for path, selection in item["replay_inputs"].items():
                if "warning" in selection:
                    print(f"  {selection['warning']} in {path}")
                    continue
                summary = ", ".join(
                    f"{field['record']} / {field['key']}" for field in selection["strings"])
                print(f"  Lichenthrope replay inputs in {path} include {summary}")
            if item["other_level_xml"]:
                print(f"  {len(item['other_level_xml'])} additional level XML files outside the manifest")
            providers = {name for names in item["candidates"].values() for name in names}
            if providers:
                print("  Check dependencies on " + ", ".join(sorted(providers)))
            if args.maps:
                for name in item["script_levels"]:
                    print(f"  Script references unlisted level {name}")
                for name, candidates in item["level_candidates"].items():
                    packs = sorted({pack for group in candidates.values() for pack in group})
                    print(f"    {name}   |   " + ", ".join(packs))
                for name, candidates in item["other_locations"].items():
                    print(f"  Check path {name}   |   same filename at {', '.join(candidates)}")
            for dep in item["requires"]:
                print(f"  Declares dependency on {dep['id']} {dep['version']}".rstrip())
            if item["conflicts"]:
                print(f"  Shares {len(item['conflicts'])} script or shader paths with other mods")
        for warning in result["warnings"]:
            print(warning, file=sys.stderr)
    return 0 if result["mods"] else 1


if __name__ == "__main__":
    sys.exit(main())
