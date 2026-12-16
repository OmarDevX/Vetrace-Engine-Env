-- LAN match authority. Snapshots are host-internal; use Lan.project before sending.
local Match = { ROAM=28, DAWN=7, VOTE=20, VERDICT=6, RANGE=2.3, CARD_RANGE=4.2, INPUT_TTL=.45,
    CRAWL_SPEED=.3 } -- movement multiplier while wounded (downed)
local Sabotage = Modules.require("assets/scripts/sabotage.lua")

local function finite(n)
    return type(n)=="number" and n==n and math.abs(n)<math.huge
end

local function choose(g, id, phase)
    local options=g.round:targets(id,phase)
    if #options>0 then return options[g.rng(#options)] end
end

local function hidden(g,id)
    return g.world and g.world_api.hiding(g.world,id)~=nil
end

local function phase(g, value, remaining, summary)
    g.round.phase, g.remaining, g.round.summary=value,remaining,summary
    g.moves,g.applied_moves={},{}
    if value~="roam" and value~="night" then
        g.lamps={}
        if g.world then
            for id in ipairs(g.round.players) do g.world_api.release(g.world,id) end
            g.world_notice={}
        end
    end
end

local function name(g,id)
    return g.names[id] or g.rules.guest_name(id)
end

local function perk(g,id,which)
    return g.perks_api~=nil and g.perks_api.has(g.round.players,id,which)
end

local function mod(g,id)
    return g.rule_mods~=nil and g.rule_mods[id]==true
end

-- Jester's Gambit: voters who lost a ballot for the next meeting.
local function benched(g,id)
    return g.benched~=nil and g.benched.day==g.round.day and g.benched[id]==true
end

local sighted -- defined beside the shot helpers; bots in move() use it too

local function strike_range(g,id)
    return perk(g,id,"long_reach") and g.perks_api.LONG_REACH_RANGE or Match.RANGE
end
Match.strike_range=strike_range

function Match.new(opts)
    local g={
        field=opts.field, base_field=opts.field, encounter=opts.encounter, rules=opts.rules,
        world_api=opts.world, world_layout=opts.world_layout, banana_api=opts.banana,
        seats=opts.spawn_points, trial_mode=opts.trial_mode==true, variant=opts.variant, reference=opts.reference, vision_api=opts.vision, trails_api=opts.trails, meeting_api=opts.meeting, realm_api=opts.realm, special_api=opts.specials, special_mods=opts.special_mods, map_id=opts.map_id, practice=opts.practice, forced_role=opts.forced_role, names={}, rng=opts.rng or math.random, moves={},
        remaining=0, private_clues={}, positions=opts.field.spawn(opts.spawn_points),
        flow=opts.flow,bodies_api=opts.bodies,perks_api=opts.perks,loadouts={},ranged_api=opts.ranged,mods_api=opts.modifier_rules,forensics_api=opts.forensics,audited=opts.flow~=nil and opts.bodies~=nil,
        round={phase="lobby",day=1,players={},summary="Waiting for the host to start."},
    }
    if opts.world and opts.world_layout and opts.object_field then
        g.field=opts.object_field.wrap(opts.field,opts.world,function()
            return g.world and g.world_api.snapshot(g.world) or nil
        end)
    end
    g.rule_mods=opts.modifier_rules and opts.modifier_rules.valid(opts.modifier_set) or nil
    for id, n in pairs(opts.names or {}) do g.names[id]=n end
    for i in ipairs(opts.spawn_points) do g.round.players[i]={name=name(g,i),alive=true} end
    return g
end

function Match.set_human(g,id,n)
    if not g.round.players[id] then return false end
    g.names[id],g.moves[id]=n,nil
    if not n then g.loadouts[id]=nil end
    if not n and g.world then g.world_api.release(g.world,id) end
    if g.applied_moves then g.applied_moves[id]=nil end
    if g.lamps then g.lamps[id]=nil end
    g.round.players[id].name=name(g,id)
    return true
end

function Match.start(g)
    if g.round.phase~="lobby" and g.round.phase~="ended" then return false end
    local count=0
    for _, n in pairs(g.names) do if n then count=count+1 end end
    if count<(g.practice and 1 or 2) then return false end
    g.chat_epoch=(g.chat_epoch or 0)+1
    g.round=g.rules.new(g.forced_role,g.rng,g.variant,#g.seats)
    for id,p in ipairs(g.round.players) do
        p.name=name(g,id)
        if g.perks_api then
            -- Humans without a sent loadout get the defaults; bots draw at random.
            local loadout=g.loadouts[id] or (g.names[id] and {} or nil)
            p.perk=g.perks_api.resolve(loadout,g.rules.faction(p.role),g.rng)
        end
    end
    g.positions=g.field.spawn(g.seats)
    g.lamps={}
    g.field_patrol={}
    g.night,g.private_clues,g.cards,g.votes=nil,{},{},{}
    g.chat,g.chat_at={},{}
    g.meeting=g.meeting_api and g.meeting_api.new() or nil
    g.realm=g.realm_api and g.realm_api.new() or nil
    g.special=g.special_api and g.special_api.new(g.special_mods,g.map_id,g.round.players,g.rng,g.rules.reference_roster) or nil
    g.round.realm_api,g.round.realm=g.realm_api,g.realm
    g.round.audited_veil=g.special and g.special.veil~=nil
    g.silenced,g.trial,g.trial_result=nil,nil,nil
    g.benched=nil
    g.mafia_chat,g.mafia_chat_at={},{}
    g.time=0
    g.bodies=g.audited and g.bodies_api.new() or nil
    g.forensics=g.bodies and g.forensics_api and g.forensics_api.new() or nil
    g.message_serial=0
    g.world=g.world_api and g.world_layout and g.world_api.new(g.world_layout) or nil
    g.world_notice,g.world_credit,g.world_next={},{},{}
    g.sabotage=Sabotage.new()
    g.world_doors=0
    for _,o in pairs(g.world and g.world.objects or {}) do if o.kind=="door" then g.world_doors=g.world_doors+1 end end
    g.banana=g.banana_api and g.banana_api.new() or nil
    g.evidence,g.skips,g.report_feedback=nil,{},{}
    if g.audited and g.practice then
        phase(g,"reveal",0,"Role assigned. Read your objective before entering the map.")
    else
        phase(g,"roam",g.audited and g.flow.FIRST_GRACE or Match.ROAM,
            "Explore the map. The first night starts when the clock reaches zero.")
    end
    return true
end

local function night(g)
    g.trial,g.trial_result=nil,nil
    g.banana=g.banana_api and g.banana_api.new() or nil
    phase(g,"night",0,"Night has fallen.")
    g.night=g.encounter.new(g.round,g.reference,g.audited)
    if mod(g,"long_night") then
        g.night.duration=g.night.duration*g.mods_api.LONG_NIGHT
        g.night.remaining=g.night.duration
    end
    g.ranged=g.ranged_api and g.ranged_api.new() or nil
    g.remaining=g.night.remaining
    g.evidence,g.report_feedback=nil,{}
    if g.vision_api then
        g.trail_state,g.vision={},{}
        g.trail_state=g.trails_api.new()
        for id,p in ipairs(g.round.players) do if p.role=="Detective" then g.vision[id]=g.vision_api.new() end end
    end
    if g.realm then
        g.realm_api.night(g.realm,g.round.day,g.round.players)
        if g.world then
            for id in ipairs(g.round.players) do
                if g.realm_api.isolated(g.realm,id) then g.world_api.release(g.world,id) end
            end
        end
    end
    g.revenge_notice=nil
    if g.special then g.special_api.night(g.special,g.round.players,g.round.day) end
    g.bot_emp_at,g.next_bot_report=nil,0
    g.cards,g.private_clues,g.activity={},{},{}
    g.silenced=nil
    for id,p in ipairs(g.round.players) do
        if p.alive and p.role=="Doctor" and not g.reference and not g.names[id] then
            local target=choose(g,id,"night")
            if target and g.encounter.set_protection(g.night,target) then g.activity[id]=true end
        end
    end
end

local function reveal(g,target)
    local p=g.round.players[target]
    p.alive=false
    return p.name.." was eliminated. Role: "..p.role.."."
end

local function night_death(g,target,cause)
    local player=g.round.players[target]
    if not player or not player.alive then return false end
    player.alive=false
    if g.world then g.world_api.release(g.world,target) end
    if g.bodies then
        local pos=g.positions[target]
        local area=g.field.location and g.field.location(pos.x,pos.z)
        g.bodies_api.record(g.bodies,g.round.day,target,g.round.players,pos,cause,area)
    end
    return true
end

local function lock_mafia_death(g,at_dawn)
    local state=g.night
    if not g.bodies or not state or not state.downed or state.finalized
        or (not at_dawn and state.revive_remaining>1e-7) then return end
    state.finalized=true
    night_death(g,state.downed,state.cause or "Mafia attack")
    state.downed=nil
end

local function result(g, next_phase, duration, summary)
    if g.round:check_winner() then
        phase(g,"ended",0,summary.." "..g.round.winner.." wins.")
    else
        phase(g,next_phase,duration,summary)
    end
end

local function dawn(g)
    lock_mafia_death(g,true)
    if g.special then
        g.special_api.finish_night(g.special,g.round.players,g.round.day)
        g.round.corruption=g.special.corruption
    end
    local attacked,blocked=g.night.target,g.night.blocked or g.night.revived
    g.last_mafia_attack=attacked~=nil
    g.silenced=nil
    for id,p in ipairs(g.round.players) do
        if p.role=="Witch" then
            -- An accepted cast survives the caster being downed later.
            local mark=g.cards[id] or (p.alive and g.night.downed~=id and (not g.realm or not g.realm_api.isolated(g.realm,id))
                and not g.names[id] and choose(g,id,"night"))
            if mark and g.round.players[mark].alive and g.night.downed~=mark then
                g.silenced,g.activity[id]=mark,true
                g.private_clues[id]=g.round.players[mark].name.." is silenced at this meeting."
            end
        end
    end
    if attacked then
        for id,p in ipairs(g.round.players) do
            if p.alive and p.role=="Mafia" then g.activity[id]=true end
        end
    end
    for id,p in ipairs(g.round.players) do
        if not g.reference and p.alive and p.role=="Detective" and g.night.downed~=id then
            local target=g.cards[id]
            if not target and not g.names[id] then target=choose(g,id,"night") end
            if target then
                g.activity[id]=true
                local q=g.round.players[target]
                g.private_clues[id]=q.name..": "..(g.rules.faction(q.role)=="Mafia" and "Mafia" or "Not Mafia").."."
            end
        end
    end
    for id,p in ipairs(g.round.players) do
        if p.alive and p.role=="Tracker" and g.night.downed~=id then
            local target=g.cards[id]
            if not target and not g.names[id] then target=choose(g,id,"night") end
            if target then
                local q=g.round.players[target]
                g.private_clues[id]=g.rules.activity_report(q.name,g.activity[target])
            end
        end
    end
    local summary="Everyone survived. No strike was made."
    if g.bodies then
        g.evidence=g.bodies_api.dawn(g.bodies,g.round.day)
        summary=g.evidence.summary
    elseif attacked and blocked then summary=g.night.revived and "The Doctor revived a downed guest." or "Everyone survived. The Doctor blocked the strike."
    elseif attacked then summary=reveal(g,attacked) end
    g.night=nil
    if g.realm then g.realm_api.end_night(g.realm,g.round.day) end
    if g.revenge_notice and not g.bodies then summary=g.revenge_notice.." "..summary end
    result(g,"dawn",g.audited and g.flow.ANNOUNCE or Match.DAWN,summary)
end

-- ballots: the counted ballots that eliminated the leader (voter -> target).
-- Defaults to the plurality ballots, minus any the Suppressor voided.
local function finish_vote(g,leader,tied,ballots)
    local summary="No ballots were cast."
    if leader and g.round.players[leader].role=="Jester" and mod(g,"jesters_gambit") then
        local p=g.round.players[leader]
        if not ballots then
            ballots={}
            for id,target in pairs(g.votes or {}) do
                if not (g.meeting and g.meeting.suppressed[id]) then ballots[id]=target end
            end
        end
        local outcome,voters=g.mods_api.gambit(ballots,g.round.players,leader)
        if outcome=="solo" then
            p.alive=false
            g.round.winner="Jester"
            phase(g,"ended",0,p.name.." was voted out by a majority. Role: Jester. The Jester wins alone.")
            return
        end
        g.benched={day=g.round.day+1}
        for _,id in ipairs(voters) do g.benched[id]=true end
    end
    if leader then
        local p=g.round.players[leader]
        local personal=g.realm and g.realm_api.vote_out(g.realm,g.round.day,g.round.players,leader)
        p.alive=false
        summary=p.name.." was voted out. Role: "..p.role.."." .. (personal and " Jester claimed a personal win." or "")
    elseif tied then summary="The vote tied. No one was eliminated." end
    result(g,"verdict",Match.VERDICT,summary)
end

local function begin_verdict(g,leader,tied)
    if g.trial_mode and leader then
        local accused=g.round.players[leader]
        g.trial={target=leader,votes={}}
        phase(g,"trial",g.flow.TRIAL,accused.name.." is on trial. Hear their defense, then decide.")
    else finish_vote(g,leader,tied) end
end

local function can_skip(g,living)
    if mod(g,"no_skips") then return false end
    return g.flow.skip_allowed(living) and not (g.trial_mode and g.last_mafia_attack)
end

local function trial_eligible(g,id)
    local p=g.round.players[id]
    return g.trial and id~=g.trial.target and p.alive
        and not (g.meeting and g.meeting.suppressed[id])
end

local function trial_verdict(g)
    local t=g.trial
    local guilty,spare,convicting=0,0,{}
    for id,p in ipairs(g.round.players) do
        if trial_eligible(g,id) then
            local vote=t.votes[id]
            -- Bots generally stick with their nomination, but Mafia protect teammates.
            if not vote and not g.names[id] then
                local teammate=g.rules.faction(p.role)=="Mafia"
                    and g.rules.faction(g.round.players[t.target].role)=="Mafia"
                if teammate then vote="spare"
                elseif g.votes[id]==t.target then vote="guilty"
                -- Unpersuaded bots mostly abstain instead of automatically
                -- voting no on every plurality nomination in a large room.
                elseif (id+g.round.day+t.target)%5==0 then vote="spare" end
            end
            if vote=="guilty" then guilty=guilty+1; convicting[id]=t.target elseif vote=="spare" then spare=spare+1 end
        end
    end
    local convict=guilty>spare
    g.trial_result={target=t.target,guilty=guilty,spare=spare,convicted=convict}
    g.trial=nil
    if convict then finish_vote(g,t.target,false,convicting)
    else result(g,"verdict",Match.VERDICT,g.round.players[t.target].name.." was spared.") end
    g.round.summary=g.round.summary.." ("..guilty.." guilty / "..spare.." spare)"
end

local function verdict(g)
    local totals={}
    for id,p in ipairs(g.round.players) do
        if p.alive then
            local target=g.votes[id]
            if benched(g,id) then target=nil end
            if not target and not benched(g,id) and not (g.skips and g.skips[id]) and not g.names[id] then
                local clue=g.private_clues[id]
                if clue then
                    for i,q in ipairs(g.round.players) do
                        if q.alive and i~=id and clue==q.name..": Mafia." then target=i; break end
                    end
                end
                target=target or choose(g,id,"vote")
            end
            g.votes[id]=target
            if target then totals[target]=(totals[target] or 0)+1 end
        end
    end
    if g.audited then
        local living,skip_total,highest=0,0,0
        for _,p in ipairs(g.round.players) do if p.alive then living=living+1 end end
        local counted={}
        for id,target in pairs(g.votes) do
            if g.round.players[id].alive and g.round.players[target].alive and not (g.meeting and g.meeting.suppressed[id]) then
                counted[target]=(counted[target] or 0)+1
                highest=math.max(highest,counted[target])
            end
        end
        for id in pairs(g.skips) do
            if g.round.players[id].alive and not (g.meeting and g.meeting.suppressed[id]) then skip_total=skip_total+1 end
        end
        if can_skip(g,living) and skip_total>highest then
            if g.meeting then g.meeting_api.close(g.meeting) end
            result(g,"verdict",Match.VERDICT,"Skip received the most ballots. No one was eliminated.")
            return
        end
    end
    if g.meeting then
        local tally=g.meeting_api.tally(g.meeting,g.round.players,g.votes)
        if g.meeting.phase=="judge" then
            for id,p in ipairs(g.round.players) do
                if p.alive and p.role=="Judge" then
                    if g.names[id] then
                        phase(g,"judgement",10,"The ballot tied. The Judge may decide.")
                    else
                        local chosen=tally.tied[g.rng(#tally.tied)]
                        g.meeting_api.judge(g.meeting,g.round.players,id,chosen)
                        begin_verdict(g,chosen,false)
                    end
                    return
                end
            end
        end
        begin_verdict(g,tally.leader,#tally.tied>1)
        return
    end
    local leader,count,tied=nil,0,false
    for id,n in pairs(totals) do
        if n>count then leader,count,tied=id,n,false
        elseif n==count then tied=true end
    end
    begin_verdict(g,not tied and leader or nil,tied)
end

local function isolated(g,id)
    return g.realm and g.realm_api.isolated(g.realm,id)==true
end

local function forensic_context(g,players)
    local active,vision=players or {},{}
    if not players then
        for id,p in ipairs(g.round.players) do
            active[id]={role=p.role,alive=p.alive and not isolated(g,id) and not hidden(g,id) and (not g.night or g.night.downed~=id)}
        end
    end
    for id,v in pairs(g.vision or {}) do vision[id]=v.on end
    return {phase=g.round.phase,day=g.round.day,now=g.time,players=active,positions=g.positions,
        field=g.field,vision=vision,bodies=g.bodies}
end

local function forensic_touch(g,id,touched)
    if g.forensics and g.night and touched and not perk(g,id,"clean_gloves") then
        g.forensics_api.touch(g.forensics,g.round.day,g.time,g.round.players,id,touched,"object")
    end
end

local world_words={open="Door opened",close="Door closed",hide="Inside",exit="Left",
    lock="Object locked",clean="Object unlocked",cooldown="Lock is recharging",locked="Locked from outside"}
local function world_use(g,id,kind,target)
    if not g.world then return false end
    local ok,event=g.world_api.interact(g.world,kind,id,g.round.players,g.positions,g.base_field,target,{
        phase=g.round.phase,day=g.round.day,now=g.time,blinded=g.night and g.encounter.blinded(g.night,id)})
    if not ok then
        if type(event)=="string" then g.world_notice[id]={text=world_words[event] or "Can't use this",expires=g.time+1.8} end
        return false
    end
    if event.verb=="hide" or event.verb=="exit" then
        g.moves[id],g.lamps[id],g.applied_moves[id]=nil,nil,nil
        if g.vision and g.vision[id] then g.vision[id].on=false end
    end
    if event.verb=="lock" and g.special and event.first_lock and event.kind=="door" then
        -- Only door locks feed corruption, scaled by the map's door count and
        -- capped per night (see sabotage.lua).
        local credit=Sabotage.award(g.sabotage,g.round.day,g.world_doors,perk(g,id,"deep_rot"))
        if credit>0 then
            g.world_credit[target]=credit
            g.special_api.adjust(g.special,credit)
        end
    elseif event.verb=="clean" and g.special and g.world_credit[target] then
        g.special_api.adjust(g.special,-g.world_credit[target])
        Sabotage.refund(g.sabotage,g.round.day,g.world_credit[target])
        g.world_credit[target]=nil
    end
    if g.special then g.round.corruption=g.special.corruption end
    local o=target and g.world.objects[target]
    if o and g.night and event.verb~="exit" then
        -- Place the print on the touched face, not inside its closed collider.
        local who=g.positions[id]
        local dx,dz=-math.sin(o.yaw),math.cos(o.yaw)
        local side=(who.x-o.x)*dx+(who.z-o.z)*dz>=0 and 1 or -1
        local offset=({locker=.43,closet=.53})[o.kind] or .17
        offset=offset*side
        forensic_touch(g,id,{x=o.x+dx*offset,z=o.z+dz*offset})
    end
    local words=world_words[event.verb]
    if event.verb=="hide" then words="Inside "..event.kind elseif event.verb=="exit" then words="Left "..(event.kind or "hiding spot") end
    g.world_notice[id]={text=words,expires=g.time+2.3}
    local occupant=target and g.world.occupants[target]
    if occupant and (event.verb=="lock" or event.verb=="clean") then
        local label=(event.kind=="closet" and "Closet" or "Locker")
        g.world_notice[occupant]={text=label..(event.verb=="lock" and " locked" or " unlocked"),expires=g.time+2.3}
    end
    return true
end

local function active_speed(g,id)
    return (g.night and g.night.downed==id and Match.CRAWL_SPEED or 1)
        *(g.special and g.special_api.speed(g.special,id) or 1)
        *(g.night and g.banana and not perk(g,id,"sure_footing") and g.banana_api.speed(g.banana,id,g.time) or 1)
end

function Match.activate(g,id)
    if perk(g,id,"cold_blood") then return false end
    local ok=g.encounter.activate(g.night,id)
    if ok and perk(g,id,"overcharge") then
        g.night.emp_remaining=math.min(g.perks_api.OVERCHARGE_EMP,g.night.remaining)
    end
    return ok
end

local function physical_strike(g,id,target,reachable)
    if hidden(g,id) or hidden(g,target) then return false end
    local ok=g.encounter.strike(g.night,id,target,reachable)
    if ok and g.special and g.night.downed then
        local available={}
        for seat,p in ipairs(g.round.players) do
            available[seat]={role=p.role,alive=p.alive and not isolated(g,seat) and not hidden(g,seat)}
        end
        local victim=g.special_api.intercept(g.special,available,target)
        if victim~=target then g.night.target,g.night.downed=victim,victim end
    end
    local downed=ok and g.night.downed
    if downed then
        -- Wounded window: Cold Blood skips it, Steady Pulse stretches it.
        local bleed=g.night.revive_remaining
        if perk(g,id,"cold_blood") or mod(g,"sudden_death") then bleed=0
        elseif perk(g,downed,"steady_pulse") then bleed=g.perks_api.STEADY_PULSE_REVIVE end
        g.night.revive_remaining=math.min(bleed,g.night.remaining)
        if bleed==0 then lock_mafia_death(g,false) end
    end
    return ok
end

local function move(g,dt)
    local maf, human_mafia, downed = nil, false, g.night and g.night.downed
    for id,p in ipairs(g.round.players) do
        if p.alive and p.role=="Mafia" and not isolated(g,id) and not hidden(g,id) and id~=downed then
            if g.names[id] then human_mafia=true else maf=maf or id end
        end
        local m=g.moves[id]
        if p.alive and not isolated(g,id) and not hidden(g,id) and g.names[id] and m and g.time-m.at<=Match.INPUT_TTL then
            local pos=g.positions[id]
            pos.yaw=m.yaw
            local previous={x=pos.x,z=pos.z}
            g.field.move(pos,m.forward,m.strafe,dt*active_speed(g,id))
            if g.special and not g.world then g.field.restrict_gates(previous,pos,g.special.field.ordered) end
            m.elapsed=m.elapsed+dt
            if m.move_id then g.applied_moves[id]=m end
        end
    end
    local copy={}
    for id,p in ipairs(g.positions) do copy[id]={x=p.x,z=p.z,yaw=p.yaw} end
    local emp=g.night and g.night.emp_remaining>0 or false
    local active=g.round.players
    if downed or g.realm or g.world then
        active={}
        for id,p in ipairs(g.round.players) do
            active[id]={alive=p.alive and id~=downed and not isolated(g,id) and not hidden(g,id),role=p.role,name=p.name,perk=p.perk}
        end
    end
    if human_mafia then maf=nil end
    g.field.bot_step(copy,active,dt,g.time,g.night and maf or nil,emp,g.field_patrol,g.names)
    for id,p in ipairs(copy) do if not g.names[id] then
        local old=g.positions[id]
        local factor=g.banana and g.banana_api.speed(g.banana,id,g.time) or 1
        if factor<1 then p.x,p.z=old.x+(p.x-old.x)*factor,old.z+(p.z-old.z)*factor end
        g.positions[id]=p
    end end
    if g.banana and g.night then g.banana_api.tick(g.banana,active,g.positions,g.time) end
    if g.special and g.night then
        g.special_api.sync(g.special,g.round.players)
        local down=g.special_api.tick(g.special,"night",active,g.positions,dt)
        g.round.corruption=g.special.corruption
        for _,id in ipairs(down) do
            local victim=g.special_api.intercept(g.special,active,id)
            if g.bodies then night_death(g,victim,"Veil hazard")
            else g.round.players[victim].alive=false end
            if g.special.veil and victim==id then g.special_api.adjust(g.special,15) end
            g.revenge_notice=g.round.players[victim].name.." succumbed to a Veil hazard."
        end
        g.round.corruption=g.special.corruption
        if #down>0 and not g.bodies and g.round:check_winner() then
            phase(g,"ended",0,g.revenge_notice.." "..g.round.winner.." wins.")
            return
        end
    end
    if g.reference and g.night and g.night.downed then
        for id,p in ipairs(g.round.players) do
            if p.alive and p.role=="Doctor" and not isolated(g,id) and not g.names[id] and g.encounter.revive(g.night,id,g.night.downed,
                g.field.reachable(g.positions,id,g.night.downed,Match.RANGE)) then
                g.activity[id]=true
                break
            end
        end
    end
    if g.night and g.vision then
        local walkers=active
        if g.perks_api then
            walkers={}
            for id,p in ipairs(active) do
                walkers[id]={alive=p.alive and not perk(g,id,"soft_soles"),role=p.role}
            end
        end
        g.trails_api.tick(g.trail_state,dt,g.positions,walkers)
        for id,v in pairs(g.vision) do
            if not active[id].alive then v.on=false end
            g.vision_api.tick(v,dt)
            g.trails_api.tick_scan(g.trail_state,id,dt,v.on,g.positions,active,g.field)
        end
        if g.forensics then g.forensics_api.tick(g.forensics,forensic_context(g,active)) end
    end
    if g.night and g.special and g.night.elapsed>=5 then
        for id,p in ipairs(active) do
            if p.alive and not g.names[id] and not isolated(g,id) and (p.role=="Poisoner" or p.role=="Saboteur" or p.role=="Janitor") then
                if math.floor(g.night.elapsed*2) ~= math.floor((g.night.elapsed-dt)*2) then
                    local acted=false
                    if g.world and (p.role=="Saboteur" or p.role=="Janitor") then
                        local target=g.world_api.aim(g.world_api.snapshot(g.world),g.positions[id],g.base_field)
                        if target then acted=world_use(g,id,p.role=="Saboteur" and "lock" or "clean",target) end
                        if not acted and g.banana and p.role=="Janitor" then
                            local cleaned,touched=g.banana_api.clean(g.banana,active,id,g.positions,g.field,g.time)
                            if cleaned then acted=true; forensic_touch(g,id,touched) end
                        end
                    end
                    if not acted and (not g.world or p.role~="Saboteur") then
                        local ok,_,touched=g.special_api.intent(g.special,active,g.positions,id,"night",
                            {action="hazard",only_cloud=g.world~=nil},false)
                        if ok then forensic_touch(g,id,touched) end
                    end
                    g.round.corruption=g.special.corruption
                end
            end
        end
    end
    if g.night and maf and not g.names[maf] and g.night.elapsed>=4 then
        local targets={}
        for id,p in ipairs(active) do targets[id]={alive=p.alive and g.rules.faction(p.role)~="Mafia"} end
        targets[maf].alive=true
        local target=g.field.aim(g.positions,targets,maf,strike_range(g,maf))
        if not g.night.used and (target or g.night.elapsed>=13) then
            if Match.activate(g,maf) then g.bot_emp_at=g.night.elapsed end
        elseif not target and g.ranged and g.night.elapsed>=20 and not g.ranged.aims[maf] then
            local far=g.field.aim(g.positions,targets,maf,g.ranged_api.RANGE)
            if far and sighted(g,maf,far) then g.ranged_api.begin(g.ranged,maf,far,g.time) end
        elseif target and g.bot_emp_at and g.night.elapsed-g.bot_emp_at>=1 then
            physical_strike(g,maf,target,g.field.reachable(g.positions,maf,target,strike_range(g,maf)))
        end
    end
end

local function bot_reports(g)
    if not g.bodies or not g.night or g.night.emp_remaining>0 then return end
    local elapsed=g.night.elapsed
    if elapsed<(g.next_bot_report or 0) then return end
    g.next_bot_report=elapsed+1
    local list=g.bodies_api.public_field(g.bodies,g.round.day)
    for _,p in ipairs(list) do
        if not p.reported then
            for id,actor in ipairs(g.round.players) do
                if not g.names[id] and actor.alive and g.rules.faction(actor.role)=="Town"
                    and not isolated(g,id) and not hidden(g,id) and g.night.downed~=id
                    and g.bodies_api.report(g.bodies,"night",g.round.day,id,p.id,g.round.players,g.positions,g.field) then break end
            end
        end
    end
end

-- A shot needs a living, free Mafia who still has the night's attack, and a
-- target inside the aim cone, in range and in clear sight.
sighted=function(g,id,target)
    local actor,victim=g.round.players[id],g.round.players[target]
    if not g.night or g.night.eliminated or not actor or not actor.alive or actor.role~="Mafia" then return false end
    if not victim or not victim.alive or g.rules.faction(victim.role)=="Mafia" then return false end
    for _,seat in ipairs({id,target}) do
        if isolated(g,seat) or hidden(g,seat) or g.night.downed==seat then return false end
    end
    local eligible={}
    for seat,p in ipairs(g.round.players) do
        eligible[seat]={alive=p.alive and g.night.downed~=seat and not hidden(g,seat) and not isolated(g,seat)}
    end
    return g.field.aim(g.positions,eligible,id,g.ranged_api.RANGE)==target
end

local function shoot(g,id,target)
    local pos=g.positions[id]
    local area=g.field.location and g.field.location(pos.x,pos.z)
    if perk(g,id,"hair_trigger") and g.ranged_api.misfires(g.rng) then
        g.ranged_api.make_noise(g.ranged,pos.x,pos.z,area,g.time)
        return "misfire"
    end
    g.night.cause="Gunshot" -- set first: Cold Blood records the body inside the strike
    if not physical_strike(g,id,target,true) then g.night.cause=nil; return nil end
    g.ranged_api.make_noise(g.ranged,pos.x,pos.z,area,g.time)
    return "hit"
end

local function tick_shots(g,dt)
    if not g.ranged then return end
    g.ranged_api.tick(g.ranged,dt,
        function(id,target) return sighted(g,id,target) end,
        function(id) return perk(g,id,"hair_trigger") end,
        function(id,target) return shoot(g,id,target) end,
        g.time)
end

local function step(g,dt)
    local p=g.round.phase
    g.time=g.time+dt
    if p=="reveal" then return end
    if p=="roam" or p=="night" then move(g,dt) end
    if g.round.phase=="ended" then return end
    if p=="night" then
        g.encounter.tick(g.night,dt)
        tick_shots(g,dt)
        lock_mafia_death(g,false)
        bot_reports(g)
        g.remaining=g.night.remaining
    else
        g.remaining=math.max(0,g.remaining-dt)
    end
    if g.remaining>1e-7 then return end
    if p=="roam" then night(g)
    elseif p=="night" then dawn(g)
    elseif p=="dawn" then
        g.votes,g.skips={},{}
        if g.meeting then
            g.meeting_api.begin(g.meeting)
            for id,p in ipairs(g.round.players) do
                if p.alive and p.role=="Suppressor" and not g.names[id] then
                    local target=choose(g,id,"vote")
                    g.meeting_api.suppress(g.meeting,g.round.players,id,target)
                end
            end
        end
        if g.audited then
            phase(g,"discussion",g.flow.DISCUSS,"Discuss what happened. Voting opens when this timer ends.")
        else phase(g,"vote",Match.VOTE,"Cast your vote before the clock expires.") end
    elseif p=="discussion" then
        phase(g,"vote",g.flow.VOTE,g.trial_mode and "Nominate one guest for trial." or "Cast your ballot before voting closes.")
    elseif p=="vote" then verdict(g)
    elseif p=="trial" then trial_verdict(g)
    elseif p=="judgement" then
        g.meeting_api.close(g.meeting)
        finish_vote(g,nil,true)
    elseif p=="verdict" then
        g.trial_result=nil
        if g.world then g.world=g.world_api.new(g.world_layout); g.world_credit={} end
        g.round.day=g.round.day+1
        phase(g,"roam",g.audited and g.flow.GRACE or Match.ROAM,"The surviving guests return to the map.")
    end
end

function Match.tick(g,dt)
    if not finite(dt) or dt<=0 then return end
    dt=math.min(dt,120)
    while dt>1e-7 and g.round.phase~="lobby" and g.round.phase~="ended" do
        local slice=math.min(dt,.1)
        step(g,slice)
        dt=dt-slice
    end
end

function Match.intent(g,id,msg)
    local actor=g.round.players[id]
    if type(msg)~="table" or not actor or not g.names[id] then return false end
    local action,p=msg.action,g.round.phase
    if action=="ready" then
        if g.practice and id==1 and p=="reveal" then
            phase(g,"roam",g.flow.FIRST_GRACE,"Explore the map. The first night starts soon.")
            return true
        end
        return id==1 and Match.start(g)
    end
    if action=="practice_next" and g.practice and g.audited and id==1 then
        if p=="roam" or p=="dawn" or p=="discussion" or (g.trial_mode and p=="vote") then
            g.remaining=0; return true
        end
        return false
    end
    if action=="loadout" then
        if (p~="lobby" and p~="ended") or not g.perks_api then return false end
        local loadout=g.perks_api.valid_loadout(msg.loadout)
        if not loadout then return false end
        g.loadouts[id]=loadout
        return true
    end
    if action=="realm_chat" then
        return g.realm and g.realm_api.private_chat(g.realm,p,g.round.players,id,msg.text,g.time) or false
    end
    if action=="revenge" and g.realm then
        if hidden(g,msg.target) or (g.night and g.night.downed==msg.target) then return false end
        local ok=g.realm_api.take_revenge(g.realm,p,g.round.day,g.round.players,id,msg.target)
        if ok then
            local victim=g.round.players[msg.target]
            if g.bodies then night_death(g,msg.target,"Jester revenge") else victim.alive=false end
            g.revenge_notice="The Jester took revenge on "..victim.name.."."
            if not g.bodies and g.round:check_winner() then phase(g,"ended",0,g.revenge_notice.." "..g.round.winner.." wins.") end
        end
        return ok
    end
    if action=="move" and g.night and g.night.downed==id and actor.alive and not isolated(g,id) then
        -- Wounded guests crawl; everything else waits for a Doctor or dawn.
        local f,s,y=msg.forward,msg.strafe,msg.yaw
        if not finite(f) or not finite(s) or not finite(y)
            or math.abs(f)>1 or math.abs(s)>1 or math.abs(y)>8*math.pi then return false end
        g.moves[id]={forward=f,strafe=s,yaw=y,at=g.time,move_id=msg.move_id,elapsed=0}
        g.positions[id].yaw=y
        if g.lamps then g.lamps[id]=nil end
        return true
    end
    if not actor.alive or isolated(g,id) or (g.night and g.night.downed==id) then return false end
    if action=="world_use" and (p=="roam" or p=="night") then
        if not g.world or g.time<(g.world_next[id] or 0) then return false end
        g.world_next[id]=g.time+.19
        return world_use(g,id,"use",msg.target)
    end
    if hidden(g,id) and action~="mafia_chat" and action~="faction_chat" then return false end
    if (action=="world_lock" or action=="world_clean" or action=="banana") and p=="night" then
        if g.encounter.blinded(g.night,id) or (g.special and g.special_api.suppressed(g.special,id)) then return false end
        if action=="banana" then
            return g.banana and g.banana_api.drop(g.banana,g.round.players,id,g.positions,g.time) or false
        end
        return world_use(g,id,action=="world_lock" and "lock" or "clean",msg.target)
    end
    if action=="report_body" and p=="night" and g.bodies then
        if g.encounter.blinded(g.night,id) or (g.vision and g.vision[id] and g.vision[id].on) then return false end
        if not finite(msg.target) or msg.target~=math.floor(msg.target) then return false end
        if g.bodies_api.aim(g.bodies,g.round.day,id,g.positions,g.field,2.3)~=msg.target then return false end
        local ok=g.bodies_api.report(g.bodies,p,g.round.day,id,msg.target,g.round.players,g.positions,g.field)
        if ok then g.report_feedback[id]=(g.report_feedback[id] or 0)+1 end
        return ok
    elseif (action=="convict" or action=="acquit") and p=="trial" then
        if not trial_eligible(g,id) or g.trial.votes[id] then return false end
        g.trial.votes[id]=action=="convict" and "guilty" or "spare"
        return true
    elseif action=="skip_vote" and p=="vote" and g.audited then
        if benched(g,id) then return false end
        local living=0
        for _,guest in ipairs(g.round.players) do if guest.alive then living=living+1 end end
        if (g.meeting and g.meeting.suppressed[id]) or not can_skip(g,living) or (g.trial_mode and (g.votes[id] or g.skips[id])) then return false end
        g.votes[id],g.skips[id]=nil,true
        return true
    end
    if action=="move" and (p=="roam" or p=="night") then
        local f,s,y=msg.forward,msg.strafe,msg.yaw
        if not finite(f) or not finite(s) or not finite(y)
            or math.abs(f)>1 or math.abs(s)>1 or math.abs(y)>8*math.pi then return false end
        g.moves[id]={forward=f,strafe=s,yaw=y,at=g.time,move_id=msg.move_id,elapsed=0}
        g.positions[id].yaw=y
        if type(msg.lamp)=="boolean" and finite(msg.pitch) and math.abs(msg.pitch)<=1.12 then
            g.lamps[id]={on=msg.lamp and not mod(g,"dead_batteries"),pitch=msg.pitch}
        end
        return true
    elseif action=="vision" and p=="night" and g.vision and g.vision[id] then
        return g.vision_api.toggle(g.vision[id])
    elseif (action=="scan_footprint" or action=="scan_body" or action=="scan_print")
        and p=="night" and g.vision and g.vision[id] and g.vision[id].on then
        if g.special and g.special_api.suppressed(g.special,id) then return false end
        local evidence=g.forensics and g.forensics_api.private_view(g.forensics,g.round.day,id)
        if evidence and evidence.pending then return false end
        if action=="scan_footprint" then return g.trails_api.begin_scan(g.trail_state,id,g.positions,g.field) end
        if not g.forensics or g.trail_state.pending[id] then return false end
        return g.forensics_api.begin(g.forensics,forensic_context(g),id,
            action=="scan_body" and "body" or "print",msg.target)
    elseif action=="activate" and p=="night" then
        return Match.activate(g,id)
    elseif action=="aim" and p=="night" and g.ranged then
        if msg.target==nil then return g.ranged_api.begin(g.ranged,id,nil,g.time) end
        if not sighted(g,id,msg.target) then return false end
        return g.ranged_api.begin(g.ranged,id,msg.target,g.time)
    end
    if action=="faction_chat" then
        return g.special and g.special_api.chat(g.special,g.round.players,id,p,msg.text,g.time) or false
    end
    if action=="chat" or action=="mafia_chat" then
        local mafia=action=="mafia_chat"
        if mafia then
            if g.rules.faction(actor.role)~="Mafia" or p=="lobby" or p=="reveal" or p=="ended" then return false end
        elseif (p~="dawn" and p~="discussion" and p~="vote" and p~="trial") or id==g.silenced then return false end
        local messages,last=mafia and g.mafia_chat or g.chat,mafia and g.mafia_chat_at or g.chat_at
        local raw=msg.text
        if type(raw)~="string" or #raw>80 or raw:find("[^ -~]") then return false end
        local text=raw:match("^%s*(.-)%s*$")
        if text=="" or (last[id] and g.time-last[id]<2) then return false end
        last[id]=g.time
        g.message_serial=(g.message_serial or 0)+1
        messages[#messages+1]={name=actor.name,text=text,sender=id,serial=g.message_serial}
        if #messages>48 then table.remove(messages,1) end
        return true
    end
    local target_id=msg.target
    local target=g.round.players[target_id]
    if p=="night" and hidden(g,target_id) then return false end
    if g.world and p=="night" and action=="hazard" then
        if actor.role=="Saboteur" then return false end
        if actor.role=="Janitor" then
            if g.banana and not g.encounter.blinded(g.night,id)
                and not (g.special and g.special_api.suppressed(g.special,id)) then
                local ok,touched=g.banana_api.clean(g.banana,g.round.players,id,g.positions,g.field,g.time)
                if ok then
                    forensic_touch(g,id,touched)
                    g.world_notice[id]={text="Peel removed",expires=g.time+2.3}
                    return true
                end
            end
            msg={action="hazard",only_cloud=true}
        end
    end
    if g.special and p=="night" and g.special_api.suppressed(g.special,id) then return false end
    if g.special and (action=="guess" or action=="hazard" or (action=="card" and actor.role=="Mirage")
        or (action=="revive" and g.night and g.night.downed~=target_id)) then
        if p=="night" and g.encounter.blinded(g.night,id) then return false end
        local reach=target and not isolated(g,target_id) and not hidden(g,target_id) and g.field.reachable(g.positions,id,target_id,Match.CARD_RANGE)
            and g.field.aim(g.positions,g.round.players,id,Match.CARD_RANGE)==target_id
        g.special_api.sync(g.special,g.round.players)
        local ok,out,touched=g.special_api.intent(g.special,g.round.players,g.positions,id,p=="discussion" and "vote" or p,msg,reach,p)
        if ok and action=="hazard" then forensic_touch(g,id,touched) end
        g.round.corruption=g.special.corruption
        if ok and action=="guess" then
            local victim=out.correct and g.special_api.intercept(g.special,g.round.players,out.victim) or out.victim
            g.round.players[victim].alive=false
            g.round.summary=g.round.players[victim].name.." is out after a role guess."
            if g.round:check_winner() then phase(g,"ended",0,g.round.summary.." "..g.round.winner.." wins.") end
        elseif ok and g.round:check_winner() then phase(g,"ended",0,g.round.winner.." wins.") end
        return ok
    end
    if action=="judge" and p=="judgement" and g.meeting then
        if target_id==0 then target_id=nil end
        local answer=g.meeting_api.judge(g.meeting,g.round.players,id,target_id)
        if not answer then return false end
        begin_verdict(g,answer.leader,not answer.leader)
        return true
    end
    if not finite(target_id) or target_id~=math.floor(target_id) then return false end
    local target=g.round.players[target_id]
    if not target or not target.alive or (p=="night" and isolated(g,target_id)) then return false end
    if action=="revive" and p=="night" and g.reference then
        local aim=g.field.aim(g.positions,g.round.players,id,Match.RANGE)==target_id
        local ok=g.encounter.revive(g.night,id,target_id,
            aim and g.field.reachable(g.positions,id,target_id,Match.RANGE))
        if ok then
            g.activity[id]=true
            if g.special and g.special.mirage then g.special.mods.mirage.cleanse(g.special.mirage,target_id) end
        end
        return ok
    end
    if g.night and g.night.downed==target_id then return false end
    if action=="meeting" and (p=="vote" or p=="discussion") and g.meeting then
        if g.realm and g.realm_api.detain(g.realm,"vote",g.round.day,g.round.players,id,target_id) then return true end
        if g.meeting_api.suppress(g.meeting,g.round.players,id,target_id) then return true end
        local done=g.meeting_api.vigilante(g.meeting,g.round.players,id,target_id)
        if not done then return false end
        local victim=g.special and g.special_api.intercept(g.special,g.round.players,target_id) or target_id
        target=g.round.players[victim]
        target.alive=false
        if done.self_eliminated and victim==target_id then actor.alive=false end
        -- Shooting a Mafia member at the table answers the night's attack, so
        -- trials let the town skip again.
        if g.trial_mode and g.rules.faction(target.role)=="Mafia" then g.last_mafia_attack=false end
        local summary="Vigilante act: "..target.name.." is out."
        if done.self_eliminated and victim==target_id then summary=summary.." "..actor.name.." was also eliminated." end
        g.round.summary=summary
        if g.round:check_winner() then phase(g,"ended",0,summary.." "..g.round.winner.." wins.") end
        return true
    end
    if action=="strike" and p=="night" then
        local range=strike_range(g,id)
        local aimed=g.field.aim(g.positions,g.round.players,id,range)==target_id
        if not aimed or not g.field.reachable(g.positions,id,target_id,range) then return false end
        return physical_strike(g,id,target_id,true)
    elseif (action=="hex" or action=="card") and p=="night" and actor.role=="Witch" then
        if g.cards[id] or id==target_id or g.night.remaining<=0
            or not g.field.reachable(g.positions,id,target_id,Match.CARD_RANGE) then return false end
        local eligible={}
        for slot,guest in ipairs(g.round.players) do
            eligible[slot]={alive=guest.alive and g.night.downed~=slot and not isolated(g,slot)}
        end
        if g.field.aim(g.positions,eligible,id,Match.CARD_RANGE)~=target_id then return false end
        g.cards[id],g.activity[id]=target_id,true
        return true
    elseif action=="card" and p=="night"
        and ((actor.role=="Doctor" and not g.reference) or
            (((actor.role=="Detective" and not g.reference) or actor.role=="Tracker") and id~=target_id)) then
        if g.encounter.blinded(g.night,id) or (id~=target_id
            and not g.field.reachable(g.positions,id,target_id,Match.CARD_RANGE)) then return false end
        if actor.role=="Doctor" then
            local accepted=g.encounter.set_protection(g.night,target_id)
            if accepted then g.activity[id]=true end
            return accepted
        end
        if actor.role=="Detective" then g.activity[id]=true end
        g.cards[id]=target_id
        return true
    elseif action=="vote" and p=="vote" and id~=target_id then
        if benched(g,id) then return false end
        if g.trial_mode and (g.votes[id] or g.skips[id]) then return false end
        g.votes[id]=target_id
        if g.skips then g.skips[id]=nil end
        return true
    end
    return false
end

local function channel(g,id,key)
    local p,phase=g.round.players[id],g.round.phase
    if not p then return nil end
    local active=p.alive and not isolated(g,id) and not (g.night and g.night.downed==id)
    local meeting=phase=="dawn" or phase=="discussion" or phase=="vote" or phase=="trial"
    if key=="here" then return g.chat or {},active and meeting and id~=g.silenced end
    if key=="realm" and g.realm then
        return g.realm_api.history(g.realm,phase,g.round.players,id)
    end
    if not active or phase=="lobby" or phase=="reveal" or phase=="ended" then return nil end
    local faction=p.role and g.rules.faction(p.role)
    if key=="mafia" and faction=="Mafia" then return g.mafia_chat or {},true end
    if key=="veil" and faction=="Veil" and g.special and g.special.veil and g.special.veil.awake then
        return g.special.veil.chat,true
    end
end

local function perception(g,id)
    if not g.special or not g.special.mirage or not g.special_api or g.round.phase=="ended" or g.round.phase=="lobby" or isolated(g,id) then return nil end
    return g.special_api.perception(g.special,g.round.players,id)
end

local function perceived_here(g,id,viewer)
    if not g.special or not g.special.mirage or not g.special_api or g.round.phase=="ended" then return nil end
    -- Canonical chat stays intact. Other viewers may hear a haunted sender
    -- stumble, but the sender never sees that outward distortion themselves.
    return function(row,name,body)
        local serial=row.serial or 0
        if row.sender and row.sender~=id then
            local sender=perception(g,row.sender)
            if viewer and viewer.aliases then name=viewer.aliases[row.sender] or name end
            local tier=viewer and viewer.tier or 0
            if tier==1 and (serial+viewer.seed)%3~=0 then tier=0 end
            if sender and sender.tier>=2 and serial%3==0 then tier=math.max(2,tier) end
            if tier>0 then body=g.special_api.scramble(g.special,body,tier,serial+(viewer and viewer.seed or 0)) end
        end
        return name,body
    end
end

local function nearby_markers(field,point,rows,cap)
    local filtered={}
    if cap<=0 then return filtered end
    for _,row in ipairs(rows or {}) do
        if field.reachable({point,row},1,2,8) then
            filtered[#filtered+1]=row
            if #filtered>=cap then break end
        end
    end
    return filtered
end

local function chat_slice(rows,offset,id,limit,decorate)
    offset=math.max(0,math.min(#rows>0 and #rows-1 or 0,math.floor(offset)))
    local out={}
    for i=math.max(1,#rows-offset-limit+1),#rows-offset do
        local row=rows[i]
        local name,text=row.name or (row.sender==id and "You" or "Other guest"),row.text
        if decorate then name,text=decorate(row,name,text) end
        out[#out+1]={name=name,text=text}
    end
    return out,offset
end

local function chat_epoch(g,key,lens)
    return tostring(g.chat_epoch or 0)
        ..(key=="realm" and (":"..tostring(g.round.day)) or "")
        ..(key=="here" and lens and (":"..lens.tier..":"..lens.seed) or "")
end

function Match.chat_page(g,id,key,offset)
    if not finite(offset) then return nil end
    local rows=channel(g,id,key)
    if not rows then return nil end
    local lens=key=="here" and perception(g,id) or nil
    local decorate=key=="here" and perceived_here(g,id,lens) or nil
    local selected,skipped=chat_slice(rows,offset,id,6,decorate)
    return {rows=selected,offset=skipped,total=#rows,epoch=chat_epoch(g,key,lens)}
end

function Match.snapshot(g)
    local round=g.round
    local out={phase=round.phase,day=round.day,summary=round.summary,winner=round.winner,
        remaining=g.remaining,emp_remaining=g.night and g.night.emp_remaining or 0,
        emp_used=g.night and g.night.used or false,
        strike_used=g.night and g.night.eliminated or false,
        strike_blocked=g.night and g.night.blocked or false,
        players={},private_clues={},chat=chat_slice(g.chat or {},0,0,3),chat_channels={},private_meeting={},silenced=g.silenced,witch_hexes={},
        audited=g.audited,trial_mode=g.trial_mode,trial_target=g.trial and g.trial.target,
        trial_result=g.trial_result,trial_views={},mafia_views={},body_reports=g.evidence,report_feedback=g.report_feedback,
        votes_view=(round.phase=="vote" or round.phase=="judgement") and g.votes or nil,
        skips_view=round.phase=="vote" and g.skips or nil,
        night_clocks={},
        bodies=g.bodies and round.phase=="night" and g.bodies_api.public_field(g.bodies,round.day) or nil,
        max_time=g.night and g.night.duration or nil,
        realm_views={},isolated={},revenge={},vision_views={},perks={},aims={},benched={},
        modifiers=g.mods_api and g.mods_api.list(g.rule_mods) or nil,
        gunshot=g.night and g.ranged and g.ranged_api.public(g.ranged,g.time) or nil,special_views={},perceptions={},here_views={},
        special_field=g.night and g.special and g.special_api.field_view(g.special) or nil,
        world=g.world and g.world_api.snapshot(g.world) or nil,world_private={},world_notices={},
        peels=g.banana and g.night and g.banana_api.public(g.banana,g.time) or nil,slips={},
        corruption=round.phase~="night" and round.corruption or nil,
        judgement=g.meeting and g.meeting.phase=="judge" and g.meeting.tied or nil,
        revive_remaining=g.night and g.night.revive_remaining or 0}
    if g.world and out.special_field then out.special_field.spots=nil end
    local mafia_members={}
    for id,p in ipairs(round.players) do
        if p.role and g.rules.faction(p.role)=="Mafia" then
            mafia_members[#mafia_members+1]={id=id,name=p.name,role=p.role,alive=p.alive}
        end
    end
    local prints=g.forensics and g.night and g.forensics_api.markers(g.forensics,round.day,g.time)
    for id,p in ipairs(round.players) do
        local lens=perception(g,id)
        out.perceptions[id]=lens
        if g.special and g.special.mirage and next(g.special.mirage.targets) and #g.chat>0 then
            out.here_views[id]=chat_slice(g.chat,0,id,3,perceived_here(g,id,lens))
        end
        out.chat_channels[id]={}
        for _,key in ipairs({"here","mafia","veil","realm"}) do
            local rows,write=channel(g,id,key)
            if rows then out.chat_channels[id][key]={write=write==true,epoch=chat_epoch(g,key,lens)} end
        end
        if g.trial then
            out.trial_views[id]={eligible=trial_eligible(g,id)==true,vote=g.trial.votes[id]}
        end
        if p.alive and p.role and g.rules.faction(p.role)=="Mafia" and not isolated(g,id)
            and round.phase~="lobby" and round.phase~="ended" then
            out.mafia_views[id]={members=mafia_members,chat=chat_slice(g.mafia_chat or {},0,id,3)}
        end
        local pos=g.positions[id]
        out.players[id]={name=p.name,alive=p.alive,role=p.role,connected=g.names[id]~=nil,downed=g.night and g.night.downed==id or false,x=pos.x,z=pos.z,yaw=pos.yaw}
        if g.world then
            out.world_private[id]=g.world_api.private(g.world,id)
            local note=g.world_notice[id]
            if note and note.expires>g.time then out.world_notices[id]=note.text end
        end
        if g.banana and g.night then out.slips[id]=g.banana_api.slip(g.banana,id,g.time) end
        local lamp=g.lamps and g.lamps[id]
        if lamp and lamp.on and p.alive and not out.players[id].downed and not isolated(g,id) then
            out.players[id].lamp,out.players[id].pitch=true,lamp.pitch
        end
        local applied=g.applied_moves and g.applied_moves[id]
        if applied then
            out.players[id].move_ack,out.players[id].move_elapsed=applied.move_id,applied.elapsed
        end
        out.players[id].move_speed=active_speed(g,id)
        out.private_clues[id]=g.private_clues[id]
        if round.phase~="lobby" then out.perks[id]=p.perk end
        out.benched[id]=benched(g,id) or nil
        if g.night and g.ranged then out.aims[id]=g.ranged_api.private(g.ranged,id,perk(g,id,"hair_trigger")) end
        if round.phase=="night" and p.role=="Witch" and g.cards[id] then
            out.witch_hexes[id]=round.players[g.cards[id]].name
        end
        if g.special then
            local v=g.special_api.view(g.special,round.players,id,round.phase=="ended")
            if v and not out.chat_channels[id].veil then v.chat,v.members=nil,nil end
            out.special_views[id]=v
        end
        if g.night and g.vision and g.vision[id] then
            local vision=g.vision[id]
            local result,remaining,windup=g.trails_api.scan_view(g.trail_state,id)
            local can_see=p.alive and g.night.downed~=id and not isolated(g,id) and not hidden(g,id)
            out.vision_views[id]={on=vision.on and can_see, charge=vision.charge, scan=can_see and result or nil,
                scans_left=remaining,windup=can_see and windup or nil,
                pointer=can_see and g.trails_api.pointer(g.trail_state,id,g.positions,round.players) or nil,
                prints=vision.on and can_see and g.trails_api.view(g.trail_state,id,g.positions,10) or nil}
            local sight=out.vision_views[id]
            if g.forensics and can_see then
                sight.forensics=g.forensics_api.private_view(g.forensics,round.day,id)
                sight.corruption=g.special and g.special.corruption or nil
                if vision.on then
                    sight.bodies=nearby_markers(g.field,pos,out.bodies,6)
                    sight.handprints=nearby_markers(g.field,pos,prints,6-#sight.bodies)
                end
            end
        end
        if g.realm then
            out.realm_views[id]=g.realm_api.view(g.realm,id)
            if not out.chat_channels[id].realm then
                out.realm_views[id].channel,out.realm_views[id].messages=nil,nil
            end
            out.isolated[id]=isolated(g,id)
            out.revenge[id]=g.realm_api.can_revenge(g.realm,round.phase,round.day,id)
        end
        if g.audited then out.night_clocks[id]=g.flow.clock_visible(p.role,round.phase) end
        if g.meeting and (round.phase=="discussion" or round.phase=="vote" or round.phase=="judgement") then
            out.private_meeting[id]=g.meeting_api.private_ballots(g.meeting,round.players,id,g.votes,g.skips)
        end
    end
    if g.audited then
        out.living=0
        for _,player in ipairs(round.players) do if player.alive then out.living=out.living+1 end end
        out.skip_allowed=round.phase=="vote" and can_skip(g,out.living)
    end
    return out
end
return Match
