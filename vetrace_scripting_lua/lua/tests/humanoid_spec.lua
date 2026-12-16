local Humanoid = Modules.require("vetrace/humanoid.lua")

local roles = {}
for _, role in ipairs(Humanoid.ROLES) do roles[role] = true end
for name, map in pairs({ KAYKIT = Humanoid.KAYKIT, VROID = Humanoid.VROID, MIXAMO = Humanoid.MIXAMO }) do
    assert(map.hips and map.leftUpperLeg and map.rightUpperLeg, name .. " maps the bones retargeting needs")
    for role in pairs(map) do assert(roles[role], name .. " uses unknown role " .. role) end
end

-- VRM 0.x lists bones as an array, VRM 1.0 as a role-keyed table.
local nodes = { { name = "Root" }, { name = "Pelvis" }, { name = "Thigh_L" } }
local vrm0 = Humanoid.from_vrm({ nodes = nodes, extensions = { VRM = { humanoid = { humanBones = {
    { bone = "hips", node = 1 }, { bone = "leftUpperLeg", node = 2 } } } } } })
assert(vrm0.hips == "Pelvis" and vrm0.leftUpperLeg == "Thigh_L")
local vrm1 = Humanoid.from_vrm({ nodes = nodes, extensions = { VRMC_vrm = { humanoid = { humanBones = {
    hips = { node = 1 } } } } } })
assert(vrm1.hips == "Pelvis" and next(Humanoid.from_vrm({ nodes = nodes })) == nil)
