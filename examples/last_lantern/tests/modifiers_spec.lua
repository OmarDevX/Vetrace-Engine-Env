dofile("tests/modules.lua")
local function load(name) return dofile("assets/scripts/"..name..".lua") end
local Mods,Round,Match,Lan,Flow=load("modifiers"),load("round"),load("lan_match"),load("lan_session"),load("flow_rules")
local Encounter=load("encounter")

-- Catalog helpers.
assert(#Mods.catalog==5)
local set=Mods.toggle({},"long_night")
assert(set.long_night and not Mods.toggle(set,"long_night").long_night,"toggle on and off")
assert(Mods.valid({long_night=true,bogus=true,no_skips="yes"}).long_night and not Mods.valid({bogus=true}).bogus)
assert(not Mods.valid({no_skips="yes"}).no_skips,"only literal true enables")
assert(Mods.names(Mods.list({no_skips=true,long_night=true}))=="Long Night, No Skips")
assert(Mods.menu_line({no_skips=true},3):find("%[%+No Skips%]"))

local function match(mods,roles,trials)
    local points,names={},{}
    for i=1,6 do points[i]={x=4,z=-5+i*.5}; names[i]="P"..i end
    local g=Match.new({field=load("field"),rules=Round,encounter=Encounter,
        meeting=load("meeting_roles"),realm=load("realm_roles"),
        flow=Flow,bodies=load("body_reports"),spawn_points=points,names=names,
        modifier_rules=Mods,modifier_set=mods,
        variant="full",trial_mode=trials==true,reference=true,rng=function(max) return max end})
    assert(Match.start(g))
    for id,p in ipairs(g.round.players) do p.role=roles and roles[id] or (id==1 and "Mafia" or "Town") end
    Match.tick(g,Flow.FIRST_GRACE)
    assert(g.round.phase=="night")
    return g
end
local function to_vote(g)
    Match.tick(g,g.night.remaining)
    assert(g.round.phase=="dawn",g.round.phase..": "..g.round.summary)
    Match.tick(g,Flow.ANNOUNCE+Flow.DISCUSS)
    assert(g.round.phase=="vote")
end
local function vote(g,id,target) return Match.intent(g,id,{action="vote",target=target}) end

-- Everyone sees the active modifiers; unknown ids never reach the match.
local g=match({long_night=true,bogus=true})
local view=Lan.project(Match.snapshot(g),3)
assert(#view.modifiers==1 and view.modifiers[1]=="long_night")

-- Long Night.
assert(g.night.duration==Encounter.AUDITED_NIGHT_SECONDS*Mods.LONG_NIGHT and g.night.remaining==g.night.duration)
local plain=match({})
assert(plain.night.duration==Encounter.AUDITED_NIGHT_SECONDS and #Lan.project(Match.snapshot(plain),1).modifiers==0)

-- Sudden Death: no wounded window.
local function strike(mods)
    local s=match(mods)
    s.positions[2]={x=4,z=0,yaw=0}; s.positions[1]={x=4,z=1.5,yaw=0}
    for i=3,6 do s.positions[i]={x=4,z=-20-i,yaw=0} end
    assert(Match.intent(s,1,{action="strike",target=2}))
    return s
end
assert(strike({}).night.downed==2)
local sd=strike({sudden_death=true})
assert(sd.round.players[2].alive==false and sd.night.downed==nil)

-- No Skips.
local ns=match({no_skips=true})
to_vote(ns)
assert(not Lan.project(Match.snapshot(ns),2).skip_allowed and not Match.intent(ns,2,{action="skip_vote"}))
local sk=match({})
to_vote(sk)
assert(Match.intent(sk,2,{action="skip_vote"}),"skips still work without the modifier")

-- Dead Batteries: the host never lights a lamp.
local db=match({dead_batteries=true})
assert(Match.intent(db,2,{action="move",forward=0,strafe=0,yaw=0,lamp=true,pitch=0}))
assert(not Match.snapshot(db).players[2].lamp)
local lit=match({})
assert(Match.intent(lit,2,{action="move",forward=0,strafe=0,yaw=0,lamp=true,pitch=0}))
assert(Match.snapshot(lit).players[2].lamp)

-- Jester's Gambit, majority: the Jester wins alone.
local roles={"Mafia","Town","Town","Town","Town","Jester"}
local jg=match({jesters_gambit=true},roles)
to_vote(jg)
for id=1,4 do assert(vote(jg,id,6)) end -- 4 of 6 living
Match.tick(jg,Flow.VOTE)
assert(jg.round.phase=="ended" and jg.round.winner=="Jester" and not jg.round.players[6].alive,jg.round.summary)

-- Jester's Gambit, no majority: the Jester is out and their voters lose a ballot.
jg=match({jesters_gambit=true},roles)
to_vote(jg)
for id=2,4 do assert(vote(jg,id,6)) end -- 3 of 6: not a majority
assert(vote(jg,5,2))
Match.tick(jg,Flow.VOTE)
assert(jg.round.phase=="verdict" and not jg.round.players[6].alive and jg.round.winner==nil,jg.round.summary)
Match.tick(jg,Match.VERDICT+Flow.GRACE)
assert(jg.round.phase=="night")
to_vote(jg)
assert(Lan.project(Match.snapshot(jg),2).benched and not Lan.project(Match.snapshot(jg),5).benched)
assert(not vote(jg,2,1) and not Match.intent(jg,3,{action="skip_vote"}),"benched voters can't vote or skip")
assert(vote(jg,5,1),"other guests vote normally")
-- Suppressed ballots don't count toward the majority or the bench.
jg=match({jesters_gambit=true},roles)
to_vote(jg)
for id=1,4 do assert(vote(jg,id,6)) end
jg.meeting.suppressed[4]=true -- 3 counted of 6 living
Match.tick(jg,Flow.VOTE)
assert(jg.round.phase=="verdict" and jg.round.winner==nil,jg.round.summary)
assert(jg.benched[1] and jg.benched[2] and jg.benched[3] and not jg.benched[4])

-- With trials, the guilty ballots decide the Gambit, not the nominations.
local tj=match({jesters_gambit=true},roles,true)
to_vote(tj)
for id=2,4 do assert(vote(tj,id,6)) end -- 3 nominations: not a majority
assert(vote(tj,5,1))
Match.tick(tj,Flow.VOTE)
assert(tj.round.phase=="trial",tj.round.phase)
for id=1,5 do assert(Match.intent(tj,id,{action="convict"})) end
Match.tick(tj,Flow.TRIAL)
assert(tj.round.phase=="ended" and tj.round.winner=="Jester",tj.round.summary)
tj=match({jesters_gambit=true},roles,true)
to_vote(tj)
for id=1,4 do assert(vote(tj,id,6)) end -- 4 nominations, but one guilty ballot
Match.tick(tj,Flow.VOTE)
assert(tj.round.phase=="trial")
assert(Match.intent(tj,5,{action="convict"}))
Match.tick(tj,Flow.TRIAL)
assert(tj.round.phase=="verdict" and tj.round.winner==nil and not tj.round.players[6].alive,tj.round.summary)
assert(tj.benched[5] and not tj.benched[1],"only the guilty voter is benched")

-- Without the modifier the same vote is an ordinary elimination.
local nj=match({},roles)
to_vote(nj)
for id=1,4 do assert(vote(nj,id,6)) end
Match.tick(nj,Flow.VOTE)
assert(nj.round.phase=="verdict" and nj.round.winner==nil)

print("Server modifiers: Long Night, Sudden Death, No Skips, Dead Batteries and Jester's Gambit passed")
