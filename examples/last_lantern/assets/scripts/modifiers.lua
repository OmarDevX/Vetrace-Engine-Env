-- Server modifiers: optional rule twists the host picks before a match.
-- The host applies them; every guest sees which ones are active.
local Modifiers = {
    LONG_NIGHT = 1.5, -- night length multiplier
}

Modifiers.catalog = {
    { id="long_night", name="Long Night", text="Nights last 50% longer." },
    { id="sudden_death", name="Sudden Death", text="No wounded window: every attack kills outright." },
    { id="no_skips", name="No Skips", text="Skip ballots are disabled." },
    { id="dead_batteries", name="Dead Batteries", text="Flashlights don't work." },
    { id="jesters_gambit", name="Jester's Gambit",
      text="A Jester voted out by a majority of the living wins alone; otherwise their voters lose their next ballot." },
}

local by_id = {}
for i, mod in ipairs(Modifiers.catalog) do by_id[mod.id] = i end

function Modifiers.get(id)
    return by_id[id] and Modifiers.catalog[by_id[id]] or nil
end

-- Sanitize a host-supplied set {id=true}; unknown ids are dropped.
function Modifiers.valid(set)
    local out = {}
    if type(set) ~= "table" then return out end
    for id, on in pairs(set) do
        if on == true and by_id[id] then out[id] = true end
    end
    return out
end

function Modifiers.toggle(set, id)
    local out = {}
    for k, v in pairs(set or {}) do out[k] = v end
    if by_id[id] then out[id] = not out[id] or nil end
    return out
end

-- Ordered list of active ids, for snapshots and HUD lines.
function Modifiers.list(set)
    local out = {}
    for _, mod in ipairs(Modifiers.catalog) do
        if set and set[mod.id] then out[#out + 1] = mod.id end
    end
    return out
end

function Modifiers.names(list)
    local out = {}
    for _, id in ipairs(list or {}) do
        local mod = Modifiers.get(id)
        if mod then out[#out + 1] = mod.name end
    end
    return #out > 0 and table.concat(out, ", ") or "None"
end

-- Menu line: the cursor marks the modifier J selects and U toggles.
function Modifiers.menu_line(set, cursor)
    local parts = {}
    for i, mod in ipairs(Modifiers.catalog) do
        local label = (set and set[mod.id]) and ("+" .. mod.name) or mod.name
        if i == cursor then label = "[" .. label .. "]" end
        parts[#parts + 1] = label
    end
    return "MODIFIERS  J select / U toggle   " .. table.concat(parts, "  ")
end

-- Jester's Gambit outcome when the Jester is voted out.
-- Returns "solo" for a majority vote-out, else the list of voters to bench.
function Modifiers.gambit(votes, players, jester)
    local living, voters = 0, {}
    for id, p in ipairs(players) do
        if p.alive then
            living = living + 1
            if votes[id] == jester then voters[#voters + 1] = id end
        end
    end
    if #voters * 2 > living then return "solo", voters end
    return "bench", voters
end

return Modifiers
