-- Run from the project directory: lua tests/round_spec.lua
local Round = dofile("assets/scripts/round.lua")
local function first() return 1 end
local function last(max) return max end
local n = 0
local function test(name, fn)
    fn()
    n = n + 1
    print("ok - " .. name)
end
local function mafia_id(game)
    for id, player in ipairs(game.players) do if player.role == "Mafia" then return id end end
end

test("every lobby role has the intended unique role distribution", function()
    for _, role in ipairs(Round.roles) do
        local game = Round.new(role, first)
        local expected = { Mafia = 1, Doctor = 1, Detective = 1, Town = 3 }
        assert(game.players[1].role == role)
        for _, player in ipairs(game.players) do expected[player.role] = expected[player.role] - 1 end
        for _, count in pairs(expected) do assert(count == 0) end
    end
end)

test("night validates role permissions and dead targets", function()
    local game = Round.new("Mafia", first)
    assert(not game:advance(2) and game.phase == "reveal")
    assert(game:advance() and game.phase == "night")
    assert(not game:advance(1) and game.phase == "night")
    game.players[2].alive = false
    assert(not game:advance(2) and game.phase == "night")
    assert(game:advance(3))
end)

test("doctor can self-protect; a shield blocks a target without exposing them", function()
    local game = Round.new("Doctor", first)
    game:advance()
    assert(game:advance(1))
    assert(game.players[1].alive)
    assert(game.summary == "Everyone survived. The Doctor stopped the attack.")
end)

test("detective receives a private result, never included in the table reports", function()
    local game = Round.new("Detective", last)
    game:advance()
    local id = mafia_id(game)
    assert(game:advance(id))
    assert(game.checks[id] == "Mafia" and game.private_report:find("Mafia", 1, true))
    if game.phase == "dawn" then game:advance() end
    for _, report in ipairs(game.reports) do assert(report.voter ~= 1) end
end)

test("ties spare every player and advance to another night", function()
    local game = Round.new("Mafia", first)
    game.phase = "vote"
    game.reports = { { voter = 2, target = 3 } }
    assert(game:advance(2))
    assert(game.summary == "The vote tied. No one was eliminated.")
    assert(#game.ballots == 2)
    for _, guest in ipairs(game.players) do assert(guest.alive) end
    assert(game:advance() and game.phase == "night" and game.day == 2)
end)

test("Town wins if the Mafia is voted out", function()
    local game = Round.new("Town", first)
    game.phase = "vote"
    assert(game:advance(mafia_id(game)))
    assert(game.phase == "ended" and game.winner == "Town")
    assert(not game:advance())
end)

test("Mafia wins at parity and spectators have no legal targets", function()
    local game = Round.new("Mafia", last)
    game.phase = "night"
    for id = 4, #game.players do game.players[id].alive = false end
    assert(game:advance(2))
    assert(game.winner == "Mafia" and game.phase == "ended")
    assert(#game:targets(2, "vote") == 0)
end)

test("500 randomized rounds finish through the normal phase API", function()
    math.randomseed(42891)
    local ended = 0
    for _ = 1, 500 do
        local game = Round.new()
        for _ = 1, 90 do
            if game.winner then ended = ended + 1; break end
            local options = game:targets(1, game.phase)
            assert(game:advance(#options > 0 and options[math.random(#options)] or nil))
        end
    end
    assert(ended == 500)
end)

print(n .. " tests passed")
