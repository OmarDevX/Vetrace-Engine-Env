local function load(n) return dofile("assets/scripts/"..n..".lua") end
local W,Field,S,Layout=load("world_objects"),load("field"),load("sabotage"),load("world_layout")

-- Every arena keeps two doors and two lockers and adds two walk-in closets.
for map,objects in pairs(Layout) do
    local kinds={}
    for _,o in ipairs(objects) do kinds[o.kind]=(kinds[o.kind] or 0)+1 end
    assert(kinds.door==2 and kinds.locker==2 and kinds.closet==2,map)
    assert(#W.snapshot(W.new(objects))==W.MAX,map..": every authored object is kept")
end
assert(#W.snapshot(W.new({{id=W.MAX+1,kind="closet",x=0,z=0}})) == 0)
assert(#W.snapshot(W.new({{id=1,kind="wardrobe",x=0,z=0}})) == 0)

-- A closet hides one guest, can be locked from outside and cleaned open.
local world=W.new({{id=5,kind="closet",x=4,z=-2.4,yaw=0}})
local players={{alive=true,role="Town"},{alive=true,role="Saboteur"},{alive=true,role="Janitor"},{alive=true,role="Town"}}
local poses={{x=4,z=-.9,yaw=0},{x=4,z=-.95,yaw=0},{x=4,z=-.9,yaw=0},{x=4,z=-.9,yaw=0}}
local opts={phase="night",day=1,now=5}
local function use(kind,actor) return W.interact(world,kind,actor,players,poses,Field,5,opts) end
local box=W.boxes(W.snapshot(world))[1]
assert(box.u>.5 and box.v>.4,"closets are wider and deeper than lockers")
local ok,e=use("use",1)
assert(ok and e.verb=="hide" and e.kind=="closet" and W.private(world,1).kind=="closet")
assert(not use("use",4),"one guest per closet")
ok,e=use("lock",2)
assert(ok and e.kind=="closet" and e.first_lock and W.private(world,1).locked)
local stuck,why=W.interact(world,"use",1,players,poses,Field,nil,opts)
assert(not stuck and why=="locked")
assert(use("clean",3))
ok,e=W.interact(world,"use",1,players,poses,Field,nil,opts)
assert(ok and e.verb=="exit" and not W.hiding(world,1))
print("Closets: layout, hiding, trapping and cleaning passed")

-- Door credit: fewer doors pay more, within the 0.5%..2% band.
assert(S.door_credit(2)==2 and S.door_credit(10)==1.5 and S.door_credit(15)==1)
assert(S.door_credit(40)==.5 and S.door_credit(0)==0 and S.door_credit(0/0)==0)
assert(S.door_credit(2,true)==3 and S.door_credit(40,true)==1)
local s=S.new()
local total=0
for _=1,10 do total=total+S.award(s,1,2,true) end
assert(total==S.NIGHT_CAP,"door locks stop paying at the nightly cap")
assert(S.award(s,1,2)==0)
S.refund(s,1,3)
assert(S.award(s,1,2)==2 and S.award(s,1,2)==1)
assert(S.award(s,2,2)==2,"the cap resets each night")
print("Saboteur door credit, nightly cap and refunds passed")
