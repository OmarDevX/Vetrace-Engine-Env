local function fog(on) Scene.find_by_name("Mist"):get_component("vetrace.render.volumetric_fog").enabled = on end

return {
    enter = function() fog(true) end,
    leave = function() fog(false) end,
}
