dofile("tests/modules.lua")
local function m(name)return dofile("assets/scripts/"..name..".lua") end
local V,F,M,S,P=m("veil_awakening"),m("veil_field"),m("veil_mirage"),m("specials"),m("lan_session")
local players={}
for id,role in ipairs({"Harbinger","Mirage","Poisoner","Saboteur","Town","Doctor","Janitor"}) do
    players[id]={role=role,name=role,alive=true}
end
local v=V.new(players)
V.night(v,players,1)
assert(V.view(v,players,1).charges==0 and not V.view(v,players,1).members)
players[5].alive=false
V.sync(v,players)
assert(v.deaths==1 and not v.awake and v.charges[1]==1 and v.charges[4]==2)
assert(not V.speak(v,players,1,"night","hello",1))
players[7].alive=false
V.sync(v,players)
assert(v.awake and v.deaths==2 and #V.view(v,players,1).members==3)
assert(V.speak(v,players,1,"night","hello",1) and not V.speak(v,players,1,"night","spam",1.1))
local private=V.view(v,players,2)
assert(#private.chat==1 and private.chat[1].text=="hello" and not V.view(v,players,6))
local snap={phase="night",players=players,special_views={[2]=private}}
assert(P.project(snap,2).faction_chat[1].text=="hello" and not P.project(snap,6).faction_chat)
V.night(v,players,2)
assert(v.charges[1]==2 and v.charges[2]==3 and v.charges[3]==3 and v.charges[4]==6)

local field=F.new("watch_room",true)
local pos={{x=10,z=0},{x=10,z=0},{x=0,z=0},{x=10,z=0},{x=10,z=0},{x=0,z=0}}
local ok,cloud,cost=F.cloud(field,"night",players,pos,3,0)
assert(ok and cloud==1 and cost==0)
for i=1,40 do assert(#F.tick(field,"night",players,pos,.25)==0) end
assert(not field.exposure[6])
pos[3]={x=10,z=0} -- Remote activation, no blast exposure for caster.
assert(not F.cloud(field,"night",players,pos,3,1))
ok,cloud,cost=F.cloud(field,"night",players,pos,3,2)
assert(ok and cost==2)
for i=1,20 do assert(#F.tick(field,"night",players,pos,.25)==0) end
assert(field.exposure[6]==50)
assert(F.doctor(field,"night",players,pos,6,6)==false)
players[5].alive,players[5].role,pos[5]=true,"Doctor",{x=0,z=0}
assert(F.doctor(field,"night",players,pos,5,6) and not field.exposure[6])
for i=1,20 do assert(#F.tick(field,"night",players,pos,.25)==0) end
assert(field.exposure[6]==50 and not field.exposure[3])

local mirage=M.new(true)
assert(M.cast(mirage,2,6,players,pos))
assert(M.view(mirage,6).stage==2 and M.speed(mirage,6)<1 and M.corruption(mirage,players)==3)
M.tick(mirage,4)
assert(M.cast(mirage,2,6,players,pos))
assert(M.view(mirage,6).stage==4 and M.corruption(mirage,players)==7)
assert(M.cleanse(mirage,6) and M.corruption(mirage,players)==0)

local special=S.new({veil=V,field=F,mirage=M,extra=m("extra_roles")},"watch_room",players,math.random,{"Town","Doctor"})
local effective={}
for id,p in ipairs(players) do effective[id]={role=p.role,alive=p.alive and id~=5 and id~=6} end
assert(S.intent(special,effective,pos,3,"night",{action="hazard"},false))
assert(special.veil.deaths==0) -- Filtered active rosters cannot record false deaths.
special.veil.charges[1]=6
assert(not S.intent(special,players,pos,1,"vote",{action="guess",target=5,role="Doctor"},true,"vote"))
assert(S.intent(special,players,pos,1,"vote",{action="guess",target=5,role="Doctor"},true,"discussion"))
assert(special.veil.charges[1]==3 and special.corruption==20)
assert(not S.intent(special,players,pos,1,"vote",{action="guess",target=5,role="Doctor"},true,"discussion"))
local R=m("round")
local function winner(roles,corruption)
    local game=R.new()
    game.audited_veil,game.corruption,game.players=true,corruption,{}
    for id,role in ipairs(roles) do game.players[id]={role=role,alive=true} end
    return game:check_winner()
end
assert(winner({"Town","Harbinger"},100)=="Town")
assert(winner({"Mafia","Saboteur"},100)=="Mafia")
assert(not winner({"Mafia","Town","Mirage"},99))
assert(winner({"Mafia","Town","Mirage"},100)=="Veil")
print("Audited Veil: awakening, privacy, charge gains, guess limits, poison remote trigger and cleanable exposure, Mirage passed")
