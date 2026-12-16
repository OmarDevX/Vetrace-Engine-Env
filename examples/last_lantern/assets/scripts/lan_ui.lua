local LanUI = {}
local Timers = Modules.require("vetrace/timers.lua")
local DEG = 180 / math.pi
local function dir(plus, minus)
    return (Input.key_down(plus) and 1 or 0) - (Input.key_down(minus) and 1 or 0)
end

function LanUI.settings(self, with_buttons)
    local fewer=Input.key_pressed("Minus") or (with_buttons and UI.button(self.seats[1]).clicked)
    local more=Input.key_pressed("Equal") or (with_buttons and UI.button(self.seats[2]).clicked)
    local delta=(more and 1 or 0)-(fewer and 1 or 0)
    self.room_size=math.max(6,math.min(self.rules.MAX_SEATS,(self.room_size or 6)+delta))
    if Input.key_pressed("K") or (with_buttons and UI.button(self.seats[3]).clicked) then
        self.trial_mode=self.trial_mode==false
    end
end

function LanUI.address(self, mode)
    self.join = {mode = mode, address = "", problem = nil}
    self.hud.address(self, self.join.mode, "", nil)
end

local function open(self, form)
    local protocol = Modules.require("assets/scripts/lan_session.lua")
    local match = Modules.require("assets/scripts/lan_match.lua")
    local lan = { mode = form.mode, time = 0,
        publish_every = Timers.interval(.1, 0), move_every = Timers.interval(1/30, 0),
        refresh_every = Timers.interval(.1, 0), loadout_every = Timers.interval(2, 0),
        client_pitch = 0, paused = false, net_error = nil, match = match, protocol = protocol,
        practice = form.practice }
    lan.motion_api=Modules.require("assets/scripts/lan_motion.lua")
    lan.motion=lan.motion_api.new()
    lan.map_field=self.object_field.wrap(self.field,self.world_objects,function() return lan.world_rows end)
    local max_seats=self.rules.MAX_SEATS
    if lan.mode == "host" then
        max_seats=self.room_size or 6
        local spawn={table.unpack(self.spawn_points,1,max_seats)}
        lan.game = match.new({
            field=self.field,rules=self.rules,encounter=self.encounter,spawn_points=spawn,trial_mode=self.trial_mode~=false,
            names={[1]=form.practice and "You" or "Host"},variant="full",reference=true,
            meeting=self.meeting,realm=self.realm,vision=self.vision,trails=self.trails,map_id=self.map_id,
            specials=self.specials,special_mods=self.special_mods,practice=form.practice,forced_role=form.role,
            flow=self.flow,bodies=self.bodies,forensics=self.forensics,perks=self.perks,ranged=self.ranged,modifier_rules=self.modifiers,modifier_set=self.modifier_set,
            world=self.world_objects,world_layout=self.world_layout[self.map_id],object_field=self.object_field,banana=self.banana_traps,
        })
    end
    lan.loadout=self.loadout
    if lan.game and self.loadout then lan.game.loadouts[1]=self.loadout end
    if form.practice then
        lan.link={address="offline practice",update=function() return true end,
            publish=function() return true end,close=function() return true end}
        match.start(lan.game)
        return lan
    end
    local link, err = protocol.open({
        mode = lan.mode, map_id = self.map_id, max_seats=max_seats,
        address = form.address ~= "" and form.address or nil,
        now = function() return lan.time end,
        on_join = function(id) match.set_human(lan.game, id, "Player " .. id) end,
        on_leave = function(id) match.set_human(lan.game, id, nil) end,
        on_intent = function(id, intent) match.intent(lan.game, id, intent) end,
        on_chat_page = function(id,channel,offset) return match.chat_page(lan.game,id,channel,offset) end,
        can_join = function()
            local phase = lan.game.round.phase
            return phase == "lobby" or phase == "ended"
        end,
    })
    if not link then return nil, err end
    lan.link = link
    return lan
end

function LanUI.practice(self,role)
    self.lan=assert(open(self,{mode="host",practice=true,role=role}))
    local view=self.lan.protocol.project(self.lan.match.snapshot(self.lan.game),1)
    self.hud.lan_table(self,self.lan,view,1)
end

function LanUI.address_update(self)
    local form = self.join
    if Input.key_pressed("Escape") or UI.button(self.skip).clicked then
        self.join = nil
        return false
    end
    if form.mode=="host" then LanUI.settings(self,true) end
    local typed = Input.text_input():gsub("[^%d%.:]", "")
    if typed ~= "" then form.address = (form.address .. typed):sub(1, 21); form.problem = nil end
    if Input.key_pressed("Backspace") then form.address = form.address:sub(1, -2); form.problem = nil end
    if Input.key_pressed("Enter") or UI.button(self.action).clicked then
        local lan, err = open(self, form)
        if lan then
            self.join, self.lan = nil, lan
            self.hud.lan_table(self, lan, nil, nil)
            return true
        end
        form.problem = "Couldn’t open LAN: " .. tostring(err):sub(1, 105)
    end
    self.hud.address(self, form.mode, form.address, form.problem)
    return true
end

local function send(lan, seat, action, target, extra)
    local message = extra or {}
    message.action, message.target = action, target
    if lan.mode == "host" then return lan.match.intent(lan.game, seat, message) end
    local ok, why = lan.link.intent(message)
    if why then lan.net_error = "Local connection error. " .. tostring(why):sub(1, 75) end
    return ok
end

local function show_models(self, view, seat, field, dt, poses)
    local joined=poses or view and view.players or {}
    for id, rig in ipairs(self.guests) do
        local shadow=field and (view.terror or 0)>=3 and id~=seat
        local actor=shadow and self.guest_models.shadow(self,id,view.terror) or rig
        if not shadow then self.guest_models.reset_shadow(self,id) end
        local guest, spawn = joined[id], self.spawn_points[id]
        if guest then
            local visible = guest.alive and not (field and id == seat)
                and (not field or guest.x ~= nil)
            local x,z=(field and guest.x) or spawn.x,(field and guest.z) or spawn.z
            if shadow and actor~=rig then rig:set_translation(x,-45,z)
            else self.guest_models.pose(self.guest_visuals,id,x,z,visible,field,field and guest.downed,dt) end
            local roll = self.effects.fall(self.fx,id,field and guest.downed,dt)
            if self.guest_visuals.rigs[id] and not shadow then roll=0 end
            actor:set_translation(x,visible and math.abs(roll)*.0016 or -30,z)
            if field and guest.yaw then
                actor:set_rotation_euler_degrees(0, -guest.yaw * DEG + (not shadow and self.guest_models.facing_offset(self.guest_visuals,id) or 0), roll)
            else
                self.guest_models.seated(self.guest_visuals,id,actor,self.spawn_rotations[id])
            end
        elseif self.guest_visuals.visible[id]~=false then
            actor:set_translation(spawn.x,-45,spawn.z)
            self.guest_visuals.visible[id]=false
        end
        if guest then self.guest_visuals.visible[id]=true end
    end
end

local function first_person(self, lan, own)
    local c, y = math.cos(lan.client_pitch), self.effects.camera_height(self.fx,own.downed)
    Camera.set_position(own.x, y, own.z)
    Camera.set_target(own.x+math.sin(lan.client_yaw)*c, y+math.sin(lan.client_pitch),
        own.z-math.cos(lan.client_yaw)*c)
end

function LanUI.shade(self, night)
    if self.baked_mall then
        -- The atlas is a lit-mall reference: reduce it at night. Keep runtime
        -- directionals for character shadows and nearby pools for navigation.
        Rendering.set("ambient_fallback_scale", night and .29 or .90)
        self.hud.component(self.room_light, "vetrace.render.directional_light").intensity = night and .16 or .76
        self.hud.component(self.lantern_light, "vetrace.render.point_light").intensity = night and 4 or 12
        for _, side in ipairs({1, -1}) do
            local fill = Scene.find_by_name("Mall facade bounce "..side)
            if fill then self.hud.component(fill, "vetrace.render.directional_light").intensity = 0 end
        end
        return
    end
    Rendering.set("ambient_fallback_scale", night and (self.map.night_ambient or .30)
        or (self.map.day_ambient or .72))
    self.hud.component(self.room_light, "vetrace.render.directional_light").intensity =
        night and self.map.night_light or self.map.day_light
    self.hud.component(self.lantern_light, "vetrace.render.point_light").intensity =
        night and self.map.night_lantern or self.map.day_lantern
end

-- Pay this player for a finished match and save it right away.
function LanUI.award(self, lan, view, seat)
    local me=view and view.players[seat]
    if not (self.progress and self.profile and me and view.role) then return end
    local amount=self.progress.match_reward(view.winner,self.rules.faction(view.role),view.role,me.alive)
    if amount<=0 then return end
    self.progress.earn(self.profile,amount)
    lan.award=amount
    self.profile.loadout=self.loadout
    self.progress.save(self.profile,Storage)
end

local function change_view(self, lan, view, seat)
    if lan.detention then
        lan.detention=nil
    end
    local phase = view and view.phase or "lobby"
    local field = phase == "roam" or phase == "night"
    lan.picked, lan.valid, lan.can_confirm = nil, {}, false
    lan.world_rows=nil
    lan.page=view and view.trial_target and math.floor((view.trial_target-1)/6) or 0
    if phase~="night" then lan.last_report,lan.report_toast=0,nil end
    if phase=="ended" and not lan.paid then
        lan.paid=true
        LanUI.award(self,lan,view,seat)
    elseif phase~="ended" then lan.paid,lan.award=nil,nil end
    -- Each night starts a fresh shot serial, so forget the last one heard.
    if phase=="night" then lan.last_gunshot=nil end
    if field and not lan.field then
        local own = view.players[seat]
        lan.client_yaw, lan.client_pitch, lan.paused = own.yaw or 0, -.05, false
        Window.set_cursor(false, true)
        Camera.set_fov_degrees(72)
        self.hud.field(self, true)
    elseif not field then
        lan.lamp_on=false
        self.flashlight.clear(self.flash_slots)
        Window.set_cursor(true, false)
        Camera.set_position(table.unpack(self.map.camera_position))
        Camera.set_target(table.unpack(self.map.camera_target))
        Camera.set_fov_degrees(self.map.camera_fov or 49)
        self.hud.lan_table(self, lan, view, seat)
        show_models(self, view, seat, false)
        self.vision.draw(self.trail_actors,nil)
        self.body_view.draw(self.evidence_markers,nil)
        self.hud.props(self,nil,nil)
        self.world_view.draw(self.world_actors,nil,0)
        self.effects.update(self.fx,0,{phase=phase})
    end
    LanUI.shade(self, phase == "night")
    lan.motion_api.reset(lan.motion)
    Timers.trigger(lan.move_every)
    lan.move_forward,lan.move_strafe=nil,nil
    lan.field, lan.phase = field, phase
end

local function local_target(self, lan, view, seat, range, own, poses)
    local coords, candidates = {}, {}
    for i, guest in ipairs(poses) do
        if i==seat then guest=own end
        local known=guest.x~=nil and guest.z~=nil
        coords[i] = { x = guest.x or own.x, z = guest.z or own.z, yaw = i == seat and lan.client_yaw or guest.yaw or 0 }
        candidates[i] = {alive = known and guest.alive and (not guest.downed or view.role=="Doctor")}
    end
    local id = lan.map_field.aim(coords, candidates, seat, range)
    if not id then return nil end
    local a, b = coords[seat], coords[id]
    local distance = math.sqrt((a.x-b.x)^2+(a.z-b.z)^2)
    if math.abs(math.tan(lan.client_pitch) * distance + .08) > .80 then return nil end
    return id
end

local function field_input(self, lan, view, seat, dt, chat_open)
    local own = view.players[seat]
    if not own or not own.x then return end
    local realm=view.realm or {}
    local hiding=view.hiding
    if view.world then lan.world_rows=view.world end
    if (hiding~=nil)~=lan.was_hiding then
        lan.motion_api.reset(lan.motion)
        if hiding then lan.lamp_on=false end
        lan.was_hiding=hiding~=nil
    end
    if realm.isolated and not lan.detention then
        lan.detention=self.detention_view.enter()
        lan.client_yaw,lan.client_pitch=lan.detention.yaw,lan.detention.pitch
    elseif not realm.isolated and lan.detention then
        lan.detention=nil
        lan.client_yaw,lan.client_pitch=own.yaw or 0,-.05
    end
    local active = not lan.paused
    if not chat_open and Input.key_pressed("Escape") then
        lan.paused = not lan.paused
        Window.set_cursor(lan.paused, not lan.paused)
        active = not lan.paused
    elseif not chat_open and lan.paused and Input.mouse_button_pressed("Left") then
        lan.paused = false
        Window.set_cursor(false, true)
        active = false
    elseif not chat_open and lan.paused and Input.key_pressed("Backspace") then return false end

    local controls = active and not chat_open
    if controls and hiding and Input.key_pressed("X") then send(lan,seat,"world_use") end
    if controls and not hiding then
        local dx, dy = Input.mouse_delta()
        dx, dy = math.max(-100, math.min(100,dx)), math.max(-100, math.min(100,dy))
        local frame = math.min(.1,dt)
        lan.client_yaw = (lan.client_yaw + dx*.0028 + dir("ArrowRight","ArrowLeft")*frame*2 + math.pi)
            % (math.pi*2) - math.pi
        lan.client_pitch = math.max(-1.12, math.min(1.12, lan.client_pitch-dy*.0028
            + dir("ArrowUp", "ArrowDown")*frame*1.4))
    end
    local night, emp = view.phase=="night",view.emp_remaining or (view.emp_active and .01 or 0)
    local emp_sighted = own.alive and (view.role=="Mafia" or view.role=="Witch")
    local blind = not realm.isolated and night and view.emp_active and not emp_sighted
    local range = (view.role == "Mafia" or view.role == "Doctor") and lan.match.RANGE or 4.2
    if view.role=="Mafia" and view.perk=="long_reach" then range=self.perks.LONG_REACH_RANGE end
    local object_press=controls and not hiding and Input.key_pressed("X")
    local banana_press=controls and not hiding and night and view.role=="Saboteur" and Input.key_pressed("R")

    local confirm = controls and (Input.key_pressed("E")
        or (view.role=="Witch" and Input.key_pressed("T"))
        or (view.role == "Mafia" and Input.mouse_button_pressed("Left")))
    local activate = controls and night and view.role == "Mafia" and Input.key_pressed("G")
    local aim_press = controls and night and view.role=="Mafia" and own.alive and not own.downed
        and not hiding and not realm.isolated and Input.key_pressed("Q")
    local forward,strafe=0,0
    if controls and not hiding then forward,strafe=dir("W","S"),dir("D","A") end
    local can_move=own.alive and not own.downed and not realm.isolated and not hiding
    local crawling=own.alive and own.downed and not realm.isolated and not hiding
    if own.downed then lan.lamp_on=false end
    local batteries_dead=false
    for _,id in ipairs(view.modifiers or {}) do if id=="dead_batteries" then batteries_dead=true end end
    if batteries_dead then lan.lamp_on=false end
    local lamp_press=can_move and controls and not view.emp_active and not batteries_dead and Input.key_pressed("F")
    if lamp_press then lan.lamp_on=not lan.lamp_on end
    local report_press=controls and Input.key_pressed("B")
    local instant=lamp_press or confirm or report_press or activate or object_press or banana_press or (controls and Input.key_pressed("T"))
    local api=lan.motion_api
    local move_due=Timers.due(lan.move_every,dt)>0
    local poses, camera=view.players,own
    local net_input={yaw=lan.client_yaw,forward=forward,strafe=strafe,
        lamp=lan.lamp_on==true,pitch=lan.client_pitch}
    if (can_move or crawling) and (lan.mode=="host" or move_due or instant
        or forward~=lan.move_forward or strafe~=lan.move_strafe) then
        if lan.mode=="join" then net_input.move_id=api.command(lan.motion,lan.time-dt) end
        send(lan,seat,"move",nil,net_input)
        if not move_due then Timers.restart(lan.move_every,api.SEND_PERIOD) end
        lan.move_forward,lan.move_strafe=forward,strafe
    end
    if lan.mode=="join" then
        api.receive(lan.motion,view,lan.time)
        poses=api.presentation(lan.motion,view,lan.time)
        camera=api.predict(lan.motion,lan.map_field,view,own,lan.time,dt,{
            yaw=lan.client_yaw,forward=forward,strafe=strafe,speed=view.move_speed or 1,
            spots=view.field and view.field.spots},can_move or crawling)
    end
    local target=not hiding and not realm.isolated and not blind and local_target(self,lan,view,seat,range,camera,poses) or nil
    if aim_press then
        if view.aim then send(lan,seat,"aim")
        else
            local far=local_target(self,lan,view,seat,self.ranged.RANGE,camera,poses)
            if far then send(lan,seat,"aim",far) end
        end
    end
    local vision=not hiding and not realm.isolated and view.vision and view.vision.on
    local object
    if can_move and not blind and view.world then
        local aimed=self.world_objects.aim(view.world,{x=camera.x,z=camera.z,yaw=lan.client_yaw},self.field)
        if aimed then
            for _,item in ipairs(view.world) do if item.id==aimed then object=item; break end end
        end
    end
    if object_press and object then send(lan,seat,"world_use",object.id) end
    if banana_press and can_move and not blind then send(lan,seat,"banana") end
    local evidence,scan_kind,scan_token
    if vision and own.alive and not own.downed then
        evidence=view.vision
        local pose={x=camera.x,z=camera.z,yaw=lan.client_yaw}
        scan_token=self.forensics.aim_view("body",evidence.bodies,pose,lan.map_field)
        if scan_token then scan_kind="body"
        else
            scan_token=self.forensics.aim_view("print",evidence.handprints,pose,lan.map_field)
            if scan_token then scan_kind="print" end
        end
    end
    local body=nil
    if view.bodies and own.alive and not own.downed and not blind and not vision and not realm.isolated and not hiding then
        body=self.bodies.aim_view(view.bodies,1,{{x=camera.x,z=camera.z,yaw=lan.client_yaw}},lan.map_field,2.3)
        if body and report_press then send(lan,seat,"report_body",body) end
    end
    if not chat_open and lan.practice and view.phase=="roam" and Input.key_pressed("Enter") then send(lan,seat,"practice_next") end
    if can_move and controls and night then
        if view.role=="Detective" and Input.key_pressed("V") then send(lan,seat,"vision") end
        if view.role=="Detective" and vision and Input.key_pressed("E") then
            if scan_kind then send(lan,seat,scan_kind=="body" and "scan_body" or "scan_print",scan_token)
            else send(lan,seat,"scan_footprint") end
        end
        if activate then send(lan, seat, "activate") end
        if not blind then
            if view.role=="Doctor" and Input.key_pressed("T") and target then send(lan,seat,"revive",target)
            elseif view.role=="Saboteur" and object and Input.key_pressed("E") then
                send(lan,seat,"world_lock",object.id)
            elseif view.role=="Janitor" and object and object.locked and Input.key_pressed("E") then
                send(lan,seat,"world_clean",object.id)
            elseif (view.role=="Janitor" or view.role=="Poisoner") and Input.key_pressed("E") then
                send(lan,seat,"hazard")
            elseif confirm and target then
                if view.role == "Mafia" then send(lan,seat,"strike",target)
                elseif view.role=="Witch" and not view.witch_hex then
                    send(lan,seat,"hex",target)
                elseif view.role=="Tracker" or view.role=="Mirage" then
                    send(lan,seat,"card",target)
                end
            end
        end
    end

    local motion = controls and can_move and (dir("W","S")~=0 or dir("D","A")~=0)
    self.effects.update(self.fx,dt,{phase=view.phase,emp=realm.isolated and 0 or emp,struck=view.strike_used,
        blocked=view.strike_blocked,downed=own.downed,move=motion,
        terror=not realm.isolated and not hiding and view.terror or nil,blind=blind or hiding~=nil})
    show_models(self,view,seat,true,dt,poses)
    self.world_view.draw(self.world_actors,view.world,dt)
    if view.slipped and not lan.was_slipped then self.sound.play("step") end
    lan.was_slipped=view.slipped==true
    self.vision.draw(self.trail_actors,vision and view.vision.prints or nil)
    self.body_view.draw(self.evidence_markers,evidence and evidence.bodies or view.bodies,evidence and evidence.handprints,evidence~=nil)
    local spectator=nil
    if not own.alive and not view.revenge and not realm.isolated and not blind then
        local candidate=lan.spectator and poses[lan.spectator]
        if not candidate or not candidate.alive or not candidate.x or (controls and (Input.key_pressed("Q") or Input.key_pressed("E"))) then
            lan.spectator=self.body_view.pick_next(view.players,lan.spectator,Input.key_pressed("Q") and -1 or 1)
            candidate=lan.spectator and poses[lan.spectator]
        end
        if candidate and candidate.x then
            spectator=candidate.name
            local yaw=candidate.yaw or 0
            Camera.set_position(candidate.x-math.sin(yaw)*1.5,2.5,candidate.z+math.cos(yaw)*1.5)
            Camera.set_target(candidate.x,1.6,candidate.z)
        end
    end
    if lan.detention then
        self.detention_view.move(lan.detention,lan.client_yaw,lan.client_pitch,
            controls and dir("W","S") or 0,controls and dir("D","A") or 0,dt)
        self.detention_view.camera(lan.detention)
    elseif not spectator then first_person(self,lan,camera) end
    self.flashlight.update(self.flash_slots,lan.map_field,view,poses,camera,seat,
        lan.client_yaw,lan.client_pitch,lan.lamp_on,realm.isolated or hiding~=nil)
    local hint = "WASD move   /   X use doors, lockers, closets   /   F flashlight   /   C chat"
    if hiding then hint=hiding.locked and "Wait for a Janitor or dawn." or "X  Leave the "..(hiding.kind or "locker").."."
    elseif realm.isolated then hint="DETENTION   /   WASD move   /   Y private chat   /   Returns you at dawn."
    elseif view.revenge then hint="Jester revenge: 1–6 picks a living guest. Tab turns the page."
    elseif lan.paused then hint = "Click to re-grab pointer   /   Backspace leaves LAN"
    elseif own.downed then hint=string.format("Wounded. A Doctor can revive you for %.0fs.   /   WASD crawl",view.revive_remaining or 0)
    elseif not own.alive then hint=spectator and ("Spectating "..spectator.."   /   Q/E switch guest")
        or "Eliminated. Waiting for visible living players."
    elseif night and view.role == "Mafia" then
        local aiming=view.aim and view.players[view.aim.target]
        if view.strike_used then hint = view.strike_blocked and "Your strike was blocked." or "Target down."
        elseif aiming then hint = string.format("Aiming at %s   %.1fs   /   Keep them in your sights   /   Q cancel",
            aiming.name,view.aim.remaining)
        elseif emp > 0 then hint = "EMP active. Aim at a nearby guest and press E or click.   /   Q aims a loud shot"
        elseif view.perk=="cold_blood" then hint = "E strikes up close. Q aims a loud shot. Cold Blood: no blackout, no survivors."
        else hint = "E strikes up close. Q aims a loud shot. G deploys one optional EMP." end
    elseif night and view.role == "Doctor" then hint = "Aim up close at a downed guest and press T to revive."
    elseif night and view.role=="Bodyguard" then
        hint="Keep your assigned guest alive. You intercept one qualifying strike."
    elseif night and view.role=="Poisoner" then hint="E plants a flask; E again detonates it for 2 charges. Move out of blast range."
    elseif night and view.role=="Saboteur" then hint="E lock an aimed door, locker or closet. Door locks feed corruption. R drops a peel."
    elseif night and view.role=="Janitor" then hint="E unlock an aimed object or clean a nearby hazard."
    elseif night and view.role=="Mirage" then hint="Aim at a guest and press E to add fear."
    elseif night and view.role=="Harbinger" then hint="During voting, Q cycles role guesses and E submits one."
    elseif night and view.role=="Witch" then
        hint=view.witch_hex and ("Hex cast on "..view.witch_hex..". Their meeting chat is silenced; they can still vote.")
            or "Aim at a nearby guest and press T or E to hex them. One hex per night."
    elseif night and view.role == "Detective" then
        local data=view.vision or {}
        local scan=data.scan
        hint=string.format("V night vision (%.1fs)  /  E scan: %d trail, %d forensic left",
            data.charge or 0,data.scans_left or 0,data.forensics and data.forensics.remaining or self.forensics.LIMIT)
        if data.corruption then hint=hint.."  /  Veil corruption "..data.corruption.."%" end
        if data.forensics and data.forensics.pending then hint="Scanning evidence. Keep aiming at the same marker."
        elseif data.windup then hint=hint..string.format("  /  Scanning trail %.1fs",data.windup)
        elseif scan_kind then hint="E  Scan "..(scan_kind=="body" and "corpse outline" or "handprint").."  /  "..hint
        elseif data.pointer then
            local arrow=data.pointer
            hint=hint..string.format("  /  %s is %s, %dm (%ds)",arrow.name,arrow.side,arrow.distance,math.ceil(arrow.remaining or 0))
        elseif scan then hint=hint.."  /  "..scan.name..": "..scan.age.."s old ("..(scan.fresh or "old").."), "..scan.direction end
    elseif night and view.role == "Tracker" then hint = "E marks a nearby guest. At dawn learn if they used a power."
    elseif night then hint = "Stay alert until dawn." end
    if view.revenge and controls then
        local pages=math.ceil(#view.players/6)
        if Input.key_pressed("Tab") then lan.page=((lan.page or 0)+1)%pages end
        for slot=1,6 do
            local id=(lan.page or 0)*6+slot
            local other=view.players[id]
            if other and other.alive and Input.key_pressed("Digit"..slot) then send(lan,seat,"revenge",id); break end
        end
    end
    local realm_line=""
    if night and realm.channel then realm_line="Y  Realm chat   /   C  all available chats" end
    if view.special and view.special.charge and view.players[view.special.charge] and realm_line=="" then
        realm_line="YOUR CHARGE: "..view.players[view.special.charge].name
    end
    if view.special and view.special.exposure and realm_line=="" then
        realm_line=string.format("VEIL EXPOSURE  %.0f%%",view.special.exposure)
    end
    local hallucination=not realm.isolated and view.special and view.special.fear
    if hallucination and hallucination.cue and hallucination.cue~=lan.last_illusion then
        lan.last_illusion=hallucination.cue
        self.sound.play("emp_off")
    end
    self.hud.props(self,view.field,hallucination,view.peels)
    if view.revenge then
        local choices={}
        for slot=1,6 do
            local id=(lan.page or 0)*6+slot
            local p=view.players[id]
            if p and p.alive then choices[#choices+1]=slot.." "..p.name end
        end
        realm_line=table.concat(choices,"  /  ")
    end
    if view.report_feedback and view.report_feedback~=(lan.last_report or 0) then
        lan.last_report,lan.report_toast=view.report_feedback,lan.time+3
    elseif not view.report_feedback then lan.last_report=0 end
    if realm_line=="" and not target and not realm.isolated and own.alive and not own.downed and not blind then
        realm_line=batteries_dead and "FLASHLIGHT DEAD (DEAD BATTERIES)" or view.emp_active and "FLASHLIGHT OFFLINE (EMP)"
            or (lan.lamp_on and "F   FLASHLIGHT ON" or "F   FLASHLIGHT")
    end
    local forensic=view.vision and view.vision.forensics and view.vision.forensics.latest
    if forensic then
        realm_line=forensic.kind=="body"
            and string.format("PRIVATE AUTOPSY  /  #%d %s  /  %s",forensic.order,forensic.victim,forensic.cause)
            or string.format("PRIVATE HANDPRINT  /  %s  /  %ds old",forensic.visitor,forensic.age)
    end
    if object and not forensic and not hiding then
        local label=object.kind or "door"
        if object.locked then
            realm_line="Locked "..label..(night and view.role=="Janitor" and "   /   E unlock" or "")
        else
            local use=object.kind~="door" and "Hide in "..object.kind or (object.open and "Close door" or "Open door")
            realm_line="X  "..use..(night and view.role=="Saboteur" and "   /   E lock" or "")
        end
    end
    if view.world_notice and (not object or hiding) then realm_line=view.world_notice end
    if view.slipped then realm_line="SLIPPED  /  Movement slowed" end
    if view.gunshot then
        if view.gunshot.serial~=lan.last_gunshot then
            lan.last_gunshot=view.gunshot.serial
            self.sound.play("gunshot")
        end
        if not hiding then realm_line="GUNSHOT  /  "..(view.gunshot.area and ("near "..view.gunshot.area) or "somewhere close") end
    end
    local report_text=(lan.report_toast or 0)>lan.time and "REPORT FILED. It will be announced at dawn."
        or (body and "B  REPORT BODY" or nil)
    self.stage = view.phase=="roam" and "lan_roam" or "lan_night"
    self.hud.update_field(self,view.remaining,realm.isolated and 0 or emp,blind or view.revenge or hiding~=nil,hint,
        report_text or (realm_line~="" and realm_line or (target and view.players[target].name or "")),
        view.role,self.fx,hiding and (hiding.locked and "LOCKED INSIDE" or "HIDING IN LOCKER")
            or (view.revenge and "JESTER REVENGE" or nil),vision,view.show_night_clock)
    if view.terror and view.terror>=3 and not blind and not hiding and not view.revenge then
        self.hud.terror(self,view.terror,lan.time)
    end
    self.hud.lan_clock(self,view)
    return true
end

function LanUI.update(self, dt)
    local lan = self.lan
    if not lan then return false end
    dt = math.max(0,dt or 0)
    lan.time = lan.time + dt
    local ok, problem = lan.link.update()
    if not ok then lan.net_error = tostring(problem) end
    local view, seat
    if lan.mode == "host" then
        lan.match.tick(lan.game,dt)
        local snap = lan.match.snapshot(lan.game)
        snap.motion_time=lan.time
        local period = (snap.phase=="roam" or snap.phase=="night") and lan.motion_api.SNAPSHOT_PERIOD or .10
        lan.publish_every.period=period
        if snap.phase~=lan.phase then Timers.trigger(lan.publish_every) end
        if Timers.due(lan.publish_every,dt)>0 then lan.link.publish(snap) end
        seat, view = 1, lan.protocol.project(snap,1)
    else
        view, seat = lan.link.view()
        local wrong_map = lan.link.map_problem()
        lan.map_problem = wrong_map and (self.maps[wrong_map] and self.maps[wrong_map].label or wrong_map) or nil
    end
    local phase = view and view.phase or "lobby"
    if lan.mode=="join" and view and lan.loadout and (phase=="lobby" or phase=="ended") then
        -- Datagrams can drop; repeat until the round deals roles.
        if Timers.due(lan.loadout_every,dt)>0 then send(lan,seat,"loadout",nil,{loadout=lan.loadout}) end
    end
    local changed=phase~=lan.phase or (view~=nil)~=lan.had_view
    if changed then change_view(self,lan,view,seat) end
    lan.had_view=view~=nil
    local chat=self.chat_panel.update(self.chat_widgets,lan,view,seat,send,changed)
    if lan.field and view then
        if field_input(self,lan,view,seat,dt,chat) then return true end
    elseif chat then
        self.hud.lan_table(self,lan,view,seat)
        return true
    else
        local exit=Input.key_pressed("Escape")
        local secondary=UI.button(self.skip).clicked
        if not exit then
            if Timers.due(lan.refresh_every,dt)>0 then self.hud.lan_table(self,lan,view,seat) end
            local pages=view and math.max(1,math.ceil(#view.players/6)) or 1
            if pages>1 and (Input.key_pressed("Tab") or Input.key_pressed("A") or Input.key_pressed("D")) then
                lan.page=((lan.page or 0)+(Input.key_pressed("A") and -1 or 1))%pages
                self.hud.lan_table(self,lan,view,seat)
                return true
            end
            for i, actor in ipairs(self.seats) do
                local id=(lan.page or 0)*6+i
                if lan.valid[id] and (Input.key_pressed("Digit"..i) or UI.button(actor).clicked) then
                    lan.picked = id
                    self.hud.lan_table(self,lan,view,seat)
                    return true
                end
            end
            if (phase=="vote" or phase=="discussion") and view.role=="Harbinger" and Input.key_pressed("Q") then
                lan.guess=((lan.guess or 1)%#self.rules.reference_roster)+1
                self.hud.lan_table(self,lan,view,seat)
            end
            if (phase=="vote" or phase=="discussion") and lan.picked and Input.key_pressed("E") then
                if view.role=="Harbinger" then
                    send(lan,seat,"guess",lan.picked,{role=self.rules.reference_roster[lan.guess or 1]})
                else send(lan,seat,"meeting",lan.picked) end
            end
            if phase=="trial" then
                if lan.can_confirm then
                    if Input.key_pressed("Y") or Input.key_pressed("Enter") or UI.button(self.action).clicked then
                        send(lan,seat,"convict")
                    elseif secondary or Input.key_pressed("N") then send(lan,seat,"acquit") end
                end
            elseif phase=="judgement" and view and view.judgement and Input.key_pressed("Space") then
                send(lan,seat,"judge",0)
            elseif phase=="vote" and view and view.skip_allowed and (secondary or Input.key_pressed("Space"))
                and not (view.trial_mode and (view.my_vote or view.my_skip)) then
                send(lan,seat,"skip_vote")
            elseif (Input.key_pressed("Enter") or UI.button(self.action).clicked) then
                if lan.can_confirm and (phase=="reveal" or phase=="lobby" or phase=="ended") then send(lan,seat,"ready")
                elseif lan.can_confirm and phase=="vote" then send(lan,seat,"vote",lan.picked)
                elseif lan.can_confirm and phase=="judgement" then send(lan,seat,"judge",lan.picked)
                elseif lan.practice and (phase=="dawn" or phase=="discussion" or (phase=="vote" and view.trial_mode)) then
                    send(lan,seat,"practice_next")
                end
            elseif secondary then exit=true end
            if not exit then return true end
        end
    end
    lan.link.close()
    self.lan = nil
    return false
end

return LanUI
