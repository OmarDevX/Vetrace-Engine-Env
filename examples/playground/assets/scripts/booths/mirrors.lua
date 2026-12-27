return {
    update = function(booth)
        local at = booth.at("Moving ball")
        at.x = -2.2 + math.sin(booth.time * 1.1) * 1.8
        at.y = 0.8 + math.abs(math.sin(booth.time * 2.4)) * 0.7
    end,
}
