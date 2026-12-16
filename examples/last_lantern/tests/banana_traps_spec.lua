local Banana=dofile("assets/scripts/banana_traps.lua")
local p={{role="Saboteur",alive=true},{role="Town",alive=true},{role="Janitor",alive=true}}
local pos={{x=0,z=0},{x=3,z=0},{x=5,z=0}}
local s=Banana.new()
assert(not Banana.drop(s,p,2,pos,0))
assert(Banana.drop(s,p,1,pos,0) and not Banana.drop(s,p,1,pos,1))
local peel=Banana.public(s,1)[1]
assert(peel.id==1 and peel.x==0 and peel.owner==nil and peel.expires==nil)
Banana.tick(s,p,pos,1)
assert(not Banana.slip(s,1,1))
pos[2]={x=.25,z=0}
p[2].isolated=true
Banana.tick(s,p,pos,1)
assert(not Banana.slip(s,2,1) and #Banana.public(s,1)==1)
p[2].isolated=false
Banana.tick(s,p,pos,1)
local slipped,revision=Banana.slip(s,2,1)
assert(slipped and revision==1 and Banana.speed(s,2,1)<1 and #Banana.public(s,1)==0)
assert(Banana.speed(s,2,3)==1)
assert(Banana.drop(s,p,1,pos,8))
pos[3]={x=1,z=0}
local wall={reachable=function() return false end}
assert(not Banana.clean(s,p,3,pos,wall,8))
local open={reachable=function(positions,a,b,reach)
    assert(positions[a].x==1 and positions[b].x==0 and reach==Banana.CLEAN_RANGE)
    return true
end}
local ok,where=Banana.clean(s,p,3,pos,open,8)
assert(ok and where.x==0 and where.z==0 and #Banana.public(s,8)==0)
for _,t in ipairs({16,24,32,40}) do assert(Banana.drop(s,p,1,pos,t)) end
assert(not Banana.drop(s,p,1,pos,48) and #Banana.public(s,48)==4)
assert(Banana.drop(s,p,1,pos,51) and #Banana.public(s,51)==4)
Banana.tick(s,p,pos,86)
assert(#Banana.public(s,86)==0 and Banana.speed(s,2,86)==1)
print("Banana traps: cooldown, privacy, slip, LOS cleanup, cap and expiration passed")
