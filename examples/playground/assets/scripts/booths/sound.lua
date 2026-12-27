return {
    ready = function(booth) booth.beep = 0 end,

    use = function(booth)
        if booth.music then Scene.destroy(booth.music); booth.music = nil
        else booth.music = Audio.play_loop("assets/audio/loop.wav", 0.5) end
    end,

    update = function(booth, dt)
        local player = booth.game.player:get_component("vetrace.core.transform").translation
        local x, z = player.x - booth.station.x, player.z - booth.station.z
        local key = (not booth.game.tour and z > -0.9 and z < 2.1) and math.floor((x + 5.2) / 1.3) + 1 or 0
        -- On the tour the keys play by themselves.
        if booth.game.tour and booth.here then key = math.floor(booth.time * 2.5) % 8 + 1 end
        if key ~= booth.key then
            if key >= 1 and key <= 8 then Audio.play(("assets/audio/note_%d.wav"):format(key), 0.8) end
            for i = 1, 8 do booth.at("Key " .. i).y = i == key and 0.03 or 0.08 end
            booth.key = key
        end

        local radio = booth.at("Flying radio")
        radio.x, radio.z = math.sin(booth.time * 0.9) * 4.5, -0.8 + math.cos(booth.time * 0.9) * 2
        booth.beep = booth.beep - dt
        if booth.here and booth.beep <= 0 then
            local wx, wy, wz = booth.world(radio.x, radio.y, radio.z)
            Audio.play_3d("assets/audio/click.wav", wx, wy, wz, 1)
            booth.beep = 0.6
        end
        local size = booth.music and 1 + 0.06 * math.abs(math.sin(booth.time * 7.85)) or 1
        booth.find("Speaker cone"):set_scale(size, size, size)
    end,

    checks = {
        ["the sounds are there"] = function()
            for i = 1, 8 do if not Assets.exists(("assets/audio/note_%d.wav"):format(i)) then return false, "note " .. i end end
            return Assets.exists("assets/audio/loop.wav")
        end,
    },
}
