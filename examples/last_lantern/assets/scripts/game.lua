-- Front door only. Practice and LAN use the same host-authoritative Match.
local function module(name)
    return Modules.require("assets/scripts/"..name..".lua")
end

local VMath = Modules.require("vetrace/math.lua")

-- Aim the table camera, turned by `degrees` so the table clears a side panel:
-- positive for the menu rail on the left, negative for the console on the right.
local function frame_table(self, degrees)
    local pos=self.map.camera_position
    Camera.set_position(table.unpack(pos))
    Camera.set_target(table.unpack(VMath.yaw_target(pos,self.map.camera_target,degrees)))
end

local Graphics = Modules.require("vetrace/graphics.lua")
local ART_STYLE = "anime"
local SETTINGS_PATH = "last_lantern/settings.json"

-- Apply a graphics preset with this map's tuning on top, and remember it.
local function save_settings(self)
    local ok = pcall(Storage.write_json, SETTINGS_PATH, { graphics = self.graphics, muted = self.muted == true })
    if not ok then Debug.log("Last Lantern: couldn't save the settings.") end
end

local function set_graphics(self, name, save)
    self.graphics = Graphics.valid(name) and name or "high"
    -- Every preset uses the anime art style; a map may tune it.
    Graphics.apply(self.graphics, Graphics.style(ART_STYLE, self.map.graphics))
    if save then save_settings(self) end
    Debug.log("Last Lantern: graphics " .. Graphics.LABELS[self.graphics] .. ".")
end

local function load_settings()
    local ok, raw = pcall(Storage.read_json, SETTINGS_PATH)
    return ok and type(raw) == "table" and raw or {}
end

local function menu(self)
    self.stage = "table"
    self.shop = nil
    self.flashlight.clear(self.flash_slots)
    self.lan_ui.shade(self, false)
    Window.set_cursor(true, false)
    frame_table(self,self.MENU_YAW)
    Camera.set_fov_degrees(self.map.camera_fov or 49)
    for id,actor in ipairs(self.guests) do
        local pos=self.spawn_points[id]
        self.guest_models.reset_shadow(self,id)
        self.guest_visuals.visible[id]=id<=#self.rules.guests
        actor:set_translation(pos.x,self.guest_visuals.visible[id] and 0 or -45,pos.z)
        self.guest_models.seated(self.guest_visuals,id,actor,self.spawn_rotations[id])
        self.guest_models.pose(self.guest_visuals,id,pos.x,pos.z,id<=#self.rules.guests,false,false,0)
    end
    self.hud.hidden(self)
    self.main_menu.act(self.menu_state,{"home"})
    self.chat_panel.hide(self.chat_widgets,false)
    self.hud.props(self,nil,nil)
    self.world_view.draw(self.world_actors,nil,0)
    self.body_view.draw(self.evidence_markers,nil)
    self.vision.draw(self.trail_actors,nil)
    self.effects.update(self.fx,0,{phase="lobby"})
end

local function today(self)
    local ok,unix=pcall(function() return Time.unix and Time.unix() end)
    return self.progress.day_of(ok and unix or nil)
end

local function save_profile(self)
    self.profile.loadout=self.loadout
    if not self.progress.save(self.profile,Storage) then Debug.log("Last Lantern: couldn't save the profile.") end
end

local function menu_context(self)
    if self.menu_state.screen=="shop" then self.today=today(self) end
    return {rules=self.rules,perks=self.perks,progress=self.progress,profile=self.profile,loadout=self.loadout,
        modifiers=self.modifiers,modifier_set=self.modifier_set,room_size=self.room_size,trial_mode=self.trial_mode,
        today=self.today,map_label=self.map.label,version=self.hud.VERSION,muted=self.muted,
        graphics_label=Graphics.LABELS[self.graphics]}
end

-- Carry out an effect the menu returned.
local function menu_effect(self, effect)
    if not effect then return end
    local kind, m, P = effect[1], self.menu_state, self.progress
    if kind=="play" then self.lan_ui.practice(self,nil)
    elseif kind=="practice" and effect[2] then self.lan_ui.practice(self,effect[2])
    elseif kind=="lan" then
        local ok,why=self.lan_ui.connect(self,effect[2],effect[3])
        if not ok then m.problem=why end
    elseif kind=="seats" then
        self.room_size=self.main_menu.room_size(self.room_size,effect[2],self.rules.MAX_SEATS)
    elseif kind=="trials" then self.trial_mode=self.trial_mode==false
    elseif kind=="modifier" then self.modifier_set=self.modifiers.toggle(self.modifier_set,effect[2])
    elseif kind=="equip" then
        local faction,id=effect[2],effect[3]
        if P.owns(self.profile,id) and self.perks.get(id).factions[faction] then
            local loadout={}
            for k,v in pairs(self.loadout) do loadout[k]=v end
            loadout[faction]=id
            self.profile.loadout,self.loadout=loadout,loadout
            save_profile(self)
        end
    elseif kind=="buy" then
        local ok,why=P.buy(self.perks,self.profile,self.today,effect[2])
        m.notice=ok and ("Bought "..self.perks.get(effect[2]).name..". Equip it under Loadout.") or why
        if ok then save_profile(self) end
    elseif kind=="claim" then
        local amount=P.claim(self.profile,self.today)
        m.picked=nil
        m.notice=amount and ("Daily reward: +"..amount.." credits. Come back tomorrow for more.")
            or (self.today and "Today's reward is already claimed." or "Daily rewards need the engine clock.")
        if amount then save_profile(self) end
    elseif kind=="sound" then self.muted=self.sound.toggle(); save_settings(self)
    elseif kind=="graphics" then set_graphics(self,Graphics.next(self.graphics),true) end
end

local function menu_update(self)
    local Menu,m=self.main_menu,self.menu_state
    local key_effect
    for _,key in ipairs({"Escape","ArrowUp","ArrowDown","W","S"}) do
        if Input.key_pressed(key) then key_effect=Menu.key(m,key) or key_effect end
    end
    menu_effect(self,key_effect)
    if self.lan then return end
    Menu.type(m,Input.text_input(),Input.key_pressed("Backspace"))
    local view=Menu.view(m,menu_context(self))
    if Input.key_pressed("Enter") then
        if m.screen=="home" then
            menu_effect(self,Menu.key(m,"Enter"))
        elseif view.card and view.card.confirm and view.card.confirm.enabled~=false then
            menu_effect(self,Menu.act(m,view.card.confirm.action))
        end
        if self.lan then return end
        view=Menu.view(m,menu_context(self))
    end
    menu_effect(self,Menu.act(m,Menu.poll(self.menu_widgets,view)))
    if self.lan then return end
    Menu.draw(self.menu_widgets,Menu.view(m,menu_context(self)))
end

return {
    ready = function(self)
        -- Turn the table camera clear of the menu rail and the meeting console.
        self.MENU_YAW,self.CONSOLE_YAW,self.frame_table=14,-11,frame_table
        for _,name in ipairs({"rules","meeting","realm","specials","encounter","maps","sound",
            "effects","hud","lan_ui","vision","trails","bodies","flow","body_view","detention_view","flashlight","chat_panel","forensics","world_objects","world_layout","world_view","object_field","banana_traps","perks","ranged","modifiers","progress"}) do
            local files={rules="round",meeting="meeting_roles",realm="realm_roles",
                bodies="body_reports",flow="flow_rules"}
            self[name]=module(files[name] or name)
        end
        self.special_mods={field=module("veil_field"),extra=module("extra_roles"),mirage=module("veil_mirage"),veil=module("veil_awakening")}
        self.profile=self.progress.load(self.perks,Storage)
        self.loadout=self.profile.loadout
        self.modifier_set,self.modifier_cursor={},1
        self.map_id = "watch_room" -- Legacy Watch Room has no marker.
        for id,map in pairs(self.maps) do
            if map.marker and Scene.find_by_name(map.marker) then
                self.map_id=id
                break
            end
        end
        self.map = assert(self.maps[self.map_id])
        local settings=load_settings()
        self.muted=self.sound.set_muted(settings.muted==true)
        set_graphics(self,settings.graphics or "high",false)
        self.furnished_gallery, self.baked_mall = module("map_dressing").mount(self.map_id)
        self.field = assert(module("field").for_map(self.map_id))
        self.fx = self.effects.new(self.sound)
        self.guests, self.spawn_points, self.spawn_rotations = {}, {}, {}
        for index = 1, self.rules.MAX_SEATS do
            local actor = self.hud.actor("Guest " .. index)
            self.guests[index] = actor
            local x, _, z = actor:translation()
            assert(self.field.walkable(x,z), "Seat outside walkable space: "..index)
            self.spawn_points[index] = {x = x, z = z}
            self.spawn_rotations[index] = {actor:rotation()}
        end
        self.guest_proxies={table.unpack(self.guests)}
        self.guest_models=module("guest_models")
        self.guest_visuals=self.guest_models.load(self)
        for id,rig in pairs(self.guest_visuals.rigs) do self.guests[id]=rig end
        self.hud.ready(self)
        self.main_menu=module("main_menu")
        self.menu_widgets=self.main_menu.mount(Modules.require("vetrace/ui/widgets.lua"))
        self.menu_state=self.main_menu.new()
        self.world_actors=self.world_view.mount(self.hud)
        self.chat_widgets=self.chat_panel.mount(self.hud)
        self.flash_slots=self.flashlight.mount(self.hud)
        self.evidence_markers=self.body_view.ready(self.hud)
        self.trail_actors=self.vision.actors(self.hud,self.trails.CAP)
        self.room_light = self.hud.actor("Room light")
        self.lantern_light = self.hud.actor("Lantern light")
        menu(self)
        Debug.log("Last Lantern: loaded audited match flow and body evidence.")
    end,

    update = function(self, dt)
        local chat_open=self.lan and self.lan.chat_ui and self.lan.chat_ui.open
        if not chat_open and Input.key_pressed("M") then self.muted=self.sound.toggle(); save_settings(self) end
        if not chat_open and Input.key_pressed("F9") then set_graphics(self,Graphics.next(self.graphics),true) end
        if self.lan then
            if self.menu_drawn then
                self.main_menu.draw(self.menu_widgets,nil)
                self.menu_drawn=false
                frame_table(self,self.CONSOLE_YAW)
            end
            if not self.lan_ui.update(self, dt) then menu(self) end
            return
        end
        self.menu_drawn=true
        menu_update(self)
        if self.lan then
            self.main_menu.draw(self.menu_widgets,nil)
            self.menu_drawn=false
            frame_table(self,self.CONSOLE_YAW)
        end
    end,
}
