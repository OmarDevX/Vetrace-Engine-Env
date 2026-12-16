local Round = dofile("assets/scripts/round.lua")
local function identity(i) return i end
local function lineup(size)
    local roles = {}
    for _, player in ipairs(Round.new(nil, identity, nil, size).players) do
        roles[#roles+1] = player.role
    end
    return table.concat(roles, ",")
end

assert(lineup(6) == "Mafia,Doctor,Detective,Town,Town,Town")
local twelve = "Mafia,Mafia,Doctor,Detective,Judge,Witch,Town,Town,Detainer,Janitor,Saboteur,Mirage"
assert(lineup(12) == twelve)
assert(lineup(20) == twelve .. ",Mafia,Doctor,Vigilante,Suppressor,Poisoner,Harbinger,Jester,Bodyguard")

for size = 6, Round.MAX_SEATS do
    local seen, factions = {}, {}
    local players = Round.new(nil, identity, "full", size).players
    assert(#players == size)
    for _, player in ipairs(players) do
        assert(player.name and not seen[player.name] and player.alive)
        seen[player.name] = true
        local faction = Round.faction(player.role)
        factions[faction] = (factions[faction] or 0) + 1
    end
    assert(factions.Mafia >= 1 and factions.Mafia < factions.Town)
    assert((factions.Veil or 0) < factions.Town)
    for _, role in ipairs(Round.reference_roster) do
        local round = Round.new(role, identity, nil, size)
        assert(#round.players == size and round.players[1].role == role)
    end
    assert(Round.new("Tracker", identity, "shuffle", size).players[1].role == "Tracker")
end

for _, size in ipairs({false, "8", 5, 6.5, 21, math.huge, 0/0}) do
    local ok, error_text = pcall(Round.new, nil, identity, nil, size)
    assert(not ok and error_text:find("Unsupported seat count"))
end
local ok, error_text = pcall(Round.new, "Unknown", identity, nil, 9)
assert(not ok and error_text:find("Unknown role"))
print("flexible_deck_spec ok")
