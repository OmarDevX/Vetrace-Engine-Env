-- Observations come from the local player's view, never hidden server state.
local Effects = {}

function Effects.new(sound)
    return {sound=sound, phase=nil, emp=false, pulse=0, color={.20,.48,.61},
        step_elapsed=0, gait=0, next_step=.34, breath_in=nil, roll={}}
end

local function cue(state, key, color, strength)
    state.sound.play(key)
    state.color, state.pulse = color, strength
end

function Effects.update(state, dt, view)
    dt = math.max(0, math.min(dt or 0, .25))
    state.pulse = math.max(0, state.pulse-dt*1.2)
    if state.phase ~= view.phase then
        if view.phase == "night" then cue(state,"dusk",{.12,.23,.40},.18)
        elseif view.phase == "dawn" then cue(state,"dawn",{.85,.61,.28},.21)
        elseif view.phase == "verdict" or view.phase == "ended" then
            cue(state,"vote",{.69,.41,.16},.13)
        end
    end
    local emp = (view.emp or 0) > 0
    if emp and not state.emp then cue(state,"emp_on",{.12,.43,.52},.24)
    elseif not emp and state.emp and view.phase == "night" then
        cue(state,"emp_off",{.14,.35,.43},.14)
    end
    if view.struck and not state.struck then
        if view.blocked then cue(state,"shield",{.34,.62,.47},.19)
        else cue(state,"strike",{.55,.17,.11},.18) end
    elseif view.downed and not state.downed then
        cue(state,"strike",{.55,.17,.11},.18)
    end
    -- Night ambience is purely local: no cue for a non-afflicted, blinded or downed player.
    if view.phase == "night" and not view.blind and not view.downed and (view.terror or 0) >= 3 then
        if state.phase ~= view.phase then state.breath_in = nil end
        state.breath_in = (state.breath_in or .24)-dt
        if state.breath_in <= 0 then
            state.sound.play("mirage_breath")
            state.breath_in = state.breath_in+3.05
        end
    else
        state.breath_in = nil
    end
    state.phase, state.emp, state.struck, state.downed = view.phase, emp, view.struck, view.downed
    if view.move then
        state.gait = (state.gait+dt*12)%(2*math.pi)
        state.step_elapsed = state.step_elapsed+dt
        if state.step_elapsed >= state.next_step then
            state.step_elapsed = state.step_elapsed-state.next_step
            state.sound.play("step")
        end
    else
        state.step_elapsed = 0
        state.gait = 0
    end
end

function Effects.camera_height(state, downed)
    return downed and .86 or 1.65+math.sin(state.gait)*.021
end

function Effects.fall(state,id,downed,dt)
    local t = downed and math.min(1,(state.roll[id] or 0)+(dt or 0)*3.8) or 0
    state.roll[id] = t
    return -88*t*t
end

return Effects
