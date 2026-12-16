dofile("tests/modules.lua")
local Match=dofile("assets/scripts/lan_match.lua")
local Field=dofile("assets/scripts/field.lua")
local Round=dofile("assets/scripts/round.lua")
local Encounter=dofile("assets/scripts/encounter.lua")
local Lan=dofile("assets/scripts/lan_session.lua")
local g=Match.new({field=Field,encounter=Encounter,rules=Round,
    spawn_points={{-6,2},{-6,4},{-6,0},{-5,-1},{-6,-2},{-6,-3}},
    names={"Mafia","Witch","Target","Peer","Witness","Guest"},
    rng=function(max) return max end})
assert(Match.start(g))
for seat,role in ipairs({"Mafia","Witch","Town","Doctor","Detective","Town"}) do g.round.players[seat].role=role end
g.positions[2].yaw=math.pi
Match.tick(g,Match.ROAM)
assert(Match.intent(g,1,{action="activate"}))
assert(not Match.intent(g,2,{action="activate"}))
assert(not Encounter.blinded(g.night,1) and not Encounter.blinded(g.night,2))
assert(Encounter.blinded(g.night,3))
assert(Lan.project(Match.snapshot(g),2).players[3].x)
assert(not Lan.project(Match.snapshot(g),3).players[2].x)
assert(not Match.intent(g,3,{action="hex",target=2}))
assert(not Match.intent(g,2,{action="hex",target=2}))
assert(not Match.intent(g,2,{action="hex",target=3})) -- not aimed
g.positions[2].yaw=0
assert(not Match.intent(g,2,{action="hex",target=3})) -- another guest in front
g.positions[1].x=-10
assert(Match.intent(g,2,{action="hex",target=3}))
assert(not Match.intent(g,2,{action="hex",target=4}))
assert(Lan.project(Match.snapshot(g),2).witch_hex=="Target")
assert(not Lan.project(Match.snapshot(g),1).witch_hex)
assert(not Lan.project(Match.snapshot(g),3).witch_hex)
assert(not Lan.project(Match.snapshot(g),3).silenced)
g.round.players[2].alive=false -- a cast already made isn't undone
assert(Encounter.blinded(g.night,2) and not Lan.project(Match.snapshot(g),2).players[3].x)
Match.tick(g,Encounter.NIGHT_SECONDS)
assert(g.round.phase=="dawn")
assert(Lan.project(Match.snapshot(g),3).silenced)
assert(not Match.intent(g,3,{action="chat",text="I saw them"}))
assert(Match.intent(g,4,{action="chat",text="I saw them"}))
Match.tick(g,Match.DAWN)
assert(Match.intent(g,3,{action="vote",target=1}))
print("Witch EMP immunity, targeted one-use cast, private receipt, daytime silence and voting passed")
