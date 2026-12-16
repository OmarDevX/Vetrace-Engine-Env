-- Reference-based phase timings, with local presentation windows named separately.
local Flow = {
    FIRST_GRACE = 15, GRACE = 10, DISCUSS = 60, VOTE = 30,
    ANNOUNCE = 6, JUDGE = 10, TRIAL = 20,
    SKIP = "skip",
}

local night_clock = {
    Mafia = true, Witch = true, Veil = true, Harbinger = true,
    Mirage = true, Poisoner = true, Saboteur = true,
}

function Flow.clock_visible(role, phase)
    return phase ~= "night" or night_clock[role] == true
end

function Flow.skip_allowed(living)
    return type(living) == "number" and living > 5
end

-- Report valid skip ballots without presuming the undocumented quorum.
function Flow.skip_count(players, votes, suppressed)
    local living, skips = 0, 0
    for id, player in ipairs(players) do
        if player.alive then
            living = living + 1
            if votes[id] == Flow.SKIP and not (suppressed and suppressed[id]) then
                skips = skips + 1
            end
        end
    end
    return Flow.skip_allowed(living) and skips or 0, living
end

-- The ballot authority may pass its own explicit resolved result here.
function Flow.skip_result(living, resolved)
    return Flow.skip_allowed(living) and resolved == true
end

return Flow
