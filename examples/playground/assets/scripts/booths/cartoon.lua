local Settings = Modules.require("assets/scripts/settings.lua")

return {
    enter = function() Settings.toon(true) end,
    -- This kind of outline shows through walls, as a marker in a game would.
    update = function(booth)
        booth.find("Box"):get_component("vetrace.render.outline").enabled = booth.here
        Model.play(booth.find("Hero"), "Idle")
    end,
    leave = function() Settings.toon(false) end,
    checks = {
        ["the look can be changed"] = function()
            local before = Settings.get("toon_shading")
            Settings.toon(true)
            local on = Settings.get("toon_shading") == 1 and Settings.get("outline") == true
            Settings.toon((before or 0) > 0)
            return on
        end,
    },
}
