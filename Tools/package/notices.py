"""Notices shared by both standalone Overdone builds."""
from pathlib import Path
import shutil

from check_content import ROOT

HERE = Path(__file__).resolve().parent
LIBRARIES = {
    "volk": "volk-1.4.350/LICENSE.md",
    "VulkanMemoryAllocator": "vma-3.3.0/LICENSE.txt",
    "imgui": "imgui-1.85/LICENSE.txt",
    "FreeType": "freetype-2.12.1/docs/FTL.TXT",
    "FreeType-BDF": "freetype-2.12.1/src/bdf/README",
    "FreeType-PCF": "freetype-2.12.1/src/pcf/README",
    "glm": "glm-0.9.4.2/copying.txt",
    "jsoncpp": "jsoncpp-0.y.z/LICENSE",
    "tut-framework": "tut-framework/LICENSE",
    "Recast": "recastnavigation/License.txt",
    "binn": "binn-3.0/LICENSE",
}


def common_notices(notices):
    shutil.copy2(ROOT / "Source/MapGen/NOTICE.txt", notices / "GeneratedMaps.txt")
    shutil.copy2(ROOT / "Projects/bullet3-2.89/LICENSE.txt", notices / "Bullet.txt")
    for name, path in LIBRARIES.items():
        shutil.copy2(ROOT / "Libraries" / path, notices / (name + ".txt"))
    for name in ("implot", "tclap", "zstd", "tween", "FastQuadricMeshSimplification", "Triangle"):
        shutil.copy2(HERE / "licenses" / (name + ".txt"), notices)
    shutil.copy2(HERE / "COMMON-NOTICES.txt", notices / "THIRD_PARTY.txt")
    for name, path in {
        "AngelScript": "Projects/angelscript_2_32_0_sdk/angelscript/include/angelscript.h",
        "UTF8-CPP": "Libraries/utf8/core.h", "TinyXML": "Libraries/tinyxml/tinyxml.h",
        "T-Rex": "Libraries/trex/trex.h",
    }.items():
        header, end, _ = (ROOT / path).read_text(encoding="latin-1").partition("*/")
        if not end or "permission" not in header.lower():
            raise ValueError(f"Review the notice in {path}")
        (notices / (name + ".txt")).write_text(header + end + "\n")
