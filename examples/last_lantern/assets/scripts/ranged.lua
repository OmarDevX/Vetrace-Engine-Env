-- Mafia aimed shots. Host-side only: the host re-checks sight every tick and
-- fires once the aim has been held long enough. The shot is the night's single
-- attack, so it shares the strike's protection, revive and interception rules.
local Ranged = {
    RANGE = 14,            -- metres
    AIM = 1.5,             -- seconds the target must stay in sight
    QUICK_AIM = .75,       -- Hair Trigger perk
    MISFIRE_ONE_IN = 5,    -- Hair Trigger perk misfire odds
    MISFIRE_COOLDOWN = 4,  -- seconds before aiming again after a misfire
    NOISE = 5,             -- seconds the gunshot notice stays up
}

function Ranged.new()
    return { aims = {}, ready_at = {}, noise = nil, serial = 0 }
end

function Ranged.aim_time(quick)
    return quick and Ranged.QUICK_AIM or Ranged.AIM
end

-- Start (or retarget) an aim. `nil` target cancels.
function Ranged.begin(state, id, target, now)
    if target == nil then
        state.aims[id] = nil
        return true
    end
    if now < (state.ready_at[id] or 0) then return false end
    local current = state.aims[id]
    if current and current.target == target then return true end
    state.aims[id] = { target = target, held = 0 }
    return true
end

function Ranged.cancel(state, id)
    state.aims[id] = nil
end

-- Advance every aim. `sighted(id,target)` re-validates; `fire(id,target)`
-- resolves a completed aim and returns "hit", "misfire" or nil (no shot).
function Ranged.tick(state, dt, sighted, quick, fire, now)
    for id, aim in pairs(state.aims) do
        if not sighted(id, aim.target) then
            state.aims[id] = nil
        else
            aim.held = aim.held + dt
            if aim.held >= Ranged.aim_time(quick(id)) then
                state.aims[id] = nil
                local outcome = fire(id, aim.target)
                if outcome == "misfire" then state.ready_at[id] = now + Ranged.MISFIRE_COOLDOWN end
            end
        end
    end
end

function Ranged.misfires(rng)
    return (rng or math.random)(Ranged.MISFIRE_ONE_IN) == 1
end

function Ranged.make_noise(state, x, z, area, now)
    state.serial = state.serial + 1
    state.noise = { x = x, z = z, area = area, expires = now + Ranged.NOISE, serial = state.serial }
end

-- Public notice for every guest: where, never who.
function Ranged.public(state, now)
    local n = state and state.noise
    if not n or now >= n.expires then return nil end
    return { area = n.area, serial = n.serial }
end

-- Private aim progress for the shooter only.
function Ranged.private(state, id, quick)
    local aim = state and state.aims[id]
    if not aim then return nil end
    return { target = aim.target, remaining = math.max(0, Ranged.aim_time(quick) - aim.held) }
end

return Ranged
