-- Rules for the private detention realm and a vote-triggered Jester revenge.
-- Local defaults, not claims about exact rules in other games.
local Roles = { MAX_TEXT=80, CHAT_INTERVAL=2, CHAT_HISTORY=4 }

function Roles.new()
    return { detentions={}, realms={}, pairs={}, chat={}, chat_at={}, victories={}, revenge={} }
end

function Roles.detain(state, phase, day, players, actor, target)
    local a,b=players[actor],players[target]
    if phase~="vote" or actor==target or not a or not a.alive or a.role~="Detainer"
        or not b or not b.alive or state.detentions[actor] then return false end
    state.detentions[actor]={target=target,day=day+1}
    return true
end

function Roles.night(state, day, players)
    state.realms,state.pairs,state.chat,state.chat_at={},{},{},{}
    for actor=1,#players do
        local pick=state.detentions[actor]
        local a=players[actor]
        if pick and pick.day<=day then
            state.detentions[actor]=nil
            local target=players[pick.target]
            if pick.day==day and a.alive and target and target.alive
                and not state.pairs[actor] and not state.pairs[pick.target] then
                state.realms[pick.target]=true
                state.pairs[actor],state.pairs[pick.target]=pick.target,actor
                local box={}
                state.chat[actor],state.chat[pick.target]=box,box
            end
        end
    end
    for id,pending in pairs(state.revenge) do
        if pending.day<day then state.revenge[id]=nil end
    end
end

function Roles.end_night(state, day)
    state.realms,state.pairs,state.chat,state.chat_at={},{},{},{}
    for id,pending in pairs(state.revenge) do
        if pending.day<=day then state.revenge[id]=nil end
    end
end

function Roles.isolated(state,viewer)
    return state.realms[viewer]==true
end

function Roles.can_interact(state,actor,target)
    return not Roles.isolated(state,actor) and not Roles.isolated(state,target)
end

function Roles.history(state,phase,players,actor)
    local partner=state.pairs[actor]
    if phase~="night" or not partner or not players[actor] or not players[actor].alive
        or not players[partner] or not players[partner].alive then return nil end
    return state.chat[actor],true
end

function Roles.private_chat(state,phase,players,actor,body,time)
    local partner=state.pairs[actor]
    if phase~="night" or not partner or not players[actor].alive
        or not players[partner].alive or type(body)~="string"
        or type(time)~="number" or time~=time or time<0 or time==math.huge then return false end
    local last=state.chat_at[actor]
    if last and time-last<Roles.CHAT_INTERVAL then return false end
    body=body:sub(1,Roles.MAX_TEXT):gsub("[^ -~]",""):match("^%s*(.-)%s*$")
    if #body==0 then return false end
    local box=state.chat[actor]
    box[#box+1]={sender=actor,text=body}
    if #box>48 then table.remove(box,1) end
    state.chat_at[actor]=time
    return true
end

-- Only send this to its viewer. No role labels or bystander transcripts.
function Roles.view(state,viewer)
    local box,out=state.chat[viewer],{ isolated=Roles.isolated(state,viewer), victory=state.victories[viewer]==true }
    if box then
        out.channel=true
        out.messages={}
        for i=math.max(1,#box-Roles.CHAT_HISTORY+1),#box do
            local v=box[i]
            out.messages[#out.messages+1]={from_self=v.sender==viewer,text=v.text}
        end
    end
    return out
end

function Roles.vote_out(state, day, players, target)
    local p=players[target]
    if not p or p.role~="Jester" or state.victories[target] then return false end
    state.victories[target]=true
    state.revenge[target]={day=day+1,used=false}
    return true
end

function Roles.can_revenge(state,phase,day,actor)
    local pending=state.revenge[actor]
    return phase=="night" and pending~=nil and pending.day==day and not pending.used
end

function Roles.take_revenge(state,phase,day,players,actor,target)
    local a,b=players[actor],players[target]
    if not Roles.can_revenge(state,phase,day,actor) or not a or a.alive
        or not b or not b.alive or actor==target or not Roles.can_interact(state,actor,target) then
        return false
    end
    state.revenge[actor].used=true
    return true -- Caller resolves the validated game outcome.
end
return Roles
