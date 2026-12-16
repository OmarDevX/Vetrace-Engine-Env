dofile("tests/modules.lua")
local Meeting=dofile("assets/scripts/meeting_roles.lua")
local Lan=dofile("assets/scripts/lan_session.lua")
local match=Meeting.new()
local players={
    {name="Judge",role="Judge",alive=true},
    {name="Bob",role="Town",alive=true},{name="Mara",role="Mafia",alive=true},
}
local state={phase="vote",players=players,votes_view={},skips_view={},
    private_meeting={}}
local function project()
    for seat=1,#players do state.private_meeting[seat]=Meeting.private_ballots(
        match,players,seat,state.votes_view,state.skips_view) end
    return Lan.project(state,1), Lan.project(state,2), Lan.project(state,3)
end
assert(Meeting.begin(match))
state.votes_view[2]=3
state.skips_view[3]=true
local judge,bob,mara=project()
assert(judge.ballots[1].target==3 and judge.ballots[1].voter==2)
assert(judge.ballots[2].skip and not judge.ballots[2].target)
assert(not bob.ballots and not mara.ballots and bob.my_vote==3 and mara.my_skip)
assert(not bob.my_skip and not mara.my_vote)
state.votes_view[2],state.skips_view[2]=nil,true
judge=project()
assert(judge.ballots[1].skip and not judge.ballots[1].target)
players[1].alive=false
assert(not project().ballots)
print("Judge live votes and skips stay private; peers see only their own action")
