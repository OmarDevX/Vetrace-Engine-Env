dofile("tests/modules.lua")
local function load(name) return dofile("assets/scripts/"..name..".lua") end
local Match,Lan,F=load("lan_match"),load("lan_session"),load("forensics")
local Field=load("field")
local g=Match.new({field=Field,encounter=load("encounter"),rules=load("round"),forensics=F,
    bodies=load("body_reports"),flow=load("flow_rules"),vision=load("vision"),trails=load("trails"),
    meeting=load("meeting_roles"),realm=load("realm_roles"),specials=load("specials"),
    special_mods={field=load("veil_field"),extra=load("extra_roles"),mirage=load("veil_mirage"),veil=load("veil_awakening")},
    reference=true,variant="full",names={"Inspector","Mara","Ivo","Nell","Rook","Sable"},
    spawn_points={{-4.65,-7},{4,3},{-3,3},{-4.65,-5.5},{4,-3},{-3,-3}}})
assert(Match.start(g))
for id,role in ipairs({"Detective","Mafia","Town","Saboteur","Mirage","Doctor"}) do g.round.players[id].role=role end
g.special=g.special_api.new(g.special_mods,"watch_room",g.round.players,g.rng,g.rules.reference_roster)
Match.tick(g,15)
assert(g.round.phase=="night")
g.positions[1].yaw=math.pi
assert(Match.intent(g,4,{action="hazard"}))
assert(Match.intent(g,1,{action="vision"}))
local inspector=Lan.project(Match.snapshot(g),1)
assert(#inspector.vision.handprints==1 and inspector.vision.handprints[1].visitor==nil)
assert(Match.intent(g,1,{action="scan_print",target=inspector.vision.handprints[1].id}))
assert(not Match.intent(g,1,{action="scan_footprint"}))
Match.tick(g,1.4)
inspector=Lan.project(Match.snapshot(g),1)
assert(inspector.vision.forensics.latest.visitor=="Nell")
g.round.players[3].alive=false
local corpse=g.bodies_api.record(g.bodies,1,3,g.round.players,{x=-4.65,z=-5.7},"Mafia attack","West")
assert(Match.intent(g,2,{action="activate"}))
assert(not Match.intent(g,4,{action="scan_body",target=corpse}))
assert(Match.intent(g,1,{action="scan_body",target=corpse}))
Match.tick(g,1.4)
local snap=Match.snapshot(g)
inspector=Lan.project(snap,1)
assert(inspector.emp_active and inspector.vision.forensics.latest.victim=="Ivo")
assert(inspector.vision.forensics.latest.cause=="Mafia attack" and inspector.vision.forensics.latest.order==1)
assert(not inspector.vision.bodies[1].victim and not inspector.players[2].x)
local non=Lan.project(snap,2)
assert(not non.vision and not non.bodies[1].victim)
assert(not g.bodies.bodies[corpse].reporter_id)

-- Lenses change labels, chat and visuals for the viewer, never the canonical target.
local p=g.round.players
g.night.emp_remaining=0
g.positions[5]={x=-3.5,z=4,yaw=0}
g.positions[1]={x=-3.5,z=2.2,yaw=0}
for id=2,6 do if id~=5 then g.positions[id]={x=4,z=-4+id,yaw=0} end end
for _=1,4 do
    assert(Match.intent(g,5,{action="card",target=1}))
    g.special.mods.mirage.tick(g.special.mirage,5)
end
assert(g.special_api.speed(g.special,1)<1)
g.round.phase="discussion"
g.night=nil
assert(Match.intent(g,2,{action="chat",text="Check the north gate!"}))
assert(Match.intent(g,1,{action="chat",text="That was suspicious."}))
assert(Match.intent(g,2,{action="mafia_chat",text="Private unchanged."}))
local state=Match.snapshot(g)
local mine,normal=Lan.project(state,1),Lan.project(state,2)
assert(mine.terror==4 and mine.players[1].name=="Inspector" and not normal.terror)
local alias=false
for id,q in ipairs(mine.players) do if q.name~=p[id].name then alias=true end end
assert(alias and normal.players[2].name=="Mara")
assert(mine.chat[1].text~="Check the north gate!" and mine.chat[2].text=="That was suspicious.")
assert(normal.chat[1].text=="Check the north gate!")
local page=Match.chat_page(g,1,"here",0)
assert(page.rows[1].text==mine.chat[1].text and page.epoch==mine.chat_channels.here.epoch)
assert(Match.chat_page(g,2,"mafia",0).rows[1].text=="Private unchanged.")
assert(g.special.mods.mirage.cleanse(g.special.mirage,1))
assert(Match.chat_page(g,1,"here",0).rows[1].text=="Check the north gate!")
assert(Match.chat_page(g,1,"here",0).epoch~=page.epoch)
assert(Lan.project(Match.snapshot(g),1).players[2].name=="Mara")
-- Ordinary aim is role-agnostic. In particular, doctors can target Mafia.
assert(Field.aim({{x=-3,z=3,yaw=0},{x=-3,z=2.1}},{{alive=true,role="Doctor"},{alive=true,role="Mafia"}},1,2)==2)
print("Forensic actions and EMP privacy; Mirage chat, aliases, healing and role-neutral aim integration passed")
