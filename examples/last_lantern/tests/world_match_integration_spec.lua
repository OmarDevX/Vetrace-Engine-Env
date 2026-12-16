dofile("tests/modules.lua")
local function m(name) return dofile("assets/scripts/"..name..".lua") end
local Field,World,Layout= m("field"),m("world_objects"),m("world_layout")
local Maps=m("maps")
-- Specs have no Json API; the checked-in layouts are plain JSON with
-- identifier keys, so they read as Lua tables after a rewrite.
local function layout(map)
    local path=Maps[map] and Maps[map].layout
    if not path then return nil end
    local file=assert(io.open(path,"r"))
    local json=file:read("*a"); file:close()
    return assert(load("return "..json:gsub('"([%a_][%w_]*)"%s*:',"%1="):gsub("%[","{"):gsub("%]","}")))()
end
for map,objects in pairs(Layout) do
    local base=Field.for_map(map,layout(map))
    local state=World.new(objects)
    local field=m("object_field").wrap(base,World,function() return World.snapshot(state) end)
    for _,o in ipairs(objects) do
        local a={x=o.x+math.sin(o.yaw)*1.25,z=o.z-math.cos(o.yaw)*1.25,yaw=o.yaw+math.pi}
        assert(base.walkable(a.x,a.z) and World.aim(World.snapshot(state),a,base)==o.id,map..": object "..o.id.." unreachable")
        if o.kind=="door" then
            local b={x=o.x-math.sin(o.yaw)*1.25,z=o.z+math.cos(o.yaw)*1.25}
            assert(base.walkable(b.x,b.z) and not field.reachable({a,b},1,2,3))
            assert(World.interact(state,"use",1,{{alive=true}},{a},base,o.id,{phase="roam"}))
            assert(field.reachable({a,b},1,2,3),map..": open door did not free the path")
        end
    end
end

local M,L=m("lan_match"),m("lan_session")
local g=M.new({world=World,world_layout=Layout.watch_room,object_field=m("object_field"),
    banana=m("banana_traps"),forensics=m("forensics"),field=Field,rules=m("round"),encounter=m("encounter"),
    flow=m("flow_rules"),bodies=m("body_reports"),trails=m("trails"),vision=m("vision"),specials=m("specials"),
    special_mods={field=m("veil_field"),extra=m("extra_roles"),mirage=m("veil_mirage"),veil=m("veil_awakening")},
    map_id="watch_room",spawn_points={{-6.1,4.8},{4,-7},{6,6},{-3,5},{3,-6},{-3,-7}},
    reference=true,variant="full",names={"Hider","Saboteur","Janitor","Detective","Mafia","Town"}})
assert(M.start(g))
for i,r in ipairs({"Town","Saboteur","Janitor","Detective","Mafia","Town"}) do g.round.players[i].role=r end
g.special=g.special_api.new(g.special_mods,g.map_id,g.round.players,g.rng,g.rules.reference_roster)
M.tick(g,15)
local function intent(i,action,target)
    return M.intent(g,i,{action=action,target=target})
end
local function place(i,x,z,yaw) g.positions[i]={x=x,z=z,yaw=yaw or 0} end
local function view(i) return L.project(M.snapshot(g),i) end
place(1,-6.1,4.8,-math.pi/2)
assert(intent(1,"world_use",3))
assert(view(1).hiding.id==3 and view(1).players[2].x==nil)
assert(view(2).players[1].x==nil and not view(2).hiding and not view(2).world[3].occupant)
assert(not M.intent(g,1,{action="move",forward=1,strafe=0,yaw=0}))
place(2,-6.15,4.8,-math.pi/2)
assert(intent(2,"world_lock",3))
assert(view(1).hiding.locked and view(2).world[3].locked and g.round.corruption==0,
    "lockers trap their occupant but add no corruption")
M.tick(g,.3)
assert(not intent(1,"world_use") and view(1).world_notice=="Locked from outside")
place(5,-5.2,4.8,-math.pi/2)
assert(not intent(5,"strike",1))
place(3,-6.2,4.8,-math.pi/2)
assert(intent(3,"world_clean",3))
assert(g.round.corruption==0 and view(1).hiding.locked==false)
M.tick(g,.3)
assert(intent(1,"world_use") and not view(1).hiding and view(2).players[1].x)
assert(intent(4,"vision"))
place(4,-6.35,4.8,-math.pi/2)
local print_view=view(4).vision.handprints
assert(#print_view>=2 and not print_view[1].visitor)
assert(not view(2).vision)
assert(intent(4,"scan_print",print_view[1].id))
M.tick(g,1.4)
assert(view(4).vision.forensics.latest.visitor=="Hider")
-- Door locks feed corruption; the Janitor's unlock takes it back.
M.tick(g,1.2)
place(2,-7.03,-5.47,math.pi)
assert(intent(2,"world_lock",1) and g.round.corruption==2)
place(3,-7.03,-5.47,math.pi)
assert(intent(3,"world_clean",1) and g.round.corruption==0 and g.sabotage.total==0)
M.tick(g,3.1)
assert(intent(2,"world_lock",1) and g.round.corruption==0,"a door only pays on its first lock each night")

place(1,-3,5)
place(2,-3,5.3)
place(3,-1,5.3)
assert(intent(2,"banana") and #view(5).peels==1 and not view(5).peels[1].owner)
M.tick(g,.11)
assert(view(1).slipped and view(1).move_speed<1 and #view(5).peels==0)
assert(not intent(1,"banana"))
assert(intent(5,"activate") and not view(1).world and not view(1).peels and view(5).world)
print("Physical doors on three maps; hidden occupancy, trapping, door-only corruption, cleaning, private prints and peel slow passed")
