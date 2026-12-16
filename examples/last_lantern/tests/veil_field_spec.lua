local V=dofile("assets/scripts/veil_field.lua")
local s=V.new("signal_yard")
local ps={{alive=true,role="Saboteur"},{alive=true,role="Janitor"},
    {alive=true,role="Poisoner"},{alive=true,role="Town"},{alive=true,role="Doctor"}}
local pos={{x=-7.2,z=-2.9},{x=-7.1,z=-2.9},{x=0,z=0},{x=.8,z=0},{x=0,z=0}}
assert(not V.lock(s,"vote",ps,pos,1,"generator_gate"))
assert(not V.lock(s,"night",ps,pos,1,"cargo_gate"))
assert(not V.lock(s,"night",ps,pos,2,"generator_gate"))
local ok,gain=V.lock(s,"night",ps,pos,1,"generator_gate")
assert(ok and gain==5 and V.snapshot(s).spots[1].locked)
assert(V.clean(s,"night",ps,pos,2,"spot","generator_gate"))
ok,gain=V.lock(s,"night",ps,pos,1,"generator_gate")
assert(ok and gain==0)
assert(not V.cloud(s,"night",ps,pos,1))
local cast,cid=V.cloud(s,"night",ps,pos,3)
assert(cast and cid)
V.tick(s,"night",ps,pos,.2)
assert(s.exposure[4]>0 and not s.exposure[3])
s.fear[4]=1
assert(V.doctor(s,"night",ps,pos,5,4))
assert(not s.exposure[4] and not s.fear[4])
assert(not V.clean(s,"night",ps,pos,2,"cloud",cid))
local hits=0
for _=1,20 do
    for _,id in ipairs(V.tick(s,"night",ps,pos,.25)) do if id==4 then hits=hits+1 end end
end
assert(hits==1 and s.downed[4] and not V.doctor(s,"night",ps,pos,5,4))
pos[2]={x=0,z=0}
assert(V.clean(s,"night",ps,pos,2,"cloud",cid))
assert(V.cloud(s,"night",ps,pos,3))
assert(not V.cloud(s,"night",ps,pos,3))
for _=1,33 do V.tick(s,"night",ps,pos,.25) end
assert(#V.snapshot(s).clouds==0)
V.reset_night(s)
assert(not V.snapshot(s).spots[1].locked and not s.downed[4])
ok,gain=V.lock(s,"night",ps,pos,1,"generator_gate")
assert(ok and gain==5)
assert(#V.snapshot(V.new("watch_room")).spots==3)
print("Veil field map objects, caps, cleansing, and downed events passed")

do
    local hotel = V.new("midnight_mall", true)
    local view = V.snapshot(hotel)
    assert(#view.spots == 4)
    local ids = { west_entry=true, escalator_gate=true, central_gallery=true, east_anchor=true }
    for _,spot in ipairs(view.spots) do assert(ids[spot.id] and not spot.locked) end
    local spot = view.spots[1]
    local p = {{role="Saboteur",alive=true},{role="Janitor",alive=true}}
    local loc = {{x=spot.x,z=spot.z},{x=spot.x,z=spot.z}}
    assert(V.lock(hotel,"night",p,loc,1,spot.id,0))
    assert(V.clean(hotel,"night",p,loc,2,"spot",spot.id))
end
