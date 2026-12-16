# Guest models

## Anime guests (`anime-N.glb`)

The six guests are VRoid Studio sample characters by **VRoid Project (pixiv)**: AvatarSample E, F and G, Sendagaya Shino, Sakurada Fumiriya and AvatarSample D. VRoid released these samples under CC0; we took the VRM files from the [OpenGameArt CC0 collection](https://opengameart.org/content/vroid-studio-cc0-models), which links VRoid's own [conditions of use](https://vroid.pixiv.help/hc/en-us/articles/4402614652569-Do-VRoid-Studio-s-sample-models-come-with-conditions-of-use). Each file's embedded VRM license also allows everyone to use, modify and redistribute it commercially, with no credit required.

`tools/build_anime_guests.lua` keeps each model's meshes, skeleton and materials. It drops the VRM-only data (spring bones, blend shapes, the MToon and unlit material extensions), so the engine's toon shading lights the models, and scales their textures to 1024 pixels. The models have no clips of their own: the game retargets the KayKit clips below onto them with `Model.retarget`.

Rebuild them from a folder holding the six `.vrm` files with:
`vetrace-tool run examples/last_lantern tools/build_anime_guests.lua /path/to/vrm-folder`.

## KayKit guests (`guest-N.glb`)

These supply the animation clips, and are the fallback models.


Character meshes, gradient atlases, rigs and animation clips by **Kay Lousberg / KayKit**, [Adventurers Character Pack source](https://github.com/KayKit-Game-Assets/KayKit-Character-Pack-Adventures-1.0), at commit `672074b73ba276876a19e8816ecdc5241817ab47`. The official pack is licensed [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/); the author's notice is included as KayKit-CC0.txt.

These compact game assets contain the Rogue, Hooded Rogue, Mage, Knight, Barbarian and a recolored Rogue. Weapon meshes, many fantasy accessories, and unused clips/buffers were removed. The variants retain their embedded texture atlases, skeletal rigs and authored Idle, Walking_A, Sit_Chair_Idle and Death_A_Pose clips.

Rebuild the compact variants from that upstream checkout with:
`vetrace-tool run examples/last_lantern tools/build_guest_models.lua /path/to/kaykit-checkout`.
