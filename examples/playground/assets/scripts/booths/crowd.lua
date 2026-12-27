local COLORS = { { 0.8, 0.15, 0.1 }, { 0.9, 0.65, 0.1 }, { 0.15, 0.55, 0.25 }, { 0.12, 0.3, 0.8 } }

local function spawn(booth, i)
    local size = 0.35 + (i * 7 % 5) * 0.05
    local x, y, z = booth.world(-3 + (i * 37 % 60) / 10, 3 + (i % 100) * 0.12, -2.6 + (i * 53 % 40) / 10)
    local box = Scene.spawn("Crowd box")
    box:set_translation(x, y, z)
    box:add_component("vetrace.render.shape", { primitive = "Cube", size = { size, size, size } })
    box:add_component("vetrace.render.material", { base_color = COLORS[i % 4 + 1], roughness = 0.6 })
    box:add_component("vetrace.render.renderable", { visible = true })
    box:add_component("vetrace.physics.rigid_body_3d", { dynamic = true })
    box:add_component("vetrace.physics.collider", { shape = "Cube", half_extents = { size / 2, size / 2, size / 2 }, friction = 0.6 })
    box:add_tag("crowd")
    booth.boxes[#booth.boxes + 1] = box
end

return {
    ready = function(booth)
        booth.boxes, booth.waiting, booth.total = {}, 5, 0
    end,

    use = function(booth) booth.waiting = booth.waiting + 100 end,

    update = function(booth)
        for _ = 1, math.min(booth.waiting, 20) do
            booth.waiting, booth.total = booth.waiting - 1, booth.total + 1
            spawn(booth, booth.total)
        end
        booth.say("Count", ("%d boxes"):format(#booth.boxes))
    end,

    -- They cost time wherever one is.
    leave = function(booth)
        for i = #booth.boxes, 6, -1 do
            if booth.boxes[i]:is_spawned() then Scene.destroy(booth.boxes[i]) end
            booth.boxes[i] = nil
        end
        booth.waiting = 0
    end,

    checks = {
        ["boxes from a script fall"] = function(_, time)
            local found = Scene.find_all_by_tag("crowd")
            if #found < 5 then return false, #found .. " boxes" end
            local y = found[1]:get_component("vetrace.core.transform").translation.y
            return time > 3 and y > 0.05 and y < 1, ("one is at %.2f"):format(y)
        end,
    },
}
