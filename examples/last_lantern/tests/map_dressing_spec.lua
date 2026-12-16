local Dressing=dofile("assets/scripts/map_dressing.lua")
local calls, hidden=0,0
local furniture={}
Debug={log=function() end}
Scene={find_by_name=function(name)
    assert(name:match("^Chair [1-6]$"))
    return {
        translation=function() return 2,0,-3 end,
        set_translation=function(_,x,y,z)
            assert(x==2 and y==-32 and z==-3)
            hidden=hidden+1
        end,
    }
end}
assert(not Dressing.mount("watch_room"))
Model={available=true,load=function(path,name)
    calls=calls+1
    assert(path=="assets/models/watch_room/watch_room_furniture.glb")
    assert(name=="Watch Room furnished gallery")
    return furniture
end}
assert(not Dressing.mount("signal_yard") and calls==0 and hidden==0)
assert(Dressing.mount("watch_room")==furniture and calls==1 and hidden==6)
Model.load=function() error("fixture mock load error") end
assert(not Dressing.mount("watch_room") and hidden==6)
print("map dressing successful mount, disabled-map and native-load fallback passed")
Model=nil
local ok, why=pcall(Dressing.mount,"midnight_mall")
assert(not ok and why:find("gltf player feature",1,true))
local mall={set_translation=function(_,x,y,z) assert(x==0 and y==-2.15 and z==0) end}
Model={available=true,load=function(path,name)
    assert(path=="assets/models/midnight_mall/shopping-mall-interior.glb")
    assert(name=="Midnight Mall imported environment")
    return mall
end}
local root,baked=Dressing.mount("midnight_mall")
assert(root==mall and baked==false and hidden==6)
Model.load=function(path)
    assert(path=="assets/models/midnight_mall/shopping-mall-lit.glb")
    return mall
end
root,baked=Dressing.mount("midnight_mall")
assert(root==mall and baked==true and hidden==6)
print("complete mall mount, authored-axis transform and missing-feature checks passed")
