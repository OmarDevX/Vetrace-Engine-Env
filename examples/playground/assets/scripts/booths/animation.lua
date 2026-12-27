local CLIPS = { "Idle", "Walking_A", "Sit_Chair_Idle", "Death_A_Pose" }

return {
    ready = function(booth) booth.first = 1 end,

    use = function(booth)
        booth.first = booth.first % #CLIPS + 1
        booth.say("Clip 1", CLIPS[booth.first])
    end,

    update = function(booth)
        for i = 1, 4 do Model.play(booth.find("Hero " .. i), CLIPS[i == 1 and booth.first or i]) end
        local x, y = Model.bone_position(booth.find("Hero 2"), "hand.l")
        if x then
            booth.low, booth.high = math.min(booth.low or y, y), math.max(booth.high or y, y)
        end
        booth.bone = x ~= nil
    end,

    checks = {
        ["the walking hero swings an arm"] = function(booth)
            return booth.high ~= nil and booth.high - booth.low > 0.02, booth.bone and "it stands still" or "it has no hand"
        end,
        ["the machine is loaded"] = function() return Scene.find_by_name("Large gear") ~= nil and Scene.find_by_name("Blob") ~= nil end,
        ["the gears turn"] = function(booth)
            local gear = Scene.find_by_name("Large gear")
            if not gear then return false, "there are none" end
            local z = gear:get_component("vetrace.core.transform").rotation.z
            booth.turn = booth.turn or z
            return math.abs(z - booth.turn) > 0.1
        end,
    },
}
