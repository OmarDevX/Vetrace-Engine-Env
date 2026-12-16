dofile("tests/modules.lua")
local function m(name) return dofile("assets/scripts/"..name..".lua") end
local Ranged,Perks=m("ranged"),m("perks")

-- Pure aim bookkeeping.
local r=Ranged.new()
local fired={}
local function always() return true end
local function plain() return false end
local function fire(id,target) fired[#fired+1]={id,target}; return "hit" end
assert(Ranged.begin(r,1,2,0))
Ranged.tick(r,1.0,always,plain,fire,1)
assert(#fired==0 and Ranged.private(r,1,false).remaining==.5)
assert(Ranged.begin(r,1,3,1),"retargeting restarts the aim")
Ranged.tick(r,1.0,always,plain,fire,2)
assert(#fired==0)
Ranged.tick(r,.6,always,plain,fire,2.6)
assert(#fired==1 and fired[1][2]==3 and not r.aims[1])
assert(Ranged.begin(r,1,2,3) and Ranged.begin(r,1,nil,3) and not r.aims[1],"nil cancels")
assert(Ranged.begin(r,1,2,3))
Ranged.tick(r,.1,function() return false end,plain,fire,3.1)
assert(not r.aims[1],"losing sight drops the aim")
Ranged.begin(r,1,2,4)
Ranged.tick(r,.8,always,always,function() return "misfire" end,4.8)
assert(not Ranged.begin(r,1,2,5) and Ranged.begin(r,1,2,4.8+Ranged.MISFIRE_COOLDOWN),"misfire cooldown")

-- Match: Watch Room has a clear 8m line from (-3,5) facing -z to (-3,-3).
local Field,World,Layout,Lan,M=m("field"),m("world_objects"),m("world_layout"),m("lan_session"),m("lan_match")
local function match(roles,loadouts,rng)
    local g=M.new({world=World,world_layout=Layout.watch_room,object_field=m("object_field"),
        banana=m("banana_traps"),forensics=m("forensics"),field=Field,rules=m("round"),encounter=m("encounter"),
        flow=m("flow_rules"),bodies=m("body_reports"),trails=m("trails"),vision=m("vision"),specials=m("specials"),
        special_mods={field=m("veil_field"),extra=m("extra_roles"),mirage=m("veil_mirage"),veil=m("veil_awakening")},
        perks=Perks,ranged=Ranged,rng=rng,map_id="watch_room",
        spawn_points={{-6.1,4.8},{4,-7},{6,6},{-3,5},{3,-6},{-3,-7}},
        reference=true,variant="full",names={"A","B","C","D","E","F"}})
    for id,l in pairs(loadouts or {}) do assert(M.intent(g,id,{action="loadout",loadout=l})) end
    assert(M.start(g))
    for i,role in ipairs(roles) do
        local p=g.round.players[i]
        p.role=role
        p.perk=Perks.resolve(g.loadouts[i] or {},g.rules.faction(role),g.rng)
    end
    g.special=g.special_api.new(g.special_mods,g.map_id,g.round.players,g.rng,g.rules.reference_roster)
    M.tick(g,15)
    assert(g.round.phase=="night")
    local function place(i,x,z,yaw) g.positions[i]={x=x,z=z,yaw=yaw or 0} end
    for i=3,6 do place(i,9+i,-8) end -- bystanders off the sight line
    place(2,-3,5,0); place(1,-3,-3)
    return g,place
end
local function view(g,i) return Lan.project(M.snapshot(g),i) end
local function hold(g,seconds)
    -- Keep everyone planted: bots would otherwise walk out of the line.
    local saved={}
    for i,p in ipairs(g.positions) do saved[i]={x=p.x,z=p.z,yaw=p.yaw} end
    local t=0
    while t<seconds-1e-9 do
        local dt=math.min(.05,seconds-t)
        for i,p in ipairs(saved) do g.positions[i]={x=p.x,z=p.z,yaw=p.yaw} end
        M.tick(g,dt)
        t=t+dt
    end
end

-- A held aim fires, downs the target, and is heard by everyone.
local g,place=match({"Town","Mafia","Town","Doctor","Town","Town"},{[1]={Town="calm_mind"},[2]={Mafia="long_reach"}})
assert(not M.intent(g,2,{action="strike",target=1}),"8m is far beyond a strike")
assert(M.intent(g,2,{action="aim",target=1}))
assert(view(g,2).aim.target==1 and view(g,1).aim==nil and view(g,3).aim==nil,"aim progress is private")
hold(g,1.0)
assert(not g.night.downed and not view(g,3).gunshot)
hold(g,.6)
assert(g.night.downed==1 and g.night.cause=="Gunshot")
local heard=view(g,3).gunshot
assert(heard and heard.serial==1 and view(g,1).gunshot.serial==1,"every guest hears the shot")
assert(view(g,3).players[2].role==nil,"the notice never names the shooter")
assert(not M.intent(g,2,{action="aim",target=1}),"the shot used the night's attack")
-- The Doctor's revive window still applies; once it runs out, the body records a gunshot.
hold(g,11)
local cause
for _,b in pairs(g.bodies.bodies) do if b.victim_id==1 then cause=b.cause end end
assert(cause=="Gunshot",tostring(cause))

-- Breaking line of sight cancels the shot.
g,place=match({"Town","Mafia","Town","Town","Town","Town"})
assert(M.intent(g,2,{action="aim",target=1}))
hold(g,.5)
place(1,5,5)
hold(g,1.5)
assert(not g.night.downed and view(g,2).aim==nil and not view(g,2).gunshot)
-- Out of range and Mafia-on-Mafia shots are refused.
place(1,-3,-9.5)
assert(not M.intent(g,2,{action="aim",target=1}),"14.5m is out of range")
g,place=match({"Mafia","Mafia","Town","Town","Town","Town"})
assert(not M.intent(g,2,{action="aim",target=1}))
assert(not M.intent(g,3,{action="aim",target=1}),"only the Mafia role shoots")

-- Hair Trigger: half the aim time, but a misfire is loud and costs a cooldown.
local always_misfire=function() return 1 end
g,place=match({"Town","Mafia","Town","Town","Town","Town"},{[2]={Mafia="hair_trigger"}},always_misfire)
assert(M.intent(g,2,{action="aim",target=1}))
hold(g,.8)
assert(not g.night.downed and view(g,4).gunshot,"misfire still makes noise")
assert(not M.intent(g,2,{action="aim",target=1}),"cooldown after a misfire")
hold(g,Ranged.MISFIRE_COOLDOWN)
assert(M.intent(g,2,{action="aim",target=1}))
local never_misfire=function(n) return n end
g,place=match({"Town","Mafia","Town","Town","Town","Town"},{[2]={Mafia="hair_trigger"}},never_misfire)
assert(M.intent(g,2,{action="aim",target=1}))
hold(g,.8)
assert(g.night.downed==1,"Hair Trigger fires in 0.75s")

-- Wire format.
local client
local host=Lan.host({now=function() return 0 end,max_seats=6,send=function(_,p) client.receive("host",p) end})
client=Lan.join({host="host",now=function() return 0 end,max_seats=6,attempt=3,send=function(_,p) host.receive("peer",p) end})
client.poll()
assert(client.intent({action="aim",target=4}) and client.intent({action="aim"}))
assert(not client.intent({action="aim",target=99}) and not client.intent({action="aim",target=1.5}))

print("Aimed shots: hold time, sight loss, range, private progress, public noise, gunshot bodies and Hair Trigger passed")
