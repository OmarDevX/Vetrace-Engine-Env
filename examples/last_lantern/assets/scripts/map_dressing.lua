-- Project-local assets: Watch Room furnishing, the complete Midnight Mall and
-- any map whose maps.lua entry names a level model.
local Dressing = {}
local MODEL_PATH = "assets/models/watch_room/watch_room_furniture.glb"

function Dressing.mount(map_id)
    local map = Modules.require("assets/scripts/maps.lua")[map_id]
    if map and map.model then
        if not Model or not Model.available then
            error(map.label .. " requires the gltf player feature. Launch Watch Room with --watch instead.")
        end
        local ok,root=pcall(Model.load,map.model,map.label .. " level")
        if not ok or not root then error(map.label .. " could not mount its level: " .. tostring(root)) end
        return root
    end
    if map_id == "midnight_mall" then
        if not Model or not Model.available then
            error("Midnight Mall requires the gltf player feature. Launch Watch Room with --watch instead.")
        end
        local base = "assets/models/midnight_mall/"
        local ok,root=pcall(Model.load,base.."shopping-mall-lit.glb","Midnight Mall imported environment")
        local baked = ok and root ~= nil
        if not baked then
            Debug.log("Last Lantern: baked mall not present; using the original environment.")
            ok,root=pcall(Model.load,base.."shopping-mall-interior.glb","Midnight Mall imported environment")
        else
            Debug.log("Last Lantern: Midnight Mall UV2 baked lighting loaded.")
        end
        if not ok or not root then
            error("Midnight Mall could not mount its complete level: "..tostring(root))
        end
        -- Original root Y=2 and indoor tile top Y=.15. Keep authored X/Z.
        root:set_translation(0,-2.15,0)
        Debug.log("Last Lantern: mounted complete Shopping Mall Interior by vinish.dev (CC BY 4.0).")
        return root, baked
    end
    if map_id ~= "watch_room" or not Model or not Model.available then return nil end
    local ok,root = pcall(Model.load,MODEL_PATH,"Watch Room furnished gallery")
    if not ok or not root then
        Debug.log("Last Lantern: keeping original Watch Room props; furniture did not load.")
        return nil
    end
    for i=1,6 do
        local chair=Scene.find_by_name("Chair "..i)
        if chair then
            local x,_,z=chair:translation()
            chair:set_translation(x,-32,z)
        end
    end
    Debug.log("Last Lantern: mounted the Watch Room furnished gallery.")
    return root
end

return Dressing
