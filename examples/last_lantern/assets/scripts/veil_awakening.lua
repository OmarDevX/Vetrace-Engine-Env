-- Host-private faction awakening, charge economy, and private chat.
local Veil = { DEATHS_TO_WAKE=2 }
local per_death={Harbinger=1,Mirage=1,Poisoner=1,Saboteur=2}
local per_night={Mirage=1,Poisoner=1,Saboteur=2}
function Veil.new(players)
    local s={seen={},deaths=0,awake=false,charges={},day=0,chat={},last_chat={},guessed={}}
    for id,p in ipairs(players) do
        s.seen[id]=not p.alive
        if per_death[p.role] then s.charges[id]=0 end
    end
    return s
end
function Veil.sync(s,players)
    for id,p in ipairs(players) do
        if not p.alive and not s.seen[id] then
            s.seen[id]=true
            s.deaths=s.deaths+1
            for who,teammate in ipairs(players) do
                if teammate.alive and s.charges[who] then
                    s.charges[who]=s.charges[who]+per_death[teammate.role]
                end
            end
        end
    end
    s.awake=s.awake or s.deaths>=Veil.DEATHS_TO_WAKE
end
function Veil.night(s,players,day)
    if day<=s.day then return end
    Veil.sync(s,players)
    if s.day>0 then
        for id,p in ipairs(players) do
            if p.alive and per_night[p.role] then s.charges[id]=s.charges[id]+per_night[p.role] end
        end
    end
    s.day,s.guessed=day,{}
end
function Veil.spend(s,id,cost)
    if (s.charges[id] or 0)<cost then return false end
    s.charges[id]=s.charges[id]-cost
    return true
end
function Veil.view(s,players,id)
    local p=players[id]
    if not p or not p.alive or not per_death[p.role] then return nil end
    local out={awakened=s.awake,charges=s.charges[id]}
    if s.awake then
        out.members,out.chat={},{}
        for i,other in ipairs(players) do
            if i~=id and per_death[other.role] then
                out.members[#out.members+1]={id=i,name=other.name,role=other.role,alive=other.alive}
            end
        end
        for i=math.max(1,#s.chat-3),#s.chat do
            local row=s.chat[i]
            out.chat[#out.chat+1]={name=row.name,text=row.text}
        end
    end
    return out
end
function Veil.speak(s,players,id,phase,raw,now)
    local p=players[id]
    if not p or not p.alive or not per_death[p.role] or not s.awake or phase=="ended"
        or phase=="lobby" or phase=="reveal" or type(raw)~="string" or #raw>80 or raw:find("[^ -~]")
        or (s.last_chat[id] and now-s.last_chat[id]<2) then return false end
    local value=raw:match("^%s*(.-)%s*$")
    if value=="" then return false end
    s.last_chat[id]=now
    s.chat[#s.chat+1]={name=p.name,text=value}
    if #s.chat>48 then table.remove(s.chat,1) end
    return true
end
return Veil
