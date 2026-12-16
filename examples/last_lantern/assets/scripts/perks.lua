-- Perk loadouts. Each guest equips one perk per faction before a match; the
-- host activates the one matching the dealt role's faction. Neutral roles
-- get none. Effects are host-side; only the owner learns their active perk.
local Perks = {
    FACTIONS = { "Town", "Mafia", "Veil" },
    STEADY_PULSE_REVIVE = 15,   -- seconds, instead of Encounter.REVIVE_SECONDS
    LONG_REACH_RANGE = 3.0,     -- metres, instead of Match.RANGE
    OVERCHARGE_EMP = 12,        -- seconds, instead of Encounter.EMP_SECONDS
    CALM_MIND_FEAR = .5,        -- multiplier on Mirage fear gained
    DEEP_ROT_CREDIT = 3,        -- corruption per first lock, instead of 2
}

Perks.catalog = {
    { id="steady_pulse", name="Steady Pulse", factions={Town=true},
      text="When downed, the Doctor has "..Perks.STEADY_PULSE_REVIVE.."s to reach you instead of 10s." },
    { id="sure_footing", name="Sure Footing", factions={Town=true},
      text="Peels never slow you down." },
    { id="calm_mind", name="Calm Mind", factions={Town=true},
      text="Mirage fear builds on you at half the usual rate." },
    { id="long_reach", name="Long Reach", factions={Mafia=true},
      text="Your strike reaches "..Perks.LONG_REACH_RANGE.."m instead of 2.3m." },
    { id="overcharge", name="Overcharge", factions={Mafia=true},
      text="A blackout you trigger lasts "..Perks.OVERCHARGE_EMP.."s instead of 8s." },
    { id="cold_blood", name="Cold Blood", factions={Mafia=true}, humans_only=true, -- bot Mafia need the blackout
      text="Your strike or shot kills outright, with no wounded window, but you can't trigger the blackout." },
    { id="hair_trigger", name="Hair Trigger", factions={Mafia=true},
      text="Your shot is ready in 0.75s instead of 1.5s, but 1 in 5 misfire." },
    { id="clean_gloves", name="Clean Gloves", factions={Mafia=true,Veil=true},
      text="Doors, lockers and hazards you touch keep no handprints." },
    { id="soft_soles", name="Soft Soles", factions={Veil=true},
      text="You leave no footprints for the Detective." },
    { id="deep_rot", name="Deep Rot", factions={Veil=true},
      text="Your first lock on an object adds "..Perks.DEEP_ROT_CREDIT.."% corruption instead of 2%." },
}

local by_id = {}
for _, perk in ipairs(Perks.catalog) do by_id[perk.id] = perk end

function Perks.get(id)
    return by_id[id]
end

-- Ordered choices for one faction.
function Perks.choices(faction)
    local out = {}
    for _, perk in ipairs(Perks.catalog) do
        if perk.factions[faction] then out[#out + 1] = perk end
    end
    return out
end

function Perks.default_loadout()
    local out = {}
    for _, faction in ipairs(Perks.FACTIONS) do out[faction] = Perks.choices(faction)[1].id end
    return out
end

-- Step the equipped perk for one faction; returns a new loadout table.
function Perks.cycle(loadout, faction, step)
    local choices = Perks.choices(faction)
    if #choices == 0 then return loadout end
    local index = 1
    for i, perk in ipairs(choices) do
        if loadout and loadout[faction] == perk.id then index = i end
    end
    local out = {}
    for k, v in pairs(loadout or Perks.default_loadout()) do out[k] = v end
    out[faction] = choices[((index - 1 + (step or 1)) % #choices) + 1].id
    return out
end

-- Wire/host validation: only known perks in their own factions.
function Perks.valid_loadout(loadout)
    if type(loadout) ~= "table" then return nil end
    local out = {}
    for _, faction in ipairs(Perks.FACTIONS) do
        local id = loadout[faction]
        if id ~= nil then
            local perk = type(id) == "string" and by_id[id]
            if not perk or not perk.factions[faction] then return nil end
            out[faction] = id
        end
    end
    return out
end

-- Active perk for a dealt role. Bots (no loadout) draw at random.
function Perks.resolve(loadout, faction, rng)
    local choices = Perks.choices(faction)
    if #choices == 0 then return nil end
    local id = loadout and loadout[faction]
    if id and by_id[id] and by_id[id].factions[faction] then return id end
    if loadout then return choices[1].id end
    local pool={}
    for _,perk in ipairs(choices) do if not perk.humans_only then pool[#pool+1]=perk end end
    return pool[(rng or math.random)(#pool)].id
end

function Perks.has(players, id, perk)
    local p = players and players[id]
    return p ~= nil and p.perk == perk
end

function Perks.summary(id)
    local perk = by_id[id]
    return perk and (perk.name .. ": " .. perk.text) or nil
end

function Perks.loadout_line(loadout)
    local parts = {}
    for _, faction in ipairs(Perks.FACTIONS) do
        local perk = by_id[loadout and loadout[faction] or ""]
        parts[#parts + 1] = string.upper(faction) .. " " .. (perk and perk.name or "—")
    end
    return table.concat(parts, "   /   ")
end

return Perks
