dofile("tests/modules.lua")
local Round=dofile("assets/scripts/round.lua")
local function last(max) return max end
local function seat(round,role)
    for id,p in ipairs(round.players) do if p.role==role then return id end end
end

assert(not seat(Round.new(nil,last),"Tracker"))
assert(seat(Round.new(nil,last,"shuffle"),"Tracker")==6)
local solo=Round.new("Tracker",last)
assert(solo.players[1].role=="Tracker")
assert(#solo:targets(1,"night")==5 and solo:advance())
assert(not solo:finish_encounter(nil,1,nil))
local doctor=seat(solo,"Doctor")
assert(solo:finish_encounter(nil,doctor,nil))
assert(solo.private_report==Round.activity_report(solo.players[doctor].name,true))
assert(not solo.summary:find(solo.players[doctor].name,1,true))

local frozen=Round.new("Tracker",last)
assert(frozen:advance())
doctor=seat(frozen,"Doctor")
local victim=seat(frozen,"Town")
assert(frozen:finish_encounter(victim,doctor,true,{[doctor]=true}))
assert(frozen.private_report==Round.activity_report(frozen.players[doctor].name,true))
assert(frozen.players[victim].alive)
local quiet=Round.new("Tracker",last)
assert(quiet:advance())
local town=seat(quiet,"Town")
assert(quiet:finish_encounter(nil,town))
assert(quiet.private_report==Round.activity_report(quiet.players[town].name,false))

local Match=dofile("assets/scripts/lan_match.lua")
local Field=dofile("assets/scripts/field.lua")
local Encounter=dofile("assets/scripts/encounter.lua")
local Lan=dofile("assets/scripts/lan_session.lua")
local g=Match.new({field=Field,encounter=Encounter,rules=Round,
    spawn_points={{0,3},{-3,3},{-3,-3},{0,-3},{3,-3},{3,3}},
    names={"Host","Guest","C","D","E","F"},rng=last,variant="shuffle"})
assert(Match.start(g))
Match.tick(g,Match.ROAM)
assert(g.round.players[6].role=="Tracker")
assert(not Match.intent(g,6,{action="card",target=6}))
assert(not Match.intent(g,6,{action="card",target=2})) -- Out of range.
assert(Match.intent(g,2,{action="card",target=2}))
g.positions[6]={x=-3,z=4,yaw=0}
assert(Match.intent(g,1,{action="activate"}))
assert(not Match.intent(g,6,{action="card",target=2})) -- Blackout.
Match.tick(g,8.1)
assert(Match.intent(g,6,{action="card",target=2}))
assert(not Lan.project(Match.snapshot(g),6).clue)
Match.tick(g,27)
assert(g.round.phase=="dawn")
assert(Lan.project(Match.snapshot(g),6).clue=="Guest was active overnight.")
assert(not Lan.project(Match.snapshot(g),1).clue and not Lan.project(Match.snapshot(g),2).clue)
print("Tracker roster, private solo/LAN clues, range, fog and inactivity passed")
