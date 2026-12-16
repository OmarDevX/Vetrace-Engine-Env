-- The window and inputs are game mechanics only. Time comes from the host/update loop.
local Encounter = {
    NIGHT_SECONDS = 35, AUDITED_NIGHT_SECONDS = 90, AFTER_ATTACK_SECONDS = 15,
    EMP_SECONDS = 8, REVIVE_SECONDS = 10,
}

function Encounter.new(round, reference, audited)
    local duration = audited == true and Encounter.AUDITED_NIGHT_SECONDS or Encounter.NIGHT_SECONDS
    return {
        round = round, day = round.day, remaining = duration, duration = duration,
        audited = audited == true,
        emp_remaining = 0, used = false, eliminated = false, elapsed = 0,
        target = nil, protection = nil, downed = nil, blocked = nil,
        reference = reference == true, revive_remaining = 0, revived = false,
    }
end

local function is_night(state)
    return state.round.phase == "night" and state.round.day == state.day
end

local function active_night(state)
    return is_night(state) and state.remaining > 0
end

function Encounter.tick(state, dt)
    if not is_night(state) then
        state.emp_remaining = 0
        return
    end
    if type(dt) ~= "number" or dt ~= dt or dt <= 0 then return end
    local consumed = math.min(state.remaining, dt)
    state.elapsed = state.elapsed + consumed
    state.remaining = state.remaining - consumed
    state.emp_remaining = math.max(0, math.min(state.remaining, state.emp_remaining - consumed))
    state.revive_remaining = math.max(0, state.revive_remaining - consumed)
end

local function living_mafia(state, actor_id)
    local actor = state.round.players[actor_id]
    return actor and actor.alive and actor.role == "Mafia"
end

function Encounter.activate(state, actor_id)
    if not active_night(state) or state.used or not living_mafia(state, actor_id) then
        return false
    end
    state.used = true
    state.emp_remaining = math.min(Encounter.EMP_SECONDS, state.remaining)
    return true
end

function Encounter.blinded(state, actor_id)
    -- Spectators cannot see who uses the blackout either.
    local actor = state.round.players[actor_id]
    local sees = actor and actor.alive and (actor.role=="Mafia" or actor.role=="Witch")
    return active_night(state) and state.emp_remaining > 0 and not sees
end

-- Role controllers validate who chose the shield. Its outcome freezes with the strike.
function Encounter.set_protection(state, id)
    if not active_night(state) or state.eliminated then return false end
    if id ~= nil then
        local player = state.round.players[id]
        if not player or not player.alive then return false end
    end
    state.protection = id
    return true
end

function Encounter.strike(state, actor_id, target_id, reachable)
    if not active_night(state) or (not state.reference and state.emp_remaining <= 0) or state.eliminated
        or not living_mafia(state, actor_id) or reachable ~= true then
        return false
    end
    local target = state.round.players[target_id]
    if not target or not target.alive or target.role == "Mafia" or target.role == "Witch" then return false end
    state.eliminated = true -- One committed attempt; the roll is frozen now.
    state.blocked = target_id == state.protection
    state.downed = not state.blocked and target_id or nil
    state.target = target_id
    if state.audited then
        state.remaining = math.min(state.remaining, Encounter.AFTER_ATTACK_SECONDS)
    end
    if state.downed then state.revive_remaining = math.min(Encounter.REVIVE_SECONDS,state.remaining) end
    return true
end

function Encounter.revive(state, doctor, target, reachable)
    local player = state.round.players[doctor]
    if not active_night(state) or not state.reference or doctor == target or state.downed ~= target
        or state.revive_remaining <= 0 or reachable ~= true or not player or not player.alive
        or player.role ~= "Doctor" or Encounter.blinded(state,doctor) then return false end
    state.downed, state.revive_remaining, state.revived = nil, 0, true
    return true
end

return Encounter
