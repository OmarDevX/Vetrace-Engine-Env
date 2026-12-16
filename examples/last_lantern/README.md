# Last Lantern

A native Vetrace social-deduction game inspired by the first-person night phase of the Roblox reference. The game code, HUD, and gameplay adaptations are original. The downloaded Midnight Mall environment and additional art are credited below.

## Play

The game opens on **Lantern Town**, an outdoor storybook town about 80 × 80 m: a fountain square with market stalls and lanterns, four streets, back lanes and 32 timber houses. Midnight Mall, Watch Room and Signal Yard remain available. The Linux x86_64 bundle's `sh play.sh --watch` and `sh play.sh --yard` still pick Watch Room and Signal Yard. Lantern Town and the mall need the bundled glTF-enabled player or a build with the gltf feature. From a Vetrace checkout:

```sh
cargo run --release --locked -p vetrace_player --no-default-features --features window,audio_backend,gltf -- --realtime examples/last_lantern
```

To switch maps directly from the checkout, add `--main-scene assets/scenes/midnight_mall.vscene`, `--main-scene assets/scenes/watch_room.vscene` or `--main-scene assets/scenes/signal_yard.vscene` after the final Cargo separator. The windowed build uses Vulkan and ALSA on Linux. If OpenGL fails while creating the default Vetrace pipeline, use a working Vulkan driver. No Roblox account is required.

- The main menu lists **Play** (a random role with bots), **Practice a role**, **Host LAN game**, **Join LAN game**, **Loadout**, **Perk shop** and **Match rules**. Click an entry, or use **↑ / ↓** (or **W / S**) and **Enter**; **Esc** goes back. **Practice a role** shows every role, coloured by faction, with a short brief. **Match rules** sets the room size (6 to 20), Trials or Standard, and the modifiers. The rail's footer shows the current rules and your credits, and toggles sound and performance mode.
- **WASD** moves. **Mouse** or **arrows** look. **Esc** releases the pointer; click to recapture it. **M** toggles sound effects.
- The first pre-night window lasts **15 seconds**, and later ones last **10 seconds**. The baseline night is **90 seconds**; an accepted Mafia strike cuts the remaining night to at most **15 seconds**. Mafia and Veil see the night clock. Only in offline practice, **Enter** can advance the pre-night, report-recap, and discussion stages for testing.
- As **Mafia**, press **G** at night for one **8-second EMP**. Living Mafia and Witch retain normal vision. Everyone else is temporarily blinded, though a Detective can still read tracks in night vision. Get close and aim at a guest; **E** or **left click** strikes with or without the EMP. An unblocked target goes down immediately. Dawn only gives details for reported bodies.
- **Doctor:** aim at a downed guest and press **T** before the **10-second** revive window ends. If the window expires, the body remains where the guest fell. Aim at the amber marker up close and press **B** to report it. Dawn announces reported victims, reporters, causes and map areas. Unreported bodies add to the count without an announced name or cause. **Detective:** press **V** for charge-limited night vision, then **E** to scan an aimed nearby footprint. Keep the print in view for 1.25 seconds to finish. Scans work through EMP and privately reveal the owner, age, and direction (three per night).
- **Meeting roles:** select a guest, then use **E** for a Suppressor, Vigilante or Detainer action. The Judge sees each live vote and skip and can decide a tie or press **Space** to pass. **Witch:** aim at a nearby guest and press **T** (or **E**) for one hex per night. The target cannot send meeting chat, but can still read and vote. Witch sees during EMP; only Mafia can activate it.
- **Detainer:** the selected guest spends the next night in a separate, walkable cell while you stay on the map. Use **Y** for anonymous private text between both players. Field actions are blocked for the detainee, and dawn returns them to the map. A voted-out **Jester** can choose a next-night revenge target with **1–6**, with **Tab** for more targets.
- **Veil:** the second death reveals your teammates and unlocks **F8** faction chat. **Harbinger:** during discussion, select a guest, cycle guesses with **Q**, and press **E** to submit (three charges). **Poisoner:** press **E** to plant a flask; press **E** again to detonate (two charges). **Mirage:** aim at a guest and press **E**. **Saboteur/Janitor:** press **E** by a gate marker or cloud for a contextual action. **Bodyguard** sees their assigned guest and intercepts a qualifying strike once.
- As **Tracker**, aim at a nearby guest and press **E** to mark them. At dawn you learn privately if they acted that night, not their role or faction.
- The report recap leads into **60 seconds of discussion** and **30 seconds of voting**. At the table, use the seat buttons or **1–6**, then confirm your ballot with **Enter**. **Space** skips only when more than five guests remain. Use **Tab** or **A/D** to turn to the other pages of seats. A tied vote ordinarily advances no one, unless a Judge breaks it. You can use **Q/E** to switch spectator cameras while eliminated in the field.

## Art and animation

Watch Room keeps its familiar routes and detention cell, and now has a furnished interior using imported 3D models. All three maps have six distinct guest looks with skeletal idle, walk, seated, and downed poses. Expanded rooms use fourteen additional lightweight characters in a standing gallery. Looks are assigned by seat, not by secret role. The player still uses the first-person camera during movement. See the [furniture credits](assets/models/watch_room/SOURCE.md) and [character credits](assets/characters/README.md) for sources and licenses.

Lantern Town is assembled from [**Fantasy Town Kit 2.0** by **Kenney**](assets/models/lantern_town/SOURCE.md) (CC0) with the engine's `vetrace/tools/level_kit.lua`, which merges the placed kit pieces into a few chunked meshes. Guests start a step outward from their chairs and walk the streets; houses block movement and sight, while the fountain, stalls, lantern posts, trees and carts block movement only.

Midnight Mall imports [**Shopping Mall Interior** by **vinish.dev**](assets/models/midnight_mall/SOURCE.md) (CC BY 4.0). The ground-floor play space, collision, guest placement, and objectives are Last Lantern adaptations.

## v0.10 Midnight Mall lighting

Midnight Mall uses its own offline Cycles bake: rectangular light sources with warm storefront and cool atrium pools, up to four diffuse bounces, and a short-range ambient-occlusion pass. The source model, collision, texture UVs, and triangle positions are preserved. A separate UV2 atlas stores RGB light plus AO. Static surfaces do not need a screen-space AO pass; moving guests still use realtime lighting and shadows. Night reduces the baked contribution, EMP retains its gameplay behavior, and F9 keeps the bake while reducing realtime shadow cost. Watch Room and Signal Yard keep their lighting.

To rebake after editing the mall fixtures, run `sh examples/last_lantern/tools/blender/bake_mall_lightmap.sh` with Blender 4.3+ and Python with NumPy, SciPy, Pillow and xatlas 0.0.11. Normal play never runs the bake. If the optional derived asset is missing, the game loads the original model and its prior lighting.

## v0.9 rendering pass

All maps use the same project lighting profile: ambient fill, a narrower stable PCF shadow filter, and FXAA. The Vetrace renderer now samples directional shadows consistently and keeps the shadow-casting light matched to its cascades even if another light comes first. Scene material textures also get mipmaps to reduce distant shimmer; UI and sprites are unchanged. The downloaded mall model and all map layouts are unchanged.

## v0.9.1 performance update

The bundled Linux player is compiled in release mode. Press **F9** to toggle Performance Mode: one smaller shadow cascade, a shorter shadow distance, and FXAA off. Press **F9** again to restore the original settings. Ambient lighting, the day/night cycle, EMP, maps, and LAN play are unchanged.

## v0.10.1 LAN movement

The joining camera responds to your controls locally and eases small
authoritative corrections. Remote models and spectator views interpolate
between host updates, rather than teleporting on each packet. The shipped
desktop launcher uses elapsed frame time so the host and joiner stay in step
at different frame rates. The host still decides movement constraints and
game outcomes, and hidden players' buffered positions are discarded. All
players must use this version; the LAN wire protocol changed.

## v0.10.2 flashlight and Witch

Press **F** to toggle the physical flashlight beam while exploring. Other nearby
players can see the pools from your light. EMP switches off all beams for its
duration, but Witch and Mafia retain their baseline night vision. Detective
night vision moved to **V**. All LAN players need this version.

## v0.10.3 EMP blackout

The blackout and feedback tint now cover the actual drawable viewport at
any window size or display scale. This is a rendering-only patch; the LAN
protocol remains compatible with v0.10.2.

## v0.11 Larger rooms and trials

- **Trials** (default): discussion → one nomination per voter → a 20-second trial for the leading nominee. Press **T** to discuss or give a defense and **Y**/**Enter** for guilty or **N** to spare. The accused, eliminated players, and suppressed ballots cannot vote. Only the final counts are public. Ties and no votes spare the accused. **Standard** uses the original single-stage vote.
- In Trials, a Mafia attack disables Skip at the following nomination; if there was no attack, the usual more-than-five-living limit applies. This follows the concept described in the Topline community wiki's [Blood Demands a Trial modifier](https://wiki.toplinestudios.gg/wiki/Modifiers#Blood_Demands_a_Trial); stage length, threshold, dealing and bot behavior are local rules, not verified Roblox parity.
- The larger rooms deal multiple Mafia. The team shares one EMP and one attack each night. **F8** opens private Mafia or Veil chat for eligible players. Set any room size under **Match rules** to practice offline. After you have locked an offline trial nomination, **Enter** advances the timer for testing.

## v0.12 Tabbed chat

**C** opens the chat panel. Click a tab or press **Tab** to switch between channels. **T** at the table opens **Here**; **F8** opens your eligible Mafia or Veil channel; **Y** opens Realm chat when paired. Use the mouse wheel, arrows, or Older/Newer to see past messages. **Latest** returns to the live conversation. **Enter** sends without closing the panel; **Esc** exits without sending your draft. A draft never follows you into a different channel. The host keeps the last 48 messages per channel; Here and faction history reset with the match, and Realm resets with the pairing. The panel does not change who can speak, including Witch silence and public chat being read-only outside the meeting.

## v0.13 Detective forensics and Mirage Terror

- **Detective:** turn on night vision with **V**. Aim at a cyan body outline or a violet handprint and press **E**; hold aim for 1.25 seconds. The private body scan gives the victim, cause, and death order without filing a public report. Handprints left by successful gate, flask, or cleanup interactions give the visitor and age. This adds three forensic scans per night, separate from footprint scans. Nearby evidence and Veil corruption are visible to the Detective during EMP. After switching off night vision, use **B** as usual if you want to file a public report.
- **Mirage:** incoming Here chat is disrupted at 25% Terror, victim-only labels are shuffled at 50%, heavy breathing and darkened figures begin at 75%, and 100% garbles all incoming Here chat and reduces figures to shadows. Some outgoing messages from haunted players may be distorted for other viewers. Votes still act on real seats, and team chat and public body reports aren't altered. Doctor treatment clears Terror. These are adaptations of the [Detective](https://wiki.toplinestudios.gg/wiki/Detective) and [Mirage](https://wiki.toplinestudios.gg/wiki/Mirage) role descriptions; the visual treatment and scan budget are Last Lantern's own.

## v0.14 Doors, lockers, and traps

- Aim at a door or locker up close and press **X**. Closed door panels and their partitions block movement and sight; opening the panel frees the doorway. Lockers hide one guest from the field; press **X** again to leave. A locked locker holds its occupant until a Janitor unlocks it or dawn frees them.
- **Saboteur:** **E** locks the aimed door or locker at night (three-second cooldown). Only doors feed corruption: see v0.15 below. **R** drops a banana peel; stepping on one briefly slows another guest. **Janitor:** **E** unlocks the aimed object or cleans a nearby peel or poison cloud. Unlocking removes the corruption added by the active lock.
- **Detective:** successful object interactions can leave a handprint on the touched face. Use **V**, aim at the violet mark, then **E** to scan it. There are two doors and two lockers in every arena; these are new original service fixtures, not all the objects or exact placements from the [Saboteur](https://wiki.toplinestudios.gg/wiki/Saboteur) and [Janitor](https://wiki.toplinestudios.gg/wiki/Janitor) references.

## v0.15 Scans, closets, and door corruption

- **Main menu:** a new title screen. A rail on the left holds the title and the menu; sub-screens open in a card on the right, with the table scene behind them. Practice shows every role as a faction-coloured button with its brief, the loadout and shop are perk grids, and match rules and LAN setup have their own screens. The old single console and its letter shortcuts are gone.
- **Match HUD:** a matching in-match look. A phase chip at the top left shows the phase and the clock, and a badge at the top right shows your role in its faction colour. On the map, hints and your target sit in a slim bar at the bottom. At the table, a console on the right holds the role reveal (the role name in its faction colour), the seat list, the reports and the actions, and the camera turns so the table stays in view beside it. Long hints wrap with the engine's new `vetrace.ui.text_wrap` label marker.
- **Graphics presets:** Low, Medium, High (the default) and Ultra, cycled with the menu's Graphics button or F9 and saved in `settings.json` with the mute setting. High adds ambient occlusion, bloom and screen-space reflections; Ultra adds 4096 shadow maps, contact-hardening shadows and longer reflection rays; Low drops to one shadow cascade with no anti-aliasing, AO, bloom or reflections. Character shadows stay visible on every preset, including on the baked mall, where `baked_shadow_strength` lets them darken the lightmap. Reflections follow each material's roughness, so the mall's polished tiles, fountain water and escalator steel reflect while walls, fabric and the Watch Room's slate stay matte. They come from the engine's `vetrace/graphics.lua`, which replaces the old performance toggle.
- **Anime characters:** the guests are CC0 VRoid Studio sample characters. They play the KayKit walk, idle, sit and fall clips through the engine's humanoid retargeting (`Model.retarget`, `vetrace/humanoid.lua`); see `assets/characters/README.md`.
- **Anime art style:** every preset renders with the engine's `anime` style (`Graphics.style` in `vetrace/graphics.lua`): cel-shaded light bands, a cool tinted shadow side, rim light and coloured ink outlines.
- **Night atmosphere:** each map turns on its own night fog after dark (the "Night fog" actor from `tools/add_atmosphere.lua`, tuned in `maps.lua`), and lamps, lanterns and flashlights glow with the engine's reworked bloom.

- **Detective:** footprints are tinted by age: bright cyan when brand-new, paler when recent, dim blue when old. A finished trail scan turns that print red for you and starts a private **10-second pointer** in the hint line to the owner's current position ("Mara is ahead-left, 7m"). It ends early if they die. Three trail scans a night, as before.
- **Closets:** every arena has two walk-in closets as well as its doors and lockers. A closet hides one guest, like a locker; the Saboteur can lock it from outside and the Janitor can open it again.
- **Saboteur corruption:** only door locks add corruption. A door's first lock each night is worth 15% divided by the map's doors, between **0.5%** and **2%** (2% on the current two-door arenas), and door locks add at most **15%** a night. Locking lockers and closets traps their occupant but adds nothing. A Janitor's unlock takes the credit back.
- **Skips under trials:** after a Mafia attack the town can't skip, unless a Vigilante shoots a Mafia member during the meeting.

## Perks

Each guest equips one owned perk per faction before a match (see the shop below). Open **Loadout** on the main menu and click a perk to equip it; each row is one faction. The host activates the one that matches your dealt role. Jester and Bodyguard get none, and bots draw at random. Only you see your active perk, on the role reveal screen. Joining clients send their loadout while the lobby is open; it locks when roles are dealt.

| Faction | Perk | Effect |
|---|---|---|
| Town | Steady Pulse | When you're downed, the Doctor has 15s to reach you instead of 10s. |
| Town | Sure Footing | Peels never slow you. |
| Town | Calm Mind | Mirage fear builds on you at half the usual rate. |
| Mafia | Long Reach | Your strike reaches 3.0m instead of 2.3m. |
| Mafia | Overcharge | A blackout you trigger lasts 12s instead of 8s. |
| Mafia | Cold Blood | Your strike or shot kills outright, with no wounded window, but you can't trigger the blackout. Humans only; bots never draw it. |
| Mafia | Hair Trigger | Your shot is ready in 0.75s instead of 1.5s, but 1 in 5 misfire. A misfire is still heard and blocks aiming for 4s. |
| Mafia, Veil | Clean Gloves | Doors, lockers, closets and hazards you touch keep no handprints. |
| Veil | Soft Soles | You leave no footprints for the Detective. |
| Veil | Deep Rot | Your door locks add 50% more corruption. |

Perk names and values are Last Lantern's own. Values live in `assets/scripts/perks.lua`.

## Credits and the perk shop

You start with one free perk per faction: Steady Pulse, Long Reach and Soft Soles. The rest are bought with credits and stay unlocked. Perks you don't own show their price in the loadout and can't be equipped.

- **Earning:** each finished match pays 20 credits, +40 if your side won (or you won alone as the Jester), and +10 if you were still alive at the end. The amount shows on the end screen. Practice rounds pay too.
- **Shop:** open **Perk shop** on the main menu. Three perks are on offer each UTC day (the same three all day), at 150, 350 or 600 credits. Click an offer to read it, then **Buy** (or **Enter**); **Esc** goes back.
- **Daily reward:** the fourth button in the shop claims 60 credits once per UTC day. Each consecutive day adds 15, up to 150 on the seventh day in a row; missing a day starts the streak over.

Progress is saved on your own computer at `.vetrace/user/last_lantern/profile.json` inside the project folder, with your loadout. A damaged or hand-edited save is cleaned up when it loads. Nothing is checked by the host, so on LAN this is honour-system progression. Prices and payouts live in `assets/scripts/progress.lua`.

This uses the engine's `Time.unix()` clock and `Storage`; see the [Lua standard library](../../docs/LUA_STDLIB.md).

## Server modifiers

The host picks optional rule twists under **Match rules** before hosting or practising: click a modifier to switch it on or off (hover to read it). Active modifiers show on the lobby line for every guest; joining guests can't change them.

| Modifier | Effect |
|---|---|
| Long Night | Nights last 50% longer. |
| Sudden Death | No wounded window: every attack kills outright. |
| No Skips | Skip ballots are disabled. |
| Dead Batteries | Flashlights don't work. |
| Jester's Gambit | A Jester voted out by a majority of the living wins alone and ends the round. Otherwise the Jester is out as usual and everyone who voted for them loses their ballot, including skips, at the next meeting. |

Names and values are Last Lantern's own; they live in `assets/scripts/modifiers.lua`.

## Wounded guests

A strike or shot that isn't blocked leaves its target wounded. They have 10 seconds (15 with Steady Pulse) for a Doctor to revive them before they bleed out, and see the countdown themselves. A wounded human can crawl with **WASD** at 30% speed, toward help or out of sight, but can't use the flashlight, doors, lockers or abilities. The body lies where they stopped. Cold Blood attacks skip the wounded state entirely.

## Aimed shots

At night the Mafia can press **Q** to aim at a guest up to 14m away in clear sight. Keep them inside your sights for 1.5 seconds and the shot fires; **Q** again cancels. Losing sight, the target hiding, or either of you being detained or downed drops the aim. The shot is the night's single attack, so the Doctor's protection and revive window and the Bodyguard's interception all still apply.

Shots are loud. Every guest sees **GUNSHOT / near <area>** for 5 seconds and hears it, but the notice never names the shooter. A body left by a shot records the cause as **Gunshot** for reports and the Detective's autopsy. Bot Mafia fall back to a shot late in the night when nobody is in strike range. Values live in `assets/scripts/ranged.lua`; `tools/generate_audio.lua` rebuilds the sound (see [Authoring tools](#authoring-tools)).

## Private LAN

1. Use the same build on every machine (older builds use a different LAN protocol version and simply won't see each other) and launch the same map on all machines for a consistent playtest. A mismatched map is rejected without taking a lobby seat. On the host, open **Host LAN game**, type the host computer’s private IPv4 address and port, then press **Open lobby** (or **Enter**). The top row sets seats and the vote style. Example: `192.168.1.25:28842`. Leaving the address blank binds to `127.0.0.1:28842`, which only works on that same computer.
2. On each guest, open **Join LAN game**, type the host address displayed in the lobby and press **Connect**.
3. The host can start with two humans and up to the selected room capacity (any size from 6 to 20). The game fills the rest with bots and deals hidden roles. **T** opens public chat at dawn, discussion, nomination and trial. **Enter** sends, **Esc** cancels. During the match the host handles timers, movement, votes and role powers.

Use only a trusted network. The preview uses private IPv4 UDP, with no public matchmaking, login, encryption, or NAT traversal. Don’t forward its port to the internet. If your firewall blocks the connection, allow the selected UDP port on the trusted network only.

## Verify

From the Vetrace root:

```sh
cargo run --locked -p vetrace_scripting_lua --bin vetrace-tool -- test examples/last_lantern
cargo run --locked -p vetrace_player --no-default-features --features audio_backend,gltf -- --validate-only examples/last_lantern
cargo run --locked -p vetrace_player --no-default-features --features audio_backend,gltf -- --headless --max-frames 4 examples/last_lantern
cargo test --locked -p vetrace_runtime --no-default-features --features gltf --test last_lantern
```

`vetrace-tool test` runs every Lua spec in `tests/`. The native test runs them too, and also checks that the authoring tools still reproduce the committed scenes, mall layout and sounds. Project files are under `examples/last_lantern`, with a native integration test under `vetrace_runtime/tests`.

## Authoring tools

Generated content is rebuilt by Lua scripts in `tools/`, run headless by the engine's [`vetrace-tool`](../../docs/LUA_TOOLS.md) (no Python needed). Build it once with `cargo build --release -p vetrace_scripting_lua --bin vetrace-tool`, then from the Vetrace root:

| Command | Rebuilds |
|---|---|
| `vetrace-tool run examples/last_lantern tools/rebuild_scenes.lua` | All tool-made scene actors, in the right order: the Midnight Mall and Lantern Town scenes from the Watch Room, then lighting, flashlight slots, banana peels, the chat panel, the door, locker and closet nodes (placed by `assets/scripts/world_layout.lua`) and the night fog, and the main menu and match HUD widgets. Each step is also its own script. |
| `vetrace-tool run examples/last_lantern tools/build_lantern_town.lua "<kit>/Models/GLB format"` | `assets/models/lantern_town/lantern_town.glb` and `assets/maps/lantern_town.json` (seats, paving, patrol, obstacles, lanterns and zones) from a downloaded copy of Kenney's Fantasy Town Kit. The town scene itself is rebuilt by `rebuild_scenes.lua`. |
| `vetrace-tool run examples/last_lantern tools/build_midnight_mall_collision.lua` | `assets/maps/midnight_mall.json` (obstacles from the mall GLB, plus patrol routes, zones and seats) |
| `vetrace-tool run examples/last_lantern tools/generate_audio.lua [out_dir] [cue...]` | The ten procedural sound cues in `assets/audio` |
| `vetrace-tool run examples/last_lantern tools/build_guest_models.lua /path/to/kaykit-checkout` | `assets/characters/guest-N.glb` from the KayKit pack |
| `vetrace-tool run examples/last_lantern tools/build_anime_guests.lua /path/to/vrm-folder` | `assets/characters/anime-N.glb` from the VRoid sample characters |

Every tool edits in place, so running one on up-to-date assets changes nothing. The two scripts in `tools/blender/` are the exception: Blender can only be scripted in Python, so the mall lightmap bake and the Watch Room furniture GLB still need Blender (and, for the bake, Python with NumPy, SciPy, Pillow and xatlas). Normal play needs neither.

## Built on the engine

Networking, timers and input checks come from the engine's [Lua standard library](../../docs/LUA_STDLIB.md), not from game code. `lan_session.lua` holds only Last Lantern's rules: which intents exist and how they're checked, what each seat may see (`Lan.project`), and the chat-history requests. The engine session handles joining, seats, map checks, heartbeats, timeouts, ordering and delivery; the engine link handles the UDP channel and LAN address checks. Resend and refresh intervals in `lan_ui.lua` use `vetrace/timers.lua`. The prototype starts from Vetrace `master` at `9573dd57b89faeebf5b2a7d8acf5f8cd21ae2512`. The v0.7 update adds project-scoped Lua access to the existing GLB importer and animation player; builds without that feature keep the previous simple visuals.

## Remaining work

All 16 reference role slots are playable in this build, but this is **not verified one-to-one behavior**. See the [Day](https://wiki.toplinestudios.gg/wiki/Day_Phase) and [Night](https://wiki.toplinestudios.gg/wiki/Night_Phase) evidence for timing and report rules. Local choices still include the six-second report recap, placeholder evidence markers, coarse area names, and a skip that wins only when it has strictly more valid ballots than any guest; most early skip rules and perk-based clock exceptions are not replicated. The [role parity matrix](docs/ROLE_PARITY.md) gives sources and remaining differences. Shipped custom WGSL materials cover lit walnut/brass/lantern glass and ribbed relay panels, with room/yard lighting tuned separately. Shader source is under `assets/shaders`; the portable scene components embed it. Regenerate their look with `vetrace-tool run examples/last_lantern tools/apply_lighting.lua`.
