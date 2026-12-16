dofile("tests/modules.lua")
local function m(n)return dofile("assets/scripts/"..n..".lua") end
local R,E,F,Match,P=m("round"),m("encounter"),m("field"),m("lan_match"),m("lan_session")
local spawn={{0,2.9},{-2.35,1.22},{-2.35,-1.22},{0,-2.9},{2.35,-1.22},{2.35,1.22}}
local function setup(role)
    local g=Match.new{field=F,rules=R,encounter=E,meeting=m("meeting_roles"),realm=m("realm_roles"),
        vision=m("vision"),trails=m("trails"),specials=m("specials"),practice=true,forced_role=role,
        special_mods={field=m("veil_field"),mirage=m("veil_mirage"),extra=m("extra_roles")},
        variant="full",reference=true,spawn_points=spawn,names={[1]="You"},rng=function()return 1 end}
    assert(Match.start(g))
    assert(g.round.players[1].role==role)
    return g
end

for _, role in ipairs(R.reference_roster) do
    local game=setup(role)
    assert(#game.round.players==6)
    Match.tick(game,28.1)
    assert(game.round.phase=="night")
    for i=1,6 do assert(P.project(Match.snapshot(game),i).role==game.round.players[i].role) end
end

local witch=setup("Witch")
Match.tick(witch,28.1)
witch.positions[1]={x=4,z=3,yaw=0}
witch.positions[2]={x=4,z=2,yaw=0}
assert(Match.intent(witch,1,{action="card",target=2}))
Match.set_human(witch,2,"Guest")
Match.tick(witch,35)
assert(not Match.intent(witch,2,{action="chat",text="I was near the lantern"}))
witch.round.phase="vote"
assert(Match.intent(witch,2,{action="vote",target=1}))

local doctor=setup("Doctor")
Match.tick(doctor,28.1)
local mafia
for id,p in ipairs(doctor.round.players) do if p.role=="Mafia" then mafia=id end end
local target=mafia==2 and 3 or 2
doctor.positions[1]={x=4,z=3,yaw=0}
doctor.positions[target]={x=4,z=2,yaw=0}
assert(E.strike(doctor.night,mafia,target,true)) -- EMP optional in this ruleset.
assert(Match.intent(doctor,1,{action="revive",target=target}))
assert(not doctor.night.downed and doctor.night.revived and doctor.round.players[target].alive)

local detainer=setup("Detainer")
detainer.round.phase="vote"; detainer.meeting_api.begin(detainer.meeting)
assert(Match.intent(detainer,1,{action="meeting",target=2}))
detainer.round.day,detainer.round.phase,detainer.remaining=2,"roam",0
Match.tick(detainer,.1)
Match.set_human(detainer,2,"Guest")
assert(Match.intent(detainer,2,{action="realm_chat",text="A private message"}))
assert(not Match.intent(detainer,2,{action="move",forward=1,strafe=0,yaw=0}))
local snap=Match.snapshot(detainer)
assert(P.project(snap,1).realm.messages[1].text=="A private message")
assert(not P.project(snap,3).realm.messages)
assert(not P.project(snap,3).players[2].x)

local h=setup("Harbinger")
h.round.phase="vote"
assert(Match.intent(h,1,{action="guess",target=2,role=h.round.players[2].role}))
assert(h.special.corruption==20 and not h.round.players[2].alive)

local poison=setup("Poisoner")
Match.tick(poison,28.1)
assert(Match.intent(poison,1,{action="hazard"}))
assert(#P.project(Match.snapshot(poison),1).field.clouds==1)

local mirage=setup("Mirage")
Match.tick(mirage,28.1)
mirage.positions[1]={x=4,z=3,yaw=0}
mirage.positions[2]={x=4,z=2,yaw=0}
assert(Match.intent(mirage,1,{action="card",target=2}))
assert(P.project(Match.snapshot(mirage),2).special.fear.stage>0)
assert(not P.project(Match.snapshot(mirage),3).special.fear)
print("All reference role cards, live revive/witch/realm controls, and host-side Veil actions passed")
