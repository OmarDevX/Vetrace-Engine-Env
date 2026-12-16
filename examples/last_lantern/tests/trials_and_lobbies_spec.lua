dofile("tests/modules.lua")
local function load(name) return dofile("assets/scripts/"..name..".lua") end
local Round, Match, Lan, Flow = load("round"), load("lan_match"), load("lan_session"), load("flow_rules")
local function roster(n, forced)
    local r=Round.new(forced,math.random,"full",n)
    assert(#r.players==n and (not forced or r.players[1].role==forced))
    local unique,maf={},0
    for _,p in ipairs(r.players) do
        assert(p.role and p.name and not unique[p.name])
        unique[p.name]=true
        if p.role=="Mafia" then maf=maf+1 end
    end
    assert(maf==(n==20 and 3 or 2))
end
for _,n in ipairs({12,20}) do
    roster(n)
    for _,role in ipairs(Round.reference_roster) do roster(n,role) end
    roster(n,"Tracker")
end

local function match(trial)
    local points,names={},{}
    for i=1,20 do points[i]={x=4,z=-5+i*.5}; names[i]="Player "..i end
    local g=Match.new({field=load("field"),rules=Round,encounter=load("encounter"),
        meeting=load("meeting_roles"),realm=load("realm_roles"),
        flow=Flow,bodies=load("body_reports"),spawn_points=points,names=names,
        variant="full",trial_mode=trial,reference=true,rng=function(max) return max end})
    assert(Match.start(g))
    for id,p in ipairs(g.round.players) do
        p.role=id==19 and "Witch" or id==20 and "Mafia" or id==1 and "Mafia" or id==3 and "Suppressor" or "Town"
    end
    Match.tick(g,Flow.FIRST_GRACE)
    assert(g.round.phase=="night")
    return g
end
local function vote(g,id,target) return Match.intent(g,id,{action="vote",target=target}) end
local function chat(g,id, action) return Match.intent(g,id,{action=action,text="Keep watch."}) end
local function day(g)
    Match.tick(g,g.night.remaining)
    assert(g.round.phase=="dawn",g.round.phase..": "..g.round.summary)
    Match.tick(g,Flow.ANNOUNCE+Flow.DISCUSS)
    assert(g.round.phase=="vote")
end
local function pick(g)
    assert(not vote(g,1,1) and vote(g,1,20) and vote(g,2,20))
    assert(not vote(g,2,19)) -- one nomination per player
    Match.tick(g,Flow.VOTE)
    assert(g.round.phase=="trial" and g.remaining==Flow.TRIAL and g.round.players[20].alive)
end

local g=match(true)
assert(Match.intent(g,20,{action="activate"}))
assert(not Match.intent(g,1,{action="activate"})) -- shared team EMP
assert(chat(g,20,"mafia_chat") and chat(g,19,"mafia_chat") and not chat(g,2,"mafia_chat"))
local a,b=Lan.project(Match.snapshot(g),1),Lan.project(Match.snapshot(g),2)
assert(#a.mafia_members==3 and #a.mafia_chat==2 and not b.mafia_members and not b.mafia_chat and not b.players[20].x)
assert(not Match.intent(g,1,{action="convict"}))
day(g)
assert(Lan.project(Match.snapshot(g),1).skip_allowed)
g.meeting.suppressed[5]=true
pick(g)
assert(not Match.intent(g,20,{action="convict"}))
assert(not Match.intent(g,5,{action="acquit"}))
assert(not vote(g,6,20))
assert(chat(g,20,"chat")) -- accused can talk
g.silenced=20
assert(not chat(g,20,"chat"))
g.round.players[7].alive=false
assert(not Match.intent(g,7,{action="convict"}))
assert(Match.intent(g,1,{action="convict"}))
assert(not Match.intent(g,1,{action="acquit"}))
assert(Match.intent(g,2,{action="convict"}))
assert(Match.intent(g,3,{action="acquit"}))
a,b=Lan.project(Match.snapshot(g),1),Lan.project(Match.snapshot(g),2)
assert(a.trial_target==20 and a.trial_vote=="guilty" and a.trial_eligible and b.trial_vote=="guilty")
assert(not a.trial_result and a.trial_views==nil and not b.players[20].role)
local voter=Lan.project(Match.snapshot(g),6)
assert(voter.trial_eligible and not voter.trial_vote)
Match.tick(g,Flow.TRIAL)
assert(g.round.phase=="verdict" and g.trial_result.convicted and not g.round.players[20].alive)
assert(g.trial_result.guilty==2 and g.trial_result.spare==1 and not g.trial)
Match.tick(g,Match.VERDICT)
assert(g.round.phase=="roam" and not g.trial_result)

local tie=match(true)
day(tie); pick(tie)
assert(Match.intent(tie,1,{action="convict"}) and Match.intent(tie,2,{action="acquit"}))
Match.tick(tie,Flow.TRIAL)
assert(tie.round.players[20].alive and not tie.trial_result.convicted)

local attacked=match(true)
attacked.positions[20]={x=4,z=2,yaw=0}
attacked.positions[18]={x=4,z=1,yaw=0}
attacked.positions[17]={x=5,z=.9,yaw=0}
for i=1,16 do attacked.positions[i]={x=-4,z=3+i*.2,yaw=0} end
assert(Match.intent(attacked,20,{action="strike",target=18}))
assert(not Match.intent(attacked,1,{action="strike",target=2})) -- shared strike
day(attacked)
assert(not Lan.project(Match.snapshot(attacked),1).skip_allowed)
assert(not Match.intent(attacked,1,{action="skip_vote"}))
-- A Vigilante who shoots a Mafia member during the meeting reopens the skip.
attacked.round.players[5].role="Vigilante"
assert(Match.intent(attacked,5,{action="meeting",target=6}))
assert(attacked.round.players[5].alive==false and not Lan.project(Match.snapshot(attacked),1).skip_allowed,
    "a Vigilante who shoots Town is lost and the skip stays closed")
attacked.round.players[7].role="Vigilante"
assert(Match.intent(attacked,7,{action="meeting",target=20}) and not attacked.round.players[20].alive)
assert(Lan.project(Match.snapshot(attacked),1).skip_allowed and Match.intent(attacked,1,{action="skip_vote"}))

local judge=match(true)
judge.round.players[4].role="Judge"
day(judge)
assert(vote(judge,2,19) and vote(judge,3,20))
Match.tick(judge,Flow.VOTE)
assert(judge.round.phase=="judgement" and not Lan.project(Match.snapshot(judge),2).judgement)
assert(Match.intent(judge,4,{action="judge",target=20}))
assert(judge.round.phase=="trial" and judge.trial.target==20)

local standard=match(false)
day(standard)
assert(vote(standard,2,20) and vote(standard,3,20))
Match.tick(standard,Flow.VOTE)
assert(standard.round.phase=="verdict" and not standard.trial and not standard.round.players[20].alive)

-- Page 4's seat is an ordinary host-assigned peer, not a digit-key or packet limit.
local got
local host=Lan.host({now=function() return 0 end,max_seats=20,send=function(_,p) got=p end})
for peer=2,20 do
    assert(host.receive(tostring(peer),{p=Lan.PROTOCOL,v=Lan.VERSION,kind="join",attempt=peer,compat={map="watch_room"}}))
    assert(got.seat==peer and host.seat_of(tostring(peer))==peer)
end
assert(not host.receive("full",{p=Lan.PROTOCOL,v=Lan.VERSION,kind="join",attempt=21,compat={map="watch_room"}}))
assert(got.kind=="reject" and got.reason=="full")
assert(host.receive("20",{p=Lan.PROTOCOL,v=Lan.VERSION,kind="message",seq=1,generation=19,data={action="report_body",target=21}}))
print("6/12/20-seat authority, private Mafia coordination, trial transitions, jury rules, Judge and results passed")
