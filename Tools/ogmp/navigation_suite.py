"""Test runtime navigation entirely in an isolated, disposable player profile."""
from pathlib import Path
import time


def navigation_cache(ctx):
    from .scenarios import LEVEL, wait_loaded, script_errors

    game = ctx.instance("navigation", level=LEVEL)
    root = Path(game.writedir)
    source = root / "Data/LevelNavmeshes"
    timings = {}

    def load(phase):
        start = time.monotonic()
        if phase != "cold":
            game.start(reuse_profile=True)
        wait_loaded(game)
        timings[phase + "_s"] = round(time.monotonic() - start, 2)
        game.stop()
        assert not script_errors(game)
        assert not (root / "Data/Temp/navmesh.obj").exists()
        assert not list(source.rglob("*.nav*")), "automatic generation wrote author content"
        files = list((root / "Cache/Navigation").glob("*/Project60/4_red_hills.play.*.nav"))
        assert len(files) == 1, files
        return files[0]

    path = load("cold")
    original = path.read_bytes()
    assert len(original) > 48
    before = path.stat().st_mtime_ns
    assert load("warm") == path and path.stat().st_mtime_ns == before
    assert "Reused local navigation" in game.log()
    # Simulate an interrupted download or a truncated external copy.
    path.write_bytes(original[:-150])
    assert load("repair") == path and path.read_bytes() == original
    assert not list(path.parent.glob("*.tmp"))
    timings["tile_bytes"] = len(original)
    return {"passed": True, "metrics": timings, "notes": ["Local reuse and failed cache recovery"]}
