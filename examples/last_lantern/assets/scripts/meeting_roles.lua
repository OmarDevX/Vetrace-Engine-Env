-- Pure role authority. The caller applies eliminations and decides when to close
-- ballot/tiebreak stages; this module never modifies the canonical roster.
local Meeting = {}

local function is_alive(players, id)
    local p = players[id]
    return p and p.alive == true
end

local function can(state, phase, players, id, role)
    return state.phase == phase and is_alive(players, id) and players[id].role == role
end

function Meeting.new()
    return { phase = "closed", used_vigilante = {} }
end

function Meeting.begin(state)
    if state.phase ~= "closed" then return false end
    state.phase = "ballot"
    state.suppressed, state.suppressors = {}, {}
    state.ballots, state.tied, state.tallied = {}, {}, false
    return true
end

function Meeting.close(state)
    state.phase = "closed"
end

function Meeting.suppress(state, players, actor, target)
    if not can(state, "ballot", players, actor, "Suppressor") or state.suppressors[actor]
        or actor == target or not is_alive(players, target) then return false end
    state.suppressors[actor], state.suppressed[target] = true, true
    return true
end

function Meeting.vigilante(state, players, actor, target)
    if not can(state, "ballot", players, actor, "Vigilante") or state.used_vigilante[actor]
        or actor == target or not is_alive(players, target) then return nil end
    state.used_vigilante[actor] = true
    local role = players[target].role
    return { target = target, self_eliminated = role ~= "Mafia" and role ~= "Witch" and role ~= "Veil" and role ~= "Saboteur"
        and role ~= "Poisoner" and role ~= "Mirage" and role ~= "Harbinger" }
end

local function ballot_rows(state, players, votes)
    local rows = {}
    for voter in ipairs(players) do
        local target = votes[voter]
        if is_alive(players, voter) and voter ~= target and is_alive(players, target) then
            local counted = not state.suppressed[voter]
            rows[#rows + 1] = { voter = voter, target = target, counted = counted }
        end
    end
    return rows
end

function Meeting.tally(state, players, votes)
    if state.phase ~= "ballot" then return nil end
    local totals, count, top, leaders = {}, 0, 0, {}
    state.ballots, state.tallied = ballot_rows(state, players, votes), true
    for _,row in ipairs(state.ballots) do
        if row.counted then
            totals[row.target] = (totals[row.target] or 0) + 1
            count = count + 1
        end
    end
    for id in ipairs(players) do
        local n = totals[id] or 0
        if n > top then top, leaders = n, { id }
        elseif n > 0 and n == top then leaders[#leaders + 1] = id end
    end
    local has_judge = false
    for id,p in ipairs(players) do
        if is_alive(players, id) and p.role == "Judge" then has_judge = true; break end
    end
    local tied = {}
    if #leaders > 1 then
        for i,id in ipairs(leaders) do state.tied[i], tied[i] = id, id end
        state.phase = has_judge and "judge" or "closed"
    else
        state.phase = "closed"
    end
    return { leader = #leaders == 1 and leaders[1] or nil, tied = tied, total_voters = count }
end

function Meeting.private_ballots(state, players, actor, votes, skips)
    if not is_alive(players, actor) or players[actor].role ~= "Judge" then return nil end
    local view,seen = {},{}
    local rows
    if state.phase == "ballot" then rows=ballot_rows(state,players,votes or {})
    elseif state.tallied then rows=state.ballots
    else return nil end
    for i,row in ipairs(rows) do
        view[i]={voter=row.voter,target=row.target,counted=row.counted}
        seen[row.voter]=true
    end
    for voter in ipairs(players) do
        if skips and skips[voter] and not seen[voter] and is_alive(players,voter) then
            view[#view+1]={voter=voter,skip=true,counted=not state.suppressed[voter]}
        end
    end
    table.sort(view,function(a,b) return a.voter<b.voter end)
    return view
end

function Meeting.judge(state, players, actor, target)
    if not can(state, "judge", players, actor, "Judge") then return nil end
    if target ~= nil then
        if not is_alive(players, target) then return nil end
        local tied = false
        for _,id in ipairs(state.tied) do if id == target then tied = true; break end end
        if not tied then return nil end
    end
    Meeting.close(state)
    return { leader = target }
end

return Meeting
