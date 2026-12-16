local function load(n) return dofile("assets/scripts/"..n..".lua") end
local F,B,Field=load("forensics"),load("body_reports"),load("field")
local s, bodies=F.new(),B.new()
local players={{role="Detective",alive=true},{name="Visitor",alive=true},{name="Victim",alive=false}}
local pos={{x=3,z=0,yaw=0},{x=3,z=-1},{x=3,z=-2}}
local ctx={phase="night",day=1,now=10,players=players,positions=pos,field=Field,
    bodies=bodies,vision={true}}
assert(not F.touch(s,1,8,players,2,pos[2],"footstep"))
local print_id=assert(F.touch(s,1,8,players,2,pos[2],"object"))
local body_id=assert(B.record(bodies,1,3,players,pos[3],"Strike"))
local visible=F.markers(s,1,10)
assert(#visible==1 and visible[1].id==print_id and visible[1].visitor==nil and visible[1].at==nil)
assert(not F.begin(s,ctx,2,"print",print_id))
pos[1].yaw=math.pi
assert(not F.begin(s,ctx,1,"print",print_id))
pos[1].yaw=0
assert(F.aim_view("print",visible,pos[1],Field)==print_id)
assert(F.begin(s,ctx,1,"print",print_id) and F.private_view(s,1,1).pending)
ctx.now=10.8
F.tick(s,ctx)
assert(F.private_view(s,1,1).pending and F.private_view(s,1,1).latest==nil)
pos[1].yaw=math.pi
F.tick(s,ctx)
assert(not F.private_view(s,1,1).pending and F.private_view(s,1,1).remaining==3)
pos[1].yaw=0
assert(F.begin(s,ctx,1,"print",print_id))
ctx.vision[1]=false
F.tick(s,ctx)
assert(not F.private_view(s,1,1).pending)
ctx.vision[1]=true
assert(F.begin(s,ctx,1,"print",print_id))
ctx.now=12.5
F.tick(s,ctx)
local forensic=F.private_view(s,1,1)
assert(forensic.latest.visitor=="Visitor" and forensic.latest.age==4 and forensic.remaining==2)
forensic.latest.visitor="corrupted projection"
assert(F.private_view(s,1,1).latest.visitor=="Visitor")
assert(not F.private_view(s,1,2) and not F.begin(s,ctx,1,"print",print_id))
assert(F.begin(s,ctx,1,"body",body_id))
ctx.now=14
F.tick(s,ctx)
local clue=F.private_view(s,1,1).latest
assert(clue.victim=="Victim" and clue.cause=="Strike" and clue.order==body_id)
assert(B.dawn(bodies,1).missing==1 and not B.public_field(bodies,1)[1].victim)
local expired=assert(F.touch(s,1,14,players,2,pos[2],"ability"))
ctx.now=60
assert(#F.markers(s,1,60)==0 and not F.begin(s,ctx,1,"print",expired))
local final=assert(F.touch(s,1,60,players,2,pos[2],"ability"))
assert(F.begin(s,ctx,1,"print",final))
ctx.now=62
F.tick(s,ctx)
assert(F.private_view(s,1,1).remaining==0)
assert(not F.begin(s,ctx,1,"print",assert(F.touch(s,1,62,players,2,pos[2],"object"))))
ctx.day=2
F.tick(s,ctx)
assert(not F.private_view(s,2,1) and #F.markers(s,2,62)==0)
print("Detective body and handprint forensics privacy, windup, expiry, and limits passed")
