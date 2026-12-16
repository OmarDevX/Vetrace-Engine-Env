-- Authoritative round state; no UI, timing or transport dependencies.
local Round = {}

Round.roles = { "Mafia", "Doctor", "Detective", "Town" }
Round.shuffle_roles = { "Mafia", "Doctor", "Detective", "Town", "Tracker" }
Round.advanced_roles = { "Judge", "Suppressor", "Vigilante", "Witch" }
Round.realm_roles = { "Detainer", "Jester" }
Round.extra_roles = { "Bodyguard", "Harbinger", "Mirage", "Poisoner", "Saboteur", "Janitor" }
Round.reference_roster = { "Town","Detainer","Detective","Doctor","Janitor","Judge","Suppressor",
    "Vigilante","Mafia","Witch","Harbinger","Mirage","Poisoner","Saboteur","Jester","Bodyguard" }
Round.guests = { "You", "Mara", "Ivo", "Nell", "Rook", "Sable" }
Round.gallery = {"Ash","Clove","Lark","Fenn","Wren","Moss","Jade","Ember","Vale","Cove","Briar","Reed","Opal","Pike"}
Round.MAX_SEATS = 20
function Round.guest_name(id)
    return Round.guests[id] or Round.gallery[id-#Round.guests]
end
Round.role_help = {
    Mafia = "Down one guest a night: E strikes up close, or Q aims a loud shot from range. Survive until your faction has parity.",
    Doctor = "Revive a downed guest at close range. You cannot revive yourself.",
    Detective = "Switch on night vision to follow anonymous footprints, even during an EMP.",
    Tracker = "Mark one other living guest. At dawn learn privately whether they acted, not their role.",
    Town = "You have no night action. Read the discussion and vote out the Mafia.",
    Judge = "If the vote ties, privately review the ballots and decide between tied guests.",
    Suppressor = "At the meeting, select a guest and press E to remove that guest’s ballot.",
    Vigilante = "At the meeting, select a guest and press E for your one intervention. A wrong faction costs you too.",
    Witch = "At night, aim at a guest and press E to silence their chat at the next meeting.",
    Detainer = "At the meeting select a guest and press E to isolate them during the next night.",
    Jester = "Win personally by being voted out. Pick one living guest for revenge on the following night.",
}

local function shuffle(items, rng)
    for i = #items, 2, -1 do
        local j = rng(i)
        items[i], items[j] = items[j], items[i]
    end
end

-- Expanded rooms keep multiple Town information roles without replacing all
-- civilians. Mafia and Witch share a single team attack and EMP per night.
-- Minimum seat counts for each card, in shipped 12/20-seat deck order.
-- Keep two ordinary Town cards in every expanded deck.
local expanded_cards = {
    {"Mafia",7}, {"Mafia",11}, {"Doctor",7}, {"Detective",7}, {"Judge",7},
    {"Witch",8}, {"Town",7}, {"Town",7}, {"Detainer",7}, {"Janitor",9},
    {"Saboteur",10}, {"Mirage",12},
    {"Mafia",16}, {"Doctor",13}, {"Vigilante",14}, {"Suppressor",15},
    {"Poisoner",17}, {"Harbinger",19}, {"Jester",18}, {"Bodyguard",20},
}

local function expanded_deck(size)
    local deck = {}
    for _, entry in ipairs(expanded_cards) do
        if size >= entry[2] then deck[#deck+1] = entry[1] end
    end
    return deck
end

local function known_role(role)
    if role == "Tracker" then return true end
    for _, name in ipairs(Round.reference_roster) do
        if role == name then return true end
    end
    return false
end

function Round.new(role, rng, variant, size)
    rng = rng or math.random
    if size == nil then size = #Round.guests end
    assert(type(size) == "number" and size >= #Round.guests and size <= Round.MAX_SEATS
        and size == math.floor(size), "Unsupported seat count")
    assert(role == nil or known_role(role), "Unknown role")
    local deck = { "Mafia", "Doctor", "Detective", "Town", "Town", "Town" }
    if variant == "shuffle" then deck[#deck] = "Tracker" end
    if variant=="parity" or variant=="full" then
        local options={"Judge","Suppressor","Vigilante","Witch","Detainer","Jester"}
        if variant=="full" then for _,name in ipairs(Round.extra_roles) do options[#options+1]=name end end
        deck[#deck]=options[rng(#options)]
    end
    if role=="Tracker" then deck[#deck]="Tracker" end
    for _, advanced in ipairs(Round.advanced_roles) do
        if role == advanced then deck[#deck] = role; break end
    end
    for _, special in ipairs(Round.realm_roles) do
        if role==special then deck[#deck]=role; break end
    end
    if variant=="full" then
        for _,special in ipairs(Round.extra_roles) do if role==special then deck[#deck]=role; break end end
    end
    if variant=="full" then
        local featured=deck[#deck]
        if featured=="Janitor" then deck[#deck-1]="Saboteur"
        elseif featured=="Saboteur" or featured=="Poisoner" then deck[#deck-1]="Janitor" end
    end
    if size > #Round.guests then deck = expanded_deck(size) end
    if role then
        local present = false
        for _, card in ipairs(deck) do if card == role then present = true; break end end
        if not present then
            for i = #deck, 1, -1 do
                if deck[i] == "Town" then deck[i] = role; break end
            end
        end
    end
    assert(#deck==size,"Unsupported seat count")
    if role then
        for i, card in ipairs(deck) do
            if card == role then table.remove(deck, i); break end
        end
        assert(#deck == size - 1, "Unknown role")
    end
    shuffle(deck, rng)
    if role then table.insert(deck, 1, role) end
    local self = {
        players = {}, phase = "reveal", day = 1, rng = rng,
        checks = {}, bot_checks = {}, reports = {}, ballots = {},
        summary = "Keep your role secret. The lantern goes out when you start.",
    }
    for name, method in pairs(Round) do
        if name ~= "new" and type(method) == "function" then self[name] = method end
    end
    for i=1,size do
        self.players[i] = { name = Round.guest_name(i), role = deck[i], alive = true }
    end
    return self
end

function Round.faction(role)
    if role=="Jester" or role=="Bodyguard" then return "Neutral" end
    if role=="Harbinger" or role=="Mirage" or role=="Poisoner" or role=="Saboteur" then return "Veil" end
    return (role=="Mafia" or role=="Witch") and "Mafia" or "Town"
end

function Round:targets(actor_id, phase)
    local out, actor = {}, self.players[actor_id]
    if not actor or not actor.alive then return out end
    if phase=="night" and self.realm_api and self.realm_api.isolated(self.realm,actor_id) then return out end
    for id, player in ipairs(self.players) do
        if player.alive and not (phase=="night" and self.realm_api and self.realm_api.isolated(self.realm,id)) then
            if phase == "vote" and id ~= actor_id then
                out[#out + 1] = id
            elseif phase == "night" and (
                actor.role == "Doctor"
                or ((actor.role == "Detective" or actor.role == "Tracker" or actor.role == "Witch") and id ~= actor_id)
                or (actor.role == "Mafia" and Round.faction(player.role) ~= "Mafia")
            ) then
                out[#out + 1] = id
            end
        end
    end
    return out
end

local function has(list, value)
    for _, item in ipairs(list) do if item == value then return true end end
    return false
end

function Round:check_winner()
    local mafia,town,veil = 0,0,0
    for _, player in ipairs(self.players) do
        if player.alive then
            local faction=Round.faction(player.role)
            if faction=="Mafia" then mafia=mafia+1 elseif faction=="Town" then town=town+1
            elseif faction=="Veil" then veil=veil+1 end
        end
    end
    if self.audited_veil then
        if mafia==0 then self.winner="Town"
        elseif mafia>town then self.winner="Mafia"
        elseif veil>0 and (self.corruption or 0)>=100 then self.winner="Veil" end
        return self.winner
    end
    if veil>0 and (self.corruption or 0)>=100 then self.winner="Veil"
    elseif mafia==0 and veil==0 then self.winner="Town"
    elseif veil==0 and mafia>=town then self.winner="Mafia" end
    return self.winner
end

function Round.activity_report(name, active)
    return name .. (active and " was active overnight." or " showed no night activity.")
end

function Round:resolve_night(target, encounter, attacked, physical_blocked, usage)
    local guarded, marked
    self.silenced, self.hex_choice = nil, nil
    local active = {}
    for id, value in pairs(usage or {}) do if value == true then active[id] = true end end
    for id, actor in ipairs(self.players) do
        local options = self:targets(id, "night")
        local choice = id == 1 and target or nil
        if (encounter and actor.role == "Mafia") or (self.reference_rules and actor.role=="Detective")
            or (physical_blocked ~= nil and actor.role == "Doctor") then
            choice = nil -- The physical encounter already supplied the attack/shield outcome.
        elseif id ~= 1 and #options > 0 then
            choice = options[self.rng(#options)]
        end
        if encounter and attacked and actor.alive and actor.role == "Mafia" then active[id] = true end
        if choice then
            local selected = self.players[choice]
            if actor.role == "Mafia" then attacked, active[id] = choice, true
            elseif actor.role == "Doctor" and physical_blocked == nil then guarded, active[id] = choice, true
            elseif actor.role == "Tracker" and id == 1 then marked = choice
            elseif actor.role == "Witch" then
                active[id], self.silenced = true, choice
                if id==1 then self.hex_choice=choice end
            elseif actor.role == "Detective" then
                active[id] = true
                local reports = id == 1 and self.checks or self.bot_checks
                reports[choice] = Round.faction(selected.role)=="Mafia" and "Mafia" or "Not Mafia"
                if id == 1 then
                    self.private_report = selected.name .. ": " .. reports[choice] .. "."
                end
            end
        end
    end
    local blocked = physical_blocked == true or (physical_blocked == nil and attacked == guarded)
    if attacked and not blocked then
        local victim = self.players[attacked]
        victim.alive = false
        self.summary = victim.name .. (attacked == 1 and " were" or " was")
            .. " eliminated. Role: " .. victim.role .. "."
    elseif attacked then
        self.summary = "Everyone survived. The Doctor stopped the attack."
    else
        self.summary = "Everyone survived. No attack was made."
    end
    if self.hex_choice and self.players[1].alive then
        self.private_report = self.players[self.hex_choice].name .. " is silenced at this meeting."
    end
    if marked and self.players[1].alive then
        self.private_report = Round.activity_report(self.players[marked].name, active[marked])
    end
    self.phase = self:check_winner() and "ended" or "dawn"
end

function Round:finish_encounter(mafia_target, player_card_target, physical_blocked, usage)
    if self.phase ~= "night" then return false end
    local player = self.players[1]
    if player_card_target ~= nil and (not player or
        (player.role ~= "Doctor" and player.role ~= "Detective" and player.role ~= "Tracker" and player.role ~= "Witch")
        or not has(self:targets(1, "night"), player_card_target)) then
        return false
    end
    if mafia_target ~= nil then
        local victim = self.players[mafia_target]
        if not victim or not victim.alive or Round.faction(victim.role)=="Mafia" then return false end
    end
    self.private_report = nil
    self:resolve_night(player_card_target, true, mafia_target, physical_blocked, usage)
    return true
end

function Round:build_reports()
    self.reports = {}
    for id, actor in ipairs(self.players) do
        local options = self:targets(id, "vote")
        if id ~= 1 and #options > 0 then
            local pick
            if actor.role == "Detective" then
                for _, other in ipairs(options) do
                    if self.bot_checks[other] == "Mafia" then pick = other; break end
                end
            end
            if not pick then
                local candidates = {}
                for _, other in ipairs(options) do
                    if actor.role ~= "Detective" or self.bot_checks[other] ~= "Not Mafia" then
                        candidates[#candidates + 1] = other
                    end
                end
                if #candidates == 0 then candidates = options end
                pick = candidates[self.rng(#candidates)]
            end
            self.reports[#self.reports + 1] = { voter = id, target = pick }
        end
    end
end

function Round:resolve_vote(target)
    local totals = {}
    self.ballots = {}
    local function record(voter, pick)
        totals[pick] = (totals[pick] or 0) + 1
        self.ballots[#self.ballots + 1] = { voter = voter, target = pick }
    end
    if target then record(1, target) end
    for _, vote in ipairs(self.reports) do record(vote.voter, vote.target) end
    local leader, top, tied = nil, 0, false
    for id, total in pairs(totals) do
        if total > top then leader, top, tied = id, total, false
        elseif total == top then tied = true end
    end
    if self.meeting_api then
        local votes={}
        for _, b in ipairs(self.ballots) do votes[b.voter]=b.target end
        local tally=self.meeting_api.tally(self.meeting,self.players,votes)
        if #tally.tied>1 then
            for id, p in ipairs(self.players) do
                if p.alive and p.role=="Judge" then
                    if id==1 then
                        self.phase, self.judge_targets, self.summary="judgement",tally.tied,"The vote tied. The Judge may break the tie."
                        return
                    end
                    local choice=tally.tied[self.rng(#tally.tied)]
                    self.meeting_api.judge(self.meeting,self.players,id,choice)
                    self:finalize_vote(choice,false)
                    return
                end
            end
        end
        self:finalize_vote(tally.leader,#tally.tied>1)
        return
    end
    self:finalize_vote(not tied and leader or nil,tied)
end

function Round:finalize_vote(leader,tied)
    if leader then
        local victim = self.players[leader]
        local personal=self.realm_api and self.realm_api.vote_out(self.realm,self.day,self.players,leader)
        victim.alive = false
        self.summary = victim.name .. (leader == 1 and " were" or " was")
            .. " voted out. Role: " .. victim.role .. "." .. (personal and " Jester claimed a personal win." or "")
    elseif tied then
        self.summary = "The vote tied. No one was eliminated."
    else
        self.summary = "No ballots were cast. No one was eliminated."
    end
    self.phase = self:check_winner() and "ended" or "verdict"
end

function Round:advance(target)
    if self.phase == "ended" then return false end
    if target ~= nil and self.phase ~= "judgement" and not has(self:targets(1, self.phase), target) then
        return false
    end
    if self.phase == "reveal" then
        self.phase = "night"
        self.summary = "Night has fallen. Make your choice."
    elseif self.phase == "night" then
        self.private_report = nil
        self:resolve_night(target)
    elseif self.phase == "dawn" then
        self:build_reports()
        if self.meeting_api then
            self.meeting_api.begin(self.meeting)
            for id,p in ipairs(self.players) do
                if id~=1 and p.alive and p.role=="Suppressor" then
                    local choices=self:targets(id,"vote")
                    if #choices>0 then self.meeting_api.suppress(self.meeting,self.players,id,choices[self.rng(#choices)]) end
                end
            end
        end
        self.phase = "vote"
    elseif self.phase == "vote" then
        self:resolve_vote(target)
    elseif self.phase == "judgement" then
        local result=self.meeting_api.judge(self.meeting,self.players,1,target)
        if not result then return false end
        self:finalize_vote(result.leader,not result.leader)
    elseif self.phase == "verdict" then
        self.day = self.day + 1
        self.phase = "night"
        self.summary = "Night has fallen again. Make your choice."
    end
    return true
end

return Round
