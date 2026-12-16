# Roblox MAFIA role parity notes

Checked 2026-12-15 against [TOPLINE STUDIOS INC's public MAFIA listing](https://www.roblox.com/games/113232329524315/MAFIA), labeled V2.5.1 and advertising 16 roles. The [official experience badge API](https://badges.roblox.com/v1/universes/7497471789/badges?limit=100) returned 55 badges, including exactly 16 distinct full-round role names. That confirms the names below as developer-recognized roles. It does **not** establish current queue eligibility, role odds, availability at every lobby size, or exact mechanics. An [older recorded role guide](https://www.youtube.com/watch?v=S-oqhJuiyU8) and [November community wiki](https://www.namu.moe/w/Mafia(Roblox)) help locate evidence but do not establish current parameters. The guide's indexed chapters name Jester at 03:32 and Detainer at 19:47; the full video was not verified here. Phantom does not appear in the 16 full-round badges; seasonal availability is unverified.

This table records what ships in Last Lantern v0.4. “Playable” means a role implementation is selectable or dealt in Vetrace, not exact Roblox parity. The roster and rules are distinct claims. No live match in Roblox's current build was instrumented or played for this release. Team names for individual roles follow the community wiki unless independently established below.

| Group | Role | Last Lantern status | Reference evidence and gaps |
|---|---|---|---|
| Town | Civilian | Playable: basic Civilian, called Town internally | [Role badge](https://www.roblox.com/badges/2321622206464573); no special ability indicated. |
| Town | Detainer | Playable: meeting selection, isolation and scoped LAN chat | [Realm badge](https://www.roblox.com/badges/99974171210720) establishes nighttime isolation. See below. |
| Town | Detective | Playable: charge-limited night vision, aged footprints, three scans a night with a red scanned highlight and a live pointer | [Role badge](https://www.roblox.com/badges/388297912297864). Community describes limited night vision, tracks and scans; the v2.5.1 visibility/resource rules are unverified. |
| Town | Doctor | Playable: nearby timed revive and prototype debuff cleanup | [Save badge](https://www.roblox.com/badges/2881294168872430) explicitly establishes saving an already-downed player. Community's close interaction, no self-revive, timings and status cleanup are unverified. |
| Town | Janitor | Playable prototype: clears local locks and hazard clouds | [Role badge](https://www.roblox.com/badges/4137482219258305); community says unlocks props and clears hazards. |
| Town | Judge | Playable: private ballots and tie-break/pass | [Verdict badge](https://www.roblox.com/badges/1614530285702917) establishes tied-vote verdict; ballot visibility and target/skip constraints unverified. |
| Town | Suppressor | Playable: one ballot suppression per meeting | [Role badge](https://www.roblox.com/badges/570487600529850) hints at vote denial; meeting selection and duration are community claims. |
| Town | Vigilante | Playable: once-per-match meeting intervention and wrong-faction penalty | [Role badge](https://www.roblox.com/badges/353259485010649) establishes shooting Mafia. Meeting timing, wrong-target penalty and protections are unverified. |
| Mafia | Mafia | Playable: roaming, optional EMP and close-range strike | The [no-EMP badge](https://www.roblox.com/badges/3111809157048184) explicitly allows at least one scenario involving an attack without the EMP Device; Last Lantern now supports a strike with or without EMP. [Separate badge](https://www.roblox.com/badges/553558309276717) documents an inactivity-like penalty but not its threshold. Gun mode, multiple members and rule variants are unverified. |
| Mafia | Witch | Playable: night chat silence with voting still allowed | [Wicked badge](https://www.roblox.com/badges/1504574939619052) establishes night silence with next-day voting possible. See below. |
| Veil | Harbinger | Playable prototype: energy-funded role guesses and corruption | [Role badge](https://www.roblox.com/badges/2397977589213348) plus an [elimination badge](https://www.roblox.com/badges/2876545029425160). Community reports meeting role guesses with rewards/penalties; exact energy and corruption rules unverified. |
| Veil | Mirage | Playable prototype: staged fear, private decoy and suppression | [Role badge](https://www.roblox.com/badges/1793834366022310) alludes to hallucinations; ability sequence and effects unverified. |
| Veil | Poisoner | Playable prototype: local fantasy cloud, exposure and damage | [Gas cloud badge](https://www.roblox.com/badges/112269216227444) confirms an in-game gas cloud interaction. Timings/status rules unverified. |
| Veil | Saboteur | Playable prototype: nearby lockable markers and corruption | [Role badge](https://www.roblox.com/badges/2053499024292125); community reports object locking and slip hazards. |
| Neutral | Jester | Playable: vote-out personal win and next-night revenge | [Revenge badge](https://www.roblox.com/badges/2858914714495398) establishes a vote-out followed by next-night revenge. See below. |
| Neutral | Bodyguard | Playable prototype: private assignment, single interception, personal survival win | [Role badge](https://www.roblox.com/badges/3436763854786079) and [protection reference](https://www.roblox.com/badges/3111809157048184). Community claims a protected assignment and interception; exact ending unverified. |

[Developer Veil-win badge](https://www.roblox.com/badges/3245643397756422) confirms an independent win outcome; the community's 100% corruption threshold is not independently verified.

## v0.6: updated role behavior

The [post-Veil video guide](https://www.youtube.com/watch?v=S-oqhJuiyU8) supplies chapter bookmarks, not current-version verification. The December role wiki and gameplay captures informed this pass; exact live Roblox implementation is still unverified.

- [Detective](https://wiki.toplinestudios.gg/wiki/Detective): timed, aim-validated private footprint scans through EMP reveal name, age and a compass bearing. At v0.6 handprints and forensic body scans were not implemented; see v0.13 below.
- [Detainer](https://wiki.toplinestudios.gg/wiki/Detainer): detainees get an original walkable cell in both maps, anonymous two-person chat, and no interactions with the outside field until dawn.
- [Judge](https://wiki.toplinestudios.gg/wiki/Judge): private live votes and skips, without changing vote totals. Feedback is a HUD readout rather than in-world lines.
- [Veil](https://wiki.toplinestudios.gg/wiki/Veil_Faction): shared awakening after two deaths; private roster and text chat; [Harbinger](https://wiki.toplinestudios.gg/wiki/Harbinger) discussion guesses and death-earned charges, plus [Poisoner](https://wiki.toplinestudios.gg/wiki/Poisoner) planting/detonation and cumulative exposure. Six-seat dealing, Mirage perception effects, perks, and some role interactions remain approximations.

## Interactions to verify against the live handbook

- **Witch:** The badge confirms night application and a target who can still be voted out the next day. The community describes text-chat silence during that meeting. Candidate behavior: host validates a living target at night and rejects their outgoing meeting chat, but accepts their vote and still lets them read discussion. Voice behavior, eligible/self targets, notifications, range and repeated target restrictions need current in-game evidence.
- **Detainer:** The badge confirms a target can spend a night in the Detainer's Realm while the Detainer remains vulnerable elsewhere. The community describes choosing another guest during a meeting, isolating that guest the following night, blocking interactions both ways, and offering a private two-person chat. Implement a separate role-scoped state rather than simple immobilization if matching this description. Confirm selection timing, interruption, release, voice/chat behavior and whether the target retains view of any live events.
- **Jester:** The developer confirms the order: voted out, then revenge next night. Treat the personal achievement as separate from a faction outcome. The community says the Jester personally wins on vote-out and may choose someone to eliminate; it does not reliably settle whether only voters qualify, whether revenge is compulsory, or precedence when the vote already ended the round. Don't present an eligibility constraint as canonical without footage or role card evidence.


## Local tests and remaining parity work

- Every role can be dealt by the native match controller and reached through an offline role menu. The role integration tests exercise selection and initial round progression for the full catalog; branch-level Lua tests cover individual role authorities. This is not 16 separate reproduced Roblox playthroughs.
- v0.11 adds 6/12/20 seats, larger role decks with multiple Mafia, faction chat, and an optional verdict stage inspired by [Blood Demands a Trial](https://wiki.toplinestudios.gg/wiki/Modifiers#Blood_Demands_a_Trial). Exact role distributions, larger-room balance, live Roblox lobby modes, source timing/cooldowns, platform controls, live role order and protection interactions, ranged combat, and exact Veil win rules still need evidence and implementation review. Tracker is an original extra and is not counted as one of the 16 Roblox roles.
- Role abilities have been implemented independently from descriptions and observable gameplay concepts. No Roblox scripting, UI implementation or game assets are included.


## v0.13 role pass

- Detective: nearby cyan corpse evidence can be read privately even during EMP. A body scan reads the recorded victim, cause and order; successful interactions with current Veil props leave violet handprints with age and visitor. This is a subset of the reference's doors, lockers and closets. A small first set of playable doors and lockers was added in v0.14; complete reference-map coverage is still unverified.
- Mirage: per-viewer aliases, Here chat distortion, private breathing, silhouettes and the existing slowing/corruption at progressive Terror stages. Canonical identities, faction channels, and submitted seat targets stay unmodified. Role-specific interactions, exact timings, and the live game's Terror meter presentation remain unverified.

## v0.14 shared world objects

All three arenas have two animated doors with physical partitions and two hiding lockers. Saboteur can trap occupants, earns corruption on first locks, and drops slowing banana peels; Janitor unlocks, removes the credited corruption, and cleans hazards. The Detective can sample the same objects for handprints. Values and map locations are Last Lantern's own; larger interaction maps, other props, and exact live lobby/mode rules remain open.

## v0.15 gap pass

Sources: the TOPLINE wiki pages [Detective](https://wiki.toplinestudios.gg/wiki/Detective), [Veil Faction](https://wiki.toplinestudios.gg/wiki/Veil_Faction), [Modifiers](https://wiki.toplinestudios.gg/wiki/Modifiers#Blood_Demands_a_Trial) and [Version History](https://wiki.toplinestudios.gg/wiki/Version_History), plus the community [Saboteur](https://robloxmafia.fandom.com/wiki/Saboteur) and [Janitor](https://robloxmafia.fandom.com/wiki/Janitor) pages. The wiki was read through search excerpts; its bot check blocks direct fetches.

- Detective: prints are sorted into brand-new, recent and old and tinted to match. A scan still names the owner, age and compass bearing, now also turns that print red for the scanner and opens a private 10-second pointer to the owner's *current* position (ahead/left/right/behind and distance), which ends early if they die. Three scans a night, as before. The pointer is HUD text; the reference draws an in-world arrow.
- Saboteur: only door locks feed corruption. Each first lock of a door in a night is worth 15% divided by the map's door count, held between 0.5% and 2%, and door locks add at most 15% a night, after the reference's nerf. Lockers and closets still trap their occupant but add nothing (Fandom; NamuWiki credits cabinets, so this stays a judgement call). Deep Rot multiplies the door credit by 1.5. Janitor unlocks refund the credit and free that much of the nightly cap.
- Closets: every arena now has two walk-in closets besides its doors and lockers (six world objects). A closet hides one guest, can be locked from outside and cleaned open, and takes handprints. The placements are Last Lantern's own.
- Skips under trials: a Mafia attack still closes the skip for the next meeting, but a Vigilante who shoots a Mafia member at the table reopens it, as in the v2.3.1 change.
- Veil win: unchanged; the Veil wins at 100% corruption while a Veil member is alive, which matches the Veil Faction page. In trials mode Town and Mafia wins are checked first.
