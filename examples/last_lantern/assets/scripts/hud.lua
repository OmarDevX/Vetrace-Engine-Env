-- Match HUD: a phase chip, a role badge, a hint bar while
-- exploring and a meeting console with the seat list at the table. The
-- widgets are authored by tools/add_match_hud.lua and driven here through
-- the engine's vetrace/ui/widgets.lua handles.
local Hud = { VERSION = "0.15.0" }
local Widgets = Modules.require("vetrace/ui/widgets.lua")
local T = Modules.require("assets/scripts/ui_theme.lua")
local PANEL = "vetrace.ui.panel"
local function role_name(role) return role=="Town" and "Civilian" or role end
local headings = {
    reveal = "ROLE ASSIGNMENT", roam = "FREE ROAM", night = "LIGHTS OUT",
    dawn = "FIRST LIGHT", discussion = "DISCUSSION", vote = "AT THE TABLE", trial = "ON TRIAL", verdict = "THE VERDICT",
    ended = "ROUND COMPLETE", judgement = "TIEBREAK", lobby = "LAN LOBBY",
}

function Hud.actor(name)
    return assert(Scene.find_by_name(name), "Missing scene actor: " .. name)
end

function Hud.component(actor, id)
    return assert(actor:get_component(id), "Missing scene component: " .. id)
end

local CHROME = { "rail", "rail_edge", "phase", "clock" }
local FIELD = { "field_panel", "field_status", "field_target", "crosshair", "blackout" }
local CONSOLE = { "console", "console_edge", "role", "heading", "status", "hint", "evidence", "controls", "action", "skip" }

function Hud.ready(self)
    local w = { seats = {} }
    self.hud_widgets, self.seats = w, {}
    local find = function(name, alpha) return Widgets.find(name, { alpha = alpha }) end
    w.rail, w.rail_edge = find("Top rail", .92), find("HUD rail edge", .95)
    w.phase, w.clock = find("HUD phase"), find("HUD field clock")
    w.badge_panel, w.badge_edge, w.badge = find("Role badge", .92), find("Role badge edge", 1), find("HUD badge")
    w.field_panel, w.field_status, w.field_target = find("Field console", .86), find("HUD field status"), find("HUD field target")
    w.crosshair, w.blackout = find("HUD crosshair"), find("HUD blackout")
    w.console, w.console_edge = find("Round console", .94), find("HUD console edge", .95)
    for _, name in ipairs({ "role", "heading", "status", "hint", "evidence", "controls" }) do w[name] = find("HUD " .. name) end
    w.action = Widgets.find("Primary action", { border_alpha = .8 })
    w.skip = Widgets.find("Secondary action")
    self.action, self.skip = w.action.actor, w.skip.actor
    for index = 1, #self.rules.guests do
        w.seats[index] = Widgets.find("Seat " .. index)
        self.seats[index] = w.seats[index].actor
    end
    self.black_panel = Hud.component(Hud.actor("Blackout screen"), PANEL)
    self.tint_panel = Hud.component(Hud.actor("Feedback tint"), PANEL)
    self.props_actors={}
    for i=1,6 do self.props_actors[i]=Hud.actor("Veil prop "..i) end
    self.peel_actors={}
    for i=1,4 do self.peel_actors[i]={actor=Hud.actor("Banana peel "..i)} end
    self.illusion_actor=Hud.actor("Veil illusion")
end

function Hud.props(self,field,illusion,peels)
    for i,slot in ipairs(self.peel_actors) do
        local peel=peels and peels[i]
        if peel and (not slot.visible or slot.x~=peel.x or slot.z~=peel.z) then
            slot.actor:set_translation(peel.x,0,peel.z)
            slot.actor:set_rotation_euler_degrees(0,(peel.id*79)%360,0)
            slot.visible,slot.x,slot.z=true,peel.x,peel.z
        elseif not peel and slot.visible then
            slot.actor:set_translation(0,-45,0)
            slot.visible=false
        end
    end
    for i,actor in ipairs(self.props_actors) do
        local item=i<=4 and field and field.spots and field.spots[i] or (i>=5 and field and field.clouds[i-4])
        if item then
            local m=Hud.component(actor,"vetrace.render.material")
            if i>=5 then
                if item.armed==false or (item.armed==nil and item.remaining==nil) then
                    actor:set_scale(.28,.36,.28)
                    m.base_color.x,m.base_color.y,m.base_color.z=.58,.88,.62
                else
                    actor:set_scale(item.radius*2,.035,item.radius*2)
                    m.base_color.x,m.base_color.y,m.base_color.z=.55,.14,.73
                end
            elseif item.locked then
                actor:set_scale(.78,1.2,.78)
                m.base_color.x,m.base_color.y,m.base_color.z=.68,.19,.21
            else
                actor:set_scale(.45,.18,.45)
                m.base_color.x,m.base_color.y,m.base_color.z=.53,.35,.10
            end
            actor:set_translation(item.x,i>=5 and .03 or (item.locked and .6 or .1),item.z)
        else actor:set_translation(0,-45,0) end
    end
    local ghost=illusion and illusion.decoy
    self.illusion_actor:set_translation(ghost and ghost.x or 0,ghost and .8 or -45,ghost and ghost.z or 0)
end

local function show(w, keys, on)
    for _, key in ipairs(keys) do w[key]:show(on) end
end

-- The role badge (top right): the role in its faction's colour.
local function badge(self, role)
    local w = self.hud_widgets
    local faction = role and self.rules.faction and self.rules.faction(role)
    w.badge:set_text(role and string.upper(role_name(role)) or ""):set_ink(T.INKS[faction] or T.CREAM)
    w.badge_edge:set_fill(T.INKS[faction] or T.AMBER)
    show(w, { "badge_panel", "badge_edge", "badge" }, role ~= nil)
end

-- Hide every match widget while the main menu is up.
function Hud.hidden(self)
    local w = self.hud_widgets
    show(w, CHROME, false); show(w, FIELD, false); show(w, CONSOLE, false)
    for _, seat in ipairs(w.seats) do seat:show(false) end
    badge(self, nil)
    self.black_panel.alpha, self.tint_panel.alpha = 0, 0
end

-- Switch between the map (on) and the meeting console at the table (off).
function Hud.field(self, on)
    local w = self.hud_widgets
    show(w, CHROME, true); show(w, FIELD, on); show(w, CONSOLE, not on)
    for _, seat in ipairs(w.seats) do seat:show(not on) end
    if not on then
        self.black_panel.alpha = 0
        self.tint_panel.alpha = 0
    end
end

-- Style a console button: picked guests get an amber edge, the fallen are dimmed.
local function seat_button(widget, text, enabled, picked, out, accused)
    widget:set_text(text):set_enabled(enabled)
    widget:set_fill(accused and T.TONES.Mafia or T.FILL)
    widget:set_border(picked and T.AMBER or T.EDGE, picked and 1 or .5)
    widget:set_ink(picked and T.AMBER or (out and T.DIM or T.CREAM))
end

function Hud.update_field(self, seconds, emp, blind, hint, target, role, effect, caption, vision, show_clock)
    local w = self.hud_widgets
    local phase = self.stage
    local clock = seconds and string.format("%s IN  %02ds",
        (phase=="roam" or phase=="lan_roam") and "NIGHT" or "DAWN",math.ceil(seconds)) or "NIGHT"
    self.black_panel.alpha = vision and .65 or (blind and 1 or 0)
    if effect and not blind then
        local tint = self.tint_panel
        if self.last_tint_color ~= effect.color then
            self.last_tint_color = effect.color
            tint.background.x, tint.background.y, tint.background.z = table.unpack(effect.color)
        end
        if math.abs(tint.alpha - effect.pulse)>.0001 then tint.alpha = effect.pulse end
    else self.tint_panel.alpha = 0 end
    local status = hint
    if self.camera_paused then status = "Pointer released. Click to resume looking." end
    if vision then
        w.blackout:set_text("")
    elseif blind then
        w.blackout:set_text(caption or (show_clock==false and "EMP BLACKOUT" or ("EMP BLACKOUT   /   "..math.ceil(emp).."s")))
        if not caption then target="" end
    else
        w.blackout:set_text("")
    end
    w.clock:set_text(clock .. (emp>0 and (show_clock==false and "   /   EMP ACTIVE" or ("   /   EMP  "..math.ceil(emp).."s")) or ""))
    badge(self, role)
    w.field_status:set_text(status)
    w.field_target:set_text(target or "")
    w.crosshair:set_text(blind and "" or ((target and target ~= "") and "×" or "+"))
end

function Hud.terror(self,tier,time)
    local tint=self.tint_panel
    local wave=.5+.5*math.sin(time*2.1)
    tint.background.x,tint.background.y,tint.background.z=.08,.025,.12
    tint.alpha=math.max(tint.alpha,(tier==4 and .32 or .18)+.07*wave)
    -- Tell update_field it needs to restore the ordinary feedback color.
    self.last_tint_color=nil
end

function Hud.lan_table(self, lan, view, seat)
    local w = self.hud_widgets
    Hud.field(self, false)
    local phase = view and view.phase or "lobby"
    local mode = lan.practice and "PRACTICE" or "LAN"
    w.phase:set_text(view and phase ~= "lobby" and (mode .. "   /   DAY " .. (view.day or 1) .. "   /   " .. (headings[phase] or string.upper(phase)))
        or (mode .. "   /   " .. string.upper(lan.mode) .. "   /   LOBBY"))
    w.clock:set_text(phase == "lobby" and "Waiting for players"
        or ((headings[phase] or string.upper(phase)) .. (view.remaining and phase ~= "reveal" and phase ~= "ended"
            and ("   " .. math.ceil(view.remaining) .. "s") or "")))
    local role = view and view.role
    badge(self, role)
    local faction = role and self.rules.faction and self.rules.faction(role)
    w.role:set_text(role and ("YOUR ROLE   /   " .. string.upper(role_name(role))
        .. (view.realm and view.realm.victory and "   /   PERSONAL WIN" or "")) or ("LAN   /   " .. string.upper(lan.mode)))
    local accused=view and view.trial_target and view.players[view.trial_target]
    if phase == "reveal" and role then
        w.role:set_text("ROLE ASSIGNMENT   /   " .. string.upper(faction or "") .. (faction == "Neutral" and " ROLE" or " FACTION"))
        w.heading:set_text(role_name(role)):set_ink(T.INKS[faction] or T.CREAM)
    else
        w.heading:set_text(accused and (accused.name.." is on trial") or (headings[phase] or "LAN lobby")):set_ink(T.CREAM)
    end
    local headline = "Address: " .. lan.link.address
    if not view then
        headline = headline .. (lan.mode=="host" and "   /   Opening lobby..." or "   /   Waiting for host...")
    elseif phase ~= "lobby" then
        headline = view.summary or ""
    end
    local hint = "Both players can use voice or text outside the game during this build."
    local evidence = view and view.clue and ("PRIVATE CHECK: " .. view.clue) or ""
    local action, enabled = lan.mode == "host" and "Start match" or "Waiting for host", false
    local valid = {}
    local count = 0
    for _, guest in ipairs(view and view.players or {}) do if guest.connected then count = count + 1 end end
    if phase == "lobby" then
        hint = "Share the address with a friend on your LAN. " .. count .. "/"..(view and #view.players or (lan.game and #lan.game.seats) or 6).." humans connected; empty seats use bots."
        if lan.map_problem then
            hint = "Host is on " .. lan.map_problem .. ". Reopen that map before joining."
        elseif lan.mode=="join" and not view then
            hint = "Waiting for the LAN host. Everyone needs v"..Hud.VERSION.."."
        end
        if view then
            headline=headline.."   /   "..(view.trial_mode and "TRIALS" or "STANDARD")
            if self.modifiers and view.modifiers and #view.modifiers>0 then
                headline=headline.."   /   "..string.upper(self.modifiers.names(view.modifiers))
            end
        end
        enabled = count >= (lan.practice and 1 or 2) and lan.mode == "host"
    elseif phase=="reveal" then
        hint=self.rules.role_help[role] or "Learn your role before entering the map."
        local perk=self.perks and view.perk and self.perks.summary(view.perk)
        if perk then evidence="PERK   "..perk end
        action,enabled="Enter the map",lan.practice
    elseif phase=="discussion" or phase=="vote" then
        local me = view.players[seat]
        for i, other in ipairs(view.players) do
            valid[i] = me and me.alive and i ~= seat and other.alive
        end
        if phase=="discussion" then
            hint="Discuss for "..math.ceil(view.remaining or 0).."s. Press T to talk. Ballots open afterward."
            action,enabled=lan.practice and "Open voting" or "Discussion",lan.practice
        else
            hint=(view.trial_mode and "Nominations close in " or "Voting closes in ")..math.ceil(view.remaining or 0).."s. Press T to talk."
            if view.benched then hint=hint.." Jester's Gambit: your ballot is benched this meeting." end
            if view.my_skip then hint=hint.." You voted to skip."
            elseif view.my_vote and view.players[view.my_vote] then hint=hint.." Your ballot: "..view.players[view.my_vote].name.."." end
            local locked=view.trial_mode and (view.my_skip or view.my_vote)
            if locked or not view.players[seat].alive then valid={} end
            enabled=lan.picked~=nil and valid[lan.picked]==true
            action=enabled and ((view.trial_mode and "Nominate " or "Vote ")..view.players[lan.picked].name)
                or (locked and (lan.practice and "Enter: finish nominations" or "Ballot locked") or "Pick a guest")
            if view.trial_mode and not view.skip_allowed and (view.living or 0)>5 then
                hint=hint.." Mafia attacked last night: no skip."
            end
        end
    elseif phase == "trial" then
        local seconds=math.ceil(view.remaining or 0).."s left."
        enabled=view.trial_eligible==true and not view.trial_vote
        hint=view.trial_vote and ("Your vote: "..view.trial_vote..". "..seconds)
            or (seat==view.trial_target and ("T to give your defense. "..seconds)
            or (enabled and ("T to discuss. Y/Enter: guilty. N: spare. "..seconds)
            or ("You cannot vote in this trial. "..seconds)))
        action=enabled and "Guilty" or (view.trial_vote and "Vote locked" or "Waiting")
    elseif phase == "judgement" then
        for _,id in ipairs(view.judgement or {}) do valid[id]=true end
        enabled=lan.picked and valid[lan.picked] or false
        action=enabled and ("Decide: "..view.players[lan.picked].name) or "Waiting for Judge"
        hint=view.judgement and "Choose a tied guest or press Space to pass." or "The Judge is deciding."
    elseif phase == "ended" then
        hint = (view.winner or "Unknown faction") .. " wins. The host can restart."
        if lan.award then hint = hint .. "   +" .. lan.award .. " credits" end
        action = lan.mode == "host" and "Play again" or "Waiting for host"
        enabled = lan.mode == "host" and count >= (lan.practice and 1 or 2)
    else
        hint = "Continuing in " .. math.ceil(view.remaining or 0) .. "s."
        if phase=="dawn" then
            hint="Review the night's reports. The discussion opens in "..math.ceil(view.remaining or 0).."s."
            action,enabled=lan.practice and "Start discussion" or "Waiting",lan.practice
        else action="Waiting" end
    end
    for i, widget in ipairs(w.seats) do
        local id=(lan.page or 0)*6+i
        local guest = view and view.players[id]
        local title = guest and (i .. "   " .. guest.name) or "—"
        if guest and phase == "lobby" then
            title = title .. (guest.connected and "   /   Player" or "   /   Bot")
        elseif guest then
            if not guest.alive then title = title .. "   /   OUT" end
            if phase == "ended" and guest.role then title = title .. "   /   " .. role_name(guest.role) end
            if view and id==view.trial_target then title=title.."   /   ACCUSED" end
        end
        seat_button(widget, title, valid[id] == true, guest ~= nil and lan.picked == id,
            guest ~= nil and phase ~= "lobby" and not guest.alive, view ~= nil and id == view.trial_target)
    end
    if view and (phase=="vote" or phase=="discussion") and view.role=="Harbinger" then
        hint="Q cycles guesses; E submits one for the selected guest. Guess: "
            ..role_name(self.rules.reference_roster[lan.guess or 1]).." / Energy "..(view.special and view.special.energy or 0)
    end
    if view and view.special and view.special.won then hint="Bodyguard personal win. Your charge survived." end
    if view and view.corruption and view.corruption>0 then headline=headline.."  /  Corruption "..view.corruption.."%" end
    w.status:set_text(headline)
    if view and view.silenced and (phase=="dawn" or phase=="discussion" or phase=="vote" or phase=="trial") then
        hint="You are silenced at this meeting. You can still vote."
    elseif view and (phase=="discussion" or phase=="vote") and (view.role=="Vigilante" or view.role=="Suppressor" or view.role=="Detainer") then
        hint="Pick a seat and use E for your role ability."
            ..(phase=="vote" and " Enter submits your ballot." or " Ballots open after discussion.")
    end
    if view and view.ballots then
        local list={}
        for _,row in ipairs(view.ballots) do
            if math.floor((row.voter-1)/6)==(lan.page or 0) then
                local target=row.skip and "Skip" or (row.target.." "..view.players[row.target].name)
                list[#list+1]=view.players[row.voter].name.." → "..target..(row.counted and "" or " (blocked)")
            end
        end
        if phase=="vote" or phase=="judgement" then
            evidence="JUDGE ONLY: "..(#list>0 and table.concat(list," / ") or "No ballots yet.")
        end
    end
    if view and view.body_reports and (phase=="discussion" or phase=="vote") and evidence=="" then
        evidence=view.body_reports.summary
    end
    if view and view.chat and #view.chat > 0 then
        local newest = view.chat[#view.chat]
        if evidence ~= "" then hint = hint .. "  " .. evidence end
        evidence = newest.name .. ": " .. newest.text
    end
    w.hint:set_text(hint)
    w.evidence:set_text(evidence)
    local pages=view and math.ceil(#view.players/6) or 1
    local controls=phase=="trial" and "Y  guilty / N  spare / T  chat" or "1-6  select / ENTER confirm"
    if pages>1 then controls=controls.." / TAB  page "..((lan.page or 0)+1).."/"..pages end
    if view and (view.mafia_chat or view.faction_chat) then controls=controls.." / F8  team chat" end
    w.controls:set_text(controls.." / ESC leave")
    w.action:set_text(action):set_enabled(enabled):set_fill(enabled and T.GOLD or T.FILL)
        :set_border(enabled and T.AMBER or T.EDGE, .8)
    local skip=phase=="vote" and view.skip_allowed and not (view.trial_mode and (view.my_vote or view.my_skip)) and view.players[seat].alive
    w.skip:set_text(phase=="trial" and "Spare" or (skip and "Skip vote"
        or (lan.practice and "Return to menu" or "Leave LAN"))):set_enabled(phase~="trial" or enabled)
        :set_fill(T.FILL):set_border(T.EDGE, .5)
    lan.valid, lan.can_confirm = valid, enabled
end

function Hud.lan_clock(self, view)
    local mode=self.lan and self.lan.practice and "PRACTICE" or "LAN"
    self.hud_widgets.phase:set_text(mode.."   /   DAY "..(view.day or 1).."   /   "..headings[view.phase])
end

return Hud
