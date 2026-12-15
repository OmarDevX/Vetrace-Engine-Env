-- Project-local assets: Watch Room furnishing and the complete Midnight Mall.
local Dressing = {}
local MODEL_PATH = "assets/models/watch_room/watch_room_furniture.glb"

function Dressing.mount(map_id)
    if map_id == "midnight_mall" then
        if not Model or not Model.available then
            error("Midnight Mall requires the gltf player feature. Launch Watch Room with --watch instead.")
        end
        local path="assets/models/midnight_mall/shopping-mall-interior.glb"
        local ok,root=pcall(Model.load,path,"Midnight Mall imported environment")
        if not ok or not root then
            error("Midnight Mall could not mount its complete level: "..tostring(root))
        end
        -- Original root Y=2 and indoor tile top Y=.15. Keep authored X/Z.
        root:set_translation(0,-2.15,0)
        Debug.log("Last Lantern: mounted complete Shopping Mall Interior by vinish.dev (CC BY 4.0).")
        return root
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
