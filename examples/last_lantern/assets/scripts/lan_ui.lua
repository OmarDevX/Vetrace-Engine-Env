local LanUI = {}
local DEG = 180 / math.pi
local function dir(plus, minus)
    return (Input.key_down(plus) and 1 or 0) - (Input.key_down(minus) and 1 or 0)
end

function LanUI.settings(self)
    if Input.key_pressed("L") then
        local next_size={[6]=12,[12]=20,[20]=6}
        self.room_size=next_size[self.room_size or 6]
    end
    if Input.key_pressed("K") then self.trial_mode=self.trial_mode==false end
end

function LanUI.address(self, mode)
    self.join = {mode = mode, address = "", problem = nil}
    self.hud.address(self, self.join.mode, "", nil)
end

local function open(self, form)
    local protocol = Modules.require("assets/scripts/lan_session.lua")
    local match = Modules.require("assets/scripts/lan_match.lua")
    local transport = Modules.require("assets/scripts/lan_transport.lua")
    local lan = { mode = form.mode, time = 0, publish_in = 0, move_in = 0, refresh_in = 0,
        client_pitch = 0, paused = false, net_error = nil, match = match, protocol = protocol,
        practice = form.practice }
    lan.motion_api=Modules.require("assets/scripts/lan_motion.lua")
    lan.motion=lan.motion_api.new()
    local max_seats=self.rules.MAX_SEATS
    if lan.mode == "host" then
        max_seats=self.room_size or 6
        local spawn={table.unpack(self.spawn_points,1,max_seats)}
        lan.game = match.new({
            field=self.field,rules=self.rules,encounter=self.encounter,spawn_points=spawn,trial_mode=self.trial_mode~=false,
            names={[1]=form.practice and "You" or "Host"},variant="full",reference=true,
            meeting=self.meeting,realm=self.realm,vision=self.vision,trails=self.trails,map_id=self.map_id,
            specials=self.specials,special_mods=self.special_mods,practice=form.practice,forced_role=form.role,
            flow=self.flow,bodies=self.bodies,
        })
    end
    if form.practice then
        lan.link={address="offline practice",update=function() return true end,
            publish=function() return true end,close=function() return true end}
        match.start(lan.game)
        return lan
    end
    local link, err = transport.open({
        mode = lan.mode, protocol = protocol, map_id = self.map_id, max_seats=max_seats,
        address = form.address ~= "" and form.address or nil,
        now = function() return lan.time end,
        on_join = function(id) match.set_human(lan.game, id, "Player " .. id) end,
        on_leave = function(id) match.set_human(lan.game, id, nil) end,
        on_intent = function(id, intent) match.intent(lan.game, id, intent) end,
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
    if form.mode=="host" then LanUI.settings(self) end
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
    for id, actor in ipairs(self.guests) do
        local guest, spawn = joined[id], self.spawn_points[id]
        if guest then
            local visible = guest.alive and not (field and id == seat)
                and (not field or guest.x ~= nil)
            local x,z=(field and guest.x) or spawn.x,(field and guest.z) or spawn.z
            self.guest_models.pose(self.guest_visuals,id,x,z,visible,field,field and guest.downed,dt)
            local roll = self.effects.fall(self.fx,id,field and guest.downed,dt)
            if self.guest_visuals.rigs[id] then roll=0 end
            actor:set_translation(x,visible and math.abs(roll)*.0016 or -30,z)
            if field and guest.yaw then
                actor:set_rotation_euler_degrees(0, -guest.yaw * DEG + self.guest_models.facing_offset(self.guest_visuals,id), roll)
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

local function change_view(self, lan, view, seat)
    if lan.detention then
        lan.detention,lan.realm_draft=nil,nil
    end
    local phase = view and view.phase or "lobby"
    local field = phase == "roam" or phase == "night"
    lan.picked, lan.valid, lan.can_confirm = nil, {}, false
    lan.page=view and view.trial_target and math.floor((view.trial_target-1)/6) or 0
    if phase~="dawn" and phase~="discussion" and phase~="vote" and phase~="trial" then lan.draft = nil end
    if phase~="night" then lan.last_report,lan.report_toast=0,nil end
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
        self.effects.update(self.fx,0,{phase=phase})
    end
    LanUI.shade(self, phase == "night")
    lan.motion_api.reset(lan.motion)
    lan.move_in,lan.move_forward,lan.move_strafe=0,nil,nil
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
    local id = self.field.aim(coords, candidates, seat, range)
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
    if realm.isolated and not lan.detention then
        lan.detention=self.detention_view.enter()
        lan.client_yaw,lan.client_pitch=lan.detention.yaw,lan.detention.pitch
    elseif not realm.isolated and lan.detention then
        lan.detention,lan.realm_draft=nil,nil
        lan.client_yaw,lan.client_pitch=own.yaw or 0,-.05
    end
    local active = not lan.paused
    if not chat_open and Input.key_pressed("Escape") then
        lan.paused = not lan.paused
        Window.set_cursor(lan.paused, not lan.paused)
        active = not lan.paused
    elseif lan.paused and Input.mouse_button_pressed("Left") then
        lan.paused = false
        Window.set_cursor(false, true)
        active = false
    elseif lan.paused and Input.key_pressed("Backspace") then return false end

    local controls = active and lan.realm_draft==nil and not chat_open
    if controls then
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

    local confirm = controls and (Input.key_pressed("E")
        or (view.role=="Witch" and Input.key_pressed("T"))
        or (view.role == "Mafia" and Input.mouse_button_pressed("Left")))
    local activate = controls and night and view.role == "Mafia" and Input.key_pressed("G")
    local forward,strafe=0,0
    if controls then forward,strafe=dir("W","S"),dir("D","A") end
    local can_move=own.alive and not own.downed and not realm.isolated
    local lamp_press=can_move and controls and not view.emp_active and Input.key_pressed("F")
    if lamp_press then lan.lamp_on=not lan.lamp_on end
    local report_press=controls and Input.key_pressed("B")
    local instant=lamp_press or confirm or report_press or activate or (controls and Input.key_pressed("T"))
    local api=lan.motion_api
    lan.move_in=lan.move_in-dt
    local poses, camera=view.players,own
    local net_input={yaw=lan.client_yaw,forward=forward,strafe=strafe,
        lamp=lan.lamp_on==true,pitch=lan.client_pitch}
    if can_move and (lan.mode=="host" or lan.move_in<=1e-7 or instant
        or forward~=lan.move_forward or strafe~=lan.move_strafe) then
        if lan.mode=="join" then net_input.move_id=api.command(lan.motion,lan.time-dt) end
        send(lan,seat,"move",nil,net_input)
        lan.move_in=lan.move_in<=1e-7 and api.next_due(lan.move_in,api.SEND_PERIOD) or api.SEND_PERIOD
        lan.move_forward,lan.move_strafe=forward,strafe
    end
    if lan.mode=="join" then
        api.receive(lan.motion,view,lan.time)
        poses=api.presentation(lan.motion,view,lan.time)
        camera=api.predict(lan.motion,self.field,view,own,lan.time,dt,{
            yaw=lan.client_yaw,forward=forward,strafe=strafe,speed=view.move_speed or 1,
            spots=view.field and view.field.spots},can_move)
    end
    local target=not realm.isolated and not blind and local_target(self,lan,view,seat,range,camera,poses) or nil
    local vision=not realm.isolated and view.vision and view.vision.on
    local body=nil
    if view.bodies and own.alive and not own.downed and not blind and not vision and not realm.isolated then
        body=self.bodies.aim_view(view.bodies,1,{{x=camera.x,z=camera.z,yaw=lan.client_yaw}},self.field,2.3)
        if body and report_press and not lan.realm_draft then send(lan,seat,"report_body",body) end
    end
    if lan.practice and view.phase=="roam" and Input.key_pressed("Enter") then send(lan,seat,"practice_next") end
    if own.alive and not own.downed and not realm.isolated and controls and night then
        if view.role=="Detective" and Input.key_pressed("V") then send(lan,seat,"vision") end
        if view.role=="Detective" and vision and Input.key_pressed("E") then send(lan,seat,"scan_footprint") end
        if activate then send(lan, seat, "activate") end
        if not blind then
            if view.role=="Doctor" and Input.key_pressed("T") and target then send(lan,seat,"revive",target)
            elseif (view.role=="Janitor" or view.role=="Poisoner" or view.role=="Saboteur")
                and Input.key_pressed("E") then send(lan,seat,"hazard")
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

    local motion = controls and own.alive and not own.downed and (dir("W","S")~=0 or dir("D","A")~=0)
    self.effects.update(self.fx,dt,{phase=view.phase,emp=realm.isolated and 0 or emp,struck=view.strike_used,
        blocked=view.strike_blocked,downed=own.downed,move=motion})
    show_models(self,view,seat,true,dt,poses)
    self.vision.draw(self.trail_actors,vision and view.vision.prints or nil)
    self.body_view.draw(self.evidence_markers,view.bodies)
    local spectator=nil
    if not own.alive and not view.revenge and not realm.isolated and not blind then
        local candidate=lan.spectator and poses[lan.spectator]
        if not candidate or not candidate.alive or not candidate.x or Input.key_pressed("Q") or Input.key_pressed("E") then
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
    self.flashlight.update(self.flash_slots,self.field,view,poses,camera,seat,
        lan.client_yaw,lan.client_pitch,lan.lamp_on,realm.isolated)
    local hint = "WASD move   /   Mouse or arrows look   /   F flashlight"
    if realm.isolated then hint="DETENTION   /   WASD move   /   Y private chat   /   Returns you at dawn."
    elseif view.revenge then hint="Jester revenge: 1–6 picks a living guest. Tab turns the page."
    elseif lan.paused then hint = "Click to re-grab pointer   /   Backspace leaves LAN"
    elseif own.downed then hint=string.format("Downed. A Doctor can revive you for %.0fs.",view.revive_remaining or 0)
    elseif not own.alive then hint=spectator and ("Spectating "..spectator.."   /   Q/E switch guest")
        or "Eliminated. Waiting for visible living players."
    elseif night and view.role == "Mafia" then
        if view.strike_used then hint = view.strike_blocked and "Your strike was blocked." or "Target down."
        elseif emp > 0 then hint = "EMP active. Aim at a nearby guest and press E or click."
        else hint = "E strikes up close. G deploys one optional EMP for cover." end
    elseif night and view.role == "Doctor" then hint = "Aim up close at a downed guest and press T to revive."
    elseif night and view.role=="Bodyguard" then
        hint="Keep your assigned guest alive. You intercept one qualifying strike."
    elseif night and view.role=="Poisoner" then hint="E plants a flask; E again detonates it for 2 charges. Move out of blast range."
    elseif night and view.role=="Saboteur" then hint="E toggles the nearest gate lock. A new lock adds corruption."
    elseif night and view.role=="Janitor" then hint="E clears a nearby lock or Veil cloud."
    elseif night and view.role=="Mirage" then hint="Aim at a guest and press E to add fear."
    elseif night and view.role=="Harbinger" then hint="During voting, Q cycles role guesses and E submits one."
    elseif night and view.role=="Witch" then
        hint=view.witch_hex and ("Hex cast on "..view.witch_hex..". Their meeting chat is silenced; they can still vote.")
            or "Aim at a nearby guest and press T or E to hex them. One hex per night."
    elseif night and view.role == "Detective" then
        local data=view.vision or {}
        local scan=data.scan
        hint=string.format("%s  /  V night vision (%.1fs)  /  E scans an aimed print (1.25s, %d left)",
            vision and "Anonymous footsteps visible" or "Watch for movement",data.charge or 0,data.scans_left or 0)
        if data.windup then hint=hint..string.format("  /  Scanning %.1fs",data.windup)
        elseif scan then hint=hint.."  /  "..scan.name..": "..scan.age.."s old, "..scan.direction end
    elseif night and view.role == "Tracker" then hint = "E marks a nearby guest. At dawn learn if they used a power."
    elseif night then hint = "Stay alert until dawn." end
    if view.revenge then
        local pages=math.ceil(#view.players/6)
        if Input.key_pressed("Tab") then lan.page=((lan.page or 0)+1)%pages end
        for slot=1,6 do
            local id=(lan.page or 0)*6+slot
            local other=view.players[id]
            if other and other.alive and Input.key_pressed("Digit"..slot) then send(lan,seat,"revenge",id); break end
        end
    end
    local realm_line=""
    if night and realm.channel then
        if lan.realm_draft~=nil then
            lan.realm_draft=(lan.realm_draft..Input.text_input():gsub("[^ -~]","")):sub(1,80)
            if Input.key_pressed("Backspace") then lan.realm_draft=lan.realm_draft:sub(1,-2) end
            if Input.key_pressed("Enter") then
                if lan.realm_draft:find("%S") then send(lan,seat,"realm_chat",nil,{text=lan.realm_draft}) end
                lan.realm_draft=nil
            end
        elseif Input.key_pressed("Y") then
            lan.realm_draft=""
        end
        local last=realm.messages and realm.messages[#realm.messages]
        realm_line=lan.realm_draft~=nil and ("PRIVATE: "..lan.realm_draft.." | Enter sends")
            or (last and ((last.from_self and "You" or "Private voice")..": "..last.text) or "Y opens private realm chat")
    else lan.realm_draft=nil end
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
    self.hud.props(self,view.field,hallucination)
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
        realm_line=view.emp_active and "FLASHLIGHT OFFLINE (EMP)" or (lan.lamp_on and "F   FLASHLIGHT ON" or "F   FLASHLIGHT")
    end
    local report_text=(lan.report_toast or 0)>lan.time and "REPORT FILED. It will be announced at dawn."
        or (body and "B  REPORT BODY" or nil)
    self.stage = view.phase=="roam" and "lan_roam" or "lan_night"
    self.hud.update_field(self,view.remaining,realm.isolated and 0 or emp,blind or view.revenge,hint,
        report_text or (realm_line~="" and realm_line or (target and view.players[target].name or "")),
        view.role,self.fx,view.revenge and "JESTER REVENGE" or nil,vision,view.show_night_clock)
    self.hud.lan_clock(self,view)
    if self.labels["field target"].text=="" and (view.mafia_chat or view.faction_chat) then
        self.labels["field target"].text=view.mafia_chat and "F8   Private Mafia chat" or "F8   Private Veil chat"
    end
    return true
end

local function faction_input(self,lan,view,seat)
    local stream=view and (view.mafia_chat or view.faction_chat)
    if not stream or not view.players[seat].alive
        or (view.realm and view.realm.isolated) then
        lan.faction_draft=nil
        return false
    end
    if lan.faction_draft==nil then
        if lan.draft~=nil or lan.realm_draft~=nil or not Input.key_pressed("F8") then return false end
        lan.faction_draft=""
    else
        lan.faction_draft=(lan.faction_draft..Input.text_input():gsub("[^ -~]","")):sub(1,80)
        if Input.key_pressed("Backspace") then lan.faction_draft=lan.faction_draft:sub(1,-2) end
        if Input.key_pressed("Enter") or Input.key_pressed("Escape") then
            if Input.key_pressed("Enter") and lan.faction_draft:find("%S") then
                send(lan,seat,view.mafia_chat and "mafia_chat" or "faction_chat",nil,{text=lan.faction_draft})
            end
            lan.faction_draft=nil
            return true
        end
    end
    local names={}
    for _,p in ipairs(view.mafia_members or view.faction_members or {}) do names[#names+1]=p.name.." ("..p.role..")" end
    local team=view.mafia_chat and "MAFIA" or "VEIL"
    local last=stream[#stream]
    self.labels[lan.field and "field status" or "hint"].text=
        #names>0 and (team.." TEAM: "..table.concat(names,", ")) or ("PRIVATE "..team.." CHAT")
    self.labels[lan.field and "field target" or "evidence"].text=
        (last and (last.name..": "..last.text.."   |   ") or "")..team.." > "..lan.faction_draft.." [Enter / Esc]"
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
        lan.publish_in=lan.publish_in-dt
        if snap.phase~=lan.phase or lan.publish_in<=1e-7 then
            lan.link.publish(snap)
            lan.publish_in=lan.motion_api.next_due(lan.publish_in,period)
        end
        seat, view = 1, lan.protocol.project(snap,1)
    else
        view, seat = lan.link.view()
        local wrong_map = lan.link.map_problem()
        lan.map_problem = wrong_map and (self.maps[wrong_map] and self.maps[wrong_map].label or wrong_map) or nil
    end
    local phase = view and view.phase or "lobby"
    if phase ~= lan.phase or (view~=nil)~=lan.had_view then change_view(self,lan,view,seat) end
    lan.had_view=view~=nil
    local chat=faction_input(self,lan,view,seat)
    if lan.field and view then
        local status,line=self.labels["field status"],self.labels["field target"]
        local chat_status,chat_line=status.text,line.text
        if field_input(self,lan,view,seat,dt,chat) then
            if chat then status.text,line.text=chat_status,chat_line end
            return true
        end
    elseif chat then return true
    else
        local can_chat = view and not view.silenced and (phase=="dawn" or phase=="discussion" or phase=="vote" or phase=="trial") and view.players[seat]
            and view.players[seat].alive
        if can_chat and lan.draft ~= nil then
            local typed = Input.text_input():gsub("[^ -~]", "")
            lan.draft = (lan.draft .. typed):sub(1,80)
            if Input.key_pressed("Backspace") then lan.draft = lan.draft:sub(1,-2) end
            if Input.key_pressed("Escape") then lan.draft = nil
            elseif Input.key_pressed("Enter") then
                if lan.draft:find("%S") then send(lan,seat,"chat",nil,{text=lan.draft}) end
                lan.draft = nil
            end
            self.hud.lan_table(self,lan,view,seat)
            return true
        end
        if can_chat and Input.key_pressed("T") then
            lan.draft = ""
            self.hud.lan_table(self,lan,view,seat)
            return true
        end
        local exit=Input.key_pressed("Escape")
        local secondary=UI.button(self.skip).clicked
        if not exit then
            lan.refresh_in = lan.refresh_in - dt
            if lan.refresh_in <= 0 then
                self.hud.lan_table(self,lan,view,seat)
                lan.refresh_in = .1
            end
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
