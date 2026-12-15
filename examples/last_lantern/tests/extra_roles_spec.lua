local Extra = dofile("assets/scripts/extra_roles.lua")
local function roster()
    return {
        {role="Bodyguard",alive=true},
        {role="Mafia",alive=true},
        {role="Harbinger",alive=true},
        {role="Town",alive=true},
        {role="Detective",alive=false},
    }
end
local function first() return 1 end

local p = roster()
local s = Extra.new(p, {rng=first, guess_roles={"Mafia","Town","Doctor","Detective","Bodyguard","Harbinger"}})
assert(Extra.private_view(s,p,1).charge==2) -- Neutral can protect Mafia.
assert(Extra.private_view(s,p,2)==nil)
assert(Extra.intercept(s,p,4)==4 and Extra.intercept(s,p,2)==1)
assert(p[1].alive and p[2].alive) -- Caller owns canonical application.
assert(Extra.intercept(s,p,2)==2)
p[1].alive=false
assert(Extra.personal_win(s,p,1,true) and not Extra.personal_win(s,p,1,false))
p[2].alive=false
assert(not Extra.personal_win(s,p,1,true))

p=roster()
s=Extra.new(p,{rng=first,energy_start=0,energy_cap=3,energy_per_night=2})
p[1].alive=false
assert(Extra.intercept(s,p,2)==2) -- No interception by eliminated Bodyguard.
assert(Extra.private_view(s,p,3).energy==0)
assert(Extra.night(s,p,1) and not Extra.night(s,p,1))
assert(Extra.private_view(s,p,3).energy==2)
assert(Extra.night(s,p,2) and Extra.private_view(s,p,3).energy==3)
assert(not Extra.guess(s,p,"night",3,2,"Mafia"))
assert(not Extra.guess(s,p,"vote",3,3,"Harbinger"))
assert(not Extra.guess(s,p,"vote",3,5,"Detective"))
assert(not Extra.guess(s,p,"vote",3,2,"Unknown"))
local hit=Extra.guess(s,p,"vote",3,2,"Mafia")
assert(hit.correct and hit.victim==2 and hit.corruption_delta==20)
assert(p[2].alive and Extra.private_view(s,p,3).energy==0)
assert(not Extra.guess(s,p,"vote",3,2,"Town"))
assert(Extra.night(s,p,3) and Extra.night(s,p,4))
local miss=Extra.guess(s,p,"vote",3,2,"Town")
assert(not miss.correct and miss.victim==3 and miss.corruption_delta==-10 and p[3].alive)
print("Extra roles: neutral charge, interception, personal win, paid guesses and energy passed")
