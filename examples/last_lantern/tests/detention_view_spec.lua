dofile("tests/modules.lua")
local C=dofile("assets/scripts/detention_view.lua")
local cell=C.enter()
local world={x=2,z=-3}
local pos,target
Camera={set_position=function(...) pos={...} end,set_target=function(...) target={...} end}
C.camera(cell)
assert(pos[1]==80 and pos[3]==1.85 and target[3]<pos[3])
for _=1,100 do C.move(cell,0,0,1,0,1) end
assert(cell.z==-2.8 and cell.x==80)
for _=1,100 do C.move(cell,0,0,0,1,.1) end
assert(cell.x==82.4)
C.camera(cell)
assert(pos[1]==82.4 and world.x==2 and world.z==-3)
assert(C.enter().x==80)
print("detention camera and movement remain safely separate from field pose")

local Match=dofile("assets/scripts/lan_match.lua")
local Protocol=dofile("assets/scripts/lan_session.lua")
local Realm=dofile("assets/scripts/realm_roles.lua")
local match=Match.new({
    field=dofile("assets/scripts/field.lua"), rules=dofile("assets/scripts/round.lua"),
    encounter=dofile("assets/scripts/encounter.lua"), realm=Realm,
    spawn_points={{0,3},{-3,3},{-3,-3},{0,-3},{3,-3},{3,3}},
    names={"A","B","C","D","E","F"},rng=function(max) return max end,
})
assert(Match.start(match))
match.round.players[2].role="Detainer"
assert(Realm.detain(match.realm,"vote",0,match.round.players,2,1))
Match.tick(match,Match.ROAM)
assert(match.round.phase=="night" and Realm.isolated(match.realm,1) and not Realm.isolated(match.realm,2))
local saved_x,saved_z=match.positions[1].x,match.positions[1].z
for _, action in ipairs({"move","activate","hazard","report_body","strike","card","chat","faction_chat"}) do
    assert(not Match.intent(match,1,{action=action,target=2,text="not public",forward=1,strafe=0,yaw=1}),action)
end
assert(Match.intent(match,1,{action="realm_chat",text="private line"}))
local snapshot=Match.snapshot(match)
local detainee=Protocol.project(snapshot,1)
local jailer=Protocol.project(snapshot,2)
local bystander=Protocol.project(snapshot,3)
assert(detainee.realm.isolated and detainee.players[2].x==nil and not detainee.bodies and not detainee.field)
assert(not jailer.realm.isolated and jailer.players[2].x~=nil and jailer.players[1].x==nil)
assert(jailer.realm.messages[1].text=="private line" and jailer.realm.messages[1].sender==nil)
assert(not bystander.realm.channel and not bystander.realm.messages)
Match.tick(match,Match.ROAM+10)
assert(match.round.phase~="night" and not Realm.isolated(match.realm,1))
assert(match.positions[1].x==saved_x and match.positions[1].z==saved_z)
assert(not Protocol.project(Match.snapshot(match),1).realm.channel)
print("host blocks field intents, scopes anonymous chat and restores the detainee at dawn")
