# Guest models

Character meshes, gradient atlases, rigs and animation clips by **Kay Lousberg / KayKit**, [Adventurers Character Pack source](https://github.com/KayKit-Game-Assets/KayKit-Character-Pack-Adventures-1.0), at commit `672074b73ba276876a19e8816ecdc5241817ab47`. The official pack is licensed [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/); the author's notice is included as KayKit-CC0.txt.

These compact game assets contain the Rogue, Hooded Rogue, Mage, Knight, Barbarian and a recolored Rogue. Weapon meshes, many fantasy accessories, and unused clips/buffers were removed. The variants retain their embedded texture atlases, skeletal rigs and authored Idle, Walking_A, Sit_Chair_Idle and Death_A_Pose clips.

Rebuild the compact variants from that upstream checkout with:
`vetrace-tool run examples/last_lantern tools/build_guest_models.lua /path/to/kaykit-checkout`.
