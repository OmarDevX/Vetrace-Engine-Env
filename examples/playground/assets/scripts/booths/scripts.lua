local Timers = Modules.require("vetrace/timers.lua")

return {
    ready = function(booth)
        booth.scheduler, booth.puts, booth.events = Timers.scheduler(), 0, 0
        booth.scheduler:every(3, function()
            if booth.tower and booth.tower:is_spawned() then
                Scene.destroy(booth.tower)
                booth.tower = nil
            else
                booth.tower = Scene.instantiate("assets/scenes/tower.vscene")
                booth.tower:set_translation(booth.world(1, 0.4, -2.2))
                booth.puts = booth.puts + 1
            end
        end, 0.5)
        local saved = Storage.read_json("visits.json") or { visits = 0 }
        booth.visits = saved.visits + 1
        Storage.write_json("visits.json", { visits = booth.visits })
    end,

    use = function() Events.broadcast("playground.jump", "E") end,

    event = function(booth, name)
        if name == "playground.jump" then booth.events = booth.events + 1 end
    end,

    update = function(booth, dt)
        booth.scheduler:update(dt)
        booth.say("Script text", ("Started %d times\nPrefab put down %d times\n%d events"):format(booth.visits, booth.puts, booth.events))
    end,

    checks = {
        ["one script runs on several things"] = function() return #Scene.find_all_by_tag("orbiting") == 4, #Scene.find_all_by_tag("orbiting") .. " of 4" end,
        ["events arrive"] = function(booth, time)
            if time > 1 and not booth.asked then booth.asked = true; Events.broadcast("playground.jump", "check") end
            return booth.events > 0 and #Scene.find_all_by_tag("heard_event") == 4
        end,
        ["the prefab comes and goes"] = function(booth)
            if Scene.find_by_name("Prefab ball") then booth.came = true elseif booth.came then return true end
            return false, booth.came and "it stays" or "it never came"
        end,
        ["numbers are saved"] = function(booth) return (Storage.read_json("visits.json") or {}).visits == booth.visits end,
    },
}
