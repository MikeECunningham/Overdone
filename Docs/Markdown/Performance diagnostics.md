# Profiling scenery and spawn costs

Set these environment variables before starting the game. Unset them for
ordinary play. A switch that checks for presence stays enabled even if
its value is `0`.

## Mesh submissions

Set `OGMP_TRACE_BATCHES=60` to sample one frame in 60. The log line
starting with `Mesh batches` includes all local views. Each pass lists six
numbers in order.

| Field | Meaning |
| --- | --- |
| Groups | Runs of compatible meshes at submission |
| Draws | Draws issued after splitting at the shader or device limit |
| Instances | Objects submitted by those draws |
| Singles | Draws containing only one instance |
| Largest | Most instances submitted in one draw |
| Indices | Index count summed over submitted instances |

For example, `opaque=59,62,9473,6,1024,8117274` describes 9,473 visible
props across 62 draws. Three extra draws beyond the group count are
expected when runs exceed a batch limit. `detail` counts ground cover.
Keep `depth` and `grass_depth` separate when counting color draws. A
prop can appear in more than one pass. Terrain and interface draws are
outside these counters.

The `reused` count shows how many prop instances used a matching depth
pass visibility list again for color. `packed` counts those that could
also keep their GPU data. The renderer checks the view, order, batch
range, frame and attribute or uniform layout before reuse. A different
camera or shader can therefore lower these counts.

* `OGMP_CHECK_CULLING=1` compares the optimized list to a fresh traversal
  and checks repacked data against reused uploads. This adds work.
* `OGMP_DISABLE_INSTANCE_REUSE=1` forces a fresh upload while keeping the
  visibility optimization.
* `OGMP_DISABLE_ITEM_CULLING=1` disables the side-plane test for items.
  Compare views with weapons at the edge of the screen and behind the
  camera as well as a view that shows all of them.

Ray tracing has its own instance list. For shadows and ambient occlusion,
the engine can share opaque materials with different colors. Alpha-tested
materials still carry their cutouts. Reflections or indirect light require
the color and tint information again. Compare instance counts, visible
lighting and CPU time as well as material counts.

## Spawn preparation

Use `OGMP_TRACE_SPAWN=1` to inspect character preparation. See the
[Director guide](Director%20and%20session%20economy.md) for the mod hooks.
Measure level loading, the worst countdown tick and deployment separately.
An earlier preload can increase the first measure while reducing the second.

Use the same map seed, camera, party, graphics settings and active mods
for each comparison. Warm the shaders before sampling steady frame time.
Alternate the order of the builds and run with diagnostics off for timing.
Compare CPU and GPU times alongside total frame time. Shortening one
pass can leave the other processor as the limiting factor.
