-- Present host-approved evidence only; no private identity is derived here.
local BodyView = {}
local MATERIAL = "vetrace.render.material"

function BodyView.ready(hud)
    local markers = {}
    for id = 1, 6 do
        local actor = hud.actor("Evidence marker " .. id)
        markers[id] = {
            actor = actor, material = hud.component(actor, MATERIAL), shown = false,
        }
    end
    return markers
end

function BodyView.draw(markers, public_bodies)
    local visible = {}
    for _, body in ipairs(public_bodies or {}) do
        if #visible<#markers and type(body.x) == "number" and type(body.z) == "number" then
            visible[#visible+1] = body
        end
    end
    for id, marker in ipairs(markers) do
        local body = visible[id]
        if body then
            local reported = body.reported == true
            if not marker.shown or marker.reported ~= reported then
                local color = marker.material.base_color
                if reported then color.x, color.y, color.z = .38, .40, .39
                else color.x, color.y, color.z = .88, .51, .19 end
            end
            if not marker.shown or marker.x ~= body.x or marker.z ~= body.z then
                marker.actor:set_translation(body.x, .075, body.z)
            end
            marker.shown, marker.reported, marker.x, marker.z = true, reported, body.x, body.z
        elseif marker.shown then
            marker.actor:set_translation(0, -45, 0)
            marker.shown = false
        end
    end
end

function BodyView.pick_next(players, current, step)
    local count = #players
    if count == 0 then return nil end
    local dir = (step or 1) < 0 and -1 or 1
    local start = current or (dir < 0 and 1 or 0)
    for offset = 1, count do
        local id = ((start - 1 + dir * offset) % count) + 1
        local guest = players[id]
        if guest and guest.alive and not guest.downed then return id end
    end
    return nil
end

return BodyView
