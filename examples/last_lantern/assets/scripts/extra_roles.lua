-- Provisional extra roles. This is match-scoped authority and deliberately
-- does not apply eliminations, resource corruption, or network projections.
local Extra = { GUESS_COST = 3, GUESS_HIT = 20, GUESS_MISS = -10 }

local function alive(players, id)
    local p = players[id]
    return p and p.alive == true
end

local function is_role(players, id, role)
    return alive(players, id) and players[id].role == role
end

local function energy_option(value, default)
    if type(value) ~= "number" or value ~= value or value < 0 or value > 100 then return default end
    return math.floor(value)
end

function Extra.new(players, opts)
    opts = opts or {}
    local rng = opts.rng or math.random
    local cap = energy_option(opts.energy_cap, 6)
    local start = math.min(cap, energy_option(opts.energy_start, 3))
    local state = {
        charges = {}, intercepted = {}, energy = {}, guess_roles = {},
        cap = cap, regen = energy_option(opts.energy_per_night, 1), last_night = 0,
    }
    if opts.guess_roles then
        for _,role in ipairs(opts.guess_roles) do state.guess_roles[role] = true end
    end
    for id,p in ipairs(players) do
        if not opts.guess_roles and type(p.role) == "string" then state.guess_roles[p.role] = true end
        if is_role(players, id, "Bodyguard") then
            local candidates = {}
            for other in ipairs(players) do
                if other ~= id and alive(players, other) then candidates[#candidates + 1] = other end
            end
            if #candidates > 0 then state.charges[id] = candidates[rng(#candidates)] end
        elseif is_role(players, id, "Harbinger") then
            state.energy[id] = start
        end
    end
    return state
end

function Extra.night(state, players, night_id)
    if type(night_id) ~= "number" or night_id > 2147483647
        or night_id ~= math.floor(night_id) or night_id <= state.last_night then return false end
    state.last_night = night_id
    for id,amount in pairs(state.energy) do
        if is_role(players, id, "Harbinger") then
            state.energy[id] = math.min(state.cap, amount + state.regen)
        end
    end
    return true
end

function Extra.intercept(state, players, target)
    if not alive(players, target) then return target end
    -- If several are eligible, the lowest seat takes precedence. No chaining.
    for id in ipairs(players) do
        if state.charges[id] == target and not state.intercepted[id]
            and is_role(players, id, "Bodyguard") then
            state.intercepted[id] = true
            return id
        end
    end
    return target
end

function Extra.guess(state, players, phase, actor, target, role)
    if phase ~= "vote" or actor == target
        or not is_role(players, actor, "Harbinger") or not alive(players, target)
        or type(role) ~= "string" or not state.guess_roles[role]
        or (state.energy[actor] or 0) < Extra.GUESS_COST then
        return nil
    end
    state.energy[actor] = state.energy[actor] - Extra.GUESS_COST
    local correct = players[target].role == role
    return {
        victim = correct and target or actor,
        correct = correct,
        corruption_delta = correct and Extra.GUESS_HIT or Extra.GUESS_MISS,
    }
end

function Extra.private_view(state, players, viewer)
    local player = players[viewer]
    if not player then return nil end
    if player.role == "Bodyguard" then
        return { charge = state.charges[viewer] }
    elseif player.role == "Harbinger" then
        return { energy = state.energy[viewer] }
    end
    return nil
end

function Extra.personal_win(state, players, viewer, faction_ended)
    local p = players[viewer]
    return faction_ended == true and p and p.role == "Bodyguard"
        and alive(players, state.charges[viewer]) or false
end

return Extra
