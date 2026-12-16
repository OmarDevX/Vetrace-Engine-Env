-- Front door only. Practice and LAN use the same host-authoritative Match.
local function module(name)
    return Modules.require("assets/scripts/"..name..".lua")
end

local function toggle_performance(self)
    local profile = {
        shadow_map_size = 1024, shadow_cascade_count = 1,
        shadow_max_distance = 27, anti_aliasing = "off",
    }
    if self.graphics_baseline then
        for key,value in pairs(self.graphics_baseline) do Rendering.set(key,value) end
        self.graphics_baseline=nil
    else
        self.graphics_baseline={}
        for key,value in pairs(profile) do
            local previous=Rendering.get(key)
            -- Legacy players lack the cascade hint; the other savings still apply.
            if previous~=nil then
                self.graphics_baseline[key]=previous
                Rendering.set(key,value)
            end
        end
    end
    Debug.log(self.graphics_baseline and "Last Lantern: performance mode on."
        or "Last Lantern: quality mode restored.")
    if not self.lan and not self.join and self.stage=="table" then self.hud.table(self) end
end

local function menu(self)
    self.stage = "table"
    self.flashlight.clear(self.flash_slots)
    self.lan_ui.shade(self, false)
    Window.set_cursor(true, false)
    Camera.set_position(table.unpack(self.map.camera_position))
    Camera.set_target(table.unpack(self.map.camera_target))
    Camera.set_fov_degrees(self.map.camera_fov or 49)
    for id,actor in ipairs(self.guests) do
        local pos=self.spawn_points[id]
        self.guest_models.reset_shadow(self,id)
        self.guest_visuals.visible[id]=id<=#self.rules.guests
        actor:set_translation(pos.x,self.guest_visuals.visible[id] and 0 or -45,pos.z)
        self.guest_models.seated(self.guest_visuals,id,actor,self.spawn_rotations[id])
        self.guest_models.pose(self.guest_visuals,id,pos.x,pos.z,id<=#self.rules.guests,false,false,0)
    end
    self.hud.table(self)
    self.chat_panel.hide(self.chat_widgets,false)
    self.hud.props(self,nil,nil)
    self.world_view.draw(self.world_actors,nil,0)
    self.body_view.draw(self.evidence_markers,nil)
    self.vision.draw(self.trail_actors,nil)
    self.effects.update(self.fx,0,{phase="lobby"})
end

return {
    ready = function(self)
        -- Keep the medium map/cascade budget, but avoid the noisier wide PCSS profile.
        Rendering.set("shadow_filter","pcf")
        for _,name in ipairs({"rules","meeting","realm","specials","encounter","maps","sound",
            "effects","hud","lan_ui","vision","trails","bodies","flow","body_view","detention_view","flashlight","chat_panel","forensics","world_objects","world_layout","world_view","object_field","banana_traps","perks","ranged","modifiers"}) do
            local files={rules="round",meeting="meeting_roles",realm="realm_roles",
                bodies="body_reports",flow="flow_rules"}
            self[name]=module(files[name] or name)
        end
        self.special_mods={field=module("veil_field"),extra=module("extra_roles"),mirage=module("veil_mirage"),veil=module("veil_awakening")}
        self.loadout=self.perks.default_loadout()
        self.modifier_set,self.modifier_cursor={},1
        self.map_id = "watch_room" -- Legacy Watch Room has no marker.
        for id,map in pairs(self.maps) do
            if map.marker and Scene.find_by_name(map.marker) then
                self.map_id=id
                break
            end
        end
        self.map = assert(self.maps[self.map_id])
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
        if not chat_open and Input.key_pressed("M") then self.sound.toggle() end
        if not chat_open and Input.key_pressed("F9") then toggle_performance(self) end
        if self.join then
            if not self.lan_ui.address_update(self) then menu(self) end
            return
        end
        if self.lan then
            if not self.lan_ui.update(self, dt) then menu(self) end
            return
        end
        if Input.key_pressed("Minus") or Input.key_pressed("Equal") or Input.key_pressed("K") then
            self.lan_ui.settings(self)
            self.hud.table(self)
            return
        end
        for key,faction in pairs({P="Town",O="Mafia",I="Veil"}) do
            if Input.key_pressed(key) then
                self.loadout=self.perks.cycle(self.loadout,faction,1)
                self.hud.table(self)
                return
            end
        end
        if Input.key_pressed("J") or Input.key_pressed("U") then
            if Input.key_pressed("J") then
                self.modifier_cursor=self.modifier_cursor%#self.modifiers.catalog+1
            else
                self.modifier_set=self.modifiers.toggle(self.modifier_set,self.modifiers.catalog[self.modifier_cursor].id)
            end
            self.hud.table(self)
            return
        end
        if Input.key_pressed("R") then self.lan_ui.practice(self,"Tracker"); return end
        if Input.key_pressed("Tab") then
            self.role_page=((self.role_page or 0)+1)%5
            self.hud.table(self)
            return
        end
        local choices=self.hud.menu(self)
        for id, actor in ipairs(self.seats) do
            if UI.button(actor).clicked or Input.key_pressed("Digit" .. id) then
                if choices[id] then self.lan_ui.practice(self,choices[id]); return end
                if id==5 or id==6 then self.lan_ui.address(self,id==5 and "host" or "join"); return end
            end
        end
        if UI.button(self.action).clicked or Input.key_pressed("Enter") then self.lan_ui.practice(self,nil)
        elseif UI.button(self.skip).clicked or Input.key_pressed("Space") then self.lan_ui.practice(self,"Tracker") end
    end,
}
