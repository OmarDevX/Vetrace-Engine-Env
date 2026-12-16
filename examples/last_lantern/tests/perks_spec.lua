dofile("tests/modules.lua")
local function m(name) return dofile("assets/scripts/"..name..".lua") end
local Perks=m("perks")

-- Catalog and loadout rules.
assert(#Perks.choices("Town")==3 and #Perks.choices("Mafia")==5 and #Perks.choices("Veil")==3)
assert(#Perks.choices("Neutral")==0)
local loadout=Perks.default_loadout()
assert(loadout.Town=="steady_pulse" and loadout.Mafia=="long_reach" and loadout.Veil=="clean_gloves")
local stepped=Perks.cycle(loadout,"Town",1)
assert(stepped.Town=="sure_footing" and loadout.Town=="steady_pulse","cycle returns a copy")
assert(Perks.cycle(Perks.cycle(stepped,"Town",1),"Town",1).Town=="steady_pulse","cycle wraps")
assert(Perks.valid_loadout({Town="calm_mind",Veil="deep_rot"}).Veil=="deep_rot")
assert(not Perks.valid_loadout({Town="long_reach"}),"a perk outside its faction is rejected")
assert(not Perks.valid_loadout({Mafia="nope"}) and not Perks.valid_loadout("x"))
assert(Perks.resolve({Mafia="overcharge"},"Mafia")=="overcharge")
assert(Perks.resolve({},"Veil")=="clean_gloves","humans without a loadout get the default")
assert(Perks.resolve({Town="x"},"Neutral")==nil)
local rolls={}
for i=1,3 do rolls[Perks.resolve(nil,"Town",function() return i end)]=true end
assert(rolls.steady_pulse and rolls.sure_footing and rolls.calm_mind,"bots draw from the whole faction list")
for i=1,5 do assert(Perks.resolve(nil,"Mafia",function(n) return math.min(i,n) end)~="cold_blood","bots never draw Cold Blood") end

-- Wire format: the client accepts only well-formed loadouts.
local Lan=m("lan_session")
local client
local host=Lan.host({now=function() return 0 end,max_seats=2,
    send=function(_,p) client.receive("host",p) end})
client=Lan.join({host="host",now=function() return 0 end,max_seats=2,attempt=7,
    send=function(_,p) host.receive("peer",p) end})
client.poll()
assert(client.seat==2)
assert(client.intent({action="loadout",loadout={Town="calm_mind",Mafia="overcharge"}}))
assert(not client.intent({action="loadout",loadout={Town="Calm Mind!"}}))
assert(not client.intent({action="loadout",loadout="steady_pulse"}))

-- Match effects.
local Field,World,Layout=m("field"),m("world_objects"),m("world_layout")
local M=m("lan_match")
local function match(roles,loadouts)
    local g=M.new({world=World,world_layout=Layout.watch_room,object_field=m("object_field"),
        banana=m("banana_traps"),forensics=m("forensics"),field=Field,rules=m("round"),encounter=m("encounter"),
        flow=m("flow_rules"),bodies=m("body_reports"),trails=m("trails"),vision=m("vision"),specials=m("specials"),
        special_mods={field=m("veil_field"),extra=m("extra_roles"),mirage=m("veil_mirage"),veil=m("veil_awakening")},
        perks=Perks,map_id="watch_room",spawn_points={{-6.1,4.8},{4,-7},{6,6},{-3,5},{3,-6},{-3,-7}},
        reference=true,variant="full",names={"A","B","C","D","E","F"}})
    for id,l in pairs(loadouts or {}) do assert(M.intent(g,id,{action="loadout",loadout=l})) end
    assert(M.start(g))
    assert(not M.intent(g,1,{action="loadout",loadout={Town="calm_mind"}}),"loadouts lock once roles are dealt")
    for i,r in ipairs(roles) do
        local p=g.round.players[i]
        p.role=r
        p.perk=Perks.resolve(g.loadouts[i] or {},g.rules.faction(r),g.rng)
    end
    g.special=g.special_api.new(g.special_mods,g.map_id,g.round.players,g.rng,g.rules.reference_roster)
    return g
end
local function place(g,i,x,z,yaw) g.positions[i]={x=x,z=z,yaw=yaw or 0} end
local function view(g,i) return Lan.project(M.snapshot(g),i) end
local function to_night(g) M.tick(g,15); assert(g.round.phase=="night",g.round.phase) end

-- Dealing and privacy.
local g=match({"Town","Mafia","Saboteur","Jester","Town","Town"},{[1]={Town="calm_mind"},[2]={Mafia="overcharge"}})
assert(g.round.players[1].perk=="calm_mind" and g.round.players[2].perk=="overcharge")
assert(g.round.players[3].perk=="clean_gloves" and g.round.players[4].perk==nil)
assert(view(g,1).perk=="calm_mind" and view(g,2).perk=="overcharge" and view(g,4).perk==nil)
for _,p in ipairs(view(g,1).players) do assert(p.perk==nil,"other guests' perks never reach a client") end

-- Overcharge stretches the team blackout; the default does not.
to_night(g)
assert(M.intent(g,2,{action="activate"}) and math.abs(g.night.emp_remaining-Perks.OVERCHARGE_EMP)<1e-6)
local plain=match({"Town","Mafia","Town","Town","Town","Town"},{[2]={Mafia="clean_gloves"}})
to_night(plain)
assert(M.intent(plain,2,{action="activate"}) and plain.night.emp_remaining==8)

-- Long Reach: 2.7m is out of reach by default and inside with the perk.
local function strike_at(perk,distance)
    local s=match({"Town","Mafia","Town","Town","Town","Town"},{[2]={Mafia=perk},[1]={Town="steady_pulse"}})
    to_night(s)
    for i=3,6 do place(s,i,20+i*3,20) end
    place(s,1,-3,5-(distance or 2.7)); place(s,2,-3,5,0) -- yaw 0 faces -z
    assert(M.intent(s,2,{action="activate"}))
    return M.intent(s,2,{action="strike",target=1}),s
end
assert(strike_at("overcharge",2.0),"default reach still strikes up close")
assert(not strike_at("overcharge"))
local ok,s=strike_at("long_reach")
assert(ok and s.night.downed==1)
-- Steady Pulse: the downed guest's revive window is longer.
assert(math.abs(s.night.revive_remaining-Perks.STEADY_PULSE_REVIVE)<1e-6)

-- Sure Footing: a peel doesn't slow its holder.
local function peel(perk)
    local p=match({"Town","Saboteur","Town","Town","Town","Town"},{[1]={Town=perk}})
    to_night(p)
    place(p,1,-3,5); place(p,2,-3,5.3)
    for i=3,6 do place(p,i,20+i*3,20) end
    assert(M.intent(p,2,{action="banana"}))
    M.tick(p,.11)
    return view(p,1).move_speed
end
assert(peel("calm_mind")<1 and peel("sure_footing")==1)

-- Deep Rot and Clean Gloves on a first lock.
local function lock(perk)
    local w=match({"Town","Saboteur","Town","Town","Town","Town"},{[2]={Veil=perk}})
    to_night(w)
    place(w,2,-7.03,-5.47,math.pi)
    for i=3,6 do place(w,i,20+i*3,20) end
    assert(M.intent(w,2,{action="world_lock",target=1}))
    return w.round.corruption,#m("forensics").markers(w.forensics,w.round.day,w.time+1)
end
local corruption,prints=lock("deep_rot")
assert(corruption==2*m("sabotage").DEEP_ROT_SCALE and prints==1)
corruption,prints=lock("clean_gloves")
assert(corruption==2 and prints==0,"Clean Gloves leaves no handprint")

-- Soft Soles: walking leaves no footprints.
local function walk(perk)
    local w=match({"Detective","Saboteur","Town","Town","Town","Town"},{[2]={Veil=perk}})
    to_night(w)
    for step=0,8 do place(w,2,-3,5-step*.3); M.tick(w,.05) end
    local owned=0
    for _,pr in ipairs(w.trail_state.prints) do if pr.owner==2 then owned=owned+1 end end
    return owned
end
assert(walk("deep_rot")>0 and walk("soft_soles")==0)

-- Calm Mind halves Mirage fear.
local Veil=m("veil_mirage")
local function fear(perk)
    local state=Veil.new(true)
    local players={{alive=true,role="Mirage"},{alive=true,role="Town",perk=perk}}
    assert(Veil.cast(state,1,2,players,{{x=0,z=0},{x=1,z=0}},function() return 1 end))
    return state.targets[2].fear
end
assert(fear(nil)==25 and fear("calm_mind")==12.5)

print("Perk catalog, loadout wire format, private dealing and eight perk effects passed")
