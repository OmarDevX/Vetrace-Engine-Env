local Meeting = dofile("assets/scripts/meeting_roles.lua")
local function roster()
    local result = {}
    for id, role in ipairs({"Suppressor","Judge","Vigilante","Town","Mafia","Neutral"}) do
        result[id] = {alive=true, role=role}
    end
    return result
end

local p,m = roster(),Meeting.new()
assert(not Meeting.suppress(m,p,1,4))
assert(Meeting.begin(m) and not Meeting.begin(m))
assert(not Meeting.suppress(m,p,4,5) and not Meeting.suppress(m,p,1,1))
assert(Meeting.suppress(m,p,1,4) and not Meeting.suppress(m,p,1,3))
assert(#Meeting.private_ballots(m,p,2,{[3]=5,[4]=5})==2)
local r=Meeting.tally(m,p,{[2]=4,[3]=5,[4]=5,[6]=99})
assert(r.leader==nil and #r.tied==2 and r.tied[1]==4 and r.tied[2]==5 and r.total_voters==2)
assert(not Meeting.private_ballots(m,p,1))
local v=Meeting.private_ballots(m,p,2)
assert(#v==3 and v[3].voter==4 and v[3].target==5 and v[3].counted==false)
v[3].voter=99
assert(Meeting.private_ballots(m,p,2)[3].voter==4)
assert(not Meeting.judge(m,p,3,5) and not Meeting.judge(m,p,2,6))
assert(Meeting.judge(m,p,2,5).leader==5)
assert(not Meeting.judge(m,p,2,4))
assert(Meeting.begin(m) and Meeting.suppress(m,p,1,3))

local strike=Meeting.vigilante(m,p,3,4)
assert(strike.target==4 and strike.self_eliminated and p[4].alive and p[3].alive)
assert(not Meeting.vigilante(m,p,3,5))
Meeting.close(m)
assert(Meeting.begin(m) and not Meeting.vigilante(m,p,3,5))
r=Meeting.tally(m,p,{[1]=5,[2]=4})
assert(r.leader==nil and Meeting.judge(m,p,2,nil) and m.phase=="closed")

for _, role in ipairs({"Mafia","Veil","Neutral","Town"}) do
    p,m=roster(),Meeting.new()
    p[5].role=role
    assert(Meeting.begin(m))
    assert(not Meeting.vigilante(m,p,2,5) and not Meeting.vigilante(m,p,3,3))
    local result=Meeting.vigilante(m,p,3,5)
    assert(result.target==5 and result.self_eliminated==(role=="Neutral" or role=="Town"))
end

p,m=roster(),Meeting.new()
p[2].alive=false
assert(Meeting.begin(m))
assert(not Meeting.suppress(m,p,1,2) and not Meeting.vigilante(m,p,3,2))
r=Meeting.tally(m,p,{[1]=5,[3]=4,[4]=4,[5]=2})
assert(r.total_voters==2 and m.phase=="closed") -- Tied, no living Judge.
assert(not Meeting.private_ballots(m,p,2))
print("Meeting roles: suppression, tally, private Judge tie-break, Vigilante and reset passed")
