local Hud = {}
local LABEL, BUTTON = "vetrace.ui.label", "vetrace.ui.button"
local PANEL = "vetrace.ui.panel"
local function role_name(role) return role=="Town" and "Civilian" or role end
local headings = {
    reveal = "ROLE ASSIGNMENT", roam = "FREE ROAM", night = "LIGHTS OUT",
    dawn = "FIRST LIGHT", discussion = "DISCUSSION", vote = "AT THE TABLE", trial = "ON TRIAL", verdict = "THE VERDICT",
    ended = "ROUND COMPLETE", judgement = "TIEBREAK",
}

function Hud.actor(name)
    return assert(Scene.find_by_name(name), "Missing scene actor: " .. name)
end

function Hud.component(actor, id)
    return assert(actor:get_component(id), "Missing scene component: " .. id)
end

local function write(self, name, value)
    local data = self.labels[name]
    if data.text ~= value then data.text = value end
end

local function button(actor, title, enabled)
    local data = Hud.component(actor, BUTTON)
    data.text, data.enabled = title, enabled==true
end

local function hide_button(actor, hidden)
    Hud.component(actor, "vetrace.render.material").alpha = hidden and 0 or 1
    local style = Hud.component(actor, "vetrace.ui.visual_style")
    style.border_alpha = hidden and 0 or 0.5
    style.shadow_alpha = hidden and 0 or 0.3
end

function Hud.menu(self)
    if self.role_page==1 then return self.rules.advanced_roles end
    if self.role_page==2 then return self.rules.realm_roles end
    if self.role_page==3 then return {table.unpack(self.rules.extra_roles,1,4)} end
    if self.role_page==4 then return {table.unpack(self.rules.extra_roles,5,6)} end
    return self.rules.roles
end

function Hud.ready(self)
    self.seats, self.labels, self.table_widgets = {}, {}, {}
    for index = 1, #self.rules.guests do
        local actor = Hud.actor("Seat " .. index)
        self.seats[index] = actor
        self.table_widgets[#self.table_widgets + 1] = actor
    end
    for _, name in ipairs({ "phase", "heading", "status", "role", "hint", "evidence", "controls",
        "field clock", "field status", "field target", "crosshair", "blackout" }) do
        local actor = Hud.actor("HUD " .. name)
        self.labels[name] = Hud.component(actor, LABEL)
    end
    self.action, self.skip = Hud.actor("Primary action"), Hud.actor("Secondary action")
    self.table_widgets[#self.table_widgets + 1] = self.action
    self.table_widgets[#self.table_widgets + 1] = self.skip
    self.table_panel = Hud.component(Hud.actor("Round console"), PANEL)
    self.table_style = Hud.component(Hud.actor("Round console"), "vetrace.ui.visual_style")
    self.field_panel = Hud.component(Hud.actor("Field console"), PANEL)
    self.black_panel = Hud.component(Hud.actor("Blackout screen"), PANEL)
    self.tint_panel = Hud.component(Hud.actor("Feedback tint"), PANEL)
    self.props_actors={}
    for i=1,6 do self.props_actors[i]=Hud.actor("Veil prop "..i) end
    self.peel_actors={}
    for i=1,4 do self.peel_actors[i]={actor=Hud.actor("Banana peel "..i)} end
    self.illusion_actor=Hud.actor("Veil illusion")
    Hud.component(Hud.actor("HUD brand"),LABEL).text = "LAST LANTERN   /   " .. string.upper(self.map.label) .. "   /   V0.14.0"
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

function Hud.field(self, on)
    for _, actor in ipairs(self.table_widgets) do hide_button(actor, on) end
    self.table_panel.alpha = on and 0 or 0.96
    self.table_style.border_alpha = on and 0 or 0.5
    self.table_style.shadow_alpha = on and 0 or 0.3
    self.field_panel.alpha = on and 0.92 or 0
    if on then
        for _, name in ipairs({ "heading", "status", "role", "hint", "evidence", "controls" }) do write(self, name, "") end
        for _, seat in ipairs(self.seats) do button(seat, "", false) end
        button(self.action, "", false)
        button(self.skip, "", false)
    else
        for _, name in ipairs({ "field clock", "field status", "field target", "crosshair", "blackout" }) do
            write(self, name, "")
        end
        self.black_panel.alpha = 0
        self.tint_panel.alpha = 0
    end
end

function Hud.table(self)
    Hud.field(self, false)
    local round = self.round
    local phase = round and round.phase
    write(self, "phase", phase and ("DAY " .. round.day .. "   /   " .. headings[phase]) or "OFFLINE PLAYTEST   /   09")
    write(self, "heading", phase and headings[phase] or "Take a seat.")
    write(self, "status", round and round.summary or "Pick a role or take a random seat. Use − / + to size the room, or K to change the rules.")
    write(self, "controls", "1-6  select seat     /     ENTER  confirm     /     SPACE  pass")
    local hint, evidence = "", ""
    local action, skip = "Deal random role", "—"
    local action_enabled, skip_enabled, valid = true, false, {}
    if not round then
        hint = (({[0]="CLASSIC ROLES","MEETING ROLES","REALM ROLES","VEIL PRACTICE","OBJECT PRACTICE"})[self.role_page or 0]) ..
            "  /  Tab role pages  /  R Tracker  /  M sound  /  F9 "
            ..(self.graphics_baseline and "restore quality" or "performance mode")
        skip, skip_enabled = "Play Tracker", true
        for i, actor in ipairs(self.seats) do
            local menu=Hud.menu(self)
            local title = i <= #menu and (i .. "   " .. role_name(menu[i]))
                or ((i==5 and "5   Host LAN") or (i==6 and "6   Join LAN") or "—")
            button(actor, title, i<=#menu or i>=5)
        end
        write(self, "role", ("LOCAL GAME   /   "..(self.room_size or 6).." SEATS   /   "..(self.trial_mode~=false and "TRIALS" or "STANDARD")))
        if self.perks and self.loadout then
            evidence="PERKS  P / O / I   "..self.perks.loadout_line(self.loadout)
            if self.profile then evidence=evidence.."   /   "..self.profile.credits.."c   /   B shop" end
        end
        if self.modifiers and self.modifier_set then
            write(self,"controls",self.modifiers.menu_line(self.modifier_set,self.modifier_cursor))
        end
    else
        local player = round.players[1]
        write(self, "role", player.alive and ("YOUR ROLE   /   " .. string.upper(role_name(player.role))) or "SPECTATING   /   ELIMINATED")
        for _, id in ipairs(phase=="judgement" and round.judge_targets or round:targets(1,phase)) do valid[id] = true end
        for id, actor in ipairs(self.seats) do
            local guest = round.players[id]
            local known = phase == "ended" and (" / " .. role_name(guest.role)) or ""
            local state = not guest.alive and "  OUT" or (self.picked == id and "  *" or "")
            button(actor, id .. "  " .. guest.name .. state .. known, valid[id] == true)
        end
        if phase == "reveal" then
            local descriptions = {
                Mafia = "At night, strike up close with E or hold a guest in your sights after Q for a loud shot. G activates a blackout for cover.",
                Doctor = "At night, aim at a downed guest up close and press T before their revive timer expires.",
                Detective = "Press V at night for charge-limited vision that reveals anonymous footsteps.",
                Town = "Explore before night. Watch the guests and vote out the Mafia.",
                Tracker = "At night, aim and press E to mark a guest. At dawn you'll learn if they acted.",
            }
            hint, action = descriptions[player.role] or self.rules.role_help[player.role], "Enter the map"
        elseif phase == "dawn" then
            evidence = round.private_report and ("PRIVATE CHECK: " .. round.private_report) or ""
            hint, action = "Listen to the other guests and decide who to vote for.", "Open discussion"
        elseif phase == "vote" then
            local lines = {}
            for _, report in ipairs(round.reports) do
                if report.voter~=round.silenced then
                    lines[#lines + 1] = round.players[report.voter].name .. " suspects " .. round.players[report.target].name
                end
            end
            evidence = table.concat(lines, "   /   ")
            hint = round.private_report and ("PRIVATE CHECK: " .. round.private_report)
                or "Most votes wins. A tie lets everyone stay."
            if player.role=="Suppressor" or player.role=="Vigilante" or player.role=="Detainer" then
                hint="Pick a seat. E uses your role ability; Enter submits a regular ballot."
            end
            action = self.picked and ("Vote " .. round.players[self.picked].name) or "Continue"
            action_enabled, skip_enabled = not next(valid) or self.picked ~= nil, next(valid) ~= nil
            if skip_enabled then skip = "Abstain" end
        elseif phase == "judgement" then
            local lines={}
            for _, row in ipairs(round.meeting_api.private_ballots(round.meeting,round.players,1) or {}) do
                lines[#lines+1]=round.players[row.voter].name.." → "..round.players[row.target].name
                    ..(row.counted and "" or " (suppressed)")
            end
            hint,evidence="Pick a tied guest or pass. These ballots are visible only to you.",table.concat(lines," / ")
            action=self.picked and ("Decide: "..round.players[self.picked].name) or "Pick a tied guest"
            action_enabled,skip_enabled,skip=self.picked~=nil,true,"Pass tie"
        elseif phase == "verdict" then
            hint, action = "Explore the map again before night.", "Return to the map"
        elseif phase == "ended" then
            hint, action = round.winner .. " wins. All roles are revealed below.", "Play again"
        end
    end
    write(self, "hint", hint)
    write(self, "evidence", evidence)
    button(self.action, action, action_enabled)
    button(self.skip, skip, skip_enabled)
    self.valid, self.action_enabled, self.skip_enabled = valid, action_enabled, skip_enabled
end

function Hud.update_field(self, seconds, emp, blind, hint, target, role, effect, caption, vision, show_clock)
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
        write(self,"blackout","")
    elseif blind then
        write(self,"blackout",caption or (show_clock==false and "EMP BLACKOUT" or ("EMP BLACKOUT   /   "..math.ceil(emp).."s")))
        if not caption then target="" end
    else
        write(self, "blackout", "")
    end
    if self.round then write(self, "phase", "DAY " .. self.round.day .. "   /   " .. headings[phase]) end
    local private_role = role or (self.round and self.round.players[1].role)
    write(self, "field clock", clock .. (emp>0 and (show_clock==false and "     /     EMP ACTIVE" or ("     /     EMP  "..math.ceil(emp).."s")) or "")
        .. (private_role and ("     /     " .. string.upper(role_name(private_role))) or ""))
    write(self, "field status", status)
    write(self, "field target", target or "")
    write(self, "crosshair", blind and "" or ((target and target ~= "") and "×" or "+"))
end

function Hud.terror(self,tier,time)
    local tint=self.tint_panel
    local wave=.5+.5*math.sin(time*2.1)
    tint.background.x,tint.background.y,tint.background.z=.08,.025,.12
    tint.alpha=math.max(tint.alpha,(tier==4 and .32 or .18)+.07*wave)
    -- Tell update_field it needs to restore the ordinary feedback color.
    self.last_tint_color=nil
end

function Hud.address(self, mode, address, problem)
    Hud.field(self, false)
    write(self, "phase", "PRIVATE LAN   /   SETUP")
    write(self, "role", "TRUSTED LOCAL NETWORK ONLY")
    write(self, "heading", mode == "host" and "Host a LAN match" or "Join a LAN match")
    write(self, "status", "Address: " .. (address == "" and "127.0.0.1:28842 (default)" or address) .. "  |")
    write(self, "hint", problem or (mode == "host"
        and "Use this PC’s private IPv4 and a port. 127.0.0.1 is for this PC only."
        or "Use the address shown on the host’s lobby. IPv4 addresses only."))
    write(self, "evidence", mode=="host" and ((self.room_size or 6).." seats (6–20)   /   K: "..
        (self.trial_mode~=false and "Trials" or "Standard").."   /   Example: 192.168.1.25:28842")
        or "Example: 192.168.1.25:28842")
    write(self, "controls", "TYPE  address   /   BACKSPACE  delete   /   ENTER  connect   /   ESC  back")
    for _, seat in ipairs(self.seats) do button(seat, "—", false) end
    if mode=="host" then
        local n=self.room_size or 6
        button(self.seats[1],"−  Remove seat",n>6)
        button(self.seats[2],"+  Add seat",n<self.rules.MAX_SEATS)
        button(self.seats[3],self.trial_mode~=false and "K   Trials" or "K   Standard",true)
    end
    button(self.action, mode == "host" and "Open lobby" or "Connect", true)
    button(self.skip, "Back", true)
end

-- Perk shop: today's offers on seats 1-3, the daily reward on seat 4.
function Hud.shop(self)
    Hud.field(self, false)
    local P, perks, profile, day = self.progress, self.perks, self.profile, self.today
    local offers = P.shop(perks, day)
    local shop = self.shop
    write(self, "phase", "PERK SHOP   /   " .. (day and "NEW OFFERS EVERY UTC DAY" or "NO CLOCK: DAILY RESET OFF"))
    write(self, "heading", "Perk Shop")
    write(self, "role", "CREDITS   " .. profile.credits .. "   /   DAILY STREAK   " .. (profile.streak or 0))
    for i, actor in ipairs(self.seats) do
        local id = offers[i]
        if id then
            local perk = perks.get(id)
            local tag = P.owns(profile, id) and "OWNED" or (P.price(id) .. "c")
            button(actor, i .. "   " .. perk.name .. "   " .. tag, true)
        elseif i == #offers + 1 then
            local amount = P.can_claim(profile, day) and P.daily_amount(profile, day)
            button(actor, i .. "   " .. (amount and ("Daily reward  +" .. amount .. "c") or "Daily reward claimed"), amount ~= nil and amount ~= false)
        else
            button(actor, "—", false)
        end
    end
    local picked = shop.picked and offers[shop.picked]
    local perk = picked and perks.get(picked)
    if perk then
        local factions = {}
        for _, faction in ipairs(perks.FACTIONS) do
            if perk.factions[faction] then factions[#factions + 1] = faction end
        end
        write(self, "status", perk.name .. " (" .. table.concat(factions, " / ") .. "): " .. perk.text)
    else
        write(self, "status", "Earn credits by finishing matches: " .. P.MATCH_CREDITS .. " to play, +" .. P.WIN_CREDITS
            .. " for a win, +" .. P.SURVIVE_CREDITS .. " for surviving.")
    end
    write(self, "hint", shop.notice or "Pick an offer to read it, then Enter to buy. Bought perks join your P / O / I loadout.")
    write(self, "evidence", "PERKS  " .. perks.loadout_line(profile.loadout))
    write(self, "controls", "1-" .. (#offers + 1) .. "  select     /     ENTER  buy or claim     /     B or ESC  back")
    local enabled = picked ~= nil and not P.owns(profile, picked) and profile.credits >= P.price(picked)
    button(self.action, picked and (P.owns(profile, picked) and "Owned" or ("Buy for " .. P.price(picked) .. "c")) or "Pick an offer", enabled)
    button(self.skip, "Back", true)
end

function Hud.lan_table(self, lan, view, seat)
    Hud.field(self, false)
    local phase = view and view.phase or "lobby"
    write(self, "phase", (lan.practice and "ROLE PRACTICE   /   " or "PRIVATE LAN   /   ") .. string.upper(phase))
    local role = view and view.role
    write(self, "role", role and ("YOUR ROLE   /   " .. string.upper(role_name(role))
        .. (view.realm and view.realm.victory and "   /   PERSONAL WIN" or "")) or ("LAN   /   " .. string.upper(lan.mode)))
    local accused=view and view.trial_target and view.players[view.trial_target]
    write(self, "heading", accused and (accused.name.." is on trial") or (headings[phase] or "LAN lobby"))
    local headline = "Address: " .. lan.link.address
    if not view then
        headline = headline .. (lan.mode=="host" and "   /   Opening lobby..." or "   /   Waiting for host...")
    elseif phase ~= "lobby" then
        headline = view.summary or ""
    end
    write(self, "status", headline)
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
            hint = "Waiting for the LAN host. Everyone needs v0.14.0."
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
    for i, actor in ipairs(self.seats) do
        local id=(lan.page or 0)*6+i
        local guest = view and view.players[id]
        local title = guest and (i .. "  " .. guest.name) or "—"
        if guest and phase == "lobby" then
            title = title .. (guest.connected and " / Player" or " / Bot")
        elseif guest then
            if not guest.alive then title = title .. "  OUT" end
            if phase == "ended" and guest.role then title = title .. " / " .. role_name(guest.role) end
            if view and id==view.trial_target then title=title.." / ACCUSED" end
            if lan.picked == id then title = title .. "  *" end
        end
        button(actor, title, valid[id] == true)
    end
    if view and (phase=="vote" or phase=="discussion") and view.role=="Harbinger" then
        hint="Q cycles guesses; E submits one for the selected guest. Guess: "
            ..role_name(self.rules.reference_roster[lan.guess or 1]).." / Energy "..(view.special and view.special.energy or 0)
    end
    if view and view.special and view.special.won then hint="Bodyguard personal win. Your charge survived." end
    if view and view.corruption and view.corruption>0 then headline=headline.."  /  Corruption "..view.corruption.."%" end
    write(self,"status",headline)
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
    write(self, "hint", hint)
    write(self, "evidence", evidence)
    local pages=view and math.ceil(#view.players/6) or 1
    local controls=phase=="trial" and "Y  guilty / N  spare / T  chat" or "1-6  select / ENTER confirm"
    if pages>1 then controls=controls.." / TAB  page "..((lan.page or 0)+1).."/"..pages end
    if view and (view.mafia_chat or view.faction_chat) then controls=controls.." / F8  team chat" end
    write(self, "controls", controls.." / ESC leave")
    button(self.action, action, enabled)
    local skip=phase=="vote" and view.skip_allowed and not (view.trial_mode and (view.my_vote or view.my_skip)) and view.players[seat].alive
    button(self.skip,phase=="trial" and "Spare" or (skip and "Skip vote"
        or (lan.practice and "Return to menu" or "Leave LAN")),phase~="trial" or enabled)
    lan.valid, lan.can_confirm = valid, enabled
end

function Hud.lan_clock(self, view)
    local mode=self.lan and self.lan.practice and "PRACTICE" or "LAN"
    write(self,"phase",mode.."   /   DAY "..(view.day or 1).."   /   "..headings[view.phase])
end

return Hud
