# Lantern Town environment attribution

`lantern_town.glb` is assembled by `tools/build_lantern_town.lua` from
**[Fantasy Town Kit 2.0](https://kenney.nl/assets/fantasy-town-kit)** by
**[Kenney](https://www.kenney.nl)**, released under
[Creative Commons Zero (CC0)](http://creativecommons.org/publicdomain/zero/1.0/).
Credit is not required, but is given here with thanks.

The houses, roofs, fountain, market stalls, lanterns, trees, carts and windmill
are the kit's own pieces and colour-map texture. Last Lantern lays them out on a
2.5 m grid around a central fountain square and merges them into chunked meshes
with `vetrace/tools/level_kit.lua`. The street paving, grass, lighting, seats,
collision layout and objectives are Last Lantern additions.

To rebuild, download the kit and run from the repository root:

    vetrace-tool run examples/last_lantern tools/build_lantern_town.lua "<kit>/Models/GLB format"
    vetrace-tool run examples/last_lantern tools/rebuild_scenes.lua
