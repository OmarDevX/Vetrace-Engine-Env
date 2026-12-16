dofile("tests/modules.lua")
local function m(name) return dofile("assets/scripts/"..name..".lua") end
local Match,R,E,F,L=m("lan_match"),m("round"),m("encounter"),m("field"),m("lan_session")
local spawn={{0,2.9},{-2.35,1.22},{-2.35,-1.22},{0,-2.9},{2.35,-1.22},{2.35,1.22}}
local function setup()
    local game=Match.new{field=F,rules=R,encounter=E,meeting=m("meeting_roles"),realm=m("realm_roles"),
        flow=m("flow_rules"),bodies=m("body_reports"),reference=true,practice=true,forced_role="Mafia",
        names={[1]="Host",[2]="Witness",[3]="Target",[4]="Observer",[5]="Guest Five",[6]="Guest Six"},
        spawn_points=spawn,rng=function()return 1 end}
    assert(Match.start(game) and game.round.phase=="reveal")
    assert(Match.intent(game,1,{action="ready"}) and game.remaining==15)
    Match.tick(game,15.01)
    assert(game.round.phase=="night" and game.remaining>89)
    local g=L.project(Match.snapshot(game),1)
    local c=L.project(Match.snapshot(game),2)
    assert(g.remaining>89 and c.remaining==nil and not c.show_night_clock)
    game.positions[1]={x=4,z=4,yaw=0}
    game.positions[2]={x=4,z=3.5,yaw=0}
    game.positions[3]={x=4,z=2.5,yaw=0}
    game.positions[4]={x=-8,z=-8,yaw=0}
    game.positions[5]={x=-7,z=-8,yaw=0}
    game.positions[6]={x=-6,z=-8,yaw=0}
    -- Stand clear of other players' aim for the strike.
    game.positions[2].x=4.75
    assert(Match.intent(game,1,{action="strike",target=3}))
    assert(game.night.remaining<=15 and game.night.revive_remaining==10)
    Match.tick(game,10.4)
    assert(game.round.phase=="night" and not game.round.players[3].alive)
    local view=L.project(Match.snapshot(game),2)
    assert(#view.bodies==1 and view.bodies[1].id~=3 and not view.bodies[1].victim and not view.bodies[1].cause)
    return game,view.bodies[1].id
end

local game,token=setup()
assert(not Match.intent(game,4,{action="report_body",target=token}))
game.positions[2]={x=4,z=3.5,yaw=0}
assert(Match.intent(game,2,{action="report_body",target=token}))
assert(not Match.intent(game,2,{action="report_body",target=token}))
Match.tick(game,4.8)
local seen=L.project(Match.snapshot(game),4)
assert(seen.phase=="dawn" and #seen.body_reports.reports==1)
assert(seen.body_reports.reports[1].victim=="Target" and seen.body_reports.reports[1].reporter=="Witness")
assert(seen.body_reports.reports[1].cause=="Mafia attack" and not seen.body_reports.reports[1].role)
Match.tick(game,6)
assert(game.round.phase=="discussion" and game.remaining>59)
assert(not Match.intent(game,2,{action="vote",target=1}))
assert(Match.intent(game,2,{action="chat",text="I found a body near the southeast."}))
Match.tick(game,60)
assert(game.round.phase=="vote" and game.remaining>29)
assert(not Match.intent(game,2,{action="skip_vote"}),"skip unavailable with five alive")
assert(Match.intent(game,2,{action="vote",target=1}))

local missed=setup()
Match.tick(missed,4.8)
local report=L.project(Match.snapshot(missed),4).body_reports
assert(report.missing==1 and #report.reports==0 and not report.summary:find("Target",1,true))
print("Audited match: body materializes after revive window, reporting/withholding, privacy, and staged meeting passed")
