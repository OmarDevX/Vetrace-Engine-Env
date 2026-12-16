-- Credits, perk unlocks, a daily shop and a daily reward. The profile is a
-- plain table saved locally through Storage; every function here is pure so
-- specs can run without the engine. Days are whole UTC days since the epoch.
local Progress = {
    VERSION = 1,
    PATH = "last_lantern/profile.json",
    SHOP_SIZE = 3,
    MATCH_CREDITS = 20,     -- for finishing a match
    WIN_CREDITS = 40,       -- your side (or you, as a Neutral) won
    SURVIVE_CREDITS = 10,   -- still alive at the end
    DAILY_BASE = 60,
    DAILY_STEP = 15,        -- extra per consecutive day
    DAILY_STREAK_CAP = 7,
    MAX_CREDITS = 999999,
}

-- Price by perk id. Perks not listed are starters, owned from the start.
Progress.PRICES = {
    sure_footing = 150, calm_mind = 350,
    overcharge = 150, hair_trigger = 350, cold_blood = 600, clean_gloves = 350,
    deep_rot = 350,
}

function Progress.day_of(unix)
    if type(unix) ~= "number" or unix ~= unix or unix < 0 then return nil end
    return math.floor(unix / 86400)
end

local function whole(value, low, high)
    if type(value) ~= "number" or value ~= value then return low end
    value = math.floor(value)
    if value < low then return low end
    if high and value > high then return high end
    return value
end

function Progress.price(id)
    return Progress.PRICES[id]
end

function Progress.starter(perks, id)
    return perks.get(id) ~= nil and Progress.PRICES[id] == nil
end

function Progress.new(perks)
    local profile = { version = Progress.VERSION, credits = 0, owned = {}, streak = 0 }
    for _, perk in ipairs(perks.catalog) do
        if Progress.starter(perks, perk.id) then profile.owned[perk.id] = true end
    end
    profile.loadout = {}
    for _, faction in ipairs(perks.FACTIONS) do
        for _, perk in ipairs(perks.choices(faction)) do
            if profile.owned[perk.id] then profile.loadout[faction] = perk.id; break end
        end
    end
    return profile
end

function Progress.owns(profile, id)
    return profile ~= nil and profile.owned[id] == true
end

-- Accept anything (a corrupt or hand-edited save) and return a sound profile.
function Progress.sanitize(perks, raw)
    local profile = Progress.new(perks)
    if type(raw) ~= "table" then return profile end
    profile.credits = whole(raw.credits, 0, Progress.MAX_CREDITS)
    profile.streak = whole(raw.streak, 0, Progress.DAILY_STREAK_CAP)
    if type(raw.claimed_day) == "number" then profile.claimed_day = whole(raw.claimed_day, 0) end
    if type(raw.owned) == "table" then
        for id, value in pairs(raw.owned) do
            if value == true and type(id) == "string" and perks.get(id) then profile.owned[id] = true end
        end
    end
    local loadout = perks.valid_loadout(raw.loadout)
    if loadout then
        for faction, id in pairs(loadout) do
            if profile.owned[id] then profile.loadout[faction] = id end
        end
    end
    return profile
end

-- Today's offers: SHOP_SIZE distinct buyable perks, fixed for the whole day.
function Progress.shop(perks, day)
    local pool = {}
    for _, perk in ipairs(perks.catalog) do
        if Progress.PRICES[perk.id] then pool[#pool + 1] = perk.id end
    end
    local seed = ((day or 0) * 2654435761 + 40503) % 4294967296
    local out = {}
    while #out < Progress.SHOP_SIZE and #pool > 0 do
        seed = (seed * 1103515245 + 12345) % 2147483648
        out[#out + 1] = table.remove(pool, seed % #pool + 1)
    end
    return out
end

-- Returns ok, reason. Only today's offers can be bought.
function Progress.buy(perks, profile, day, id)
    local listed = false
    for _, offer in ipairs(Progress.shop(perks, day)) do
        if offer == id then listed = true end
    end
    if not listed then return false, "Not in today's shop." end
    if profile.owned[id] then return false, "Already owned." end
    local price = Progress.PRICES[id]
    if profile.credits < price then return false, "Need " .. (price - profile.credits) .. " more credits." end
    profile.credits = profile.credits - price
    profile.owned[id] = true
    return true
end

function Progress.can_claim(profile, day)
    return day ~= nil and (profile.claimed_day == nil or day > profile.claimed_day)
end

-- What the daily reward is worth today, counting the streak it would reach.
function Progress.daily_amount(profile, day)
    local streak = 1
    if profile.claimed_day and day == profile.claimed_day + 1 then
        streak = math.min((profile.streak or 0) + 1, Progress.DAILY_STREAK_CAP)
    end
    return Progress.DAILY_BASE + (streak - 1) * Progress.DAILY_STEP, streak
end

function Progress.claim(profile, day)
    if not Progress.can_claim(profile, day) then return nil end
    local amount, streak = Progress.daily_amount(profile, day)
    profile.claimed_day, profile.streak = day, streak
    profile.credits = math.min(profile.credits + amount, Progress.MAX_CREDITS)
    return amount
end

-- Credits for a finished match, from what this player saw at the end.
-- winner: "Town", "Mafia", "Veil" or a Neutral role name; faction: the
-- player's own faction ("Neutral" for Jester/Bodyguard); role: their role.
function Progress.match_reward(winner, faction, role, alive)
    if not role then return 0, {} end
    local parts = { { "Match", Progress.MATCH_CREDITS } }
    if winner and (winner == faction or winner == role) then parts[#parts + 1] = { "Win", Progress.WIN_CREDITS } end
    if alive then parts[#parts + 1] = { "Survived", Progress.SURVIVE_CREDITS } end
    local total = 0
    for _, part in ipairs(parts) do total = total + part[2] end
    return total, parts
end

function Progress.earn(profile, amount)
    profile.credits = math.min(profile.credits + whole(amount, 0), Progress.MAX_CREDITS)
end

-- Equip only owned perks: step past locked ones.
function Progress.cycle(perks, profile, faction, step)
    local loadout = profile.loadout
    for _ = 1, #perks.choices(faction) do
        loadout = perks.cycle(loadout, faction, step)
        if profile.owned[loadout[faction]] then break end
    end
    if profile.owned[loadout[faction]] then profile.loadout = loadout end
    return profile.loadout
end

function Progress.saveable(profile)
    local owned = {}
    for id in pairs(profile.owned) do owned[id] = true end
    local loadout = {}
    for k, v in pairs(profile.loadout) do loadout[k] = v end
    return {
        version = Progress.VERSION, credits = profile.credits, owned = owned,
        streak = profile.streak, claimed_day = profile.claimed_day, loadout = loadout,
    }
end

-- storage: the engine's Storage table (or a stub with read_json/write_json).
function Progress.load(perks, storage)
    if not storage then return Progress.new(perks) end
    local ok, raw = pcall(storage.read_json, Progress.PATH)
    return Progress.sanitize(perks, ok and raw or nil)
end

function Progress.save(profile, storage)
    if not storage then return false end
    return (pcall(storage.write_json, Progress.PATH, Progress.saveable(profile)))
end

return Progress
