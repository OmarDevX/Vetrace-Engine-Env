dofile("tests/modules.lua")
local function m(name) return dofile("assets/scripts/"..name..".lua") end
local Perks,Ranged=m("perks"),m("ranged")
local Field,World,Layout,Lan,M=m("field"),m("world_objects"),m("world_layout"),m("lan_session"),m("lan_match")

local function match(roles,loadouts)
    local g=M.new({world=World,world_layout=Layout.watch_room,object_field=m("object_field"),
        banana=m("banana_traps"),forensics=m("forensics"),field=Field,rules=m("round"),encounter=m("encounter"),
        flow=m("flow_rules"),bodies=m("body_reports"),trails=m("trails"),vision=m("vision"),specials=m("specials"),
        special_mods={field=m("veil_field"),extra=m("extra_roles"),mirage=m("veil_mirage"),veil=m("veil_awakening")},
        perks=Perks,ranged=Ranged,map_id="watch_room",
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
    for i=3,6 do place(i,9+i,-8) end
    -- Strike setup: Mafia (2) at (-3,5) facing -z, victim (1) 2m ahead.
    place(2,-3,5,0); place(1,-3,3)
    return g,place
end
local function body_of(g,id)
    for _,b in pairs(g.bodies.bodies) do if b.victim_id==id then return b end end
end

-- A wounded human crawls at a fraction of walking speed and can't use objects.
local g,place=match({"Town","Mafia","Town","Town","Town","Town"},{[1]={Town="calm_mind"},[3]={Town="calm_mind"}})
assert(M.intent(g,2,{action="strike",target=1}) and g.night.downed==1)
place(2,15,-8) -- the attacker leaves
place(3,-6.1,-1)
local function walk(id,seconds)
    local from={x=g.positions[id].x,z=g.positions[id].z}
    local t=0
    while t<seconds-1e-9 do
        assert(M.intent(g,id,{action="move",forward=1,strafe=0,yaw=math.pi}))
        M.tick(g,.05); t=t+.05
    end
    local p=g.positions[id]
    return math.sqrt((p.x-from.x)^2+(p.z-from.z)^2)
end
local crawled,walked=walk(1,1.0),walk(3,1.0)
assert(crawled>0,"wounded guests can crawl")
assert(math.abs(crawled/walked-M.CRAWL_SPEED)<.05,("crawl ratio %.2f"):format(crawled/walked))
assert(Lan.project(M.snapshot(g),1).move_speed==M.CRAWL_SPEED,"clients predict the crawl speed")
assert(not M.intent(g,1,{action="world_use",target=1}) and not M.intent(g,1,{action="banana"}))
assert(not M.intent(g,1,{action="move",forward=1,strafe=0,yaw=0,lamp=true,pitch=0}) or not g.lamps[1],"no flashlight while wounded")
-- The body lies where the crawl ended (after the last input's 0.45s TTL).
M.tick(g,M.INPUT_TTL+.05)
local at={x=g.positions[1].x,z=g.positions[1].z}
M.tick(g,10)
local body=body_of(g,1)
assert(body and math.abs(body.x-at.x)<1e-6 and math.abs(body.z-at.z)<1e-6 and body.cause=="Mafia attack")

-- Cold Blood: the strike kills outright, nothing to revive, and no blackout.
g,place=match({"Town","Mafia","Town","Doctor","Town","Town"},{[1]={Town="steady_pulse"},[2]={Mafia="cold_blood"}})
assert(not M.intent(g,2,{action="activate"}),"Cold Blood gives up the blackout")
assert(M.intent(g,2,{action="strike",target=1}))
assert(g.round.players[1].alive==false and g.night.downed==nil,"no wounded window, even against Steady Pulse")
assert(body_of(g,1).cause=="Mafia attack")
place(4,-3,2.5,math.pi)
assert(not M.intent(g,4,{action="revive",target=1}))

-- Cold Blood shot records the gunshot.
g,place=match({"Town","Mafia","Town","Town","Town","Town"},{[2]={Mafia="cold_blood"}})
place(1,-3,-3)
assert(M.intent(g,2,{action="aim",target=1}))
for _=1,32 do
    g.positions[1]={x=-3,z=-3,yaw=0}; g.positions[2]={x=-3,z=5,yaw=0}
    M.tick(g,.05)
end
assert(g.round.players[1].alive==false and body_of(g,1).cause=="Gunshot")

print("Wounded crawl, bleed-out body position and Cold Blood strikes/shots passed")
