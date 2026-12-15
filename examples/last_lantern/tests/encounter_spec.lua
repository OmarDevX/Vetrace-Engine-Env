local Round = dofile("assets/scripts/round.lua")
local Encounter = dofile("assets/scripts/encounter.lua")
local function first() return 1 end
local function start(role)
    local round = Round.new(role, first)
    assert(round:advance())
    return round, Encounter.new(round)
end
local function find(round, role)
    for id, player in ipairs(round.players) do
        if player.role == role then return id end
    end
end

do
    local round = Round.new("Mafia", first)
    local state = Encounter.new(round)
    assert(not Encounter.activate(state, 1))
    assert(round:advance())
    assert(not Encounter.activate(state, 2))
    assert(not Encounter.strike(state, 1, 2, true))
    assert(Encounter.activate(state, 1))
    assert(not Encounter.activate(state, 1))
    assert(not Encounter.blinded(state, 1) and Encounter.blinded(state, 2))
    Encounter.tick(state, 7.5)
    assert(state.emp_remaining == 0.5 and state.elapsed == 7.5)
    Encounter.tick(state, 0.5)
    assert(state.emp_remaining == 0 and not Encounter.blinded(state, 2))
    assert(not Encounter.strike(state, 1, 2, true))
    assert(not Encounter.activate(state, 1))
end

do
    local round, state = start("Doctor")
    local mafia = find(round, "Mafia")
    assert(Encounter.activate(state, mafia))
    assert(not Encounter.strike(state, mafia, 1, false))
    assert(not Encounter.strike(state, mafia, mafia, true))
    assert(Encounter.strike(state, mafia, 1, true))
    assert(not Encounter.strike(state, mafia, 3, true))
    assert(round.players[1].alive and state.target == 1 and state.eliminated)
    Encounter.tick(state, 100)
    assert(state.remaining == 0 and state.emp_remaining == 0 and state.elapsed == 35)
    assert(not Encounter.blinded(state, 1) and round.phase == "night")
    assert(round:finish_encounter(state.target, 1))
    assert(round.players[1].alive and round.summary:find("Doctor stopped", 1, true))
end

do
    local round, state = start("Town")
    local mafia = find(round, "Mafia")
    Encounter.tick(state, 34.75)
    assert(Encounter.activate(state, mafia) and state.emp_remaining == 0.25)
    Encounter.tick(state, 0.25)
    assert(state.remaining == 0 and not Encounter.blinded(state, 1))
    assert(round:finish_encounter(state.target))
    assert(round.summary == "Everyone survived. No attack was made.")
    for _, player in ipairs(round.players) do assert(player.alive) end
end

do
    local round, state = start("Doctor")
    local mafia, town = find(round, "Mafia"), find(round, "Town")
    assert(Encounter.activate(state, mafia))
    assert(Encounter.strike(state, mafia, town, true))
    assert(round:finish_encounter(state.target, 1))
    assert(not round.players[town].alive)
    assert(not Encounter.activate(state, mafia) and not Encounter.blinded(state, 1))
    assert(not round:finish_encounter(state.target))
end

do
    local round, state = start("Detective")
    local mafia = find(round, "Mafia")
    assert(not round:finish_encounter(nil, 1))
    assert(round:finish_encounter(state.target, mafia))
    assert(round.private_report == round.players[mafia].name .. ": Mafia.")
end

do
    local round, state = start("Doctor")
    local mafia, town = find(round, "Mafia"), find(round, "Town")
    assert(Encounter.set_protection(state, town))
    assert(Encounter.activate(state, mafia))
    assert(Encounter.strike(state, mafia, town, true))
    assert(state.blocked == true and state.downed == nil and round.players[town].alive)
    assert(not Encounter.set_protection(state, nil))
    assert(round:finish_encounter(state.target, 1, state.blocked))
    assert(round.players[town].alive)
end

do
    local round, state = start("Doctor")
    local mafia, town = find(round, "Mafia"), find(round, "Town")
    assert(Encounter.set_protection(state, town))
    assert(Encounter.set_protection(state, nil))
    assert(Encounter.activate(state, mafia))
    assert(Encounter.strike(state, mafia, town, true))
    assert(state.blocked == false and state.downed == town and round.players[town].alive)
    assert(not Encounter.set_protection(state, town))
    assert(round:finish_encounter(state.target, town, state.blocked))
    assert(not round.players[town].alive)
end

print("7 encounter scenarios passed")
