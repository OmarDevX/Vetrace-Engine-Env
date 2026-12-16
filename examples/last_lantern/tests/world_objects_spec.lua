local function load(n) return dofile("assets/scripts/"..n..".lua") end
local W,Field=load("world_objects"),load("field")
local layout={{id=1,kind="door",x=4,z=-1,yaw=0},{id=2,kind="locker",x=4,z=-2.4,yaw=0}}
local world=W.new(layout)
local players={{alive=true,role="Town"},{alive=true,role="Saboteur"},{alive=true,role="Janitor"}}
local poses={{x=4,z=0,yaw=0},{x=4,z=-0.05,yaw=0},{x=4,z=0,yaw=0}}
local opts={phase="night",day=1}
local function use(kind,actor,id) return W.interact(world,kind,actor,players,poses,Field,id,opts) end
local before=W.snapshot(world)
assert(W.snapshot(world)==before and W.boxes(before)==W.boxes(before))
assert(W.aim(before,poses[1],Field)==1)
assert(not W.clear_line(before,poses[1],{x=4,z=-3}))
assert(W.clear_line(before,poses[1],layout[1],1))
local landing=W.block_move(poses[1],{x=4,z=-2,yaw=0},before)
assert(landing.z>-1 and landing.z<0)
assert(not use("lock",1,1))
opts.phase="day"
assert(not use("lock",2,1))
opts.phase="night"
opts.now=10
local ok,e=use("lock",2,1)
assert(ok and e.verb=="lock" and e.first_lock and W.snapshot(world)[1].locked)
assert(not use("use",1,1))
assert(not use("clean",1,1))
assert(use("clean",3,1))
opts.now=12.9
local blocked,why=use("lock",2,1)
assert(not blocked and why=="cooldown")
opts.now=13
ok,e=use("lock",2,1)
assert(ok and not e.first_lock)
assert(use("clean",3,1))
opts.day=2
ok,e=use("lock",2,1)
assert(ok and e.first_lock)
assert(use("clean",3,1))
assert(use("use",1,1))
assert(before[1].open==false and W.snapshot(world)[1].open)
assert(W.clear_line(W.snapshot(world),poses[1],{x=4,z=-2}))
assert(not W.clear_line(W.snapshot(world),{x=5.3,z=0},{x=5.3,z=-2}))
assert(W.block_move(poses[1],{x=4,z=-1.6},W.snapshot(world)).z==-1.6)
poses[2].z=-1.05
assert(not use("use",1,1))
assert(not use("lock",2,1))
poses[1].z,poses[2].z,poses[3].z=-1.5,-1.5,-1.5
local rows=W.snapshot(world)
assert(use("use",1,2))
assert(W.snapshot(world)==rows and W.private(world,2)==nil and W.hiding(world,1).id==2)
assert(W.private(world,1).id==2 and not rows[2].occupant and not rows[2].open)
assert(not use("use",3,2))
opts.now=16
assert(use("lock",2,2))
local escaped,reason=use("use",1,nil)
assert(not escaped and reason=="locked" and W.private(world,1).locked and not W.private(world,2))
assert(W.snapshot(world)[2].locked and not W.snapshot(world)[2].occupant)
assert(use("clean",3,2) and not W.private(world,1).locked)
opts.blinded=true
assert(not use("use",3,2))
assert(use("use",1,nil) and W.private(world,1)==nil and not W.release(world,1))
opts.blinded=false
assert(use("use",3,2))
opts.now=19
assert(use("lock",2,2) and W.release(world,3) and W.private(world,3)==nil)
assert(use("clean",1,2)==false)
assert(use("clean",3,2))
poses[1].yaw=math.pi
assert(not use("use",1,2))
poses[1]={x=4,z=-5,yaw=math.pi}
assert(not use("use",1,2))
-- A ninety-degree unit spans world Z; high-speed motion and rays both hit.
local spun=W.snapshot(W.new({{id=1,kind="door",x=4,z=0,yaw=math.pi/2}}))
assert(not W.clear_line(spun,{x=3,z=0.4},{x=5,z=0.4}))
assert(W.block_move({x=3,z=0.4},{x=5,z=0.4},spun).x<4)
print("Doors and lockers: role checks, aim, collision, private occupancy and lock credit passed")
