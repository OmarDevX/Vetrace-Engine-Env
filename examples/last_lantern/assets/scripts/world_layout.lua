-- Authored service partitions, locker banks and walk-in closets. Yaw 0: door
-- spans X, locker and closet fronts face -Z. Positions align to existing
-- walkable geometry and keep clear of authored props and imported meshes.
local function door(id,x,z,yaw)
    return {id=id,kind="door",x=x,z=z,yaw=yaw or 0}
end
local function locker(id,x,z,yaw)
    return {id=id,kind="locker",x=x,z=z,yaw=yaw or 0}
end
local function closet(id,x,z,yaw)
    return {id=id,kind="closet",x=x,z=z,yaw=yaw or 0}
end

return {
    watch_room={
        door(1,-7.03,-4.22), door(2,7.05,-4.22),
        locker(3,-7.45,4.8,math.pi/2), locker(4,7.4,-7,-math.pi/2),
        closet(5,7.4,4.8,-math.pi/2), closet(6,-7.4,-7,math.pi/2),
    },
    signal_yard={
        door(1,-10.25,-5.15), door(2,10.45,-6.12),
        locker(3,-8.35,1.55), locker(4,5.42,6.32,-math.pi/2),
        closet(5,-10.9,6.5,math.pi/2), closet(6,-3.5,-10.95,math.pi),
    },
    lantern_town={
        door(1,21.25,-32.5), door(2,-21.25,32.5),
        locker(3,12.5,14.3), locker(4,-12.5,-14.3,math.pi),
        closet(5,14.3,10,-math.pi/2), closet(6,-14.3,-10,math.pi/2),
    },
    midnight_mall={
        door(1,-25.06,1.72), door(2,13.37,-.86),
        locker(3,-28.55,2.65), locker(4,20.53,4.85,math.pi/2),
        closet(5,-14,13.05), closet(6,4,-13.05,math.pi),
    },
}
