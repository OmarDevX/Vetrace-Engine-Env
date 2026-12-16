-- Humanoid bone maps for common rig conventions, for Model.retarget.
-- Each map goes from a humanoid role (the VRM role names) to the node name a
-- rig uses for it. Roles a rig lacks are simply left out.
--
--   local Humanoid = Modules.require("vetrace/humanoid.lua")
--   Model.retarget(hero, clips_model, Humanoid.KAYKIT, Humanoid.VROID, { clips = { "Idle", "Walking_A" } })
local Humanoid = {}

Humanoid.ROLES = {
    "hips", "spine", "chest", "upperChest", "neck", "head",
    "leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand",
    "rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand",
    "leftUpperLeg", "leftLowerLeg", "leftFoot", "leftToes",
    "rightUpperLeg", "rightLowerLeg", "rightFoot", "rightToes",
}

-- KayKit character packs (Rigify-style names, no neck or shoulders).
Humanoid.KAYKIT = {
    hips = "hips", spine = "spine", chest = "chest", head = "head",
    leftUpperArm = "upperarm.l", leftLowerArm = "lowerarm.l", leftHand = "wrist.l",
    rightUpperArm = "upperarm.r", rightLowerArm = "lowerarm.r", rightHand = "wrist.r",
    leftUpperLeg = "upperleg.l", leftLowerLeg = "lowerleg.l", leftFoot = "foot.l", leftToes = "toes.l",
    rightUpperLeg = "upperleg.r", rightLowerLeg = "lowerleg.r", rightFoot = "foot.r", rightToes = "toes.r",
}

-- VRoid Studio exports (VRM). Other VRM models list their own names in the
-- file's humanoid table; Humanoid.from_vrm reads it.
Humanoid.VROID = {
    hips = "J_Bip_C_Hips", spine = "J_Bip_C_Spine", chest = "J_Bip_C_Chest", upperChest = "J_Bip_C_UpperChest",
    neck = "J_Bip_C_Neck", head = "J_Bip_C_Head",
    leftShoulder = "J_Bip_L_Shoulder", leftUpperArm = "J_Bip_L_UpperArm", leftLowerArm = "J_Bip_L_LowerArm", leftHand = "J_Bip_L_Hand",
    rightShoulder = "J_Bip_R_Shoulder", rightUpperArm = "J_Bip_R_UpperArm", rightLowerArm = "J_Bip_R_LowerArm", rightHand = "J_Bip_R_Hand",
    leftUpperLeg = "J_Bip_L_UpperLeg", leftLowerLeg = "J_Bip_L_LowerLeg", leftFoot = "J_Bip_L_Foot", leftToes = "J_Bip_L_ToeBase",
    rightUpperLeg = "J_Bip_R_UpperLeg", rightLowerLeg = "J_Bip_R_LowerLeg", rightFoot = "J_Bip_R_Foot", rightToes = "J_Bip_R_ToeBase",
}

-- Mixamo rigs.
Humanoid.MIXAMO = {
    hips = "mixamorig:Hips", spine = "mixamorig:Spine", chest = "mixamorig:Spine1", upperChest = "mixamorig:Spine2",
    neck = "mixamorig:Neck", head = "mixamorig:Head",
    leftShoulder = "mixamorig:LeftShoulder", leftUpperArm = "mixamorig:LeftArm", leftLowerArm = "mixamorig:LeftForeArm", leftHand = "mixamorig:LeftHand",
    rightShoulder = "mixamorig:RightShoulder", rightUpperArm = "mixamorig:RightArm", rightLowerArm = "mixamorig:RightForeArm", rightHand = "mixamorig:RightHand",
    leftUpperLeg = "mixamorig:LeftUpLeg", leftLowerLeg = "mixamorig:LeftLeg", leftFoot = "mixamorig:LeftFoot", leftToes = "mixamorig:LeftToeBase",
    rightUpperLeg = "mixamorig:RightUpLeg", rightLowerLeg = "mixamorig:RightLeg", rightFoot = "mixamorig:RightFoot", rightToes = "mixamorig:RightToeBase",
}

-- Builds a bone map from a decoded VRM 0.x / 1.0 glTF document (for tools
-- that read the file with Gltf.read_glb).
function Humanoid.from_vrm(document)
    local ext = document.extensions or {}
    local map = {}
    local vrm0 = ext.VRM and ext.VRM.humanoid
    if vrm0 then
        for _, bone in ipairs(vrm0.humanBones or {}) do
            local node = document.nodes[bone.node + 1]
            if node and node.name then map[bone.bone] = node.name end
        end
    end
    local vrm1 = ext.VRMC_vrm and ext.VRMC_vrm.humanoid
    if vrm1 then
        for role, bone in pairs(vrm1.humanBones or {}) do
            local node = document.nodes[bone.node + 1]
            if node and node.name then map[role] = node.name end
        end
    end
    return map
end

return Humanoid
