-- Runtime-neutral Mirage rules. Only view/perception output is client-safe.
local Veil = {
    MAX_ENERGY = 100, COST = 30, RECHARGE = 6, COOLDOWN = 4,
    MAX_FEAR = 100, FEAR_PER_CAST = 35, DECAY = 3, GRACE = 12,
    SUPPRESSION = 5, DECOY_SECONDS = 5,
    CALM_MIND = .5, -- fear multiplier for targets with the Calm Mind perk (perks.lua)
}

function Veil.new(audited)
    return { now = 0, actors = {}, targets = {}, serial = 0, audited=audited==true }
end

function Veil.tick(state, dt)
    if type(dt) ~= "number" or dt ~= dt or dt <= 0 or dt == math.huge then return end
    state.now = state.now + dt
    for _, actor in pairs(state.actors) do
        actor.energy = math.min(Veil.MAX_ENERGY, actor.energy + Veil.RECHARGE * dt)
    end
    for id, target in pairs(state.targets) do
        local decay_dt = math.min(dt, math.max(0, state.now - target.decay_at))
        if not state.audited then target.fear = math.max(0, target.fear - Veil.DECAY * decay_dt) end
        if state.now >= target.decoy_until then target.decoy = nil end
        if target.fear == 0 and state.now >= target.suppressed_until then
            state.targets[id] = nil
        end
    end
end

local function stage(fear,audited)
    if audited then return math.floor(fear/25) end
    if fear >= 90 then return 3 end
    if fear >= 60 then return 2 end
    if fear >= 25 then return 1 end
    return 0
end

function Veil.cast(state, actor_id, target_id, players, positions, rng)
    local actor, target = players[actor_id], players[target_id]
    if actor_id == target_id or not actor or not actor.alive or not target or not target.alive then
        return false, 0, "invalid_target"
    end
    if Veil.suppressed(state, actor_id) then return false, 0, "suppressed" end
    local account = state.actors[actor_id] or { energy = Veil.MAX_ENERGY, next_cast = 0 }
    if state.now < account.next_cast then return false, 0, "cooldown" end
    if account.energy < Veil.COST then return false, 0, "energy" end
    account.energy, account.next_cast = account.energy - Veil.COST, state.now + Veil.COOLDOWN
    state.actors[actor_id] = account

    local effect = state.targets[target_id] or {
        fear = 0, decay_at = 0, decoy_until = 0, suppressed_until = 0, corrupted = false,
    }
    state.targets[target_id] = effect
    local before = stage(effect.fear,state.audited)
    local gain = state.audited and (target.role=="Doctor" and 50 or 25) or Veil.FEAR_PER_CAST
    if target.perk == "calm_mind" then gain = gain * Veil.CALM_MIND end
    effect.fear = math.min(Veil.MAX_FEAR, effect.fear + gain)
    effect.decay_at = state.now + Veil.GRACE
    local after = stage(effect.fear,state.audited)
    if before == 0 and after >= 1 then
        state.serial = state.serial + 1
        effect.cue = state.serial
    end
    if before < 2 and after >= 2 and positions and positions[target_id] then
        local p = positions[target_id]
        local angle = ((rng or math.random)(8) - 1) * math.pi / 4
        effect.decoy = { x = p.x + math.sin(angle) * 1.6, z = p.z + math.cos(angle) * 1.6 }
        effect.decoy_until = state.now + Veil.DECOY_SECONDS
    end
    local corruption = 0
    if not state.audited and before < 3 and after >= 3 then
        effect.suppressed_until = state.now + Veil.SUPPRESSION
        if not effect.corrupted then
            effect.corrupted = true
            corruption = 20
        end
    end
    return true, corruption
end

function Veil.suppressed(state, actor_id)
    local effect = state.targets[actor_id]
    return effect ~= nil and state.now < effect.suppressed_until
end

function Veil.cleanse(state, target_id)
    if not state.targets[target_id] then return false end
    state.targets[target_id] = nil
    return true
end

function Veil.corruption(state,players)
    local gain=0
    local tiers={2,3,5,7}
    if state.audited then
        for id,e in pairs(state.targets) do
            if players[id] and players[id].alive then gain=gain+(tiers[stage(e.fear,true)] or 0) end
        end
    end
    return gain
end

function Veil.speed(state,id)
    local e=state.targets[id]
    return state.audited and e and e.fear>=50 and .8 or 1
end

function Veil.view(state, viewer_id)
    local effect = state.targets[viewer_id]
    if not effect then return nil end
    -- Cue revision stays in snapshots for unreliable transport. Client plays
    -- each new revision just once. All data is anonymous and per viewer.
    local decoy = effect.decoy
    return {
        stage = stage(effect.fear,state.audited), cue = effect.cue,
        decoy = decoy and { x = decoy.x, z = decoy.z } or nil,
        suppressed = Veil.suppressed(state, viewer_id),
    }
end

-- Victim-only display aliases: pair seats from a stable rotation independent of
-- the current tier and of hidden roles. Keep seat/action IDs untouched. If one
-- partner becomes unavailable, restore that pair rather than reshuffling others.
function Veil.perception(state, players, viewer)
    local effect,player=state.targets[viewer],players[viewer]
    if not effect or not player or not player.alive then return nil end
    local tier=stage(effect.fear,state.audited)
    if tier<1 then return nil end
    local seed=(effect.cue or 0)*131+viewer*17
    if tier==1 then return {tier=tier,seed=seed} end
    local aliases,other={},{}
    for id,p in ipairs(players) do
        aliases[id]=p.name or ""
        if id~=viewer then other[#other+1]=id end
    end
    for i=0,#other-2,2 do
        local a=other[1+(seed+i)%#other]
        local b=other[1+(seed+i+1)%#other]
        if players[a].alive and players[b].alive and aliases[a]~="" and aliases[b]~="" then
            aliases[a],aliases[b]=aliases[b],aliases[a]
        end
    end
    return {tier=tier,aliases=aliases,seed=seed}
end

-- Display-only ASCII transformation. Punctuation, whitespace, numbers and
-- UTF-8 bytes are unchanged; the host chooses a stable sequence for each row.
function Veil.scramble(text,tier,sequence)
    if type(text)~="string" or type(tier)~="number" or tier<1 then return text end
    if type(sequence)~="number" or sequence~=sequence or math.abs(sequence)==math.huge then sequence=0 end
    local n=math.floor(sequence)%65521
    local threshold=tier>=4 and 100 or (tier>=3 and 70 or (tier>=2 and 40 or 13))
    return (text:gsub("[A-Za-z]",function(c)
        n=(n*25173+13849)%65521
        if n%100>=threshold then return c end
        local ascii=string.byte(c)
        local base=ascii<91 and 65 or 97
        return string.char(base+(ascii-base+1+math.floor(n/100)%25)%26)
    end))
end

return Veil
